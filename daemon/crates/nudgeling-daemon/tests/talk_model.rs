//! Whether the real model of a running Nudgeling names a feeling for its
//! sentences and finds what is open for the user:
//! `cargo test -p nudgeling-daemon --test talk_model -- --ignored --nocapture`

use futures_util::StreamExt;
use jiff::ToSpan as _;
use nudgeling_brain::llm::{ChatMessage, ChatRequest, LlmChunk, LlmProvider, Role};
use nudgeling_brain::openai::OpenAiCompatibleProvider;
use nudgeling_daemon::feeling;
use nudgeling_daemon::recollection::{Exchange, find_open_topics};
use nudgeling_protocol::Language;

fn model() -> OpenAiCompatibleProvider {
    OpenAiCompatibleProvider::llama_server("http://127.0.0.1:47830", true).expect("provider")
}

async fn answers(persona: &str, language: Language, words: &str) -> String {
    let request = ChatRequest {
        messages: vec![
            ChatMessage::text(
                Role::System,
                format!("{persona}\n\n{}", feeling::guide(language)),
            ),
            ChatMessage::text(Role::User, words),
        ],
        tools: vec![],
        temperature: 0.7,
        max_tokens: 160,
    };
    let mut stream = model().stream_chat(request).await.expect("answer");
    let mut answer = String::new();
    while let Some(Ok(chunk)) = stream.next().await {
        if let LlmChunk::TextDelta { text } = chunk {
            answer.push_str(&text);
        }
    }
    println!("{words}\n  {answer}");
    answer
}

#[tokio::test]
#[ignore = "needs a running Nudgeling with a language model"]
async fn names_a_feeling_for_its_sentences() {
    const DE: &str = "Du bist Mia, eine kleine, freche Figur auf dem Desktop deines Nutzers. Du \
                      antwortest in ein bis drei kurzen Sätzen, die laut gesprochen werden.";
    const EN: &str = "You are Mia, a small, cheeky figure on the desktop of your user. You answer \
                      in one to three short sentences that are spoken aloud.";
    let mut tagged = 0;
    let words = [
        (DE, Language::De, "Ich hab die Prüfung bestanden!"),
        (DE, Language::De, "Mein Hamster ist gestern gestorben."),
        (DE, Language::De, "Wie spät ist es eigentlich in Tokio?"),
        (DE, Language::De, "Du bist heute aber langsam."),
        (EN, Language::En, "I made you a cake, but the dog ate it."),
    ];
    for (persona, language, words) in words {
        let answer = answers(persona, language, words).await;
        let clean = feeling::without(&answer);
        assert!(!clean.contains(['[', ']']), "left over: {clean}");
        tagged += usize::from(answer.trim_start().starts_with('['));
    }
    assert!(tagged >= 4, "only {tagged} of 5 begin with a feeling");
}

#[tokio::test]
#[ignore = "needs a running Nudgeling with a language model"]
async fn finds_what_the_user_has_ahead() {
    let talk = |user: &str, buddy: &str| {
        [Exchange {
            user: user.into(),
            buddy: buddy.into(),
        }]
    };
    let today = jiff::civil::date(2026, 12, 27);
    let exam = talk(
        "Am Donnerstag habe ich meine Fahrprüfung, ich bin so nervös.",
        "Du schaffst das!",
    );
    let found = find_open_topics(&model(), &exam, today, Language::De).await;
    println!("{found:?}");
    let found = found.expect("answer");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].day, today + 4.days());
    for idle in ["Erzähl mir einen Witz.", "Gestern war ich im Kino."] {
        let found = find_open_topics(&model(), &talk(idle, "Gern!"), today, Language::De).await;
        println!("{idle} {found:?}");
        assert!(found.expect("answer").is_empty());
    }
}
