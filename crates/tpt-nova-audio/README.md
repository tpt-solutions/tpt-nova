# tpt-nova-audio

> 2D and 3D audio for TPT Nova: SFX one-shots, looping music, bus-based volume mixing, and positional (spatial) sources

2D and 3D audio: one-shot SFX, looping music, bus-based mixing, and positional sources. Voices are mixed in this crate and sent to the OS through `tpt-av-audio-io` (WASAPI on Windows, CoreAudio on macOS, PipeWire via `pw-cat` on Linux). Degrades to a no-op on headless machines.

Part of [TPT Nova](../../README.md), the AI-native, ECS-based real-time engine.

## Decoding

| Format | Decoder |
|--------|---------|
| WAV | In-house (`wav.rs`). rodio's WAV path needs `hound`, which is Apache-2.0 only. |
| FLAC | `tpt-av-cadence-flac` (`flac.rs`), from the tpt-cadence suite, pinned to a commit. |
| Ogg Vorbis | `lewton`, through rodio's decoder. |
| MP3 | `minimp3`, through rodio's decoder. |

rodio runs with `default-features = false`, enabling only `lewton` and `minimp3`. It does not
use its `playback` feature, so `cpal` is not in the build. The `symphonia` decoder stack is not used.

## Output

`output.rs` opens the default device with `tpt-av-audio-io`. Each voice is decoded to stereo at
48 kHz, and the driver thread mixes the voices in its callback. Positional voices use the
distance and pan model in `mixer.rs` (linear pan, not HRTF). Music is decoded fully into memory
when it starts.

Run `cargo run -p tpt-nova-audio --example tone` to play a 440 Hz tone on the default device.
CI runs the same example on Ubuntu, Windows, and macOS. It checks that output opens and shuts down cleanly;
it does not check that sound is heard. A listening check on each platform is still open in `todo.md`.

## Testing

```sh
cargo test -p tpt-nova-audio
```

## License

Dual-licensed under either of [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
