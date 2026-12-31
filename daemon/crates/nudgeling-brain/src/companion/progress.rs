//! What grows over weeks: skills that get better with practice, what it caught
//! while fishing, and an album of first times.

use std::collections::BTreeMap;

use jiff::civil::Date;
use nudgeling_protocol::UiLanguage;
use serde::{Deserialize, Serialize};

use crate::mood::XorShift;

/// Practice at which each level starts.
const LEVELS: [u32; 6] = [0, 4, 12, 30, 60, 110];

/// Something it gets better at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skill {
    /// Bites better fish.
    Fishing,
    /// Dances.
    Dancing,
    /// Reads books.
    Reading,
    /// Board games, guessing, rock-paper-scissors, hide and seek.
    Games,
    /// Gets down from windows.
    Climbing,
    /// Catches the ball.
    Ball,
    /// Handstands, somersaults, cartwheels, push-ups.
    Acrobatics,
}

impl Skill {
    /// In the order of the names in the line files.
    pub const ALL: [Self; 7] = [
        Self::Fishing,
        Self::Dancing,
        Self::Reading,
        Self::Games,
        Self::Climbing,
        Self::Ball,
        Self::Acrobatics,
    ];

    /// For the menu.
    #[must_use]
    pub const fn name(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Fishing => language.pick("Angeln", "Fishing", "钓鱼"),
            Self::Dancing => language.pick("Tanzen", "Dancing", "跳舞"),
            Self::Reading => language.pick("Lesen", "Reading", "阅读"),
            Self::Games => language.pick("Spiele", "Games", "游戏"),
            Self::Climbing => language.pick("Klettern", "Climbing", "攀爬"),
            Self::Ball => language.pick("Ballspielen", "Ball", "玩球"),
            Self::Acrobatics => language.pick("Turnen", "Acrobatics", "体操"),
        }
    }
}

/// How much it practised.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Skills(BTreeMap<Skill, u32>);

impl Skills {
    /// Highest level.
    pub const TOP: usize = LEVELS.len() - 1;

    /// `0..=TOP`.
    #[must_use]
    pub fn level(&self, skill: Skill) -> usize {
        let practice = self.0.get(&skill).copied().unwrap_or(0);
        LEVELS.iter().rposition(|l| practice >= *l).unwrap_or(0)
    }

    /// Way to the next level, `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self, skill: Skill) -> f32 {
        let level = self.level(skill);
        let practice = self.0.get(&skill).copied().unwrap_or(0);
        LEVELS.get(level + 1).map_or(1.0, |next| {
            #[allow(clippy::cast_precision_loss)]
            let share = (practice - LEVELS[level]) as f32 / (next - LEVELS[level]) as f32;
            share
        })
    }

    /// How good it is, growing with every bit of practice, `0.0..=1.0`.
    #[must_use]
    pub fn mastery(&self, skill: Skill) -> f32 {
        let level = self.level(skill);
        if level == Self::TOP {
            return 1.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let share = (level as f32 + self.progress(skill)) / Self::TOP as f32;
        share
    }

    /// What was practised elsewhere counts as well.
    pub(super) fn merge(&mut self, other: &Self) {
        for (skill, practice) in &other.0 {
            let own = self.0.entry(*skill).or_default();
            *own = (*own).max(*practice);
        }
    }

    /// The new level if it rose.
    pub(super) fn practise(&mut self, skill: Skill) -> Option<usize> {
        let before = self.level(skill);
        let practice = self.0.entry(skill).or_default();
        *practice = practice.saturating_add(1);
        let after = self.level(skill);
        (after > before).then_some(after)
    }
}

/// Kinds of things it can catch, in the order of the line files, with how
/// often they bite and how much more with every level.
const CATCHES: [(f32, f32); 12] = [
    (1.0, -0.12),
    (1.0, 0.0),
    (1.0, -0.12),
    (0.35, 0.05),
    (0.6, 0.05),
    (0.8, 0.0),
    (0.9, -0.12),
    (0.4, 0.08),
    (0.3, 0.08),
    (0.12, 0.05),
    (0.08, 0.05),
    (0.02, 0.03),
];

/// What it caught so far: kind and how often.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Collection(BTreeMap<u8, u32>);

impl Collection {
    /// Kinds there are.
    pub const KINDS: usize = CATCHES.len();

    /// How often it caught this kind.
    #[must_use]
    pub fn count(&self, kind: usize) -> u32 {
        u8::try_from(kind)
            .ok()
            .and_then(|kind| self.0.get(&kind))
            .copied()
            .unwrap_or(0)
    }

    /// Something bites: which kind.
    pub(super) fn bites(level: usize, rng: &mut XorShift) -> usize {
        #[allow(clippy::cast_precision_loss)]
        let chance = |(often, more): (f32, f32)| (often + more * level as f32).max(0.02);
        let mut roll = rng.next_f32() * CATCHES.into_iter().map(chance).sum::<f32>();
        CATCHES
            .into_iter()
            .position(|c| {
                roll -= chance(c);
                roll < 0.0
            })
            .unwrap_or(0)
    }

    /// Caught one of this kind; whether it is the first.
    pub(super) fn add(&mut self, kind: usize) -> bool {
        #[allow(clippy::cast_possible_truncation)]
        let count = self.0.entry(kind as u8).or_default();
        *count = count.saturating_add(1);
        *count == 1
    }
}

/// Something that happened for the first time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum First {
    /// They met.
    Met,
    /// Was petted.
    Petted,
    /// They talked.
    Talked,
    /// Got a snack.
    Fed,
    /// Played something.
    Played,
    /// Hide and seek.
    Hid,
    /// Won on the board.
    Won,
    /// Got down from a window.
    Climbed,
    /// Caught something.
    Caught,
    /// Danced to music.
    Danced,
    /// Stood on its hands.
    Handstand,
    /// A wish came true.
    Wish,
    /// Played ball.
    Ball,
    /// Finished a pomodoro together.
    Worked,
    /// Ticked off a task.
    Task,
    /// A friend came by.
    Visit,
    /// Put something on.
    Dressed,
    /// Learned the user's name.
    Name,
    /// Celebrated the user's birthday.
    Birthday,
    /// Became friends.
    Friends,
    /// Became best friends.
    BestFriends,
}

impl First {
    /// All of them, in the order of the album.
    pub const ALL: [Self; 21] = [
        Self::Met,
        Self::Petted,
        Self::Talked,
        Self::Name,
        Self::Fed,
        Self::Played,
        Self::Hid,
        Self::Won,
        Self::Climbed,
        Self::Caught,
        Self::Danced,
        Self::Handstand,
        Self::Wish,
        Self::Ball,
        Self::Worked,
        Self::Task,
        Self::Dressed,
        Self::Visit,
        Self::Birthday,
        Self::Friends,
        Self::BestFriends,
    ];

    /// For the menu.
    #[must_use]
    pub const fn title(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Met => language.pick("Kennengelernt", "We met", "相识"),
            Self::Petted => language.pick(
                "Zum ersten Mal gestreichelt",
                "First petting",
                "第一次被摸头",
            ),
            Self::Talked => language.pick("Das erste Gespräch", "First talk", "第一次聊天"),
            Self::Fed => language.pick("Der erste Snack", "First snack", "第一份点心"),
            Self::Played => language.pick("Das erste Spiel", "First game", "第一场游戏"),
            Self::Hid => language.pick(
                "Zum ersten Mal Verstecken",
                "First hide and seek",
                "第一次捉迷藏",
            ),
            Self::Won => language.pick("Mein erster Sieg", "My first win", "我的第一次胜利"),
            Self::Climbed => language.pick(
                "Vom ersten Fenster geklettert",
                "Down from a window",
                "第一次从窗口爬下",
            ),
            Self::Caught => language.pick("Der erste Fang", "First catch", "第一次钓到东西"),
            Self::Danced => language.pick(
                "Zu deiner Musik getanzt",
                "Danced to your music",
                "随着你的音乐起舞",
            ),
            Self::Handstand => {
                language.pick("Der erste Handstand", "First handstand", "第一次倒立")
            }
            Self::Wish => language.pick(
                "Der erste erfüllte Wunsch",
                "First wish granted",
                "第一个实现的愿望",
            ),
            Self::Ball => language.pick(
                "Zum ersten Mal Ball gespielt",
                "First ball game",
                "第一次玩球",
            ),
            Self::Worked => language.pick("Zusammen gearbeitet", "Worked together", "一起工作"),
            Self::Task => language.pick(
                "Die erste Aufgabe erledigt",
                "First task done",
                "完成第一项任务",
            ),
            Self::Visit => language.pick("Der erste Besuch", "First visitor", "第一位客人"),
            Self::Dressed => {
                language.pick("Zum ersten Mal schick gemacht", "Dressed up", "第一次打扮")
            }
            Self::Name => language.pick(
                "Deinen Namen gelernt",
                "Learned your name",
                "记住了你的名字",
            ),
            Self::Birthday => language.pick("Dein Geburtstag", "Your birthday", "你的生日"),
            Self::Friends => language.pick("Freunde geworden", "Became friends", "成为朋友"),
            Self::BestFriends => language.pick(
                "Beste Freunde geworden",
                "Became best friends",
                "成为最好的朋友",
            ),
        }
    }
}

impl First {
    /// Its name in files and messages.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Met => "met",
            Self::Petted => "petted",
            Self::Talked => "talked",
            Self::Fed => "fed",
            Self::Played => "played",
            Self::Hid => "hid",
            Self::Won => "won",
            Self::Climbed => "climbed",
            Self::Caught => "caught",
            Self::Danced => "danced",
            Self::Handstand => "handstand",
            Self::Wish => "wish",
            Self::Ball => "ball",
            Self::Worked => "worked",
            Self::Task => "task",
            Self::Visit => "visit",
            Self::Dressed => "dressed",
            Self::Name => "name",
            Self::Birthday => "birthday",
            Self::Friends => "friends",
            Self::BestFriends => "best_friends",
        }
    }

    /// The other way round.
    #[must_use]
    pub fn of_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|first| first.id() == id)
    }

    /// How long after it began it makes the best picture (ms). `None` for what
    /// one does not see.
    #[must_use]
    pub const fn photo_after_ms(self) -> Option<u32> {
        match self {
            Self::Handstand | Self::Petted | Self::Fed => Some(700),
            Self::Climbed | Self::Ball => Some(500),
            Self::Visit | Self::Dressed | Self::Birthday | Self::Friends | Self::BestFriends => {
                Some(1200)
            }
            Self::Danced => Some(4000),
            // Taken before its rod is gone, see `Pastimes`.
            Self::Caught
            | Self::Met
            | Self::Talked
            | Self::Played
            | Self::Hid
            | Self::Won
            | Self::Wish
            | Self::Worked
            | Self::Task
            | Self::Name => None,
        }
    }
}

/// First times and their days.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Album(BTreeMap<First, Date>);

impl Album {
    /// When it happened.
    #[must_use]
    pub fn day(&self, first: First) -> Option<Date> {
        self.0.get(&first).copied()
    }

    /// `true` if it is new.
    pub fn note(&mut self, first: First, day: Date) -> bool {
        let mut is_new = false;
        self.0.entry(first).or_insert_with(|| {
            is_new = true;
            day
        });
        is_new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_first_time_has_its_own_name() {
        for first in First::ALL {
            assert_eq!(First::of_id(first.id()), Some(first));
            let json = serde_json::to_string(&first).expect("json");
            assert_eq!(json, format!("\"{}\"", first.id()));
        }
    }

    #[test]
    fn practice_makes_perfect() {
        let mut skills = Skills::default();
        let ups: Vec<usize> = (0..200)
            .filter_map(|_| skills.practise(Skill::Fishing))
            .collect();
        assert_eq!(ups, [1, 2, 3, 4, 5]);
        assert_eq!(skills.level(Skill::Fishing), Skills::TOP);
        assert!((skills.progress(Skill::Fishing) - 1.0).abs() < 1e-6);
        assert_eq!(skills.level(Skill::Ball), 0);
        assert!((skills.mastery(Skill::Fishing) - 1.0).abs() < 1e-6);
        let mut before = skills.mastery(Skill::Acrobatics);
        assert!(before.abs() < 1e-6);
        for _ in 0..110 {
            skills.practise(Skill::Acrobatics);
            let now = skills.mastery(Skill::Acrobatics);
            assert!(now > before && now <= 1.0, "every time a little better");
            before = now;
        }
    }

    #[test]
    fn the_better_it_fishes_the_rarer_the_catch() {
        let rare = |level| {
            let mut rng = XorShift::new(5);
            let mut all = Collection::default();
            for _ in 0..3000 {
                all.add(Collection::bites(level, &mut rng));
            }
            (7..Collection::KINDS).map(|k| all.count(k)).sum::<u32>()
        };
        assert!(rare(5) > rare(0) * 3 / 2);
        let mut all = Collection::default();
        let mut rng = XorShift::new(5);
        let kind = Collection::bites(0, &mut rng);
        assert!(all.add(kind) && all.count(kind) == 1);
        assert!(!all.add(kind) && all.count(kind) == 2);
    }

    #[test]
    fn a_first_time_is_only_once() {
        let day = |d| crate::dates::date(2026, 3, d).expect("date");
        let mut album = Album::default();
        assert!(album.note(First::Fed, day(1)));
        assert!(!album.note(First::Fed, day(2)));
        assert_eq!(album.day(First::Fed), Some(day(1)));
        assert_eq!(album.day(First::Won), None);
    }
}
