//! What the user says while a visitor waits at the door: may it come in? And
//! what the figure does by itself when somebody rings.

use nudgeling_protocol::{Language, MoodLabel};

use crate::companion::character::{Trait, Traits};
use crate::companion::{Companion, Now, VERY_TIRED};

/// What the figure does when it rings. It does not know who it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtDoor {
    /// Asks the user whether to open.
    Asks,
    /// Opens without asking.
    Opens,
    /// Opens to nobody: in a bad mood, or shy or tired.
    KeepsShut {
        /// In a bad mood.
        cross: bool,
    },
}

impl AtDoor {
    /// Mostly it asks; the rest is up to its character and how it feels.
    /// `roll`: 0..1.
    fn choose(traits: &Traits, cross: bool, tired: bool, roll: f32) -> Self {
        let of = |what| traits.of(what);
        let shuts = if cross {
            0.35 + 0.4 * of(Trait::Moody)
        } else if tired {
            0.25
        } else {
            0.02 + 0.15 * of(Trait::Shy) + 0.08 * of(Trait::Moody)
        };
        let opens = if cross || tired {
            0.05
        } else {
            let open =
                0.3 * of(Trait::Cocky) + 0.15 * of(Trait::Cheeky) + 0.15 * of(Trait::Affectionate)
                    - 0.3 * of(Trait::Shy);
            (0.15 + open).clamp(0.03, 0.5)
        };
        if roll < shuts {
            Self::KeepsShut { cross }
        } else if roll < shuts + opens {
            Self::Opens
        } else {
            Self::Asks
        }
    }
}

impl Companion {
    /// It rang. On a day to celebrate nobody is turned away.
    pub fn at_door(&mut self, now: Now, mood: MoodLabel, celebrates: bool) -> AtDoor {
        let cross = mood == MoodLabel::Grumpy || self.is_sulking(now);
        let tired = mood == MoodLabel::Sleepy || self.state().needs.levels.rest >= VERY_TIRED;
        let roll = self.roll();
        match AtDoor::choose(&self.traits(), cross, tired, roll) {
            AtDoor::KeepsShut { .. } if celebrates => AtDoor::Asks,
            does => does,
        }
    }
}

/// Longer sentences are about something else.
const MOST_CHARS: usize = 90;
/// A bare "yes" or "no" counts up to so many words.
const SHORT_WORDS: usize = 3;

struct Words {
    /// Asks it in, wherever in the sentence.
    comes_in: &'static [&'static str],
    /// Sends it away, wherever in the sentence.
    stays_out: &'static [&'static str],
    yes: &'static [&'static str],
    no: &'static [&'static str],
    /// Turns [`Self::comes_in`] around.
    not: &'static [&'static str],
    /// Agrees although there is such a word in it.
    why_not: &'static [&'static str],
}

#[rustfmt::skip]
const fn words(language: Language) -> Words {
    match language {
        Language::De => Words {
            comes_in: &["komm rein", "komm herein", "kommt rein", "kommt herein", "komm doch rein", "komm doch herein",
                "herein", "hereinspaziert", "rein mit", "darf rein", "darf reinkommen", "kann rein", "kann reinkommen",
                "soll reinkommen", "soll rein", "darf hereinkommen", "kann hereinkommen", "soll hereinkommen", "reinlassen",
                "hereinlassen", "bitte sie herein", "lass sie rein", "lass ihn rein", "lass es rein", "lass den besuch rein",
                "lass sie herein", "lass ihn herein", "lass ihn bitte rein", "lass sie bitte rein", "mach auf", "mach die tür auf",
                "mach mal auf", "öffne die tür", "tür auf"],
            stays_out: &["heute nicht", "jetzt nicht", "gerade nicht", "keinen besuch", "kein besuch", "ein andermal",
                "ein anderes mal", "bleib draußen", "bleibt draußen", "schick sie weg", "schick ihn weg", "nicht aufmachen", "nicht rein", "nicht herein", "nicht reinlassen"],
            yes: &["ja", "jo", "klar", "na klar", "gerne", "gern", "okay", "ok", "natürlich", "bitte"],
            no: &["nein", "nö", "nee", "lieber nicht", "später"],
            not: &["nicht", "nein", "nö", "nee", "kein", "keinen", "nie"],
            why_not: &["warum nicht", "wieso nicht"],
        },
        Language::En => Words {
            comes_in: &["come in", "come on in", "come inside", "let her in", "let him in", "let them in", "let it in",
                "open the door", "open up", "may enter", "can enter", "enter"],
            stays_out: &["not today", "not now", "no visitors", "another time", "some other time", "go away", "send her away",
                "send him away", "send them away", "stay out"],
            yes: &["yes", "yeah", "yep", "sure", "of course", "okay", "ok", "please"],
            no: &["no", "nope", "rather not", "later"],
            not: &["not", "no", "don't", "never", "can't"],
            why_not: &["why not"],
        },
        Language::Fr => Words {
            comes_in: &["entre", "entrez", "laisse la entrer", "laisse le entrer", "peut entrer", "fais la entrer",
                "fais le entrer", "ouvre", "ouvre la porte"],
            stays_out: &["pas aujourd'hui", "pas maintenant", "pas de visite", "une autre fois"],
            yes: &["oui", "ouais", "bien sûr", "d'accord", "volontiers", "ok"],
            no: &["non", "plutôt pas", "plus tard"],
            not: &["pas", "non", "jamais"],
            why_not: &["pourquoi pas"],
        },
        Language::Es => Words {
            comes_in: &["adelante", "pasa", "pase", "entra", "entre", "déjala entrar", "déjalo entrar", "déjale entrar",
                "puede entrar", "puede pasar", "abre", "abre la puerta"],
            stays_out: &["hoy no", "ahora no", "sin visitas", "otro día", "en otro momento"],
            yes: &["sí", "claro", "por supuesto", "vale", "de acuerdo", "ok"],
            no: &["no", "mejor no", "más tarde"],
            not: &["no", "nunca"],
            why_not: &["por qué no"],
        },
        Language::It => Words {
            comes_in: &["avanti", "entra", "entri", "falla entrare", "fallo entrare", "può entrare", "apri", "apri la porta"],
            stays_out: &["oggi no", "non oggi", "non adesso", "non ora", "niente visite", "un'altra volta"],
            yes: &["sì", "certo", "volentieri", "va bene", "d'accordo", "ok"],
            no: &["no", "meglio di no", "più tardi"],
            not: &["non", "no", "mai"],
            why_not: &["perché no"],
        },
        Language::Pt => Words {
            comes_in: &["entra", "entre", "pode entrar", "deixa entrar", "deixa ela entrar", "deixa ele entrar", "abre",
                "abre a porta", "abra a porta"],
            stays_out: &["hoje não", "agora não", "sem visitas", "outro dia", "outra hora"],
            yes: &["sim", "claro", "com certeza", "tá bom", "pode", "ok"],
            no: &["não", "melhor não", "mais tarde"],
            not: &["não", "nunca"],
            why_not: &["por que não"],
        },
        Language::Ru => Words {
            comes_in: &["входи", "входите", "заходи", "заходите", "проходи", "проходите", "впусти", "пусть войдёт",
                "пусть войдет", "пусть заходит", "пусть входит", "открой", "открой дверь"],
            stays_out: &["не сегодня", "не сейчас", "в другой раз", "никаких гостей"],
            yes: &["да", "конечно", "хорошо", "ладно", "окей"],
            no: &["нет", "лучше не надо", "позже"],
            not: &["не", "нет", "никогда"],
            why_not: &["почему бы и нет", "почему нет"],
        },
        Language::Zh => Words {
            comes_in: &["进来", "请进", "让她进", "让他进", "可以进", "开门"],
            stays_out: &["今天不", "现在不", "改天", "下次吧", "不见客"],
            yes: &["好", "好的", "好啊", "可以", "当然", "是", "是的", "行"],
            no: &["不", "不要", "不行", "算了", "不用"],
            not: &["不", "别"],
            why_not: &["为什么不"],
        },
        Language::Ja => Words {
            comes_in: &["入って", "はいって", "どうぞ", "入れてあげて", "いれてあげて", "上がって", "開けて", "あけて"],
            stays_out: &["今日はだめ", "今日はやめ", "今はだめ", "また今度", "また後で", "帰って"],
            yes: &["はい", "うん", "いいよ", "いいですよ", "もちろん", "オーケー"],
            no: &["いいえ", "だめ", "ダメ", "やめとく", "いやだ"],
            not: &["ないで", "だめ", "ダメ"],
            why_not: &[],
        },
        Language::Ko => Words {
            comes_in: &["들어와", "들어오세요", "들어오라고", "들여보내", "문 열어", "열어 줘", "열어줘"],
            stays_out: &["오늘은 안", "오늘은 말고", "지금은 안", "다음에", "나중에"],
            yes: &["응", "네", "예", "그래", "좋아", "물론이지"],
            no: &["아니", "아니요", "싫어", "안 돼", "안돼"],
            not: &["말고", "마", "안", "지 마"],
            why_not: &["안 될 거 없지"],
        },
    }
}

/// Words with one space around each; where they are not set apart, all in one.
pub(super) fn plain(text: &str, is_dense: bool) -> String {
    let text = text.to_lowercase().replace('’', "'").replace('-', " ");
    let words = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty());
    if is_dense {
        words.collect()
    } else {
        format!(" {} ", words.collect::<Vec<_>>().join(" "))
    }
}

/// `true`: it may come in; `false`: not today; `None`: it is about something
/// else.
#[must_use]
pub fn lets_in(text: &str, language: Language) -> Option<bool> {
    agrees(text, language, &words(language))
}

/// Whether the user plays along, when the two want to play cards. `None`: it is
/// about something else.
#[must_use]
pub fn joins_in(text: &str, language: Language) -> Option<bool> {
    let (comes_in, stays_out) = playing_along(language);
    let words = Words {
        comes_in,
        stays_out,
        ..words(language)
    };
    agrees(text, language, &words)
}

/// What one says to join a game, and to leave it to the others.
#[rustfmt::skip]
const fn playing_along(language: Language) -> (&'static [&'static str], &'static [&'static str]) {
    match language {
        Language::De => (
            &["ich spiel mit", "ich spiele mit", "spiel ich mit", "spiele ich mit", "bin dabei", "mach mit", "mache mit",
                "will mitspielen", "möchte mitspielen", "würde mitspielen", "zu dritt"],
            &["spielt ihr", "spielt ruhig", "spielt allein", "spielt alleine", "ohne mich", "keine zeit", "keine lust",
                "heute nicht", "jetzt nicht", "gerade nicht", "ein andermal", "nächstes mal"],
        ),
        Language::En => (
            &["i'll play", "i will play", "i'll join", "i will join", "i'm in", "count me in", "deal me in", "want to play", "love to"],
            &["you two play", "play without me", "without me", "no time", "not today", "not now", "another time", "next time"],
        ),
        Language::Fr => (
            &["je joue", "je participe", "j'en suis", "à trois"],
            &["sans moi", "pas le temps", "pas maintenant", "pas aujourd'hui", "une autre fois", "jouez tous les deux"],
        ),
        Language::Es => (
            &["yo juego", "me apunto", "juego con vosotros", "juego con ustedes", "quiero jugar"],
            &["sin mí", "no tengo tiempo", "ahora no", "hoy no", "otro día", "jugad vosotros", "jueguen ustedes"],
        ),
        Language::It => (
            &["gioco anch'io", "gioco anche io", "ci sto", "voglio giocare"],
            &["senza di me", "non ho tempo", "non adesso", "non ora", "un'altra volta", "giocate voi"],
        ),
        Language::Pt => (
            &["eu jogo", "tô dentro", "estou dentro", "quero jogar", "vou jogar"],
            &["sem mim", "não tenho tempo", "agora não", "hoje não", "outra hora", "joguem vocês"],
        ),
        Language::Ru => (
            &["я играю", "я с вами", "сыграю", "хочу играть"],
            &["без меня", "нет времени", "не сейчас", "не сегодня", "в другой раз", "играйте сами"],
        ),
        Language::Zh => (
            &["我也玩", "一起玩", "我加入", "算我一个"],
            &["你们玩", "没时间", "现在不", "今天不", "下次吧"],
        ),
        Language::Ja => (
            &["やる", "遊ぶ", "参加する", "まぜて", "混ぜて"],
            &["二人で", "時間がない", "今はだめ", "また今度", "また後で"],
        ),
        Language::Ko => (
            &["나도 할래", "같이 할래", "나도 할게", "끼워 줘"],
            &["둘이 해", "시간 없어", "지금은 안", "다음에", "나중에"],
        ),
    }
}

fn agrees(text: &str, language: Language, words: &Words) -> Option<bool> {
    if text.chars().count() > MOST_CHARS {
        return None;
    }
    let is_dense = matches!(language, Language::Zh | Language::Ja);
    let mut said = plain(text, is_dense);
    let has = |said: &str, any: &[&str]| any.iter().any(|w| said.contains(&plain(w, is_dense)));
    let agrees = has(&said, words.why_not);
    if agrees {
        for phrase in words.why_not {
            said = said.replace(&plain(phrase, is_dense), " ");
        }
    }
    if has(&said, words.stays_out) {
        return Some(false);
    }
    if has(&said, words.comes_in) {
        return Some(!has(&said, words.not));
    }
    if agrees {
        return Some(true);
    }
    if is_dense {
        // Only alone; a single sign is part of many words.
        let is = |any: &[&str]| any.contains(&said.as_str());
        return is(words.no)
            .then_some(false)
            .or_else(|| is(words.yes).then_some(true));
    }
    if said.split_whitespace().count() > SHORT_WORDS {
        return None;
    }
    if has(&said, words.no) {
        return Some(false);
    }
    has(&said, words.yes).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often of 1000 times it opens and keeps shut.
    fn does(traits: [f32; 6], cross: bool, tired: bool) -> (usize, usize) {
        let all: Vec<AtDoor> = (0..1000u16)
            .map(|n| AtDoor::choose(&Traits(traits), cross, tired, f32::from(n) / 1000.0))
            .collect();
        let shut = AtDoor::KeepsShut { cross };
        let count = |what| all.iter().filter(|a| **a == what).count();
        (count(AtDoor::Opens), count(shut))
    }

    #[test]
    fn whether_it_opens_is_up_to_its_character() {
        // Cheeky, cocky, proud, moody, affectionate, shy.
        let bold = [0.45, 0.7, 0.3, 0.1, 0.2, 0.0];
        let shy = [0.1, 0.05, 0.4, 0.15, 0.3, 0.65];
        let moody = [0.3, 0.1, 0.5, 0.6, 0.2, 0.15];
        assert!(does(bold, false, false).0 > 300);
        assert!(does(shy, false, false).0 < 60);
        assert!(does(shy, false, false).1 > does(bold, false, false).1);
        for traits in [bold, shy, moody] {
            let (opens, shuts) = does(traits, false, false);
            assert!(opens + shuts <= 500, "mostly it asks");
            assert!(shuts > 0 && does(traits, true, false).1 > 300);
            assert!(does(traits, false, true).1 > shuts);
        }
        assert!(does(moody, true, false).1 > does(bold, true, false).1);
    }

    #[test]
    fn knows_its_own_words_in_every_language() {
        for language in Language::ALL {
            let words = words(language);
            for text in words.comes_in.iter().chain(words.yes).chain(words.why_not) {
                assert_eq!(lets_in(text, language), Some(true), "{language:?} {text}");
            }
            for text in words.stays_out.iter().chain(words.no) {
                assert_eq!(lets_in(text, language), Some(false), "{language:?} {text}");
            }
        }
    }

    #[test]
    fn hears_who_plays_along() {
        for language in Language::ALL {
            let (joins, stays) = playing_along(language);
            for text in joins {
                assert_eq!(joins_in(text, language), Some(true), "{language:?} {text}");
            }
            for text in stays {
                assert_eq!(joins_in(text, language), Some(false), "{language:?} {text}");
            }
        }
        for (text, wanted) in [
            ("Ja!", Some(true)),
            ("Klar, ich spiele mit", Some(true)),
            ("Nein danke", Some(false)),
            ("Spielt ihr mal, ich muss arbeiten", Some(false)),
            ("Ich spiele nicht mit", None),
            ("Wie spät ist es?", None),
            ("Komm rein", None),
        ] {
            assert_eq!(joins_in(text, Language::De), wanted, "{text}");
        }
    }

    #[test]
    fn understands_how_one_says_it() {
        for (text, language, wanted) in [
            ("Komm rein!", Language::De, Some(true)),
            ("Ja klar, lass sie rein.", Language::De, Some(true)),
            ("Herein, herein!", Language::De, Some(true)),
            ("Nein, lass sie nicht rein", Language::De, Some(false)),
            ("Warum nicht, komm rein", Language::De, Some(true)),
            ("Ach nö, heute nicht.", Language::De, Some(false)),
            ("Ja, spiel mir bitte Musik vor", Language::De, None),
            ("Wer ist denn da an der Tür?", Language::De, None),
            ("Ich weiß nicht", Language::De, None),
            ("Come on in, Rin!", Language::En, Some(true)),
            ("Don't let them in", Language::En, Some(false)),
            ("Who is it?", Language::En, None),
            ("请进！", Language::Zh, Some(true)),
            ("今天不行", Language::Zh, Some(false)),
            ("どうぞ、入って", Language::Ja, Some(true)),
            ("", Language::De, None),
        ] {
            assert_eq!(lets_in(text, language), wanted, "{text}");
        }
    }
}
