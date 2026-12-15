//! Startup benchmark: the same cube scene on the wgpu backend or the tpt-prism backend.
//!
//! Prints one line of timings to stdout and exits after `frames` frames (default 1):
//! `backend=<name> init_ms=<window + renderer> first_frame_ms=<first render>`.
//!
//! Run with the wgpu backend (default features):
//! `cargo run --release -p tpt-nova-render --example cube_bench -- 1`
//! or with the tpt-prism backend:
//! `cargo run --release -p tpt-nova-render --example cube_bench --no-default-features --features prism-backend -- 1`

#[cfg(any(feature = "wgpu-backend", feature = "prism-backend"))]
fn main() -> anyhow::Result<()> {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use tpt_nova_ecs::transform::{Camera, GlobalTransform, Mesh};
    use tpt_nova_ecs::world::World;
    use tpt_nova_ecs::{Mat4, Vec3};
    use tpt_window::{EventQueue, EventSink, LogicalSize, PollStatus, WindowBuilder};

    #[cfg(not(feature = "wgpu-backend"))]
    use tpt_nova_render::PrismRenderer as Backend;
    #[cfg(feature = "wgpu-backend")]
    use tpt_nova_render::Renderer as Backend;

    #[cfg(feature = "wgpu-backend")]
    const NAME: &str = "wgpu";
    #[cfg(not(feature = "wgpu-backend"))]
    const NAME: &str = "prism";

    const WIDTH: f64 = 800.0;
    const HEIGHT: f64 = 600.0;

    let frames: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);

    let started = Instant::now();
    let mut event_loop = tpt_window::new_event_loop()?;
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("tpt-nova: cube bench")
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
            .build(&event_loop)?,
    );
    let mut renderer = Backend::new(Arc::clone(&window))?;
    let init = started.elapsed();

    let mut world = World::new();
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
    for x in -2..=2 {
        for z in -1..=1 {
            let entity = world.spawn();
            world.add_component(entity, Mesh::default());
            world.add_component(
                entity,
                GlobalTransform(Mat4::from_translation(Vec3::new(
                    x as f32 * 1.6,
                    0.0,
                    z as f32 * 1.6,
                ))),
            );
        }
    }

    let mut queue = EventQueue::with_capacity(256);
    let mut first_frame: Option<Duration> = None;
    let mut drawn = 0u32;
    while drawn < frames {
        let status = event_loop.step(&mut EventSink::new(&mut queue), Duration::ZERO);
        for _ in queue.drain() {}
        if status == PollStatus::Exit {
            break;
        }
        renderer.render(&world)?;
        drawn += 1;
        if first_frame.is_none() {
            first_frame = Some(started.elapsed());
        }
    }

    let first = first_frame.unwrap_or_default();
    println!(
        "backend={NAME} init_ms={:.1} first_frame_ms={:.1}",
        init.as_secs_f64() * 1000.0,
        first.as_secs_f64() * 1000.0
    );
    Ok(())
}

#[cfg(not(any(feature = "wgpu-backend", feature = "prism-backend")))]
fn main() {
    eprintln!("enable the wgpu-backend or prism-backend feature");
}
