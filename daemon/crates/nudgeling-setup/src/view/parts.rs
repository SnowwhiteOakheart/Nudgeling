//! Controls that only the assistant has.

use eframe::egui::accesskit::Role;
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui,
    WidgetInfo, pos2, vec2,
};
use nudgeling_protocol::UiLanguage;
use nudgeling_stage_ui::style::{
    ACCENT, CARD, CARD_HOVER, CARD_PRESSED, DIM, GOOD, SMALL_PX, TEXT, TEXT_PX,
};
use nudgeling_stage_ui::widgets::{name_and_help, text};

/// One of several cards; true when it is clicked.
pub(super) fn choice(
    ui: &mut Ui,
    title: &str,
    help: &str,
    note: &str,
    badge: Option<&str>,
    is_chosen: bool,
) -> bool {
    let width = ui.available_width();
    let frame = egui::Frame::new()
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 10));
    // Its background depends on the pointer, which needs its place.
    let behind = ui.painter().add(egui::Shape::Noop);
    let rect = frame
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let edge = if is_chosen { ACCENT } else { DIM };
                ui.painter()
                    .circle_stroke(dot.center(), 7.0, Stroke::new(1.6, edge));
                if is_chosen {
                    ui.painter().circle_filled(dot.center(), 4.0, ACCENT);
                }
                ui.add_space(6.0);
                let words = ui.available_width() - 130.0;
                ui.vertical(|ui| {
                    ui.set_width(words);
                    name_and_help(ui, title, help);
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(badge) = badge {
                        text(ui, badge, GOOD, SMALL_PX);
                    }
                    text(ui, note, DIM, SMALL_PX);
                });
            });
        })
        .response
        .rect;
    let response = ui.interact(rect, ui.scope_id().with(("choice", title)), Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        CARD_PRESSED
    } else if response.hovered() {
        CARD_HOVER
    } else {
        CARD
    };
    let edge = if is_chosen {
        Stroke::new(1.5, ACCENT)
    } else {
        Stroke::NONE
    };
    ui.painter().set(
        behind,
        egui::epaint::RectShape::new(rect, CornerRadius::same(10), fill, edge, StrokeKind::Inside),
    );
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_chosen, title));
    response.clicked()
}

/// A figure to click on.
pub(super) fn portrait(
    ui: &mut Ui,
    name: &str,
    picture: Option<&TextureHandle>,
    is_chosen: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(118.0, 156.0), Sense::click());
    let fill = if response.hovered() { CARD_HOVER } else { CARD };
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    let face = Rect::from_min_size(rect.min + vec2(6.0, 4.0), vec2(106.0, 106.0));
    if let Some(picture) = picture {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(picture.id(), face, whole, egui::Color32::WHITE);
    } else {
        let initial: String = name.chars().take(1).collect();
        painter.text(
            face.center(),
            Align2::CENTER_CENTER,
            initial.to_uppercase(),
            FontId::proportional(48.0),
            DIM,
        );
    }
    let label = name.replacen(' ', "\n", 1);
    painter.text(
        pos2(rect.center().x, rect.bottom() - 23.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(TEXT_PX),
        TEXT,
    );
    if is_chosen {
        let edge = Stroke::new(2.0, ACCENT);
        painter.rect_stroke(rect, CornerRadius::same(10), edge, StrokeKind::Inside);
    }
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_chosen, name));
    response.clicked()
}

/// `share` from 0 to 1.
pub(super) fn bar(ui: &mut Ui, share: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let round = CornerRadius::same(5);
    ui.painter().rect_filled(rect, round, CARD_PRESSED);
    let mut filled = rect;
    filled.set_width(rect.width() * share.clamp(0.0, 1.0));
    ui.painter().rect_filled(filled, round, ACCENT);
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, ""));
}

/// `7,1 GB` or `640 MB`, as downloads are counted.
pub(super) fn size(bytes: u64, language: UiLanguage) -> String {
    const MB: u64 = 1_000_000;
    if bytes < 1000 * MB {
        return format!("{} MB", bytes.div_ceil(MB));
    }
    let tenths = bytes / (100 * MB);
    let comma = if language == UiLanguage::De { ',' } else { '.' };
    format!("{}{comma}{} GB", tenths / 10, tenths % 10)
}

/// Roughly how long, from bytes left and bytes per second.
pub(super) fn time_left(left: u64, speed: f64, language: UiLanguage) -> Option<String> {
    #[expect(clippy::cast_precision_loss)]
    let seconds = left as f64 / speed;
    if speed < 1000.0 || !(1.0..360_000.0).contains(&seconds) {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = (seconds / 60.0).ceil() as u32;
    Some(match (language, minutes) {
        (UiLanguage::De, 0..=1) => "noch unter einer Minute".into(),
        (UiLanguage::En, 0..=1) => "less than a minute left".into(),
        (UiLanguage::De, 2..=90) => format!("noch etwa {minutes} Minuten"),
        (UiLanguage::En, 2..=90) => format!("about {minutes} minutes left"),
        (UiLanguage::De, _) => format!("noch etwa {} Stunden", minutes.div_ceil(60)),
        (UiLanguage::En, _) => format!("about {} hours left", minutes.div_ceil(60)),
        (UiLanguage::Zh, 0..=1) => "剩余不到 1 分钟".into(),
        (UiLanguage::Zh, 2..=90) => format!("剩余约 {minutes} 分钟"),
        (UiLanguage::Zh, _) => format!("剩余约 {} 小时", minutes.div_ceil(60)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_times_are_readable() {
        assert_eq!(size(7_121_861_440, UiLanguage::De), "7,1 GB");
        assert_eq!(size(615_309_198, UiLanguage::En), "616 MB");
        assert_eq!(size(1_000_000_000, UiLanguage::En), "1.0 GB");
        assert_eq!(
            time_left(600_000_000, 1e6, UiLanguage::De).as_deref(),
            Some("noch etwa 10 Minuten")
        );
        assert_eq!(
            time_left(5_000_000, 1e6, UiLanguage::En).as_deref(),
            Some("less than a minute left")
        );
        assert_eq!(time_left(5_000_000, 0.0, UiLanguage::De), None);
    }
}
