//! Speech bubble next to the figure's head. Shows one text for a while and
//! follows the figure; a click closes it. Can also ask a yes/no question.

use std::time::Duration;

use egui::{
    Area, Context, CornerRadius, FontId, Id, Order, Painter, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2, pos2, vec2,
};
use nudgeling_protocol::UiLanguage;

use crate::model::{UiEvent, UiInput};
use crate::notes::{self, Look, Stage};
use crate::sources;
use crate::style::{INK, PAPER};
use crate::text::T;
use crate::widgets::{self, Kind};

const GAP: f32 = 10.0;
const TEXT_WIDTH: f32 = 270.0;
const TEXT_SIZE: f32 = 15.0;
const PADDING: Vec2 = vec2(14.0, 10.0);
const BUTTON: Vec2 = vec2(82.0, 34.0);
/// Width of the row of them.
const BUTTONS: f32 = 2.0 * BUTTON.x + 6.0;
const ROW_GAP: f32 = 10.0;
const FADE_S: f64 = 0.2;
/// Buttons only work after this time, so that a click meant for the window
/// below does not hit a bubble that just popped up.
const GUARD_S: f64 = 0.7;

/// Something the figure wants permission for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// Sent back with the answer.
    pub id: u64,
    /// What it wants to do.
    pub text: String,
    /// Void after this time.
    pub timeout: Duration,
    /// With a third button: yes, until the program ends.
    pub offers_session: bool,
}

#[derive(Debug)]
struct Shown {
    text: String,
    duration: f64,
    question: Option<u64>,
    offers_session: bool,
    /// Escape was pressed.
    is_refused: bool,
    look: Look,
    /// What it searched for stands below, for so long.
    sources: Option<Sourced>,
    /// Time of the first frame it was on screen.
    since: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
struct Sourced {
    duration: f64,
    /// Time of the first frame with them.
    since: Option<f64>,
}

#[derive(Debug, Default)]
pub(crate) struct Bubble {
    shown: Option<Shown>,
    pub(crate) rect: Option<Rect>,
    pub(crate) moving: bool,
}

/// Top-left corner for a bubble of `size`: above `anchor`, else beside the
/// body; always inside `area`.
#[must_use]
pub fn place(size: Vec2, anchor: Pos2, body: Rect, area: Rect) -> Pos2 {
    let mut at = pos2(anchor.x - size.x * 0.5, anchor.y - size.y - GAP);
    if at.y < area.top() {
        at = pos2(body.right() + GAP, body.top());
        if at.x + size.x > area.right() {
            at.x = body.left() - size.x - GAP;
        }
    }
    let max = (area.max - size).max(area.min);
    at.clamp(area.min, max)
}

fn paint(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same(16);
    painter.add(widgets::shadow().as_shape(rect, radius));
    painter.rect_filled(rect, radius, PAPER);
    let edge = Stroke::new(1.0, INK.gamma_multiply(0.25));
    painter.rect_stroke(rect, radius, edge, StrokeKind::Inside);
}

impl Bubble {
    pub(crate) fn show_text(&mut self, text: &str, duration: Duration, look: Look) {
        if self.asking() {
            return;
        }
        self.shown = (!text.trim().is_empty() && !duration.is_zero()).then(|| Shown {
            text: text.to_owned(),
            duration: duration.as_secs_f64() + look.intro(),
            look,
            question: None,
            offers_session: false,
            is_refused: false,
            sources: None,
            since: None,
        });
        self.rect = None;
    }

    /// Below the text that is shown, or alone.
    pub(crate) fn show_sources(&mut self, duration: Duration) {
        if self.asking() || duration.is_zero() {
            return;
        }
        let duration = duration.as_secs_f64();
        let shown = self.shown.get_or_insert_with(|| Shown {
            text: String::new(),
            duration,
            question: None,
            offers_session: false,
            is_refused: false,
            look: Look::Bubble,
            sources: None,
            since: None,
        });
        shown.sources = Some(Sourced {
            duration,
            since: None,
        });
    }

    pub(crate) fn ask(&mut self, question: Question) {
        self.close_any_question();
        self.show_text(&question.text, question.timeout, Look::Bubble);
        if let Some(shown) = &mut self.shown {
            shown.question = Some(question.id);
            shown.offers_session = question.offers_session;
        }
    }

    pub(crate) fn asking(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| s.question.is_some())
    }

    pub(crate) fn close_question(&mut self, id: u64) {
        if self.shown.as_ref().is_some_and(|s| s.question == Some(id)) {
            self.close();
        }
    }

    pub(crate) fn close_any_question(&mut self) {
        if self.asking() {
            self.close();
        }
    }

    fn close(&mut self) {
        self.shown = None;
        self.rect = None;
    }

    /// Escape means no, once the question was there long enough to be read.
    pub(crate) fn hears_escape(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let asked = self.shown.as_mut().filter(|s| s.question.is_some());
        if let Some(shown) = asked
            && shown.since.is_some_and(|since| now - since >= GUARD_S)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            shown.is_refused = true;
        }
    }

    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        input: &UiInput,
        language: UiLanguage,
        events: &mut Vec<UiEvent>,
    ) {
        self.moving = false;
        let now = ctx.input(|i| i.time);
        let Some(shown) = &mut self.shown else { return };
        let age = now - *shown.since.get_or_insert(now);
        // Taken back, or forgotten meanwhile.
        let sources = input.sources.as_ref().filter(|_| shown.sources.is_some());
        if sources.is_none() && shown.text.is_empty() {
            self.close();
            return;
        }
        let mut can_open = false;
        if let Some(sourced) = &mut shown.sources {
            let since = *sourced.since.get_or_insert(now);
            can_open = now - since >= GUARD_S;
            let end = since + sourced.duration - (now - age);
            shown.duration = shown.duration.max(end);
            // It does not go while the user reads or aims.
            let pointer = ctx.input(|i| i.pointer.hover_pos());
            if let (Some(at), Some(rect)) = (pointer, self.rect)
                && rect.contains(at)
            {
                shown.duration = shown.duration.max(age + 2.0);
            }
        }
        let left = shown.duration - age;
        if left <= 0.0 {
            self.close();
            return;
        }
        let question = shown.question;
        let offers_session = shown.offers_session;
        let is_refused = std::mem::take(&mut shown.is_refused);

        let padding = PADDING + shown.look.margin();
        // Short lines stay on one line, long ones wrap at a fixed width.
        let width = TEXT_WIDTH.min(input.area.width() - 2.0 * padding.x);
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout(
                shown.text.clone(),
                FontId::proportional(TEXT_SIZE),
                INK,
                width,
            )
        });
        let buttons = if question.is_some() {
            let more = if offers_session { BUTTON.y + 6.0 } else { 0.0 };
            vec2(BUTTONS, BUTTON.y + more + ROW_GAP)
        } else {
            Vec2::ZERO
        };
        let below = sources.map_or(Vec2::ZERO, |sources| {
            vec2(width, sources.height(ctx, language, width))
        });
        let room = input.area.height() - 2.0 * padding.y - buttons.y - below.y;
        let mut text_size = vec2(galley.size().x.ceil(), galley.size().y.ceil().min(room));
        let mut gap = 0.0;
        if shown.text.is_empty() {
            text_size = Vec2::ZERO;
        } else if sources.is_some() {
            gap = ROW_GAP;
        }
        let content = vec2(
            text_size.x.max(buttons.x).max(below.x),
            text_size.y + buttons.y + gap + below.y,
        );
        let size = content + 2.0 * padding;
        let mut at = place(size, input.anchor, input.body, input.area);
        let mut stage = shown.look.stage(age);
        let mut look = shown.look;
        if look == Look::Sign {
            if let Some(beside) = notes::beside(size, input.body, input.area) {
                at = beside;
            } else {
                (look, stage) = (Look::Bubble, Stage::Open);
            }
        }
        let rect = Rect::from_min_size(at, size);
        if let Stage::Flies(share) = stage {
            // Nothing to click yet.
            self.rect = None;
            self.moving = true;
            let layer = egui::LayerId::new(Order::Foreground, Id::unique("nudgeling-plane"));
            notes::plane(&ctx.layer_painter(layer), share, rect.center(), input.area);
            ctx.request_repaint();
            return;
        }
        self.rect = Some(rect);

        let opacity = (left / FADE_S).clamp(0.0, 1.0) as f32;
        let guarded = age < GUARD_S;
        let mut answer = None;
        let mut clicked = false;
        let mut wanted = None;
        Area::new(Id::unique("nudgeling-bubble"))
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.multiply_opacity(opacity);
                ui.set_min_size(size);
                let back = ui.interact(rect, ui.scope_id().with("paper"), Sense::click());
                clicked = back.clicked();
                let painter = ui.painter();
                let share = match stage {
                    Stage::Opens(share) => share,
                    _ => 1.0,
                };
                match look {
                    Look::Bubble => paint(painter, rect),
                    Look::Letter => notes::sheet(painter, rect, share),
                    Look::Sign => notes::board(painter, rect, input.body.bottom(), share),
                }
                if stage != Stage::Open {
                    return;
                }
                let text_rect = Rect::from_min_size(rect.min + padding, text_size);
                if let Some(sources) = sources {
                    let at = text_rect.left_bottom() + vec2(0.0, gap);
                    let place = Rect::from_min_size(at, below);
                    wanted = sources.show(ui, place, language, sources::ON_PAPER, can_open);
                }
                if shown.text.is_empty() {
                    return;
                }
                painter
                    .with_clip_rect(text_rect)
                    .galley(text_rect.min, galley, INK);
                ui.interact(text_rect, ui.scope_id().with("text"), Sense::hover())
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, &shown.text)
                    });
                if question.is_none() {
                    return;
                }
                let last = rect.max - PADDING - BUTTON;
                let up = if offers_session { BUTTON.y + 6.0 } else { 0.0 };
                let yes = Rect::from_min_size(last - vec2(0.0, up), BUTTON);
                let no = yes.translate(vec2(-BUTTON.x - 6.0, 0.0));
                let whole_row = vec2(BUTTONS, BUTTON.y);
                let session = Rect::from_min_size(rect.max - PADDING - whole_row, whole_row);
                let buttons = [
                    (no, (false, false), Kind::Normal, T::No),
                    (yes, (true, false), Kind::Accent, T::Yes),
                    (session, (true, true), Kind::Normal, T::YesForSession),
                ];
                let count = if offers_session { 3 } else { 2 };
                for (place, accepts, kind, label) in buttons.into_iter().take(count) {
                    let button = widgets::Button::new(label.get(language), kind)
                        .enabled(!guarded)
                        .at(ui, place);
                    if button.clicked() {
                        answer = Some(accepts);
                    }
                }
            });

        if let Some(page) = wanted {
            events.push(UiEvent::SourceWanted(page.clone()));
        }
        if question.is_some() && is_refused {
            answer = Some((false, false));
        }
        if let (Some(id), Some((accepted, for_session))) = (question, answer) {
            events.push(UiEvent::ConfirmationAnswered {
                id,
                accepted,
                for_session,
            });
            self.close();
        } else if question.is_none() && clicked {
            self.close();
        } else if left <= FADE_S || stage != Stage::Open {
            self.moving = true;
            ctx.request_repaint();
        } else {
            let mut wake = left - FADE_S;
            if question.is_some() && guarded {
                wake = wake.min(GUARD_S - age);
            }
            if sources.is_some() && !can_open {
                wake = wake.min(GUARD_S);
            }
            ctx.request_repaint_after(Duration::from_secs_f64(wake.max(0.0)));
        }
    }
}
