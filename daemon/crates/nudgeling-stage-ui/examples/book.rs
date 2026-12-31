//! Draws the diary into pictures, without a window:
//! `cargo run -p nudgeling-stage-ui --example book -- <folder> [photo.png ..]`.

use std::path::PathBuf;

use egui::{Key, Rect, vec2};
use egui_kittest::Harness;
use nudgeling_protocol::{DiaryPage, DiaryPhoto, Doodle, UiLanguage, VoiceState};
use nudgeling_stage_ui::{Album, Page, Settings, Ui, UiInput, Voice};

const SCREEN: egui::Vec2 = vec2(1500.0, 900.0);

fn page(id: &str, day: &str, text: &str, doodles: &[Doodle], photos: &[String]) -> DiaryPage {
    DiaryPage {
        id: id.into(),
        day: day.into(),
        text: text.into(),
        looks_back: id.len() < 10,
        photos: (photos.iter().enumerate())
            .map(|(i, path)| DiaryPhoto {
                id: format!("{id}-{i}"),
                path: path.clone(),
                caption: ["Tanzen!", "Beim Angeln", "Lecker!", "Der erste Handstand"][i % 4].into(),
            })
            .collect(),
        doodles: doodles.to_vec(),
    }
}

fn input(photos: &[String]) -> UiInput {
    let some = |count: usize| -> Vec<String> {
        photos
            .iter()
            .cycle()
            .take(if photos.is_empty() { 0 } else { count })
            .cloned()
            .collect()
    };
    let area = Rect::from_min_size(egui::Pos2::ZERO, SCREEN);
    let long = "Heute war so viel los, dass ich kaum weiß, wo ich anfangen soll. ".repeat(12);
    let mut pages = vec![
        page(
            "2026-11-28",
            "Samstag, 28. November 2026",
            "Heute haben wir zum ersten Mal zusammen getanzt! Erst war ich ganz schüchtern, aber \
             dann kam dieses eine Lied, und meine Füße haben von selbst angefangen. Danach gab es \
             Kuchen. Ich glaube, das war einer der schönsten Tage bisher.",
            &[Doodle::Note, Doodle::Cake, Doodle::Heart],
            &some(1),
        ),
        page(
            "2026-11",
            "Rückblick: November 2026",
            "An 21 Tagen habe ich etwas aufgeschrieben. An 14 davon haben wir geredet, an 9 \
             gespielt, an 5 getanzt. Einmal hatte ich Besuch. Das gab es noch nie: Der erste \
             Handstand, Der erste Besuch. Am meisten los war am 28.: „Heute haben wir zum ersten \
             Mal zusammen getanzt!“",
            &[Doodle::Star],
            &some(4),
        ),
        page(
            "2026-12-01",
            "Dienstag, 1. Dezember 2026",
            "Ein ruhiger Tag. Wir haben zusammen gearbeitet, und ich habe auf die Uhr aufgepasst.",
            &[Doodle::Clock, Doodle::Tick, Doodle::Speech, Doodle::Heart],
            &[],
        ),
        page(
            "2026-12-02",
            "Mittwoch, 2. Dezember 2026",
            &long,
            &[Doodle::Ball],
            &some(2),
        ),
        page(
            "2026-12-03",
            "Donnerstag, 3. Dezember 2026",
            "Ich habe einen alten Stiefel aus dem Wasser gezogen. Einen Stiefel! Danach haben wir \
             Ball gespielt, und ich habe fast immer gefangen.",
            &[Doodle::Fish, Doodle::Ball, Doodle::House],
            &some(2),
        ),
    ];
    for (id, doodles) in ["2026-12-04", "2026-12-05", "2026-12-06"]
        .into_iter()
        .zip(Doodle::ALL.chunks(4).skip(1))
    {
        pages.push(page(id, "Zeichnungen", "Alle Zeichnungen.", doodles, &[]));
    }
    pages.reverse();
    UiInput {
        area,
        screen: area,
        body: Rect::from_min_size(egui::pos2(20.0, 200.0), vec2(200.0, 600.0)),
        connected: true,
        own_name: "Snowwhite".into(),
        settings: Settings {
            ui_language: UiLanguage::De,
            ..Settings::default()
        },
        voice: Some(Voice {
            state: VoiceState::Ready,
            can_listen: true,
            thinks: true,
            problem: None,
        }),
        album: Album {
            pages,
            ..Album::default()
        },
        ..UiInput::default()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    std::fs::create_dir_all(&folder)?;
    let photos: Vec<String> = std::env::args().skip(2).collect();
    let mut harness = Harness::builder()
        .with_size(SCREEN)
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .build_ui_state(
            |ui, (menu, input, styled): &mut (Ui, UiInput, bool)| {
                let ctx = ui.ctx().clone();
                if !std::mem::replace(styled, true) {
                    menu.apply_style(&ctx);
                }
                menu.show(&ctx, input);
            },
            (Ui::new(), input(&photos), false),
        );
    let save =
        |harness: &mut Harness<'_, _>, name: &str| -> Result<(), Box<dyn std::error::Error>> {
            harness.render()?.save(folder.join(format!("{name}.png")))?;
            Ok(())
        };
    harness.state_mut().0.open_menu(Page::Diary);
    harness.step();
    save(&mut harness, "0_shut")?;
    for (i, steps) in [16, 12, 12].into_iter().enumerate() {
        harness.run_steps(steps);
        save(&mut harness, &format!("1_opens{i}"))?;
    }
    harness.run_steps(40);
    std::thread::sleep(std::time::Duration::from_millis(300));
    harness.run_steps(2);
    for spread in (0..8).rev() {
        save(&mut harness, &format!("2_spread{spread}"))?;
        harness.key_press(Key::ArrowLeft);
        if spread == 5 {
            for i in 0..4 {
                harness.run_steps(8);
                save(&mut harness, &format!("3_turns{i}"))?;
            }
        }
        harness.run_steps(45);
        std::thread::sleep(std::time::Duration::from_millis(150));
        harness.run_steps(2);
    }
    Ok(())
}
