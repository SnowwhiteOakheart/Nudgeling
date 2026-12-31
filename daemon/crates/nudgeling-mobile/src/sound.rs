//! What the figure says and what the microphone hears, while it is on the phone.
//!
//! The computer makes the voice, with its emotions, and understands the user.
//! The app only has to carry samples: a thread of its own asks for the next ones
//! ([`Sound::fill`]), another one hands over what the microphone hears
//! ([`Sound::hears`]). Both may do so at any time, whatever the thread that
//! draws is doing.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nudgeling_link::ToHome;
use nudgeling_voice::playback::{PlaybackEvent, Playlist};
use nudgeling_voice::wav::Pcm;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Nobody asked for samples for so long: they pass unheard, or the computer
/// would wait forever for the end.
const PASSES_AFTER: Duration = Duration::from_millis(700);

/// Takes what goes to the computer.
type ToComputer = UnboundedSender<(ToHome, Vec<u8>)>;

/// Voice and ears of the figure on the phone.
#[derive(Debug)]
pub struct Sound {
    list: Playlist,
    events: Mutex<UnboundedReceiver<PlaybackEvent>>,
    /// Written, but only heard at that moment.
    due: Mutex<VecDeque<(Instant, PlaybackEvent)>>,
    /// When somebody asked for samples last, or there were none.
    asked: Mutex<Instant>,
    microphone: Mutex<Option<ToComputer>>,
}

static SHARED: Mutex<Option<Arc<Sound>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Default for Sound {
    fn default() -> Self {
        let (sender, events) = unbounded_channel();
        Self {
            list: Playlist::new(sender),
            events: Mutex::new(events),
            due: Mutex::default(),
            asked: Mutex::new(Instant::now()),
            microphone: Mutex::default(),
        }
    }
}

impl Sound {
    /// For the threads of the app that play and record.
    #[must_use]
    pub fn shared() -> Option<Arc<Self>> {
        lock(&SHARED).clone()
    }

    /// From now on [`Self::shared`] is this one.
    pub fn share(sound: Option<Arc<Self>>) {
        *lock(&SHARED) = sound;
    }

    /// The next samples, mono, so many a second. `waiting`: how long until the
    /// first of them is heard. `false`: there is nothing to say, `out` is
    /// silence.
    pub fn fill(&self, out: &mut [i16], rate: u32, waiting: Duration) -> bool {
        *lock(&self.asked) = Instant::now();
        if self.list.is_idle() {
            out.fill(0);
            return false;
        }
        self.list.set_rate(rate);
        let mut samples = vec![0.0; out.len()];
        self.list.fill(&mut samples, 1, 100);
        for (to, sample) in out.iter_mut().zip(samples) {
            #[allow(clippy::cast_possible_truncation)] // in range
            let whole = (sample.clamp(-1.0, 1.0) * 32_767.0) as i16;
            *to = whole;
        }
        self.collects(Instant::now() + waiting);
        true
    }

    fn collects(&self, at: Instant) {
        let mut events = lock(&self.events);
        let mut due = lock(&self.due);
        while let Ok(event) = events.try_recv() {
            due.push_back((at, event));
        }
    }

    /// The microphone heard this: mono, 16000 samples a second. Lost while it is
    /// not open for the figure.
    pub fn hears(&self, samples: &[i16]) {
        if let Some(computer) = lock(&self.microphone).as_ref() {
            let bytes = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            let _ = computer.send((ToHome::Sound, bytes));
        }
    }

    /// The figure says something.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        !self.list.is_idle()
    }

    pub(crate) fn begins(&self, id: u64, sample_rate: u32, samples: Vec<f32>) {
        let sample_rate = sample_rate.clamp(4_000, 192_000);
        let pcm = Pcm {
            sample_rate,
            samples,
        };
        self.list.begin(id, pcm);
    }

    /// In the rate of the beginning.
    pub(crate) fn goes_on(&self, id: u64, samples: Vec<f32>) {
        self.list.extend(id, samples);
    }

    pub(crate) fn ends(&self, id: u64) {
        self.list.finish(id);
    }

    pub(crate) fn softens(&self, softly: bool) {
        if self.list.is_soft() != softly {
            self.list.soften(softly);
        }
    }

    /// Nothing of it is wanted any more.
    pub(crate) fn silence(&self) {
        self.list.stop_all();
        self.collects(Instant::now());
        lock(&self.due).clear();
        self.softens(false);
    }

    /// Where the sound of the microphone goes; `None`: nowhere.
    pub(crate) fn opens(&self, computer: Option<ToComputer>) {
        *lock(&self.microphone) = computer;
    }

    /// What was heard, or is over, since the last time.
    pub(crate) fn news(&self) -> Vec<PlaybackEvent> {
        let now = Instant::now();
        self.passes(now);
        let mut due = lock(&self.due);
        let count = due.partition_point(|(at, _)| *at <= now);
        due.drain(..count).map(|(_, event)| event).collect()
    }

    /// Without anybody who plays it, it goes by all the same.
    fn passes(&self, now: Instant) {
        let since = {
            let mut asked = lock(&self.asked);
            let since = now.saturating_duration_since(*asked);
            if since < PASSES_AFTER && self.is_playing() {
                return;
            }
            *asked = now;
            since
        };
        if self.is_playing() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let samples = (since.as_secs_f64() * f64::from(self.list.rate())) as usize;
            self.list.fill(&mut vec![0.0; samples], 1, 0);
            self.collects(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_tells_when_it_is_heard_not_when_it_is_asked_for() {
        use PlaybackEvent::{Finished, Started};
        let sound = Sound::default();
        let mut out = [9; 100];
        assert!(!sound.fill(&mut out, 1000, Duration::ZERO));
        assert_eq!(out, [0; 100]);
        sound.begins(7, 4000, vec![0.5; 200]);
        sound.goes_on(7, vec![0.5; 200]);
        sound.ends(7);
        assert!(sound.is_playing());
        assert!(sound.fill(&mut out, 1000, Duration::from_millis(60)));
        assert!(out.iter().all(|s| (16_000..16_500).contains(s)), "{out:?}");
        assert!(sound.news().is_empty(), "not yet");
        std::thread::sleep(Duration::from_millis(70));
        assert_eq!(sound.news(), [Started(7)]);
        // The pause after it belongs to it.
        assert!(sound.fill(&mut [0; 200], 1000, Duration::ZERO));
        assert_eq!(sound.news(), [Finished(7)]);
        assert!(!sound.is_playing());
    }

    #[test]
    fn what_is_not_wanted_any_more_is_not_told() {
        let sound = Sound::default();
        sound.softens(true);
        sound.begins(1, 4000, vec![0.5; 4000]);
        sound.fill(&mut [0; 10], 4000, Duration::ZERO);
        sound.silence();
        assert!(!sound.is_playing() && sound.news().is_empty());
        sound.begins(2, 4000, vec![0.5; 4000]);
        let mut out = [0; 10];
        sound.fill(&mut out, 4000, Duration::ZERO);
        assert!(!sound.list.is_soft());
    }

    #[test]
    fn without_a_loudspeaker_it_goes_by() {
        let sound = Sound::default();
        sound.begins(3, 4000, vec![0.5; 400]);
        sound.ends(3);
        assert!(sound.news().is_empty(), "somebody may still ask");
        *lock(&sound.asked) -= PASSES_AFTER;
        assert_eq!(sound.news().len(), 2);
    }

    #[test]
    fn the_microphone_is_only_heard_while_it_is_open() {
        let sound = Sound::default();
        let (computer, mut sent) = unbounded_channel();
        sound.hears(&[1, 2]);
        sound.opens(Some(computer));
        sound.hears(&[1, -2]);
        sound.opens(None);
        sound.hears(&[3]);
        assert_eq!(sent.try_recv(), Ok((ToHome::Sound, vec![1, 0, 254, 255])));
        assert!(sent.try_recv().is_err());
    }
}
