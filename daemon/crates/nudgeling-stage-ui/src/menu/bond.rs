//! How close the two are and what the figure lacks, on top of the album.

use egui::{CornerRadius, FontId, Rect, Sense, Stroke, Vec2, pos2, vec2};
use nudgeling_protocol::NeedBars;

use super::View;
use crate::draw;
use crate::model::{Bond, InnerLife};
use crate::style::{DIM, GOOD, HEART, SMALL_PX, TEXT, WAITING};
use crate::text::{self, T};
use crate::widgets;

/// Below this it shows that it lacks something (percent).
pub(crate) const LOW: u8 = 25;

/// How close the two are.
pub(super) fn friendship(ui: &mut egui::Ui, view: &View<'_>, bond: &Bond) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (heart, _) = ui.allocate_exact_size(vec2(12.0, 16.0), Sense::hover());
            draw::heart(ui.painter(), heart.center(), 6.0, HEART, Stroke::NONE);
            let line = text::together(view.language, &bond.title, bond.days);
            ui.label(egui::RichText::new(line).size(13.0).color(HEART));
        });
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        let round = CornerRadius::same(3);
        ui.painter()
            .rect_filled(bar, round, egui::Color32::from_white_alpha(26));
        let share = bond.progress.clamp(0.0, 1.0);
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * share, bar.height()));
        ui.painter().rect_filled(filled, round, HEART);
    });
}

/// What it lacks, how it feels and what it would like.
pub(super) fn inner_life(ui: &mut egui::Ui, view: &View<'_>, inner: &InnerLife) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        if !inner.feeling.is_empty() {
            widgets::text(ui, &inner.feeling, TEXT, 13.0);
        }
        if let Some(wish) = &inner.wish {
            let words = format!("{}: {wish}", view.t(T::WishesFor));
            widgets::text(ui, &words, WAITING, 13.0);
        }
        needs(ui, view, inner.needs);
    });
}

/// A small bar for each of its needs, in one line.
pub(crate) fn needs(ui: &mut egui::Ui, view: &View<'_>, needs: NeedBars) {
    let bars = [
        (T::Rest, T::RestNeed, needs.rest),
        (T::Hunger, T::HungerNeed, needs.food),
        (T::Closeness, T::ClosenessNeed, needs.closeness),
        (T::Fun, T::FunNeed, needs.play),
        (T::Curiosity, T::CuriosityNeed, needs.curiosity),
    ];
    ui.horizontal(|ui| {
        let gap = 8.0;
        ui.spacing_mut().item_spacing.x = gap;
        let width = (ui.available_width() - gap * 4.0) / 5.0;
        for (name, help, percent) in bars {
            let name = view.t(name);
            let (place, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
            let painter = ui.painter();
            let font = FontId::proportional(SMALL_PX);
            let mut words = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, DIM);
            words.wrap = egui::text::TextWrapping::truncate_at_width(width);
            painter.galley(place.left_top(), painter.layout_job(words), DIM);
            let bar = Rect::from_min_max(pos2(place.left(), place.bottom() - 5.0), place.max);
            let round = CornerRadius::same(2);
            painter.rect_filled(bar, round, egui::Color32::from_white_alpha(26));
            let share = f32::from(percent.min(100)) / 100.0;
            let size = vec2(bar.width() * share, bar.height());
            let color = if percent < LOW { WAITING } else { GOOD };
            painter.rect_filled(Rect::from_min_size(bar.min, size), round, color);
            let label = format!("{name}: {percent} %");
            let response = response.on_hover_text(format!("{label}\n{}", view.t(help)));
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Meter, true, &label)
            });
        }
    });
}
