//! Versioned schema migrations tracked via `PRAGMA user_version`.
//!
//! Rules: never edit a shipped migration — append a new one.

use rusqlite::Connection;

use super::MemoryError;

/// Ordered migrations; index + 1 = schema version.
const MIGRATIONS: &[&str] = &[
    // v1: memories + FTS5 index, facts, mood log, sessions.
    r"
    CREATE TABLE memories (
        id               INTEGER PRIMARY KEY,
        kind             TEXT    NOT NULL CHECK (kind IN ('fact','preference','episode','reflection')),
        content          TEXT    NOT NULL,
        importance       REAL    NOT NULL DEFAULT 0.5 CHECK (importance BETWEEN 0.0 AND 1.0),
        tags             TEXT    NOT NULL DEFAULT '',
        created_at_ms    INTEGER NOT NULL,
        last_accessed_ms INTEGER NOT NULL,
        access_count     INTEGER NOT NULL DEFAULT 0,
        embedding        BLOB
    );
    CREATE INDEX idx_memories_kind ON memories(kind);
    CREATE INDEX idx_memories_importance ON memories(importance DESC, created_at_ms DESC);

    CREATE VIRTUAL TABLE memories_fts USING fts5(
        content, tags, content='memories', content_rowid='id', tokenize='unicode61'
    );
    CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN
        INSERT INTO memories_fts(rowid, content, tags) VALUES (new.id, new.content, new.tags);
    END;
    CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, content, tags)
        VALUES ('delete', old.id, old.content, old.tags);
    END;
    CREATE TRIGGER memories_au AFTER UPDATE OF content, tags ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, content, tags)
        VALUES ('delete', old.id, old.content, old.tags);
        INSERT INTO memories_fts(rowid, content, tags) VALUES (new.id, new.content, new.tags);
    END;

    CREATE TABLE facts (
        key           TEXT PRIMARY KEY,
        value         TEXT    NOT NULL,
        updated_at_ms INTEGER NOT NULL
    );

    CREATE TABLE mood_log (
        id          INTEGER PRIMARY KEY,
        ts_ms       INTEGER NOT NULL,
        label       TEXT    NOT NULL,
        energy      REAL    NOT NULL,
        valence     REAL    NOT NULL,
        playfulness REAL    NOT NULL
    );
    CREATE INDEX idx_mood_log_ts ON mood_log(ts_ms);

    CREATE TABLE sessions (
        id            INTEGER PRIMARY KEY,
        started_at_ms INTEGER NOT NULL,
        ended_at_ms   INTEGER,
        summary       TEXT
    );
    ",
    r"
    CREATE TABLE tool_calls (
        id       INTEGER PRIMARY KEY,
        ts_ms    INTEGER NOT NULL,
        tool     TEXT NOT NULL,
        args     TEXT NOT NULL,
        tier     TEXT NOT NULL,
        decision TEXT NOT NULL,
        result   TEXT NOT NULL
    );
    ",
    // v3: titles of the windows in use, only if the user agreed.
    r"
    CREATE TABLE windows_used (
        day      INTEGER NOT NULL,
        title    TEXT    NOT NULL,
        app      TEXT    NOT NULL,
        total_ms INTEGER NOT NULL,
        last_ms  INTEGER NOT NULL,
        PRIMARY KEY (day, title, app)
    );
    CREATE INDEX idx_windows_used_last ON windows_used(last_ms);
    ",
    // v4: the user's appointments.
    r"
    CREATE TABLE appointments (
        id          INTEGER PRIMARY KEY,
        starts_ms   INTEGER NOT NULL,
        ends_ms     INTEGER NOT NULL,
        title       TEXT    NOT NULL,
        is_meeting  INTEGER NOT NULL,
        is_reminded INTEGER NOT NULL
    );
    ",
    // v5: whole conversations, only if the user wants them kept.
    r"
    CREATE TABLE talks (
        id    INTEGER PRIMARY KEY,
        at_ms INTEGER NOT NULL,
        user  TEXT    NOT NULL,
        buddy TEXT    NOT NULL
    );
    CREATE INDEX idx_talks_at ON talks(at_ms);
    CREATE VIRTUAL TABLE talks_fts USING fts5(
        user, buddy, content='talks', content_rowid='id', tokenize='unicode61'
    );
    CREATE TRIGGER talks_ai AFTER INSERT ON talks BEGIN
        INSERT INTO talks_fts(rowid, user, buddy) VALUES (new.id, new.user, new.buddy);
    END;
    CREATE TRIGGER talks_ad AFTER DELETE ON talks BEGIN
        INSERT INTO talks_fts(talks_fts, rowid, user, buddy)
        VALUES ('delete', old.id, old.user, old.buddy);
    END;
    ",
    // v6: how often songs were played, only if the user agreed.
    r"
    CREATE TABLE songs_heard (
        day      INTEGER NOT NULL,
        name     TEXT    NOT NULL,
        plays    INTEGER NOT NULL,
        remarked INTEGER NOT NULL DEFAULT 0,
        asked    INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (day, name)
    );
    ",
];

/// Highest schema version known to this build.
pub(crate) fn latest_version() -> i64 {
    i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX)
}

/// Version of the database, if this build can read it.
pub(crate) fn check_version(conn: &Connection) -> Result<i64, MemoryError> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let latest = latest_version();
    if current > latest {
        return Err(MemoryError::SchemaTooNew {
            found: current,
            supported: latest,
        });
    }
    Ok(current)
}

/// Applies all pending migrations, each in its own transaction.
pub(crate) fn migrate(conn: &mut Connection) -> Result<i64, MemoryError> {
    let current = check_version(conn)?;
    let latest = latest_version();
    for (index, sql) in MIGRATIONS
        .iter()
        .enumerate()
        .skip(usize::try_from(current).unwrap_or(0))
    {
        let version = i64::try_from(index + 1).unwrap_or(i64::MAX);
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(version, "applied memory schema migration");
    }
    Ok(latest)
}
