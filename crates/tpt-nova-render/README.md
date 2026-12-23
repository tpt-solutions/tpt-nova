# tpt-nova-render

> Rendering for TPT Nova: wgpu (default) or tpt-prism backend

Rendering for TPT Nova: the cube pipeline, a forward PBR pipeline with a shadow-casting directional light, 2D sprite batching, the UI overlay pass, a post-processing chain, and offscreen rendering. Two backends share the same scene data: wgpu (the default) and `tpt-prism`.

Part of [TPT Nova](../../README.md), the AI-native, ECS-based real-time engine.

## Backends

| Backend | Feature | Notes |
|---------|---------|-------|
| wgpu | `wgpu-backend` (default) | The full renderer: cube, PBR, sprites, post-processing, UI, and offscreen. Targets Vulkan, DX12, Metal, and WebGPU. GLES is not enabled. |
| tpt-prism | `prism-backend` | Cubes and sprites on `tpt-prism` (DX12 on Windows, Vulkan elsewhere). Cubes are lit by the world's directional `Light` and cast a shadow from a 1024 × 1024 depth map. Vulkan uses a Y-flip to match DX12's image orientation. |

Shared code lives in `geometry.rs` (cube geometry) and `sprite_data.rs` (sprite batching data), so
both backends draw the same content. The wgpu code is in `wgpu_backend.rs`, and the prism code in
`prism_backend.rs`. `tpt-prism` is a git dependency on `tpt-solutions/tpt-prism`, so a `prism-backend`
build needs GitHub access.

## Notes

- `OffscreenRenderer` renders the cube pass into an RGBA8 texture and reads it back, with no window.
- `PostProcessChain` (bloom, tone mapping) is the target of `tpt-nova-scene-graph`'s post-process lowering.
- `PbrScene` extracts camera, shadow light, and mesh model matrices from the ECS as plain data, so PBR frames can be checked in headless tests.
- The renderer clears with the first `ClearColor` component in the world, falling back to the engine default.
- The crate builds for `wasm32`. It re-exports `wgpu`, so downstream crates share the same device and texture types.

## Features

| Feature | Enables |
|---------|---------|
| `wgpu-backend` | The wgpu renderer. On by default. |
| `prism-backend` | The `tpt-prism` renderer (`PrismRenderer`). Without wgpu in the build. |
| `neural` | Wires a live `tpt-nova-neural-materials` feed onto in-scene surfaces: entities with a `MaterialBinding` get their latest decoded frame uploaded as an albedo texture. Implies `wgpu-backend`. |

## Workspace dependencies

- `tpt-nova-ecs`
- `tpt-nova-ui`
- `tpt-nova-neural-materials` (optional, `neural` feature)

## Examples

```sh
cargo run -p tpt-nova-render --example headless_overview          # wgpu, no window
cargo run -p tpt-nova-render --example ui_draw_list              # wgpu
cargo run -p tpt-nova-render --example prism_cube --features prism-backend
cargo run -p tpt-nova-render --example cube_bench --release
```

## Testing

```sh
cargo test -p tpt-nova-render
cargo test -p tpt-nova-render --no-default-features --features prism-backend
```

## License

Dual-licensed under either of [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
