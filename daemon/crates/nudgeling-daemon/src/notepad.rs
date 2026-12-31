//! The notepad that the user and the figure write in together. The daemon has
//! the texts: what the user types and what the figure writes meanwhile is put
//! together here ([`merge`]), and where both changed the same line, the user's
//! wording stays. Everything the figure wrote last can be taken back.

pub mod aloud;
pub mod merge;
pub mod writer;

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use nudgeling_brain::llm::LlmProvider;
use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::{DaemonToStage, Language, OpenSheet, SheetItem, SheetPart, SheetWish};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::backup::Backups;
use crate::ipc::StageHub;
use merge::merge;
use writer::{Job, Outcome, WriteError};

const KEY: &str = "notepad";
/// Longest text of a sheet.
pub const MOST_CHARS: usize = 20_000;
const MOST_SHEETS: usize = 40;
/// The first one has the number 1.
const NO_SHEET: u32 = 0;
const TITLE_CHARS: usize = 40;
/// So many texts are remembered, to know what an edit began with.
const MOST_REVISIONS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Sheet {
    id: u32,
    text: String,
}

/// As it is stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Pad {
    /// Never empty once loaded; the first one lies on top.
    sheets: Vec<Sheet>,
    last_id: u32,
}

#[derive(Debug)]
struct Revision {
    number: u64,
    sheet: u32,
    text: String,
}

/// The last thing the figure wrote.
#[derive(Debug)]
struct Written {
    sheet: u32,
    before: String,
    after: String,
}

#[derive(Debug, Default)]
struct State {
    pad: Pad,
    /// The newest last.
    revisions: VecDeque<Revision>,
    last_revision: u64,
    /// Sheet, number and revision of the last edit of the connected stage.
    edit: Option<(u32, u64, u64)>,
    written: Option<Written>,
    writing: Option<(u32, CancellationToken)>,
    reading: Option<(u32, CancellationToken)>,
}

/// How a wish ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    /// It is on the sheet.
    Written,
    /// Only an answer.
    Said(String),
    /// The user stopped it, or the sheet is gone.
    Stopped,
    /// It still writes something else.
    Busy,
    /// There is too much on the sheet.
    TooLong,
}

/// Cheap to clone.
#[derive(Debug, Clone)]
pub struct Notepad {
    state: Arc<Mutex<State>>,
    hub: StageHub,
    memory: Option<Arc<dyn MemoryStore>>,
    backups: Option<Backups>,
    /// The newest text must be stored last.
    storing: Arc<tokio::sync::Mutex<()>>,
    /// Somebody waits for that already.
    is_due: Arc<AtomicBool>,
}

fn title(text: &str) -> String {
    let words = |line: &str| {
        let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
        line.trim().chars().take(TITLE_CHARS).collect::<String>()
    };
    text.lines()
        .map(words)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

fn cut(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    match text.char_indices().nth(MOST_CHARS) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

/// The marked part in bytes; `None` if there is nothing to it.
fn bytes(text: &str, part: SheetPart) -> Option<Range<usize>> {
    let place = |letter: u32| {
        let mut places = text.char_indices().map(|(at, _)| at);
        places
            .nth(usize::try_from(letter).unwrap_or(usize::MAX))
            .unwrap_or(text.len())
    };
    let range = place(part.from)..place(part.to);
    let is_something = range.start < range.end && !text[range.clone()].trim().is_empty();
    is_something.then_some(range)
}

impl State {
    fn sheet(&mut self, id: u32) -> Option<&mut Sheet> {
        self.pad.sheets.iter_mut().find(|sheet| sheet.id == id)
    }

    fn note(&mut self, sheet: u32, text: &str) -> u64 {
        self.last_revision += 1;
        self.revisions.push_back(Revision {
            number: self.last_revision,
            sheet,
            text: text.to_owned(),
        });
        while self.revisions.len() > MOST_REVISIONS {
            self.revisions.pop_front();
        }
        self.last_revision
    }

    /// Number of what is on this sheet now.
    fn current(&mut self, id: u32) -> Option<u64> {
        let text = self.sheet(id)?.text.clone();
        let last = self.revisions.iter().rev().find(|r| r.sheet == id);
        match last {
            Some(last) if last.text == text => Some(last.number),
            _ => Some(self.note(id, &text)),
        }
    }

    /// A new sheet on top, or the empty one there is; `None`: too many.
    fn add(&mut self, text: &str) -> Option<u32> {
        let empty = self
            .pad
            .sheets
            .iter()
            .position(|s| s.text.trim().is_empty());
        let mut sheet = match empty {
            Some(at) => self.pad.sheets.remove(at),
            None if self.pad.sheets.len() >= MOST_SHEETS => return None,
            None => {
                self.pad.last_id += 1;
                Sheet {
                    id: self.pad.last_id,
                    text: String::new(),
                }
            }
        };
        sheet.text = cut(text);
        let id = sheet.id;
        self.pad.sheets.insert(0, sheet);
        Some(id)
    }

    fn put_on_top(&mut self, id: u32) {
        if let Some(at) = self.pad.sheets.iter().position(|s| s.id == id) {
            let sheet = self.pad.sheets.remove(at);
            self.pad.sheets.insert(0, sheet);
        }
    }

    fn edit(&mut self, id: u32, revision: u64, edit: u64, text: &str) -> bool {
        let text = cut(text);
        let begun = self
            .revisions
            .iter()
            .find(|r| r.number == revision && r.sheet == id)
            .map(|r| r.text.clone());
        let Some(now) = self.sheet(id).map(|sheet| sheet.text.clone()) else {
            return false;
        };
        let merged = match begun {
            Some(begun) => cut(&merge(&begun, &text, &now)),
            // From before a restart: what the user sees counts.
            None => text.clone(),
        };
        let own = self.note(id, &text);
        self.edit = Some((id, edit, own));
        let has_changed = merged != now;
        if let Some(sheet) = self.sheet(id) {
            sheet.text = merged;
        }
        has_changed
    }

    fn drop_sheet(&mut self, id: u32) -> bool {
        let before = self.pad.sheets.len();
        self.pad.sheets.retain(|sheet| sheet.id != id);
        self.revisions.retain(|r| r.sheet != id);
        if self.written.as_ref().is_some_and(|w| w.sheet == id) {
            self.written = None;
        }
        for (_, stop) in [&self.writing, &self.reading]
            .into_iter()
            .flatten()
            .filter(|(sheet, _)| *sheet == id)
        {
            stop.cancel();
        }
        let is_gone = self.pad.sheets.len() < before;
        if self.pad.sheets.is_empty() {
            self.add("");
        }
        is_gone
    }

    fn undo(&mut self, id: u32) -> bool {
        let Some(written) = self.written.take_if(|w| w.sheet == id) else {
            return false;
        };
        let Some(sheet) = self.sheet(id) else {
            return false;
        };
        // What the user wrote since then stays.
        sheet.text = cut(&merge(&written.after, &sheet.text, &written.before));
        true
    }

    /// The figure is done: `text` came of `base`.
    fn write(&mut self, id: u32, base: &str, text: &str) -> Work {
        let Some(sheet) = self.sheet(id) else {
            return Work::Stopped;
        };
        let merged = merge(base, &sheet.text, text);
        if merged.chars().count() > MOST_CHARS {
            return Work::TooLong;
        }
        let before = std::mem::replace(&mut sheet.text, merged.clone());
        self.written = Some(Written {
            sheet: id,
            before,
            after: merged,
        });
        Work::Written
    }

    fn message(&mut self) -> DaemonToStage {
        let top = self.pad.sheets.first().cloned();
        let open = top.and_then(|sheet| {
            let revision = self.current(sheet.id)?;
            let edit = self.edit.filter(|(id, ..)| *id == sheet.id);
            Some(OpenSheet {
                id: sheet.id,
                revision,
                text: sheet.text,
                edit: edit.map_or(0, |(_, edit, _)| edit),
                edit_revision: edit.map_or(0, |(.., revision)| revision),
            })
        });
        let is_open = |id: u32| open.as_ref().is_some_and(|sheet| sheet.id == id);
        DaemonToStage::Notepad {
            is_writing: self.writing.as_ref().is_some_and(|(id, _)| is_open(*id)),
            can_undo: self.written.as_ref().is_some_and(|w| is_open(w.sheet)),
            // Whichever it is: it can be stopped from every sheet.
            is_reading: self.reading.is_some(),
            sheets: (self.pad.sheets.iter())
                .map(|sheet| SheetItem {
                    id: sheet.id,
                    title: title(&sheet.text),
                })
                .collect(),
            open,
        }
    }
}

impl Notepad {
    /// With the sheets in `memory`.
    #[must_use]
    pub fn load(hub: StageHub, memory: Option<Arc<dyn MemoryStore>>) -> Self {
        let stored = memory.as_ref().and_then(|m| m.get_fact(KEY).ok().flatten());
        let pad = stored.and_then(|json| {
            serde_json::from_str(&json)
                .inspect_err(|err| tracing::warn!(%err, "the notepad cannot be read"))
                .ok()
        });
        let mut state = State {
            pad: pad.unwrap_or_default(),
            // Never the numbers of the last run: a stage may still have them.
            last_revision: u64::try_from(Timestamp::now().as_millisecond()).unwrap_or_default(),
            ..State::default()
        };
        if state.pad.sheets.is_empty() {
            state.add("");
        }
        Self {
            state: Arc::new(Mutex::new(state)),
            hub,
            memory,
            backups: None,
            storing: Arc::default(),
            is_due: Arc::default(),
        }
    }

    /// What the user throws away disappears from `backups` as well.
    #[must_use]
    pub fn with_backups(mut self, backups: Backups) -> Self {
        self.backups = Some(backups);
        self
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self) {
        // Under the lock: the newest one has to arrive last.
        let mut state = self.lock();
        let message = state.message();
        self.hub.send(message);
    }

    fn changed(&self) {
        self.send();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            if self.is_due.swap(true, Ordering::AcqRel) {
                // One waits already and stores this as well.
                return;
            }
            let it = self.clone();
            runtime.spawn(async move { it.stored().await });
        }
    }

    /// Stores it as it is now.
    pub async fn stored(&self) {
        let Some(memory) = self.memory.clone() else {
            return;
        };
        let _turn = self.storing.lock().await;
        self.is_due.store(false, Ordering::Release);
        let json = serde_json::to_string(&self.lock().pad);
        let done = tokio::task::spawn_blocking(move || {
            memory.set_fact(KEY, &json?)?;
            anyhow::Ok(())
        });
        if let Ok(Err(err)) = done.await {
            tracing::warn!("the notepad is not stored: {err:#}");
        }
    }

    /// Another stage, or the same one again: it counts from 1.
    pub fn stage_connected(&self) {
        self.lock().edit = None;
        self.send();
    }

    /// The user typed.
    pub fn edit(&self, id: u32, revision: u64, edit: u64, text: &str) {
        if self.lock().edit(id, revision, edit, text) {
            self.changed();
        } else {
            self.send();
        }
    }

    /// The user wants this sheet, or a new one; `false`: there are too many.
    pub fn open(&self, id: Option<u32>) -> bool {
        let is_there = {
            let mut state = self.lock();
            match id {
                Some(id) => {
                    state.put_on_top(id);
                    true
                }
                None => state.add("").is_some(),
            }
        };
        self.changed();
        is_there
    }

    /// Puts `text` onto a new sheet and shows it; `false`: there are too many.
    pub fn add(&self, text: &str) -> bool {
        let is_there = self.lock().add(text).is_some();
        if is_there {
            self.changed();
            self.show();
        }
        is_there
    }

    /// Adds `line` to the sheet called `name`, or to a new one, and shows it;
    /// `false`: there is no room.
    pub fn jot(&self, name: &str, line: &str) -> bool {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let is_there = {
            let mut state = self.lock();
            let sheet = state.pad.sheets.iter_mut().find(|s| title(&s.text) == name);
            match sheet {
                Some(sheet) => {
                    let text = format!("{}\n- {line}", sheet.text.trim_end());
                    let has_room = text.chars().count() <= MOST_CHARS;
                    let id = sheet.id;
                    if has_room {
                        sheet.text = text;
                        state.put_on_top(id);
                    }
                    has_room
                }
                None => state.add(&format!("{name}\n- {line}")).is_some(),
            }
        };
        if is_there {
            self.changed();
            self.show();
        }
        is_there
    }

    /// Lets the user see it.
    pub fn show(&self) {
        self.hub.send(DaemonToStage::ShowNotepad);
    }

    /// The user throws a sheet away.
    pub async fn drop_sheet(&self, id: u32) {
        let is_gone = self.lock().drop_sheet(id);
        self.send();
        self.stored().await;
        if let Some(backups) = self.backups.as_ref().filter(|_| is_gone) {
            backups.forget();
        }
    }

    /// Takes back what the figure wrote last.
    pub fn undo(&self, id: u32) {
        if self.lock().undo(id) {
            self.changed();
        }
    }

    /// Whether the figure writes on one of the sheets.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.lock().writing.is_some()
    }

    /// The figure stops writing.
    pub fn stop(&self) {
        if let Some((_, stop)) = &self.lock().writing {
            stop.cancel();
        }
    }

    /// The figure reads a sheet aloud, or the marked part of it: what to say,
    /// and how long it counts. `None`: there is nothing on it, or it reads.
    #[must_use]
    pub fn read(&self, id: u32, part: Option<SheetPart>) -> Option<Reading> {
        let pieces = {
            let mut state = self.lock();
            let text = &state.sheet(id)?.text;
            let part = part.and_then(|part| bytes(text, part));
            aloud::pieces(&text[part.unwrap_or(0..text.len())])
        };
        self.reads(id, pieces)
    }

    /// The same for a text that is on no sheet.
    #[must_use]
    pub fn read_text(&self, text: &str) -> Option<Reading> {
        self.reads(NO_SHEET, aloud::pieces(text))
    }

    /// Whether the figure is reading aloud.
    #[must_use]
    pub fn is_reading(&self) -> bool {
        self.lock().reading.is_some()
    }

    fn reads(&self, id: u32, pieces: Vec<String>) -> Option<Reading> {
        let stop = CancellationToken::new();
        {
            let mut state = self.lock();
            if state.reading.is_some() || pieces.is_empty() {
                return None;
            }
            state.reading = Some((id, stop.clone()));
        }
        self.send();
        Some(Reading {
            pieces,
            stop,
            notepad: self.clone(),
        })
    }

    /// Whether there is anything on the sheet on top to read aloud.
    #[must_use]
    pub fn has_words(&self) -> bool {
        let state = self.lock();
        let top = state.pad.sheets.first();
        top.is_some_and(|sheet| !aloud::pieces(&sheet.text).is_empty())
    }

    /// The figure stops reading aloud.
    pub fn stop_reading(&self) {
        if let Some((_, stop)) = &self.lock().reading {
            stop.cancel();
        }
    }

    /// The sheet on top.
    #[must_use]
    pub fn top(&self) -> Option<u32> {
        self.lock().pad.sheets.first().map(|sheet| sheet.id)
    }

    /// The figure works on a sheet. The user can go on typing meanwhile.
    ///
    /// # Errors
    /// The model fails.
    pub async fn work(
        &self,
        llm: &dyn LlmProvider,
        id: u32,
        wish: SheetWish,
        part: Option<SheetPart>,
        language: Language,
    ) -> anyhow::Result<Work> {
        let (job, stop) = {
            let mut state = self.lock();
            if state.writing.is_some() {
                return Ok(Work::Busy);
            }
            let Some(sheet) = state.sheet(id) else {
                return Ok(Work::Stopped);
            };
            let text = sheet.text.clone();
            let part = part.and_then(|part| bytes(&text, part));
            let stop = CancellationToken::new();
            state.writing = Some((id, stop.clone()));
            let job = Job {
                text,
                part,
                wish,
                language,
            };
            (job, stop)
        };
        // Also if this is dropped halfway.
        let done = WritingEnds(self);
        self.send();
        let outcome = tokio::select! {
            () = stop.cancelled() => return Ok(Work::Stopped),
            outcome = writer::write(llm, &job) => outcome,
        };
        let work = match outcome {
            Ok(Outcome::Text(text)) => self.lock().write(id, &job.text, &text),
            Ok(Outcome::Said(said)) => Work::Said(said),
            Err(WriteError::TooLong) => Work::TooLong,
            Err(WriteError::Failed(err)) => return Err(err),
        };
        drop(done);
        if work == Work::Written {
            self.stored().await;
        }
        Ok(work)
    }
}

/// Lasts while the figure reads aloud.
#[derive(Debug)]
pub struct Reading {
    /// In the order they are spoken.
    pub pieces: Vec<String>,
    /// The user heard enough.
    pub stop: CancellationToken,
    notepad: Notepad,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.notepad.lock().reading = None;
        self.notepad.send();
    }
}

struct WritingEnds<'a>(&'a Notepad);

impl Drop for WritingEnds<'_> {
    fn drop(&mut self) {
        self.0.lock().writing = None;
        self.0.send();
    }
}

#[cfg(test)]
mod tests {
    use nudgeling_brain::llm::{LlmChunk, Locality, ProviderDescriptor, ScriptedProvider};
    use nudgeling_brain::memory::SqliteMemoryStore;

    use super::*;

    fn says(text: &str) -> ScriptedProvider {
        ScriptedProvider::new(
            ProviderDescriptor {
                id: "played".into(),
                locality: Locality::Local,
                vision: false,
                tools: false,
            },
            vec![
                LlmChunk::TextDelta { text: text.into() },
                LlmChunk::Done {
                    prompt_tokens: None,
                    completion_tokens: None,
                    is_cut: false,
                },
            ],
        )
    }

    fn open(pad: &Notepad) -> OpenSheet {
        match pad.lock().message() {
            DaemonToStage::Notepad {
                open: Some(open), ..
            } => open,
            other => panic!("no sheet in {other:?}"),
        }
    }

    fn tell() -> SheetWish {
        SheetWish::Tell {
            words: "mach".into(),
        }
    }

    async fn work(pad: &Notepad, answer: &str) -> Work {
        let id = open(pad).id;
        pad.work(&says(answer), id, tell(), None, Language::De)
            .await
            .expect("work")
    }

    #[tokio::test]
    async fn sheets_come_back_after_a_restart() {
        let memory: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let pad = Notepad::load(StageHub::new(), Some(Arc::clone(&memory)));
        assert_eq!(open(&pad).text, "", "there is always one");
        assert!(pad.add("# Einkauf\nMilch"));
        assert!(pad.add("Rede"));
        pad.stored().await;
        let again = Notepad::load(StageHub::new(), Some(memory));
        let DaemonToStage::Notepad { sheets, .. } = again.lock().message() else {
            panic!("something else");
        };
        let titles: Vec<&str> = sheets.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Rede", "Einkauf"]);
    }

    #[tokio::test]
    async fn both_write_at_the_same_time() {
        let pad = Notepad::load(StageHub::new(), None);
        pad.add("Titel\neins\nzwei");
        let seen = open(&pad);
        assert_eq!(
            work(&pad, "REPLACE\nTitel\neins\nZWEI").await,
            Work::Written
        );
        // Typed before the answer was there.
        pad.edit(seen.id, seen.revision, 1, "Mein Titel\neins\nzwei");
        let now = open(&pad);
        assert_eq!(now.text, "Mein Titel\neins\nZWEI");
        assert_eq!(now.edit, 1);
        // Typed on, without having seen that.
        pad.edit(seen.id, now.edit_revision, 2, "Mein Titel!\neins\nzwei");
        assert_eq!(open(&pad).text, "Mein Titel!\neins\nZWEI");
        // Only what the figure did goes.
        pad.undo(seen.id);
        assert_eq!(open(&pad).text, "Mein Titel!\neins\nzwei");
        pad.undo(seen.id);
        assert_eq!(open(&pad).text, "Mein Titel!\neins\nzwei", "only once");
    }

    #[tokio::test]
    async fn reads_a_sheet_or_the_marked_part_until_it_is_stopped() {
        let pad = Notepad::load(StageHub::new(), None);
        let id = open(&pad).id;
        assert!(pad.read(id, None).is_none() && !pad.has_words(), "nothing");
        pad.add("Milch\nEier");
        let id = open(&pad).id;
        let part = Some(SheetPart { from: 6, to: 10 });
        assert_eq!(pad.read(id, part).expect("part").pieces, ["Eier"]);
        let reading = pad.read(id, None).expect("all");
        assert_eq!(reading.pieces, ["Milch", "Eier"]);
        assert!(pad.read(id, None).is_none(), "it reads already");
        assert!(pad.open(None) && !pad.has_words());
        let told = pad.lock().message();
        assert!(matches!(
            told,
            DaemonToStage::Notepad {
                is_reading: true,
                ..
            }
        ));
        pad.stop_reading();
        assert!(reading.stop.is_cancelled());
        drop(reading);
        assert!(pad.lock().reading.is_none());
    }

    #[tokio::test]
    async fn an_answer_changes_nothing() {
        let pad = Notepad::load(StageHub::new(), None);
        pad.add("Text");
        assert_eq!(work(&pad, "SAY\nSchön!").await, Work::Said("Schön!".into()));
        assert_eq!(open(&pad).text, "Text");
        assert!(pad.lock().writing.is_none() && pad.lock().written.is_none());
    }

    #[tokio::test]
    async fn an_edit_from_before_a_restart_counts_as_it_is() {
        let pad = Notepad::load(StageHub::new(), None);
        pad.add("alt");
        let id = open(&pad).id;
        pad.edit(id, 7, 3, "neu");
        assert_eq!(open(&pad).text, "neu");
        pad.edit(99, 7, 4, "nirgends");
        pad.stage_connected();
        assert_eq!((open(&pad).text.as_str(), open(&pad).edit), ("neu", 0));
    }

    #[tokio::test]
    async fn a_thrown_away_sheet_leaves_an_empty_one() {
        let pad = Notepad::load(StageHub::new(), None);
        pad.add("weg damit");
        let id = open(&pad).id;
        pad.drop_sheet(id).await;
        let left = open(&pad);
        assert_eq!(left.text, "");
        assert_ne!(left.id, id);
        assert!(pad.lock().revisions.iter().all(|r| r.sheet != id));
    }

    #[tokio::test]
    async fn there_is_an_end_to_sheets_and_letters() {
        let pad = Notepad::load(StageHub::new(), None);
        for number in 0..MOST_SHEETS {
            assert!(pad.add(&format!("Blatt {number}")));
        }
        assert!(!pad.add("zu viel") && !pad.open(None));
        let sheet = open(&pad);
        pad.edit(sheet.id, sheet.revision, 1, &"ä".repeat(MOST_CHARS + 9));
        assert_eq!(open(&pad).text.chars().count(), MOST_CHARS);
        assert_eq!(work(&pad, "APPEND\nmehr").await, Work::TooLong);
    }

    #[test]
    fn parts_are_counted_in_letters() {
        let part = |from, to| bytes("äöü x", SheetPart { from, to });
        assert_eq!(part(1, 3), Some(2..6));
        assert_eq!(part(3, 99), Some(6..8));
        assert_eq!(part(3, 4), None, "only a space");
        assert_eq!(part(4, 2), None);
    }
}
