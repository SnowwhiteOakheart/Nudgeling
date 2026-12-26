//! Mood model.
//!
//! The mood is a continuous vector (energy, valence, playfulness) that
//! * relaxes exponentially towards the personality baseline,
//! * is pushed by [`Stimulus`] events (praise, being ignored, effort, ...),
//! * occasionally swings randomly (personality `volatility`).
//!
//! A discrete [`MoodLabel`] is derived via nearest prototype with
//! hysteresis, so the stage's idle animation set does not flicker.

use std::time::Duration;

use nudgeling_protocol::{MoodLabel, MoodSnapshot};
use serde::{Deserialize, Serialize};

/// Static character traits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Personality {
    /// Resting energy `0..=1`.
    pub baseline_energy: f32,
    /// Resting valence `-1..=1`.
    pub baseline_valence: f32,
    /// Resting playfulness `0..=1`.
    pub baseline_playfulness: f32,
    /// Random mood swing tendency `0..=1`.
    pub volatility: f32,
    /// Fraction of the gap to baseline closed per minute `0..=1`.
    pub recovery_per_minute: f32,
}

impl Default for Personality {
    fn default() -> Self {
        Self {
            baseline_energy: 0.6,
            baseline_valence: 0.35,
            baseline_playfulness: 0.6,
            volatility: 0.3,
            recovery_per_minute: 0.08,
        }
    }
}

/// Continuous mood vector.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoodVector {
    /// `0..=1`
    pub energy: f32,
    /// `-1..=1`
    pub valence: f32,
    /// `0..=1`
    pub playfulness: f32,
}

impl MoodVector {
    fn clamped(self) -> Self {
        Self {
            energy: self.energy.clamp(0.0, 1.0),
            valence: self.valence.clamp(-1.0, 1.0),
            playfulness: self.playfulness.clamp(0.0, 1.0),
        }
    }

    fn add(self, d: Self) -> Self {
        Self {
            energy: self.energy + d.energy,
            valence: self.valence + d.valence,
            playfulness: self.playfulness + d.playfulness,
        }
        .clamped()
    }

    fn distance(self, other: Self) -> f32 {
        let de = self.energy - other.energy;
        // Valence spans twice the range; halve it to weight dimensions equally.
        let dv = (self.valence - other.valence) * 0.5;
        let dp = self.playfulness - other.playfulness;
        (de * de + dv * dv + dp * dp).sqrt()
    }
}

const fn v(energy: f32, valence: f32, playfulness: f32) -> MoodVector {
    MoodVector {
        energy,
        valence,
        playfulness,
    }
}

/// Prototype mood vector per label.
const PROTOTYPES: [(MoodLabel, MoodVector); 7] = [
    (MoodLabel::Excited, v(0.9, 0.7, 0.7)),
    (MoodLabel::Playful, v(0.75, 0.5, 0.9)),
    (MoodLabel::Cheerful, v(0.6, 0.5, 0.5)),
    (MoodLabel::Calm, v(0.45, 0.2, 0.3)),
    (MoodLabel::Sleepy, v(0.15, 0.1, 0.2)),
    (MoodLabel::Bored, v(0.4, -0.15, 0.15)),
    (MoodLabel::Grumpy, v(0.5, -0.6, 0.2)),
];

/// A new label must be closer than the current one by this margin.
const HYSTERESIS: f32 = 0.06;

/// Events that influence the mood.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Stimulus {
    /// User said hello / came back.
    UserGreeted,
    /// User praised or thanked the buddy.
    UserPraised,
    /// User was rude.
    UserScolded,
    /// No interaction for a while.
    UserIgnored {
        /// Minutes without interaction.
        minutes: f32,
    },
    /// User petted the buddy.
    Petted,
    /// Poked, woken or dropped.
    Startled,
    /// Poked again and again.
    Annoyed,
    /// One conversation exchange.
    ConversationTurn,
    /// An action (e.g. window push) succeeded.
    TaskSucceeded,
    /// An action failed.
    TaskFailed,
    /// Physical exertion with effort `0..=1`.
    PhysicalEffort {
        /// Effort.
        effort: f32,
    },
    /// Arbitrary delta (scripting/tests).
    Custom {
        /// Energy delta.
        energy: f32,
        /// Valence delta.
        valence: f32,
        /// Playfulness delta.
        playfulness: f32,
    },
}

impl Stimulus {
    fn delta(self) -> MoodVector {
        match self {
            Self::UserGreeted => v(0.10, 0.15, 0.10),
            Self::UserPraised => v(0.05, 0.30, 0.10),
            Self::UserScolded => v(0.0, -0.35, -0.15),
            Self::UserIgnored { minutes } => {
                let m = (minutes / 30.0).clamp(0.0, 1.0);
                v(-0.10 * m, -0.15 * m, -0.20 * m)
            }
            Self::Petted => v(0.0, 0.08, 0.04),
            Self::Startled => v(0.06, -0.04, 0.0),
            Self::Annoyed => v(0.03, -0.15, -0.08),
            Self::ConversationTurn => v(0.02, 0.03, 0.03),
            Self::TaskSucceeded => v(0.0, 0.15, 0.05),
            Self::TaskFailed => v(-0.05, -0.15, -0.05),
            Self::PhysicalEffort { effort } => v(-0.15 * effort.clamp(0.0, 1.0), 0.0, 0.0),
            Self::Custom {
                energy,
                valence,
                playfulness,
            } => v(energy, valence, playfulness),
        }
    }
}

/// Mood state machine interface.
pub trait MoodEngine: Send + std::fmt::Debug {
    /// Current snapshot for the stage and logging.
    fn snapshot(&self) -> MoodSnapshot;

    /// Applies an event. Returns the new snapshot if the label changed.
    fn apply(&mut self, stimulus: Stimulus) -> Option<MoodSnapshot>;

    /// Advances time (decay & random swings). Returns the new snapshot if
    /// the label changed.
    fn tick(&mut self, dt: Duration) -> Option<MoodSnapshot>;

    /// Urge to act proactively `0..=1` (bored + energetic + playful).
    fn initiative_drive(&self) -> f32;

    /// One-sentence mood description for the LLM system prompt.
    fn prompt_hint(&self) -> String;
}

/// Small deterministic PRNG (xorshift64*), avoids a `rand` dependency.
#[derive(Debug, Clone)]
pub(crate) struct XorShift(u64);

impl XorShift {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    /// Uniform index below `len` (0 if `len` is 0).
    pub(crate) fn next_index(&mut self, len: usize) -> usize {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let index = (self.next_f32() * len as f32) as usize;
        index.min(len.saturating_sub(1))
    }

    /// Uniform in `0..1`.
    pub(crate) fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let bits = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40; // 24 bits
        #[allow(clippy::cast_precision_loss)]
        let unit = bits as f32 / (1u64 << 24) as f32;
        unit
    }

    /// Uniform in `-1..1`.
    fn next_signed(&mut self) -> f32 {
        self.next_f32().mul_add(2.0, -1.0)
    }
}

/// Default [`MoodEngine`].
#[derive(Debug, Clone)]
pub struct DefaultMoodEngine {
    personality: Personality,
    mood: MoodVector,
    label: MoodLabel,
    rng: XorShift,
}

impl DefaultMoodEngine {
    /// Starts at the personality baseline. `seed` makes swings reproducible.
    #[must_use]
    pub fn new(personality: Personality, seed: u64) -> Self {
        let mood = v(
            personality.baseline_energy,
            personality.baseline_valence,
            personality.baseline_playfulness,
        )
        .clamped();
        Self {
            label: nearest_label(mood),
            personality,
            mood,
            rng: XorShift::new(seed),
        }
    }

    /// Raw mood vector.
    #[must_use]
    pub const fn vector(&self) -> MoodVector {
        self.mood
    }

    /// Another mood at once.
    pub fn set(&mut self, mood: MoodVector) -> MoodSnapshot {
        self.mood = mood.clamped();
        self.label = nearest_label(self.mood);
        self.snapshot()
    }

    /// What the mood comes back to.
    #[must_use]
    pub fn baseline(&self) -> MoodVector {
        v(
            self.personality.baseline_energy,
            self.personality.baseline_valence,
            self.personality.baseline_playfulness,
        )
    }

    fn relabel(&mut self) -> Option<MoodSnapshot> {
        let best = nearest_label(self.mood);
        if best == self.label {
            return None;
        }
        let current_dist = self.mood.distance(prototype(self.label));
        let best_dist = self.mood.distance(prototype(best));
        if best_dist + HYSTERESIS < current_dist {
            self.label = best;
            Some(self.snapshot())
        } else {
            None
        }
    }
}

fn prototype(label: MoodLabel) -> MoodVector {
    PROTOTYPES
        .iter()
        .find(|(l, _)| *l == label)
        .map_or(v(0.5, 0.0, 0.5), |(_, p)| *p)
}

fn nearest_label(mood: MoodVector) -> MoodLabel {
    PROTOTYPES
        .iter()
        .min_by(|a, b| mood.distance(a.1).total_cmp(&mood.distance(b.1)))
        .map_or(MoodLabel::Calm, |(l, _)| *l)
}

impl MoodEngine for DefaultMoodEngine {
    fn snapshot(&self) -> MoodSnapshot {
        MoodSnapshot {
            label: self.label,
            energy: self.mood.energy,
            valence: self.mood.valence,
            playfulness: self.mood.playfulness,
        }
    }

    fn apply(&mut self, stimulus: Stimulus) -> Option<MoodSnapshot> {
        self.mood = self.mood.add(stimulus.delta());
        self.relabel()
    }

    fn tick(&mut self, dt: Duration) -> Option<MoodSnapshot> {
        let minutes = dt.as_secs_f32() / 60.0;
        if minutes <= 0.0 {
            return None;
        }
        // Exponential relaxation towards baseline.
        let rate = self.personality.recovery_per_minute.clamp(0.0, 1.0);
        let k = 1.0 - (1.0 - rate).powf(minutes);
        let base = self.baseline();
        self.mood = MoodVector {
            energy: self.mood.energy + (base.energy - self.mood.energy) * k,
            valence: self.mood.valence + (base.valence - self.mood.valence) * k,
            playfulness: self.mood.playfulness + (base.playfulness - self.mood.playfulness) * k,
        }
        .clamped();

        // Random swings: expected `volatility * 0.1` swings per minute.
        let swing_probability = (self.personality.volatility * 0.1 * minutes).clamp(0.0, 1.0);
        if self.rng.next_f32() < swing_probability {
            let strength = 0.15 + 0.25 * self.personality.volatility;
            let delta = v(
                self.rng.next_signed() * strength * 0.5,
                self.rng.next_signed() * strength,
                self.rng.next_signed() * strength,
            );
            tracing::debug!(?delta, "mood swing");
            self.mood = self.mood.add(delta);
        }
        self.relabel()
    }

    fn initiative_drive(&self) -> f32 {
        // Low valence = craving attention; maps -1..1 to 1..0.
        let attention_need = (1.0 - self.mood.valence) * 0.5;
        (self.mood.energy * 0.4 + self.mood.playfulness * 0.4 + attention_need * 0.2)
            .clamp(0.0, 1.0)
    }

    fn prompt_hint(&self) -> String {
        let label = match self.label {
            MoodLabel::Cheerful => "cheerful",
            MoodLabel::Playful => "playful and a bit mischievous",
            MoodLabel::Excited => "excited and bubbly",
            MoodLabel::Calm => "calm and relaxed",
            MoodLabel::Sleepy => "sleepy and slow",
            MoodLabel::Bored => "a little bored and craving attention",
            MoodLabel::Grumpy => "grumpy and slightly sarcastic",
        };
        format!(
            "You currently feel {label} (energy {:.2}, mood {:+.2}, playfulness {:.2}). \
             Let this colour tone and word choice subtly; never mention the numbers.",
            self.mood.energy, self.mood.valence, self.mood.playfulness
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> DefaultMoodEngine {
        DefaultMoodEngine::new(
            Personality {
                volatility: 0.0,
                ..Personality::default()
            },
            42,
        )
    }

    #[test]
    fn scolding_makes_grumpy_and_decays_back() {
        let mut e = engine();
        let start = e.snapshot().label;
        let mut changed = None;
        for _ in 0..3 {
            changed = e.apply(Stimulus::UserScolded).or(changed);
        }
        assert_eq!(changed.map(|s| s.label), Some(MoodLabel::Grumpy));
        for _ in 0..120 {
            e.tick(Duration::from_secs(60));
        }
        assert_eq!(e.snapshot().label, start);
    }

    #[test]
    fn hysteresis_prevents_flicker() {
        let mut e = engine();
        let label = e.snapshot().label;
        // Tiny nudges must not flip the label.
        for _ in 0..5 {
            assert!(
                e.apply(Stimulus::Custom {
                    energy: 0.01,
                    valence: 0.0,
                    playfulness: 0.0
                })
                .is_none()
            );
        }
        assert_eq!(e.snapshot().label, label);
    }

    #[test]
    fn values_stay_in_range() {
        let mut e = DefaultMoodEngine::new(
            Personality {
                volatility: 1.0,
                ..Personality::default()
            },
            7,
        );
        for _ in 0..1000 {
            e.apply(Stimulus::PhysicalEffort { effort: 1.0 });
            e.tick(Duration::from_secs(30));
            let s = e.snapshot();
            assert!((0.0..=1.0).contains(&s.energy));
            assert!((-1.0..=1.0).contains(&s.valence));
            assert!((0.0..=1.0).contains(&s.playfulness));
            assert!((0.0..=1.0).contains(&e.initiative_drive()));
        }
    }

    #[test]
    fn prompt_hint_talks_to_the_model() {
        assert!(engine().prompt_hint().starts_with("You currently feel"));
    }
}
