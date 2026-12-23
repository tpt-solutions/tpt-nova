//! TPT Nova application shell.
//!
//! Boots a tpt-window window, builds the ECS world (a cube + camera), and runs a
//! deterministic fixed-timestep loop. Input is mapped to actions; an external
//! AI agent can hot-apply changes by writing `nova-control.json`, which the
//! engine polls each tick. Telemetry is dumped to `nova-telemetry.json` on an
//! interval so the agent can observe and self-correct.
//!
//! On top of the 3D scene the engine now renders a live **editor UI** built from
//! [`tpt_nova_ui`] draw lists and composited by [`tpt_nova_render`]'s `UiOverlay` pass:
//! a hierarchy panel, a component inspector, an asset browser, a toolbar, and a
//! 3D viewport where pointer drags drive the gizmo and a marquee drives the
//! "Highlight & Fix" overlay. This is what makes the engine usable by a human,
//! not just a set of logic layers.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use glam::{EulerRot, Vec2, Vec3};
use serde::Deserialize;
use tpt_nova_ecs::scheduler::Scheduler;
use tpt_nova_ecs::transform::{Camera, GlobalTransform, Mesh, MeshKind, Transform};
use tpt_nova_ecs::{Entity, Mat4, Quat, World};
use tpt_nova_editor::{
    asset_browser_panel, hierarchy_panel, inspector_panel, normalized_to_screen, EditorState,
};
use tpt_nova_input::{default_action_map, ActionMap, InputState};
use tpt_nova_neural_materials::prompt::{FeedSource, MaterialPrompt};
use tpt_nova_neural_materials::{MaterialBindings, NeuralMaterialRegistry};
use tpt_nova_overlay::{project_to_screen, ScreenRect, SelectionTool};
use tpt_nova_render::Renderer;
use tpt_nova_splat::{Splat, SplatCloud};
use tpt_nova_telemetry::{FileSink, TelemetryEmitter};
use tpt_nova_ui::{Color, DrawCommand, DrawList, Rect, Ui, UiInput};
use tpt_window::{
    ElementState, EventQueue, EventSink, KeyCode, LogicalSize, PollStatus, Window, WindowBuilder,
    WindowEvent, DEFAULT_CAPACITY,
};

mod control;
mod demo;
mod input;
mod panels;
mod session;
mod simulation;
mod viewport;

use demo::demo_splat_cloud;
use simulation::movement_system;

const FIXED_DT: f32 = 1.0 / 60.0;
const TELEMETRY_INTERVAL: u64 = 30; // emit every 30 ticks (~0.5s)
const AUTOSAVE_INTERVAL: u64 = 300; // autosave every 300 ticks (~5s)
const CONTROL_PATH: &str = "nova-control.json";

/// Which pointer tool is active in the 3D viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewportTool {
    /// Drag the selection with the translate/rotate/scale gizmo.
    Gizmo,
    /// Drag a rectangular "Highlight & Fix" marquee to build an AI fix request.
    Highlight,
}

/// Tracks the simulation tick for systems and telemetry.
#[derive(Debug, Clone)]
pub struct TickResource {
    pub tick: u64,
}

/// Panel layout (in window pixels) for the editor chrome. Pure so it can be
/// unit-tested without a window.
pub(crate) fn editor_layout(size: (u32, u32)) -> EditorLayout {
    let w = size.0 as f32;
    let h = size.1 as f32;
    let center_w = (w - 600.0).max(1.0);
    EditorLayout {
        toolbar: Rect::from_min_size(Vec2::ZERO, Vec2::new(w, 30.0)),
        hierarchy: Rect::from_min_size(Vec2::new(8.0, 38.0), Vec2::new(260.0, h - 196.0)),
        inspector: Rect::from_min_size(Vec2::new(w - 300.0, 38.0), Vec2::new(284.0, h - 46.0)),
        assets: Rect::from_min_size(Vec2::new(8.0, h - 150.0), Vec2::new(260.0, 140.0)),
        // The "Highlight & Fix" instruction field, shown across the top-center
        // while the Highlight tool is active.
        instruction: Rect::from_min_size(Vec2::new(280.0, 34.0), Vec2::new(center_w, 26.0)),
        // The "Vibe GUI" Bézier curve editor, along the bottom-center strip
        // (above the agent/telemetry panel).
        vibe: Rect::from_min_size(Vec2::new(280.0, h - 270.0), Vec2::new(center_w, 100.0)),
        // Agent explainability log + telemetry time-travel scrubber, along the
        // bottom-center strip beside the asset browser.
        agent_panel: Rect::from_min_size(Vec2::new(280.0, h - 150.0), Vec2::new(center_w, 140.0)),
        // The interactive 3D region: the full window minus the side/bottom panels
        // and the vibe strip at the bottom.
        viewport: Rect::from_min_size(
            Vec2::new(280.0, 62.0),
            Vec2::new(center_w, (h - 150.0 - 62.0).max(1.0)),
        ),
    }
}

/// Editor chrome rectangles in window pixel space.
pub(crate) struct EditorLayout {
    toolbar: Rect,
    hierarchy: Rect,
    inspector: Rect,
    assets: Rect,
    instruction: Rect,
    vibe: Rect,
    agent_panel: Rect,
    viewport: Rect,
}

impl EditorLayout {
    /// True if a window-space pointer is over any editor panel (and therefore
    /// should not be treated as a 3D viewport interaction). Anything outside the
    /// central viewport rectangle (the gutters between panels) also counts as
    /// non-interactive so clicks there don't fall through to the 3D scene.
    fn over_panel(&self, p: Vec2) -> bool {
        !self.viewport.contains(p)
            || self.toolbar.contains(p)
            || self.hierarchy.contains(p)
            || self.inspector.contains(p)
            || self.assets.contains(p)
            || self.instruction.contains(p)
            || self.vibe.contains(p)
            || self.agent_panel.contains(p)
    }
}

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    scheduler: Scheduler,
    emitter: TelemetryEmitter<FileSink>,
    cube: Entity,
    #[allow(dead_code)]
    camera: Entity,
    last_time: Instant,
    accumulator: f32,
    control_mtime: Option<u64>,
    #[allow(dead_code)]
    telemetry_path: PathBuf,
    control_path: String,

    // ---- Editor state ----------------------------------------------------
    editor_enabled: bool,
    editor: EditorState,
    tool: ViewportTool,
    /// 3D gizmo mode (Move/Rotate/Scale), independent of the 2D editor's mode.
    gizmo_mode: tpt_nova_editor::GizmoMode3D,
    overlay: SelectionTool,
    /// Live window-space pointer (pixels, y-down).
    pointer: Vec2,
    pointer_down: bool,
    /// A press edge that is true for exactly the frame after a mouse-down.
    pointer_pressed: bool,
    /// Window size in pixels, kept in sync with `Resized`.
    viewport_size: (u32, u32),
    /// Active gizmo drag: (start pointer, entity, transform at drag start). The
    /// pre-drag transform is kept so the drag can be recorded into the undo
    /// history on release.
    gizmo_drag: Option<(Vec2, Entity, Transform)>,
    /// The most recent "Highlight & Fix" request, kept for display.
    last_fix: Option<tpt_nova_overlay::AiFixRequest>,
    /// The dolly distance of the editor camera from the origin, driven by the
    /// mouse wheel (viewport zoom).
    camera_distance: f32,
    /// The "Highlight & Fix" natural-language instruction typed by the user
    /// (replaces the previously-hardcoded literal). Edited via the in-viewport
    /// text field; fed to the fix request on release.
    fix_instruction: String,
    /// "Propose" mode: when on, a built Highlight & Fix request is shown as a
    /// translucent ghost preview with Accept/Reject instead of being applied
    /// immediately. Lets a human vet an agent action before it mutates the world.
    propose_mode: bool,
    /// A fix request awaiting Accept/Reject while `propose_mode` is active.
    pending_fix: Option<tpt_nova_overlay::AiFixRequest>,
    /// The neural-material registry (live video-LLM feeds) and its ECS bindings.
    /// Demonstrates the PBR binding contract: a material id is bound to the cube
    /// entity so each frame's latest decoded frame can drive its surface.
    neural: NeuralMaterialRegistry,
    bindings: MaterialBindings,
    /// Optional autosave path (enabled via the `NOVA_AUTOSAVE` env var). When set,
    /// the world is periodically serialized with `tpt-nova-scene` and, if
    /// `NOVA_RESTORE` is also set, reloaded on the next launch.
    autosave_path: Option<PathBuf>,
    /// Selected index into `editor.telemetry_ring` for the time-travel scrubber.
    scrub_index: Option<usize>,
    /// Whether the `?` keyboard help overlay is shown.
    show_help: bool,
    /// Model client for Highlight & Fix, shared with the background request thread.
    /// `None` means the offline heuristic is used.
    llm: Option<std::sync::Arc<dyn tpt_nova_agent_api::llm::LlmClient>>,
    /// Answer from an in-flight model request, polled each frame.
    fix_responses:
        Option<std::sync::mpsc::Receiver<Result<Vec<tpt_nova_agent_api::AgentCommand>, String>>>,
    /// Commands from the last proposal, waiting for Accept or Reject.
    proposed_commands: Vec<tpt_nova_agent_api::AgentCommand>,
    /// One-line status shown in the agent panel (model, waiting, applied, errors).
    fix_status: String,
}

impl App {
    /// Build the app with explicit telemetry/control paths (used by tests to
    /// keep the AI code-injection loop hermetic).
    fn new_with_paths(seed: u64, telemetry_path: PathBuf, control_path: String) -> Self {
        let mut world = World::new();

        // Cube entity.
        let cube = world.spawn();
        world.add_component(cube, Transform::from_translation(Vec3::new(0.0, 0.0, 0.0)));
        world.add_component(
            cube,
            Mesh {
                kind: MeshKind::Cube,
            },
        );
        world.add_component(cube, GlobalTransform::identity());

        // Camera entity, pulled back along +Z looking at the origin.
        let camera = world.spawn();
        world.add_component(
            camera,
            Transform::from_translation(Vec3::new(0.0, 0.0, 3.5)),
        );
        world.add_component(camera, Camera::default());
        world.add_component(camera, GlobalTransform::identity());

        // Splat entity: one ECS entity holding a whole Gaussian cloud. It exists
        // so the viewport's Highlight & Fix marquee can produce a *splat-subset*
        // selection (data-level, not just the entity) in the agent prompt.
        let splat = world.spawn();
        world.add_component(splat, Transform::default());
        world.add_component(splat, GlobalTransform::identity());
        world.add_component(splat, demo_splat_cloud());

        // Resources.
        world.add_resource(InputState::default());
        world.add_resource(default_action_map());
        world.add_resource(tpt_nova_ecs::rng::RngResource::new(seed));
        world.add_resource(TickResource { tick: 0 });

        // Build the deterministic schedule.
        let mut scheduler = Scheduler::new();
        let cube_e = cube;
        scheduler.add_system(move |w: &mut World| movement_system(w, cube_e));
        scheduler
            .add_system(move |w: &mut World| tpt_nova_ecs::scene_graph::propagate_transforms(w));

        let mut editor = EditorState::new();
        editor.add_asset("cube.glb", "mesh");
        editor.add_asset("park.splat", "splat");

        // PBR neural-material binding demo: register a "video" feed (MockProvider
        // by default, swap for a real Video LLM via `NeuralMaterialRegistry::
        // set_provider`) and bind it to the cube so its latest decoded frame can
        // drive the cube's surface each tick. The actual GPU texture upload/bind
        // lives in `tpt-nova-neural-materials` (`NeuralTexture` + `MaterialBinding`);
        // here we resolve the bound frame every tick to prove the link is live.
        let mut neural = NeuralMaterialRegistry::default();
        let _ = neural.register(
            MaterialPrompt::new("video", "ambient billboard", FeedSource::CaptureDevice(0))
                .with_resolution(8, 8),
        );
        let mut bindings = MaterialBindings::new();
        bindings.bind("video", cube);

        let (llm, fix_status) = match tpt_nova_agent_api::llm::client_from_env() {
            Ok(Some(client)) => {
                let status = format!("model: {}", client.name());
                log::info!("Highlight & Fix uses {status}");
                (Some(std::sync::Arc::from(client)), status)
            }
            Ok(None) => (
                None,
                "offline heuristic (set NOVA_LLM_PROVIDER for a model)".to_string(),
            ),
            Err(err) => {
                log::warn!("LLM disabled: {err}");
                (None, format!("LLM disabled: {err}"))
            }
        };

        let autosave_path = std::env::var("NOVA_AUTOSAVE").ok().map(PathBuf::from);

        let mut app = App {
            window: None,
            renderer: None,
            world,
            scheduler,
            emitter: TelemetryEmitter::new(
                FileSink::new(telemetry_path.clone()),
                TELEMETRY_INTERVAL,
            ),
            cube,
            camera,
            last_time: Instant::now(),
            accumulator: 0.0,
            control_mtime: None,
            telemetry_path,
            control_path,
            editor_enabled: true,
            editor,
            tool: ViewportTool::Gizmo,
            gizmo_mode: tpt_nova_editor::GizmoMode3D::Move,
            overlay: SelectionTool::new(),
            pointer: Vec2::ZERO,
            pointer_down: false,
            pointer_pressed: false,
            viewport_size: (1280, 720),
            gizmo_drag: None,
            last_fix: None,
            camera_distance: 3.5,
            fix_instruction: String::from("fix selection"),
            // Proposals are reviewed by default. Turning this off applies model output at once.
            propose_mode: true,
            pending_fix: None,
            neural,
            bindings,
            autosave_path,
            scrub_index: None,
            show_help: false,
            llm,
            fix_responses: None,
            proposed_commands: Vec::new(),
            fix_status,
        };
        if std::env::var("NOVA_RESTORE").is_ok() {
            app.restore_session();
        }
        app
    }

    fn new(seed: u64) -> Self {
        Self::new_with_paths(
            seed,
            PathBuf::from("nova-telemetry.json"),
            CONTROL_PATH.to_string(),
        )
    }
}

/// Given the current accumulator and the elapsed real time, return the number
/// of fixed simulation steps to run this frame plus the leftover accumulator.
///
/// A huge stall (e.g. a breakpoint hit or tab switch) is clamped to `0.25`s so a
/// single frame can never trigger an unbounded catch-up loop. Pulled out of
/// [`App::render_frame`] so the tick bookkeeping is unit-testable without a
/// window or GPU.
pub(crate) fn accumulate_fixed_steps(accumulator: f32, elapsed: f32, dt: f32) -> (f32, u32) {
    let mut acc = accumulator + elapsed.min(0.25);
    let mut steps = 0u32;
    while acc >= dt {
        acc -= dt;
        steps += 1;
    }
    (acc, steps)
}

/// Honour `--project-dir <path>` by changing the working directory before anything
/// reads or writes a relative path. The telemetry, control and autosave files all
/// live in the working directory, so this points a run at a project folder.
/// Find the value of `--project-dir` in a command line (the program name excluded).
/// The last occurrence wins. A flag with no value is an error.
#[cfg(not(target_arch = "wasm32"))]
fn project_dir_from_args<I>(args: I) -> Result<Option<String>, String>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    let mut dir = None;
    while let Some(arg) = args.next() {
        if arg == "--project-dir" {
            dir = Some(args.next().ok_or("--project-dir needs a path argument")?);
        }
    }
    Ok(dir)
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_project_dir_arg() -> anyhow::Result<()> {
    if let Some(dir) =
        project_dir_from_args(std::env::args().skip(1)).map_err(anyhow::Error::msg)?
    {
        std::env::set_current_dir(&dir)
            .map_err(|e| anyhow::anyhow!("cannot use --project-dir {dir}: {e}"))?;
        log::info!("project directory: {dir}");
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> anyhow::Result<()> {
    env_logger::init();
    apply_project_dir_arg()?;
    let seed = read_seed();
    log::info!("TPT Nova starting (seed=0x{seed:016X})");

    // Native: the caller owns the loop and blocks up to 16 ms for events, so an
    // idle editor does not redraw. The browser cannot block (see `web_start`).
    let event_loop = tpt_window::new_event_loop()?;
    let window = open_window(&event_loop)?;
    let renderer = Renderer::new(Arc::clone(&window))?;
    let mut rt = new_runtime(event_loop, window, renderer, seed, false);
    while rt.tick(Duration::from_millis(16)) {}
    Ok(())
}

// The browser starts the app through `web_start`; this stub only satisfies the bin.
#[cfg(target_arch = "wasm32")]
fn main() {}

fn read_seed() -> u64 {
    std::env::var("NOVA_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x1234_ABCD)
}

fn open_window(event_loop: &tpt_window::EventLoop) -> anyhow::Result<Arc<Window>> {
    Ok(Arc::new(
        WindowBuilder::new()
            .with_title("TPT Nova — Editor")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .build(event_loop)?,
    ))
}

/// One editor instance: the event loop, its queue and the app state.
struct Runtime {
    event_loop: tpt_window::EventLoop,
    queue: EventQueue,
    app: App,
    /// Render on every tick. The web build has no event-driven wake-up to
    /// render on, so it renders each animation frame; native renders only after
    /// events.
    render_every_tick: bool,
}

impl Runtime {
    /// One pass of the loop: pump window events, then render if needed. `wait`
    /// bounds how long the call may block for events (zero on the web). Returns
    /// `false` once the app asked to exit.
    fn tick(&mut self, wait: Duration) -> bool {
        let status = self
            .event_loop
            .step(&mut EventSink::new(&mut self.queue), wait);
        let mut redraw = self.render_every_tick;
        let mut exit = false;
        for ev in self.queue.drain() {
            if matches!(ev.event, WindowEvent::YieldPoint { .. }) {
                continue;
            }
            redraw = true;
            exit |= self.app.handle_window_event(ev.event);
        }
        if exit || status == PollStatus::Exit {
            return false;
        }
        if redraw {
            self.app.render_frame();
        }
        true
    }
}

/// Wires a window and renderer into a new app.
fn new_runtime(
    event_loop: tpt_window::EventLoop,
    window: Arc<Window>,
    renderer: Renderer,
    seed: u64,
    render_every_tick: bool,
) -> Runtime {
    let size = window.size();
    let mut app = App::new(seed);
    app.viewport_size = (size.width.max(1), size.height.max(1));
    app.window = Some(window);
    app.renderer = Some(renderer);
    app.last_time = Instant::now();
    log::info!("TPT Nova ready; window + renderer ready");
    Runtime {
        event_loop,
        queue: EventQueue::with_capacity(DEFAULT_CAPACITY),
        app,
        render_every_tick,
    }
}

/// Browser entry point, run once when the module loads. Setup is asynchronous
/// because the browser cannot block on the GPU; the frame loop then starts from
/// [`drive_with_animation_frames`].
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn web_start() {
    // Without this a Rust panic on wasm is only an opaque "unreachable" trap.
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&info.to_string()));
    }));
    wasm_bindgen_futures::spawn_local(async {
        if let Err(err) = web_boot().await {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!("{err:#}")));
        }
    });
}

#[cfg(target_arch = "wasm32")]
async fn web_boot() -> anyhow::Result<()> {
    let event_loop = tpt_window::new_event_loop()?;
    let window = open_window(&event_loop)?;
    let renderer = Renderer::new_async(Arc::clone(&window)).await?;
    let rt = new_runtime(event_loop, window, renderer, read_seed(), true);
    drive_with_animation_frames(rt);
    Ok(())
}

/// Calls `tick` once per animation frame. Returning from the callback is what
/// lets the browser run, so this never blocks.
#[cfg(target_arch = "wasm32")]
fn drive_with_animation_frames(mut rt: Runtime) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::closure::Closure;

    let slot: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
    let next = Rc::clone(&slot);
    let frame = Closure::<dyn FnMut()>::new(move || {
        // On exit we stop scheduling. The closure is not dropped from inside its
        // own call, which wasm-bindgen does not allow.
        if rt.tick(Duration::ZERO) {
            if let Some(cb) = next.borrow().as_ref() {
                request_animation_frame(cb);
            }
        }
    });
    request_animation_frame(&frame);
    *slot.borrow_mut() = Some(frame);
}

#[cfg(target_arch = "wasm32")]
fn request_animation_frame(cb: &wasm_bindgen::closure::Closure<dyn FnMut()>) {
    use wasm_bindgen::JsCast;
    web_sys::window()
        .expect("no global window")
        .request_animation_frame(cb.as_ref().unchecked_ref())
        .expect("requestAnimationFrame failed");
}

#[cfg(test)]
mod tests;
