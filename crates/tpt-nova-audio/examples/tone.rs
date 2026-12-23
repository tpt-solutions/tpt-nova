//! Plays a 440 Hz tone for about a second through the default output device.
//!
//! Run: `cargo run -p tpt-nova-audio --example tone`
//! With no output device the engine stays silent and the example says so.

use std::time::Duration;

use tpt_nova_audio::{AudioEngine, Sound};

/// A 16-bit mono WAV holding `seconds` of a sine at `hz`.
fn sine_wav(hz: f32, seconds: f32, sample_rate: u32) -> Vec<u8> {
    let n = (seconds * sample_rate as f32) as usize;
    let data_len = (n * 2) as u32;
    let mut v = Vec::with_capacity(44 + n * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&sample_rate.to_le_bytes());
    v.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let t = i as f32 / sample_rate as f32;
        let s = (t * hz * std::f32::consts::TAU).sin() * 0.3;
        v.extend_from_slice(&((s * i16::MAX as f32) as i16).to_le_bytes());
    }
    v
}

fn main() {
    env_logger_init();
    let mut engine = AudioEngine::new();
    if !engine.is_active() {
        println!("no output device: the engine is silent (see the log above)");
        return;
    }
    let tone = Sound::from_bytes(sine_wav(440.0, 1.0, 44_100));
    if engine.play_sfx(&tone, 1.0) {
        println!("playing a 440 Hz tone for about 1 second");
    }
    let end = std::time::Instant::now() + Duration::from_millis(1_300);
    while std::time::Instant::now() < end {
        engine.update();
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("done: {} voice(s) still active", engine.active_sfx());
}

fn env_logger_init() {
    // The engine logs through `log`; print warnings to stderr without extra dependencies.
    struct Stderr;
    impl log::Log for Stderr {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= log::Level::Warn
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                eprintln!("[{}] {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Stderr = Stderr;
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Warn));
}
