//! The album: how the two get on, what the figure learned, fished and saw for the first time. And
//! the user's list of tasks.

use egui::{Align2, CornerRadius, FontId, Id, Rect, Sense, Stroke, Vec2, pos2, vec2};
use nudgeling_protocol::{CatchItem, FirstItem, FirstPhoto, SkillItem};

use super::bond::{friendship, inner_life};
use super::photos::PAPER;
use super::{Menu, Page, Sure, View};
use crate::draw;
use crate::model::UiEvent;
use crate::style::{ACCENT, ACCENT_HOVER, BAD, CARD, DIM, GOOD, RADIUS, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Things it gathers: those it has by name, the others as a question mark.
fn collected(ui: &mut egui::Ui, view: &View<'_>, (title, help): (T, T), items: &[CatchItem]) {
    let known = items.iter().filter(|c| c.count > 0).count();
    widgets::card(ui, |ui| {
        let title = format!("{} ({known}/{})", view.t(title), items.len());
        widgets::name_and_help(ui, &title, view.t(help));
        ui.add_space(5.0);
        let width = (ui.available_width() - 8.0) / 2.0;
        for pair in items.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for item in pair {
                    let (words, color) = match item.count {
                        0 => ("?".to_owned(), DIM),
                        1 => (item.name.clone(), TEXT),
                        more => (format!("{} ×{more}", item.name), TEXT),
                    };
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        widgets::text(ui, &words, color, SMALL_PX + 1.0);
                    });
                }
            });
        }
    });
}

impl Menu {
    pub(super) fn album(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let album = &view.input.album;
        let (bond, inner) = (&view.input.bond, &view.input.inner);
        if bond.is_some() || inner.is_some() {
            widgets::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                if let Some(bond) = bond {
                    friendship(ui, view, bond);
                }
                if let Some(inner) = inner {
                    inner_life(ui, view, inner);
                }
            });
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::Diary), view.t(T::DiaryHelp));
            if let Some(page) = album.pages.first() {
                ui.add_space(5.0);
                widgets::text(ui, &page.day, ACCENT_HOVER, SMALL_PX);
                widgets::text(ui, &page.text, TEXT, SMALL_PX + 1.0);
            }
        });
        if !album.pages.is_empty() {
            let count = album.pages.len().to_string();
            if widgets::link(ui, view.t(T::DiaryAll), &count).clicked() {
                self.go(Page::Diary, events);
            }
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::Skills), view.t(T::SkillsHelp));
            ui.add_space(5.0);
            for skill in &album.skills {
                progress(ui, skill);
            }
        });
        if !album.finds.is_empty() {
            collected(ui, view, (T::Finds, T::FindsHelp), &album.finds);
        }
        collected(ui, view, (T::Catches, T::CatchesHelp), &album.catches);
        // What happened first, then what is still to come.
        let (done, open): (Vec<_>, Vec<_>) = album.firsts.iter().partition(|f| f.day.is_some());
        widgets::card(ui, |ui| {
            let title = format!(
                "{} ({}/{})",
                view.t(T::Firsts),
                done.len(),
                album.firsts.len()
            );
            widgets::name_and_help(ui, &title, "");
            ui.add_space(5.0);
            for first in done.into_iter().chain(open) {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                    let color = if first.day.is_some() { GOOD } else { DIM };
                    ui.painter().circle_filled(dot.center(), 3.0, color);
                    ui.vertical(|ui| {
                        let words = first.day.as_ref().map_or_else(
                            || first.title.clone(),
                            |day| format!("{} · {day}", first.title),
                        );
                        let color = if first.day.is_some() { TEXT } else { DIM };
                        widgets::text(ui, &words, color, SMALL_PX + 1.0);
                        if let Some(photo) = &first.photo {
                            self.photo(ui, view, first, photo, events);
                        }
                    });
                });
            }
        });
    }

    /// A print with a white edge, and a button to throw it away.
    fn photo(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        first: &FirstItem,
        photo: &FirstPhoto,
        events: &mut Vec<UiEvent>,
    ) {
        /// The picture is three wide and four high; below it is more paper.
        const PICTURE: Vec2 = vec2(108.0, 144.0);
        const EDGE: Vec2 = vec2(6.0, 6.0);
        const FOOT: f32 = 10.0;
        let place = view.input.album.firsts.iter().position(|f| f == first);
        let sure = Sure::RemovePhoto(place.unwrap_or_default());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let size = PICTURE + 2.0 * EDGE + vec2(0.0, FOOT);
            let (paper, print) = ui.allocate_exact_size(size, Sense::hover());
            print.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &first.title));
            let inside = Rect::from_min_size(paper.min + EDGE, PICTURE);
            let painter = ui.painter();
            painter.rect_filled(paper, CornerRadius::same(3), PAPER);
            painter.rect_filled(inside, CornerRadius::ZERO, CARD);
            if let Some(texture) = self.photos.get(ui.ctx(), &photo.path) {
                let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(texture.id(), inside, all, egui::Color32::WHITE);
            }
            let clicked = if self.asks(sure) {
                widgets::Button::new(view.t(T::ReallyRemove), Kind::Flat)
                    .color(BAD)
                    .sized(ui, vec2(92.0, 28.0))
                    .clicked()
            } else {
                let name = format!("{}: {}", view.t(T::RemovePhoto), first.title);
                widgets::icon_button(ui, &name, Kind::Flat, vec2(28.0, 28.0), |p, r| {
                    draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                })
                .clicked()
            };
            if clicked && self.confirmed(sure) {
                events.push(UiEvent::PhotoRemoved(photo.id.clone()));
            }
        });
        ui.add_space(6.0);
    }

    pub(super) fn diary(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        if view.input.album.pages.is_empty() {
            widgets::text(ui, view.t(T::NothingYet), DIM, TEXT_PX);
        }
        for (place, page) in view.input.album.pages.iter().enumerate() {
            let asks = self.asks(Sure::TearOut(place));
            let room = if asks { 96.0 } else { 28.0 };
            let (_, clicked) = widgets::card(ui, |ui| {
                let clicked = ui
                    .horizontal(|ui| {
                        let words = ui.available_width() - room - 8.0;
                        ui.vertical(|ui| {
                            ui.set_width(words);
                            ui.add_space(6.0);
                            widgets::text(ui, &page.day, ACCENT_HOVER, SMALL_PX);
                        });
                        ui.add_space(8.0 - ui.spacing().item_spacing.x);
                        if asks {
                            widgets::Button::new(view.t(T::ReallyForget), Kind::Flat)
                                .color(BAD)
                                .sized(ui, vec2(room, 28.0))
                                .clicked()
                        } else {
                            let name = format!("{}: {}", view.t(T::TearOut), page.day);
                            widgets::icon_button(ui, &name, Kind::Flat, vec2(room, 28.0), |p, r| {
                                draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                            })
                            .clicked()
                        }
                    })
                    .inner;
                widgets::text(ui, &page.text, TEXT, TEXT_PX);
                clicked
            });
            if clicked && self.confirmed(Sure::TearOut(place)) {
                events.push(UiEvent::DiaryPageRemoved(page.id.clone()));
            }
        }
    }

    pub(super) fn tasks(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let add = vec2(40.0, 36.0);
        let mut submit = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let width = ui.available_width() - add.x - 6.0 - 24.0;
            let line = egui::Frame::new()
                .fill(CARD)
                .corner_radius(RADIUS)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_task)
                            .id(Id::unique("nudgeling-task"))
                            .frame(egui::Frame::NONE)
                            .char_limit(TASK_CHARS)
                            .desired_width(width)
                            .hint_text(egui::RichText::new(view.t(T::NewTask)).color(DIM)),
                    )
                })
                .inner;
            if line.changed() {
                self.used = Some(view.now);
            }
            submit = line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            submit |= widgets::icon_button(ui, view.t(T::AddTask), Kind::Accent, add, |p, r| {
                let stroke = Stroke::new(2.0, TEXT);
                let c = r.center();
                p.line_segment([c - vec2(7.0, 0.0), c + vec2(7.0, 0.0)], stroke);
                p.line_segment([c - vec2(0.0, 7.0), c + vec2(0.0, 7.0)], stroke);
            })
            .clicked();
        });
        if submit && !self.new_task.trim().is_empty() {
            events.push(UiEvent::TaskAdded(
                std::mem::take(&mut self.new_task).trim().to_owned(),
            ));
        }
        if view.input.tasks.is_empty() {
            widgets::text(ui, view.t(T::NoTasks), DIM, TEXT_PX);
        }
        for task in &view.input.tasks {
            let button = vec2(28.0, 28.0);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let words = ui.available_width() - 2.0 * (button.x + 8.0);
                    let name = format!("{}: {}", view.t(T::TaskDone), task.text);
                    let done = widgets::icon_button(ui, &name, Kind::Inner, button, |p, r| {
                        let c = r.center();
                        let tick = [vec2(-5.0, 0.5), vec2(-1.5, 4.0), vec2(5.5, -4.0)];
                        p.line(tick.map(|v| c + v).to_vec(), Stroke::new(2.2, ACCENT_HOVER));
                    });
                    ui.vertical(|ui| {
                        ui.set_width(words);
                        ui.add_space(4.0);
                        widgets::text(ui, &task.text, TEXT, TEXT_PX);
                    });
                    let name = format!("{}: {}", view.t(T::DropTask), task.text);
                    let gone = widgets::icon_button(ui, &name, Kind::Flat, button, |p, r| {
                        draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                    });
                    if done.clicked() {
                        events.push(UiEvent::TaskDone(task.id));
                    } else if gone.clicked() {
                        events.push(UiEvent::TaskDropped(task.id));
                    }
                });
            });
        }
        widgets::text(ui, view.t(T::TasksHelp), DIM, SMALL_PX);
    }
}

/// Longer ones are cut by the daemon anyway.
const TASK_CHARS: usize = 120;

/// Name, level and the way to the next one.
fn progress(ui: &mut egui::Ui, skill: &SkillItem) {
    let width = ui.available_width();
    let (place, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let painter = ui.painter();
    let font = FontId::proportional(SMALL_PX + 1.0);
    let top = place.left_top();
    painter.text(top, Align2::LEFT_TOP, &skill.name, font.clone(), TEXT);
    let level = skill.level.to_string();
    painter.text(place.right_top(), Align2::RIGHT_TOP, &level, font, TEXT);
    let bar = Rect::from_min_max(pos2(place.left(), place.bottom() - 5.0), place.max);
    let round = CornerRadius::same(2);
    painter.rect_filled(bar, round, egui::Color32::from_white_alpha(26));
    let share = skill.progress.clamp(0.0, 1.0);
    let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * share, bar.height()));
    painter.rect_filled(filled, round, ACCENT);
    response.widget_info(|| {
        let label = format!("{}: {level}", skill.name);
        egui::WidgetInfo::labeled(egui::accesskit::Role::Meter, true, label)
    });
}
