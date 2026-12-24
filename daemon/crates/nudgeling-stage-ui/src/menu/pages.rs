//! Pages below another one: figures, languages, memories and the board.

use egui::{Stroke, vec2};
use nudgeling_protocol::Language;

use super::{Menu, Sure, View, WIDTH};
use crate::draw;
use crate::model::{SettingsChange, UiEvent};
use crate::style::{ACCENT_HOVER, BAD, DIM, HEART, SMALL_PX, TEXT, TEXT_PX};
use crate::text::{self, T};
use crate::tictactoe::{Board, Sign};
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

    pub(super) fn board(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.spacing_mut().item_spacing.y = 10.0;
        let status = match self.board.result() {
            Some(nudgeling_protocol::BoardResult::UserWon) => T::UserWon,
            Some(nudgeling_protocol::BoardResult::AvatarWon) => T::AvatarWon,
            Some(nudgeling_protocol::BoardResult::Draw) => T::Draw,
            None if self.thinking => T::Thinking,
            None => T::YourTurn,
        };
        ui.vertical_centered(|ui| ui.label(view.t(status)));
        let (cell, gap) = (76.0, 6.0);
        let mut chosen = None;
        for row in 0..3 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space((WIDTH - 3.0 * cell - 2.0 * gap) / 2.0 - gap);
                let signs = self.board.fields;
                for (field, sign) in signs.into_iter().enumerate().skip(row * 3).take(3) {
                    let mark = match sign {
                        Sign::Nobody => "",
                        Sign::User => " ×",
                        Sign::Avatar => " ○",
                    };
                    let name = format!("{} {}{mark}", view.t(T::Field), field + 1);
                    let size = vec2(cell, cell);
                    let button =
                        widgets::icon_button(ui, &name, Kind::Normal, size, |p, r| match sign {
                            Sign::User => {
                                let stroke = Stroke::new(4.0, ACCENT_HOVER);
                                draw::cross(p, r.center(), 15.0, stroke);
                            }
                            Sign::Avatar => {
                                p.circle_stroke(r.center(), 17.0, Stroke::new(4.0, HEART));
                            }
                            Sign::Nobody => {}
                        });
                    if button.clicked() {
                        chosen = Some(field);
                    }
                }
            });
        }
        if let Some(field) = chosen
            && !self.thinking
            && self.board.put(field, Sign::User)
        {
            self.thinking = true;
            self.think_since = Some(view.now);
            self.after_move(events);
            ui.ctx().request_repaint();
        }
        let again = ui.vertical_centered(|ui| {
            widgets::Button::new(view.t(T::NewRound), Kind::Normal).show(ui)
        });
        if again.inner.clicked() {
            // They take turns in starting.
            self.board = Board::default();
            self.user_starts = !self.user_starts;
            self.thinking = !self.user_starts;
            self.think_since = Some(view.now);
            ui.ctx().request_repaint();
        }
    }
}
