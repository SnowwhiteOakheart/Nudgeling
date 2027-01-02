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

/// Commands that are worth expecting while it speaks: alone they are so short
/// that "Stopp!" became "スト" and "Halt!" "Help!". All of them are
/// [halts](is_a_halt).
///
/// Only German so far: of 48 noises none became a command there, but up to 45
/// did with such lists in English, French and Spanish.
#[must_use]
pub const fn calls(language: Language) -> &'static [&'static str] {
    match language {
        Language::De => &[
            "Stopp",
            "Halt",
            "Warte",
            "Sei still",
            "Ruhe",
            "Leise",
            "Hör auf",
            "Schluss",
        ],
        _ => &[],
    }
}

/// Whether it is only the name, which is a call: "Mira!", "Hey, Mira?".
#[must_use]
pub fn is_a_call(text: &str, names: &[String]) -> bool {
    let words = words(text);
    let is_name = |word: &String| names.iter().any(|name| self::words(name).contains(word));
    let is_hello = |word: &String| ["hey", "hallo", "hello", "du"].contains(&word.as_str());
    words.iter().any(is_name) && words.iter().all(|w| is_name(w) || is_hello(w))
}

/// Whether the user wants silence right now: "Stopp!", "warte mal", "Kannst du
/// bitte mal still sein?".
#[must_use]
pub fn is_a_halt(text: &str) -> bool {
    /// Anywhere in a few words.
    #[rustfmt::skip]
    const HALTS: &[&str] = &[
        "stopp", "stop", "halt", "warte", "wart", "warten", "moment", "sekunde", "ruhe", "still", "leise",
        "sei ruhig", "ruhig sein", "mund halten", "hör auf", "aufhören", "schluss", "genug", "reicht", "klappe", "schweig", "psst", "pst", "pause",
        "wait", "hold on", "quiet", "silence", "enough", "shut up", "hush", "shush",
        "arrête", "attends", "attendez", "tais toi", "ça suffit", "chut",
        "espera", "basta", "silencio", "cállate", "alto",
        "aspetta", "ferma", "fermati", "silenzio", "zitta", "zitto",
        "espere", "pare", "chega", "silêncio", "cala a boca",
        "стоп", "стой", "подожди", "хватит", "тихо", "замолчи", "перестань",
    ];
    /// These mean something else beside other words.
    const ALONE: &[&str] = &["para", "para para", "para ya", "等", "停"];
    /// Written without spaces.
    #[rustfmt::skip]
    const GLYPHS: &[&str] = &[
        "停下", "停一下", "等等", "等一下", "别说了", "別說了", "安静", "安靜", "闭嘴", "够了",
        "待って", "ストップ", "止めて", "やめて", "静かに", "もういい", "黙って",
        "잠깐", "멈춰", "그만", "기다려", "조용히", "스톱",
    ];
    /// Change nothing about it, wherever they stand.
    #[rustfmt::skip]
    const FILLERS: &[&str] = &[
        "bitte", "mal", "jetzt", "doch", "endlich", "kurz", "einfach", "please", "just", "now",
    ];
    const MOST_WORDS: usize = 5;
    const MOST_GLYPHS: usize = 10;
    let mut words = words(text);
    words.retain(|word| !FILLERS.contains(&word.as_str()));
    let said = words.join(" ");
    let spaced = format!(" {said} ");
    ALONE.contains(&said.as_str())
        || words.len() <= MOST_WORDS && HALTS.iter().any(|h| spaced.contains(&format!(" {h} ")))
        || said.chars().count() <= MOST_GLYPHS && GLYPHS.iter().any(|h| said.contains(h))
}

/// Whether it only shows that somebody listens: "Ja, stimmt", "ach so", "cool".
#[must_use]
pub fn is_agreement(text: &str) -> bool {
    #[rustfmt::skip]
    const WORDS: &[&str] = &[
        "ja", "jaja", "jap", "jep", "jo", "joa", "jup", "nee", "ne", "na", "genau", "stimmt", "richtig", "ok",
        "okay", "okey", "klar", "gut", "super", "cool", "toll", "schön", "echt", "wirklich", "ach", "achso", "so",
        "aha", "verstehe", "verstanden", "krass", "wow", "interessant", "eben", "wahr", "danke", "das", "ist",
        "ich", "auch", "sehr", "finde", "total", "absolut", "logisch", "nice", "hm", "mhm", "oh", "ah",
        "yes", "yeah", "yep", "yup", "right", "true", "sure", "exactly", "great", "really", "i", "see", "that",
        "s", "is", "got", "it", "thanks", "good", "fine", "indeed",
        "oui", "ouais", "d", "accord", "exact", "vrai", "c", "est", "bien", "merci", "super",
        "sí", "si", "vale", "claro", "exacto", "cierto", "bueno", "gracias",
        "sì", "certo", "esatto", "vero", "bene", "bello", "grazie",
        "sim", "certo", "claro", "exato", "verdade", "legal", "tá", "obrigado", "obrigada",
        "да", "ага", "точно", "верно", "ясно", "понятно", "хорошо", "круто", "правда", "спасибо",
        "嗯", "对", "對", "对啊", "是", "是的", "是啊", "好", "好的", "没错", "真的", "知道了",
        "うん", "はい", "そう", "そうだね", "そうなんだ", "なるほど", "へえ", "ほんと", "本当", "すごい", "わかった",
        "네", "응", "그래", "맞아", "맞아요", "진짜", "그렇구나", "좋아", "알았어",
    ];
    const MOST_WORDS: usize = 6;
    let words = words(text);
    words.len() <= MOST_WORDS && words.iter().all(|word| WORDS.contains(&word.as_str()))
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
    fn expects_only_what_silences_it() {
        for language in Language::ALL {
            for call in calls(language) {
                assert!(is_a_halt(&format!("{call}!")), "{call}");
            }
        }
    }

    #[test]
    fn knows_who_wants_silence_and_who_only_listens() {
        let names = ["Mira".to_owned(), "Nudgeling".to_owned()];
        for text in ["Mira!", "Hey, Mira?"] {
            assert!(is_a_call(text, &names) && !is_a_halt(text), "{text}");
        }
        for text in [
            "Stopp!",
            "Warte mal.",
            "Jetzt sei mal still.",
            "Kannst du bitte mal still sein?",
            "Kannst du jetzt bitte endlich mal ruhig sein?",
            "Hör doch bitte auf!",
            "Hold on!",
            "¡Para!",
            "等一下！",
            "ちょっと待って",
            "그만해!",
        ] {
            assert!(is_a_halt(text), "{text}");
            assert!(!is_agreement(text), "{text}");
        }
        for text in [
            "Ja, stimmt.",
            "Ach so!",
            "Echt?",
            "Okay, cool.",
            "Das finde ich auch.",
            "Yeah, right.",
            "对啊。",
            "なるほど。",
            "맞아요.",
        ] {
            assert!(is_agreement(text), "{text}");
            assert!(!is_a_halt(text), "{text}");
        }
        for text in [
            "Und morgen?",
            "Mira, wie spät ist es?",
            "¿Para qué?",
            "Nein, das andere.",
            "Im Wald war es gestern ganz still.",
            "Bleib ruhig sitzen.",
        ] {
            assert!(
                !is_agreement(text) && !is_a_halt(text) && !is_a_call(text, &names),
                "{text}"
            );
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
