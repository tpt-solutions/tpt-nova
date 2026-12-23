# Changelog - tpt-nova-xtask

All notable changes to this crate are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/). Workspace-wide history is in
[../../CHANGELOG.md](../../CHANGELOG.md).

## [Unreleased]

### Changed
- Renamed the package from `nova-xtask` to `tpt-nova-xtask` (workspace-wide `tpt-nova-` crate prefix).

### Added
- `import <file> [--out <path>]`: ingests a `.glb`, `.gltf`, or `.obj` into a scene file as a `MeshAsset` reference. The default output is the input path with a `.scene.ron` extension.
- Dependencies on `tpt-nova-scene`, `tpt-nova-ingest`, `tpt-nova-telemetry`, and `tpt-nova-agent-api` for the `import` and `agent-loop` commands.
- Per-crate `README.md`, `CHANGELOG.md`, `keywords`, and `categories` metadata.
