//! A language model makes up a short talk for the figure and its visitor.
//!
//! It is told only what stands in [`Scene`]: the two figures, the hour, the
//! weather and what the figure did itself. Nothing of the user, neither what
//! they said nor what is remembered of them, belongs in there.

use anyhow::{Context as _, bail};
use futures_util::StreamExt as _;
use nudgeling_brain::companion::friends::Manner;
use nudgeling_brain::llm::{ChatMessage, ChatRequest, LlmChunk, LlmProvider, Role};
use nudgeling_protocol::{Language, UiLanguage};

/// Lines of a talk.
const LINES: std::ops::RangeInclusive<usize> = 2..=6;
/// A longer line does not fit into a bubble.
const LINE_CHARS: usize = 160;
const MAX_TOKENS: u32 = 320;
/// What the model may write in all; a runaway is cut off.
const MAX_CHARS: usize = 2000;

/// Who says something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// The one who lives here.
    Host,
    /// The visitor.
    Guest,
}

/// What the model gets to know.
#[derive(Debug)]
pub(super) struct Scene<'a> {
    pub(super) host: &'a str,
    /// What the figure is like; may be empty.
    pub(super) host_is: &'a str,
    pub(super) guest: Option<&'a str>,
    pub(super) manner: Manner,
    pub(super) hour: u32,
    /// What the figure told about its own day.
    pub(super) told: &'a [String],
    pub(super) are_friends: bool,
}

impl Scene<'_> {
    fn messages(&self, language: Language) -> [ChatMessage; 2] {
        let prompts = language.of_prompts();
        let guest = self
            .guest
            .unwrap_or(prompts.pick("eine andere Figur", "another figure"));
        let (host, manner) = (self.host, self.manner.describe(prompts));
        let told = self.told.join(" ");
        let host_is = match self.host_is {
            "" => String::new(),
            is => format!(" {} {is}.", prompts.pick("A ist", "A is")),
        };
        let name = language.name();
        let task = match prompts {
            UiLanguage::De => format!(
                "Du schreibst einen winzigen Dialog zwischen zwei kleinen Figuren, die auf einem \
                 Computerbildschirm wohnen. A ist {host} und wohnt hier. B ist {guest}, zu Besuch \
                 und {manner}.{host_is} Schreib auf {name} genau 4 Zeilen, abwechselnd, B fängt an, jede \
                 Zeile beginnt mit \"A:\" oder \"B:\". Je Zeile ein kurzer Satz, fröhlich, \
                 harmlos und für Kinder geeignet. Keine Regieanweisungen, keine Emojis, nichts \
                 über Menschen, die zuschauen."
            ),
            UiLanguage::En => format!(
                "You write a tiny dialogue between two little figures who live on a computer \
                 screen. A is {host} and lives here. B is {guest}, visiting and {manner}.{host_is} Write \
                 exactly 4 lines in {name}, taking turns, B begins, each line starts with \"A:\" \
                 or \"B:\". One short sentence per line, cheerful, harmless and fit for children. \
                 No stage directions, no emojis, nothing about people who are watching."
            ),
        };
        let hour = self.hour;
        let scene = match (prompts, self.are_friends) {
            (UiLanguage::De, true) => {
                format!("Es ist {hour} Uhr. Die beiden sind Freunde. A hat eben erzählt: {told}")
            }
            (UiLanguage::De, false) => {
                format!("Es ist {hour} Uhr. Sie kennen sich kaum. A hat eben erzählt: {told}")
            }
            (UiLanguage::En, true) => {
                format!("The hour is {hour} (of 24). The two are friends. A just said: {told}")
            }
            (UiLanguage::En, false) => {
                format!(
                    "The hour is {hour} (of 24). They hardly know each other. A just said: {told}"
                )
            }
        };
        [
            ChatMessage::text(Role::System, task),
            ChatMessage::text(Role::User, scene),
        ]
    }
}

/// Lets the model write the talk.
///
/// # Errors
/// The model fails, or what it writes is no such talk.
pub(super) async fn make_up(
    llm: &dyn LlmProvider,
    scene: &Scene<'_>,
    language: Language,
) -> anyhow::Result<Vec<(Side, String)>> {
    let mut stream = llm
        .stream_chat(ChatRequest {
            messages: scene.messages(language).to_vec(),
            tools: vec![],
            temperature: 0.9,
            max_tokens: MAX_TOKENS,
        })
        .await?;
    let mut answer = String::new();
    loop {
        match stream.next().await {
            Some(Ok(LlmChunk::TextDelta { text })) => answer.push_str(&text),
            Some(Ok(LlmChunk::ToolCall { .. })) => {}
            Some(Ok(LlmChunk::Done { .. })) => break,
            Some(Err(err)) => return Err(err.into()),
            None => bail!("the model stopped halfway"),
        }
        if answer.len() > MAX_CHARS {
            bail!("the model does not stop");
        }
    }
    read(&answer).context("no dialogue")
}

/// The lines of a talk; `None` if they are not one.
fn read(answer: &str) -> Option<Vec<(Side, String)>> {
    let mut talk: Vec<(Side, String)> = Vec::new();
    for line in answer.lines() {
        let line = line.trim().trim_start_matches(['*', '-', ' ']);
        if line.is_empty() {
            continue;
        }
        // Thoughts, a title or a farewell to us: not to be said aloud.
        let (who, text) = line.split_once([':', '：'])?;
        let side = match who.trim_matches(['*', ' ']) {
            "A" => Side::Host,
            "B" => Side::Guest,
            _ => return None,
        };
        let text = text.trim_matches(['*', ' ', '"', '„', '“', '”']);
        let is_odd = text.is_empty()
            || text.chars().count() > LINE_CHARS
            || text.contains(['*', '[', '{', '<', '\\', '#'])
            || text.contains("http");
        if is_odd || talk.last().is_some_and(|(last, _)| *last == side) {
            return None;
        }
        talk.push((side, text.to_owned()));
    }
    talk.truncate(*LINES.end());
    LINES.contains(&talk.len()).then_some(talk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::llm::{Locality, ProviderDescriptor, ScriptedProvider};

    fn says(text: &str, ends: bool) -> ScriptedProvider {
        let mut chunks = vec![LlmChunk::TextDelta { text: text.into() }];
        if ends {
            chunks.push(LlmChunk::Done {
                prompt_tokens: None,
                completion_tokens: None,
                is_cut: false,
            });
        }
        let descriptor = ProviderDescriptor {
            id: "test".into(),
            locality: Locality::Local,
            vision: false,
            tools: false,
        };
        ScriptedProvider::new(descriptor, chunks)
    }

    fn scene(told: &[String]) -> Scene<'_> {
        Scene {
            host: "Mira",
            host_is: "frech",
            guest: Some("Rin"),
            manner: Manner::Shy,
            hour: 15,
            told,
            are_friends: true,
        }
    }

    #[tokio::test]
    async fn reads_a_talk_and_nothing_else() {
        let told = ["Ich war angeln.".to_owned()];
        let scene = scene(&told);
        let talk = |text: &'static str, ends| {
            let llm = says(text, ends);
            let scene = &scene;
            async move { make_up(&llm, scene, Language::De).await }
        };
        let good = "B: Hast du was gefangen?\n\n**A:** Einen Stiefel!\nB: „Passt er dir?“";
        let read = talk(good, true).await.expect("a talk");
        assert_eq!(
            read,
            [
                (Side::Guest, "Hast du was gefangen?".to_owned()),
                (Side::Host, "Einen Stiefel!".to_owned()),
                (Side::Guest, "Passt er dir?".to_owned()),
            ]
        );
        for bad in [
            "",
            "Hier ist der Dialog:\nB: Hallo!\nA: Hallo!",
            "B: Hallo!",
            "B: Hallo!\nB: Noch mal!",
            "B: Hallo!\nA: *winkt* Hallo!",
        ] {
            assert!(talk(bad, true).await.is_err(), "{bad}");
        }
        assert!(talk(good, false).await.is_err(), "it stopped halfway");
    }

    /// The model gets the scene and nothing else.
    #[test]
    fn the_prompt_holds_only_the_scene() {
        let told = ["Ich war angeln.".to_owned()];
        for language in Language::ALL {
            let [task, text] = scene(&told).messages(language);
            let all = format!("{task:?} {text:?}");
            for part in ["Mira", "Rin", "Ich war angeln.", language.name()] {
                assert!(all.contains(part), "{part}: {all}");
            }
        }
    }
}
