//! "Guess my number" by voice or text. Runs without the model, which cannot
//! keep a number secret from itself: the daemon draws it, compares every
//! guess and only tells the model how to answer. Understands German and, unless
//! the figure speaks German, English.

use nudgeling_brain::companion::lines::{self, fill};
use nudgeling_protocol::{Gesture, Language, UiLanguage};

/// Highest number; the lowest is 1.
const HIGHEST: u32 = 100;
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

/// What happened in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The buddy thought of a number.
    Started,
    /// No number of this game.
    OutOfRange,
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
            UiLanguage::De => self.german_note(),
            UiLanguage::En => self.english_note(language),
        }
    }

    fn english_note(self, language: Language) -> String {
        let only = |answer: &str| format!("Answer only, in {}: “{answer}”", language.name());
        let what = match self {
            Self::Started => format!(
                "You just thought of a secret number from 1 to {HIGHEST}. Ask the user to guess \
                 and do not name any number as solution or hint."
            ),
            Self::OutOfRange => format!(
                "That does not count. {}",
                only(&format!("My number is between 1 and {HIGHEST}."))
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
            Self::Started => format!(
                "Du hast dir gerade eine geheime Zahl von 1 bis {HIGHEST} ausgedacht. Fordere den \
                 Nutzer zum Raten auf und nenne selbst keine Zahl als Lösung oder Tipp."
            ),
            Self::OutOfRange => {
                format!(
                    "Das zählt nicht. Antworte nur: „Meine Zahl liegt zwischen 1 und {HIGHEST}.“"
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
            Self::Started => (&lines.guess_start, HIGHEST),
            Self::OutOfRange => (&lines.guess_range, HIGHEST),
            Self::Higher(guess) => (&lines.guess_higher, guess),
            Self::Lower(guess) => (&lines.guess_lower, guess),
            Self::Found { number, .. } => (&lines.guess_right, number),
            Self::GaveUp(number) => (&lines.guess_was, number),
        };
        let number = number.to_string();
        fill(line, &[("{highest}", &number), ("{number}", &number)])
    }

    /// Goes with it.
    #[must_use]
    pub const fn gesture(self) -> Option<Gesture> {
        match self {
            Self::Started => Some(Gesture::Think),
            Self::Found { .. } => Some(Gesture::Cheer),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Secret {
    number: u32,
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
    pub fn start(&mut self) -> Option<Event> {
        self.secret = Some(Secret {
            number: draw()?,
            tries: 0,
            patience: PATIENCE,
        });
        Some(Event::Started)
    }

    /// What `text` does in the game, if anything.
    pub fn hear(&mut self, text: &str, language: Language) -> Option<Event> {
        let english = language != Language::De;
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if asks_to_play(&words) || english && asks_to_play_in_english(&words) {
            return self.start();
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
        if !(1..=HIGHEST).contains(&guess) {
            return Some(Event::OutOfRange);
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
    let index = |list: &[&str], word: &str| {
        let at = list.iter().position(|w| !w.is_empty() && *w == word)?;
        u32::try_from(at).ok()
    };
    let mut found = None;
    let mut rest = words;
    while let [word, more @ ..] = rest {
        rest = more;
        let next = rest.first().copied().unwrap_or_default();
        let number = if matches!(*word, "a" | "one") && next == "hundred" {
            rest = &rest[1..];
            Some(100)
        } else if let Some(tens) = index(&TENS_EN, word) {
            let unit = index(&UNITS_EN, next).filter(|n| (1..10).contains(n));
            rest = &rest[usize::from(unit.is_some())..];
            Some(tens * 10 + unit.unwrap_or(0))
        } else {
            index(&UNITS_EN, word).or_else(|| word.parse().ok())
        };
        match number {
            Some(n) if found.is_none() => found = Some(n),
            None if FILLERS_EN.contains(word) => {}
            _ => return None,
        }
    }
    found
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

/// Fairly drawn; `None` without a source of randomness.
fn draw() -> Option<u32> {
    loop {
        let mut byte = [0_u8];
        getrandom::fill(&mut byte).ok()?;
        // 200 of the 256 values divide evenly.
        if byte[0] < 200 {
            return Some(u32::from(byte[0]) % HIGHEST + 1);
        }
    }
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
                Some(Event::Started),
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
            assert_eq!(event, Some(Event::Started), "{text}");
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
        assert_eq!(game.hear("200", Language::De), Some(Event::OutOfRange));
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
        for _ in 0..2000 {
            assert!((1..=HIGHEST).contains(&draw().expect("random")));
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
