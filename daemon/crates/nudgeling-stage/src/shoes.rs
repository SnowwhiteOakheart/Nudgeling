//! The shoes the figure took off: they stand on the floor where it left them,
//! and it goes back there to put them on. The user can move them with the
//! mouse, or have them out of sight.

use glam::{Vec2, vec2};
use nudgeling_protocol::Locomotion;

use crate::controller::Controller;
use crate::geom::{Rect, smoothstep};

/// How far from its feet it puts them (share of its height).
const BESIDE: f32 = 0.3;
/// It is close enough to reach them (the same).
const REACHES: f32 = 0.12;
/// They get there or back within this long (s), lifted this high (share).
const HANDS_OVER_S: f32 = 0.5;
const LIFTED: f32 = 0.05;
/// Nobody puts them down exactly straight (radians).
const ASKEW: f32 = 0.35;
/// Around their middle (shares of its height): to the sides, above and below.
const ROOM: (f32, f32, f32) = (0.15, 0.35, 0.05);
/// It gives up getting there after so long (s) or so many attempts.
const PATIENCE_S: f32 = 25.0;
/// What the mouse can take of them (shares of its height): to the sides, above.
const GRIP: (f32, f32) = (0.1, 0.17);
/// They fall so fast (body heights per second squared).
const GRAVITY: f32 = 6.0;
const ATTEMPTS: u8 = 3;

#[derive(Debug, Clone, Copy)]
struct Pair {
    /// Between them, on the floor (desktop pixels).
    spot: Vec2,
    /// Way from the feet to there, 0..1.
    away: f32,
    /// How far they are above it (desktop pixels), and how fast they fall.
    above: f32,
    falls: f32,
    /// The user has them in hand, that far from the pointer.
    held: Option<Vec2>,
}

/// What the shoes depend on besides the figure's body.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wish {
    /// They are off.
    pub is_barefoot: bool,
    /// They may be in the picture.
    pub shows: bool,
    /// The user does not want to see them.
    pub is_hidden: bool,
    /// Where they stood the last time (desktop pixels).
    pub known: Option<Vec2>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Fetching {
    waited: f32,
    attempts: u8,
}

/// What the figure has to do now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Next {
    /// Bend down for them on this side: -1 left, 1 right.
    BendDown(f32),
    /// They go on without that.
    PutOn,
}

#[derive(Debug, Clone, Default)]
pub struct Shoes {
    pair: Option<Pair>,
    fetching: Option<Fetching>,
    is_hidden: bool,
    /// Someone has to remember where they stand now.
    is_new: bool,
}

impl Shoes {
    /// Where they stand, desktop pixels.
    #[must_use]
    pub fn spot(&self) -> Option<Vec2> {
        self.pair.map(|pair| pair.spot)
    }

    /// Goes to them to put them on. `false` if they are nowhere, or it cannot
    /// walk now.
    pub fn fetch(&mut self, c: &Controller) -> bool {
        let goes = self.pair.is_some() && !self.is_hidden && c.is_free() && c.visible;
        self.fetching = goes.then(Fetching::default);
        goes
    }

    /// It stays barefoot after all.
    pub fn leave(&mut self) {
        self.is_new |= self.fetching.take().is_some();
    }

    /// They stand somewhere else since the last time somebody asked.
    pub fn moved(&mut self) -> Option<Vec2> {
        let pair = self.pair.filter(|pair| pair.held.is_none())?;
        std::mem::take(&mut self.is_new).then_some(pair.spot)
    }

    /// The user has them in hand, or they are still falling.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        (self.pair).is_some_and(|pair| pair.held.is_some() || pair.above > 0.0)
    }

    /// Where the mouse can take them, desktop pixels.
    #[must_use]
    pub fn grip(&self, c: &Controller) -> Option<Rect> {
        let pair = self.pair.filter(|_| self.is_seen(c))?;
        let (side, above) = GRIP;
        let at = pair.spot - vec2(0.0, pair.above);
        Some(Rect {
            min: at - vec2(side, above) * c.height_px(),
            max: at + vec2(side * c.height_px(), 0.0),
        })
    }

    /// The left button goes down at `at`. `true`: on them.
    pub fn grab(&mut self, at: Vec2, c: &Controller) -> bool {
        let is_on_them = self.grip(c).is_some_and(|grip| grip.contains(at));
        // While it puts them on it has them in hand itself.
        let is_free = c.hands_at_shoes_in().is_none() && self.fetching.is_none();
        let Some(pair) = self.pair.as_mut().filter(|_| is_on_them && is_free) else {
            return false;
        };
        pair.held = Some(at - pair.spot + vec2(0.0, pair.above));
        pair.away = 1.0;
        pair.falls = 0.0;
        true
    }

    /// The button is up again: they fall down where they are.
    pub fn let_go(&mut self) {
        if let Some(pair) = &mut self.pair
            && pair.held.take().is_some()
        {
            self.is_new = true;
        }
    }

    fn is_seen(&self, c: &Controller) -> bool {
        let layout = &c.space.layout;
        !self.is_hidden
            && c.visible
            && (self.pair).is_some_and(|p| layout.index_at(p.spot) == layout.index_at(c.anchor))
    }

    pub fn update(&mut self, delta: f32, wish: Wish, c: &mut Controller) -> Option<Next> {
        if !wish.is_barefoot {
            *self = Self::default();
        } else if self.pair.is_none() && c.is_free() && c.visible && !c.is_walking() {
            let is_known = c.hands_at_shoes_in().is_none();
            self.pair = Some(match wish.known.filter(|_| is_known) {
                Some(spot) => Pair::at(spot),
                None => put_down(c),
            });
            self.is_new = true;
        }
        self.is_hidden = wish.is_hidden;
        self.carry(delta, c);
        self.show(delta, wish.shows, c);
        self.goes_there(delta, c)
    }

    /// They follow the hand of the user, but stay on the monitor of the
    /// figure: there they can be seen.
    fn carry(&mut self, delta: f32, c: &Controller) {
        let Some(pair) = &mut self.pair else {
            return;
        };
        let height = c.height_px();
        let Some(hold) = pair.held else {
            if pair.above > 0.0 {
                pair.falls += GRAVITY * height * delta;
                pair.above = (pair.above - pair.falls * delta).max(0.0);
            }
            return;
        };
        let layout = &c.space.layout;
        let index = layout.index_at(c.anchor);
        let screen = Rect::from(layout.screens()[index].rect);
        let margin = GRIP.0 * height;
        let at = c.pointer - hold;
        let (from, to) = (screen.min.x + margin, screen.max.x - margin);
        pair.spot.x = at.x.max(from).min(to.max(from));
        pair.spot.y = layout.walk_height(index, pair.spot.x);
        let ceiling = (pair.spot.y - screen.min.y - GRIP.1 * height).max(0.0);
        pair.above = (pair.spot.y - at.y).clamp(0.0, ceiling);
    }

    fn show(&mut self, delta: f32, shows: bool, c: &mut Controller) {
        let height = c.height_px();
        let Some(pair) = &mut self.pair else {
            c.space.show_also(None);
            c.rig_mut().leave_shoes(None);
            return;
        };
        let is_hidden = self.is_hidden;
        pair.away = match c.hands_at_shoes_in() {
            // It fetches them.
            Some(left) if left > 0.0 => pair.away.min(left / HANDS_OVER_S),
            _ => (pair.away + delta / HANDS_OVER_S).min(1.0),
        };
        let layout = &c.space.layout;
        // The monitors may have changed.
        let index = layout.index_at(pair.spot);
        pair.spot.y = layout.walk_height(index, pair.spot.x);
        if !shows || is_hidden || !c.visible || index != layout.index_at(c.anchor) {
            c.space.show_also(None);
            c.rig_mut().leave_shoes(None);
            return;
        }
        let (side, above, below) = ROOM;
        c.space.show_also(Some(Rect {
            min: pair.spot - vec2(side, above) * height - vec2(0.0, pair.above),
            max: pair.spot + vec2(side, below) * height,
        }));
        let share = smoothstep(0.0, 1.0, pair.away);
        let lifted = LIFTED * height * 4.0 * share * (1.0 - share);
        let at = c.anchor.lerp(pair.spot, share) - vec2(0.0, lifted + pair.above);
        let at = c.space.screen_to_world(at, 0.0);
        c.rig_mut().leave_shoes(Some((at, ASKEW)));
    }

    fn goes_there(&mut self, delta: f32, c: &mut Controller) -> Option<Next> {
        let (Some(pair), Some(fetching)) = (self.pair, &mut self.fetching) else {
            return None;
        };
        fetching.waited += delta;
        if fetching.waited > PATIENCE_S {
            self.fetching = None;
            return Some(Next::PutOn);
        }
        if !c.is_free() || !c.visible || c.is_walking() {
            return None;
        }
        let height = c.height_px();
        let side = if c.anchor.x <= pair.spot.x { 1.0 } else { -1.0 };
        let stand = pair.spot - vec2(side * BESIDE * height, 0.0);
        if (c.anchor.x - stand.x).abs() < REACHES * height {
            self.fetching = None;
            return Some(Next::BendDown(side));
        }
        if fetching.attempts >= ATTEMPTS {
            self.fetching = None;
            return Some(Next::PutOn);
        }
        fetching.attempts += 1;
        c.stop_gesture();
        c.move_to(stand, Locomotion::Walk, 0.0);
        None
    }
}

impl Pair {
    fn at(spot: Vec2) -> Self {
        Self {
            spot,
            away: 1.0,
            above: 0.0,
            falls: 0.0,
            held: None,
        }
    }
}

/// Beside its feet. They only come from there if it is just taking them off.
fn put_down(c: &Controller) -> Pair {
    let spot = c.anchor + vec2(c.roomier_side() * BESIDE * c.height_px(), 0.0);
    let takes_off = c.hands_at_shoes_in().is_some();
    Pair {
        away: if takes_off { 0.0 } else { 1.0 },
        ..Pair::at(spot)
    }
}
