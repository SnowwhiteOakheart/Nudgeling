//! The side of the settings: the figure, the search and the six areas.

use egui::{Align2, Color32, CornerRadius, FontId, Id, Painter, Pos2, Rect, Shape, Stroke, vec2};

use super::{Menu, Page, View};
use crate::draw;
use crate::model::UiEvent;
use crate::style::{ACCENT_HOVER, BACK, CARD, DIM, HEART, RADIUS, SMALL_PX, TEXT};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Side of the picture of the figure.
const FACE: f32 = 58.0;
/// Below this height the picture has no room.
const FACE_NEEDS: f32 = 460.0;
/// Below this one the groups of the open area have none.
const GROUPS_NEED: f32 = 600.0;
/// A heading this close below the upper edge counts as being there.
const NEAR_TOP: f32 = 60.0;
const SEARCH_CHARS: usize = 40;

/// What is searched for, and the group whose settings come next.
#[derive(Debug, Default)]
pub(super) struct Search {
    words: String,
    group: Option<(Page, T)>,
    /// Its heading stands there already.
    has_heading: bool,
    found: bool,
    /// Turn to this group as soon as its heading is drawn.
    goes_to: Option<T>,
    /// The group the user chose at the side, until they scroll on.
    chosen: Option<T>,
    /// Upper edge of the page on the screen, and the last group whose heading
    /// went by there.
    pub(super) top: f32,
    pub(super) group_above: Option<T>,
}

impl Search {
    pub(super) fn is_on(&self) -> bool {
        !self.words.trim().is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.words.clear();
    }

    /// Another page is open.
    pub(super) fn leaves_group(&mut self) {
        self.goes_to = None;
        self.chosen = None;
        self.group_above = None;
    }

    pub(super) fn starts(&mut self) {
        self.found = false;
    }

    pub(super) fn has_found(&self) -> bool {
        self.found
    }

    /// The settings that follow belong to this.
    pub(super) fn group(&mut self, area: Page, name: T) {
        self.group = Some((area, name));
        self.has_heading = false;
    }

    /// Whether a setting with these words is shown. The first one of a group
    /// brings its heading.
    pub(super) fn wants(&mut self, ui: &mut egui::Ui, view: &View<'_>, words: &[&str]) -> bool {
        let group = self.group.map(|(_, name)| view.t(name));
        let area = self.group.map(|(area, _)| area.title(view.language));
        let all = words.iter().copied().chain(group).chain(area);
        if self.is_on() && !matches(&self.words, all) {
            return false;
        }
        self.found = true;
        if !std::mem::replace(&mut self.has_heading, true)
            && let Some((area, name)) = self.group
        {
            let name = view.t(name);
            let name = if self.is_on() {
                format!("{} · {name}", area.title(view.language))
            } else {
                name.to_owned()
            };
            ui.add_space(4.0);
            let top = ui.cursor().min;
            widgets::text(ui, &name, ACCENT_HOVER, SMALL_PX + 0.5);
            let group = self.group.map(|(_, name)| name);
            if self.goes_to.is_some() && self.goes_to == group {
                self.goes_to = None;
                let heading = Rect::from_min_size(top, vec2(1.0, 1.0));
                ui.scroll_to_rect(heading, Some(egui::Align::TOP));
            }
            if top.y < self.top + NEAR_TOP {
                self.group_above = group;
            }
        }
        true
    }
}

/// Every word that was typed is somewhere in it.
fn matches<'a>(typed: &str, words: impl Iterator<Item = &'a str>) -> bool {
    let all = words.collect::<Vec<_>>().join("\n").to_lowercase();
    let typed = typed.to_lowercase();
    typed.split_whitespace().all(|word| all.contains(word))
}

impl Menu {
    pub(super) fn side(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.spacing_mut().item_spacing.y = 2.0;
        if view.input.screen.height() >= FACE_NEEDS {
            self.face(ui, view);
            ui.add_space(8.0);
        }
        self.search_field(ui, view, events);
        ui.add_space(8.0);
        let open = self.page.area().filter(|_| !self.search.is_on());
        for page in Page::AREAS {
            let name = page.title(view.language);
            let entry = widgets::entry(ui, name, open == Some(page), |p, at| sign(p, at, page));
            if entry.clicked() {
                self.go(page, events);
            }
            if open == Some(page) && view.input.screen.height() >= GROUPS_NEED {
                self.groups(ui, view, page, events);
            }
        }
    }

    /// What the open area holds: a click turns to it.
    fn groups(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        area: Page,
        events: &mut Vec<UiEvent>,
    ) {
        let scrolls =
            ui.input(|i| i.smooth_scroll_delta().y != 0.0 || i.pointer.is_decidedly_dragging());
        if scrolls {
            self.search.chosen = None;
        }
        // On a page of its own none of them is open.
        let now = (self.search.chosen.or(self.search.group_above)).filter(|_| self.page == area);
        for &group in area.groups() {
            if widgets::sub_entry(ui, view.t(group), now == Some(group)).clicked() {
                if self.page != area {
                    self.go(area, events);
                }
                self.search.goes_to = Some(group);
                self.search.chosen = Some(group);
                ui.ctx().request_repaint();
            }
        }
        ui.add_space(4.0);
    }

    /// The figure as it looks now, with its name.
    fn face(&mut self, ui: &mut egui::Ui, view: &View<'_>) {
        let input = view.input;
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, FACE + 22.0), egui::Sense::hover());
        let round =
            Rect::from_center_size(rect.center_top() + vec2(0.0, FACE / 2.0), vec2(FACE, FACE));
        let picture = input
            .face
            .or_else(|| self.about.icon(ui.ctx()).map(|icon| icon.id()));
        let painter = ui.painter();
        painter.circle_filled(round.center(), FACE / 2.0, CARD);
        if let Some(picture) = picture {
            let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let radius = CornerRadius::same((FACE / 2.0) as u8);
            let shape = egui::epaint::RectShape::filled(round, radius, Color32::WHITE);
            painter.add(shape.with_texture(picture, all));
        }
        painter.circle_stroke(round.center(), FACE / 2.0, Stroke::new(1.5, ACCENT_HOVER));
        let name = match &input.chosen_name {
            Some(name) => name,
            None if input.own_name.is_empty() => view.t(T::Figure),
            None => &input.own_name,
        };
        let mut words = egui::text::LayoutJob::simple_singleline(
            name.to_owned(),
            FontId::proportional(SMALL_PX + 1.0),
            TEXT,
        );
        words.wrap = egui::text::TextWrapping::truncate_at_width(width);
        let words = painter.layout_job(words);
        let at = Align2::CENTER_BOTTOM.anchor_size(rect.center_bottom(), words.size());
        painter.galley(at.min, words, TEXT);
    }

    fn search_field(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let hint = view.t(T::SearchSetting);
        let was_on = self.search.is_on();
        let shown = egui::Frame::new()
            .fill(BACK)
            .corner_radius(RADIUS)
            .inner_margin(egui::Margin::symmetric(9, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (glass, _) = ui.allocate_exact_size(vec2(12.0, 16.0), egui::Sense::hover());
                    let c = glass.center() - vec2(1.0, 1.5);
                    let pen = Stroke::new(1.5, DIM);
                    ui.painter().circle_stroke(c, 4.2, pen);
                    ui.painter()
                        .line_segment([c + vec2(3.0, 3.0), c + vec2(6.5, 6.5)], pen);
                    let clear = vec2(18.0, 18.0);
                    let room = if was_on { clear.x + 6.0 } else { 0.0 };
                    let width = ui.available_width() - room;
                    let line = ui.add(
                        egui::TextEdit::singleline(&mut self.search.words)
                            .id(Id::unique("nudgeling-search-settings"))
                            .frame(egui::Frame::NONE)
                            .char_limit(SEARCH_CHARS)
                            .desired_width(width)
                            .hint_text(egui::RichText::new(hint).color(DIM)),
                    );
                    let is_cleared = was_on && {
                        let name = view.t(T::ClearSearch);
                        let cross = widgets::icon_button(ui, name, Kind::Flat, clear, |p, r| {
                            let (c, pen) = (r.center(), Stroke::new(1.5, DIM));
                            p.line_segment([c - vec2(3.5, 3.5), c + vec2(3.5, 3.5)], pen);
                            p.line_segment([c - vec2(3.5, -3.5), c + vec2(3.5, -3.5)], pen);
                        });
                        cross.clicked()
                    };
                    (line, is_cleared)
                })
                .inner
            });
        let (line, is_cleared) = shown.inner;
        widgets::focus_ring(ui, shown.response.rect, &line);
        if is_cleared {
            self.search.clear();
            line.request_focus();
        }
        ui.ctx().accesskit_node_builder(line.id, |node| {
            node.set_role(egui::accesskit::Role::SearchInput);
            node.set_label(hint);
        });
        if line.changed() || is_cleared {
            self.used = Some(view.now);
            self.fresh_page = true;
            self.sure = None;
            if self.search.is_on() && !was_on {
                // The devices are found by their names.
                events.push(UiEvent::AudioDevicesRequested);
            }
        }
    }
}

fn sign(p: &Painter, c: Pos2, page: Page) {
    let at = |x: f32, y: f32| Pos2::new(c.x + x, c.y + y);
    let pen = Stroke::new(1.6, TEXT);
    let line = |points: &[(f32, f32)], stroke: Stroke| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(Shape::line(points, stroke));
    };
    // Part of a circle, in degrees.
    let arc = |middle: Pos2, r: f32, from: f32, to: f32| {
        let point = |i: i32| {
            let angle = (from + (to - from) * i as f32 / 12.0).to_radians();
            middle + r * egui::Vec2::angled(angle)
        };
        p.add(Shape::line((0..=12).map(point).collect(), pen));
    };
    match page {
        Page::Figure => {
            p.circle_stroke(at(0.0, -3.5), 3.4, pen);
            arc(at(0.0, 7.5), 6.0, 180.0, 360.0);
        }
        Page::Behaviour => draw::heart(p, at(0.0, 0.0), 7.0, HEART, Stroke::NONE),
        Page::Daily => {
            p.circle_stroke(c, 7.0, pen);
            line(&[(0.0, -4.0), (0.0, 0.0), (3.0, 1.5)], pen);
        }
        Page::Voice => {
            line(
                &[
                    (-7.0, -2.5),
                    (-4.0, -2.5),
                    (0.0, -6.0),
                    (0.0, 6.0),
                    (-4.0, 2.5),
                    (-7.0, 2.5),
                    (-7.0, -2.5),
                ],
                pen,
            );
            arc(at(0.5, 0.0), 3.5, -45.0, 45.0);
            arc(at(0.5, 0.0), 6.8, -45.0, 45.0);
        }
        // A lock.
        Page::Privacy => {
            let body = Rect::from_center_size(at(0.0, 3.0), vec2(12.0, 8.5));
            p.rect_stroke(body, 2.0, pen, egui::StrokeKind::Middle);
            arc(at(0.0, -1.5), 3.8, 180.0, 360.0);
            p.circle_filled(at(0.0, 3.0), 1.4, TEXT);
        }
        _ => draw::gear(p, c, 7.0, TEXT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_all_words_in_any_order_and_case() {
        let words = || ["Fenster anstupsen", "Schiebt ein Fenster."].into_iter();
        assert!(matches("fenster", words()));
        assert!(matches(" SCHIEBT  anst ", words()));
        assert!(!matches("fenster musik", words()));
    }
}
