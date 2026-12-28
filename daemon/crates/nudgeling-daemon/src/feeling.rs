//! How a sentence is meant. The language model writes it in brackets before the
//! sentence (`[happy]`); face, voice and hands follow it, and the user never
//! sees or hears the word itself.

use nudgeling_protocol::MoodLabel;
use nudgeling_protocol::{Expression, Language};

/// What a sentence can be said with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feeling {
    /// Nothing special.
    Neutral,
    /// Glad.
    Happy,
    /// Can hardly wait.
    Excited,
    /// Wants to know.
    Curious,
    /// Pulls the user's leg.
    Teasing,
    /// Did not expect that.
    Surprised,
    /// Fond of the user.
    Tender,
    /// Feels sorry.
    Sad,
    /// Afraid for the user.
    Worried,
    /// Embarrassed.
    Shy,
    /// Pleased with itself.
    Proud,
    /// Does not like that.
    Annoyed,
    /// Weighs its words.
    Thoughtful,
}

/// The words for them, the one of the prompt first. Now and then a model
/// takes another one or that of its own language.
const WORDS: [(Feeling, &[&str]); 13] = [
    (Feeling::Neutral, &["neutral", "calm", "ruhig"]),
    (
        Feeling::Happy,
        &[
            "happy",
            "cheerful",
            "joyful",
            "glücklich",
            "fröhlich",
            "froh",
        ],
    ),
    (Feeling::Excited, &["excited", "aufgeregt", "begeistert"]),
    (Feeling::Curious, &["curious", "neugierig"]),
    (
        Feeling::Teasing,
        &[
            "teasing",
            "playful",
            "cheeky",
            "frech",
            "neckend",
            "verspielt",
        ],
    ),
    (Feeling::Surprised, &["surprised", "überrascht"]),
    (
        Feeling::Tender,
        &["tender", "warm", "loving", "liebevoll", "zärtlich", "sanft"],
    ),
    (Feeling::Sad, &["sad", "traurig"]),
    (Feeling::Worried, &["worried", "concerned", "besorgt"]),
    (
        Feeling::Shy,
        &["shy", "embarrassed", "schüchtern", "verlegen"],
    ),
    (Feeling::Proud, &["proud", "stolz"]),
    (
        Feeling::Annoyed,
        &["annoyed", "angry", "grumpy", "genervt", "wütend"],
    ),
    // The first one is what the model reads: "thoughtful" begins like the mark
    // Gemma puts before its thinking, and it got lost in that.
    (
        Feeling::Thoughtful,
        &["pensive", "thoughtful", "thought", "nachdenklich"],
    ),
];

impl Feeling {
    fn from_word(word: &str) -> Option<Self> {
        let word = word.trim().to_lowercase();
        WORDS
            .iter()
            .find(|(_, words)| words.contains(&word.as_str()))
            .map(|(feeling, _)| *feeling)
    }

    /// The word the model knows it by.
    #[must_use]
    pub fn word(self) -> &'static str {
        (WORDS.iter().find(|(feeling, _)| *feeling == self)).map_or("neutral", |(_, w)| w[0])
    }

    /// The face that goes with it and how strongly it shows.
    #[must_use]
    pub const fn face(self) -> Option<(Expression, f32)> {
        use Expression as E;
        match self {
            Self::Neutral => None,
            Self::Happy => Some((E::Happy, 0.65)),
            Self::Excited => Some((E::Happy, 0.9)),
            Self::Curious => Some((E::Doubt, 0.45)),
            Self::Teasing => Some((E::Smirk, 0.75)),
            Self::Surprised => Some((E::Surprised, 0.6)),
            Self::Tender => Some((E::Relaxed, 0.6)),
            Self::Sad => Some((E::Sad, 0.65)),
            Self::Worried => Some((E::Sad, 0.4)),
            Self::Shy => Some((E::Relaxed, 0.35)),
            Self::Proud => Some((E::Smirk, 0.5)),
            Self::Annoyed => Some((E::Angry, 0.55)),
            Self::Thoughtful => Some((E::Squint, 0.4)),
        }
    }

    /// Whether its cheeks turn red.
    #[must_use]
    pub const fn blushes(self) -> bool {
        matches!(self, Self::Shy)
    }

    /// Factor on the size of what its hands do meanwhile.
    #[must_use]
    pub const fn liveliness(self) -> f32 {
        match self {
            Self::Excited => 1.35,
            Self::Happy | Self::Surprised | Self::Annoyed | Self::Proud => 1.15,
            Self::Neutral | Self::Curious | Self::Teasing => 1.0,
            Self::Worried | Self::Thoughtful => 0.75,
            Self::Tender | Self::Sad | Self::Shy => 0.6,
        }
    }

    /// How the voice says it; a tired voice stays tired.
    #[must_use]
    pub const fn style(self, mood: MoodLabel) -> Option<&'static str> {
        let is_sleepy = matches!(mood, MoodLabel::Sleepy);
        Some(match self {
            Self::Neutral => return None,
            Self::Happy if is_sleepy => "happy but sleepy, soft",
            Self::Happy => "happy, with a smile",
            Self::Excited if is_sleepy => "pleased but sleepy",
            Self::Excited => "excited, energetic",
            Self::Curious => "curious, interested",
            Self::Teasing => "playful, teasing, with a smirk",
            Self::Surprised => "surprised, astonished",
            Self::Tender => "tender, warm and soft",
            Self::Sad => "sad, quiet",
            Self::Worried => "worried, caring",
            Self::Shy => "shy, a little embarrassed, quiet",
            Self::Proud => "proud, confident",
            Self::Annoyed => "annoyed, a little grumpy",
            Self::Thoughtful => "thoughtful, slower",
        })
    }
}

const GUIDE: &str = "\n\nBeginne jeden Satz mit einem Gefühl in eckigen Klammern, das zu seinem \
    Inhalt passt, immer mit dem englischen Wort: ";
const GUIDE_END: &str = ". Beispiel: „[surprised] Echt, schon fertig? [proud] Ich wusste, dass du \
    das schaffst.“ Die Klammern steuern nur dein Gesicht und deine Stimme, der Nutzer sieht und \
    hört sie nicht. Sprich nie darüber. Nimm das Gefühl, das wirklich passt, nicht immer dasselbe.";
const GUIDE_EN: &str = "\n\nBegin every sentence with a feeling in square brackets that fits what \
    it says, always one of these words: ";
const GUIDE_END_EN: &str = ". Example: “[surprised] Really, done already? [proud] I knew you could \
    do it.” The brackets only control your face and your voice, the user neither sees nor hears \
    them. Never talk about them. Take the feeling that really fits, not always the same one.";

/// Tells the model about it, for the system prompt.
#[must_use]
pub fn guide(language: Language) -> String {
    let prompts = language.of_prompts();
    let words: Vec<_> = WORDS.iter().map(|(_, words)| words[0]).collect();
    format!(
        "{}{}{}",
        prompts.pick(GUIDE, GUIDE_EN),
        words.join(", "),
        prompts.pick(GUIDE_END, GUIDE_END_EN)
    )
}

/// A part of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// To be said.
    Text(String),
    /// How everything from here on is meant.
    Feels(Feeling),
}

/// Longer brackets are part of the text.
const LONGEST_WORD: usize = 20;

/// Finds the feelings in an answer that comes in pieces.
#[derive(Debug, Default)]
pub struct Parts {
    /// An open bracket and what stands in it so far.
    open: String,
}

impl Parts {
    /// The next piece of the answer.
    pub fn push(&mut self, piece: &str) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut text = String::new();
        for c in piece.chars() {
            if self.open.is_empty() {
                if c == '[' {
                    self.open.push(c);
                } else {
                    text.push(c);
                }
                continue;
            }
            if c == ']' {
                let word = std::mem::take(&mut self.open);
                // A word that is none of them is a stage direction: "[laughs]".
                if let Some(feeling) = Feeling::from_word(&word[1..]) {
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    parts.push(Part::Feels(feeling));
                }
                continue;
            }
            let goes_on = c.is_alphabetic() && self.open.chars().count() <= LONGEST_WORD;
            if goes_on {
                self.open.push(c);
            } else {
                text.push_str(&std::mem::take(&mut self.open));
                if c == '[' {
                    self.open.push(c);
                } else {
                    text.push(c);
                }
            }
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        parts
    }
}

/// So often the same one in a row is no answer any more.
const STUCK_AFTER: usize = 4;

/// The model only repeats the same bracket, without a word in between. Gemma
/// does that at times and would go on for a minute.
#[must_use]
pub fn is_stuck(text: &str) -> bool {
    let mut rest = text.trim_end();
    let mut last = None;
    for _ in 0..STUCK_AFTER {
        let Some(inner) = rest.strip_suffix(']') else {
            return false;
        };
        let Some((before, word)) = inner.rsplit_once('[') else {
            return false;
        };
        if last.is_some_and(|last| last != word) {
            return false;
        }
        last = Some(word);
        rest = before.trim_end();
    }
    true
}

/// `text` without the feelings.
#[must_use]
pub fn without(text: &str) -> String {
    let parts = Parts::default().push(text).into_iter();
    let text: String = parts
        .filter_map(|part| match part {
            Part::Text(text) => Some(text),
            Part::Feels(_) => None,
        })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_bracket_over_and_over_is_no_answer() {
        assert!(is_stuck("[thought]\n[thought]\n[thought]\n[thought]\n"));
        assert!(is_stuck("Na gut. [shy] [shy] [shy] [shy]"));
        assert!(!is_stuck("[thought]\n[thought]\n[thought]\n"));
        assert!(!is_stuck("[shy] Na. [shy] Ja. [shy] Gut. [shy]"));
        assert!(!is_stuck("[shy] [sad] [shy] [sad]"));
        assert!(!is_stuck(""));
    }

    fn read(pieces: &[&str]) -> Vec<Part> {
        let mut parts = Parts::default();
        let mut read: Vec<Part> = Vec::new();
        for part in pieces.iter().flat_map(|p| parts.push(p)) {
            match (read.last_mut(), part) {
                (Some(Part::Text(before)), Part::Text(text)) => before.push_str(&text),
                (_, part) => read.push(part),
            }
        }
        read
    }

    fn text(text: &str) -> Part {
        Part::Text(text.into())
    }

    #[test]
    fn finds_feelings_however_the_answer_is_cut() {
        let expected = [
            Part::Feels(Feeling::Surprised),
            text(" Echt? "),
            Part::Feels(Feeling::Proud),
            text(" Super!"),
        ];
        let answer = "[surprised] Echt? [Proud] Super!";
        assert_eq!(read(&[answer]), expected);
        let letters: Vec<String> = answer.chars().map(String::from).collect();
        let letters: Vec<&str> = letters.iter().map(String::as_str).collect();
        assert_eq!(read(&letters), expected);
    }

    #[test]
    fn knows_other_words_and_drops_stage_directions() {
        assert_eq!(
            read(&["[fröhlich] Hallo [lacht] du"]),
            [Part::Feels(Feeling::Happy), text(" Hallo  du")]
        );
    }

    #[test]
    fn leaves_other_brackets_alone() {
        for other in ["a[0] = 1", "[siehe oben] Ja", "[[x", "[1]", "ein [ allein"] {
            let read = read(&[other, " Ende."]);
            assert_eq!(read, [text(&format!("{other} Ende."))], "{other}");
        }
    }

    #[test]
    fn takes_them_out_of_a_text() {
        assert_eq!(
            without("[happy] Na du! [curious] Was gibt's?"),
            "Na du! Was gibt's?"
        );
    }

    #[test]
    fn every_feeling_has_a_word_of_its_own() {
        for (feeling, words) in WORDS {
            assert_eq!(feeling.word(), words[0]);
            for word in words {
                assert_eq!(Feeling::from_word(word), Some(feeling));
            }
        }
        assert!(guide(Language::De).contains("happy, excited, curious"));
    }

    #[test]
    fn a_tired_voice_stays_tired() {
        assert!((Feeling::Excited.style(MoodLabel::Sleepy)).is_some_and(|s| s.contains("sleepy")));
        assert_eq!(Feeling::Neutral.style(MoodLabel::Calm), None);
    }
}
