//! The diary as a book: what stands on its pages beside the words, how it looks
//! back on a month, and what the figure says while the user reads.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use nudgeling_protocol::{Doodle, Expression, Gesture, UiLanguage};

use super::journal::JournalPage;
use super::lines::Topic;
use super::progress::First;
use super::{Companion, CompanionState, Now, Reaction};
use crate::dates::weekday_name;

/// A month with fewer pages has nothing to look back on.
const PAGES_OF_A_MONTH: usize = 3;
/// So many small drawings beside the words.
const DOODLES: usize = 4;
/// So many kinds of things are counted for a month.
const COUNTED: usize = 3;
/// So many first times are named for a month.
const NAMED: usize = 4;
/// Longest quotation from another page in characters.
const QUOTED: usize = 110;

/// Between two remarks while the user reads.
const REMARKS_EVERY_MS: i64 = 4_000;
/// It greets the reader again after this time.
const OPENS_AGAIN_MS: i64 = 30 * 60_000;

/// So many pictures a day, beside those of first times.
const PICTURES_A_DAY: usize = 2;

/// What is on one double page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The day, or year and month.
    pub id: String,
    /// The same as one reads it.
    pub title: String,
    /// Its words.
    pub text: String,
    /// About a whole month.
    pub looks_back: bool,
    /// Drawings that go with it.
    pub doodles: Vec<Doodle>,
    /// The first and the last day it is about.
    pub days: (Date, Date),
}

/// While the user reads.
#[derive(Debug, Default)]
pub(super) struct Reading {
    opened_ms: Option<i64>,
    said_ms: Option<i64>,
    /// It said something to these pages since the book was opened.
    seen: BTreeSet<String>,
}

/// Pictures of a day.
#[derive(Debug, Default)]
pub(super) struct Snapshots {
    day: Option<Date>,
    of_day: Vec<First>,
    wanted: Vec<(Date, First)>,
}

impl Snapshots {
    /// Whether `what` is worth a picture on `day`; it counts as taken then.
    /// Everyday things take turns, or all pictures would show the same.
    fn takes(&mut self, what: First, day: Date) -> bool {
        if self.day != Some(day) {
            self.day = Some(day);
            self.of_day.clear();
        }
        let turn = crate::dates::number_of(day).rem_euclid(3);
        let is_its_turn = match what {
            First::Petted => turn == 0,
            First::Fed => turn == 1,
            _ => true,
        };
        let is_wanted =
            is_its_turn && self.of_day.len() < PICTURES_A_DAY && !self.of_day.contains(&what);
        if is_wanted {
            self.of_day.push(what);
        }
        is_wanted
    }
}

impl First {
    /// What it draws into the diary for it.
    #[must_use]
    pub const fn doodle(self) -> Doodle {
        match self {
            Self::Met | Self::Petted | Self::Friends | Self::BestFriends => Doodle::Heart,
            Self::Talked | Self::Name => Doodle::Speech,
            Self::Fed | Self::Birthday => Doodle::Cake,
            Self::Played => Doodle::Game,
            Self::Hid => Doodle::Eyes,
            Self::Won => Doodle::Cup,
            Self::Climbed => Doodle::Rope,
            Self::Caught => Doodle::Fish,
            Self::Danced => Doodle::Note,
            Self::Handstand | Self::Wish => Doodle::Star,
            Self::Ball => Doodle::Ball,
            Self::Worked => Doodle::Clock,
            Self::Task => Doodle::Tick,
            Self::Visit => Doodle::House,
            Self::Dressed => Doodle::Bow,
        }
    }

    /// What it writes below a picture of it.
    #[must_use]
    pub const fn caption(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Petted => language.pick("Gestreichelt werden", "Being petted", "被摸头"),
            Self::Fed => language.pick("Lecker!", "Yummy!", "真好吃！"),
            Self::Climbed => language.pick("Ganz schön hoch!", "Pretty high up!", "好高呀！"),
            Self::Caught => language.pick("Beim Angeln", "Fishing", "钓鱼中"),
            Self::Danced => language.pick("Tanzen!", "Dancing!", "跳舞！"),
            Self::Handstand => language.pick("Kopfüber", "Upside down", "倒立"),
            Self::Ball => language.pick("Beim Ballspielen", "Playing ball", "玩球"),
            Self::Visit => language.pick("Besuch!", "A visitor!", "有客人！"),
            Self::Dressed => language.pick("Neu angezogen", "Dressed up", "新装扮"),
            Self::Birthday => language.pick("Dein Geburtstag", "Your birthday", "你的生日"),
            _ => language.pick("Ich", "Me", "我"),
        }
    }

    /// "played", for a day on which they did it.
    const fn did(self, language: UiLanguage) -> Option<&'static str> {
        Some(match self {
            Self::Talked => language.pick("geredet", "talked", "聊了天"),
            Self::Petted => language.pick("gekuschelt", "cuddled", "亲近了一会儿"),
            Self::Played => language.pick("gespielt", "played", "玩了游戏"),
            Self::Hid => language.pick("Verstecken gespielt", "played hide and seek", "捉了迷藏"),
            Self::Ball => language.pick("Ball gespielt", "played ball", "玩了球"),
            Self::Danced => language.pick("getanzt", "danced", "跳了舞"),
            Self::Caught => language.pick("geangelt", "went fishing", "钓了鱼"),
            Self::Fed => language.pick("genascht", "had a snack", "吃了点心"),
            Self::Worked => language.pick("zusammen gearbeitet", "worked together", "一起工作"),
            Self::Task => language.pick("Aufgaben geschafft", "got tasks done", "完成了任务"),
            Self::Handstand => language.pick("geturnt", "did gymnastics", "做了体操"),
            Self::Climbed => language.pick("geklettert", "climbed around", "爬上爬下"),
            _ => return None,
        })
    }

    const fn when_read(self) -> Topic {
        match self {
            Self::Played | Self::Hid | Self::Won | Self::Ball => Topic::ReadPlayed,
            Self::Danced => Topic::ReadDanced,
            Self::Caught => Topic::ReadCaught,
            Self::Visit => Topic::ReadVisit,
            Self::Fed => Topic::ReadFed,
            Self::Talked | Self::Petted => Topic::ReadTalked,
            Self::Worked | Self::Task => Topic::ReadWorked,
            Self::Handstand | Self::Climbed | Self::Wish => Topic::ReadProud,
            Self::Dressed => Topic::ReadDressed,
            Self::Met | Self::Name | Self::Birthday | Self::Friends | Self::BestFriends => {
                Topic::ReadFriends
            }
        }
    }
}

/// Face and gesture while it says something about a page.
const fn shows(topic: Topic) -> (Expression, Gesture) {
    match topic {
        // It is a little shy about it.
        Topic::ReadOpens => (Expression::Blush, Gesture::PokeFingers),
        Topic::ReadPlayed => (Expression::Happy, Gesture::Cheer),
        Topic::ReadDanced | Topic::ReadMonth => (Expression::Happy, Gesture::Clap),
        Topic::ReadCaught => (Expression::Sparkle, Gesture::RaiseArms),
        Topic::ReadVisit => (Expression::Happy, Gesture::Wave),
        Topic::ReadWorked => (Expression::Happy, Gesture::ThumbsUp),
        Topic::ReadProud => (Expression::Sparkle, Gesture::Victory),
        Topic::ReadDressed => (Expression::Happy, Gesture::BrushHair),
        Topic::ReadFirst => (Expression::Blush, Gesture::TouchCheeks),
        Topic::ReadFriends => (Expression::Blush, Gesture::Heart),
        Topic::ReadTalked => (Expression::Relaxed, Gesture::Nuzzle),
        Topic::ReadFed => (Expression::Happy, Gesture::Nod),
        _ => (Expression::Relaxed, Gesture::TiltHeadLeft),
    }
}

const fn month_name(month: i8, language: UiLanguage) -> &'static str {
    match month {
        1 => language.pick("Januar", "January", "1月"),
        2 => language.pick("Februar", "February", "2月"),
        3 => language.pick("März", "March", "3月"),
        4 => language.pick("April", "April", "4月"),
        5 => language.pick("Mai", "May", "5月"),
        6 => language.pick("Juni", "June", "6月"),
        7 => language.pick("Juli", "July", "7月"),
        8 => language.pick("August", "August", "8月"),
        9 => language.pick("September", "September", "9月"),
        10 => language.pick("Oktober", "October", "10月"),
        11 => language.pick("November", "November", "11月"),
        _ => language.pick("Dezember", "December", "12月"),
    }
}

/// "Donnerstag, 31. Dezember 2026".
fn long_day(day: Date, language: UiLanguage) -> String {
    let (weekday, month) = (
        weekday_name(day.weekday(), language),
        month_name(day.month(), language),
    );
    let (year, day) = (day.year(), day.day());
    match language {
        UiLanguage::De => format!("{weekday}, {day}. {month} {year}"),
        UiLanguage::En => format!("{weekday}, {month} {day}, {year}"),
        UiLanguage::Zh => format!("{year}年{month}{day}日 {weekday}"),
    }
}

/// The first sentence, not too long.
fn beginning(text: &str) -> String {
    let end = text
        .char_indices()
        .find(|(_, c)| ".!?。！？".contains(*c))
        .map_or(text.len(), |(at, c)| at + c.len_utf8());
    let sentence = text[..end].trim();
    if sentence.chars().count() <= QUOTED {
        return sentence.to_owned();
    }
    let cut: String = sentence.chars().take(QUOTED).collect();
    format!("{} …", cut.trim_end())
}

/// Everything in the diary, newest first. The page about a month comes after
/// its last day, once `today` is in another month.
#[must_use]
pub fn entries(state: &CompanionState, today: Date, language: UiLanguage) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut month: Vec<&JournalPage> = Vec::new();
    let mut pages = state.journal.pages().peekable();
    while let Some(page) = pages.next() {
        month.push(page);
        let next = pages.peek().map(|next| next.day.first_of_month());
        if next == Some(page.day.first_of_month()) {
            continue;
        }
        // All pages of that month.
        if page.day.first_of_month() < today.first_of_month() {
            entries.extend(looks_back(state, &month, language));
        }
        entries.extend(month.drain(..).map(|page| Entry {
            id: page.day.to_string(),
            title: long_day(page.day, language),
            text: page.text.clone(),
            looks_back: false,
            doodles: doodles(state.journal.moments_of(page).into_iter()),
            days: (page.day, page.day),
        }));
    }
    entries
}

fn doodles(moments: impl Iterator<Item = First>) -> Vec<Doodle> {
    let mut all: Vec<Doodle> = Vec::new();
    for doodle in moments.map(First::doodle) {
        if !all.contains(&doodle) {
            all.push(doodle);
        }
    }
    all.truncate(DOODLES);
    all
}

/// `pages`: all of one month, newest first.
fn looks_back(
    state: &CompanionState,
    pages: &[&JournalPage],
    language: UiLanguage,
) -> Option<Entry> {
    if pages.len() < PAGES_OF_A_MONTH {
        return None;
    }
    let first = pages.last()?.day.first_of_month();
    let last = first.last_of_month();
    let mut days: BTreeMap<First, usize> = BTreeMap::new();
    for page in pages {
        for what in state.journal.moments_of(page) {
            *days.entry(what).or_default() += 1;
        }
    }
    let mut often: Vec<(First, usize)> = days.iter().map(|(what, n)| (*what, *n)).collect();
    often.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let count = pages.len();
    let mut parts = vec![match language {
        UiLanguage::De => format!("An {count} Tagen habe ich etwas aufgeschrieben."),
        UiLanguage::En => format!("I wrote something down on {count} days."),
        UiLanguage::Zh => format!("这个月我写了{count}天日记。"),
    }];
    let did: Vec<(&str, usize)> = (often.iter())
        .filter_map(|(what, n)| Some((what.did(language)?, *n)))
        .take(COUNTED)
        .collect();
    if let Some(((what, n), more)) = did.split_first() {
        let is_one = *n == 1;
        let mut line = match language {
            UiLanguage::De if is_one => format!("An einem Tag haben wir {what}"),
            UiLanguage::De => format!("An {n} davon haben wir {what}"),
            UiLanguage::En if is_one => format!("On one day we {what}"),
            UiLanguage::En => format!("On {n} of them we {what}"),
            UiLanguage::Zh => format!("其中{n}天我们{what}"),
        };
        for (what, n) in more {
            line += &match language {
                UiLanguage::De if *n == 1 => format!(", an einem {what}"),
                UiLanguage::De => format!(", an {n} {what}"),
                UiLanguage::En if *n == 1 => format!(", on one we {what}"),
                UiLanguage::En => format!(", on {n} we {what}"),
                UiLanguage::Zh => format!("，{n}天{what}"),
            };
        }
        parts.push(line + language.pick(".", ".", "。"));
    }
    match (days.get(&First::Visit), language) {
        (Some(1), UiLanguage::De) => parts.push("Einmal hatte ich Besuch.".to_owned()),
        (Some(1), UiLanguage::En) => parts.push("Once I had a visitor.".to_owned()),
        (Some(n), UiLanguage::De) => parts.push(format!("An {n} Tagen hatte ich Besuch.")),
        (Some(n), UiLanguage::En) => parts.push(format!("I had visitors on {n} days.")),
        (Some(n), UiLanguage::Zh) => parts.push(format!("有{n}天来了客人。")),
        (None, _) => {}
    }
    let new: Vec<&str> = First::ALL
        .into_iter()
        .filter(|what| (state.album.day(*what)).is_some_and(|day| (first..=last).contains(&day)))
        .map(|what| what.title(language))
        .take(NAMED)
        .collect();
    if !new.is_empty() {
        let list = new.join(language.pick(", ", ", ", "、"));
        parts.push(match language {
            UiLanguage::De => format!("Das gab es noch nie: {list}."),
            UiLanguage::En => format!("New for us: {list}."),
            UiLanguage::Zh => format!("第一次发生的事：{list}。"),
        });
    }
    // The earliest of those with the most in it.
    let fullest = pages
        .iter()
        .max_by_key(|page| state.journal.moments_of(page).len())?;
    let (day, words) = (fullest.day.day(), beginning(&fullest.text));
    parts.push(match language {
        UiLanguage::De => format!("Am meisten los war am {day}.: „{words}“"),
        UiLanguage::En => format!("The fullest day was the {}: “{words}”", ordinal(day)),
        UiLanguage::Zh => format!("最热闹的是{day}日：“{words}”"),
    });
    let month = month_name(first.month(), language);
    let year = first.year();
    Some(Entry {
        id: first.strftime("%Y-%m").to_string(),
        title: match language {
            UiLanguage::De => format!("Rückblick: {month} {year}"),
            UiLanguage::En => format!("Looking back: {month} {year}"),
            UiLanguage::Zh => format!("回顾：{year}年{month}"),
        },
        text: parts.join(language.pick(" ", " ", "")),
        looks_back: true,
        doodles: doodles(often.iter().map(|(what, _)| *what)),
        days: (first, last),
    })
}

fn ordinal(day: i8) -> String {
    let ending = match (day % 10, day) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{day}{ending}")
}

impl Companion {
    /// What happened and deserves a picture for the diary since the last call.
    pub fn take_snapshots(&mut self) -> Vec<(Date, First)> {
        std::mem::take(&mut self.snapshots.wanted)
    }

    /// Whether a picture of `what` should be taken now, for a moment that only
    /// the caller knows.
    pub fn deserves_picture(&mut self, now: Now, what: First) -> bool {
        self.snapshots.takes(what, now.day)
    }

    pub(super) fn wants_picture(&mut self, what: First, day: Date) {
        if what.photo_after_ms().is_some() && self.snapshots.takes(what, day) {
            self.snapshots.wanted.push((day, what));
        }
    }

    /// The user opens the diary (`None`) or stays on the page with this id. It
    /// says something, but not to the same page twice.
    pub fn reads_diary(&mut self, now: Now, id: Option<&str>) -> Option<Reaction> {
        let topic = if let Some(id) = id {
            let is_soon = (self.reading.said_ms)
                .is_some_and(|at| (0..REMARKS_EVERY_MS).contains(&(now.ms - at)));
            if is_soon || self.reading.seen.contains(id) {
                return None;
            }
            let topic = self.about_page(id)?;
            self.reading.seen.insert(id.to_owned());
            topic
        } else {
            self.reading.seen.clear();
            let is_again = (self.reading.opened_ms)
                .replace(now.ms)
                .is_some_and(|at| (0..OPENS_AGAIN_MS).contains(&(now.ms - at)));
            if is_again {
                return None;
            }
            Topic::ReadOpens
        };
        self.reading.said_ms = Some(now.ms);
        let (face, gesture) = shows(topic);
        Some(Reaction {
            face: Some((face, 3500)),
            gesture: Some(gesture),
            line: Some(self.words(topic)),
            ..Reaction::default()
        })
    }

    fn about_page(&self, id: &str) -> Option<Topic> {
        let journal = &self.state.journal;
        let Ok(day) = id.parse::<Date>() else {
            let is_there = journal
                .pages()
                .any(|page| page.day.strftime("%Y-%m").to_string() == id);
            return is_there.then_some(Topic::ReadMonth);
        };
        let page = journal.pages().find(|page| page.day == day)?;
        let moments = journal.moments_of(page);
        let Some(best) = moments.first() else {
            return Some(Topic::ReadPage);
        };
        let topic = best.when_read();
        let is_first = moments
            .iter()
            .any(|what| self.state.album.day(*what) == Some(day));
        Some(match topic {
            Topic::ReadFriends => topic,
            _ if is_first => Topic::ReadFirst,
            _ => topic,
        })
    }

    /// Tells once that there is a new page about the last month.
    pub fn take_month(&mut self, now: Now) -> Option<Reaction> {
        let this = now.day.first_of_month();
        let before = self.state.looked_back.replace(this);
        if before == Some(this) {
            return None;
        }
        self.dirty = true;
        // Nobody asks for the months before it could look back at all.
        let last = this.yesterday().ok()?.first_of_month();
        let pages = (self.state.journal.pages())
            .filter(|page| page.day.first_of_month() == last)
            .count();
        if pages < PAGES_OF_A_MONTH {
            return None;
        }
        Some(Reaction {
            face: Some((Expression::Happy, 3500)),
            line: Some(self.words(Topic::MonthWritten)),
            ..Reaction::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::needs::Temperament;
    use super::*;
    use crate::dates::moment;

    fn at(month: u32, day: u32) -> Now {
        Now::at(&moment(month, day, 20, 0))
    }

    fn with_pages() -> Companion {
        let mut c = Companion::new(
            CompanionState::default(),
            Temperament::Curious,
            7,
            at(11, 20),
        );
        for (day, what) in [
            (21, vec![First::Ball, First::Talked]),
            (22, vec![First::Talked, First::Danced, First::Visit]),
            (24, vec![First::Talked]),
        ] {
            for what in what {
                c.first(at(11, day), what);
            }
            c.write_page(at(11, day).day, &format!("Tag {day}! Mehr."));
        }
        c.first(at(12, 2), First::Fed);
        c.write_page(at(12, 2).day, "Neu.");
        c
    }

    #[test]
    fn looks_back_on_a_month_that_is_over() {
        let c = with_pages();
        let all = entries(c.state(), at(12, 3).day, UiLanguage::De);
        let ids: Vec<&str> = all.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "2026-12-02",
                "2026-11",
                "2026-11-24",
                "2026-11-22",
                "2026-11-21"
            ]
        );
        assert_eq!(all[0].title, "Mittwoch, 2. Dezember 2026");
        assert_eq!(all[0].doodles, [Doodle::Cake]);
        let month = &all[1];
        assert!(month.looks_back);
        assert_eq!(
            month.text,
            "An 3 Tagen habe ich etwas aufgeschrieben. An 3 davon haben wir geredet, an einem \
             getanzt, an einem Ball gespielt. Einmal hatte ich Besuch. Das gab es noch nie: Das \
             erste Gespräch, Zu deiner Musik getanzt, Zum ersten Mal Ball gespielt, Der erste \
             Besuch. Am meisten los war am 22.: „Tag 22!“"
        );
        let during = entries(c.state(), at(11, 30).day, UiLanguage::En);
        assert!(during.iter().all(|entry| !entry.looks_back));
    }

    #[test]
    fn a_page_that_is_torn_out_is_missing_in_the_month() {
        let mut c = with_pages();
        assert!(c.tear_out(at(11, 22).day));
        let all = entries(c.state(), at(12, 3).day, UiLanguage::De);
        assert!(all.iter().all(|entry| !entry.looks_back), "too little left");
    }

    #[test]
    fn says_something_to_each_page_once() {
        let mut c = with_pages();
        let mut now = at(12, 3);
        assert!(c.reads_diary(now, None).is_some());
        assert_eq!(c.reads_diary(now, Some("2026-11-22")), None, "in between");
        now.ms += 9_000;
        assert!(c.reads_diary(now, Some("2026-11-22")).is_some());
        now.ms += 9_000;
        assert_eq!(c.reads_diary(now, Some("2026-11-22")), None);
        assert_eq!(c.reads_diary(now, Some("2026-11-23")), None, "no page");
        assert!(c.reads_diary(now, Some("2026-11")).is_some());
        now.ms += 9_000;
        assert_eq!(c.reads_diary(now, None), None, "it has greeted already");
        assert!(c.reads_diary(now, Some("2026-11-22")).is_some());
    }

    #[test]
    fn tells_of_a_new_month_once() {
        let mut c = with_pages();
        assert!(c.take_month(at(12, 3)).is_some());
        assert_eq!(c.take_month(at(12, 4)), None);
        assert_eq!(c.take_month(at(12, 30)), None);
        let state = CompanionState::default();
        let mut new = Companion::new(state, Temperament::Curious, 7, at(12, 3));
        assert_eq!(new.take_month(at(12, 3)), None);
    }

    #[test]
    fn takes_a_few_different_pictures_a_day() {
        let mut c = with_pages();
        c.take_snapshots();
        let now = at(12, 5);
        for what in [
            First::Danced,
            First::Danced,
            First::Talked,
            First::Handstand,
            First::Visit,
        ] {
            c.first(now, what);
        }
        // The first handstand has its picture in the album.
        let taken = c.take_snapshots();
        assert_eq!(taken, [(now.day, First::Danced), (now.day, First::Visit)]);
        assert!(!c.deserves_picture(now, First::Caught));
    }
}
