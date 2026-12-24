//! Pages below another one: figures, languages and memories.

use egui::{Stroke, vec2};
use nudgeling_protocol::Language;

use super::{Menu, Sure, View};
use crate::draw;
use crate::model::{SettingsChange, UiEvent};
use crate::style::{BAD, DIM, SMALL_PX, TEXT, TEXT_PX};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

impl Menu {
    pub(super) fn figures(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let width = ui.available_width();
        for figure in &view.input.figures {
            let button = widgets::Button::new(&figure.title, Kind::Choice)
                .selected(figure.file == view.input.current_figure)
                .sized(ui, vec2(width, 34.0));
            if button.clicked() {
                self.close(events);
                events.push(UiEvent::FigureChosen(figure.file.clone()));
            }
        }
        let own =
            widgets::Button::new(view.t(T::AddFigures), Kind::Normal).sized(ui, vec2(width, 34.0));
        if own.clicked() {
            self.close(events);
            events.push(UiEvent::OpenFiguresFolder);
        }
        widgets::text(ui, view.t(T::AddFiguresHelp), DIM, SMALL_PX);
    }

    pub(super) fn languages(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let width = (ui.available_width() - 6.0) / 2.0;
        for pair in Language::ALL.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for &language in pair {
                    let button = widgets::Button::new(text::spoken_name(language), Kind::Choice)
                        .selected(view.settings.figure_language == language)
                        .sized(ui, vec2(width, 32.0));
                    if button.clicked() {
                        self.change(
                            SettingsChange {
                                figure_language: Some(language),
                                ..SettingsChange::default()
                            },
                            events,
                        );
                    }
                }
            });
        }
        widgets::text(ui, view.t(T::FigureLanguageHelp), DIM, SMALL_PX);
    }

    pub(super) fn memories(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        if view.input.memories.is_empty() {
            widgets::text(ui, view.t(T::NothingYet), DIM, TEXT_PX);
        }
        for item in &view.input.memories {
            let asks = self.asks(Sure::Forget(item.id));
            let room = if asks { 96.0 } else { 28.0 };
            let (_, clicked) = widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    let words = ui.available_width() - room - 8.0;
                    ui.vertical(|ui| {
                        ui.set_width(words);
                        widgets::text(ui, &item.text, TEXT, TEXT_PX);
                    });
                    ui.add_space(8.0 - ui.spacing().item_spacing.x);
                    if asks {
                        widgets::Button::new(view.t(T::ReallyForget), Kind::Flat)
                            .color(BAD)
                            .sized(ui, vec2(room, 28.0))
                            .clicked()
                    } else {
                        let name = format!("{}: {}", view.t(T::Forget), item.text);
                        widgets::icon_button(ui, &name, Kind::Flat, vec2(room, 28.0), |p, r| {
                            draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                        })
                        .clicked()
                    }
                })
                .inner
            });
            if clicked && self.confirmed(Sure::Forget(item.id)) {
                events.push(UiEvent::MemoryForgotten(item.id));
            }
        }
    }
}
