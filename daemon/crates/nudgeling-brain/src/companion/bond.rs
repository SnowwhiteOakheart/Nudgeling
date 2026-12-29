//! The bond: grows with days together and with care. It only ever drops with
//! strict needs, which are off by default.

use jiff::civil::Date;
use nudgeling_protocol::{Accessory, UiLanguage};
use serde::{Deserialize, Serialize};

/// Points for a new day together.
const NEW_DAY_POINTS: u32 = 10;
/// Care counts at most this much per day.
const DAILY_CARE_CAP: u32 = 60;
/// Points at which each level starts.
const LEVELS: [u32; 6] = [0, 40, 120, 280, 550, 1000];
/// Level that brings the blossom.
const BLOSSOM_LEVEL: usize = 2;
/// Level that brings its colors.
const COLORS_LEVEL: usize = 3;
/// German and English.
const TITLES: [(&str, &str, &str); 6] = [
    ("neu miteinander", "new to each other", "初次相识"),
    ("Bekannte", "acquaintances", "熟人"),
    ("Freunde", "friends", "朋友"),
    ("gute Freunde", "good friends", "好朋友"),
    ("beste Freunde", "best friends", "最好的朋友"),
    ("unzertrennlich", "inseparable", "形影不离"),
];

/// Something nice done with or for the buddy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Care {
    /// Petted.
    Pat,
    /// Talked with it.
    Talk,
    /// Did something together.
    Play,
    /// Got something to eat.
    Feed,
    /// Got its favourite food.
    Treat,
    /// Finished a pomodoro together.
    Pomodoro,
    /// Granted a wish.
    Wish,
}

impl Care {
    const fn points(self) -> u32 {
        match self {
            Self::Pat => 2,
            Self::Talk | Self::Play => 3,
            Self::Feed => 4,
            Self::Treat | Self::Pomodoro | Self::Wish => 6,
        }
    }
}

/// Outcome of [`Bond::visit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Visit {
    /// First visit of that day.
    pub new_day: bool,
    /// Days since the last one (0 on the same or the very first day).
    pub days_away: i64,
    /// New level if it rose.
    pub level_up: Option<usize>,
}

/// What the bond brought so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gifts {
    /// Friends: it may wear a blossom in its hair.
    pub blossom: bool,
    /// Good friends: the user may choose the color.
    pub blossom_colors: bool,
    /// Level the bond reached at best.
    pub level: usize,
}

impl Gifts {
    /// What it may wear, nothing included. Empty before there is a choice.
    #[must_use]
    pub fn accessories(&self) -> Vec<Accessory> {
        if self.level == 0 {
            return Vec::new();
        }
        Accessory::ALL
            .into_iter()
            .filter(|a| level_for(*a) <= self.level)
            .collect()
    }
}

/// Level of the bond that brings something to wear.
const fn level_for(accessory: Accessory) -> usize {
    match accessory {
        Accessory::None => 0,
        Accessory::Glasses => 1,
        Accessory::Headphones => 2,
        Accessory::PartyHat => 3,
        Accessory::TopHat => 4,
        Accessory::Crown => 5,
    }
}

/// Bond with the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Bond {
    /// Points so far.
    pub points: u32,
    /// Points it had at most: gifts are for keeps, even if the bond fades.
    pub best: u32,
    /// Days together.
    pub days: u32,
    /// Last day counted.
    pub last_day: Option<Date>,
    /// Day the care points below belong to.
    pub care_day: Option<Date>,
    /// Care points of that day.
    pub care_points: u32,
    /// The user has been told about the blossom.
    pub told_of_blossom: bool,
    /// The user has been told about its colors.
    pub told_of_colors: bool,
}

fn level_of(points: u32) -> usize {
    LEVELS.iter().rposition(|p| points >= *p).unwrap_or(0)
}

impl Bond {
    /// Current level, `0..=5`.
    #[must_use]
    pub fn level(&self) -> usize {
        level_of(self.points)
    }

    /// What it brought so far.
    #[must_use]
    pub fn gifts(&self) -> Gifts {
        let level = level_of(self.points.max(self.best));
        Gifts {
            blossom: level >= BLOSSOM_LEVEL,
            blossom_colors: level >= COLORS_LEVEL,
            level,
        }
    }

    /// Name of the level.
    #[must_use]
    pub fn title(&self, language: UiLanguage) -> &'static str {
        let (german, english, chinese) = TITLES[self.level()];
        language.pick(german, english, chinese)
    }

    /// Points at which the next level starts; `None` at the top.
    #[must_use]
    pub fn next_level_at(&self) -> Option<u32> {
        LEVELS.get(self.level() + 1).copied()
    }

    /// Way from this level to the next one, `0.0..=1.0`; full at the top.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let start = LEVELS[self.level()];
        self.next_level_at().map_or(1.0, |next| {
            (self.points - start) as f32 / (next - start) as f32
        })
    }

    fn add(&mut self, points: u32) -> Option<usize> {
        let before = self.level();
        self.points = self.points.saturating_add(points);
        self.best = self.best.max(self.points);
        let after = self.level();
        (after > before).then_some(after)
    }

    /// It fades. Only with strict needs, see
    /// [`Companion::set_strict`](super::Companion::set_strict).
    pub(super) fn fade(&mut self, points: u32) {
        self.best = self.best.max(self.points);
        self.points = self.points.saturating_sub(points);
    }

    /// What the friendship with another figure brought stays.
    pub(super) fn keeps_gifts_of(&mut self, other: &Self) {
        self.best = self.best.max(other.best).max(other.points);
        self.told_of_blossom |= other.told_of_blossom;
        self.told_of_colors |= other.told_of_colors;
    }

    /// The user is here on `day`; a new day counts once.
    pub fn visit(&mut self, day: Date) -> Visit {
        // A clock set back must not count days twice.
        if self.last_day.is_some_and(|last| day <= last) {
            return Visit::default();
        }
        let days_away = self
            .last_day
            .map_or(0, |last| crate::dates::days_since(day, last));
        self.last_day = Some(day);
        self.days = self.days.saturating_add(1);
        Visit {
            new_day: true,
            days_away,
            level_up: self.add(NEW_DAY_POINTS),
        }
    }

    /// Care given on `day`; returns the new level if it rose.
    pub fn care(&mut self, day: Date, care: Care) -> Option<usize> {
        if self.care_day != Some(day) {
            self.care_day = Some(day);
            self.care_points = 0;
        }
        let points = care
            .points()
            .min(DAILY_CARE_CAP.saturating_sub(self.care_points));
        self.care_points += points;
        self.add(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_brings_something_to_wear() {
        for level in 0..LEVELS.len() {
            let gifts = Gifts {
                level,
                ..Gifts::default()
            };
            let expected = if level == 0 { 0 } else { level + 1 };
            assert_eq!(gifts.accessories().len(), expected);
        }
    }

    fn day(d: u32) -> Date {
        crate::dates::date(2026, 3, d).expect("date")
    }

    #[test]
    fn days_count_once() {
        let mut bond = Bond::default();
        assert_eq!(bond.visit(day(1)).days_away, 0);
        assert!(!bond.visit(day(1)).new_day);
        let back = bond.visit(day(5));
        assert!(back.new_day);
        assert_eq!(back.days_away, 4);
        assert!(!bond.visit(day(3)).new_day);
        assert_eq!((bond.days, bond.points), (2, 20));
    }

    #[test]
    fn gifts_stay_when_it_fades() {
        let mut bond = Bond {
            points: 125,
            ..Bond::default()
        };
        bond.fade(20);
        assert_eq!((bond.points, bond.level()), (105, 1));
        assert!(bond.gifts().blossom);
        bond.fade(1000);
        assert_eq!(bond.points, 0);
    }

    #[test]
    fn care_is_capped_per_day_and_levels_rise() {
        let mut bond = Bond::default();
        let ups: Vec<usize> = (0..50)
            .filter_map(|_| bond.care(day(1), Care::Pomodoro))
            .collect();
        assert_eq!(ups, vec![1]);
        assert_eq!(bond.points, 60);
        bond.care(day(2), Care::Pat);
        assert_eq!(bond.points, 62);
        assert_eq!(bond.next_level_at(), Some(120));
        assert!(!bond.gifts().blossom);
        bond.points = 120;
        assert!(bond.gifts().blossom && !bond.gifts().blossom_colors);
        assert_eq!(bond.progress(), 0.0);
        bond.points = 200;
        assert_eq!(bond.progress(), 0.5);
        bond.points = 280;
        assert!(bond.gifts().blossom_colors);
        bond.points = 5000;
        assert_eq!((bond.level(), bond.next_level_at()), (5, None));
        assert_eq!(bond.progress(), 1.0);
    }
}
