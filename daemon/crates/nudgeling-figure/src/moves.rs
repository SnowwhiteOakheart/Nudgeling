//! Gestures that take the whole body: hips and legs, and acrobatics that turn
//! it upside down. Lengths are in body heights, angles in radians; see
//! [`crate::gesture`] for the axes.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, Quat, Vec3};

use crate::ease::{lerp, smoothstep, wrap_angle};
use crate::gesture::{Gesture, PRONE_WRIST, side, sigh_lift};

/// The body turns around this height.
const CENTER: f32 = 0.53;

/// How the whole body is turned over, and where its center goes meanwhile.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tumble {
    /// Forward.
    pub pitch: f32,
    /// To its right.
    pub roll: f32,
    pub shift: Vec3,
}

impl Tumble {
    /// From the upright body to the turned one, for a body of `height`.
    #[must_use]
    pub fn place(self, height: f32) -> Affine3A {
        let center = Vec3::Y * CENTER * height;
        let turn = Quat::from_rotation_z(self.roll) * Quat::from_rotation_x(self.pitch);
        Affine3A::from_rotation_translation(turn, center + self.shift * height)
            * Affine3A::from_translation(-center)
    }

    /// Away from standing upright: 0..π.
    #[must_use]
    pub fn angle(self) -> f32 {
        wrap_angle(self.pitch.abs() + self.roll.abs()).abs()
    }

    /// How fast it turns over since `before` (radians/s, around the axes of the
    /// body).
    pub(crate) fn speed_since(self, before: Self, delta: f32) -> Vec3 {
        if delta <= 0.0 {
            return Vec3::ZERO;
        }
        let pitch = wrap_angle(self.pitch - before.pitch);
        let roll = wrap_angle(self.roll - before.roll);
        Vec3::new(pitch, 0.0, roll) / delta
    }

    /// Place of the center in a body of `height`.
    pub(crate) fn center(height: f32) -> Vec3 {
        Vec3::Y * CENTER * height
    }

    /// On the way back to standing after it was broken off.
    #[must_use]
    pub fn settled(self, delta: f32) -> Self {
        const TURNS: f32 = 9.0;
        const MOVES: f32 = 2.5;
        let turned = |angle: f32| {
            let angle = wrap_angle(angle);
            angle - angle.clamp(-TURNS * delta, TURNS * delta)
        };
        Self {
            pitch: turned(self.pitch),
            roll: turned(self.roll),
            shift: self.shift - self.shift.clamp_length_max(MOVES * delta),
        }
    }
}

/// How the hips leave their place while the feet stay.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Hips {
    pub(crate) shift: Vec3,
    pub(crate) pitch: f32,
    pub(crate) roll: f32,
}

/// How a leg is turned: forward (negative) and out to its side, and the knee.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Leg {
    pub(crate) pitch: f32,
    pub(crate) out: f32,
    pub(crate) knee: f32,
}

/// It turns its back within this long.
const TURNS_S: f32 = 1.2;
/// One swing of the hips, and one round of hips, head and shoulders (s).
const SWAY_S: f32 = 1.2;
const ROUND_S: f32 = 1.5;
/// Flip: leaves the floor, and lands (s); how high it jumps.
const FLIP_AIR: (f32, f32) = (0.7, 1.45);
const FLIP_HEIGHT: f32 = 0.45;
/// Pirouette: full turns.
const SPINS: f32 = 3.0;
/// The hands of a handstand are so far before the feet, those of a cartwheel
/// this share of its way.
const HANDSTAND_WAY: f32 = 0.45;
/// Finish the half turn before planting the hands.
const FRONT_TURN_S: f32 = 0.7;
/// Then it is upside down (s).
const HANDSTAND_UP_S: f32 = 2.0;
const FRONT_UP_S: f32 = 2.25;
/// How far it gets when it fails: once hardly, then nearly.
const TRIES: (f32, f32) = (1.35, 1.8);
/// A wrist above the floor, before the hand is measured.
pub(crate) const WRIST: f32 = 0.03;
const CARTWHEEL_WAY: f32 = 1.1;

/// There from `from` to `to`, back the same way at the end of `total`.
fn there_and_back(from: f32, to: f32, total: f32, t: f32) -> f32 {
    smoothstep(from, to, t) * smoothstep(from, to, total - t)
}

impl Gesture {
    /// Plays seen from the side, with the more roomy side ahead.
    #[must_use]
    pub const fn is_from_the_side(self) -> bool {
        matches!(
            self,
            Self::PushUps
                | Self::Shoes
                | Self::Kick
                | Self::Backflip
                | Self::Frontflip
                | Self::Handstand
                | Self::HandstandFails
        )
    }

    /// Way of a cartwheel on the screen: -1 left, 1 right, 0 = it is none.
    #[must_use]
    pub const fn wheels_to(self) -> f32 {
        match self {
            Self::CartwheelLeft => -1.0,
            Self::CartwheelRight => 1.0,
            _ => 0.0,
        }
    }

    #[must_use]
    pub const fn tumbles(self) -> bool {
        self.flips() || self.on_its_hands()
    }

    /// Turns over in the air.
    pub(crate) const fn flips(self) -> bool {
        matches!(self, Self::Backflip | Self::Frontflip)
    }

    /// A handstand that works out or not.
    #[must_use]
    pub const fn is_handstand(self) -> bool {
        matches!(
            self,
            Self::Handstand
                | Self::HandstandFront
                | Self::HandstandFails
                | Self::HandstandFrontFails
        )
    }

    /// Turns over with the hands on the floor.
    const fn on_its_hands(self) -> bool {
        self.is_handstand() || matches!(self, Self::CartwheelLeft | Self::CartwheelRight)
    }

    /// Shows a handstand to the viewer, so it turns its back to them first.
    const fn turns_before(self) -> bool {
        matches!(self, Self::HandstandFront | Self::HandstandFrontFails)
    }

    /// From when to when it stands on its hands (s). Whoever plays it may make
    /// this longer or shorter.
    #[must_use]
    pub fn hold(self) -> Option<(f32, f32)> {
        let up = match self {
            Self::Handstand => HANDSTAND_UP_S,
            Self::HandstandFront => FRONT_UP_S,
            _ => return None,
        };
        Some((up, self.duration() - up))
    }

    /// The same handstand, but it does not get up.
    #[must_use]
    pub const fn failing(self) -> Self {
        match self {
            Self::Handstand => Self::HandstandFails,
            Self::HandstandFront => Self::HandstandFrontFails,
            other => other,
        }
    }

    /// Side of the screen it turns to and stays: -1 left, 1 right, 0 = neither.
    #[must_use]
    pub const fn turns_to(self) -> f32 {
        match self {
            Self::TurnLeft => -1.0,
            Self::TurnRight => 1.0,
            _ => 0.0,
        }
    }

    /// When it turns back to the user at the end of showing its back.
    #[must_use]
    pub fn turns_back_at(self) -> f32 {
        self.duration() - TURNS_S
    }

    /// Small steps on the spot at `t`, as it turns.
    #[must_use]
    pub fn steps(self, t: f32) -> bool {
        match self {
            Self::TurnAround | Self::TurnLeft | Self::TurnRight => true,
            Self::ShowBack => t < TURNS_S || t > self.turns_back_at(),
            _ if self.turns_before() => t.min(self.duration() - t) < FRONT_TURN_S,
            _ => false,
        }
    }

    /// Turn around its own axis on top of the facing; ends at full turns.
    #[must_use]
    pub fn turn(self, t: f32) -> f32 {
        match self {
            Self::TurnAround => TAU * smoothstep(0.1, 1.7, t),
            Self::ShowBack => PI * there_and_back(0.1, TURNS_S, self.duration(), t),
            // Pitching forward by pi reverses the face's direction.
            _ if self.turns_before() => PI * there_and_back(0.0, FRONT_TURN_S, self.duration(), t),
            Self::Pirouette => SPINS * TAU * smoothstep(0.8, 3.4, t),
            _ => 0.0,
        }
    }

    /// How far the body is on its way over.
    fn over(self, t: f32) -> f32 {
        match self {
            // There, stays, and back.
            Self::Handstand => PI * there_and_back(0.4, HANDSTAND_UP_S, self.duration(), t),
            Self::HandstandFront => {
                PI * there_and_back(FRONT_TURN_S, FRONT_UP_S, self.duration(), t)
            }
            Self::HandstandFails => tries(t - 0.4),
            Self::HandstandFrontFails => tries(t - FRONT_TURN_S),
            // The second wheel takes the way of the first one back.
            Self::CartwheelLeft | Self::CartwheelRight => {
                TAU * there_and_back(0.3, 1.95, self.duration(), t)
            }
            Self::Backflip | Self::Frontflip => {
                TAU * smoothstep(FLIP_AIR.0 + 0.02, FLIP_AIR.1 - 0.03, t)
            }
            _ => 0.0,
        }
    }

    /// How the body is turned over at `t`.
    #[must_use]
    pub fn tumble(self, t: f32) -> Tumble {
        let over = self.over(t);
        // Folded or with bent knees the hips are lower on the way.
        let up = |dip: f32| 0.1 * (over * 0.5).sin().powi(2) - dip * over.sin().abs();
        match self {
            Self::Backflip => Tumble {
                pitch: -over,
                ..Tumble::default()
            },
            Self::Frontflip => Tumble {
                pitch: over,
                ..Tumble::default()
            },
            _ if self.is_handstand() => {
                let balances = 0.03 * (t * 4.3).sin() * smoothstep(PI - 0.4, PI, over);
                let ahead =
                    self.hands_ahead(over) - HANDSTAND_WAY * (1.0 - smoothstep(0.0, 2.4, over));
                Tumble {
                    pitch: over + balances,
                    roll: 0.0,
                    shift: Vec3::new(0.0, up(0.17), ahead),
                }
            }
            Self::CartwheelLeft | Self::CartwheelRight => {
                let way = self.wheels_to();
                Tumble {
                    pitch: 0.0,
                    roll: -way * over,
                    shift: Vec3::new(way * CARTWHEEL_WAY * over / TAU, up(0.15), 0.0),
                }
            }
            _ => Tumble::default(),
        }
    }

    /// Where a hand is while the body turns over, model space.
    pub(crate) fn tumbling_hand(self, is_left: bool, t: f32, head: Vec3, height: f32) -> Vec3 {
        let out = side(is_left);
        let from_head = |x: f32, y: f32, z: f32| head + Vec3::new(x, y, z) * height;
        if self.flips() {
            // Swings back, up, and then holds the shins.
            let back = smoothstep(0.1, 0.45, t) * (1.0 - smoothstep(0.5, 0.75, t));
            let hold = flip_tuck(t);
            let up =
                from_head(out * 0.12, 0.2, 0.08).lerp(from_head(out * 0.14, -0.42, -0.2), back);
            return up.lerp(from_head(out * 0.08, -0.4, 0.2), hold);
        }
        let floor = if self.is_handstand() {
            Vec3::new(out * 0.1, WRIST, self.hands_ahead(self.over(t)))
        } else {
            Vec3::new(
                self.wheels_to() * CARTWHEEL_WAY * 0.5 + out * 0.12,
                WRIST,
                0.03,
            )
        };
        let floor = self.on_floor(t, floor * height, height);
        from_head(out * 0.14, 0.28, 0.06).lerp(floor, self.hands_down(t))
    }

    /// How far the hands of a handstand are before the place where it stood. Seen
    /// from the front they would be behind the edge it stands on, and look as if
    /// they hovered: there the body comes forward above them, and they with it.
    fn hands_ahead(self, over: f32) -> f32 {
        let comes = if self.turns_before() {
            smoothstep(1.7, 2.7, over)
        } else {
            0.0
        };
        HANDSTAND_WAY * (1.0 - comes)
    }

    /// A place on the floor as seen from the turned body, model space.
    fn on_floor(self, t: f32, at: Vec3, height: f32) -> Vec3 {
        self.tumble(t).place(height).inverse().transform_point3(at)
    }

    /// Lies with its hands on the floor: how firmly, where up is in model space,
    /// and how high the wrists are in [`Self::hand_target`] (body heights).
    pub(crate) fn hands_on_floor(self, t: f32) -> Option<(f32, Vec3, f32)> {
        if self == Self::PushUps {
            let (sin, cos) = self.prone(t).sin_cos();
            return Some((1.0, Vec3::new(0.0, cos, -sin), PRONE_WRIST));
        }
        let down = self.on_its_hands().then(|| self.hands_down(t));
        let up = self.tumble(t).place(1.0).inverse();
        down.filter(|down| *down > 0.0)
            .map(|down| (down, up.transform_vector3(Vec3::Y), WRIST))
    }

    /// How far the body is moved so that the arms carry it: down until they reach
    /// the floor, and up until they are straight.
    pub(crate) fn on_its_arms(self, t: f32) -> (f32, f32) {
        if !self.on_its_hands() {
            return (0.0, 0.0);
        }
        let angle = self.tumble(t).angle();
        (smoothstep(0.9, 1.6, angle), smoothstep(2.0, 2.9, angle))
    }

    /// Bends down until its hands are at the knees.
    pub(crate) fn bows_to_its_knees(self, t: f32) -> f32 {
        there_and_back(0.1, 0.9, self.duration(), t)
    }

    /// How close a hand is to what it touches on its own body.
    pub(crate) fn near(self, t: f32) -> f32 {
        there_and_back(0.45, 0.85, self.duration(), t)
    }

    /// Where a hand is on its way over the skin, from the spot it touches (body
    /// heights, for a body at rest).
    pub(crate) fn goes(self, is_left: bool, t: f32) -> Vec3 {
        let out = side(is_left);
        match self {
            Self::BrushHair => {}
            // On the lower lid, and down with it.
            Self::PullEyelid => {
                let pulls = smoothstep(0.7, 1.1, t) * (1.0 - smoothstep(2.4, 2.8, t));
                return Vec3::new(0.0, -0.01 - 0.006 * pulls, 0.0);
            }
            Self::Facepalm => return Vec3::new(-out * 0.014, 0.034, 0.002),
            _ => return Vec3::ZERO,
        }
        // From the temple behind the ear, and down.
        let back = smoothstep(0.7, 1.5, t);
        let down = smoothstep(1.4, 2.2, t);
        Vec3::new(out * 0.004, 0.03, 0.05).lerp(Vec3::new(0.0, 0.004, -0.022), back)
            + Vec3::new(0.0, -0.045, -0.012) * down
    }

    /// How far a hand is on its way along the skin while it rubs, -1 to 1.
    pub(crate) fn rubs(self, t: f32) -> f32 {
        let strokes = match self {
            Self::TouchArm | Self::TouchNeck | Self::TouchHands => 1.1,
            Self::TouchThighs => 0.8,
            Self::RubBottom => 1.5,
            _ => return 0.0,
        };
        self.near(t) * ((t - 0.85) * strokes * TAU).sin()
    }

    /// How far the hands are on the floor.
    fn hands_down(self, t: f32) -> f32 {
        smoothstep(0.6, 1.3, self.tumble(t).angle())
    }

    /// Fingers and palm of a hand while the body turns over.
    pub(crate) fn tumbling_aim(self, t: f32) -> Option<(Vec3, Vec3)> {
        if !self.on_its_hands() {
            return None;
        }
        let into = self.tumble(t).place(1.0).inverse();
        let down = self.hands_down(t);
        let fingers = Vec3::Y.lerp(into.transform_vector3(Vec3::Z), down);
        let palm = Vec3::Z.lerp(into.transform_vector3(Vec3::NEG_Y), down);
        Some((fingers, palm))
    }

    /// A foot that stays on the floor while the body goes over: how firmly, and
    /// where it is, `rest` being its place while standing. Model space; the
    /// turn makes it flat on the floor.
    pub(crate) fn stands_on(
        self,
        is_left: bool,
        t: f32,
        rest: Vec3,
        height: f32,
    ) -> Option<(Vec3, Quat, f32)> {
        let over = self.over(t);
        let goes = |over: f32| smoothstep(0.0, 0.2, over) * (1.0 - smoothstep(1.6, 2.3, over));
        let (weight, shift) = match self {
            _ if self.is_handstand() && is_left => (goes(over), Vec3::ZERO),
            Self::CartwheelLeft | Self::CartwheelRight => {
                let way = self.wheels_to();
                if is_left == (way > 0.0) {
                    (goes(over), Vec3::ZERO)
                } else {
                    (goes(TAU - over), Vec3::X * way * CARTWHEEL_WAY)
                }
            }
            _ => return None,
        };
        let turn = self.tumble(t).place(height).inverse();
        let at = turn.transform_point3(rest + shift * height);
        (weight > 0.001).then(|| (at, turn.to_scale_rotation_translation().1, weight))
    }

    pub(crate) fn leg(self, is_left: bool, t: f32) -> Leg {
        let over = self.over(t);
        match self {
            Self::Backflip | Self::Frontflip => Leg {
                pitch: -1.9 * flip_tuck(t),
                out: 0.0,
                knee: 2.0 * flip_tuck(t),
            },
            // One goes up first; above, they balance.
            _ if self.is_handstand() => {
                let first = if is_left {
                    0.0
                } else {
                    0.85 * over.sin().max(0.0)
                };
                let above = smoothstep(PI - 0.3, PI, over);
                let swings = 0.22 * side(is_left) * (t * 2.1).sin() * above;
                Leg {
                    pitch: first + swings,
                    out: 0.0,
                    knee: 0.35 * above * (0.5 + 0.5 * side(is_left) * (t * 2.1).sin()),
                }
            }
            Self::CartwheelLeft | Self::CartwheelRight => Leg {
                out: 0.7 * smoothstep(0.0, 0.9, over.min(TAU - over)),
                ..Leg::default()
            },
            // The foot at the other knee.
            Self::Pirouette if !is_left => {
                let up = self.spins(t);
                Leg {
                    pitch: -0.95 * up,
                    out: 0.5 * up,
                    knee: 1.8 * up,
                }
            }
            // The knee bends and the foot goes up behind, wriggling.
            Self::PullLeftFoot | Self::PullRightFoot if is_left == (self == Self::PullLeftFoot) => {
                let up = smoothstep(0.0, 0.28, t) * (1.0 - smoothstep(1.5, 2.1, t));
                let wriggles = (t * 17.0).sin() * (1.0 - smoothstep(0.7, 1.4, t));
                Leg {
                    pitch: -0.22 * up,
                    out: 0.05 * up,
                    knee: (1.45 + 0.14 * wriggles) * up,
                }
            }
            Self::Kick if !is_left => {
                let back = smoothstep(0.1, 0.45, t) * (1.0 - smoothstep(0.5, 0.7, t));
                let up = smoothstep(0.55, 0.8, t) * (1.0 - smoothstep(1.05, 1.7, t));
                Leg {
                    pitch: 0.45 * back - 1.05 * up,
                    out: 0.0,
                    knee: 0.9 * back,
                }
            }
            _ => Leg::default(),
        }
    }

    /// Whether it stands as a dancer does, on one leg.
    fn spins(self, t: f32) -> f32 {
        there_and_back(0.3, 0.9, self.duration(), t)
    }

    pub(crate) fn hips(self, t: f32) -> Hips {
        let w = self.weight(t);
        match self {
            Self::SwayHips => {
                let to = w * (t / SWAY_S * TAU).sin();
                Hips {
                    shift: Vec3::X * 0.055 * to,
                    pitch: 0.0,
                    roll: 0.17 * to,
                }
            }
            Self::CircleHips => {
                let (sin, cos) = (t / ROUND_S * TAU).sin_cos();
                Hips {
                    shift: Vec3::new(0.055 * sin, 0.0, 0.05 * cos) * w,
                    pitch: -0.14 * cos * w,
                    roll: 0.15 * sin * w,
                }
            }
            Self::TouchToes => {
                let down = there_and_back(0.2, 1.2, self.duration(), t);
                Hips {
                    shift: Vec3::new(0.0, -0.01, -0.08) * down,
                    pitch: 0.95 * down,
                    roll: 0.0,
                }
            }
            Self::TouchKnees | Self::CatchBreath => {
                let down = self.bows_to_its_knees(t);
                Hips {
                    shift: Vec3::new(0.0, -0.015, -0.06) * down,
                    pitch: 0.5 * down,
                    roll: 0.0,
                }
            }
            // Over the foot it stands on.
            Self::Pirouette => Hips {
                shift: Vec3::X * 0.035 * self.spins(t),
                ..Hips::default()
            },
            _ => Hips::default(),
        }
    }

    /// How far the upper body bends to its right.
    pub(crate) fn spine_roll(self, t: f32) -> f32 {
        match self {
            Self::BendSideways => 0.5 * self.weight(t) * (t / self.duration() * TAU).sin(),
            // It stays level above the hips.
            _ => -0.85 * self.hips(t).roll,
        }
    }

    /// Shoulders on their way round: up and forward.
    pub(crate) fn shoulder_round(self, t: f32) -> (f32, f32) {
        if self == Self::Sigh {
            // They rise with the breath and drop with it.
            return (0.2 * self.weight(t) * sigh_lift(t).max(-0.4), 0.0);
        }
        if self != Self::CircleShoulders {
            return (0.0, 0.0);
        }
        let (sin, cos) = (t / ROUND_S * TAU).sin_cos();
        let w = self.weight(t);
        (0.24 * w * (1.0 - cos), 0.42 * w * sin)
    }

    /// Turn of the head for the gestures that are about it.
    pub(crate) fn head_move(self, t: f32) -> Vec3 {
        match self {
            // The left of the screen is its right.
            Self::TiltHeadLeft => Vec3::Z * 0.42,
            Self::TiltHeadRight => Vec3::Z * -0.42,
            Self::LookUp => Vec3::X * -0.55,
            Self::LookDown => Vec3::X * 0.5,
            Self::LookLeft => Vec3::Y * -0.95,
            Self::LookRight => Vec3::Y * 0.95,
            // Up again, to the user.
            Self::CatchBreath => Vec3::X * -0.4 * smoothstep(3.2, 4.0, t),
            Self::CircleHead => {
                let (sin, cos) = (t / ROUND_S * TAU).sin_cos();
                Vec3::new(0.3 * cos, 0.0, 0.36 * sin)
            }
            _ => Vec3::ZERO,
        }
    }

    /// Its eyes follow a hand of its own at this moment: `true` the left one.
    #[must_use]
    pub fn watches_hand(self, t: f32) -> Option<bool> {
        let within = |from: f32, to: f32| (from..to).contains(&t);
        match self {
            // Until the finger is there, and when it goes away again.
            Self::TouchNose => (within(0.15, 1.5) || within(2.5, 3.0)).then_some(false),
            Self::TouchBelly => within(0.2, 2.4).then_some(false),
            Self::ShowFind => within(0.3, 2.0).then_some(false),
            Self::TouchShoulders => within(0.2, 1.1).then_some(true),
            Self::TouchArm | Self::TouchHands => within(0.2, 0.8).then_some(false),
            Self::HandsOnHips | Self::ThumbsUp | Self::Victory => {
                within(0.15, 0.85).then_some(false)
            }
            Self::RaiseRightArm => within(0.2, 1.5).then_some(false),
            // What it draws.
            Self::BreatheGlass => within(2.2, 5.0).then_some(false),
            Self::HandOnGlassLeft => within(0.2, 1.3).then_some(true),
            Self::HandOnGlassRight => within(0.2, 1.3).then_some(false),
            Self::RaiseLeftArm => within(0.2, 1.5).then_some(true),
            Self::WiggleFingers if within(0.2, 1.4) => Some(false),
            Self::WiggleFingers => within(1.4, 2.6).then_some(true),
            _ => None,
        }
    }

    /// It blinks when a finger comes this close to its eyes (s).
    #[must_use]
    pub const fn blinks_at(self) -> Option<f32> {
        match self {
            Self::TouchNose | Self::TouchCheeks | Self::TouchEars => Some(0.68),
            _ => None,
        }
    }

    /// How far its eyes are shut below its hands.
    #[must_use]
    pub fn shuts_eyes(self, t: f32) -> f32 {
        match self {
            Self::CoverEyes => there_and_back(0.45, 0.75, self.duration(), t),
            Self::RubEyes => self.weight(t),
            // First they roll, see `antics`.
            Self::Facepalm => smoothstep(2.4, 2.7, t) * (1.0 - smoothstep(3.6, 4.0, t)),
            _ => 0.0,
        }
    }

    /// How far it looks at its left wrist.
    pub(crate) fn watches_wrist(self, t: f32) -> f32 {
        match self {
            Self::CheckTime => smoothstep(0.8, 1.5, t) * (1.0 - smoothstep(3.1, 3.8, t)),
            _ => 0.0,
        }
    }

    /// How far it looks at what catches its eye, instead of where the head goes.
    pub(crate) fn gaze(self, t: f32) -> f32 {
        let away = match self {
            Self::LookUp
            | Self::LookDown
            | Self::LookLeft
            | Self::LookRight
            | Self::TiltHeadLeft
            | Self::TiltHeadRight
            | Self::CircleHead
            | Self::LookAfar
            | Self::TouchToes
            | Self::TouchKnees
            | Self::Shoes
            | Self::Pirouette => self.weight(t),
            // It looks up again before it straightens.
            Self::CatchBreath => self.weight(t) * (1.0 - smoothstep(3.2, 4.0, t)),
            Self::ShowBack => self.turn(t) / PI,
            _ if self.tumbles() => self.weight(t),
            _ => 0.0,
        };
        1.0 - away
    }

    /// How far the clip's feet are held on the floor.
    pub(crate) fn grounded(self, t: f32) -> f32 {
        1.0 - smoothstep(0.0, 0.3, self.tumble(t).angle()).max(flip_tuck_of(self, t))
    }

    /// Height of the feet above the floor during the flip.
    pub(crate) fn flip_hop(t: f32) -> f32 {
        let share = ((t - FLIP_AIR.0) / (FLIP_AIR.1 - FLIP_AIR.0)).clamp(0.0, 1.0);
        FLIP_HEIGHT * 4.0 * share * (1.0 - share)
    }

    /// Winds up before the flip and lands softly.
    pub(crate) fn flip_squat(t: f32) -> f32 {
        let winds_up = 1.2 * smoothstep(0.05, 0.5, t) * (1.0 - smoothstep(0.55, 0.74, t));
        let lands = smoothstep(1.4, 1.53, t) * (1.0 - smoothstep(1.6, 2.25, t));
        winds_up.max(lands)
    }

    /// Hands of the gestures on the hips, up in the air and at the toes; `None`
    /// for all others.
    pub(crate) fn moving_hand(
        self,
        is_left: bool,
        t: f32,
        head: Vec3,
        hips: Vec3,
        height: f32,
    ) -> Option<Vec3> {
        let out = side(is_left);
        let from_head = |x: f32, y: f32, z: f32| head + Vec3::new(x, y, z) * height;
        let from_hips = |x: f32, y: f32, z: f32| hips + Vec3::new(x, y, z) * height;
        Some(match self {
            Self::SwayHips | Self::CircleHips | Self::BendSideways | Self::HandsOnHips => {
                from_hips(out * 0.105, 0.045, 0.035)
            }
            Self::WiggleFingers => from_head(out * 0.17, -0.03, 0.12),
            Self::Kick => from_hips(out * 0.22, 0.14, 0.06),
            Self::PullLeftFoot | Self::PullRightFoot => from_hips(out * 0.13, 0.19, 0.12),
            Self::TouchToes => Vec3::new(out * 0.06, 0.07, 0.1) * height,
            Self::Pirouette => {
                let up = self.spins(t);
                from_hips(out * 0.24, 0.16, 0.1).lerp(from_head(out * 0.045, 0.19, 0.05), up)
            }
            _ if self.tumbles() => self.tumbling_hand(is_left, t, head, height),
            _ => return None,
        })
    }
}

/// How far over it gets in two tries that both fail.
fn tries(t: f32) -> f32 {
    let first = smoothstep(0.0, 0.9, t) * (1.0 - smoothstep(1.1, 1.9, t));
    let second = smoothstep(2.0, 2.9, t) * (1.0 - smoothstep(3.2, 4.4, t));
    TRIES.0 * first + TRIES.1 * second
}

/// How tightly it is rolled up during the flip.
fn flip_tuck(t: f32) -> f32 {
    smoothstep(0.82, 0.98, t) * (1.0 - smoothstep(1.16, 1.38, t))
}

fn flip_tuck_of(gesture: Gesture, t: f32) -> f32 {
    if gesture.flips() { flip_tuck(t) } else { 0.0 }
}

/// Each finger on its own, one after the other.
pub(crate) fn wiggling(t: f32) -> [f32; 5] {
    let mut curls = [0.0; 5];
    let mut phase = 0.0;
    for curl in &mut curls {
        *curl = lerp(0.05, 0.6, 0.5 + 0.5 * (t * 9.0 - phase).sin());
        phase += 0.9;
    }
    curls
}

#[cfg(test)]
mod tests {
    use super::*;
    use Gesture as G;

    const TUMBLES: [G; 6] = [
        G::Backflip,
        G::Frontflip,
        G::Handstand,
        G::HandstandFront,
        G::CartwheelLeft,
        G::CartwheelRight,
    ];

    fn times(gesture: G) -> impl Iterator<Item = f32> {
        (0..1000_u16)
            .map(|i| f32::from(i) * 0.01)
            .take_while(move |t| *t < gesture.duration())
    }

    #[test]
    fn stands_again_where_it_began() {
        for gesture in TUMBLES {
            for t in [0.0, gesture.duration()] {
                let end = gesture.tumble(t);
                assert!(end.angle() < 1e-3, "{gesture:?}");
                assert!(end.shift.length() < 1e-3, "{gesture:?}: {}", end.shift);
            }
            let most = times(gesture).map(|t| gesture.tumble(t).angle());
            assert!(most.fold(0.0, f32::max) > 3.1, "{gesture:?}: upside down");
        }
        assert!(G::Handstand.tumble(3.5).angle() > 3.0, "and stays there");
        assert!(G::Wave.tumble(1.0) == Tumble::default());
        assert!(G::Frontflip.tumble(1.0).pitch > 0.0 && G::Backflip.tumble(1.0).pitch < 0.0);
        for fails in [G::Handstand, G::HandstandFront].map(G::failing) {
            let most = times(fails).map(|t| fails.tumble(t).angle());
            assert!((1.5..2.0).contains(&most.fold(0.0, f32::max)), "{fails:?}");
            assert!(fails.tumble(fails.duration()).angle() < 1e-3);
        }
    }

    #[test]
    fn front_handstand_faces_the_viewer_when_inverted_and_after_landing() {
        let g = G::HandstandFront;
        for t in [0.0, 2.5, 3.5, 5.0, g.duration()] {
            let forward = Quat::from_rotation_y(g.turn(t))
                * g.tumble(t).place(1.0).transform_vector3(Vec3::Z);
            assert!(forward.z > 0.99, "{t}: {forward}");
        }
        for t in times(g).filter(|&t| g.hands_down(t) > 0.0) {
            assert!((g.turn(t) - PI).abs() < 0.001, "turning on planted hands");
        }
    }

    #[test]
    fn settles_when_it_is_broken_off() {
        let mut tumble = G::CartwheelRight.tumble(1.1);
        assert!(tumble.angle() > 1.0);
        for _ in 0..60 {
            tumble = tumble.settled(1.0 / 60.0);
        }
        assert_eq!(tumble, Tumble::default());
    }

    #[test]
    fn keeps_its_back_to_the_user() {
        let back = |t| wrap_angle(G::ShowBack.turn(t)).abs();
        assert!(back(1.3) > 3.1 && back(G::ShowBack.duration() * 0.5) > 3.1);
        assert!(back(G::ShowBack.turns_back_at() - 0.1) > 3.1);
        assert!(back(G::ShowBack.duration()) < 1e-3);
        assert!(G::ShowBack.gaze(5.0) < 1e-3, "looks where it stands");
    }

    #[test]
    fn head_and_hips_go_where_they_should() {
        assert!(G::LookLeft.head_move(1.0).y < -0.5 && G::LookRight.head_move(1.0).y > 0.5);
        assert!(G::LookUp.head_move(1.0).x < 0.0 && G::LookDown.head_move(1.0).x > 0.0);
        let sides = times(G::SwayHips).map(|t| G::SwayHips.hips(t).shift.x);
        let (least, most) = sides.fold((0.0_f32, 0.0_f32), |(a, b), x| (a.min(x), b.max(x)));
        assert!(least < -0.05 && most > 0.05, "to both sides");
    }
}
