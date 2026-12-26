//! The page about the program: what it is, its version and what is new.

use egui::{
    Align2, Color32, ColorImage, CornerRadius, FontId, Rect, Role, Sense, TextureHandle,
    TextureOptions, WidgetInfo, pos2, vec2,
};

use super::{Menu, View};
use crate::changes::{self, Sort, Version};
use crate::draw;
use crate::style::{self, ACCENT, BAD, CARD_HOVER, DIM, GOOD, HEART, SMALL_PX, TEXT, WAITING};
use crate::text::T;
use crate::widgets;

const ICON: &[u8] = include_bytes!("../../../../assets/nudgeling.png");
/// Side of the icon in points, and of its texture for large screens.
const ICON_SIDE: f32 = 84.0;
const ICON_PX: u32 = 252;

/// What the page remembers.
#[derive(Default)]
pub(super) struct About {
    icon: Option<TextureHandle>,
    /// Which version is unfolded, counted from the newest; `None`: none.
    unfolded: Option<usize>,
}

impl std::fmt::Debug for About {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("About")
            .field("unfolded", &self.unfolded)
            .finish_non_exhaustive()
    }
}

impl About {
    /// The page opens with the newest version unfolded.
    pub(super) fn starts(&mut self) {
        self.unfolded = Some(0);
    }

    pub(super) fn icon(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        if self.icon.is_none() {
            let picture = image::load_from_memory(ICON).ok()?;
            let filter = image::imageops::FilterType::Triangle;
            let picture = picture.resize_exact(ICON_PX, ICON_PX, filter).to_rgba8();
            let side = ICON_PX as usize;
            let picture = ColorImage::from_rgba_unmultiplied([side; 2], picture.as_raw());
            self.icon = Some(ctx.load_texture("about", picture, TextureOptions::LINEAR));
        }
        self.icon.as_ref()
    }
}

const fn color(sort: Sort) -> Color32 {
    match sort {
        Sort::Added => GOOD,
        Sort::Changed => ACCENT,
        Sort::Removed => BAD,
        Sort::Fixed => WAITING,
        Sort::Security => HEART,
    }
}

impl Menu {
    pub(super) fn about(&mut self, ui: &mut egui::Ui, view: &View<'_>) {
        self.banner(ui, view);
        ui.add_space(6.0);
        widgets::text(ui, view.t(T::WhatIsNew), DIM, SMALL_PX);
        for (index, version) in changes::versions(view.language).iter().enumerate() {
            let is_open = self.about.unfolded == Some(index);
            if version_card(ui, view, version, is_open) {
                self.about.unfolded = (!is_open).then_some(index);
            }
        }
        ui.add_space(6.0);
        widgets::text(ui, view.t(T::AboutLicence), DIM, SMALL_PX);
    }

    /// Icon, name, version and what it is.
    fn banner(&mut self, ui: &mut egui::Ui, view: &View<'_>) {
        widgets::card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(vec2(ICON_SIDE, ICON_SIDE), Sense::hover());
                // A soft light behind it.
                for ring in 0..6_u8 {
                    let radius = ICON_SIDE * (0.36 + 0.05 * f32::from(ring));
                    let light = ACCENT.gamma_multiply(0.045);
                    ui.painter().circle_filled(rect.center(), radius, light);
                }
                if let Some(icon) = self.about.icon(ui.ctx()) {
                    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(icon.id(), rect, whole, Color32::WHITE);
                }
                let mut font = style::title_font(ui.ctx());
                font.size = 22.0;
                ui.label(egui::RichText::new("Nudgeling").font(font));
                pill(ui, &format!("Version {}", view.input.version));
                widgets::text(ui, view.t(T::AboutText), TEXT, 13.0);
                widgets::text(ui, "© 2026 Snowwhite Oakheart", DIM, SMALL_PX);
                ui.add_space(4.0);
            });
        });
    }
}

/// Words in a colored capsule.
fn pill(ui: &mut egui::Ui, words: &str) {
    let font = FontId::proportional(SMALL_PX);
    let words = ui.painter().layout_no_wrap(words.to_owned(), font, TEXT);
    let size = words.size() + vec2(20.0, 8.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let label = words.text().to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
    let fill = ACCENT.gamma_multiply(0.45);
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    ui.painter()
        .galley(rect.center() - words.size() / 2.0, words, TEXT);
}

/// A version that unfolds; `true` if it was clicked.
fn version_card(ui: &mut egui::Ui, view: &View<'_>, version: &Version, is_open: bool) -> bool {
    let name = version.number.unwrap_or(view.t(T::NotReleased));
    let day = version.day(view.language).unwrap_or_default();
    let (_, clicked) = widgets::card(ui, |ui| {
        let size = vec2(ui.available_width(), 24.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, true, is_open, format!("{name} {day}"))
        });
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect.expand(5.0), CornerRadius::same(7), CARD_HOVER);
        }
        let font = style::title_font(ui.ctx());
        let left = painter.text(rect.left_center(), Align2::LEFT_CENTER, name, font, TEXT);
        if version.number == Some(view.input.version.as_str()) {
            let at = pos2(left.right() + 8.0, rect.center().y);
            let small = FontId::proportional(SMALL_PX);
            painter.text(
                at,
                Align2::LEFT_CENTER,
                view.t(T::ThisVersion),
                small,
                ACCENT,
            );
        }
        let end = pos2(rect.right() - 6.0, rect.center().y);
        let direction = if is_open { -1.0 } else { 1.0 };
        draw::fold(painter, end, 4.0, direction, egui::Stroke::new(1.6, DIM));
        let at = pos2(end.x - 14.0, end.y);
        let small = FontId::proportional(SMALL_PX);
        painter.text(at, Align2::RIGHT_CENTER, day, small, DIM);
        if is_open {
            entries(ui, view, version);
        }
        response.clicked()
    });
    clicked
}

fn entries(ui: &mut egui::Ui, view: &View<'_>, version: &Version) {
    let mut last = None;
    for (sort, words) in &version.changes {
        if last != Some(*sort) {
            last = Some(*sort);
            ui.add_space(4.0);
            widgets::text(ui, view.t(sort.title()), color(*sort), SMALL_PX);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (dot, _) = ui.allocate_exact_size(vec2(6.0, 17.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 2.5, color(*sort));
            ui.vertical(|ui| widgets::text(ui, words, TEXT, 13.0));
        });
    }
}
