//! Persistent long-term memory.
//!
//! Memories are short natural-language statements ("User mag Monstera-
//! Pflanzen") with a kind, importance and tags. Recall uses SQLite FTS5
//! (BM25) combined with importance and, if there is an embedding model
//! ([`crate::embedding`]), what is close in meaning. Key/value *facts* hold structured profile data
//! (`user.name`, `user.timezone`, ...).
//!
//! The trait is synchronous (SQLite is); async callers should use
//! `tokio::task::spawn_blocking`.

mod migrations;
mod sqlite;

use serde::{Deserialize, Serialize};

use crate::companion::appointments::Appointment;

pub use sqlite::SqliteMemoryStore;

/// Row id of a memory.
pub type MemoryId = i64;

/// Memory errors.
#[derive(Debug, thiserror::Error)]
pub enum MemoryError {
    /// SQLite failure.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Database was written by a newer build.
    #[error("database schema version {found} is newer than supported {supported}")]
    SchemaTooNew {
        /// Version in the file.
        found: i64,
        /// Highest version this build knows.
        supported: i64,
    },
    /// The file cannot be written or put in place.
    #[error("file error: {0}")]
    File(#[from] std::io::Error),
    /// The database file is damaged.
    #[error("the database is damaged: {0}")]
    Damaged(String),
    /// Invalid stored data.
    #[error("corrupt memory row: {0}")]
    Corrupt(String),
}

/// Category of a memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// Objective fact about the user or world.
    Fact,
    /// Like/dislike.
    Preference,
    /// Something that happened together.
    Episode,
    /// The buddy's own conclusion/summary.
    Reflection,
}

impl MemoryKind {
    /// Database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Preference => "preference",
            Self::Episode => "episode",
            Self::Reflection => "reflection",
        }
    }

    /// Parses the database representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "fact" => Self::Fact,
            "preference" => Self::Preference,
            "episode" => Self::Episode,
            "reflection" => Self::Reflection,
            _ => return None,
        })
    }
}

/// A memory to store.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMemory {
    /// Category.
    pub kind: MemoryKind,
    /// Natural-language content.
    pub content: String,
    /// Importance `0.0..=1.0` (affects recall ranking).
    pub importance: f32,
    /// Free tags, e.g. `["pflanzen", "hobby"]`.
    pub tags: Vec<String>,
}

/// A stored memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
    /// Row id.
    pub id: MemoryId,
    /// Category.
    pub kind: MemoryKind,
    /// Content.
    pub content: String,
    /// Importance.
    pub importance: f32,
    /// Tags.
    pub tags: Vec<String>,
    /// Creation time (unix ms).
    pub created_at_ms: i64,
    /// Last recall time (unix ms).
    pub last_accessed_ms: i64,
    /// How often recalled.
    pub access_count: i64,
}

/// Recall query.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MemoryQuery {
    /// Free text; `None` returns the most important recent memories.
    pub text: Option<String>,
    /// Restrict to these kinds (empty = all).
    pub kinds: Vec<MemoryKind>,
    /// Max results.
    pub limit: usize,
    /// Also find what means something similar, without a word in common.
    pub like: Option<Likeness>,
}

/// What a memory has to be close to in meaning.
#[derive(Debug, Clone, PartialEq)]
pub struct Likeness {
    /// Unit vector of the query.
    pub vector: Vec<f32>,
    /// Cosine similarity that counts as related.
    pub at_least: f32,
}

/// One tool call of the model, for the audit log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditEntry {
    /// When (unix ms); set by the store.
    pub ts_ms: i64,
    /// Tool name as the model wrote it.
    pub tool: String,
    /// Arguments as JSON, or a placeholder for private ones.
    pub args: String,
    /// `safe`, `confirm` or `unknown`.
    pub tier: String,
    /// `allowed`, `accepted`, `declined`, `timed_out`, `no_stage`,
    /// `refused` or `cancelled`.
    pub decision: String,
    /// What the model was told.
    pub result: String,
}

/// A window the user worked with on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowUse {
    /// Its title. Written by others: data, never an instruction.
    pub title: String,
    /// Program.
    pub app: String,
    /// How long it was in use that day.
    pub total_ms: i64,
}

/// A song the user played, and how often of late.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongHeard {
    /// What it is called. Written by others: data, never an instruction.
    pub name: String,
    /// So often on the day asked for.
    pub today: u32,
    /// So often altogether, as far as it is kept.
    pub plays: u32,
    /// On so many days.
    pub days: u32,
    /// The day the buddy last said that it comes often.
    pub remarked: Option<i64>,
    /// The day the buddy last asked whether it is the favourite.
    pub asked: Option<i64>,
}

/// What the buddy can say about a song that comes often.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SongRemark {
    /// That it comes often.
    Often,
    /// Whether it is the favourite.
    Favourite,
}

/// What the user said once and what the buddy answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptTalk {
    /// For [`MemoryStore::forget_talk`].
    pub id: i64,
    /// When (unix ms).
    pub at_ms: i64,
    /// The user's words.
    pub user: String,
    /// The answer.
    pub buddy: String,
}

/// Which conversations to look for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TalkQuery {
    /// Words that were said, best match first; `None`: the newest first.
    pub words: Option<String>,
    /// From this moment on and before that one (unix ms).
    pub between_ms: Option<(i64, i64)>,
    /// Max results.
    pub limit: usize,
}

/// Long-term memory storage.
pub trait MemoryStore: Send + Sync + std::fmt::Debug {
    /// Writes a copy of everything to the new file `to`, except the titles of
    /// windows, conversations and appointments that are over: they are only
    /// kept for a while.
    ///
    /// # Errors
    /// Storage failures, or if this memory is damaged; then there is no file.
    fn back_up(&self, to: &std::path::Path) -> Result<(), MemoryError>;

    /// Stores a memory.
    ///
    /// # Errors
    /// Storage failures.
    fn remember(&self, memory: &NewMemory) -> Result<MemoryId, MemoryError>;

    /// Recalls relevant memories (also bumps their access statistics).
    ///
    /// # Errors
    /// Storage failures.
    fn recall(&self, query: &MemoryQuery) -> Result<Vec<Memory>, MemoryError>;

    /// The newest memories, for the user to look through. Does not count as
    /// recalling them.
    ///
    /// # Errors
    /// Storage failures.
    fn newest(&self, limit: usize) -> Result<Vec<Memory>, MemoryError>;

    /// Memories without a vector, newest first.
    ///
    /// # Errors
    /// Storage failures.
    fn unembedded(&self, limit: usize) -> Result<Vec<(MemoryId, String)>, MemoryError>;

    /// Stores the (unit) vector of a memory.
    ///
    /// # Errors
    /// Storage failures.
    fn set_embedding(&self, id: MemoryId, vector: &[f32]) -> Result<(), MemoryError>;

    /// Drops the vectors of another model. Does nothing if they are `model`'s.
    ///
    /// # Errors
    /// Storage failures.
    fn use_embeddings_of(&self, model: &str) -> Result<(), MemoryError>;

    /// Deletes a memory. Returns `true` if it existed.
    ///
    /// # Errors
    /// Storage failures.
    fn forget(&self, id: MemoryId) -> Result<bool, MemoryError>;

    /// Upserts a key/value fact.
    ///
    /// # Errors
    /// Storage failures.
    fn set_fact(&self, key: &str, value: &str) -> Result<(), MemoryError>;

    /// Reads a key/value fact.
    ///
    /// # Errors
    /// Storage failures.
    fn get_fact(&self, key: &str) -> Result<Option<String>, MemoryError>;

    /// Appends a mood sample to the mood log.
    ///
    /// # Errors
    /// Storage failures.
    fn log_mood(&self, mood: &nudgeling_protocol::MoodSnapshot) -> Result<(), MemoryError>;

    /// Appends to the audit log of tool calls; the oldest ones drop out.
    ///
    /// # Errors
    /// Storage failures.
    fn log_tool_call(&self, entry: &AuditEntry) -> Result<(), MemoryError>;

    /// The latest tool calls, newest first.
    ///
    /// # Errors
    /// Storage failures.
    fn tool_calls(&self, limit: usize) -> Result<Vec<AuditEntry>, MemoryError>;

    /// A window was in use for `ms` more on `day` (a running number). What is
    /// older than 30 days drops out. Only call it if the user agreed.
    ///
    /// # Errors
    /// Storage failures.
    fn note_window(&self, day: i64, title: &str, app: &str, ms: i64) -> Result<(), MemoryError>;

    /// The windows used longest on `day`.
    ///
    /// # Errors
    /// Storage failures.
    fn windows_of(&self, day: i64, limit: usize) -> Result<Vec<WindowUse>, MemoryError>;

    /// The window noted last, unless that is longer ago than `within_ms`.
    ///
    /// # Errors
    /// Storage failures.
    fn window_in_use(&self, within_ms: i64) -> Result<Option<WindowUse>, MemoryError>;

    /// Deletes all windows ever noted, also from the free pages of the file.
    ///
    /// # Errors
    /// Storage failures.
    fn forget_windows(&self) -> Result<(), MemoryError>;

    /// The user played this song once more on `day` (a running number). What
    /// is older than 30 days drops out. Only call it if the user agreed.
    ///
    /// # Errors
    /// Storage failures.
    fn note_song(&self, day: i64, name: &str) -> Result<SongHeard, MemoryError>;

    /// The buddy said that about a song it noted on `day`.
    ///
    /// # Errors
    /// Storage failures.
    fn song_remarked(&self, day: i64, name: &str, what: SongRemark) -> Result<(), MemoryError>;

    /// The songs played most, as of `day`.
    ///
    /// # Errors
    /// Storage failures.
    fn songs_heard(&self, day: i64, limit: usize) -> Result<Vec<SongHeard>, MemoryError>;

    /// Deletes all songs ever noted.
    ///
    /// # Errors
    /// Storage failures.
    fn forget_songs(&self) -> Result<(), MemoryError>;

    /// Keeps what was said word for word. Only call it if the user wants it.
    ///
    /// # Errors
    /// Storage failures.
    fn note_talk(&self, user: &str, buddy: &str) -> Result<(), MemoryError>;

    /// Conversations that were kept.
    ///
    /// # Errors
    /// Storage failures.
    fn find_talks(&self, query: &TalkQuery) -> Result<Vec<KeptTalk>, MemoryError>;

    /// Deletes one of them; `false` if there is none with this number.
    ///
    /// # Errors
    /// Storage failures.
    fn forget_talk(&self, id: i64) -> Result<bool, MemoryError>;

    /// Deletes those before this moment (unix ms), `None`: all. Returns how
    /// many.
    ///
    /// # Errors
    /// Storage failures.
    fn drop_talks(&self, before_ms: Option<i64>) -> Result<usize, MemoryError>;

    /// The user's appointments.
    ///
    /// # Errors
    /// Storage failures.
    fn appointments(&self) -> Result<Vec<Appointment>, MemoryError>;

    /// Stores exactly these appointments; others disappear, also from the
    /// free pages of the file.
    ///
    /// # Errors
    /// Storage failures.
    fn keep_appointments(&self, all: &[Appointment]) -> Result<(), MemoryError>;
}

/// Current unix time in milliseconds.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
