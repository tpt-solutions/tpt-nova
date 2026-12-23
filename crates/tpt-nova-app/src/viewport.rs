//! Viewport: camera matrices, picking, the splat marquee and the 3D frame render.

use super::*;

impl App {
    /// Compute the camera view-projection (and its inverse + forward) for the
    /// current world, matching what [`tpt_nova_render`] uses so gizmo math lines up
    /// with the rendered scene. Returns `None` when there is no camera.
    pub(crate) fn camera_matrices(&self) -> Option<(Mat4, Mat4, Vec3)> {
        let aspect = self.viewport_size.0 as f32 / self.viewport_size.1.max(1) as f32;
        self.world
            .query_2::<Camera, GlobalTransform>()
            .into_iter()
            .next()
            .map(|(_e, cam, gt)| {
                let mut proj = *cam;
                proj.aspect = aspect;
                let view = gt.0.inverse();
                let vp = proj.perspective() * view;
                let forward = gt.0.transform_vector3(Vec3::NEG_Z).normalize();
                (vp, vp.inverse(), forward)
            })
    }

    /// Prompt lines describing the splat subset inside a Highlight & Fix marquee.
    ///
    /// A splat cloud is a single ECS entity made of thousands of Gaussians, so the
    /// entity-level pick (`tpt-nova-overlay`) is not actionable on its own. This
    /// runs the crate-level screen-rect selection over every [`SplatCloud`] and
    /// returns a compact index-range description (via
    /// `SplatSelection::prompt_entry`) that the agent can act on — e.g. "crop /
    /// clean these splats" — which is what closes the splat-aware Highlight & Fix
    /// loop in the viewport.
    pub(crate) fn splat_selection_notes(&self, view_proj: Mat4, region: ScreenRect) -> Vec<String> {
        let mut notes = Vec::new();
        for (entity, cloud, gt) in self.world.query_2::<SplatCloud, GlobalTransform>() {
            let sel = cloud.select_in_screen_rect(gt.0, view_proj, self.viewport_size, region);
            if !sel.is_empty() {
                notes.push(sel.prompt_entry(&entity.to_string()));
            }
        }
        notes
    }

    /// Pick the entity whose projected center is nearest the window pointer
    /// (within `radius` pixels), used for click-to-select in the viewport.
    pub(crate) fn pick_entity(&self, vp: Mat4, radius: f32) -> Option<Entity> {
        let mut best: Option<(f32, Entity)> = None;
        for (e, _t, gt) in self
            .world
            .query_2::<Transform, GlobalTransform>()
            .into_iter()
        {
            if let Some((sx, sy)) = project_to_screen(gt.translation(), vp, self.viewport_size) {
                let d = ((sx as f32 - self.pointer.x).powi(2)
                    + (sy as f32 - self.pointer.y).powi(2))
                .sqrt();
                if d <= radius && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                    best = Some((d, e));
                }
            }
        }
        best.map(|(_, e)| e)
    }

    pub(crate) fn render_frame(&mut self) {
        // Fixed-timestep accumulation.
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f32();
        self.last_time = now;

        let (accumulator, steps) = accumulate_fixed_steps(self.accumulator, elapsed, FIXED_DT);
        self.accumulator = accumulator;

        // While editing with the sim paused, keep transforms fresh but skip
        // gameplay. Otherwise run the full deterministic schedule.
        let simulate = !(self.editor_enabled && !self.editor.playing);
        for _ in 0..steps {
            if simulate {
                self.step();
            } else {
                self.step_paused();
            }
        }

        // Viewport zoom: the mouse wheel dollies the editor camera toward/away
        // from the origin. `scroll` is accumulated per-frame by `InputState` and
        // cleared by `end_frame` below, so read it before then.
        if let Some(input) = self.world.resource::<InputState>() {
            let scroll = input.scroll;
            if scroll != 0.0 {
                self.camera_distance = (self.camera_distance - scroll * 0.5).clamp(1.0, 50.0);
            }
        }
        if let Some(cam_t) = self.world.get_component_mut::<Transform>(self.camera) {
            cam_t.translation.z = self.camera_distance;
        }
        // Re-propagate so the gizmo's camera matrices reflect the new distance.
        tpt_nova_ecs::scene_graph::propagate_transforms(&mut self.world);

        // Continuous gizmo drag: apply the live delta every frame the button is
        // held over the selection.
        if let Some((start, entity, _before)) = self.gizmo_drag {
            if let Some((_vp, inv_vp, forward)) = self.camera_matrices() {
                let size = self.viewport_size;
                tpt_nova_editor::apply_gizmo_3d(
                    &mut self.world,
                    entity,
                    self.gizmo_mode,
                    inv_vp,
                    (size.0 as f32, size.1 as f32),
                    forward,
                    start,
                    self.pointer,
                    0.0,
                );
            }
        }

        // Build the editor draw list and composite it over the 3D scene.
        let draw = if self.editor_enabled {
            self.build_editor_ui()
        } else {
            DrawList::new()
        };

        if let Some(renderer) = self.renderer.as_mut() {
            // Paint bound neural-material feeds onto in-scene surfaces when a
            // `MaterialBinding` exists for an entity; otherwise the plain
            // pipeline is used per-entity inside `render_with_neural`.
            if let Err(e) =
                renderer.render_with_neural(&self.world, &draw, &self.bindings, &self.neural)
            {
                log::error!("render error: {e}");
            }
        }

        // Per-frame input deltas + the one-frame press edge.
        if let Some(input) = self.world.resource_mut::<InputState>() {
            input.end_frame();
        }
        self.pointer_pressed = false;
    }
}
