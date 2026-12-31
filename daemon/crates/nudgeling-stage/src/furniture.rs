//! The pieces that become of finds, for the figure's own place.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, Quat, Vec3, vec3};
use nudgeling_figure::rig::PropShape;
use nudgeling_protocol::{Find, Keepsake};

use crate::finds;
use crate::keepsakes::{Parts, ring};

const WOOD: [f32; 4] = [0.55, 0.36, 0.22, 1.0];
const DARK_WOOD: [f32; 4] = [0.36, 0.23, 0.15, 1.0];
const LIGHT_WOOD: [f32; 4] = [0.78, 0.6, 0.4, 1.0];
const CREAM: [f32; 4] = [0.95, 0.89, 0.78, 1.0];
const PAPER: [f32; 4] = [0.98, 0.96, 0.9, 1.0];
const BRASS: [f32; 4] = [0.9, 0.7, 0.33, 1.0];
const IRON: [f32; 4] = [0.27, 0.28, 0.33, 1.0];
const POT: [f32; 4] = [0.78, 0.42, 0.3, 1.0];
const SOIL: [f32; 4] = [0.27, 0.19, 0.14, 1.0];
const MOSS: [f32; 4] = [0.36, 0.58, 0.28, 1.0];
const CROWN: [f32; 4] = [0.3, 0.56, 0.27, 1.0];
const YOUNG: [f32; 4] = [0.48, 0.71, 0.33, 1.0];
const GLASS: [f32; 4] = [0.75, 0.92, 0.97, 0.2];
const SHINE: [f32; 4] = [1.0, 1.0, 1.0, 0.75];
/// Of buttons and marbles.
const COLORS: [[f32; 4]; 6] = [
    [0.86, 0.3, 0.36, 1.0],
    [0.96, 0.74, 0.3, 1.0],
    [0.35, 0.62, 0.86, 1.0],
    [0.45, 0.72, 0.45, 1.0],
    [0.68, 0.48, 0.85, 1.0],
    [0.95, 0.55, 0.38, 1.0],
];

/// Draws `piece` if it is made of finds, in body heights from its place.
pub fn draw(piece: Keepsake, p: &mut Parts<'_>, time: f32) {
    match piece {
        Keepsake::Rug => rug(p),
        Keepsake::Oak => oak(p, time),
        Keepsake::Dreamcatcher => dreamcatcher(p, time),
        Keepsake::Terrarium => terrarium(p, time),
        Keepsake::Marbles => marbles(p),
        Keepsake::Picture => picture(p, time),
        Keepsake::Chest => chest(p, time),
        Keepsake::Crystal => crystal(p, time),
        Keepsake::Starlight => starlight(p, time),
        Keepsake::Cushion
        | Keepsake::Plant
        | Keepsake::Cup
        | Keepsake::Shell
        | Keepsake::Lantern => {}
    }
}

fn round(p: &mut Parts<'_>, size: Vec3, at: Vec3, color: [f32; 4]) {
    p.turned(PropShape::Sphere, size, Quat::IDENTITY, at, color);
}

fn disc(p: &mut Parts<'_>, wide: f32, high: f32, at: Vec3, color: [f32; 4]) {
    let size = vec3(wide, high, wide);
    p.turned(PropShape::Cylinder, size, Quat::IDENTITY, at, color);
}

fn block(p: &mut Parts<'_>, size: Vec3, at: Vec3, color: [f32; 4]) {
    p.turned(PropShape::Cube, size, Quat::IDENTITY, at, color);
}

/// A find, `size` times as large as on the hand.
fn find(p: &mut Parts<'_>, what: Find, at: Vec3, turn: Quat, size: f32, time: f32) {
    let place = p.place * Affine3A::from_scale_rotation_translation(Vec3::splat(size), turn, at);
    let mut part = Parts {
        place,
        size: p.size * size,
        all: p.all,
    };
    finds::draw(what, &mut part, time);
}

/// Oval, of buttons sewn on in rings.
fn rug(p: &mut Parts<'_>) {
    const DEEP: f32 = 0.44;
    let middle = vec3(0.0, 0.002, 0.018);
    let size = vec3(0.56, 0.004, 0.56 * DEEP);
    p.turned(PropShape::Cylinder, size, Quat::IDENTITY, middle, CREAM);
    let around =
        |radius: f32, y: f32| ring(radius, y).map(move |at| middle + vec3(at.x, at.y, at.z * DEEP));
    p.tube(around(0.278, 0.002), 0.0035, WOOD);
    disc(p, 0.05, 0.004, middle + Vec3::Y * 0.004, COLORS[1]);
    for (count, radius, first) in [(8_u8, 0.085, 0_usize), (15, 0.165, 2), (22, 0.24, 4)] {
        for i in 0..count {
            let (sin, cos) = (TAU * f32::from(i) / f32::from(count)).sin_cos();
            let at = middle + vec3(radius * sin, 0.004, radius * cos * DEEP);
            let color = COLORS[(usize::from(i) + first) % COLORS.len()];
            let oval = vec3(0.05, 0.004, 0.05 * 0.72);
            p.turned(PropShape::Cylinder, oval, Quat::IDENTITY, at, color);
            for x in [-0.007, 0.007] {
                disc(p, 0.006, 0.001, at + vec3(x, 0.0024, 0.0), DARK_WOOD);
            }
        }
    }
}

/// In a clay pot, with its first acorns.
fn oak(p: &mut Parts<'_>, time: f32) {
    for i in 0..5_u8 {
        let share = f32::from(i) / 4.0;
        let at = Vec3::Y * (0.008 + 0.015 * f32::from(i));
        disc(p, 0.078 + 0.026 * share, 0.0155, at, POT);
    }
    disc(p, 0.118, 0.016, Vec3::Y * 0.082, POT);
    disc(p, 0.1, 0.003, Vec3::Y * 0.09, SOIL);
    let fork = vec3(0.004, 0.17, 0.0);
    p.tube(
        [Vec3::Y * 0.085, vec3(-0.004, 0.13, 0.002), fork],
        0.0085,
        DARK_WOOD,
    );
    for (end, wide) in [
        (vec3(-0.05, 0.225, 0.0), 0.0055),
        (vec3(0.055, 0.23, 0.005), 0.0055),
        (vec3(0.004, 0.255, -0.01), 0.006),
    ] {
        p.tube(
            [fork, fork.lerp(end, 0.5) + Vec3::Y * 0.006, end],
            wide,
            DARK_WOOD,
        );
    }
    for (at, size, color) in [
        (vec3(0.0, 0.25, -0.02), vec3(0.15, 0.13, 0.11), CROWN),
        (vec3(-0.062, 0.222, 0.0), vec3(0.105, 0.09, 0.09), CROWN),
        (vec3(0.064, 0.228, 0.004), vec3(0.11, 0.092, 0.09), CROWN),
        (vec3(-0.026, 0.284, 0.008), vec3(0.095, 0.075, 0.08), YOUNG),
        (vec3(0.036, 0.276, 0.016), vec3(0.085, 0.07, 0.075), YOUNG),
        (vec3(0.0, 0.228, 0.034), vec3(0.08, 0.062, 0.05), YOUNG),
    ] {
        round(p, size, at, color);
    }
    // They hang, so they are upside down.
    let hangs = Quat::from_rotation_z(PI);
    for at in [
        vec3(-0.056, 0.2, 0.044),
        vec3(0.052, 0.206, 0.048),
        vec3(0.004, 0.22, 0.06),
    ] {
        find(p, Find::Acorn, at, hangs, 0.42, time);
    }
}

/// On a stand, with feathers that swing a little.
fn dreamcatcher(p: &mut Parts<'_>, time: f32) {
    block(p, vec3(0.13, 0.012, 0.06), Vec3::Y * 0.006, WOOD);
    let post = (0..=12_u8).map(|i| {
        let share = f32::from(i) / 12.0;
        let bow = (share - 0.72).max(0.0) / 0.28;
        let (sin, cos) = (0.5 * PI * bow).sin_cos();
        if bow > 0.0 {
            vec3(
                -0.095 + 0.095 * sin,
                0.245 + 0.08 * (1.0 - cos).sqrt(),
                -0.005,
            )
        } else {
            vec3(-0.055 - 0.04 * share / 0.72, 0.245 * share / 0.72, -0.005)
        }
    });
    p.tube(post, 0.006, WOOD);
    let middle = vec3(0.0, 0.222, 0.0);
    p.tube(
        [vec3(0.0, 0.325, -0.005), middle + Vec3::Y * 0.078],
        0.0014,
        CREAM,
    );
    let upright = Quat::from_rotation_x(PI * 0.5);
    p.tube(
        ring(0.078, 0.0).map(|at| middle + upright * at),
        0.0055,
        LIGHT_WOOD,
    );
    // Every thread leads to the third point from there, so a star stays open.
    let point = |i: u8, radius: f32| {
        let (sin, cos) = (TAU * f32::from(i) / 10.0).sin_cos();
        middle + vec3(radius * sin, radius * cos, 0.0)
    };
    for i in 0..10 {
        p.tube([point(i, 0.077), point(i + 3, 0.077)], 0.0011, CREAM);
    }
    for (i, color) in [(1, 0), (4, 2), (7, 1)] {
        round(p, Vec3::splat(0.011), point(i, 0.046), COLORS[color]);
    }
    for (x, long, phase) in [(-0.05, 0.022, 0.0), (0.0, 0.034, 1.3), (0.05, 0.022, 2.4)] {
        let top = middle + vec3(x, -(0.0061 - x * x).max(0.0).sqrt(), 0.0);
        let end = top - Vec3::Y * long;
        p.tube([top, end], 0.0013, CREAM);
        round(p, Vec3::splat(0.01), end, COLORS[1]);
        let swing = PI + 0.45 + 0.09 * (time + phase).sin();
        find(
            p,
            Find::Feather,
            end,
            Quat::from_rotation_z(swing),
            0.68,
            time,
        );
    }
}

/// Moss, a stone and a snail's shell below a glass dome.
fn terrarium(p: &mut Parts<'_>, time: f32) {
    disc(p, 0.2, 0.018, Vec3::Y * 0.009, WOOD);
    p.tube(ring(0.099, 0.018), 0.003, BRASS);
    disc(p, 0.176, 0.014, Vec3::Y * 0.024, SOIL);
    for (x, z, wide, high) in [
        (-0.03, -0.02, 0.1, 0.05),
        (0.04, -0.03, 0.08, 0.036),
        (0.02, 0.035, 0.09, 0.024),
        (-0.05, 0.03, 0.06, 0.028),
    ] {
        round(p, vec3(wide, high, wide * 0.8), vec3(x, 0.032, z), MOSS);
    }
    find(
        p,
        Find::Pebble,
        vec3(0.036, 0.037, 0.026),
        Quat::from_rotation_y(0.4),
        0.85,
        time,
    );
    find(
        p,
        Find::Snail,
        vec3(-0.03, 0.045, 0.026),
        Quat::IDENTITY,
        0.85,
        time,
    );
    for (x, z, lean) in [
        (0.03, -0.035, -0.25),
        (0.05, -0.03, -0.6),
        (0.036, -0.03, 0.15),
    ] {
        let turn = Quat::from_rotation_z(lean);
        let foot = vec3(x, 0.045, z);
        let stem = (0..=4_u8).map(|i| {
            let share = f32::from(i) / 4.0;
            foot + turn * vec3(0.02 * share * share, 0.08 * share, 0.0)
        });
        p.tube(stem, 0.0022, CROWN);
        for i in 1..=4_u8 {
            let share = f32::from(i) / 4.0;
            let at = foot + turn * vec3(0.02 * share * share, 0.08 * share, 0.0);
            for s in [-1.0, 1.0] {
                let blade = turn * Quat::from_rotation_z(-0.9 * s);
                let size = vec3(0.008, 0.024, 0.004);
                p.turned(
                    PropShape::Sphere,
                    size,
                    blade,
                    at + blade * Vec3::Y * 0.01,
                    YOUNG,
                );
            }
        }
    }
    // Clear things come last.
    round(p, vec3(0.184, 0.25, 0.184), Vec3::Y * 0.062, GLASS);
    round(p, Vec3::splat(0.02), Vec3::Y * 0.193, BRASS);
    let gleam = Quat::from_rotation_z(-0.35);
    p.turned(
        PropShape::Sphere,
        vec3(0.007, 0.045, 0.004),
        gleam,
        vec3(-0.056, 0.125, 0.05),
        SHINE,
    );
}

/// In a jar with a cork.
fn marbles(p: &mut Parts<'_>) {
    disc(p, 0.12, 0.006, Vec3::Y * 0.003, [0.7, 0.88, 0.94, 0.5]);
    let mut nth = 0;
    for (layer, (count, radius)) in [(6_u8, 0.036), (6, 0.034), (5, 0.03), (3, 0.018)]
        .into_iter()
        .enumerate()
    {
        #[allow(clippy::cast_precision_loss)]
        let layer = layer as f32;
        for i in 0..count {
            let (sin, cos) = (TAU * f32::from(i) / f32::from(count) + 0.55 * layer).sin_cos();
            let at = vec3(radius * sin, 0.024 + 0.029 * layer, radius * cos);
            round(p, Vec3::splat(0.035), at, COLORS[nth % COLORS.len()]);
            round(
                p,
                Vec3::splat(0.0065),
                at + vec3(-0.006, 0.008, 0.0135),
                SHINE,
            );
            nth += 1;
        }
    }
    p.round(PropShape::Cylinder, 0.122, 0.15, 0.078, GLASS);
    p.tube(ring(0.061, 0.153), 0.003, [0.8, 0.94, 0.98, 0.7]);
    p.round(PropShape::Cylinder, 0.09, 0.02, 0.163, GLASS);
    p.tube(ring(0.046, 0.174), 0.0045, [0.8, 0.94, 0.98, 0.8]);
    p.round(PropShape::Cylinder, 0.078, 0.034, 0.186, LIGHT_WOOD);
    // A bow of string at its neck.
    p.tube(ring(0.047, 0.164), 0.0028, COLORS[0]);
    for s in [-1.0_f32, 1.0] {
        let bow = (0..=12_u8).map(|i| {
            let (sin, cos) = (TAU * f32::from(i) / 12.0).sin_cos();
            vec3(s * 0.013 * (1.0 - cos), 0.164 + 0.007 * sin, 0.05)
        });
        p.tube(bow, 0.002, COLORS[0]);
        p.tube(
            [vec3(0.0, 0.164, 0.05), vec3(s * 0.012, 0.14, 0.0635)],
            0.002,
            COLORS[0],
        );
    }
}

/// A leaf and a clover behind glass, on an easel.
fn picture(p: &mut Parts<'_>, time: f32) {
    let top = vec3(0.0, 0.31, -0.02);
    for x in [-1.0, 1.0] {
        p.tube([vec3(0.085 * x, 0.0, 0.03), top], 0.0065, LIGHT_WOOD);
    }
    p.tube([vec3(0.0, 0.0, -0.09), top], 0.006, LIGHT_WOOD);
    block(
        p,
        vec3(0.2, 0.01, 0.03),
        vec3(0.0, 0.082, 0.024),
        LIGHT_WOOD,
    );
    let turn = Quat::from_rotation_x(-0.17);
    let middle = vec3(0.0, 0.172, 0.014);
    let mut flat = |size: Vec3, at: Vec3, color: [f32; 4]| {
        p.turned(PropShape::Cube, size, turn, middle + turn * at, color);
    };
    flat(vec3(0.21, 0.166, 0.006), Vec3::ZERO, PAPER);
    for s in [-1.0, 1.0] {
        flat(
            vec3(0.226, 0.014, 0.014),
            vec3(0.0, 0.083 * s, 0.004),
            DARK_WOOD,
        );
        flat(
            vec3(0.014, 0.18, 0.014),
            vec3(0.106 * s, 0.0, 0.004),
            DARK_WOOD,
        );
    }
    // Both lean back like the paper, more than on the hand.
    let lies = turn * Quat::from_rotation_x(0.35);
    for (what, x, y, size) in [
        (Find::Leaf, -0.045, -0.02, 1.15),
        (Find::Clover, 0.052, -0.045, 1.15),
    ] {
        find(p, what, middle + turn * vec3(x, y, 0.009), lies, size, time);
    }
}

/// Open a little, full of gold.
fn chest(p: &mut Parts<'_>, time: f32) {
    let (wide, deep) = (0.2, 0.12);
    block(p, vec3(wide, 0.085, deep), Vec3::Y * 0.0465, WOOD);
    for y in [0.026, 0.05, 0.074] {
        block(
            p,
            vec3(wide + 0.001, 0.0018, deep + 0.001),
            Vec3::Y * y,
            DARK_WOOD,
        );
    }
    round(p, vec3(0.18, 0.05, 0.1), vec3(0.0, 0.09, 0.0), BRASS);
    for (x, z, lean) in [(-0.05, 0.02, 0.3), (0.0, 0.03, -0.1), (0.05, 0.015, -0.4)] {
        let turn = Quat::from_rotation_z(lean) * Quat::from_rotation_x(-0.5);
        find(p, Find::Coin, vec3(x, 0.092, z), turn, 0.72, time);
    }
    // The lid turns around the edge behind.
    let turn = Quat::from_rotation_x(-0.85);
    let hinge = vec3(0.0, 0.09, -0.5 * deep);
    let lid = |at: Vec3| hinge + turn * (at + vec3(0.0, 0.0, 0.5 * deep));
    let along = turn * Quat::from_rotation_z(PI * 0.5);
    let bulge = vec3(0.09, wide, deep);
    p.turned(
        PropShape::Cylinder,
        bulge,
        along,
        lid(Vec3::Y * 0.004),
        WOOD,
    );
    for x in [-0.075, 0.075] {
        block(
            p,
            vec3(0.017, 0.088, deep + 0.004),
            vec3(x, 0.047, 0.0),
            IRON,
        );
        let band = vec3(0.096, 0.017, deep + 0.006);
        p.turned(
            PropShape::Cylinder,
            band,
            along,
            lid(vec3(x, 0.004, 0.0)),
            IRON,
        );
    }
    block(
        p,
        vec3(0.034, 0.036, 0.008),
        vec3(0.0, 0.066, 0.5 * deep + 0.002),
        BRASS,
    );
    round(
        p,
        vec3(0.008, 0.012, 0.004),
        vec3(0.0, 0.066, 0.5 * deep + 0.007),
        IRON,
    );
    find(
        p,
        Find::Coin,
        vec3(0.125, 0.0, 0.05),
        Quat::from_rotation_x(-0.2),
        0.6,
        time,
    );
}

fn crystal(p: &mut Parts<'_>, time: f32) {
    disc(p, 0.12, 0.012, Vec3::Y * 0.006, DARK_WOOD);
    disc(p, 0.09, 0.016, Vec3::Y * 0.02, WOOD);
    p.tube(ring(0.045, 0.028), 0.003, BRASS);
    // Three claws hold it.
    for i in 0..3_u8 {
        let (sin, cos) = (TAU * (f32::from(i) + 0.5) / 3.0).sin_cos();
        let at = |away: f32, y: f32| vec3(away * sin, y, away * cos);
        p.tube(
            [at(0.03, 0.026), at(0.052, 0.05), at(0.05, 0.085)],
            0.004,
            BRASS,
        );
    }
    find(
        p,
        Find::Gem,
        vec3(0.0, 0.038, 0.0),
        Quat::IDENTITY,
        2.6,
        time,
    );
}

/// It hangs from a bent pole and lights the place.
fn starlight(p: &mut Parts<'_>, time: f32) {
    disc(p, 0.11, 0.012, vec3(-0.05, 0.006, 0.0), IRON);
    let pole = (0..=16_u8).map(|i| {
        let share = f32::from(i) / 16.0;
        let bow = ((share - 0.55) / 0.45).max(0.0);
        let (sin, cos) = (PI * 0.62 * bow).sin_cos();
        vec3(
            -0.05 + 0.055 * (1.0 - cos),
            0.25 * (share / 0.55).min(1.0) + 0.062 * sin,
            0.0,
        )
    });
    p.tube(pole, 0.0048, IRON);
    let (sin, cos) = (PI * 0.62_f32).sin_cos();
    let hook = vec3(-0.05 + 0.055 * (1.0 - cos), 0.25 + 0.062 * sin, 0.0);
    let swing = Quat::from_rotation_z(0.05 * (time * 0.9).sin());
    let below = hook + swing * vec3(0.0, -0.045, 0.0);
    p.tube([hook, below], 0.0014, BRASS);
    find(
        p,
        Find::Star,
        below + swing * vec3(0.0, -0.13, 0.0),
        swing,
        1.9,
        time,
    );
}
