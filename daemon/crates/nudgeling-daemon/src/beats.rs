//! What its hands and head do while it says something, found in the words
//! alone: works for fixed lines and for the language model, and in every
//! language it speaks. How a movement looks is up to the stage.

use nudgeling_protocol::{BeatKind, Language, SpeechBeat};

/// Between two movements, at the usual pace (ms).
const GAP_MS: f32 = 1100.0;
/// Pointing at itself or the user is rare, or it looks like a mime (ms).
const POINTS_AGAIN_MS: f32 = 6500.0;
/// The question shows so long before its mark (ms).
const ASKS_BEFORE_MS: f32 = 700.0;
/// From so many letters on a word can be stressed.
const LONG_WORD: usize = 6;
/// Share of the stressed words that move a hand.
const STRESSED: u32 = 60;

/// Words that mean something to the hands. Matched as whole words, for
/// scripts without spaces anywhere in a clause.
struct Words {
    yes: &'static [&'static str],
    no: &'static [&'static str],
    unsure: &'static [&'static str],
    me: &'static [&'static str],
    you: &'static [&'static str],
    offers: &'static [&'static str],
}

const fn words(language: Language) -> Words {
    match language {
        Language::De => Words {
            yes: &[
                "ja",
                "klar",
                "genau",
                "stimmt",
                "natürlich",
                "gerne",
                "gern",
            ],
            no: &["nein", "nö", "nie", "niemals", "keinesfalls"],
            unsure: &[
                "vielleicht",
                "keine ahnung",
                "weiß nicht",
                "egal",
                "irgendwie",
            ],
            me: &["ich", "mir", "mich"],
            you: &["du", "dir", "dich"],
            offers: &["hier", "schau", "guck", "also", "zum beispiel"],
        },
        Language::En => Words {
            yes: &["yes", "yeah", "sure", "exactly", "right", "of course"],
            no: &["no", "nope", "never", "not at all"],
            unsure: &["maybe", "no idea", "don't know", "whatever", "somehow"],
            me: &["i", "me", "myself"],
            you: &["you", "yourself"],
            offers: &["here", "look", "so", "for example"],
        },
        Language::Fr => Words {
            yes: &["oui", "ouais", "exactement", "bien sûr", "d'accord"],
            no: &["non", "jamais", "pas du tout"],
            unsure: &["peut-être", "aucune idée", "sais pas"],
            me: &["je", "moi"],
            you: &["tu", "toi"],
            offers: &["voilà", "regarde", "alors", "par exemple"],
        },
        Language::Es => Words {
            yes: &["sí", "claro", "exacto", "por supuesto", "vale"],
            no: &["no", "nunca", "jamás", "para nada"],
            unsure: &["quizás", "tal vez", "ni idea", "no sé"],
            me: &["yo", "mí"],
            you: &["tú", "ti"],
            offers: &["mira", "aquí", "entonces", "por ejemplo"],
        },
        Language::It => Words {
            yes: &["sì", "certo", "esatto", "va bene", "giusto"],
            no: &["no", "mai", "per niente"],
            unsure: &["forse", "non so", "boh", "nessuna idea"],
            me: &["io", "me"],
            you: &["tu", "te"],
            offers: &["ecco", "guarda", "allora", "per esempio"],
        },
        Language::Pt => Words {
            yes: &["sim", "claro", "exato", "com certeza"],
            no: &["não", "nunca", "jamais", "de jeito nenhum"],
            unsure: &["talvez", "não sei", "sei lá", "nem ideia"],
            me: &["eu", "mim"],
            you: &["você", "tu", "ti"],
            offers: &["olha", "aqui", "então", "por exemplo"],
        },
        Language::Ru => Words {
            yes: &["да", "конечно", "точно", "верно", "ага"],
            no: &["нет", "никогда", "ни за что"],
            unsure: &["может быть", "не знаю", "наверное", "понятия не имею"],
            me: &["я", "мне", "меня"],
            you: &["ты", "тебе", "тебя"],
            offers: &["вот", "смотри", "например"],
        },
        Language::Zh => Words {
            yes: &["是的", "对", "当然", "没错"],
            no: &["不是", "不行", "从不"],
            unsure: &["也许", "不知道", "可能"],
            me: &["我"],
            you: &["你"],
            offers: &["看", "比如", "那么"],
        },
        Language::Ja => Words {
            yes: &["はい", "うん", "もちろん", "そうだね"],
            no: &["いいえ", "ううん", "ダメ"],
            unsure: &["かもしれない", "わからない", "たぶん"],
            me: &["私", "わたし", "僕"],
            you: &["あなた", "君", "きみ"],
            offers: &["ほら", "見て", "例えば"],
        },
        Language::Ko => Words {
            yes: &["네", "응", "물론", "맞아"],
            no: &["아니", "절대"],
            unsure: &["아마", "모르겠", "글쎄"],
            me: &["나는", "나도", "저는"],
            you: &["너는", "너도", "네가"],
            offers: &["여기", "봐", "예를 들어"],
        },
    }
}

/// Part of a sentence between two marks.
struct Clause {
    /// In characters as they are said, see [`crate::nuances::said`].
    from: f32,
    text: String,
    end: Option<char>,
}

fn clauses(text: &str) -> Vec<Clause> {
    let mut clauses = Vec::new();
    let mut at = 0.0;
    let mut clause = Clause {
        from: 0.0,
        text: String::new(),
        end: None,
    };
    for c in text.chars() {
        at += crate::nuances::said(c);
        if matches!(
            c,
            '.' | ',' | '!' | '?' | ';' | ':' | '…' | '–' | '。' | '，' | '、' | '！' | '？'
        ) {
            clause.end = Some(c);
            let next = Clause {
                from: at,
                text: String::new(),
                end: None,
            };
            clauses.push(std::mem::replace(&mut clause, next));
        } else {
            clause.text.push(c);
        }
    }
    clauses.push(clause);
    clauses.retain(|c| c.text.chars().any(char::is_alphanumeric));
    clauses
}

/// Where one of `words` begins in `text` (lower case), in bytes.
fn find(text: &str, words: &[&str], has_spaces: bool) -> Option<usize> {
    let is_edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    words
        .iter()
        .filter_map(|word| {
            text.match_indices(word).map(|(at, _)| at).find(|at| {
                let is_whole = is_edge(text[..*at].chars().next_back())
                    && is_edge(text[at + word.len()..].chars().next());
                is_whole || !has_spaces
            })
        })
        .min()
}

/// The movements for `text`, said at `pace` percent, `liveliness` as large as
/// usual. The same text gets the same ones.
#[must_use]
pub fn of(text: &str, language: Language, pace: u8, liveliness: f32) -> Vec<SpeechBeat> {
    let has_spaces = !matches!(language, Language::Zh | Language::Ja);
    // Korean writes its particles onto the word.
    let is_whole = has_spaces && language != Language::Ko;
    let words = words(language);
    let ms_per_char = 1000.0 / crate::nuances::per_second(pace);
    let mut found: Vec<(f32, BeatKind, f32)> = Vec::new();
    for (i, clause) in clauses(text).into_iter().enumerate() {
        let lower = clause.text.to_lowercase();
        let when = |byte: usize| {
            let before = lower.get(..byte).unwrap_or(&lower);
            let said: f32 = before.chars().map(crate::nuances::said).sum();
            (clause.from + said) * ms_per_char
        };
        let mut add = |list: &[&str], kind, strength| {
            if let Some(byte) = find(&lower, list, is_whole) {
                found.push((when(byte), kind, strength));
            }
        };
        add(words.unsure, BeatKind::Shrug, 0.7);
        // "Ja" in the middle of a German sentence means nothing.
        let begins = |list: &[&str]| {
            find(&lower, list, is_whole).is_some_and(|byte| lower[..byte].trim().is_empty())
        };
        if begins(words.no) {
            add(words.no, BeatKind::No, 0.8);
        } else if begins(words.yes) {
            add(words.yes, BeatKind::Yes, 0.8);
        }
        add(words.offers, BeatKind::Open, 0.6);
        add(words.me, BeatKind::Me, 0.45);
        add(words.you, BeatKind::You, 0.5);
        if matches!(clause.end, Some('?' | '？')) {
            let end = when(lower.len());
            let start = clause.from * ms_per_char;
            found.push(((end - ASKS_BEFORE_MS).max(start), BeatKind::Ask, 0.7));
        }
        if has_spaces {
            let mut byte = 0;
            for word in lower.split_inclusive(char::is_whitespace) {
                let letters = word.chars().filter(|c| c.is_alphabetic()).count();
                if letters >= LONG_WORD && chance(word, i) < STRESSED {
                    #[allow(clippy::cast_precision_loss)]
                    let strength = 0.35 + 0.03 * letters.min(12) as f32;
                    found.push((when(byte), BeatKind::Stress, strength));
                }
                byte += word.len();
            }
        } else if chance(&lower, i) < STRESSED {
            found.push((when(0), BeatKind::Stress, 0.5));
        }
    }
    spread(found, liveliness)
}

/// Leaves out what would come too close: words that mean something go before
/// mere stress.
fn spread(mut found: Vec<(f32, BeatKind, f32)>, liveliness: f32) -> Vec<SpeechBeat> {
    let is_stress = |kind: BeatKind| kind == BeatKind::Stress;
    let points = |kind: BeatKind| matches!(kind, BeatKind::Me | BeatKind::You);
    let rank = |kind| u8::from(points(kind)) + 2 * u8::from(is_stress(kind));
    found.sort_by(|a, b| rank(a.1).cmp(&rank(b.1)).then(a.0.total_cmp(&b.0)));
    let mut kept: Vec<(f32, BeatKind, f32)> = Vec::new();
    for new in found {
        let is_free = kept.iter().all(|old| {
            let gap = (new.0 - old.0).abs();
            gap >= GAP_MS && (!points(new.1) || !points(old.1) || gap >= POINTS_AGAIN_MS)
        });
        if is_free {
            kept.push(new);
        }
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    kept.into_iter()
        .map(|(at, kind, strength)| SpeechBeat {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            at_ms: at.max(0.0) as u32,
            kind,
            strength: (strength * liveliness).clamp(0.0, 1.0),
        })
        .collect()
}

/// 0..100, always the same for the same word at the same place.
fn chance(word: &str, clause: usize) -> u32 {
    let start = 2_166_136_261_u32 ^ u32::try_from(clause).unwrap_or(0);
    let hash = word
        .bytes()
        .fold(start, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
    (hash >> 8) % 100
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, language: Language) -> Vec<BeatKind> {
        let beats = of(text, language, 100, 1.0);
        beats.into_iter().map(|b| b.kind).collect()
    }

    #[test]
    fn words_move_head_and_hands() {
        use BeatKind as B;
        assert_eq!(kinds("Nein.", Language::De), [B::No]);
        assert_eq!(kinds("Ja!", Language::De), [B::Yes]);
        assert_eq!(kinds("Keine Ahnung.", Language::De)[0], B::Shrug);
        assert_eq!(kinds("Und?", Language::De), [B::Ask]);
        assert_eq!(kinds("いいえ。", Language::Ja)[0], B::No);
        assert_eq!(kinds("Yes, of course.", Language::En)[0], B::Yes);
    }

    #[test]
    fn a_word_within_another_does_not_count() {
        assert!(!kinds("Der Jaguar da.", Language::De).contains(&BeatKind::Yes));
        assert!(!kinds("Das ist ja nett.", Language::De).contains(&BeatKind::Yes));
        assert!(!kinds("Knowing it.", Language::En).contains(&BeatKind::No));
    }

    #[test]
    fn hands_do_not_fidget() {
        let text = "Ich habe gestern wirklich stundenlang versucht, diesen merkwürdigen Handstand \
            hinzubekommen, und du hast natürlich nichts davon mitbekommen, weil du ständig auf \
            deinen Bildschirm geschaut hast!";
        let beats = of(text, Language::De, 100, 1.0);
        assert!(beats.len() >= 4, "{beats:?}");
        for pair in beats.windows(2) {
            assert!(pair[1].at_ms - pair[0].at_ms >= 1099, "{beats:?}");
        }
        let points = |b: &&SpeechBeat| matches!(b.kind, BeatKind::Me | BeatKind::You);
        assert!(beats.iter().filter(points).count() <= 3, "{beats:?}");
        assert_eq!(beats, of(text, Language::De, 100, 1.0), "always the same");
    }

    #[test]
    fn faster_speech_moves_sooner_and_quiet_feelings_less() {
        let text = "Das war so, und weiter ging es dann: vielleicht.";
        let slow = of(text, Language::De, 80, 1.0);
        let fast = of(text, Language::De, 125, 0.5);
        let last = |beats: &[SpeechBeat]| beats.last().map(|b| (b.at_ms, b.strength));
        let (slow, fast) = (last(&slow).expect("one"), last(&fast).expect("one"));
        assert!(slow.0 > fast.0 && slow.1 > fast.1);
    }

    #[test]
    fn nothing_in_the_text_breaks_it() {
        for text in ["", "…", "İİ nein İ", "?!", "ẞ vielleicht", "[1] 2 3"] {
            for language in Language::ALL {
                let _ = of(text, language, 0, 9.0);
            }
        }
    }
}
