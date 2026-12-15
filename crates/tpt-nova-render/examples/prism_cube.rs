//! Opens a window and draws a grid of spinning cubes with the tpt-prism backend.
//!
//! Needs a GPU with DX12 (Windows) or Vulkan (Linux).
//!
//! Run with:
//! `cargo run -p tpt-nova-render --example prism_cube --no-default-features --features prism-backend -- [frames]`

use std::sync::Arc;
use std::time::Duration;

use glam::Vec2;
use tpt_nova_ecs::transform::{Camera, GlobalTransform, Mesh, Transform};
use tpt_nova_ecs::world::World;
use tpt_nova_ecs::{Entity, Light, Mat4, Quat, Vec3};
use tpt_nova_render::{AtlasRegion, PrismRenderer, Sprite, TextureAtlas};
use tpt_window::{EventQueue, EventSink, LogicalSize, PollStatus, WindowBuilder};

const WIDTH: f64 = 800.0;
const HEIGHT: f64 = 600.0;

fn main() -> anyhow::Result<()> {
    let frames: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(600);

    let mut event_loop = tpt_window::new_event_loop()?;
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("tpt-nova: prism cube")
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
            .build(&event_loop)?,
    );
    let mut renderer = PrismRenderer::new(Arc::clone(&window))?;

    // One 64 x 64 atlas: a white square with an orange border, so tint and alpha show.
    const ATLAS: u32 = 64;
    let mut texels = vec![0u8; (ATLAS * ATLAS * 4) as usize];
    for y in 0..ATLAS {
        for x in 0..ATLAS {
            let edge = x < 4 || y < 4 || x >= ATLAS - 4 || y >= ATLAS - 4;
            let rgba: [u8; 4] = if edge {
                [255, 140, 0, 255]
            } else {
                [255, 255, 255, 200]
            };
            let i = ((y * ATLAS + x) * 4) as usize;
            texels[i..i + 4].copy_from_slice(&rgba);
        }
    }
    let mut atlas = TextureAtlas::new(ATLAS, ATLAS);
    atlas.insert(
        0,
        AtlasRegion {
            x: 0,
            y: 0,
            w: ATLAS,
            h: ATLAS,
        },
    );
    renderer.set_sprite_atlas(atlas, &texels)?;

    let mut world = World::new();
    // One directional light from the upper left, so the cube shading comes from the ECS.
    let sun = world.spawn();
    world.add_component(sun, Light::directional());
    let to_light = Vec3::new(-0.5, 0.8, 0.5).normalize();
    world.add_component(
        sun,
        GlobalTransform(Mat4::from_quat(Quat::from_rotation_arc(Vec3::Z, to_light))),
    );

    let badge = world.spawn();
    world.add_component(
        badge,
        Transform::from_translation(Vec3::new(WIDTH as f32 - 80.0, 80.0, 0.0)),
    );
    world.add_component(
        badge,
        Sprite {
            region: 0,
            size: Vec2::new(96.0, 96.0),
            color: [0.4, 0.9, 1.0, 0.9],
            z: 1.0,
        },
    );

    let camera = world.spawn();
    world.add_component(
        camera,
        Camera {
            aspect: (WIDTH / HEIGHT) as f32,
            ..Camera::default()
        },
    );
    world.add_component(
        camera,
        GlobalTransform(Mat4::from_translation(Vec3::new(0.0, 2.5, 9.0))),
    );

    // A 5 x 3 grid of cubes, each with its own spin phase.
    let mut cubes: Vec<(Entity, Vec3)> = Vec::new();
    for x in -2..=2 {
        for z in -1..=1 {
            let position = Vec3::new(x as f32 * 1.6, 0.0, z as f32 * 1.6);
            let entity = world.spawn();
            world.add_component(entity, Mesh::default());
            world.add_component(entity, GlobalTransform(Mat4::from_translation(position)));
            cubes.push((entity, position));
        }
    }

    let mut queue = EventQueue::with_capacity(256);
    let mut drawn = 0u32;
    while drawn < frames {
        let status = event_loop.step(&mut EventSink::new(&mut queue), Duration::ZERO);
        for _ in queue.drain() {}
        if status == PollStatus::Exit {
            break;
        }

        let time = drawn as f32 * 0.02;
        for (i, (entity, position)) in cubes.iter().enumerate() {
            let spin = Mat4::from_rotation_y(time + i as f32 * 0.3);
            if let Some(gt) = world.get_component_mut::<GlobalTransform>(*entity) {
                gt.0 = Mat4::from_translation(*position) * spin;
            }
        }

        renderer.render(&world)?;
        drawn += 1;
    }
    println!("rendered {drawn} frames");
    Ok(())
}
