# Getting Started with TPT Nova

This guide takes you from a fresh clone to a window with a live, interactive
editor. It assumes a working Rust toolchain (stable, latest).

## 1. Prerequisites

- **Rust** (stable, latest): install via [rustup](https://rustup.rs).
- **Platform system libraries** (needed to build `wgpu` and the `tpt-window` shell):
  - **Linux:** `libx11-dev libxrandr-dev libxi-dev libxcursor-dev
    libxkbcommon-dev libwayland-dev libudev-dev libasound2-dev pkg-config`
    (or the equivalent for your distro).
  - **Windows / macOS:** nothing extra — the toolchain provides what's needed.
- **A GPU** with up-to-date drivers (the renderer uses `wgpu`/Vulkan/Metal/DX12).

## 2. Clone & build

```sh
git clone https://github.com/tpt-nova/tpt-nova.git
cd tpt-nova
cargo build --workspace
```

The first build pulls and compiles a few heavier dependencies (`wgpu` and the
`tpt-window` shell, which are git dependencies). Subsequent builds are much faster.

## 3. Run the editor (see a window)

```sh
cargo run -p tpt-nova-app
```

You should see a window titled **"TPT Nova — Editor"** containing:

- a 3D **viewport** (a cube, lit, on the center of the screen),
- a **Hierarchy** panel (left) listing scene entities,
- an **Inspector** (right) where you can drag component values
  (`Transform.translation.x`, `scale`, …) and have them apply live,
- an **Assets** browser (bottom-left) with a Play/Pause toggle,
- a **toolbar** (top) with editor/tool/gizmo/play/undo/redo controls.

### Editor controls

| Key / mouse                       | Action                                         |
|-----------------------------------|------------------------------------------------|
| Click an entity in the viewport  | Select it (gizmo handle appears)              |
| Shift-click entity (viewport or Hierarchy) | Toggle it in the multi-selection    |
| Drag in the viewport (Gizmo tool)| Move / rotate / scale the selection (undoable)|
| Mouse wheel                       | Dolly the viewport camera (zoom)              |
| Click an asset, then click viewport | Spawn that asset as a new entity            |
| `G`                               | Cycle gizmo mode: Move → Rotate → Scale        |
| `H`                               | Toggle the "Highlight & Fix" marquee tool     |
| Click the instruction field (Highlight tool), then type | Set the fix request text (replaces the old hardcoded `"fix selection"`) |
| Drag a marquee (Highlight tool)   | Select a region → builds an AI fix request     |
| `P`                               | Toggle play / pause (simulation)              |
| `E`                               | Toggle the editor UI off/on                   |
| `Ctrl+Z` / `Ctrl+Y`               | Undo / redo inspector **and** gizmo edits      |
| `Esc`                             | Clear selection / unfocus the text field       |
| WASD / arrows                     | (Cube) spin via the movement system            |

There is also a **Vibe GUI** (Bézier curve editor) panel along the bottom of
the viewport: drag its control points to shape a curve that maps to a gravity
magnitude, and watch the live `gravity y` read-out update.

> **Screenshots / clip:** A short capture of the running editor (the cube
> viewport with the Hierarchy / Inspector / Assets / Vibe panels and the
> Highlight & Fix marquee) is an outstanding `ALPHA_CHECKLIST.md` release-gate
> item. It requires a **manual capture** step (run `cargo run -p tpt-nova-app` on a
> machine with a GPU, then grab a frame) — drop the image here and reference it
> once captured.
>
> ![TPT Nova editor](docs/editor_screenshot.png)

The editor is fully wired to the renderer: every panel is a `tpt-nova-ui`
`DrawList` composited over the 3D scene by `tpt-nova-render`'s `UiOverlay` pass, so
what you see is the real, interactive engine — not a mock-up.

### Scene-graph window (a captured frame)

The declarative scene graph renders through the same GPU path. The window below
is `tpt-nova-scene-graph`'s `scene_window` example, captured on a local GPU:

```sh
cargo run -p tpt-nova-scene-graph --example scene_window --release
```

![A lit cube on the scene background, rendered by tpt-nova-scene-graph](docs/images/scene_window.png)

### Editor window (a captured frame)

The live editor, captured on a local GPU from `cargo run -p tpt-nova-app --release`:
hierarchy on the left, the viewport with the cube and the Vibe GUI Bézier curve
in the centre, and the inspector on the right.

![The TPT Nova editor window: hierarchy, viewport with a cube and the Vibe GUI curve, and inspector](docs/images/editor_window.png)

## 4. Run the headless pipeline demo

No GPU required for the end-to-end sample that exercises the *whole* pipeline
(ECS + in-house 3D physics + scene save/load + agent control API + splat ingestion
+ asset packaging):

```sh
cargo run -p tpt-nova-sample-game
```

## 5. Ingest a mesh (zero-config)

```sh
cargo run -p tpt-nova-ingest --bin ingest_demo        # uses assets/cube.glb
cargo run -p tpt-nova-ingest --bin ingest_demo my_model.glb
```

This loads the mesh, auto-generates a convex-decomposition collider and an
auto-rig, drops it onto a ground plane, and simulates the fall.

## 6. Tests

```sh
cargo test --workspace
```

The workspace enforces `cargo fmt --all -- --check` and
`cargo clippy --workspace --all-targets -- -D warnings` in CI; run them locally
before opening a PR (see `CONTRIBUTING.md`).

## Next steps

- Read the [README](README.md) for the crate map and the self-debugging loop.
- Read [todo.md](todo.md) for the full roadmap and what "Alpha" means here.
- The engine is AI-native: an external agent can read telemetry and hot-apply
  changes via a control file — see `tpt-nova-agent-api` and the
  [Agent Protocol reference](docs/AGENT_PROTOCOL.md).
- Want to build your own game on the engine? Fork the sample project instead of
  copying it by hand: `pwsh scripts/fork_sample_game.ps1 -Name my-game`.

## Environment variables and flags

`tpt-nova-app` reads the settings below. All are optional.

| Name | Used by | Effect |
|------|---------|--------|
| `--project-dir <path>` | `tpt-nova-app` | Run from `<path>`. The telemetry, control and autosave files are read and written there. |
| `NOVA_SEED` | `tpt-nova-app` | Decimal `u64` seed for the deterministic RNG. Default `0x1234_ABCD`. |
| `NOVA_AUTOSAVE` | `tpt-nova-app` | File path. The world is saved there about every 5 seconds. |
| `NOVA_RESTORE` | `tpt-nova-app` | Any value. Reloads the autosave at startup. Has no effect unless `NOVA_AUTOSAVE` is also set. |
| `NOVA_LLM_PROVIDER` | `tpt-nova-app` | `ollama` or `openrouter`. Unset means no model: the editor uses the offline heuristic. |
| `NOVA_LLM_MODEL` | `tpt-nova-app` | Model name, required when `NOVA_LLM_PROVIDER` is set. For example `llama3.1` on Ollama, or `vendor/model` on OpenRouter. |
| `NOVA_LLM_ENDPOINT` | `tpt-nova-app` | Optional override. The defaults are `http://localhost:11434` for Ollama and `https://openrouter.ai/api/v1/chat/completions` for OpenRouter. Without a provider it is an error. |
| `NOVA_LLM_KEY` | `tpt-nova-app` | API key. Required for `openrouter`, sent as a bearer token. Never printed; error messages omit it. OpenRouter is `https://`, so it needs the `curl` program on PATH (Windows 10+, macOS and most Linux include it). Ollama uses plain `http://` and needs nothing extra. |
| `NOVA_EMBED_ENDPOINT`, `NOVA_EMBED_MODEL` | `tpt-nova-rag` tests | Only read by an `#[ignore]`d test that needs a running embeddings server. |

