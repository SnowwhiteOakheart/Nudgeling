//! The ring of common actions around the figure, opened with a middle click:
//! write, feed, play, rest, behind the windows, settings and hide, without
//! opening the whole menu. Feed and play open a second ring.
//!
//! It is a wheel with one slice for each button and a hole for the head. Only
//! the slices take clicks. Arrows or Tab choose, Enter or a digit does it, Escape goes back and
//! closes. When it goes away by itself is up to the stage.

use egui::{
    Align2, Area, Color32, Context, FontId, Id, Key, Mesh, Modifiers, Order, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use nudgeling_protocol::{Activity, Food, StageGame, Together, UiLanguage};

use crate::draw;
use crate::model::{UiEvent, UiInput};
use crate::style::{ACCENT, ACCENT_HOVER, BACK, DIM, HEART, TEXT};
use crate::text::{self, T};

/// The wheel, points: its hole and its rim.
const INNER: f32 = 90.0;
const OUTER: f32 = 178.0;
/// Between two slices, and how round their corners are.
const GAP: f32 = 5.0;
const CORNER: f32 = 11.0;
/// Points along one side of a slice.
const STEPS: usize = 40;
/// So far the chosen slice comes out.
const LIFT: f32 = 6.0;
/// The soft shadow around the wheel.
const SHADOW: f32 = 20.0;
/// So long it takes to open, and a slice to light up (s).
const OPENS_S: f32 = 0.16;
const LIGHTS_S: f32 = 0.12;
/// A slice from the hole to the rim, as it is and when it is chosen.
const SLICE: [Color32; 2] = [
    Color32::from_rgb(0x20, 0x1c, 0x30),
    Color32::from_rgb(0x38, 0x31, 0x56),
];
const LIT: [Color32; 2] = [
    Color32::from_rgb(0x5a, 0x46, 0xd6),
    Color32::from_rgb(0x9a, 0x6c, 0xf2),
];
/// Clicks are taken in small squares along the wheel: so many around it and
/// from the hole to the rim.
const CELLS: (usize, usize) = (36, 3);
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
    /// When it opened, in egui's time.
    since: Option<f64>,
    /// Where the slices take clicks.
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

/// The angle that each of `count` slices has.
#[allow(clippy::cast_precision_loss)]
fn share(count: usize) -> f32 {
    std::f32::consts::TAU / count.max(1) as f32
}

/// Where the middle of slice `i` of `count` is, as an angle from the middle;
/// clockwise, the first one just right of the top.
#[allow(clippy::cast_precision_loss)]
fn angle(i: usize, count: usize) -> f32 {
    share(count) * (i as f32 + 0.5) - std::f32::consts::FRAC_PI_2
}

/// The slice at `at`, for a wheel around `middle`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn slice_at(at: Pos2, middle: Pos2, count: usize) -> Option<usize> {
    let way = at - middle;
    if !(INNER..=OUTER + LIFT).contains(&way.length()) {
        return None;
    }
    let turned = (way.angle() + std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU);
    Some(((turned / share(count)) as usize).min(count.checked_sub(1)?))
}

/// The middle of the wheel: `wanted`, moved so that all of it is inside
/// `area`; the left and the upper side win if there is no room.
fn middle(wanted: Pos2, area: Rect) -> Pos2 {
    let room = MARGIN + OUTER + LIFT;
    pos2(
        wanted.x.min(area.right() - room).max(area.left() + room),
        wanted.y.min(area.bottom() - room).max(area.top() + room),
    )
}

/// Squares that cover the wheel, but neither its hole nor the corners around it.
#[allow(clippy::cast_precision_loss)]
fn cells(middle: Pos2) -> Vec<Rect> {
    let deep = (OUTER - INNER) / CELLS.1 as f32;
    (0..CELLS.0 * CELLS.1)
        .map(|i| {
            let far = INNER + deep * ((i % CELLS.1) as f32 + 0.5);
            let at = std::f32::consts::TAU * (i / CELLS.1) as f32 / CELLS.0 as f32;
            Rect::from_center_size(middle + far * Vec2::angled(at), Vec2::splat(deep))
        })
        .collect()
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
        // Around its head, which looks through the hole.
        let body = input.body;
        let head = pos2(body.center().x, body.top() + body.height() * 0.2);
        let middle = middle(head, input.area);
        let now = ctx.input(|i| i.time);
        #[allow(clippy::cast_possible_truncation)]
        let opened = ((now - *self.since.get_or_insert(now)) as f32 / OPENS_S).clamp(0.0, 1.0);
        if opened < 1.0 {
            ctx.request_repaint();
        }
        // Fast at first, then slower.
        let opened = 1.0 - (1.0 - opened).powi(3);
        let wheel = Rect::from_center_size(middle, Vec2::splat(2.0 * (OUTER + LIFT)));
        Area::new(Id::unique("nudgeling-ring"))
            .order(Order::Foreground)
            .fixed_pos(wheel.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                let whole = ui.interact(wheel, ui.scope_id().with("wheel"), Sense::click());
                let below = whole
                    .hover_pos()
                    .and_then(|at| slice_at(at, middle, all.len()));
                if below.is_some() {
                    self.chosen = below;
                }
                if whole.clicked() {
                    picked = below;
                }
                ui.set_opacity(opened);
                let p = ui.painter();
                let scale = 0.86 + 0.14 * opened;
                halo(p, middle, scale);
                let lift = |i: usize| {
                    let id = Id::unique(("nudgeling-ring", self.level as u8, i));
                    ctx.animate_bool_with_time(id, self.chosen == Some(i), LIGHTS_S)
                };
                let lifts: Vec<f32> = (0..all.len()).map(lift).collect();
                for (i, &act) in all.iter().enumerate() {
                    let name = name(act, language);
                    let toward = Vec2::angled(angle(i, all.len()));
                    let lit = lifts[i];
                    slice(p, middle + toward * LIFT * lit, scale, (i, all.len()), lit);
                    let at = middle + toward * (scale * f32::midpoint(INNER, OUTER) + LIFT * lit);
                    label(p, at, act, name, lit);
                    // For screen readers; the pointer is the wheel's.
                    let id = ui.scope_id().with(("ring", self.level as u8, i));
                    let spot = Rect::from_center_size(at, Vec2::splat(1.0));
                    ui.interact(spot, id, Sense::hover())
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                }
            });
        self.rects = cells(middle);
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

/// A color between two, `t` from 0 to 1.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// Fills the strip between two lines of points, each with its color.
fn strip(p: &Painter, points: impl Iterator<Item = [(Pos2, Color32); 2]>) {
    let mut mesh = Mesh::default();
    for (i, pair) in (0_u32..).zip(points) {
        for (at, color) in pair {
            mesh.colored_vertex(at, color);
        }
        if i > 0 {
            let v = 2 * i;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A soft shadow outside the wheel and into its hole.
fn halo(p: &Painter, middle: Pos2, scale: f32) {
    const AROUND: usize = 96;
    let dark = Color32::from_black_alpha(110);
    for (from, to) in [(OUTER - 6.0, OUTER + SHADOW), (INNER + 6.0, INNER - 12.0)] {
        #[allow(clippy::cast_precision_loss)]
        let points = (0..=AROUND).map(|i| {
            let way = Vec2::angled(std::f32::consts::TAU * i as f32 / AROUND as f32) * scale;
            [
                (middle + way * from, dark),
                (middle + way * to, Color32::TRANSPARENT),
            ]
        });
        strip(p, points);
    }
}

/// One slice of the wheel with round corners; `lit` from 0 to 1.
fn slice(p: &Painter, middle: Pos2, scale: f32, (i, count): (usize, usize), lit: f32) {
    let (inner, outer) = (INNER * scale, OUTER * scale);
    let half = share(count) / 2.0;
    // How far the round corner is from the edge, `along` the side from its end.
    let round = |along: f32| {
        let left = (CORNER - along).max(0.0);
        CORNER - (CORNER * CORNER - left * left).max(0.0).sqrt()
    };
    #[allow(clippy::cast_precision_loss)]
    let sides: Vec<[Pos2; 2]> = (0..=STEPS)
        .map(|step| {
            // Closer together at the corners.
            let t = -(std::f32::consts::PI * step as f32 / STEPS as f32).cos();
            let at = |radius: f32, inwards: f32| {
                // The gap is as wide at the hole as at the rim.
                let reach = half - GAP / 2.0 / radius;
                let along = reach * radius * (1.0 - t.abs());
                let way = Vec2::angled(angle(i, count) + reach * t);
                middle + way * (radius + inwards * round(along))
            };
            [at(inner, 1.0), at(outer, -1.0)]
        })
        .collect();
    let [near, far] = [0, 1].map(|k| mix(SLICE[k], LIT[k], lit));
    strip(p, sides.iter().map(|s| [(s[0], near), (s[1], far)]));
    let outline: Vec<Pos2> = (sides.iter().map(|s| s[1]))
        .chain(sides.iter().rev().map(|s| s[0]))
        .collect();
    let edge = mix(
        ACCENT.gamma_multiply(0.45),
        Color32::from_white_alpha(170),
        lit,
    );
    p.add(Shape::closed_line(
        outline,
        Stroke::new(1.0 + 0.5 * lit, edge),
    ));
}

/// The picture on its disc and the name below.
fn label(p: &Painter, at: Pos2, act: Act, name: &str, lit: f32) {
    let disc = at - vec2(0.0, 9.0);
    p.circle_filled(disc, 21.0, BACK);
    let rim = mix(ACCENT.gamma_multiply(0.35), ACCENT_HOVER, lit);
    p.circle_stroke(disc, 21.0, Stroke::new(1.0 + 0.5 * lit, rim));
    picture(p, disc, act);
    p.text(
        at + vec2(0.0, 22.0),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.5),
        mix(TEXT.gamma_multiply(0.88), Color32::WHITE, lit),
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
    fn stays_inside_the_area_and_leaves_the_hole_free() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        for (x, y) in [(0.0, 0.0), (1280.0, 0.0), (0.0, 720.0), (640.0, 360.0)] {
            let middle = middle(pos2(x, y), area);
            for cell in cells(middle) {
                assert!(area.contains_rect(cell), "{cell:?}");
                assert!(!cell.contains(middle));
            }
        }
    }

    #[test]
    fn finds_the_slice_below_the_pointer() {
        let middle = pos2(300.0, 300.0);
        let far = f32::midpoint(INNER, OUTER);
        for count in [5, 6, 7] {
            for i in 0..count {
                let at = middle + far * Vec2::angled(angle(i, count));
                assert_eq!(slice_at(at, middle, count), Some(i));
                assert!(cells(middle).iter().any(|c| c.contains(at)));
            }
            assert_eq!(slice_at(middle, middle, count), None);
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
