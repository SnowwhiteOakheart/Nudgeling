//! `figur-editor [Datenordner]`

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context as _, Result};
use eframe::egui;
use figur_editor::running;
use figur_editor::view::{Editor, Start};
use nudgeling_stage_ui::style;

/// Ordner des Projekts, in dem dieser Editor gebaut wurde.
const HERE: &str = env!("CARGO_MANIFEST_DIR");

struct App(Result<Editor, String>);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        match &mut self.0 {
            Ok(editor) => editor.show(ui),
            Err(why) => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.heading("Der Editor kann die Daten nicht lesen");
                    ui.label(why.as_str());
                });
            }
        }
    }
}

fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::args_os().nth(1) {
        return Ok(dir.into());
    }
    let local = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA fehlt")?;
    Ok(PathBuf::from(local).join("Nudgeling"))
}

fn main() -> Result<()> {
    static WINDOW: OnceLock<egui::Context> = OnceLock::new();
    let icon = image::load_from_memory(include_bytes!("../../daemon/assets/nudgeling.png"))?;
    let icon = icon.into_rgba8();
    let icon = egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    };
    let running = running::watch(|| {
        if let Some(window) = WINDOW.get() {
            window.request_repaint();
        }
    });
    let editor = data_dir().and_then(|dir| {
        let program = Path::new(HERE).join("../dist/Nudgeling");
        Editor::new(Start {
            folders: vec![dir.join("avatars"), program.join("avatars")],
            dir,
            program: program.join("Nudgeling.exe"),
            running,
            is_running: running::is_running,
        })
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Figur-Editor")
            .with_icon(icon)
            .with_inner_size([860.0, 780.0])
            .with_min_inner_size([680.0, 480.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "figur-editor",
        options,
        Box::new(|cc| {
            style::apply(&cc.egui_ctx);
            let _ = WINDOW.set(cc.egui_ctx.clone());
            Ok(Box::new(App(editor.map_err(|err| format!("{err:#}")))))
        }),
    )
    .map_err(|err| anyhow::anyhow!("Kein Fenster: {err}"))
}
