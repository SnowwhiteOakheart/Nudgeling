//! The page with the timers and the pomodoro.

use egui::{Stroke, vec2};
use nudgeling_protocol::Together;

use super::{Menu, View};
use crate::draw;
use crate::model::UiEvent;
use crate::style::{DIM, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Timers to choose from (minutes).
const TIMERS: [u32; 5] = [5, 10, 20, 30, 60];
const GAP: f32 = 6.0;

impl Menu {
    pub(super) fn timer(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        clocks(ui, view, events);
        self.pomodoro(ui, view, events);
    }
}

/// Timer and alarms.
fn clocks(ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
    widgets::card(ui, |ui| {
        widgets::name_and_help(ui, view.t(T::Timer), "");
        ui.add_space(5.0);
        let names = TIMERS.map(|minutes| format!("{minutes} min"));
        let timers: Vec<_> = names
            .iter()
            .zip(TIMERS)
            .map(|(name, minutes)| (name.as_str(), Together::Timer { minutes }))
            .collect();
        events.extend(choice(ui, &timers).map(UiEvent::Together));
        alarms(ui, view, events);
    });
}

/// Those that are set, each with a button to delete it.
pub(super) fn alarms(ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
    for alarm in &view.input.alarms {
        if deletable(ui, view.t(T::CancelAlarm), &alarm.text) {
            let what = Together::CancelAlarm { id: alarm.id };
            events.push(UiEvent::Together(what));
        }
    }
}

/// A line with a button beside it that takes it away.
pub(super) fn deletable(ui: &mut egui::Ui, delete: &str, line: &str) -> bool {
    ui.horizontal(|ui| {
        let side = 26.0;
        let words = ui.available_width() - side - 8.0;
        ui.vertical(|ui| {
            ui.set_width(words);
            ui.add_space(5.0);
            widgets::text(ui, line, TEXT, TEXT_PX);
        });
        let name = format!("{delete}: {line}");
        widgets::icon_button(ui, &name, Kind::Flat, vec2(side, side), |p, r| {
            draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
        })
        .clicked()
    })
    .inner
}

/// Buttons side by side; the one that was clicked.
fn choice(ui: &mut egui::Ui, all: &[(&str, Together)]) -> Option<Together> {
    #[allow(clippy::cast_precision_loss)]
    let count = all.len().max(1) as f32;
    let width = (ui.available_width() - GAP * (count - 1.0)) / count;
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (name, what) in all {
            let button = widgets::Button::new(name, Kind::Inner).text_size(SMALL_PX + 1.0);
            if button.sized(ui, vec2(width, 30.0)).clicked() {
                chosen = Some(*what);
            }
        }
    });
    chosen
}
