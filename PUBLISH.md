# Publishing TPT Nova to crates.io

Release tracker and upload order for the workspace crates at version `0.1.0`.
Background, blocker history and rollback notes live in
[docs/crates-io-release.md](docs/crates-io-release.md). This file is the working checklist.

Last verified: 2026-12-24, from `cargo metadata` (normal dependencies only; dev-dependencies
are stripped on publish).

**Publishing is irreversible.** A version can be yanked but never deleted or overwritten.
Run every dry run before the real publish.

## Status

| Item | State |
|------|-------|
| Publish candidates | 25 (`tpt-nova-xtask` is `publish = false`; `templates/*` and `crates/vendor/*` are `publish = false`) |
| Crates published so far | 0 of 25 |
| Blocked by a git dependency | 1: `tpt-nova-audio` (`tpt-av-audio-io`, `tpt-av-audio-utils` are git-only) |
| Open decisions | 2: `tpt-nova-app` and `tpt-nova-gameplay-example`, publish or keep internal |
| Release commit | not yet chosen |

## Upload order

A crate can be published only after every crate in a lower tier is live on crates.io.
Within a tier, order does not matter. Tick a box only after `cargo publish` succeeds
and the version shows in the index.

| Tier | Crate | Internal deps (normal) | Published | Done |
|------|-------|------------------------|-----------|------|
| 0 | `tpt-nova-ecs` | none | — | [ ] |
| 0 | `tpt-nova-ui` | none | — | [ ] |
| 0 | `tpt-nova-input` | none (`tpt-window-core` from crates.io) | — | [ ] |
| 0 | `tpt-nova-export` | none | — | [ ] |
| 0 | `tpt-nova-rag` | none | — | [ ] |
| 1 | `tpt-nova-anim` | ecs | — | [ ] |
| 1 | `tpt-nova-drivers` | ecs | — | [ ] |
| 1 | `tpt-nova-neural-materials` | ecs | — | [ ] |
| 1 | `tpt-nova-overlay` | ecs | — | [ ] |
| 1 | `tpt-nova-physics` | ecs | — | [ ] |
| 1 | `tpt-nova-scripting` | ecs | — | [ ] |
| 1 | `tpt-nova-scripting-embedded` | ecs | — | [ ] |
| 1 | `tpt-nova-telemetry` | ecs | — | [ ] |
| 2 | `tpt-nova-render` | ecs, ui, neural-materials | — | [ ] |
| 2 | `tpt-nova-ingest` | ecs, anim | — | [ ] |
| 2 | `tpt-nova-editor` | ecs, physics, ui | — | [ ] |
| 2 | `tpt-nova-gameplay-example` | ecs, input, physics, scripting | — | [ ] |
| 3 | `tpt-nova-scene` | ecs, anim, ingest, physics | — | [ ] |
| 3 | `tpt-nova-scene-graph` | ecs, anim, render | — | [ ] |
| 3 | `tpt-nova-splat` | ecs, ingest, overlay, telemetry | — | [ ] |
| 3 | `tpt-nova-videocap` | ecs, ingest | — | [ ] |
| 4 | `tpt-nova-agent-api` | ecs, overlay, rag, splat, telemetry | — | [ ] |
| 5 | `tpt-nova-sample-game` | ecs, agent-api, export, ingest, scene, splat | — | [ ] |
| 5 | `tpt-nova-app` | agent-api, ecs, editor, input, neural-materials, overlay, render, scene, splat, telemetry, ui | — | [ ] |
| — | `tpt-nova-audio` | blocked (git) — publish after its deps; then tier 1 | — | [ ] |

Tier 0 has 5 crates, tier 1 has 8, tier 2 has 4, tier 3 has 4, tier 4 has 1, tier 5 has 2, and
`tpt-nova-audio` is held back. That makes 25.

Note: `tpt-nova-scene` sits in tier 3 because it depends on `ingest` (tier 2). `tpt-nova-app`
sits in tier 5 because it depends on `agent-api` (tier 4). `tpt-nova-rag` has no internal
dependencies, so it is tier 0. The older table in `docs/crates-io-release.md` has these three
wrong, so follow this file.

## Pre-release gates

Do these once, before tier 0.

- [ ] Release commit chosen and checked out clean (`git status` shows nothing unexpected).
- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] Per-crate `CHANGELOG.md` has a `0.1.0` entry, and the root `CHANGELOG.md` matches.
- [ ] `cargo package -p <crate> --list` shows no stray files (`target/`, local assets) for each crate.
- [ ] Each of the 25 crate names is free on crates.io, or already owned by us.
- [ ] Decide `tpt-nova-app` and `tpt-nova-gameplay-example`: publish, or set `publish = false`
      and remove them from the table.
- [ ] `cargo login` run by the maintainer in a local terminal. Do not store the token in the repo.

## Per-crate procedure

Repeat for each row, in table order:

1. `cargo publish -p <crate> --dry-run`. It must pass. For tier 1 and up, a "no matching
   package" error for an unpublished internal dependency means the lower tier is not finished.
   Stop there.
2. `cargo publish -p <crate>`
3. Wait until the version is visible: `cargo info <crate>@0.1.0`, or retry the next dry run.
4. Record it in the Release log below and tick the box.

If a crate fails partway through a tier, stop. Fix the cause, then continue from the first
unpublished crate. Never publish a crate whose dependency is not yet live.

## After the release

- [ ] Tag the release commit `v0.1.0` and push the tag. Confirm with the maintainer first.
- [ ] Confirm each crate's docs build on docs.rs.
- [ ] Update install instructions in `README.md` to show the crates.io versions.
- [ ] Record the published versions and dates in `CHANGELOG.md`.

## Release log

Add one line per successful publish.

| Date (YYYY-MM-DD) | Crate | Version | Result | Notes |
|-------------------|-------|---------|--------|-------|
| — | — | — | — | No publishes yet |

## Rollback

- Yank a bad version: `cargo yank --version 0.1.0 -p <crate>`. A yank blocks new dependents
  but keeps existing lockfiles working.
- A fix needs a new version (`0.1.1`). The publish order does not change.
