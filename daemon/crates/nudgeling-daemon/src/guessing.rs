//! "Guess my number" by voice or text. Runs without the model, which cannot
//! keep a number secret from itself: the daemon draws it, compares every
//! guess and only tells the model how to answer.

use nudgeling_protocol::Gesture;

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
    pub fn note(self) -> String {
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
    pub fn bubble(self) -> String {
        match self {
            Self::Started => format!("Meine Zahl: 1 bis {HIGHEST} …"),
            Self::OutOfRange => format!("Nur 1 bis {HIGHEST}!"),
            Self::Higher(guess) => format!("Größer als {guess}!"),
            Self::Lower(guess) => format!("Kleiner als {guess}!"),
            Self::Found { number, .. } => format!("{number}, richtig!"),
            Self::GaveUp(number) => format!("Es war die {number}."),
        }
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
    /// What `text` does in the game, if anything.
    pub fn hear(&mut self, text: &str) -> Option<Event> {
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if asks_to_play(&words) {
            self.secret = Some(Secret {
                number: draw()?,
                tries: 0,
                patience: PATIENCE,
            });
            return Some(Event::Started);
        }
        let secret = self.secret.as_mut()?;
        if gives_up(&words) {
            return self.secret.take().map(|s| Event::GaveUp(s.number));
        }
        let mut numbers = words.iter().filter_map(|w| number(w));
        let guess = match (numbers.next(), numbers.next()) {
            (Some(guess), None)
                if words
                    .iter()
                    .all(|w| FILLERS.contains(w) || number(w).is_some()) =>
            {
                guess
            }
            _ => {
                secret.patience -= 1;
                if secret.patience == 0 {
                    self.secret = None;
                }
                return None;
            }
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
            assert_eq!(Game::default().hear(text), Some(Event::Started), "{text}");
        }
        for text in [
            "Ich denke mir eine Zahl aus, rate mal.",
            "Welche Zahl kommt nach zwölf?",
            "Fünfzig",
            "Ich mag kein Zahlenraten.",
        ] {
            assert_eq!(Game::default().hear(text), None, "{text}");
        }
    }

    #[test]
    fn a_whole_game() {
        let mut game = game(42);
        assert_eq!(game.hear("Fünfzig?"), Some(Event::Lower(50)));
        assert_eq!(game.hear("Ist es die 25?"), Some(Event::Higher(25)));
        assert_eq!(game.hear("200"), Some(Event::OutOfRange));
        assert_eq!(game.hear("Hm, 40 oder 41?"), None);
        assert_eq!(game.hear("Stell einen Timer auf 10 Minuten."), None);
        let won = Event::Found {
            number: 42,
            tries: 3,
        };
        assert_eq!(game.hear("Zweiundvierzig!"), Some(won));
        assert_eq!(game.hear("42"), None, "the game is over");
    }

    #[test]
    fn ends_without_a_winner() {
        assert_eq!(game(8).hear("Ich gebe auf."), Some(Event::GaveUp(8)));
        let mut game = game(8);
        for _ in 0..PATIENCE {
            assert_eq!(game.hear("Wie wird das Wetter?"), None);
        }
        assert_eq!(game.hear("Acht"), None, "forgotten");
    }

    #[test]
    fn the_number_is_in_range() {
        for _ in 0..2000 {
            assert!((1..=HIGHEST).contains(&draw().expect("random")));
        }
    }

    #[test]
    fn hints_do_not_give_it_away() {
        assert!(Event::Higher(25).note().contains("größer als 25"));
        assert!(Event::Lower(50).bubble().contains("Kleiner als 50"));
    }
}
