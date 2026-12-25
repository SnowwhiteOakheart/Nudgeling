//! Optional: answer the microphone only after being called by name.
//!
//! Works on the transcript, so any name goes and nothing else has to listen.
//! After a turn the buddy stays attentive for a while, a conversation does not
//! need the name in every sentence.

use std::time::{Duration, Instant};

/// This long after a turn the name is not needed.
const ATTENTIVE: Duration = Duration::from_secs(30);

/// Decides whether an utterance is meant for the buddy.
#[derive(Debug, Clone)]
pub struct WakeWord {
    /// Letters and digits only, lower case.
    names: Vec<String>,
    /// Otherwise every utterance counts, whatever the names.
    required: bool,
    attentive_until: Option<Instant>,
}

impl WakeWord {
    /// Without `names` every utterance counts.
    #[must_use]
    pub fn new(names: &[String]) -> Self {
        let mut new = Self {
            names: Vec::new(),
            required: true,
            attentive_until: None,
        };
        new.set_names(names);
        new
    }

    /// Answers to these from now on.
    pub fn set_names(&mut self, names: &[String]) {
        let names = names.iter().map(|name| plain(name));
        self.names = names.filter(|name| !name.is_empty()).collect();
    }

    /// Whether it has to be called at all.
    pub const fn set_required(&mut self, required: bool) {
        self.required = required;
    }

    /// Whether everything said now is meant for the buddy.
    #[must_use]
    pub fn is_attentive(&self, now: Instant) -> bool {
        !self.required
            || self.names.is_empty()
            || self.attentive_until.is_some_and(|until| now < until)
    }

    /// Whether `text` is meant for the buddy.
    #[must_use]
    pub fn accepts(&self, text: &str, now: Instant) -> bool {
        self.is_attentive(now) || self.is_called(text)
    }

    /// The buddy or the user just said something to the other.
    pub fn talked(&mut self, now: Instant) {
        self.attentive_until = Some(now + ATTENTIVE);
    }

    /// Whether a name occurs, also slightly misheard or cut in two.
    fn is_called(&self, text: &str) -> bool {
        // Chinese and Japanese have no spaces around a name.
        let is_glyph = |c: char| c >= '\u{2E80}';
        if self
            .names
            .iter()
            .any(|n| n.contains(is_glyph) && plain(text).contains(n.as_str()))
        {
            return true;
        }
        let words: Vec<String> = text
            .split(|c: char| c.is_whitespace() || is_glyph(c))
            .map(plain)
            .filter(|w| !w.is_empty())
            .collect();
        self.names.iter().any(|name| {
            // One wrong letter in four. Short names have to match exactly,
            // "mir" would be "Mira".
            let tolerance = match name.chars().count() {
                0..6 => 0,
                letters => letters / 4,
            };
            (1..=3).any(|n| {
                words
                    .windows(n)
                    .any(|w| distance(&w.concat(), name) <= tolerance)
            })
        })
    }
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Levenshtein distance.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let replaced = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_letters_that_differ() {
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("mira", "mira"), 0);
    }

    #[test]
    fn hears_its_name() {
        let wake = WakeWord::new(&["Nudgeling".into(), "Mia".into()]);
        let now = Instant::now();
        for text in [
            "Hey Nudgeling, wie spät ist es?",
            "Nudgling, tanz mal!",
            "Sag mal, Nudge Ling, bist du müde?",
            "Mia?",
            "你好Nudgeling，早上好",
        ] {
            assert!(wake.accepts(text, now), "{text}");
        }
        for text in [
            "Wie spät ist es?",
            "Die Nudeln sind fertig.",
            "Meine Mama kommt.",
            "Das ist eine Mine.",
        ] {
            assert!(!wake.accepts(text, now), "{text}");
        }
        let wake = WakeWord::new(&["小美".into()]);
        assert!(wake.accepts("你好小美，你在吗？", now));
        assert!(!wake.accepts("你好，你在吗？", now));
    }

    #[test]
    fn short_names_are_no_common_words() {
        let wake = WakeWord::new(&["Mira".into(), "Kiko".into()]);
        let now = Instant::now();
        for text in ["Gib mir das Buch.", "Wir gehen ins Kino."] {
            assert!(!wake.accepts(text, now), "{text}");
        }
        assert!(wake.accepts("Kiko, komm mal!", now));
    }

    #[test]
    fn stays_attentive_for_a_while() {
        let mut wake = WakeWord::new(&["Mira".into()]);
        let now = Instant::now();
        assert!(!wake.is_attentive(now));
        wake.talked(now);
        assert!(wake.accepts("Und morgen?", now + Duration::from_secs(20)));
        assert!(!wake.accepts("Und morgen?", now + Duration::from_secs(40)));
        wake.set_names(&["Lumi".into()]);
        assert!(wake.accepts("Lumi?", now + Duration::from_secs(40)));
        assert!(!wake.accepts("Mira?", now + Duration::from_secs(40)));
        wake.set_required(false);
        assert!(wake.accepts("Und morgen?", now + Duration::from_secs(40)));
    }

    #[test]
    fn off_without_a_name() {
        assert!(WakeWord::new(&[]).accepts("Hallo", Instant::now()));
        assert!(WakeWord::new(&[" ".into()]).accepts("Hallo", Instant::now()));
    }
}
