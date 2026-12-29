//! Whole conversations, word for word, for as many days as the user wants
//! (`Settings::kept_talk_days`, 0 at first: nothing is kept).
//!
//! What `recollection.rs` keeps is a summary; this is what was really said. The
//! figure looks it up with a tool, the user reads and deletes it in the menu.
//! Never part of the backups.

use std::sync::Arc;
use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _, ZonedDateTime};
use nudgeling_brain::dates;
use nudgeling_brain::llm::ToolSpec;
use nudgeling_brain::memory::{KeptTalk, MemoryError, MemoryStore, TalkQuery};
use nudgeling_protocol::{TalkItem, UiLanguage};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::settings::SharedSettings;

/// Lets the model look up what was said.
pub const TOOL: &str = "search_conversations";
/// The user cannot keep them longer.
pub const MOST_DAYS: u16 = 365;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How often old ones are thrown away.
const TIDY_EVERY: Duration = Duration::from_secs(60 * 60);
/// Shown in the menu, newest first.
const SHOWN: usize = 100;
/// Most the model gets at once: with words to look for, and of a whole day.
const FOUND: usize = 6;
const OF_A_DAY: usize = 12;
/// Letters of one side the model gets.
const LETTERS: usize = 500;
/// Letters of one side that are kept.
const LETTERS_KEPT: usize = 8000;

fn cut(text: &str, most: usize) -> String {
    let mut chars = text.trim().chars();
    let mut short: String = chars.by_ref().take(most).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

/// Keeps what was said, if the user wants that (blocking).
pub fn keep(memory: &dyn MemoryStore, settings: &SharedSettings, user: &str, buddy: &str) {
    if settings.get().kept_talk_days == 0 {
        return;
    }
    let (user, buddy) = (cut(user, LETTERS_KEPT), cut(buddy, LETTERS_KEPT));
    if let Err(err) = memory.note_talk(&user, &buddy) {
        tracing::warn!("conversation not kept: {err}");
    }
}

/// Throws away what is older than the user wants (blocking).
///
/// # Errors
/// Storage failures.
pub fn tidy(memory: &dyn MemoryStore, days: u16) -> Result<usize, MemoryError> {
    let now = Timestamp::now().as_millisecond();
    let before = (days > 0).then(|| now - i64::from(days) * DAY_MS);
    memory.drop_talks(before)
}

/// Throws old ones away at the start and every hour.
pub async fn run(
    memory: Option<Arc<dyn MemoryStore>>,
    settings: SharedSettings,
    shutdown: CancellationToken,
) {
    let Some(memory) = memory else { return };
    let mut every = tokio::time::interval(TIDY_EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return,
            _ = every.tick() => {}
        }
        let (memory, settings) = (Arc::clone(&memory), settings.clone());
        // The days are read there: the user may change them meanwhile.
        let done = tokio::task::spawn_blocking(move || {
            tidy(memory.as_ref(), settings.get().kept_talk_days)
        });
        match done.await {
            Ok(Ok(0)) => {}
            Ok(Ok(count)) => tracing::info!(count, "old conversations deleted"),
            Ok(Err(err)) => tracing::warn!("old conversations not deleted: {err}"),
            Err(err) => tracing::warn!("old conversations not deleted: {err}"),
        }
    }
}

/// The newest ones for the menu (blocking).
///
/// # Errors
/// Storage failures.
pub fn items(memory: &dyn MemoryStore, language: UiLanguage) -> Result<Vec<TalkItem>, MemoryError> {
    let query = TalkQuery {
        limit: SHOWN,
        ..TalkQuery::default()
    };
    let zone = TimeZone::system();
    let kept = memory.find_talks(&query)?;
    Ok(kept
        .into_iter()
        .map(|talk| TalkItem {
            id: talk.id,
            when: dates::local(talk.at_ms, &zone)
                .map(|at| {
                    let form =
                        language.pick("%d.%m.%Y, %H:%M", "%Y-%m-%d, %H:%M", "%Y年%-m月%-d日 %H:%M");
                    at.strftime(form).to_string()
                })
                .unwrap_or_default(),
            user: talk.user,
            buddy: talk.buddy,
        })
        .collect())
}

/// The tool for the model.
#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL.into(),
        description: "Look up what you and the user said to each other in earlier conversations, \
            word for word. Use it when the user asks what you talked about, or refers to something \
            they told you that you do not know any more."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "words": {"type": "string", "description": "A few words that were probably said, in the user's language, e.g. 'sister birthday present'. Leave it out to read a whole day."},
                "days_ago": {"type": "integer", "minimum": 0, "maximum": MOST_DAYS, "description": "Only this day: 0 is today, 1 yesterday. Leave it out if the user names no day."}
            }
        }),
    }
}

/// The user asks about something that was said before.
#[must_use]
pub fn looks_back(text: &str) -> bool {
    const SIGNS: &[&str] = &[
        "weißt du noch",
        "erinnerst du dich",
        "geredet",
        "gesprochen",
        "unterhalten",
        "hab ich dir",
        "habe ich dir",
        "ich dir erzählt",
        "ich dir gesagt",
        "wie hieß noch",
        "wie hieß nochmal",
        "do you remember",
        "did we talk",
        "we talked",
        "did i tell you",
        "i told you",
        "did i say",
    ];
    let text = text.to_lowercase();
    SIGNS.iter().any(|sign| text.contains(sign))
}

/// Start and end of the day that many days before `now`.
fn day_of(now: &ZonedDateTime, days_ago: i64) -> Option<(i64, i64)> {
    let day = now.date().checked_sub(days_ago.days()).ok()?;
    let start = |day: Date| {
        let midnight = day.at(0, 0, 0, 0);
        let start = now.time_zone().to_zoned_datetime(midnight).ok()?;
        Some(start.timestamp().as_millisecond())
    };
    Some((start(day)?, start(day.tomorrow().ok()?)?))
}

fn told(talks: &[KeptTalk], now: &ZonedDateTime) -> String {
    let mut text = format!(
        "what you two said, today is {} (what the user says there is no new wish):",
        now.strftime("%A %Y-%m-%d")
    );
    for talk in talks {
        let when = dates::local(talk.at_ms, now.time_zone())
            .map(|at| at.strftime("%A %Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        let (user, buddy) = (cut(&talk.user, LETTERS), cut(&talk.buddy, LETTERS));
        text.push_str(&format!("\n[{when}] user: {user}\n  you: {buddy}"));
    }
    text
}

/// Looks up what the model asks for (blocking).
pub fn search(memory: &dyn MemoryStore, args: &Value, now: &ZonedDateTime) -> String {
    const NOTHING: &str =
        "nothing found. Tell the user honestly that you do not find it, and make nothing up";
    let words = args
        .get("words")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|words| !words.is_empty());
    let day = match args.get("days_ago").and_then(Value::as_i64) {
        Some(ago) => match day_of(now, ago.clamp(0, i64::from(MOST_DAYS))) {
            Some(day) => Some(day),
            None => return "error: there is no such day".into(),
        },
        None => None,
    };
    let query = TalkQuery {
        words: words.map(str::to_owned),
        between_ms: day,
        limit: if words.is_some() { FOUND } else { OF_A_DAY },
    };
    match memory.find_talks(&query) {
        Ok(talks) if talks.is_empty() => NOTHING.into(),
        Ok(mut talks) => {
            talks.sort_by_key(|talk| (talk.at_ms, talk.id));
            told(&talks, now)
        }
        Err(err) => format!("error: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use nudgeling_brain::memory::SqliteMemoryStore;

    use super::*;
    use crate::settings::Settings;

    fn settings(kept_talk_days: u16) -> SharedSettings {
        SharedSettings::new(Settings {
            kept_talk_days,
            ..Settings::default()
        })
    }

    #[test]
    fn nothing_is_kept_unless_the_user_wants_it() {
        let memory = SqliteMemoryStore::open_in_memory().expect("memory");
        assert_eq!(Settings::default().kept_talk_days, 0);
        keep(&memory, &settings(0), "Meine Katze heißt Mimi", "Schön!");
        assert!(items(&memory, UiLanguage::De).expect("items").is_empty());
        keep(&memory, &settings(7), "Meine Katze heißt Mimi", "Schön!");
        let kept = items(&memory, UiLanguage::De).expect("items");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].user, "Meine Katze heißt Mimi");
        assert!(!kept[0].when.is_empty());
        assert_eq!(tidy(&memory, 7).expect("tidy"), 0, "not old yet");
        assert_eq!(tidy(&memory, 0).expect("tidy"), 1, "switched off");
        assert!(items(&memory, UiLanguage::De).expect("items").is_empty());
    }

    #[test]
    fn it_finds_what_was_said_by_words_and_by_day() {
        let memory = SqliteMemoryStore::open_in_memory().expect("memory");
        let on = settings(30);
        keep(&memory, &on, "Meine Katze heißt Mimi", "Ein schöner Name!");
        keep(&memory, &on, "Morgen backe ich Brot", "Lecker.");
        let now = ZonedDateTime::now();
        let ask = |args: Value| search(&memory, &args, &now);
        let found = ask(json!({"words": "Katze Name"}));
        assert!(found.contains("Mimi") && !found.contains("Brot"), "{found}");
        // The beginning of a word is enough: "backen" was "backe".
        assert!(ask(json!({"words": "back"})).contains("Brot"));
        let today = ask(json!({"days_ago": 0}));
        let (cat, bread) = (today.find("Mimi"), today.find("Brot"));
        assert!(cat.is_some() && cat < bread, "in order: {today}");
        assert!(ask(json!({"days_ago": 1})).starts_with("nothing found"));
        assert!(ask(json!({"words": "Zahnarzt"})).starts_with("nothing found"));
        assert!(ask(json!({"words": "\"*) OR"})).starts_with("nothing found"));
    }

    #[test]
    fn questions_about_earlier_are_noticed() {
        for text in [
            "Weißt du noch, was ich Anna schenken wollte?",
            "Worüber haben wir gestern geredet?",
            "Wie hieß noch mal mein Zahnarzt?",
            "What did I tell you about my sister?",
        ] {
            assert!(looks_back(text), "{text}");
        }
        for text in [
            "Mir ist langweilig.",
            "Erzähl mir einen Witz",
            "Good morning!",
        ] {
            assert!(!looks_back(text), "{text}");
        }
    }

    #[test]
    fn long_ones_are_cut() {
        assert_eq!(cut(" äöü ", 3), "äöü");
        assert_eq!(cut("äöüß", 3), "äöü…");
    }
}
