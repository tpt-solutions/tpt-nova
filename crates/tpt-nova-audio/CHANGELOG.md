# Changelog - tpt-nova-audio

All notable changes to this crate are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/). Workspace-wide history is in
[../../CHANGELOG.md](../../CHANGELOG.md).

## [Unreleased]

## [0.1.0] - 2026-12-25

### Changed
- Playback no longer uses rodio's device sink or `SpatialPlayer`. Voices are mixed in `output.rs` and sent to the OS through `tpt-av-audio-io` (MIT OR Apache-2.0). `cpal` is no longer in the dependency tree, so the Apache-2.0-only exception is removed. Positional voices use linear pan from `Mixer::spatial_gain` in place of rodio's binaural panning. Music is decoded fully into memory.
- Linux output goes through PipeWire's `pw-cat` tool (`tpt-av-audio-io`). A native PipeWire or ALSA backend is still to do.
- Renamed the package from `nova-audio` to `tpt-nova-audio` (workspace-wide `tpt-nova-` crate prefix).
- rodio is narrowed to the `lewton` (Ogg Vorbis) and `minimp3` (MP3) decoders. The `symphonia` decoder stack is removed (MPL-2.0).

### Added
- `examples/tone.rs`: plays a 440 Hz test tone through the default output device. With no device, it reports that and exits. CI runs it on Ubuntu, Windows, and macOS as a smoke test.
- In-house WAV decoder (`wav.rs`). rodio's own WAV path needs `hound`, which is Apache-2.0 only.
- FLAC decoding (`flac.rs`) through `tpt-av-cadence-flac` from the tpt-cadence suite (MIT OR Apache-2.0), pinned to a commit in `Cargo.toml`, with an integration test and a CC0 fixture.
- Per-crate `README.md`, `CHANGELOG.md`, `keywords`, and `categories` metadata.
