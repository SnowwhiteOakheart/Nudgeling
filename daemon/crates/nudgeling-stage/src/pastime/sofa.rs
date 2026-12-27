//! An evening on the sofa: a two-seater, a television beside it, a remote
//! control and popcorn. Alone the figure sits or lies there. With a friend each
//! stage draws the half its own figure sits on, so that nobody is behind the
//! furniture in the other one's window; the one who is nearer draws the set.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Grip, Prop, PropShape};
use nudgeling_protocol::{Film, HorizontalDirection, LookTarget, Show};

use super::films;
use super::{
    AHEAD, BRASS, Body, EATS_S, Pose, around_bucket, bites, blend, part, popcorn, snack_hand,
    thrill,
};
use crate::controller::Controller;
use crate::geom::{Rect, Rng, lerp, smoothstep, to_point};

/// From the middle of the sofa to the middle of a seat, in body heights as all
/// that follows.
const SEAT: f32 = 0.23;
/// Half of it without and with its arms.
const INSIDE: f32 = 0.46;
const OUTSIDE: f32 = 0.545;
/// The cushion of a shared one above the floor.
const SEAT_TOP: f32 = 0.235;
/// Alone, the feet of the figure are just above the floor.
const FEET: f32 = 0.012;
/// Thighs sink in so far, as in the armchair.
const SINKS: f32 = 0.84;
/// Middle of the television from the middle of the sofa, and how far it is
/// turned away from the viewer.
const SET_AT: Vec2 = Vec2::new(1.02, 0.1);
const SET_TURNS: f32 = 0.92;
const SET_WIDE: f32 = 0.52;
const SET_HIGH: f32 = 0.38;

/// The remote control is out so long (s); the picture comes in between.
const REMOTE_S: f32 = 3.2;
const ON_S: f32 = 1.9;
/// After the popcorn the hands lie in the lap for a while.
const RESTS_S: f32 = 50.0;
/// Looks at the friend beside it this often, and so long (s).
const GLANCES_S: f32 = 19.0;
const GLANCED_S: f32 = 2.4;

const WALNUT: [f32; 4] = [0.32, 0.15, 0.14, 1.];
const FRAME: [f32; 4] = [0.10, 0.30, 0.36, 1.];
const VELVET: [f32; 4] = [0.16, 0.45, 0.50, 1.];
const LIGHT: [f32; 4] = [0.22, 0.54, 0.58, 1.];
const CORAL: [f32; 4] = [0.93, 0.47, 0.38, 1.];
const CREAM: [f32; 4] = [0.97, 0.90, 0.78, 1.];
const BLACK: [f32; 4] = [0.07, 0.08, 0.11, 1.];

/// How it makes itself comfortable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Posture {
    Sits,
    /// On its back against the arm of the sofa.
    Reclines,
    /// The chin in its hands.
    Belly,
}

impl Posture {
    pub(super) const ALL: [Self; 3] = [Self::Sits, Self::Reclines, Self::Belly];
}

/// Any film, on the side where there is room for it.
pub(super) fn anything(rng: &mut Rng, c: &Controller) -> Show {
    Show {
        film: Film::ALL[rng.pick(Film::ALL.len())],
        side: if c.roomier_side() < 0.0 {
            HorizontalDirection::Left
        } else {
            HorizontalDirection::Right
        },
    }
}

#[derive(Debug)]
pub(super) struct Sofa {
    show: Show,
    posture: Posture,
    /// Foot of its middle on the desktop if it is shared.
    shared: Option<Vec2>,
    /// From the figure to the middle, in units of the sofa: -1 or 1 times [`SEAT`].
    to_middle: f32,
    /// One of its body heights in the world.
    unit: f32,
}

impl Sofa {
    pub(super) fn new(show: Show, shared: Option<Vec2>, posture: Posture, c: &Controller) -> Self {
        let mut sofa = Self {
            show,
            posture: if shared.is_some() {
                Posture::Sits
            } else {
                posture
            },
            shared,
            to_middle: 0.0,
            unit: c.rig().height(),
        };
        sofa.settle(c);
        sofa
    }

    /// The figure is where it will sit.
    pub(super) fn settle(&mut self, c: &Controller) {
        let height = c.rig().height();
        self.unit = height;
        self.to_middle = match (self.shared, self.posture) {
            (Some(middle), _) => {
                // Both are equally far from the middle and so get the same size.
                let way = middle.x - c.anchor.x;
                let unit = way.abs() / SEAT / c.space.pixels_per_meter();
                self.unit = unit.clamp(height * 0.65, height * 1.45);
                SEAT.copysign(way)
            }
            // On the half that is farther away from the television.
            (None, Posture::Sits) => SEAT * self.side(),
            (None, Posture::Reclines) => 0.03 * self.side(),
            (None, Posture::Belly) => 0.06 * self.side(),
        };
    }

    /// Where it goes first, alone and too close to the edge of its screen.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn steps_to(&self, c: &Controller) -> Option<f32> {
        if self.shared.is_some() {
            return None;
        }
        let layout = &c.space.layout;
        let screen = layout.screens()[layout.index_at(c.anchor)].rect;
        let (left, right) = (screen.x as f32, (screen.x + screen.width) as f32);
        let area = self.area(c);
        let (before, after) = (c.anchor.x - area.min.x, area.max.x - c.anchor.x);
        if before + after > right - left {
            return None;
        }
        let x = c.anchor.x.clamp(left + before, right - after);
        ((x - c.anchor.x).abs() > c.height_px() * 0.05).then_some(x)
    }

    /// Side of the television: -1 left, 1 right.
    #[allow(clippy::cast_precision_loss)]
    pub(super) const fn side(&self) -> f32 {
        self.show.side.sign() as f32
    }

    /// It is the one beside the television, or alone.
    fn has_set(&self) -> bool {
        self.shared.is_none() || self.to_middle * self.side() < 0.0
    }

    pub(super) const fn state(&self) -> BodyState {
        match self.posture {
            Posture::Sits => BodyState::Sit,
            Posture::Reclines => BodyState::Recline,
            Posture::Belly => BodyState::LieOnBelly,
        }
    }

    /// Its hands have something to do; lying they are where they are.
    pub(super) const fn has_hands(&self) -> bool {
        matches!(self.posture, Posture::Sits)
    }

    pub(super) fn facing(&self) -> f32 {
        self.side()
            * match self.posture {
                Posture::Sits => 0.3,
                Posture::Reclines => 0.86,
                Posture::Belly => 0.88,
            }
    }

    /// Top of the cushion above the floor, in its units.
    fn top(&self, c: &Controller) -> f32 {
        if self.shared.is_some() {
            SEAT_TOP
        } else {
            (c.rig().seat_height() / c.rig().height() + FEET) * SINKS
        }
    }

    /// How far the figure is above the floor (m).
    pub(super) fn lifts(&self, c: &Controller) -> f32 {
        let top = self.top(c) * self.unit;
        match self.posture {
            Posture::Sits => (top / SINKS - c.rig().seat_height()).max(0.0),
            Posture::Reclines | Posture::Belly => top,
        }
    }

    /// The set in units of the sofa from its middle.
    fn set_at(&self) -> Affine3A {
        part(
            Vec3::ONE,
            Quat::from_rotation_y(-self.side() * SET_TURNS),
            vec3(self.side() * SET_AT.x, 0.0, SET_AT.y),
        )
    }

    fn frame(&self, place: Vec3) -> Affine3A {
        part(
            Vec3::splat(self.unit),
            Quat::IDENTITY,
            place + vec3(self.to_middle, 0.0, -0.04) * self.unit,
        )
    }

    pub(super) fn area(&self, c: &Controller) -> Rect {
        let unit = self.unit * c.space.pixels_per_meter();
        let middle = c.anchor.x + self.to_middle * unit;
        let (near, far) = (OUTSIDE + 0.08, SET_AT.x + SET_WIDE * 0.5);
        let far = if self.has_set() { far } else { near };
        let (left, right) = if self.side() < 0.0 {
            (far, near)
        } else {
            (near, far)
        };
        Rect {
            min: vec2(middle - left * unit, c.anchor.y - 0.8 * unit),
            max: vec2(middle + right * unit, c.anchor.y + 0.08 * unit),
        }
    }

    /// Color of the light that comes from the screen.
    pub(super) fn light(&self, time: f32) -> Vec3 {
        films::light(self.show.film, time - ON_S) * smoothstep(ON_S, ON_S + 0.4, time)
    }

    /// The film; now and then the friend, and whoever it talks to.
    pub(super) fn looks_at(&self, place: Vec3, time: f32, c: &Controller) -> LookTarget {
        // Not both at the same time.
        let phase = if self.to_middle < 0.0 { 0.0 } else { 7.0 };
        let glances = (time + phase) % GLANCES_S > GLANCES_S - GLANCED_S;
        if let Some(middle) = self.shared.filter(|_| glances || c.is_talking()) {
            let friend = vec2(
                2.0 * middle.x - c.anchor.x,
                c.space.world_to_screen(c.rig().eye_position()).y,
            );
            return LookTarget::Friend {
                point: to_point(friend),
            };
        }
        if c.is_talking() {
            return LookTarget::Cursor;
        }
        let screen = self.frame(place) * self.set_at();
        let at = screen.transform_point3(Vec3::Y * SET_HIGH);
        LookTarget::Screen {
            point: to_point(c.space.world_to_screen(at)),
        }
    }

    /// Whether it has the popcorn: `0.0..=1.0`, and since when.
    fn snacks(&self, time: f32) -> (f32, f32) {
        // A friend who sits away from the set begins without.
        let ahead = if self.has_set() { 0.0 } else { EATS_S };
        let t = (time - REMOTE_S + ahead).rem_euclid(EATS_S + RESTS_S);
        let begins = smoothstep(REMOTE_S, REMOTE_S + 0.8, time);
        let has = smoothstep(0.0, 0.8, t) * (1.0 - smoothstep(EATS_S - 0.8, EATS_S, t));
        (begins * has, t.min(EATS_S - 0.01))
    }

    fn remote(&self, time: f32) -> f32 {
        if self.has_set() {
            smoothstep(0.3, 0.9, time) * (1.0 - smoothstep(REMOTE_S - 0.7, REMOTE_S, time))
        } else {
            0.0
        }
    }

    /// Where its hands are while it sits.
    pub(super) fn pose(&self, time: f32) -> Pose {
        let (snacks, t) = self.snacks(time);
        let (left, holds_left) = blend(in_lap(1.0), around_bucket(), snacks);
        let mut right = blend(in_lap(-1.0), snack_hand(t), snacks);
        right = blend(right, with_remote(), self.remote(time));
        Pose {
            left,
            right: right.0,
            // The mouth meets the hand.
            looks_at: (snacks > 0.9 && bites(t) > 0.0).then_some(AHEAD),
            // Leans back, unless it is exciting.
            lean: lerp(-0.06, 0.12, thrill(time)),
            grips: [Some(right.1), Some(holds_left)],
        }
    }

    /// Popcorn and remote control.
    pub(super) fn things(&self, body: &Body, time: f32, out: f32, props: &mut Vec<Prop>) {
        let (snacks, t) = self.snacks(time);
        if snacks > 0.01 {
            props.extend(popcorn(body, t, out * snacks));
        }
        let remote = self.remote(time);
        if remote > 0.01 {
            let (wrist, grip) = with_remote();
            let held = wrist + grip.fingers * 0.062 + grip.palm * 0.014;
            let whole = part(
                Vec3::splat(out * remote),
                Quat::from_rotation_x(-0.15),
                held,
            );
            let mut add = |shape, size, at, color| {
                props.push(body.prop(shape, whole * part(size, Quat::IDENTITY, at), color));
            };
            add(
                PropShape::Cube,
                vec3(0.026, 0.012, 0.095),
                Vec3::Z * 0.022,
                BLACK,
            );
            for (row, color) in [[0.9, 0.25, 0.25, 1.], CREAM, CREAM]
                .into_iter()
                .enumerate()
            {
                let z = 0.056 - 0.017 * row as f32;
                add(
                    PropShape::Sphere,
                    vec3(0.009, 0.006, 0.009),
                    vec3(0., 0.006, z),
                    color,
                );
            }
        }
    }

    /// Sofa and television. `place`: where the figure stood.
    pub(super) fn draw(
        &self,
        place: Vec3,
        share: f32,
        time: f32,
        c: &Controller,
        props: &mut Vec<Prop>,
    ) {
        let whole = self.frame(place);
        let grown = whole * Affine3A::from_scale(Vec3::splat(share));
        let top = self.top(c);
        let mut shadow = |x: f32, z: f32, wide: f32| {
            props.push(Prop {
                shape: PropShape::Soft,
                transform: whole * part(vec3(wide, 0.075, 1.0), Quat::IDENTITY, vec3(x, 0.006, z)),
                color: [0.0, 0.0, 0.0, 0.42 * share],
            });
        };
        if self.shared.is_none() {
            shadow(0.0, -0.16, 1.35);
        } else {
            shadow(-0.5 * OUTSIDE.copysign(self.to_middle), -0.16, 0.72);
        }
        if self.has_set() {
            shadow(self.side() * SET_AT.x, SET_AT.y - 0.22, 0.6);
        }
        for half in [-1.0, 1.0] {
            // The other half belongs to the friend.
            if self.shared.is_none() || half * self.to_middle < 0.0 {
                half_sofa(grown, half, top, props);
            }
        }
        if self.shared.is_none() || self.to_middle * self.side() > 0.0 {
            self.pillow(grown, top, props);
        }
        if self.has_set() {
            let at = whole * self.set_at() * Affine3A::from_scale(Vec3::splat(share));
            television(at, self.show.film, time, props);
        }
    }

    /// In the corner away from the set. Whoever lies on its back leans on two.
    fn pillow(&self, sofa: Affine3A, top: f32, props: &mut Vec<Prop>) {
        let away = -self.side();
        let mut put = |at: Vec3, turn: Quat, thick: f32, wide: f32, colors: [[f32; 4]; 2]| {
            let frame = sofa * part(Vec3::ONE, turn, at);
            for (size, color) in [
                (vec3(thick, wide, wide), colors[0]),
                (vec3(thick * 1.05, wide * 0.75, 0.03), colors[1]),
                (vec3(thick * 1.05, 0.03, wide * 0.75), colors[1]),
            ] {
                props.push(Prop {
                    shape: PropShape::Sphere,
                    transform: frame * part(size, Quat::IDENTITY, Vec3::ZERO),
                    color,
                });
            }
        };
        if self.posture == Posture::Reclines {
            let leans = |by: f32| Quat::from_rotation_z(away * -by);
            put(
                vec3(away * 0.385, top + 0.12, 0.0),
                leans(0.45),
                0.15,
                0.25,
                [CREAM, CORAL],
            );
            put(
                vec3(away * 0.275, top + 0.14, 0.01),
                leans(0.75),
                0.14,
                0.27,
                [CORAL, CREAM],
            );
        } else {
            let turn = Quat::from_rotation_y(-away * 0.55)
                * Quat::from_rotation_x(-0.3)
                * Quat::from_rotation_y(FRAC_PI_2);
            put(
                vec3(away * 0.375, top + 0.1, -0.085),
                turn,
                0.075,
                0.2,
                [CORAL, CREAM],
            );
        }
    }
}

/// A hand on its thigh.
fn in_lap(side: f32) -> (Vec3, Grip) {
    let grip = Grip {
        fingers: vec3(-0.35 * side, -0.05, 1.0).normalize(),
        palm: Vec3::NEG_Y,
        weight: 1.0,
        curl: 0.2,
    };
    (vec3(0.085 * side, -0.335, 0.1), grip)
}

/// The right hand points at the television.
fn with_remote() -> (Vec3, Grip) {
    let grip = Grip {
        fingers: vec3(0.1, 0.12, 1.0).normalize(),
        palm: vec3(0.95, 0.3, 0.0).normalize(),
        weight: 1.0,
        curl: 0.8,
    };
    (vec3(-0.075, -0.22, 0.17), grip)
}

/// One seat with its back and its arm. `side`: -1 left, 1 right.
fn half_sofa(sofa: Affine3A, side: f32, top: f32, props: &mut Vec<Prop>) {
    let mut add = |shape, size, turn, at: Vec3, color| {
        props.push(Prop {
            shape,
            transform: sofa * part(size, turn, at * vec3(side, 1.0, 1.0)),
            color,
        });
    };
    let flat = Quat::IDENTITY;
    let (cube, round, ball) = (PropShape::Cube, PropShape::Cylinder, PropShape::Sphere);
    let along = Quat::from_rotation_z(FRAC_PI_2);
    let forward = Quat::from_rotation_x(FRAC_PI_2);
    let leg = (top - 0.155).max(0.012);
    for z in [-0.12, 0.13] {
        let foot = vec3(OUTSIDE - 0.05, leg * 0.5, z);
        add(round.clone(), vec3(0.036, leg, 0.036), flat, foot, WALNUT);
        add(
            round.clone(),
            vec3(0.041, 0.012, 0.041),
            flat,
            foot.with_y(0.008),
            BRASS,
        );
    }
    // Plinth, body and the front edge.
    let middle = OUTSIDE * 0.5;
    let wide = |less: f32| OUTSIDE - less;
    add(
        cube.clone(),
        vec3(wide(0.0), 0.022, 0.3),
        flat,
        vec3(middle, top - 0.148, 0.),
        WALNUT,
    );
    add(
        cube.clone(),
        vec3(wide(0.0), 0.006, 0.303),
        flat,
        vec3(middle, top - 0.134, 0.),
        BRASS,
    );
    add(
        cube.clone(),
        vec3(wide(0.0), 0.075, 0.296),
        flat,
        vec3(middle, top - 0.097, 0.),
        FRAME,
    );
    // The seat cushion: a box with rounded edges and piping, a hair away from
    // the other one.
    let (length, center) = (INSIDE - 0.006, INSIDE * 0.5 + 0.002);
    add(
        cube.clone(),
        vec3(length, 0.062, 0.25),
        flat,
        vec3(center, top - 0.031, 0.012),
        VELVET,
    );
    add(
        round.clone(),
        vec3(0.062, length, 0.062),
        along,
        vec3(center, top - 0.031, 0.137),
        VELVET,
    );
    add(
        ball.clone(),
        vec3(length * 0.98, 0.03, 0.25),
        flat,
        vec3(center, top, 0.01),
        LIGHT,
    );
    for y in [-0.004, -0.058] {
        add(
            round.clone(),
            vec3(0.007, length, 0.007),
            along,
            vec3(center, top + y, 0.153),
            LIGHT,
        );
    }
    // Back: the frame with a roll on top, and a loose cushion before it.
    let tilt = Quat::from_rotation_x(-0.16);
    add(
        cube.clone(),
        vec3(wide(0.03), 0.31, 0.06),
        tilt,
        vec3(middle - 0.015, top + 0.115, -0.15),
        FRAME,
    );
    add(
        round.clone(),
        vec3(0.075, wide(0.03), 0.075),
        along,
        vec3(middle - 0.015, top + 0.275, -0.172),
        FRAME,
    );
    let back = part(Vec3::ONE, tilt, vec3(center, top + 0.125, -0.107));
    for (size, at) in [
        (vec3(length - 0.03, 0.2, 0.06), Vec3::ZERO),
        (vec3(length - 0.05, 0.235, 0.05), Vec3::ZERO),
    ] {
        let at = back.transform_point3(at);
        add(cube.clone(), size, tilt, at, VELVET);
    }
    add(
        ball.clone(),
        vec3(length - 0.05, 0.225, 0.088),
        tilt,
        back.transform_point3(Vec3::Z * 0.008),
        LIGHT,
    );
    for x in [-0.11, 0.0, 0.11] {
        let button = back.transform_point3(vec3(x, 0.02, 0.05 - 0.4 * x * x));
        add(ball.clone(), Vec3::splat(0.014), flat, button, BRASS);
    }
    // The arm with its roll.
    let x = (INSIDE + OUTSIDE) * 0.5;
    let thick = OUTSIDE - INSIDE;
    add(
        cube,
        vec3(thick - 0.012, 0.19, 0.29),
        flat,
        vec3(x, top + 0.02, 0.002),
        FRAME,
    );
    let roll = vec3(x, top + 0.115, 0.0);
    add(
        round.clone(),
        vec3(0.094, 0.3, 0.094),
        forward,
        roll,
        VELVET,
    );
    for (z, wide, color) in [
        (0.151, 0.095, LIGHT),
        (0.157, 0.08, FRAME),
        (0.163, 0.024, BRASS),
    ] {
        add(
            round.clone(),
            vec3(wide, 0.008, wide),
            forward,
            roll + Vec3::Z * z,
            color,
        );
    }
    for y in [-0.05, -0.01, 0.03] {
        add(
            ball.clone(),
            Vec3::splat(0.011),
            flat,
            vec3(x, top + y, 0.148),
            BRASS,
        );
    }
}

/// A flat set on a low walnut board. Its picture looks along +z.
fn television(at: Affine3A, film: Film, time: f32, props: &mut Vec<Prop>) {
    const HIGH: f32 = SET_WIDE * films::HIGH;
    let mut add = |shape, size, turn, pos, color| {
        props.push(Prop {
            shape,
            transform: at * part(size, turn, pos),
            color,
        });
    };
    let flat = Quat::IDENTITY;
    let cube = || PropShape::Cube;
    for x in [-0.23, 0.23] {
        for z in [-0.055, 0.055] {
            add(
                PropShape::Cylinder,
                vec3(0.02, 0.055, 0.02),
                flat,
                vec3(x, 0.027, z),
                BRASS,
            );
        }
    }
    add(
        cube(),
        vec3(0.54, 0.115, 0.17),
        flat,
        vec3(0., 0.112, 0.),
        WALNUT,
    );
    add(
        cube(),
        vec3(0.56, 0.014, 0.185),
        flat,
        vec3(0., 0.176, 0.),
        [0.44, 0.23, 0.18, 1.],
    );
    for x in [-0.133, 0.133] {
        add(
            cube(),
            vec3(0.252, 0.095, 0.006),
            flat,
            vec3(x, 0.112, 0.085),
            [0.39, 0.19, 0.16, 1.],
        );
        add(
            PropShape::Sphere,
            Vec3::splat(0.014),
            flat,
            vec3(x * 0.25, 0.115, 0.091),
            BRASS,
        );
    }
    // A small plant beside the foot of the set.
    let pot = vec3(-0.225, 0.203, 0.05);
    add(
        PropShape::Cylinder,
        vec3(0.045, 0.042, 0.045),
        flat,
        pot,
        CORAL,
    );
    for leaf in 0..6_u8 {
        let turn = Quat::from_rotation_y(PI / 3.0 * f32::from(leaf)) * Quat::from_rotation_z(0.55);
        let tip = pot + Vec3::Y * 0.02 + turn * (Vec3::Y * 0.03);
        add(
            PropShape::Sphere,
            vec3(0.014, 0.062, 0.02),
            turn,
            tip,
            [0.27, 0.6, 0.33, 1.],
        );
    }
    add(
        cube(),
        vec3(0.18, 0.01, 0.09),
        flat,
        vec3(0., 0.188, 0.),
        BLACK,
    );
    add(
        cube(),
        vec3(0.05, 0.05, 0.02),
        flat,
        vec3(0., 0.21, -0.005),
        BLACK,
    );
    let middle = Vec3::Y * SET_HIGH;
    add(
        cube(),
        vec3(SET_WIDE + 0.022, HIGH + 0.022, 0.024),
        flat,
        middle,
        BLACK,
    );
    // The rim stands out a little, so that nobody looks behind the picture.
    for side in [-1.0, 1.0] {
        let x = side * (SET_WIDE * 0.5 + 0.005);
        let y = side * (HIGH * 0.5 + 0.005);
        let (tall, wide) = (HIGH + 0.022, SET_WIDE + 0.022);
        add(
            cube(),
            vec3(0.012, tall, 0.02),
            flat,
            middle + vec3(x, 0.0, 0.016),
            BLACK,
        );
        add(
            cube(),
            vec3(wide, 0.012, 0.02),
            flat,
            middle + vec3(0.0, y, 0.016),
            BLACK,
        );
    }
    let is_on = time > ON_S;
    let lamp = if is_on {
        [0.4, 1., 0.5, 1.]
    } else {
        [1., 0.3, 0.25, 1.]
    };
    add(
        PropShape::Sphere,
        Vec3::splat(0.006),
        flat,
        vec3(0.235, SET_HIGH - HIGH * 0.5 - 0.005, 0.026),
        lamp,
    );
    let screen = at * part(Vec3::splat(SET_WIDE), flat, middle + Vec3::Z * 0.0125);
    if is_on {
        films::draw(screen, film, time - ON_S, props);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pastime::Pastime;
    use crate::test_rig::{DT, controller_and_rig, run};
    use nudgeling_protocol::Activity;

    const SHOW: Show = Show {
        film: Film::Space,
        side: HorizontalDirection::Right,
    };

    fn play(p: &mut Pastime, c: &mut Controller, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            run(c, DT);
            p.update(DT, false, c);
        }
    }

    #[test]
    fn sits_or_lies_there_and_gets_up_again() {
        let mut states = Vec::new();
        for _ in 0..40 {
            let (mut c, seen) = controller_and_rig();
            let mut p = Pastime::default();
            p.watch_television(Some(SHOW), None, &mut c);
            play(&mut p, &mut c, 6.0);
            let state = seen.borrow().state;
            assert!(seen.borrow().facing > 0.2, "to the set");
            // Only who sits there has its hands full.
            assert_eq!(seen.borrow().hands.2 > 0.9, state == BodyState::Sit);
            assert!(p.props().iter().all(|prop| prop.transform.is_finite()));
            assert!(
                p.props().iter().any(|prop| prop.color[3] > 1.0),
                "a picture"
            );
            assert!(
                p.area(&c)
                    .is_some_and(|area| area.max.x > c.anchor.x + c.height_px())
            );
            p.stop(&mut c);
            play(&mut p, &mut c, 1.0);
            assert_eq!(seen.borrow().state, BodyState::Idle);
            assert!(p.props().is_empty() && p.area(&c).is_none());
            assert!(p.screen_light().is_none() && p.doing().is_none());
            if !states.contains(&state) {
                states.push(state);
            }
        }
        assert_eq!(states.len(), 3, "{states:?}");
    }

    #[test]
    fn goes_where_the_sofa_has_room() {
        let (mut c, _) = controller_and_rig();
        for (x, side) in [
            (2500.0, HorizontalDirection::Right),
            (60.0, HorizontalDirection::Left),
        ] {
            c.anchor.x = x;
            let mut p = Pastime::default();
            p.watch_television(Some(Show { side, ..SHOW }), None, &mut c);
            play(&mut p, &mut c, 20.0);
            let area = p.area(&c).expect("a sofa");
            assert!(area.min.x > -2.0 && area.max.x < 2562.0, "{area:?}");
            p.stop(&mut c);
            play(&mut p, &mut c, 1.0);
        }
    }

    #[test]
    fn a_friend_has_the_other_half() {
        let (mut c, seen) = controller_and_rig();
        let shared = |x: f32| vec2(c.anchor.x + x * c.height_px(), c.anchor.y);
        // The set is on the right: it belongs to whoever has the sofa on the left.
        let halves = [shared(SEAT), shared(-SEAT)].map(|middle| {
            let mut p = Pastime::default();
            p.watch_television(Some(SHOW), Some(middle), &mut c);
            play(&mut p, &mut c, 5.0);
            assert_eq!(seen.borrow().state, BodyState::Sit);
            let has_set = p.props().iter().any(|prop| prop.color[3] > 1.0);
            p.stop(&mut c);
            play(&mut p, &mut c, 1.0);
            has_set
        });
        assert_eq!(halves, [false, true]);
    }

    #[test]
    fn gets_off_the_sofa_when_it_is_carried() {
        let (mut c, seen) = controller_and_rig();
        let mut p = Pastime::default();
        p.watch_television(Some(SHOW), None, &mut c);
        play(&mut p, &mut c, 2.0);
        c.pick_up(c.anchor);
        play(&mut p, &mut c, 1.0);
        assert_eq!(seen.borrow().state, BodyState::Held);
        assert!(p.props().is_empty());
        c.let_go();
        play(&mut p, &mut c, 6.0);
        assert_eq!(p.doing(), Some(Activity::Television));
        assert!(!p.props().is_empty());
    }

    #[test]
    fn its_hands_do_not_jump() {
        for to_middle in [-SEAT, SEAT] {
            let sofa = Sofa {
                show: SHOW,
                posture: Posture::Sits,
                shared: Some(Vec2::ZERO),
                to_middle,
                unit: 1.0,
            };
            let mut last = sofa.pose(0.0);
            for step in 1..=40_000_u16 {
                let time = f32::from(step) * 0.01;
                let now = sofa.pose(time);
                let far = now
                    .left
                    .distance(last.left)
                    .max(now.right.distance(last.right));
                assert!(far < 0.015, "jumps at {time}: {far}");
                last = now;
            }
        }
    }
}
