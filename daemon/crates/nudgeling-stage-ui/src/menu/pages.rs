//! Pages below another one: figures, languages and memories.

use egui::{Stroke, vec2};
use nudgeling_protocol::Language;

use super::{Menu, Page, Sure, View};
use crate::draw;
use crate::model::{FigureEntry, SettingsChange, UiEvent};
use crate::style::{BAD, CARD, DIM, RADIUS, SMALL_PX, TEXT, TEXT_PX};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

/// Only letters and digits, small: a file may write the name differently.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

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
        let more = widgets::link(ui, view.t(T::MoreFigures), view.t(T::MoreFiguresNow));
        if more.clicked() {
            self.go(Page::MoreFigures, events);
        }
        if widgets::link(ui, view.t(T::LookInside), "").clicked() {
            self.go(Page::Inspector, events);
        }
        let own =
            widgets::Button::new(view.t(T::AddFigures), Kind::Normal).sized(ui, vec2(width, 34.0));
        if own.clicked() {
            self.close(events);
            events.push(UiEvent::OpenFiguresFolder);
        }
        widgets::text(ui, view.t(T::AddFiguresHelp), DIM, SMALL_PX);
    }

    /// What the file of the figure brings to take off, put on or change.
    pub(super) fn wardrobe(ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        widgets::text(ui, view.t(T::WardrobeHelp), DIM, SMALL_PX);
        let mut switched = |id: &String, on| {
            events.push(UiEvent::GarmentSwitched { id: id.clone(), on });
        };
        let (looks, parts): (Vec<_>, Vec<_>) = view
            .input
            .wardrobe
            .iter()
            .partition(|garment| garment.is_look);
        if !looks.is_empty() {
            widgets::card(ui, |ui| {
                widgets::text(ui, view.t(T::WardrobeLooks), TEXT, TEXT_PX);
                let width = ui.available_width();
                for look in looks {
                    // Those of the figure that comes along have names of ours.
                    let title = match look.title.as_str() {
                        "" => view.t(T::WardrobeOriginal),
                        "Dress" => view.t(T::LookDress),
                        "Bikini" => view.t(T::LookBikini),
                        "Sport" => view.t(T::LookSport),
                        "Casual" => view.t(T::LookCasual),
                        title => title,
                    };
                    let button = widgets::Button::new(title, Kind::Choice)
                        .selected(look.is_on)
                        .sized(ui, vec2(width, 28.0));
                    if button.clicked() && !look.is_on {
                        switched(&look.id, true);
                    }
                }
            });
        }
        for part in parts {
            let help = if part.is_needed {
                view.t(T::WardrobeNeeded)
            } else if part.id == "shoes:out" {
                view.t(T::WardrobeShoesOutHelp)
            } else {
                ""
            };
            // The file has no name for them: they are found by their surfaces.
            let title = match part.id.as_str() {
                "shoes" => view.t(T::WardrobeShoes),
                "shoes:out" => view.t(T::WardrobeShoesOut),
                _ => &part.title,
            };
            if widgets::switch(ui, title, help, part.is_on, !part.is_needed) {
                switched(&part.id, !part.is_on);
            }
        }
    }

    /// Figures to load. Those that are there already can be chosen at once.
    pub(super) fn more_figures(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        widgets::text(ui, view.t(T::MoreFiguresHelp), DIM, SMALL_PX);
        let Some(offers) = &view.input.online_figures else {
            widgets::text(ui, view.t(T::LooksForFigures), TEXT, TEXT_PX);
            return;
        };
        if offers.is_empty() {
            widgets::text(ui, view.t(T::NoFigureList), TEXT, TEXT_PX);
            return;
        }
        let field = egui::Frame::new()
            .fill(CARD)
            .corner_radius(RADIUS)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.searched)
                        .id(egui::Id::unique("nudgeling-search"))
                        .frame(egui::Frame::NONE)
                        .char_limit(40)
                        .desired_width(ui.available_width())
                        .hint_text(egui::RichText::new(view.t(T::SearchFigure)).color(DIM)),
                )
            })
            .inner;
        if field.changed() {
            self.used = Some(view.now);
        }
        let wanted = plain(&self.searched);
        let mut found = false;
        for offer in offers.iter().filter(|o| plain(&o.title).contains(&wanted)) {
            found = true;
            let is_offer = |f: &&FigureEntry| plain(&f.title) == plain(&offer.title);
            let own = view.input.figures.iter().find(is_offer);
            let mut about = format!("{} MB", offer.megabytes);
            if offer.is_fan_made {
                about = format!("{}, {about}", view.t(T::FanFigure));
            }
            let (word, kind) = match own {
                Some(_) => (T::Take, Kind::Accent),
                None => (T::Load, Kind::Inner),
            };
            let button = widgets::row(ui, &offer.title, about.as_str(), 80.0, |ui| {
                let button = widgets::Button::new(view.t(word), kind).sized(ui, vec2(80.0, 30.0));
                // Otherwise all of them sound the same.
                let name = format!("{}: {}", view.t(word), offer.title);
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                button
            });
            if button.clicked() {
                self.close(events);
                events.push(match own {
                    Some(figure) => UiEvent::FigureChosen(figure.file.clone()),
                    None => UiEvent::OnlineFigureWanted(offer.id.clone()),
                });
            }
        }
        if !found {
            widgets::text(ui, view.t(T::NoFigureFound), DIM, TEXT_PX);
        }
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

    /// Conversations word for word, newest first.
    pub(super) fn talks(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        widgets::text(ui, view.t(T::TalksHelp), DIM, SMALL_PX);
        if view.input.talks.is_empty() {
            widgets::text(ui, view.t(T::NoTalks), DIM, TEXT_PX);
            return;
        }
        let all = Sure::ForgetTalks(None);
        let name = if self.asks(all) {
            T::ForgetAllSure
        } else {
            T::ForgetAll
        };
        let width = ui.available_width();
        let button = widgets::Button::new(view.t(name), Kind::Flat)
            .color(BAD)
            .sized(ui, vec2(width, 28.0));
        if button.clicked() && self.confirmed(all) {
            events.push(UiEvent::TalksForgotten(None));
        }
        for item in &view.input.talks {
            let this = Sure::ForgetTalks(Some(item.id));
            let asks = self.asks(this);
            let room = if asks { 96.0 } else { 28.0 };
            let (_, clicked) = widgets::card(ui, |ui| {
                let clicked = ui
                    .horizontal(|ui| {
                        let words = ui.available_width() - room - 8.0;
                        ui.vertical(|ui| {
                            ui.set_width(words);
                            widgets::text(ui, &item.when, DIM, SMALL_PX);
                        });
                        ui.add_space(8.0 - ui.spacing().item_spacing.x);
                        if asks {
                            widgets::Button::new(view.t(T::ReallyForget), Kind::Flat)
                                .color(BAD)
                                .sized(ui, vec2(room, 28.0))
                                .clicked()
                        } else {
                            let name = format!("{}: {}", view.t(T::Forget), item.when);
                            widgets::icon_button(ui, &name, Kind::Flat, vec2(room, 28.0), |p, r| {
                                draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                            })
                            .clicked()
                        }
                    })
                    .inner;
                widgets::text(ui, &item.user, TEXT, TEXT_PX);
                widgets::text(ui, &item.buddy, DIM, TEXT_PX);
                clicked
            });
            if clicked && self.confirmed(this) {
                events.push(UiEvent::TalksForgotten(Some(item.id)));
            }
        }
    }
}
