//! Needs that rise and fall with time and with what happens. What the buddy
//! does when left alone follows from them.

use jiff::civil::Date;
pub use nudgeling_protocol::Temperament;
use nudgeling_protocol::{Activity, Descent, Food, Gesture, NeedBars, PromptLanguage};
use serde::{Deserialize, Serialize};

use super::Now;
use super::lines::Topic;
use super::pastimes::{PASTIMES, Pastime};
use super::wishes::Wish;
use crate::mood::XorShift;

/// After this many meals of the same food it wants something else.
pub(super) const SAME_FOOD: usize = 2;
/// So many snacks it remembers for the language model.
pub(super) const MOST_SNACKS: usize = 5;
const HOUR_MS: f32 = 3_600_000.0;
/// Not running for longer than this it slept, and missed things only slowly.
const APART_AFTER_MS: i64 = 5 * 60_000;
const APART_GROWTH: f32 = 0.05;
const APART_MOST: f32 = 0.75;
/// Asleep it recovers this fast (per hour).
const RECOVERY: f32 = 12.0;
/// The same while it sleeps on the screen, where everything else goes on slowly.
const SLEEPING_RECOVERY: f32 = 3.0;
const SLEEPING_GROWTH: f32 = 0.3;
/// Chance of a pastime that a temperament likes as usual.
const PASTIME_SHARE: f32 = 0.25;
/// Share of what a need can grow to from which it is felt.
const FELT: f32 = 0.85;
/// From here on a need leads what it does.
const LEADS: f32 = 0.55;
/// Share of strolls that go to the favourite place.
const FAVORITE_SHARE: f32 = 0.4;
/// Share of the times it rests or looks around that it sits down for it.
const SIT_TO_REST: f32 = 0.5;
const SIT_TO_LOOK: f32 = 0.25;

/// One to four minutes of sitting somewhere on the edge, lying there or leaning
/// against a window.
fn sit(rng: &mut XorShift) -> IdleAction {
    let share = rng.next_f32();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let seconds = (60.0 + 180.0 * rng.next_f32()) as u16;
    match rng.next_f32() {
        roll if roll < 0.4 => IdleAction::Sit { share, seconds },
        roll => IdleAction::Lounge {
            how: match roll {
                ..0.58 => Lounge::Belly,
                ..0.74 => Lounge::Floor,
                ..0.84 => Lounge::Beside,
                ..0.86 => Lounge::Flat,
                ..0.88 => Lounge::Front,
                ..0.91 => Lounge::Side,
                ..0.92 => Lounge::SideAway,
                ..0.96 => Lounge::Meditation,
                _ => Lounge::Yoga,
            },
            seconds,
        },
    }
}

/// How a snack goes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

/// Something to eat or drink from the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snack {
    /// What it was.
    pub food: Food,
    /// When it was finished.
    pub at_ms: i64,
    /// On which day.
    pub day: Date,
    /// How it was.
    pub taste: Taste,
}

/// What the user gave it today, for the language model.
pub(super) fn snacks_note(snacks: &[Snack], now: Now, language: PromptLanguage) -> Option<String> {
    let german = language == PromptLanguage::De;
    let told: Vec<String> = (snacks.iter().filter(|snack| snack.day == now.day))
        .map(|snack| {
            let minutes = (now.ms - snack.at_ms).max(0) / 60_000;
            let ago = match (minutes, german) {
                (0, true) => "gerade eben".to_owned(),
                (0, false) => "just now".to_owned(),
                (1, true) => "vor 1 Minute".to_owned(),
                (1, false) => "1 minute ago".to_owned(),
                (2..=99, true) => format!("vor {minutes} Minuten"),
                (2..=99, false) => format!("{minutes} minutes ago"),
                (_, true) => format!("vor {} Stunden", (minutes + 30) / 60),
                (_, false) => format!("{} hours ago", (minutes + 30) / 60),
            };
            let what = Wish::Snack(snack.food).name(language.shown());
            let taste = match snack.taste {
                Taste::Favorite => language.pick(" (liebst du)", " (you love it)"),
                Taste::Fine => "",
                Taste::Again => language.pick(" (schon wieder dasselbe)", " (the same yet again)"),
                Taste::Disliked => language.pick(" (magst du nicht)", " (you do not like it)"),
            };
            if german {
                format!("{ago} {what}{taste}")
            } else {
                format!("{what} {ago}{taste}")
            }
        })
        .collect();
    let label = language.pick(
        "Vom Nutzer hast du heute bekommen und schon aufgegessen oder ausgetrunken",
        "Today the user gave you this, and you have already finished it",
    );
    (!told.is_empty()).then(|| format!("{label}: {}.", told.join(", ")))
}

/// What follows from a [`Temperament`].
pub(super) trait Character {
    /// How `food` goes down after the `last` ones.
    fn taste(self, food: Food, last: &[Food]) -> Taste;
    /// Factor on the pauses between two things it does.
    fn pause(self) -> f32;
    /// Takes one poke more before it minds.
    fn minds_later(self) -> bool;
    /// Factors on how fast the needs grow.
    fn growth(self) -> Levels;
    /// What only the user can satisfy grows up to here and no further, so it
    /// does not drown out everything else after an hour of work. `strict`
    /// needs have no such mercy.
    fn most(self, strict: bool) -> Levels;
}

impl Character for Temperament {
    fn taste(self, food: Food, last: &[Food]) -> Taste {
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

    fn pause(self) -> f32 {
        match self {
            Self::Curious => 0.85,
            Self::Lazy => 1.4,
            Self::Playful => 0.75,
            Self::Cuddly => 1.0,
            Self::Shy => 1.1,
        }
    }

    fn minds_later(self) -> bool {
        matches!(self, Self::Lazy | Self::Shy)
    }

    fn growth(self) -> Levels {
        let mut f = Levels {
            rest: 1.0,
            curiosity: 1.0,
            closeness: 1.0,
            play: 1.0,
            food: 1.0,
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

    fn most(self, strict: bool) -> Levels {
        if strict {
            return Levels {
                rest: 1.0,
                curiosity: 1.0,
                closeness: 1.0,
                play: 1.0,
                food: 1.0,
            };
        }
        Levels {
            food: 0.6,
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
    /// Hunger.
    #[serde(default = "a_little")]
    pub food: f32,
}

const fn a_little() -> f32 {
    0.2
}

/// One of the needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Sleep.
    Rest,
    /// Something new.
    Curiosity,
    /// Attention.
    Closeness,
    /// Games.
    Play,
    /// Food.
    Food,
}

impl Need {
    const ALL: [Self; 5] = [
        Self::Rest,
        Self::Curiosity,
        Self::Closeness,
        Self::Play,
        Self::Food,
    ];

    /// How it says that it misses this, and what the user can do about it.
    #[must_use]
    pub const fn topic(self) -> Topic {
        match self {
            Self::Rest => Topic::NeedRest,
            Self::Curiosity => Topic::NeedCuriosity,
            Self::Closeness => Topic::NeedCloseness,
            Self::Play => Topic::NeedPlay,
            Self::Food => Topic::NeedFood,
        }
    }
}

impl Levels {
    pub(super) const fn get(&self, need: Need) -> f32 {
        match need {
            Need::Rest => self.rest,
            Need::Curiosity => self.curiosity,
            Need::Closeness => self.closeness,
            Need::Play => self.play,
            Need::Food => self.food,
        }
    }

    const fn get_mut(&mut self, need: Need) -> &mut f32 {
        match need {
            Need::Rest => &mut self.rest,
            Need::Curiosity => &mut self.curiosity,
            Need::Closeness => &mut self.closeness,
            Need::Play => &mut self.play,
            Need::Food => &mut self.food,
        }
    }
}

/// Growth per hour while awake.
const GROWTH: Levels = Levels {
    rest: 1.5,
    curiosity: 3.0,
    closeness: 0.5,
    play: 0.9,
    food: 0.25,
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
    /// Got to see something new: other clothes, another place.
    Surprised,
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
    /// Vanishes and looks in from a corner of the screen with a very large head.
    PeekFromCorner,
    /// Plays a prank.
    Prank(super::play::Prank),
    /// Sits down on a window for a while.
    Sit {
        /// Where on the edge (0 left .. 1 right).
        share: f32,
        /// How long, in seconds.
        seconds: u16,
    },
    /// Makes itself comfortable at a window for a while.
    Lounge {
        /// How.
        how: Lounge,
        /// How long, in seconds.
        seconds: u16,
    },
    /// Does this for some minutes.
    Pastime {
        /// What.
        activity: Activity,
        /// How long, in seconds.
        seconds: u16,
    },
}

/// How it makes itself comfortable at a window or on the floor, other than
/// sitting on an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lounge {
    /// On its belly on the title bar, the chin in its hands.
    Belly,
    /// Standing, a shoulder against the side.
    Beside,
    /// On the floor with its back against the side.
    Floor,
    /// On its belly on the floor, which needs no window.
    Ground,
    /// Flat on its back there.
    Flat,
    /// Flat on its belly there, the cheek on its hands.
    Front,
    /// On its side there, facing the user.
    Side,
    /// The same with its back to the user.
    SideAway,
    /// Cross-legged there, its eyes closed.
    Meditation,
    /// On a mat there, from one pose to the next.
    Yoga,
}

/// Something it wants to do, and why.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Idea {
    /// What.
    pub action: IdleAction,
    /// The need behind it. It is only eased once it is done, see
    /// [`Companion::did`](super::Companion::did).
    pub need: Need,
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
    pub day: Option<jiff::civil::Date>,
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
                food: a_little(),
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
    /// Time passed. `asleep`: it sleeps on the screen.
    pub(super) fn drift(&mut self, now: Now, temperament: Temperament, strict: bool, asleep: bool) {
        let gone = now.ms - self.at_ms;
        let begun = self.at_ms != 0 && gone > 0;
        self.at_ms = now.ms;
        if !begun {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let hours = gone as f32 / HOUR_MS;
        let factor = temperament.growth();
        let most = temperament.most(strict);
        let apart = gone > APART_AFTER_MS;
        let (pace, recovery) = if apart {
            (APART_GROWTH, RECOVERY)
        } else if asleep {
            (SLEEPING_GROWTH, SLEEPING_RECOVERY)
        } else {
            (1.0, 0.0)
        };
        for need in Need::ALL {
            let level = self.levels.get_mut(need);
            if need == Need::Rest && recovery > 0.0 {
                ease(level, recovery * hours);
                continue;
            }
            let ceiling = most.get(need);
            let ceiling = if apart {
                APART_MOST.min(ceiling.max(LEADS))
            } else {
                ceiling
            };
            grow(
                level,
                GROWTH.get(need) * factor.get(need) * hours * pace,
                ceiling,
            );
        }
    }

    /// Strict needs end: nothing stays higher than it could get without them.
    pub(super) fn relax(&mut self, temperament: Temperament) {
        let most = temperament.most(false);
        for need in Need::ALL {
            let level = self.levels.get_mut(need);
            *level = level.min(most.get(need));
        }
    }

    /// The need that is felt most, if one is.
    pub(super) fn felt(&self, temperament: Temperament, strict: bool) -> Option<Need> {
        let most = temperament.most(strict);
        Need::ALL
            .into_iter()
            .map(|need| (need, self.levels.get(need) / most.get(need)))
            .filter(|(_, share)| *share >= FELT)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(need, _)| need)
    }

    /// For the menu.
    pub(super) fn bars(&self) -> NeedBars {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let met = |level: f32| ((1.0 - level.clamp(0.0, 1.0)) * 100.0).round() as u8;
        let l = self.levels;
        NeedBars {
            rest: met(l.rest),
            food: met(l.food),
            closeness: met(l.closeness),
            play: met(l.play),
            curiosity: met(l.curiosity),
        }
    }

    /// It did something for a need.
    pub(super) fn eased(&mut self, need: Need, by: f32) {
        ease(self.levels.get_mut(need), by);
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
            Happening::Talked => {
                ease(&mut l.closeness, 0.2);
                ease(&mut l.curiosity, 0.15);
            }
            Happening::Played => {
                ease(&mut l.play, 0.5);
                ease(&mut l.closeness, 0.15);
                ease(&mut l.curiosity, 0.2);
                ease(&mut l.rest, -0.08);
            }
            Happening::Fed => {
                ease(&mut l.food, 0.6);
                ease(&mut l.closeness, 0.2);
                ease(&mut l.rest, 0.1);
            }
            Happening::Surprised => ease(&mut l.curiosity, 0.4),
            Happening::Dropped => {
                ease(&mut l.curiosity, 0.2);
                self.dropped = self.dropped.saturating_add(1);
            }
        }
    }

    /// Picks what to do now, mostly out of its strongest need.
    pub(super) fn choose(
        &self,
        favorite_spot: Option<f32>,
        bond_level: usize,
        likes: (Temperament, [f32; PASTIMES.len()]),
        rng: &mut XorShift,
    ) -> Idea {
        // Only the user can do something about hunger.
        const OWN: [Need; 4] = [Need::Rest, Need::Curiosity, Need::Closeness, Need::Play];
        let l = self.levels;
        // A leading need counts three times as much.
        let weight =
            |level: f32| (0.3 + 2.1 * level * level) * if level >= LEADS { 3.0 } else { 1.0 };
        let weights = OWN.map(|need| weight(l.get(need)));
        let mut roll = rng.next_f32() * weights.iter().sum::<f32>();
        let need = OWN
            .into_iter()
            .zip(weights)
            .find(|(_, w)| {
                roll -= w;
                roll < 0.0
            })
            .map_or(Need::Rest, |(need, _)| need);
        let action = Self::pastime(need, l, likes, rng)
            .unwrap_or_else(|| Self::small_thing(need, favorite_spot, bond_level, rng));
        Idea { action, need }
    }

    fn pastime(
        need: Need,
        levels: Levels,
        (temperament, likings): (Temperament, [f32; PASTIMES.len()]),
        rng: &mut XorShift,
    ) -> Option<IdleAction> {
        let share = |p: &Pastime| {
            PASTIME_SHARE * p.liked_by(temperament) * (1.0 + likings[p.activity as usize])
        };
        PASTIMES
            .iter()
            .filter(|p| p.need == need)
            // It does not sleep unless it is tired.
            .filter(|p| p.activity != Activity::Sleep || levels.rest >= LEADS)
            .find(|p| rng.next_f32() < share(p))
            .map(|p| IdleAction::Pastime {
                activity: p.activity,
                seconds: p.duration(rng),
            })
    }

    fn small_thing(
        need: Need,
        favorite_spot: Option<f32>,
        bond_level: usize,
        rng: &mut XorShift,
    ) -> IdleAction {
        let sits = match need {
            Need::Rest => SIT_TO_REST,
            Need::Curiosity => SIT_TO_LOOK,
            _ => 0.0,
        };
        if rng.next_f32() < sits {
            return sit(rng);
        }
        match need {
            Need::Rest => IdleAction::Gesture(one_of(
                rng,
                &[Gesture::Yawn, Gesture::Stretch, Gesture::RubEyes],
            )),
            Need::Curiosity => {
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
            Need::Closeness | Need::Food => {
                if rng.next_f32() < 0.4 {
                    return IdleAction::ComeCloser;
                }
                IdleAction::Gesture(if bond_level >= 3 {
                    one_of(rng, &[Gesture::Wave, Gesture::Heart, Gesture::Sigh])
                } else {
                    one_of(rng, &[Gesture::Wave, Gesture::Sigh])
                })
            }
            Need::Play => {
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

    /// It did what it wanted: the need behind it is a little smaller.
    pub(super) fn did(&mut self, idea: Idea) {
        let by = match (idea.action, idea.need) {
            // Counts when it is over.
            (IdleAction::Pastime { .. }, _) => return,
            (IdleAction::Sit { .. } | IdleAction::Lounge { .. }, _) => 0.4,
            (_, Need::Rest | Need::Curiosity) => 0.3,
            (_, Need::Closeness) => 0.1,
            (_, Need::Play) => 0.25,
            (_, Need::Food) => 0.0,
        };
        self.eased(idea.need, by);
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
    pub(super) fn prompt_note(&self, now: Now, language: PromptLanguage) -> Option<String> {
        let german = language == PromptLanguage::De;
        let l = self.levels;
        let (level, felt) = [
            (l.rest, ("müde", "tired")),
            (
                l.curiosity,
                ("neugierig und etwas unruhig", "curious and a bit restless"),
            ),
            (l.closeness, ("anhänglich", "clingy")),
            (l.play, ("in Spiellaune", "in the mood for a game")),
            (l.food, ("hungrig", "hungry")),
        ]
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
        let bars = self.bars();
        let mut parts = vec![if german {
            format!(
                "Deine Bedürfnisse in Prozent (100 = gestillt): Energie {}, Hunger {} (100 = satt), \
                 Nähe {}, Spaß {}, Neues {}.",
                bars.rest, bars.food, bars.closeness, bars.play, bars.curiosity
            )
        } else {
            format!(
                "Your needs in percent (100 = met): energy {}, hunger {} (100 = full), closeness {}, \
                 fun {}, novelty {}.",
                bars.rest, bars.food, bars.closeness, bars.play, bars.curiosity
            )
        }];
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
        Some(parts.join(" "))
    }
}

/// What its needs are and what helps, for the language model. It never changes.
/// What is named here must ease the need, see [`Needs::happened`] and [`PASTIMES`].
#[must_use]
pub const fn guide(language: PromptLanguage) -> &'static str {
    language.pick(
        "\n\nDu hast fünf Bedürfnisse, wie es darum steht, sagt der Kontext. Energie: Schlaf, eine \
         Tasse Tee oder Fernsehen auf dem Sofa. Hunger: Der Nutzer gibt dir über das Menü einen \
         Apfel, Kuchen, ein Onigiri oder Tee; bist du satt, lehnst du Essen auch mal ab. Nähe: \
         streicheln, mit dir reden. Spaß: zusammen spielen, etwa Schere, Stein, Papier, Verstecken, \
         Ball oder Karten. Neues (im Menü „Neues“): Abwechslung, also etwas anderes anziehen, \
         zusammen einen Film sehen, dich an einen anderen Platz tragen, spielen, dir etwas erzählen \
         oder dich lesen lassen. Ist ein Wert niedrig und passt es gerade, sag es als Gefühl und nenne \
         ein oder zwei Dinge, die helfen. Zahlen nennst du nur, wenn der Nutzer danach fragt, und du \
         bettelst nicht in jeder Antwort.",
        "\n\nYou have five needs, the context says how they are. Energy: sleep, a cup of tea or \
         television on the sofa. Hunger: the user gives you an apple, cake, a rice ball or tea from \
         the menu; when you are full you may turn food down. Closeness: being petted, talking with \
         you. Fun: playing together, such as rock paper scissors, hide and seek, ball or cards. \
         Novelty (called that in the menu): variety, so wearing something else, watching a film \
         together, being carried to another place, playing, being told something or being left to \
         read. If a value is low and it fits, say it as a feeling and name one or two things that \
         help. Only give numbers if the user asks for them, and do not beg in every answer.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: i64) -> Now {
        Now {
            ms,
            day: crate::dates::date(2026, 3, 2).expect("date"),
            minute: 600,
        }
    }

    fn work(needs: &mut Needs, temperament: Temperament, minutes: i64) {
        let start = needs.at_ms.max(1);
        for m in 0..=minutes {
            needs.drift(at(start + m * 60_000), temperament, false, false);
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
        needs.drift(
            at(needs.at_ms + 9 * 3_600_000),
            Temperament::Lazy,
            false,
            false,
        );
        assert!(tired > 0.9 && needs.levels.rest < 0.01);
        assert!(needs.levels.closeness <= APART_MOST);
    }

    #[test]
    fn a_clock_set_back_changes_nothing() {
        let mut needs = Needs::default();
        work(&mut needs, Temperament::Shy, 10);
        let before = needs.levels;
        needs.drift(at(5), Temperament::Shy, false, false);
        assert_eq!(needs.levels, before);
    }

    #[test]
    fn the_strongest_need_decides_mostly() {
        let mut rng = XorShift::new(5);
        let (mut strolls, mut watched, mut busy) = (0, 0, 0);
        for _ in 0..200 {
            let mut needs = Needs::default();
            needs.levels.curiosity = 1.0;
            let before = needs.levels;
            let idea = needs.choose(
                Some(0.25),
                0,
                (Temperament::Curious, [0.0; PASTIMES.len()]),
                &mut rng,
            );
            assert_eq!(needs.levels, before, "nothing is done yet");
            match idea.action {
                IdleAction::Stroll { share } => {
                    assert!((0.0..=1.0).contains(&share));
                    strolls += 1;
                }
                IdleAction::Watch => watched += 1,
                IdleAction::ComeCloser | IdleAction::Icon => {}
                IdleAction::PeekFromCorner | IdleAction::Prank(_) => {
                    panic!("no need asks for that")
                }
                IdleAction::Pastime { activity, seconds } => {
                    assert_ne!(activity, Activity::Sleep, "it is not tired");
                    assert!((60..=300).contains(&seconds));
                    busy += 1;
                }
                IdleAction::Gesture(g) => assert_ne!(g, Gesture::Heart, "needs a closer bond"),
                IdleAction::Lounge { seconds, .. } => assert!((60..=240).contains(&seconds)),
                IdleAction::Sit { share, seconds } => {
                    assert!((0.0..=1.0).contains(&share) && (60..=240).contains(&seconds));
                }
            }
        }
        assert!(strolls > 45, "{strolls}");
        assert!(watched > 5, "{watched}");
        assert!((15..80).contains(&busy), "{busy}");
    }

    #[test]
    fn a_need_is_eased_by_doing_something() {
        let mut needs = Needs::default();
        needs.levels.play = 0.6;
        let idea = Idea {
            action: IdleAction::Icon,
            need: Need::Play,
        };
        needs.did(idea);
        assert!((needs.levels.play - 0.35).abs() < 0.001);
    }

    #[test]
    fn only_strict_needs_let_it_starve() {
        let hours = |strict: bool| {
            let mut needs = Needs::default();
            for m in 0..=600 {
                needs.drift(at(1 + m * 60_000), Temperament::Curious, strict, false);
            }
            needs
        };
        assert!((hours(false).levels.food - 0.6).abs() < 0.01);
        let mut starving = hours(true);
        assert!(starving.levels.food > 0.99);
        assert_eq!(starving.bars().food, 0);
        starving.relax(Temperament::Curious);
        assert!(starving.levels.food < 0.61);
    }

    #[test]
    fn sleeping_rests_it() {
        let mut needs = Needs::default();
        needs.levels.rest = 1.0;
        needs.drift(at(1), Temperament::Curious, false, true);
        for m in 1..=20 {
            needs.drift(at(1 + m * 60_000), Temperament::Curious, false, true);
        }
        assert!(needs.levels.rest < 0.05, "{:?}", needs.levels);
    }
}
