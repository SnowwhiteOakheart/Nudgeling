//! The four answers beside the figure while it plays charades.

use egui::{Area, Context, CornerRadius, Id, Order, Rect, Stroke, vec2};
use nudgeling_protocol::{CharadesPick, UiLanguage};

use crate::menu;
use crate::model::{UiEvent, UiInput};
use crate::style::{BACK, DIM, EDGE, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Width of the panel without its frame.
const WIDTH: f32 = 220.0;

#[derive(Debug, Default)]
pub(crate) struct Answers {
    /// The panel as it is on screen.
    pub rect: Option<Rect>,
}

impl Answers {
    /// Draws the panel if a round is going on and nothing else is in its way.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        input: &UiInput,
        language: UiLanguage,
        events: &mut Vec<UiEvent>,
    ) {
        let Some(view) = &input.charades else {
            self.rect = None;
            return;
        };
        // Its height is only known once it was drawn.
        let size = self.rect.map_or(vec2(WIDTH + 24.0, 250.0), |r| r.size());
        let at = menu::place(size, input.body, input.area);
        let shown = Area::new(Id::unique("nudgeling-charades"))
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
                        widgets::text(ui, T::Charades.get(language), TEXT, TEXT_PX);
                        let count = T::CharadesCount
                            .get(language)
                            .replace("{round}", &view.round.to_string())
                            .replace("{rounds}", &view.rounds.to_string())
                            .replace("{score}", &view.score.to_string());
                        widgets::text(ui, &count, DIM, SMALL_PX);
                        for (index, choice) in (0..).zip(&view.choices) {
                            let is_wrong = view.wrong.contains(&index);
                            let button = widgets::Button::new(choice, Kind::Inner);
                            let pressed = ui
                                .add_enabled_ui(!is_wrong, |ui| {
                                    button.sized(ui, vec2(WIDTH, 32.0)).clicked()
                                })
                                .inner;
                            if pressed {
                                events.push(UiEvent::Charades(CharadesPick::Choice { index }));
                            }
                        }
                        ui.horizontal(|ui| {
                            let half = vec2((WIDTH - ui.spacing().item_spacing.x) / 2.0, 28.0);
                            for (name, pick) in [
                                (T::CharadesHint, CharadesPick::Hint),
                                (T::CharadesStop, CharadesPick::Stop),
                            ] {
                                let button = widgets::Button::new(name.get(language), Kind::Normal)
                                    .text_size(SMALL_PX + 1.0);
                                if button.sized(ui, half).clicked() {
                                    events.push(UiEvent::Charades(pick));
                                }
                            }
                        });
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
