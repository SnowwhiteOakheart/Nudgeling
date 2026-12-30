//! Microphone capture and speaker playback (cpal).
//!
//! cpal streams are not `Send`, so each lives on its own OS thread; the rest
//! of the daemon talks to them through channels and a small shared queue.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, StreamConfig};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use nudgeling_desktop::RawMicrophone;
use nudgeling_protocol::AudioUse;

use crate::devices::{DeviceChoice, Follower};
use crate::vad::VAD_SAMPLE_RATE;
use crate::wav::{Pcm, resample};

/// How often an audio thread looks whether it has to do something.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// A lost device is searched for this often.
const SEARCH_EVERY: Duration = Duration::from_secs(1);
/// Clips wait this long for another device, then they pass unheard. Otherwise
/// whoever waits for their end would wait forever.
const HOLD_CLIPS: Duration = Duration::from_secs(3);

/// Set by a stream that will not go on: its device is gone, or the user chose
/// another one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lost(Arc<AtomicBool>);

impl Lost {
    /// Takes note of an error of the stream; `false` if the stream goes on.
    pub(crate) fn hears(&self, error: &cpal::Error) -> bool {
        let goes_on = matches!(
            error.kind(),
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
        );
        if !goes_on {
            self.0.store(true, Ordering::Release);
        }
        !goes_on
    }

    fn set(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn is_set(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Keeps `first` until `stop`. Without one, or once it is lost or `is_outdated`, `open` is asked
/// for another one, again and again; meanwhile `without` gets the time since the loss.
pub(crate) fn keep_open<S>(
    stop: &AtomicBool,
    what: &str,
    first: Option<(S, Lost)>,
    mut is_outdated: impl FnMut() -> bool,
    mut open: impl FnMut() -> Result<(S, Lost), AudioError>,
    mut without: impl FnMut(Duration),
) {
    let mut since = Instant::now();
    // Just tried.
    let mut next = since + SEARCH_EVERY;
    let (mut stream, mut lost) = match first {
        Some((stream, lost)) => (Some(stream), lost),
        None => (None, Lost::default()),
    };
    let mut opened = since;
    while !stop.load(Ordering::Acquire) {
        if stream.is_some() && (lost.is_set() || is_outdated()) {
            tracing::info!(what, "audio device lost or changed, looking for another");
            stream = None;
            since = Instant::now();
            // One that is lost at once, over and over, is no reason to hurry.
            next = since.max(opened + SEARCH_EVERY);
        }
        if stream.is_none() && Instant::now() >= next {
            match open() {
                Ok((new, its_loss)) => {
                    stream = Some(new);
                    lost = its_loss;
                    opened = Instant::now();
                }
                Err(err) => {
                    tracing::debug!(what, %err, "no audio device yet");
                    next = Instant::now() + SEARCH_EVERY;
                }
            }
        }
        if stream.is_none() {
            without(since.elapsed());
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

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
) -> Result<(cpal::Stream, Lost), AudioError> {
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
    let lost = Lost::default();
    let loss = lost.clone();
    let err_fn = move |e: cpal::Error| {
        loss.hears(&e);
        tracing::debug!(%e, "listening to the speakers");
    };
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
    Ok((stream, lost))
}

/// Running microphone capture. Stops when dropped.
#[derive(Debug)]
pub struct MicCapture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    choice: DeviceChoice,
}

impl MicCapture {
    /// Opens the device of `choice`. The receiver yields 16 kHz mono chunks.
    /// If there is none yet, if it goes away or if the user chooses another one, that one is
    /// opened as soon as it is there; [`DeviceChoice::is_there`] tells.
    ///
    /// # Errors
    /// The system gives no thread.
    pub fn start(choice: DeviceChoice) -> Result<(Self, UnboundedReceiver<Vec<f32>>), AudioError> {
        let (tx, rx) = unbounded_channel::<Vec<f32>>();
        let (ready_tx, ready_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let its_choice = choice.clone();
        let thread = std::thread::Builder::new()
            .name("nudgeling-mic".into())
            .spawn(move || {
                let follower = Follower::new(AudioUse::Input, its_choice);
                let open = || {
                    follower.open(|device| {
                        let (id, is_raw) = follower.wish(device);
                        open_microphone(device, id.as_deref(), is_raw, &tx)
                    })
                };
                let first = open()
                    .inspect_err(|err| tracing::warn!(%err, "no microphone yet"))
                    .ok();
                let _ = ready_tx.send(());
                let is_outdated = || follower.is_outdated();
                keep_open(&stop_thread, "microphone", first, is_outdated, open, |_| {});
            })
            .map_err(|e| AudioError::Device {
                what: "thread spawn",
                message: e.to_string(),
            })?;
        let _ = ready_rx.recv();
        Ok((
            Self {
                stop,
                thread: Some(thread),
                choice,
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
        // Closed, nobody knows: it is tried again when it is wanted.
        self.choice.found(true);
    }
}

/// An open microphone; closed when dropped.
enum OpenMicrophone {
    Usual { _stream: cpal::Stream },
    Raw { _stream: RawMicrophone },
}

/// `id`: the device the user chose, none = that of the system.
fn open_microphone(
    device: &cpal::Device,
    id: Option<&str>,
    is_raw: bool,
    tx: &UnboundedSender<Vec<f32>>,
) -> Result<(OpenMicrophone, Lost), AudioError> {
    if is_raw {
        let (lost, tx) = (Lost::default(), tx.clone());
        let loss = lost.clone();
        let hear = move |data: &[f32], channels: usize, rate: u32| {
            let mono = mix_to_mono(data, channels, |s| s);
            let _ = tx.send(resample(&mono, rate, VAD_SAMPLE_RATE));
        };
        match RawMicrophone::open(id, hear, move || loss.set()) {
            Ok(stream) => {
                tracing::info!("microphone open, unprocessed");
                return Ok((OpenMicrophone::Raw { _stream: stream }, lost));
            }
            // Not every driver can do it, and hearing at all matters more.
            Err(err) => tracing::warn!(%err, "no unprocessed sound, the usual one instead"),
        }
    }
    let (stream, lost) = open_input(device, tx.clone())?;
    Ok((OpenMicrophone::Usual { _stream: stream }, lost))
}

fn open_input(
    device: &cpal::Device,
    tx: UnboundedSender<Vec<f32>>,
) -> Result<(cpal::Stream, Lost), AudioError> {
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
    let lost = Lost::default();
    let loss = lost.clone();
    let err_fn = move |e: cpal::Error| {
        if loss.hears(&e) {
            tracing::warn!(%e, "microphone stream error");
        }
    };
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
    Ok((stream, lost))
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
    pcm: Pcm,
    /// Position in the samples of `pcm`.
    at: f64,
    has_begun: bool,
    /// More of it is on its way.
    is_open: bool,
    /// Samples of the device that passed in silence, waiting for more.
    missed: u32,
}

impl Clip {
    /// The next sample for a device where one lasts `step` samples of `pcm`.
    /// `Some(None)` = the rest is not there yet, `None` = it is over.
    #[allow(clippy::option_option)]
    fn next(&mut self, step: f64) -> Option<Option<f32>> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = self.at as usize;
        let now = self.pcm.samples.get(index).copied();
        let then = self.pcm.samples.get(index + 1).copied();
        let (a, b) = match (now, then) {
            (Some(a), Some(b)) => (a, b),
            _ if self.is_open => {
                self.missed = self.missed.saturating_add(1);
                return Some(None);
            }
            (Some(a), None) => (a, a),
            (None, _) => return None,
        };
        #[allow(clippy::cast_possible_truncation)]
        let part = self.at.fract() as f32;
        self.at += step;
        Some(Some(a + (b - a) * part))
    }
}

#[derive(Debug)]
struct Queue {
    clips: VecDeque<Clip>,
    /// Sample rate of the device.
    rate: u32,
    /// So many want it to speak softly.
    soft: u32,
    /// How far down it is: 0 = normal, 1 = soft.
    softness: f32,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            clips: VecDeque::new(),
            // Until there is a device that has one: clips take their time.
            rate: 48_000,
            soft: 0,
            softness: 0.0,
        }
    }
}

/// Amplitude while it speaks softly.
const SOFT: f32 = 0.2;
/// Seconds from normal to soft and back; at once would click.
const SOFT_FADE: f32 = 0.12;

/// Speaker output with a clip queue. Stops when dropped.
#[derive(Debug)]
pub struct Speaker {
    queue: Arc<Mutex<Queue>>,
    muted: AtomicBool,
    /// Shared with the audio thread.
    volume: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    choice: DeviceChoice,
}

/// Silence appended after each clip (natural pause between sentences).
const CLIP_GAP_MS: u32 = 150;

impl Speaker {
    /// Opens the device of `choice`. If it goes away or the user chooses
    /// another one, that one plays the rest. If there is none yet, it is
    /// looked for until there is one.
    ///
    /// # Errors
    /// The system gives no thread.
    pub fn start(
        choice: DeviceChoice,
    ) -> Result<(Self, UnboundedReceiver<PlaybackEvent>), AudioError> {
        let (events_tx, events_rx) = unbounded_channel();
        let queue = Arc::new(Mutex::new(Queue::default()));
        let (ready_tx, ready_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let queue_thread = Arc::clone(&queue);
        let volume = Arc::new(AtomicU8::new(100));
        let volume_thread = Arc::clone(&volume);
        let its_choice = choice.clone();
        let thread = std::thread::Builder::new()
            .name("nudgeling-speaker".into())
            .spawn(move || {
                let follower = Follower::new(AudioUse::Output, its_choice);
                let open = || {
                    follower.open(|device| {
                        open_output(
                            device,
                            Arc::clone(&queue_thread),
                            Arc::clone(&volume_thread),
                            events_tx.clone(),
                        )
                    })
                };
                let first = open()
                    .inspect_err(|err| tracing::warn!(%err, "no audio output yet"))
                    .ok();
                let _ = ready_tx.send(());
                let mut unheard = Unheard::default();
                let is_outdated = || follower.is_outdated();
                keep_open(&stop_thread, "speaker", first, is_outdated, open, |since| {
                    unheard.pass(&queue_thread, &events_tx, since);
                });
            })
            .map_err(|e| AudioError::Device {
                what: "thread spawn",
                message: e.to_string(),
            })?;
        let _ = ready_rx.recv();
        Ok((
            Self {
                queue,
                muted: AtomicBool::new(false),
                volume,
                stop,
                thread: Some(thread),
                choice,
            },
            events_rx,
        ))
    }

    /// Whether anybody can hear it: there is a device.
    #[must_use]
    pub fn has_device(&self) -> bool {
        self.choice.is_there()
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
    pub fn enqueue(&self, id: u64, pcm: Pcm) {
        self.begin(id, pcm);
        self.finish(id);
    }

    /// Queues the beginning of a clip. [`Self::append`] adds to it, also while
    /// it plays; it ends only after [`Self::finish`].
    pub fn begin(&self, id: u64, mut pcm: Pcm) {
        self.hush(&mut pcm.samples);
        self.lock().clips.push_back(Clip {
            id,
            pcm,
            at: 0.0,
            has_begun: false,
            is_open: true,
            missed: 0,
        });
    }

    /// The next piece of clip `id`; nothing happens if that was dropped.
    pub fn append(&self, id: u64, pcm: &Pcm) {
        let rate = |queue: &Queue| {
            let clip = queue.clips.iter().find(|c| c.id == id);
            clip.map(|clip| clip.pcm.sample_rate)
        };
        let Some(rate) = rate(&self.lock()) else {
            return;
        };
        // Not while the queue is locked: the sound card waits for it.
        let mut samples = resample(&pcm.samples, pcm.sample_rate, rate);
        self.hush(&mut samples);
        if let Some(clip) = self.lock().clips.iter_mut().find(|c| c.id == id) {
            clip.pcm.samples.append(&mut samples);
        }
    }

    /// Clip `id` is complete.
    pub fn finish(&self, id: u64) {
        let mut queue = self.lock();
        let rate = queue.rate.max(1);
        if let Some(clip) = queue.clips.iter_mut().find(|c| c.id == id) {
            if clip.missed > 0 {
                let ms = u64::from(clip.missed) * 1000 / u64::from(rate);
                tracing::info!(clip = id, ms, "the speech had to wait for its rest");
            }
            let gap = (clip.pcm.sample_rate * CLIP_GAP_MS / 1000) as usize;
            clip.pcm.samples.extend(std::iter::repeat_n(0.0, gap));
            clip.is_open = false;
        }
    }

    fn hush(&self, samples: &mut [f32]) {
        if self.muted.load(Ordering::Relaxed) {
            samples.fill(0.0);
        }
    }

    /// Speaks softly, or not any more. Each `true` needs its `false`.
    pub fn soften(&self, softly: bool) {
        let mut queue = self.lock();
        queue.soft = if softly {
            queue.soft.saturating_add(1)
        } else {
            queue.soft.saturating_sub(1)
        };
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

    /// `true` when clip `id` plays and nothing waits behind it.
    #[must_use]
    pub fn is_only(&self, id: u64) -> bool {
        let queue = self.lock();
        !queue.clips.is_empty() && queue.clips.iter().all(|c| c.id == id)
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

/// Plays to nobody while there is no device: clips begin and end as usual.
#[derive(Debug, Default)]
struct Unheard {
    /// Time since the loss up to which was played.
    until: Duration,
}

impl Unheard {
    fn pass(
        &mut self,
        queue: &Mutex<Queue>,
        events: &UnboundedSender<PlaybackEvent>,
        since: Duration,
    ) {
        // Smaller: another loss than the last time.
        if since < HOLD_CLIPS || since < self.until {
            self.until = since;
            return;
        }
        let time = since - self.until;
        self.until = since;
        let rate = queue.lock().unwrap_or_else(PoisonError::into_inner).rate;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let samples = (time.as_secs_f64() * f64::from(rate)) as usize;
        fill(queue, events, &mut vec![0.0; samples], 1, 0);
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
    let rate = q.rate;
    for frame in out.chunks_mut(channels.max(1)) {
        let sample = loop {
            let Some(clip) = q.clips.front_mut() else {
                break 0.0;
            };
            if !clip.has_begun {
                clip.has_begun = true;
                let _ = events.send(PlaybackEvent::Started(clip.id));
            }
            let step = f64::from(clip.pcm.sample_rate) / f64::from(rate.max(1));
            if let Some(sample) = clip.next(step) {
                break sample.unwrap_or(0.0);
            }
            let id = clip.id;
            q.clips.pop_front();
            let _ = events.send(PlaybackEvent::Finished(id));
        };
        #[allow(clippy::cast_precision_loss)] // some thousand
        let fade = 1.0 / (SOFT_FADE * rate.max(1) as f32);
        q.softness = if q.soft > 0 {
            (q.softness + fade).min(1.0)
        } else {
            (q.softness - fade).max(0.0)
        };
        frame.fill(sample * gain * (1.0 - q.softness * (1.0 - SOFT)));
    }
}

/// Amplitude for a volume in percent. Squared: that is closer to how loud it
/// sounds.
pub(crate) fn gain(percent: u8) -> f32 {
    (f32::from(percent.min(100)) / 100.0).powi(2)
}

fn open_output(
    device: &cpal::Device,
    queue: Arc<Mutex<Queue>>,
    volume: Arc<AtomicU8>,
    events: UnboundedSender<PlaybackEvent>,
) -> Result<(cpal::Stream, Lost), AudioError> {
    let its_rate = Arc::clone(&queue);
    open_playing(
        device,
        move |rate| its_rate.lock().unwrap_or_else(PoisonError::into_inner).rate = rate,
        move |out, channels| {
            fill(
                &queue,
                &events,
                out,
                channels,
                volume.load(Ordering::Relaxed),
            );
        },
    )
}

/// Opens `device` to play what `fill` writes: interleaved samples of so many
/// channels. `on_rate` gets the samples per second before.
pub(crate) fn open_playing(
    device: &cpal::Device,
    on_rate: impl FnOnce(u32),
    mut fill: impl FnMut(&mut [f32], usize) + Send + 'static,
) -> Result<(cpal::Stream, Lost), AudioError> {
    let supported = device
        .default_output_config()
        .map_err(device_err("output config"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let lost = Lost::default();
    let loss = lost.clone();
    let err_fn = move |e: cpal::Error| {
        if loss.hears(&e) {
            tracing::warn!(%e, "speaker stream error");
        }
    };
    on_rate(rate);
    let mut samples: Vec<f32> = Vec::new();
    let stream = match format {
        SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
            config,
            move |out, _| fill(out, channels),
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream::<i16, _, _>(
            config,
            move |out, _| {
                samples.clear();
                samples.resize(out.len(), 0.0);
                fill(&mut samples, channels);
                for (o, s) in out.iter_mut().zip(&samples) {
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
    Ok((stream, lost))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_plays_clips_in_order_and_reports_events() {
        let queue = queue_of(1000, &[(1, 3), (2, 2)]);
        queue.lock().expect("lock").clips[1].pcm.samples.fill(-0.5);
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

    fn queue_of(rate: u32, clips: &[(u64, usize)]) -> Mutex<Queue> {
        let clips = clips.iter().map(|&(id, samples)| Clip {
            id,
            pcm: Pcm {
                sample_rate: rate,
                samples: vec![0.5; samples],
            },
            at: 0.0,
            has_begun: false,
            is_open: false,
            missed: 0,
        });
        Mutex::new(Queue {
            clips: clips.collect(),
            rate,
            ..Queue::default()
        })
    }

    #[test]
    fn it_fades_to_a_soft_voice_and_back() {
        let queue = queue_of(1000, &[(1, 1000)]);
        let (tx, _rx) = unbounded_channel();
        let heard = |soft| {
            queue.lock().expect("lock").soft = soft;
            let mut out = vec![0.0; 200];
            fill(&queue, &tx, &mut out, 1, 100);
            out
        };
        let down = heard(1);
        assert!(down[0] > 0.49, "no jump: {}", down[0]);
        assert!((down[199] - 0.5 * SOFT).abs() < 1e-3, "{}", down[199]);
        let up = heard(0);
        assert!(up[0] < 0.12, "no jump: {}", up[0]);
        assert!((up[199] - 0.5).abs() < 1e-3, "{}", up[199]);
    }

    #[test]
    fn a_clip_grows_while_it_plays() {
        let queue = queue_of(1000, &[(1, 3)]);
        let clip = |change: fn(&mut Clip)| change(&mut queue.lock().expect("lock").clips[0]);
        clip(|c| {
            c.is_open = true;
            c.pcm.samples = vec![0.0, 0.2, 0.4];
        });
        let (tx, mut rx) = unbounded_channel();
        let heard = |count| {
            let mut out = vec![0.0; count];
            fill(&queue, &tx, &mut out, 1, 100);
            out
        };
        queue.lock().expect("lock").rate = 2000;
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(near(&heard(6), &[0.0, 0.1, 0.2, 0.3, 0.0, 0.0]), "waits");
        clip(|c| c.pcm.samples.extend([0.6, 0.8]));
        assert!(near(&heard(4), &[0.4, 0.5, 0.6, 0.7]), "without a seam");
        clip(|c| c.is_open = false);
        assert!(near(&heard(3), &[0.8, 0.8, 0.0]));
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(
            events,
            [PlaybackEvent::Started(1), PlaybackEvent::Finished(1)]
        );
    }

    #[test]
    fn another_device_plays_the_rest_at_its_own_rate() {
        let queue = queue_of(1000, &[(1, 100), (2, 100)]);
        let (tx, mut rx) = unbounded_channel();
        fill(&queue, &tx, &mut [0.0; 50], 1, 100);
        queue.lock().expect("lock").rate = 2000;
        // 50 ms are left of the first and 100 ms of the second.
        let mut out = vec![0.0; 320];
        fill(&queue, &tx, &mut out, 1, 100);
        let heard = out.iter().filter(|s| **s > 0.4).count();
        assert!((290..=305).contains(&heard), "{heard}");
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(
            events,
            [
                PlaybackEvent::Started(1),
                PlaybackEvent::Finished(1),
                PlaybackEvent::Started(2),
                PlaybackEvent::Finished(2)
            ],
            "each of them once"
        );
    }

    #[test]
    fn without_a_device_clips_wait_and_then_pass_unheard() {
        let queue = queue_of(1000, &[(1, 1000)]);
        let (tx, mut rx) = unbounded_channel();
        let mut unheard = Unheard::default();
        let mut pass = |ms| unheard.pass(&queue, &tx, Duration::from_millis(ms));
        pass(0);
        pass(2900);
        assert!(rx.try_recv().is_err(), "another device may come");
        pass(3400);
        assert_eq!(rx.try_recv(), Ok(PlaybackEvent::Started(1)));
        pass(4500);
        assert_eq!(rx.try_recv(), Ok(PlaybackEvent::Finished(1)));
    }

    #[test]
    fn a_lost_device_is_replaced() {
        let stop = AtomicBool::new(false);
        let (first, mut opened, mut waited) = (Lost::default(), 0, 0);
        assert!(!first.hears(&ErrorKind::Xrun.into()), "it goes on");
        assert!(!first.is_set());
        assert!(first.hears(&ErrorKind::StreamInvalidated.into()));
        let open = || {
            opened += 1;
            stop.store(opened == 2, Ordering::Release);
            if opened == 2 {
                Ok(((), Lost::default()))
            } else {
                Err(AudioError::NoDevice("output"))
            }
        };
        keep_open(
            &stop,
            "test",
            Some(((), first)),
            || false,
            open,
            |_| waited += 1,
        );
        assert_eq!(opened, 2, "tries again after a failure");
        assert!(waited > 0);
    }

    #[test]
    fn a_device_that_comes_later_is_found() {
        let stop = AtomicBool::new(false);
        let (mut opened, mut waited) = (0, Duration::ZERO);
        let open = || {
            opened += 1;
            stop.store(true, Ordering::Release);
            Ok(((), Lost::default()))
        };
        keep_open(&stop, "test", None, || false, open, |since| waited = since);
        assert_eq!(opened, 1);
        assert!(waited >= SEARCH_EVERY / 2, "not at once again: {waited:?}");
    }

    #[test]
    fn mono_mix_averages_channels() {
        assert_eq!(
            mix_to_mono(&[1.0f32, 0.0, 0.5, 0.5], 2, |s| s),
            vec![0.5, 0.5]
        );
    }
}
