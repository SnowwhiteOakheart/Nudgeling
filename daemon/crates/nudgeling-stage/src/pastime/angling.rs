//! The fishing rod: how it is held, what bites and how a catch is wound in.
//! One hand holds the cork, the other one is at the crank. What was caught is
//! up to the daemon.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, Mat3, Quat, Vec3, vec3};
use nudgeling_figure::rig::{Grip, Prop, PropShape};
use nudgeling_protocol::{Catch, FoleySound};

use super::{BRASS, Body, CUP, FLOAT, LINE, PALM, Pose, ROD, part};
use crate::foley::passes;
use crate::geom::{lerp, smoothstep};

/// Where the rod turns: the reel is there, the cork behind it.
const GRIP: Vec3 = vec3(0.03, -0.265, 0.14);
/// The rod points to its left and forward, and up by this angle.
const SIDEWAYS: f32 = 0.95;
const RISES: f32 = 0.42;
const LENGTH: f32 = 0.7;
/// The hand on the cork, behind the reel.
const HELD_AT: f32 = -0.045;
/// The axle of the reel, and how far out the crank and its knob are.
const REEL: Vec3 = vec3(0.043, -0.042, 0.0);
const CRANK_Z: f32 = 0.034;
const CRANK: f32 = 0.042;

/// Something nibbles this often, and pulls this long (s).
const NIBBLES_S: f32 = 19.0;
const PULL_S: f32 = 2.2;
const LINE_LENGTH: f32 = 0.78;

/// A catch, since something bit (s): it winds from then until then.
const WINDS_S: (f32, f32) = (0.8, 5.0);
const TURNS: f32 = 6.0;
/// The catch comes out of the water.
const SURFACES_S: f32 = 1.0;
/// So much line is left in the end.
const SHOWN_AT: f32 = 0.15;

const GRAPHITE: [f32; 4] = [0.10, 0.15, 0.22, 1.];
const TEAL: [f32; 4] = [0.07, 0.52, 0.55, 1.];
const WATER: [f32; 4] = [0.35, 0.68, 0.9, 0.55];
const FOAM: [f32; 4] = [0.85, 0.95, 1.0, 0.8];

/// What is at the hook, and since when (s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Haul {
    pub(super) catch: Catch,
    pub(super) time: f32,
}

/// The rod at one moment.
#[derive(Debug, Clone, Copy)]
struct Moment {
    /// How strongly something pulls.
    pull: f32,
    /// How much further up it points (radians).
    raise: f32,
    /// Angle of the crank.
    crank: f32,
    line: f32,
}

/// How strongly something nibbles right now.
fn nibble(time: f32) -> f32 {
    let t = time % NIBBLES_S - (NIBBLES_S - PULL_S);
    if t < 0.0 {
        return 0.0;
    }
    (t / PULL_S * PI).sin() * (0.6 + 0.4 * (t * 17.0).sin())
}

fn moment(time: f32, haul: Option<Haul>) -> Moment {
    let nibbles = nibble(time);
    let waits = Moment {
        pull: nibbles,
        raise: 0.01 * (time * 1.3).sin(),
        crank: 0.55 + 0.25 * nibbles,
        line: LINE_LENGTH,
    };
    let Some(Haul { time: t, .. }) = haul else {
        return waits;
    };
    let (from, to) = WINDS_S;
    let bites = smoothstep(0.0, 0.3, t);
    let is_up = smoothstep(to, to + 0.6, t);
    let winds = smoothstep(from, from + 0.4, t) * (1.0 - smoothstep(to - 0.6, to, t));
    let wound = smoothstep(from, to, t);
    // It lifts the rod, and winds while it lowers it again.
    let pumps = 0.13 * winds * (TAU * (t - from) / 1.4).sin();
    let fights = 0.8 + 0.2 * (t * 11.0).sin();
    Moment {
        pull: lerp(waits.pull, lerp(fights, 0.3, is_up), bites),
        raise: waits.raise - 0.12 * bites * (1.0 - smoothstep(0.35, 0.8, t))
            + 0.3 * smoothstep(0.35, 0.9, t)
            + pumps,
        crank: waits.crank + TAU * TURNS * wound,
        line: lerp(LINE_LENGTH, SHOWN_AT, wound),
    }
}

/// Along the rod, up from it, and to where the crank is: x, y, z.
fn frame(raise: f32) -> Affine3A {
    let ahead = vec3(SIDEWAYS, 0.0, (1.0 - SIDEWAYS * SIDEWAYS).sqrt());
    let side = vec3(-ahead.z, 0.0, ahead.x);
    let (sin, cos) = (RISES + raise).sin_cos();
    let along = ahead * cos + Vec3::Y * sin;
    Affine3A::from_mat3_translation(Mat3::from_cols(along, side.cross(along), side), GRIP)
}

fn tip(m: &Moment) -> Vec3 {
    frame(m.raise).transform_point3(Vec3::X * LENGTH) - Vec3::Y * 0.05 * m.pull
}

/// Middle of the knob, seen from [`frame`].
fn knob(crank: f32) -> Vec3 {
    REEL + Quat::from_rotation_z(-crank) * Vec3::X * CRANK + Vec3::Z * (CRANK_Z + 0.012)
}

pub(super) fn pose(time: f32, haul: Option<Haul>) -> Pose {
    let m = moment(time, haul);
    let frame = frame(m.raise);
    let along = frame.transform_vector3(Vec3::X);
    // The right hand is behind the reel, its thumb along the rod.
    let fingers = vec3(0.45, -0.35, 0.8).reject_from(along).normalize();
    let holds = Grip {
        fingers,
        palm: along.cross(fingers).normalize(),
        weight: 1.0,
        curl: 1.0,
    };
    let cork = frame.transform_point3(Vec3::X * HELD_AT);
    // The left one comes from its side of the reel.
    let fingers = vec3(-0.65, -0.3, 0.7).normalize();
    let winds = Grip {
        fingers,
        palm: fingers.cross(Vec3::Y).normalize(),
        weight: 1.0,
        curl: 0.85,
    };
    let wrist = |at: Vec3, grip: &Grip| at - grip.fingers * PALM.x - grip.palm * PALM.y;
    let knob = frame.transform_point3(knob(m.crank));
    Pose {
        left: wrist(knob, &winds),
        right: wrist(cork, &holds),
        looks_at: Some(tip(&m) - Vec3::Y * m.line.min(0.3)),
        lean: 0.12 - 0.1 * (m.raise / 0.3).clamp(0.0, 1.0),
        grips: [Some(holds), Some(winds)],
    }
}

/// What is heard within the last `delta` seconds.
pub(super) fn sound(time: f32, haul: Option<Haul>, delta: f32) -> Option<FoleySound> {
    let splashes = match haul {
        Some(Haul { time, .. }) => [0.1, SURFACES_S]
            .iter()
            .any(|at| time >= *at && time - delta < *at),
        None => passes(time, delta, NIBBLES_S, NIBBLES_S - PULL_S),
    };
    splashes.then_some(FoleySound::Splash)
}

/// `floor`: the line ends above it (world height).
pub(super) fn rod(
    body: &Body,
    time: f32,
    haul: Option<Haul>,
    out: f32,
    floor: Option<f32>,
) -> Vec<Prop> {
    let m = moment(time, haul);
    let frame = frame(m.raise) * Affine3A::from_scale(Vec3::splat(out));
    let at = |p: Vec3| frame.transform_point3(p);
    let mut props = Vec::with_capacity(60);
    let lies = Quat::from_rotation_z(-PI * 0.5);
    for (x, d, length, color) in [
        (-0.05, 0.027, 0.158, ROD),
        (-0.128, 0.032, 0.016, GRAPHITE),
        (-0.115, 0.03, 0.009, BRASS),
        (0.032, 0.03, 0.01, BRASS),
        (0.054, 0.02, 0.034, GRAPHITE),
    ] {
        props.push(body.prop(
            PropShape::Cylinder,
            frame * part(vec3(d, length, d), lies, Vec3::X * x),
            color,
        ));
    }
    props.push(body.tube([at(Vec3::X * REEL.x), at(REEL)], 0.006 * out, GRAPHITE));
    for (z, d, depth, color) in [
        (0., 0.066, 0.034, GRAPHITE),
        (0.018, 0.059, 0.007, BRASS),
        (0.022, 0.046, 0.006, TEAL),
        (0.027, 0.022, 0.009, GRAPHITE),
    ] {
        props.push(body.prop(
            PropShape::Cylinder,
            frame
                * part(
                    vec3(d, depth, d),
                    Quat::from_rotation_x(PI * 0.5),
                    REEL + Vec3::Z * z,
                ),
            color,
        ));
    }
    let knob = knob(m.crank);
    let arm = [REEL + Vec3::Z * CRANK_Z, knob.with_z(CRANK_Z)];
    props.push(body.tube(arm.map(at), 0.004 * out, BRASS));
    props.push(body.prop(
        PropShape::Sphere,
        frame * part(vec3(0.019, 0.019, 0.028), Quat::IDENTITY, knob),
        GRAPHITE,
    ));

    // Taper the shaft and flex the tip when the fish pulls.
    let base = at(Vec3::X * 0.065);
    let end = GRIP.lerp(tip(&m), out);
    let bow = |t: f32| base.lerp(end, t) + Vec3::Y * (0.02 + 0.05 * m.pull) * out * (PI * t).sin();
    let mut line = vec![at(REEL)];
    for i in 0..5u8 {
        let t = f32::from(i) * 0.2;
        let shaft = (0..=5u8).map(|n| bow(t + f32::from(n) * 0.04));
        props.push(body.tube(
            shaft,
            (0.008 - 0.0045 * t) * out,
            if i % 2 == 0 { GRAPHITE } else { TEAL },
        ));
        let guide = bow(t + 0.2);
        props.push(body.tube([bow(t + 0.18), guide], (0.009 - 0.004 * t) * out, BRASS));
        let radius = (0.011 - 0.005 * t) * out;
        let center = guide - Vec3::Y * radius;
        let ring = (0..=12u8).map(|j| {
            let (y, x) = (f32::from(j) * PI / 6.).sin_cos();
            center + vec3(x, y, 0.) * radius
        });
        props.push(body.tube(ring, 0.0028 * out, GRAPHITE));
        line.push(center);
    }

    let origin = bow(1.) - Vec3::Y * 0.007 * out;
    // As far down as there is room.
    let room = floor.map_or(f32::MAX, |floor| {
        ((body.at(origin).y - floor) / body.height - 0.042 * out).max(0.)
    });
    let drop = ((m.line + 0.022 * m.pull) * out).min(room);
    let swings = haul.map_or(0.0, |h| {
        0.05 * (h.time * 3.1).sin() * smoothstep(1.5, 3.0, h.time)
    });
    let sway = Vec3::X * (0.016 * (time * 0.9).sin() + swings) * out;
    let float = origin + sway - Vec3::Y * drop;
    line.extend([origin.lerp(float, 0.5) + sway * 0.3, float]);
    props.push(body.tube(line, 0.0016 * out, LINE));
    // Wound in, the float is small: there has to be room for the catch.
    let small = haul.map_or(1.0, |h| 1.0 - 0.45 * smoothstep(1.0, 3.0, h.time));
    for (y, d, h, color) in [
        (0., 0.036, 0.061, FLOAT),
        (0.011, 0.037, 0.032, CUP),
        (0.033, 0.009, 0.043, GRAPHITE),
        (0.054, 0.014, 0.021, FLOAT),
    ] {
        props.push(body.prop(
            PropShape::Sphere,
            part(
                vec3(d, h, d) * out * small,
                Quat::IDENTITY,
                float + Vec3::Y * y * out * small,
            ),
            color,
        ));
    }
    if let Some(haul) = haul {
        // Where the float was before something bit.
        let still = moment(0.0, None);
        let rest = tip(&still) - Vec3::Y * LINE_LENGTH.min(room);
        water(body, rest, haul.time, out, &mut props);
        let hook = float - Vec3::Y * 0.045 * out;
        props.push(body.tube([float, hook], 0.0016 * out, LINE));
        let grown = smoothstep(SURFACES_S - 0.15, SURFACES_S + 0.4, haul.time);
        if grown > 0.0 {
            let hangs = part(
                Vec3::splat(out * grown),
                Quat::from_rotation_z(3.0 * swings),
                hook,
            );
            for (shape, place, color) in looks(haul.catch, haul.time) {
                props.push(body.prop(shape, hangs * place, color));
            }
        }
    }
    props
}

/// A small pool where the line goes in, for as long as something comes out.
fn water(body: &Body, at: Vec3, time: f32, out: f32, props: &mut Vec<Prop>) {
    let share = smoothstep(0.0, 0.3, time) * (1.0 - smoothstep(1.9, 2.6, time)) * out;
    if share <= 0.0 {
        return;
    }
    let mut disc = |wide: f32, y: f32, color| {
        let size = vec3(wide, 0.003, wide * 0.45) * share;
        props.push(body.prop(
            PropShape::Cylinder,
            part(size, Quat::IDENTITY, at + Vec3::Y * y),
            color,
        ));
    };
    disc(0.24, -0.02, WATER);
    let ripples = (time * 1.3).fract();
    disc(0.07 + 0.12 * ripples, -0.018, FOAM);
    for i in 0..8u8 {
        let t = time - SURFACES_S + 0.1 - 0.02 * f32::from(i % 3);
        let angle = TAU * f32::from(i) / 8.0 + 0.3;
        let up = (0.5 + 0.12 * f32::from(i % 3)) * t - 1.0 * t * t;
        if t <= 0.0 || up <= 0.0 {
            continue;
        }
        let away = vec3(angle.cos(), 0.0, angle.sin() * 0.5) * 0.2 * t;
        props.push(body.prop(
            PropShape::Sphere,
            part(
                Vec3::splat(0.012 * out),
                Quat::IDENTITY,
                at + away + Vec3::Y * up,
            ),
            FOAM,
        ));
    }
}

type Part = (PropShape, Affine3A, [f32; 4]);

/// A catch that hangs from the hook at zero.
fn looks(catch: Catch, time: f32) -> Vec<Part> {
    const EYE: [f32; 4] = [0.08, 0.08, 0.12, 1.0];
    let ball = |size: Vec3, at: Vec3, color| -> Part {
        (PropShape::Sphere, part(size, Quat::IDENTITY, at), color)
    };
    let turned = |shape, size: Vec3, angle: f32, at: Vec3, color| -> Part {
        (shape, part(size, Quat::from_rotation_z(angle), at), color)
    };
    // It fights less and less.
    let wiggles = 0.45 * (time * 19.0).sin() * (1.0 - 0.7 * smoothstep(4.0, 8.0, time));
    // Hangs by its mouth: the head is above.
    let fish = |scale: f32, color: [f32; 4], fins: [f32; 4], belly: [f32; 4]| -> Vec<Part> {
        let tail = Affine3A::from_translation(Vec3::NEG_Y * 0.1)
            * Affine3A::from_rotation_z(wiggles)
            * Affine3A::from_translation(Vec3::Y * 0.1);
        let mut all = vec![
            ball(vec3(0.058, 0.115, 0.034), vec3(0.0, -0.057, 0.0), color),
            ball(vec3(0.036, 0.085, 0.03), vec3(-0.009, -0.055, 0.004), belly),
            turned(
                PropShape::Sphere,
                vec3(0.022, 0.055, 0.007),
                0.35,
                vec3(0.028, -0.06, 0.0),
                fins,
            ),
            turned(
                PropShape::Sphere,
                vec3(0.014, 0.034, 0.007),
                -0.6,
                vec3(-0.01, -0.062, 0.019),
                fins,
            ),
            ball(Vec3::splat(0.014), vec3(0.006, -0.024, 0.014), CUP),
            ball(Vec3::splat(0.008), vec3(0.006, -0.023, 0.02), EYE),
        ];
        for side in [-1.0, 1.0] {
            let (shape, place, color) = turned(
                PropShape::Sphere,
                vec3(0.022, 0.052, 0.007),
                0.6 * side,
                vec3(0.014 * side, -0.13, 0.0),
                fins,
            );
            all.push((shape, tail * place, color));
        }
        let scaled = Affine3A::from_scale(Vec3::splat(scale));
        all.into_iter()
            .map(|(shape, place, color)| (shape, scaled * place, color))
            .collect()
    };
    match catch {
        Catch::SmallFish => fish(
            0.95,
            [0.42, 0.6, 0.72, 1.0],
            [0.3, 0.46, 0.6, 1.0],
            [0.86, 0.92, 0.94, 1.0],
        ),
        Catch::Goldfish => fish(
            1.05,
            [0.96, 0.5, 0.16, 1.0],
            [1.0, 0.68, 0.34, 1.0],
            [1.0, 0.76, 0.42, 1.0],
        ),
        Catch::GoldenFish => {
            let mut all = fish(
                1.45,
                [1.0, 0.8, 0.2, 1.0],
                [1.0, 0.92, 0.55, 1.0],
                [1.0, 0.93, 0.6, 1.0],
            );
            for i in 0..5u8 {
                let phase = time * 2.0 + f32::from(i) * 1.3;
                let angle = f32::from(i) * TAU / 5.0;
                let at = vec3(0.09 * angle.cos(), -0.09 + 0.11 * angle.sin(), 0.03);
                all.push(ball(
                    Vec3::splat(0.014 * phase.sin().max(0.05)),
                    at,
                    [1.0, 0.97, 0.75, 1.0],
                ));
            }
            all
        }
        Catch::Pufferfish => {
            let yellow = [0.94, 0.78, 0.3, 1.0];
            let puffs = 1.0 + 0.05 * (time * 5.0).sin();
            let middle = vec3(0.0, -0.06, 0.0);
            let mut all = vec![
                ball(Vec3::splat(0.11 * puffs), middle, yellow),
                ball(
                    vec3(0.09, 0.07, 0.09),
                    middle + vec3(0.0, -0.022, 0.012),
                    CUP,
                ),
                ball(
                    vec3(0.022, 0.014, 0.014),
                    middle + vec3(0.0, 0.0, 0.056),
                    [0.88, 0.5, 0.42, 1.0],
                ),
            ];
            for side in [-1.0, 1.0] {
                let eye = middle + vec3(0.028 * side, 0.022, 0.043);
                all.push(ball(Vec3::splat(0.024), eye, CUP));
                all.push(ball(Vec3::splat(0.013), eye + Vec3::Z * 0.009, EYE));
                all.push(turned(
                    PropShape::Sphere,
                    vec3(0.035, 0.024, 0.008),
                    wiggles * side,
                    middle + vec3(0.063 * side, -0.005, 0.0),
                    [0.98, 0.62, 0.24, 1.0],
                ));
            }
            for i in 0..12u8 {
                let angle = f32::from(i) * TAU / 12.0 + 0.2;
                let way = vec3(angle.cos(), angle.sin(), 0.0);
                all.push(turned(
                    PropShape::Sphere,
                    vec3(0.006, 0.024, 0.006),
                    angle - PI * 0.5,
                    middle + way * 0.058 * puffs,
                    [0.72, 0.5, 0.18, 1.0],
                ));
            }
            all
        }
        Catch::Boot => {
            let leather = [0.42, 0.27, 0.18, 1.0];
            let sole = [0.2, 0.14, 0.12, 1.0];
            vec![
                (
                    PropShape::Cylinder,
                    part(
                        vec3(0.052, 0.1, 0.045),
                        Quat::IDENTITY,
                        vec3(0.0, -0.055, 0.0),
                    ),
                    leather,
                ),
                (
                    PropShape::Cylinder,
                    part(
                        vec3(0.06, 0.014, 0.052),
                        Quat::IDENTITY,
                        vec3(0.0, -0.01, 0.0),
                    ),
                    [0.55, 0.38, 0.26, 1.0],
                ),
                ball(vec3(0.1, 0.05, 0.05), vec3(0.03, -0.107, 0.0), leather),
                (
                    PropShape::Cube,
                    part(
                        vec3(0.1, 0.012, 0.045),
                        Quat::IDENTITY,
                        vec3(0.026, -0.132, 0.0),
                    ),
                    sole,
                ),
                (
                    PropShape::Cube,
                    part(
                        vec3(0.03, 0.02, 0.04),
                        Quat::IDENTITY,
                        vec3(-0.012, -0.143, 0.0),
                    ),
                    sole,
                ),
                turned(
                    PropShape::Cube,
                    vec3(0.034, 0.005, 0.005),
                    0.3,
                    vec3(0.006, -0.06, 0.024),
                    CUP,
                ),
                turned(
                    PropShape::Cube,
                    vec3(0.034, 0.005, 0.005),
                    -0.3,
                    vec3(0.006, -0.075, 0.024),
                    CUP,
                ),
            ]
        }
        Catch::Seaweed => (0..7u8)
            .flat_map(|i| {
                let side = f32::from(i) - 3.0;
                let green = if i % 2 == 0 {
                    [0.2, 0.5, 0.3, 1.0]
                } else {
                    [0.36, 0.64, 0.32, 1.0]
                };
                (0..4u8).map(move |n| {
                    let down = f32::from(n);
                    let waves = 0.006 * (time * 3.0 + down * 1.4 + side).sin();
                    let at = vec3(
                        side * 0.004 * (1.0 + down) + waves,
                        -0.02 - 0.034 * down,
                        0.004 * side,
                    );
                    turned(
                        PropShape::Sphere,
                        vec3(0.015, 0.05, 0.007),
                        0.12 * side + 8.0 * waves,
                        at,
                        green,
                    )
                })
            })
            .collect(),
        Catch::Bottle => vec![
            (
                PropShape::Cylinder,
                part(
                    vec3(0.022, 0.018, 0.022),
                    Quat::IDENTITY,
                    vec3(0.0, -0.008, 0.0),
                ),
                ROD,
            ),
            (
                PropShape::Cylinder,
                part(
                    vec3(0.03, 0.045, 0.03),
                    Quat::IDENTITY,
                    vec3(0.0, -0.034, 0.0),
                ),
                [0.3, 0.6, 0.45, 1.0],
            ),
            ball(
                vec3(0.064, 0.05, 0.064),
                vec3(0.0, -0.062, 0.0),
                [0.3, 0.6, 0.45, 1.0],
            ),
            (
                PropShape::Cylinder,
                part(
                    vec3(0.064, 0.08, 0.064),
                    Quat::IDENTITY,
                    vec3(0.0, -0.102, 0.0),
                ),
                [0.38, 0.7, 0.54, 1.0],
            ),
            // The letter shows through the glass.
            turned(
                PropShape::Cube,
                vec3(0.03, 0.055, 0.006),
                0.18,
                vec3(0.0, -0.1, 0.031),
                [0.97, 0.92, 0.78, 1.0],
            ),
            turned(
                PropShape::Cube,
                vec3(0.032, 0.008, 0.008),
                0.18,
                vec3(0.0, -0.1, 0.032),
                FLOAT,
            ),
        ],
        Catch::Shell => {
            let mut all: Vec<Part> = (0..7u8)
                .map(|i| {
                    let angle = (f32::from(i) - 3.0) * 0.36;
                    let way = vec3(angle.sin(), -angle.cos(), 0.0);
                    let color = if i % 2 == 0 {
                        [0.98, 0.74, 0.7, 1.0]
                    } else {
                        [1.0, 0.87, 0.81, 1.0]
                    };
                    turned(
                        PropShape::Sphere,
                        vec3(0.032, 0.1, 0.024),
                        angle,
                        way * 0.056 + Vec3::NEG_Y * 0.006,
                        color,
                    )
                })
                .collect();
            all.push(ball(
                vec3(0.046, 0.022, 0.026),
                vec3(0.0, -0.012, 0.004),
                [0.9, 0.6, 0.58, 1.0],
            ));
            all
        }
        Catch::Can => {
            let tin = [0.75, 0.78, 0.82, 1.0];
            let mut all: Vec<Part> = [
                (0.07, 0.1, -0.075, tin),
                (0.0715, 0.055, -0.075, [0.8, 0.28, 0.26, 1.0]),
                (0.075, 0.007, -0.025, [0.6, 0.63, 0.68, 1.0]),
                (0.075, 0.007, -0.125, [0.6, 0.63, 0.68, 1.0]),
            ]
            .into_iter()
            .map(|(d, h, y, color)| -> Part {
                let place = part(vec3(d, h, d), Quat::IDENTITY, Vec3::Y * y);
                (PropShape::Cylinder, place, color)
            })
            .collect();
            // Its lid stands open.
            all.push((
                PropShape::Cylinder,
                part(
                    vec3(0.066, 0.004, 0.066),
                    Quat::from_rotation_z(0.9) * Quat::from_rotation_x(0.35),
                    vec3(0.036, 0.0, 0.0),
                ),
                tin,
            ));
            all.push(ball(vec3(0.04, 0.03, 0.006), vec3(0.0, -0.075, 0.034), CUP));
            all
        }
        Catch::Starfish => {
            let mut all: Vec<Part> = (0..5u8)
                .map(|i| {
                    let angle = f32::from(i) * TAU / 5.0 + 0.1 * wiggles;
                    let way = vec3(-angle.sin(), angle.cos(), 0.0);
                    turned(
                        PropShape::Sphere,
                        vec3(0.036, 0.075, 0.02),
                        angle,
                        way * 0.034 + Vec3::NEG_Y * 0.066,
                        [0.95, 0.45, 0.32, 1.0],
                    )
                })
                .collect();
            for i in 0..5u8 {
                let angle = f32::from(i) * TAU / 5.0;
                let way = vec3(-angle.sin(), angle.cos(), 0.0);
                all.push(ball(
                    Vec3::splat(0.009),
                    way * 0.034 + vec3(0.0, -0.066, 0.01),
                    [1.0, 0.76, 0.55, 1.0],
                ));
            }
            for side in [-1.0, 1.0] {
                all.push(ball(
                    vec3(0.007, 0.01, 0.006),
                    vec3(0.011 * side, -0.06, 0.011),
                    EYE,
                ));
            }
            all
        }
        Catch::Key => {
            let brass = [0.88, 0.68, 0.3, 1.0];
            let ring = (0..12u8).map(|i| {
                let angle = f32::from(i) * TAU / 12.0;
                let way = vec3(angle.cos(), angle.sin(), 0.0);
                turned(
                    PropShape::Sphere,
                    vec3(0.012, 0.018, 0.011),
                    angle,
                    way * 0.024 + Vec3::NEG_Y * 0.028,
                    brass,
                )
            });
            let bar = |size: Vec3, at: Vec3| turned(PropShape::Cube, size, 0.0, at, brass);
            ring.chain([
                bar(vec3(0.012, 0.085, 0.011), vec3(0.0, -0.092, 0.0)),
                bar(vec3(0.028, 0.011, 0.009), vec3(0.016, -0.127, 0.0)),
                bar(vec3(0.021, 0.011, 0.009), vec3(0.013, -0.107, 0.0)),
            ])
            .collect()
        }
        Catch::Pearl => {
            let shell = [0.55, 0.52, 0.68, 1.0];
            vec![
                (
                    PropShape::Sphere,
                    part(
                        vec3(0.115, 0.08, 0.03),
                        Quat::from_rotation_x(-0.35),
                        vec3(0.0, -0.045, -0.012),
                    ),
                    shell,
                ),
                (
                    PropShape::Sphere,
                    part(
                        vec3(0.095, 0.062, 0.028),
                        Quat::from_rotation_x(-0.35),
                        vec3(0.0, -0.046, -0.006),
                    ),
                    [0.93, 0.86, 0.94, 1.0],
                ),
                ball(vec3(0.115, 0.035, 0.07), vec3(0.0, -0.09, 0.012), shell),
                ball(
                    Vec3::splat(0.042),
                    vec3(0.0, -0.064, 0.024),
                    [0.99, 0.97, 0.95, 1.0],
                ),
                ball(
                    Vec3::splat(0.011),
                    vec3(-0.009, -0.054, 0.041),
                    [1.0, 1.0, 1.0, 1.0],
                ),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hauls(time: f32) -> Option<Haul> {
        let catch = Catch::SmallFish;
        Some(Haul { catch, time })
    }

    #[test]
    fn nibbles_now_and_then() {
        assert!(nibble(1.0).abs() < 1e-6);
        assert!(nibble(NIBBLES_S - PULL_S * 0.5).abs() > 0.1);
    }

    #[test]
    fn one_hand_holds_the_rod_and_the_other_one_winds() {
        let mut last = pose(3.0, hauls(0.0));
        assert!(last.left.distance(pose(3.0, None).left) < 1e-3, "no jump");
        let mut crank = moment(3.0, hauls(0.0)).crank;
        let start = crank;
        for step in 1..=800u16 {
            let time = f32::from(step) * 0.01;
            let now = pose(3.0 + time, hauls(time));
            assert!(now.left.distance(last.left) < 0.02, "jumps at {time}");
            assert!(now.right.distance(last.right) < 0.01, "jumps at {time}");
            last = now;
            let m = moment(3.0 + time, hauls(time));
            assert!(m.crank >= crank - 1e-3, "never backwards");
            crank = m.crank;
            let [Some(holds), Some(winds)] = last.grips else {
                panic!("an open hand");
            };
            let held = |wrist: Vec3, g: &Grip| wrist + g.fingers * PALM.x + g.palm * PALM.y;
            let frame = frame(m.raise);
            let at_knob = held(last.left, &winds);
            assert!(at_knob.distance(frame.transform_point3(knob(m.crank))) < 1e-4);
            let cork = frame.transform_point3(Vec3::X * HELD_AT);
            assert!(held(last.right, &holds).distance(cork) < 1e-4);
            // The thumb of the right hand is along the rod.
            let thumb = holds.fingers.cross(holds.palm);
            assert!(thumb.dot(frame.transform_vector3(Vec3::X)) > 0.99);
        }
        assert!((crank - start - TAU * TURNS).abs() < 0.3);
        let line = |t: f32| moment(3.0, hauls(t)).line;
        assert!(line(0.5) > 0.7 && line(6.0) < 0.2);
    }

    #[test]
    fn every_catch_has_its_own_looks() {
        let mut seen: Vec<String> = Vec::new();
        for catch in Catch::ALL {
            let parts = looks(catch, 6.0);
            for (_, place, color) in &parts {
                let at = place.translation;
                assert!(
                    at.y < 0.02 && at.y > -0.24 && at.x.abs() < 0.12,
                    "{catch:?}"
                );
                assert!(place.is_finite() && color[3] > 0.0);
            }
            let look = format!("{:?}", parts.iter().map(|p| p.2).collect::<Vec<_>>());
            assert!(!seen.contains(&look), "{catch:?}");
            seen.push(look);
        }
    }
}
