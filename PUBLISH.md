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
| Crates published so far | 23 of 25 (21 on 2026-12-24, `tpt-nova-audio` and `tpt-nova-scene-graph` on 2026-12-25) |
| Held back (decision needed) | `tpt-nova-app` and `tpt-nova-gameplay-example` (recommended: `publish = false` for both; see the commit message) |
| Blocked | none. `tpt-nova-audio` was unblocked when `tpt-av-audio-io` and `tpt-av-audio-utils` 0.1.0 went live on crates.io. |
| Release commit | not chosen. The 21 publishes used the uncommitted working tree (`--allow-dirty`). Commit the release changes, then tag. |

## Upload order

A crate can be published only after every crate in a lower tier is live on crates.io.
Within a tier, order does not matter. Tick a box only after `cargo publish` succeeds
and the version shows in the index.

| Tier | Crate | Internal deps (normal) | Published | Done |
|------|-------|------------------------|-----------|------|
| 0 | `tpt-nova-ecs` | none | 2026-12-24 | [x] |
| 0 | `tpt-nova-ui` | none | 2026-12-24 | [x] |
| 0 | `tpt-nova-input` | none (`tpt-window-core` from crates.io) | 2026-12-24 | [x] |
| 0 | `tpt-nova-export` | none | 2026-12-24 | [x] |
| 0 | `tpt-nova-rag` | none | 2026-12-24 | [x] |
| 1 | `tpt-nova-anim` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-drivers` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-neural-materials` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-overlay` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-physics` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-scripting` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-scripting-embedded` | ecs | 2026-12-24 | [x] |
| 1 | `tpt-nova-telemetry` | ecs | 2026-12-24 | [x] |
| 2 | `tpt-nova-render` | ecs, ui, neural-materials | 2026-12-24 | [x] |
| 2 | `tpt-nova-ingest` | ecs, anim | 2026-12-24 | [x] |
| 2 | `tpt-nova-editor` | ecs, physics, ui | 2026-12-24 | [x] |
| 2 | `tpt-nova-gameplay-example` | ecs, input, physics, scripting | — | [ ] held (decision) |
| 3 | `tpt-nova-scene` | ecs, anim, ingest, physics | 2026-12-24 | [x] |
| 3 | `tpt-nova-scene-graph` | ecs, anim, render | 2026-12-25 | [x] |
| 3 | `tpt-nova-splat` | ecs, ingest, overlay, telemetry | 2026-12-24 | [x] |
| 3 | `tpt-nova-videocap` | ecs, ingest | 2026-12-24 | [x] |
| 4 | `tpt-nova-agent-api` | ecs, overlay, rag, splat, telemetry | 2026-12-24 | [x] |
| 5 | `tpt-nova-sample-game` | ecs, agent-api, export, ingest, scene, splat | 2026-12-24 | [x] |
| 5 | `tpt-nova-app` | agent-api, ecs, editor, input, neural-materials, overlay, render, scene, splat, telemetry, ui | — | [ ] held (decision) |
| — | `tpt-nova-audio` | none internal; depends on tpt-av-audio-io, tpt-av-audio-utils, tpt-av-cadence-core, tpt-av-cadence-flac (all on crates.io) | 2026-12-25 | [x] |

Tier 0 has 5 crates, tier 1 has 8, tier 2 has 4, tier 3 has 4, tier 4 has 1, tier 5 has 2, and
`tpt-nova-audio` is a standalone row. That makes 25. Published: 23. Held: 2 (gameplay-example, app).

Note: `tpt-nova-scene` sits in tier 3 because it depends on `ingest` (tier 2). `tpt-nova-app`
sits in tier 5 because it depends on `agent-api` (tier 4). `tpt-nova-rag` has no internal
dependencies, so it is tier 0. The older table in `docs/crates-io-release.md` has these three
wrong, so follow this file.

## Pre-release gates

Do these once, before tier 0.

- [ ] Release commit chosen and checked out clean (`git status` shows nothing unexpected).
      Not done: the publishes used the uncommitted tree.
- [x] `cargo fmt --check` (passes, 2026-12-24)
- [x] `cargo clippy --workspace --all-targets -- -D warnings` (passes)
- [x] `cargo test --workspace --no-fail-fast` (569 passed). One earlier run failed
      `tests::channel_rejects_too_many_commands` in `tpt-nova-agent-api`; five reruns passed.
      The test should get a unique temp path per run.
- [ ] Per-crate `CHANGELOG.md` has a `0.1.0` entry, and the root `CHANGELOG.md` matches.
      Done for the 21 published crates and the root. Not done for `gameplay-example`
      and `app`, which stay `[Unreleased]`.
- [ ] `cargo package -p <crate> --list` shows no stray files (`target/`, local assets) for each crate.
      Checked for the five tier-0 crates only.
- [x] Each of the 25 crate names is free on crates.io, or already owned by us (all 404 before the first publish).
- [ ] Decide `tpt-nova-app` and `tpt-nova-gameplay-example`: publish, or set `publish = false`
      and remove them from the table.
- [x] `cargo login` run by the maintainer in a local terminal. Publishing used the stored token in the
      local credentials file. The token is not in the repo.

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

crates.io rate-limits new-crate creation. After a burst of five, each new crate waited about
10 minutes, and the server answered HTTP 429 until then. Wait and retry. Stop on any other error.

## After the release

- [ ] Tag the release commit `v0.1.0` and push the tag. Confirm with the maintainer first.
- [ ] Confirm each crate's docs build on docs.rs.
- [ ] Update install instructions in `README.md` to show the crates.io versions.
- [ ] Record the published versions and dates in `CHANGELOG.md`. Root changelog has a
      publish note; per-crate changelogs are dated 2026-12-24.

## Release log

Add one line per successful publish.

| Date (YYYY-MM-DD) | Crate | Version | Result | Notes |
|-------------------|-------|---------|--------|-------|
| 2026-12-24 | `tpt-nova-ecs` | 0.1.0 | published | tier 0 |
| 2026-12-24 | `tpt-nova-input` | 0.1.0 | published | tier 0 |
| 2026-12-24 | `tpt-nova-ui` | 0.1.0 | published | tier 0 |
| 2026-12-24 | `tpt-nova-export` | 0.1.0 | published | tier 0 |
| 2026-12-24 | `tpt-nova-rag` | 0.1.0 | published | tier 0 |
| 2026-12-24 | `tpt-nova-telemetry` | 0.1.0 | published | tier 1; after one 429 wait |
| 2026-12-24 | `tpt-nova-anim` | 0.1.0 | published | tier 1; after 429 waits |
| 2026-12-24 | `tpt-nova-drivers` | 0.1.0 | published | tier 1. Published before the older tracker's "confirm release intent" note was checked. Yank if unwanted. |
| 2026-12-24 | `tpt-nova-neural-materials` | 0.1.0 | published | tier 1; after 429 waits |
| 2026-12-24 | `tpt-nova-overlay` | 0.1.0 | published | tier 1; after 429 waits |
| 2026-12-24 | `tpt-nova-physics` | 0.1.0 | published | tier 1; after 429 waits |
| 2026-12-24 | `tpt-nova-scripting` | 0.1.0 | published | tier 1; after 429 waits |
| 2026-12-24 | `tpt-nova-scripting-embedded` | 0.1.0 | published | tier 1; after 429 waits |
| 2026-12-24 | `tpt-nova-render` | 0.1.0 | published | tier 2; after 429 waits |
| 2026-12-24 | `tpt-nova-ingest` | 0.1.0 | published | tier 2; after 429 waits |
| 2026-12-24 | `tpt-nova-editor` | 0.1.0 | published | tier 2; after 429 waits |
| 2026-12-24 | `tpt-nova-scene` | 0.1.0 | published | tier 3; after 429 waits |
| 2026-12-24 | `tpt-nova-splat` | 0.1.0 | published | tier 3; after 429 waits |
| 2026-12-24 | `tpt-nova-videocap` | 0.1.0 | published | tier 3; after 429 waits |
| 2026-12-24 | `tpt-nova-agent-api` | 0.1.0 | published | tier 4; after 429 waits |
| 2026-12-24 | `tpt-nova-sample-game` | 0.1.0 | published | tier 5; after 429 waits |
| 2026-12-25 | `tpt-nova-audio` | 0.1.0 | published | after tpt-av-audio-io and tpt-av-audio-utils 0.1.0 went live; dry run passed |
| 2026-12-25 | `tpt-nova-scene-graph` | 0.1.0 | published | tier 3; confirmed for release by the maintainer |

## Rollback

- Yank a bad version: `cargo yank --version 0.1.0 -p <crate>`. A yank blocks new dependents
  but keeps existing lockfiles working.
- A fix needs a new version (`0.1.1`). The publish order does not change.
