//! Sprite data shared by every backend: the texture atlas, the sprite component,
//! CPU-side quad batching and the screen projection. No GPU types live here.
//!
//! The batching and atlas math are pure and unit-tested. The wgpu [`SpriteRenderer`]
//! and the tpt-prism backend both consume the batched vertex and index data.

use std::collections::HashMap;

use glam::{Mat4, Vec2};
use tpt_nova_ecs::component::Component;
use tpt_nova_ecs::transform::Transform;
use tpt_nova_ecs::World;

/// A single sprite vertex uploaded to the GPU.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Screen-space orthographic projection uniform.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteUniforms {
    pub view_proj: [[f32; 4]; 4],
}

/// A named rectangular region packed into a single atlas texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Maps region ids to pixel rectangles inside one texture, and converts them to
/// normalized UV coordinates.
#[derive(Debug, Clone)]
pub struct TextureAtlas {
    pub width: u32,
    pub height: u32,
    regions: HashMap<u32, AtlasRegion>,
}

impl TextureAtlas {
    pub fn new(width: u32, height: u32) -> Self {
        TextureAtlas {
            width: width.max(1),
            height: height.max(1),
            regions: HashMap::new(),
        }
    }

    /// Register (or replace) a region under `id`.
    pub fn insert(&mut self, id: u32, region: AtlasRegion) -> &mut Self {
        self.regions.insert(id, region);
        self
    }

    pub fn region(&self, id: u32) -> Option<AtlasRegion> {
        self.regions.get(&id).copied()
    }

    /// Return the `[u0, v0, u1, v1]` UV rectangle for a region id, or the whole
    /// texture if the id is unknown.
    pub fn uv(&self, id: u32) -> [f32; 4] {
        match self.regions.get(&id) {
            Some(r) => {
                let w = self.width as f32;
                let h = self.height as f32;
                [
                    r.x as f32 / w,
                    r.y as f32 / h,
                    (r.x + r.w) as f32 / w,
                    (r.y + r.h) as f32 / h,
                ]
            }
            None => [0.0, 0.0, 1.0, 1.0],
        }
    }
}

/// A 2D sprite component. Position comes from the entity's `Transform`; this
/// holds the visual parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    /// Atlas region id to sample.
    pub region: u32,
    /// Size in world/screen units.
    pub size: Vec2,
    /// RGBA tint multiplied with the texture.
    pub color: [f32; 4],
    /// Sort key; higher draws on top.
    pub z: f32,
}

impl Default for Sprite {
    fn default() -> Self {
        Sprite {
            region: 0,
            size: Vec2::splat(32.0),
            color: [1.0, 1.0, 1.0, 1.0],
            z: 0.0,
        }
    }
}

impl Component for Sprite {}

/// Push one sprite quad (centered on `center`) into the given buffers.
fn push_quad(
    verts: &mut Vec<SpriteVertex>,
    indices: &mut Vec<u16>,
    center: Vec2,
    sprite: &Sprite,
    atlas: &TextureAtlas,
) {
    let half = sprite.size * 0.5;
    let [u0, v0, u1, v1] = atlas.uv(sprite.region);
    let base = verts.len() as u16;

    // Corners: top-left, top-right, bottom-right, bottom-left (y-down).
    let tl = center + Vec2::new(-half.x, -half.y);
    let tr = center + Vec2::new(half.x, -half.y);
    let br = center + Vec2::new(half.x, half.y);
    let bl = center + Vec2::new(-half.x, half.y);

    verts.push(SpriteVertex {
        pos: tl.into(),
        uv: [u0, v0],
        color: sprite.color,
    });
    verts.push(SpriteVertex {
        pos: tr.into(),
        uv: [u1, v0],
        color: sprite.color,
    });
    verts.push(SpriteVertex {
        pos: br.into(),
        uv: [u1, v1],
        color: sprite.color,
    });
    verts.push(SpriteVertex {
        pos: bl.into(),
        uv: [u0, v1],
        color: sprite.color,
    });

    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Batch a list of positioned sprites into interleaved vertex + index buffers.
///
/// Sprites are drawn back-to-front by their `z` so overlapping alpha blends
/// correctly. All sprites are assumed to share one atlas -> one draw call.
pub fn batch_sprites(
    sprites: &[(Vec2, Sprite)],
    atlas: &TextureAtlas,
) -> (Vec<SpriteVertex>, Vec<u16>) {
    let mut ordered: Vec<&(Vec2, Sprite)> = sprites.iter().collect();
    ordered.sort_by(|a, b| {
        a.1.z
            .partial_cmp(&b.1.z)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut verts = Vec::with_capacity(ordered.len() * 4);
    let mut indices = Vec::with_capacity(ordered.len() * 6);
    for (center, sprite) in ordered {
        push_quad(&mut verts, &mut indices, *center, sprite, atlas);
    }
    (verts, indices)
}

/// Collect all `(Transform, Sprite)` entities into batchable sprite data,
/// using the transform's X/Y as the sprite center.
pub fn collect_world_sprites(world: &World) -> Vec<(Vec2, Sprite)> {
    world
        .query_2::<Transform, Sprite>()
        .into_iter()
        .map(|(_, t, s)| (Vec2::new(t.translation.x, t.translation.y), *s))
        .collect()
}

/// A y-down orthographic projection mapping `(0,0)`..(w,h) pixels to clip space.
pub fn screen_ortho(width: f32, height: f32) -> Mat4 {
    Mat4::orthographic_rh(0.0, width.max(1.0), height.max(1.0), 0.0, -1.0, 1.0)
}
