//! tpt-prism backend (the `prism-backend` feature): draws the scene's cubes and
//! sprites on tpt-prism, with no wgpu in the build.
//!
//! Limits of this port:
//! - Cubes and sprites only. There is no UI overlay, PBR, post-processing or neural
//!   pipeline on this backend.
//! - Cubes use Lambert shading from the world's directional [`Light`], with a single
//!   shadow map from that light (1024², orthographic). Full PBR is not ported.
//! - At most [`MAX_CUBES`] cubes and [`MAX_SPRITES`] sprites per frame. Extra items
//!   are not drawn.
//! - One sprite atlas, set once with [`PrismRenderer::set_sprite_atlas`]. Its width
//!   must be a multiple of 64 texels (DX12 row pitch).
//! - DX12 on Windows; Vulkan on other platforms (SPIR-V from `shaders/compiled`).
//!   The macOS Metal backend cannot draw yet.

use std::rc::Rc;
use std::sync::Arc;

use tpt_nova_ecs::transform::{Camera, GlobalTransform, Mesh, MeshKind};
use tpt_nova_ecs::world::World;
use tpt_nova_ecs::{Light, LightKind, Mat4, Vec3};

use tpt_prism::command::{CommandBuffer, CommandEncoder, ImageUsage, IndexType};
use tpt_prism::image::memory::{upload, StorageBuffer};
use tpt_prism::image::uniform::UniformBuffer;
use tpt_prism::image::{Format, Sampler, SubresourceRange, Texture, TextureDesc};
use tpt_prism::pipeline::bindings::{
    BindGroup, BindGroupLayout, BindingEntry, BindingResource, BindingType,
};
use tpt_prism::pipeline::{
    with_render_pass, AttachmentDesc, BlendState, ColorBlendState, CompareOp, DepthStencilState,
    GraphicsPipelineDesc, LoadOp, RasterizationState, RenderPassDesc, Scissor, StoreOp,
    VertexAttribute, VertexBinding, VertexFormat, VertexInputState, Viewport,
};
use tpt_prism::surface::{PresentMode, Surface, Swapchain, SwapchainDesc, WindowHandle};
use tpt_prism_gpu::shaders::{
    LIT_CUBE_FRAGMENT, LIT_CUBE_VERTEX, SHADOW_FRAGMENT, SHADOW_VERTEX, SPRITE_FRAGMENT,
    SPRITE_VERTEX,
};
use tpt_window::Window;

use crate::geometry::build_cube;
use crate::sprite_data::{batch_sprites, collect_world_sprites, screen_ortho, TextureAtlas};
use crate::{compute_view_proj, ClearColor, DEFAULT_CLEAR};

/// Cubes drawn per frame. Each has its own uniform buffer and bind group, created
/// once at startup.
pub const MAX_CUBES: usize = 256;

/// Sprites drawn per frame. Their vertex and index buffers are sized for this many
/// at startup.
pub const MAX_SPRITES: usize = 4096;

/// Memory block the backend suballocates from.
const MEMORY_BYTES: u64 = 64 << 20;

/// Index count of one cube (6 faces, 2 triangles each).
const INDEX_COUNT: u32 = 36;

/// Bytes per cube vertex: position (3 floats) and uv (2 floats).
const CUBE_VERTEX_STRIDE: u32 = 20;

/// Bytes per sprite vertex: position (2 floats), uv (2 floats) and tint (4 floats).
const SPRITE_VERTEX_STRIDE: u32 = 32;

/// Bytes per cube uniform: the view-projection matrix, the model matrix, the light's
/// view-projection, the direction to the light and the light colour (see `Camera` in
/// lit_cube.hlsl).
const CUBE_UNIFORM_BYTES: u64 = 224;

/// Side of the square shadow map, in texels.
const SHADOW_SIZE: u32 = 1024;

/// Direction towards the light used when the world has no directional [`Light`],
/// and its colour times intensity. This is the look the cube had before lights.
const DEFAULT_TO_LIGHT: [f32; 3] = [0.5, 0.8, 0.6];
const DEFAULT_LIGHT_RGB: [f32; 3] = [0.8, 0.8, 0.8];

/// Half-width of the shadow frustum when the world has no directional [`Light`].
const DEFAULT_SHADOW_EXTENT: f32 = 10.0;

/// The light the scene is shaded with: direction towards the light, colour times
/// intensity, and the light's view-projection for the shadow map.
struct SceneLight {
    to_light: [f32; 3],
    rgb: [f32; 3],
    view_proj: Mat4,
}

/// Orthographic light view-projection covering `±extent` around the origin, seen
/// from the direction `to_light`. Includes the Vulkan clip correction.
fn light_view_proj(to_light: Vec3, extent: f32) -> Mat4 {
    let eye = to_light * extent;
    // Keep the up vector from being parallel to the light direction.
    let up = if to_light.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let view = Mat4::look_at_rh(eye, Vec3::ZERO, up);
    let proj = Mat4::orthographic_rh(-extent, extent, -extent, extent, 0.1, 2.0 * extent);
    clip_y_flip() * proj * view
}

/// The first directional light in `world`. Falls back to the default light when
/// there is none.
fn scene_light(world: &World) -> SceneLight {
    let found = world
        .query_2::<Light, GlobalTransform>()
        .into_iter()
        .find(|(_, light, _)| light.kind == LightKind::Directional)
        .map(|(_, light, gt)| {
            let (_, rot, _) = gt.0.to_scale_rotation_translation();
            let to_light = -light.direction(rot);
            let rgb = light.color * light.intensity;
            SceneLight {
                to_light: to_light.to_array(),
                rgb: rgb.to_array(),
                view_proj: light_view_proj(to_light, light.shadow_extent),
            }
        });
    found.unwrap_or_else(|| {
        let to_light = Vec3::from(DEFAULT_TO_LIGHT).normalize();
        SceneLight {
            to_light: to_light.to_array(),
            rgb: DEFAULT_LIGHT_RGB,
            view_proj: light_view_proj(to_light, DEFAULT_SHADOW_EXTENT),
        }
    })
}

/// Bytes of the sprite projection uniform.
const SPRITE_UNIFORM_BYTES: u64 = 64;

#[cfg(windows)]
type Device = tpt_prism_gpu::dx12::Dx12Device;
#[cfg(windows)]
type Memory = tpt_prism_gpu::dx12::Dx12Memory;
#[cfg(windows)]
type Backend = tpt_prism_gpu::dx12::Dx12Swapchain;

#[cfg(not(windows))]
type Device = tpt_prism_gpu::vulkan::Device;
#[cfg(not(windows))]
type Memory = tpt_prism_gpu::vulkan::VulkanMemory;
#[cfg(not(windows))]
type Backend = tpt_prism_gpu::vulkan::VulkanSwapchain;

/// True when the backend is Vulkan. Set from the same cfg as the backend aliases.
#[cfg(windows)]
const VULKAN_BACKEND: bool = false;
#[cfg(not(windows))]
const VULKAN_BACKEND: bool = true;

/// Clip-space correction. Vulkan's clip space has +Y pointing down, while the
/// engine's projections (and DX12's clip space) have +Y up. On Vulkan this flips Y
/// so the image matches DX12; on DX12 it is the identity.
fn clip_y_flip() -> Mat4 {
    if VULKAN_BACKEND {
        Mat4::from_scale(tpt_nova_ecs::Vec3::new(1.0, -1.0, 1.0))
    } else {
        Mat4::IDENTITY
    }
}

/// Turns a tpt-prism error into an `anyhow` error. Most of its error types only
/// implement `Debug`.
fn prism<E: std::fmt::Debug>(err: E) -> anyhow::Error {
    anyhow::anyhow!("{err:?}")
}

/// Rounds `n` up to a multiple of `align`.
fn round_up(n: usize, align: u64) -> u64 {
    (n as u64).next_multiple_of(align)
}

/// Six faces of the cube as interleaved position and uv bytes.
fn cube_vertex_bytes() -> Vec<u8> {
    let (vertices, _) = build_cube();
    vertices
        .iter()
        .flat_map(|v| v.position.into_iter().chain(v.uv))
        .flat_map(f32::to_ne_bytes)
        .collect()
}

/// Index bytes for [`build_cube`]'s 36 indices.
fn cube_index_bytes() -> Vec<u8> {
    let (_, indices) = build_cube();
    indices.iter().flat_map(|i| i.to_ne_bytes()).collect()
}

/// A full-screen render pass: one BGRA8 colour target and a D32 depth buffer,
/// cleared to `clear`.
fn pass_desc(clear: [f32; 4]) -> RenderPassDesc {
    RenderPassDesc {
        color_attachments: vec![AttachmentDesc {
            format: Format::Bgra8Unorm,
            load_op: LoadOp::Clear,
            store_op: StoreOp::Store,
        }],
        clear_color: clear,
        depth_attachment: Some(AttachmentDesc {
            format: Format::Depth32Float,
            load_op: LoadOp::Clear,
            store_op: StoreOp::DontCare,
        }),
        clear_depth: 1.0,
        ..Default::default()
    }
}

/// The viewport and scissor for a target of `extent`.
fn viewport_and_scissor(extent: (u32, u32)) -> (Viewport, Scissor) {
    (
        Viewport {
            x: 0.0,
            y: 0.0,
            width: extent.0 as f32,
            height: extent.1 as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        },
        Scissor {
            x: 0,
            y: 0,
            width: extent.0,
            height: extent.1,
        },
    )
}

/// A depth-only pass that writes the shadow map and keeps it for sampling.
fn shadow_pass_desc() -> RenderPassDesc {
    RenderPassDesc {
        color_attachments: Vec::new(),
        clear_color: [0.0; 4],
        depth_attachment: Some(AttachmentDesc {
            format: Format::Depth32Float,
            load_op: LoadOp::Clear,
            store_op: StoreOp::Store,
        }),
        clear_depth: 1.0,
        ..Default::default()
    }
}

/// The shadow pipeline: cube geometry, depth only, camera layout at set 0.
fn shadow_pipeline_desc(layout_camera: &BindGroupLayout) -> GraphicsPipelineDesc {
    let (viewport, scissor) = viewport_and_scissor((SHADOW_SIZE, SHADOW_SIZE));
    GraphicsPipelineDesc {
        vertex_shader: SHADOW_VERTEX,
        fragment_shader: SHADOW_FRAGMENT,
        vertex_input: cube_vertex_input(),
        rasterization: RasterizationState::default(),
        depth_stencil: Some(DepthStencilState {
            depth_test: true,
            depth_write: true,
            depth_compare: CompareOp::Less,
            stencil: None,
        }),
        color_blend: ColorBlendState {
            blend: BlendState::Disabled,
        },
        viewport,
        scissor,
        subpass: 0,
        bind_group_layouts: vec![layout_camera.clone()],
    }
}

/// Vertex input of a cube: position at location 0, uv at location 1.
fn cube_vertex_input() -> VertexInputState {
    VertexInputState {
        bindings: vec![VertexBinding {
            binding: 0,
            stride: CUBE_VERTEX_STRIDE,
        }],
        attributes: vec![
            VertexAttribute {
                location: 0,
                binding: 0,
                format: VertexFormat::Float32x3,
                offset: 0,
            },
            VertexAttribute {
                location: 1,
                binding: 0,
                format: VertexFormat::Float32x2,
                offset: 12,
            },
        ],
    }
}

/// The lit cube pipeline for a target of `extent`. Camera layout at set 0, the
/// shadow map at set 1.
fn cube_pipeline_desc(
    extent: (u32, u32),
    layout_camera: &BindGroupLayout,
    layout_texture: &BindGroupLayout,
) -> GraphicsPipelineDesc {
    let (viewport, scissor) = viewport_and_scissor(extent);
    GraphicsPipelineDesc {
        vertex_shader: LIT_CUBE_VERTEX,
        fragment_shader: LIT_CUBE_FRAGMENT,
        vertex_input: cube_vertex_input(),
        rasterization: RasterizationState::default(),
        depth_stencil: Some(DepthStencilState {
            depth_test: true,
            depth_write: true,
            depth_compare: CompareOp::Less,
            stencil: None,
        }),
        color_blend: ColorBlendState {
            blend: BlendState::Disabled,
        },
        viewport,
        scissor,
        subpass: 0,
        bind_group_layouts: vec![layout_camera.clone(), layout_texture.clone()],
    }
}

/// The sprite pipeline: alpha-blended quads over the scene, with depth testing off
/// so they draw on top. Camera layout at set 0, atlas at set 1.
fn sprite_pipeline_desc(
    extent: (u32, u32),
    layout_camera: &BindGroupLayout,
    layout_texture: &BindGroupLayout,
) -> GraphicsPipelineDesc {
    let (viewport, scissor) = viewport_and_scissor(extent);
    GraphicsPipelineDesc {
        vertex_shader: SPRITE_VERTEX,
        fragment_shader: SPRITE_FRAGMENT,
        vertex_input: VertexInputState {
            bindings: vec![VertexBinding {
                binding: 0,
                stride: SPRITE_VERTEX_STRIDE,
            }],
            attributes: vec![
                VertexAttribute {
                    location: 0,
                    binding: 0,
                    format: VertexFormat::Float32x2,
                    offset: 0,
                },
                VertexAttribute {
                    location: 1,
                    binding: 0,
                    format: VertexFormat::Float32x2,
                    offset: 8,
                },
                VertexAttribute {
                    location: 2,
                    binding: 0,
                    format: VertexFormat::Float32x4,
                    offset: 16,
                },
            ],
        },
        rasterization: RasterizationState::default(),
        depth_stencil: Some(DepthStencilState {
            depth_test: false,
            depth_write: false,
            depth_compare: CompareOp::Always,
            stencil: None,
        }),
        color_blend: ColorBlendState {
            blend: BlendState::SourceOver,
        },
        viewport,
        scissor,
        subpass: 0,
        bind_group_layouts: vec![layout_camera.clone(), layout_texture.clone()],
    }
}

/// One cube's uniform buffer and the bind group that exposes it at set 0.
struct CubeSlot {
    uniform: UniformBuffer,
    group: BindGroup<'static>,
}

/// The sprite atlas: the texture and the region table that maps ids to uv rectangles.
struct Atlas {
    texture: Texture,
    regions: TextureAtlas,
}

/// Renders the world's cubes and sprites on tpt-prism. Built with
/// [`PrismRenderer::new`].
pub struct PrismRenderer {
    // Fields are declared so that GPU objects drop before the window they came from.
    swapchain: Swapchain,
    device: Rc<Device>,
    memory: Memory,
    size: (u32, u32),
    cube_vertices: StorageBuffer,
    cube_indices: StorageBuffer,
    sprite_vertices: StorageBuffer,
    sprite_indices: StorageBuffer,
    sprite_uniform: UniformBuffer,
    sprite_group: BindGroup<'static>,
    atlas: Option<Atlas>,
    shadow_map: Texture,
    layout_camera: BindGroupLayout,
    layout_texture: BindGroupLayout,
    slots: Vec<CubeSlot>,
    overflow_warned: bool,
    window: Arc<Window>,
}

impl PrismRenderer {
    /// Opens the tpt-prism device and swapchain for `window` and uploads the cube
    /// geometry, the per-cube uniform buffers and the sprite buffers.
    ///
    /// # Errors
    /// Fails if the window has no usable native handle, the device or swapchain
    /// cannot be created, or an upload is rejected.
    pub fn new(window: Arc<Window>) -> anyhow::Result<Self> {
        let handle = WindowHandle::from_raw(
            window.raw_window_handle().map_err(prism)?,
            window.raw_display_handle().map_err(prism)?,
        )
        .map_err(prism)?;
        let size = window.size();
        let extent = (size.width.max(1), size.height.max(1));

        let surface = Surface::new(handle).map_err(prism)?;
        let device = Device::new(handle, MEMORY_BYTES).map_err(prism)?;
        let mut memory = device.memory();
        let desc = SwapchainDesc {
            width: extent.0,
            height: extent.1,
            present_mode: PresentMode::VSync,
        };
        let backend = Backend::new(device.clone(), desc).map_err(prism)?;
        let swapchain = Swapchain::new(surface, Box::new(backend), desc).map_err(prism)?;

        // Cube geometry.
        let vertex_data = cube_vertex_bytes();
        let cube_vertices = StorageBuffer::new(&mut memory, round_up(vertex_data.len(), 256), 256)
            .map_err(prism)?;
        upload(&mut memory, &cube_vertices, 0, &vertex_data).map_err(prism)?;
        device.register_buffer(&cube_vertices).map_err(prism)?;

        let index_data = cube_index_bytes();
        let cube_indices =
            StorageBuffer::new(&mut memory, round_up(index_data.len(), 256), 256).map_err(prism)?;
        upload(&mut memory, &cube_indices, 0, &index_data).map_err(prism)?;
        device.register_buffer(&cube_indices).map_err(prism)?;

        // Sprite buffers, sized for the largest batch; rewritten each frame.
        let sprite_vertices = StorageBuffer::new(
            &mut memory,
            round_up(MAX_SPRITES * 4 * SPRITE_VERTEX_STRIDE as usize, 256),
            256,
        )
        .map_err(prism)?;
        device.register_buffer(&sprite_vertices).map_err(prism)?;
        let sprite_indices =
            StorageBuffer::new(&mut memory, round_up(MAX_SPRITES * 6 * 2, 256), 256)
                .map_err(prism)?;
        device.register_buffer(&sprite_indices).map_err(prism)?;

        // Layouts.
        let layout_camera = BindGroupLayout::new(vec![BindingEntry {
            binding: 0,
            ty: BindingType::UniformBuffer,
        }])
        .map_err(prism)?;
        let layout_texture = BindGroupLayout::new(vec![
            BindingEntry {
                binding: 1,
                ty: BindingType::SampledTexture,
            },
            BindingEntry {
                binding: 2,
                ty: BindingType::Sampler,
            },
        ])
        .map_err(prism)?;

        // Shadow map: depth written by the shadow pass, sampled by the cube pass.
        let shadow_desc = TextureDesc {
            width: SHADOW_SIZE,
            height: SHADOW_SIZE,
            array_layers: 1,
            mip_levels: 1,
            format: Format::Depth32Float,
        };
        // Vulkan drivers can need more storage than the texel count for depth images.
        let shadow_bytes = device.texture_bytes(&shadow_desc).map_err(prism)?;
        let shadow_map =
            Texture::new_with_bytes(&mut memory, shadow_desc, shadow_bytes).map_err(prism)?;
        device.register_texture(&shadow_map).map_err(prism)?;

        // Per-cube camera slots.
        let mut slots = Vec::with_capacity(MAX_CUBES);
        for _ in 0..MAX_CUBES {
            let uniform = UniformBuffer::new(&mut memory, CUBE_UNIFORM_BYTES).map_err(prism)?;
            device.register_buffer(uniform.buffer()).map_err(prism)?;
            let group: BindGroup<'static> = BindGroup::new(
                &layout_camera,
                vec![(
                    0,
                    BindingResource::UniformBuffer(uniform.buffer().allocation()),
                )],
            )
            .map_err(prism)?;
            device
                .register_bind_group(&group, &layout_camera)
                .map_err(prism)?;
            slots.push(CubeSlot { uniform, group });
        }

        // Sprite projection.
        let sprite_uniform =
            UniformBuffer::new(&mut memory, SPRITE_UNIFORM_BYTES).map_err(prism)?;
        device
            .register_buffer(sprite_uniform.buffer())
            .map_err(prism)?;
        let sprite_group: BindGroup<'static> = BindGroup::new(
            &layout_camera,
            vec![(
                0,
                BindingResource::UniformBuffer(sprite_uniform.buffer().allocation()),
            )],
        )
        .map_err(prism)?;
        device
            .register_bind_group(&sprite_group, &layout_camera)
            .map_err(prism)?;

        Ok(Self {
            swapchain,
            device,
            memory,
            size: extent,
            cube_vertices,
            cube_indices,
            sprite_vertices,
            sprite_indices,
            sprite_uniform,
            sprite_group,
            atlas: None,
            shadow_map,
            layout_camera,
            layout_texture,
            slots,
            overflow_warned: false,
            window,
        })
    }

    /// Sets the sprite atlas: `rgba` is the texture's RGBA8 texels, row by row, and
    /// `regions` maps sprite region ids to uv rectangles. Call once; each call adds
    /// texture memory that is not reclaimed.
    ///
    /// # Errors
    /// Fails if `rgba` does not match the atlas size, the width is not a multiple of
    /// 64 texels, or an upload is rejected.
    pub fn set_sprite_atlas(&mut self, regions: TextureAtlas, rgba: &[u8]) -> anyhow::Result<()> {
        let (width, height) = (regions.width, regions.height);
        anyhow::ensure!(
            rgba.len() == width as usize * height as usize * 4,
            "atlas texels must be {width} x {height} RGBA8"
        );
        anyhow::ensure!(
            width % 64 == 0,
            "atlas width must be a multiple of 64 texels"
        );
        let texture = Texture::new(
            &mut self.memory,
            TextureDesc {
                width,
                height,
                array_layers: 1,
                mip_levels: 1,
                format: Format::Rgba8Unorm,
            },
        )
        .map_err(prism)?;
        let staging =
            StorageBuffer::new(&mut self.memory, round_up(rgba.len(), 512), 512).map_err(prism)?;
        upload(&mut self.memory, &staging, 0, rgba).map_err(prism)?;
        self.device.register_buffer(&staging).map_err(prism)?;
        self.device.register_texture(&texture).map_err(prism)?;
        self.device
            .upload_texture(&texture, &staging)
            .map_err(prism)?;
        self.atlas = Some(Atlas { texture, regions });
        Ok(())
    }

    /// The window this renderer draws into.
    pub fn window(&self) -> &Window {
        &self.window
    }

    /// The window's current inner size.
    pub fn size(&self) -> tpt_window::PhysicalSize<u32> {
        self.window.size()
    }

    /// Recreates the swapchain at a new size. Zero sizes are ignored.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let desc = SwapchainDesc {
            width,
            height,
            present_mode: PresentMode::VSync,
        };
        match self.swapchain.recreate(desc) {
            Ok(()) => self.size = (width, height),
            Err(err) => log::warn!("swapchain recreate failed: {err:?}"),
        }
    }

    /// Draws every cube and, once an atlas is set, every sprite in `world`, from the
    /// first camera's point of view.
    ///
    /// # Errors
    /// Fails if the swapchain or the tpt-prism device reports an error for this
    /// frame.
    pub fn render(&mut self, world: &World) -> anyhow::Result<()> {
        let aspect = self.size.0 as f32 / self.size.1.max(1) as f32;
        let view_proj = world
            .query_2::<Camera, GlobalTransform>()
            .into_iter()
            .next()
            .map(|(_, cam, gt)| clip_y_flip() * compute_view_proj(cam, gt, aspect))
            .unwrap_or(Mat4::IDENTITY);

        let models: Vec<Mat4> = world
            .query_2::<Mesh, GlobalTransform>()
            .into_iter()
            .filter(|(_, mesh, _)| mesh.kind == MeshKind::Cube)
            .map(|(_, _, gt)| gt.0)
            .collect();
        let cube_count = models.len().min(MAX_CUBES);
        if models.len() > MAX_CUBES && !self.overflow_warned {
            log::warn!(
                "prism backend draws {MAX_CUBES} cubes; {} more are skipped",
                models.len() - MAX_CUBES
            );
            self.overflow_warned = true;
        }

        // Sprite batch, built before acquiring the frame.
        let (sprite_vertices, sprite_indices) = match &self.atlas {
            Some(atlas) => {
                let mut sprites = collect_world_sprites(world);
                if sprites.len() > MAX_SPRITES {
                    log::warn!(
                        "prism backend draws {MAX_SPRITES} sprites; {} more are skipped",
                        sprites.len() - MAX_SPRITES
                    );
                    sprites.truncate(MAX_SPRITES);
                }
                batch_sprites(&sprites, &atlas.regions)
            }
            None => (Vec::new(), Vec::new()),
        };
        let sprite_count = sprite_indices.len() as u32;

        let clear = clear_rgba(world);
        let light = scene_light(world);
        let extent = self.size;
        let ortho =
            (clip_y_flip() * screen_ortho(extent.0 as f32, extent.1 as f32)).to_cols_array();

        // Destructure so the swapchain frame and the other fields borrow separately.
        let Self {
            swapchain,
            device,
            memory,
            cube_vertices,
            cube_indices,
            sprite_vertices: sprite_vertex_buffer,
            sprite_indices: sprite_index_buffer,
            sprite_uniform,
            sprite_group,
            atlas,
            shadow_map,
            layout_camera,
            layout_texture,
            slots,
            ..
        } = self;

        // Acquire first: it waits for the previous frame, so the uniform and batch
        // buffers are free to rewrite below.
        let frame = swapchain.acquire_next_image().map_err(prism)?;
        for (slot, model) in slots.iter().zip(&models).take(cube_count) {
            // Layout matches `Camera` in lit_cube.hlsl and shadow.hlsl: mvp, model,
            // light_vp, to_light (w unused), light_color (w unused). 56 floats.
            let mvp = view_proj * *model;
            let mut bytes = [0f32; 56];
            bytes[..16].copy_from_slice(&mvp.to_cols_array());
            bytes[16..32].copy_from_slice(&model.to_cols_array());
            bytes[32..48].copy_from_slice(&light.view_proj.to_cols_array());
            bytes[48..51].copy_from_slice(&light.to_light);
            bytes[52..55].copy_from_slice(&light.rgb);
            slot.uniform
                .update(&mut *memory, bytemuck::cast_slice::<f32, u8>(&bytes))
                .map_err(prism)?;
        }
        sprite_uniform
            .update(&mut *memory, bytemuck::cast_slice::<f32, u8>(&ortho))
            .map_err(prism)?;
        if sprite_count > 0 {
            upload(
                &mut *memory,
                sprite_vertex_buffer,
                0,
                bytemuck::cast_slice(&sprite_vertices),
            )
            .map_err(prism)?;
            upload(
                &mut *memory,
                sprite_index_buffer,
                0,
                bytemuck::cast_slice(&sprite_indices),
            )
            .map_err(prism)?;
        }

        let full = SubresourceRange {
            base_mip: 0,
            mip_count: 1,
            base_layer: 0,
            layer_count: 1,
        };
        // Pass 1: depth from the light into the shadow map.
        let shadow_commands: CommandBuffer =
            with_render_pass(shadow_pass_desc(), |rp| -> anyhow::Result<CommandBuffer> {
                device.register_render_pass(&rp).map_err(prism)?;
                let shadow_pipeline = rp
                    .create_graphics_pipeline(shadow_pipeline_desc(layout_camera))
                    .map_err(prism)?;
                device.register_pipeline(&shadow_pipeline).map_err(prism)?;
                let shadow_view = shadow_map.view(full).map_err(prism)?;
                let framebuffer = rp.create_framebuffer(vec![shadow_view]).map_err(prism)?;
                device
                    .register_framebuffer(&framebuffer, &rp)
                    .map_err(prism)?;

                let mut encoder = CommandEncoder::new()
                    .transition_texture(shadow_map, ImageUsage::DepthTarget)
                    .begin_render_pass(&rp, &framebuffer);
                encoder.bind_pipeline(&shadow_pipeline);
                encoder.bind_vertex_buffer(0, cube_vertices);
                encoder.bind_index_buffer(cube_indices, IndexType::U16);
                for slot in slots.iter().take(cube_count) {
                    encoder.bind_group(0, &slot.group);
                    encoder.draw_indexed(INDEX_COUNT, 1);
                }
                Ok(encoder.end().finish())
            })
            .map_err(prism)??;

        // The shadow map is sampled from here on.
        let to_shader_read = CommandEncoder::new()
            .transition_texture(shadow_map, ImageUsage::ShaderRead)
            .finish();

        // Pass 2: the scene, with the shadow map at set 1.
        let scene_commands: CommandBuffer =
            with_render_pass(pass_desc(clear), |rp| -> anyhow::Result<CommandBuffer> {
                device.register_render_pass(&rp).map_err(prism)?;
                let cube_pipeline = rp
                    .create_graphics_pipeline(cube_pipeline_desc(
                        extent,
                        layout_camera,
                        layout_texture,
                    ))
                    .map_err(prism)?;
                device.register_pipeline(&cube_pipeline).map_err(prism)?;
                let framebuffer = rp.create_external_framebuffer(extent);

                let shadow_group = BindGroup::new(
                    layout_texture,
                    vec![
                        (
                            1,
                            BindingResource::SampledTexture(shadow_map.view(full).map_err(prism)?),
                        ),
                        (2, BindingResource::Sampler(Sampler::linear_clamp_to_edge())),
                    ],
                )
                .map_err(prism)?;
                device
                    .register_bind_group(&shadow_group, layout_texture)
                    .map_err(prism)?;

                let mut encoder = CommandEncoder::new().begin_render_pass(&rp, &framebuffer);
                encoder.bind_pipeline(&cube_pipeline);
                encoder.bind_vertex_buffer(0, cube_vertices);
                encoder.bind_index_buffer(cube_indices, IndexType::U16);
                encoder.bind_group(1, &shadow_group);
                for slot in slots.iter().take(cube_count) {
                    encoder.bind_group(0, &slot.group);
                    encoder.draw_indexed(INDEX_COUNT, 1);
                }

                if let Some(atlas) = atlas.as_ref().filter(|_| sprite_count > 0) {
                    let sprite_pipeline = rp
                        .create_graphics_pipeline(sprite_pipeline_desc(
                            extent,
                            layout_camera,
                            layout_texture,
                        ))
                        .map_err(prism)?;
                    device.register_pipeline(&sprite_pipeline).map_err(prism)?;
                    let view = atlas.texture.view(full).map_err(prism)?;
                    let texture_group = BindGroup::new(
                        layout_texture,
                        vec![
                            (1, BindingResource::SampledTexture(view)),
                            (2, BindingResource::Sampler(Sampler::linear_clamp_to_edge())),
                        ],
                    )
                    .map_err(prism)?;
                    device
                        .register_bind_group(&texture_group, layout_texture)
                        .map_err(prism)?;

                    encoder.bind_pipeline(&sprite_pipeline);
                    encoder.bind_vertex_buffer(0, sprite_vertex_buffer);
                    encoder.bind_index_buffer(sprite_index_buffer, IndexType::U16);
                    encoder.bind_group(0, sprite_group);
                    encoder.bind_group(1, &texture_group);
                    encoder.draw_indexed(sprite_count, 1);
                }
                Ok(encoder.end().finish())
            })
            .map_err(prism)??;

        let mut commands = shadow_commands;
        commands.extend(to_shader_read);
        commands.extend(scene_commands);

        let _presented = frame
            .submit(&commands)
            .map_err(prism)?
            .present()
            .map_err(prism)?;
        Ok(())
    }
}

/// The clear colour as RGBA: the world's [`ClearColor`] if it has one, else the
/// engine default, with alpha 1.
fn clear_rgba(world: &World) -> [f32; 4] {
    let [r, g, b] = world
        .query_1::<ClearColor>()
        .first()
        .map(|(_, c)| c.0)
        .unwrap_or(DEFAULT_CLEAR);
    [r, g, b, 1.0]
}
