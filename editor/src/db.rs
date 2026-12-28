//! Ein Blick in die Datenbank, ohne etwas zu ändern.

use anyhow::Result;
use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, params};

pub const PAGE: i64 = 100;

#[derive(Debug, Clone)]
pub struct Table {
    pub name: String,
    pub rows: i64,
}

impl Table {
    /// Was darin steht.
    pub fn title(&self) -> &str {
        match self.name.as_str() {
            "memories" => "Erinnerungen",
            "facts" => "Zustand & Einstellungen",
            "mood_log" => "Stimmungsverlauf",
            "sessions" => "Gespräche",
            "tool_calls" => "Ausgeführte Aktionen",
            "windows_used" => "Benutzte Fenster",
            "talks" => "Aufbewahrte Gespräche",
            "appointments" => "Termine",
            other => other,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// So viele passen zur Suche.
    pub found: i64,
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Alle Tabellen, ohne die inneren der Suche.
pub fn tables(conn: &Connection) -> Result<Vec<Table>> {
    let mut query = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table'
         AND name NOT LIKE 'sqlite!_%' ESCAPE '!' AND name NOT LIKE 'memories!_fts%' ESCAPE '!'
         ORDER BY rowid",
    )?;
    let names: Vec<String> = query
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    names
        .into_iter()
        .map(|name| {
            let sql = format!("SELECT count(*) FROM {}", quoted(&name));
            let rows = conn.query_row(&sql, [], |row| row.get(0))?;
            Ok(Table { name, rows })
        })
        .collect()
}

fn columns(conn: &Connection, table: &str) -> Result<Vec<String>> {
    let query = conn.prepare(&format!("SELECT * FROM {} LIMIT 0", quoted(table)))?;
    Ok(query.column_names().map(str::to_owned).collect())
}

/// Eine Seite mit den neuesten Zeilen zuerst, in denen `search` vorkommt.
pub fn page(conn: &Connection, table: &str, search: &str, number: i64) -> Result<Page> {
    let columns = columns(conn, table)?;
    let order = ["last_ms", "ts_ms", "created_at_ms", "starts_ms"]
        .into_iter()
        .find(|c| columns.iter().any(|column| column == c));
    let order = match order {
        Some(column) => format!("{column} DESC"),
        None if table == "facts" => "key".to_owned(),
        None => "rowid DESC".to_owned(),
    };
    let anywhere = columns
        .iter()
        .map(|c| format!("CAST({} AS TEXT) LIKE ?1 ESCAPE '\\'", quoted(c)))
        .collect::<Vec<_>>()
        .join(" OR ");
    let from = format!("FROM {} WHERE ?1 = '%%' OR {anywhere}", quoted(table));
    let escaped = search
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let like = format!("%{escaped}%");
    let found = conn.query_row(&format!("SELECT count(*) {from}"), [&like], |row| {
        row.get(0)
    })?;
    let mut query = conn.prepare(&format!(
        "SELECT * {from} ORDER BY {order} LIMIT ?2 OFFSET ?3"
    ))?;
    let rows = query
        .query_map(params![like, PAGE, number * PAGE], |row| {
            columns
                .iter()
                .enumerate()
                .map(|(i, column)| Ok(readable(column, row.get_ref(i)?)))
                .collect::<Result<Vec<_>, _>>()
        })?
        .collect::<Result<_, _>>()?;
    Ok(Page {
        columns,
        rows,
        found,
    })
}

fn readable(column: &str, value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Null => "–".into(),
        ValueRef::Real(number) => format!("{number:.2}"),
        ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
        ValueRef::Blob(bytes) => format!("‹{} Bytes›", bytes.len()),
        ValueRef::Integer(number) => match column {
            "total_ms" => format!("{} min", number / 60_000),
            // Fortlaufende Nummer des Tages, der 1.1.0001 ist 1.
            "day" => date(1, 1, 1)
                .checked_add((number - 1).clamp(0, 3_000_000).days())
                .map_or_else(|_| number.to_string(), |day| day.to_string()),
            _ if column.ends_with("_ms") && number > 0 => time(number),
            _ => number.to_string(),
        },
    }
}

/// Örtliche Zeit.
pub fn time(ms: i64) -> String {
    Timestamp::from_millisecond(ms).map_or_else(
        |_| ms.to_string(),
        |time| {
            let time = time.to_zoned_datetime(TimeZone::system());
            time.strftime("%d.%m.%Y %H:%M").to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::types::ValueRef;

    #[test]
    fn numbers_become_words() {
        assert_eq!(readable("day", ValueRef::Integer(739_975)), "2026-12-25");
        assert_eq!(readable("total_ms", ValueRef::Integer(180_000)), "3 min");
        assert_eq!(readable("id", ValueRef::Integer(7)), "7");
    }

    #[test]
    fn finds_rows_and_takes_signs_literally() {
        let conn = Connection::open_in_memory().expect("opens");
        conn.execute_batch(
            "CREATE TABLE t (id INTEGER PRIMARY KEY, words TEXT);
             INSERT INTO t (words) VALUES ('100 %'), ('Tee'), ('100 x');",
        )
        .expect("fills");
        let found = |search| page(&conn, "t", search, 0).expect("page");
        assert_eq!(found("").found, 3);
        assert_eq!(found("").rows[0][1], "100 x");
        assert_eq!(found("0 %").rows, [["1", "100 %"]]);
        assert_eq!(tables(&conn).expect("tables")[0].rows, 3);
    }
}
