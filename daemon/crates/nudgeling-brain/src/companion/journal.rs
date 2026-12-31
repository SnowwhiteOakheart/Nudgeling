//! Its diary: what happened on a day is counted, and in the evening it becomes
//! a page with a few sentences.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use nudgeling_protocol::UiLanguage;
use serde::{Deserialize, Serialize};

use super::Now;
use super::friends::Guest;
use super::progress::{Album, First};

/// Older pages go.
const PAGES: usize = 366;
/// Longest page in characters.
const PAGE_CHARS: usize = 500;
/// It writes at this minute of the day, or an hour before its quiet hours.
const EVENING: u16 = 20 * 60 + 30;
/// Quiet hours that begin before this are not those of the night.
const EARLIEST: u16 = 18 * 60;
/// So many different things make a day worth a page.
const WORTH_IT: usize = 2;
/// A page without a language model has at most so many sentences.
const SENTENCES: usize = 4;

/// It can come back to what happened so many days ago.
const PAST_DAYS: i64 = 14;

/// It asks the user about the day so many minutes before it writes.
const ASKS_BEFORE: u16 = 30;

/// The minute at which it writes.
fn evening(quiet_from: u16) -> u16 {
    if quiet_from >= EARLIEST {
        EVENING.min(quiet_from - 60)
    } else {
        EVENING
    }
}

/// What happened on one day, and how often.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notes {
    /// The day.
    pub day: Date,
    counts: BTreeMap<First, u32>,
    /// Who came to visit.
    #[serde(default)]
    guests: Vec<Guest>,
}

/// One day in its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalPage {
    /// The day it is about.
    pub day: Date,
    /// What it wrote.
    pub text: String,
    /// What happened then, what is worth most first.
    #[serde(default)]
    moments: Vec<First>,
}

/// The diary.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Journal {
    notes: Option<Notes>,
    /// A day that ended before it could write.
    late: Option<Notes>,
    /// Its last day with a page, even if the user removed that.
    written: Option<Date>,
    /// Newest last.
    pages: Vec<JournalPage>,
    /// What happened on the last days, for a greeting. Goes with the page.
    past: BTreeMap<Date, BTreeSet<First>>,
}

impl Journal {
    /// `what` happened, maybe not for the first time.
    pub(super) fn note(&mut self, what: First, day: Date) {
        if self.written == Some(day) {
            return;
        }
        self.turn(day);
        let notes = self.notes.get_or_insert_with(|| Notes::of(day));
        let count = notes.counts.entry(what).or_default();
        *count = count.saturating_add(1);
        self.past.entry(day).or_default().insert(what);
        self.past
            .retain(|then, _| crate::dates::days_since(day, *then) < PAST_DAYS);
    }

    /// `guest` was there.
    pub(super) fn visited(&mut self, guest: Guest, day: Date) {
        if self.written == Some(day) {
            return;
        }
        self.turn(day);
        let notes = self.notes.get_or_insert_with(|| Notes::of(day));
        notes.guests.push(guest);
    }

    /// How often `what` happened on `day`, until that is in the diary.
    pub(super) fn count(&self, what: First, day: Date) -> u32 {
        let notes = self.notes.as_ref().filter(|notes| notes.day == day);
        notes.map_or(0, |notes| notes.counts.get(&what).copied().unwrap_or(0))
    }

    /// The page about `day`, if it is written.
    pub(super) fn page(&self, day: Date) -> Option<&str> {
        let page = self.pages.iter().find(|page| page.day == day)?;
        Some(&page.text)
    }

    /// What happened on `day`.
    pub(super) fn of_day(&self, day: Date) -> impl Iterator<Item = First> {
        self.past.get(&day).into_iter().flatten().copied()
    }

    /// Notes of another day are late.
    fn turn(&mut self, day: Date) {
        if self.notes.as_ref().is_some_and(|notes| notes.day != day) {
            self.late = self.notes.take();
        }
    }

    /// The day it should write about now, if any. `told`: a day the user told
    /// it about, which is always worth a page.
    pub(super) fn due(
        &mut self,
        day: Date,
        minute: u16,
        quiet_from: u16,
        album: &Album,
        told: Option<Date>,
    ) -> Option<Notes> {
        self.turn(day);
        let is_worth_it = |notes: &Notes| {
            told == Some(notes.day)
                || !notes.guests.is_empty()
                || notes.moments(album).len() >= WORTH_IT
        };
        if let Some(late) = self.late.take_if(|late| !is_worth_it(late)) {
            tracing::debug!(day = %late.day, "nothing to write about");
        }
        if self.late.is_some() {
            return self.late.clone();
        }
        let evening = evening(quiet_from);
        self.notes
            .clone()
            .filter(|notes| minute >= evening && is_worth_it(notes))
    }

    /// In the last half hour before it writes about the day, or later as long
    /// as there is no page.
    pub(super) fn is_before_writing(&self, now: Now, quiet_from: u16) -> bool {
        self.written != Some(now.day) && now.minute + ASKS_BEFORE >= evening(quiet_from)
    }

    pub(super) fn write(&mut self, day: Date, text: &str) {
        for notes in [&mut self.notes, &mut self.late] {
            notes.take_if(|notes| notes.day == day);
        }
        self.written = self.written.max(Some(day));
        let text: String = text.trim().chars().take(PAGE_CHARS).collect();
        let moments = self.of_day_by_worth(day).collect();
        self.pages.retain(|page| page.day != day);
        self.pages.push(JournalPage { day, text, moments });
        self.pages.sort_by_key(|page| page.day);
        let excess = self.pages.len().saturating_sub(PAGES);
        self.pages.drain(..excess);
    }

    /// `true` if there was one.
    pub(super) fn tear_out(&mut self, day: Date) -> bool {
        self.past.remove(&day);
        let before = self.pages.len();
        self.pages.retain(|page| page.day != day);
        self.pages.len() < before
    }

    /// What happened on the days before `today`: the latest day first, and of
    /// each day what is worth most.
    pub(super) fn past(&self, today: Date) -> impl Iterator<Item = (Date, First)> {
        self.past.range(..today).rev().flat_map(|(day, all)| {
            let mut all: Vec<First> = all.iter().copied().collect();
            all.sort_by_key(|what| std::cmp::Reverse(rarity(*what)));
            all.into_iter().map(|what| (*day, what))
        })
    }

    /// What happened on `day`, what is worth most first.
    pub(super) fn of_day_by_worth(&self, day: Date) -> impl Iterator<Item = First> {
        let mut all: Vec<First> = self.of_day(day).collect();
        all.sort_by_key(|what| std::cmp::Reverse(rarity(*what)));
        all.into_iter()
    }

    /// What happened on the day of `page`, what is worth most first.
    pub(super) fn moments_of(&self, page: &JournalPage) -> Vec<First> {
        if page.moments.is_empty() {
            // Written before pages knew it.
            return self.of_day_by_worth(page.day).collect();
        }
        page.moments.clone()
    }

    /// Its pages, newest first.
    pub fn pages(&self) -> impl Iterator<Item = &JournalPage> {
        self.pages.iter().rev()
    }
}

impl Notes {
    const fn of(day: Date) -> Self {
        Self {
            day,
            counts: BTreeMap::new(),
            guests: Vec::new(),
        }
    }

    /// What is worth a sentence and how often it happened: first times first,
    /// then what is rare.
    fn moments(&self, album: &Album) -> Vec<(First, u32, bool)> {
        let mut moments: Vec<(First, u32, bool)> = self
            .counts
            .iter()
            .map(|(what, count)| (*what, *count, album.day(*what) == Some(self.day)))
            .filter(|(what, _, is_first)| {
                // These happen once; later it only notices them again.
                *is_first || !matches!(what, First::Met | First::Friends | First::BestFriends)
            })
            // The guests have sentences of their own.
            .filter(|(what, ..)| *what != First::Visit || self.guests.is_empty())
            .collect();
        moments.sort_by_key(|(what, _, is_first)| (!is_first, std::cmp::Reverse(rarity(*what))));
        moments
    }

    /// For a language model: one line for each thing.
    #[must_use]
    pub fn facts(&self, album: &Album, language: UiLanguage) -> String {
        let moments = self.moments(album);
        let lines = moments.iter().map(|(what, count, is_first)| {
            let mut line = format!("- {}", sentence(*what, language));
            if *is_first {
                line += language.pick(
                    " (zum ersten Mal!)",
                    " (for the first time!)",
                    "（第一次！）",
                );
            } else if *count > 1 {
                line += &match language {
                    UiLanguage::De => format!(" ({count}-mal)"),
                    UiLanguage::En => format!(" ({count} times)"),
                    UiLanguage::Zh => format!("（{count}次）"),
                };
            }
            line
        });
        let guests = self.guests.iter();
        let guests = guests.map(|guest| format!("- {}", guest.sentence(language)));
        let lines = guests.chain(lines);
        lines.collect::<Vec<_>>().join("\n")
    }

    /// The page without a language model.
    #[must_use]
    pub fn plainly(&self, album: &Album, language: UiLanguage) -> String {
        let moments = self.moments(album);
        let all = self.guests.iter().map(|guest| guest.sentence(language));
        let all = all.chain(
            moments
                .iter()
                .map(|(what, ..)| sentence(*what, language).to_owned()),
        );
        let mut sentences: Vec<String> = all.take(SENTENCES).collect();
        let is_full = self.guests.len() + moments.len() > SENTENCES;
        let last = if is_full {
            language.pick(
                "Was für ein voller Tag!",
                "What a full day!",
                "今天过得真充实！",
            )
        } else {
            language.pick("Ein schöner Tag.", "A nice day.", "真是美好的一天。")
        };
        sentences.push(last.to_owned());
        sentences.join(language.pick(" ", " ", ""))
    }
}

/// The higher, the more worth telling.
const fn rarity(what: First) -> u8 {
    match what {
        First::Met | First::Birthday | First::BestFriends | First::Friends => 4,
        First::Visit | First::Wish | First::Name | First::Worked | First::Dressed => 3,
        First::Handstand | First::Hid | First::Won | First::Ball | First::Task | First::Caught => 2,
        First::Played | First::Danced | First::Climbed | First::Fed => 1,
        First::Petted | First::Talked => 0,
    }
}

const fn sentence(what: First, language: UiLanguage) -> &'static str {
    match what {
        First::Met => language.pick("Wir haben uns kennengelernt!", "We met!", "我们认识了！"),
        First::Petted => {
            language.pick("Ich wurde gestreichelt.", "I was petted.", "我被摸了摸头。")
        }
        First::Talked => language.pick(
            "Wir haben miteinander geredet.",
            "We talked with each other.",
            "我们一起聊了天。",
        ),
        First::Fed => language.pick(
            "Es gab etwas zu essen.",
            "There was something to eat.",
            "我吃到了好吃的。",
        ),
        First::Played => language.pick(
            "Wir haben etwas zusammen gespielt.",
            "We played something together.",
            "我们一起玩了游戏。",
        ),
        First::Hid => language.pick(
            "Wir haben Verstecken gespielt.",
            "We played hide and seek.",
            "我们玩了捉迷藏。",
        ),
        First::Won => language.pick("Ich habe gewonnen!", "I won!", "我赢了！"),
        First::Climbed => language.pick(
            "Ich bin von einem Fenster geklettert.",
            "I climbed down from a window.",
            "我从一个窗口上爬了下来。",
        ),
        First::Caught => language.pick(
            "Beim Angeln habe ich etwas gefangen.",
            "I caught something while fishing.",
            "我钓鱼时有收获。",
        ),
        First::Danced => language.pick(
            "Ich habe zu Musik getanzt.",
            "I danced to music.",
            "我跟着音乐跳了舞。",
        ),
        First::Handstand => language.pick(
            "Ich habe einen Handstand gemacht.",
            "I did a handstand.",
            "我做了倒立。",
        ),
        First::Wish => language.pick(
            "Einer meiner Wünsche ging in Erfüllung.",
            "One of my wishes came true.",
            "我的一个愿望实现了。",
        ),
        First::Ball => language.pick(
            "Wir haben Ball gespielt.",
            "We played ball.",
            "我们一起玩了球。",
        ),
        First::Worked => language.pick(
            "Wir haben zusammen konzentriert gearbeitet.",
            "We worked together, fully focused.",
            "我们一起专心工作了。",
        ),
        First::Task => language.pick(
            "Eine Aufgabe ist geschafft.",
            "A task is done.",
            "完成了一项任务。",
        ),
        First::Visit => language.pick("Ich hatte Besuch.", "I had a visitor.", "有客人来看我。"),
        First::Dressed => language.pick(
            "Ich habe mich schick gemacht.",
            "I dressed up.",
            "我打扮了一番。",
        ),
        First::Name => language.pick(
            "Ich kenne jetzt deinen Namen.",
            "I know your name now.",
            "我现在知道你的名字了。",
        ),
        First::Birthday => language.pick(
            "Du hattest Geburtstag!",
            "It was your birthday!",
            "今天是你的生日！",
        ),
        First::Friends => language.pick(
            "Wir sind Freunde geworden.",
            "We became friends.",
            "我们成为朋友了。",
        ),
        First::BestFriends => language.pick(
            "Wir sind beste Freunde geworden.",
            "We became best friends.",
            "我们成为最好的朋友了。",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan as _;

    const NIGHT: u16 = 22 * 60;

    fn day(day: u32) -> Date {
        crate::dates::date(2026, 3, day).expect("date")
    }

    #[test]
    fn writes_once_in_the_evening() {
        let (mut journal, album) = (Journal::default(), Album::default());
        journal.note(First::Fed, day(1));
        assert_eq!(
            journal.due(day(1), 1300, NIGHT, &album, None),
            None,
            "too little"
        );
        journal.note(First::Ball, day(1));
        assert_eq!(
            journal.due(day(1), 1229, NIGHT, &album, None),
            None,
            "too early"
        );
        assert!(journal.due(day(1), 1230, NIGHT, &album, None).is_some());
        assert!(
            journal.due(day(1), 1140, 1200, &album, None).is_some(),
            "early to bed"
        );
        assert!(journal.due(day(1), 300, 0, &album, None).is_none());
        journal.write(day(1), " Schön. ");
        journal.note(First::Fed, day(1));
        journal.note(First::Ball, day(1));
        assert_eq!(
            journal.due(day(1), 1400, NIGHT, &album, None),
            None,
            "only once"
        );
        assert_eq!(journal.pages().next().expect("page").text, "Schön.");
        assert!(journal.tear_out(day(1)) && !journal.tear_out(day(1)));
        journal.note(First::Ball, day(1));
        assert_eq!(journal.notes, None, "stays away");
    }

    #[test]
    fn catches_up_on_the_day_before() {
        let (mut journal, album) = (Journal::default(), Album::default());
        journal.note(First::Fed, day(1));
        journal.note(First::Ball, day(1));
        journal.note(First::Fed, day(2));
        let late = journal.due(day(2), 500, NIGHT, &album, None).expect("late");
        assert_eq!(late.day, day(1));
        journal.write(late.day, "Gestern.");
        assert_eq!(journal.due(day(2), 1300, NIGHT, &album, None), None);
        journal.note(First::Hid, day(2));
        assert!(journal.due(day(2), 1300, NIGHT, &album, None).is_some());
        // A day with too little leaves nothing.
        journal.write(day(2), "Heute.");
        journal.note(First::Fed, day(3));
        assert_eq!(journal.due(day(4), 1300, NIGHT, &album, None), None);
        assert_eq!(journal.late, None);
        let days: Vec<_> = journal.pages().map(|page| page.day).collect();
        assert_eq!(days, [day(2), day(1)]);
    }

    #[test]
    fn begins_with_the_first_times() {
        let (mut journal, mut album) = (Journal::default(), Album::default());
        album.note(First::Met, day(1));
        album.note(First::Fed, day(2));
        for what in [
            First::Met,
            First::Fed,
            First::Petted,
            First::Petted,
            First::Visit,
        ] {
            journal.note(what, day(2));
        }
        let notes = journal.due(day(2), 1300, NIGHT, &album, None).expect("due");
        assert_eq!(
            notes.facts(&album, UiLanguage::De),
            "- Es gab etwas zu essen. (zum ersten Mal!)\n- Ich hatte Besuch.\n- Ich wurde \
             gestreichelt. (2-mal)"
        );
        assert_eq!(
            notes.plainly(&album, UiLanguage::En),
            "There was something to eat. I had a visitor. I was petted. A nice day."
        );
    }

    #[test]
    fn keeps_the_latest_pages() {
        let mut journal = Journal::default();
        for n in 0..370_i64 {
            journal.write(day(1) + n.days(), &n.to_string());
        }
        assert_eq!(journal.pages().count(), PAGES);
        assert_eq!(journal.pages().next().expect("page").text, "369");
    }
}
