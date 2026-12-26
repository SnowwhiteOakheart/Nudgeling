//! The ring of common actions around the figure, opened with a middle click:
//! write, feed, play, rest, behind the windows, settings and hide, without
//! opening the whole menu. Feed and play open a second ring.
//!
//! Only the buttons take clicks, the room between them stays with what lies
//! below. Arrows or Tab choose, Enter or a digit does it, Escape goes back and
//! closes. When it goes away by itself is up to the stage.

use egui::{
    Align2, Area, Context, FontId, Id, Key, Modifiers, Order, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};
use nudgeling_protocol::{Activity, Food, StageGame, Together, UiLanguage};

use crate::draw;
use crate::model::{UiEvent, UiInput};
use crate::style::{ACCENT, BACK, CARD_HOVER, DIM, EDGE, HEART, RADIUS, TEXT};
use crate::text::{self, T};

/// Size of one button, points.
const BUTTON: Vec2 = vec2(84.0, 60.0);
/// From the middle of the ring to the middle of a button, sideways and up:
/// wider than high, so that the head stays free.
const RADIUS_PT: Vec2 = vec2(142.0, 116.0);
/// The band the buttons lie on: how wide it is, and points along an ellipse.
const BAND: f32 = 46.0;
const STEPS: usize = 96;
/// Room to the edge of the area.
const MARGIN: f32 = 4.0;

/// Which ring is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Level {
    #[default]
    Main,
    Food,
    Games,
}

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Write,
    Open(Level),
    Rest,
    Behind(bool),
    Settings,
    Hide,
    Feed(Food),
    HideAndSeek,
    Board(StageGame),
    Ball,
    Charades,
    Back,
}

#[derive(Debug, Default)]
pub(crate) struct Ring {
    open: bool,
    level: Level,
    /// Chosen with the keyboard or the pointer.
    chosen: Option<usize>,
    /// Buttons as they are on screen.
    rects: Vec<Rect>,
}

/// What can be chosen on this level.
fn items(level: Level, input: &UiInput) -> Vec<Act> {
    match level {
        Level::Main => {
            let mut all = vec![
                Act::Write,
                Act::Open(Level::Food),
                Act::Open(Level::Games),
                Act::Rest,
            ];
            // Where no keys can be watched, a hidden figure could not come back,
            // and there is no layer to choose either.
            if input.shortcuts.is_some() {
                all.push(Act::Behind(!input.is_behind));
            }
            all.push(Act::Settings);
            if input.shortcuts.is_some() {
                all.push(Act::Hide);
            }
            all
        }
        Level::Food => [Food::Apple, Food::Cake, Food::Onigiri, Food::Tea]
            .map(Act::Feed)
            .into_iter()
            .chain([Act::Back])
            .collect(),
        Level::Games => vec![
            Act::HideAndSeek,
            Act::Board(StageGame::TicTacToe),
            Act::Board(StageGame::FourInARow),
            Act::Ball,
            Act::Charades,
            Act::Back,
        ],
    }
}

/// Where button `i` of `count` is, as an angle from the middle.
#[allow(clippy::cast_precision_loss)]
fn angle(i: usize, count: usize) -> f32 {
    let step = std::f32::consts::TAU / count.max(1) as f32;
    step * (i as f32 + 0.5) - std::f32::consts::FRAC_PI_2
}

/// Places for `count` buttons around `center`, going clockwise from just right
/// of the top; moved as a whole so that all of them are inside `area`.
pub(crate) fn places(count: usize, center: Pos2, area: Rect) -> Vec<Rect> {
    let rects: Vec<Rect> = (0..count)
        .map(|i| {
            let at = center + RADIUS_PT * Vec2::angled(angle(i, count));
            Rect::from_center_size(at, BUTTON)
        })
        .collect();
    let Some(all) = rects.iter().copied().reduce(Rect::union) else {
        return rects;
    };
    let inner = area.shrink(MARGIN);
    let shift = |low: f32, high: f32, from: f32, to: f32| {
        // The lower side wins if there is no room for both.
        (to - high).min(0.0).max(from - low)
    };
    let moved = vec2(
        shift(all.left(), all.right(), inner.left(), inner.right()),
        shift(all.top(), all.bottom(), inner.top(), inner.bottom()),
    );
    rects.into_iter().map(|r| r.translate(moved)).collect()
}

impl Ring {
    pub(crate) fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    /// Closes it; reported as [`UiEvent::RingClosed`].
    pub(crate) fn close(&mut self, events: &mut Vec<UiEvent>) {
        if std::mem::take(&mut self.open) {
            self.rects.clear();
            events.push(UiEvent::RingClosed);
        }
    }

    pub(crate) const fn is_open(&self) -> bool {
        self.open
    }

    /// Where the buttons take clicks.
    pub(crate) fn rects(&self) -> &[Rect] {
        &self.rects
    }

    fn go(&mut self, level: Level) {
        self.level = level;
        self.chosen = None;
    }

    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        input: &UiInput,
        language: UiLanguage,
        events: &mut Vec<UiEvent>,
    ) {
        if !self.open {
            return;
        }
        if !input.connected {
            self.close(events);
            return;
        }
        let all = items(self.level, input);
        let mut picked = self.keys(ctx, all.len(), events);
        if !self.open {
            return;
        }
        // Around its head, so that the band does not cover its face.
        let body = input.body;
        let head = pos2(body.center().x, body.top() + body.height() * 0.2);
        let rects = places(all.len(), head, input.area);
        let Some(bounds) = rects.iter().copied().reduce(Rect::union) else {
            return;
        };
        Area::new(Id::unique("nudgeling-ring"))
            .order(Order::Foreground)
            .fixed_pos(bounds.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                // The ring may have moved away from the edge of the screen.
                if let Some(first) = rects.first() {
                    let middle = first.center() - RADIUS_PT * Vec2::angled(angle(0, all.len()));
                    band(ui.painter(), middle, self.chosen, all.len());
                }
                for (i, (&act, &rect)) in all.iter().zip(&rects).enumerate() {
                    let id = ui.scope_id().with(("ring", self.level as u8, i));
                    let button = ui.interact(rect, id, Sense::click());
                    let name = name(act, language);
                    button
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                    if button.hovered() {
                        self.chosen = Some(i);
                    }
                    let lit = self.chosen == Some(i);
                    paint(ui.painter(), rect, act, name, lit);
                    if button.clicked() {
                        picked = Some(i);
                    }
                }
            });
        self.rects = rects;
        if let Some(act) = picked.and_then(|i| all.get(i).copied()) {
            self.act(act, events);
            ctx.request_repaint();
        }
    }

    /// Arrows, Tab, digits, Enter and Escape.
    fn keys(&mut self, ctx: &Context, count: usize, events: &mut Vec<UiEvent>) -> Option<usize> {
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) {
            if self.level == Level::Main {
                self.close(events);
            } else {
                self.go(Level::Main);
            }
            return None;
        }
        let back = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
        let forth = pressed(Key::Tab) || pressed(Key::ArrowRight) || pressed(Key::ArrowDown);
        let back = back || pressed(Key::ArrowLeft) || pressed(Key::ArrowUp);
        if forth || back {
            self.chosen = Some(match self.chosen {
                None => {
                    if back {
                        count - 1
                    } else {
                        0
                    }
                }
                Some(i) if back => (i + count - 1) % count,
                Some(i) => (i + 1) % count,
            });
        }
        const DIGITS: [Key; 8] = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
        ];
        if let Some(i) = DIGITS.iter().take(count).position(|&key| pressed(key)) {
            return Some(i);
        }
        let enter = pressed(Key::Enter) || pressed(Key::Space);
        if enter { self.chosen } else { None }
    }

    fn act(&mut self, act: Act, events: &mut Vec<UiEvent>) {
        let event = match act {
            Act::Open(level) => return self.go(level),
            Act::Back => return self.go(Level::Main),
            Act::Write => UiEvent::MenuWanted { settings: false },
            Act::Settings => UiEvent::MenuWanted { settings: true },
            Act::Rest => UiEvent::Together(Together::Activity {
                activity: Activity::Sleep,
            }),
            Act::Behind(behind) => UiEvent::BehindWanted(behind),
            Act::Hide => UiEvent::HideWanted,
            Act::Feed(food) => UiEvent::FoodServed(food),
            Act::HideAndSeek => UiEvent::HideAndSeek,
            Act::Board(game) => UiEvent::BoardWanted(game),
            Act::Ball => UiEvent::Together(Together::Ball),
            Act::Charades => UiEvent::Together(Together::Charades),
        };
        self.close(events);
        events.push(event);
    }
}

/// What a button is called.
fn name(act: Act, language: UiLanguage) -> &'static str {
    match act {
        Act::Write => T::RingWrite,
        Act::Open(Level::Food) => T::RingFeed,
        Act::Open(_) => T::RingPlay,
        Act::Rest => T::RingRest,
        Act::Behind(true) => T::RingBehind,
        Act::Behind(false) => T::RingFront,
        Act::Settings => T::Settings,
        Act::Hide => T::RingHide,
        Act::Feed(food) => text::food(food),
        Act::HideAndSeek => T::HideAndSeek,
        Act::Board(StageGame::FourInARow) => T::FourInARow,
        Act::Board(_) => T::TicTacToe,
        Act::Ball => T::PlayBall,
        Act::Charades => T::Charades,
        Act::Back => T::Back,
    }
    .get(language)
}

/// The ring itself, behind the buttons; the part below `chosen` glows.
fn band(p: &Painter, middle: Pos2, chosen: Option<usize>, count: usize) {
    #[allow(clippy::cast_precision_loss)]
    let arc = |wider: f32, from: f32, length: f32| -> Vec<Pos2> {
        (0..STEPS)
            .map(|i| {
                let angle = from + length * i as f32 / STEPS as f32;
                middle + (RADIUS_PT + Vec2::splat(wider)) * Vec2::angled(angle)
            })
            .collect()
    };
    let around = |wider: f32| arc(wider, 0.0, std::f32::consts::TAU);
    let line = |wider: f32, stroke: Stroke| {
        p.add(egui::Shape::closed_line(around(wider), stroke));
    };
    line(0.0, Stroke::new(BAND, BACK.gamma_multiply(0.62)));
    line(BAND / 2.0, Stroke::new(1.5, ACCENT.gamma_multiply(0.75)));
    line(-BAND / 2.0, Stroke::new(1.0, ACCENT.gamma_multiply(0.4)));
    if let Some(chosen) = chosen.filter(|i| *i < count) {
        #[allow(clippy::cast_precision_loss)]
        let length = std::f32::consts::TAU / count as f32;
        let part = arc(0.0, angle(chosen, count) - length / 2.0, length);
        let glow = Stroke::new(BAND, ACCENT.gamma_multiply(0.3));
        p.add(egui::Shape::line(part, glow));
    }
}

fn paint(p: &Painter, rect: Rect, act: Act, name: &str, lit: bool) {
    p.add(crate::widgets::shadow().as_shape(rect, RADIUS));
    p.rect_filled(rect, RADIUS, if lit { CARD_HOVER } else { BACK });
    let edge = if lit {
        Stroke::new(1.5, ACCENT)
    } else {
        Stroke::new(1.0, EDGE)
    };
    p.rect_stroke(rect, RADIUS, edge, StrokeKind::Inside);
    picture(p, pos2(rect.center().x, rect.top() + 21.0), act);
    let at = pos2(rect.center().x, rect.bottom() - 11.0);
    p.with_clip_rect(rect.shrink(2.0)).text(
        at,
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.5),
        TEXT,
    );
}

fn picture(p: &Painter, c: Pos2, act: Act) {
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    let line = |points: &[(f32, f32)], stroke: Stroke| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(egui::Shape::line(points, stroke));
    };
    match act {
        // A speech bubble with three dots.
        Act::Write => {
            let body = Rect::from_center_size(at(0.0, -1.0), vec2(26.0, 18.0));
            p.rect_stroke(body, 8.0, Stroke::new(2.0, TEXT), StrokeKind::Middle);
            line(
                &[(-6.0, 8.0), (-10.0, 13.0), (-1.0, 8.0)],
                Stroke::new(2.0, TEXT),
            );
            for x in [-6.0, 0.0, 6.0] {
                p.circle_filled(at(x, -1.0), 1.7, TEXT);
            }
        }
        Act::Open(Level::Food) => draw::food(p, c, 13.0, Food::Apple),
        Act::Feed(food) => draw::food(p, c, 13.0, food),
        Act::Open(_) => draw::board(p, c, 13.0),
        // A crescent and a star.
        Act::Rest => {
            p.circle_filled(at(-2.0, 0.0), 12.0, TEXT);
            p.circle_filled(at(3.5, -4.0), 10.5, BACK);
            p.circle_filled(at(10.0, -6.0), 2.0, DIM);
            p.circle_filled(at(7.0, 6.0), 1.5, DIM);
        }
        // Two windows, the figure's dot behind or before them.
        Act::Behind(behind) => {
            let window = Rect::from_center_size(at(3.0, 2.0), vec2(22.0, 18.0));
            if behind {
                p.circle_filled(at(-9.0, -5.0), 6.5, HEART);
            }
            p.rect_filled(window, 3.0, BACK);
            p.rect_stroke(window, 3.0, Stroke::new(2.0, TEXT), StrokeKind::Middle);
            line(&[(-8.0, -3.0), (14.0, -3.0)], Stroke::new(2.0, TEXT));
            if !behind {
                p.circle_filled(at(-9.0, 6.0), 6.5, HEART);
            }
        }
        Act::Settings => draw::gear(p, c, 11.0, TEXT),
        // An eye, struck through.
        Act::Hide => {
            let lid = |up: f32| {
                (0..=10)
                    .map(|i| {
                        let t = i as f32 / 10.0;
                        at(-13.0 + 26.0 * t, -up * (std::f32::consts::PI * t).sin())
                    })
                    .collect::<Vec<_>>()
            };
            p.add(egui::Shape::line(lid(8.0), Stroke::new(2.0, TEXT)));
            p.add(egui::Shape::line(lid(-8.0), Stroke::new(2.0, TEXT)));
            p.circle_filled(c, 3.5, TEXT);
            line(&[(-10.0, 9.0), (10.0, -9.0)], Stroke::new(2.5, HEART));
        }
        Act::HideAndSeek => draw::peek(p, c, 13.0),
        Act::Board(StageGame::FourInARow) => {
            for (x, y, color) in [
                (-8.0, 7.0, HEART),
                (0.0, 7.0, ACCENT),
                (8.0, 7.0, HEART),
                (0.0, -1.0, HEART),
                (-8.0, -1.0, ACCENT),
                (8.0, -9.0, ACCENT),
                (8.0, -1.0, ACCENT),
            ] {
                p.circle_filled(at(x, y), 3.4, color);
            }
        }
        Act::Board(_) => draw::board(p, c, 13.0),
        // A ball with two seams.
        Act::Ball => {
            p.circle_filled(c, 11.0, HEART);
            line(
                &[(-10.5, -3.0), (0.0, 1.0), (10.5, -3.0)],
                Stroke::new(1.8, TEXT),
            );
            line(
                &[(-7.0, 8.0), (0.0, 1.0), (7.0, 8.0)],
                Stroke::new(1.8, TEXT),
            );
        }
        // A theatre mask.
        Act::Charades => {
            p.circle_filled(c, 11.0, ACCENT);
            for x in [-4.0, 4.0] {
                p.circle_filled(at(x, -3.0), 2.0, BACK);
            }
            line(
                &[(-5.0, 3.0), (0.0, 6.5), (5.0, 3.0)],
                Stroke::new(2.0, BACK),
            );
        }
        Act::Back => draw::chevron(p, c, 8.0, -1.0, Stroke::new(2.5, TEXT)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(keys: bool) -> UiInput {
        UiInput {
            connected: true,
            shortcuts: keys.then(Default::default),
            ..UiInput::default()
        }
    }

    #[test]
    fn hides_and_layers_only_where_it_can_come_back() {
        assert_eq!(items(Level::Main, &input(true)).len(), 7);
        let without = items(Level::Main, &input(false));
        assert_eq!(without.len(), 5);
        assert!(!without.contains(&Act::Hide));
    }

    #[test]
    fn stays_inside_the_area_without_overlapping() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let corners = [(0.0, 0.0), (1280.0, 0.0), (0.0, 720.0), (640.0, 360.0)];
        for (x, y) in corners {
            for count in [5, 7] {
                let rects = places(count, pos2(x, y), area);
                assert!(rects.iter().all(|r| area.contains_rect(*r)), "{rects:?}");
                for (i, a) in rects.iter().enumerate() {
                    for b in &rects[i + 1..] {
                        assert!(!a.intersects(*b), "{a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn second_rings_lead_back_and_actions_close() {
        let mut ring = Ring::default();
        ring.open();
        let mut events = Vec::new();
        ring.act(Act::Open(Level::Food), &mut events);
        assert_eq!(ring.level, Level::Food);
        ring.act(Act::Back, &mut events);
        assert_eq!((ring.level, events.len()), (Level::Main, 0));
        ring.act(Act::Open(Level::Games), &mut events);
        ring.act(Act::Ball, &mut events);
        assert!(!ring.is_open());
        assert_eq!(
            events,
            [UiEvent::RingClosed, UiEvent::Together(Together::Ball)]
        );
    }
}
