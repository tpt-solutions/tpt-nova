//! Session restore: reload the last autosaved world.

use super::*;

impl App {
    /// Reload the most recently autosaved world (opt-in via the `NOVA_RESTORE`
    /// env var) in place, re-binding the cube/camera and rebuilding the
    /// scheduler. No-op (with a warning) if no autosave exists or it is missing
    /// the cube/camera entities. Tests never enable `NOVA_RESTORE`, so the
    /// hermetic seeded world is preserved.
    pub(crate) fn restore_session(&mut self) {
        let Some(path) = self.autosave_path.clone() else {
            return;
        };
        if !path.exists() {
            return;
        }
        let Ok(world) = tpt_nova_scene::load_from_file(&path) else {
            log::warn!("session restore failed to load {}", path.display());
            return;
        };
        let seed = self
            .world
            .resource::<tpt_nova_ecs::rng::RngResource>()
            .map(|r| r.seed)
            .unwrap_or(0);
        let mut world = world;
        world.add_resource(InputState::default());
        world.add_resource(default_action_map());
        world.add_resource(tpt_nova_ecs::rng::RngResource::new(seed));
        world.add_resource(TickResource { tick: 0 });

        let cube = world.query_1::<Mesh>().into_iter().next().map(|(e, _)| e);
        let camera = world.query_1::<Camera>().into_iter().next().map(|(e, _)| e);
        let (cube, camera) = match (cube, camera) {
            (Some(c), Some(cam)) => (c, cam),
            _ => {
                log::warn!("autosave missing cube/camera; ignoring restore");
                return;
            }
        };
        let mut scheduler = Scheduler::new();
        scheduler.add_system(move |w: &mut World| movement_system(w, cube));
        scheduler
            .add_system(move |w: &mut World| tpt_nova_ecs::scene_graph::propagate_transforms(w));

        self.world = world;
        self.scheduler = scheduler;
        self.cube = cube;
        self.camera = camera;
        log::info!("restored session from {}", path.display());
    }
}
