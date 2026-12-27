//! Bedient das Fenster, ohne dass eines erscheint.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use figur_editor::data::{self, Form, STATE};
use figur_editor::view::{Editor, Start, Tab};
use nudgeling_brain::companion::CompanionState;
use nudgeling_brain::memory::{MemoryStore as _, SqliteMemoryStore};

#[test]
fn saves_only_once_nudgeling_has_ended() {
    let dir = std::env::temp_dir().join(format!("figur-editor-window-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let mut state = serde_json::to_value(CompanionState::default()).expect("json");
    state["characters"]["now"] = "nia_quill.vrm".into();
    let store = SqliteMemoryStore::open(dir.join("memory.sqlite3")).expect("memory");
    store.set_fact(STATE, &state.to_string()).expect("state");
    drop(store);

    let running = Arc::new(AtomicBool::new(true));
    let mut editor = Editor::new(Start {
        dir: dir.clone(),
        folders: Vec::new(),
        // Gibt es nicht: Der Test startet nichts.
        program: PathBuf::from("kein-programm"),
        running: Arc::clone(&running),
        is_running: || false,
    })
    .expect("editor");
    editor.open(Tab::Life);
    let mut harness = Harness::builder()
        .with_size(vec2(860.0, 1200.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, editor: &mut Editor| editor.show(ui), editor);
    harness.run();
    let food = || {
        let form = Form::read(&dir, &[]).expect("reads");
        form.figures[0].life.as_ref().expect("life").content[1]
    };
    harness.get_by_label("Alles auf 100 %").click();
    harness.run();
    harness.get_by_label("Speichern").click();
    harness.run();
    assert!(food() < 0.9, "nicht, solange es läuft");
    assert!(data::all_backups(&dir).is_empty());

    running.store(false, Ordering::Relaxed);
    harness.run();
    assert!((food() - 1.0).abs() < 0.001);
    assert_eq!(data::all_backups(&dir).len(), 1);
    drop(harness);
    std::fs::remove_dir_all(dir).expect("cleans up");
}
