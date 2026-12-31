//! The ring around the figure, opened with a click of the right or the middle
//! button: everything there is to do, some of it in a second ring, and below it
//! the field to write in. What needs more room opens the menu.
//!
//! It is a wheel with one slice for each button and a hole for the head. Only
//! the slices and the panel take clicks. As long as nothing is written, arrows or Tab choose and
//! Enter does it; Escape goes back and closes. When it goes away by itself is up to the stage.

use std::borrow::Cow;

use egui::{
    Align2, Area, Color32, Context, FontId, Id, Key, Mesh, Modifiers, Order, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use nudgeling_protocol::{Activity, Card, CardGame, Food, Rank, Suit, Together, UiLanguage};

use crate::draw;
use crate::menu::{LOW, Page, View};
use crate::model::{GarmentEntry, UiEvent, UiInput};
use crate::style::{ACCENT, ACCENT_HOVER, BACK, DIM, EDGE, GOOD, HEART, TEXT, WAITING};
use crate::talk::{self, Talk};
use crate::text::{self, T};
use crate::widgets;
use crate::{card_art, cards};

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
/// Between the wheel and the panel, and around what is in it.
const BELOW: f32 = 8.0;
/// So far the head may be from the middle of the wheel; farther away the wheel
/// covers its face.
const FACE: f32 = INNER / 2.0;
const PADDING: f32 = 12.0;
const PANEL_WIDTH: f32 = talk::WIDTH + 2.0 * PADDING;
/// Height of the panel before it was drawn once.
const PANEL: f32 = 140.0;

/// Which ring is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Level {
    #[default]
    Main,
    Food,
    Games,
    MoreGames,
    Cards,
    Busy,
    Day,
    Away,
    /// Its looks.
    Clothes,
}

impl Level {
    const fn parent(self) -> Self {
        match self {
            Self::MoreGames => Self::Games,
            Self::Cards => Self::MoreGames,
            _ => Self::Main,
        }
    }
}

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Open(Level),
    Page(Page),
    Together(Together),
    Behind(bool),
    Hide,
    Quit,
    Feed(Food),
    HideAndSeek,
    /// The look in this place, see [`looks`].
    Wear(usize),
    Back,
    Close,
}

#[derive(Debug, Default)]
pub(crate) struct Ring {
    open: bool,
    level: Level,
    /// Chosen with the keyboard or the pointer.
    chosen: Option<usize>,
    /// The slice below the pointer. It only chooses when that changes, so the
    /// arrows work while the pointer rests on the wheel.
    under: Option<usize>,
    /// When it opened, in egui's time.
    since: Option<f64>,
    /// Where the slices and the panel take clicks.
    rects: Vec<Rect>,
    /// All of it with its shadow; the window has to grow for it.
    bounds: Option<Rect>,
    talk: Talk,
    /// Height of the panel with a single line in its field.
    panel: Option<f32>,
}

/// More looks than this do not fit around the wheel: then the wardrobe opens.
const MOST_LOOKS: usize = 8;

/// The looks it can change between; empty if there is only one.
fn looks(input: &UiInput) -> Vec<&GarmentEntry> {
    let looks: Vec<_> = input.wardrobe.iter().filter(|g| g.is_look).collect();
    if looks.len() > 1 { looks } else { Vec::new() }
}

/// What can be chosen on this level.
fn items(level: Level, input: &UiInput) -> Vec<Act> {
    let busy = |activity| Act::Together(Together::Activity { activity });
    let mut all = match level {
        // Without the daemon there is nothing else to do.
        _ if !input.connected => return vec![Act::Quit, Act::Close],
        Level::Main => {
            let mut all = vec![
                Act::Open(Level::Food),
                Act::Open(Level::Games),
                Act::Together(Together::ComeClose {
                    on: !input.is_close,
                }),
                Act::Open(Level::Busy),
                Act::Open(Level::Day),
                Act::Page(Page::Album),
                Act::Page(Page::Figure),
                // Where no keys can be watched, a hidden figure could not come
                // back, and there is no layer to choose either.
                if input.shortcuts.is_some() {
                    Act::Open(Level::Away)
                } else {
                    Act::Quit
                },
            ];
            let looks = looks(input).len();
            if looks > 0 {
                let act = if looks > MOST_LOOKS {
                    Act::Page(Page::Wardrobe)
                } else {
                    Act::Open(Level::Clothes)
                };
                // Before the album, the settings and the way out.
                all.insert(all.len() - 3, act);
            }
            if input.is_close {
                all.retain(|act| *act != Act::Open(Level::Busy));
            }
            return all;
        }
        // What needs no legs and no furniture.
        Level::Games if input.is_close => vec![
            Act::Together(Together::Hands),
            Act::Page(Page::Board),
            Act::Page(Page::Four),
            Act::Together(Together::Charades),
            Act::Together(Together::Coin),
            Act::Together(Together::Dice),
            Act::Together(Together::GuessNumber),
        ],
        Level::Food => [Food::Apple, Food::Cake, Food::Onigiri, Food::Tea]
            .map(Act::Feed)
            .to_vec(),
        Level::Games => vec![
            Act::HideAndSeek,
            Act::Page(Page::Board),
            Act::Page(Page::Four),
            Act::Together(Together::Ball),
            Act::Together(Together::Charades),
            Act::Together(Together::Hands),
            Act::Open(Level::MoreGames),
        ],
        Level::MoreGames => {
            let mut all = vec![Act::Open(Level::Cards)];
            all.extend(
                [
                    Together::Coin,
                    Together::Dice,
                    Together::GuessNumber,
                    Together::Firefly,
                    Together::Rhythm,
                    Together::Invite,
                ]
                .map(Act::Together),
            );
            all
        }
        Level::Cards => [CardGame::MauMau, CardGame::Colors, CardGame::Blackjack]
            .map(|game| Act::Together(Together::Cards { game }))
            .to_vec(),
        Level::Busy => vec![
            Act::Together(Together::Dance),
            busy(Activity::Read),
            busy(Activity::Tea),
            busy(Activity::Fish),
            busy(Activity::Television),
            busy(Activity::Work),
            busy(Activity::Sleep),
        ],
        Level::Day => [
            Page::Notepad,
            Page::Tasks,
            Page::Reminders,
            Page::Appointments,
            Page::Timer,
        ]
        .map(Act::Page)
        .to_vec(),
        Level::Away => vec![Act::Behind(!input.is_behind), Act::Hide, Act::Quit],
        Level::Clothes => (0..looks(input).len()).map(Act::Wear).collect(),
    };
    all.push(Act::Back);
    all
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
/// `area`, with room for a panel of this height below it; the left and the
/// upper side win if there is no room.
fn middle(wanted: Pos2, area: Rect, panel: f32) -> Pos2 {
    let room = MARGIN + OUTER + LIFT;
    pos2(
        wanted.x.min(area.right() - room).max(area.left() + room),
        wanted
            .y
            .min(area.bottom() - room - BELOW - panel)
            .max(area.top() + room),
    )
}

/// Where the wheel leaves this large face free: on the side with more room.
fn beside(face: Rect, screen: Rect) -> Pos2 {
    let away = face.width() * 0.6 + OUTER + LIFT + MARGIN;
    let on_right = screen.right() - face.right() >= face.left() - screen.left();
    let x = face.center().x + if on_right { away } else { -away };
    pos2(x, face.center().y)
}

/// The middle of the wheel and the corner of the panel of this size: below the
/// wheel, or beside it if both do not fit there or the wheel would have to go up
/// so far that it covers the face.
fn places(wanted: Pos2, area: Rect, panel: Vec2) -> (Pos2, Pos2) {
    let reach = OUTER + LIFT;
    let is_low = area.height() < 2.0 * (MARGIN + reach) + BELOW + panel.y;
    let is_wide = area.width() >= 2.0 * (MARGIN + reach) + BELOW + panel.x;
    let above = middle(wanted, area, panel.y);
    let below = (above, above + vec2(-panel.x / 2.0, reach + BELOW));
    let is_hidden = above.distance(wanted) > FACE;
    if !(is_wide && (is_low || is_hidden)) {
        return below;
    }
    let mut free = area;
    let on_right = area.right() - wanted.x >= wanted.x - area.left();
    if on_right {
        free.max.x -= BELOW + panel.x;
    } else {
        free.min.x += BELOW + panel.x;
    }
    let middle = middle(wanted, free, -BELOW);
    if !is_low && middle.distance(wanted) >= above.distance(wanted) {
        return below;
    }
    let x = if on_right {
        middle.x + reach + BELOW
    } else {
        middle.x - reach - BELOW - panel.x
    };
    (middle, pos2(x, middle.y - panel.y / 2.0))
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
        self.open = true;
        self.since = None;
        self.go(Level::Main);
        self.talk.focus();
    }

    /// Closes it; reported as [`UiEvent::RingClosed`].
    pub(crate) fn close(&mut self, events: &mut Vec<UiEvent>) {
        if std::mem::take(&mut self.open) {
            self.rects.clear();
            self.bounds = None;
            events.push(UiEvent::RingClosed);
        }
    }

    pub(crate) const fn is_open(&self) -> bool {
        self.open
    }

    /// Where the buttons and the panel take clicks.
    pub(crate) fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// Where it is on the screen, with everything around it.
    pub(crate) const fn bounds(&self) -> Option<Rect> {
        self.bounds
    }

    fn go(&mut self, level: Level) {
        self.level = level;
        self.chosen = None;
        self.under = None;
    }

    pub(crate) fn show(&mut self, ctx: &Context, view: &View<'_>, events: &mut Vec<UiEvent>) {
        if !self.open {
            return;
        }
        let (input, language) = (view.input, view.language);
        if !input.connected {
            self.level = Level::Main;
        }
        let all = items(self.level, input);
        let mut picked = self.keys(ctx, all.len(), events);
        if !self.open {
            return;
        }
        // Around its head, which looks through the hole.
        let body = input.body;
        let head = if input.is_close {
            beside(body, input.screen)
        } else {
            pos2(body.center().x, body.top() + body.height() * 0.2)
        };
        // On the whole screen: around a small figure the window has too little room.
        let size = vec2(PANEL_WIDTH, self.panel.unwrap_or(PANEL));
        let (middle, corner) = places(head, input.screen, size);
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
                if below != self.under {
                    self.under = below;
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
                    let name = &*name(act, input, language);
                    let toward = Vec2::angled(angle(i, all.len()));
                    let lit = lifts[i];
                    slice(p, middle + toward * LIFT * lit, scale, (i, all.len()), lit);
                    let at = middle + toward * (scale * f32::midpoint(INNER, OUTER) + LIFT * lit);
                    label(p, at, act, name, lit);
                    if matches!(act, Act::Wear(i) if looks(input).get(i).is_some_and(|l| l.is_on)) {
                        // What it wears.
                        p.circle_filled(at + vec2(15.0, -24.0), 5.0, GOOD);
                    }
                    if act == Act::Open(Level::Food) && is_hungry(input) {
                        p.circle_filled(at + vec2(15.0, -24.0), 5.0, WAITING);
                    }
                    // For screen readers; the pointer is the wheel's.
                    let id = ui.scope_id().with(("ring", self.level as u8, i));
                    let spot = Rect::from_center_size(at, Vec2::splat(1.0));
                    ui.interact(spot, id, Sense::hover())
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                }
            });
        self.rects = cells(middle);
        let around = wheel.expand(SHADOW);
        let written = self.panel(ctx, view, corner, opened, events);
        let all_of_it = self.rects.iter().fold(around, |all, rect| all.union(*rect));
        self.bounds = Some(all_of_it.intersect(input.screen));
        if let Some(text) = written {
            self.close(events);
            events.push(UiEvent::Text(text));
            return;
        }
        if let Some(act) = picked.and_then(|i| all.get(i).copied()) {
            self.act(act, input, events);
            ctx.request_repaint();
        }
    }

    /// The panel at `corner`; what is to be sent.
    fn panel(
        &mut self,
        ctx: &Context,
        view: &View<'_>,
        corner: Pos2,
        opened: f32,
        events: &mut Vec<UiEvent>,
    ) -> Option<String> {
        let area = view.input.screen;
        let height = self.panel.unwrap_or(PANEL) + self.talk.extra;
        // A long text grows up over the wheel where there is no room below.
        let top = (corner.y)
            .min(area.bottom() - MARGIN - height)
            .max(area.top());
        let shown = Area::new(Id::unique("nudgeling-talk"))
            .order(Order::Foreground)
            .fixed_pos(pos2(corner.x, top))
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_max_height(area.height());
                ui.set_opacity(opened);
                egui::Frame::new()
                    .fill(BACK)
                    .stroke(Stroke::new(1.0, EDGE))
                    .corner_radius(16)
                    .inner_margin(PADDING)
                    .shadow(widgets::shadow())
                    .show(ui, |ui| {
                        ui.set_width(talk::WIDTH);
                        self.talk.show(ui, view, events)
                    })
                    .inner
            });
        let rect = shown.response.rect;
        self.rects.push(rect);
        let alone = rect.height() - self.talk.extra;
        if self.panel != Some(alone) {
            self.panel = Some(alone);
            ctx.request_repaint();
        }
        shown.inner
    }

    /// Arrows, Tab, Enter and Escape.
    fn keys(&mut self, ctx: &Context, count: usize, events: &mut Vec<UiEvent>) -> Option<usize> {
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) {
            if self.level == Level::Main {
                self.close(events);
            } else {
                self.go(self.level.parent());
                events.push(UiEvent::RingUsed);
            }
            return None;
        }
        if self.talk.is_writing(ctx) {
            return None;
        }
        let back = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
        let forth = pressed(Key::Tab) || pressed(Key::ArrowRight) || pressed(Key::ArrowDown);
        let back = back || pressed(Key::ArrowLeft) || pressed(Key::ArrowUp);
        if forth || back {
            events.push(UiEvent::RingUsed);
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
        // Without a choice Enter is for the field.
        if self.chosen.is_some() && pressed(Key::Enter) {
            self.chosen
        } else {
            None
        }
    }

    fn act(&mut self, act: Act, input: &UiInput, events: &mut Vec<UiEvent>) {
        let level = match act {
            Act::Open(level) => Some(level),
            Act::Back => Some(self.level.parent()),
            _ => None,
        };
        if let Some(level) = level {
            events.push(UiEvent::RingUsed);
            return self.go(level);
        }
        let event = match act {
            Act::Open(_) | Act::Back => return,
            Act::Close => return self.close(events),
            Act::Page(page) => UiEvent::MenuWanted(page),
            Act::Together(what) => UiEvent::Together(what),
            Act::Behind(behind) => UiEvent::BehindWanted(behind),
            Act::Hide => UiEvent::HideWanted,
            // The figure itself asks back.
            Act::Quit => UiEvent::QuitRequested,
            Act::Feed(food) => UiEvent::FoodServed(food),
            Act::HideAndSeek => UiEvent::HideAndSeek,
            Act::Wear(i) => match looks(input).get(i) {
                Some(look) if !look.is_on => UiEvent::GarmentSwitched {
                    id: look.id.clone(),
                    on: true,
                },
                // It wears that already.
                _ => return self.close(events),
            },
        };
        self.close(events);
        events.push(event);
    }
}

/// It lacks food, which the button for it shows.
fn is_hungry(input: &UiInput) -> bool {
    (input.inner.as_ref()).is_some_and(|inner| inner.needs.food < LOW)
}

/// What a button is called; short, it has to fit into a slice.
fn name(act: Act, input: &UiInput, language: UiLanguage) -> Cow<'_, str> {
    let text = match act {
        Act::Wear(i) => {
            let title = looks(input).get(i).map_or("", |look| &look.title);
            return short(text::look(title, language));
        }
        Act::Open(Level::Main) | Act::Back => T::Back,
        Act::Open(Level::Food) => T::RingFeed,
        Act::Open(Level::Games) => T::RingPlay,
        Act::Open(Level::MoreGames) => T::RingMoreGames,
        Act::Open(Level::Cards) => T::RingCards,
        Act::Open(Level::Busy) => T::RingBusy,
        Act::Open(Level::Day) => T::RingDay,
        Act::Open(Level::Away) => T::RingAway,
        Act::Open(Level::Clothes) | Act::Page(Page::Wardrobe) => T::RingDress,
        Act::Page(page) => match page {
            Page::Album => T::Album,
            Page::Notepad => T::Notepad,
            Page::Tasks => T::Tasks,
            Page::Reminders => T::RingReminders,
            Page::Appointments => T::Appointments,
            Page::Timer => T::Timer,
            Page::Board => T::TicTacToe,
            Page::Four => T::FourInARow,
            _ => T::Settings,
        },
        Act::Together(what) => match what {
            Together::Activity { activity } => text::activity(activity),
            Together::Hands => T::RingHands,
            Together::Coin => T::Coin,
            Together::Dice => T::Dice,
            Together::GuessNumber => T::GuessNumber,
            Together::Ball => T::PlayBall,
            Together::Firefly => T::RingFirefly,
            Together::Rhythm => T::RingRhythm,
            Together::Charades => T::Charades,
            Together::Cards { game } => cards::game(game),
            Together::Invite => T::RingInvite,
            Together::ComeClose { on: true } => T::RingComeClose,
            Together::ComeClose { on: false } => T::RingStepBack,
            _ => T::Dance,
        },
        Act::Behind(true) => T::RingBehind,
        Act::Behind(false) => T::RingFront,
        Act::Hide => T::RingHide,
        Act::Quit => T::Quit,
        Act::Feed(food) => text::food(food),
        Act::HideAndSeek => T::HideAndSeek,
        Act::Close => T::Close,
    };
    Cow::Borrowed(text.get(language))
}

/// A name from a file, cut so that it fits into a slice.
fn short(name: &str) -> Cow<'_, str> {
    const MOST: usize = 14;
    if name.chars().count() <= MOST {
        return Cow::Borrowed(name);
    }
    let start: String = name.chars().take(MOST - 1).collect();
    Cow::Owned(format!("{}…", start.trim_end()))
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
    let pen = Stroke::new(2.0, TEXT);
    let line = |points: &[(f32, f32)], stroke: Stroke| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(egui::Shape::line(points, stroke));
    };
    let frame = |x: f32, y: f32, w: f32, h: f32, round: f32| {
        let rect = Rect::from_center_size(at(x, y), vec2(w, h));
        p.rect_stroke(rect, round, pen, StrokeKind::Middle);
    };
    match act {
        Act::Open(Level::Food) => draw::food(p, c, 13.0, Food::Apple),
        Act::Feed(food) => draw::food(p, c, 13.0, food),
        // A die.
        Act::Open(Level::Games) | Act::Together(Together::Dice) => {
            p.rect_filled(Rect::from_center_size(c, vec2(21.0, 21.0)), 5.0, TEXT);
            for (x, y) in [
                (-5.0, -5.0),
                (5.0, -5.0),
                (0.0, 0.0),
                (-5.0, 5.0),
                (5.0, 5.0),
            ] {
                p.circle_filled(at(x, y), 2.0, ACCENT);
            }
        }
        // Two cards, one leaning on the other.
        Act::Open(Level::Cards) => {
            let small = |x: f32, y: f32| Rect::from_center_size(at(x, y), vec2(14.0, 20.0));
            card_art::back(p, small(-5.0, -2.0));
            let suit = Suit::Hearts;
            let rank = Rank::Ace;
            card_art::card(
                p,
                small(4.0, 2.0),
                Card::Suited { suit, rank },
                UiLanguage::En,
                0.0,
            );
        }
        Act::Open(Level::MoreGames) => {
            for x in [-8.0, 0.0, 8.0] {
                p.circle_filled(at(x, 0.0), 2.8, TEXT);
            }
        }
        // An open book.
        Act::Open(Level::Busy | Level::Main)
        | Act::Together(Together::Activity {
            activity: Activity::Read,
        }) => {
            for side in [-1.0, 1.0] {
                line(
                    &[
                        (0.0, -6.0),
                        (side * 5.0, -8.5),
                        (side * 12.0, -7.0),
                        (side * 12.0, 7.0),
                        (side * 5.0, 5.5),
                        (0.0, 8.0),
                    ],
                    pen,
                );
                line(
                    &[(side * 4.0, -2.5), (side * 9.0, -2.0)],
                    Stroke::new(1.5, ACCENT),
                );
                line(
                    &[(side * 4.0, 1.5), (side * 9.0, 2.0)],
                    Stroke::new(1.5, ACCENT),
                );
            }
            line(&[(0.0, -6.0), (0.0, 8.0)], pen);
        }
        // A sheet of a calendar with a tick.
        Act::Open(Level::Day) => {
            calendar(p, c);
            line(
                &[(-5.0, 3.5), (-1.5, 7.0), (5.5, 0.0)],
                Stroke::new(2.2, GOOD),
            );
        }
        Act::Page(Page::Appointments) => {
            calendar(p, c);
            for (x, y) in [(-5.0, 1.0), (0.0, 1.0), (5.0, 1.0), (-5.0, 6.0), (0.0, 6.0)] {
                p.circle_filled(at(x, y), 1.5, DIM);
            }
            p.circle_filled(at(5.0, 6.0), 2.2, HEART);
        }
        // A sheet and a pencil.
        Act::Page(Page::Notepad) => {
            frame(-2.0, 0.0, 18.0, 23.0, 2.5);
            for (y, to) in [(-6.0, 3.0), (-1.0, 3.0), (4.0, -2.0)] {
                line(&[(-7.0, y), (to, y)], Stroke::new(1.6, DIM));
            }
            line(&[(11.0, -5.0), (3.5, 7.0)], Stroke::new(3.2, WAITING));
            line(&[(3.5, 7.0), (2.0, 9.5)], Stroke::new(1.8, TEXT));
        }
        // A list with ticks.
        Act::Page(Page::Tasks) => {
            for y in [-7.0, 1.0, 9.0] {
                line(
                    &[(-11.0, y - 1.5), (-8.5, y + 1.0), (-4.5, y - 4.0)],
                    Stroke::new(1.8, GOOD),
                );
                line(&[(0.0, y - 1.5), (11.0, y - 1.5)], pen);
            }
        }
        // A bell.
        Act::Page(Page::Reminders) => {
            line(
                &[
                    (-10.0, 6.0),
                    (-7.0, 2.0),
                    (-6.5, -4.0),
                    (-3.5, -8.5),
                    (0.0, -9.5),
                    (3.5, -8.5),
                    (6.5, -4.0),
                    (7.0, 2.0),
                    (10.0, 6.0),
                    (-10.0, 6.0),
                ],
                pen,
            );
            p.circle_filled(at(0.0, 9.5), 2.4, WAITING);
        }
        // A stopwatch.
        Act::Page(Page::Timer) => {
            p.circle_stroke(at(0.0, 2.0), 9.5, pen);
            line(&[(0.0, -7.5), (0.0, -11.5)], pen);
            line(&[(-3.5, -11.5), (3.5, -11.5)], pen);
            line(&[(4.0, -2.0), (0.0, 2.0)], Stroke::new(2.0, HEART));
        }
        // A photo with a heart.
        Act::Page(Page::Album) => {
            frame(0.0, 0.0, 24.0, 20.0, 3.0);
            draw::heart(p, at(0.0, 0.0), 6.0, HEART, Stroke::NONE);
        }
        Act::Page(Page::Board) => draw::board(p, c, 13.0),
        Act::Page(Page::Four) => {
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
        // A dress on its hanger, or the thing itself.
        Act::Open(Level::Clothes) | Act::Page(Page::Wardrobe) | Act::Wear(_) => {
            line(
                &[(-2.5, -10.0), (0.0, -12.0), (2.5, -10.0), (0.0, -7.5)],
                Stroke::new(1.6, DIM),
            );
            line(
                &[
                    (0.0, -7.5),
                    (-6.0, -4.0),
                    (-3.5, 1.0),
                    (-9.0, 10.5),
                    (9.0, 10.5),
                    (3.5, 1.0),
                    (6.0, -4.0),
                    (0.0, -7.5),
                ],
                pen,
            );
            line(&[(-3.5, 1.0), (3.5, 1.0)], Stroke::new(2.0, HEART));
        }
        Act::Page(_) => draw::gear(p, c, 11.0, TEXT),
        // Two windows, the figure's dot behind or before them.
        Act::Open(Level::Away) | Act::Behind(_) => {
            let behind = act != Act::Behind(false);
            let window = Rect::from_center_size(at(3.0, 2.0), vec2(22.0, 18.0));
            if behind {
                p.circle_filled(at(-9.0, -5.0), 6.5, HEART);
            }
            p.rect_filled(window, 3.0, BACK);
            p.rect_stroke(window, 3.0, pen, StrokeKind::Middle);
            line(&[(-8.0, -3.0), (14.0, -3.0)], pen);
            if !behind {
                p.circle_filled(at(-9.0, 6.0), 6.5, HEART);
            }
        }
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
            p.add(egui::Shape::line(lid(8.0), pen));
            p.add(egui::Shape::line(lid(-8.0), pen));
            p.circle_filled(c, 3.5, TEXT);
            line(&[(-10.0, 9.0), (10.0, -9.0)], Stroke::new(2.5, HEART));
        }
        // The sign for on and off.
        Act::Quit => {
            let arc = |i: i32| {
                let angle = std::f32::consts::TAU * (i as f32 / 24.0) - 1.57;
                c + vec2(0.0, 1.0) + 9.5 * Vec2::angled(angle)
            };
            let arc = (3..=21).map(arc).collect();
            p.add(egui::Shape::line(arc, Stroke::new(2.4, HEART)));
            line(&[(0.0, -11.0), (0.0, -1.0)], Stroke::new(2.4, HEART));
        }
        Act::HideAndSeek => draw::peek(p, c, 13.0),
        Act::Together(what) => pastime(p, c, what),
        Act::Back => draw::chevron(p, c, 8.0, -1.0, Stroke::new(2.5, TEXT)),
        Act::Close => draw::cross(p, c, 7.0, Stroke::new(2.5, TEXT)),
    }
}

/// An empty sheet of a calendar.
fn calendar(p: &Painter, c: Pos2) {
    let pen = Stroke::new(2.0, TEXT);
    let sheet = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(22.0, 20.0));
    p.rect_stroke(sheet, 3.0, pen, StrokeKind::Middle);
    let below = sheet.top() + 5.5;
    p.line_segment([pos2(sheet.left(), below), pos2(sheet.right(), below)], pen);
    for x in [-5.0, 5.0] {
        let top = pos2(c.x + x, sheet.top());
        p.line_segment([top - vec2(0.0, 3.0), top + vec2(0.0, 1.5)], pen);
    }
}

/// The picture for something the two do together.
fn pastime(p: &Painter, c: Pos2, what: Together) {
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    let pen = Stroke::new(2.0, TEXT);
    let line = |points: &[(f32, f32)], stroke: Stroke| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(egui::Shape::line(points, stroke));
    };
    let sign = |words: &str, size: f32, color: Color32| {
        p.text(
            c,
            Align2::CENTER_CENTER,
            words,
            FontId::proportional(size),
            color,
        );
    };
    match what {
        Together::Activity { activity } => match activity {
            Activity::Tea => draw::food(p, c, 13.0, Food::Tea),
            // A fish.
            Activity::Fish => {
                let body = Rect::from_center_size(at(-2.5, 0.0), vec2(18.0, 11.0));
                p.add(egui::epaint::EllipseShape::filled(
                    body.center(),
                    body.size() / 2.0,
                    ACCENT,
                ));
                let tail = vec![at(4.0, 0.0), at(12.0, -6.0), at(12.0, 6.0)];
                p.add(Shape::convex_polygon(tail, ACCENT, Stroke::NONE));
                p.circle_filled(at(-7.0, -1.5), 1.6, BACK);
            }
            // A crescent and a star.
            Activity::Sleep => {
                p.circle_filled(at(-2.0, 0.0), 12.0, TEXT);
                p.circle_filled(at(3.5, -4.0), 10.5, BACK);
                p.circle_filled(at(10.0, -6.0), 2.0, DIM);
                p.circle_filled(at(7.0, 6.0), 1.5, DIM);
            }
            // A set with its picture on two feet.
            Activity::Television => {
                let screen = Rect::from_center_size(at(0.0, -2.0), vec2(25.0, 16.0));
                p.rect_stroke(screen, 2.0, pen, StrokeKind::Middle);
                let play = vec![at(-3.0, -6.5), at(5.0, -2.0), at(-3.0, 2.5)];
                p.add(Shape::convex_polygon(play, ACCENT, Stroke::NONE));
                for side in [-1.0, 1.0] {
                    line(&[(side * 5.0, 7.0), (side * 8.0, 10.5)], pen);
                }
            }
            // A laptop.
            _ => {
                let screen = Rect::from_center_size(at(0.0, -2.0), vec2(19.0, 13.0));
                p.rect_stroke(screen, 2.0, pen, StrokeKind::Middle);
                line(&[(-13.0, 8.0), (13.0, 8.0)], Stroke::new(2.5, TEXT));
                line(&[(-4.0, -2.0), (4.0, -2.0)], Stroke::new(1.8, ACCENT));
            }
        },
        // Scissors.
        Together::Hands => {
            for side in [-1.0, 1.0] {
                p.circle_stroke(at(side * 5.0, 7.5), 3.6, Stroke::new(2.0, HEART));
                line(&[(side * 3.0, 4.5), (side * -6.0, -11.0)], pen);
            }
        }
        Together::Coin => {
            p.circle_filled(c, 11.0, WAITING);
            p.circle_stroke(c, 8.0, Stroke::new(1.5, BACK));
            sign("1", 12.0, BACK);
        }
        Together::GuessNumber => sign("?", 24.0, ACCENT_HOVER),
        // A head and shoulders: large in a frame, or small.
        Together::ComeClose { on } => {
            let size = if on { 1.0 } else { 0.6 };
            p.circle_filled(at(0.0, -4.0 * size), 6.0 * size, ACCENT);
            let shoulders = Rect::from_center_size(at(0.0, 7.5 * size), vec2(18.0, 7.0) * size);
            p.rect_filled(shoulders, 4.0 * size, ACCENT);
            let frame = Rect::from_center_size(c, vec2(27.0, 25.0));
            p.rect_stroke(frame, 4.0, pen, StrokeKind::Middle);
        }
        // A ball with two seams.
        Together::Ball => {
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
        // A glowing dot with wings.
        Together::Firefly => {
            for (r, faint) in [(11.0, 0.18), (7.5, 0.35)] {
                p.circle_filled(at(0.0, 2.0), r, WAITING.gamma_multiply(faint));
            }
            p.circle_filled(at(0.0, 2.0), 4.5, WAITING);
            for side in [-1.0, 1.0] {
                line(&[(side * 2.0, -2.0), (side * 8.0, -9.0)], pen);
            }
        }
        Together::Rhythm => {
            for (x, high) in [(-9.0, 5.0), (-3.0, 11.0), (3.0, 7.0), (9.0, 9.5)] {
                line(&[(x, -high), (x, high)], Stroke::new(2.6, ACCENT_HOVER));
            }
        }
        // A theatre mask.
        Together::Charades => {
            p.circle_filled(c, 11.0, ACCENT);
            for x in [-4.0, 4.0] {
                p.circle_filled(at(x, -3.0), 2.0, BACK);
            }
            line(
                &[(-5.0, 3.0), (0.0, 6.5), (5.0, 3.0)],
                Stroke::new(2.0, BACK),
            );
        }
        Together::Cards { game } => {
            let card = match game {
                CardGame::MauMau => Card::Suited {
                    suit: Suit::Clubs,
                    rank: Rank::Seven,
                },
                CardGame::Blackjack => Card::Suited {
                    suit: Suit::Diamonds,
                    rank: Rank::Ace,
                },
                CardGame::Colors => Card::Wild,
            };
            let rect = Rect::from_center_size(c, vec2(18.0, 26.0));
            card_art::card(p, rect, card, UiLanguage::En, 0.0);
        }
        // Two heads.
        Together::Invite => {
            for (x, color) in [(-5.5, HEART), (5.5, ACCENT_HOVER)] {
                p.circle_filled(at(x, -5.0), 3.8, color);
                let body = Rect::from_center_size(at(x, 4.5), vec2(10.0, 8.0));
                let round = egui::CornerRadius {
                    nw: 5,
                    ne: 5,
                    sw: 1,
                    se: 1,
                };
                p.rect_filled(body, round, color);
            }
        }
        _ => draw::dancer(p, c, 13.0),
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
        let main = items(Level::Main, &input(true));
        assert!(main.contains(&Act::Open(Level::Away)));
        let away = items(Level::Away, &input(true));
        assert_eq!(away, [Act::Behind(true), Act::Hide, Act::Quit, Act::Back]);
        let without = items(Level::Main, &input(false));
        assert_eq!(without.len(), 8);
        assert!(without.contains(&Act::Quit));
        assert!(!without.contains(&Act::Open(Level::Away)));
    }

    #[test]
    fn offers_only_what_works_face_to_face() {
        let input = UiInput {
            is_close: true,
            ..input(true)
        };
        let main = items(Level::Main, &input);
        assert!(!main.contains(&Act::Open(Level::Busy)));
        assert!(main.contains(&Act::Together(Together::ComeClose { on: false })));
        assert!(main.contains(&Act::Open(Level::Food)));
        let games = items(Level::Games, &input);
        assert!(games.contains(&Act::Together(Together::Hands)));
        assert!(games.contains(&Act::Together(Together::Charades)));
        assert!(!games.contains(&Act::Together(Together::Ball)));
    }

    #[test]
    fn stays_inside_the_area_and_leaves_the_hole_free() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        for (x, y) in [(0.0, 0.0), (1280.0, 0.0), (0.0, 720.0), (640.0, 360.0)] {
            let middle = middle(pos2(x, y), area, 100.0);
            assert!(middle.y + OUTER + LIFT + BELOW + 100.0 <= area.bottom());
            for cell in cells(middle) {
                assert!(area.contains_rect(cell), "{cell:?}");
                assert!(!cell.contains(middle));
            }
        }
    }

    #[test]
    fn leaves_the_face_free_if_that_is_close() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1040.0));
        for x in [200.0, 960.0, 1300.0, 1700.0] {
            let face = Rect::from_center_size(pos2(x, 400.0), Vec2::splat(370.0));
            let size = vec2(PANEL_WIDTH, 190.0);
            let (middle, corner) = places(beside(face, screen), screen, size);
            assert!(!Rect::from_min_size(corner, size).intersects(face), "{x}");
            assert!(
                cells(middle).iter().all(|cell| !cell.intersects(face)),
                "{x}"
            );
        }
    }

    #[test]
    fn the_panel_is_on_the_screen_even_if_that_is_low() {
        let panel = vec2(PANEL_WIDTH, 190.0);
        for size in [
            vec2(1920.0, 1040.0),
            vec2(1280.0, 680.0),
            vec2(910.0, 470.0),
        ] {
            let screen = Rect::from_min_size(pos2(-300.0, -200.0), size);
            for x in [0.0, 0.3, 0.7, 1.0] {
                for y in [0.0, 0.5, 0.95] {
                    let head = screen.min + size * vec2(x, y);
                    let (middle, corner) = places(head, screen, panel);
                    let panel = Rect::from_min_size(corner, panel);
                    assert!(screen.contains_rect(panel), "{size:?} {head:?}: {panel:?}");
                    for cell in cells(middle) {
                        assert!(screen.contains_rect(cell), "{size:?} {head:?}: {cell:?}");
                        assert!(!panel.intersects(cell), "{size:?} {head:?}: below it");
                    }
                }
            }
        }
    }

    #[test]
    fn the_panel_goes_beside_the_wheel_before_that_covers_the_face() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1366.0, 720.0));
        let panel = vec2(PANEL_WIDTH, 150.0);
        // Small figures on the taskbar, left, right and in the middle.
        for x in [250.0, 683.0, 1100.0] {
            for above_floor in [150.0, 190.0, 250.0] {
                let head = pos2(x, screen.bottom() - above_floor);
                let (middle, corner) = places(head, screen, panel);
                assert!(middle.distance(head) <= FACE, "{head:?}: {middle:?}");
                assert!(corner.y < middle.y, "{head:?}: below it");
            }
        }
        // With room for both it is below.
        let head = pos2(683.0, 300.0);
        let (middle, corner) = places(head, screen, panel);
        assert_eq!(middle, head);
        assert!(corner.y > middle.y + OUTER);
    }

    #[test]
    fn finds_the_slice_below_the_pointer() {
        let middle = pos2(300.0, 300.0);
        let far = f32::midpoint(INNER, OUTER);
        for count in [2, 4, 5, 7, 8] {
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
        for level in [Level::Games, Level::MoreGames] {
            ring.act(Act::Open(level), &input(true), &mut events);
        }
        ring.act(Act::Back, &input(true), &mut events);
        assert_eq!(ring.level, Level::Games);
        ring.act(Act::Back, &input(true), &mut events);
        assert_eq!(ring.level, Level::Main);
        assert_eq!(events, vec![UiEvent::RingUsed; 4], "it stays awake");
        events.clear();
        ring.act(Act::Together(Together::Ball), &input(true), &mut events);
        assert!(!ring.is_open());
        assert_eq!(
            events,
            [UiEvent::RingClosed, UiEvent::Together(Together::Ball)]
        );
    }
}
