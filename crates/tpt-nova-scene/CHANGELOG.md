# Changelog - tpt-nova-scene

All notable changes to this crate are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/). Workspace-wide history is in
[../../CHANGELOG.md](../../CHANGELOG.md).

## [Unreleased]

## [0.1.0] - 2026-12-24

### Changed
- `CURRENT_SCENE_VERSION` is `3`. Scene files also carry 3D collider, rigid-body, and skeleton records, so the crate now depends on `tpt-nova-anim` and `tpt-nova-ingest`, plus `glam` and `sha2`.
- Renamed the package from `nova-scene` to `tpt-nova-scene` (workspace-wide `tpt-nova-` crate prefix).

### Added
- `MeshAsset` component: a reference to an imported mesh file, stored with its path and SHA-256 digest (`content_hash`). `verify_mesh_asset` returns an error if the file no longer matches, so a changed mesh cannot load silently.
- v2 → v3 migration. It does nothing to the data, because the new record fields default when absent.
- Per-crate `README.md`, `CHANGELOG.md`, `keywords`, and `categories` metadata.
