# Changelog

All notable changes to TPT Nova are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/), and the project adheres to
semantic versioning once it leaves Alpha.

## [Unreleased]

## [0.1.0] - 2026-12-24

First crates.io release: 21 crates published at 0.1.0 on 2026-12-24. Release status and the held-back crates are in [PUBLISH.md](PUBLISH.md).

### Fixed
- **Multiple cubes in one pass:** the live renderer wrote every cube's transform into one
  shared uniform buffer inside the draw loop. All queued writes take effect at submit, so
  every cube in a frame drew with the last transform. Each draw now has its own uniform
  buffer and bind group (`tpt-nova-render`).
- **Scene background dropped:** the renderer now honours the scene background through a
  `ClearColor` component, falling back to the engine default (`tpt-nova-render`).
- **Deterministic entity order:** `World::entities()` returned hash order, which changes per
  process. It is now sorted by index, so a tick visits entities the same way every run
  (`tpt-nova-ecs`).
- **`getrandom` on wasm32:** uses the `wasm_js` backend (`tpt-nova-app`).

### Added
- **Scene format v3** (`tpt-nova-scene`): `CURRENT_SCENE_VERSION` is `3`. A `MeshAsset`
  component references an imported mesh file by path and SHA-256 digest, and
  `verify_mesh_asset` rejects a file that has changed since import. Scene files also carry
  3D collider, rigid-body, and skeleton records. The v2 → v3 migration is a no-op, because
  the new fields default when absent.
- **`tpt-nova-xtask import`:** ingests a `.glb`, `.gltf`, or `.obj` file into a scene file as
  a mesh reference (`--out` sets the scene path).
- **Agent API over HTTP** (`tpt-nova-agent-api`): an in-house HTTP/1.1 client (`http.rs`) with
  no crate dependencies. `https://` requests go through the system `curl`, and the API key
  is passed on curl's stdin, never on its command line. Ollama and OpenRouter providers
  (`llm.rs`) are configured with `NOVA_LLM_PROVIDER`, `NOVA_LLM_MODEL`, `NOVA_LLM_ENDPOINT`,
  and `NOVA_LLM_KEY`.
- **Agent API tooling:** JSON Schemas for the control file and telemetry frame in
  `docs/schema/` (regenerate with `export_schemas`), golden-session replay (`replay`), and a
  dry-run `preview_commands` that checks a batch without changing the world.
- **Prism render backend** (`tpt-nova-render`, `prism-backend` feature): draws cubes and
  sprites on `tpt-prism` (DX12 on Windows, Vulkan elsewhere). Cubes are lit by the world's
  directional light and cast a shadow from a 1024 × 1024 depth map. Examples: `prism_cube`
  and `cube_bench`.
- **Audio output** (`tpt-nova-audio`): voices are mixed in-house (`output.rs`) and sent to the
  default device through `tpt-av-audio-io` (WASAPI, CoreAudio, or PipeWire via `pw-cat`).
  `examples/tone.rs` plays a 440 Hz test tone.
- **MCP server** (`tools/mcp/nova_mcp.py`): a standard-library stdio MCP server that reads
  telemetry, lists entities, reads the control file, and writes checked agent commands.
- **Starter templates:** `templates/sprite-2d`, `templates/asset-viewer`, and
  `templates/agent-sim` are workspace members with passing tests.
- **Vendored in-house crates:** `crates/vendor/smartstring`, `codespan-reporting`, and
  `spirv` replace the MPL-2.0 and Apache-2.0-only crates they stand in for. They are patched
  in through `[patch.crates-io]`. `spirv` is generated from the Khronos grammar by
  `tools/gen_spirv.py`.
- **CI and developer tooling:** a `cargo-deny` licence gate, a README crate-table check
  (`scripts/check_readme_crates.sh`), a tier-0 `cargo publish --dry-run`, an audio smoke test
  on Ubuntu, Windows, and macOS, a check that `curl` is present on every runner, and a
  `.githooks/pre-commit` hook (fmt and clippy with warnings as errors). Enable the hook with
  `git config core.hooksPath .githooks`.
- **Offscreen rendering:** `tpt_nova_render::OffscreenRenderer` renders the cube pass into an
  RGBA8 texture and reads it back, with no window. `AppfrontScene::present` uses it, so the
  appfront bridge now produces frames (`last_frame()`) instead of always reporting
  unsupported.
- **`tpt-nova-scene-graph`** (new crate): a declarative `Scene` / `Node` graph that bakes into
  ECS components for the PBR and sprite pipelines, a post-process description lowered to
  `tpt-nova-render`'s `PostProcessChain`, screen-ray picking, an `Animator` over
  `tpt-nova-anim`, and an opt-in `appfront` bridge.
- **`tpt-nova-drivers`** (new crate, Phase 8): hot-swappable behaviour drivers with an
  `arc-swap` versioned registry, a WASM sandbox (`wasm-sandbox`), trusted native drivers
  (`native-loader`), shadow comparison, an internal exact verifier, anomaly detection, and a
  verified self-repair loop. The strict registry admits a driver only with a `Verified` proof.
- **Browser build and PWA:** `tpt-nova-app` builds for `wasm32` (async renderer, rAF-driven
  loop) and ships an installable PWA (manifest, icons, cache-first service worker) through
  `scripts/build_web.sh`.
- **Post-processing and PBR seam:** `tpt-nova-render` gains a post-processing chain (bloom,
  tone mapping) and a `PbrScene` extraction step, so PBR frames can be checked headlessly.
- **Splat editing and rendering:** `tpt-nova-splat` gains in-place editing, spatial chunking
  and LOD, spherical-harmonic colour, `.compressed.ply` loading, multi-part collision
  proxies, and a depth-sorted renderer. The app spawns a demo splat cloud, and Highlight & Fix
  includes the selected splat ranges in its prompt. The agent API exposes splat commands.
- **Driver bundles:** `tpt-nova-export` stores drivers content-addressed under
  `drivers/<sha256>/` and refuses an artifact that does not match its address.
- **WAV and FLAC decoding:** `tpt-nova-audio` decodes WAV in-house and FLAC through the pinned
  tpt-cadence crates.

### Changed
- **Render backends:** wgpu moves behind a `wgpu-backend` feature (on by default). The shared
  cube geometry and sprite batching move to `geometry.rs` and `sprite_data.rs`, so both
  backends use them. A `prism-backend` build has no wgpu or naga in its dependency tree. The
  GLES backend is dropped to stay within the licence policy.
- **Agent API:** the `llm` feature is removed. The HTTP clients are always compiled, and
  `reqwest` is no longer a dependency.
- **Audio playback:** rodio is narrowed to the `lewton` (Ogg Vorbis) and `minimp3` (MP3)
  decoders, with its `playback` feature off, so `cpal` is no longer in the tree.
- **Application shell:** `tpt-nova-app`'s `main.rs` is a thin entry point. The logic lives in
  `control`, `input`, `panels`, `session`, `simulation`, `viewport`, and `demo` modules, with
  tests in `tests.rs`.
- **Git dependencies replaced:** where a published version exists, `tpt-window`,
  `tpt-window-core`, `tpt-wasm`, and `tpt-appfront-canvas-3d` come from crates.io instead of
  git. `tpt-prism` and `tpt-prism-gpu` are git dependencies on `tpt-solutions/tpt-prism`.
- **RAG embeddings:** `tpt-nova-rag`'s `real-embeddings` feature no longer pulls in `fastembed`
  and its ONNX runtime. `RealEmbedder` calls a local embeddings server (Ollama or
  `llama-server --embedding`) over plain HTTP, so the feature adds no dependencies and the
  Apache-2.0-only and CDLA license failures from that tree are gone.
- **Windowing:** the editor and input use `tpt-window` instead of `winit`. The renderer creates
  its surface from `tpt-window` raw handles, and the app runs a caller-owned loop. `tpt-window`
  and `tpt-wasm` were git dependencies from `github.com/tpt-solutions`. They now resolve from
  crates.io where published (see above).
- **Crate prefix:** every workspace crate is now `tpt-nova-*` (package names,
  directories under `crates/`, and Rust import paths `tpt_nova_*`). Example:
  `nova-ecs` is now `tpt-nova-ecs`. The `nova-control.json` and
  `nova-telemetry.json` file names and the `_nova_gameplay_*` C ABI symbols are
  unchanged.
- **License:** dual-licensed under MIT OR Apache-2.0 (`LICENSE-MIT`,
  `LICENSE-APACHE`).
- **Crate metadata:** each crate has its own `README.md`, `CHANGELOG.md`,
  `keywords`, and `categories`.
- **Dependencies (license policy):** removed the Apache-2.0-only `rapier2d`,
  `rapier3d`, and `parry3d`, and the MPL-2.0 `symphonia` decoder stack.
  - `tpt-nova-physics` now uses an in-house 2D solver (circles, convex polygons,
    capsules approximated as stadiums; sequential impulses).
  - `tpt-nova-ingest` now uses an in-house 3D solver for convex-hull compounds
    (`solver3d`), an in-house quickhull (`hull`), and an in-house approximate
    convex decomposition. Decomposition is top-down: the most concave part is
    split by the cut with the smallest total child hull volume. Part boundaries
    differ from V-HACD, and the 3D solver has no sleeping or continuous collision,
    so fast small bodies can tunnel.
  - `tpt-nova-audio` decodes WAV in-house (rodio's WAV path needs `hound`,
    Apache-only), Ogg Vorbis via `lewton`, and MP3 via `minimp3`.
    FLAC is decoded by `tpt-av-cadence-flac` from the tpt-cadence suite (MIT OR Apache-2.0),
    pinned to a commit in `Cargo.toml`. rodio's own FLAC path needs `claxon`, so it is not used.
  - `tpt-nova-ingest::decompose_convex` takes `DecompositionParams` (was
    `VHACDParameters`). `tpt-nova-audio::Sound::decode` returns `Decoded`.
  - The `deny.toml` exception list is now empty. The last entries were `cpal` (audio output),
    the wgpu/naga helpers, and `smartstring` (MPL-2.0, via `rhai`). `cpal` is gone with rodio's
    playback feature, and `smartstring`, `codespan-reporting`, and `spirv` are in-house
    replacements under `crates/vendor/`. The `winit` exceptions went when the windowing shell
    moved to `tpt-window`.
- **`deny.toml`** at the workspace root enforces the license allow-list
  (MIT, BSD, ISC, Zlib, 0BSD, Unicode, CC0, Unlicense). Apache-2.0 is not
  allowed on its own, so Apache-only crates fail unless they have an exception.
  Dual-licensed `MIT OR Apache-2.0` crates pass.

### Added — Phase 4: Generative Bridges (continued)
- **`tpt-nova-splat`** (new crate): Gaussian Splat (3DGS) loading and collision-proxy
  generation.
  - `.splat` (antimatter15 32-byte) and `.ply` (ASCII + `binary_little_endian`,
    3DGS property set) loaders with SH-DC color, sigmoid opacity, `exp` scale,
    and quaternion activations.
  - `SplatCloud` ECS component and `Aabb` bounds.
  - Low-poly **convex-hull collider** generation
    (`build_convex_hull_collider`) feeding `tpt-nova-ingest`'s `Collider3D` for
    physics participation.
  - Optional `render` feature: a wgpu billboard `SplatPipeline` with an
    integration hook for `tpt-nova-render`.
- **`tpt-nova-overlay`** (new crate): "Highlight & Fix" viewport overlay tooling —
  screen-region math, entity picking by projected position, and structured
  `AiFixRequest` prompt generation for external coding agents.

### Added — Phase 5: Ecosystem, Shipping & Alpha
- **`tpt-nova-rag`** (new crate): dependency-free local vector DB (feature-hashing
  embeddings + cosine similarity), directory indexing, save/load, and a
  `RagAgent` that assembles a prompt-ready context block.
- **`tpt-nova-export`** (new crate + CLI): per-platform standalone packaging and a
  dependency-free `.novapack` asset-bundling container
  (`pack` / `unpack` / `bundle` subcommands; `PlatformTarget` for
  Windows/Linux/macOS).
- **`tpt-nova-agent-api`** (new crate): a **stable, versioned** external-AI-agent
  control API — `AgentCommand` set, `ControlChannel` hot-apply loop (protocol
  checked), and telemetry read-back. Formalizes the self-debugging loop.
- **`tpt-nova-videocap`** (new crate): video-to-ECS ingestion — depth map +
  segmentation mask → per-segment unprojected 3D points → convex-hull/box
  collision proxies ready for `tpt-nova-ingest` physics.
- **`tpt-nova-sample-game`** (new crate + demo binary): an end-to-end sample wiring
  ECS, Rapier3D physics, scene save/load, the agent API, splat ingestion, and
  asset packaging into one headless-tested pipeline.

### Changed
- **`tpt-nova-scene`**: bumped `CURRENT_SCENE_VERSION` to `2` with a real v1→v2
  migration (cameras gain a default directional `Light`), added a `validate`
  pass (duplicate ids, dangling parent/child references) enforced on load, and a
  `SceneError::Validation` variant for corruption handling.

## [pre-0.1.0] — Pre-Alpha foundation (internal, never published)
- ECS core, wgpu renderer, Rapier2D/3D physics, glTF/OBJ ingestion with VHACD,
  auto-rigging, skeletal animation, neural materials, audio, scripting
  (Rust hot-reload + Rhai), editor, UI, scene serialization, and telemetry with
  the AI code-injection loop. (Detailed phase history lives in `todo.md`.)
