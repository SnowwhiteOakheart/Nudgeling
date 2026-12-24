//! Microphone capture and speaker playback (cpal).
//!
//! cpal streams are not `Send`, so each lives on its own OS thread; the rest
//! of the daemon talks to them through channels and a small shared queue.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::vad::VAD_SAMPLE_RATE;
use crate::wav::{Pcm, resample};

/// Audio device errors.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// No default device.
    #[error("no default {0} device")]
    NoDevice(&'static str),
    /// Device or stream setup failed.
    #[error("audio {what} failed: {message}")]
    Device {
        /// Operation.
        what: &'static str,
        /// Backend message.
        message: String,
    },
    /// Sample format other than f32/i16.
    #[error("unsupported sample format {0:?}")]
    Format(SampleFormat),
}

fn device_err(what: &'static str) -> impl Fn(cpal::Error) -> AudioError {
    move |e| AudioError::Device {
        what,
        message: e.to_string(),
    }
}

fn mix_to_mono<T: Copy>(data: &[T], channels: usize, to_f32: impl Fn(T) -> f32) -> Vec<f32> {
    let ch = channels.max(1);
    #[allow(clippy::cast_precision_loss)]
    data.chunks(ch)
        .map(|frame| frame.iter().map(|s| to_f32(*s)).sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Hears what the speakers play: mono samples and their rate go to `hear` for
/// as long as the stream lives. Only on Windows; elsewhere an output cannot be
/// opened for listening.
pub(crate) fn listen_to_output(
    mut hear: impl FnMut(&[f32], u32) + Send + 'static,
) -> Result<cpal::Stream, AudioError> {
    if !cfg!(windows) {
        return Err(AudioError::NoDevice("output for listening"));
    }
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(AudioError::NoDevice("output"))?;
    let supported = device
        .default_output_config()
        .map_err(device_err("output config"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let (channels, rate) = (usize::from(config.channels), config.sample_rate);
    let err_fn = |e: cpal::Error| tracing::debug!(%e, "listening to the speakers");
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
            config,
            move |data, _| hear(&mix_to_mono(data, channels, |s| s), rate),
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
            config,
            move |data, _| {
                let to_f32 = |s| f32::from(s) / 32768.0;
                hear(&mix_to_mono(data, channels, to_f32), rate);
            },
            err_fn,
            None,
        ),
        other => return Err(AudioError::Format(other)),
    }
    .map_err(device_err("listening"))?;
    stream.play().map_err(device_err("listening start"))?;
    Ok(stream)
}

/// Running microphone capture. Stops when dropped.
#[derive(Debug)]
pub struct MicCapture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Device name for logs.
    pub device_name: String,
}

impl MicCapture {
    /// Opens the default input device. The receiver yields 16 kHz mono chunks.
    ///
    /// # Errors
    /// [`AudioError`] if no device or no supported format is available.
    pub fn start() -> Result<(Self, UnboundedReceiver<Vec<f32>>), AudioError> {
        let (tx, rx) = unbounded_channel::<Vec<f32>>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<String, AudioError>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("nudgeling-mic".into())
            .spawn(move || {
                let stream = match open_input(tx) {
                    Ok((stream, name)) => {
                        let _ = ready_tx.send(Ok(name));
                        stream
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                while !stop_thread.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
            })
            .map_err(|e| AudioError::Device {
                what: "thread spawn",
                message: e.to_string(),
            })?;
        let device_name = ready_rx
            .recv()
            .map_err(|_| AudioError::NoDevice("input"))??;
        Ok((
            Self {
                stop,
                thread: Some(thread),
                device_name,
            },
            rx,
        ))
    }
}

impl Drop for MicCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn open_input(tx: UnboundedSender<Vec<f32>>) -> Result<(cpal::Stream, String), AudioError> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or(AudioError::NoDevice("input"))?;
    let name = device
        .description()
        .map(|d| d.to_string())
        .unwrap_or_else(|_| "default input".into());
    let supported = device
        .default_input_config()
        .map_err(device_err("input config"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let err_fn = |e: cpal::Error| tracing::warn!(%e, "microphone stream error");
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
            config,
            move |data, _| {
                let mono = mix_to_mono(data, channels, |s| s);
                let _ = tx.send(resample(&mono, rate, VAD_SAMPLE_RATE));
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
            config,
            move |data, _| {
                let mono = mix_to_mono(data, channels, |s| f32::from(s) / 32768.0);
                let _ = tx.send(resample(&mono, rate, VAD_SAMPLE_RATE));
            },
            err_fn,
            None,
        ),
        other => return Err(AudioError::Format(other)),
    }
    .map_err(device_err("input stream"))?;
    stream.play().map_err(device_err("input start"))?;
    tracing::info!(device = %name, rate, channels, ?format, "microphone open");
    Ok((stream, name))
}

/// Playback notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackEvent {
    /// The first sample of clip `id` reached the device.
    Started(u64),
    /// Clip `id` finished playing.
    Finished(u64),
}

#[derive(Debug)]
struct Clip {
    id: u64,
    samples: Vec<f32>,
    pos: usize,
}

#[derive(Debug, Default)]
struct Queue {
    clips: VecDeque<Clip>,
}

/// Speaker output with a clip queue. Stops when dropped.
#[derive(Debug)]
pub struct Speaker {
    queue: Arc<Mutex<Queue>>,
    device_rate: u32,
    muted: AtomicBool,
    /// Shared with the audio thread.
    volume: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Silence appended after each clip (natural pause between sentences).
const CLIP_GAP_MS: u32 = 150;

impl Speaker {
    /// Opens the default output device.
    ///
    /// # Errors
    /// [`AudioError`] if no device or no supported format is available.
    pub fn start() -> Result<(Self, UnboundedReceiver<PlaybackEvent>), AudioError> {
        let (events_tx, events_rx) = unbounded_channel();
        let queue = Arc::new(Mutex::new(Queue::default()));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, AudioError>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let queue_thread = Arc::clone(&queue);
        let volume = Arc::new(AtomicU8::new(100));
        let volume_thread = Arc::clone(&volume);
        let thread = std::thread::Builder::new()
            .name("nudgeling-speaker".into())
            .spawn(move || {
                let stream = match open_output(queue_thread, volume_thread, events_tx) {
                    Ok((stream, rate)) => {
                        let _ = ready_tx.send(Ok(rate));
                        stream
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                while !stop_thread.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
            })
            .map_err(|e| AudioError::Device {
                what: "thread spawn",
                message: e.to_string(),
            })?;
        let device_rate = ready_rx
            .recv()
            .map_err(|_| AudioError::NoDevice("output"))??;
        Ok((
            Self {
                queue,
                device_rate,
                muted: AtomicBool::new(false),
                volume,
                stop,
                thread: Some(thread),
            },
            events_rx,
        ))
    }

    /// Plays clips queued from now on without sound, with unchanged timing.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// How loud it plays, in percent; also what is playing right now.
    pub fn set_volume(&self, percent: u8) {
        self.volume.store(percent.min(100), Ordering::Relaxed);
    }

    /// Queues a clip; `PlaybackEvent::Started(id)` fires when it is heard.
    pub fn enqueue(&self, id: u64, pcm: &Pcm) {
        let mut samples = resample(&pcm.samples, pcm.sample_rate, self.device_rate);
        if self.muted.load(Ordering::Relaxed) {
            samples.fill(0.0);
        }
        samples.extend(std::iter::repeat_n(
            0.0,
            (self.device_rate * CLIP_GAP_MS / 1000) as usize,
        ));
        self.lock().clips.push_back(Clip {
            id,
            samples,
            pos: 0,
        });
    }

    /// Drops all queued and playing clips (barge-in). Returns their ids.
    pub fn stop_all(&self) -> Vec<u64> {
        self.lock().clips.drain(..).map(|c| c.id).collect()
    }

    /// `true` when nothing is queued or playing.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.lock().clips.is_empty()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Fills `out` (interleaved, `channels`) from the clip queue.
fn fill(
    queue: &Mutex<Queue>,
    events: &UnboundedSender<PlaybackEvent>,
    out: &mut [f32],
    channels: usize,
    volume: u8,
) {
    let gain = gain(volume);
    let mut q = queue.lock().unwrap_or_else(PoisonError::into_inner);
    for frame in out.chunks_mut(channels.max(1)) {
        let sample = loop {
            let Some(clip) = q.clips.front_mut() else {
                break 0.0;
            };
            if clip.pos == 0 {
                let _ = events.send(PlaybackEvent::Started(clip.id));
            }
            if let Some(&s) = clip.samples.get(clip.pos) {
                clip.pos += 1;
                break s;
            }
            let id = clip.id;
            q.clips.pop_front();
            let _ = events.send(PlaybackEvent::Finished(id));
        };
        frame.fill(sample * gain);
    }
}

/// Amplitude for a volume in percent. Squared: that is closer to how loud it
/// sounds.
fn gain(percent: u8) -> f32 {
    (f32::from(percent.min(100)) / 100.0).powi(2)
}

fn open_output(
    queue: Arc<Mutex<Queue>>,
    volume: Arc<AtomicU8>,
    events: UnboundedSender<PlaybackEvent>,
) -> Result<(cpal::Stream, u32), AudioError> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or(AudioError::NoDevice("output"))?;
    let supported = device
        .default_output_config()
        .map_err(device_err("output config"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let err_fn = |e: cpal::Error| tracing::warn!(%e, "speaker stream error");
    let stream = match format {
        SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
            config,
            move |out, _| {
                fill(
                    &queue,
                    &events,
                    out,
                    channels,
                    volume.load(Ordering::Relaxed),
                )
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream::<i16, _, _>(
            config,
            move |out, _| {
                let mut tmp = vec![0.0f32; out.len()];
                fill(
                    &queue,
                    &events,
                    &mut tmp,
                    channels,
                    volume.load(Ordering::Relaxed),
                );
                for (o, s) in out.iter_mut().zip(tmp) {
                    #[allow(clippy::cast_possible_truncation)]
                    let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                    *o = v;
                }
            },
            err_fn,
            None,
        ),
        other => return Err(AudioError::Format(other)),
    }
    .map_err(device_err("output stream"))?;
    stream.play().map_err(device_err("output start"))?;
    tracing::info!(rate, channels, ?format, "speaker open");
    Ok((stream, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_plays_clips_in_order_and_reports_events() {
        let queue = Mutex::new(Queue::default());
        queue.lock().expect("lock").clips.push_back(Clip {
            id: 1,
            samples: vec![0.5; 3],
            pos: 0,
        });
        queue.lock().expect("lock").clips.push_back(Clip {
            id: 2,
            samples: vec![-0.5; 2],
            pos: 0,
        });
        let (tx, mut rx) = unbounded_channel();
        let mut out = vec![9.0f32; 14]; // 7 stereo frames
        fill(&queue, &tx, &mut out, 2, 100);
        assert_eq!(
            out,
            vec![
                0.5, 0.5, 0.5, 0.5, 0.5, 0.5, -0.5, -0.5, -0.5, -0.5, 0.0, 0.0, 0.0, 0.0
            ]
        );
        let mut events = Vec::new();
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        assert_eq!(
            events,
            vec![
                PlaybackEvent::Started(1),
                PlaybackEvent::Finished(1),
                PlaybackEvent::Started(2),
                PlaybackEvent::Finished(2)
            ]
        );
    }

    #[test]
    fn mono_mix_averages_channels() {
        assert_eq!(
            mix_to_mono(&[1.0f32, 0.0, 0.5, 0.5], 2, |s| s),
            vec![0.5, 0.5]
        );
    }
}
