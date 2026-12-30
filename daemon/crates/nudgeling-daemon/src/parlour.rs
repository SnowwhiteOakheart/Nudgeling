//! Games of words that need no language model: a quiz, riddles and stories in
//! which the user decides how they go on. German and English; the words are in
//! `parlour/`.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use nudgeling_protocol::PromptLanguage;
use serde::Deserialize;

use crate::guessing::number_word;
use crate::reflexes::{any_phrase, has, words};

/// Whoever says nothing for so long has stopped playing.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// Questions of one quiz.
const QUESTIONS: usize = 5;
/// After so many wrong guesses it tells the answer.
const TRIES: u8 = 3;
/// Longer sentences are no answer in a game.
const MOST_WORDS: usize = 6;
/// Begins every story.
const FIRST_PART: &str = "start";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Quiz,
    Riddle,
    Story,
}

struct Question {
    asks: &'static str,
    /// The right one first.
    answers: [&'static str; 3],
    /// Something to add.
    note: &'static str,
}

struct Riddle {
    asks: &'static str,
    tip: &'static str,
    /// The best one first.
    answers: Vec<&'static str>,
}

#[derive(Debug, Deserialize)]
struct Story {
    title: String,
    parts: BTreeMap<String, Part>,
}

#[derive(Debug, Deserialize)]
struct Part {
    text: String,
    /// What the user can say, and where that leads. None: the end.
    ways: Vec<(String, String)>,
}

struct Words {
    quiz: Vec<Question>,
    riddles: Vec<Riddle>,
    stories: Vec<Story>,
}

impl Words {
    fn read(quiz: &'static str, riddles: &'static str, stories: &str) -> Self {
        let question = |line: &'static str| {
            let mut fields = line.split('|');
            Some(Question {
                asks: fields.next()?,
                answers: [fields.next()?, fields.next()?, fields.next()?],
                note: fields.next()?,
            })
        };
        let riddle = |line: &'static str| {
            let mut fields = line.split('|');
            Some(Riddle {
                asks: fields.next()?,
                tip: fields.next()?,
                answers: fields.collect(),
            })
        };
        Self {
            quiz: quiz.lines().filter_map(question).collect(),
            riddles: riddles.lines().filter_map(riddle).collect(),
            // The tests read them, so this never fails.
            stories: serde_json::from_str(stories).unwrap_or_default(),
        }
    }

    fn of(language: PromptLanguage) -> &'static Self {
        static GERMAN: LazyLock<Words> = LazyLock::new(|| {
            Words::read(
                include_str!("parlour/quiz_de.txt"),
                include_str!("parlour/riddles_de.txt"),
                include_str!("parlour/stories_de.json"),
            )
        });
        static ENGLISH: LazyLock<Words> = LazyLock::new(|| {
            Words::read(
                include_str!("parlour/quiz_en.txt"),
                include_str!("parlour/riddles_en.txt"),
                include_str!("parlour/stories_en.json"),
            )
        });
        match language {
            PromptLanguage::De => &GERMAN,
            PromptLanguage::En => &ENGLISH,
        }
    }

    const fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Quiz => self.quiz.len(),
            Kind::Riddle => self.riddles.len(),
            Kind::Story => self.stories.len(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Round {
    Quiz {
        question: usize,
        /// Which answer stands at A, B and C.
        order: [usize; 3],
        asked: usize,
        right: usize,
    },
    Riddle {
        riddle: usize,
        wrong: u8,
    },
    /// It asked whether the user wants another one.
    More(Kind),
    Story {
        story: usize,
        part: String,
    },
}

/// What came of the user's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Turn {
    /// What the figure says.
    pub line: String,
    /// Whether the user was right; `None`: that was no guess.
    pub was_right: Option<bool>,
    /// A whole game is over.
    pub is_over: bool,
}

impl Turn {
    fn says(line: impl Into<String>) -> Self {
        Self {
            line: line.into(),
            was_right: None,
            is_over: false,
        }
    }
}

/// The game that is going on, if there is one.
#[derive(Debug, Default)]
pub(crate) struct Parlour {
    round: Option<(Round, PromptLanguage, Instant)>,
    /// Nothing comes twice before everything was there.
    left: HashMap<(Kind, PromptLanguageKey), Vec<usize>>,
    seed: u64,
}

/// German or not, as a key.
type PromptLanguageKey = bool;

/// What the user asks to play, `text` in small letters.
fn wanted(words: &[&str]) -> Option<Kind> {
    const LONGEST: usize = 10;
    if words.len() > LONGEST || has(words, &["nicht", "kein", "keine", "not", "no", "don"]) {
        return None;
    }
    if has(
        words,
        &[
            "quiz",
            "quizz",
            "quizfrage",
            "quizfragen",
            "quizzen",
            "quizspiel",
            "trivia",
        ],
    ) {
        return Some(Kind::Quiz);
    }
    if has(
        words,
        &["rätsel", "rätseln", "scherzfrage", "riddle", "riddles"],
    ) {
        return Some(Kind::Riddle);
    }
    let is_story = has(words, &["geschichte", "abenteuer", "story", "adventure"]);
    #[rustfmt::skip]
    const TOGETHER: &[&str] = &[
        "auswahl", "entscheiden", "entscheide", "mitmachen", "mitspielen", "interaktive", "interaktiv",
        "abenteuer", "abenteuergeschichte", "interactive", "choose", "choices", "decide", "adventure",
    ];
    (has(words, &["abenteuergeschichte", "mitmachgeschichte"]) || is_story && has(words, TOGETHER))
        .then_some(Kind::Story)
}

/// Whether `text` asks for one of these games.
pub(crate) fn is_wanted(text: &str) -> bool {
    wanted(&words(&text.to_lowercase())).is_some()
}

fn stops(words: &[&str]) -> bool {
    #[rustfmt::skip]
    const STOPS: &[&str] = &[
        "stopp", "stop", "aufhören", "schluss", "beenden", "beende", "abbrechen", "ende", "genug", "quit",
        "enough", "exit", "end",
    ];
    has(words, STOPS) || any_phrase(words, &["keine lust", "hör auf", "no more"])
}

fn gives_up(words: &[&str]) -> bool {
    #[rustfmt::skip]
    const PHRASES: &[&str] = &[
        "weiß nicht", "weiß es nicht", "weiß ich nicht", "keine ahnung", "gebe auf", "geb auf", "sag es mir",
        "sag's mir", "don t know", "no idea", "give up", "tell me",
    ];
    has(
        words,
        &[
            "auflösung",
            "lösung",
            "weiter",
            "solution",
            "answer",
            "skip",
            "next",
        ],
    ) || any_phrase(words, PHRASES)
}

pub(crate) fn agrees(words: &[&str]) -> bool {
    #[rustfmt::skip]
    const YES: &[&str] = &[
        "ja", "jo", "jep", "klar", "gern", "gerne", "okay", "ok", "noch", "weiter", "yes", "yeah", "yep",
        "sure", "please", "another", "more",
    ];
    has(words, YES) && !has(words, &["nein", "nicht", "no", "not"])
}

fn declines(words: &[&str]) -> bool {
    #[rustfmt::skip]
    const NO: &[&str] = &["nein", "nö", "nee", "danke", "nicht", "no", "nope", "thanks", "later", "später"];
    has(words, NO)
}

/// Without the article: "ein Kamm" is a "Kamm".
fn bare(text: &str) -> String {
    #[rustfmt::skip]
    const LITTLE: &[&str] = &[
        "der", "die", "das", "ein", "eine", "einen", "dem", "den", "mein", "meine", "es", "ist", "sind",
        "vielleicht", "ich", "glaube", "nehme", "antwort", "zum", "zur", "in", "mit", "the", "a", "an", "it",
        "s", "is", "its", "my", "maybe", "i", "think", "take", "to",
    ];
    let lower = text.to_lowercase();
    let kept: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !LITTLE.contains(w))
        .collect();
    // "Acht" is "8".
    let digits = |w: &&str| number_word(w).map_or_else(|| (*w).to_owned(), |n| n.to_string());
    kept.iter().map(digits).collect::<Vec<_>>().join(" ")
}

/// How many letters have to be changed, added or left out.
fn slips(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = changed.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

/// Whether the user means `answer`, with a slip or two in longer words.
pub(crate) fn means(said: &str, answer: &str) -> bool {
    let (said, answer) = (bare(said), bare(answer));
    if said.is_empty() || answer.is_empty() {
        return false;
    }
    if said == answer {
        return true;
    }
    let letters = answer.chars().count();
    // Next to something else: "ein alter Kamm", "Thigh".
    let is_part = |long: &str, short: &str| {
        short.chars().count() >= 3 && format!(" {long} ").contains(&format!(" {short} "))
    };
    is_part(&said, &answer)
        || is_part(&answer, &said)
        || letters >= 5 && slips(&said, &answer) <= letters / 5
}

/// "B", "Antwort 2", "die dritte".
pub(crate) fn letter(words: &[&str], count: usize) -> Option<usize> {
    let place = |word: &str| match word {
        "a" | "erste" | "ersten" | "erstes" | "first" => Some(0),
        "b" | "zweite" | "zweiten" | "zweites" | "second" => Some(1),
        "c" | "dritte" | "dritten" | "drittes" | "third" => Some(2),
        _ => number_word(word).and_then(|n| usize::try_from(n).ok()?.checked_sub(1)),
    };
    // "A" is also an article.
    let mut found = words.iter().filter_map(|w| place(w));
    let last = found.next_back()?;
    (words.len() <= 3 && last < count).then_some(last)
}

impl Parlour {
    /// `seed` decides what comes first.
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            seed: seed | 1,
            ..Self::default()
        }
    }

    fn roll(&mut self, below: usize) -> usize {
        // Xorshift: nobody bets on it.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let below = u64::try_from(below.max(1)).unwrap_or(1);
        usize::try_from(self.seed % below).unwrap_or(0)
    }

    fn draw(&mut self, kind: Kind, language: PromptLanguage) -> usize {
        let key = (kind, language == PromptLanguage::De);
        let mut left = self.left.remove(&key).unwrap_or_default();
        if left.is_empty() {
            left = (0..Words::of(language).count(kind)).collect();
        }
        let drawn = left.swap_remove(self.roll(left.len()));
        self.left.insert(key, left);
        drawn
    }

    /// Whether a game waits for the user's words.
    pub(crate) fn is_on(&self, now: Instant) -> bool {
        self.round
            .as_ref()
            .is_some_and(|(_, _, since)| now.duration_since(*since) < PATIENCE)
    }

    /// Begins a game if `text` asks for one.
    pub(crate) fn begin(
        &mut self,
        text: &str,
        language: PromptLanguage,
        now: Instant,
    ) -> Option<Turn> {
        let lower = text.to_lowercase();
        let kind = wanted(&words(&lower))?;
        Some(self.start(kind, language, now))
    }

    fn start(&mut self, kind: Kind, language: PromptLanguage, now: Instant) -> Turn {
        let (round, line) = match kind {
            Kind::Quiz => {
                let (round, asks) = self.question(language, 0, 0);
                let intro = language.pick(
                    "Quiz! Fünf Fragen, sag einfach A, B oder C.",
                    "Quiz time! Five questions, just say A, B or C.",
                );
                (round, format!("{intro} {asks}"))
            }
            Kind::Riddle => {
                let riddle = self.draw(kind, language);
                let line = Words::of(language).riddles[riddle].asks.to_owned();
                (Round::Riddle { riddle, wrong: 0 }, line)
            }
            Kind::Story => {
                let story = self.draw(kind, language);
                let is = &Words::of(language).stories[story];
                let line = format!("{}. {}", is.title, told(&is.parts[FIRST_PART], language));
                let part = FIRST_PART.to_owned();
                (Round::Story { story, part }, line)
            }
        };
        self.round = Some((round, language, now));
        Turn::says(line)
    }

    fn question(
        &mut self,
        language: PromptLanguage,
        asked: usize,
        right: usize,
    ) -> (Round, String) {
        let question = self.draw(Kind::Quiz, language);
        let mut order = [0, 1, 2];
        for i in (1..order.len()).rev() {
            order.swap(i, self.roll(i + 1));
        }
        let is = &Words::of(language).quiz[question];
        let [a, b, c] = order.map(|i| is.answers[i]);
        let round = Round::Quiz {
            question,
            order,
            asked,
            right,
        };
        (round, format!("{} A: {a}. B: {b}. C: {c}.", is.asks))
    }

    /// Goes on with the game. `None`: `text` has nothing to do with it.
    /// `is_else`: it means something to the figure outside of the game.
    pub(crate) fn hear(&mut self, text: &str, is_else: bool, now: Instant) -> Option<Turn> {
        if !self.is_on(now) {
            self.round = None;
            return None;
        }
        let (round, language, _) = self.round.clone()?;
        let lower = text.to_lowercase();
        let words = words(&lower);
        if words.is_empty() {
            return None;
        }
        if stops(&words) && words.len() <= MOST_WORDS {
            self.round = None;
            return Some(Turn {
                is_over: true,
                ..Turn::says(
                    language.pick("Alles klar, Schluss für heute.", "All right, that's it."),
                )
            });
        }
        let is_guess = !is_else && words.len() <= MOST_WORDS;
        match round {
            Round::Quiz {
                question,
                order,
                asked,
                right,
            } => {
                let is = &Words::of(language).quiz[question];
                // "Zwei" may be an answer itself.
                let pick = (0..3)
                    .find(|i| means(text, is.answers[*i]))
                    .or_else(|| letter(&words, 3).map(|place| order[place]));
                if pick.is_none() && !gives_up(&words) {
                    return is_guess.then(|| {
                        self.keep(now);
                        Turn::says(language.pick("Sag A, B oder C.", "Say A, B or C."))
                    });
                }
                let was_right = pick == Some(0);
                Some(self.judged(is, was_right, (asked + 1, right), language, now))
            }
            Round::Riddle { riddle, wrong } => {
                self.solves(riddle, wrong, text, &words, is_guess, language, now)
            }
            Round::More(kind) => {
                if agrees(&words) && words.len() <= MOST_WORDS {
                    return Some(self.start(kind, language, now));
                }
                self.round = None;
                (declines(&words) && words.len() <= MOST_WORDS)
                    .then(|| Turn::says(language.pick("Gut, ein andermal.", "Fine, another time.")))
            }
            Round::Story { story, part } => {
                let story_is = &Words::of(language).stories[story];
                let ways = &story_is.parts[&part].ways;
                let chosen = ways
                    .iter()
                    .position(|(say, _)| means(text, say))
                    .or_else(|| letter(&words, ways.len()));
                let Some(chosen) = chosen else {
                    return is_guess.then(|| {
                        self.keep(now);
                        Turn::says(choice(&story_is.parts[&part], language))
                    });
                };
                let part = ways[chosen].1.clone();
                let next = &story_is.parts[&part];
                let line = told(next, language);
                let is_over = next.ways.is_empty();
                self.round = (!is_over).then_some((Round::Story { story, part }, language, now));
                Some(Turn {
                    is_over,
                    ..Turn::says(line)
                })
            }
        }
    }

    /// The user is still there.
    const fn keep(&mut self, now: Instant) {
        if let Some((_, _, since)) = &mut self.round {
            *since = now;
        }
    }

    /// Says whether that was right and asks the next question.
    fn judged(
        &mut self,
        is: &Question,
        was_right: bool,
        (asked, right): (usize, usize),
        language: PromptLanguage,
        now: Instant,
    ) -> Turn {
        let right = right + usize::from(was_right);
        let answer = is.answers[0];
        let verdict = match (language, was_right) {
            (PromptLanguage::De, true) => format!("Richtig! {}", is.note),
            (PromptLanguage::En, true) => format!("Right! {}", is.note),
            (PromptLanguage::De, false) => format!("Leider nein: {answer}. {}", is.note),
            (PromptLanguage::En, false) => format!("Sorry, no: {answer}. {}", is.note),
        };
        let is_over = asked >= QUESTIONS;
        let line = if is_over {
            self.round = Some((Round::More(Kind::Quiz), language, now));
            let praise = match right {
                QUESTIONS => language.pick("Alles richtig, wow!", "All of them, wow!"),
                3.. => language.pick("Stark!", "Well done!"),
                _ => language.pick(
                    "Beim nächsten Mal wird's mehr!",
                    "Next time there will be more!",
                ),
            };
            match language {
                PromptLanguage::De => format!(
                    "{verdict} Das waren {QUESTIONS} Fragen, {right} davon richtig. {praise} Noch eine Runde?"
                ),
                PromptLanguage::En => format!(
                    "{verdict} That was {QUESTIONS} questions, {right} of them right. {praise} Another round?"
                ),
            }
        } else {
            let (round, asks) = self.question(language, asked, right);
            self.round = Some((round, language, now));
            format!("{verdict} {asks}")
        };
        Turn {
            line,
            was_right: Some(was_right),
            is_over,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solves(
        &mut self,
        riddle: usize,
        wrong: u8,
        text: &str,
        words: &[&str],
        is_guess: bool,
        language: PromptLanguage,
        now: Instant,
    ) -> Option<Turn> {
        let is = &Words::of(language).riddles[riddle];
        let more = language.pick("Noch eins?", "Another one?");
        if is.answers.iter().any(|answer| means(text, answer)) {
            self.round = Some((Round::More(Kind::Riddle), language, now));
            let line = language.pick("Genau, richtig geraten!", "Exactly, you got it!");
            return Some(Turn {
                line: format!("{line} {more}"),
                was_right: Some(true),
                is_over: true,
            });
        }
        let asks_for_tip = has(
            words,
            &["tipp", "tip", "hinweis", "hilfe", "hint", "clue", "help"],
        );
        if asks_for_tip && words.len() <= MOST_WORDS {
            self.keep(now);
            return Some(Turn::says(is.tip));
        }
        let gives_up = gives_up(words);
        if !gives_up && !is_guess {
            return None;
        }
        if gives_up || wrong + 1 >= TRIES {
            self.round = Some((Round::More(Kind::Riddle), language, now));
            let answer = is.answers.first().copied().unwrap_or_default();
            return Some(Turn {
                line: match language {
                    PromptLanguage::De => format!("Die Lösung ist: {answer}. {more}"),
                    PromptLanguage::En => format!("The answer is: {answer}. {more}"),
                },
                was_right: Some(false),
                is_over: true,
            });
        }
        let wrong = wrong + 1;
        self.round = Some((Round::Riddle { riddle, wrong }, language, now));
        Some(Turn {
            line: match wrong {
                1 => language
                    .pick(
                        "Nein, das ist es nicht. Rate noch mal!",
                        "No, that's not it. Guess again!",
                    )
                    .into(),
                _ => format!(
                    "{} {}",
                    language.pick("Auch nicht. Ein Tipp:", "Not that either. A hint:"),
                    is.tip
                ),
            },
            was_right: Some(false),
            is_over: false,
        })
    }
}

fn choice(part: &Part, language: PromptLanguage) -> String {
    let or = language.pick(" oder ", " or ");
    let ways: Vec<&str> = part.ways.iter().map(|(say, _)| say.as_str()).collect();
    format!("{}?", ways.join(or))
}

/// The part of a story and what the user can choose.
fn told(part: &Part, language: PromptLanguage) -> String {
    if part.ways.is_empty() {
        return part.text.clone();
    }
    format!("{} {}", part.text, choice(part, language))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: PromptLanguage = PromptLanguage::De;
    const EN: PromptLanguage = PromptLanguage::En;

    #[test]
    fn everything_can_be_played() {
        for language in [DE, EN] {
            let words = Words::of(language);
            assert_eq!(
                (words.quiz.len(), words.riddles.len(), words.stories.len()),
                (36, 20, 3)
            );
            for question in &words.quiz {
                let [right, a, b] = question.answers;
                assert!(
                    !question.note.is_empty() && question.asks.ends_with('?'),
                    "{}",
                    question.asks
                );
                assert!(
                    !means(right, a) && !means(right, b) && !means(a, b),
                    "{}",
                    question.asks
                );
            }
            for riddle in &words.riddles {
                assert!(
                    !riddle.answers.is_empty() && !riddle.tip.is_empty(),
                    "{}",
                    riddle.asks
                );
            }
            for story in &words.stories {
                let mut reached = std::collections::BTreeSet::from([FIRST_PART]);
                for part in story.parts.values() {
                    assert_ne!(part.ways.len(), 1, "{}", part.text);
                    for (say, to) in &part.ways {
                        assert!(story.parts.contains_key(to), "{say}: {to}");
                        reached.insert(to);
                    }
                }
                assert_eq!(reached.len(), story.parts.len(), "{}", story.title);
            }
        }
    }

    #[test]
    fn a_quiz_has_five_questions() {
        let now = Instant::now();
        let mut parlour = Parlour::new(7);
        assert!(
            parlour
                .begin("Lass uns ein Quiz spielen", DE, now)
                .is_some()
        );
        for number in 1..=QUESTIONS {
            let Some((
                Round::Quiz {
                    question, order, ..
                },
                ..,
            )) = parlour.round.clone()
            else {
                panic!("no question");
            };
            let is_first = number == 1;
            let said = if is_first {
                // Said in full.
                Words::of(DE).quiz[question].answers[0].to_owned()
            } else {
                let place = order.iter().position(|i| *i == 1).expect("a wrong one");
                ["A", "Antwort B", "c"][place].to_owned()
            };
            let turn = parlour.hear(&said, false, now).expect("a turn");
            assert_eq!(turn.was_right, Some(is_first), "{said}: {}", turn.line);
            assert_eq!(turn.is_over, number == QUESTIONS);
        }
        assert_eq!(
            parlour.round.as_ref().map(|r| &r.0),
            Some(&Round::More(Kind::Quiz))
        );
        assert!(parlour.hear("Nein danke", false, now).is_some());
        assert!(!parlour.is_on(now));
    }

    #[test]
    fn a_riddle_gives_hints_and_an_answer() {
        let now = Instant::now();
        let mut parlour = Parlour::new(3);
        parlour
            .begin("Gib mir ein Rätsel auf", DE, now)
            .expect("begins");
        parlour.round = Some((
            Round::Riddle {
                riddle: 0,
                wrong: 0,
            },
            DE,
            now,
        ));
        assert!(
            parlour
                .hear("Hast du einen Tipp?", false, now)
                .expect("tip")
                .line
                .contains("Spiegel")
        );
        assert_eq!(
            parlour
                .hear("Ein Hai", false, now)
                .expect("wrong")
                .was_right,
            Some(false)
        );
        assert!(
            parlour
                .hear("ein Reißverschluss", false, now)
                .expect("tip")
                .line
                .contains("Spiegel")
        );
        assert!(parlour.hear("Wie spät ist es?", true, now).is_none());
        let turn = parlour.hear("Es ist ein Kamm!", false, now).expect("right");
        assert_eq!((turn.was_right, turn.is_over), (Some(true), true));
        assert!(
            parlour
                .hear("Ja, noch eins", false, now)
                .expect("more")
                .line
                .ends_with('?')
        );
        assert!(
            parlour
                .hear("Keine Ahnung", false, now)
                .expect("answer")
                .line
                .starts_with("Die Lösung")
        );
        assert!(
            parlour
                .hear("Erzähl mir doch lieber etwas anderes", false, now)
                .is_none()
        );
        assert!(!parlour.is_on(now));
    }

    #[test]
    fn a_story_goes_where_the_user_wants() {
        let now = Instant::now();
        let mut parlour = Parlour::new(5);
        assert!(
            parlour.begin("Tell me a story", EN, now).is_none(),
            "that is another one"
        );
        parlour
            .begin("Tell me an interactive story", EN, now)
            .expect("begins");
        let start = FIRST_PART.to_owned();
        parlour.round = Some((
            Round::Story {
                story: 0,
                part: start,
            },
            EN,
            now,
        ));
        assert_eq!(
            parlour.hear("hm", false, now).expect("asks").line,
            "Bin or Window?"
        );
        assert!(
            parlour
                .hear("I take the bin", false, now)
                .expect("on")
                .line
                .contains("rustles")
        );
        let end = parlour.hear("the second", false, now).expect("end");
        assert!(end.is_over && end.line.ends_with("The end."));
        assert!(parlour.hear("bin", false, now).is_none());
    }

    #[test]
    fn nobody_waits_for_ever() {
        let now = Instant::now();
        let mut parlour = Parlour::new(5);
        parlour.begin("quiz", EN, now).expect("begins");
        assert!(parlour.hear("A", false, now + PATIENCE).is_none());
        parlour.begin("quiz", EN, now).expect("begins");
        assert!(parlour.hear("stop it", false, now).expect("stops").is_over);
        assert!(!parlour.is_on(now));
    }

    #[test]
    fn nothing_comes_twice() {
        let mut parlour = Parlour::new(11);
        let drawn: std::collections::BTreeSet<_> =
            (0..20).map(|_| parlour.draw(Kind::Riddle, DE)).collect();
        assert_eq!(drawn.len(), 20);
    }

    #[test]
    fn small_slips_do_not_matter() {
        assert!(means("Leonardo da Vinchi", "Leonardo da Vinci"));
        assert!(means("ein Wasserhan", "Wasserhahn"));
        assert!(!means("Mars", "Maus") && !means("ist", "Kamm") && !means("", "Kamm"));
    }
}
