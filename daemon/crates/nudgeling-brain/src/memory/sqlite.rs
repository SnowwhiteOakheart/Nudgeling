//! SQLite-backed [`MemoryStore`].

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use nudgeling_protocol::MoodSnapshot;
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Row, params};

use crate::companion::appointments::Appointment;

use super::{
    AuditEntry, KeptTalk, Likeness, Memory, MemoryError, MemoryId, MemoryKind, MemoryQuery,
    MemoryStore, NewMemory, SongHeard, SongRemark, TalkQuery, WindowUse, migrations, now_ms,
};

const DEFAULT_LIMIT: usize = 8;
/// Tool calls kept in the audit log.
const AUDIT_ROWS: i64 = 5000;

/// SQLite memory store (WAL mode, FTS5 recall).
#[derive(Debug)]
pub struct SqliteMemoryStore {
    conn: Mutex<Connection>,
}

impl SqliteMemoryStore {
    /// Opens (or creates) the database file and runs migrations.
    ///
    /// # Errors
    /// SQLite or migration failures.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, MemoryError> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // With WAL a power cut can cost the last seconds, never the file; it
        // does not wait for the disk with every small note.
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    /// Opens a transient in-memory database (tests).
    ///
    /// # Errors
    /// SQLite or migration failures.
    pub fn open_in_memory() -> Result<Self, MemoryError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, MemoryError> {
        conn.pragma_update(None, "foreign_keys", true)?;
        // What is deleted or overwritten is gone from the free pages of the
        // file as well.
        conn.pragma_update(None, "secure_delete", true)?;
        migrations::migrate(&mut conn)?;
        // The index for searching keeps the words of deleted memories otherwise.
        for index in ["memories_fts", "talks_fts"] {
            conn.execute(
                &format!("INSERT INTO {index}({index}, rank) VALUES('secure-delete', 1)"),
                [],
            )?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Current schema version.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn schema_version(&self) -> Result<i64, MemoryError> {
        Ok(self
            .lock()
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    /// Looks whether the file at `path` is a sound memory that this version
    /// can read. Changes nothing.
    ///
    /// # Errors
    /// [`MemoryError::Damaged`], [`MemoryError::SchemaTooNew`], or it cannot be
    /// opened.
    pub fn check(path: impl AsRef<Path>) -> Result<(), MemoryError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        check(&conn)?;
        migrations::check_version(&conn)?;
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn check(conn: &Connection) -> Result<(), MemoryError> {
    let found: Result<String, _> = conn.pragma_query_value(None, "quick_check", |row| row.get(0));
    match found {
        Ok(found) if found == "ok" => Ok(()),
        Ok(found) => Err(MemoryError::Damaged(found)),
        Err(err)
            if matches!(
                err.sqlite_error_code(),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            ) =>
        {
            Err(MemoryError::Damaged(err.to_string()))
        }
        Err(err) => Err(err.into()),
    }
}

/// Builds a safe FTS5 query: every word quoted, OR-combined.
fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(|t| format!("\"{}\"", t.to_lowercase()))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

/// The same, and the beginning of a longer word is enough: words change their
/// endings.
fn fts_beginnings(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(|t| {
            let any_end = if t.chars().count() >= 4 { "*" } else { "" };
            format!("\"{}\"{any_end}", t.to_lowercase())
        })
        .collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

/// Encodes kinds as `,fact,episode,` for an `instr()` filter (empty = all).
fn kinds_filter(kinds: &[MemoryKind]) -> String {
    if kinds.is_empty() {
        String::new()
    } else {
        let joined: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
        format!(",{},", joined.join(","))
    }
}

fn row_to_memory(row: &Row<'_>) -> rusqlite::Result<Memory> {
    let kind: String = row.get("kind")?;
    let tags: String = row.get("tags")?;
    let importance: f64 = row.get("importance")?;
    Ok(Memory {
        id: row.get("id")?,
        kind: MemoryKind::parse(&kind).unwrap_or(MemoryKind::Fact),
        content: row.get("content")?,
        #[allow(clippy::cast_possible_truncation)]
        importance: importance as f32,
        tags: tags
            .split(',')
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect(),
        created_at_ms: row.get("created_at_ms")?,
        last_accessed_ms: row.get("last_accessed_ms")?,
        access_count: row.get("access_count")?,
    })
}

const COLUMNS: &str = "m.id, m.kind, m.content, m.importance, m.tags, m.created_at_ms, m.last_accessed_ms, m.access_count";

/// Fact with the name of the model the vectors come from.
const EMBEDDING_MODEL: &str = "memory.embedding_model";

fn by_words(
    conn: &Connection,
    text: Option<&str>,
    kinds: &str,
    limit: i64,
) -> Result<Vec<Memory>, MemoryError> {
    let Some(fts) = text.and_then(fts_query) else {
        return Ok(Vec::new());
    };
    // bm25(): lower is better. Importance pulls results up.
    let sql = format!(
        "SELECT {COLUMNS} FROM memories_fts f JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1 AND (?2 = '' OR instr(?2, ',' || m.kind || ',') > 0)
         ORDER BY bm25(memories_fts) - (m.importance * 2.0) LIMIT ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![fts, kinds, limit], row_to_memory)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Compares with every memory: there are hundreds of them, not millions.
fn by_meaning(
    conn: &Connection,
    like: &Likeness,
    kinds: &str,
    limit: usize,
) -> Result<Vec<Memory>, MemoryError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS}, m.embedding FROM memories m
         WHERE m.embedding IS NOT NULL AND (?1 = '' OR instr(?1, ',' || m.kind || ',') > 0)"
    ))?;
    let rows = stmt.query_map(params![kinds], |row| {
        let bytes: Vec<u8> = row.get("embedding")?;
        Ok((similarity(&like.vector, &bytes), row_to_memory(row)?))
    })?;
    let mut found = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    found.retain(|(similarity, _)| *similarity >= like.at_least);
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(limit);
    Ok(found.into_iter().map(|(_, memory)| memory).collect())
}

/// Cosine of two unit vectors, the second one as stored; 0 if they do not
/// come from the same model.
fn similarity(a: &[f32], stored: &[u8]) -> f32 {
    let (b, rest) = stored.as_chunks::<4>();
    if a.len() != b.len() || !rest.is_empty() {
        return 0.0;
    }
    a.iter()
        .zip(b)
        .map(|(a, b)| a * f32::from_le_bytes(*b))
        .sum()
}

/// Puts two rankings together: what is far up in both comes first
/// (reciprocal rank fusion).
fn merge(words: &mut Vec<Memory>, meaning: Vec<Memory>) {
    let score = |rank: usize| 1.0 / (10.0 + f64::from(u32::try_from(rank).unwrap_or(u32::MAX)));
    let mut scored: Vec<(f64, Memory)> = Vec::new();
    for ranking in [std::mem::take(words), meaning] {
        for (rank, memory) in ranking.into_iter().enumerate() {
            match scored.iter_mut().find(|(_, m)| m.id == memory.id) {
                Some((sum, _)) => *sum += score(rank),
                None => scored.push((score(rank), memory)),
            }
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    words.extend(scored.into_iter().map(|(_, memory)| memory));
}

/// Windows are kept for this many days.
const WINDOW_DAYS: i64 = 30;

fn row_to_window(row: &rusqlite::Row<'_>) -> rusqlite::Result<WindowUse> {
    Ok(WindowUse {
        title: row.get(0)?,
        app: row.get(1)?,
        total_ms: row.get(2)?,
    })
}

/// Songs are kept for this many days.
const SONG_DAYS: i64 = 30;

/// One line for each song, as of the day `?1`.
const SONGS: &str =
    "SELECT name, SUM(CASE WHEN day = ?1 THEN plays ELSE 0 END), SUM(plays), COUNT(*),
        MAX(CASE WHEN remarked THEN day END), MAX(CASE WHEN asked THEN day END)
     FROM songs_heard";

fn row_to_song(row: &rusqlite::Row<'_>) -> rusqlite::Result<SongHeard> {
    Ok(SongHeard {
        name: row.get(0)?,
        today: row.get(1)?,
        plays: row.get(2)?,
        days: row.get(3)?,
        remarked: row.get(4)?,
        asked: row.get(5)?,
    })
}

impl MemoryStore for SqliteMemoryStore {
    fn back_up(&self, to: &Path) -> Result<(), MemoryError> {
        // Under another name until it is complete.
        let unfinished = to.with_extension("unfinished");
        let remove = |file: &Path| match std::fs::remove_file(file) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
        remove(&unfinished)?;
        let name = unfinished
            .to_str()
            .ok_or_else(|| std::io::Error::other("the path is not Unicode"))?;
        let written = (|| {
            {
                let conn = self.lock();
                check(&conn)?;
                conn.execute("VACUUM INTO ?1", params![name])?;
            }
            let copy = Connection::open(&unfinished)?;
            copy.execute("DELETE FROM windows_used", [])?;
            copy.execute("DELETE FROM songs_heard", [])?;
            copy.execute("DELETE FROM talks", [])?;
            copy.execute(
                "DELETE FROM appointments WHERE ends_ms < ?1",
                params![now_ms()],
            )?;
            copy.execute_batch("VACUUM;")?;
            check(&copy)?;
            copy.close().map_err(|(_, err)| err)?;
            std::fs::rename(&unfinished, to)?;
            Ok(())
        })();
        if written.is_err() {
            let _ = remove(&unfinished);
        }
        written
    }

    fn remember(&self, memory: &NewMemory) -> Result<MemoryId, MemoryError> {
        let now = now_ms();
        let tags = memory
            .tags
            .iter()
            .map(|t| t.replace(',', " ").trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let conn = self.lock();
        conn.execute(
            "INSERT INTO memories (kind, content, importance, tags, created_at_ms, last_accessed_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                memory.kind.as_str(),
                memory.content,
                f64::from(memory.importance.clamp(0.0, 1.0)),
                tags,
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    fn recall(&self, query: &MemoryQuery) -> Result<Vec<Memory>, MemoryError> {
        let limit = i64::try_from(if query.limit == 0 {
            DEFAULT_LIMIT
        } else {
            query.limit
        })
        .unwrap_or(i64::MAX);
        let kinds = kinds_filter(&query.kinds);
        let mut conn = self.lock();
        let tx = conn.transaction()?;

        let memories = if let Some(like) = &query.like {
            let mut found = by_words(&tx, query.text.as_deref(), &kinds, limit)?;
            let related = by_meaning(&tx, like, &kinds, query.limit.max(DEFAULT_LIMIT))?;
            merge(&mut found, related);
            found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            found
        } else if query.text.as_deref().and_then(fts_query).is_some() {
            by_words(&tx, query.text.as_deref(), &kinds, limit)?
        } else {
            let sql = format!(
                "SELECT {COLUMNS} FROM memories m
                 WHERE (?1 = '' OR instr(?1, ',' || m.kind || ',') > 0)
                 ORDER BY m.importance DESC, m.created_at_ms DESC LIMIT ?2"
            );
            let mut stmt = tx.prepare(&sql)?;
            stmt.query_map(params![kinds, limit], row_to_memory)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        {
            let now = now_ms();
            let mut touch = tx.prepare(
                "UPDATE memories SET last_accessed_ms = ?1, access_count = access_count + 1
                 WHERE id = ?2",
            )?;
            for memory in &memories {
                touch.execute(params![now, memory.id])?;
            }
        }
        tx.commit()?;
        Ok(memories)
    }

    fn newest(&self, limit: usize) -> Result<Vec<Memory>, MemoryError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM memories m ORDER BY m.id DESC LIMIT ?1"
        ))?;
        let rows = stmt.query_map(
            params![i64::try_from(limit).unwrap_or(i64::MAX)],
            row_to_memory,
        )?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn unembedded(&self, limit: usize) -> Result<Vec<(MemoryId, String)>, MemoryError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, content FROM memories WHERE embedding IS NULL ORDER BY id DESC LIMIT ?1",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn set_embedding(&self, id: MemoryId, vector: &[f32]) -> Result<(), MemoryError> {
        let bytes: Vec<u8> = vector.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.lock().execute(
            "UPDATE memories SET embedding = ?2 WHERE id = ?1",
            params![id, bytes],
        )?;
        Ok(())
    }

    fn use_embeddings_of(&self, model: &str) -> Result<(), MemoryError> {
        if self.get_fact(EMBEDDING_MODEL)?.as_deref() != Some(model) {
            self.lock()
                .execute("UPDATE memories SET embedding = NULL", [])?;
            self.set_fact(EMBEDDING_MODEL, model)?;
        }
        Ok(())
    }

    fn forget(&self, id: MemoryId) -> Result<bool, MemoryError> {
        Ok(self
            .lock()
            .execute("DELETE FROM memories WHERE id = ?1", params![id])?
            > 0)
    }

    fn set_fact(&self, key: &str, value: &str) -> Result<(), MemoryError> {
        self.lock().execute(
            "INSERT INTO facts (key, value, updated_at_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at_ms = excluded.updated_at_ms",
            params![key, value, now_ms()],
        )?;
        Ok(())
    }

    fn get_fact(&self, key: &str) -> Result<Option<String>, MemoryError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT value FROM facts WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn log_mood(&self, mood: &MoodSnapshot) -> Result<(), MemoryError> {
        let label = serde_json::to_value(mood.label)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .ok_or_else(|| MemoryError::Corrupt("unserializable mood label".into()))?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO mood_log (ts_ms, label, energy, valence, playfulness)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                now_ms(),
                label,
                f64::from(mood.energy),
                f64::from(mood.valence),
                f64::from(mood.playfulness)
            ],
        )?;
        conn.execute(
            "DELETE FROM mood_log WHERE id <= ?1",
            params![conn.last_insert_rowid() - AUDIT_ROWS],
        )?;
        Ok(())
    }

    fn log_tool_call(&self, entry: &AuditEntry) -> Result<(), MemoryError> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO tool_calls (ts_ms, tool, args, tier, decision, result)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                now_ms(),
                entry.tool,
                entry.args,
                entry.tier,
                entry.decision,
                entry.result
            ],
        )?;
        conn.execute(
            "DELETE FROM tool_calls WHERE id <= ?1",
            params![conn.last_insert_rowid() - AUDIT_ROWS],
        )?;
        Ok(())
    }

    fn tool_calls(&self, limit: usize) -> Result<Vec<AuditEntry>, MemoryError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT ts_ms, tool, args, tier, decision, result FROM tool_calls
             ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
            Ok(AuditEntry {
                ts_ms: row.get(0)?,
                tool: row.get(1)?,
                args: row.get(2)?,
                tier: row.get(3)?,
                decision: row.get(4)?,
                result: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn note_window(&self, day: i64, title: &str, app: &str, ms: i64) -> Result<(), MemoryError> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO windows_used (day, title, app, total_ms, last_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(day, title, app) DO UPDATE
             SET total_ms = total_ms + excluded.total_ms, last_ms = excluded.last_ms",
            params![day, title, app, ms, now_ms()],
        )?;
        conn.execute(
            "DELETE FROM windows_used WHERE day <= ?1",
            params![day - WINDOW_DAYS],
        )?;
        Ok(())
    }

    fn windows_of(&self, day: i64, limit: usize) -> Result<Vec<WindowUse>, MemoryError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT title, app, total_ms FROM windows_used WHERE day = ?1
             ORDER BY total_ms DESC LIMIT ?2",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![day, limit], row_to_window)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn window_in_use(&self, within_ms: i64) -> Result<Option<WindowUse>, MemoryError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT title, app, total_ms FROM windows_used WHERE last_ms >= ?1
                 ORDER BY last_ms DESC LIMIT 1",
                params![now_ms() - within_ms],
                row_to_window,
            )
            .optional()?)
    }

    fn forget_windows(&self) -> Result<(), MemoryError> {
        self.lock().execute("DELETE FROM windows_used", [])?;
        Ok(())
    }

    fn note_song(&self, day: i64, name: &str) -> Result<SongHeard, MemoryError> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO songs_heard (day, name, plays) VALUES (?1, ?2, 1)
             ON CONFLICT(day, name) DO UPDATE SET plays = plays + 1",
            params![day, name],
        )?;
        conn.execute(
            "DELETE FROM songs_heard WHERE day <= ?1",
            params![day - SONG_DAYS],
        )?;
        let one = format!("{SONGS} WHERE name = ?2 GROUP BY name");
        Ok(conn.query_row(&one, params![day, name], row_to_song)?)
    }

    fn song_remarked(&self, day: i64, name: &str, what: SongRemark) -> Result<(), MemoryError> {
        let sql = match what {
            SongRemark::Often => "UPDATE songs_heard SET remarked = 1 WHERE day = ?1 AND name = ?2",
            SongRemark::Favourite => {
                "UPDATE songs_heard SET asked = 1 WHERE day = ?1 AND name = ?2"
            }
        };
        self.lock().execute(sql, params![day, name])?;
        Ok(())
    }

    fn songs_heard(&self, day: i64, limit: usize) -> Result<Vec<SongHeard>, MemoryError> {
        let conn = self.lock();
        let most = format!(
            "{SONGS} WHERE day > ?2 GROUP BY name ORDER BY SUM(plays) DESC, MAX(day) DESC, name LIMIT ?3"
        );
        let mut stmt = conn.prepare(&most)?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![day, day - SONG_DAYS, limit], row_to_song)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn forget_songs(&self) -> Result<(), MemoryError> {
        self.lock().execute("DELETE FROM songs_heard", [])?;
        Ok(())
    }

    fn note_talk(&self, user: &str, buddy: &str) -> Result<(), MemoryError> {
        self.lock().execute(
            "INSERT INTO talks (at_ms, user, buddy) VALUES (?1, ?2, ?3)",
            params![now_ms(), user, buddy],
        )?;
        Ok(())
    }

    fn find_talks(&self, query: &TalkQuery) -> Result<Vec<KeptTalk>, MemoryError> {
        let words = match &query.words {
            Some(words) => match fts_beginnings(words) {
                Some(words) => Some(words),
                None => return Ok(Vec::new()),
            },
            None => None,
        };
        let (from, to) = query.between_ms.unwrap_or((i64::MIN, i64::MAX));
        let limit = i64::try_from(query.limit).unwrap_or(i64::MAX);
        let to_talk = |row: &Row<'_>| {
            Ok(KeptTalk {
                id: row.get(0)?,
                at_ms: row.get(1)?,
                user: row.get(2)?,
                buddy: row.get(3)?,
            })
        };
        let conn = self.lock();
        let found = if let Some(words) = words {
            conn.prepare(
                "SELECT t.id, t.at_ms, t.user, t.buddy
                 FROM talks_fts f JOIN talks t ON t.id = f.rowid
                 WHERE talks_fts MATCH ?1 AND t.at_ms >= ?2 AND t.at_ms < ?3
                 ORDER BY bm25(talks_fts), t.id DESC LIMIT ?4",
            )?
            .query_map(params![words, from, to, limit], to_talk)?
            .collect::<rusqlite::Result<_>>()?
        } else {
            conn.prepare(
                "SELECT id, at_ms, user, buddy FROM talks
                 WHERE at_ms >= ?1 AND at_ms < ?2 ORDER BY at_ms DESC, id DESC LIMIT ?3",
            )?
            .query_map(params![from, to, limit], to_talk)?
            .collect::<rusqlite::Result<_>>()?
        };
        Ok(found)
    }

    fn forget_talk(&self, id: i64) -> Result<bool, MemoryError> {
        let gone = self
            .lock()
            .execute("DELETE FROM talks WHERE id = ?1", params![id])?;
        Ok(gone > 0)
    }

    fn drop_talks(&self, before_ms: Option<i64>) -> Result<usize, MemoryError> {
        Ok(self.lock().execute(
            "DELETE FROM talks WHERE ?1 IS NULL OR at_ms < ?1",
            params![before_ms],
        )?)
    }

    fn appointments(&self) -> Result<Vec<Appointment>, MemoryError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, starts_ms, ends_ms, title, is_meeting, is_reminded
             FROM appointments ORDER BY starts_ms",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Appointment {
                id: row.get(0)?,
                starts_ms: row.get(1)?,
                ends_ms: row.get(2)?,
                title: row.get(3)?,
                is_meeting: row.get(4)?,
                is_reminded: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn keep_appointments(&self, all: &[Appointment]) -> Result<(), MemoryError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM appointments", [])?;
        for a in all {
            tx.execute(
                "INSERT INTO appointments
                 (id, starts_ms, ends_ms, title, is_meeting, is_reminded)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    a.id,
                    a.starts_ms,
                    a.ends_ms,
                    a.title,
                    a.is_meeting,
                    a.is_reminded
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_protocol::MoodLabel;

    fn store() -> SqliteMemoryStore {
        SqliteMemoryStore::open_in_memory().expect("open")
    }

    fn mem(kind: MemoryKind, content: &str, importance: f32) -> NewMemory {
        NewMemory {
            kind,
            content: content.into(),
            importance,
            tags: vec!["test".into()],
        }
    }

    #[test]
    fn what_is_forgotten_is_gone_from_the_file() {
        let path = std::env::temp_dir().join(format!("nudgeling-forget-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let has = |word: &str| {
            let file = std::fs::read(&path).expect("file").to_ascii_lowercase();
            file.windows(word.len()).any(|part| part == word.as_bytes())
        };
        let s = SqliteMemoryStore::open(&path).expect("open");
        for text in ["Mag Radieschen", "Zitronenfalter im Garten", "Trinkt Kakao"] {
            s.remember(&mem(MemoryKind::Episode, text, 0.5))
                .expect("insert");
        }
        drop(s);
        assert!(has("zitronenfalter") && has("kakao"));
        let s = SqliteMemoryStore::open(&path).expect("open");
        let query = MemoryQuery {
            text: Some("Zitronenfalter".into()),
            kinds: vec![],
            limit: 5,
            like: None,
        };
        let found = s.recall(&query).expect("recall");
        assert!(s.forget(found[0].id).expect("forget"));
        assert!(s.recall(&query).expect("recall").is_empty());
        drop(s);
        assert!(!has("zitronenfalter"));
        assert!(has("kakao"));
        std::fs::remove_file(&path).expect("cleaned");
    }

    #[test]
    fn windows_add_up_grow_old_and_are_forgotten() {
        let s = store();
        for (day, title, ms) in [
            (1, "alt", 5),
            (31, "Brief", 10),
            (31, "Film", 15),
            (31, "Brief", 10),
        ] {
            s.note_window(day, title, "app", ms).expect("note");
        }
        let used = s.windows_of(31, 5).expect("windows");
        let used: Vec<_> = used
            .iter()
            .map(|w| (w.title.as_str(), w.total_ms))
            .collect();
        assert_eq!(used, [("Brief", 20), ("Film", 15)]);
        assert!(s.windows_of(1, 5).expect("windows").is_empty(), "too old");
        assert!(s.window_in_use(60_000).expect("window").is_some());
        s.forget_windows().expect("forget");
        assert_eq!(s.window_in_use(60_000).expect("window"), None);
    }

    #[test]
    fn songs_are_counted_grow_old_and_are_forgotten() {
        let s = store();
        for (day, name) in [(1, "Regen"), (30, "Regen"), (31, "Wind"), (31, "Regen")] {
            s.note_song(day, name).expect("note");
        }
        let heard = s.note_song(31, "Regen").expect("note");
        assert_eq!(
            (heard.today, heard.plays, heard.days),
            (2, 3, 2),
            "one is too old"
        );
        assert_eq!((heard.remarked, heard.asked), (None, None));
        s.song_remarked(31, "Regen", SongRemark::Often)
            .expect("said");
        let all = s.songs_heard(32, 5).expect("songs");
        let names: Vec<_> = all.iter().map(|h| (h.name.as_str(), h.today)).collect();
        assert_eq!(names, [("Regen", 0), ("Wind", 0)]);
        assert_eq!((all[0].remarked, all[0].asked), (Some(31), None));
        s.song_remarked(31, "Wind", SongRemark::Favourite)
            .expect("said");
        assert_eq!(s.note_song(33, "Wind").expect("note").asked, Some(31));
        s.forget_songs().expect("forget");
        assert!(s.songs_heard(33, 5).expect("songs").is_empty());
    }

    fn appointment(id: u32, starts_ms: i64, title: &str) -> Appointment {
        Appointment {
            id,
            starts_ms,
            ends_ms: starts_ms + 3_600_000,
            title: title.to_owned(),
            is_meeting: true,
            is_reminded: false,
        }
    }

    #[test]
    fn keeps_exactly_the_appointments_it_is_given() {
        let s = store();
        let all = [appointment(1, 5, "Zahnarzt"), appointment(2, 9, "Kino")];
        s.keep_appointments(&all).expect("keep");
        assert_eq!(s.appointments().expect("read"), all);
        s.keep_appointments(&all[1..]).expect("keep");
        assert_eq!(s.appointments().expect("read"), all[1..]);
    }

    #[test]
    fn a_backup_has_everything_but_windows_and_talks() {
        let folder = std::env::temp_dir().join(format!("nudgeling-copy-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let (file, copy) = (folder.join("memory.sqlite3"), folder.join("copy.sqlite3"));
        {
            let s = SqliteMemoryStore::open(&file).expect("open");
            s.remember(&mem(MemoryKind::Fact, "mag Tee", 0.5))
                .expect("remember");
            s.set_fact("key", "value").expect("fact");
            s.note_window(1, "Geheimer Titel", "app", 5).expect("note");
            s.note_song(1, "Geheimer Titel").expect("song");
            s.note_talk("Geheimer Titel", "Oh!").expect("talk");
            let past = appointment(1, 5, "Geheimer Titel");
            let ahead = appointment(2, now_ms() + 3_600_000, "Kino");
            s.keep_appointments(&[past, ahead]).expect("keep");
            s.back_up(&copy).expect("backup");
        }
        SqliteMemoryStore::check(&copy).expect("sound");
        let bytes = std::fs::read(&copy).expect("read");
        // In small letters as well: so the search index has it.
        for title in ["Geheimer Titel", "geheimer"] {
            let title = title.as_bytes();
            assert!(!bytes.windows(title.len()).any(|part| part == title));
        }
        {
            let s = SqliteMemoryStore::open(&copy).expect("open");
            assert_eq!(s.get_fact("key").expect("fact").as_deref(), Some("value"));
            assert_eq!(s.appointments().expect("read").len(), 1, "the one ahead");
            let query = MemoryQuery {
                text: Some("Tee".into()),
                ..MemoryQuery::default()
            };
            assert_eq!(s.recall(&query).expect("recall").len(), 1, "still found");
        }
        // Damage in the middle of the file is noticed, and so is another file.
        let mut damaged = bytes;
        for byte in damaged.iter_mut().skip(4096).take(8192) {
            *byte = 0x5a;
        }
        std::fs::write(&copy, damaged).expect("write");
        let check = SqliteMemoryStore::check(&copy);
        assert!(matches!(check, Err(MemoryError::Damaged(_))), "{check:?}");
        std::fs::write(&copy, "nothing of the kind, not a database at all").expect("write");
        let check = SqliteMemoryStore::check(&copy);
        assert!(matches!(check, Err(MemoryError::Damaged(_))), "{check:?}");
        std::fs::remove_dir_all(&folder).expect("tidy");
    }

    #[test]
    fn talks_are_found_and_forgotten() {
        let s = store();
        s.note_talk("Meine Schwester hat Geburtstag", "Was schenkst du ihr?")
            .expect("note");
        s.note_talk("Ein Buch", "Gute Idee.").expect("note");
        let find = |words: Option<&str>, between_ms| {
            s.find_talks(&TalkQuery {
                words: words.map(str::to_owned),
                between_ms,
                limit: 9,
            })
            .expect("find")
        };
        let all = find(None, None);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].user, "Ein Buch", "newest first");
        assert_eq!(find(Some("geburtstag"), None)[0].id, all[1].id);
        assert_eq!(find(Some("schenkst"), None).len(), 1, "the answer counts");
        assert!(find(Some("?"), None).is_empty());
        assert!(find(None, Some((0, 5))).is_empty());
        assert!(s.forget_talk(all[1].id).expect("forget"));
        assert!(!s.forget_talk(all[1].id).expect("forget"));
        assert!(find(Some("geburtstag"), None).is_empty());
        assert_eq!(s.drop_talks(Some(5)).expect("drop"), 0);
        assert_eq!(s.drop_talks(None).expect("drop"), 1);
        assert!(find(None, None).is_empty());
    }

    #[test]
    fn migrations_are_idempotent() {
        let s = store();
        assert_eq!(
            s.schema_version().expect("version"),
            migrations::latest_version()
        );
        let mut conn = s.conn.into_inner().expect("conn");
        assert_eq!(
            migrations::migrate(&mut conn).expect("re-run"),
            migrations::latest_version()
        );
    }

    #[test]
    fn finds_what_means_the_same() {
        let s = store();
        let add = |text: &str, vector: [f32; 2]| {
            let id = s.remember(&mem(MemoryKind::Fact, text, 0.5)).expect("add");
            s.set_embedding(id, &vector).expect("vector");
        };
        s.use_embeddings_of("a").expect("model");
        add("Bruno, ein Dackel", [1.0, 0.0]);
        add("Mag Monstera", [0.0, 1.0]);
        add("Geht gern mit dem Hund raus", [0.8, 0.6]);
        let ask = |text: &str, vector: Vec<f32>| -> Vec<String> {
            let query = MemoryQuery {
                text: Some(text.into()),
                like: Some(Likeness {
                    vector,
                    at_least: 0.7,
                }),
                ..MemoryQuery::default()
            };
            let found = s.recall(&query).expect("recall");
            found.into_iter().map(|m| m.content).collect()
        };
        // Both rankings know the second one, only one knows the first.
        assert_eq!(
            ask("Wo ist der Hund?", vec![1.0, 0.0]),
            ["Geht gern mit dem Hund raus", "Bruno, ein Dackel"]
        );
        assert_eq!(ask("Grünzeug", vec![0.0, 1.0]), ["Mag Monstera"]);
        // From another model: only the words count.
        assert!(ask("Grünzeug", vec![0.0, 1.0, 0.0]).is_empty());

        s.use_embeddings_of("a").expect("same model");
        assert!(s.unembedded(9).expect("list").is_empty());
        s.use_embeddings_of("b").expect("other model");
        assert_eq!(s.unembedded(9).expect("list").len(), 3);
    }

    #[test]
    fn rejects_newer_schema() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "user_version", 999).expect("set");
        assert!(matches!(
            migrations::migrate(&mut conn),
            Err(MemoryError::SchemaTooNew { found: 999, .. })
        ));
    }

    #[test]
    fn fts_recall_ranks_and_filters() {
        let s = store();
        s.remember(&mem(
            MemoryKind::Preference,
            "Der User liebt Monstera Pflanzen",
            0.9,
        ))
        .expect("insert");
        s.remember(&mem(
            MemoryKind::Episode,
            "Wir haben über Pflanzen gelacht",
            0.2,
        ))
        .expect("insert");
        s.remember(&mem(
            MemoryKind::Fact,
            "Der User trinkt morgens Kaffee",
            0.5,
        ))
        .expect("insert");

        let hits = s
            .recall(&MemoryQuery {
                text: Some("Welche Pflanzen?".into()),
                kinds: vec![],
                limit: 5,
                like: None,
            })
            .expect("recall");
        assert_eq!(hits.len(), 2);
        assert!(hits[0].content.contains("Monstera"));
        assert_eq!(
            hits[0].access_count, 0,
            "returned snapshot predates the bump"
        );

        let only_episodes = s
            .recall(&MemoryQuery {
                text: Some("Pflanzen".into()),
                kinds: vec![MemoryKind::Episode],
                limit: 5,
                like: None,
            })
            .expect("recall");
        assert_eq!(only_episodes.len(), 1);
        assert_eq!(only_episodes[0].kind, MemoryKind::Episode);
    }

    #[test]
    fn recall_without_text_and_forget() {
        let s = store();
        let low = s
            .remember(&mem(MemoryKind::Fact, "alpha", 0.1))
            .expect("insert");
        s.remember(&mem(MemoryKind::Fact, "beta", 0.8))
            .expect("insert");
        let newest = s.newest(1).expect("newest");
        assert_eq!((newest.len(), newest[0].content.as_str()), (1, "beta"));
        let hits = s.recall(&MemoryQuery::default()).expect("recall");
        assert_eq!(hits[0].content, "beta");
        assert_eq!(s.newest(1).expect("newest")[0].access_count, 1);
        assert!(s.forget(low).expect("forget"));
        assert!(!s.forget(low).expect("forget twice"));
        // FTS index must stay consistent after delete.
        assert!(
            s.recall(&MemoryQuery {
                text: Some("alpha".into()),
                ..MemoryQuery::default()
            })
            .expect("recall")
            .is_empty()
        );
    }

    #[test]
    fn hostile_query_text_is_safe() {
        let s = store();
        s.remember(&mem(MemoryKind::Fact, "quote test", 0.5))
            .expect("insert");
        for q in ["\"unbalanced", "NEAR(", "*", "a AND OR", ""] {
            s.recall(&MemoryQuery {
                text: Some(q.into()),
                ..MemoryQuery::default()
            })
            .expect("query must not error");
        }
    }

    #[test]
    fn facts_and_mood_log() {
        let s = store();
        assert_eq!(s.get_fact("user.name").expect("get"), None);
        s.set_fact("user.name", "Sam").expect("set");
        s.set_fact("user.name", "Alex").expect("update");
        assert_eq!(
            s.get_fact("user.name").expect("get").as_deref(),
            Some("Alex")
        );
        s.log_mood(&MoodSnapshot {
            label: MoodLabel::Calm,
            energy: 0.5,
            valence: 0.1,
            playfulness: 0.3,
        })
        .expect("log");
    }
}
