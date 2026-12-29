//! At special moments of a card game a language model makes up what somebody
//! says, so that it fits their character. The game itself never waits for it:
//! without a model, or if that is slow, there are fixed lines.

use std::time::Duration;

use futures_util::StreamExt as _;
use nudgeling_brain::companion::friends::cards::CardMoment;
use nudgeling_brain::llm::{ChatMessage, ChatRequest, LlmChunk, LlmProvider, Role};
use nudgeling_protocol::{CardGame, Language, PromptLanguage};

use crate::card_table::name_of;
use crate::feeling::{Feeling, Part, Parts};

/// Later nobody remembers what it was about.
pub(crate) const WITHIN: Duration = Duration::from_millis(3500);
const MAX_TOKENS: u32 = 60;
/// More is not a remark any more.
const MAX_CHARS: usize = 140;

/// Who says something, and what about.
#[derive(Debug)]
pub(crate) struct Moment<'a> {
    pub(crate) speaker: &'a str,
    /// What the speaker is like; may be empty.
    pub(crate) nature: &'a str,
    pub(crate) game: CardGame,
    pub(crate) what: CardMoment,
    /// Who it happened to; `None`: the speaker.
    pub(crate) who: Option<&'a str>,
}

impl Moment<'_> {
    fn happened(&self, prompts: PromptLanguage) -> String {
        let (own, other) = match self.what {
            CardMoment::LastCard => (
                prompts.pick(
                    "Du hast nur noch eine Karte und gewinnst vielleicht gleich.",
                    "You have only one card left and may win any moment.",
                ),
                prompts.pick(
                    "hat nur noch eine Karte und gewinnt vielleicht gleich.",
                    "has only one card left and may win any moment.",
                ),
            ),
            CardMoment::Draws => (
                prompts.pick(
                    "Du musstest gerade mehrere Strafkarten ziehen.",
                    "You just had to draw several penalty cards.",
                ),
                prompts.pick(
                    "musste gerade mehrere Strafkarten ziehen.",
                    "just had to draw several penalty cards.",
                ),
            ),
            CardMoment::Bust => (
                prompts.pick(
                    "Du hast eine Karte zu viel genommen: mehr als 21, Runde verloren.",
                    "You took one card too many: more than 21, the round is lost.",
                ),
                prompts.pick(
                    "hat eine Karte zu viel genommen: mehr als 21, Runde verloren.",
                    "took one card too many: more than 21, the round is lost.",
                ),
            ),
            CardMoment::TwentyOne => (
                prompts.pick("Du hast genau 21.", "You have exactly 21."),
                prompts.pick("hat genau 21.", "has exactly 21."),
            ),
            CardMoment::Plain | CardMoment::MakesDraw | CardMoment::Skips => (
                prompts.pick("Du hast eine Karte gelegt.", "You played a card."),
                prompts.pick("hat eine Karte gelegt.", "played a card."),
            ),
        };
        self.who
            .map_or_else(|| own.to_owned(), |who| format!("{who} {other}"))
    }

    fn messages(&self, language: Language) -> Vec<ChatMessage> {
        let prompts = language.of_prompts();
        let (speaker, game) = (self.speaker, name_of(self.game, language));
        let nature = match self.nature {
            "" => String::new(),
            is => match prompts {
                PromptLanguage::De => format!(" Dein Wesen: {is}."),
                PromptLanguage::En => format!(" Your nature: {is}."),
            },
        };
        let name = language.name();
        let system = match prompts {
            PromptLanguage::De => format!(
                "Du bist {speaker}, eine kleine Figur auf dem Bildschirm, und spielst mit Freunden \
                 Karten: {game}.{nature} Sag zu dem, was gerade passiert ist, genau einen kurzen \
                 Satz mit höchstens zwölf Wörtern, wie er zu deinem Wesen passt. Sprich {name}. \
                 Beginne mit deinem Gefühl in eckigen Klammern, einem dieser Wörter: happy, \
                 excited, teasing, surprised, sad, proud, annoyed, shy. Erfinde keine Karten."
            ),
            PromptLanguage::En => format!(
                "You are {speaker}, a small figure on the screen, playing cards with friends: \
                 {game}.{nature} Say exactly one short sentence of at most twelve words about what \
                 just happened, the way it suits your nature. Speak {name}. Begin with your feeling \
                 in square brackets, one of these words: happy, excited, teasing, surprised, sad, \
                 proud, annoyed, shy. Do not make up cards."
            ),
        };
        vec![
            ChatMessage::text(Role::System, system),
            ChatMessage::text(Role::User, self.happened(prompts)),
        ]
    }
}

/// What is said, and how it is meant. `None`: nothing useful came.
pub(crate) async fn remark(
    llm: &dyn LlmProvider,
    moment: &Moment<'_>,
    language: Language,
) -> Option<(String, Feeling)> {
    let request = ChatRequest {
        messages: moment.messages(language),
        tools: vec![],
        temperature: 0.9,
        max_tokens: MAX_TOKENS,
    };
    let mut stream = match llm.stream_chat(request).await {
        Ok(stream) => stream,
        Err(err) => {
            tracing::debug!(%err, "a fixed line about the cards");
            return None;
        }
    };
    let mut answer = String::new();
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(LlmChunk::TextDelta { text }) => answer.push_str(&text),
            Ok(LlmChunk::ToolCall { .. }) => {}
            Ok(LlmChunk::Done { .. }) => return read(&answer),
            Err(_) => return None,
        }
    }
    None
}

fn read(answer: &str) -> Option<(String, Feeling)> {
    let mut feeling = Feeling::Happy;
    let mut line = String::new();
    for part in Parts::default().push(answer.trim()) {
        match part {
            Part::Text(text) => line.push_str(&text),
            // One sentence, one feeling: the first counts.
            Part::Feels(felt) if line.trim().is_empty() => feeling = felt,
            Part::Feels(_) => {}
        }
    }
    let line = line.trim().trim_matches(['"', '„', '“', '”']).trim();
    let is_odd = line.chars().filter(|c| c.is_alphabetic()).count() < 2
        || line.chars().count() > MAX_CHARS
        || line.contains(['\n', '*', '[', '{', '<', '\\', '#'])
        || line.contains("http");
    (!is_odd).then(|| (line.to_owned(), feeling))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_one_sentence_and_its_feeling() {
        assert_eq!(
            read("[annoyed] Och nö, schon wieder ich!"),
            Some(("Och nö, schon wieder ich!".into(), Feeling::Annoyed))
        );
        assert_eq!(
            read("„Na warte!“"),
            Some(("Na warte!".into(), Feeling::Happy))
        );
        for odd in ["", "[sad]", "Eins\nzwei", "**Ha!**", &"ha ".repeat(80)] {
            assert_eq!(read(odd), None, "{odd}");
        }
    }

    #[test]
    fn tells_what_happened_and_to_whom() {
        let mut moment = Moment {
            speaker: "Mira",
            nature: "stolz",
            game: CardGame::Colors,
            what: CardMoment::Draws,
            who: Some("Rin"),
        };
        let text = |moment: &Moment<'_>, language, at: usize| {
            format!("{:?}", moment.messages(language)[at].content)
        };
        let system = text(&moment, Language::De, 0);
        assert!(system.contains("Last Card") && system.contains("stolz"));
        assert!(text(&moment, Language::De, 1).contains("Rin musste"));
        moment.who = None;
        assert!(text(&moment, Language::En, 1).contains("You just had"));
    }
}
