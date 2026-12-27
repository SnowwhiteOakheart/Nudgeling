//! Now and then the figure vanishes and only its head, very large, leans in
//! from a lower corner of the screen. It looks at the user for a while, leaves
//! again and is back where it stood. A click sends it away at once.
//!
//! It also asks there whether the user really wants to quit: so its sad face
//! can be seen well. Then it hurries, and stays until it is let go.
//!
//! The figure itself is only drawn at a larger scale: its feet are far below
//! the screen then, and the window stays over the corner.

use std::f32::consts::FRAC_PI_4;

use glam::{Vec2, vec2};
use nudgeling_protocol::{Expression, LookTarget};

use crate::controller::Controller;
use crate::geom::{Rect, Rng, lerp, smoothstep};
use crate::layout::{Layout, Side};

/// Busy with something else, it waits so long.
const PATIENCE_S: f32 = 6.0;
const FADE_S: f32 = 0.45;
const AWAY_S: f32 = 1.3;
const LEAN_IN_S: f32 = 1.4;
/// If the user waits for it.
const HURRIED_AWAY_S: f32 = 0.15;
const HURRIED_LEAN_IN_S: f32 = 0.8;
const LOOK_S: f32 = 7.0;
/// Longer if it is talking, but not forever.
const LOOK_MOST_S: f32 = 60.0;
const LEAVE_S: f32 = 0.8;
/// It was clicked.
const FLINCH_S: f32 = 0.3;
/// Height of the head, as a share of the smaller side of the screen.
const HEAD_SHARE: f32 = 0.42;
/// How far the middle of the head is from both edges, in head heights.
const INSIDE: f32 = 0.55;
/// How far it comes from, along its tilt, in head heights.
const WAY: f32 = 2.2;
/// The window around the head, in head heights. Bubbles need some of it.
const WINDOW: f32 = 2.4;
/// The camera is so far below the head, to both sides, in head heights.
const BELOW: f32 = 0.7;
/// Sways a little while it looks (radians, radians per second).
const SWAY: f32 = 0.05;
const SWAY_SPEED: f32 = 1.3;
const SMILE: f32 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Off,
    FadesOut,
    Away,
    LeansIn,
    Looks,
    Leaves,
    Flinches,
    FadesIn,
}

/// Where and how large the head is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    /// Middle of the head, desktop pixels.
    head: Vec2,
    /// Height of the head in pixels.
    size: f32,
    /// From the feet to the middle of the head, pixels.
    neck: f32,
    pixels_per_meter: f32,
    side: Side,
    window: Rect,
}

/// How it was before.
#[derive(Debug, Clone, Copy)]
struct Before {
    anchor: Vec2,
    pixels_per_meter: f32,
}

#[derive(Debug, Default)]
pub struct Corner {
    phase: Phase,
    time: f32,
    patience: f32,
    /// It has a question and stays until [`Corner::let_go`].
    asks: bool,
    /// It is glad to be there.
    smiles: bool,
    pose: Option<Pose>,
    before: Option<Before>,
    rng: Rng,
}

impl Corner {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.phase != Phase::Off
    }

    /// What the UI takes for the figure: the head, desktop pixels.
    #[must_use]
    pub fn head(&self) -> Option<Rect> {
        self.pose
            .map(|p| Rect::at(p.head, Vec2::ZERO).grow(p.size * 0.5))
    }

    /// The head is in its place.
    #[must_use]
    pub fn looks(&self) -> bool {
        self.phase == Phase::Looks
    }

    /// How much of the figure can be seen, `0.0..=1.0`.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        match self.phase {
            Phase::FadesOut => 1.0 - smoothstep(0.0, FADE_S, self.time),
            Phase::FadesIn => smoothstep(0.0, FADE_S, self.time),
            _ => 1.0,
        }
    }

    pub fn start(&mut self, c: &mut Controller) {
        if self.is_playing() {
            return;
        }
        if !c.is_free() {
            c.leave_seat();
            self.patience = PATIENCE_S;
            return;
        }
        self.patience = 0.0;
        c.stop_gesture();
        c.stop_moving();
        c.turn_to(0.0);
        self.enter(Phase::FadesOut);
    }

    /// Goes there to ask something, with a smile if it `smiles`. `false` if it
    /// cannot right now.
    pub fn start_to_ask(&mut self, c: &mut Controller, smiles: bool) -> bool {
        self.cancel(c);
        if !c.is_free() {
            return false;
        }
        self.phase = Phase::Off;
        self.start(c);
        self.asks = true;
        self.smiles = smiles;
        true
    }

    /// Its question is answered.
    pub fn let_go(&mut self, c: &mut Controller) {
        if !std::mem::take(&mut self.asks) {
            return;
        }
        match self.phase {
            Phase::LeansIn | Phase::Looks => self.enter(Phase::Leaves),
            _ => self.cancel(c),
        }
    }

    /// The user clicked it.
    pub fn shoo(&mut self) {
        if !self.asks && matches!(self.phase, Phase::LeansIn | Phase::Looks) {
            self.enter(Phase::Flinches);
        }
    }

    /// Something more important came up: back at once.
    pub fn cancel(&mut self, c: &mut Controller) {
        self.patience = 0.0;
        self.asks = false;
        self.smiles = false;
        if !matches!(self.phase, Phase::Off | Phase::FadesIn) {
            self.come_back(c);
        }
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller) {
        if self.patience > 0.0 {
            self.patience -= delta;
            if c.is_free() {
                self.start(c);
            }
        }
        if !self.is_playing() {
            return;
        }
        self.time += delta;
        let (away, lean_in) = if self.asks {
            (HURRIED_AWAY_S, HURRIED_LEAN_IN_S)
        } else {
            (AWAY_S, LEAN_IN_S)
        };
        match self.phase {
            Phase::FadesOut if self.time >= FADE_S => {
                c.visible = false;
                self.enter(Phase::Away);
            }
            Phase::Away if self.time >= away => self.slip_in(c),
            Phase::LeansIn => {
                self.lean(1.0 - smoothstep(0.0, lean_in, self.time), c);
                if self.time >= lean_in {
                    self.enter(Phase::Looks);
                }
            }
            Phase::Looks => {
                self.lean(0.0, c);
                let is_done = self.time >= LOOK_S && !c.is_talking();
                if !self.asks && (is_done || self.time >= LOOK_MOST_S) {
                    self.enter(Phase::Leaves);
                }
            }
            Phase::Leaves => self.leave(LEAVE_S, c),
            Phase::Flinches => self.leave(FLINCH_S, c),
            Phase::FadesIn if self.time >= FADE_S => self.enter(Phase::Off),
            _ => {}
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }

    fn slip_in(&mut self, c: &mut Controller) {
        let layout = &c.space.layout;
        let index = layout.index_at(c.anchor - vec2(0.0, 2.0));
        let sides = free_sides(layout, index);
        let side = sides[self.rng.pick(sides.len())];
        let (height, eyes) = (
            c.rig().height(),
            c.rig().eye_position().y - c.rig().position().y,
        );
        let screen = Rect::from(layout.screens()[index].rect);
        self.before = Some(Before {
            anchor: c.anchor,
            pixels_per_meter: c.space.pixels_per_meter(),
        });
        let pose = pose(screen, side, height, eyes);
        self.pose = Some(pose);
        c.space.set_pixels_per_meter(pose.pixels_per_meter);
        // From a little below, else one mostly sees the hair.
        let below = vec2(side.sign(), 1.0) * (BELOW * pose.size);
        c.space.pin(pose.window, pose.head + below);
        c.set_look_target(LookTarget::User);
        c.hold_face_up(true);
        if !self.asks || self.smiles {
            c.set_expression(Expression::Happy, SMILE, 600);
        }
        c.visible = true;
        self.enter(Phase::LeansIn);
        self.lean(1.0, c);
    }

    /// `out`: 0 = looks in, 1 = outside of the screen.
    fn lean(&self, out: f32, c: &mut Controller) {
        let Some(pose) = self.pose else { return };
        let sway = if self.phase == Phase::Looks {
            (self.time * SWAY_SPEED).sin() * SWAY
        } else {
            0.0
        };
        let tilt = -pose.side.sign() * (FRAC_PI_4 + sway);
        // From the feet to the head.
        let up = vec2(tilt.sin(), -tilt.cos());
        let head = pose.head - up * (out * WAY * pose.size);
        c.rig_mut().set_tilt(tilt);
        c.teleport(head - up * pose.neck);
    }

    fn leave(&mut self, seconds: f32, c: &mut Controller) {
        self.lean(smoothstep(0.0, seconds, self.time), c);
        if self.time >= seconds {
            self.come_back(c);
        }
    }

    fn come_back(&mut self, c: &mut Controller) {
        self.pose = None;
        if let Some(before) = self.before.take() {
            c.rig_mut().set_tilt(0.0);
            c.set_look_target(LookTarget::Cursor);
            c.hold_face_up(false);
            c.set_expression(Expression::Happy, 0.0, 600);
            c.space.set_pixels_per_meter(before.pixels_per_meter);
            c.space.unpin(before.anchor);
            c.teleport(before.anchor);
        }
        c.visible = true;
        self.enter(Phase::FadesIn);
    }
}

/// Sides of a monitor where no other one follows; both if there are none.
fn free_sides(layout: &Layout, index: usize) -> Vec<Side> {
    let free: Vec<Side> = Side::BOTH
        .into_iter()
        .filter(|side| layout.neighbour(index, *side).is_none())
        .collect();
    if free.is_empty() {
        Side::BOTH.to_vec()
    } else {
        free
    }
}

/// The head of a figure `height` tall with its eyes at `eyes` (meters) in a
/// lower corner of `screen`.
fn pose(screen: Rect, side: Side, height: f32, eyes: f32) -> Pose {
    // The eyes are in the middle of the head. Models differ, so within limits.
    let head_m = (2.0 * (height - eyes)).clamp(height * 0.1, height * 0.5);
    let size = HEAD_SHARE * screen.size().min_element();
    let pixels_per_meter = size / head_m.max(0.01);
    let x = lerp(screen.min.x, screen.max.x, (side.sign() + 1.0) * 0.5);
    let corner = vec2(x, screen.max.y);
    let inwards = vec2(-side.sign(), -1.0);
    let around = Rect::around([corner, corner + inwards * WINDOW * size]);
    // Never the whole screen: Windows would take it for a game.
    let inside = Rect {
        min: screen.min + 1.0,
        max: screen.max,
    };
    Pose {
        head: corner + inwards * INSIDE * size,
        size,
        neck: (height - head_m * 0.5) * pixels_per_meter,
        pixels_per_meter,
        side,
        window: around.intersection(&inside),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{controller, controller_and_rig, near, two_screens};

    const STEP: f32 = 1.0 / 60.0;

    fn play(corner: &mut Corner, c: &mut Controller, seconds: f32) {
        for _ in 0..(seconds / STEP).round() as usize {
            c.update(STEP);
            corner.update(STEP, c);
        }
    }

    #[test]
    fn a_large_head_is_in_the_corner_and_the_rest_outside() {
        let screen = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let p = pose(screen, Side::Right, 1.6, 1.44);
        assert!((p.size - 453.6).abs() < 0.1);
        assert!(screen.contains(p.head) && p.head.x > 1500.0 && p.head.y > 700.0);
        assert!(screen.encloses(&p.window) && p.window != screen);
        assert!(p.window.contains(p.head));
        // The feet are far below.
        assert!(p.neck > 1500.0);
        let left = pose(screen, Side::Left, 1.6, 1.44);
        assert!((left.head.x - (1920.0 - p.head.x)).abs() < 0.1);
        // A strange model does not get endless.
        assert!(
            pose(screen, Side::Left, 1.6, 1.6)
                .pixels_per_meter
                .is_finite()
        );
    }

    #[test]
    fn leans_in_where_no_monitor_follows() {
        assert_eq!(free_sides(&two_screens(), 0), [Side::Right]);
        assert_eq!(free_sides(&two_screens(), 1), [Side::Left]);
    }

    #[test]
    fn comes_and_goes_and_is_as_before() {
        let (mut c, seen) = controller_and_rig();
        let (anchor, window) = (c.anchor, c.space.window());
        let scale = c.space.pixels_per_meter();
        let mut corner = Corner::default();
        corner.start(&mut c);
        play(&mut corner, &mut c, 1.0);
        assert!(!c.visible);
        play(&mut corner, &mut c, 3.5);
        assert!(c.visible && c.space.pixels_per_meter() > scale * 4.0);
        assert!(seen.borrow().tilt < -0.6, "leans to the left");
        let head = corner.head().expect("looks in");
        assert!(c.space.window().encloses(&head));
        // The middle of the head is where it was meant to be.
        let eyes = c.anchor
            + vec2(-1.0, -1.0) * std::f32::consts::FRAC_1_SQRT_2 * 1.5 * c.space.pixels_per_meter();
        assert!(
            eyes.distance(head.center()) < head.size().x * 0.4,
            "{eyes} {head:?}"
        );
        play(&mut corner, &mut c, 9.0);
        assert!(!corner.is_playing());
        assert!(near(c.anchor, anchor) && c.space.pixels_per_meter() == scale);
        assert!(near(c.space.window().min, window.min) && near(c.space.window().max, window.max));
        assert_eq!(seen.borrow().tilt, 0.0);
    }

    #[test]
    fn a_click_sends_it_away() {
        let mut c = controller();
        let mut corner = Corner::default();
        corner.start(&mut c);
        play(&mut corner, &mut c, 4.0);
        corner.shoo();
        play(&mut corner, &mut c, 1.0);
        assert!(!corner.is_playing());
    }

    #[test]
    fn is_back_at_once_if_needed() {
        for after in [0.2, 1.0, 2.5, 5.0] {
            let mut c = controller();
            let (anchor, scale) = (c.anchor, c.space.pixels_per_meter());
            let mut corner = Corner::default();
            corner.start(&mut c);
            play(&mut corner, &mut c, after);
            corner.cancel(&mut c);
            assert!(c.visible && near(c.anchor, anchor));
            assert_eq!(c.space.pixels_per_meter(), scale);
        }
    }
}
