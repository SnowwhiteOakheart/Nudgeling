//! The small sounds of what the figure does: steps, a hammer, pages, water,
//! keys, a cup, a pen, discs, cards. They are computed, not recorded, and no two are alike.
//!
//! They have an output of their own. The queue of the voice, its events and the
//! lip-sync know nothing of them, and they also work without a voice. The
//! output is only open while there is something to hear: one that is always
//! open could keep the computer awake.

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nudgeling_protocol::{AudioUse, FoleySound};

use crate::audio::{AudioError, Lost, open_playing};
use crate::devices::{DeviceChoice, Follower};
use crate::playback::gain;
use crate::wav::Pcm;

/// Samples per second of the sounds.
pub const RATE: u32 = 48_000;
const RATE_HZ: f32 = 48_000.0;
/// Without a sound for this long the output is closed.
const CLOSES_AFTER: Duration = Duration::from_secs(20);
/// Later than this it no longer fits what is seen, and is left out.
const TOO_LATE: Duration = Duration::from_millis(250);
/// How often an open output is looked after.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// So many at once at most.
const MOST: usize = 4;
/// It may still be measured at the speakers for this long.
const ECHOES: Duration = Duration::from_millis(400);

// --- How they are made ----------------------------------------------------------

/// Small and good enough for noise (xorshift).
#[derive(Debug)]
struct Chance(u64);

impl Chance {
    fn new(seed: u64) -> Self {
        let mut chance = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        // Neighbouring seeds begin alike.
        for _ in 0..8 {
            chance.next();
        }
        chance
    }

    /// `0.0..1.0`.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        #[allow(clippy::cast_possible_truncation)]
        let bits = (self.0 >> 48) as u16;
        f32::from(bits) / 65_536.0
    }

    fn between(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.next()
    }

    fn noise(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

/// Lets a band of frequencies through (state variable filter).
#[derive(Debug, Default)]
struct Band {
    low: f32,
    band: f32,
}

impl Band {
    /// `width`: 1 = about an octave and a half, smaller = narrower.
    fn pass(&mut self, sample: f32, hz: f32, width: f32) -> f32 {
        let f = 2.0 * (PI * hz.min(RATE_HZ / 7.0) / RATE_HZ).sin();
        self.low += f * self.band;
        let high = sample - self.low - width * self.band;
        self.band += f * high;
        self.band * width
    }
}

/// A sound that is being put together.
struct Sketch {
    samples: Vec<f32>,
}

impl Sketch {
    fn new(seconds: f32) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = (seconds * RATE_HZ) as usize;
        Self {
            samples: vec![0.0; count],
        }
    }

    /// Adds `sound`, which gets the seconds since `at`, from there on.
    fn add(&mut self, at: f32, mut sound: impl FnMut(f32) -> f32) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let from = (at * RATE_HZ) as usize;
        for (i, sample) in self.samples.iter_mut().skip(from).enumerate() {
            #[allow(clippy::cast_precision_loss)] // some ten thousand
            let t = i as f32 / RATE_HZ;
            *sample += sound(t);
        }
    }

    /// A tone that dies away; `bends`: how much higher or lower it ends (Hz/s).
    fn tone(&mut self, at: f32, hz: f32, bends: f32, level: f32, dies: f32) {
        self.add(at, |t| {
            let swell = (t / 0.0015).min(1.0);
            level * swell * (-t / dies).exp() * (TAU * (hz + 0.5 * bends * t) * t).sin()
        });
    }

    /// A band of noise that dies away.
    fn hiss(&mut self, chance: &mut Chance, at: f32, hz: f32, width: f32, level: f32, dies: f32) {
        let mut band = Band::default();
        self.add(at, |t| {
            let swell = (t / 0.001).min(1.0);
            level * swell * (-t / dies).exp() * band.pass(chance.noise(), hz, width)
        });
    }

    /// Without a constant part, silent at both ends and `peak` at its loudest.
    fn finish(mut self, peak: f32) -> Pcm {
        // What no speaker can play would only push it aside.
        let (mut before, mut out) = (0.0, 0.0);
        for sample in &mut self.samples {
            out = 0.995 * (out + *sample - before);
            before = std::mem::replace(sample, out);
        }
        let count = self.samples.len();
        let (rise, fall) = (count.min(48), count / 4);
        #[allow(clippy::cast_precision_loss)]
        let ramp = |i: usize, of: usize| 0.5 - 0.5 * (PI * i as f32 / of.max(1) as f32).cos();
        for (i, sample) in self.samples.iter_mut().enumerate() {
            let left = count - 1 - i;
            *sample *= ramp(i.min(rise), rise) * ramp(left.min(fall), fall);
        }
        let loudest = self
            .samples
            .iter()
            .fold(0.0, |max: f32, s| max.max(s.abs()));
        if loudest > 0.0 {
            let gain = peak / loudest;
            self.samples.iter_mut().for_each(|s| *s *= gain);
        }
        Pcm {
            sample_rate: RATE,
            samples: self.samples,
        }
    }
}

/// A felt pen on a board, for so long. `turns`: it goes round instead of straight.
fn pen(c: &mut Chance, seconds: f32, turns: bool, tune: f32) -> Sketch {
    let mut s = Sketch::new(seconds);
    // The nib comes down.
    s.hiss(c, 0.0, 1500.0 * tune, 1.0, 1.0, 0.006);
    s.tone(0.0, 240.0 * tune, 0.0, 0.25, 0.012);
    let (mut felt, mut grain) = (Band::default(), Band::default());
    let begins = c.between(0.0, TAU);
    s.add(0.0, |t| {
        let share = t / seconds;
        // Round it goes up and down, straight it only gets faster.
        let way = if turns {
            (TAU * share + begins).sin()
        } else {
            2.0 * share - 1.0
        };
        let rough = 0.6 + 6.0 * grain.pass(c.noise(), 45.0, 0.8).abs();
        let hz = tune * (2700.0 + 600.0 * way);
        (t / 0.02).min(1.0) * rough.min(1.6) * felt.pass(c.noise(), hz, 0.6)
    });
    s
}

/// Makes `sound`. The same `seed` makes the same one, any other one differs a
/// little in pitch, length and loudness.
#[must_use]
pub fn make(sound: FoleySound, seed: u64) -> Pcm {
    let mut chance = Chance::new(seed);
    let c = &mut chance;
    let tune = c.between(0.9, 1.1);
    let level = c.between(0.75, 1.0);
    match sound {
        FoleySound::Step => {
            let mut s = Sketch::new(0.16 * c.between(0.9, 1.1));
            s.tone(0.0, 105.0 * tune, -300.0, 0.9, 0.03);
            s.hiss(c, 0.0, 420.0 * tune, 0.9, 1.6, 0.022);
            // The rest of the sole.
            let sole = c.between(0.03, 0.05);
            s.hiss(c, sole, 900.0 * tune, 0.8, 0.5, 0.018);
            s.finish(0.10 * level)
        }
        FoleySound::Hammer => {
            let mut s = Sketch::new(0.26);
            for (hz, loud, dies) in [
                (1870.0, 0.5, 0.05),
                (2930.0, 0.4, 0.04),
                (4370.0, 0.25, 0.028),
            ] {
                let hz = hz * tune * c.between(0.985, 1.015);
                s.tone(0.0, hz, 0.0, loud, dies);
            }
            s.tone(0.0, 210.0 * tune, 0.0, 0.8, 0.035);
            s.hiss(c, 0.0, 3000.0, 1.0, 0.9, 0.004);
            s.finish(0.13 * level)
        }
        FoleySound::Page => {
            let seconds = 0.5 * c.between(0.85, 1.15);
            let mut s = Sketch::new(seconds);
            let mut band = Band::default();
            let bend = c.between(0.55, 0.75);
            s.add(0.0, |t| {
                let share = t / seconds;
                // Lifted, and laid down on the other side.
                let lift = (PI * (share / bend).min(1.0)).sin();
                let lay = (-((share - 0.8) / 0.07).powi(2)).exp();
                let hz = tune * (1800.0 + 2600.0 * share);
                let rustle = 0.6 + 0.4 * (TAU * 23.0 * tune * t).sin();
                (0.5 * lift * rustle + 0.8 * lay) * band.pass(c.noise(), hz, 0.8)
            });
            s.finish(0.07 * level)
        }
        FoleySound::Splash => {
            let mut s = Sketch::new(0.7);
            s.hiss(c, 0.0, 1100.0 * tune, 1.0, 1.2, 0.07);
            s.hiss(c, 0.03, 2600.0 * tune, 0.9, 0.5, 0.12);
            let mut at = 0.05;
            for _ in 0..6 {
                // Bubbles rise in pitch.
                let (hz, bends) = (c.between(420.0, 900.0), c.between(2500.0, 6000.0));
                let loud = c.between(0.12, 0.3);
                s.tone(at, hz * tune, bends, loud, c.between(0.015, 0.035));
                at += c.between(0.03, 0.09);
            }
            s.finish(0.12 * level)
        }
        FoleySound::Key => {
            let mut s = Sketch::new(0.11);
            s.hiss(c, 0.0, 2700.0 * tune, 0.9, 1.0, 0.004);
            s.tone(0.0, 330.0 * tune, 0.0, 0.35, 0.009);
            let up = c.between(0.05, 0.07);
            s.hiss(c, up, 3600.0 * tune, 0.9, 0.35, 0.003);
            s.finish(0.05 * level)
        }
        FoleySound::Cup => {
            let mut s = Sketch::new(0.45);
            let again = c.between(0.045, 0.08);
            for (at, share) in [(0.0, 1.0), (again, c.between(0.2, 0.45))] {
                for (hz, loud, dies) in [
                    (2480.0, 0.6, 0.075),
                    (4130.0, 0.4, 0.05),
                    (6350.0, 0.2, 0.03),
                ] {
                    let hz = hz * tune * c.between(0.99, 1.01);
                    s.tone(at, hz, 0.0, loud * share, dies);
                }
            }
            s.hiss(c, 0.0, 3200.0, 1.0, 0.3, 0.003);
            s.finish(0.07 * level)
        }
        FoleySound::Cinema => {
            let mut s = Sketch::new(0.72);
            s.tone(0., 122., -62., 1., 0.19);
            s.hiss(c, 0., 610., 0.8, 0.45, 0.12);
            s.tone(0.085, 78., -19., 0.64, 0.16);
            s.finish(0.12 * level)
        }
        FoleySound::Sparkles => {
            let mut s = Sketch::new(0.72);
            for i in 0..8_u8 {
                let at = 0.044 * f32::from(i);
                s.tone(at, c.between(950., 2500.), 55., 0.7, 0.076);
                s.hiss(c, at, 4200., 1., 0.08, 0.014);
            }
            s.finish(0.08 * level)
        }
        FoleySound::Bell => {
            // Always the same door: hardly out of tune.
            let tune = c.between(0.995, 1.005);
            let mut s = Sketch::new(1.9);
            let dong = c.between(0.5, 0.56);
            for (at, hz, loud) in [(0.0, 659.3, 0.9), (dong, 523.3, 1.0)] {
                // The bar, its tube, and what the mallet adds.
                for (times, share, dies) in [(1.0, 1.0, 0.48), (2.0, 0.22, 0.3), (4.07, 0.16, 0.09)]
                {
                    s.tone(at, hz * tune * times, 0.0, loud * share, dies);
                }
                s.hiss(c, at, 2400.0, 1.0, 0.12, 0.004);
            }
            s.finish(0.14 * level)
        }
        // A little longer than the stroke is seen: the last quarter fades.
        FoleySound::PenLine => pen(c, 0.42, false, tune).finish(0.07 * level),
        FoleySound::PenCircle => pen(c, 0.74, true, tune).finish(0.07 * level),
        FoleySound::DiscFalls => {
            const FALLS_S: f32 = 0.4;
            let mut s = Sketch::new(0.5);
            let mut band = Band::default();
            s.add(0.0, |t| {
                let fast = (t / FALLS_S).min(1.0);
                0.35 * fast * band.pass(c.noise(), tune * (700.0 + 900.0 * fast), 0.8)
            });
            // It touches the rack at every row, faster and faster.
            for row in 0..6_u8 {
                let at = FALLS_S * (f32::from(row) / 6.0).sqrt();
                let loud = c.between(0.55, 0.8);
                let hz = tune * c.between(1500.0, 1750.0);
                s.tone(at, hz, 0.0, loud, 0.009);
                s.hiss(c, at, 3000.0 * tune, 1.0, 0.5 * loud, 0.003);
            }
            s.finish(0.06 * level)
        }
        FoleySound::DiscLands => {
            let mut s = Sketch::new(0.34);
            // It hops once.
            let hop = c.between(0.058, 0.07);
            for (at, share) in [(0.0, 1.0), (hop, c.between(0.25, 0.4))] {
                for (hz, loud, dies) in [
                    (190.0, 0.7, 0.035),
                    (870.0, 0.7, 0.026),
                    (1640.0, 0.5, 0.018),
                    (2790.0, 0.25, 0.01),
                ] {
                    let hz = hz * tune * c.between(0.98, 1.02);
                    s.tone(at, hz, 0.0, loud * share, dies);
                }
                s.hiss(c, at, 2400.0, 1.0, 0.7 * share, 0.004);
            }
            s.finish(0.13 * level)
        }
        FoleySound::CardShuffle => {
            let mut s = Sketch::new(0.72);
            // The corners snap faster and faster, then the pack is pushed together.
            let mut at = 0.0;
            for i in 0..22_u8 {
                let (loud, hz) = (c.between(0.5, 1.0), 2300.0 * c.between(0.85, 1.2));
                s.hiss(c, at, hz * tune, 0.9, loud, 0.006);
                at += c.between(0.9, 1.1) * (0.029 - 0.0006 * f32::from(i));
            }
            s.hiss(c, at + 0.05, 1300.0 * tune, 0.8, 0.8, 0.03);
            s.finish(0.08 * level)
        }
        // Knuckles at a pane: a dull tap with a little of the glass in it.
        FoleySound::Knock => {
            let mut s = Sketch::new(0.16);
            s.tone(0.0, 190.0 * tune, 0.0, 1.0, 0.022);
            for (hz, loud, dies) in [(1130.0, 0.32, 0.03), (2470.0, 0.14, 0.018)] {
                let hz = hz * tune * c.between(0.985, 1.015);
                s.tone(0.0, hz, 0.0, loud, dies);
            }
            s.hiss(c, 0.0, 1500.0, 1.0, 0.6, 0.004);
            s.finish(0.12 * level)
        }
        FoleySound::CardSlide => {
            let seconds = 0.17 * c.between(0.9, 1.15);
            let mut s = Sketch::new(seconds);
            let mut band = Band::default();
            s.add(0.0, |t| {
                let share = t / seconds;
                let swish = (t / 0.01).min(1.0) * (1.0 - share).max(0.0);
                0.5 * swish * band.pass(c.noise(), tune * (2100.0 + 1900.0 * share), 0.7)
            });
            // It is let go.
            s.hiss(c, 0.6 * seconds, 1700.0 * tune, 1.0, 0.8, 0.008);
            s.finish(0.06 * level)
        }
    }
}

// --- How they are played ----------------------------------------------------------

#[derive(Debug, Default)]
struct Mix {
    /// Sound, and how far it is played (in its samples).
    playing: Vec<(Pcm, f64)>,
    /// Samples per second of the device.
    rate: u32,
    /// Until then something may be heard.
    until: Option<Instant>,
}

impl Mix {
    fn add(&mut self, sound: Pcm, now: Instant) {
        if self.playing.len() >= MOST {
            return;
        }
        let end = now + Duration::from_secs_f32(sound.duration_secs()) + ECHOES;
        self.until = self.until.max(Some(end));
        self.playing.push((sound, 0.0));
    }

    fn fill(&mut self, out: &mut [f32], channels: usize, gain: f32) {
        let step = |pcm: &Pcm| f64::from(pcm.sample_rate) / f64::from(self.rate.max(1));
        for frame in out.chunks_mut(channels.max(1)) {
            let mut sum = 0.0;
            for (pcm, at) in &mut self.playing {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let index = *at as usize;
                #[allow(clippy::cast_possible_truncation)]
                let part = at.fract() as f32;
                let sample = |i| pcm.samples.get(i).copied().unwrap_or(0.0);
                sum += sample(index) + (sample(index + 1) - sample(index)) * part;
                *at += step(pcm);
            }
            frame.fill((sum * gain).clamp(-1.0, 1.0));
        }
        self.playing.retain(|(pcm, at)| {
            #[allow(clippy::cast_precision_loss)]
            let end = pcm.samples.len() as f64;
            *at < end
        });
    }
}

fn lock(mix: &Mutex<Mix>) -> MutexGuard<'_, Mix> {
    mix.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Plays the sounds. Ends when dropped.
#[derive(Debug)]
pub struct FoleyPlayer {
    orders: Option<mpsc::Sender<(FoleySound, Instant)>>,
    mix: Arc<Mutex<Mix>>,
    volume: Arc<AtomicU8>,
    thread: Option<JoinHandle<()>>,
}

impl FoleyPlayer {
    /// Plays on the device of `choice` once there is something to play; until
    /// then nothing is opened.
    ///
    /// # Errors
    /// The system gives no thread.
    pub fn start(choice: &DeviceChoice) -> Result<Self, AudioError> {
        let (orders, todo) = mpsc::channel();
        let mix = Arc::new(Mutex::new(Mix::default()));
        let volume = Arc::new(AtomicU8::new(0));
        let (its_mix, its_volume) = (Arc::clone(&mix), Arc::clone(&volume));
        // Whether the voice has a device is none of its business.
        let choice = choice.apart();
        let thread = std::thread::Builder::new()
            .name("nudgeling-foley".into())
            .spawn(move || run(&todo, choice, &its_mix, &its_volume))
            .map_err(|e| AudioError::Device {
                what: "thread spawn",
                message: e.to_string(),
            })?;
        Ok(Self {
            orders: Some(orders),
            mix,
            volume,
            thread: Some(thread),
        })
    }

    /// How loud, in percent.
    pub fn set_volume(&self, percent: u8) {
        self.volume.store(percent.min(100), Ordering::Relaxed);
    }

    /// Plays `sound` right now, or not at all.
    pub fn play(&self, sound: FoleySound) {
        if let Some(orders) = &self.orders {
            let _ = orders.send((sound, Instant::now()));
        }
    }

    /// Whether the speakers may play one of them right now.
    #[must_use]
    pub fn is_sounding(&self) -> bool {
        lock(&self.mix)
            .until
            .is_some_and(|end| Instant::now() < end)
    }
}

impl Drop for FoleyPlayer {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    todo: &mpsc::Receiver<(FoleySound, Instant)>,
    choice: DeviceChoice,
    mix: &Arc<Mutex<Mix>>,
    volume: &Arc<AtomicU8>,
) {
    let follower = Follower::new(AudioUse::Output, choice);
    let open = || {
        follower.open(|device| {
            let (on_rate, mix, volume) = (Arc::clone(mix), Arc::clone(mix), Arc::clone(volume));
            open_playing(
                device,
                move |rate| lock(&on_rate).rate = rate,
                move |out, channels| {
                    lock(&mix).fill(out, channels, gain(volume.load(Ordering::Relaxed)));
                },
            )
        })
    };
    let mut stream: Option<(cpal::Stream, Lost)> = None;
    let mut last = Instant::now();
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_secs());
    loop {
        let order = if stream.is_some() {
            todo.recv_timeout(LOOK_EVERY)
        } else {
            todo.recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        if stream
            .as_ref()
            .is_some_and(|(_, lost)| lost.is_set() || follower.is_outdated())
        {
            stream = None;
        }
        match order {
            Ok((sound, wanted)) => {
                last = Instant::now();
                if stream.is_none() {
                    lock(mix).playing.clear();
                    stream = open()
                        .inspect_err(|err| tracing::debug!(%err, "nothing to play small sounds on"))
                        .ok();
                }
                if stream.is_some() && wanted.elapsed() < TOO_LATE {
                    seed = seed.wrapping_add(1);
                    let sound = make(sound, seed);
                    lock(mix).add(sound, Instant::now());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if last.elapsed() > CLOSES_AFTER {
                    stream = None;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::{VAD_SAMPLE_RATE, Vad, VadConfig};
    use crate::wav::resample;

    fn loudest(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |max: f32, s| max.max(s.abs()))
    }

    #[test]
    fn they_are_soft_short_and_clean() {
        for sound in FoleySound::ALL {
            for seed in 0..60 {
                let pcm = make(sound, seed);
                let s = &pcm.samples;
                let what = format!("{sound:?} {seed}");
                assert!(s.iter().all(|v| v.is_finite()), "{what}");
                let peak = loudest(s);
                assert!((0.03..=0.14).contains(&peak), "{what}: peak {peak}");
                let seconds = pcm.duration_secs();
                let longest = if sound == FoleySound::Bell { 2.0 } else { 0.75 };
                assert!((0.08..=longest).contains(&seconds), "{what}: {seconds} s");
                #[allow(clippy::cast_precision_loss)]
                let mean = s.iter().sum::<f32>() / s.len() as f32;
                assert!(mean.abs() < 0.01 * peak, "{what}: constant part {mean}");
                // No click: it comes from silence and goes back there.
                let ends = loudest(&s[..8]).max(loudest(&s[s.len() - 48..]));
                assert!(ends < 0.05 * peak, "{what}: ends at {ends}");
                // It is there at once.
                let begins = s.iter().position(|v| v.abs() > 0.2 * peak);
                let late = if sound == FoleySound::Page { 9600 } else { 960 };
                assert!(begins.is_some_and(|i| i < late), "{what}: {begins:?}");
            }
        }
    }

    #[test]
    fn no_two_are_alike() {
        for sound in FoleySound::ALL {
            assert_eq!(make(sound, 1), make(sound, 1));
            let peaks: Vec<f32> = (0..20).map(|i| loudest(&make(sound, i).samples)).collect();
            let least = peaks.iter().copied().fold(1.0, f32::min);
            assert!(loudest(&peaks) > 1.1 * least, "{sound:?}: {peaks:?}");
        }
    }

    /// Far louder than any microphone hears them from the speakers.
    #[test]
    fn nobody_takes_them_for_a_voice() {
        for is_speaking in [false, true] {
            let mut vad = Vad::neural(VadConfig::default());
            let mut chance = Chance::new(3);
            let mut hiss =
                |count: usize| -> Vec<f32> { (0..count).map(|_| 0.001 * chance.noise()).collect() };
            vad.push(&hiss(16_000));
            vad.set_barge_in(is_speaking);
            for seed in 0..12 {
                for sound in FoleySound::ALL {
                    let pcm = make(sound, seed);
                    // Typing and walking go on for a while.
                    for _ in 0..3 {
                        let mut heard = resample(&pcm.samples, RATE, VAD_SAMPLE_RATE);
                        heard.extend(vec![0.0; 1600]);
                        let room = hiss(heard.len());
                        heard.iter_mut().zip(room).for_each(|(s, h)| *s += h);
                        let events = vad.push(&heard);
                        assert!(events.is_empty(), "{sound:?}: {}", events.len());
                    }
                }
            }
        }
    }

    #[test]
    fn mixes_without_clipping_and_ends() {
        let now = Instant::now();
        let mut mix = Mix {
            rate: 24_000,
            ..Mix::default()
        };
        let loud = Pcm {
            sample_rate: RATE,
            samples: vec![0.6; 480],
        };
        for _ in 0..MOST + 3 {
            mix.add(loud.clone(), now);
        }
        assert_eq!(mix.playing.len(), MOST);
        assert!(mix.until.is_some_and(|end| end > now + ECHOES));
        let mut out = vec![0.0; 2 * 300];
        mix.fill(&mut out, 2, 1.0);
        assert!((out[0] - 1.0).abs() < 1e-6 && out[0] == out[1]);
        // 480 samples at 48 kHz last 240 at 24 kHz.
        assert!(out[2 * 238] > 0.9 && out[2 * 241] == 0.0);
        assert!(mix.playing.is_empty());
        mix.add(loud, now);
        mix.fill(&mut out, 2, 0.0);
        assert!(loudest(&out) == 0.0, "volume 0");
    }

    #[test]
    fn opens_nothing_until_it_is_needed() {
        let player = FoleyPlayer::start(&DeviceChoice::default()).expect("thread");
        assert!(!player.is_sounding());
        drop(player);
    }
}
