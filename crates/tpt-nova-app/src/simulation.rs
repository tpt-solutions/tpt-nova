//! Simulation stepping, neural-feed pumping, telemetry emission and the demo mover.

use super::*;
use crate::control::apply_control;

impl App {
    pub(crate) fn step(&mut self) {
        // External control override (hot-apply without restart).
        apply_control(
            &mut self.world,
            self.cube,
            &mut self.control_mtime,
            &self.control_path,
        );

        self.scheduler.run(&mut self.world);

        self.pump_neural_and_emit();
    }

    /// A "paused" simulation step for play-in-editor: still hot-applies external
    /// control and keeps transforms propagated (so gizmo edits show) but does not
    /// run gameplay systems.
    pub(crate) fn step_paused(&mut self) {
        apply_control(
            &mut self.world,
            self.cube,
            &mut self.control_mtime,
            &self.control_path,
        );
        tpt_nova_ecs::scene_graph::propagate_transforms(&mut self.world);
        self.pump_neural_and_emit();
    }

    /// Advance the neural-material feeds and emit telemetry (also capturing the
    /// emitted frame into the editor's time-travel ring buffer).
    pub(crate) fn pump_neural_and_emit(&mut self) {
        // Poll the live video-LLM feeds so the bound material's latest frame
        // stays current; a renderer would upload this onto the cube's PBR
        // material via `MaterialBinding::latest_frame` + `NeuralTexture`.
        self.neural.update();

        let tick = {
            let t = self.world.resource_mut::<TickResource>().unwrap();
            t.tick += 1;
            t.tick
        };
        let seed = self
            .world
            .resource::<tpt_nova_ecs::rng::RngResource>()
            .map(|r| r.seed)
            .unwrap_or(0);

        // Capture every emitted frame into the ring buffer for the scrubber.
        if self
            .emitter
            .maybe_emit(&self.world, tick, seed)
            .unwrap_or(false)
        {
            if let Ok(json) =
                serde_json::to_string(&tpt_nova_telemetry::dump_world(&self.world, tick, seed))
            {
                self.editor.telemetry_ring.push(json);
            }
        }

        // Periodic autosave (opt-in via NOVA_AUTOSAVE env) of the in-memory world.
        if let Some(path) = &self.autosave_path {
            if tick % AUTOSAVE_INTERVAL == 0 {
                if let Err(e) = tpt_nova_scene::save_to_file(&self.world, path) {
                    log::warn!("autosave failed: {e}");
                }
            }
        }
    }
}

pub(crate) fn movement_system(world: &mut World, cube: Entity) {
    let input = match world.resource::<InputState>() {
        Some(i) => i,
        None => return,
    };
    let actions = match world.resource::<ActionMap>() {
        Some(a) => a,
        None => return,
    };

    let speed = 1.5_f32 * FIXED_DT; // radians per fixed step
    let mut dy = 0.0_f32;
    let mut dx = 0.0_f32;
    if actions.is_active(input, "move_left") {
        dy += speed;
    }
    if actions.is_active(input, "move_right") {
        dy -= speed;
    }
    if actions.is_active(input, "spin_up") {
        dx += speed;
    }
    if actions.is_active(input, "spin_down") {
        dx -= speed;
    }

    if dx != 0.0 || dy != 0.0 {
        if let Some(t) = world.get_component_mut::<Transform>(cube) {
            let add = Quat::from_euler(EulerRot::XYZ, dx, dy, 0.0);
            t.rotation = add * t.rotation;
        }
    }
}
