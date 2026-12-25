//! The shoes the figure took off: they stand on the floor where it left them,
//! and it goes back there to put them on.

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
const ATTEMPTS: u8 = 3;

#[derive(Debug, Clone, Copy)]
struct Pair {
    /// Between them, on the floor (desktop pixels).
    spot: Vec2,
    /// Way from the feet to there, 0..1.
    away: f32,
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
        let goes = self.pair.is_some() && c.is_free() && c.visible;
        self.fetching = goes.then(Fetching::default);
        goes
    }

    /// It stays barefoot after all.
    pub fn leave(&mut self) {
        self.fetching = None;
    }

    /// `barefoot`: its shoes are off. `shows`: they may be in the picture.
    pub fn update(
        &mut self,
        delta: f32,
        barefoot: bool,
        shows: bool,
        c: &mut Controller,
    ) -> Option<Next> {
        if !barefoot {
            *self = Self::default();
        } else if self.pair.is_none() && c.is_free() && c.visible && !c.is_walking() {
            self.pair = Some(put_down(c));
        }
        self.show(delta, shows, c);
        self.goes_there(delta, c)
    }

    fn show(&mut self, delta: f32, shows: bool, c: &mut Controller) {
        let height = c.height_px();
        let Some(pair) = &mut self.pair else {
            c.space.show_also(None);
            c.rig_mut().leave_shoes(None);
            return;
        };
        pair.away = match c.hands_at_shoes_in() {
            // It fetches them.
            Some(left) if left > 0.0 => pair.away.min(left / HANDS_OVER_S),
            _ => (pair.away + delta / HANDS_OVER_S).min(1.0),
        };
        let layout = &c.space.layout;
        // The monitors may have changed.
        let index = layout.index_at(pair.spot);
        pair.spot.y = layout.walk_height(index, pair.spot.x);
        if !shows || !c.visible || index != layout.index_at(c.anchor) {
            c.space.show_also(None);
            c.rig_mut().leave_shoes(None);
            return;
        }
        let (side, above, below) = ROOM;
        c.space.show_also(Some(Rect {
            min: pair.spot - vec2(side, above) * height,
            max: pair.spot + vec2(side, below) * height,
        }));
        let share = smoothstep(0.0, 1.0, pair.away);
        let lifted = LIFTED * height * 4.0 * share * (1.0 - share);
        let at = c.anchor.lerp(pair.spot, share) - vec2(0.0, lifted);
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

/// Beside its feet. They only come from there if it is just taking them off.
fn put_down(c: &Controller) -> Pair {
    let spot = c.anchor + vec2(c.roomier_side() * BESIDE * c.height_px(), 0.0);
    let takes_off = c.hands_at_shoes_in().is_some();
    Pair {
        spot,
        away: if takes_off { 0.0 } else { 1.0 },
    }
}
