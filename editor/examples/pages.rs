//! Zeichnet jede Seite in ein Bild, ohne Fenster:
//! `cargo run --example pages -- <Kopie des Datenordners> <Bilderordner>`

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::vec2;
use egui_kittest::Harness;
use figur_editor::view::{Editor, Start, Tab};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let (Some(dir), Some(out)) = (args.next(), args.next()) else {
        anyhow::bail!("Datenordner und Bilderordner?");
    };
    std::fs::create_dir_all(&out)?;
    let start = Start {
        folders: vec![dir.join("avatars")],
        dir,
        program: PathBuf::new(),
        running: Arc::default(),
        is_running: || false,
    };
    for name in ["character", "life", "speech", "facts", "moods"] {
        let mut editor = Editor::new(start.clone())?;
        match name {
            "life" => editor.open(Tab::Life),
            "speech" => editor.open(Tab::Speech),
            "facts" => editor.open_table("facts", Some(0)),
            "moods" => editor.open_table("mood_log", None),
            _ => {}
        }
        let mut harness = Harness::builder()
            .with_size(vec2(860.0, 780.0))
            .with_accessibility_check(false)
            .wgpu()
            .build_ui_state(
                |ui, editor: &mut Editor| {
                    nudgeling_stage_ui::style::apply(ui.ctx());
                    editor.show(ui);
                },
                editor,
            );
        harness.run();
        let picture = harness.render().map_err(anyhow::Error::msg)?;
        picture.save(out.join(format!("{name}.png")))?;
    }
    Ok(())
}
