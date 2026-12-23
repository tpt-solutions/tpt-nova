//! 2D starter. A dynamic ball falls onto a fixed ground box under the 2D physics step.
//!
//! Copy this crate as the start of a 2D game. Edit [`build_scene`] to add content and
//! [`run`] to change how the simulation advances. The test checks the ball comes to
//! rest on the ground and that two runs match exactly.

use tpt_nova_ecs::transform::Transform;
use tpt_nova_ecs::{Entity, Vec3, World};
use tpt_nova_physics::components::{Collider2D, ColliderShape, RigidBody2D};
use tpt_nova_physics::{step_physics, PhysicsWorld};

/// Fixed simulation step, matching the engine's 60 Hz tick.
pub const DT: f32 = 1.0 / 60.0;

/// Top surface of the ground box, in world units.
pub const GROUND_TOP: f32 = 0.5;

/// Build the starter scene: a fixed ground box and a dynamic ball above it.
/// Returns the world and the ball entity.
pub fn build_scene() -> (World, Entity) {
    let mut world = World::new();
    // Default gravity is (0, -9.81) world units per second squared.
    world.add_resource(PhysicsWorld::default());

    // Ground: a fixed box whose top face sits at y = GROUND_TOP.
    let ground = world.spawn();
    world.add_component(
        ground,
        Transform::from_translation(Vec3::new(0.0, 0.0, 0.0)),
    );
    world.add_component(ground, RigidBody2D::fixed());
    world.add_component(
        ground,
        Collider2D::new(ColliderShape::Cuboid {
            half_x: 5.0,
            half_y: GROUND_TOP,
        }),
    );

    // Ball: a dynamic circle that starts 4 units above the ground.
    let ball = world.spawn();
    world.add_component(ball, Transform::from_translation(Vec3::new(0.0, 4.0, 0.0)));
    world.add_component(ball, RigidBody2D::dynamic());
    world.add_component(ball, Collider2D::new(ColliderShape::Ball { radius: 0.5 }));

    (world, ball)
}

/// Advance the simulation by `steps` fixed ticks.
pub fn run(world: &mut World, steps: u32) {
    for _ in 0..steps {
        step_physics(world, DT);
    }
}

/// Height of an entity's origin, read from its transform.
pub fn height(world: &World, entity: Entity) -> f32 {
    world
        .get_component::<Transform>(entity)
        .map(|t| t.translation.y)
        .unwrap_or(f32::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ball_falls_and_comes_to_rest_on_the_ground() {
        let (mut world, ball) = build_scene();
        run(&mut world, 600); // 10 simulated seconds
        let y = height(&world, ball);
        // Resting on the ground: the ball's centre sits one radius above the ground top.
        assert!(
            (y - (GROUND_TOP + 0.5)).abs() < 0.05,
            "ball should rest on the ground, got y = {y}"
        );
    }

    #[test]
    fn two_runs_are_identical() {
        let (mut a, ball_a) = build_scene();
        let (mut b, ball_b) = build_scene();
        run(&mut a, 240);
        run(&mut b, 240);
        assert_eq!(height(&a, ball_a).to_bits(), height(&b, ball_b).to_bits());
    }
}
