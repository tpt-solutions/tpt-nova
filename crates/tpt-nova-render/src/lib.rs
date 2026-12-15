//! GPU rendering for TPT Nova.
//!
//! Two backends share one ECS-facing model. The `wgpu-backend` feature (on by
//! default) builds the full wgpu renderer. The `prism-backend` feature builds a
//! cube renderer on `tpt-prism`, which has no wgpu in its dependency tree.
//!
//! Each frame the renderer reads entity transforms and camera state from the ECS
//! and draws them. The ECS stays free of all GPU types.

use tpt_nova_ecs::transform::{Camera, GlobalTransform};
use tpt_nova_ecs::Mat4;

/// Background clear color in linear RGB. The renderer reads the first
/// `ClearColor` in the world. Without one it uses the engine default.
/// `tpt-nova-scene-graph` emits one from a scene's background.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClearColor(pub [f32; 3]);

impl tpt_nova_ecs::Component for ClearColor {}

/// Engine default clear color (linear RGB), used when the world has no `ClearColor`.
pub const DEFAULT_CLEAR: [f32; 3] = [0.05, 0.07, 0.1];

mod geometry;

#[cfg(all(feature = "prism-backend", not(target_os = "macos")))]
mod prism_backend;
#[cfg(all(feature = "prism-backend", not(target_os = "macos")))]
pub use prism_backend::PrismRenderer;

#[cfg(feature = "wgpu-backend")]
pub(crate) use geometry::{build_cube, Vertex};

#[cfg(feature = "wgpu-backend")]
mod wgpu_backend;

#[cfg(feature = "wgpu-backend")]
pub use wgpu_backend::{clear_color, Renderer};
#[cfg(feature = "wgpu-backend")]
pub(crate) use wgpu_backend::{Uniforms, DEPTH_FORMAT, SHADER};

#[cfg(feature = "wgpu-backend")]
pub mod offscreen;
#[cfg(feature = "wgpu-backend")]
pub mod pbr;
#[cfg(feature = "wgpu-backend")]
pub mod post;
#[cfg(feature = "wgpu-backend")]
pub mod sprite;
#[cfg(feature = "wgpu-backend")]
pub mod ui;
#[cfg(feature = "wgpu-backend")]
pub use offscreen::{Frame, OffscreenRenderer, OFFSCREEN_FORMAT};
#[cfg(feature = "wgpu-backend")]
pub use pbr::PbrRenderer;
#[cfg(feature = "wgpu-backend")]
pub use post::{
    BloomSettings, Effect as PostEffect, PostProcessChain, PostProcessPass, ToneMapping,
};
mod sprite_data;
#[cfg(feature = "wgpu-backend")]
pub use sprite::SpriteRenderer;
pub use sprite_data::{
    batch_sprites, collect_world_sprites, screen_ortho, AtlasRegion, Sprite, SpriteVertex,
    TextureAtlas,
};
#[cfg(feature = "wgpu-backend")]
pub use ui::{build_ui_vertices, UiOverlay};

/// Re-export of the wgpu version this crate is built against, so downstream
/// crates (scene graph, appfront hosts, PWA shells) use the same `Device`,
/// `Queue`, and texture types without pinning their own wgpu.
#[cfg(feature = "wgpu-backend")]
pub use wgpu;

/// Build the view-projection matrix for a camera at `gt` with `aspect`.
///
/// Pure (no GPU): `proj * view` where `view = gt⁻¹`. Kept separate from
/// [`Renderer::render`] so the camera math is unit-testable.
pub(crate) fn compute_view_proj(cam: &Camera, gt: &GlobalTransform, aspect: f32) -> Mat4 {
    let mut proj = *cam;
    proj.aspect = aspect;
    let view = gt.0.inverse();
    proj.perspective() * view
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_nova_ecs::transform::{Camera, GlobalTransform};
    use tpt_nova_ecs::Vec3;

    #[test]
    fn identity_camera_view_proj_equals_perspective() {
        let cam = Camera {
            aspect: 1.6,
            ..Default::default()
        };
        let expected = cam.perspective();
        let vp = compute_view_proj(&Camera::default(), &GlobalTransform::identity(), 1.6);
        assert!(
            vp.abs_diff_eq(expected, 1e-5),
            "identity camera view_proj must equal its perspective projection"
        );
    }

    #[test]
    fn camera_translation_offsets_view() {
        // A camera translated +5 on Z should produce a different view_proj than
        // one at the origin, and the world origin should land behind it (negative
        // view-space z, i.e. in front of a camera looking down -Z).
        let at_origin = compute_view_proj(&Camera::default(), &GlobalTransform::identity(), 1.0);
        let mut gt = GlobalTransform::identity();
        gt.0 = Mat4::from_translation(Vec3::new(0.0, 0.0, 5.0));
        let moved = compute_view_proj(&Camera::default(), &gt, 1.0);

        assert!(
            !at_origin.abs_diff_eq(moved, 1e-5),
            "view should change with camera pose"
        );

        // The view matrix is the camera transform's inverse, so the world origin
        // lands at view-space z = -5 (directly in front of a camera at +5 on Z,
        // which looks down -Z). Check the view portion directly.
        let view = gt.0.inverse();
        assert!(
            (view.w_axis.z + 5.0).abs() < 1e-4,
            "origin should sit 5 units in front of the +5 camera, got {}",
            view.w_axis.z
        );
    }
}
