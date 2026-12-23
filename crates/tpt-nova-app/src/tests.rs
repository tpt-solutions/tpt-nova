use super::*;
use tpt_nova_ecs::scheduler::Scheduler;
use tpt_nova_ecs::transform::{GlobalTransform, Mesh, Transform};
use tpt_nova_ecs::{Quat, World};
use tpt_nova_input::{default_action_map, ActionMap, InputState};
use tpt_nova_ui::DrawList;

// ---- App shell init (headless, no window/GPU) -------------------------

#[test]
fn app_new_builds_expected_world() {
    // `App::new` only builds the world/scheduler; it never opens a window or
    // initializes the renderer, so it is safe under CI with no display.
    let app = App::new(0xCAFE);

    assert_eq!(app.world.entity_count(), 3);
    assert!(app.world.has_component::<Transform>(app.cube));
    assert!(app.world.has_component::<Mesh>(app.cube));
    assert!(app.world.has_component::<Camera>(app.camera));
    assert!(app.world.has_component::<GlobalTransform>(app.cube));
    // The demo splat cloud entity is present for splat-aware Highlight & Fix.
    assert_eq!(app.world.query_1::<SplatCloud>().len(), 1);

    // Resources the systems rely on must be present.
    assert!(app.world.has_resource::<InputState>());
    assert!(app.world.has_resource::<ActionMap>());
    assert!(app.world.has_resource::<tpt_nova_ecs::rng::RngResource>());
    assert!(app.world.has_resource::<TickResource>());

    // The seed flows into the RNG resource.
    let seed = app
        .world
        .resource::<tpt_nova_ecs::rng::RngResource>()
        .unwrap()
        .seed;
    assert_eq!(seed, 0xCAFE);
}

#[test]
fn fixed_timestep_accumulates_steps() {
    let dt = FIXED_DT;
    // Exactly one step fits; accumulator is fully consumed.
    let (acc, steps) = accumulate_fixed_steps(0.0, dt, dt);
    assert_eq!(steps, 1);
    assert!((acc).abs() < 1e-6);

    // Two steps fit into one frame of 2*dt.
    let (acc, steps) = accumulate_fixed_steps(0.0, dt * 2.0, dt);
    assert_eq!(steps, 2);
    assert!((acc).abs() < 1e-6);

    // A large stall is clamped to 0.25s, yielding a bounded step count.
    // At 60 Hz, 0.25 s is exactly 15 fixed steps.
    let (acc, steps) = accumulate_fixed_steps(0.0, 100.0, dt);
    assert_eq!(steps, 15);
    assert!(acc.abs() < dt);

    // A carry-over accumulator plus a small frame still advances correctly.
    let (acc, steps) = accumulate_fixed_steps(dt * 0.5, dt * 0.75, dt);
    assert_eq!(steps, 1);
    assert!((acc - dt * 0.25).abs() < 1e-6);
}

// ---- Gameplay logic ---------------------------------------------------

#[test]
fn movement_system_rotates_cube_from_active_action() {
    let mut world = World::new();
    let cube = world.spawn();
    world.add_component(cube, Transform::default());

    world.add_resource(InputState::default());
    world.add_resource(default_action_map());

    // Hold "move_left": expected to nudge the cube's rotation.
    world
        .resource_mut::<InputState>()
        .unwrap()
        .keys
        .insert(tpt_nova_input::KeyCode::A);

    let before = world.get_component::<Transform>(cube).unwrap().rotation;
    movement_system(&mut world, cube);
    let after = world.get_component::<Transform>(cube).unwrap().rotation;

    assert_ne!(before, after);
    // A pure local spin rotated the cube away from its identity orientation.
    assert_eq!(before, Quat::IDENTITY);
    assert_ne!(after, Quat::IDENTITY);
    // The resulting orientation is still a valid unit quaternion.
    assert!((after.length() - 1.0).abs() < 1e-6);
}

#[test]
fn movement_system_is_noop_without_active_action() {
    let mut world = World::new();
    let cube = world.spawn();
    world.add_component(cube, Transform::from_rotation(Quat::from_rotation_y(0.5)));

    world.add_resource(InputState::default());
    world.add_resource(default_action_map());

    let before = world.get_component::<Transform>(cube).unwrap().rotation;
    movement_system(&mut world, cube);
    let after = world.get_component::<Transform>(cube).unwrap().rotation;
    assert_eq!(before, after);
}

#[test]
fn scheduler_step_advances_tick_resource() {
    let mut world = World::new();
    world.add_resource(TickResource { tick: 0 });

    let mut scheduler = Scheduler::new();
    scheduler.add_system(|w: &mut World| {
        w.resource_mut::<TickResource>().unwrap().tick += 1;
    });

    for _ in 0..5 {
        scheduler.run(&mut world);
    }
    assert_eq!(world.resource::<TickResource>().unwrap().tick, 5);
}

// ---- AI code-injection loop (regression harness) ----------------------

#[test]
fn ai_control_loop_hot_applies_rotation_and_is_idempotent() {
    // End-to-end: an external agent writes `nova-control.json` -> the engine
    // reads telemetry -> mutates the control file -> the engine hot-applies
    // it next tick -> the world reflects the change (no restart).
    let dir = std::env::temp_dir();
    let control = dir.join("nova_control_loop_test.json");
    let telemetry = dir.join("nova_telemetry_loop_test.json");
    let _ = std::fs::remove_file(&control);
    let _ = std::fs::remove_file(&telemetry);

    let mut app = App::new_with_paths(1, telemetry.clone(), control.to_string_lossy().to_string());

    // No control file yet -> cube stays at identity rotation.
    app.step();
    let before = app
        .world
        .get_component::<Transform>(app.cube)
        .unwrap()
        .rotation;
    assert_eq!(before, Quat::IDENTITY);

    // External agent writes a control file asking for a specific rotation.
    let want = Quat::from_euler(EulerRot::XYZ, 0.3, 0.6, 0.9);
    std::fs::write(
        &control,
        serde_json::json!({ "set_rotation": { "x": 0.3, "y": 0.6, "z": 0.9 } }).to_string(),
    )
    .unwrap();
    // Give the filesystem a moment so the mtime definitely advances.
    std::thread::sleep(Duration::from_millis(20));

    app.step();
    let applied = app
        .world
        .get_component::<Transform>(app.cube)
        .unwrap()
        .rotation;
    assert!(
        (applied - want).length() < 1e-4,
        "rotation should be hot-applied: {applied:?} vs {want:?}"
    );

    // Stepping again without rewriting the control file must NOT re-apply
    // (the loop is idempotent between writes), guarding against resets.
    app.step();
    let still = app
        .world
        .get_component::<Transform>(app.cube)
        .unwrap()
        .rotation;
    assert!(
        (still - want).length() < 1e-4,
        "should remain stable when control is unchanged"
    );

    // A new control file with a different rotation replaces the old one.
    let want2 = Quat::from_euler(EulerRot::XYZ, -0.5, 0.0, 0.0);
    std::fs::write(
        &control,
        serde_json::json!({ "set_rotation": { "x": -0.5, "y": 0.0, "z": 0.0 } }).to_string(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(20));
    app.step();
    let applied2 = app
        .world
        .get_component::<Transform>(app.cube)
        .unwrap()
        .rotation;
    assert!(
        (applied2 - want2).length() < 1e-4,
        "rotation should re-hot-apply on a new write"
    );

    let _ = std::fs::remove_file(&control);
    let _ = std::fs::remove_file(&telemetry);
}

#[test]
fn telemetry_loop_emits_world_state_across_ticks() {
    // The engine must emit a parseable telemetry frame (what the AI agent
    // reads) after enough deterministic ticks.
    let dir = std::env::temp_dir();
    let telemetry = dir.join("nova_telemetry_emit_test.json");
    let control = dir.join("nova_control_emit_test.json");
    let _ = std::fs::remove_file(&telemetry);

    let mut app = App::new_with_paths(7, telemetry.clone(), control.to_string_lossy().to_string());
    // Run enough ticks to cross the telemetry emission interval (30 ticks).
    for _ in 0..(TELEMETRY_INTERVAL + 1) {
        app.step();
    }
    let text = std::fs::read_to_string(&telemetry).expect("telemetry file written");
    let frame: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(frame["schema_version"], 1);
    assert_eq!(frame["seed"], 7);
    // The cube (and camera) must appear in the emitted entity dump.
    let entities = frame["entities"].as_array().unwrap();
    assert!(entities.len() >= 2, "expected cube + camera entities");
    assert!(entities
        .iter()
        .any(|e| e["components"].get("Mesh").is_some()));
    assert!(entities
        .iter()
        .any(|e| e["components"].get("Camera").is_some()));

    let _ = std::fs::remove_file(&telemetry);
}

// ---- Editor wiring (headless: builds a DrawList without a GPU) --------

#[test]
fn editor_ui_builds_nonempty_draw_list() {
    let mut app = App::new(0xBEEF);
    app.viewport_size = (1280, 720);
    let draw: DrawList = app.build_editor_ui();
    // Toolbar + hierarchy + inspector + asset panels each emit primitives.
    assert!(!draw.is_empty(), "editor must produce drawable primitives");
}

#[test]
fn editor_layout_excludes_panels_from_viewport() {
    let l = editor_layout((1280, 720));
    // The corner of the hierarchy panel is over a panel, not the viewport.
    assert!(l.over_panel(Vec2::new(20.0, 60.0)));
    // The center of the viewport region is not over any panel.
    let center = (l.viewport.min + l.viewport.max) * 0.5;
    assert!(!l.over_panel(center), "viewport center must be interactive");
}

#[test]
fn toggle_keys_change_editor_state() {
    let mut app = App::new(0x5A);

    let before = app.editor_enabled;
    app.handle_key(KeyCode::E);
    assert_ne!(app.editor_enabled, before);

    let m0 = app.gizmo_mode;
    app.handle_key(KeyCode::G);
    assert_ne!(app.gizmo_mode, m0);

    let t0 = app.tool;
    app.handle_key(KeyCode::H);
    assert_ne!(app.tool, t0);

    let p0 = app.editor.playing;
    app.handle_key(KeyCode::P);
    assert_ne!(app.editor.playing, p0);
}

#[test]
fn gizmo_drag_is_undoable() {
    // A 3D gizmo drag must land in the undo history and be reversible.
    let mut app = App::new(0xCAFE);
    app.viewport_size = (1280, 720);

    let before = app
        .world
        .get_component::<Transform>(app.cube)
        .copied()
        .unwrap();
    app.editor.select(app.cube);
    // Begin a drag from the viewport center, then move 100px right.
    app.gizmo_drag = Some((Vec2::new(640.0, 360.0), app.cube, before));
    app.pointer = Vec2::new(740.0, 360.0);
    app.render_frame();

    let after = app
        .world
        .get_component::<Transform>(app.cube)
        .copied()
        .unwrap();
    assert!(
        (after.translation.x - before.translation.x).abs() > 1e-3,
        "drag should move the cube along x"
    );

    // Release records the drag into history.
    app.on_pointer_release();
    assert!(app.editor.history.can_undo());

    // Undo restores the exact pre-drag pose.
    app.editor.history.undo(&mut app.world);
    let restored = app
        .world
        .get_component::<Transform>(app.cube)
        .copied()
        .unwrap();
    assert!((restored.translation.x - before.translation.x).abs() < 1e-4);
}

#[test]
fn scroll_wheel_dollies_camera() {
    // The mouse wheel must drive viewport zoom via `camera_distance`.
    let mut app = App::new(1);
    app.viewport_size = (1280, 720);
    let d0 = app.camera_distance;
    if let Some(input) = app.world.resource_mut::<InputState>() {
        input.scroll = 2.0;
    }
    app.render_frame();
    assert!(
        app.camera_distance < d0,
        "positive scroll should dolly the camera closer"
    );
}

#[test]
fn asset_browser_selection_spawns_on_viewport_click() {
    // Selecting an asset in the browser and clicking the viewport must
    // actually spawn an entity (makes `selected_asset` do something).
    let mut app = App::new(2);
    app.viewport_size = (1280, 720);
    app.editor.selected_asset = Some("cube.glb".to_string());
    let before = app.world.entity_count();

    app.pointer = Vec2::new(640.0, 400.0);
    app.pointer_down = true;
    app.pointer_pressed = true;
    app.on_pointer_press();

    assert_eq!(
        app.world.entity_count(),
        before + 1,
        "clicking with a selected asset should spawn an entity"
    );
    assert!(app.editor.selected.is_some());
}

// ---- Innovative differentiator features -------------------------------

/// Drive a Highlight & Fix marquee drag over the cube at screen center.
fn highlight_flow(app: &mut App) {
    app.tool = ViewportTool::Highlight;
    app.viewport_size = (1280, 720);
    // Resolve camera/entity world transforms as the running scheduler would.
    tpt_nova_ecs::scene_graph::propagate_transforms(&mut app.world);
    app.pointer = Vec2::new(640.0, 360.0);
    app.on_pointer_press(); // begin the marquee at the cube's projected center
    app.pointer = Vec2::new(740.0, 420.0);
    app.on_pointer_release(); // drag + build the fix request
}

#[test]
fn neural_material_binding_resolves_live_frame() {
    // The PBR binding contract: a material id is bound to the cube, and each
    // tick the registry produces a live frame the renderer can upload.
    let mut app = App::new(0x1234_5678);
    app.step();
    let bound = app.bindings.bindings_for(app.cube);
    assert_eq!(bound.len(), 1, "cube should have one neural binding");
    let frame = app.neural.latest(&bound[0].material_id);
    assert!(frame.is_some(), "bound material must produce a live frame");
}

#[test]
fn telemetry_ring_captures_recent_frames() {
    // The time-travel scrubber must accumulate recent emitted frames.
    let mut app = App::new(0x7AC0);
    for _ in 0..(TELEMETRY_INTERVAL + 1) {
        app.step();
    }
    assert!(
        !app.editor.telemetry_ring.is_empty(),
        "ring buffer should hold emitted telemetry frames"
    );
}

#[test]
fn highlight_fix_records_agent_action() {
    // A completed Highlight & Fix request is logged to the explainability
    // panel (with its prompt as rationale) when not in propose mode.
    let mut app = App::new(0xF11);
    app.propose_mode = false;
    highlight_flow(&mut app);
    assert!(app.last_fix.is_some(), "fix request should be built");
    assert_eq!(app.editor.action_log.len(), 1, "action should be logged");
    assert!(app
        .editor
        .action_log
        .last()
        .unwrap()
        .rationale
        .as_deref()
        .unwrap()
        .contains("FIX REQUEST"));
}

#[test]
fn highlight_fix_prompt_includes_splat_subset_selection() {
    // A marquee over the demo splat cloud must contribute the selected
    // Gaussian ranges to the fix prompt, not just the entity id.
    let mut app = App::new(0x5A17);
    app.propose_mode = false;
    highlight_flow(&mut app);
    let prompt = &app.last_fix.as_ref().expect("fix request").prompt;
    assert!(prompt.contains("Splat selections:"), "prompt: {prompt}");
    assert!(prompt.contains("splat entity"), "prompt: {prompt}");
    assert!(prompt.contains("splats in"), "prompt: {prompt}");
}

#[test]
fn propose_mode_holds_pending_fix_without_applying() {
    // In propose mode the fix is held for human vetting: a ghost preview is
    // shown (pending_fix set) and nothing is applied or logged yet.
    let mut app = App::new(0x9ACE);
    app.propose_mode = true;
    highlight_flow(&mut app);
    assert!(
        app.pending_fix.is_some(),
        "fix should be pending accept/reject"
    );
    assert!(
        app.last_fix.is_none(),
        "fix must not auto-apply in propose mode"
    );
    assert!(
        app.editor.action_log.is_empty(),
        "no action logged until accepted"
    );
}

#[test]
fn project_dir_flag_is_parsed() {
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        project_dir_from_args(args(&["--project-dir", "games/demo"])),
        Ok(Some("games/demo".to_string()))
    );
    // The last occurrence wins.
    assert_eq!(
        project_dir_from_args(args(&["--project-dir", "a", "--project-dir", "b"])),
        Ok(Some("b".to_string()))
    );
    // Absent flag means no change to the working directory.
    assert_eq!(project_dir_from_args(args(&["--other"])), Ok(None));
    // A flag without a value is reported, not silently ignored.
    assert!(project_dir_from_args(args(&["--project-dir"])).is_err());
}

fn fix_request_moving(app: &App, instruction: &str) -> tpt_nova_overlay::AiFixRequest {
    tpt_nova_overlay::AiFixRequest {
        region: [0.4, 0.4, 0.1, 0.1],
        entity_ids: vec![format!("{}", app.cube)],
        instruction: instruction.to_string(),
        prompt: format!(
            "FIX REQUEST\nEntities in region: {}\nInstruction: {instruction}",
            app.cube
        ),
    }
}

fn cube_y(app: &App) -> f32 {
    app.world
        .get_component::<Transform>(app.cube)
        .map(|t| t.translation.y)
        .unwrap()
}

#[test]
fn highlight_fix_proposal_waits_for_accept_then_undoes() {
    let mut app = App::new(1);
    app.llm = None; // hermetic: never call a model from a test
    let start_y = cube_y(&app);
    assert!(app.propose_mode, "review is the default");

    let req = fix_request_moving(&app, "move up");
    app.start_fix(req);
    assert_eq!(
        app.proposed_commands.len(),
        1,
        "the heuristic proposes one move"
    );
    assert_eq!(cube_y(&app), start_y, "nothing changes before Accept");

    let commands = std::mem::take(&mut app.proposed_commands);
    app.apply_proposed(commands, "move up".into());
    assert!(
        (cube_y(&app) - (start_y + 1.0)).abs() < 1e-4,
        "Accept applies the move"
    );

    app.editor.history.undo(&mut app.world);
    assert!(
        (cube_y(&app) - start_y).abs() < 1e-4,
        "Undo reverts an accepted fix"
    );
}

#[test]
fn rejected_proposal_changes_nothing() {
    let mut app = App::new(1);
    app.llm = None;
    let start_y = cube_y(&app);
    app.start_fix(fix_request_moving(&app, "move up"));
    assert!(!app.proposed_commands.is_empty());
    app.reject_fix();
    assert!(app.proposed_commands.is_empty());
    assert!(app.pending_fix.is_none());
    assert_eq!(cube_y(&app), start_y);
}

#[test]
fn turning_review_off_applies_at_once() {
    let mut app = App::new(1);
    app.llm = None;
    app.propose_mode = false;
    let start_y = cube_y(&app);
    app.start_fix(fix_request_moving(&app, "move up"));
    assert!((cube_y(&app) - (start_y + 1.0)).abs() < 1e-4);
    assert!(app.proposed_commands.is_empty());
}
