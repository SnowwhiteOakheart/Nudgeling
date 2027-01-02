//! Two figures throw a ball to each other. Every throw comes from the daemon
//! and is the same on both stages: each moves its own hands, and the one of the
//! figure that lives here draws the ball.

use std::f32::consts::PI;

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::rig::Prop;
use nudgeling_protocol::{BallRole, BallThrow};

use crate::ball::ball;
use crate::controller::Controller;
use crate::geom::{Rect, Rng, from_point, smoothstep};

/// Palms in front of the body, in body heights.
const AHEAD: f32 = 0.21;
/// How high the ball flies, as a share of the way.
const HIGH: f32 = 0.42;
const FACING: f32 = 0.6;
/// What nobody caught falls down (body-independent: ball radii per s²).
const FALLS: f32 = 95.0;
const BOUNCE: f32 = 0.5;

const HOLD_S: f32 = BallThrow::HOLD_MS as f32 / 1000.0;
const FLIGHT_S: f32 = BallThrow::FLIGHT_MS as f32 / 1000.0;

#[derive(Debug, Default)]
pub struct Toss {
    throw: Option<BallThrow>,
    time: f32,
    /// Its hands are at the ball from the throw before.
    holds: bool,
    design: usize,
    rng: Rng,
    props: Vec<Prop>,
    has_hands: bool,
}

/// Where the ball is, desktop pixels.
fn way(throw: &BallThrow, time: f32) -> Vec2 {
    let (from, to) = (from_point(throw.from), from_point(throw.to));
    let radius = throw.radius_px as f32;
    if time < HOLD_S {
        // Swings back a little before the throw.
        let swing = smoothstep(HOLD_S - 0.35, HOLD_S - 0.05, time)
            * (1.0 - smoothstep(HOLD_S - 0.05, HOLD_S, time));
        return from + vec2(-(to.x - from.x).signum() * 0.8, 1.4) * radius * swing;
    }
    let share = (time - HOLD_S) / FLIGHT_S;
    let high = (to.x - from.x).abs() * HIGH;
    if share <= 1.0 {
        return from.lerp(to, share) - Vec2::Y * high * (PI * share).sin();
    }
    if throw.is_caught {
        return to;
    }
    // Past the hands, down to the floor and on for a while.
    let late = time - HOLD_S - FLIGHT_S;
    let speed = (to.x - from.x) / FLIGHT_S;
    let x = to.x + speed * 0.35 * (1.0 - (-late * 1.8).exp());
    let (floor, gravity) = (throw.floor_y as f32 - radius, FALLS * radius);
    let (mut y, mut down, mut left) = (to.y, high * PI / FLIGHT_S, late);
    for _ in 0..4 {
        // Until it touches the floor.
        let depth = (floor - y).max(0.0);
        let lands = (-down + (down * down + 2.0 * gravity * depth).sqrt()) / gravity;
        if left < lands {
            return vec2(x, y + down * left + gravity * left * left * 0.5);
        }
        left -= lands;
        down = -(down + gravity * lands) * BOUNCE;
        y = floor;
    }
    vec2(x, floor)
}

impl Toss {
    pub fn set(&mut self, throw: Option<BallThrow>) {
        if self.throw.is_none() && throw.is_some() {
            self.design = self.rng.pick(4);
        }
        self.holds = self.throw.is_some_and(|t| t.role == BallRole::Catches);
        self.throw = throw;
        self.time = 0.0;
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.throw.is_some()
    }

    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// What the window has to show, desktop pixels.
    #[must_use]
    pub fn area(&self) -> Option<Rect> {
        let throw = self.throw.as_ref()?;
        let (from, to) = (from_point(throw.from), from_point(throw.to));
        let high = Vec2::Y * (to.x - from.x).abs() * HIGH;
        let on = (to - from) * 0.4;
        let floor = vec2(to.x, throw.floor_y as f32);
        let all = Rect::around([from - high, to - high, from - on, to + on, floor]);
        Some(all.grow(throw.radius_px as f32 * 2.0))
    }

    /// `is_guest`: the other stage draws the ball.
    pub fn update(&mut self, delta: f32, is_guest: bool, allowed: bool, c: &mut Controller) {
        self.props.clear();
        let Some(throw) = self.throw.as_ref() else {
            self.lets_go(c);
            return;
        };
        self.time += delta;
        let time = self.time;
        let z = AHEAD * c.rig().height();
        let at = way(throw, time);
        let radius = throw.radius_px as f32 / c.space.pixels_per_meter().max(1.0);
        let world = c.space.screen_to_world(at, z);
        if !is_guest {
            let grown = if self.holds || throw.role != BallRole::Throws {
                1.0
            } else {
                smoothstep(0.0, 0.25, time)
            };
            let rolled = (at.x - throw.from.x as f32) / throw.radius_px.max(1) as f32;
            self.props = ball(world, radius * grown, rolled * 0.6, self.design);
        }
        let has_hands = c.is_free() || c.sits_at_ease();
        if !allowed || !has_hands || c.is_walking() || !c.visible {
            self.lets_go(c);
            return;
        }
        let arrives = HOLD_S + FLIGHT_S;
        let reaches = smoothstep(arrives - 0.55, arrives - 0.12, time);
        let (hands, weight) = match throw.role {
            BallRole::Throws => {
                let takes = if self.holds {
                    1.0
                } else {
                    smoothstep(0.0, 0.3, time)
                };
                let after = 1.0 - smoothstep(HOLD_S + 0.1, HOLD_S + 0.5, time);
                let held = if time < HOLD_S {
                    at
                } else {
                    from_point(throw.from)
                };
                (held, takes * after)
            }
            BallRole::Catches => (from_point(throw.to), reaches),
            BallRole::Misses => {
                let gives_up = 1.0 - smoothstep(arrives + 0.1, arrives + 0.6, time);
                (from_point(throw.to), reaches * gives_up)
            }
        };
        let middle = c.space.screen_to_world(hands, z);
        let other = match throw.role {
            BallRole::Throws => throw.to,
            _ => throw.from,
        };
        let side = if other.x as f32 > c.anchor.x {
            1.0
        } else {
            -1.0
        };
        // One hand on each side of the ball, seen from the body.
        let across = Vec3::new((side * FACING).cos(), 0.0, -(side * FACING).sin()) * radius;
        self.has_hands = true;
        c.rig_mut().set_facing(side * FACING);
        c.rig_mut().set_look_target(world, 1.0);
        c.rig_mut()
            .set_hand_targets(middle + across, middle - across, weight);
    }

    fn lets_go(&mut self, c: &mut Controller) {
        if std::mem::take(&mut self.has_hands) {
            c.rig_mut().set_facing(0.0);
            c.rig_mut().set_look_target(Vec3::ZERO, 0.0);
            c.rig_mut().set_hand_targets(Vec3::ZERO, Vec3::ZERO, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller_and_rig;
    use nudgeling_protocol::ScreenPoint;

    fn throw(role: BallRole, is_caught: bool, c: &Controller) -> BallThrow {
        let at = |x: f32| ScreenPoint::new((c.anchor.x + x) as i32, c.anchor.y as i32 - 150);
        BallThrow {
            role,
            from: at(30.0),
            to: at(400.0),
            floor_y: c.anchor.y as i32,
            radius_px: 16,
            is_caught,
        }
    }

    #[test]
    fn flies_in_an_arc_and_falls_if_nobody_catches_it() {
        let (c, _) = controller_and_rig();
        let caught = throw(BallRole::Throws, true, &c);
        let (from, to) = (from_point(caught.from), from_point(caught.to));
        let end = HOLD_S + FLIGHT_S;
        assert_eq!(way(&caught, 0.0), from);
        assert!(way(&caught, HOLD_S + FLIGHT_S * 0.5).y < from.y - 100.0);
        assert!(way(&caught, end - 0.001).distance(to) < 4.0);
        assert_eq!(way(&caught, end + 1.0), to);
        let missed = BallThrow {
            is_caught: false,
            ..caught
        };
        let mut before = way(&missed, end);
        for i in 1..200u8 {
            let at = way(&missed, end + f32::from(i) * 0.02);
            assert!(at.y <= c.anchor.y - 15.9, "never below the floor: {at}");
            assert!(at.distance(before) < 40.0, "it does not jump: {at}");
            before = at;
        }
        assert!((before.y - (c.anchor.y - 16.0)).abs() < 2.0 && before.x > to.x);
    }

    #[test]
    fn the_hands_throw_and_catch() {
        let (mut c, seen) = controller_and_rig();
        let mut toss = Toss::default();
        let play = |toss: &mut Toss, c: &mut Controller, seconds: f32, guest| {
            for _ in 0..(seconds * 60.0) as u16 {
                toss.update(1.0 / 60.0, guest, true, c);
            }
        };
        toss.set(Some(throw(BallRole::Throws, true, &c)));
        play(&mut toss, &mut c, 0.6, false);
        assert!(seen.borrow().hands.2 > 0.9 && !toss.props().is_empty());
        assert!(seen.borrow().facing > 0.3);
        play(&mut toss, &mut c, HOLD_S + 0.2, false);
        assert!(seen.borrow().hands.2 < 0.1, "it let go");
        toss.set(Some(throw(BallRole::Catches, true, &c)));
        play(&mut toss, &mut c, HOLD_S, true);
        assert!(seen.borrow().hands.2 < 0.1 && toss.props().is_empty());
        play(&mut toss, &mut c, FLIGHT_S + 0.1, true);
        assert!(seen.borrow().hands.2 > 0.9);
        // Its own throw begins where it caught the ball.
        toss.set(Some(throw(BallRole::Throws, true, &c)));
        play(&mut toss, &mut c, 0.05, true);
        assert!(seen.borrow().hands.2 > 0.9);
        toss.set(None);
        play(&mut toss, &mut c, 0.1, true);
        assert_eq!(seen.borrow().hands.2, 0.0);
        assert!(toss.area().is_none() && !toss.is_playing());
    }
}
