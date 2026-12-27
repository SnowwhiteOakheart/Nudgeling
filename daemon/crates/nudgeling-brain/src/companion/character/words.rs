//! What a figure says because of its character (`lines/character/*.json`).
//! Whoever has nothing special to say keeps to the usual lines.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use nudgeling_protocol::Language;
use serde::Deserialize;

use super::Trait;

/// When a character shows in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    /// Petted.
    Petted,
    /// Petted while it sulks: not yet.
    TurnsAway,
    /// Gives in after sulking.
    Softens,
    /// Poked.
    Poked,
    /// Fell from high up.
    Dropped,
    /// Won against the user.
    Won,
    /// Lost against the user.
    Lost,
    /// Does not feel like doing what it is asked.
    Refuses,
    /// Its window is shaken.
    Shaken,
    /// Shaken off.
    ThrownOff,
    /// The window it leaned or lay on was taken away.
    SupportLost,
    /// The same, but it kept its balance.
    Stumbled,
    /// The window it sat on was closed or minimized.
    SeatLost,
    /// Caught between two windows.
    Squeezed,
    /// It runs after a window the user drags.
    FollowsWindow,
    /// Tapped on the shoulder.
    Tapped,
    /// Poked in its side.
    SidePoked,
    /// Its head is stroked slowly.
    Caressed,
    /// The pointer is waved in front of its nose.
    WavedAt,
    /// It caught the pointer.
    Caught,
    /// The pointer was too quick.
    Escaped,
    /// The firefly is held too high for it.
    TooHigh,
    /// The user knocked somewhere.
    Beckoned,
    /// It played a prank.
    Prank,
    /// The user does not find that funny.
    PrankMinded,
    /// The user does.
    PrankLiked,
    /// It puts back what it moved.
    PutsBack,
    /// The user is back after days.
    LongAway,
    /// The user is still up in the middle of the night.
    StaysUpLate,
    /// Lost too often, it wants a rematch.
    Rematch,
    /// Won at last.
    FinallyWon,
}

impl Moment {
    /// All of them.
    pub const ALL: [Self; 31] = [
        Self::Petted,
        Self::TurnsAway,
        Self::Softens,
        Self::Poked,
        Self::Dropped,
        Self::Won,
        Self::Lost,
        Self::Refuses,
        Self::Shaken,
        Self::ThrownOff,
        Self::SupportLost,
        Self::Stumbled,
        Self::SeatLost,
        Self::Squeezed,
        Self::FollowsWindow,
        Self::Tapped,
        Self::SidePoked,
        Self::Caressed,
        Self::WavedAt,
        Self::Caught,
        Self::Escaped,
        Self::TooHigh,
        Self::Beckoned,
        Self::Prank,
        Self::PrankMinded,
        Self::PrankLiked,
        Self::PutsBack,
        Self::LongAway,
        Self::StaysUpLate,
        Self::Rematch,
        Self::FinallyWon,
    ];
}

/// What it says about something that goes on for days, whoever it is.
#[allow(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thread {
    BookBegins,
    BookGoesOn,
    BookStuck,
    BookDone,
    HandstandBegins,
    HandstandGoesOn,
    HandstandStuck,
    HandstandDone,
    FishBegins,
    FishGoesOn,
    FishStuck,
    FishDone,
    Late,
    Rematch,
    FinallyWon,
    RhythmNoMusic,
    RhythmDeaf,
    RhythmGood,
    RhythmBad,
}

impl Thread {
    /// All of them.
    pub const ALL: [Self; 19] = [
        Self::BookBegins,
        Self::BookGoesOn,
        Self::BookStuck,
        Self::BookDone,
        Self::HandstandBegins,
        Self::HandstandGoesOn,
        Self::HandstandStuck,
        Self::HandstandDone,
        Self::FishBegins,
        Self::FishGoesOn,
        Self::FishStuck,
        Self::FishDone,
        Self::Late,
        Self::Rematch,
        Self::FinallyWon,
        Self::RhythmNoMusic,
        Self::RhythmDeaf,
        Self::RhythmGood,
        Self::RhythmBad,
    ];
}

/// How two figures get along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chemistry {
    /// One is proud or snippy, the other loud.
    Clash,
    /// Both are quick-witted.
    Banter,
    /// Both are shy.
    Timid,
    /// Both like to be close.
    Cozy,
}

impl Chemistry {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Clash, Self::Banter, Self::Timid, Self::Cozy];
}

/// All lines of one language.
#[derive(Debug, Default, Deserialize)]
pub struct Words {
    moments: BTreeMap<Moment, BTreeMap<Trait, Vec<String>>>,
    threads: BTreeMap<Thread, Vec<String>>,
    /// What the visitor says and the answer.
    chemistry: BTreeMap<Chemistry, Vec<(String, String)>>,
}

impl Words {
    /// Those of `language`; `None` if it has none, then the usual lines do.
    #[must_use]
    pub fn of(language: Language) -> Option<&'static Self> {
        // The files are part of the program; a test reads them all.
        static ALL: LazyLock<BTreeMap<u8, Words>> = LazyLock::new(|| {
            let read = |(language, json): (Language, &str)| {
                Some((language as u8, serde_json::from_str(json).ok()?))
            };
            FILES.into_iter().filter_map(read).collect()
        });
        ALL.get(&(language as u8))
    }

    pub(super) fn lines(&self, moment: Moment, of: Trait) -> &[String] {
        self.moments
            .get(&moment)
            .and_then(|traits| traits.get(&of))
            .map_or(&[], Vec::as_slice)
    }

    pub(in crate::companion) fn thread(&self, thread: Thread) -> &[String] {
        self.threads.get(&thread).map_or(&[], Vec::as_slice)
    }

    pub(super) fn pairs(&self, chemistry: Chemistry) -> &[(String, String)] {
        self.chemistry.get(&chemistry).map_or(&[], Vec::as_slice)
    }
}

const FILES: [(Language, &str); 10] = [
    (Language::De, include_str!("../lines/character/de.json")),
    (Language::En, include_str!("../lines/character/en.json")),
    (Language::Es, include_str!("../lines/character/es.json")),
    (Language::Fr, include_str!("../lines/character/fr.json")),
    (Language::It, include_str!("../lines/character/it.json")),
    (Language::Ja, include_str!("../lines/character/ja.json")),
    (Language::Ko, include_str!("../lines/character/ko.json")),
    (Language::Pt, include_str!("../lines/character/pt.json")),
    (Language::Ru, include_str!("../lines/character/ru.json")),
    (Language::Zh, include_str!("../lines/character/zh.json")),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_same_lines() {
        let read = |(_, json): &(Language, &str)| -> Words {
            serde_json::from_str(json).expect("a file of lines")
        };
        let first = read(&FILES[0]);
        for moment in Moment::ALL {
            let traits = first.moments.get(&moment).map_or(0, BTreeMap::len);
            assert!(traits >= 2, "{moment:?}");
        }
        for file in &FILES {
            let words = read(file);
            for moment in Moment::ALL {
                for what in Trait::ALL {
                    let (a, b) = (first.lines(moment, what), words.lines(moment, what));
                    assert_eq!(a.len(), b.len(), "{:?} {moment:?} {what:?}", file.0);
                    let places = |lines: &[String]| {
                        let count = |line: &String| line.matches('{').count();
                        lines.iter().map(count).collect::<Vec<_>>()
                    };
                    assert_eq!(places(a), places(b), "{:?} {moment:?} {what:?}", file.0);
                    assert!(b.iter().all(|line| !line.trim().is_empty()));
                }
            }
            for thread in Thread::ALL {
                let lines = words.thread(thread);
                assert!(lines.len() >= 2, "{:?} {thread:?}", file.0);
                assert_eq!(lines.len(), first.thread(thread).len(), "{thread:?}");
            }
            for chemistry in Chemistry::ALL {
                assert!(words.pairs(chemistry).len() >= 2, "{:?}", file.0);
                assert_eq!(words.pairs(chemistry).len(), first.pairs(chemistry).len());
            }
        }
    }
}
