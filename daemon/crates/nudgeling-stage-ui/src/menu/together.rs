//! The page for doing something together: timers, small games, pastimes.

use egui::{Stroke, vec2};
use nudgeling_protocol::{Activity, Together};

use super::{Menu, Page, View};
use crate::draw;
use crate::model::UiEvent;
use crate::style::{DIM, SMALL_PX, TEXT, TEXT_PX};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

/// Timers to choose from (minutes).
const TIMERS: [u32; 5] = [5, 10, 20, 30, 60];
const GAP: f32 = 6.0;

impl Menu {
    pub(super) fn together(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let open = view.input.tasks.len().to_string();
        if widgets::link(ui, view.t(T::Tasks), &open).clicked() {
            self.go(Page::Tasks, events);
        }
        let set = view.input.alarms.len().to_string();
        if widgets::link(ui, view.t(T::Reminders), &set).clicked() {
            self.go(Page::Reminders, events);
        }
        let ahead = view.input.everyday.appointments.len().to_string();
        if widgets::link(ui, view.t(T::Appointments), &ahead).clicked() {
            self.go(Page::Appointments, events);
        }
        clocks(ui, view, events);
        self.pomodoro(ui, view, events);
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::PlayARound), "");
            ui.add_space(5.0);
            ui.spacing_mut().item_spacing.y = GAP;
            // All of them are played with the figure, not in the menu.
            for row in [
                &[(view.t(T::Hands), Together::Hands)] as &[_],
                &[
                    (view.t(T::Coin), Together::Coin),
                    (view.t(T::Dice), Together::Dice),
                ],
                &[
                    (view.t(T::GuessNumber), Together::GuessNumber),
                    (view.t(T::PlayBall), Together::Ball),
                ],
                &[
                    (view.t(T::Firefly), Together::Firefly),
                    (view.t(T::Rhythm), Together::Rhythm),
                ],
                &[
                    (view.t(T::Charades), Together::Charades),
                    (view.t(T::Invite), Together::Invite),
                ],
            ] {
                if let Some(chosen) = choice(ui, row) {
                    self.close(events);
                    events.push(UiEvent::Together(chosen));
                }
            }
            let size = vec2(ui.available_width(), 30.0);
            let four = widgets::Button::new(view.t(T::FourInARow), Kind::Inner)
                .text_size(SMALL_PX + 1.0)
                .sized(ui, size);
            if four.clicked() {
                self.go(Page::Four, events);
            }
        });
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::KeepItBusy), "");
            ui.add_space(5.0);
            ui.spacing_mut().item_spacing.y = GAP;
            for row in [
                &[Activity::Read, Activity::Tea, Activity::Fish] as &[_],
                &[Activity::Work, Activity::Sleep],
            ] {
                let row: Vec<_> = row
                    .iter()
                    .map(|&activity| {
                        let name = view.t(text::activity(activity));
                        (name, Together::Activity { activity })
                    })
                    .collect();
                if let Some(chosen) = choice(ui, &row) {
                    self.close(events);
                    events.push(UiEvent::Together(chosen));
                }
            }
        });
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
