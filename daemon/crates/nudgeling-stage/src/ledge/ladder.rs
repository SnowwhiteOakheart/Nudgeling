//! Up onto a window with a ladder: it is pulled out, tips against the corner
//! of the window and carries the figure up. The ladder obeys gravity: only the
//! window holds it. A pure timeline like [`LedgeTrip`](super::LedgeTrip): the
//! controller puts the body where this says.
//!
//! Positions are desktop pixels (y down), distances in body heights.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Prop, PropShape};

use crate::geom::{Rect, lerp, sign, smoothstep};
use crate::space::Space;

use super::SEAT_FACING;

const RAISE_S: f32 = 1.9;
const MOUNT_S: f32 = 0.55;
const OVER_S: f32 = 1.1;
/// The same for a seat right beside the ladder.
const SIT_OVER_S: f32 = 1.4;
/// From so far below the edge it lifts itself onto it.
const HIPS_BELOW: f32 = 0.18;
/// Climbing (body heights/s), and the longest way takes this long (s).
const SPEED: f32 = 0.62;
const CLIMB_S: f32 = 9.0;
/// Its foot is this far away from the window, as a share of the height.
const SLOPE: f32 = 0.28;
const LEAST_AWAY: f32 = 0.3;
/// At a high window it stands steeper: at most so far away.
const MOST_AWAY: f32 = 0.8;
/// It goes on this far above the corner.
const BEYOND: f32 = 0.5;
/// Pulled out it is this long at first.
const SHORT: f32 = 0.5;
const RUNG: f32 = 0.16;
const HALF_WIDTH: f32 = 0.085;
const RAIL: f32 = 0.02;
/// The wrists are this far before it.
const WRIST: f32 = 0.045;
const COLOR: [f32; 3] = [0.78, 0.57, 0.34];
const RUNG_COLOR: [f32; 3] = [0.62, 0.42, 0.23];
/// From its foot to the figure that sets it up, and from the rungs to the
/// middle of the body that climbs.
const STANDS_AT: f32 = 0.24;
const CLIMBS_AT: f32 = 0.17;
/// The figure faces it, its back turned a little to the user.
const FACING: f32 = 1.3;
/// Leaning over further (radians) it slips away below.
const SLIPS: f32 = 0.66;
/// Then nobody holds on any more.
const LETS_GO: f32 = 0.85;
/// Lies on the floor.
const FLAT: f32 = FRAC_PI_2 - 0.02;
/// A window pushes it over at most this fast (radians/s).
const PUSHED: f32 = 3.0;
const GRAVITY: f32 = 9.81;

/// The free upper corner of a window, and how far its side goes down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// The corner.
    pub at: Vec2,
    /// Length of the side.
    pub depth: f32,
}

/// The ladder itself.
#[derive(Debug, Clone)]
pub struct Ladder {
    /// Where it stands on the floor.
    pub base: Vec2,
    /// On which side of the window: -1 left, 1 right.
    pub side: f32,
    /// How far it leans towards the window, 0 = upright (radians).
    pub angle: f32,
    /// The same per second.
    turn: f32,
    length: f32,
    /// How far it is pulled out, `0.0..=1.0`.
    grown: f32,
    /// Height of the figure.
    height: f32,
    /// Seconds since the window last held it, and since that began.
    loose_s: f32,
    held_s: f32,
}

impl Ladder {
    /// For a window with this corner, on the floor at `floor_y`.
    #[must_use]
    pub fn new(corner: Vec2, side: f32, floor_y: f32, height: f32) -> Self {
        let up = floor_y - corner.y;
        let away = foot_distance(up, height);
        Self {
            base: vec2(corner.x + side * away, floor_y),
            side,
            angle: 0.0,
            turn: 0.0,
            length: up.hypot(away) + BEYOND * height,
            grown: 0.0,
            height,
            loose_s: 0.0,
            held_s: 0.0,
        }
    }

    /// The point this far up.
    #[must_use]
    pub fn at(&self, along: f32) -> Vec2 {
        self.base + vec2(-self.side * self.angle.sin(), -self.angle.cos()) * along
    }

    /// Away from it, to where the figure is.
    fn outward(&self) -> Vec2 {
        vec2(self.side * self.angle.cos(), -self.angle.sin())
    }

    fn long(&self) -> f32 {
        lerp(SHORT * self.height, self.length, self.grown)
    }

    /// The angle at which the window holds it, if it does.
    #[must_use]
    pub fn rest(&self, corner: &Corner) -> Option<f32> {
        let away = (self.base.x - corner.at.x) * self.side;
        let up = self.base.y - corner.at.y;
        let angle = if away.hypot(up) <= self.length {
            away.atan2(up)
        } else {
            // Its end touches the side of the window.
            let angle = (away / self.length).clamp(-1.0, 1.0).asin();
            if self.length * angle.cos() < up - corner.depth {
                return None;
            }
            angle
        };
        (angle.abs() <= SLIPS).then_some(angle)
    }

    /// Gravity, and the window that holds or pushes it. `per_meter`: pixels.
    pub fn step(&mut self, delta: f32, corner: Option<&Corner>, per_meter: f32) {
        if delta <= 0.0 {
            return;
        }
        self.turn += 1.5 * GRAVITY * per_meter / self.length * self.angle.sin() * delta;
        let mut angle = self.angle + self.turn * delta;
        self.loose_s += delta;
        if let Some(rest) = corner.and_then(|c| self.rest(c))
            && angle >= rest
        {
            let pushed = ((rest - self.angle) / delta).clamp(-PUSHED, 0.0);
            angle = rest.max(self.angle - PUSHED * delta);
            let bounce = if self.turn > 0.5 {
                -0.12 * self.turn
            } else {
                0.0
            };
            self.turn = bounce.min(pushed);
            self.loose_s = 0.0;
        }
        self.held_s = if self.loose_s > 0.15 {
            0.0
        } else {
            self.held_s + delta
        };
        if angle.abs() >= FLAT {
            angle = FLAT * sign(angle);
            self.turn *= -0.18;
            if self.turn.abs() < 0.25 {
                self.turn = 0.0;
            }
        }
        self.angle = angle;
    }

    /// The window holds it.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.held_s > 0.25
    }

    /// It lies on the floor.
    #[must_use]
    pub fn lies(&self) -> bool {
        self.angle.abs() >= FLAT - 0.01 && self.turn == 0.0
    }

    /// How fast the point this far up moves (pixels/s).
    fn speed(&self, along: f32) -> Vec2 {
        vec2(-self.side * self.angle.cos(), self.angle.sin()) * self.turn * along
    }

    /// Along its rungs, to the left of whoever climbs: x and depth.
    fn across(&self) -> Vec2 {
        let turned = FACING * FRAC_PI_2;
        vec2(turned.cos(), self.side * turned.sin())
    }

    /// Up along it and into it, for hands that hold on; world directions.
    #[must_use]
    pub fn holds(&self) -> (Vec3, Vec3) {
        let up = vec3(-self.side * self.angle.sin(), self.angle.cos(), 0.0);
        let turned = FACING * FRAC_PI_2;
        let ahead = vec3(-self.side * turned.sin(), 0.0, turned.cos());
        ((up + ahead * 0.35).normalize_or(Vec3::Y), ahead)
    }

    /// The left and the right rail this far up; z = depth in body heights.
    fn grips(&self, along: [f32; 2], out: f32, half: f32) -> [Vec3; 2] {
        let across = self.across() * half;
        [(along[0], 1.0), (along[1], -1.0)].map(|(along, left)| {
            let at = self.at(along) + self.outward() * out * self.height;
            vec3(at.x + across.x * left * self.height, at.y, across.y * left)
        })
    }

    /// Everything it takes up now.
    #[must_use]
    pub fn area(&self) -> Rect {
        let room = Vec2::splat(0.12 * self.height);
        let around = Rect::around([self.at(0.0), self.at(self.long())]);
        Rect {
            min: around.min - room,
            max: around.max + room,
        }
    }

    /// What is to be drawn.
    #[must_use]
    pub fn props(&self, alpha: f32, space: &Space) -> Vec<Prop> {
        // Meters per body height.
        let size = self.height / space.pixels_per_meter();
        let long = self.long();
        let world = |at: Vec3| space.screen_to_world(at.truncate(), at.z * size);
        let solid = |shape, transform, [r, g, b]: [f32; 3]| Prop {
            shape,
            transform,
            color: [r, g, b, alpha],
        };
        let [low, high] =
            [0.0, long].map(|along| self.grips([along; 2], 0.0, HALF_WIDTH).map(world));
        let mut props: Vec<Prop> = (low.into_iter().zip(high))
            .map(|(low, high)| {
                let way = high - low;
                let turn = Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y));
                solid(
                    PropShape::Cube,
                    Affine3A::from_scale_rotation_translation(
                        vec3(RAIL * size, way.length(), RAIL * size),
                        turn,
                        (low + high) * 0.5,
                    ),
                    COLOR,
                )
            })
            .collect();
        let mut along = RUNG * self.height;
        while along < long - 0.03 * self.height {
            let [left, right] = self.grips([along; 2], 0.0, HALF_WIDTH).map(world);
            let way = left - right;
            props.push(solid(
                PropShape::Cylinder,
                Affine3A::from_scale_rotation_translation(
                    vec3(RAIL * size, way.length(), RAIL * size),
                    Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y)),
                    (left + right) * 0.5,
                ),
                RUNG_COLOR,
            ));
            along += RUNG * self.height;
        }
        props
    }
}

fn foot_distance(up: f32, height: f32) -> f32 {
    (SLOPE * up).clamp(LEAST_AWAY * height, MOST_AWAY * height)
}

/// How far from the corner the figure stands to set it up.
#[must_use]
pub fn stand_distance(up: f32, height: f32) -> f32 {
    foot_distance(up, height) + STANDS_AT * height
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Pulls the ladder out.
    Raise,
    /// Lets it tip against the window.
    Tip,
    Mount,
    Climb,
    /// From the ladder onto the window.
    Over,
}

/// How it goes on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    /// Still at it.
    Goes,
    /// Stands on the window.
    IsUp,
    /// Sits on it already.
    Sits,
    /// Falls from the ladder this fast (pixels/s).
    Falls(Vec2),
    /// The ladder is of no use here.
    GivesUp,
}

/// The figure with its ladder.
#[derive(Debug, Clone)]
pub struct LadderClimb {
    /// Its ladder.
    pub ladder: Ladder,
    phase: Phase,
    time: f32,
    /// Its feet when it sits right beside the ladder, from the corner. Else it
    /// gets onto its feet up there.
    seat: Option<Vec2>,
    /// How far up the feet are.
    way: f32,
    /// Where the feet were when the phase began; at last from the corner.
    from: Vec2,
    /// Where the body is and what it does; see `Rig`.
    pub feet: Vec2,
    pub state: BodyState,
    pub facing: f32,
    pub tilt: f32,
    pub crouch: f32,
    /// Left and right; z = depth in body heights.
    pub hands: [Vec3; 2],
    pub hand_weight: f32,
    pub soles: [Vec3; 2],
    pub sole_weight: f32,
    /// Where it looks.
    pub look: Vec2,
}

impl LadderClimb {
    /// It stands at `feet` and begins. `seat`: where its feet hang, seen from
    /// the corner, if it sits down right beside the ladder.
    #[must_use]
    pub fn new(ladder: Ladder, feet: Vec2, seat: Option<Vec2>) -> Self {
        Self {
            phase: Phase::Raise,
            time: 0.0,
            seat,
            way: 0.0,
            from: feet,
            feet,
            state: BodyState::Idle,
            facing: -ladder.side,
            tilt: 0.0,
            crouch: 0.0,
            hands: [Vec3::ZERO; 2],
            hand_weight: 0.0,
            soles: [Vec3::ZERO; 2],
            sole_weight: 0.0,
            look: feet,
            ladder,
        }
    }

    /// Its feet are off the floor.
    #[must_use]
    pub fn is_on_it(&self) -> bool {
        matches!(self.phase, Phase::Mount | Phase::Climb | Phase::Over)
    }

    /// The ladder no longer leans on anything while it is on it.
    #[must_use]
    pub fn is_tipping(&self) -> bool {
        self.phase != Phase::Over && self.is_on_it() && self.ladder.loose_s > 0.15
    }

    /// One step; `corner`: `None` = the window is gone.
    pub fn update(&mut self, delta: f32, corner: Option<&Corner>, per_meter: f32) -> Outcome {
        self.time += delta;
        self.crouch = 0.0;
        self.sole_weight = 0.0;
        let h = self.ladder.height;
        if self.phase == Phase::Raise {
            let Some(corner) = corner else {
                return Outcome::GivesUp;
            };
            self.raise(corner);
            if self.time >= RAISE_S {
                let rest = self.ladder.rest(corner);
                if rest.is_none_or(|rest| rest < 0.08) {
                    return Outcome::GivesUp;
                }
                self.ladder.turn = 0.3;
                self.go(Phase::Tip);
            }
            return Outcome::Goes;
        }
        self.ladder.step(delta, corner, per_meter);
        if self.is_on_it() && self.phase != Phase::Over && self.ladder.angle.abs() > LETS_GO {
            return Outcome::Falls(self.ladder.speed(self.way + 0.5 * h));
        }
        match self.phase {
            Phase::Raise => {}
            Phase::Tip => {
                self.hands = self.ladder.grips([0.7 * h, 0.8 * h], WRIST, HALF_WIDTH);
                self.hand_weight = 1.0 - smoothstep(0.04, 0.16, self.ladder.angle);
                self.look = self.ladder.at(self.ladder.long());
                if self.ladder.is_held() {
                    self.go(Phase::Mount);
                } else if self.ladder.angle.abs() > SLIPS {
                    return Outcome::GivesUp;
                }
            }
            Phase::Mount => {
                let share = smoothstep(0.0, 1.0, self.time / MOUNT_S);
                self.hold_on(share);
                self.feet = self.from.lerp(self.feet, share);
                self.tilt *= share;
                self.facing = lerp(-self.ladder.side, self.facing, share);
                if share < 0.3 {
                    self.state = BodyState::Idle;
                }
                if self.time >= MOUNT_S {
                    self.go(Phase::Climb);
                }
            }
            Phase::Climb => {
                let top = corner.map_or(f32::INFINITY, |c| self.ladder.base.distance(c.at));
                // Its hips are almost beside the edge, or its feet.
                let below = self.seat.map_or(0.1 * h, |seat| seat.y + HIPS_BELOW * h);
                let end = top - below;
                if self.ladder.is_held() {
                    let speed = (SPEED * h).max(top.min(self.ladder.length) / CLIMB_S);
                    self.way = (self.way + speed * delta).min(end).max(0.0);
                }
                self.hold_on(1.0);
                if let Some(corner) = corner.filter(|_| self.way >= end) {
                    self.go(Phase::Over);
                    self.from = self.feet - corner.at;
                } else if self.ladder.is_held() && self.way > self.ladder.length - 0.4 * h {
                    // The window is higher than the ladder by now.
                    return Outcome::GivesUp;
                }
            }
            Phase::Over => {
                let Some(corner) = corner else {
                    return Outcome::Falls(Vec2::ZERO);
                };
                if let Some(seat) = self.seat {
                    self.sit_over(corner.at, seat);
                    if self.time >= SIT_OVER_S {
                        return Outcome::Sits;
                    }
                    return Outcome::Goes;
                }
                self.step_over(corner);
                if self.time >= OVER_S {
                    return Outcome::IsUp;
                }
            }
        }
        Outcome::Goes
    }

    fn go(&mut self, next: Phase) {
        self.phase = next;
        self.time = 0.0;
        self.from = self.feet;
    }

    /// Pushes the ladder up hand over hand.
    fn raise(&mut self, corner: &Corner) {
        let h = self.ladder.height;
        let share = self.time / RAISE_S;
        self.ladder.grown = smoothstep(0.12, 0.92, share);
        // A long one sways.
        self.ladder.angle = 0.014 * (self.time * 5.0).sin() * self.ladder.grown;
        let push = self.time * TAU / 0.75;
        let [left, right] = [push, push + PI].map(|beat| (0.66 + 0.1 * beat.sin()) * h);
        self.hands = self.ladder.grips([left, right], WRIST, HALF_WIDTH);
        self.hand_weight = smoothstep(0.0, 0.14, share);
        self.crouch = 0.12 * (1.0 - self.ladder.grown);
        self.look = corner.at;
    }

    /// Hands and feet on the rungs, each one moves on by two of them.
    fn hold_on(&mut self, weight: f32) {
        let h = self.ladder.height;
        let step = 2.0 * RUNG * h;
        let moved = |phase: f32| {
            let steps = self.way / step + phase;
            (steps.floor() + smoothstep(0.55, 1.0, steps.fract()) - phase) * step
        };
        // Not beyond the last rung.
        let last = ((self.ladder.length / (RUNG * h)).floor() - 1.0) * RUNG * h;
        let hands = [moved(0.0) + 6.0 * RUNG * h, moved(0.5) + 6.0 * RUNG * h];
        self.hands =
            (self.ladder).grips(hands.map(|along| along.min(last)), WRIST, HALF_WIDTH * 0.8);
        self.hand_weight = weight;
        // The ankle is above the rung.
        let up = RUNG * h + 0.035 * h;
        let soles = [moved(0.5) + up, moved(0.0) + up];
        self.soles = self.ladder.grips(soles, 0.055, 0.05);
        self.sole_weight = weight;
        self.state = BodyState::Climb;
        self.feet = self.ladder.at(self.way) + self.ladder.outward() * CLIMBS_AT * h;
        self.facing = -self.ladder.side * FACING;
        self.tilt = -self.ladder.side * self.ladder.angle;
        self.look = self.ladder.at(self.way + 1.6 * h);
    }

    /// From the rungs sideways onto the edge, and its legs follow.
    fn sit_over(&mut self, corner: Vec2, seat: Vec2) {
        let h = self.ladder.height;
        let share = (self.time / SIT_OVER_S).clamp(0.0, 1.0);
        self.hold_on(1.0);
        let over = smoothstep(0.1, 0.9, share);
        let lift = (share * PI).sin() * 0.05 * h;
        self.feet = corner + self.from.lerp(seat, over) - vec2(0.0, lift);
        self.tilt *= 1.0 - over;
        self.facing = -self.ladder.side * lerp(FACING, SEAT_FACING, over);
        self.hand_weight = 1.0 - smoothstep(0.5, 0.8, share);
        self.sole_weight = 1.0 - smoothstep(0.05, 0.3, share);
        if share > 0.2 {
            self.state = BodyState::Sit;
        }
        self.look = corner + vec2(-self.ladder.side * h, 0.0);
    }

    /// Onto the window, a hand still on the ladder.
    fn step_over(&mut self, corner: &Corner) {
        let h = self.ladder.height;
        let share = (self.time / OVER_S).clamp(0.0, 1.0);
        self.hold_on(1.0);
        let to = vec2(-self.ladder.side * 0.2 * h, 0.0);
        let rise = smoothstep(0.0, 0.55, share);
        let arc = (share * PI).sin() * 0.07 * h;
        self.feet = corner.at
            + vec2(
                lerp(self.from.x, to.x, smoothstep(0.2, 0.95, share)),
                lerp(self.from.y, to.y, rise) - arc,
            );
        self.tilt *= 1.0 - smoothstep(0.1, 0.8, share);
        self.facing = -self.ladder.side * lerp(FACING, 1.0, share);
        self.crouch = 0.6 * (share * PI).sin();
        self.hand_weight = 1.0 - smoothstep(0.45, 0.75, share);
        self.sole_weight = 1.0 - smoothstep(0.0, 0.2, share);
        if share > 0.35 {
            self.state = BodyState::Idle;
        }
        self.look = corner.at + vec2(-self.ladder.side * h, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const H: f32 = 300.0;
    const PER_METER: f32 = 190.0;

    fn corner(x: f32, y: f32) -> Corner {
        Corner {
            at: vec2(x, y),
            depth: 400.0,
        }
    }

    fn begun(side: f32) -> LadderClimb {
        let ladder = Ladder::new(vec2(1000.0, 400.0), side, 1040.0, H);
        let feet = ladder.base + vec2(side * STANDS_AT * H, 0.0);
        LadderClimb::new(ladder, feet, None)
    }

    /// Climbs for `seconds` or until something happens.
    fn run(climb: &mut LadderClimb, seconds: f32, corner: Option<&Corner>) -> Outcome {
        let mut time = 0.0;
        while time < seconds {
            let outcome = climb.update(DT, corner, PER_METER);
            if outcome != Outcome::Goes {
                return outcome;
            }
            time += DT;
        }
        Outcome::Goes
    }

    #[test]
    fn climbs_up_on_both_sides_without_a_jump() {
        for side in [-1.0, 1.0] {
            let mut climb = begun(side);
            let at = corner(1000.0, 400.0);
            let mut before = climb.feet;
            let mut seconds = 0.0;
            loop {
                let outcome = climb.update(DT, Some(&at), PER_METER);
                assert!(climb.feet.distance(before) < 0.05 * H, "{side} {seconds}");
                before = climb.feet;
                seconds += DT;
                if outcome == Outcome::IsUp {
                    break;
                }
                assert_eq!(outcome, Outcome::Goes, "{seconds}");
                assert!(seconds < 20.0);
            }
            assert!((climb.feet.y - 400.0).abs() < 1.0, "{}", climb.feet);
            assert!((climb.feet.x - 1000.0) * side < 0.0, "on the window");
        }
    }

    #[test]
    fn sits_down_right_beside_the_ladder() {
        let at = corner(1000.0, 400.0);
        let mut climb = begun(-1.0);
        climb.seat = Some(vec2(75.0, 140.0));
        let (mut before, mut highest) = (climb.feet, f32::INFINITY);
        loop {
            let outcome = climb.update(DT, Some(&at), PER_METER);
            assert!(climb.feet.distance(before) < 0.05 * H);
            before = climb.feet;
            highest = highest.min(climb.feet.y);
            if outcome == Outcome::Sits {
                break;
            }
            assert_eq!(outcome, Outcome::Goes);
        }
        assert!(climb.feet.distance(vec2(1075.0, 540.0)) < 1.0);
        assert!(highest > 500.0, "never stands up there: {highest}");
        assert_eq!(climb.state, BodyState::Sit);
        assert!((climb.facing - SEAT_FACING).abs() < 0.01);
    }

    #[test]
    fn stands_steeper_at_a_high_window() {
        assert!((stand_distance(600.0, H) - (168.0 + STANDS_AT * H)).abs() < 0.1);
        let most = (MOST_AWAY + STANDS_AT) * H;
        assert!((stand_distance(1400.0, H) - most).abs() < 0.1);
    }

    #[test]
    fn rides_along_a_little_and_falls_if_the_window_goes_far() {
        let mut climb = begun(1.0);
        assert_eq!(
            run(&mut climb, 6.0, Some(&corner(1000.0, 400.0))),
            Outcome::Goes
        );
        assert!(climb.is_on_it());
        // A little to and fro.
        let angle = climb.ladder.angle;
        let near = corner(960.0, 400.0);
        assert_eq!(run(&mut climb, 1.0, Some(&near)), Outcome::Goes);
        assert!(climb.ladder.angle > angle && climb.ladder.is_held());
        let Outcome::Falls(speed) = run(&mut climb, 5.0, Some(&corner(300.0, 400.0))) else {
            panic!("nothing holds it");
        };
        assert!(
            speed.x < -50.0 && speed.y > 0.0,
            "to where the window was: {speed}"
        );
        for _ in 0..240 {
            climb.ladder.step(DT, None, PER_METER);
        }
        assert!(climb.ladder.lies());
    }

    #[test]
    fn a_window_pushes_it_over_to_the_other_side() {
        let mut climb = begun(1.0);
        let _ = run(&mut climb, 6.0, Some(&corner(1000.0, 400.0)));
        let mut x = 1000.0;
        let outcome = loop {
            x += 900.0 * DT;
            let outcome = climb.update(DT, Some(&corner(x, 400.0)), PER_METER);
            if outcome != Outcome::Goes {
                break outcome;
            }
            assert!(x < 9000.0);
        };
        assert!(
            matches!(outcome, Outcome::Falls(speed) if speed.x > 50.0),
            "{outcome:?}"
        );
    }

    #[test]
    fn gives_up_without_a_window() {
        let mut climb = begun(-1.0);
        assert_eq!(
            run(&mut climb, 0.5, Some(&corner(1000.0, 400.0))),
            Outcome::Goes
        );
        assert_eq!(run(&mut climb, 1.0, None), Outcome::GivesUp);
        // It went away while the ladder was pulled out.
        let mut climb = begun(-1.0);
        assert_eq!(
            run(&mut climb, 9.0, Some(&corner(3000.0, 400.0))),
            Outcome::GivesUp
        );
    }
}
