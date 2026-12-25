//! The page where the user names the place of the weather.

use egui::{Id, Stroke, vec2};
use nudgeling_protocol::WeatherProblem;

use super::{Menu, View};
use crate::draw;
use crate::model::UiEvent;
use crate::style::{BAD, CARD, DIM, RADIUS, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Longer ones are cut by the daemon anyway.
const TOWN_CHARS: usize = 60;

impl Menu {
    pub(super) fn weather(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let weather = &view.input.weather;
        let located = weather.is_located.then(|| view.t(T::Located));
        if let Some(place) = weather.name.as_deref().or(located) {
            self.town.clear();
            town(ui, view, place, events);
        } else {
            self.find_town(ui, view, events);
            if weather.can_locate {
                let size = vec2(ui.available_width(), 32.0);
                let locate = widgets::Button::new(view.t(T::Locate), Kind::Inner);
                if locate.sized(ui, size).clicked() {
                    events.push(UiEvent::WeatherLocated);
                }
            }
        }
        let problem = weather.problem.map(|problem| match problem {
            WeatherProblem::NotFound => T::NoSuchTown,
            WeatherProblem::Unreachable => T::WeatherUnreachable,
            WeatherProblem::NotLocated => T::NotLocated,
        });
        if let Some(problem) = problem {
            widgets::text(ui, view.t(problem), BAD, SMALL_PX);
        }
        widgets::text(ui, view.t(T::WeatherHelp), DIM, SMALL_PX);
        widgets::text(ui, view.t(T::WeatherSource), DIM, SMALL_PX);
    }

    /// What is typed stays until the place is found, to correct it.
    fn find_town(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let find = vec2(80.0, 36.0);
        let mut submit = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let width = ui.available_width() - find.x - 6.0 - 24.0;
            let line = egui::Frame::new()
                .fill(CARD)
                .corner_radius(RADIUS)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.town)
                            .id(Id::unique("nudgeling-town"))
                            .frame(egui::Frame::NONE)
                            .char_limit(TOWN_CHARS)
                            .desired_width(width)
                            .hint_text(egui::RichText::new(view.t(T::Town)).color(DIM)),
                    )
                })
                .inner;
            if line.changed() {
                self.used = Some(view.now);
            }
            submit = line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            submit |= widgets::Button::new(view.t(T::FindTown), Kind::Accent)
                .sized(ui, find)
                .clicked();
        });
        let town = self.town.trim();
        if submit && !town.is_empty() {
            events.push(UiEvent::WeatherPlaceNamed(town.to_owned()));
        }
    }
}

/// The place it knows, with a button to delete it.
fn town(ui: &mut egui::Ui, view: &View<'_>, place: &str, events: &mut Vec<UiEvent>) {
    let button = vec2(28.0, 28.0);
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let words = ui.available_width() - button.x - 8.0;
            ui.vertical(|ui| {
                ui.set_width(words);
                ui.add_space(4.0);
                widgets::text(ui, place, TEXT, TEXT_PX);
            });
            let name = format!("{}: {place}", view.t(T::DropTown));
            let gone = widgets::icon_button(ui, &name, Kind::Flat, button, |p, r| {
                draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
            });
            if gone.clicked() {
                events.push(UiEvent::WeatherPlaceNamed(String::new()));
            }
        });
    });
}
