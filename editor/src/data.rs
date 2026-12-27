//! Was sich an einer Figur ändern lässt, und wie es gelesen und gespeichert
//! wird. Gespeichert wird nur, was sich geändert hat, auf den neuesten Stand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use jiff::ZonedDateTime;
use nudgeling_brain::companion::character::Trait;
use nudgeling_brain::companion::progress::Skill;
use nudgeling_brain::companion::{Companion, CompanionState, Now};
use nudgeling_protocol::{Temperament, UiLanguage};
use rusqlite::{Connection, OpenFlags, OptionalExtension as _};
use serde_json::{Map, Value, json};

pub const STATE: &str = "companion_state";
pub const NAMES: &str = "figure_names";
/// Weiter lässt Nudgeling eine Eigenschaft nicht vom Ursprung weg
/// (`FURTHEST` in `character.rs`).
pub const FURTHEST: f32 = 0.6;
const LONGEST_NAME: usize = 40;
const MOST_BACKUPS: usize = 20;
/// Reihenfolge wie im Menü des Programms.
pub const NEEDS: [(&str, &str); 5] = [
    ("rest", "Ausgeruht"),
    ("food", "Satt"),
    ("closeness", "Nähe"),
    ("play", "Spielen"),
    ("curiosity", "Neugier gestillt"),
];

/// Leben einer Figur mit dem Nutzer.
#[derive(Debug, Clone, PartialEq)]
pub struct Life {
    pub points: u32,
    pub days: u32,
    /// 0 = ganz schlecht, 1 = rundum zufrieden, wie [`NEEDS`].
    pub content: [f32; 5],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    /// Datei in Kleinbuchstaben, so steht sie im Zustand.
    pub key: String,
    /// Datei, wie sie heißt.
    pub file: String,
    pub is_here: bool,
    /// Vom Nutzer gegeben; leer = wie in der Datei.
    pub name: String,
    pub traits: [f32; 6],
    pub origin: [f32; 6],
    pub temperament: Option<Temperament>,
    pub own_temperament: Temperament,
    pub foods: [f32; 4],
    pub pastimes: [f32; 7],
    /// `None`: hat noch nicht hier gelebt.
    pub life: Option<Life>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub figures: Vec<Figure>,
    pub skills: [u32; 7],
    /// Grundtext für das Sprachmodell; `None` ohne `voice.toml`.
    pub prompt: Option<String>,
}

pub fn open(dir: &Path) -> Result<Connection> {
    let path = dir.join("memory.sqlite3");
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .with_context(|| format!("{} lässt sich nicht öffnen", path.display()))?;
    conn.busy_timeout(Duration::from_secs(5))?;
    Ok(conn)
}

/// Eine Verbindung, die nichts ändern kann.
pub fn open_to_look(dir: &Path) -> Result<Connection> {
    let conn = open(dir)?;
    conn.pragma_update(None, "query_only", true)?;
    Ok(conn)
}

fn fact(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM facts WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

fn read_json(conn: &Connection, key: &str) -> Result<Value> {
    fact(conn, key)?.map_or_else(
        || Ok(json!({})),
        |text| serde_json::from_str(&text).with_context(|| format!("{key} ist unlesbar")),
    )
}

fn numbers<const N: usize>(value: &Value) -> [f32; N] {
    let mut out = [0.0; N];
    for (out, value) in out.iter_mut().zip(value.as_array().into_iter().flatten()) {
        *out = value.as_f64().unwrap_or(0.0) as f32;
    }
    out
}

fn count(value: &Value) -> u32 {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

pub fn skill_key(skill: Skill) -> String {
    match serde_json::to_value(skill) {
        Ok(Value::String(key)) => key,
        _ => String::new(),
    }
}

/// Ein Begleiter, der nur diese Figur kennt: so rechnet Nudgeling selbst.
fn companion(key: &str, nature: Option<&Value>) -> Option<Companion> {
    let mut known = Map::new();
    if let Some(nature) = nature {
        known.insert(key.to_owned(), nature.clone());
    }
    let state = json!({ "characters": { "known": known, "now": key } });
    let state: CompanionState = serde_json::from_value(state).ok()?;
    let now = Now::at(&ZonedDateTime::now());
    Some(Companion::new(state, Temperament::default(), 1, now))
}

fn traits_of(companion: &Companion) -> [f32; 6] {
    let traits = companion.traits();
    Trait::ALL.map(|t| traits.of(t))
}

/// Alle Figuren in diesen Ordnern.
fn files(folders: &[PathBuf]) -> BTreeMap<String, String> {
    folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            let name = name.to_lowercase();
            name.ends_with(".vrm") || name.ends_with(".glb")
        })
        .map(|name| (name.to_lowercase(), name))
        .collect()
}

fn life_of(value: &Value) -> Life {
    let levels = &value["needs"]["levels"];
    Life {
        points: count(&value["bond"]["points"]),
        days: count(&value["bond"]["days"]),
        content: NEEDS
            .map(|(need, _)| 1.0 - levels[need].as_f64().unwrap_or(0.3).clamp(0.0, 1.0) as f32),
    }
}

impl Form {
    /// Liest alles. `folders`: wo Figuren liegen.
    pub fn read(dir: &Path, folders: &[PathBuf]) -> Result<Self> {
        let conn = open_to_look(dir)?;
        let state = read_json(&conn, STATE)?;
        serde_json::from_value::<CompanionState>(state.clone())
            .context("Der Zustand passt nicht zu diesem Editor; bitte neu bauen")?;
        let names = read_json(&conn, NAMES)?;

        let here = state["characters"]["now"].as_str().unwrap_or_default();
        let mut all = files(folders);
        let known = state["characters"]["known"].as_object();
        let lives = state["lives"].as_object();
        for key in known.into_iter().chain(lives).flat_map(Map::keys) {
            all.entry(key.clone()).or_insert_with(|| key.clone());
        }
        if !here.is_empty() {
            all.entry(here.to_owned())
                .or_insert_with(|| here.to_owned());
        }

        let mut figures = Vec::new();
        for (key, file) in all {
            let nature = known.and_then(|known| known.get(&key));
            let first = companion(&key, None).context("Figur unlesbar")?;
            let now = companion(&key, nature).context("Figur unlesbar")?;
            let nature = nature.unwrap_or(&Value::Null);
            let is_here = key == here;
            let life = if is_here {
                Some(life_of(&state))
            } else {
                state["lives"].get(&key).map(life_of)
            };
            figures.push(Figure {
                is_here,
                name: name_of(&names, &key).unwrap_or_default(),
                traits: traits_of(&now),
                origin: traits_of(&first),
                temperament: serde_json::from_value(nature["temperament"].clone())
                    .unwrap_or_default(),
                own_temperament: first.temperament(),
                foods: numbers(&nature["foods"]),
                pastimes: numbers(&nature["pastimes"]),
                life,
                key,
                file,
            });
        }
        figures.sort_by_key(|f| (!f.is_here, f.life.is_none(), f.file.to_lowercase()));
        Ok(Self {
            figures,
            skills: Skill::ALL.map(|skill| count(&state["skills"][skill_key(skill)])),
            prompt: read_prompt(dir)?,
        })
    }
}

impl Figure {
    /// Wie sie sich damit gibt: Sätze für die Vorschau und ihr Temperament.
    pub fn preview(&self) -> (Vec<String>, Temperament) {
        let nature = json!({
            "shift": self.shifts(),
            "temperament": self.temperament,
            "foods": self.foods,
            "pastimes": self.pastimes,
        });
        companion(&self.key, Some(&nature)).map_or_else(
            || (Vec::new(), self.own_temperament),
            |c| (c.portrait(UiLanguage::De).lines, c.temperament()),
        )
    }

    fn shifts(&self) -> [f32; 6] {
        std::array::from_fn(|i| (self.traits[i] - self.origin[i]).clamp(-FURTHEST, FURTHEST))
    }

    /// Was für eine Eigenschaft möglich ist.
    pub fn range(&self, index: usize) -> std::ops::RangeInclusive<f32> {
        let origin = self.origin[index];
        (origin - FURTHEST).max(0.0)..=(origin + FURTHEST).min(1.0)
    }
}

fn name_of(names: &Value, key: &str) -> Option<String> {
    let names = names.as_object()?;
    let found = names.iter().find(|(file, _)| file.to_lowercase() == key)?;
    found.1.as_str().map(str::to_owned)
}

/// Wie `tidy` in `identity.rs`.
pub fn tidy(name: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-'’".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let line = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(LONGEST_NAME).collect();
    short.trim().to_owned()
}

/// Das Objekt unter `key`; fehlt es, wird es angelegt.
fn object<'a>(value: &'a mut Value, key: &str) -> Result<&'a mut Value> {
    let map = value.as_object_mut().context("kein Objekt")?;
    let inner = map.entry(key).or_insert_with(|| json!({}));
    if inner.is_null() {
        *inner = json!({});
    }
    Ok(inner)
}

fn rounded(number: f32) -> f64 {
    (f64::from(number) * 1000.0).round() / 1000.0
}

/// Übernimmt nur die geänderten Stellen einer Liste.
fn put<const N: usize>(at: &mut Value, key: &str, old: [f32; N], new: [f32; N], write: [f32; N]) {
    if old == new {
        return;
    }
    let mut list: [f64; N] = numbers::<N>(&at[key]).map(f64::from);
    for i in 0..N {
        if old[i] != new[i] {
            list[i] = rounded(write[i]);
        }
    }
    at[key] = json!(list.as_slice());
}

fn change_life(at: &mut Value, old: &Life, new: &Life, now_ms: Option<i64>) -> Result<()> {
    let bond = object(at, "bond")?;
    if old.points != new.points {
        bond["points"] = new.points.into();
        // Geschenke bleiben, auch wenn die Bindung sinkt.
        bond["best"] = count(&bond["best"]).max(old.points).max(new.points).into();
    }
    if old.days != new.days {
        bond["days"] = new.days.into();
    }
    if old.content != new.content {
        let needs = object(at, "needs")?;
        let usual = serde_json::to_value(CompanionState::default().needs.levels)?;
        for (i, (need, _)) in NEEDS.iter().enumerate() {
            let levels = object(needs, "levels")?;
            if old.content[i] != new.content[i] {
                levels[*need] = rounded(1.0 - new.content[i]).into();
            } else if levels[*need].is_null() {
                levels[*need] = usual[*need].clone();
            }
        }
        // Sonst zählt die Zeit seit dem letzten Mal noch dazu.
        if let Some(now) = now_ms {
            needs["at_ms"] = now.into();
        }
    }
    Ok(())
}

/// Trägt die Unterschiede zwischen `old` und `new` in den Zustand ein.
fn change_state(state: &mut Value, old: &Form, new: &Form, now_ms: i64) -> Result<()> {
    for (skill, (old, new)) in Skill::ALL
        .into_iter()
        .zip(old.skills.iter().zip(&new.skills))
    {
        if old != new {
            object(state, "skills")?[skill_key(skill)] = (*new).into();
        }
    }
    let here = state["characters"]["now"].as_str().map(str::to_owned);
    for (old, new) in old.figures.iter().zip(&new.figures) {
        let has_new_nature = (old.traits, old.temperament, old.foods, old.pastimes)
            != (new.traits, new.temperament, new.foods, new.pastimes);
        if has_new_nature {
            let known = object(object(state, "characters")?, "known")?;
            let nature = object(known, &new.key)?;
            put(nature, "shift", old.traits, new.traits, new.shifts());
            put(nature, "foods", old.foods, new.foods, new.foods);
            put(nature, "pastimes", old.pastimes, new.pastimes, new.pastimes);
            if old.temperament != new.temperament {
                nature["temperament"] = serde_json::to_value(new.temperament)?;
            }
        }
        if let (Some(before), Some(after)) = (&old.life, &new.life)
            && before != after
        {
            // Sie kann inzwischen ein- oder ausgezogen sein.
            if here.as_deref() == Some(new.key.as_str()) {
                change_life(state, before, after, Some(now_ms))?;
            } else {
                let life = object(object(state, "lives")?, &new.key)?;
                change_life(life, before, after, None)?;
            }
        }
    }
    serde_json::from_value::<CompanionState>(state.clone())
        .context("Das Ergebnis wäre für Nudgeling unlesbar, nichts gespeichert")?;
    Ok(())
}

fn change_names(names: &mut Value, old: &Form, new: &Form) -> Result<()> {
    let map = names.as_object_mut().context("Namen unlesbar")?;
    for (old, new) in old.figures.iter().zip(&new.figures) {
        if old.name == new.name {
            continue;
        }
        map.retain(|file, _| file.to_lowercase() != new.key);
        let name = tidy(&new.name);
        if !name.is_empty() {
            map.insert(new.file.clone(), name.into());
        }
    }
    Ok(())
}

fn voice_file(dir: &Path) -> PathBuf {
    dir.join("voice.toml")
}

fn read_prompt(dir: &Path) -> Result<Option<String>> {
    let path = voice_file(dir);
    if !path.exists() {
        return Ok(None);
    }
    let doc: toml_edit::DocumentMut = std::fs::read_to_string(&path)?
        .parse()
        .context("voice.toml ist unlesbar")?;
    let prompt = doc.get("persona").and_then(|p| p.get("system_prompt"));
    Ok(prompt.and_then(|p| p.as_str()).map(str::to_owned))
}

fn replace_file(path: &Path, text: &str) -> Result<()> {
    let new = path.with_extension("neu");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path)?;
    Ok(())
}

fn write_prompt(dir: &Path, prompt: &str) -> Result<()> {
    let path = voice_file(dir);
    let mut doc: toml_edit::DocumentMut = std::fs::read_to_string(&path)?.parse()?;
    doc["persona"]["system_prompt"] = toml_edit::value(prompt);
    replace_file(&path, &doc.to_string())
}

fn backups(dir: &Path) -> PathBuf {
    dir.join("editor-backups")
}

/// Alle Sicherungen, die neueste zuletzt.
pub fn all_backups(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(backups(dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("facts.json").is_file())
        .collect();
    all.sort();
    all
}

/// Legt den Stand vor einer Änderung weg.
fn back_up(dir: &Path, conn: &Connection) -> Result<()> {
    let stamp = ZonedDateTime::now()
        .strftime("%Y-%m-%d_%H%M%S%.3f")
        .to_string();
    let folder = backups(dir).join(stamp);
    std::fs::create_dir_all(&folder)?;
    let facts = json!({ STATE: fact(conn, STATE)?, NAMES: fact(conn, NAMES)? });
    if voice_file(dir).exists() {
        std::fs::copy(voice_file(dir), folder.join("voice.toml"))?;
    }
    std::fs::write(folder.join("facts.json"), serde_json::to_string(&facts)?)?;
    let all = all_backups(dir);
    for old in all.iter().rev().skip(MOST_BACKUPS) {
        std::fs::remove_dir_all(old)?;
    }
    Ok(())
}

fn store(conn: &Connection, key: &str, value: Option<&str>) -> Result<()> {
    if let Some(value) = value {
        conn.execute(
            "INSERT INTO facts (key, value, updated_at_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = ?2, updated_at_ms = ?3",
            (
                key,
                value,
                ZonedDateTime::now().timestamp().as_millisecond(),
            ),
        )?;
    } else {
        conn.execute("DELETE FROM facts WHERE key = ?1", [key])?;
    }
    Ok(())
}

fn open_to_write(dir: &Path) -> Result<Connection> {
    let conn = open(dir)?;
    // Wie Nudgeling: Überschriebenes bleibt nicht in der Datei stehen.
    conn.pragma_update(None, "secure_delete", true)?;
    Ok(conn)
}

/// Speichert, was sich von `old` nach `new` geändert hat. Nudgeling darf dabei
/// nicht laufen, es schriebe sonst seinen eigenen Stand darüber.
pub fn save(dir: &Path, old: &Form, new: &Form) -> Result<()> {
    let same = old.figures.len() == new.figures.len()
        && old
            .figures
            .iter()
            .zip(&new.figures)
            .all(|(a, b)| a.key == b.key);
    ensure!(same, "Die Figuren passen nicht zusammen");
    if let Some(prompt) = &new.prompt
        && prompt.trim().is_empty()
    {
        bail!("Der Text zur Sprechweise ist leer");
    }
    let mut conn = open_to_write(dir)?;
    let mut state = read_json(&conn, STATE)?;
    let mut names = read_json(&conn, NAMES)?;
    let before = (state.clone(), names.clone());
    change_state(
        &mut state,
        old,
        new,
        ZonedDateTime::now().timestamp().as_millisecond(),
    )?;
    change_names(&mut names, old, new)?;

    back_up(dir, &conn).context("Sicherung fehlgeschlagen, nichts gespeichert")?;
    let tx = conn.transaction()?;
    if state != before.0 {
        store(&tx, STATE, Some(&state.to_string()))?;
    }
    if names != before.1 {
        store(&tx, NAMES, Some(&names.to_string()))?;
    }
    if let Some(prompt) = new.prompt.as_ref().filter(|_| old.prompt != new.prompt) {
        write_prompt(dir, prompt)?;
    }
    tx.commit()?;
    Ok(())
}

/// Holt eine Sicherung zurück; der jetzige Stand wird vorher selbst gesichert.
pub fn restore(dir: &Path, backup: &Path) -> Result<()> {
    let facts: Value = serde_json::from_str(&std::fs::read_to_string(backup.join("facts.json"))?)?;
    if let Some(state) = facts[STATE].as_str() {
        serde_json::from_str::<CompanionState>(state).context("Sicherung unlesbar")?;
    }
    let voice = backup.join("voice.toml");
    let voice = voice
        .exists()
        .then(|| std::fs::read_to_string(&voice))
        .transpose()?;
    let mut conn = open_to_write(dir)?;
    back_up(dir, &conn)?;
    let tx = conn.transaction()?;
    for key in [STATE, NAMES] {
        store(&tx, key, facts[key].as_str())?;
    }
    if let Some(text) = voice {
        replace_file(&voice_file(dir), &text)?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::{MemoryStore as _, SqliteMemoryStore};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("figur-editor-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let store = SqliteMemoryStore::open(dir.join("memory.sqlite3")).expect("memory");
        let mut state = serde_json::to_value(CompanionState::default()).expect("json");
        state["characters"]["now"] = "nia_quill.vrm".into();
        state["bond"]["points"] = 50.into();
        state["lives"]["leo_winter.vrm"] = json!({ "bond": { "points": 5, "best": 90 } });
        store.set_fact(STATE, &state.to_string()).expect("state");
        store
            .set_fact(NAMES, r#"{"Nia_Quill.vrm":"Nia"}"#)
            .expect("names");
        std::fs::write(
            dir.join("voice.toml"),
            "# bleibt\n[persona]\nname = \"Nudgeling\"\nsystem_prompt = \"Du bist Nudgeling.\"\n",
        )
        .expect("voice");
        dir
    }

    fn figure<'a>(form: &'a mut Form, key: &str) -> &'a mut Figure {
        form.figures
            .iter_mut()
            .find(|f| f.key == key)
            .expect("figure")
    }

    #[test]
    fn changes_arrive_and_nothing_else_moves() {
        let dir = folder("save");
        let old = Form::read(&dir, &[]).expect("reads");
        let mut new = old.clone();
        let nia = figure(&mut new, "nia_quill.vrm");
        assert_eq!(nia.name, "Nia");
        nia.traits[5] = 0.6;
        nia.temperament = Some(Temperament::Lazy);
        nia.foods[1] = 1.0;
        nia.name = "Nia \"Q\"\n".into();
        nia.life.as_mut().expect("life").content[1] = 1.0;

        // Inzwischen hat Nudgeling selbst etwas gespeichert.
        let conn = open(&dir).expect("opens");
        let mut later = read_json(&conn, STATE).expect("state");
        later["bond"]["points"] = 77.into();
        store(&conn, STATE, Some(&later.to_string())).expect("stores");
        drop(conn);

        new.prompt = Some("Du bist Nudgeling und \"frech\".\nImmer.".into());
        new.skills[2] = 12;
        save(&dir, &old, &new).expect("saves");
        let mut read = Form::read(&dir, &[]).expect("reads again");
        assert_eq!((read.skills[2], &read.prompt), (12, &new.prompt));
        let nia = figure(&mut read, "nia_quill.vrm");
        assert!((nia.traits[5] - 0.6).abs() < 0.002, "{:?}", nia.traits);
        assert_eq!(nia.traits[..5], old.figures[0].traits[..5]);
        assert_eq!(
            (nia.temperament, nia.foods[1]),
            (Some(Temperament::Lazy), 1.0)
        );
        assert_eq!(nia.name, "Nia Q");
        let life = nia.life.clone().expect("life");
        assert_eq!((life.points, life.content[1]), (77, 1.0));
        let voice = std::fs::read_to_string(voice_file(&dir)).expect("voice");
        assert!(voice.starts_with("# bleibt"));

        let backup = all_backups(&dir).pop().expect("backup");
        restore(&dir, &backup).expect("restores");
        let mut back = Form::read(&dir, &[]).expect("reads");
        assert_eq!(back.prompt, old.prompt);
        assert_eq!(figure(&mut back, "nia_quill.vrm").name, "Nia");
        assert_eq!(all_backups(&dir).len(), 2);
        std::fs::remove_dir_all(dir).expect("cleans up");
    }

    #[test]
    fn a_figure_elsewhere_keeps_its_gifts() {
        let dir = folder("lives");
        let old = Form::read(&dir, &[]).expect("reads");
        let mut new = old.clone();
        let life = figure(&mut new, "leo_winter.vrm").life.as_mut();
        let life = life.expect("life");
        life.points = 60;
        life.content[0] = 0.2;
        save(&dir, &old, &new).expect("saves");
        let state = read_json(&open(&dir).expect("opens"), STATE).expect("state");
        let bond = &state["lives"]["leo_winter.vrm"]["bond"];
        assert_eq!((&bond["points"], &bond["best"]), (&json!(60), &json!(90)));
        assert_eq!(state["bond"]["points"], json!(50));
        std::fs::remove_dir_all(dir).expect("cleans up");
    }
}
