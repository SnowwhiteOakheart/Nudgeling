//! The figure goes to another device of the user and comes back. It takes along
//! what makes it that figure: bond, needs, character, skills. What belongs to
//! the user's days (alarms, tasks, appointments, diary) stays on the computer.

use nudgeling_protocol::UiLanguage;
use serde::{Deserialize, Serialize};

use super::bond::Bond;
use super::character::Nature;
use super::lives::Life;
use super::profile::Profile;
use super::progress::Skills;
use super::{Companion, Now};
use crate::mood::MoodVector;

/// Of a figure of which nothing is known.
const NEUTRAL: MoodVector = MoodVector {
    energy: 0.5,
    valence: 0.2,
    playfulness: 0.5,
};

/// What a figure takes along.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Traveller {
    /// File under which its life is kept, see [`Companion::first_file`].
    pub file: String,
    pub(super) life: Life,
    pub(super) nature: Nature,
    skills: Skills,
    seen_ms: i64,
    said: Vec<u32>,
    /// The device only reads that.
    profile: Profile,
}

impl Traveller {
    /// Points of the bond.
    #[must_use]
    pub const fn points(&self) -> u32 {
        self.life.bond.points
    }

    /// Name of the bond's level.
    #[must_use]
    pub fn title(&self, language: UiLanguage) -> &'static str {
        self.life.bond.title(language)
    }
}

/// How what a device tells is put together with what is known here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Merge {
    /// Points of the bond that both had when they were last the same. What came
    /// since then on both sides counts.
    pub base: u32,
    /// The figure is or was there last, so its needs and moods are the ones from
    /// there.
    pub leads: bool,
}

impl Bond {
    fn merge(&mut self, other: &Self, base: u32) {
        let new = other.points.saturating_sub(base);
        self.points = self.points.saturating_add(new);
        self.best = self.best.max(other.best).max(self.points);
        self.days = self.days.max(other.days);
        self.last_day = self.last_day.max(other.last_day);
        if other.care_day > self.care_day {
            (self.care_day, self.care_points) = (other.care_day, other.care_points);
        } else if other.care_day == self.care_day {
            self.care_points = self.care_points.max(other.care_points);
        }
        self.told_of_blossom |= other.told_of_blossom;
        self.told_of_colors |= other.told_of_colors;
    }
}

impl Life {
    fn merge(&mut self, other: Self, how: Merge) {
        let mut bond = self.bond.clone();
        bond.merge(&other.bond, how.base);
        if how.leads {
            // Games against the user are only played here.
            let rivalry = std::mem::take(&mut self.rivalry);
            *self = Self { rivalry, ..other };
        }
        self.bond = bond;
    }
}

impl Companion {
    /// What it takes along, feeling like `mood`.
    #[must_use]
    pub fn travels(&self, mood: MoodVector) -> Traveller {
        let state = &self.state;
        Traveller {
            file: self.first_file().to_owned(),
            life: self.life_here(Some(mood)),
            nature: state.characters.nature().cloned().unwrap_or_default(),
            skills: state.skills.clone(),
            seen_ms: state.seen_ms,
            said: self.speaker.said(),
            profile: state.profile.clone(),
        }
    }

    /// On a device: from now on it is exactly `traveller`. Returns its mood.
    pub fn becomes(&mut self, traveller: Traveller, now: Now) -> Option<MoodVector> {
        let mood = traveller.life.mood;
        if self.first_file() != traveller.file {
            let any = mood.unwrap_or(NEUTRAL);
            self.moves_in(&traveller.file, None, now, any, any);
        }
        self.live_like(traveller.life);
        if let Some(nature) = self.state.characters.nature_mut() {
            *nature = traveller.nature;
        }
        let state = &mut self.state;
        state.skills = traveller.skills;
        state.seen_ms = state.seen_ms.max(traveller.seen_ms);
        state.profile = traveller.profile;
        self.speaker = super::Speaker::new(now.ms.unsigned_abs(), &traveller.said);
        self.granted = false;
        self.level_up = None;
        self.dirty = true;
        mood
    }

    /// On the computer: a device tells how `traveller` is. Returns its mood if
    /// that figure is the one here and `how` says that the device leads.
    pub fn hears_from(&mut self, traveller: Traveller, how: Merge) -> Option<MoodVector> {
        let mood = traveller.life.mood;
        let is_here = traveller.file == self.first_file() || self.first_file().is_empty();
        self.dirty = true;
        self.state.skills.merge(&traveller.skills);
        if !is_here {
            let life = self.state.lives.entry(traveller.file).or_default();
            life.merge(traveller.life, how);
            return None;
        }
        let mut life = self.life_here(None);
        life.merge(traveller.life, how);
        self.live_like(life);
        if !how.leads {
            return None;
        }
        if let Some(nature) = self.state.characters.nature_mut() {
            *nature = traveller.nature;
        }
        self.state.seen_ms = self.state.seen_ms.max(traveller.seen_ms);
        mood
    }

    fn life_here(&self, mood: Option<MoodVector>) -> Life {
        let state = &self.state;
        Life {
            bond: state.bond.clone(),
            needs: state.needs.clone(),
            meals: state.meals.clone(),
            snacks: state.snacks.clone(),
            wishes: state.wishes.clone(),
            starving_ms: state.starving_ms,
            rivalry: state.rivalry,
            mood,
        }
    }

    fn live_like(&mut self, life: Life) {
        let state = &mut self.state;
        state.bond = life.bond;
        state.needs = life.needs;
        state.meals = life.meals;
        state.snacks = life.snacks;
        state.wishes = life.wishes;
        state.starving_ms = life.starving_ms;
        state.rivalry = life.rivalry;
    }
}

#[cfg(test)]
mod tests {
    use nudgeling_protocol::Food;

    use super::super::{CompanionState, Temperament};
    use super::*;
    use crate::dates::moment;

    const MOOD: MoodVector = MoodVector {
        energy: 0.2,
        valence: -0.6,
        playfulness: 0.1,
    };

    fn at(hour: u32) -> Now {
        Now::at(&moment(3, 2, hour, 0))
    }

    fn who(file: &str, points: u32) -> Companion {
        let mut state = CompanionState::default();
        state.bond.points = points;
        state.bond.best = points;
        let mut c = Companion::new(state, Temperament::default(), 5, at(9));
        c.moves_in(file, None, at(9), MOOD, MOOD);
        c
    }

    #[test]
    fn a_talk_counts_only_where_it_is() {
        let mut home = who("snow.vrm", 200);
        home.set_led_elsewhere(true);
        home.talked(at(10));
        home.played(at(10));
        assert_eq!(home.state().bond.points, 200);
        home.set_led_elsewhere(false);
        home.talked(at(10));
        assert!(home.state().bond.points > 200);
    }

    #[test]
    fn a_visit_on_the_phone_counts_at_home() {
        let mut home = who("snow.vrm", 200);
        let mut phone = who("snow.vrm", 0);
        let json = serde_json::to_string(&home.travels(MOOD)).expect("json");
        let mood = phone.becomes(serde_json::from_str(&json).expect("back"), at(9));
        assert_eq!(mood, Some(MOOD));
        assert_eq!(phone.state().bond, home.state().bond);

        phone.state.needs.levels.food = 0.9;
        phone.fed(at(10), Food::Apple);
        let grown = phone.state().bond.points;
        assert!(grown > 200);
        // Meanwhile something happened here as well.
        home.state.bond.points += 7;
        let how = Merge {
            base: 200,
            leads: true,
        };
        assert_eq!(home.hears_from(phone.travels(MOOD), how), Some(MOOD));
        assert_eq!(home.state().bond.points, grown + 7);
        assert_eq!(home.state().needs, phone.state().needs);
        assert_eq!(home.state().snacks, phone.state().snacks);
        assert!(home.take_unsaved().is_some());
    }

    #[test]
    fn what_the_phone_knew_before_is_added_but_does_not_lead() {
        let mut home = who("snow.vrm", 200);
        let phone = who("snow.vrm", 30);
        let needs = home.state().needs.clone();
        let how = Merge {
            base: 0,
            leads: false,
        };
        assert_eq!(home.hears_from(phone.travels(MOOD), how), None);
        assert_eq!(home.state().bond.points, 230);
        assert_eq!(home.state().needs, needs);
    }

    #[test]
    fn another_figure_keeps_its_own_life() {
        let mut home = who("leo.vrm", 200);
        let phone = who("snow.vrm", 30);
        let how = Merge {
            base: 0,
            leads: true,
        };
        assert_eq!(home.hears_from(phone.travels(MOOD), how), None);
        assert_eq!(home.state().bond.points, 200);
        home.moves_in("snow.vrm", None, at(11), MOOD, MOOD);
        assert_eq!(home.state().bond.points, 30);
        // On the phone, Leo comes instead of Snow.
        let mut phone = phone;
        phone.becomes(who("leo.vrm", 90).travels(MOOD), at(11));
        assert_eq!(
            (phone.first_file(), phone.state().bond.points),
            ("leo.vrm", 90)
        );
    }

    #[test]
    fn nothing_private_goes_along() {
        let mut home = who("snow.vrm", 200);
        home.add_task("Geheimes Geschenk kaufen");
        let json = serde_json::to_string(&home.travels(MOOD)).expect("json");
        assert!(!json.contains("Geschenk"), "{json}");
    }
}
