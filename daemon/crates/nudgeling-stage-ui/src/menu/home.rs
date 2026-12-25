//! The text field the menu opens with, and what unfolds below it: feed, play.

use egui::{
    Align2, CornerRadius, FontId, Id, Key, KeyboardShortcut, Modifiers, Rect, Sense, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};
use nudgeling_protocol::{Food, Together};

use super::{Menu, Page, View, WIDTH};
use crate::draw;
use crate::model::{Bond, InnerLife, UiEvent};
use crate::style::{ACCENT, CARD, DIM, EDGE, GOOD, HEART, SMALL_PX, TEXT, WAITING};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

const FOODS: [Food; 4] = [Food::Apple, Food::Cake, Food::Onigiri, Food::Tea];

/// Corners of the text field.
const FIELD_ROUND: CornerRadius = CornerRadius::same(12);
/// Most the text takes before it scrolls.
const FIELD_HEIGHT: f32 = 160.0;

impl Menu {
    pub(super) fn home(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.spacing_mut().item_spacing.y = 12.0;
        if view.input.connected {
            if let Some(bond) = &view.input.bond {
                friendship(ui, view, bond);
            }
            if let Some(inner) = &view.input.inner {
                inner_life(ui, view, inner);
            }
            self.snacks(ui, view, events);
            self.games(ui, view, events);
            ui.columns(2, |sides| {
                if widgets::link(&mut sides[0], view.t(T::Together), "").clicked() {
                    self.go(Page::Together, events);
                }
                let firsts = &view.input.album.firsts;
                let seen = firsts.iter().filter(|f| f.day.is_some()).count();
                let count = format!("{seen}/{}", firsts.len());
                if widgets::link(&mut sides[1], view.t(T::Album), &count).clicked() {
                    self.go(Page::Album, events);
                }
            });
        }
        self.foot(ui, view, events);
    }

    /// Grows with the text. Enter sends, Shift+Enter starts a new line.
    pub(super) fn talk(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let id = Id::unique("nudgeling-chat");
        let focused = ui.memory(|m| m.has_focus(id));
        let send = vec2(34.0, 34.0);
        let new_line = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
        // Before the field sees it: sends also while a word is marked.
        let mut submit = focused && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.any());
        let field = egui::Frame::new()
            .fill(CARD)
            .corner_radius(FIELD_ROUND)
            .inner_margin(egui::Margin {
                left: 14,
                right: 50,
                top: 13,
                bottom: 13,
            })
            .show(ui, |ui| {
                let width = WIDTH - 64.0;
                ui.set_width(width);
                egui::ScrollArea::vertical()
                    .id_salt("chat")
                    .max_height(FIELD_HEIGHT.min(view.input.area.height() * 0.3))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let hint = egui::RichText::new(view.t(T::SaySomething)).color(DIM);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.typed)
                                .id(id)
                                .frame(egui::Frame::NONE)
                                .font(FontId::proportional(15.0))
                                .desired_rows(1)
                                .desired_width(width)
                                .return_key(new_line)
                                .hint_text(hint),
                        )
                    })
                    .inner
            });
        let rect = field.response.rect;
        let (width, color) = if focused { (1.5, ACCENT) } else { (1.0, EDGE) };
        let edge = Stroke::new(width, color);
        ui.painter()
            .rect_stroke(rect, FIELD_ROUND, edge, StrokeKind::Inside);
        let edit = field.inner;
        if std::mem::take(&mut self.just_opened) {
            edit.request_focus();
        }
        if edit.changed() {
            self.used = Some(view.now);
        }
        // In the corner, level with the last line.
        let corner = Rect::from_min_size(rect.max - send - Vec2::splat(6.0), send);
        let kind = if self.typed.trim().is_empty() {
            Kind::Inner
        } else {
            Kind::Accent
        };
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(corner));
        submit |= widgets::icon_button(&mut place, view.t(T::Send), kind, send, |p, r| {
            draw::send(p, r.center(), 7.0);
        })
        .clicked();
        if submit {
            let typed = std::mem::take(&mut self.typed);
            self.close(events);
            if !typed.trim().is_empty() {
                events.push(UiEvent::Text(typed));
            }
        }
    }

    fn snacks(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.horizontal(|ui| {
            let width = (WIDTH - 18.0) / 4.0;
            for food in FOODS {
                let name = view.t(text::food(food));
                if tile(ui, name, width, |p, c| draw::food(p, c, 13.0, food)) {
                    self.close(events);
                    events.push(UiEvent::FoodServed(food));
                }
            }
        });
    }

    fn games(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.horizontal(|ui| {
            let width = (WIDTH - 12.0) / 3.0;
            if tile(ui, view.t(T::HideAndSeek), width, |p, c| {
                draw::peek(p, c, 13.0)
            }) {
                self.close(events);
                events.push(UiEvent::HideAndSeek);
            }
            if tile(ui, view.t(T::TicTacToe), width, |p, c| {
                draw::board(p, c, 13.0)
            }) {
                self.go(Page::Board, events);
            }
            if tile(ui, view.t(T::Dance), width, |p, c| draw::dancer(p, c, 13.0)) {
                self.close(events);
                events.push(UiEvent::Together(Together::Dance));
            }
        });
    }

    fn foot(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.horizontal(|ui| {
            let height = 30.0;
            if view.input.connected {
                let name = view.t(T::Settings);
                let width = ui
                    .painter()
                    .layout_no_wrap(name.to_owned(), FontId::proportional(14.0), TEXT)
                    .size()
                    .x;
                let size = vec2(width + 40.0, height);
                let settings = widgets::icon_button(ui, name, Kind::Flat, size, |p, r| {
                    draw::gear(p, pos2(r.left() + 15.0, r.center().y), 7.0, TEXT);
                    let at = pos2(r.left() + 29.0, r.center().y);
                    p.text(
                        at,
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(14.0),
                        TEXT,
                    );
                });
                if settings.clicked() {
                    self.go(Page::Figure, events);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The figure itself asks back.
                let quit = widgets::Button::new(view.t(T::Quit), Kind::Flat).show(ui);
                if quit.clicked() {
                    self.close(events);
                    events.push(UiEvent::QuitRequested);
                }
            });
        });
    }
}

/// How close the two are.
fn friendship(ui: &mut egui::Ui, view: &View<'_>, bond: &Bond) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (heart, _) = ui.allocate_exact_size(vec2(12.0, 16.0), Sense::hover());
            draw::heart(ui.painter(), heart.center(), 6.0, HEART, Stroke::NONE);
            let line = text::together(view.language, &bond.title, bond.days);
            ui.label(egui::RichText::new(line).size(13.0).color(HEART));
        });
        let (bar, _) = ui.allocate_exact_size(vec2(WIDTH, 6.0), Sense::hover());
        let round = CornerRadius::same(3);
        ui.painter()
            .rect_filled(bar, round, egui::Color32::from_white_alpha(26));
        let share = bond.progress.clamp(0.0, 1.0);
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * share, bar.height()));
        ui.painter().rect_filled(filled, round, HEART);
    });
}

/// What it lacks, how it feels and what it would like.
fn inner_life(ui: &mut egui::Ui, view: &View<'_>, inner: &InnerLife) {
    /// Below this it shows (percent).
    const LOW: u8 = 25;
    let needs = inner.needs;
    let bars = [
        (T::Rest, needs.rest),
        (T::Fullness, needs.food),
        (T::Closeness, needs.closeness),
        (T::Fun, needs.play),
        (T::Curiosity, needs.curiosity),
    ];
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        if !inner.feeling.is_empty() {
            widgets::text(ui, &inner.feeling, TEXT, 13.0);
        }
        if let Some(wish) = &inner.wish {
            let words = format!("{}: {wish}", view.t(T::WishesFor));
            widgets::text(ui, &words, WAITING, 13.0);
        }
        ui.horizontal(|ui| {
            let gap = 8.0;
            ui.spacing_mut().item_spacing.x = gap;
            let width = (WIDTH - gap * 4.0) / 5.0;
            for (name, percent) in bars {
                let name = view.t(name);
                let (place, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
                let painter = ui.painter();
                let font = FontId::proportional(SMALL_PX);
                painter.text(place.left_top(), Align2::LEFT_TOP, name, font, DIM);
                let bar = Rect::from_min_max(pos2(place.left(), place.bottom() - 5.0), place.max);
                let round = CornerRadius::same(2);
                painter.rect_filled(bar, round, egui::Color32::from_white_alpha(26));
                let share = f32::from(percent.min(100)) / 100.0;
                let size = vec2(bar.width() * share, bar.height());
                let color = if percent < LOW { WAITING } else { GOOD };
                painter.rect_filled(Rect::from_min_size(bar.min, size), round, color);
                response.widget_info(|| {
                    let label = format!("{name}: {percent} %");
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Meter, true, label)
                });
            }
        });
    });
}

/// A picture with its name below.
fn tile(
    ui: &mut egui::Ui,
    name: &str,
    width: f32,
    picture: impl FnOnce(&egui::Painter, egui::Pos2),
) -> bool {
    let size = vec2(width, 60.0);
    widgets::icon_button(ui, name, Kind::Normal, size, |p, r| {
        picture(p, pos2(r.center().x, r.top() + 22.0));
        let at = pos2(r.center().x, r.bottom() - 11.0);
        let font = FontId::proportional(13.0);
        p.with_clip_rect(draw::square(r.center(), width * 0.5))
            .text(at, Align2::CENTER_CENTER, name, font, TEXT);
    })
    .clicked()
}
