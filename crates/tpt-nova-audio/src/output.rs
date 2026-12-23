//! Playback: mixes voices in our own code and sends them to the OS through
//! `tpt-av-audio-io` (WASAPI on Windows, CoreAudio on macOS, PipeWire via `pw-cat`
//! on Linux).
//!
//! Each voice is decoded to stereo at [`OUTPUT_RATE`] before it starts. The engine
//! thread sends commands over a channel, and the driver thread drains them without
//! blocking, so the callback never waits on the engine.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use tpt_av_audio_io::backend::default_backend;
use tpt_av_audio_io::{default_output_device, OutputStream, StreamConfig, StreamHandle};
use tpt_av_audio_utils::AudioBuffer;

/// Sample rate of the output stream, in Hz. Sources at other rates are resampled.
pub const OUTPUT_RATE: u32 = 48_000;
/// Output channel count (stereo).
pub const OUTPUT_CHANNELS: u16 = 2;

/// One voice to start on the driver thread.
pub(crate) struct Playing {
    pub id: u64,
    /// Interleaved stereo samples at [`OUTPUT_RATE`].
    pub samples: Vec<f32>,
    pub looping: bool,
    pub left: f32,
    pub right: f32,
    /// Set by the driver when a non-looping voice finishes.
    pub done: Arc<AtomicBool>,
}

pub(crate) enum Command {
    Start(Playing),
    Gain { id: u64, left: f32, right: f32 },
    Stop { id: u64 },
}

/// A running output stream and the sender that feeds it.
pub(crate) struct Output {
    _stream: StreamHandle,
    tx: mpsc::Sender<Command>,
}

impl Output {
    /// Open the default output device. `None` when there is no device or backend,
    /// which the engine treats as silent.
    pub fn open_default() -> Option<Output> {
        let device = match default_output_device() {
            Ok(d) => d,
            Err(e) => {
                log::warn!("tpt-nova-audio: no output device ({e}); running silent");
                return None;
            }
        };
        let config = StreamConfig {
            sample_rate: OUTPUT_RATE,
            channels: OUTPUT_CHANNELS,
            buffer_size: 512,
        };
        let backend = match default_backend() {
            Ok(b) => b,
            Err(e) => {
                log::warn!("tpt-nova-audio: no audio backend ({e}); running silent");
                return None;
            }
        };
        let writer = match backend.open_output_writer(&device, config) {
            Ok(w) => w,
            Err(e) => {
                log::warn!("tpt-nova-audio: cannot open output ({e}); running silent");
                return None;
            }
        };
        let (tx, rx) = mpsc::channel();
        let mut mixer = Renderer {
            rx,
            voices: Vec::new(),
        };
        let stream = match OutputStream::start(
            &device,
            config,
            writer,
            Box::new(move |buf: &mut AudioBuffer| mixer.render(buf)),
        ) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("tpt-nova-audio: cannot start output ({e}); running silent");
                return None;
            }
        };
        Some(Output {
            _stream: stream,
            tx,
        })
    }

    pub fn send(&self, cmd: Command) {
        // A closed channel means the driver stopped; the engine then stays silent.
        let _ = self.tx.send(cmd);
    }
}

struct Live {
    id: u64,
    samples: Vec<f32>,
    cursor: usize,
    looping: bool,
    left: f32,
    right: f32,
    done: Arc<AtomicBool>,
}

/// Driver-side state: the live voices and the command queue.
struct Renderer {
    rx: mpsc::Receiver<Command>,
    voices: Vec<Live>,
}

impl Renderer {
    /// Fill `buf` with the sum of all live voices. Runs on the driver thread.
    fn render(&mut self, buf: &mut AudioBuffer) {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                Command::Start(p) => self.voices.push(Live {
                    id: p.id,
                    samples: p.samples,
                    cursor: 0,
                    looping: p.looping,
                    left: p.left,
                    right: p.right,
                    done: p.done,
                }),
                Command::Gain { id, left, right } => {
                    if let Some(v) = self.voices.iter_mut().find(|v| v.id == id) {
                        v.left = left;
                        v.right = right;
                    }
                }
                Command::Stop { id } => self.voices.retain(|v| v.id != id),
            }
        }
        buf.data.iter_mut().for_each(|s| *s = 0.0);
        let frames = buf.frames;
        let channels = buf.channels as usize;
        for v in &mut self.voices {
            let total_frames = v.samples.len() / OUTPUT_CHANNELS as usize;
            for f in 0..frames {
                if v.cursor >= total_frames {
                    if v.looping && total_frames > 0 {
                        v.cursor = 0;
                    } else {
                        v.done.store(true, Ordering::SeqCst);
                        break;
                    }
                }
                let src = v.cursor * OUTPUT_CHANNELS as usize;
                let (l, r) = (v.samples[src], v.samples[src + 1]);
                let dst = f * channels;
                buf.data[dst] += l * v.left;
                if channels > 1 {
                    buf.data[dst + 1] += r * v.right;
                }
                v.cursor += 1;
            }
        }
        self.voices.retain(|v| !v.done.load(Ordering::SeqCst));
    }
}

/// Convert an interleaved source with `channels` channels at `rate` Hz into stereo
/// at [`OUTPUT_RATE`]. Mono is duplicated to both ears. More than two channels keeps
/// the first two. Resampling is linear.
pub(crate) fn to_stereo_output_rate(interleaved: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    if channels == 0 || rate == 0 || interleaved.is_empty() {
        return Vec::new();
    }
    let in_frames = interleaved.len() / channels;
    let stereo: Vec<f32> = (0..in_frames)
        .flat_map(|f| {
            let base = f * channels;
            let l = interleaved[base];
            let r = if channels > 1 {
                interleaved[base + 1]
            } else {
                l
            };
            [l, r]
        })
        .collect();
    if rate == OUTPUT_RATE || in_frames < 2 {
        return stereo;
    }
    let out_frames = (in_frames as u64 * OUTPUT_RATE as u64 / rate as u64) as usize;
    let step = rate as f64 / OUTPUT_RATE as f64;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let pos = i as f64 * step;
        let i0 = (pos as usize).min(in_frames - 1);
        let i1 = (i0 + 1).min(in_frames - 1);
        let t = (pos - i0 as f64) as f32;
        for ch in 0..2 {
            let a = stereo[i0 * 2 + ch];
            let b = stereo[i1 * 2 + ch];
            out.push(a + (b - a) * t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_is_duplicated_to_stereo_at_the_output_rate() {
        let out = to_stereo_output_rate(&[0.5, -0.5], 1, OUTPUT_RATE);
        assert_eq!(out, vec![0.5, 0.5, -0.5, -0.5]);
    }

    #[test]
    fn stereo_passes_through_unchanged() {
        let src = [0.1, 0.2, 0.3, 0.4];
        assert_eq!(to_stereo_output_rate(&src, 2, OUTPUT_RATE), src.to_vec());
    }

    #[test]
    fn resampling_halves_the_length_at_half_the_rate() {
        // 24 kHz -> 48 kHz doubles the frame count.
        let src: Vec<f32> = (0..100).map(|i| i as f32).collect(); // 100 mono frames
        let out = to_stereo_output_rate(&src, 1, OUTPUT_RATE / 2);
        assert_eq!(out.len(), 200 * 2);
    }

    #[test]
    fn mixer_sums_voices_and_marks_finished_ones() {
        let (tx, rx) = mpsc::channel();
        let done = Arc::new(AtomicBool::new(false));
        tx.send(Command::Start(Playing {
            id: 1,
            samples: vec![1.0, 1.0, 1.0, 1.0], // two stereo frames
            looping: false,
            left: 0.5,
            right: 0.25,
            done: done.clone(),
        }))
        .unwrap();
        let mut mixer = Renderer {
            rx,
            voices: Vec::new(),
        };
        let mut buf = AudioBuffer::new(4, 2);
        mixer.render(&mut buf);
        assert_eq!(&buf.data[0..2], &[0.5, 0.25]);
        assert_eq!(&buf.data[2..4], &[0.5, 0.25]);
        assert_eq!(&buf.data[4..8], &[0.0; 4]); // past the end: silence
        assert!(done.load(Ordering::SeqCst));
        assert!(mixer.voices.is_empty());
    }

    #[test]
    fn looping_voice_wraps_and_stop_removes_it() {
        let (tx, rx) = mpsc::channel();
        let done = Arc::new(AtomicBool::new(false));
        tx.send(Command::Start(Playing {
            id: 7,
            samples: vec![0.5, 0.5], // one stereo frame
            looping: true,
            left: 1.0,
            right: 1.0,
            done: done.clone(),
        }))
        .unwrap();
        let mut mixer = Renderer {
            rx,
            voices: Vec::new(),
        };
        let mut buf = AudioBuffer::new(3, 2);
        mixer.render(&mut buf);
        assert!(buf.data.iter().all(|s| (*s - 0.5).abs() < 1e-6));
        assert!(!done.load(Ordering::SeqCst));
        tx.send(Command::Stop { id: 7 }).unwrap();
        mixer.render(&mut buf);
        assert!(buf.data.iter().all(|s| *s == 0.0));
    }
}
