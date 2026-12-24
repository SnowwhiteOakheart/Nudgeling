//! Needs that rise and fall with time and with what happens. What the buddy
//! does when left alone follows from them.

use nudgeling_protocol::{Descent, Food, Gesture, UiLanguage};
use serde::{Deserialize, Serialize};

use super::Now;
use crate::mood::XorShift;

/// After this many meals of the same food it wants something else.
pub(super) const SAME_FOOD: usize = 2;
const HOUR_MS: f32 = 3_600_000.0;
/// Not running for longer than this it slept, and missed things only slowly.
const APART_AFTER_MS: i64 = 5 * 60_000;
const APART_GROWTH: f32 = 0.05;
const APART_MOST: f32 = 0.75;
/// Asleep it recovers this fast (per hour).
const RECOVERY: f32 = 12.0;
/// From here on a need leads what it does.
const LEADS: f32 = 0.55;
/// Share of strolls that go to the favourite place.
const FAVORITE_SHARE: f32 = 0.4;
/// Share of the times it rests or looks around that it sits down for it.
const SIT_TO_REST: f32 = 0.5;
const SIT_TO_LOOK: f32 = 0.25;

/// A sit of one to four minutes somewhere on the edge.
fn sit(rng: &mut XorShift) -> IdleAction {
    let share = rng.next_f32();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let seconds = (60.0 + 180.0 * rng.next_f32()) as u16;
    IdleAction::Sit { share, seconds }
}

/// What sets one buddy's idle life apart from another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Temperament {
    /// Wanders about a lot.
    #[default]
    Curious,
    /// Rests a lot.
    Lazy,
    /// Always up for something.
    Playful,
    /// Wants to be near the user.
    Cuddly,
    /// Quiet and patient.
    Shy,
}

/// How a snack goes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taste {
    /// Loves it.
    Favorite,
    /// Fine.
    Fine,
    /// The same as the last times.
    Again,
    /// Does not like it.
    Disliked,
}

impl Temperament {
    /// How `food` goes down after the `last` ones.
    #[must_use]
    pub fn taste(self, food: Food, last: &[Food]) -> Taste {
        let (favorite, disliked) = match self {
            Self::Curious => (Food::Onigiri, Food::Tea),
            Self::Lazy => (Food::Cake, Food::Apple),
            Self::Playful => (Food::Apple, Food::Tea),
            Self::Cuddly => (Food::Cake, Food::Onigiri),
            Self::Shy => (Food::Tea, Food::Cake),
        };
        if last.len() >= SAME_FOOD && last.iter().rev().take(SAME_FOOD).all(|f| *f == food) {
            Taste::Again
        } else if food == favorite {
            Taste::Favorite
        } else if food == disliked {
            Taste::Disliked
        } else {
            Taste::Fine
        }
    }

    /// Factor on the pauses between two things it does.
    #[must_use]
    pub const fn pause(self) -> f32 {
        match self {
            Self::Curious => 0.85,
            Self::Lazy => 1.4,
            Self::Playful => 0.75,
            Self::Cuddly => 1.0,
            Self::Shy => 1.1,
        }
    }

    /// Takes one poke more before it minds.
    #[must_use]
    pub const fn is_patient(self) -> bool {
        matches!(self, Self::Lazy | Self::Shy)
    }

    /// Factors on how fast the needs grow.
    const fn growth(self) -> Levels {
        let mut f = Levels {
            rest: 1.0,
            curiosity: 1.0,
            closeness: 1.0,
            play: 1.0,
        };
        match self {
            Self::Curious => f.curiosity = 1.4,
            Self::Lazy => {
                f.rest = 1.6;
                f.play = 0.6;
                f.curiosity = 0.7;
            }
            Self::Playful => {
                f.play = 1.5;
                f.rest = 0.8;
            }
            Self::Cuddly => f.closeness = 1.7,
            Self::Shy => {
                f.closeness = 0.7;
                f.curiosity = 0.8;
            }
        }
        f
    }

    /// What only the user can satisfy grows up to here and no further, so it
    /// does not drown out everything else after an hour of work.
    const fn most(self) -> Levels {
        Levels {
            rest: 1.0,
            curiosity: 1.0,
            closeness: if matches!(self, Self::Cuddly) {
                0.7
            } else {
                0.5
            },
            play: if matches!(self, Self::Playful) {
                0.8
            } else {
                0.65
            },
        }
    }
}

/// One value per need.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Levels {
    /// Tiredness.
    pub rest: f32,
    /// Wants to see something else.
    pub curiosity: f32,
    /// Wants attention.
    pub closeness: f32,
    /// Wants to play.
    pub play: f32,
}

/// Growth per hour while awake.
const GROWTH: Levels = Levels {
    rest: 1.5,
    curiosity: 3.0,
    closeness: 0.5,
    play: 0.9,
};

/// Something that happened to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happening {
    /// Was petted.
    Petted,
    /// The user talked with it.
    Talked,
    /// They did something together.
    Played,
    /// Got a snack.
    Fed,
    /// Fell from high up.
    Dropped,
}

/// Something it does by itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IdleAction {
    /// A gesture on the spot.
    Gesture(Gesture),
    /// Walks to this place on the floor (0 left .. 1 right).
    Stroll {
        /// Target.
        share: f32,
    },
    /// Goes to where the user works and says hello.
    ComeCloser,
    /// Looks at what the user does.
    Watch,
    /// Plays with an icon of the desktop.
    Icon,
    /// Sits down on a window for a while.
    Sit {
        /// Where on the edge (0 left .. 1 right).
        share: f32,
        /// How long, in seconds.
        seconds: u16,
    },
}

/// Needs (0 satisfied .. 1 strong) and what happened today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Needs {
    /// Levels.
    pub levels: Levels,
    /// As of this time (ms since the epoch, 0 = not begun).
    pub at_ms: i64,
    /// Day the counts below belong to.
    pub day: Option<chrono::NaiveDate>,
    /// Times petted that day.
    pub petted: u32,
    /// Times dropped from high up that day.
    pub dropped: u32,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            levels: Levels {
                rest: 0.2,
                curiosity: 0.5,
                closeness: 0.3,
                play: 0.4,
            },
            at_ms: 0,
            day: None,
            petted: 0,
            dropped: 0,
        }
    }
}

/// Grows towards `most`, but never drops when already above it.
fn grow(level: &mut f32, by: f32, most: f32) {
    *level = level.max((*level + by).min(most));
}

fn ease(level: &mut f32, by: f32) {
    *level = (*level - by).clamp(0.0, 1.0);
}

fn one_of(rng: &mut XorShift, gestures: &[Gesture]) -> Gesture {
    gestures[rng.next_index(gestures.len())]
}

impl Needs {
    /// Time passed.
    pub fn drift(&mut self, now: Now, temperament: Temperament) {
        let gone = now.ms - self.at_ms;
        let begun = self.at_ms != 0 && gone > 0;
        self.at_ms = now.ms;
        if !begun {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let hours = gone as f32 / HOUR_MS;
        let factor = temperament.growth();
        let most = temperament.most();
        let l = &mut self.levels;
        if gone > APART_AFTER_MS {
            let slow = hours * APART_GROWTH;
            ease(&mut l.rest, RECOVERY * hours);
            grow(
                &mut l.curiosity,
                GROWTH.curiosity * factor.curiosity * slow,
                APART_MOST,
            );
            grow(
                &mut l.closeness,
                GROWTH.closeness * factor.closeness * slow,
                APART_MOST,
            );
            grow(&mut l.play, GROWTH.play * factor.play * slow, APART_MOST);
        } else {
            grow(&mut l.rest, GROWTH.rest * factor.rest * hours, most.rest);
            grow(
                &mut l.curiosity,
                GROWTH.curiosity * factor.curiosity * hours,
                most.curiosity,
            );
            grow(
                &mut l.closeness,
                GROWTH.closeness * factor.closeness * hours,
                most.closeness,
            );
            grow(&mut l.play, GROWTH.play * factor.play * hours, most.play);
        }
    }

    /// Something happened that satisfies (or costs) it.
    pub fn happened(&mut self, now: Now, what: Happening) {
        if self.day != Some(now.day) {
            self.day = Some(now.day);
            self.petted = 0;
            self.dropped = 0;
        }
        let l = &mut self.levels;
        match what {
            Happening::Petted => {
                ease(&mut l.closeness, 0.35);
                ease(&mut l.play, 0.15);
                self.petted = self.petted.saturating_add(1);
            }
            Happening::Talked => ease(&mut l.closeness, 0.2),
            Happening::Played => {
                ease(&mut l.play, 0.5);
                ease(&mut l.closeness, 0.15);
                ease(&mut l.rest, -0.08);
            }
            Happening::Fed => {
                ease(&mut l.closeness, 0.2);
                ease(&mut l.rest, 0.1);
            }
            Happening::Dropped => {
                ease(&mut l.curiosity, 0.2);
                self.dropped = self.dropped.saturating_add(1);
            }
        }
    }

    /// Picks what to do now, mostly out of its strongest need, and satisfies
    /// that need a little.
    pub(super) fn choose(
        &mut self,
        favorite_spot: Option<f32>,
        bond_level: usize,
        rng: &mut XorShift,
    ) -> IdleAction {
        let l = self.levels;
        // A leading need counts three times as much.
        let weight =
            |level: f32| (0.3 + 2.1 * level * level) * if level >= LEADS { 3.0 } else { 1.0 };
        let weights = [
            weight(l.rest),
            weight(l.curiosity),
            weight(l.closeness),
            weight(l.play),
        ];
        let mut roll = rng.next_f32() * weights.iter().sum::<f32>();
        let need = weights
            .iter()
            .position(|w| {
                roll -= w;
                roll < 0.0
            })
            .unwrap_or(0);
        let l = &mut self.levels;
        let sits = match need {
            0 => SIT_TO_REST,
            1 => SIT_TO_LOOK,
            _ => 0.0,
        };
        if rng.next_f32() < sits {
            ease(
                if need == 0 {
                    &mut l.rest
                } else {
                    &mut l.curiosity
                },
                0.4,
            );
            return sit(rng);
        }
        match need {
            0 => {
                ease(&mut l.rest, 0.3);
                IdleAction::Gesture(one_of(
                    rng,
                    &[Gesture::Yawn, Gesture::Stretch, Gesture::RubEyes],
                ))
            }
            1 => {
                ease(&mut l.curiosity, 0.3);
                let roll = rng.next_f32();
                if roll < 0.12 {
                    return IdleAction::Gesture(Gesture::Think);
                }
                if roll < 0.3 {
                    return IdleAction::Watch;
                }
                let anywhere = 0.08 + 0.84 * rng.next_f32();
                let share = match favorite_spot {
                    Some(spot) if rng.next_f32() < FAVORITE_SHARE => spot,
                    _ => anywhere,
                };
                IdleAction::Stroll { share }
            }
            2 => {
                ease(&mut l.closeness, 0.1);
                if rng.next_f32() < 0.4 {
                    return IdleAction::ComeCloser;
                }
                IdleAction::Gesture(if bond_level >= 3 {
                    one_of(rng, &[Gesture::Wave, Gesture::Heart, Gesture::Sigh])
                } else {
                    one_of(rng, &[Gesture::Wave, Gesture::Sigh])
                })
            }
            _ => {
                ease(&mut l.play, 0.25);
                if rng.next_f32() < 0.35 {
                    return IdleAction::Icon;
                }
                IdleAction::Gesture(one_of(
                    rng,
                    &[Gesture::Dance, Gesture::Cheer, Gesture::Jump, Gesture::Clap],
                ))
            }
        }
    }

    /// Standing at the edge of a window: how it gets down, or not at all.
    /// Tired it stays, curious it goes; the rope is for fun. `must`: it has sat
    /// long enough.
    pub(super) fn dares(&self, high: bool, must: bool, rng: &mut XorShift) -> Option<Descent> {
        let l = self.levels;
        let stays = (0.45 + 0.4 * l.rest - 0.35 * l.curiosity).clamp(0.1, 0.85);
        if !must && rng.next_f32() < stays {
            return None;
        }
        let roll = rng.next_f32();
        let rope = 0.15 + 0.35 * l.play;
        Some(match high {
            true if roll < rope => Descent::Rope,
            false if roll < 0.75 => Descent::Jump,
            _ => Descent::Climb,
        })
    }

    /// The strongest need and today's events, for the language model.
    pub(super) fn prompt_note(&self, now: Now, language: UiLanguage) -> Option<String> {
        let german = language == UiLanguage::De;
        let l = self.levels;
        let (level, felt) = [
            (l.rest, ("müde", "tired")),
            (
                l.curiosity,
                ("neugierig und etwas unruhig", "curious and a bit restless"),
            ),
            (l.closeness, ("anhänglich", "clingy")),
            (l.play, ("in Spiellaune", "in the mood for a game")),
        ]
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
        let mut parts = Vec::new();
        if level >= LEADS {
            parts.push(if german {
                format!("Du bist gerade {}.", felt.0)
            } else {
                format!("Right now you are {}.", felt.1)
            });
        }
        if self.day == Some(now.day) {
            if self.petted > 0 {
                parts.push(if german {
                    format!("Heute wurdest du {}-mal gestreichelt.", self.petted)
                } else {
                    format!("Times you were petted today: {}.", self.petted)
                });
            }
            if self.dropped > 0 {
                let dropped = if german {
                    "Heute hat der Nutzer dich aus der Höhe fallen lassen."
                } else {
                    "Today the user dropped you from high up."
                };
                parts.push(dropped.to_owned());
            }
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: i64) -> Now {
        Now {
            ms,
            day: chrono::NaiveDate::from_ymd_opt(2026, 3, 2).expect("date"),
            minute: 600,
        }
    }

    fn work(needs: &mut Needs, temperament: Temperament, minutes: i64) {
        let start = needs.at_ms.max(1);
        for m in 0..=minutes {
            needs.drift(at(start + m * 60_000), temperament);
        }
    }

    #[test]
    fn needs_grow_with_a_ceiling() {
        let mut needs = Needs::default();
        work(&mut needs, Temperament::Curious, 180);
        assert!(needs.levels.curiosity > 0.99);
        assert!((needs.levels.closeness - 0.5).abs() < 0.01);
        let mut cuddly = Needs::default();
        work(&mut cuddly, Temperament::Cuddly, 180);
        assert!((cuddly.levels.closeness - 0.7).abs() < 0.01);
    }

    #[test]
    fn comes_down_as_it_feels() {
        let count = |rest: f32, play: f32, high: bool, must: bool| {
            let mut needs = Needs::default();
            needs.levels.rest = rest;
            needs.levels.play = play;
            let mut rng = XorShift::new(7);
            let mut n = [0; 4];
            for _ in 0..1000 {
                n[match needs.dares(high, must, &mut rng) {
                    None => 0,
                    Some(Descent::Jump) => 1,
                    Some(Descent::Climb) => 2,
                    Some(Descent::Rope) => 3,
                }] += 1;
            }
            n
        };
        let [stays, jumps, climbs, ropes] = count(0.2, 0.4, true, false);
        assert!(stays > 200 && climbs > 200 && ropes > 50 && jumps == 0);
        assert!(climbs > ropes, "the rope is something special");
        let [tired, ..] = count(1.0, 0.4, true, false);
        assert!(tired > stays);
        let [_, _, _, playful] = count(0.2, 1.0, true, false);
        assert!(playful > ropes);
        let [stays, jumps, climbs, ropes] = count(1.0, 0.4, false, true);
        assert!(stays == 0 && jumps > climbs && climbs > 0 && ropes == 0);
    }

    #[test]
    fn a_night_apart_rests_it() {
        let mut needs = Needs::default();
        work(&mut needs, Temperament::Lazy, 120);
        let tired = needs.levels.rest;
        needs.drift(at(needs.at_ms + 9 * 3_600_000), Temperament::Lazy);
        assert!(tired > 0.9 && needs.levels.rest < 0.01);
        assert!(needs.levels.closeness <= APART_MOST);
    }

    #[test]
    fn a_clock_set_back_changes_nothing() {
        let mut needs = Needs::default();
        work(&mut needs, Temperament::Shy, 10);
        let before = needs.levels;
        needs.drift(at(5), Temperament::Shy);
        assert_eq!(needs.levels, before);
    }

    #[test]
    fn the_strongest_need_decides_mostly() {
        let mut rng = XorShift::new(5);
        let (mut strolls, mut watched) = (0, 0);
        for _ in 0..200 {
            let mut needs = Needs::default();
            needs.levels.curiosity = 1.0;
            match needs.choose(Some(0.25), 0, &mut rng) {
                IdleAction::Stroll { share } => {
                    assert!((0.0..=1.0).contains(&share));
                    strolls += 1;
                }
                IdleAction::Watch => watched += 1,
                IdleAction::ComeCloser | IdleAction::Icon => {}
                IdleAction::Gesture(g) => assert_ne!(g, Gesture::Heart, "needs a closer bond"),
                IdleAction::Sit { share, seconds } => {
                    assert!((0.0..=1.0).contains(&share) && (60..=240).contains(&seconds));
                }
            }
        }
        assert!(strolls > 70, "{strolls}");
        assert!(watched > 5, "{watched}");
    }
}
