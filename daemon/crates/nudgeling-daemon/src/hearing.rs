//! Decides whether the microphone heard the user or only a noise.
//!
//! Whisper always finds words, also in a cough or the hum of a fan. Then it is
//! unsure of them, and mostly they are the same few: thanks from the end of
//! videos, or the names it was told to expect.

use nudgeling_protocol::Language;
use nudgeling_voice::speech::Transcript;

/// Less sure than this it only guesses. What it got right was above, even with
/// noise as loud as the voice (-0.74); noises went down to -1.7.
const GUESSED: f32 = -0.8;
/// For what it likes to make up. Said for real they were above -0.25, from
/// silence and noises below -0.45.
const SURE: f32 = -0.4;

/// What the user said, or `None` if it was probably nobody. `names` are those
/// the server was told to expect.
#[must_use]
pub fn accept(heard: &Transcript, language: Language, names: &[String]) -> Option<String> {
    let text = heard.text.trim();
    if is_hallucination(text) {
        return None;
    }
    let is_made_up = match made_up(text, names) {
        Some(MadeUp::Thanks(code)) if code != language.code() => true,
        Some(_) => heard.confidence.is_some_and(|c| c < SURE),
        None => heard.confidence.is_some_and(|c| c < GUESSED),
    };
    (!is_made_up).then(|| text.to_owned())
}

/// Whether it is only a sound like "hm", or what a hum or a grunt becomes.
/// Nobody stops talking for that.
#[must_use]
pub fn is_only_a_sound(text: &str) -> bool {
    const SOUNDS: &[&str] = &[
        "and", "o", "und", "ah", "aha", "äh", "ähm", "eh", "haha", "hm", "hmm", "huh", "mh", "mhm",
        "mm", "mmm", "oh", "öh", "ooh", "pff", "uh", "uhm", "um",
    ];
    words(text)
        .iter()
        .all(|word| SOUNDS.contains(&word.as_str()))
}

/// Words that often come from noises, but may be meant.
enum MadeUp {
    /// In the language with this code. In another one than the user speaks
    /// nobody said it.
    Thanks(&'static str),
    Other,
}

fn made_up(text: &str, names: &[String]) -> Option<MadeUp> {
    const THANKS: &[(&str, &str)] = &[
        ("vielen dank", "de"),
        ("thank you", "en"),
        ("thank you very much", "en"),
        ("thank you so much", "en"),
        ("merci", "fr"),
        ("gracias", "es"),
        ("grazie", "it"),
        ("obrigado", "pt"),
        ("спасибо", "ru"),
        ("谢谢", "zh"),
        ("謝謝", "zh"),
        ("ありがとうございました", "ja"),
        ("감사합니다", "ko"),
    ];
    const OTHER: &[&str] = &[
        "amen",
        "bye",
        "bye bye",
        "danke",
        "danke schön",
        "ja",
        "musik",
        "música",
        "music",
        "ok",
        "okay",
        "oh",
        "so",
        "tschüss",
        "you",
    ];
    let words = words(text);
    let said = words.join(" ");
    if let Some((_, code)) = THANKS.iter().find(|(thanks, _)| *thanks == said) {
        return Some(MadeUp::Thanks(code));
    }
    let is_name = |word: &String| names.iter().any(|name| self::words(name).contains(word));
    (OTHER.contains(&said.as_str()) || words.iter().all(is_name)).then_some(MadeUp::Other)
}

/// Lower case, without punctuation.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whisper hallucinates these on silence/noise (TV subtitles etc.).
fn is_hallucination(text: &str) -> bool {
    let lower = text.to_lowercase();
    // One Chinese character can be an answer, one letter cannot.
    let letters = lower.chars().filter(|c| c.is_alphanumeric());
    if letters
        .map(|c| if c >= '\u{3040}' { 2 } else { 1 })
        .sum::<usize>()
        < 2
    {
        return true;
    }
    // Captions of sounds: "*Rain*", "[Musik]", "(Applaus)".
    if [('*', '*'), ('[', ']'), ('(', ')')]
        .iter()
        .any(|&(open, close)| lower.trim().starts_with(open) && lower.trim().ends_with(close))
    {
        return true;
    }
    const MARKERS: &[&str] = &[
        "untertitel",
        "vielen dank fürs zuschauen",
        "danke fürs zuschauen",
        "copyright",
        "amara.org",
        "thanks for watching",
        "thank you for watching",
        "subtitles by",
        "sous-titr",
        "subtítulos",
        "sottotitoli",
        "legendas pela",
        "субтитры",
        "продолжение следует",
        "字幕",
        "点赞",
        "ご視聴ありがとうございました",
        "시청해 주셔서 감사합니다",
    ];
    lower.len() < 80 && MARKERS.iter().any(|m| lower.contains(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str, confidence: f32) -> bool {
        let heard = Transcript {
            text: text.into(),
            confidence: Some(confidence),
        };
        accept(&heard, Language::De, &["Mira".into(), "Nudgeling".into()]).is_some()
    }

    #[test]
    fn noises_are_not_the_user() {
        // As the server made them of silence, hiss, rumble and a thud.
        for (text, confidence) in [
            ("Mira.", -0.68),
            ("Vielen Dank.", -0.45),
            ("Okay.", -1.74),
            ("Amen.", -1.19),
            ("Ja.", -1.67),
            ("Ich...", -1.17),
            ("Did a-", -1.10),
            ("Thank you.", -0.1),
        ] {
            assert!(!heard(text, confidence), "{text}");
        }
    }

    #[test]
    fn the_user_is_heard_also_with_noise() {
        for (text, confidence) in [
            ("Danke.", -0.22),
            ("Okay.", -0.26),
            ("Mira!", -0.2),
            ("Vielen Dank.", -0.22),
            ("Hello, Mira.", -0.39),
            ("Nein.", -0.39),
            ("Mach bitte das Fenster kleiner.", -0.53),
            ("Thank you für alles.", -0.2),
        ] {
            assert!(heard(text, confidence), "{text}");
        }
    }

    #[test]
    fn a_hum_is_no_interruption() {
        for text in ["Oh.", "Hm, hm.", "Mhm!", "Äh..."] {
            assert!(is_only_a_sound(text), "{text}");
        }
        for text in ["Oh, warte.", "Nein.", "Stopp!"] {
            assert!(!is_only_a_sound(text), "{text}");
        }
    }

    #[test]
    fn a_server_that_does_not_say_how_sure_it_is() {
        let accept = |text: &str, language| {
            let text = text.to_owned();
            let heard = Transcript {
                text,
                confidence: None,
            };
            accept(&heard, language, &[])
        };
        assert_eq!(accept(" Danke. ", Language::De).as_deref(), Some("Danke."));
        assert!(accept("Thank you.", Language::En).is_some());
        assert!(accept("Untertitel im Auftrag des ZDF, 2021", Language::De).is_none());
        assert!(accept(" . ", Language::De).is_none());
    }

    #[test]
    fn noise_is_not_answered() {
        for text in ["Untertitelung des ZDF, 2020", "*Rain*", "[Musik]", " . "] {
            assert!(is_hallucination(text), "{text}");
        }
        assert!(!is_hallucination("Spiel mal Musik (aber leise)."));
    }
}
