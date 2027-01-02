//! A small window that flashes in the taskbar, to try out whether the figure
//! points at it (from `daemon/`):
//! `cargo run -p nudgeling-setup --example blink`.
#![windows_subsystem = "windows"]

use std::time::{Duration, Instant};

use eframe::egui::{self, UserAttentionType, ViewportCommand};

const WAITS: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Blink {
    due: Option<Instant>,
    flashed: u32,
}

impl eframe::App for Blink {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Blinktest");
            ui.label("1. Hier klicken.\n2. Sofort ein anderes Fenster anklicken, dieses nicht minimieren.");
            if ui.button("In 5 Sekunden blinken").clicked() {
                self.due = Some(Instant::now() + WAITS);
            }
            let ctx = ui.ctx().clone();
            match self.due.map(|due| due.saturating_duration_since(Instant::now())) {
                Some(left) if left.is_zero() => {
                    self.due = None;
                    self.flashed += 1;
                    let flash = UserAttentionType::Informational;
                    ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(flash));
                }
                Some(left) => {
                    ui.label(format!("Noch {} s", left.as_secs() + 1));
                    ctx.request_repaint_after(Duration::from_millis(200));
                }
                None if self.flashed > 0 => {
                    ui.label(format!("Hat {}-mal geblinkt.", self.flashed));
                }
                None => {}
            }
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Blinktest")
            .with_inner_size([420.0, 170.0]),
        centered: true,
        ..Default::default()
    };
    let app = |_: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, _> {
        Ok(Box::<Blink>::default())
    };
    eframe::run_native("nudgeling-blink", options, Box::new(app))
}
