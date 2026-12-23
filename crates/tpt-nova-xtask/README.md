# tpt-nova-xtask

> Developer task runner for TPT Nova (readiness checks, scaffolding helpers)

Developer task runner for the TPT Nova workspace: a GPU/driver readiness check and scaffolding helpers.

Part of [TPT Nova](../../README.md), the AI-native, ECS-based real-time engine.

## Subcommands

```sh
cargo run -p tpt-nova-xtask -- doctor
cargo run -p tpt-nova-xtask -- agent-loop [--dir <path>] [--ticks N] [--interval-ms MS]
cargo run -p tpt-nova-xtask -- import <file.glb|file.gltf|file.obj> [--out <path>]
```

- `doctor` prints a GPU, driver and environment readiness report.
- `agent-loop` runs the agent control loop headless. It polls `nova-control.json` in
  `--dir` (default `.`), applies new commands to an empty world, and writes
  `nova-telemetry.json` each tick. See [Headless loop](../../docs/AGENT_PROTOCOL.md#64-headless-loop).
- `import` ingests a mesh file and writes a scene file with a `MeshAsset` reference to it. The
  reference stores the file's SHA-256, so a later change to the mesh is detected. `--out` defaults
  to the input path with a `.scene.ron` extension. See [`tpt-nova-scene`](../tpt-nova-scene/README.md).

## Testing

```sh
cargo test -p tpt-nova-xtask
```

## License

Dual-licensed under either of [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
