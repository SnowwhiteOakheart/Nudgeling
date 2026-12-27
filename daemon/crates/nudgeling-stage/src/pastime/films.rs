//! The moving pictures on the television: little scenes of flat shapes, with
//! a cut every few seconds. The screen is one wide, its middle is the origin.

use std::f32::consts::PI;

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{GLOWS, Prop, PropShape};
use nudgeling_protocol::Film;

use crate::geom::smoothstep;

/// Height of the screen.
pub(super) const HIGH: f32 = 0.5625;
const HALF: Vec2 = Vec2::new(0.5, HIGH * 0.5);
/// A shot takes so long (s).
const SHOT_S: f32 = 7.0;
/// From one layer to the next.
const LAYER: f32 = 0.0004;

type Color = [f32; 3];

struct Screen<'a> {
    at: Affine3A,
    layer: f32,
    /// Less than 1 while the picture comes on.
    open: f32,
    props: &'a mut Vec<Prop>,
}

impl Screen<'_> {
    fn add(&mut self, shape: PropShape, at: Vec2, size: Vec2, turn: f32, color: Color) {
        self.layer += LAYER;
        let [r, g, b] = color;
        let squeeze = Affine3A::from_scale(vec3(1.0, self.open, 1.0));
        let place = Affine3A::from_scale_rotation_translation(
            size.extend(0.0002),
            Quat::from_rotation_z(turn),
            at.extend(self.layer),
        );
        self.props.push(Prop {
            shape,
            transform: self.at * squeeze * place,
            color: [r, g, b, GLOWS],
        });
    }

    /// A box, cut off at the edge of the screen.
    fn block(&mut self, x: f32, y: f32, wide: f32, high: f32, color: Color) {
        let half = vec2(wide, high) * 0.5;
        let min = (vec2(x, y) - half).max(-HALF);
        let max = (vec2(x, y) + half).min(HALF);
        if min.cmplt(max).all() {
            let middle = (min + max) * 0.5;
            self.add(PropShape::Cube, middle, max - min, 0.0, color);
        }
    }

    /// What cannot be cut off gets smaller towards the edge.
    fn fits(at: Vec2, reach: f32) -> f32 {
        let left = (HALF - at.abs()).min_element();
        (left / reach.max(1e-4)).clamp(0.0, 1.0)
    }

    fn bar(&mut self, at: Vec2, size: Vec2, turn: f32, color: Color) {
        let fits = Self::fits(at, size.length() * 0.5);
        if fits > 0.05 {
            self.add(PropShape::Cube, at, size * fits, turn, color);
        }
    }

    fn oval(&mut self, at: Vec2, size: Vec2, turn: f32, color: Color) {
        let fits = Self::fits(at, size.max_element() * 0.5);
        if fits > 0.05 {
            self.add(PropShape::Sphere, at, size * fits, turn, color);
        }
    }

    fn dot(&mut self, x: f32, y: f32, wide: f32, color: Color) {
        self.oval(vec2(x, y), Vec2::splat(wide), 0.0, color);
    }

    /// Bands from top to bottom.
    fn sky(&mut self, bands: &[Color]) {
        let high = HIGH / bands.len() as f32;
        for (i, color) in bands.iter().enumerate() {
            let y = HALF.y - high * (i as f32 + 0.5);
            self.block(0.0, y, 1.0, high + 0.002, *color);
        }
    }
}

/// Runs through the picture from one side to the other and begins again.
fn passes(time: f32, speed: f32, from: f32) -> f32 {
    (from + time * speed).rem_euclid(1.3) - 0.65
}

/// Some number for each `i`, `0.0..1.0`.
fn any(i: u8, salt: f32) -> f32 {
    ((f32::from(i) * 12.99 + salt).sin() * 437.5).rem_euclid(1.0)
}

/// The light the picture throws into the room.
pub(super) fn light(film: Film, time: f32) -> Vec3 {
    let cut = (time / SHOT_S).floor();
    let shot = 0.8 + 0.2 * (cut * 2.7).sin();
    let flickers = 0.92 + 0.08 * (time * 5.3).sin() * (time * 1.9).cos();
    let color = match film {
        Film::Space => vec3(0.45, 0.5, 1.0),
        Film::Ocean => vec3(0.25, 0.75, 1.0),
        Film::Western => vec3(1.0, 0.65, 0.35),
        Film::Castle => vec3(0.6, 0.45, 0.95),
        Film::Race => vec3(0.85, 0.9, 0.95),
        Film::Mystery => vec3(0.5, 0.65, 0.75),
    };
    color * shot * flickers
}

/// The picture `time` seconds after it came on, on the plane z = 0 of `at`.
pub(super) fn draw(at: Affine3A, film: Film, time: f32, props: &mut Vec<Prop>) {
    let mut screen = Screen {
        at,
        layer: 0.0,
        // At first a line, as with old sets.
        open: 0.02 + 0.98 * smoothstep(0.1, 0.35, time),
        props,
    };
    let is_wide = (time / SHOT_S) as u32 % 2 == 0;
    let s = &mut screen;
    match film {
        Film::Space => space(s, time, is_wide),
        Film::Ocean => ocean(s, time, is_wide),
        Film::Western => western(s, time, is_wide),
        Film::Castle => castle(s, time, is_wide),
        Film::Race => race(s, time, is_wide),
        Film::Mystery => mystery(s, time, is_wide),
    }
}

fn space(s: &mut Screen<'_>, time: f32, is_wide: bool) {
    s.sky(&[[0.03, 0.03, 0.12], [0.05, 0.04, 0.17], [0.09, 0.05, 0.22]]);
    for i in 0..16_u8 {
        let speed = 0.02 + 0.05 * any(i, 3.0);
        let x = -passes(time, speed, any(i, 1.0) * 1.3);
        let y = (any(i, 2.0) - 0.5) * 0.5;
        s.dot(x, y, 0.006 + 0.008 * any(i, 4.0), [1.0, 0.98, 0.85]);
    }
    let rocket = |s: &mut Screen<'_>, at: Vec2, size: f32| {
        let bob = vec2(0.0, 0.012 * (time * 1.7).sin());
        let p = |x: f32, y: f32| at + bob + vec2(x, y) * size;
        let flame = 0.1 + 0.05 * (time * 21.0).sin();
        s.oval(
            p(-0.27 - flame * 0.4, 0.0),
            vec2(0.2 + flame, 0.09) * size,
            0.0,
            [1.0, 0.55, 0.1],
        );
        s.oval(
            p(-0.25, 0.0),
            vec2(0.14, 0.05) * size,
            0.0,
            [1.0, 0.95, 0.5],
        );
        for side in [-1.0, 1.0] {
            s.bar(
                p(-0.17, 0.08 * side),
                vec2(0.14, 0.05) * size,
                -0.7 * side,
                [0.9, 0.2, 0.25],
            );
        }
        s.oval(
            p(0.0, 0.0),
            vec2(0.46, 0.17) * size,
            0.0,
            [0.93, 0.94, 0.98],
        );
        s.oval(p(0.17, 0.0), vec2(0.13, 0.1) * size, 0.0, [0.9, 0.2, 0.25]);
        s.oval(
            p(0.04, 0.0),
            vec2(0.085, 0.085) * size,
            0.0,
            [0.2, 0.3, 0.45],
        );
        s.oval(p(0.04, 0.0), vec2(0.06, 0.06) * size, 0.0, [0.5, 0.85, 1.0]);
    };
    if is_wide {
        let planet = vec2(0.24, 0.08);
        s.oval(planet, vec2(0.25, 0.25), 0.0, [0.93, 0.56, 0.32]);
        s.oval(
            planet + vec2(-0.02, 0.04),
            vec2(0.18, 0.03),
            0.3,
            [1.0, 0.75, 0.5],
        );
        s.oval(
            planet + vec2(0.01, -0.03),
            vec2(0.2, 0.025),
            0.3,
            [0.8, 0.42, 0.26],
        );
        s.oval(planet, vec2(0.38, 0.03), 0.3, [1.0, 0.88, 0.65]);
        rocket(s, vec2(-0.27 + 0.06 * (time % SHOT_S), -0.1), 0.42);
    } else {
        rocket(s, vec2(-0.03, 0.0), 1.0);
        for i in 0..3_u8 {
            let x = -passes(time, 0.7, any(i, 7.0) * 1.3);
            let y = [0.19, -0.2, 0.13][usize::from(i)];
            s.oval(
                vec2(x, y),
                vec2(0.08, 0.07),
                time + f32::from(i),
                [0.5, 0.45, 0.5],
            );
        }
    }
}

fn fish(s: &mut Screen<'_>, at: Vec2, size: f32, way: f32, time: f32, color: Color, stripe: Color) {
    let wag = 0.35 * (time * 9.0).sin();
    s.bar(
        at - vec2(0.55 * way, 0.0) * size,
        vec2(0.34, 0.34) * size,
        PI / 4.0 + wag,
        color,
    );
    s.oval(at, vec2(1.0, 0.58) * size, 0.0, color);
    s.oval(
        at + vec2(0.08 * way, 0.0) * size,
        vec2(0.13, 0.5) * size,
        0.0,
        stripe,
    );
    s.oval(
        at + vec2(0.32 * way, 0.07) * size,
        vec2(0.15, 0.15) * size,
        0.0,
        [1.0, 1.0, 1.0],
    );
    s.oval(
        at + vec2(0.35 * way, 0.07) * size,
        vec2(0.08, 0.08) * size,
        0.0,
        [0.05, 0.08, 0.15],
    );
}

fn ocean(s: &mut Screen<'_>, time: f32, is_wide: bool) {
    s.sky(&[
        [0.2, 0.72, 0.85],
        [0.1, 0.55, 0.78],
        [0.05, 0.4, 0.68],
        [0.04, 0.28, 0.55],
    ]);
    for i in 0..5_u8 {
        let x = -0.4 + 0.2 * f32::from(i) + 0.02 * (time * 0.5).sin();
        s.bar(vec2(x, 0.13), vec2(0.025, 0.22), -0.35, [0.4, 0.82, 0.9]);
    }
    s.block(0.0, -0.265, 1.0, 0.06, [0.9, 0.78, 0.5]);
    for i in 0..5_u8 {
        let x = -0.42 + 0.2 * f32::from(i) + 0.06 * any(i, 1.0);
        for n in 0..4_u8 {
            let up = f32::from(n);
            let sway = 0.012 * up * (time * 1.4 + up * 0.6 + f32::from(i)).sin();
            let green = [0.1, 0.5 + 0.06 * up, 0.32];
            s.oval(
                vec2(x + sway, -0.23 + 0.045 * up),
                vec2(0.022, 0.06),
                -sway * 6.0,
                green,
            );
        }
    }
    if is_wide {
        let kinds: [(Color, Color); 4] = [
            ([1.0, 0.55, 0.12], [1.0, 0.95, 0.9]),
            ([1.0, 0.85, 0.2], [0.2, 0.3, 0.6]),
            ([0.95, 0.35, 0.5], [1.0, 0.8, 0.85]),
            ([0.6, 0.4, 0.95], [0.9, 0.85, 1.0]),
        ];
        for (i, (color, stripe)) in (0_u8..).zip(kinds) {
            let way = if i % 2 == 0 { 1.0 } else { -1.0 };
            let x = way * passes(time, 0.09 + 0.05 * any(i, 5.0), any(i, 6.0) * 1.3);
            let y = -0.12 + 0.1 * f32::from(i) + 0.015 * (time * 1.3 + f32::from(i)).sin();
            fish(
                s,
                vec2(x, y),
                0.1 + 0.05 * any(i, 8.0),
                way,
                time + f32::from(i),
                color,
                stripe,
            );
        }
    } else {
        // A whale goes by, a small fish in front of it.
        let at = vec2(0.18 - 0.05 * (time % SHOT_S), 0.02 + 0.015 * time.sin());
        let blue = [0.18, 0.27, 0.48];
        s.oval(
            at + vec2(0.2, 0.05),
            vec2(0.17, 0.06),
            0.7 + 0.2 * (time * 1.5).sin(),
            blue,
        );
        s.oval(at, vec2(0.46, 0.22), 0.0, blue);
        s.oval(
            at - vec2(0.03, 0.055),
            vec2(0.36, 0.1),
            0.0,
            [0.75, 0.84, 0.92],
        );
        s.dot(at.x - 0.15, at.y + 0.01, 0.022, [1.0, 1.0, 1.0]);
        s.dot(at.x - 0.153, at.y + 0.01, 0.012, [0.03, 0.05, 0.1]);
        s.oval(
            at + vec2(0.02, -0.08),
            vec2(0.12, 0.04),
            -0.6,
            [0.13, 0.21, 0.4],
        );
        let little = vec2(at.x - 0.31, -0.12);
        fish(
            s,
            little,
            0.07,
            -1.0,
            time * 1.6,
            [1.0, 0.55, 0.12],
            [1.0, 0.95, 0.9],
        );
    }
    for i in 0..9_u8 {
        let y = (any(i, 1.0) + time * (0.08 + 0.05 * any(i, 2.0))).fract() * HIGH - HALF.y;
        let x = any(i, 3.0) * 0.94 - 0.47 + 0.008 * (time * 3.0 + f32::from(i)).sin();
        s.dot(x, y, 0.009 + 0.01 * any(i, 4.0), [0.8, 0.95, 1.0]);
    }
}

fn western(s: &mut Screen<'_>, time: f32, is_wide: bool) {
    s.sky(&[
        [0.55, 0.25, 0.45],
        [0.85, 0.36, 0.35],
        [0.98, 0.55, 0.3],
        [1.0, 0.74, 0.4],
        [1.0, 0.85, 0.55],
    ]);
    let sink = 0.004 * (time % (2.0 * SHOT_S));
    s.dot(
        0.14,
        0.03 - sink,
        if is_wide { 0.2 } else { 0.3 },
        [1.0, 0.95, 0.7],
    );
    let runs = if is_wide { 0.05 } else { 0.12 };
    for i in 0..4_u8 {
        let x = -passes(time, runs * 0.4, f32::from(i) * 0.33);
        let high = 0.12 + 0.09 * any(i, 2.0);
        s.block(x, -0.13 + high * 0.5, 0.15, high, [0.6, 0.26, 0.24]);
        s.block(x, -0.125 + high, 0.17, 0.016, [0.72, 0.34, 0.28]);
    }
    s.block(0.0, -0.2, 1.0, 0.17, [0.78, 0.48, 0.28]);
    s.block(0.0, -0.255, 1.0, 0.06, [0.66, 0.38, 0.23]);
    for i in 0..3_u8 {
        let x = -passes(time, runs * 2.0, f32::from(i) * 0.43);
        let green = [0.2, 0.36, 0.22];
        s.block(x, -0.1, 0.03, 0.17, green);
        s.block(x + 0.032, -0.095, 0.05, 0.018, green);
        s.block(x + 0.05, -0.07, 0.018, 0.06, green);
        s.block(x - 0.03, -0.12, 0.05, 0.018, green);
        s.block(x - 0.048, -0.1, 0.018, 0.05, green);
    }
    // The rider gallops.
    let size = if is_wide { 0.55 } else { 1.0 };
    let gallop = time * 9.0;
    let at = vec2(
        -0.12,
        if is_wide { -0.13 } else { -0.08 } + 0.012 * size * gallop.sin().abs(),
    );
    let p = |x: f32, y: f32| at + vec2(x, y) * size;
    let horse = [0.2, 0.1, 0.1];
    for (i, x) in [-0.11, -0.08, 0.08, 0.11].into_iter().enumerate() {
        let swing = 0.7 * (gallop + i as f32 * 1.7).sin();
        s.bar(
            p(x + 0.035 * swing, -0.09),
            vec2(0.022, 0.13) * size,
            swing,
            horse,
        );
    }
    s.oval(p(0.0, 0.0), vec2(0.3, 0.13) * size, 0.0, horse);
    s.bar(p(0.15, 0.065), vec2(0.055, 0.15) * size, -0.65, horse);
    s.oval(p(0.215, 0.12), vec2(0.11, 0.05) * size, -0.35, horse);
    s.oval(
        p(-0.18, 0.01),
        vec2(0.12, 0.035) * size,
        0.5 + 0.2 * gallop.sin(),
        horse,
    );
    s.bar(
        p(-0.01, 0.11),
        vec2(0.065, 0.13) * size,
        -0.12,
        [0.55, 0.16, 0.14],
    );
    s.oval(
        p(0.005, 0.2),
        vec2(0.06, 0.065) * size,
        0.0,
        [0.9, 0.68, 0.52],
    );
    s.oval(
        p(0.005, 0.225),
        vec2(0.15, 0.025) * size,
        0.0,
        [0.3, 0.17, 0.12],
    );
    s.bar(
        p(0.005, 0.245),
        vec2(0.065, 0.045) * size,
        0.0,
        [0.3, 0.17, 0.12],
    );
}

fn castle(s: &mut Screen<'_>, time: f32, is_wide: bool) {
    s.sky(&[
        [0.08, 0.07, 0.25],
        [0.16, 0.11, 0.36],
        [0.28, 0.17, 0.45],
        [0.42, 0.25, 0.5],
    ]);
    for i in 0..9_u8 {
        let blinks = 0.007 + 0.004 * (time * 2.0 + f32::from(i)).sin();
        s.dot(
            any(i, 1.0) * 0.94 - 0.47,
            any(i, 2.0) * 0.25,
            blinks,
            [1.0, 0.95, 0.8],
        );
    }
    s.dot(-0.33, 0.16, 0.13, [1.0, 0.96, 0.8]);
    let size = if is_wide { 1.0 } else { 1.35 };
    let stone = [0.24, 0.22, 0.36];
    let bright = [0.32, 0.29, 0.45];
    s.block(0.0, -0.24, 1.0, 0.1, [0.13, 0.22, 0.2]);
    for (x, wide, high) in [(0.02, 0.09, 0.27), (0.38, 0.09, 0.27), (0.2, 0.11, 0.36)] {
        s.block(
            x * size,
            -0.2 + high * size * 0.5,
            wide * size,
            high * size,
            bright,
        );
        let top = vec2(x, high + 0.02) * size - vec2(0.0, 0.2);
        s.bar(
            top,
            Vec2::splat(wide * size * 0.8),
            PI / 4.0,
            [0.7, 0.25, 0.35],
        );
        s.block(
            x * size,
            top.y - 0.03 * size,
            (wide + 0.02) * size,
            0.03 * size,
            stone,
        );
        let lit = if (time * 0.7 + x * 9.0).sin() > -0.7 {
            [1.0, 0.85, 0.4]
        } else {
            stone
        };
        s.block(
            x * size,
            -0.2 + high * size * 0.62,
            0.024 * size,
            0.05 * size,
            lit,
        );
    }
    s.block(0.2 * size, -0.13, 0.36 * size, 0.16, stone);
    for i in 0..6_u8 {
        s.block(
            (0.05 + 0.06 * f32::from(i)) * size,
            -0.04,
            0.03 * size,
            0.025,
            stone,
        );
    }
    s.block(0.2 * size, -0.165, 0.075 * size, 0.09, [0.14, 0.08, 0.1]);
    // The dragon circles and breathes fire.
    let t = time * 0.7;
    let at = vec2(-0.2 + 0.12 * t.cos(), 0.06 + 0.05 * (t * 2.0).sin());
    let size = if is_wide { 0.8 } else { 1.25 };
    let p = |x: f32, y: f32| at + vec2(x, y) * size;
    let green = [0.25, 0.7, 0.4];
    let flap = (time * 6.0).sin();
    for side in [-1.0, 1.0] {
        let wing = 0.9 * flap + 0.35 * side;
        s.oval(
            p(-0.01 + 0.02 * side, 0.055 * flap.abs() + 0.03),
            vec2(0.05, 0.17) * size,
            wing,
            [0.17, 0.5, 0.35],
        );
    }
    for n in 1..5_u8 {
        let back = f32::from(n);
        let wave = 0.015 * (time * 4.0 - back).sin();
        s.oval(
            p(-0.045 * back, wave),
            Vec2::splat(0.075 - 0.012 * back) * size,
            0.0,
            green,
        );
    }
    s.oval(p(0.0, 0.0), vec2(0.13, 0.075) * size, 0.2, green);
    s.oval(p(0.075, 0.035), vec2(0.075, 0.05) * size, 0.0, green);
    s.oval(
        p(0.085, 0.045),
        Vec2::splat(0.014) * size,
        0.0,
        [1.0, 0.95, 0.3],
    );
    let fire = smoothstep(4.0, 4.4, time % SHOT_S) * (1.0 - smoothstep(6.0, 6.5, time % SHOT_S));
    for n in 0..4_u8 {
        let way = f32::from(n) + (time * 7.0).fract();
        let wide = (0.025 + 0.014 * way) * fire * size;
        let color = [1.0, 0.85 - 0.16 * way, 0.2];
        if wide > 0.004 {
            s.oval(
                p(0.125 + 0.035 * way, 0.03 - 0.006 * way),
                Vec2::splat(wide),
                0.0,
                color,
            );
        }
    }
}

fn car(s: &mut Screen<'_>, at: Vec2, size: f32, lean: f32, color: Color, dark: Color) {
    let p = |x: f32, y: f32| at + vec2(x + lean * y, y) * size;
    for side in [-1.0, 1.0] {
        s.block(
            p(0.13 * side, -0.06).x,
            p(0.0, -0.06).y,
            0.06 * size,
            0.09 * size,
            [0.07, 0.07, 0.09],
        );
    }
    s.block(
        p(0.0, 0.0).x,
        p(0.0, 0.0).y,
        0.34 * size,
        0.11 * size,
        color,
    );
    s.block(
        p(0.0, 0.085).x,
        p(0.0, 0.085).y,
        0.23 * size,
        0.09 * size,
        dark,
    );
    s.block(
        p(0.0, 0.085).x,
        p(0.0, 0.085).y,
        0.19 * size,
        0.06 * size,
        [0.55, 0.8, 0.95],
    );
    s.block(
        p(0.0, 0.145).x,
        p(0.0, 0.145).y,
        0.36 * size,
        0.025 * size,
        dark,
    );
    for side in [-1.0, 1.0] {
        s.oval(
            p(0.125 * side, 0.01),
            vec2(0.06, 0.035) * size,
            0.0,
            [1.0, 0.3, 0.2],
        );
    }
    s.block(
        p(0.0, -0.02).x,
        p(0.0, -0.02).y,
        0.08 * size,
        0.035 * size,
        [1.0, 1.0, 1.0],
    );
}

/// Seen from behind the car: the road comes towards us.
fn race(s: &mut Screen<'_>, time: f32, is_wide: bool) {
    const ROWS: u8 = 9;
    let speed = if is_wide { 1.3 } else { 2.0 };
    let bend = 0.28 * (time * 0.5).sin();
    s.sky(&[[0.35, 0.65, 0.95], [0.5, 0.76, 0.97], [0.68, 0.86, 0.98]]);
    for i in 0..5_u8 {
        let x = passes(0.0, 0.0, f32::from(i) * 0.27 - bend * 0.5 + 2.6);
        let high = 0.05 + 0.05 * any(i, 1.0);
        s.block(x, 0.045 + high * 0.5, 0.16, high, [0.45, 0.6, 0.7]);
    }
    s.block(0.0, -0.118, 1.0, 0.33, [0.35, 0.65, 0.3]);
    for row in 0..ROWS {
        // Near rows are higher, wider and faster.
        let near = f32::from(row) / f32::from(ROWS);
        let next = f32::from(row + 1) / f32::from(ROWS);
        let y = |n: f32| 0.047 - 0.33 * n * n;
        let (top, low) = (y(near), y(next));
        let x = bend * (1.0 - next) * (1.0 - next);
        let wide = 0.05 + 0.8 * next * next;
        let phase = (2.2 / (0.15 + next) + time * speed * 3.0).rem_euclid(2.0) < 1.0;
        let curb = if phase {
            [0.95, 0.25, 0.22]
        } else {
            [0.97, 0.97, 0.97]
        };
        let (middle, high) = ((top + low) * 0.5, top - low + 0.001);
        s.block(x, middle, wide * 1.14, high, curb);
        s.block(x, middle, wide, high, [0.33, 0.34, 0.38]);
        if phase {
            s.block(x, middle, wide * 0.035, high, [1.0, 1.0, 1.0]);
        }
    }
    let rival = vec2(bend * 0.45 + 0.08 * (time * 0.9).sin(), -0.02);
    car(s, rival, 0.35, 0.0, [0.2, 0.45, 0.95], [0.1, 0.2, 0.5]);
    let shakes = 0.003 * (time * 31.0).sin();
    let own = vec2(-bend * 0.35, -0.16 + shakes);
    let size = if is_wide { 0.7 } else { 1.0 };
    car(
        s,
        own,
        size,
        bend * 0.3,
        [0.95, 0.25, 0.2],
        [0.5, 0.1, 0.12],
    );
}

fn mystery(s: &mut Screen<'_>, time: f32, is_wide: bool) {
    s.sky(&[[0.07, 0.1, 0.16], [0.09, 0.13, 0.2], [0.12, 0.18, 0.25]]);
    let slides = if is_wide { 0.02 } else { 0.05 };
    for i in 0..5_u8 {
        let x = -passes(time, slides, f32::from(i) * 0.26);
        let high = 0.28 + 0.13 * any(i, 1.0);
        let wall = [0.14 + 0.03 * any(i, 2.0), 0.16, 0.22];
        s.block(x, -0.17 + high * 0.5, 0.22, high, wall);
        for n in 0..4_u8 {
            let is_lit = any(i * 4 + n, 5.0) > 0.72;
            let color = if is_lit {
                [0.95, 0.8, 0.4]
            } else {
                [0.08, 0.1, 0.15]
            };
            let at = vec2(f32::from(n % 2) * 0.1 - 0.05, f32::from(n / 2) * 0.09);
            s.block(x + at.x, 0.0 + at.y, 0.035, 0.05, color);
        }
    }
    s.block(0.0, -0.225, 1.0, 0.12, [0.17, 0.19, 0.23]);
    let lamp = 0.32;
    s.oval(vec2(lamp, -0.2), vec2(0.28, 0.05), 0.0, [0.5, 0.46, 0.3]);
    s.block(lamp, -0.03, 0.012, 0.34, [0.05, 0.06, 0.08]);
    s.dot(lamp, 0.15, 0.13, [0.45, 0.42, 0.28]);
    s.dot(lamp, 0.15, 0.06, [1.0, 0.92, 0.6]);
    let size = if is_wide { 0.75 } else { 1.15 };
    let step = time * 3.2;
    let at = vec2(-0.24 + 0.035 * (time % SHOT_S), -0.09);
    let p = |x: f32, y: f32| at + vec2(x, y) * size;
    // The beam of the torch searches the ground.
    let aim = -0.28 + 0.16 * (time * 0.9).sin();
    let hand = p(0.075, 0.03);
    for n in 0..6_u8 {
        let far = 0.03 + 0.045 * f32::from(n);
        let spot = hand + Vec2::from_angle(aim) * far * size;
        let glow = 0.75 - 0.08 * f32::from(n);
        let wide = (0.025 + 0.35 * far) * size;
        s.oval(spot, vec2(wide, wide), 0.0, [glow, glow * 0.95, glow * 0.6]);
    }
    let coat = [0.03, 0.04, 0.06];
    for side in [-1.0, 1.0] {
        let swing = 0.35 * step.sin() * side;
        s.bar(p(0.04 * swing, -0.1), vec2(0.03, 0.1) * size, swing, coat);
    }
    s.bar(p(0.0, 0.0), vec2(0.1, 0.16) * size, 0.0, coat);
    s.bar(p(0.045, 0.035), vec2(0.09, 0.025) * size, aim * 0.5, coat);
    s.oval(
        p(0.0, 0.115),
        vec2(0.065, 0.075) * size,
        0.0,
        [0.4, 0.33, 0.3],
    );
    s.oval(p(0.0, 0.14), vec2(0.14, 0.025) * size, 0.0, coat);
    s.bar(p(0.0, 0.165), vec2(0.07, 0.045) * size, 0.0, coat);
    for i in 0..14_u8 {
        let y = HALF.y - (any(i, 1.0) + time * 1.6).fract() * HIGH;
        s.bar(
            vec2(any(i, 2.0) * 0.96 - 0.48, y),
            vec2(0.003, 0.035),
            -0.12,
            [0.5, 0.6, 0.7],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn nothing_leaves_the_screen_and_everything_moves() {
        for film in Film::ALL {
            let mut last: Vec<Affine3A> = Vec::new();
            for step in 0..400_u16 {
                let time = 0.5 + f32::from(step) * 0.11;
                let mut props = Vec::new();
                draw(Affine3A::IDENTITY, film, time, &mut props);
                assert!(
                    (15..130).contains(&props.len()),
                    "{film:?}: {}",
                    props.len()
                );
                for prop in &props {
                    let round = matches!(prop.shape, PropShape::Sphere);
                    for i in 0..8_u8 {
                        let (y, x) = (TAU * f32::from(i) / 8.0 + PI / 4.0).sin_cos();
                        let reach = if round { 0.5 } else { 0.5_f32.hypot(0.5) };
                        if !round && i % 2 == 1 {
                            continue;
                        }
                        let at = prop.transform.transform_point3(vec3(x, y, 0.0) * reach);
                        let inside = at.x.abs() < HALF.x + 1e-3 && at.y.abs() < HALF.y + 1e-3;
                        assert!(inside && at.z > 0.0, "{film:?} at {time}: {at}");
                    }
                }
                let now: Vec<_> = props.iter().map(|p| p.transform).collect();
                assert_ne!(now, last, "{film:?} stands still at {time}");
                last = now;
                assert!(light(film, time).min_element() > 0.0);
            }
        }
    }
}
