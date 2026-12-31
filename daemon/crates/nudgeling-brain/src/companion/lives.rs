//! Every figure lives its own life with the user: how close they are, what it
//! needs, how it feels. What the user owns or taught (alarms, tasks, open
//! topics, diary, skills, catches) stays when another figure moves in, and so do the things
//! their friendship brought.

use std::collections::BTreeMap;

use jiff::ToSpan as _;
use nudgeling_protocol::Food;
use serde::{Deserialize, Serialize};

use super::bond::Bond;
use super::character::key;
use super::feeling::Pleasure;
use super::grudge::Grudge;
use super::needs::{Needs, Snack};
use super::threads::Rivalry;
use super::wishes::Wishes;
use super::{Companion, Now};
use crate::mood::MoodVector;

/// More figures nobody has. Beyond that the longest unseen is forgotten.
const MOST_LIVES: usize = 200;

/// What a figure that is not here now had when it left.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Life {
    pub(super) bond: Bond,
    pub(super) needs: Needs,
    pub(super) meals: Vec<Food>,
    pub(super) snacks: Vec<Snack>,
    pub(super) wishes: Wishes,
    pub(super) starving_ms: i64,
    pub(super) rivalry: Rivalry,
    pub(super) mood: Option<MoodVector>,
}

/// Those lives by figure. The one that is here lives in the fields of
/// [`CompanionState`](super::CompanionState) itself.
pub type Lives = BTreeMap<String, Life>;

/// By file, see [`Person`].
pub type Persons = BTreeMap<String, Person>;

/// Who the figure in a file is. A newer version of a figure in another file is
/// still the same one and goes on with its life.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    /// What the file calls it.
    name: Option<String>,
    /// File under which its life is kept.
    lives_as: String,
}

/// Names that say nothing about who it is.
const NO_NAMES: [&str; 8] = [
    "avatar",
    "character",
    "figure",
    "model",
    "new",
    "untitled",
    "vrm",
    "vroid",
];

/// The name if it tells one figure from another.
fn telling(name: Option<&str>) -> Option<String> {
    let name = name?.trim().to_lowercase();
    let first = name.split(|c: char| !c.is_alphanumeric()).next()?;
    (!first.is_empty() && !NO_NAMES.contains(&first)).then_some(name)
}

/// `mia.vrm` for `mia_2.vrm`: that is what a file is called here if there was
/// one of its name already.
fn first_version(file: &str) -> Option<String> {
    let (stem, extension) = file.rsplit_once('.')?;
    let (stem, number) = stem.rsplit_once('_')?;
    let is_ours = !number.starts_with('0') && (2..100).contains(&number.parse::<u8>().ok()?);
    (is_ours && !stem.is_empty()).then(|| format!("{stem}.{extension}"))
}

/// Why it feels as it does. Over soon, so it is not stored.
#[derive(Debug, Clone, Default)]
pub(super) struct Reasons {
    pleased: Option<(Pleasure, i64)>,
    offended_ms: Option<i64>,
    grudge: Option<Grudge>,
}

impl Companion {
    /// Under which file the life of the figure in `file` is kept, whom that
    /// file calls `name`: of several versions the one it was closest as.
    fn lives_as(&mut self, file: &str, name: Option<&str>) -> String {
        let file = key(file);
        let name = telling(name);
        let state = &self.state;
        if let Some(person) = state.persons.get(&file)
            && person.name == name
        {
            return person.lives_as.clone();
        }
        let now = state.characters.now();
        let points = |file: &str| {
            if file == now {
                Some(state.bond.points)
            } else {
                state.lives.get(file).map(|life| life.bond.points)
            }
        };
        let named = (state.persons.values())
            .filter(|person| name.is_some() && person.name == name)
            .map(|person| person.lives_as.clone());
        let first = first_version(&file).and_then(|first| match state.persons.get(&first) {
            // Two that only happen to have the same file name.
            Some(other) if other.name != name => None,
            Some(same) => Some(same.lives_as.clone()),
            None => Some(first),
        });
        let mut best = (file.clone(), points(&file));
        for other in named.chain(first) {
            let points = points(&other);
            if points > best.1 {
                best = (other, points);
            }
        }
        let lives_as = best.0;
        let persons = &mut self.state.persons;
        if persons.len() < MOST_LIVES || persons.contains_key(&file) {
            let person = Person {
                name,
                lives_as: lives_as.clone(),
            };
            persons.insert(file, person);
            self.dirty = true;
        }
        lives_as
    }

    /// The file that the figure on screen had first, in small letters; another
    /// one than now if this is a newer version of it.
    #[must_use]
    pub fn first_file(&self) -> &str {
        self.state.characters.now()
    }

    /// The figure in this file, which calls it `name`, moves in; the one before
    /// takes its life and its `mood` along. Returns the mood of the new one, `resting` if they never
    /// met, or `None` if it was here already.
    pub fn moves_in(
        &mut self,
        file: &str,
        name: Option<&str>,
        now: Now,
        mood: MoodVector,
        resting: MoodVector,
    ) -> Option<MoodVector> {
        let before = self.state.characters.now().to_owned();
        let lives_as = self.lives_as(file, name);
        self.is_figure(&lives_as);
        let new = self.state.characters.now().to_owned();
        // What there is belongs to the first one that is known by name.
        if before == new || before.is_empty() {
            return None;
        }
        let mut life = self.state.lives.remove(&new).unwrap_or_default();
        // Nothing grew while it was away, and it does not feel left alone.
        life.needs.at_ms = 0;
        let yesterday = now.day - 1.days();
        life.bond.last_day = life.bond.last_day.map(|day| day.max(yesterday));
        life.bond.keeps_gifts_of(&self.state.bond);

        let state = &mut self.state;
        let left = Life {
            bond: std::mem::replace(&mut state.bond, life.bond),
            needs: std::mem::replace(&mut state.needs, life.needs),
            meals: std::mem::replace(&mut state.meals, life.meals),
            snacks: std::mem::replace(&mut state.snacks, life.snacks),
            wishes: std::mem::replace(&mut state.wishes, life.wishes),
            starving_ms: std::mem::replace(&mut state.starving_ms, life.starving_ms),
            rivalry: std::mem::replace(&mut state.rivalry, life.rivalry),
            mood: Some(mood),
        };
        if state.lives.len() >= MOST_LIVES {
            let unseen = state
                .lives
                .iter()
                .min_by_key(|(_, life)| life.bond.last_day);
            if let Some(file) = unseen.map(|(file, _)| file.clone()) {
                state.lives.remove(&file);
            }
        }
        state.lives.insert(before.clone(), left);

        let reasons = self.reasons.remove(&new).unwrap_or_default();
        let left = Reasons {
            pleased: std::mem::replace(&mut self.pleased, reasons.pleased),
            offended_ms: std::mem::replace(&mut self.offended_ms, reasons.offended_ms),
            grudge: std::mem::replace(&mut self.grudge, reasons.grudge),
        };
        self.reasons.insert(before, left);
        self.asked_posture = None;
        self.granted = false;
        self.level_up = None;

        // The user is here already, that is their day together.
        if self.user_present(now) {
            self.level_up = self.state.bond.visit(now.day).level_up;
        }
        self.dirty = true;
        Some(life.mood.unwrap_or(resting))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CompanionState, Temperament};
    use super::*;
    use crate::dates::moment;

    const MOOD: MoodVector = MoodVector {
        energy: 0.2,
        valence: -0.6,
        playfulness: 0.1,
    };
    const RESTING: MoodVector = MoodVector {
        energy: 0.5,
        valence: 0.3,
        playfulness: 0.5,
    };

    fn at(day: i64) -> Now {
        Now::at(&(moment(3, 1, 15, 0) + day.days()))
    }

    /// What an older version stored: one life for all.
    fn older() -> Companion {
        let mut state = CompanionState::default();
        state.bond.points = 200;
        state.bond.best = 200;
        state.bond.days = 9;
        state.bond.last_day = Some(at(-1).day);
        state.needs.levels.food = 0.9;
        Companion::new(state, Temperament::default(), 5, at(0))
    }

    #[test]
    fn every_figure_has_its_own_life() {
        let mut c = older();
        assert_eq!(c.moves_in("nia.vrm", None, at(0), MOOD, RESTING), None);
        c.user_active(at(0));
        assert_eq!(c.state().bond.days, 10, "what was stored is hers");
        let (bond, gifts) = (c.state().bond.clone(), c.state().bond.gifts());
        c.grudge = Some(Grudge::for_test(at(0).ms + 60_000));

        let mood = c.moves_in("C:/figures/Leo.vrm", None, at(0), MOOD, RESTING);
        assert_eq!(mood, Some(RESTING));
        assert_eq!(c.state().bond.days, 1);
        assert!(c.state().bond.points < 50);
        assert!(c.state().needs.levels.food < 0.9);
        assert!(!c.is_sulking(at(0)));
        assert_eq!(c.state().bond.gifts(), gifts, "nothing is taken away");

        // It stays so over a restart, and a week changes nothing for her.
        let json = serde_json::to_string(c.state()).expect("json");
        let state: CompanionState = serde_json::from_str(&json).expect("state");
        assert_eq!(&state, c.state());
        let mut later = Companion::new(state, Temperament::default(), 1, at(7));
        later.set_strict(true);
        assert_eq!(
            later.moves_in("nia.vrm", None, at(7), RESTING, RESTING),
            Some(MOOD)
        );
        later.user_active(at(7));
        assert_eq!(later.state().bond.days, 11);
        assert!(later.state().bond.points >= bond.points, "no fading");
        assert!(later.state().needs.levels.food >= 0.85);

        assert_eq!(
            c.moves_in("nia.vrm", None, at(0), RESTING, RESTING),
            Some(MOOD)
        );
        assert!(c.is_sulking(at(0)), "she has not forgotten");
        assert_eq!(c.state().bond, bond);
        assert_eq!(c.moves_in("nia.vrm", None, at(0), RESTING, RESTING), None);
    }

    #[test]
    fn a_newer_version_of_a_figure_goes_on_with_its_life() {
        const SNOW: Option<&str> = Some("Snow White");
        let mut c = older();
        assert_eq!(c.moves_in("snow.vrm", None, at(0), MOOD, RESTING), None);
        c.user_active(at(0));
        // As older versions stored it: the new file began a life of its own.
        c.state.persons.clear();
        c.is_figure("snow_2.vrm");
        let old = std::mem::take(&mut c.state.bond);
        c.state.lives.insert(
            "snow.vrm".into(),
            Life {
                bond: old.clone(),
                ..Life::default()
            },
        );
        c.state.bond.points = 70;
        let back = c.moves_in("Snow_2.vrm", SNOW, at(0), MOOD, RESTING);
        assert!(back.is_some());
        assert_eq!((c.state().bond.days, c.first_file()), (10, "snow.vrm"));
        // Its name tells as well, and so it stays.
        let mut goes = |file, name| {
            c.moves_in(file, name, at(0), MOOD, RESTING);
            c.state().bond.days
        };
        assert_eq!(goes("snow-in-summer.vrm", SNOW), 10);
        assert_eq!(goes("leo.vrm", Some("Leo")), 1);
        assert_eq!(goes("snow.vrm", SNOW), 10);
        assert_eq!(goes("snow_3.vrm", Some("Somebody else")), 1);
        assert_eq!(goes("snow_2.vrm", SNOW), 10);
        // A name that everybody has says nothing.
        assert_eq!(goes("a.vrm", Some("Avatar")), 1);
        assert_eq!(goes("b.vrm", Some("Avatar")), 1);
        assert_eq!(c.first_file(), "b.vrm");
    }

    #[test]
    fn the_longest_unseen_is_forgotten() {
        let mut c = older();
        for i in 0..MOST_LIVES + 5 {
            c.moves_in(&format!("{i}.vrm"), None, at(0), MOOD, RESTING);
        }
        assert_eq!(c.state().lives.len(), MOST_LIVES);
    }
}
