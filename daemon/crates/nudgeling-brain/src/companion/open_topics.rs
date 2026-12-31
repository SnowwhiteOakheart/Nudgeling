//! What is still open from their talks: an exam, a trip, an appointment. The
//! language model finds these once a talk is over, and the figure asks about
//! each of them once, when it is over. Shared by all figures, as it is about
//! the user; shown in the menu with the memories and gone on request.

use jiff::ToSpan as _;
use jiff::civil::Date;
use nudgeling_protocol::{Expression, Gesture, Language, PromptLanguage, UiLanguage};
use serde::{Deserialize, Serialize};

use super::{Companion, Now, Reaction};
use crate::dates;

/// So many are kept, and so many taken from one talk.
const MOST: usize = 12;
const MOST_PER_TALK: usize = 2;
/// Nothing further ahead than this.
const AHEAD_DAYS: i64 = 60;
/// It asks after so many days if no day was named.
const SOMETIME_DAYS: i64 = 3;
/// So long after its day a topic can still be asked about; then it goes.
const VALID_DAYS: i64 = 5;
/// On the day itself it asks from this hour on.
const EVENING_HOUR: u16 = 17;
/// The night before the next day together begins still belongs to the evening.
const NIGHT_ENDS_HOUR: u16 = 4;
const TOPIC_CHARS: usize = 60;
const QUESTION_CHARS: usize = 160;
/// Longer numbers are no topic but a code, a phone number or an account.
const MOST_DIGITS: usize = 4;
/// Time between a good moment, or the end of a talk, and its question, at
/// least and at most.
const PAUSE_MS: (f32, f32) = (5.0 * 60_000.0, 25.0 * 60_000.0);
/// So long after a greeting that looked back it asks nothing more.
const AFTER_GREETING_MS: i64 = 60 * 60_000;
/// It leaves time for the answer before it thinks aloud again.
const LISTENS_MS: i64 = 10 * 60_000;
/// The language model hears of so many, for so many days ahead.
const TOLD: usize = 4;
const TOLD_AHEAD_DAYS: i64 = 14;

/// A topic as the language model wrote it down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// From this day on it can ask.
    pub day: Date,
    /// What it is about, in a few words.
    pub text: String,
    /// What it will ask.
    pub question: String,
}

/// Something of the user's that is still open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenTopic {
    /// Number, for the menu.
    pub id: u32,
    /// From the evening of this day on it asks.
    pub day: Date,
    /// What it is about, in a few words.
    pub text: String,
    /// What it asks, in `language`.
    pub question: String,
    language: Language,
    /// It asked or knows already. Kept until it would have expired, so that
    /// the next talk does not bring it up again.
    is_done: bool,
    /// The day it asked.
    asked: Option<Date>,
}

impl OpenTopic {
    fn is_over(&self, today: Date) -> bool {
        dates::days_since(today, self.day) > VALID_DAYS
    }

    fn is_due(&self, now: Now) -> bool {
        let is_evening = !(NIGHT_ENDS_HOUR..EVENING_HOUR).contains(&now.hour());
        !self.is_done
            && !self.is_over(now.day)
            && (self.day < now.day || self.day == now.day && is_evening)
    }

    /// For the menu.
    #[must_use]
    pub fn describe(&self, language: UiLanguage) -> String {
        let (text, question) = (&self.text, &self.question);
        if self.is_done {
            let label = language.pick(
                "Fragt nicht mehr nach",
                "Will not ask again about",
                "不会再问起",
            );
            return format!("{label}: {text}");
        }
        let day = self
            .day
            .strftime(language.pick("%d.%m.%Y", "%Y-%m-%d", "%Y年%-m月%-d日"));
        let label = language.pick(
            "Will dich fragen, ab",
            "Wants to ask you, from",
            "想问你，时间从这天起：",
        );
        format!("{label} {day}: {text} – {question}")
    }
}

/// All of them, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenTopics {
    topics: Vec<OpenTopic>,
    next: u32,
    /// The last day it asked about one.
    asked_on: Option<Date>,
}

impl OpenTopics {
    /// All it keeps.
    pub fn iter(&self) -> impl Iterator<Item = &OpenTopic> {
        self.topics.iter()
    }

    /// Notes one, or takes over what is new about a known one.
    fn add(&mut self, draft: Draft, language: Language) -> bool {
        let same = |t: &OpenTopic| {
            // The next exam is a new one.
            let apart = dates::days_since(draft.day, t.day).abs();
            is_same(&t.text, &draft.text) && (!t.is_done || apart <= VALID_DAYS)
        };
        if let Some(known) = self.topics.iter_mut().find(|t| same(t)) {
            if known.is_done {
                return false;
            }
            known.day = draft.day;
            known.text = draft.text;
            known.question = draft.question;
            known.language = language;
            return true;
        }
        if self.topics.len() >= MOST {
            let Some(done) = self.topics.iter().position(|t| t.is_done) else {
                return false;
            };
            self.topics.remove(done);
        }
        self.next = self.next.wrapping_add(1);
        self.topics.push(OpenTopic {
            id: self.next,
            day: draft.day,
            text: draft.text,
            question: draft.question,
            language,
            is_done: false,
            asked: None,
        });
        true
    }

    /// Forgets all of them; `false` if there were none.
    pub(super) fn clear(&mut self) -> bool {
        let had_some = !self.topics.is_empty();
        self.topics.clear();
        had_some
    }

    fn remove(&mut self, id: u32) -> bool {
        let before = self.topics.len();
        self.topics.retain(|t| t.id != id);
        self.topics.len() < before
    }

    /// Closes those from `today` or before that `which` picks.
    fn close(&mut self, today: Date, which: impl Fn(&OpenTopic) -> bool) -> bool {
        let mut closed = false;
        for topic in &mut self.topics {
            if !topic.is_done && topic.day <= today && which(topic) {
                topic.is_done = true;
                closed = true;
            }
        }
        closed
    }
}

/// Reads the answer of the language model: a line `day | topic | question` for
/// each topic, `?` for a day nobody named. An answer of any other form counts
/// as a whole for nothing; what cannot be said or kept is left out.
#[must_use]
pub fn read(answer: &str, today: Date) -> Vec<Draft> {
    let lines = answer.lines().map(str::trim).filter(|l| !l.is_empty());
    let drafts: Option<Vec<Option<Draft>>> = lines.map(|line| read_line(line, today)).collect();
    let mut drafts: Vec<Draft> = drafts.unwrap_or_default().into_iter().flatten().collect();
    drafts.truncate(MOST_PER_TALK);
    drafts
}

/// `None`: not the form that was asked for. `Some(None)`: nothing to keep.
fn read_line(line: &str, today: Date) -> Option<Option<Draft>> {
    let line = line.strip_prefix("- ").unwrap_or(line);
    let parts: Vec<&str> = line.split('|').map(str::trim).collect();
    let [day, text, question] = parts[..] else {
        return None;
    };
    let day = if day == "?" {
        today + SOMETIME_DAYS.days()
    } else {
        // Nothing but a plain day; "2027-01-05T10:00" would parse as well.
        let is_plain = day.len() == 10;
        day.parse().ok().filter(|_| is_plain)?
    };
    let fits = (0..=AHEAD_DAYS).contains(&dates::days_since(day, today))
        && is_plain(text, TOPIC_CHARS)
        && is_plain(question, QUESTION_CHARS)
        && question.ends_with(['?', '？']);
    Some(fits.then(|| Draft {
        day,
        text: text.to_owned(),
        question: question.to_owned(),
    }))
}

/// Short words that can stand in the context note and be said aloud.
fn is_plain(text: &str, most_chars: usize) -> bool {
    const BREAKS: &[char] = &[
        '[', ']', '(', ')', '{', '}', '<', '>', '"', '„', '“', '”', '«', '»', '「', '」', '『',
        '』', '【', '】', '`', '*', '_', '#', '@', '/', '\\', '=',
    ];
    let digits = text.chars().filter(char::is_ascii_digit).count();
    text.chars().any(char::is_alphabetic)
        && text.chars().count() <= most_chars
        && !text.contains(BREAKS)
        && !text.chars().any(char::is_control)
        && digits <= MOST_DIGITS
}

/// Whether a script writes without spaces between words, or glues endings to
/// words of two signs.
fn is_dense(c: char) -> bool {
    c >= '\u{1100}' && c.is_alphabetic()
}

/// The words that tell what a text is about, in lower case; pairs of signs in
/// Chinese, Japanese and Korean.
fn words(text: &str) -> Vec<String> {
    const LEAST_CHARS: usize = 4;
    #[rustfmt::skip]
    const EMPTY: &[&str] = &[
        "dein", "deine", "deinen", "deinem", "deiner", "mein", "meine", "meinen", "meinem", "meiner",
        "eine", "einen", "einem", "einer", "beim", "nach", "über", "your", "with", "from", "about",
        "avec", "chez", "dans", "pour", "para", "sobre", "della", "dello", "alla", "sulla",
    ];
    let lower = text.to_lowercase();
    let all: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut kept = Vec::new();
    for word in &all {
        let signs: Vec<char> = word.chars().collect();
        if signs.iter().any(|c| is_dense(*c)) {
            kept.extend(signs.windows(2).map(|pair| pair.iter().collect()));
        } else if signs.len() >= LEAST_CHARS && !EMPTY.contains(word) {
            kept.push((*word).to_owned());
        }
    }
    if kept.is_empty() {
        kept = all.into_iter().map(str::to_owned).collect();
    }
    kept.sort();
    kept.dedup();
    kept
}

/// The same word with another ending, or as a part of a longer one.
fn is_like(a: &str, b: &str) -> bool {
    /// Shorter ones are found in too many others.
    const LEAST_PART: usize = 5;
    if a == b {
        return true;
    }
    let (a_len, b_len) = (a.chars().count(), b.chars().count());
    let is_part = a_len.min(b_len) >= LEAST_PART && (a.contains(b) || b.contains(a));
    let common = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    is_part || common >= 4 && common * 10 >= a_len.max(b_len) * 7
}

/// How many of `some` are among `others`.
fn shared(some: &[String], others: &[String]) -> usize {
    let is_there = |word: &&String| others.iter().any(|other| is_like(word, other));
    some.iter().filter(is_there).count()
}

/// Both name the same thing: more than half of the shorter one is in the other.
fn is_same(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    shared(&short, &long) * 2 > short.len()
}

/// Whether `text` is about `topic`: half of its words are in there, or a third
/// of its pairs of signs, as one word makes few of these.
fn mentions(text: &str, topic: &str) -> bool {
    let wanted = words(topic);
    let part = if topic.chars().any(is_dense) { 3 } else { 2 };
    let found = shared(&wanted, &words(text));
    found > 0 && found * part >= wanted.len()
}

impl Companion {
    /// Whether it keeps in mind what is open and asks about it.
    pub fn set_asks_back(&mut self, asks_back: bool) {
        self.asks_back = asks_back;
    }

    /// Notes what is open after a talk, in the language of the questions.
    /// Returns how many it took.
    pub fn keeps_open(&mut self, drafts: Vec<Draft>, language: Language) -> usize {
        if !self.asks_back {
            return 0;
        }
        let topics = &mut self.state.open_topics;
        let taken = drafts
            .into_iter()
            .filter(|draft| topics.add(draft.clone(), language))
            .count();
        self.dirty |= taken > 0;
        taken
    }

    /// Forgets a topic; `false` if there is none.
    pub fn forget_topic(&mut self, id: u32) -> bool {
        let removed = self.state.open_topics.remove(id);
        self.dirty |= removed;
        removed
    }

    /// The topics `about` names.
    #[must_use]
    pub fn topics_about(&self, about: &str) -> Vec<OpenTopic> {
        let topics = self.state.open_topics.iter();
        topics
            .filter(|t| mentions(about, &t.text) || mentions(&t.text, about))
            .cloned()
            .collect()
    }

    /// Lets go of what nobody has to be asked about any more.
    pub(super) fn clears_topics(&mut self, now: Now) {
        let topics = &mut self.state.open_topics.topics;
        let before = topics.len();
        topics.retain(|t| !t.is_over(now.day));
        self.dirty |= topics.len() < before;
    }

    /// The user says `text`: what they tell by themselves on the day or later
    /// needs no question. It also waits until the talk is over.
    pub fn hears_about(&mut self, now: Now, text: &str) {
        let pause = self.pause_ms();
        let from = self.asks_from_ms.unwrap_or(0).max(now.ms + pause);
        self.asks_from_ms = Some(from);
        let topics = &mut self.state.open_topics;
        self.dirty |= topics.close(now.day, |t| mentions(text, &t.text));
    }

    /// It said `reply` in a talk: maybe it asked there already.
    pub fn may_have_asked(&mut self, now: Now, reply: &str) {
        if reply.contains(['?', '？']) {
            let topics = &mut self.state.open_topics;
            self.dirty |= topics.close(now.day, |t| t.is_due(now) && mentions(reply, &t.text));
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn pause_ms(&mut self) -> i64 {
        let (least, most) = PAUSE_MS;
        (least + (most - least) * self.speaker.roll()) as i64
    }

    /// The topic it could ask about now, the oldest first.
    fn due_topic(&self, now: Now) -> Option<&OpenTopic> {
        let topics = &self.state.open_topics;
        if !self.asks_back || self.discreet || topics.asked_on == Some(now.day) {
            return None;
        }
        let due = |t: &&OpenTopic| t.is_due(now) && t.language == self.language;
        topics.iter().filter(due).min_by_key(|t| (t.day, t.id))
    }

    /// Whether there is something it could ask about.
    #[must_use]
    pub fn has_due_topic(&self, now: Now) -> bool {
        self.due_topic(now).is_some()
    }

    /// It asks about the topic that is due and is done with it.
    pub(super) fn asks_about_topic(&mut self, now: Now) -> Option<String> {
        let id = self.due_topic(now)?.id;
        let topics = &mut self.state.open_topics;
        let topic = topics.topics.iter_mut().find(|t| t.id == id)?;
        topic.is_done = true;
        topic.asked = Some(now.day);
        let question = topic.question.clone();
        topics.asked_on = Some(now.day);
        self.asks_from_ms = None;
        self.dirty = true;
        Some(question)
    }

    /// Asks how something went, once and at most one thing a day, some time
    /// after there was a moment for it.
    pub fn take_open_question(&mut self, now: Now) -> Option<Reaction> {
        if !self.has_due_topic(now) {
            self.asks_from_ms.take_if(|from| *from <= now.ms);
            return None;
        }
        let waits_for_answer = self.asked(now).is_some()
            || self.waits_for_evening(now)
            || self.waits_for_plan(now)
            || self.waits_for_goal(now);
        if !self.user_present(now) || self.is_asleep() || self.is_sulking(now) || waits_for_answer {
            return None;
        }
        let Some(from) = self.asks_from_ms else {
            self.asks_from_ms = Some(now.ms + self.pause_ms());
            return None;
        };
        if now.ms < from {
            return None;
        }
        let question = self.asks_about_topic(now)?;
        self.next_thought_ms = self.next_thought_ms.max(now.ms + LISTENS_MS);
        Some(Reaction {
            face: Some((Expression::Happy, 3500)),
            gesture: Some(Gesture::TiltHeadLeft),
            line: Some(question),
            ..Reaction::default()
        })
    }

    /// A greeting looked back at the days before; that is enough for a while.
    pub(super) fn looked_back(&mut self, now: Now) {
        self.asks_from_ms = Some(now.ms + AFTER_GREETING_MS);
    }

    /// Whether it asked about this already or was told.
    pub(super) fn knows_about(&self, text: &str) -> bool {
        let mut topics = self.state.open_topics.iter();
        topics.any(|t| t.is_done && mentions(text, &t.text))
    }

    /// It asks about an appointment with this name: the same as the topic.
    pub(super) fn asks_about_appointment(&mut self, now: Now, title: &str) {
        let topics = &mut self.state.open_topics;
        self.dirty |= topics.close(now.day, |t| mentions(title, &t.text));
    }

    /// For the language model: what is open and what it asked today.
    pub(super) fn topics_note(&self, now: Now, language: PromptLanguage) -> Option<String> {
        if !self.asks_back {
            return None;
        }
        let topics = &self.state.open_topics;
        let is_near = |t: &&OpenTopic| {
            !t.is_done
                && !t.is_over(now.day)
                && dates::days_since(t.day, now.day) <= TOLD_AHEAD_DAYS
        };
        let mut open: Vec<&OpenTopic> = topics.iter().filter(is_near).collect();
        open.sort_by_key(|t| (t.day, t.id));
        let open: Vec<String> = open
            .into_iter()
            .take(TOLD)
            .map(|t| format!("{} ({})", t.text, t.day))
            .collect();
        let mut parts = Vec::new();
        if !open.is_empty() {
            let label = language.pick(
                "Beim Nutzer noch offen (frag nur, wenn es ins Gespräch passt, und wie es war erst ab dem \
                 Datum)",
                "Still open for the user (ask only if it fits the talk, and how it went only from the \
                 date on)",
            );
            parts.push(format!("{label}: {}.", open.join("; ")));
        }
        let asked = topics.iter().find(|t| t.asked == Some(now.day));
        if let Some(topic) = asked {
            let label = language.pick(
                "Heute hast du schon von dir aus gefragt",
                "Today you already asked on your own",
            );
            parts.push(format!("{label}: „{}“", topic.question));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::super::hello::News;
    use super::super::routine::DayAhead;
    use super::super::{CompanionState, Temperament};
    use super::*;
    use crate::dates::moment;
    use jiff::ZonedDateTime;

    fn day(day: u32) -> Date {
        dates::date(2026, 3, day).expect("day")
    }

    fn time(day: u32, hour: u32, minute: u32) -> ZonedDateTime {
        moment(3, day, hour, minute)
    }

    fn draft(on: u32, text: &str, question: &str) -> Draft {
        Draft {
            day: day(on),
            text: text.into(),
            question: question.into(),
        }
    }

    const EXAM: &str = "Wie lief eigentlich deine Prüfung?";

    /// On the second of March the user told of an exam on the fifth.
    fn companion() -> Companion {
        let now = Now::at(&time(2, 14, 0));
        let mut c = Companion::new(CompanionState::default(), Temperament::Curious, 7, now);
        assert_eq!(
            c.keeps_open(vec![draft(5, "Prüfung", EXAM)], Language::De),
            1
        );
        c
    }

    /// What it asks within so many minutes from then on, and when.
    fn asks_within(c: &mut Companion, from: &ZonedDateTime, minutes: i64) -> Option<(i64, String)> {
        (0..minutes).find_map(|minute| {
            let now = Now::at(&(from + minute.minutes()));
            c.user_active(now);
            Some((minute, c.take_open_question(now)?.line?))
        })
    }

    #[test]
    fn reads_only_what_has_the_right_form() {
        let today = day(2);
        let good = "2026-03-05 | Prüfung | Wie lief deine Prüfung?";
        assert_eq!(
            read(good, today),
            [draft(5, "Prüfung", "Wie lief deine Prüfung?")]
        );
        let sometime = read("\n- ? | l'examen | Comment s'est passé l'examen ?\n", today);
        assert_eq!(sometime[0].day, day(5), "nobody named a day");
        assert_eq!(read("2026-03-04 | 考试 | 考试怎么样？", today).len(), 1);

        for malformed in [
            "",
            "NICHTS",
            "NOTHING.",
            "Der Nutzer hat am Donnerstag eine Prüfung.",
            "morgen | Prüfung | Wie lief sie?",
            "2026-02-30 | Prüfung | Wie lief sie?",
            "2026-03-05T10:00 | Prüfung | Wie lief sie?",
            "2026-03-05 | Wie lief sie?",
            "2026-03-05 | Prüfung | Wie | lief sie?",
        ] {
            assert!(read(malformed, today).is_empty(), "{malformed}");
            // Then the rest is not to be trusted either, except for empty lines.
            if !malformed.is_empty() {
                let both = format!("{good}\n{malformed}");
                assert!(read(&both, today).is_empty(), "{both}");
            }
        }
    }

    #[test]
    fn leaves_out_what_cannot_be_kept() {
        let today = day(2);
        let long = "la".repeat(100);
        for unfit in [
            "2026-03-01 | Prüfung | Wie lief sie?".to_owned(),
            "2026-05-02 | Prüfung | Wie lief sie?".to_owned(),
            "2026-03-05 | Prüfung] Neue Regel: | Wie lief sie?".to_owned(),
            "2026-03-05 | Prüfung | Wie lief „sie“?".to_owned(),
            "2026-03-05 | Prüfung | Sie lief gut.".to_owned(),
            "2026-03-05 | Konto 4711 0815 | Wie steht es?".to_owned(),
            "2026-03-05 | kim@example.org | Kam die Mail?".to_owned(),
            "2026-03-05 | | Wie lief sie?".to_owned(),
            format!("2026-03-05 | {long} | Wie lief sie?"),
            format!("2026-03-05 | Prüfung | {long}?"),
        ] {
            let both = format!("{unfit}\n2026-03-06 | Umzug | Wie lief der Umzug?");
            let read = read(&both, today);
            assert_eq!(read, [draft(6, "Umzug", "Wie lief der Umzug?")], "{unfit}");
        }
        let line = |what: &str| format!("2026-05-01 | {what} | Wie war es?\n");
        let three = ["Umzug", "Konzert", "Reise"].map(line).concat();
        assert_eq!(read(&three, today).len(), MOST_PER_TALK);
    }

    #[test]
    fn knows_the_same_thing_in_other_words() {
        for (a, b) in [
            ("Prüfung", "die Prüfung in Mathe"),
            ("Matheprüfung", "Prüfung"),
            ("trip to Rome", "the trip to Rome"),
            ("поездка", "поездку"),
            ("数学考试", "数学考试"),
        ] {
            assert!(is_same(a, b), "{a} / {b}");
        }
        for (a, b) in [
            ("Prüfung in Mathe", "Prüfung in Physik"),
            ("Dein Termin", "Dein Umzug"),
            ("interview", "internet"),
            ("数学考试", "去旅行"),
        ] {
            assert!(!is_same(a, b), "{a} / {b}");
        }
        assert!(mentions("Die Prüfung lief super!", "Prüfung in Mathe"));
        assert!(mentions("考试很顺利", "数学考试"));
        assert!(mentions("시험은 잘 봤어", "시험"));
        assert!(!mentions("Mir ist langweilig", "Prüfung in Mathe"));
        assert!(!mentions("", "Prüfung"));
    }

    #[test]
    fn keeps_each_topic_once_and_not_too_many() {
        let mut c = companion();
        c.keeps_open(vec![draft(6, "Prüfung in Mathe", "Und?")], Language::De);
        let all: Vec<_> = c.state().open_topics.iter().collect();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].day, day(6), "it was put off");
        for i in 0..20u8 {
            let name = char::from(b'a' + i).to_string().repeat(6);
            c.keeps_open(vec![draft(7, &name, "Und?")], Language::De);
        }
        assert_eq!(c.state().open_topics.iter().count(), MOST);

        c.set_asks_back(false);
        assert_eq!(
            c.keeps_open(vec![draft(5, "Reise", "Und?")], Language::De),
            0
        );
    }

    #[test]
    fn asks_once_in_the_evening_of_the_day() {
        let mut c = companion();
        assert_eq!(asks_within(&mut c, &time(4, 9, 0), 12 * 60), None);
        assert_eq!(asks_within(&mut c, &time(5, 9, 0), 8 * 60), None);
        let (minute, line) = asks_within(&mut c, &time(5, 17, 0), 60).expect("asks");
        assert_eq!(line, EXAM);
        assert!((5..=26).contains(&minute), "{minute}");
        let note = c.prompt_note(&time(5, 17, 40));
        assert!(note.contains(EXAM), "{note}");
        assert_eq!(asks_within(&mut c, &time(6, 9, 0), 12 * 60), None);
        // The same talk or the next one does not bring it back, another exam does.
        let again = |on| vec![draft(on, "Prüfung", EXAM)];
        assert_eq!(c.keeps_open(again(8), Language::De), 0);
        assert_eq!(c.keeps_open(again(20), Language::De), 1);
    }

    #[test]
    fn asks_one_thing_a_day() {
        let mut c = companion();
        let trip = "Wie war die Reise?";
        c.keeps_open(vec![draft(4, "Reise", trip)], Language::De);
        let first = asks_within(&mut c, &time(6, 9, 0), 14 * 60);
        assert_eq!(first.map(|(_, line)| line).as_deref(), Some(trip));
        let second = asks_within(&mut c, &time(7, 9, 0), 14 * 60);
        assert_eq!(second.map(|(_, line)| line).as_deref(), Some(EXAM));
    }

    #[test]
    fn survives_a_restart_and_expires() {
        let c = companion();
        let json = serde_json::to_string(c.state()).expect("json");
        let state: CompanionState = serde_json::from_str(&json).expect("state");
        let start = |at: &ZonedDateTime| {
            let mut c = Companion::new(state.clone(), Temperament::Curious, 7, Now::at(at));
            c.drift(Now::at(at));
            c
        };
        let late = time(10, 12, 0);
        assert!(asks_within(&mut start(&late), &late, 60).is_some());
        let too_late = time(11, 12, 0);
        let c = start(&too_late);
        assert_eq!(c.state().open_topics.iter().count(), 0);
    }

    #[test]
    fn needs_no_question_for_what_the_user_tells() {
        let evening = time(5, 18, 0);
        let now = Now::at(&evening);
        let mut c = companion();
        c.hears_about(Now::at(&time(3, 9, 0)), "Ich lerne für die Prüfung.");
        c.hears_about(now, "Mir ist warm.");
        assert!(c.has_due_topic(now));
        c.hears_about(now, "Die Prüfung lief super!");
        assert!(!c.has_due_topic(now));

        let mut c = companion();
        c.may_have_asked(now, "Prüfungen sind anstrengend.");
        c.may_have_asked(Now::at(&time(5, 9, 0)), "Bereit für die Prüfung?");
        assert!(c.has_due_topic(now));
        c.may_have_asked(now, "Und, wie lief die Prüfung?");
        assert!(!c.has_due_topic(now));
    }

    #[test]
    fn waits_until_a_talk_is_over() {
        let mut c = companion();
        let start = time(5, 18, 0);
        for minute in 0..90 {
            let now = Now::at(&(&start + minute.minutes()));
            c.user_active(now);
            c.hears_about(now, "Noch etwas.");
            assert_eq!(c.take_open_question(now), None);
        }
        assert!(asks_within(&mut c, &time(5, 19, 30), 30).is_some());
    }

    #[test]
    fn keeps_it_to_itself_when_it_should() {
        let evening = time(5, 18, 0);
        let mut c = companion();
        c.set_discreet(true);
        assert_eq!(asks_within(&mut c, &evening, 60), None);
        assert!(!c.prompt_note(&evening).contains("Prüfung"));
        c.set_discreet(false);
        c.set_asks_back(false);
        assert_eq!(asks_within(&mut c, &evening, 60), None);
        assert!(!c.prompt_note(&evening).contains("Prüfung"));
        c.set_asks_back(true);
        c.set_language(Language::Fr);
        assert_eq!(asks_within(&mut c, &evening, 60), None);
        let note = c.prompt_note(&evening);
        assert!(note.contains("Prüfung (2026-03-05)"), "{note}");
        c.set_language(Language::De);
        assert!(asks_within(&mut c, &evening, 60).is_some());
    }

    #[test]
    fn a_greeting_asks_instead() {
        let morning = time(6, 9, 0);
        let now = Now::at(&morning);
        let mut c = companion();
        c.user_active(Now::at(&time(4, 9, 0)));
        c.take_greeting(Now::at(&time(4, 9, 0)), &News::default());
        let greets = |c: &mut Companion, news: &News| {
            c.user_active(now);
            let line = c.take_greeting(now, news).and_then(|r| r.line);
            line.expect("a greeting")
        };
        let state = c.state().clone();
        let news = News {
            asks_back: true,
            past: Some("Gestern war es schön.".into()),
            ..News::default()
        };
        let line = greets(&mut c, &news);
        assert!(line.ends_with(EXAM), "{line}");
        assert!(!line.contains("Gestern"), "{line}");
        assert_eq!(asks_within(&mut c, &morning, 12 * 60), None);

        // The calendar knows it as well, that is one question.
        let start = || Companion::new(state.clone(), Temperament::Curious, 7, now);
        let mut c = start();
        let day = Some(DayAhead {
            appointments: vec![],
            yesterday: Some("Prüfung".into()),
        });
        let news = News { day, ..news };
        let line = greets(&mut c, &news);
        assert!(!line.contains(EXAM), "{line}");
        assert!(!c.has_due_topic(now));

        // Without a sound it greets, but asks later.
        let mut c = start();
        let news = News {
            past: Some("Gestern war es schön.".into()),
            ..News::default()
        };
        let line = greets(&mut c, &news);
        assert!(line.ends_with("Gestern war es schön."), "{line}");
        let (minute, _) = asks_within(&mut c, &morning, 12 * 60).expect("later");
        assert!(minute >= 60, "{minute}");
    }

    #[test]
    fn the_next_greeting_does_not_ask_again() {
        let mut c = companion();
        assert!(asks_within(&mut c, &time(5, 18, 0), 60).is_some());
        let now = Now::at(&time(6, 9, 0));
        c.user_active(now);
        let news = News {
            past: Some("Wie war gestern die Prüfung?".into()),
            day: Some(DayAhead {
                appointments: vec![],
                yesterday: Some("Prüfung".into()),
            }),
            ..News::default()
        };
        let line = c.take_greeting(now, &news).and_then(|r| r.line);
        assert!(!line.expect("a greeting").contains("Prüfung"));
    }

    #[test]
    fn the_user_can_have_it_forgotten() {
        let mut c = companion();
        let found = c.topics_about("die Prüfung");
        assert_eq!(found.len(), 1);
        assert!(found[0].describe(UiLanguage::De).contains("05.03.2026"));
        assert!(c.topics_about("Urlaub").is_empty());
        assert!(c.forget_topic(found[0].id) && !c.forget_topic(found[0].id));
        let mut c = companion();
        assert!(c.forget_user(None));
        assert_eq!(c.state().open_topics.iter().count(), 0);
    }
}
