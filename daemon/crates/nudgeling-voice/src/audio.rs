//! Microphone capture and speaker playback (cpal).
//!
//! cpal streams are not `Send`, so each lives on its own OS thread; the rest
//! of the daemon talks to them through channels and a small shared queue.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, StreamConfig};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use nudgeling_desktop::RawMicrophone;
use nudgeling_protocol::AudioUse;

use crate::devices::{DeviceChoice, Follower};
pub use crate::playback::PlaybackEvent;
use crate::playback::Playlist;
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

/// Where it is heard.
#[derive(Debug, Clone, Default)]
pub enum Output {
    /// From the speakers of this computer.
    #[default]
    Here,
    /// Nowhere: the figure is where nothing can play it.
    Nowhere,
    /// From a device that gets everything that way, and tells by
    /// [`Speaker::hears`] how far it is.
    There(UnboundedSender<Sent>),
}

/// What a device gets to play, see [`Playlist`].
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    /// The beginning of a clip.
    Begin(u64, Pcm),
    /// More of it, in the rate of its beginning.
    More(u64, Vec<f32>),
    /// The clip is complete.
    End(u64),
    /// Softly, or as usual.
    Soft(bool),
    /// Nothing of it is wanted any more.
    Silence,
}

/// The clips on a device.
#[derive(Debug, Default)]
struct Far {
    output: Output,
    /// Not over yet, with their rates.
    clips: Vec<(u64, u32)>,
}

/// Speaker output with a clip queue. Stops when dropped.
#[derive(Debug)]
pub struct Speaker {
    list: Playlist,
    events: UnboundedSender<PlaybackEvent>,
    far: Mutex<Far>,
    muted: AtomicBool,
    /// Shared with the audio thread.
    volume: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    choice: DeviceChoice,
}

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
        let (events, events_rx) = unbounded_channel();
        let list = Playlist::new(events.clone());
        let (ready_tx, ready_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let its_list = list.clone();
        let volume = Arc::new(AtomicU8::new(100));
        let volume_thread = Arc::clone(&volume);
        let its_choice = choice.clone();
        let thread = std::thread::Builder::new()
            .name("nudgeling-speaker".into())
            .spawn(move || {
                let follower = Follower::new(AudioUse::Output, its_choice);
                let open = || {
                    follower.open(|device| {
                        open_output(device, its_list.clone(), Arc::clone(&volume_thread))
                    })
                };
                let first = open()
                    .inspect_err(|err| tracing::warn!(%err, "no audio output yet"))
                    .ok();
                let _ = ready_tx.send(());
                let mut unheard = Unheard::default();
                let is_outdated = || follower.is_outdated();
                keep_open(&stop_thread, "speaker", first, is_outdated, open, |since| {
                    unheard.pass(&its_list, since);
                });
            })
            .map_err(|e| AudioError::Device {
                what: "thread spawn",
                message: e.to_string(),
            })?;
        let _ = ready_rx.recv();
        Ok((
            Self {
                list,
                events,
                far: Mutex::default(),
                muted: AtomicBool::new(false),
                volume,
                stop,
                thread: Some(thread),
                choice,
            },
            events_rx,
        ))
    }

    /// It is heard there from now on. What was not over elsewhere is dropped.
    pub fn goes_to(&self, output: Output) {
        let mut far = self.far();
        let is_same = match (&far.output, &output) {
            (Output::Here, Output::Here) | (Output::Nowhere, Output::Nowhere) => true,
            (Output::There(a), Output::There(b)) => a.same_channel(b),
            _ => false,
        };
        if is_same {
            return;
        }
        if let Output::There(device) = &far.output {
            let _ = device.send(Sent::Silence);
        }
        let dropped = far.clips.drain(..).map(|(id, _)| id);
        let dropped: Vec<u64> = dropped.chain(self.list.stop_all()).collect();
        far.output = output;
        drop(far);
        // Whoever waits for their end would wait forever.
        for id in dropped {
            let _ = self.events.send(PlaybackEvent::Finished(id));
        }
    }

    /// The device tells how far it is.
    pub fn hears(&self, event: PlaybackEvent) {
        let (PlaybackEvent::Started(id) | PlaybackEvent::Finished(id)) = event;
        let mut far = self.far();
        let Some(at) = far.clips.iter().position(|(clip, _)| *clip == id) else {
            // Dropped meanwhile.
            return;
        };
        if matches!(event, PlaybackEvent::Finished(_)) {
            far.clips.remove(at);
        }
        drop(far);
        let _ = self.events.send(event);
    }

    /// Whether anybody can hear it: there is a device.
    #[must_use]
    pub fn has_device(&self) -> bool {
        match self.far().output {
            Output::Here => self.choice.is_there(),
            Output::Nowhere => false,
            Output::There(_) => true,
        }
    }

    /// Plays clips queued from now on without sound, with unchanged timing.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// How loud it plays, in percent; also what is playing right now. A device
    /// has its own volume.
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
        let mut far = self.far();
        match &far.output {
            Output::Here => self.list.begin(id, pcm),
            Output::Nowhere => {
                let _ = self.events.send(PlaybackEvent::Started(id));
                let _ = self.events.send(PlaybackEvent::Finished(id));
            }
            Output::There(device) => {
                let rate = pcm.sample_rate;
                if device.send(Sent::Begin(id, pcm)).is_ok() {
                    far.clips.push((id, rate));
                } else {
                    // It is gone, which nobody noticed yet.
                    let _ = self.events.send(PlaybackEvent::Finished(id));
                }
            }
        }
    }

    /// The next piece of clip `id`; nothing happens if that was dropped.
    pub fn append(&self, id: u64, pcm: &Pcm) {
        let far_rate = {
            let far = self.far();
            far.clips.iter().find(|(clip, _)| *clip == id).copied()
        };
        let Some((_, rate)) = far_rate else {
            let mut pcm = pcm.clone();
            self.hush(&mut pcm.samples);
            self.list.append(id, &pcm);
            return;
        };
        let mut samples = resample(&pcm.samples, pcm.sample_rate, rate);
        self.hush(&mut samples);
        self.sends(id, Sent::More(id, samples));
    }

    /// Clip `id` is complete.
    pub fn finish(&self, id: u64) {
        self.list.finish(id);
        self.sends(id, Sent::End(id));
    }

    /// To the device, if clip `id` is there.
    fn sends(&self, id: u64, what: Sent) {
        let far = self.far();
        if let Output::There(device) = &far.output
            && far.clips.iter().any(|(clip, _)| *clip == id)
        {
            let _ = device.send(what);
        }
    }

    fn hush(&self, samples: &mut [f32]) {
        if self.muted.load(Ordering::Relaxed) {
            samples.fill(0.0);
        }
    }

    /// Speaks softly, or not any more. Each `true` needs its `false`.
    pub fn soften(&self, softly: bool) {
        let far = self.far();
        self.list.soften(softly);
        if let Output::There(device) = &far.output {
            let _ = device.send(Sent::Soft(self.list.is_soft()));
        }
    }

    /// Drops all queued and playing clips (barge-in). Returns their ids.
    pub fn stop_all(&self) -> Vec<u64> {
        let mut far = self.far();
        if let Output::There(device) = &far.output
            && !far.clips.is_empty()
        {
            let _ = device.send(Sent::Silence);
        }
        let there = far.clips.drain(..).map(|(id, _)| id);
        there.chain(self.list.stop_all()).collect()
    }

    /// `true` when nothing is queued or playing.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.far().clips.is_empty() && self.list.is_idle()
    }

    /// `true` when clip `id` plays and nothing waits behind it.
    #[must_use]
    pub fn is_only(&self, id: u64) -> bool {
        let far = self.far();
        if far.clips.is_empty() {
            self.list.is_only(id)
        } else {
            far.clips.iter().all(|(clip, _)| *clip == id)
        }
    }

    fn far(&self) -> MutexGuard<'_, Far> {
        self.far.lock().unwrap_or_else(PoisonError::into_inner)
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
    fn pass(&mut self, list: &Playlist, since: Duration) {
        // Smaller: another loss than the last time.
        if since < HOLD_CLIPS || since < self.until {
            self.until = since;
            return;
        }
        let time = since - self.until;
        self.until = since;
        let rate = list.rate();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let samples = (time.as_secs_f64() * f64::from(rate)) as usize;
        list.fill(&mut vec![0.0; samples], 1, 0);
    }
}

fn open_output(
    device: &cpal::Device,
    list: Playlist,
    volume: Arc<AtomicU8>,
) -> Result<(cpal::Stream, Lost), AudioError> {
    let its_rate = list.clone();
    open_playing(
        device,
        move |rate| its_rate.set_rate(rate),
        move |out, channels| list.fill(out, channels, volume.load(Ordering::Relaxed)),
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
    fn without_a_device_clips_wait_and_then_pass_unheard() {
        let (tx, mut rx) = unbounded_channel();
        let list = Playlist::new(tx);
        list.set_rate(1000);
        list.begin(1, second());
        list.finish(1);
        let mut unheard = Unheard::default();
        let mut pass = |ms| unheard.pass(&list, Duration::from_millis(ms));
        pass(0);
        pass(2900);
        assert!(rx.try_recv().is_err(), "another device may come");
        pass(3400);
        assert_eq!(rx.try_recv(), Ok(PlaybackEvent::Started(1)));
        pass(4700);
        assert_eq!(rx.try_recv(), Ok(PlaybackEvent::Finished(1)));
    }

    fn second() -> Pcm {
        Pcm {
            sample_rate: 1000,
            samples: vec![0.5; 1000],
        }
    }

    /// Without a thread that opens a real one.
    fn speaker() -> (Speaker, UnboundedReceiver<PlaybackEvent>) {
        let (events, events_rx) = unbounded_channel();
        let speaker = Speaker {
            list: Playlist::new(events.clone()),
            events,
            far: Mutex::default(),
            muted: AtomicBool::new(false),
            volume: Arc::default(),
            stop: Arc::default(),
            thread: None,
            choice: DeviceChoice::default(),
        };
        (speaker, events_rx)
    }

    #[test]
    fn a_device_plays_it_and_tells_how_far_it_is() {
        use PlaybackEvent::{Finished, Started};
        let (speaker, mut events) = speaker();
        let (device, mut sent) = unbounded_channel();
        speaker.goes_to(Output::There(device.clone()));
        speaker.goes_to(Output::There(device));
        assert!(speaker.has_device());
        speaker.begin(1, second());
        let faster = Pcm {
            sample_rate: 2000,
            ..second()
        };
        speaker.append(1, &faster);
        speaker.finish(1);
        speaker.append(9, &faster);
        assert_eq!(sent.try_recv(), Ok(Sent::Begin(1, second())));
        assert!(matches!(sent.try_recv(), Ok(Sent::More(1, more)) if more.len() == 500));
        assert_eq!(sent.try_recv(), Ok(Sent::End(1)));
        assert!(sent.try_recv().is_err());
        assert!(!speaker.is_idle() && speaker.is_only(1));
        speaker.hears(Started(1));
        speaker.hears(Started(7));
        speaker.hears(Finished(1));
        assert_eq!(events.try_recv(), Ok(Started(1)));
        assert_eq!(events.try_recv(), Ok(Finished(1)));
        assert!(events.try_recv().is_err());
        assert!(speaker.is_idle());

        speaker.soften(true);
        speaker.soften(false);
        assert_eq!(sent.try_recv(), Ok(Sent::Soft(true)));
        assert_eq!(sent.try_recv(), Ok(Sent::Soft(false)));
        speaker.begin(2, second());
        assert_eq!(speaker.stop_all(), [2]);
        speaker.hears(Started(2));
        assert!(events.try_recv().is_err(), "it is dropped");
    }

    #[test]
    fn nobody_waits_for_a_device_that_is_gone() {
        use PlaybackEvent::{Finished, Started};
        let (speaker, mut events) = speaker();
        let (device, sent) = unbounded_channel();
        speaker.goes_to(Output::There(device));
        speaker.begin(1, second());
        speaker.goes_to(Output::Nowhere);
        assert_eq!(events.try_recv(), Ok(Finished(1)));
        assert!(!speaker.has_device() && speaker.is_idle());
        speaker.begin(2, second());
        assert_eq!(events.try_recv(), Ok(Started(2)));
        assert_eq!(events.try_recv(), Ok(Finished(2)));
        drop(sent);
        speaker.goes_to(Output::Here);
        speaker.begin(3, second());
        assert!(!speaker.is_idle(), "here as before");
        speaker.goes_to(Output::Nowhere);
        assert_eq!(events.try_recv(), Ok(Finished(3)));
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
