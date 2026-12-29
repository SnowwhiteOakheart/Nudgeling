//! Kartoffel-Orpheus, a German voice for the speech server (CrispASR).
//!
//! There are two models. `natural` learned from recordings of people and has
//! 19 speakers, but knows no emotions. `synthetic` has four speakers and takes
//! an emotion in front of the text: `Anne - Happy: Schön, dass du da bist.`
//! Neither listens to `instructions` or knows tags like `[laughter]`; of
//! sounds, `synthetic` knows `haha`, `ughh`, `wow`, `wuhuuu` and `ohhh` as
//! words of the text.
//!
//! The server keeps the speaker of its first sentence until it ends.

use nudgeling_protocol::MoodLabel;

use crate::feeling::Feeling;
use crate::noises::Noise;

/// `--backend` of the model with emotions.
pub const SYNTHETIC: &str = "kartoffel-orpheus-de-synthetic";
/// `--backend` of the model with 19 speakers.
pub const NATURAL: &str = "kartoffel-orpheus-de-natural";

const SYNTHETIC_SPEAKERS: [&str; 4] = ["Anne", "Emma", "Luca", "Martin"];
/// Seven women, then twelve men.
const NATURAL_SPEAKERS: [&str; 19] = [
    "Sophie",
    "Marie",
    "Mia",
    "Maria",
    "Sophia",
    "Lina",
    "Lea",
    "Jakob",
    "Anton",
    "Julian",
    "Jan",
    "Alexander",
    "Emil",
    "Ben",
    "Elias",
    "Felix",
    "Jonas",
    "Noah",
    "Maximilian",
];

/// Who can speak with `backend`; empty if it is another one.
#[must_use]
pub fn speakers(backend: &str) -> &'static [&'static str] {
    match backend {
        SYNTHETIC => &SYNTHETIC_SPEAKERS,
        NATURAL => &NATURAL_SPEAKERS,
        _ => &[],
    }
}

/// Whether `backend` takes an emotion in front of the text.
#[must_use]
pub fn takes_emotions(backend: &str) -> bool {
    backend == SYNTHETIC
}

/// The emotion for something that is meant like this in this mood; a tired
/// voice stays tired.
#[must_use]
pub const fn emotion(feeling: Option<Feeling>, mood: MoodLabel) -> &'static str {
    let is_sleepy = matches!(mood, MoodLabel::Sleepy);
    match feeling {
        Some(Feeling::Happy) if is_sleepy => "Calm",
        Some(Feeling::Happy) => "Happy",
        Some(Feeling::Excited) if is_sleepy => "Happy",
        Some(Feeling::Excited) => "Excited",
        Some(Feeling::Curious) => "Neutral",
        Some(Feeling::Teasing) => "Humorous",
        Some(Feeling::Surprised) => "Surprised",
        // "Romantic" and "Fear" would be too much for a friend.
        Some(Feeling::Tender | Feeling::Shy | Feeling::Thoughtful) => "Calm",
        Some(Feeling::Sad | Feeling::Worried) => "Sad",
        Some(Feeling::Proud) => "Proud",
        Some(Feeling::Annoyed) => "Angry",
        Some(Feeling::Neutral) | None => match mood {
            MoodLabel::Cheerful => "Happy",
            MoodLabel::Playful => "Humorous",
            MoodLabel::Excited => "Excited",
            MoodLabel::Calm | MoodLabel::Sleepy => "Calm",
            MoodLabel::Bored => "Neutral",
            MoodLabel::Grumpy => "Angry",
        },
    }
}

/// The emotion for a sound without words.
#[must_use]
pub const fn emotion_of(noise: Noise) -> &'static str {
    match noise {
        Noise::Huff | Noise::Hey => "Angry",
        Noise::Giggle => "Humorous",
        Noise::Whoa | Noise::Gasp => "Surprised",
        Noise::Yawn => "Calm",
        Noise::Sigh => "Sad",
        Noise::Oof => "Neutral",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feelings_win_over_the_mood() {
        assert_eq!(emotion(Some(Feeling::Sad), MoodLabel::Cheerful), "Sad");
        assert_eq!(emotion(None, MoodLabel::Grumpy), "Angry");
        assert_eq!(
            emotion(Some(Feeling::Neutral), MoodLabel::Playful),
            "Humorous"
        );
        assert_eq!(emotion(Some(Feeling::Happy), MoodLabel::Sleepy), "Calm");
    }

    #[test]
    fn only_one_of_the_models_has_emotions() {
        assert_eq!(speakers(NATURAL).len(), 19);
        assert_eq!(speakers(SYNTHETIC).len(), 4);
        assert!(speakers("qwen3-tts-1.7b-customvoice").is_empty());
        assert!(takes_emotions(SYNTHETIC) && !takes_emotions(NATURAL));
    }
}
