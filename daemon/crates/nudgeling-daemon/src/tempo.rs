//! How fast this computer makes speech, as measured while it does.
//!
//! On a graphics card inside the processor a sentence takes about as long to
//! make as to say, and longer while the language model writes. Then answers
//! become shorter and the two take turns.

use std::sync::{Mutex, PoisonError};

use nudgeling_protocol::Language;
use nudgeling_voice::chunker::length;

/// Shorter sounds say little: what comes before the first one weighs too much.
const LEAST_SECS: f32 = 0.8;
/// Speech made less than this many times faster than it plays is slow ...
const SLOW: f32 = 1.2;
/// ... until it is this fast again.
const FAST: f32 = 1.6;
/// Until it is known: seconds per letter.
const PER_LETTER: f32 = 0.08;
/// A sentence can turn out this much longer than expected.
const MARGIN: f32 = 1.3;
/// Its last piece takes longer by so many seconds of speech.
const LAST_PIECE: f32 = 0.25;

/// What was measured last.
#[derive(Debug, Default)]
pub struct Tempo(Mutex<Measured>);

#[derive(Debug, Clone, Copy, Default)]
struct Measured {
    /// Seconds of speech per second of work.
    speed: Option<f32>,
    per_letter: Option<f32>,
    is_slow: bool,
}

/// Later ones count as much as all before.
fn blend(before: Option<f32>, now: f32) -> f32 {
    before.map_or(now, |before| f32::midpoint(before, now))
}

#[allow(clippy::cast_precision_loss)]
fn letters(text: &str) -> f32 {
    text.chars().count() as f32
}

/// No voice needs more seconds than this for `text`. One that does has lost the
/// text and makes up words. Measured: up to 0.09 seconds per letter in long
/// sentences, 3.5 seconds for two slow words.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn longest(text: &str) -> f32 {
    const PAUSES: f32 = 4.0;
    const PER_LETTER: f32 = 0.12;
    /// "1984" is four signs, but many syllables.
    const PER_DIGIT: f32 = 0.5;
    let digits = text.chars().filter(char::is_ascii_digit).count() as f32;
    PAUSES + length(text) as f32 * PER_LETTER + digits * PER_DIGIT
}

impl Tempo {
    fn now(&self) -> Measured {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `made` seconds of speech for `text` took `took` seconds.
    pub fn measured(&self, text: &str, made: f32, took: f32) {
        if made < LEAST_SECS || took <= 0.0 || text.is_empty() {
            return;
        }
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let speed = blend(now.speed, made / took);
        now.speed = Some(speed);
        now.per_letter = Some(blend(now.per_letter, made / letters(text)));
        let is_slow = speed < if now.is_slow { FAST } else { SLOW };
        if is_slow != now.is_slow {
            now.is_slow = is_slow;
            tracing::info!(speed, is_slow, "how fast the voice is made");
        }
    }

    /// Forgets how fast it was: the programs have started anew.
    pub fn forget(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Measured::default();
    }

    /// The voice hardly keeps up with what it says.
    #[must_use]
    pub fn is_slow(&self) -> bool {
        self.now().is_slow
    }

    /// Whether `text` can begin to play without stopping in the middle, though
    /// it is not made well ahead: `made` seconds of it took `took` seconds.
    #[must_use]
    pub fn will_keep_up(&self, text: &str, made: f32, took: f32) -> bool {
        if made < LEAST_SECS || took <= 0.0 {
            return false;
        }
        let per_letter = self.now().per_letter.unwrap_or(PER_LETTER);
        let left = (letters(text) * per_letter * MARGIN + LAST_PIECE - made).max(0.0);
        left * took / made <= made
    }
}

/// Whether the user wants to hear more than a few sentences: a story, a poem,
/// a thorough explanation. The language model also decides for itself; this
/// helps small ones, and languages without words here rely on it.
#[must_use]
pub fn asks_for_more(text: &str, language: Language) -> bool {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    let has_pair = |any: &[[&str; 2]]| words.windows(2).any(|w| any.iter().any(|p| p == w));
    if language == Language::De {
        let refuses = has(&["kurz", "kurze", "kurzes", "kurzen", "keine", "kein"]);
        let tells = has(&[
            "erzähl",
            "erzähle",
            "erzählst",
            "erzählen",
            "erfinde",
            "erfind",
            "schreib",
            "dichte",
            "will",
            "möchte",
            "hören",
            "kennst",
            "noch",
        ]);
        let piece = has(&[
            "geschichte",
            "geschichten",
            "märchen",
            "gedicht",
            "sage",
            "legende",
            "gutenachtgeschichte",
            "gruselgeschichte",
        ]);
        return !refuses
            && (tells && piece
                || has(&["ausführlich", "ausführlicher", "detailliert"])
                || has_pair(&[
                    ["erzähl", "mehr"],
                    ["erzähle", "mehr"],
                    ["mehr", "erzählen"],
                    ["erzähl", "weiter"],
                    ["erzähle", "weiter"],
                    ["geschichte", "weiter"],
                    ["im", "detail"],
                    ["genauer", "erklären"],
                ]));
    }
    let refuses = has(&["short", "brief", "briefly", "no"]);
    let tells = has(&[
        "tell", "make", "invent", "write", "want", "hear", "know", "another",
    ]);
    let piece = has(&["story", "stories", "tale", "fairytale", "poem", "legend"]);
    !refuses
        && (tells && piece
            || has(&["thoroughly"])
            || has_pair(&[
                ["in", "detail"],
                ["me", "more"],
                ["story", "continue"],
                ["keep", "telling"],
            ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Hallo, da bin ich wieder.";

    #[test]
    fn a_voice_that_lost_the_text_is_told_from_a_slow_one() {
        // As measured with Qwen3-TTS: the same sentence, right and lost.
        let text = "Elara war keine gewöhnliche Fee, denn sie hatte die Gabe, die Farben der \
                    Blumen mit ihrem Lachen zu verändern.";
        assert!((10.0..20.0).contains(&longest(text)));
        assert!(longest("Das freut mich.") > 4.0);
        assert!(longest("1984") > 5.0);
        assert!(longest("おはようございます") > 5.0);
    }

    #[test]
    fn notices_a_slow_voice_and_a_faster_one_later() {
        let tempo = Tempo::default();
        assert!(!tempo.is_slow(), "nothing known yet");
        tempo.measured(TEXT, 0.3, 9.0);
        assert!(!tempo.is_slow(), "too short to tell");
        tempo.measured(TEXT, 2.0, 2.2);
        assert!(tempo.is_slow());
        tempo.measured(TEXT, 2.0, 1.2);
        assert!(tempo.is_slow(), "not back and forth");
        for _ in 0..4 {
            tempo.measured(TEXT, 2.0, 0.6);
        }
        assert!(!tempo.is_slow());
        tempo.measured(TEXT, 2.0, 20.0);
        assert!(!tempo.is_slow(), "a single one");
        tempo.measured(TEXT, 2.0, 20.0);
        assert!(tempo.is_slow());
        tempo.forget();
        assert!(!tempo.is_slow());
    }

    #[test]
    fn begins_once_the_rest_is_made_in_time() {
        let tempo = Tempo::default();
        // 25 letters, about 2 s, with the margin 2.6 s.
        assert!(!tempo.will_keep_up(TEXT, 0.9, 0.9), "2 s are missing");
        assert!(tempo.will_keep_up(TEXT, 1.5, 1.5));
        assert!(!tempo.will_keep_up(TEXT, 1.4, 2.8), "twice as slow");
        assert!(!tempo.will_keep_up(TEXT, 0.5, 0.1), "hardly anything yet");
        assert!(tempo.will_keep_up("Ja!", 0.9, 9.0), "that must be all");
    }

    #[test]
    fn hears_who_wants_more() {
        for text in [
            "Erzähl mir eine Geschichte!",
            "Kannst du mir ein Märchen erzählen?",
            "Ich möchte noch eine Geschichte hören.",
            "Erklär mir das bitte ausführlich.",
            "Erzähl mehr davon",
            "Wie geht die Geschichte weiter?",
        ] {
            assert!(asks_for_more(text, Language::De), "{text}");
        }
        for text in [
            "Wie spät ist es?",
            "Das ist eine alte Geschichte.",
            "Erzähl mir eine ganz kurze Geschichte.",
            "Erzähl mir keine Märchen!",
            "Ich habe in Geschichte eine Zwei.",
        ] {
            assert!(!asks_for_more(text, Language::De), "{text}");
        }
        for text in [
            "Tell me a story",
            "Explain that in detail, please.",
            "Tell me more!",
        ] {
            assert!(asks_for_more(text, Language::En), "{text}");
        }
        for text in ["What time is it?", "Tell me a short story.", "Long story."] {
            assert!(!asks_for_more(text, Language::En), "{text}");
        }
    }
}
