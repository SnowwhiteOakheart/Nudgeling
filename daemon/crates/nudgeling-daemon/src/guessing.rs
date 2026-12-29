//! "Guess my number" and "Give me a number" by voice or text. Runs without the model, which cannot
//! keep a number secret from itself: the daemon draws it, compares every
//! guess and only tells the model how to answer. Understands German and, unless
//! the figure speaks German, English.

use nudgeling_brain::companion::lines::{self, fill};
use nudgeling_protocol::{Gesture, Language, PromptLanguage};

/// The highest number the user can ask for.
const MOST: u32 = 1_000_000;
/// Longer sentences only mention a number.
const MAX_WORDS: usize = 16;
/// The game is over after this many turns in a row without a guess.
const PATIENCE: u8 = 3;
/// What may stand around the number in a guess ("Ist es vielleicht die 40?").
/// With any other word it is about something else ("Timer auf 10 Minuten").
const FILLERS: &[&str] = &[
    "also",
    "als",
    "auf",
    "bestimmt",
    "dann",
    "das",
    "deine",
    "denke",
    "die",
    "doch",
    "eher",
    "es",
    "glaub",
    "glaube",
    "größer",
    "gut",
    "hm",
    "höher",
    "ich",
    "ist",
    "ja",
    "jetzt",
    "kleiner",
    "könnte",
    "mal",
    "mit",
    "na",
    "nehm",
    "nehme",
    "nein",
    "niedriger",
    "nummer",
    "ok",
    "okay",
    "rate",
    "sag",
    "sage",
    "sein",
    "sie",
    "tipp",
    "tippe",
    "vielleicht",
    "wäre",
    "wie",
    "zahl",
    "äh",
    "ähm",
];

/// The same in English.
const FILLERS_EN: &[&str] = &[
    "about", "be", "bigger", "could", "go", "going", "guess", "higher", "hm", "hmm", "how", "i",
    "is", "it", "let", "ll", "lower", "m", "maybe", "me", "must", "my", "no", "now", "number",
    "of", "ok", "okay", "perhaps", "s", "say", "smaller", "so", "take", "than", "then", "think",
    "try", "uh", "um", "well", "what", "with", "would", "yes", "your",
];
const UNITS_EN: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS_EN: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

const UNITS: [&str; 10] = [
    "null", "ein", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun",
];
const TENS: [&str; 10] = [
    "", "zehn", "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig",
    "neunzig",
];

/// Where a number is drawn from, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    lowest: u32,
    highest: u32,
}

impl Default for Range {
    fn default() -> Self {
        Self {
            lowest: 1,
            highest: 100,
        }
    }
}

impl Range {
    /// "Between 5 and 20", "up to 50", in any language with digits, in German
    /// and English also in words. Otherwise 1 to 100.
    #[must_use]
    pub fn hear(text: &str) -> Self {
        let lower = text.to_lowercase();
        let numbers = numbers_in(&words(&lower));
        let (lowest, highest) = match numbers[..] {
            [highest] => (1, highest),
            [one, other] => (one.min(other), one.max(other)),
            _ => return Self::default(),
        };
        if lowest < highest && highest <= MOST {
            Self { lowest, highest }
        } else {
            Self::default()
        }
    }

    const fn contains(self, number: u32) -> bool {
        self.lowest <= number && number <= self.highest
    }

    /// Fairly drawn; `None` without a source of randomness.
    fn draw(self) -> Option<u32> {
        let count = self.highest - self.lowest + 1;
        // Beyond the last multiple low numbers came more often.
        let fair = u32::MAX - u32::MAX % count;
        loop {
            let mut bytes = [0_u8; 4];
            getrandom::fill(&mut bytes).ok()?;
            let drawn = u32::from_le_bytes(bytes);
            if drawn < fair {
                return Some(self.lowest + drawn % count);
            }
        }
    }
}

/// A number the user only wanted to be told. A model nearly always takes the
/// same ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked(u32);

impl Picked {
    /// Picks one if `text` asks for it: "Give me a number from 1 to 10".
    #[must_use]
    pub fn hear(text: &str, language: Language) -> Option<Self> {
        let lower = text.to_lowercase();
        let words = words(&lower);
        if asks_for_one(&words, language) {
            Self::from(text)
        } else {
            None
        }
    }

    /// Picks one from the range in `text`.
    #[must_use]
    pub fn from(text: &str) -> Option<Self> {
        Range::hear(text).draw().map(Self)
    }

    /// What the model has to know.
    #[must_use]
    pub fn note(self, language: Language) -> String {
        let number = self.0;
        match language.of_prompts() {
            PromptLanguage::De => format!(
                "[Du hast gerade zufällig eine Zahl gezogen: {number}. Sag genau diese Zahl in \
                 einem kurzen Satz.]"
            ),
            PromptLanguage::En => format!(
                "[You just drew a number at random: {number}. Say exactly this number in one \
                 short sentence.]"
            ),
        }
    }

    /// What the figure says without a model.
    #[must_use]
    pub fn line(self, language: Language) -> String {
        fill(
            &lines::of(language).picked_number,
            &[("{number}", &self.0.to_string())],
        )
    }
}

/// What happened in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The buddy thought of a number in this range.
    Started(Range),
    /// No number of this game, which has this range.
    OutOfRange(Range),
    /// The number is higher than this guess.
    Higher(u32),
    /// The number is lower than this guess.
    Lower(u32),
    /// Found.
    Found {
        /// The number.
        number: u32,
        /// Guesses needed.
        tries: u32,
    },
    /// The user gave up; this was it.
    GaveUp(u32),
}

impl Event {
    /// What the model has to know.
    #[must_use]
    pub fn note(self, language: Language) -> String {
        match language.of_prompts() {
            PromptLanguage::De => self.german_note(),
            PromptLanguage::En => self.english_note(language),
        }
    }

    fn english_note(self, language: Language) -> String {
        let only = |answer: &str| format!("Answer only, in {}: “{answer}”", language.name());
        let what = match self {
            Self::Started(Range { lowest, highest }) => format!(
                "You just thought of a secret number from {lowest} to {highest}. Ask the user to guess \
                 it, tell them this range, and do not name any number as solution or hint."
            ),
            Self::OutOfRange(Range { lowest, highest }) => format!(
                "That does not count. {}",
                only(&format!("My number is between {lowest} and {highest}."))
            ),
            Self::Higher(guess) => format!(
                "Wrong guess. {}",
                only(&format!("My number is higher than {guess}."))
            ),
            Self::Lower(guess) => format!(
                "Wrong guess. {}",
                only(&format!("My number is lower than {guess}."))
            ),
            Self::Found { number, tries } => format!(
                "Correct! Your number was {number}. The user needed {tries} guesses. Say so and \
                 congratulate them briefly. The game is over."
            ),
            Self::GaveUp(number) => {
                format!("The user gives up. Your number was {number}. Reveal it. The game is over.")
            }
        };
        format!("[Guess the number: {what}]")
    }

    fn german_note(self) -> String {
        let what = match self {
            Self::Started(Range { lowest, highest }) => format!(
                "Du hast dir gerade eine geheime Zahl von {lowest} bis {highest} ausgedacht. Fordere den \
                 Nutzer zum Raten auf, sag ihm diesen Bereich und nenne selbst keine Zahl als Lösung oder Tipp."
            ),
            Self::OutOfRange(Range { lowest, highest }) => {
                format!(
                    "Das zählt nicht. Antworte nur: „Meine Zahl liegt zwischen {lowest} und {highest}.“"
                )
            }
            Self::Higher(guess) => {
                format!("Falsch geraten. Antworte nur: „Meine Zahl ist größer als {guess}.“")
            }
            Self::Lower(guess) => {
                format!("Falsch geraten. Antworte nur: „Meine Zahl ist kleiner als {guess}.“")
            }
            Self::Found { number, tries } => format!(
                "Richtig! Deine Zahl war {number}. Der Nutzer hat {tries} Versuche gebraucht. Sag \
                 das und gratuliere kurz. Das Spiel ist zu Ende."
            ),
            Self::GaveUp(number) => format!(
                "Der Nutzer gibt auf. Deine Zahl war {number}. Verrate sie. Das Spiel ist zu Ende."
            ),
        };
        format!("[Zahlenraten: {what}]")
    }

    /// The same for the speech bubble, always right.
    #[must_use]
    pub fn bubble(self, language: Language) -> String {
        let lines = lines::of(language);
        let (line, number) = match self {
            Self::Started(range) | Self::OutOfRange(range) => {
                let line = match self {
                    Self::Started(_) => &lines.guess_start,
                    _ => &lines.guess_range,
                };
                return fill(
                    line,
                    &[
                        ("{lowest}", &range.lowest.to_string()),
                        ("{highest}", &range.highest.to_string()),
                    ],
                );
            }
            Self::Higher(guess) => (&lines.guess_higher, guess),
            Self::Lower(guess) => (&lines.guess_lower, guess),
            Self::Found { number, .. } => (&lines.guess_right, number),
            Self::GaveUp(number) => (&lines.guess_was, number),
        };
        fill(line, &[("{number}", &number.to_string())])
    }

    /// Goes with it.
    #[must_use]
    pub const fn gesture(self) -> Option<Gesture> {
        match self {
            Self::Started(_) => Some(Gesture::Think),
            Self::Found { .. } => Some(Gesture::Cheer),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Secret {
    number: u32,
    range: Range,
    tries: u32,
    /// Turns left without a guess.
    patience: u8,
}

/// Listens for the game.
#[derive(Debug, Default)]
pub struct Game {
    secret: Option<Secret>,
}

impl Game {
    /// Thinks of a number; `None` without a source of randomness.
    pub fn start(&mut self, range: Range) -> Option<Event> {
        self.secret = Some(Secret {
            number: range.draw()?,
            range,
            tries: 0,
            patience: PATIENCE,
        });
        Some(Event::Started(range))
    }

    /// What `text` does in the game, if anything.
    pub fn hear(&mut self, text: &str, language: Language) -> Option<Event> {
        let english = language != Language::De;
        let lower = text.to_lowercase();
        let words = words(&lower);
        let plays = asks_to_play(&words) || english && asks_to_play_in_english(&words);
        // "Can you guess a number?" only wants to hear one.
        if plays && !asks_for_one(&words, language) {
            return self.start(Range::hear(text));
        }
        let secret = self.secret.as_mut()?;
        if gives_up(&words) || english && words.windows(2).any(|w| w == ["give", "up"]) {
            return self.secret.take().map(|s| Event::GaveUp(s.number));
        }
        let guess = guess(&words).or_else(|| english.then(|| english_guess(&words)).flatten());
        let Some(guess) = guess else {
            secret.patience -= 1;
            if secret.patience == 0 {
                self.secret = None;
            }
            return None;
        };
        secret.patience = PATIENCE;
        if !secret.range.contains(guess) {
            return Some(Event::OutOfRange(secret.range));
        }
        secret.tries += 1;
        Some(match secret.number.cmp(&guess) {
            std::cmp::Ordering::Greater => Event::Higher(guess),
            std::cmp::Ordering::Less => Event::Lower(guess),
            std::cmp::Ordering::Equal => {
                let tries = secret.tries;
                self.secret = None;
                Event::Found {
                    number: guess,
                    tries,
                }
            }
        })
    }
}

fn words(lower: &str) -> Vec<&str> {
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// All numbers in `words`, German or English.
fn numbers_in(words: &[&str]) -> Vec<u32> {
    let mut found = Vec::new();
    let mut rest = words;
    while !rest.is_empty() {
        let (number, used) = english_number(rest);
        // "1,000" and "1.000" came apart.
        let thousands = rest
            .get(1)
            .filter(|w| w.len() == 3 && w.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|w| w.parse::<u32>().ok())
            .filter(|_| matches!(number, Some(1..=999)) && rest[0].parse::<u32>().is_ok());
        if let (Some(number), Some(more)) = (number, thousands) {
            found.push(number * 1000 + more);
            rest = &rest[2..];
            continue;
        }
        found.extend(number.or_else(|| self::number(rest[0])));
        rest = &rest[used..];
    }
    found
}

/// Whether the user just wants to hear a number.
fn asks_for_one(words: &[&str], language: Language) -> bool {
    wants_a_number(words) || language != Language::De && wants_a_number_in_english(words)
}

/// "Nenn mir eine Zahl", "Rate mal eine Zahl", "Ich brauche eine Zufallszahl".
fn wants_a_number(words: &[&str]) -> bool {
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    if words.len() > MAX_WORDS || has(&["nicht", "kein", "keine", "warum", "wie", "was"]) {
        return false;
    }
    let is_random = has(&["zufallszahl", "zufällige", "irgendeine"]);
    let any_number = has(&["zufallszahl"])
        || words.windows(2).any(|pair| {
            let article = [
                "eine",
                "ne",
                "irgendeine",
                "zufällige",
                "andere",
                "weitere",
                "neue",
            ];
            article.contains(&pair[0]) && pair[1] == "zahl"
        });
    let asked = has(&[
        "nenn",
        "nenne",
        "nennst",
        "nennen",
        "sag",
        "sage",
        "sagst",
        "sagen",
        "gib",
        "gibst",
        "geben",
        "wähl",
        "wähle",
        "wählst",
        "wählen",
        "such",
        "suche",
        "zieh",
        "ziehe",
        "würfel",
        "brauche",
        "bräuchte",
    ]);
    // "Ich nenne dir eine Zahl"
    let wanted = !has(&["raten", "erraten"])
        && words
            .windows(2)
            .any(|w| ["will", "möchte"].contains(&w[0]) && w[1] == "eine");
    let user_does = has(&["ich"]) && !has(&["brauche", "bräuchte"]) && !wanted;
    let buddy_guesses = words.first() == Some(&"rate");
    any_number
        && ((asked || buddy_guesses || wanted) && !user_does || is_random && words.len() <= 6)
}

/// "Give me a number", "Can you guess a number?", "Pick a random number between 1 and 10".
fn wants_a_number_in_english(words: &[&str]) -> bool {
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    let other = [
        "not", "don", "never", "why", "how", "phone", "guessing", "let", "ll", "play", "game",
        "higher", "lower",
    ];
    // Not "I guess it", nor "Pick a number and let me guess".
    let buddy_guesses = words.iter().position(|w| *w == "guess").map(|i| {
        let who = i.checked_sub(1).map(|i| words[i]);
        matches!(who, None | Some("you" | "please" | "just"))
            && matches!(words.get(i + 1), Some(&("a" | "any" | "another")))
    });
    if words.len() > MAX_WORDS || has(&other) || buddy_guesses == Some(false) {
        return false;
    }
    let any_number = words.iter().enumerate().any(|(i, word)| {
        let before = i.checked_sub(1).map(|i| words[i]).unwrap_or_default();
        *word == "number"
            && ["a", "any", "random", "another", "new"].contains(&before)
            // "A number of things"
            && words.get(i + 1) != Some(&"of")
    });
    let asked = has(&[
        "give", "tell", "say", "name", "pick", "choose", "draw", "generate", "need", "get",
    ]);
    let wanted = words
        .windows(2)
        .any(|w| w[0] == "want" && ["a", "any", "another"].contains(&w[1]));
    // "I pick a number"
    let user_does = has(&["i"]) && !has(&["need", "get"]) && !wanted;
    let asked = asked || wanted || buddy_guesses == Some(true);
    any_number && (asked && !user_does || has(&["random"]) && !has(&["i"]) && words.len() <= 8)
}

/// The only number in `words`, if the rest just goes with a guess.
fn guess(words: &[&str]) -> Option<u32> {
    let mut found = None;
    for word in words {
        match number(word) {
            Some(n) if found.is_none() => found = Some(n),
            None if FILLERS.contains(word) => {}
            _ => return None,
        }
    }
    found
}

/// The same in English, where numbers have several words.
fn english_guess(words: &[&str]) -> Option<u32> {
    let mut found = None;
    let mut rest = words;
    while let [word, ..] = rest {
        let (number, used) = english_number(rest);
        rest = &rest[used..];
        match number {
            Some(n) if found.is_none() => found = Some(n),
            None if FILLERS_EN.contains(word) => {}
            _ => return None,
        }
    }
    found
}

/// The number `words` begin with and how many of them it takes, at least one.
fn english_number(words: &[&str]) -> (Option<u32>, usize) {
    let index = |list: &[&str], word: &str| {
        let at = list.iter().position(|w| !w.is_empty() && *w == word)?;
        u32::try_from(at).ok()
    };
    let word = words.first().copied().unwrap_or_default();
    let next = words.get(1).copied().unwrap_or_default();
    if matches!(word, "a" | "one") && next == "hundred" {
        (Some(100), 2)
    } else if let Some(tens) = index(&TENS_EN, word) {
        let unit = index(&UNITS_EN, next).filter(|n| (1..10).contains(n));
        let used = 1 + usize::from(unit.is_some());
        (Some(tens * 10 + unit.unwrap_or(0)), used)
    } else {
        (index(&UNITS_EN, word).or_else(|| word.parse().ok()), 1)
    }
}

/// "Let's play guess the number", "Think of a number".
fn asks_to_play_in_english(words: &[&str]) -> bool {
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    // "I'm thinking of a number": then the buddy has to guess.
    if !has(&["number", "numbers"]) || has(&["not", "don", "thinking", "thought", "mind", "phone"])
    {
        return false;
    }
    let buddy_thinks = words.windows(2).any(|w| w == ["think", "of"]);
    let user_guesses =
        has(&["guess", "guessing"]) && has(&["play", "game", "let", "can", "want", "pick"]);
    buddy_thinks || user_guesses
}

/// "Lass uns Zahlenraten spielen", "Denk dir eine Zahl aus". Not when the
/// user is the one who thought of a number.
fn asks_to_play(words: &[&str]) -> bool {
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    if has(&["zahlenraten"]) {
        return !has(&["kein", "nicht"]);
    }
    let buddy_thinks = has(&["denk", "denke", "denkst", "überleg", "überlege"]) && has(&["dir"]);
    let user_guesses = has(&["ich", "wir", "uns"]) && has(&["raten", "rate", "errate", "erraten"]);
    has(&["zahl"]) && !has(&["mir", "nicht"]) && (buddy_thinks || user_guesses)
}

fn gives_up(words: &[&str]) -> bool {
    words.contains(&"aufgeben")
        || words.contains(&"auf") && words.iter().any(|w| matches!(*w, "gebe" | "geb" | "löse"))
}

/// A number up to 99 in one word, German or English.
pub(crate) fn number_word(word: &str) -> Option<u32> {
    let index = |list: &[&str]| {
        let at = list.iter().position(|x| !x.is_empty() && *x == word)?;
        u32::try_from(at).ok()
    };
    number(word)
        .or_else(|| index(&UNITS_EN))
        .or_else(|| index(&TENS_EN).map(|n| n * 10))
}

/// "37" or "siebenunddreißig".
fn number(word: &str) -> Option<u32> {
    let index = |list: &[&str], w: &str| {
        let at = list.iter().position(|x| !x.is_empty() && *x == w)?;
        u32::try_from(at).ok()
    };
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        return word.parse().ok();
    }
    match word {
        // "Ein" alone is nearly always the article.
        "ein" => return None,
        "eins" => return Some(1),
        "elf" => return Some(11),
        "zwölf" => return Some(12),
        "sechzehn" => return Some(16),
        "siebzehn" => return Some(17),
        "hundert" | "einhundert" => return Some(100),
        _ => {}
    }
    if let Some(n) = index(&UNITS, word) {
        return Some(n);
    }
    let word = word.replace("dreissig", "dreißig");
    if let Some(n) = index(&TENS, &word) {
        return Some(n * 10);
    }
    if let Some(unit) = word.strip_suffix("zehn") {
        return index(&UNITS, unit).filter(|n| *n >= 3).map(|n| n + 10);
    }
    let (unit, tens) = word.split_once("und")?;
    let unit = index(&UNITS, unit).filter(|n| *n > 0)?;
    let tens = index(&TENS, tens).filter(|n| *n > 1)?;
    Some(tens * 10 + unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(number: u32) -> Game {
        Game {
            secret: Some(Secret {
                number,
                range: Range::default(),
                tries: 0,
                patience: PATIENCE,
            }),
        }
    }

    #[test]
    fn reads_german_numbers() {
        for (word, n) in [
            ("7", 7),
            ("100", 100),
            ("eins", 1),
            ("sieben", 7),
            ("dreizehn", 13),
            ("siebzehn", 17),
            ("zwanzig", 20),
            ("einundzwanzig", 21),
            ("siebenunddreißig", 37),
            ("dreiunddreissig", 33),
            ("neunundneunzig", 99),
            ("hundert", 100),
        ] {
            assert_eq!(number(word), Some(n), "{word}");
        }
        for word in ["ein", "und", "hund", "gesund", "einzehn", "4k", "stunde"] {
            assert_eq!(number(word), None, "{word}");
        }
    }

    #[test]
    fn starts_only_when_asked() {
        for text in [
            "Lass uns Zahlenraten spielen!",
            "Denk dir eine Zahl aus.",
            "Denkst du dir eine Zahl von 1 bis 100 aus?",
            "Ich will eine Zahl raten.",
        ] {
            assert_eq!(
                Game::default().hear(text, Language::De),
                Some(Event::Started(Range::default())),
                "{text}"
            );
        }
        for text in [
            "Ich denke mir eine Zahl aus, rate mal.",
            "Welche Zahl kommt nach zwölf?",
            "Fünfzig",
            "Ich mag kein Zahlenraten.",
        ] {
            assert_eq!(Game::default().hear(text, Language::De), None, "{text}");
        }
    }

    #[test]
    fn plays_in_english() {
        let english = Language::En;
        for text in [
            "Let's play guess the number!",
            "Think of a number.",
            "Can you think of a number and I guess it?",
        ] {
            let event = Game::default().hear(text, english);
            assert_eq!(event, Some(Event::Started(Range::default())), "{text}");
        }
        for text in [
            "I'm thinking of a number, guess it.",
            "What number comes after twelve?",
            "I guess so.",
        ] {
            assert_eq!(Game::default().hear(text, english), None, "{text}");
        }
        let mut game = game(42);
        let mut hear = |text| game.hear(text, english);
        assert_eq!(hear("Is it fifty?"), Some(Event::Lower(50)));
        assert_eq!(hear("Maybe 25"), Some(Event::Higher(25)));
        assert_eq!(hear("Say a hundred things"), None);
        assert_eq!(hear("one hundred"), Some(Event::Lower(100)));
        assert_eq!(hear("Set a timer for ten minutes"), None);
        assert_eq!(hear("Forty or fifty?"), None);
        let won = Event::Found {
            number: 42,
            tries: 4,
        };
        assert_eq!(hear("Forty-two!"), Some(won));
        assert_eq!(
            super::tests::game(8).hear("I give up", english),
            Some(Event::GaveUp(8))
        );
        assert!(Event::Higher(25).note(english).contains("higher than 25"));
        assert_eq!(Event::Lower(50).bubble(english), "Lower than 50!");
    }

    #[test]
    fn a_whole_game() {
        let mut game = game(42);
        assert_eq!(game.hear("Fünfzig?", Language::De), Some(Event::Lower(50)));
        assert_eq!(
            game.hear("Ist es die 25?", Language::De),
            Some(Event::Higher(25))
        );
        assert_eq!(
            game.hear("200", Language::De),
            Some(Event::OutOfRange(Range::default()))
        );
        assert_eq!(game.hear("Hm, 40 oder 41?", Language::De), None);
        assert_eq!(
            game.hear("Stell einen Timer auf 10 Minuten.", Language::De),
            None
        );
        let won = Event::Found {
            number: 42,
            tries: 3,
        };
        assert_eq!(game.hear("Zweiundvierzig!", Language::De), Some(won));
        assert_eq!(game.hear("42", Language::De), None, "the game is over");
    }

    #[test]
    fn ends_without_a_winner() {
        assert_eq!(
            game(8).hear("Ich gebe auf.", Language::De),
            Some(Event::GaveUp(8))
        );
        let mut game = game(8);
        for _ in 0..PATIENCE {
            assert_eq!(game.hear("Wie wird das Wetter?", Language::De), None);
        }
        assert_eq!(game.hear("Acht", Language::De), None, "forgotten");
    }

    #[test]
    fn the_number_is_in_range() {
        let range = Range {
            lowest: 5,
            highest: 7,
        };
        let mut drawn = std::collections::BTreeSet::new();
        for _ in 0..2000 {
            drawn.insert(range.draw().expect("random"));
        }
        assert_eq!(drawn.into_iter().collect::<Vec<_>>(), [5, 6, 7]);
    }

    #[test]
    fn hears_the_range() {
        for (text, lowest, highest) in [
            ("Give me a number", 1, 100),
            ("Pick a number between 5 and 20", 5, 20),
            ("a number from one to ten", 1, 10),
            ("a number from twenty to thirty-five", 20, 35),
            ("a number up to 1,000", 1, 1000),
            ("eine Zahl von 1 bis 10.000", 1, 10_000),
            ("eine Zahl zwischen zehn und siebenunddreißig", 10, 37),
            ("eine Zahl von 20 bis 10", 10, 20),
            ("un número del 1 al 6", 1, 6),
            ("a number from 7 to 7", 1, 100),
            ("a number up to 99999999999", 1, 100),
        ] {
            assert_eq!(Range::hear(text), Range { lowest, highest }, "{text}");
        }
    }

    #[test]
    fn gives_a_number_when_asked() {
        for text in [
            "Give me a number.",
            "Can you tell me a random number?",
            "Pick a number between 1 and 10",
            "I need a random number",
            "Another number, a random number",
            "Guess a number",
            "Can you guess a number between 1 and 10?",
            "Can you think of a random number?",
            "Think of a number and tell me",
            "I want a number",
            "Nenn mir eine Zahl von 1 bis 10",
        ] {
            assert!(Picked::hear(text, Language::En).is_some(), "{text}");
            assert_eq!(Game::default().hear(text, Language::En), None, "{text}");
        }
        for text in [
            "Nenn mir eine Zahl",
            "Sag mal eine Zahl zwischen 1 und 10",
            "Ich brauche eine Zufallszahl",
            "Kannst du mir eine zufällige Zahl geben?",
            "Rate mal eine Zahl",
            "Ich will eine Zahl",
            "Denk dir eine Zahl aus und sag sie mir",
        ] {
            assert!(Picked::hear(text, Language::De).is_some(), "{text}");
            assert_eq!(Game::default().hear(text, Language::De), None, "{text}");
        }
        for text in [
            "Think of a number",
            "Give me a number and I guess it",
            "What number comes after twelve?",
            "Tell me a number of things about cats",
            "Give me your phone number",
            "I pick a number, you guess",
            "Is it number 5?",
            "I want to guess a number",
            "Let me guess a number",
            "Can you think of a number and I guess it?",
            "Think of a number and tell me if I'm right",
            "Let's play guess the number",
            "Ich nenne dir eine Zahl",
            "Denk dir eine Zahl aus",
            "Welche Zahl kommt nach zwölf?",
        ] {
            assert_eq!(Picked::hear(text, Language::En), None, "{text}");
        }
        let picked = Picked(37);
        for language in Language::ALL {
            assert!(picked.line(language).contains("37"), "{language:?}");
            assert!(picked.note(language).contains("37"), "{language:?}");
        }
    }

    #[test]
    fn plays_in_the_wanted_range() {
        let mut game = Game::default();
        let range = Range {
            lowest: 1,
            highest: 10,
        };
        let started = game.hear("Think of a number between 1 and 10", Language::En);
        assert_eq!(started, Some(Event::Started(range)));
        assert_eq!(
            game.hear("50", Language::En),
            Some(Event::OutOfRange(range))
        );
        for language in Language::ALL {
            for event in [Event::Started(range), Event::OutOfRange(range)] {
                let line = event.bubble(language);
                assert!(line.contains("10") && !line.contains('{'), "{line}");
            }
        }
    }

    #[test]
    fn hints_do_not_give_it_away() {
        assert!(
            Event::Higher(25)
                .note(Language::De)
                .contains("größer als 25")
        );
        assert!(
            Event::Lower(50)
                .bubble(Language::De)
                .contains("Kleiner als 50")
        );
    }
}
