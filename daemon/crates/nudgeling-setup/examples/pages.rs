//! Draws every page of the assistant into pictures, without a window:
//! `cargo run -p nudgeling-setup --example pages -- <folder>`.

use std::path::PathBuf;

use eframe::egui::vec2;
use egui_kittest::Harness;
use nudgeling_desktop::GraphicsCard;
use nudgeling_protocol::UiLanguage;
use nudgeling_setup::catalog::Backend;
use nudgeling_setup::config::Before;
use nudgeling_setup::hardware::Hardware;
use nudgeling_setup::install::Places;
use nudgeling_setup::job::Installation;
use nudgeling_setup::view::{Assistant, Page, Start};

fn main() -> anyhow::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "pages".into()));
    // Shown in the pictures, which are public: nobody's real folders.
    let home = PathBuf::from(r"C:\Users\Kim\AppData\Local");
    std::fs::create_dir_all(&folder)?;
    let pages = [
        Page::Welcome,
        Page::Mind,
        Page::Speech,
        Page::Figure,
        Page::Summary,
        Page::Done,
    ];
    for (language, name) in [
        (UiLanguage::De, "de"),
        (UiLanguage::En, "en"),
        (UiLanguage::Zh, "zh"),
    ] {
        for (number, page) in pages.into_iter().enumerate() {
            let mut assistant = Assistant::new(Start {
                hardware: Hardware {
                    card: Some(GraphicsCard {
                        name: "NVIDIA GeForce RTX 4070".into(),
                        memory: 12 << 30,
                        is_nvidia: true,
                    }),
                    backend: Backend::Cuda,
                    is_driver_old: false,
                },
                data_dir: home.join("Nudgeling"),
                before: Before::default(),
                language,
                installation: Some(Installation {
                    payload: nudgeling_setup::install::Payload {
                        archive: Vec::new(),
                        assistant: Vec::new(),
                    }
                    .into(),
                    folder: home.join(r"Programs\Nudgeling"),
                    places: Places::inside(&folder, "none"),
                    on_desktop: false,
                }),
                is_running: || false,
                // As on a fresh Windows.
                has_libraries: || false,
                is_from_store: false,
            });
            assistant.open(page);
            let mut harness = Harness::builder()
                .with_size(vec2(720.0, 700.0))
                .with_pixels_per_point(1.0)
                .wgpu()
                .build_ui_state(
                    |ui, assistant: &mut Assistant| {
                        nudgeling_stage_ui::style::apply(ui.ctx());
                        assistant.show(ui);
                    },
                    assistant,
                );
            harness.run();
            let picture = harness.render().map_err(anyhow::Error::msg)?;
            picture.save(folder.join(format!("{name}-{number}.png")))?;
        }
    }
    Ok(())
}
