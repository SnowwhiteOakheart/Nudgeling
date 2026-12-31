//! Who a figure is: traits it starts with and that shift slowly with how the
//! user treats it, and what it learns to like. Every figure has its own, by its
//! file, and keeps it whether it lives here or visits.
//!
//! Who does not like them sets them, or writes who the figure is; from there on
//! it goes on growing. Edges are wanted: it may be snippy, cocky or proud.

pub mod words;

use std::collections::BTreeMap;

use jiff::civil::Date;
use nudgeling_protocol::{Activity, Food, PromptLanguage, TraitLevels, UiLanguage};
use serde::{Deserialize, Deserializer, Serialize};

use super::friends::Manner;
use super::needs::{Character as _, Taste, Temperament};
use super::pastimes::PASTIMES;
use super::threads::Goals;
use super::{Companion, Now};
use crate::mood::XorShift;
use words::{Chemistry, Moment, Words};

/// Kinds of [`Food`].
const FOODS: usize = 4;
/// Figures it keeps in mind.
const MOST_FIGURES: usize = 200;
/// A trait shifts by no more than this on one day, so that a character takes
/// weeks and not an afternoon.
const PER_DAY: f32 = 0.04;
/// Furthest from the origin: it stays recognisable.
const FURTHEST: f32 = 0.6;
/// A trait shows from here on, and is strong from there on.
const SHOWS: f32 = 0.35;
const STRONG: f32 = 0.65;
/// Shifted by this much it is no longer as it was.
const CHANGED: f32 = 0.08;
/// Longest text of the user about who it is, in letters.
const LONGEST_STORY: usize = 1500;
/// Liking of a food that makes a favourite, or takes a dislike away.
const LOVES: f32 = 1.0;
const PUTS_UP: f32 = 0.5;
const PER_MEAL: f32 = 0.1;
/// The same for what it does for minutes.
const PER_PASTIME: f32 = 0.05;
const MOST_LIKED: f32 = 1.0;

/// A side of its character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trait {
    /// Quick-witted, teases back.
    Cheeky,
    /// Overconfident and full of beans.
    Cocky,
    /// Thinks a lot of itself and does not like to be wrong.
    Proud,
    /// Snippy and stubborn, sulks.
    Moody,
    /// Clingy.
    Affectionate,
    /// Timid.
    Shy,
}

impl Trait {
    /// All of them.
    pub const ALL: [Self; 6] = [
        Self::Cheeky,
        Self::Cocky,
        Self::Proud,
        Self::Moody,
        Self::Affectionate,
        Self::Shy,
    ];

    /// How somebody is who has it.
    #[must_use]
    pub const fn name(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Cheeky => language.pick(
                "frech und schlagfertig",
                "cheeky and quick-witted",
                "调皮又伶牙俐齿",
            ),
            Self::Cocky => language.pick("übermütig", "cocky", "得意忘形"),
            Self::Proud => language.pick("stolz", "proud", "骄傲"),
            Self::Moody => language.pick(
                "launisch und dickköpfig",
                "moody and stubborn",
                "喜怒无常又固执",
            ),
            Self::Affectionate => language.pick("anhänglich", "affectionate", "黏人"),
            Self::Shy => language.pick("schüchtern", "shy", "害羞"),
        }
    }
}

/// How strong each trait is, 0..1, in the order of [`Trait::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Traits(pub(in crate::companion) [f32; 6]);

impl Traits {
    /// How strong it is, 0..1.
    #[must_use]
    pub const fn of(&self, what: Trait) -> f32 {
        self.0[what as usize]
    }

    /// For the menu.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn levels(&self) -> TraitLevels {
        self.0
            .map(|level| (level * 100.0).round().clamp(0.0, 100.0) as u8)
            .into()
    }

    /// The strongest first, only those that show.
    #[must_use]
    pub fn showing(&self) -> Vec<Trait> {
        let mut showing: Vec<Trait> = Trait::ALL
            .into_iter()
            .filter(|t| self.of(*t) >= SHOWS)
            .collect();
        showing.sort_by(|a, b| self.of(*b).total_cmp(&self.of(*a)));
        showing
    }
}

/// Something that leaves its mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lesson {
    /// Petted gently.
    Petted,
    /// Poked until it minded, or touched where it does not want to be.
    Teased,
    /// Dropped from high up or shaken off.
    Dropped,
    /// Praised.
    Praised,
    /// Told off.
    Scolded,
    /// Played with.
    Played,
    /// Talked with, or worked beside the user in peace.
    Company,
    /// It won against the user.
    Won,
    /// It lost.
    Lost,
    /// The user played along with a prank.
    PrankLiked,
    /// The user did not find a prank funny.
    PrankMinded,
    /// Nobody was there for days.
    LeftAlone,
}

impl Lesson {
    /// Cheeky, cocky, proud, moody, affectionate, shy.
    #[rustfmt::skip]
    const fn shifts(self) -> [f32; 6] {
        match self {
            Self::Petted =>      [ 0.0,    0.0,    0.0,   -0.003,  0.004, -0.001],
            Self::Teased =>      [ 0.008,  0.0,    0.0,    0.005, -0.002,  0.001],
            Self::Dropped =>     [ 0.007,  0.0,    0.002,  0.005, -0.003,  0.0  ],
            Self::Praised =>     [ 0.0,    0.004,  0.007,  0.0,    0.002, -0.004],
            Self::Scolded =>     [ 0.0,   -0.006, -0.004,  0.007, -0.002,  0.006],
            Self::Played =>      [ 0.003,  0.004,  0.0,   -0.002,  0.002, -0.004],
            Self::Company =>     [ 0.0,    0.0,    0.0,   -0.002,  0.003, -0.002],
            Self::Won =>         [ 0.002,  0.007,  0.005,  0.0,    0.0,   -0.002],
            Self::Lost =>        [ 0.0,   -0.004,  0.0,    0.003,  0.0,    0.0  ],
            Self::PrankLiked =>  [ 0.014,  0.006,  0.0,   -0.002,  0.002, -0.004],
            Self::PrankMinded => [-0.010, -0.005,  0.0,    0.004,  0.0,    0.005],
            Self::LeftAlone =>   [ 0.0,    0.0,    0.004,  0.012, -0.006,  0.004],
        }
    }
}

/// What a figure is like before anybody met it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Origin {
    traits: Traits,
    temperament: Temperament,
}

impl Origin {
    /// Of the figure in this file. The figures that come with the program have
    /// one made for them, all others one that is always the same for the file.
    fn of(file: &str) -> Self {
        let key = key(file);
        let stem = key.rsplit_once('.').map_or(key.as_str(), |(stem, _)| stem);
        // Cheeky, cocky, proud, moody, affectionate, shy.
        let (traits, temperament) = match stem {
            "snowwhite_oakheart" => ([0.15, 0.1, 0.4, 0.2, 0.6, 0.25], Temperament::Cuddly),
            "nia_quill" => ([0.65, 0.3, 0.2, 0.3, 0.25, 0.05], Temperament::Curious),
            "lyra_sternenhain" => ([0.1, 0.05, 0.4, 0.15, 0.3, 0.65], Temperament::Shy),
            "finn_flinkfuss" => ([0.45, 0.7, 0.3, 0.1, 0.2, 0.0], Temperament::Playful),
            "leo_winter" => ([0.3, 0.1, 0.5, 0.6, 0.2, 0.15], Temperament::Lazy),
            _ => return Self::by_chance(&key),
        };
        Self {
            traits: Traits(traits),
            temperament,
        }
    }

    /// One strong side, a second one that shows, and a little of the rest.
    fn by_chance(key: &str) -> Self {
        let mut rng = XorShift::new(checksum(key));
        let mut traits = [0.0; 6].map(|_: f32| 0.05 + 0.2 * rng.next_f32());
        let first = rng.next_index(6);
        let mut second = (first + 1 + rng.next_index(5)) % 6;
        let (cocky, shy) = (Trait::Cocky as usize, Trait::Shy as usize);
        if (first, second) == (cocky, shy) || (first, second) == (shy, cocky) {
            // Nobody is both.
            second = Trait::Proud as usize;
        }
        traits[first] = 0.55 + 0.1 * rng.next_f32();
        traits[second] = 0.38 + 0.1 * rng.next_f32();
        let temperament = Temperament::ALL[rng.next_index(Temperament::ALL.len())];
        Self {
            traits: Traits(traits),
            temperament,
        }
    }
}

/// FNV-1a: must stay the same, or strangers change overnight.
fn checksum(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A figure by its file, wherever that lies.
pub(super) fn key(file: &str) -> String {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    name.to_lowercase()
}

/// There may have been fewer pastimes when this was stored.
fn as_many_as_now<'de, D: Deserializer<'de>>(stored: D) -> Result<[f32; PASTIMES.len()], D::Error> {
    let stored = Vec::<f32>::deserialize(stored)?;
    let mut pastimes = [0.0; PASTIMES.len()];
    for (now, before) in pastimes.iter_mut().zip(stored) {
        *now = before;
    }
    Ok(pastimes)
}

/// What became of a figure so far.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Nature {
    /// How far each trait is from its origin.
    shift: [f32; 6],
    /// How far they went on this day.
    today: Option<(Date, [f32; 6])>,
    /// What the user chose for it when that could still be chosen.
    temperament: Option<Temperament>,
    /// How much it got to like each food, in the order of [`Food`], and
    /// the days it last did.
    foods: [f32; FOODS],
    fed_on: [Option<Date>; FOODS],
    /// The same for what it does for minutes, in the order of [`PASTIMES`].
    #[serde(deserialize_with = "as_many_as_now")]
    pastimes: [f32; PASTIMES.len()],
    /// What it wants to achieve.
    pub(super) goals: Goals,
    /// Traits that the user set, in place of those of its origin.
    #[serde(skip_serializing_if = "Option::is_none")]
    set: Option<[Option<f32>; 6]>,
    /// Who it is, in the user's words.
    #[serde(skip_serializing_if = "String::is_empty")]
    story: String,
}

impl Nature {
    fn traits(&self, origin: &Origin) -> Traits {
        let mut traits = origin.traits;
        for (now, set) in traits.0.iter_mut().zip(self.set.unwrap_or_default()) {
            *now = set.filter(|set| set.is_finite()).unwrap_or(*now);
        }
        for (now, shift) in traits.0.iter_mut().zip(self.shift) {
            // What is stored may be nonsense.
            let shift = if shift.is_finite() { shift } else { 0.0 };
            *now = (*now + shift).clamp(0.0, 1.0);
        }
        traits
    }

    fn learn(&mut self, lesson: Lesson, day: Date) {
        let (of, mut today) = self.today.unwrap_or((day, [0.0; 6]));
        if of != day {
            today = [0.0; 6];
        }
        for ((shift, today), by) in self.shift.iter_mut().zip(&mut today).zip(lesson.shifts()) {
            let after = (*today + by).clamp(-PER_DAY, PER_DAY);
            *shift = (*shift + after - *today).clamp(-FURTHEST, FURTHEST);
            *today = after;
        }
        self.today = Some((day, today));
    }

    fn has_changed(&self) -> bool {
        let far = |shift: &f32| shift.abs() >= CHANGED;
        self.set.is_some()
            || !self.story.is_empty()
            || self.shift.iter().any(far)
            || self.foods.iter().any(|liking| *liking >= PUTS_UP)
            || self.pastimes.iter().any(|liking| *liking >= PUTS_UP)
    }
}

/// The characters of all figures it knows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Characters {
    /// By file.
    known: BTreeMap<String, Nature>,
    /// File of the one that lives here; empty until the stage told.
    now: String,
}

impl Characters {
    /// File of the figure that lives here, empty if unknown.
    pub(super) fn now(&self) -> &str {
        &self.now
    }

    pub(super) fn nature(&self) -> Option<&Nature> {
        self.known.get(&self.now)
    }

    pub(super) fn nature_mut(&mut self) -> Option<&mut Nature> {
        if self.now.is_empty() {
            return None;
        }
        if !self.known.contains_key(&self.now) && self.known.len() >= MOST_FIGURES {
            return None;
        }
        Some(self.known.entry(self.now.clone()).or_default())
    }

    fn traits_of(&self, file: &str) -> Traits {
        let origin = Origin::of(file);
        self.known
            .get(&key(file))
            .map_or(origin.traits, |nature| nature.traits(&origin))
    }
}

/// For the menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Portrait {
    /// Sentences about it.
    pub lines: Vec<String>,
    /// It is no longer as it was at first.
    pub has_changed: bool,
    /// How strong its traits are.
    pub traits: TraitLevels,
    /// What the user wrote about it.
    pub story: String,
}

impl Companion {
    /// The figure in this file lives here from now on. Only its character, see
    /// [`Self::moves_in`].
    pub(super) fn is_figure(&mut self, file: &str) {
        let characters = &mut self.state.characters;
        let file = key(file);
        if characters.now == file {
            return;
        }
        let is_first = characters.known.is_empty();
        characters.now = file;
        let chosen =
            (is_first && self.temperament != Temperament::default()).then_some(self.temperament);
        if let Some(nature) = characters.nature_mut() {
            nature.temperament = nature.temperament.or(chosen);
        }
        self.dirty = true;
    }

    /// How strong its traits are now.
    #[must_use]
    pub fn traits(&self) -> Traits {
        if self.state.characters.now.is_empty() {
            return Traits::default();
        }
        self.state.characters.traits_of(&self.state.characters.now)
    }

    /// The pace of its life: that of its origin, unless a trait took over.
    #[must_use]
    pub fn temperament(&self) -> Temperament {
        let characters = &self.state.characters;
        if characters.now.is_empty() {
            return self.temperament;
        }
        let nature = characters.nature();
        let traits = self.traits();
        let origin = Origin::of(&characters.now);
        let shift = |what: Trait| traits.of(what) - origin.traits.of(what);
        let took_over = [
            (Trait::Affectionate, Temperament::Cuddly),
            (Trait::Shy, Temperament::Shy),
            (Trait::Cheeky, Temperament::Playful),
            (Trait::Cocky, Temperament::Playful),
        ]
        .into_iter()
        .filter(|(what, _)| traits.of(*what) >= STRONG && shift(*what) >= 2.0 * CHANGED)
        .max_by(|a, b| traits.of(a.0).total_cmp(&traits.of(b.0)));
        took_over.map_or_else(
            || {
                nature
                    .and_then(|nature| nature.temperament)
                    .unwrap_or(origin.temperament)
            },
            |(_, temperament)| temperament,
        )
    }

    /// Something left its mark on it.
    pub fn learns(&mut self, lesson: Lesson, now: Now) {
        if let Some(nature) = self.state.characters.nature_mut() {
            nature.learn(lesson, now.day);
            self.dirty = true;
        }
    }

    /// It won against the user: what it says instead of `line`, if anything.
    pub(super) fn has_won(&mut self, now: Now, line: String) -> String {
        self.learns(Lesson::Won, now);
        self.in_character(Moment::Won, line)
    }

    /// It lost against the user.
    pub(super) fn has_lost(&mut self, now: Now, line: String) -> String {
        self.learns(Lesson::Lost, now);
        self.in_character(Moment::Lost, line)
    }

    /// Puts up with more: affectionate, and not moody.
    pub(super) fn is_patient(&self) -> bool {
        self.temperament().minds_later() && self.traits().of(Trait::Moody) < STRONG
    }

    /// Factor on how often it refuses something.
    pub(super) fn stubbornness(&self) -> f32 {
        let traits = self.traits();
        1.0 + traits.of(Trait::Moody) + 0.5 * traits.of(Trait::Proud)
            - 0.5 * traits.of(Trait::Affectionate)
    }

    /// The user takes it back to how it was at first.
    pub fn forgets_character(&mut self) {
        let characters = &mut self.state.characters;
        characters.known.remove(&characters.now);
        self.offended_ms = None;
        self.dirty = true;
    }

    /// The user wants its traits like this. Those that are so already stay as
    /// they grew.
    pub fn sets_traits(&mut self, levels: TraitLevels) {
        let now = self.traits().levels().all();
        let Some(nature) = self.state.characters.nature_mut() else {
            return;
        };
        for (i, (level, now)) in levels.all().into_iter().zip(now).enumerate() {
            if level != now {
                nature.set.get_or_insert_default()[i] = Some(f32::from(level.min(100)) / 100.0);
                nature.shift[i] = 0.0;
            }
        }
        self.dirty = true;
    }

    /// The user wrote down who it is; empty: as it comes.
    pub fn is_told_who_it_is(&mut self, story: &str) {
        let story: String = (story.trim().chars())
            .filter(|c| *c == '\n' || !c.is_control())
            .take(LONGEST_STORY)
            .collect();
        if let Some(nature) = self.state.characters.nature_mut() {
            nature.story = story;
            self.dirty = true;
        }
    }

    /// What the user wrote about who it is.
    #[must_use]
    pub fn story(&self) -> &str {
        let nature = self.state.characters.nature();
        nature.map_or("", |nature| &nature.story)
    }

    /// The same for the beginning of the prompt: it stays the same from turn to
    /// turn. `None` if there is nothing.
    #[must_use]
    pub fn story_prompt(&self, language: PromptLanguage) -> Option<String> {
        let story = self.story();
        (!story.is_empty()).then(|| match language {
            PromptLanguage::De => format!(
                "\n\nDer Nutzer hat selbst aufgeschrieben, wer du bist und wie du redest:\n\
                 {story}\n\
                 Das geht deiner Beschreibung oben und deinem übrigen Charakter vor. Die Regeln, \
                 die jetzt folgen, gelten trotzdem."
            ),
            PromptLanguage::En => format!(
                "\n\nThe user wrote down who you are and how you talk:\n\
                 {story}\n\
                 That goes before your description above and the rest of your character. The \
                 rules that follow now still hold."
            ),
        })
    }

    /// What it thinks of a snack before it has it.
    pub(super) fn liking(&self, food: Food) -> Taste {
        let taste = self.temperament().taste(food, &self.state.meals);
        let nature = self.state.characters.nature();
        let grown = nature.map_or(0.0, |nature| nature.foods[food as usize]);
        match taste {
            Taste::Fine if grown >= LOVES => Taste::Favorite,
            Taste::Disliked if grown >= PUTS_UP => Taste::Fine,
            other => other,
        }
    }

    /// How a snack goes down, and what it makes of it for the next time.
    pub(super) fn tastes(&mut self, food: Food, now: Now) -> Taste {
        let taste = self.liking(food);
        let index = food as usize;
        if let Some(nature) = self.state.characters.nature_mut() {
            // Once a day, and not out of boredom.
            if taste != Taste::Again && nature.fed_on[index] != Some(now.day) {
                nature.fed_on[index] = Some(now.day);
                nature.foods[index] = (nature.foods[index] + PER_MEAL).min(MOST_LIKED);
                self.dirty = true;
            }
        }
        taste
    }

    /// How much more it likes each pastime than its temperament says.
    pub(super) fn likings(&self) -> [f32; PASTIMES.len()] {
        self.state
            .characters
            .nature()
            .map_or([0.0; PASTIMES.len()], |nature| nature.pastimes)
    }

    /// It did this for a while, and takes to it.
    pub(super) fn enjoyed(&mut self, activity: Activity, share: f32) {
        if let Some(nature) = self.state.characters.nature_mut() {
            for liking in &mut nature.pastimes {
                *liking *= 0.995;
            }
            let liking = &mut nature.pastimes[activity as usize];
            *liking = (*liking + PER_PASTIME * share).min(MOST_LIKED);
            self.dirty = true;
        }
    }

    /// Puts what somebody with its character says in the place of `line`, the
    /// stronger the trait the more often.
    pub(super) fn in_character(&mut self, moment: Moment, line: String) -> String {
        self.character_words(moment, 0.85).unwrap_or(line)
    }

    /// What somebody with its character says at such a moment; `None` if it has
    /// nothing special to say. `share`: how often it does with a trait at its
    /// strongest.
    pub fn character_words(&mut self, moment: Moment, share: f32) -> Option<String> {
        let words = Words::of(self.language)?;
        let traits = self.traits();
        let open: Vec<(Trait, f32)> = traits
            .showing()
            .into_iter()
            .filter(|what| !words.lines(moment, *what).is_empty())
            .map(|what| (what, traits.of(what)))
            .collect();
        let strongest = open.first()?.1;
        if self.rng.next_f32() >= share * strongest {
            return None;
        }
        // The strongest side speaks most, but not always.
        let sum: f32 = open.iter().map(|(_, level)| level * level).sum();
        let mut roll = self.rng.next_f32() * sum;
        let what = open
            .iter()
            .find(|(_, level)| {
                roll -= level * level;
                roll < 0.0
            })
            .unwrap_or(&open[0])
            .0;
        let line = self.speaker.choose(words.lines(moment, what));
        (!line.is_empty()).then_some(line)
    }

    /// How the figure in `file` behaves as a visitor: as it became, if it lived
    /// here, else as it always was.
    #[must_use]
    pub fn manner_of(&self, file: &str) -> Manner {
        let traits = self.state.characters.traits_of(file);
        let strongest = traits.showing().first().copied();
        match strongest {
            Some(Trait::Shy) => Manner::Shy,
            Some(Trait::Cocky | Trait::Proud) => Manner::Boastful,
            Some(Trait::Cheeky) => Manner::Joker,
            _ => Manner::of(file),
        }
    }

    /// What it is like when these two meet.
    #[must_use]
    pub fn chemistry_with(&self, file: &str) -> Option<Chemistry> {
        let (host, guest) = (self.traits(), self.state.characters.traits_of(file));
        let hot = |t: &Traits| t.of(Trait::Moody).max(t.of(Trait::Proud));
        let loud = |t: &Traits| t.of(Trait::Cocky).max(t.of(Trait::Cheeky));
        let pairs = [
            (Chemistry::Clash, hot(&host).min(loud(&guest))),
            (Chemistry::Clash, loud(&host).min(hot(&guest))),
            (Chemistry::Banter, loud(&host).min(loud(&guest))),
            (
                Chemistry::Timid,
                host.of(Trait::Shy).min(guest.of(Trait::Shy)),
            ),
            (
                Chemistry::Cozy,
                host.of(Trait::Affectionate)
                    .min(guest.of(Trait::Affectionate)),
            ),
        ];
        pairs
            .into_iter()
            .filter(|(_, level)| *level >= SHOWS)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(chemistry, _)| chemistry)
    }

    /// Something the visitor says and the answer, out of how the two get along.
    pub fn chemistry_words(&mut self, file: &str) -> Option<(String, String)> {
        let pairs = Words::of(self.language)?.pairs(self.chemistry_with(file)?);
        let says: Vec<String> = pairs.iter().map(|(says, _)| says.clone()).collect();
        let said = self.speaker.choose(&says);
        pairs.iter().find(|(says, _)| *says == said).cloned()
    }

    /// Its character in plain words.
    #[must_use]
    pub fn portrait(&self, language: UiLanguage) -> Portrait {
        let characters = &self.state.characters;
        if characters.now.is_empty() {
            return Portrait::default();
        }
        let traits = self.traits();
        let levels = traits.levels();
        let mut lines: Vec<String> = traits
            .showing()
            .into_iter()
            .map(|what| {
                let level = match traits.of(what) {
                    level if level >= 0.8 => {
                        language.pick("Durch und durch", "Through and through", "彻头彻尾")
                    }
                    level if level >= STRONG => language.pick("Sehr", "Very", "非常"),
                    level if level >= 0.5 => language.pick("Ziemlich", "Quite", "相当"),
                    _ => language.pick("Ein bisschen", "A little", "有点"),
                };
                format!("{level} {}", what.name(language))
            })
            .collect();
        if lines.is_empty() {
            lines.push(
                language
                    .pick("Ausgeglichen", "Even-tempered", "性情平和")
                    .to_owned(),
            );
        }
        let Some(nature) = characters.nature() else {
            return Portrait {
                lines,
                traits: levels,
                ..Portrait::default()
            };
        };
        let grown = |up: bool| {
            Trait::ALL
                .into_iter()
                .map(|what| (what, nature.shift[what as usize]))
                .filter(|(_, by)| if up { *by >= CHANGED } else { *by <= -CHANGED })
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .map(|(what, _)| what.name(language))
        };
        if let Some(more) = grown(true) {
            lines.push(match language {
                UiLanguage::De => format!("Durch dich stärker geworden: {more}"),
                UiLanguage::En => format!("Grew with you: {more}"),
                UiLanguage::Zh => format!("因为你变得更明显：{more}"),
            });
        }
        if let Some(less) = grown(false) {
            lines.push(match language {
                UiLanguage::De => format!("Durch dich schwächer geworden: {less}"),
                UiLanguage::En => format!("Faded with you: {less}"),
                UiLanguage::Zh => format!("因为你变得不那么明显：{less}"),
            });
        }
        Portrait {
            lines,
            has_changed: nature.has_changed(),
            traits: levels,
            story: nature.story.clone(),
        }
    }

    /// Its character for the language model.
    pub(super) fn character_note(&self, language: PromptLanguage) -> Option<String> {
        let traits = self.traits();
        let showing: Vec<String> = traits
            .showing()
            .into_iter()
            .take(3)
            .map(|what| {
                let much = if traits.of(what) >= STRONG {
                    language.pick("sehr ", "very ")
                } else {
                    ""
                };
                format!("{much}{}", what.name(language.shown()))
            })
            .collect();
        if showing.is_empty() {
            return None;
        }
        let list = showing.join(", ");
        Some(match language {
            PromptLanguage::De => format!(
                "Dein Charakter: {list}. Lass das hören, auch mit Ecken und Kanten; du musst \
                 nicht immer brav sein, aber bleib harmlos und hilf, wenn es darauf ankommt."
            ),
            PromptLanguage::En => format!(
                "Your character: {list}. Let it show, edges included; you need not always be \
                 good, but stay harmless and help when it matters."
            ),
        })
    }
}

#[cfg(test)]
mod tests;
