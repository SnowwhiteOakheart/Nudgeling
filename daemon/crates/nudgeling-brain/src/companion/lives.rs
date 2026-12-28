//! Every figure lives its own life with the user: how close they are, what it
//! needs, how it feels. What the user owns or taught (alarms, tasks, open
//! topics, diary, skills, catches) stays when another figure moves in, and so do the things
//! their friendship brought.

use std::collections::BTreeMap;

use jiff::ToSpan as _;
use nudgeling_protocol::Food;
use serde::{Deserialize, Serialize};

use super::bond::Bond;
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
    bond: Bond,
    needs: Needs,
    meals: Vec<Food>,
    snacks: Vec<Snack>,
    wishes: Wishes,
    starving_ms: i64,
    rivalry: Rivalry,
    mood: Option<MoodVector>,
}

/// Those lives by figure. The one that is here lives in the fields of
/// [`CompanionState`](super::CompanionState) itself.
pub type Lives = BTreeMap<String, Life>;

/// Why it feels as it does. Over soon, so it is not stored.
#[derive(Debug, Clone, Default)]
pub(super) struct Reasons {
    pleased: Option<(Pleasure, i64)>,
    offended_ms: Option<i64>,
    grudge: Option<Grudge>,
}

impl Companion {
    /// The figure in this file moves in; the one before takes its life and its
    /// `mood` along. Returns the mood of the new one, `resting` if they never
    /// met, or `None` if it was here already.
    pub fn moves_in(
        &mut self,
        file: &str,
        now: Now,
        mood: MoodVector,
        resting: MoodVector,
    ) -> Option<MoodVector> {
        let before = self.state.characters.now().to_owned();
        self.is_figure(file);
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
        assert_eq!(c.moves_in("nia.vrm", at(0), MOOD, RESTING), None);
        c.user_active(at(0));
        assert_eq!(c.state().bond.days, 10, "what was stored is hers");
        let (bond, gifts) = (c.state().bond.clone(), c.state().bond.gifts());
        c.grudge = Some(Grudge::for_test(at(0).ms + 60_000));

        let mood = c.moves_in("C:/figures/Leo.vrm", at(0), MOOD, RESTING);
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
            later.moves_in("nia.vrm", at(7), RESTING, RESTING),
            Some(MOOD)
        );
        later.user_active(at(7));
        assert_eq!(later.state().bond.days, 11);
        assert!(later.state().bond.points >= bond.points, "no fading");
        assert!(later.state().needs.levels.food >= 0.85);

        assert_eq!(c.moves_in("nia.vrm", at(0), RESTING, RESTING), Some(MOOD));
        assert!(c.is_sulking(at(0)), "she has not forgotten");
        assert_eq!(c.state().bond, bond);
        assert_eq!(c.moves_in("nia.vrm", at(0), RESTING, RESTING), None);
    }

    #[test]
    fn the_longest_unseen_is_forgotten() {
        let mut c = older();
        for i in 0..MOST_LIVES + 5 {
            c.moves_in(&format!("{i}.vrm"), at(0), MOOD, RESTING);
        }
        assert_eq!(c.state().lives.len(), MOST_LIVES);
    }
}
