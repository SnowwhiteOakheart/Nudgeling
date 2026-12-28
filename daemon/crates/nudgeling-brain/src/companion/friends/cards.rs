//! What somebody says about what happens in a game of cards, with the user as
//! well as between two figures.

use nudgeling_protocol::{CardGame, Language};

use super::board::talkative;
use super::door::plain;
use super::words::Say;
use crate::companion::Companion;
use crate::companion::character::Trait;

/// Of something that is nothing special it speaks that much less.
const PLAIN: f32 = 0.2;

/// What was special about something at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardMoment {
    /// Nothing much.
    Plain,
    /// A single card is left.
    LastCard,
    /// The card makes the next one draw.
    MakesDraw,
    /// Has to draw several cards.
    Draws,
    /// The card makes the next one miss a turn.
    Skips,
    /// More than 21.
    Bust,
    /// 21.
    TwentyOne,
}

impl CardMoment {
    /// Worth more than a fixed line, if there is a language model.
    #[must_use]
    pub const fn is_big(self) -> bool {
        matches!(
            self,
            Self::LastCard | Self::Draws | Self::Bust | Self::TwentyOne
        )
    }
}

/// Whoever plays the last but one card has to call the name of the game.
#[must_use]
pub fn must_call(game: CardGame, moment: CardMoment) -> bool {
    game == CardGame::Colors && moment == CardMoment::LastCard
}

/// The words for it; `None` if there is nothing to say.
#[must_use]
pub fn about(game: CardGame, moment: CardMoment, is_own: bool) -> Option<Say> {
    Some(match (moment, is_own) {
        (CardMoment::LastCard, true) if must_call(game, moment) => Say::CallsLastCard,
        (CardMoment::LastCard, true) => Say::OwnLastCard,
        (CardMoment::LastCard, false) => Say::TheirLastCard,
        (CardMoment::MakesDraw, true) => Say::OwnMakesDraw,
        (CardMoment::Draws, true) => Say::OwnDraws,
        (CardMoment::Draws, false) => Say::TheirDraws,
        (CardMoment::Skips, true) => Say::OwnSkips,
        (CardMoment::Bust, true) => Say::OwnBust,
        (CardMoment::Bust, false) => Say::TheirBust,
        (CardMoment::TwentyOne, true) => Say::OwnTwentyOne,
        (CardMoment::TwentyOne, false) => Say::TheirTwentyOne,
        (CardMoment::Plain, false) => Say::TheirPlain,
        (CardMoment::Plain, true) | (CardMoment::MakesDraw | CardMoment::Skips, false) => {
            return None;
        }
    })
}

/// Longer sentences are about something else.
const MOST_CHARS: usize = 60;

/// How one says it in blackjack.
struct Calls {
    /// Another card, wherever in the sentence.
    hits: &'static [&'static str],
    /// The same if it is all that is said, besides [`Self::fillers`].
    hits_alone: &'static [&'static str],
    /// No more cards, wherever in the sentence.
    stands: &'static [&'static str],
    stands_alone: &'static [&'static str],
    fillers: &'static [&'static str],
    /// Asks for advice or about something that was.
    asks: &'static [&'static str],
}

#[rustfmt::skip]
const fn calls(language: Language) -> Calls {
    match language {
        Language::De => Calls {
            hits: &["noch eine karte", "noch ne karte", "eine karte noch", "noch eine ziehen", "eine ziehen", "eine karte ziehen",
                "karte ziehen", "zieh noch eine", "ziehe noch eine", "zieh eine", "ziehe eine", "gib mir eine karte", "gib mir noch eine", "gibst du mir noch eine", "noch eine haben",
                "eine weitere karte", "nächste karte"],
            hits_alone: &["noch eine", "noch ne", "noch einen", "noch eins", "eine noch", "eine", "eine mehr", "karte", "ziehen", "zieh", "ziehe", "weitere", "nächste", "hit"],
            stands: &["keine karte mehr", "keine karten mehr", "keine weitere", "keine mehr", "nicht mehr ziehen", "nicht ziehen", "genug karten", "bleibe dabei", "bleib dabei", "du bist dran"],
            stands_alone: &["genug", "reicht", "reicht mir", "passe", "pass", "bleibe", "bleib", "stopp", "stop", "halt", "keine", "fertig", "stand"],
            fillers: &["ich", "hab", "habe", "will", "möchte", "nehme", "nehm", "bitte", "danke", "jetzt", "das", "es", "ja", "nein", "nö", "okay", "ok", "gut", "so", "mal",
                "doch", "also", "gib", "mir", "nudgeling", "hm", "ähm", "äh", "komm", "na", "dann", "haben", "klar"],
            asks: &["soll ich", "sollte ich", "würdest du", "hast du", "hatte ich", "nicht genug", "noch nicht"],
        },
        Language::En => Calls {
            hits: &["another card", "one more card", "hit me", "give me one more", "give me another", "give me a card", "draw one", "draw another", "draw a card", "next card", "take a card", "take another", "take one more"],
            hits_alone: &["another", "another one", "one more", "hit", "card", "draw", "more"],
            stands: &["no more", "no card", "no cards", "enough cards", "i'll stay", "i'll stand", "i stand", "your turn", "don't draw"],
            stands_alone: &["enough", "that's enough", "stand", "stay", "stop", "pass", "that'll do", "done", "i'm good", "i'm done"],
            fillers: &["i", "i'll", "i'd", "i've", "want", "would", "like", "have", "had", "take", "please", "thanks", "thank", "you", "now", "yes", "yeah", "no", "okay", "ok", "well", "so", "is", "nudgeling", "hm", "um", "uh", "give", "me", "got"],
            asks: &["should i", "would you", "did you", "do you", "not enough", "not yet"],
        },
        Language::Fr => Calls {
            hits: &["encore une carte", "une autre carte", "une carte de plus", "tirer une carte", "donne moi une carte", "donne m'en une", "j'en veux une autre"],
            hits_alone: &["encore une", "encore", "une autre", "une de plus", "carte", "une carte", "tire"],
            stands: &["plus de carte", "plus de cartes", "pas de carte", "à toi", "je reste", "je m'arrête"],
            stands_alone: &["assez", "ça suffit", "suffit", "stop", "reste", "passe", "c'est bon"],
            fillers: &["je", "j'en", "j'ai", "ai", "veux", "voudrais", "prends", "en", "s'il", "te", "plaît", "merci", "maintenant", "oui", "non", "ok", "bon", "nudgeling", "alors"],
            asks: &["est ce que je dois", "je devrais", "tu crois", "pas assez", "pas encore"],
        },
        Language::Es => Calls {
            hits: &["otra carta", "una carta más", "dame una carta", "dame otra", "dame una más", "saco otra", "robar una carta"],
            hits_alone: &["otra", "otra más", "una más", "carta", "una carta"],
            stands: &["no más cartas", "ninguna más", "no quiero más", "me planto", "te toca", "me quedo así"],
            stands_alone: &["basta", "suficiente", "ya está", "planto", "paso", "stop", "me quedo"],
            fillers: &["yo", "quiero", "quisiera", "tengo", "es", "por", "favor", "gracias", "ahora", "sí", "no", "vale", "ok", "bueno", "nudgeling", "ya", "así"],
            asks: &["debería", "tú qué harías", "no es suficiente", "todavía no", "no basta"],
        },
        Language::It => Calls {
            hits: &["un'altra carta", "ancora una carta", "una carta in più", "dammi una carta", "dammene un'altra", "dammi un'altra", "pesco ancora"],
            hits_alone: &["un'altra", "ancora una", "ancora", "carta", "una carta"],
            stands: &["niente carte", "nessun'altra", "non ne voglio più", "tocca a te", "sto così", "mi fermo"],
            stands_alone: &["basta", "basta così", "sto", "passo", "stop", "abbastanza", "a posto"],
            fillers: &["io", "voglio", "vorrei", "ne", "ho", "è", "per", "favore", "grazie", "adesso", "ora", "sì", "no", "ok", "va", "bene", "nudgeling"],
            asks: &["dovrei", "tu cosa faresti", "non basta", "non ancora"],
        },
        Language::Pt => Calls {
            hits: &["mais uma carta", "outra carta", "me dá uma carta", "me dá mais uma", "me dá outra", "comprar uma carta"],
            hits_alone: &["mais uma", "outra", "mais", "carta", "uma carta"],
            stands: &["não quero mais", "mais nenhuma", "nenhuma carta", "sua vez", "eu paro", "fico assim"],
            stands_alone: &["chega", "basta", "suficiente", "tá bom", "paro", "parei", "passo", "stop"],
            fillers: &["eu", "quero", "queria", "tenho", "é", "por", "favor", "obrigado", "obrigada", "agora", "já", "sim", "não", "ok", "bom", "nudgeling"],
            asks: &["será que eu", "devo", "você acha", "não chega", "não basta", "ainda não"],
        },
        Language::Ru => Calls {
            hits: &["ещё одну", "еще одну", "ещё карту", "еще карту", "дай карту", "возьму карту", "беру карту", "следующую карту"],
            hits_alone: &["ещё", "еще", "карту", "одну", "беру"],
            stands: &["больше не надо", "больше не нужно", "больше не хочу", "хватит карт", "твой ход", "твоя очередь"],
            stands_alone: &["хватит", "достаточно", "стоп", "пас", "всё", "все", "довольно"],
            fillers: &["я", "мне", "хочу", "дай", "пожалуйста", "спасибо", "теперь", "да", "нет", "ну", "ладно", "хорошо", "nudgeling"],
            asks: &["стоит ли", "мне брать", "ты бы", "не хватит", "ещё не", "еще не"],
        },
        Language::Zh => Calls {
            hits: &["再来一张", "再要一张", "再给我一张", "给我一张", "要牌", "再抽一张", "抽一张"],
            hits_alone: &["再来", "一张", "再一张", "来一张", "要"],
            stands: &["不要了", "不要牌", "够了", "停牌", "不用了", "轮到你"],
            stands_alone: &["停", "不要", "够", "好了"],
            fillers: &[],
            asks: &["该不该", "要不要", "不够", "吗", "还没"],
        },
        Language::Ja => Calls {
            hits: &["もう一枚", "もういちまい", "もう1枚", "カードちょうだい", "カードをちょうだい", "ヒット", "一枚引く"],
            hits_alone: &["一枚", "引く", "ひく", "カード"],
            stands: &["もういい", "もう十分", "もうじゅうぶん", "スタンド", "いらない", "あなたの番", "君の番"],
            stands_alone: &["十分", "ストップ", "やめる", "パス", "ここまで"],
            fillers: &[],
            asks: &["べき", "どう思う", "いいかな", "十分じゃない"],
        },
        Language::Ko => Calls {
            hits: &["한 장 더", "한장 더", "하나 더", "카드 줘", "카드 더", "카드 한 장", "히트"],
            hits_alone: &["더", "더 줘", "한 장", "카드"],
            stands: &["그만 받을", "안 받을래", "필요 없어", "네 차례", "카드 그만"],
            stands_alone: &["그만", "됐어", "충분해", "이제 됐어", "스탠드", "스톱", "패스"],
            fillers: &["나", "난", "이제", "응", "아니", "자"],
            asks: &["받을까", "어떻게 생각", "해야 할까", "안 충분"],
        },
    }
}

/// `true`: the user wants another card in blackjack; `false`: has enough;
/// `None`: it is about something else.
#[must_use]
pub fn wants_card(text: &str, language: Language) -> Option<bool> {
    if text.chars().count() > MOST_CHARS {
        return None;
    }
    let is_dense = matches!(language, Language::Zh | Language::Ja);
    let calls = calls(language);
    let said = plain(text, is_dense);
    let has = |any: &[&str]| any.iter().any(|w| said.contains(&plain(w, is_dense)));
    if has(calls.asks) {
        return None;
    }
    if has(calls.stands) {
        return Some(false);
    }
    // Once as it is and once without what does not matter.
    let words = || said.split_whitespace();
    let left: Vec<&str> = words().filter(|w| !calls.fillers.contains(w)).collect();
    let whole: Vec<&str> = words().collect();
    let forms = [whole.join(" "), left.join(" ")];
    let is = |any: &[&str]| {
        any.iter().any(|w| {
            let w = plain(w, is_dense);
            forms.iter().any(|form| form == w.trim())
        })
    };
    if is(calls.stands_alone) {
        return Some(false);
    }
    (has(calls.hits) || is(calls.hits_alone)).then_some(true)
}

impl Companion {
    /// What it says about something at the table, if anything: that depends on
    /// its character. Who is cheeky gloats, who is moody complains.
    pub fn comments_on_cards(
        &mut self,
        game: CardGame,
        moment: CardMoment,
        is_own: bool,
    ) -> Option<String> {
        let what = about(game, moment, is_own)?;
        if is_own && must_call(game, moment) {
            return Some(self.visit_words(what));
        }
        let traits = self.traits();
        let of = |what| traits.of(what);
        let more = match (moment, is_own) {
            (CardMoment::MakesDraw | CardMoment::Skips, true)
            | (CardMoment::Draws | CardMoment::Bust, false) => {
                0.4 * of(Trait::Cheeky) - 0.2 * of(Trait::Affectionate)
            }
            (CardMoment::Draws | CardMoment::Bust, true) => 0.4 * of(Trait::Moody),
            (CardMoment::TwentyOne | CardMoment::LastCard, true) => 0.4 * of(Trait::Cocky),
            _ => 0.0,
        };
        let mut chance = (talkative(&traits) + 0.15 + more).clamp(0.1, 0.95);
        if moment == CardMoment::Plain {
            chance *= PLAIN;
        }
        (self.roll() < chance).then(|| self.visit_words(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_moments_always_have_words() {
        for moment in [
            CardMoment::LastCard,
            CardMoment::Draws,
            CardMoment::Bust,
            CardMoment::TwentyOne,
        ] {
            assert!(moment.is_big());
            assert!(CardGame::ALL.iter().all(|game| {
                about(*game, moment, true).is_some() && about(*game, moment, false).is_some()
            }));
        }
        assert_eq!(about(CardGame::MauMau, CardMoment::Plain, true), None);
        assert!(!CardMoment::Skips.is_big());
    }

    #[test]
    fn hears_whether_the_user_wants_another_card() {
        use Language::{De, En, Es, Fr, It, Ja, Ko, Pt, Ru, Zh};
        for (language, text, wants) in [
            (De, "Ich will noch eine ziehen.", Some(true)),
            (De, "Ich will noch eine!", Some(true)),
            (De, "Noch eine, bitte.", Some(true)),
            (De, "Gib mir noch eine Karte", Some(true)),
            (De, "Kann ich noch eine Karte haben?", Some(true)),
            (De, "Ja, noch eine.", Some(true)),
            (De, "Genug!", Some(false)),
            (De, "Nein, ich habe genug, danke.", Some(false)),
            (De, "Das reicht jetzt.", Some(false)),
            (De, "Ich will keine Karte mehr.", Some(false)),
            (De, "Nein, keine mehr", Some(false)),
            (De, "Soll ich noch eine Karte ziehen?", None),
            (De, "Das ist nicht genug", None),
            (De, "Ich habe noch eine Frage", None),
            (De, "Noch eine Runde?", None),
            (De, "Ich habe heute genug gearbeitet", None),
            (De, "Wie geht es dir?", None),
            (En, "Hit me!", Some(true)),
            (En, "One more, please", Some(true)),
            (En, "I want another one.", Some(true)),
            (En, "That's enough.", Some(false)),
            (En, "No more cards", Some(false)),
            (En, "Should I take another card?", None),
            (En, "One more question", None),
            (Fr, "Encore une carte, s'il te plaît", Some(true)),
            (Fr, "Ça suffit !", Some(false)),
            (Es, "Otra carta, por favor", Some(true)),
            (Es, "Me planto", Some(false)),
            (It, "Ancora una carta", Some(true)),
            (It, "Basta così", Some(false)),
            (Pt, "Mais uma, por favor", Some(true)),
            (Pt, "Chega!", Some(false)),
            (Ru, "Ещё одну, пожалуйста", Some(true)),
            (Ru, "Хватит", Some(false)),
            (Zh, "再来一张", Some(true)),
            (Zh, "够了", Some(false)),
            (Ja, "もう一枚ちょうだい", Some(true)),
            (Ja, "もういいよ", Some(false)),
            (Ko, "한 장 더 줘", Some(true)),
            (Ko, "그만!", Some(false)),
        ] {
            assert_eq!(wants_card(text, language), wants, "{text}");
        }
    }

    #[test]
    fn always_calls_its_last_card() {
        let last = CardMoment::LastCard;
        assert_eq!(
            about(CardGame::Colors, last, true),
            Some(Say::CallsLastCard)
        );
        assert_eq!(about(CardGame::MauMau, last, true), Some(Say::OwnLastCard));
        let mut shy = Companion::new(
            crate::companion::CompanionState::default(),
            crate::companion::needs::Temperament::default(),
            3,
            crate::companion::Now::at(&jiff::ZonedDateTime::now()),
        );
        for _ in 0..50 {
            let line = shy.comments_on_cards(CardGame::Colors, last, true);
            assert!(line.is_some_and(|line| line.contains("Last Card")));
        }
    }
}
