# Changelog - tpt-nova-telemetry

All notable changes to this crate are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/). Workspace-wide history is in
[../../CHANGELOG.md](../../CHANGELOG.md).

## [Unreleased]

## [0.1.0] - 2026-12-24

### Changed
- Renamed the package from `nova-telemetry` to `tpt-nova-telemetry` (workspace-wide `tpt-nova-` crate prefix).

### Added
- `JsonSchema` derive (`schemars`) on the telemetry frame types, so the checked-in schema in `tpt-nova-agent-api`'s `docs/schema/` comes from the Rust types.
- Per-crate `README.md`, `CHANGELOG.md`, `keywords`, and `categories` metadata.
