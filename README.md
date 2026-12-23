# TPT Nova

An AI-native, ECS-based real-time engine that acts as the structural anchor
between generative AI outputs (video, images, meshes, splats) and interactive,
physics-driven, game-ready runtimes.

- Design & vision: [spec.txt](spec.txt)
- Build checklist / roadmap: [todo.md](todo.md)
- Getting started (clone → build → run a window): [GETTING_STARTED.md](GETTING_STARTED.md)
- Contributing / CI gates: [CONTRIBUTING.md](CONTRIBUTING.md)
- Alpha release gate: [docs/ALPHA_CHECKLIST.md](docs/ALPHA_CHECKLIST.md)
- Changelog: [CHANGELOG.md](CHANGELOG.md) (workspace-wide; each crate also has its own `CHANGELOG.md`)

## Workspace crates

Every crate is implemented. Each one has its own `README.md` and `CHANGELOG.md`.

| Crate | Role |
|-------|------|
| `tpt-nova-ecs` | Entity/component storage, scene graph, scheduler, deterministic RNG |
| `tpt-nova-render` | Renderer (cube, PBR, sprite pipelines, post-processing, offscreen) on wgpu (default) or `tpt-prism` (`prism-backend`) |
| `tpt-nova-input` | Keyboard/mouse → ECS input + action mapping (on `tpt-window` events) |
| `tpt-nova-physics` | In-house 2D rigid-body solver + deterministic sync step |
| `tpt-nova-ingest` | glTF/OBJ loading, convex decomposition, hulls, auto-rig, in-house 3D collider solver |
| `tpt-nova-scene` | Versioned scene (de)serialization (RON/JSON), schema v3 with mesh-asset references, migrations |
| `tpt-nova-audio` | 2D/3D spatial audio (WAV, FLAC, Ogg, MP3), mixed in-house and output through `tpt-av-audio-io` |
| `tpt-nova-scripting` | Rust-native hot-reload gameplay |
| `tpt-nova-scripting-embedded` | Rhai sandboxed scripting |
| `tpt-nova-ui` | Immediate-mode in-game + world-space UI |
| `tpt-nova-editor` | Bespoke immediate-mode scene editor (hierarchy, inspector, gizmos, Vibe GUI) on `tpt-nova-ui` |
| `tpt-nova-anim` | Skeletal animation + blending + state machine |
| `tpt-nova-telemetry` | JSON/MessagePack telemetry + AI control loop |
| `tpt-nova-neural-materials` | Live video-LLM texture feeds |
| `tpt-nova-splat` | Gaussian Splat loading, editing, LOD, multi-part collision proxies, depth-sorted renderer |
| `tpt-nova-rag` | Local vector DB + RAG retrieval over project assets/docs |
| `tpt-nova-export` | Standalone packaging, `.novapack` asset bundling, content-addressed driver bundles |
| `tpt-nova-agent-api` | Stable, versioned external-AI-agent control API, with HTTP LLM providers (Ollama, OpenRouter), replay, and dry-run preview |
| `tpt-nova-overlay` | "Highlight & Fix" region selection → AI fix prompt |
| `tpt-nova-videocap` | Depth + segmentation mask → collision proxies |
| `tpt-nova-sample-game` | End-to-end sample wiring the full pipeline |
| `tpt-nova-app` | Runtime shell: `tpt-window` + wgpu loop, live editor host, browser/PWA build |
| `tpt-nova-scene-graph` | Declarative 3D scene graph baked into ECS components; `Animator`; picking; opt-in appfront bridge |
| `tpt-nova-drivers` | Hot-swappable behaviour drivers with verified self-repair (Phase 8, partial) |
| `tpt-nova-xtask` | Developer task runner (GPU/driver readiness check, headless agent loop, mesh import into a scene) |
| `smartstring` | In-house replacement for the MPL-2.0 `smartstring` crate (`rhai` dependency), patched in via `[patch.crates-io]` |
| `codespan-reporting` | In-house replacement for the Apache-2.0 `codespan-reporting` crate (`naga` dependency), patched in |
| `spirv` | In-house SPIR-V constants generated from the Khronos grammar (`tools/gen_spirv.py`), replacing the Apache-2.0 `spirv` crate |
| `tpt-nova-gameplay-example` | Example hot-reloadable gameplay module (player-controlled 2D entity) |

## Quick start

```sh
cargo build --workspace
cargo test --workspace
cargo run -p tpt-nova-sample-game   # runs the end-to-end pipeline headlessly
cargo run -p tpt-nova-app           # opens the interactive editor (needs a GPU)
```

`cargo run -p tpt-nova-app` opens a window with a live editor — a 3D viewport, a
hierarchy/inspector/asset panel stack, and a toolbar. Drag in the viewport to
move the selected entity, drag inspector fields to edit components live, press
`H` then drag a marquee to build a "Highlight & Fix" AI request, and `P` to
play/pause the simulation. See [GETTING_STARTED.md](GETTING_STARTED.md) for the
full control list and clone-to-window walkthrough.

The self-debugging loop: the engine emits telemetry (`tpt-nova-telemetry`) and
hot-applies a control file written by an external AI agent
(`tpt-nova-agent-api`), closing the loop without a human in the middle. See
`cargo run -p tpt-nova-agent-api --example agent_fix_loop` for a flagship,
end-to-end demo wiring `tpt-nova-rag` (context retrieval), `tpt-nova-agent-api`
(commands), and `tpt-nova-overlay` (highlight → fix prompt) together.

`tpt-nova-sample-game` also works as a forkable project template: it wires the
full physics/scene/agent/splat/export pipeline together and is a reasonable
starting point for a new game built on the engine, not just a smoke test.

The same app builds for the browser (WebGPU) and installs as a PWA. Run
`scripts/build_web.sh`, then serve `crates/tpt-nova-app/web`. Steps are in
[crates/tpt-nova-app/README.md](crates/tpt-nova-app/README.md).

## Start a new project

`tpt-nova-sample-game` is the forkable template. The scaffold script copies it
into a new directory and renames the crate. It is a best-effort rename, and it
prints any remaining manual steps at the end.

```sh
./scripts/scaffold_sample_game.sh ../my-game                 # Linux / macOS
pwsh scripts/scaffold_sample_game.ps1 ../my-game             # Windows
```

## Templates

Starter crates under `templates/`. Each is a workspace member with a passing test. Copy
one out and replace its `workspace = true` dependencies with pinned versions.

| Template | Starts from |
|----------|-------------|
| `sprite-2d` | A 2D physics loop: a dynamic ball settles on a fixed ground box |
| `asset-viewer` | Ingest a `.glb` or `.obj` and report its bounds, collider parts and rig |
| `agent-sim` | An agent loop that dry-runs, applies, records and replays command batches |

## Examples

Pick the row that matches what you want to see. Each command runs from the repo root.

| I want to... | Run |
|--------------|-----|
| Open the live editor (needs a GPU) | `cargo run -p tpt-nova-app` |
| Check GPU and driver readiness before the first run | `cargo run -p tpt-nova-xtask -- doctor` |
| See the external-agent fix loop (RAG + agent API + Highlight & Fix) | `cargo run -p tpt-nova-agent-api --example agent_fix_loop --features rag` |
| Drive a running editor from Python through telemetry and the control file | start `tpt-nova-app`, then `python tools/ai_loop.py` (`python3` on Linux / macOS) |
| Drive a running engine from an MCP client (Claude Code, etc.) | `python tools/mcp/nova_mcp.py --project-dir <project>`; see [tools/mcp/README.md](tools/mcp/README.md) |
| Watch a verified self-repair of a physics anomaly | `cargo run -p tpt-nova-drivers --example selfdebug_loop` |
| Load a mesh and generate its collider and rig | `cargo run -p tpt-nova-ingest --bin ingest_demo` |
| Import a mesh into a scene file as a checked reference | `cargo run -p tpt-nova-xtask -- import <file.glb>` |
| Play a 440 Hz test tone on the default output device | `cargo run -p tpt-nova-audio --example tone` |
| Render a scene graph in a window | `cargo run -p tpt-nova-scene-graph --example scene_window --release` |
| Run sandboxed Rhai gameplay scripts | `cargo run -p tpt-nova-scripting-embedded --example sandbox` |
| Read the smallest ECS program | `cargo run -p tpt-nova-ecs --example hello_world` |
| Render one frame with no window | `cargo run -p tpt-nova-render --example headless_overview` |
| Render a cube on the `tpt-prism` backend (DX12 on Windows) | `cargo run -p tpt-nova-render --example prism_cube --features prism-backend` |

Task-oriented recipes (add a component and an inspector field, add a script,
ingest a custom mesh) are in [docs/COOKBOOK.md](docs/COOKBOOK.md).

## Contributing checks

- Enable the pre-commit hook once per clone: `git config core.hooksPath .githooks`. It runs
  `cargo fmt --check` and `cargo clippy` with warnings as errors.
- CI runs the build, tests, audio smoke test, optional feature builds, tarpaulin coverage,
  `cargo-deny` (licences, bans, sources), the README crate-table check
  (`scripts/check_readme_crates.sh`), and a tier-0 `cargo publish --dry-run`.
- Every crate lists its changes in its own `CHANGELOG.md`. This file records the workspace-wide
  changes.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT License ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.
