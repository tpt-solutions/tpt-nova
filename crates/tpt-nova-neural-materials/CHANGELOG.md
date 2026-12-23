# Changelog - tpt-nova-neural-materials

All notable changes to this crate are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/). Workspace-wide history is in
[../../CHANGELOG.md](../../CHANGELOG.md).

## [Unreleased]

## [0.1.0] - 2026-12-24

### Changed
- `wgpu` uses `default-features = false` with the `vulkan`, `dx12`, `metal`, and `webgpu` backends. The GLES backend is not enabled.
- Renamed the package from `nova-neural-materials` to `tpt-nova-neural-materials` (workspace-wide `tpt-nova-` crate prefix).

### Added
- Per-crate `README.md`, `CHANGELOG.md`, `keywords`, and `categories` metadata.
