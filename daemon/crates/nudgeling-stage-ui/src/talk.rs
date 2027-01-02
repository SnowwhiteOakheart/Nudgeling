//! The panel below the ring: the field to write in, how the figure is, and
//! what it is silent or discreet about.

use egui::{
    CornerRadius, FontId, Id, Key, KeyboardShortcut, Modifiers, Rect, Sense, Stroke, StrokeKind,
    Vec2, vec2,
};
use nudgeling_protocol::VoiceState;

use crate::draw;
use crate::menu::{self, View};
use crate::model::{Settings, UiEvent, Voice};
use crate::sources;
use crate::style::{ACCENT, BAD, CARD, DIM, EDGE, GOOD, HEART, SMALL_PX, WAITING};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

/// Width of the content.
pub(crate) const WIDTH: f32 = 316.0;
/// Corners of the text field.
const FIELD_ROUND: CornerRadius = CornerRadius::same(12);
/// Most the text takes before it scrolls.
const FIELD_HEIGHT: f32 = 160.0;

#[derive(Debug, Default)]
pub(crate) struct Talk {
    /// Stays if the ring closes before it was sent.
    typed: String,
    wants_focus: bool,
    /// So much higher than with a single line the field is.
    pub(crate) extra: f32,
}

fn field_id() -> Id {
    Id::unique("nudgeling-chat")
}

impl Talk {
    /// The next thing typed goes here.
    pub(crate) const fn focus(&mut self) {
        self.wants_focus = true;
    }

    /// The user writes, so the keys belong to the field.
    pub(crate) fn is_writing(&self, ctx: &egui::Context) -> bool {
        !self.typed.trim().is_empty() && ctx.memory(|m| m.has_focus(field_id()))
    }

    /// Draws all of it; what is to be sent.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) -> Option<String> {
        ui.spacing_mut().item_spacing.y = 8.0;
        let connected = view.input.connected;
        let sent = if connected {
            self.field(ui, view, events)
        } else {
            None
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            status(ui, view);
            if connected {
                closeness(ui, view);
            }
        });
        if connected && let Some(inner) = &view.input.inner {
            menu::needs(ui, view, inner.needs);
        }
        if connected && let Some(sources) = view.input.sources.clone() {
            let height = sources.height(ui.ctx(), view.language, WIDTH);
            let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
            let clicked = sources.show(ui, rect, view.language, sources::IN_PANEL, true);
            if let Some(page) = clicked {
                events.push(UiEvent::SourceWanted(page.clone()));
                events.push(UiEvent::RingUsed);
            }
        }
        if connected {
            menu::modes(ui, view, events);
        }
        sent
    }

    /// Grows with the text. Enter sends, Shift+Enter starts a new line.
    fn field(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) -> Option<String> {
        let id = field_id();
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
                    .max_height(FIELD_HEIGHT.min(view.input.screen.height() * 0.3))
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
        let line = ui.fonts_mut(|f| f.row_height(&FontId::proportional(15.0)));
        self.extra = (rect.height() - 26.0 - line).max(0.0);
        let (width, color) = if focused { (1.5, ACCENT) } else { (1.0, EDGE) };
        let edge = Stroke::new(width, color);
        ui.painter()
            .rect_stroke(rect, FIELD_ROUND, edge, StrokeKind::Inside);
        let edit = field.inner;
        if std::mem::take(&mut self.wants_focus) {
            edit.request_focus();
        }
        if edit.changed() {
            events.push(UiEvent::RingUsed);
        }
        // In the corner, level with the last line.
        let corner = Rect::from_min_size(rect.max - send - Vec2::splat(6.0), send);
        let is_empty = self.typed.trim().is_empty();
        let kind = if is_empty { Kind::Inner } else { Kind::Accent };
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(corner));
        submit |= widgets::icon_button(&mut place, view.t(T::Send), kind, send, |p, r| {
            draw::send(p, r.center(), 7.0);
        })
        .clicked();
        (submit && !is_empty).then(|| std::mem::take(&mut self.typed))
    }
}

/// Short text and color of the state of the voice.
fn describe_voice(
    connected: bool,
    voice: Option<Voice>,
    settings: &Settings,
) -> (T, egui::Color32) {
    if !connected {
        return (T::NoConnection, BAD);
    }
    match voice.map(|v| (v.state, v.can_listen)) {
        Some((VoiceState::Loading, _)) => (T::WakingUp, WAITING),
        Some((VoiceState::Resting, _)) => (T::Resting, DIM),
        Some((VoiceState::Failed, _)) => (T::VoiceMissing, BAD),
        Some((VoiceState::Ready, listens)) => {
            let text = if voice.is_some_and(|v| !v.thinks) {
                T::FixedPhrases
            } else if !listens || !settings.microphone {
                T::Ready
            } else if settings.needs_name {
                T::ListensForName
            } else {
                T::Listening
            };
            (text, GOOD)
        }
        Some((VoiceState::Off, _)) | None => (T::VoiceOff, DIM),
    }
}

/// A line of small text that is cut where the panel ends.
fn line(ui: &mut egui::Ui, words: &str, color: egui::Color32) {
    let words = egui::RichText::new(words).size(SMALL_PX).color(color);
    ui.add(egui::Label::new(words).truncate());
}

/// A low line with a sign at its start.
fn row(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    ui.spacing_mut().interact_size.y = 18.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        content(ui);
    });
}

fn status(ui: &mut egui::Ui, view: &View<'_>) {
    let (state, color) = describe_voice(view.input.connected, view.input.voice, &view.settings);
    let mut words = view.t(state).to_owned();
    if view.input.connected
        && let Some(mood) = view.input.mood
    {
        words = format!("{words} · {}", view.t(text::mood(mood)));
    }
    row(ui, |ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        line(ui, &words, DIM);
    });
}

/// How close the two are and what it would like.
fn closeness(ui: &mut egui::Ui, view: &View<'_>) {
    let bond = view.input.bond.as_ref();
    let wish = view.input.inner.as_ref().and_then(|i| i.wish.as_ref());
    if bond.is_none() && wish.is_none() {
        return;
    }
    row(ui, |ui| {
        let (heart, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
        draw::heart(ui.painter(), heart.center(), 5.5, HEART, Stroke::NONE);
        if let Some(bond) = bond {
            line(ui, &text::capitalized(&bond.title), HEART);
        }
        if bond.is_some() && wish.is_some() {
            line(ui, "·", DIM);
        }
        if let Some(wish) = wish {
            line(ui, &format!("{}: {wish}", view.t(T::WishesFor)), WAITING);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_states() {
        let settings = Settings {
            microphone: true,
            needs_name: true,
            ..Settings::default()
        };
        let ready = Some(Voice {
            state: VoiceState::Ready,
            can_listen: true,
            thinks: true,
            problem: None,
        });
        assert_eq!(describe_voice(true, ready, &settings).0, T::ListensForName);
        let without = ready.map(|v| Voice { thinks: false, ..v });
        assert_eq!(describe_voice(true, without, &settings).0, T::FixedPhrases);
        assert_eq!(describe_voice(false, ready, &settings).0, T::NoConnection);
        assert_eq!(describe_voice(true, None, &settings).0, T::VoiceOff);
    }
}
