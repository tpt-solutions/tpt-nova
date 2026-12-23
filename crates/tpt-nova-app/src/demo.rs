//! Demo content: the splat cloud shown in the default scene.

use super::*;

/// A deterministic 4×4×4 demo Gaussian cloud centered on the origin.
///
/// Small enough to stay in memory and project into the viewport's default
/// framing, while still having many splats so a marquee selects a *subset*
/// rather than all-or-nothing.
pub(crate) fn demo_splat_cloud() -> SplatCloud {
    let mut splats = Vec::with_capacity(64);
    for x in 0..4 {
        for y in 0..4 {
            for z in 0..4 {
                let p = |v: u32| (v as f32 - 1.5) * 0.22;
                splats.push(Splat {
                    position: [p(x), p(y), p(z)],
                    scale: [0.06; 3],
                    rotation: [1.0, 0.0, 0.0, 0.0],
                    color: [0.9, 0.55, 0.35, 1.0],
                    opacity: 0.85,
                });
            }
        }
    }
    SplatCloud::new(splats)
}
