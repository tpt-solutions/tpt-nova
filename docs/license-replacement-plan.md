# Replacing the Apache-2.0-only dependencies

Status: plan. Nothing in this document has been implemented yet, except where a
step is marked **done**.

Goal: the dependency tree contains no Apache-2.0-only crates (a crate that is
"MIT OR Apache-2.0" is fine). `deny.toml` enforces this. Its `[licenses.exceptions]`
list is the work queue for this plan: each entry should disappear when its
replacement lands.

## Current exceptions

| Crate | Pulled in by | Used for |
|---|---|---|
| `winit` (0.30) | `tpt-nova-app`, `tpt-nova-input`, `tpt-nova-render` | Windows, event loop, input |
| `dpi` | `winit` | DPI types |
| `ab_glyph`, `ab_glyph_rasterizer`, `owned_ttf_parser` | `winit` (`sctk-adwaita`, Linux decorations) | none of ours |
| `gethostname` | `winit` (`x11rb`, Linux) | none of ours |
| `cpal` | `rodio` → `tpt-nova-audio` | audio output device |
| `codespan-reporting` | `naga` → `wgpu-core` (non-optional) | shader diagnostics |
| `spirv` | `naga` `spv-out` → `wgpu` `vulkan` | SPIR-V constants |
| ~~`gl_generator`, `khronos_api`, `glutin_wgl_sys`~~ | ~~`wgpu-hal` `gles`~~ | **removed 2026-12-24** (GLES feature dropped) |
| ~~`smartstring` (MPL-2.0)~~ | ~~`rhai`~~ | **replaced 2026-12-24** by `crates/vendor/smartstring` (in-house, MIT) |

`winit` accounts for most of the list (6 of 13 entries once its transitive
crates are counted). Dropping it also removes `dpi`, `ab_glyph*`,
`owned_ttf_parser`, and `gethostname`.

## Status (2026-12-24)

Done (2026-12-24): every Apache-2.0-only and MPL crate in the default graph is replaced, and
`deny.toml` has an empty `exceptions` list. `cargo deny check licenses bans sources` passes.
- GLES dropped (product decision, taken to meet the policy).
- `smartstring` (MPL-2.0): `crates/vendor/smartstring`.
- `reqwest`: in-house HTTP client, `crates/tpt-nova-agent-api/src/http.rs`.
- `cpal`: audio output through `tpt-av-audio-io` (section B).
- `codespan-reporting`: `crates/vendor/codespan-reporting` (section C).
- `spirv`: `crates/vendor/spirv`, generated from the Khronos grammar (section D).

## Quick wins (no replacement needed)

1. **Drop wgpu's GL backend.** Remove the `gles` feature (`wgpu`
   `default-features = false`, then re-enable `std`, `parking_lot`, `dx12`,
   `metal`, `vulkan`, `wgsl`, `webgpu`). This removes `gl_generator`,
   `khronos_api`, and `glutin_wgl_sys` (3 entries). Cost: no OpenGL fallback
   on machines without Vulkan or DX12. This is a product decision; confirm
   before doing it.
2. **`smartstring`: done.** `rhai` uses it unconditionally, so it was replaced
   in-house (section E).

## Replacements

### A. Windowing and input (`winit`, `dpi`, and its transitive crates)

Decision: **write tpt-window**, our own permissive windowing crate, as a new
repository. See `docs/tpt-window-plan.md` for scope, backends, and milestones.
We will not drop any functionality: parity with what we use today is the
first milestone.

Checked the TPT media collection first. It has no native windowing code, so
it does not replace `winit`. `tpt-visual` and `tpt-av-ui` also depend on winit
(directly or via eframe), so they will migrate to tpt-window later.

SDL3 (Zlib licence) remains a fallback if tpt-window's Windows backend stalls
in M1. It is not the plan of record.

### B. Audio output (`cpal`): done

Playback now goes through `tpt-av-audio-io` (git dependency, `tpt-solutions/tpt-audio`, MIT
OR Apache-2.0) and our own mixer in `tpt-nova-audio/src/output.rs`. rodio keeps only the Ogg and
MP3 decoders. Windows (WASAPI) and macOS (CoreAudio) are native backends. Linux uses the PipeWire
backend, which shells out to `pw-cat`. A native ALSA or PipeWire backend is still open. Only
Windows playback was run here, with `cargo run -p tpt-nova-audio --example tone`; it finished
without error, but it has not been listened to.

Earlier notes on this option follow.

Decision: **use the WASAPI backend from `tpt-av-audio-io`** (TPT media
collection, `tpt-audio` repo, MIT OR Apache-2.0, `windows` crate underneath)
for Windows playback. Keep rodio for decoding only, since rodio's decoders
build without its `playback` feature. Checked: with `default-features = false`
and `lewton` + `minimp3`, rodio pulls in neither `cpal` nor `alsa`.

What this does **not** cover, so it is still open:

- Linux: the media repo's PipeWire backend shells out to `pw-cat` and
  `pw-dump`. That is not a real replacement. A native backend is needed:
  the `alsa` crate (Apache-2.0/MIT, so usable) or `pipewire` (MIT).
- macOS: the CoreAudio backend is a stub. An AUHAL implementation is needed,
  using `objc2-audio-toolbox` (MIT).

Playback migration: `tpt-nova-audio` currently drives rodio's device sink
(`DeviceSinkBuilder`, `Player`, `SpatialPlayer`). Those move to our own
`Mixer` (already device-independent), pulled by `tpt-av-audio-io`'s
`OutputCallback`. Spatial and bus behaviour stays in our `Mixer`, so its tests
continue to apply.

Own option for Linux and macOS, if the media backends are not adopted: write
the platform backends directly (ALSA, CoreAudio) against the same
`OutputCallback` shape.

### C. Shader diagnostics (`codespan-reporting`): done

`crates/vendor/codespan-reporting` implements the API naga uses. Its renderer writes plain text,
so shader errors lose colour. Earlier notes follow.

Blocker: `naga` depends on it unconditionally. No feature flag turns it off.

Options, in order of preference:

1. Upstream: ask `gfx-rs/wgpu` to make `codespan-reporting` optional behind
   a `diagnostics` feature. Smallest change, but depends on upstream.
2. Local `[patch.crates-io]` replacement: write `tpt-codespan-reporting`
   (MIT) implementing the subset of the API `naga` uses (`files`,
   `diagnostic`, `term` emit). Verify the subset with `cargo check` on the
   patched tree. This is a few hundred lines, and only the API surface naga
   touches matters.

### D. SPIR-V constants (`spirv`): done

`crates/vendor/spirv` is generated by `tools/gen_spirv.py` from the Khronos grammar
(`vulkan-sdk-1.4.341.0` tag, MIT, copied to `crates/vendor/spirv/grammar/`). The grammar version
matches the old crate, so naga's exhaustive matches still compile. Regenerate with
`python tools/gen_spirv.py`.

Earlier notes follow.

Pulled in only by `naga`'s `spv-out`, which `wgpu`'s `vulkan` feature enables.
It is a generated constants crate. The Khronos grammar and headers are MIT.

Own option: generate an MIT-licensed `tpt-spirv` crate from the Khronos
`spirv.core.grammar.json` (MIT) with the same module layout that `naga`
imports, then `[patch]` it in. The generator is a short script.

Alternative: drop Vulkan on Windows (DX12 covers it) and keep it only on
Linux. That still requires the crate on Linux, so it reduces the problem
without removing it.

### E. Scripting string optimisation (`smartstring`, MPL-2.0): done

`rhai` uses `smartstring` unconditionally, with no feature flag to turn it off. The
in-house `crates/vendor/smartstring` (MIT) has the upstream names rhai uses. It stores a heap
`String`, so it has no inline optimisation. It is patched in with `[patch.crates-io]`. The 11
scripting tests pass against it. Replacing rhai itself is not needed.

## Order of work

1. Quick win 1: `gles` dropped (done 2026-12-24). This was a product decision, made because
   the policy requires it. It removes the OpenGL fallback. Revert by re-enabling `gles` in
   `tpt-nova-render`, `tpt-nova-splat`, and `tpt-nova-neural-materials`.
2. Windowing: tpt-window (see `docs/tpt-window-plan.md`), Windows backend first.
   Audio: tpt-av-audio-io WASAPI for Windows, then native Linux and macOS
   backends. Together these remove the 7 windowing and audio exceptions.
3. Shader crates: file the upstream request (C), and generate `tpt-spirv` (D)
   in parallel. Both are independent of windowing.
4. `smartstring`: check `rhai` features, then decide (E).
5. After each step, remove the matching exception from `deny.toml` and run
   `cargo deny check licenses` (default features).

### F. Neural embeddings (`real-embeddings`, done)

Status: **done.** `fastembed` (and with it `ort`, `ort-sys`, `tokenizers`,
`hf-hub`, `ureq`, `ring`, `webpki-roots`, `esaxx-rs`, `spm_precompiled`) is
gone. `RealEmbedder` calls a local embeddings server over plain `http://`
(OpenAI-compatible `/v1/embeddings`) using `std::net` and `serde_json`, so it
adds no crates.

Why not an in-process ML runtime: every one that was checked pulls Apache-only
crates. `candle-core` needs `safetensors` and `tokenizers`; `candle-transformers`
adds `esaxx-rs` and `spm_precompiled`; `tract-onnx` needs `prost` 0.11 and
`safetensors` 0.6. `tpt-crypto` was checked as a replacement for `ring`. It is
not a drop-in: it has no rustls `CryptoProvider` and no RSA, and its README says
it is unaudited. Nothing in the real-embeddings path needs TLS any more, so
`ring` no longer needs a replacement.

### G. HTTP client (`reqwest`, done)

Status: **done.** `reqwest` is removed, and so is the `llm` feature. `tpt-nova-agent-api::http`
is an in-house HTTP/1.1 client with no crates. `http://` (Ollama, local servers) uses `std::net`,
with response size limits and chunked decoding. `https://` (OpenRouter) is sent by the system
`curl` program. The API key is passed on curl's stdin config, not on its command line. Writing TLS
in-house would be unsafe, so the choice is curl. Open question: whether that dependency on an
external program is acceptable for hosted providers (see todo.md).

## Verification for each step

- `cargo test --workspace` on Windows, Linux, and macOS (CI matrix).
- `cargo deny check licenses bans sources` with the exception removed.
- `cargo tree -i <crate>` shows nothing for the removed crate.
- Manual check: `tpt-nova-app` opens, renders the sample scene, and responds to
  keyboard and mouse. Audio plays a WAV, an OGG, and a FLAC file.
