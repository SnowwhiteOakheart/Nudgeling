//! What the figure says, clip after clip: the computer's speaker and the devices
//! of the user play it the same way.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::mpsc::UnboundedSender;

use crate::wav::{Pcm, resample};

/// Playback notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackEvent {
    /// The first sample of clip `id` reached the device.
    Started(u64),
    /// Clip `id` finished playing.
    Finished(u64),
}

#[derive(Debug)]
pub(crate) struct Clip {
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
pub(crate) struct Queue {
    clips: VecDeque<Clip>,
    /// Sample rate of the device.
    pub(crate) rate: u32,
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

/// Silence appended after each clip (natural pause between sentences).
const CLIP_GAP_MS: u32 = 150;

/// Clips in the order in which they are heard. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Playlist {
    queue: Arc<Mutex<Queue>>,
    events: UnboundedSender<PlaybackEvent>,
}

impl Playlist {
    /// Empty; `events` hears when a clip begins and ends.
    #[must_use]
    pub fn new(events: UnboundedSender<PlaybackEvent>) -> Self {
        Self {
            queue: Arc::default(),
            events,
        }
    }

    /// Samples per second of whatever plays it from now on.
    pub fn set_rate(&self, rate: u32) {
        self.lock().rate = rate.max(1);
    }

    /// Samples per second of whatever plays it.
    #[must_use]
    pub fn rate(&self) -> u32 {
        self.lock().rate
    }

    /// Queues the beginning of a clip. [`Self::append`] adds to it, also while
    /// it plays; it ends only after [`Self::finish`].
    pub fn begin(&self, id: u64, pcm: Pcm) {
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
        self.extend(id, resample(&pcm.samples, pcm.sample_rate, rate));
    }

    /// [`Self::append`] with samples in the rate of the beginning.
    pub fn extend(&self, id: u64, mut samples: Vec<f32>) {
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

    /// Speaks softly, or not any more. Each `true` needs its `false`.
    pub fn soften(&self, softly: bool) {
        let mut queue = self.lock();
        queue.soft = if softly {
            queue.soft.saturating_add(1)
        } else {
            queue.soft.saturating_sub(1)
        };
    }

    /// Somebody wants it to speak softly.
    #[must_use]
    pub fn is_soft(&self) -> bool {
        self.lock().soft > 0
    }

    /// Drops all clips, also the one that plays. Returns their ids.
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

    /// Writes what comes next into `out`, interleaved samples of so many
    /// `channels`, so loud (percent).
    pub fn fill(&self, out: &mut [f32], channels: usize, volume: u8) {
        fill(&self.queue, &self.events, out, channels, volume);
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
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

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc::unbounded_channel;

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
}
