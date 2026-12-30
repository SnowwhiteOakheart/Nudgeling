//! What to do with something the user dropped onto the figure: a few buttons
//! beside it.

use egui::{Area, Context, CornerRadius, Id, Order, Rect, Stroke, vec2};
use nudgeling_protocol::{DropUse, UiLanguage};

use crate::menu;
use crate::model::{UiEvent, UiInput};
use crate::style::{BACK, DIM, EDGE, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Width of the panel without its frame.
const WIDTH: f32 = 220.0;
/// Longer names are shortened.
const NAME_CHARS: usize = 60;

#[derive(Debug, Default)]
pub(crate) struct DropOffer {
    /// The panel as it is on screen.
    pub rect: Option<Rect>,
}

impl DropOffer {
    /// Draws the panel if something waits for an answer.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        input: &UiInput,
        language: UiLanguage,
        events: &mut Vec<UiEvent>,
    ) {
        let Some(view) = &input.dropped else {
            self.rect = None;
            return;
        };
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            events.push(UiEvent::DropUsed(DropUse::Nothing));
        }
        // Its height is only known once it was drawn.
        let size = self.rect.map_or(vec2(WIDTH + 24.0, 220.0), |r| r.size());
        let at = menu::place(size, input.body, input.area);
        let shown = Area::new(Id::unique("nudgeling-dropped"))
            .order(Order::Middle)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(BACK)
                    .stroke(Stroke::new(1.0, EDGE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(12, 12))
                    .shadow(widgets::shadow())
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        widgets::text(ui, T::DropQuestion.get(language), TEXT, TEXT_PX);
                        let name = shortened(&view.name);
                        widgets::text(ui, &name, DIM, SMALL_PX);
                        for (words, how, kind) in [
                            (T::DropRead, DropUse::Read, Kind::Inner),
                            (T::DropNote, DropUse::Note, Kind::Inner),
                            (T::DropTasks, DropUse::Task, Kind::Inner),
                            (T::DropLook, DropUse::Look, Kind::Inner),
                            (T::DropNothing, DropUse::Nothing, Kind::Normal),
                        ] {
                            let is_missing = how == DropUse::Look && !view.can_look
                                || how == DropUse::Read && !view.can_read;
                            if is_missing {
                                continue;
                            }
                            let button = widgets::Button::new(words.get(language), kind);
                            if button.sized(ui, vec2(WIDTH, 32.0)).clicked() {
                                events.push(UiEvent::DropUsed(how));
                            }
                        }
                    });
            });
        let mut rect = shown.response.rect;
        // Placed with the size of the last frame, see `Menu::show`.
        let shift = menu::place(rect.size(), input.body, input.area) - rect.min;
        if shift != egui::Vec2::ZERO {
            let transform = egui::emath::TSTransform::from_translation(shift);
            ctx.transform_layer_shapes(shown.response.layer_id, transform);
            rect = rect.translate(shift);
            ctx.request_repaint();
        }
        if self.rect.is_none_or(|before| before.size() != rect.size()) {
            ctx.request_repaint();
        }
        self.rect = Some(rect);
    }
}

/// A long name without its middle: the end tells what kind of file it is.
fn shortened(name: &str) -> String {
    const END: usize = 12;
    let count = name.chars().count();
    if count <= NAME_CHARS {
        return name.to_owned();
    }
    let first: String = name.chars().take(NAME_CHARS - END - 1).collect();
    let last: String = name.chars().skip(count - END).collect();
    format!("{first}…{last}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_keeps_its_ending() {
        assert_eq!(shortened("Rede.txt"), "Rede.txt");
        let short = shortened(&format!("{}.docx", "ä".repeat(90)));
        assert_eq!(short.chars().count(), NAME_CHARS);
        assert!(short.ends_with("ä.docx") && short.contains('…'));
    }
}
