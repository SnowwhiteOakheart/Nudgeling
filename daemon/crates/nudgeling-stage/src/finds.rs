//! What the figure found while the user worked, on its open hand.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, LazyLock};

use glam::{Affine3A, Quat, Vec3, vec3};
use nudgeling_figure::Gesture;
use nudgeling_figure::rig::{Prop, PropMesh, PropShape};
use nudgeling_protocol::Find;

use crate::controller::Controller;
use crate::geom::smoothstep;
use crate::keepsakes::{Parts, ring};
use crate::meal::in_hand;
use crate::weather_props::quad;

const RED: [f32; 4] = [0.86, 0.25, 0.32, 1.0];
const DARK_RED: [f32; 4] = [0.62, 0.13, 0.22, 1.0];
const NUT: [f32; 4] = [0.72, 0.47, 0.22, 1.0];
const BARK: [f32; 4] = [0.42, 0.28, 0.17, 1.0];
const SKY: [f32; 4] = [0.35, 0.62, 0.88, 1.0];
const WHITE: [f32; 4] = [0.96, 0.96, 0.95, 1.0];
const STONE: [f32; 4] = [0.5, 0.54, 0.6, 1.0];
const GLASS: [f32; 4] = [0.6, 0.88, 0.95, 0.45];
const SHELL: [f32; 4] = [0.9, 0.72, 0.52, 1.0];
const STEEL: [f32; 4] = [0.35, 0.55, 0.9, 1.0];
const AUTUMN: [f32; 4] = [0.93, 0.47, 0.13, 1.0];
const CLOVER: [f32; 4] = [0.24, 0.67, 0.32, 1.0];
const YOUNG: [f32; 4] = [0.58, 0.84, 0.48, 1.0];
const GOLD: [f32; 4] = [0.95, 0.74, 0.27, 1.0];
const OLD_GOLD: [f32; 4] = [0.76, 0.54, 0.16, 1.0];
const VIOLET: [f32; 4] = [0.66, 0.36, 0.93, 1.0];
const LIGHT: [f32; 4] = [1.0, 0.92, 0.5, 1.0];

/// What lies on its hand while it shows it, coming and going with the arm.
#[must_use]
pub fn props(find: Option<Find>, c: &Controller) -> Vec<Prop> {
    let motion = Gesture::ShowFind;
    let Some(find) = find.filter(|_| c.gesture() == Some(motion)) else {
        return Vec::new();
    };
    let time = c.gesture_time();
    let out = smoothstep(0.35, 0.9, motion.weight(time));
    let Some(hand) = in_hand(motion, false, c).filter(|_| out > 0.01) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    let mut parts = Parts {
        place: hand * Affine3A::from_scale(Vec3::splat(out)),
        size: out * c.rig().height(),
        all: &mut all,
    };
    draw(find, &mut parts, time);
    all
}

/// One of them, in body heights; it lies at 0 and faces the user.
pub(crate) fn draw(find: Find, p: &mut Parts<'_>, time: f32) {
    match find {
        Find::Button => button(p),
        Find::Acorn => acorn(p),
        Find::Feather => feather(p),
        Find::Pebble => pebble(p),
        Find::Marble => marble(p),
        Find::Snail => snail(p),
        Find::Clip => clip(p),
        Find::Leaf => leaf(p),
        Find::Clover => clover(p),
        Find::Coin => coin(p),
        Find::Gem => gem(p, time),
        Find::Star => star(p, time),
    }
}

fn ball(p: &mut Parts<'_>, size: Vec3, at: Vec3, color: [f32; 4]) {
    p.turned(PropShape::Sphere, size, Quat::IDENTITY, at, color);
}

/// Leans back a little, as things on a hand do.
fn leaning() -> Quat {
    Quat::from_rotation_x(-0.35)
}

/// A round disc that stands on its rim and faces the user.
fn disc(p: &mut Parts<'_>, wide: f32, thick: f32, at: Vec3, color: [f32; 4]) {
    let turn = leaning() * Quat::from_rotation_x(PI * 0.5);
    p.turned(
        PropShape::Cylinder,
        vec3(wide, thick, wide),
        turn,
        at,
        color,
    );
}

fn circle(p: &mut Parts<'_>, radius: f32, middle: Vec3, thick: f32, color: [f32; 4]) {
    let turn = leaning() * Quat::from_rotation_x(PI * 0.5);
    p.tube(ring(radius, 0.0).map(|at| middle + turn * at), thick, color);
}

fn button(p: &mut Parts<'_>) {
    let middle = vec3(0.0, 0.026, 0.0);
    disc(p, 0.054, 0.008, middle, RED);
    circle(
        p,
        0.025,
        middle + leaning() * vec3(0.0, 0.0, 0.004),
        0.0032,
        DARK_RED,
    );
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let hole = middle + leaning() * vec3(0.0065 * x, 0.0065 * y, 0.0045);
        disc(p, 0.0075, 0.002, hole, BARK);
    }
}

fn acorn(p: &mut Parts<'_>) {
    ball(p, vec3(0.036, 0.05, 0.036), vec3(0.0, 0.025, 0.0), NUT);
    ball(p, vec3(0.006, 0.01, 0.006), vec3(0.0, 0.001, 0.0), BARK);
    ball(p, vec3(0.043, 0.026, 0.043), vec3(0.0, 0.042, 0.0), BARK);
    for (radius, y) in [(0.0205, 0.039), (0.019, 0.046), (0.013, 0.052)] {
        p.tube(ring(radius, y), 0.0018, NUT);
    }
    let stem = [
        vec3(0.0, 0.052, 0.0),
        vec3(0.002, 0.06, 0.0),
        vec3(0.007, 0.066, 0.0),
    ];
    p.tube(stem, 0.0028, BARK);
}

fn feather(p: &mut Parts<'_>) {
    let turn = Quat::from_rotation_z(-0.45) * leaning();
    let vane = Affine3A::from_scale_rotation_translation(
        vec3(0.036, 0.085, 0.02),
        turn,
        turn * vec3(0.0, 0.014, 0.0),
    );
    p.mesh(&VANE, vane, SKY);
    let tip = Affine3A::from_scale_rotation_translation(
        vec3(0.02, 0.03, 0.02),
        turn,
        turn * vec3(0.0, 0.07, 0.002),
    );
    p.mesh(&VANE, tip, WHITE);
    let shaft = (0..=6_u8).map(|i| turn * vec3(0.0, 0.016 * f32::from(i), 0.002));
    p.tube(shaft, 0.0016, WHITE);
}

fn pebble(p: &mut Parts<'_>) {
    ball(p, vec3(0.062, 0.036, 0.044), vec3(0.0, 0.018, 0.0), STONE);
    for (x, wide) in [(-0.008, 0.0022), (0.004, 0.0014)] {
        // Around it, where it is as thick as this.
        let share = (1.0_f32 - (x / 0.031) * (x / 0.031)).sqrt();
        let band = (0..=20_u8).map(move |i| {
            let (sin, cos) = (TAU * f32::from(i) / 20.0).sin_cos();
            vec3(x, 0.018 + 0.0181 * share * sin, 0.0221 * share * cos)
        });
        p.tube(band, wide, WHITE);
    }
}

fn marble(p: &mut Parts<'_>) {
    let middle = vec3(0.0, 0.024, 0.0);
    for (turn, color) in [(0.0, RED), (TAU / 3.0, GOLD), (TAU / 1.5, STEEL)] {
        let swirl = (0..=10_u8).map(move |i| {
            let y = f32::from(i) / 5.0 - 1.0;
            let (sin, cos) = (turn + 2.2 * y).sin_cos();
            let wide = 0.011 * (1.0 - y * y).sqrt();
            middle + vec3(wide * sin, 0.017 * y, wide * cos)
        });
        p.tube(swirl, 0.0032, color);
    }
    ball(p, Vec3::splat(0.048), middle, GLASS);
    ball(
        p,
        Vec3::splat(0.008),
        middle + vec3(-0.009, 0.011, 0.017),
        WHITE,
    );
}

/// A shell somebody moved out of.
fn snail(p: &mut Parts<'_>) {
    let middle = vec3(-0.002, 0.026, 0.0);
    let turn = leaning();
    let round = |p: &mut Parts<'_>, size: Vec3, at: Vec3, color: [f32; 4]| {
        p.turned(PropShape::Sphere, size, turn, middle + turn * at, color);
    };
    round(p, vec3(0.05, 0.048, 0.026), Vec3::ZERO, SHELL);
    // Where the snail came out.
    round(
        p,
        vec3(0.026, 0.02, 0.024),
        vec3(0.02, -0.014, 0.001),
        SHELL,
    );
    round(
        p,
        vec3(0.013, 0.014, 0.018),
        vec3(0.028, -0.015, 0.003),
        BARK,
    );
    // Winds inwards on the shell, which is flatter at its rim.
    let winds = (0..=48_u8).map(|i| {
        let share = f32::from(i) / 48.0;
        let (sin, cos) = (TAU * 2.4 * share - 1.9).sin_cos();
        let away = 0.0235 * share;
        let front = 0.0133 * (1.0 - (away / 0.0252).powi(2)).sqrt();
        middle + turn * vec3(away * cos, away * sin, front)
    });
    p.tube(winds, 0.0026, BARK);
}

fn clip(p: &mut Parts<'_>) {
    // Half a circle around (x, y), over the top or below.
    let bend = |x: f32, y: f32, radius: f32, up: bool| {
        (0..=8_u8).map(move |i| {
            let (sin, cos) = (PI * f32::from(i) / 8.0).sin_cos();
            if up {
                vec3(x + radius * cos, y + radius * sin, 0.0)
            } else {
                vec3(x - radius * cos, y - radius * sin, 0.0)
            }
        })
    };
    let turn = Quat::from_rotation_z(0.3) * leaning();
    let wire = std::iter::once(vec3(-0.007, 0.046, 0.0))
        .chain(bend(0.001, 0.02, 0.008, false))
        .chain(bend(-0.002, 0.056, 0.011, true))
        .chain(bend(0.001, 0.014, 0.014, false))
        .chain(std::iter::once(vec3(0.015, 0.05, 0.0)));
    p.tube(wire.map(|at| turn * at), 0.0024, STEEL);
}

fn leaf(p: &mut Parts<'_>) {
    let foot = vec3(0.0, 0.012, 0.0);
    // Five points, as of a maple.
    for (angle, long) in [
        (0.0, 0.06),
        (0.85, 0.05),
        (-0.85, 0.05),
        (1.75, 0.034),
        (-1.75, 0.034),
    ] {
        let turn = leaning() * Quat::from_rotation_z(angle);
        let size = vec3(0.032, long, 0.012);
        p.mesh(
            &VANE,
            Affine3A::from_scale_rotation_translation(size, turn, foot),
            AUTUMN,
        );
        let vein = [foot, foot + turn * vec3(0.0, long * 0.8, 0.002)];
        p.tube(vein, 0.0012, DARK_RED);
    }
    p.tube([foot, foot + vec3(0.004, -0.014, 0.006)], 0.0018, DARK_RED);
}

/// With four leaves.
fn clover(p: &mut Parts<'_>) {
    let middle = vec3(0.0, 0.036, 0.0);
    for i in 0..4_u8 {
        let turn = leaning() * Quat::from_rotation_z(TAU * (f32::from(i) + 0.5) / 4.0);
        // Two halves make a heart.
        for s in [-1.0, 1.0] {
            let half = turn * Quat::from_rotation_z(-0.55 * s);
            let at = middle + turn * vec3(0.0055 * s, 0.0145, 0.0);
            p.turned(
                PropShape::Sphere,
                vec3(0.0155, 0.025, 0.004),
                half,
                at,
                CLOVER,
            );
        }
        let vein = [middle, middle + turn * vec3(0.0, 0.019, 0.0024)];
        p.tube(vein, 0.0012, YOUNG);
    }
    let stem = [middle, vec3(0.003, 0.018, 0.002), vec3(0.0, 0.0, 0.004)];
    p.tube(stem, 0.0018, CLOVER);
}

fn coin(p: &mut Parts<'_>) {
    let middle = vec3(0.0, 0.027, 0.0);
    let front = leaning() * vec3(0.0, 0.0, 0.0035);
    disc(p, 0.054, 0.006, middle, GOLD);
    circle(p, 0.0255, middle + front, 0.0024, OLD_GOLD);
    let crown = Affine3A::from_scale_rotation_translation(
        vec3(0.016, 0.016, 0.003),
        leaning(),
        middle + front,
    );
    p.mesh(&STAR, crown, OLD_GOLD);
}

fn gem(p: &mut Parts<'_>, time: f32) {
    let turn = Quat::from_rotation_x(0.15) * Quat::from_rotation_y(0.5 + 0.25 * (time * 0.9).sin());
    let part = Affine3A::from_scale_rotation_translation(Vec3::splat(0.027), turn, Vec3::Y * 0.028);
    p.mesh(&CUT, part, VIOLET);
    glows(
        p,
        vec3(0.0, 0.028, 0.0),
        [0.75, 0.5, 1.0, 0.3 + 0.08 * (time * 2.6).sin()],
    );
}

fn star(p: &mut Parts<'_>, time: f32) {
    let middle = vec3(0.0, 0.034, 0.0);
    let turn = Quat::from_rotation_z(0.08 * (time * 1.4).sin());
    let part = Affine3A::from_scale_rotation_translation(vec3(0.034, 0.034, 0.012), turn, middle);
    p.mesh(&STAR, part, LIGHT);
    glows(p, middle, [1.0, 0.85, 0.4, 0.4 + 0.1 * (time * 3.1).sin()]);
}

fn glows(p: &mut Parts<'_>, at: Vec3, color: [f32; 4]) {
    p.turned(
        PropShape::Soft,
        Vec3::splat(0.12),
        Quat::IDENTITY,
        at,
        color,
    );
}

/// A flat blade, 1 long along y and 1 wide, folded along its middle.
static VANE: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    const STEPS: u8 = 8;
    let mut mesh = PropMesh::default();
    let point = |step: u8, side: f32| {
        let y = f32::from(step) / f32::from(STEPS);
        let wide = 0.5 * (PI * y.powf(0.8)).sin().max(0.0);
        vec3(side * wide, y, -0.5 * wide * side.abs())
    };
    for step in 0..STEPS {
        for (from, to) in [(-1.0, 0.0), (0.0, 1.0)] {
            let corners = [
                point(step, from),
                point(step + 1, from),
                point(step + 1, to),
                point(step, to),
            ];
            quad(&mut mesh, corners);
        }
    }
    Arc::new(mesh)
});

/// Five points, 1 from its middle to a tip, raised to 1 in the middle.
static STAR: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    let mut mesh = PropMesh::default();
    let rim = |i: u8| {
        let (sin, cos) = (TAU * f32::from(i) / 10.0).sin_cos();
        let away = if i.is_multiple_of(2) { 1.0 } else { 0.46 };
        vec3(sin * away, cos * away, 0.0)
    };
    for i in 0..10 {
        for front in [Vec3::Z, Vec3::NEG_Z] {
            quad(&mut mesh, [front, rim(i), rim(i + 1), front]);
        }
    }
    Arc::new(mesh)
});

/// A cut stone, about 1 from its middle to its rim.
static CUT: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    const SIDES: u8 = 8;
    let mut mesh = PropMesh::default();
    let at = |i: u8, away: f32, y: f32| {
        let (sin, cos) = (TAU * f32::from(i) / f32::from(SIDES)).sin_cos();
        vec3(sin * away, y, cos * away)
    };
    for i in 0..SIDES {
        let (table, crown, tip) = (0.62, 0.3, vec3(0.0, -1.0, 0.0));
        let top = vec3(0.0, table, 0.0);
        quad(
            &mut mesh,
            [top, at(i, 0.6, table), at(i + 1, 0.6, table), top],
        );
        quad(
            &mut mesh,
            [
                at(i, 0.6, table),
                at(i, 1.0, crown),
                at(i + 1, 1.0, crown),
                at(i + 1, 0.6, table),
            ],
        );
        quad(
            &mut mesh,
            [at(i, 1.0, crown), tip, tip, at(i + 1, 1.0, crown)],
        );
    }
    Arc::new(mesh)
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller, run};

    #[test]
    fn lies_on_the_hand_while_it_is_shown() {
        let mut c = controller();
        for find in Find::ALL {
            c.play(Gesture::ShowFind);
            assert!(props(Some(find), &c).is_empty(), "not there yet");
            for _ in 0..150 {
                run(&mut c, DT);
            }
            let all = props(Some(find), &c);
            assert!(!all.is_empty(), "{find:?}");
            assert!(all.iter().all(|p| p.transform.is_finite()));
            assert!(props(None, &c).is_empty());
            for _ in 0..600 {
                run(&mut c, DT);
            }
            assert!(props(Some(find), &c).is_empty(), "put away");
        }
    }
}
