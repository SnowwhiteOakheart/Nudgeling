//! The page for doing something together: timers, small games, pastimes.

use egui::{Stroke, vec2};
use nudgeling_protocol::{Activity, Hand, Together};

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
        clocks(ui, view, events);
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::PlayARound), "");
            ui.add_space(5.0);
            ui.spacing_mut().item_spacing.y = GAP;
            let hands = [Hand::Rock, Hand::Scissors, Hand::Paper];
            let hands = hands.map(|hand| (view.t(text::hand(hand)), Together::ShowHand { hand }));
            events.extend(choice(ui, &hands).map(UiEvent::Together));
            let throws = [
                (view.t(T::Coin), Together::Coin),
                (view.t(T::Dice), Together::Dice),
            ];
            events.extend(choice(ui, &throws).map(UiEvent::Together));
            // The guesses are typed or spoken, the ball flies over the desktop.
            let outside = [
                (view.t(T::GuessNumber), Together::GuessNumber),
                (view.t(T::PlayBall), Together::Ball),
            ];
            if let Some(chosen) = choice(ui, &outside) {
                self.close(events);
                events.push(UiEvent::Together(chosen));
            }
            if let Some(chosen) = choice(ui, &[(view.t(T::Invite), Together::Invite)]) {
                self.close(events);
                events.push(UiEvent::Together(chosen));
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

/// Timer, alarms and pomodoro.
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
        for alarm in &view.input.alarms {
            ui.horizontal(|ui| {
                let side = 26.0;
                let words = ui.available_width() - side - 8.0;
                ui.vertical(|ui| {
                    ui.set_width(words);
                    ui.add_space(5.0);
                    widgets::text(ui, &alarm.text, TEXT, TEXT_PX);
                });
                let name = format!("{}: {}", view.t(T::CancelAlarm), alarm.text);
                let gone = widgets::icon_button(ui, &name, Kind::Flat, vec2(side, side), |p, r| {
                    draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                });
                if gone.clicked() {
                    let what = Together::CancelAlarm { id: alarm.id };
                    events.push(UiEvent::Together(what));
                }
            });
        }
    });
    let running = view.input.pomodoro.as_deref();
    let help = running.unwrap_or(view.t(T::PomodoroHelp));
    let on = running.is_some();
    if widgets::switch(ui, view.t(T::Pomodoro), help, on, true) {
        events.push(UiEvent::Together(Together::Pomodoro { on: !on }));
    }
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
