//! Small pictures painted from shapes, so that they look the same with every
//! font. All fit into the square of half side `r` around `c`.

use egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2, pos2, vec2};
use nudgeling_protocol::{BlossomColor, Food};

use crate::style::{ACCENT_HOVER, HEART, INK, TEXT};

fn at(c: Pos2, r: f32, x: f32, y: f32) -> Pos2 {
    pos2(c.x + x * r, c.y + y * r)
}

fn polygon(p: &Painter, c: Pos2, r: f32, points: &[(f32, f32)], fill: Color32) {
    let points = points.iter().map(|&(x, y)| at(c, r, x, y)).collect();
    p.add(Shape::convex_polygon(points, fill, Stroke::NONE));
}

fn line(p: &Painter, c: Pos2, r: f32, points: &[(f32, f32)], stroke: Stroke) {
    let points = points.iter().map(|&(x, y)| at(c, r, x, y)).collect();
    p.add(Shape::line(points, stroke));
}

/// Outline of a heart around `c`, `half` wide to each side.
pub(crate) fn heart_points(c: Pos2, half: f32) -> Vec<Pos2> {
    (0..24)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 24.0;
            let x = 16.0 * a.sin().powi(3);
            let y =
                13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
            c + vec2(x, -y) * (half / 16.0)
        })
        .collect()
}

/// A filled heart; the shape is not convex, so it is a fan around the middle.
pub(crate) fn heart(p: &Painter, c: Pos2, half: f32, fill: Color32, edge: Stroke) {
    if half < 0.5 {
        return;
    }
    let points = heart_points(c, half);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, fill);
    for &point in &points {
        mesh.colored_vertex(point, fill);
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(mesh);
    p.add(Shape::closed_line(points, edge));
}

/// A drop around `c`, `r` wide to each side; its tip points `to` there.
pub(crate) fn drop(p: &Painter, c: Pos2, r: f32, to: Vec2, fill: Color32, edge: Stroke) {
    if r < 0.5 {
        return;
    }
    // The tangents from the tip touch the circle 60° beside it.
    let from = to.angle() + std::f32::consts::FRAC_PI_3;
    let arc = (0..=14).map(|i| {
        let a = from + 4.0 / 3.0 * std::f32::consts::PI * i as f32 / 14.0;
        c + Vec2::angled(a) * r
    });
    let points = std::iter::once(c + to * 2.0 * r).chain(arc).collect();
    p.add(Shape::convex_polygon(points, fill, edge));
}

/// A light bulb that shines, around its glass.
pub(crate) fn bulb(p: &Painter, c: Pos2, r: f32, alpha: f32) {
    if r < 0.5 {
        return;
    }
    let edge = Stroke::new(1.5, Color32::WHITE.gamma_multiply(alpha));
    let glow = Color32::from_rgb(255, 214, 70).gamma_multiply(alpha);
    let socket = Color32::from_rgb(118, 122, 138).gamma_multiply(alpha);
    // Rays, but none towards the socket.
    for i in 0..7_u8 {
        let a = std::f32::consts::PI * (-1.15 + 1.3 * f32::from(i) / 6.0);
        let way = Vec2::angled(a);
        for (wide, color) in [(0.26, edge.color), (0.15, glow)] {
            p.line_segment(
                [c + way * r * 1.3, c + way * r * 1.7],
                Stroke::new(r * wide, color),
            );
        }
    }
    let neck = [(-0.42, 0.7), (0.42, 0.7), (0.36, 1.45), (-0.36, 1.45)];
    let neck = neck.map(|(x, y)| at(c, r, x, y)).to_vec();
    p.add(Shape::convex_polygon(neck, socket, edge));
    p.circle(c, r, glow, edge);
    let wire = [
        (-0.3, 0.75),
        (-0.22, 0.1),
        (0.0, 0.32),
        (0.22, 0.1),
        (0.3, 0.75),
    ];
    let dark = Color32::from_rgb(190, 120, 20).gamma_multiply(alpha);
    line(p, c, r, &wire, Stroke::new(r * 0.11, dark));
}

/// An exclamation mark of this height; its foot stands at `foot`.
pub(crate) fn exclamation(p: &Painter, foot: Pos2, high: f32, color: Color32, edge: Color32) {
    if high < 2.0 {
        return;
    }
    let dot = foot - vec2(0.0, high * 0.11);
    let bar = [(-0.13, -1.0), (0.13, -1.0), (0.07, -0.32), (-0.07, -0.32)];
    let bar = bar.map(|(x, y)| at(foot, high, x, y)).to_vec();
    let rim = Stroke::new((high * 0.09).max(2.0), edge);
    p.add(Shape::closed_line(bar.clone(), rim));
    p.circle(dot, high * 0.11, color, rim);
    p.add(Shape::convex_polygon(bar, color, Stroke::NONE));
    p.circle_filled(dot, high * 0.11, color);
}

/// The bulging vein of an angry figure in a manga: four corners that bend
/// towards the middle.
pub(crate) fn vein(p: &Painter, c: Pos2, r: f32, color: Color32, edge: Color32) {
    if r < 0.5 {
        return;
    }
    for (wide, color) in [(0.46, edge), (0.27, color)] {
        for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let points: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = std::f32::consts::FRAC_PI_2 * i as f32 / 10.0;
                    // Around the outer corner.
                    let (sin, cos) = a.sin_cos();
                    at(c, r, x * (1.05 - 0.83 * cos), y * (1.05 - 0.83 * sin))
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(r * wide, color)));
        }
    }
}

/// A quaver, or a `pair` of them, tilted by `turn`.
pub(crate) fn note(
    p: &Painter,
    c: Pos2,
    r: f32,
    turn: f32,
    pair: bool,
    color: Color32,
    edge: Color32,
) {
    if r < 0.5 {
        return;
    }
    let rot = egui::emath::Rot2::from_angle(turn);
    let at = |x: f32, y: f32| c + rot * vec2(x, y) * r;
    let heads: &[f32] = if pair { &[-0.7, 0.75] } else { &[-0.2] };
    for (grow, color) in [(1.4, edge), (0.0, color)] {
        let stem = Stroke::new(0.2 * r + 2.0 * grow, color);
        for &x in heads {
            let head = (0..16).map(|i| {
                let (sin, cos) = (std::f32::consts::TAU * i as f32 / 16.0).sin_cos();
                let way = vec2(cos * (0.46 * r + grow), sin * (0.34 * r + grow));
                at(x, 0.8) + rot * (egui::emath::Rot2::from_angle(-0.35) * way)
            });
            p.add(Shape::convex_polygon(head.collect(), color, Stroke::NONE));
            p.line_segment([at(x + 0.38, 0.7), at(x + 0.38, -0.9)], stem);
        }
        let flag = Stroke::new(0.34 * r + 2.0 * grow, color);
        if pair {
            p.line_segment([at(-0.4, -0.85), at(1.21, -0.85)], flag);
        } else {
            let curve = vec![at(0.18, -0.9), at(0.5, -0.5), at(0.72, -0.1)];
            p.add(Shape::line(curve, stem));
        }
    }
}

pub(crate) fn food(p: &Painter, c: Pos2, r: f32, what: Food) {
    let brown = Color32::from_rgb(0x8a, 0x5a, 0x3b);
    let leaf = Color32::from_rgb(0x6c, 0xc0, 0x6a);
    let cream = Color32::from_rgb(0xff, 0xf3, 0xdc);
    match what {
        Food::Apple => {
            let red = Color32::from_rgb(0xe8, 0x4a, 0x4a);
            p.circle_filled(at(c, r, -0.28, 0.15), 0.62 * r, red);
            p.circle_filled(at(c, r, 0.28, 0.15), 0.62 * r, red);
            let stem = Stroke::new(0.16 * r, brown);
            line(p, c, r, &[(0.0, -0.35), (0.08, -0.85)], stem);
            polygon(
                p,
                c,
                r,
                &[(0.1, -0.65), (0.45, -0.95), (0.7, -0.75), (0.4, -0.55)],
                leaf,
            );
            p.circle_filled(
                at(c, r, -0.42, -0.08),
                0.13 * r,
                Color32::from_white_alpha(120),
            );
        }
        Food::Cake => {
            polygon(
                p,
                c,
                r,
                &[(-0.85, -0.05), (0.85, -0.05), (0.85, 0.75), (-0.85, 0.75)],
                cream,
            );
            let jam = Stroke::new(0.16 * r, HEART);
            line(p, c, r, &[(-0.85, 0.35), (0.85, 0.35)], jam);
            polygon(
                p,
                c,
                r,
                &[(-0.85, -0.3), (0.85, -0.3), (0.85, 0.02), (-0.85, 0.02)],
                HEART,
            );
            p.circle_filled(
                at(c, r, 0.0, -0.52),
                0.24 * r,
                Color32::from_rgb(0xe8, 0x3a, 0x4a),
            );
        }
        Food::Onigiri => {
            let rice = Color32::from_rgb(0xfa, 0xfa, 0xf4);
            polygon(
                p,
                c,
                r,
                &[
                    (-0.2, -0.8),
                    (0.2, -0.8),
                    (0.9, 0.45),
                    (0.7, 0.75),
                    (-0.7, 0.75),
                    (-0.9, 0.45),
                ],
                rice,
            );
            let nori = Color32::from_rgb(0x2f, 0x4a, 0x3a);
            polygon(
                p,
                c,
                r,
                &[(-0.35, 0.15), (0.35, 0.15), (0.35, 0.78), (-0.35, 0.78)],
                nori,
            );
        }
        Food::Tea => {
            let cup = Color32::from_rgb(0xd9, 0xe2, 0xff);
            p.circle_stroke(at(c, r, 0.6, 0.2), 0.28 * r, Stroke::new(0.14 * r, cup));
            polygon(
                p,
                c,
                r,
                &[(-0.75, -0.1), (0.6, -0.1), (0.4, 0.75), (-0.55, 0.75)],
                cup,
            );
            let tea = Color32::from_rgb(0x9c, 0xc4, 0x6a);
            polygon(
                p,
                c,
                r,
                &[(-0.68, -0.1), (0.53, -0.1), (0.5, 0.08), (-0.65, 0.08)],
                tea,
            );
            let steam = Stroke::new(0.09 * r, Color32::from_white_alpha(150));
            line(
                p,
                c,
                r,
                &[(-0.35, -0.3), (-0.22, -0.55), (-0.35, -0.85)],
                steam,
            );
            line(
                p,
                c,
                r,
                &[(0.15, -0.3), (0.28, -0.55), (0.15, -0.85)],
                steam,
            );
        }
    }
}

/// Two eyes peeking: hide and seek.
pub(crate) fn peek(p: &Painter, c: Pos2, r: f32) {
    for x in [-0.45, 0.45] {
        p.circle_filled(at(c, r, x, -0.1), 0.38 * r, TEXT);
        p.circle_filled(at(c, r, x + 0.1, -0.08), 0.18 * r, INK);
    }
    let edge = Stroke::new(0.18 * r, ACCENT_HOVER);
    line(p, c, r, &[(-1.0, 0.45), (1.0, 0.45)], edge);
}

/// The board of tic-tac-toe.
pub(crate) fn board(p: &Painter, c: Pos2, r: f32) {
    let grid = Stroke::new(0.12 * r, TEXT);
    for v in [-0.3, 0.3] {
        line(p, c, r, &[(v, -0.85), (v, 0.85)], grid);
        line(p, c, r, &[(-0.85, v), (0.85, v)], grid);
    }
    cross(
        p,
        at(c, r, -0.6, -0.6),
        0.16 * r,
        Stroke::new(0.12 * r, ACCENT_HOVER),
    );
    p.circle_stroke(c, 0.18 * r, Stroke::new(0.12 * r, HEART));
}

/// A dancing figure.
pub(crate) fn dancer(p: &Painter, c: Pos2, r: f32) {
    let limb = Stroke::new(0.2 * r, HEART);
    p.circle_filled(at(c, r, 0.05, -0.68), 0.26 * r, TEXT);
    line(p, c, r, &[(0.05, -0.38), (-0.1, 0.2)], limb);
    line(
        p,
        c,
        r,
        &[
            (-0.75, -0.55),
            (-0.35, -0.15),
            (0.0, -0.25),
            (0.45, -0.3),
            (0.8, -0.75),
        ],
        limb,
    );
    line(p, c, r, &[(-0.1, 0.2), (-0.45, 0.55), (-0.3, 0.95)], limb);
    line(p, c, r, &[(-0.1, 0.2), (0.4, 0.45), (0.8, 0.4)], limb);
}

/// A cross, as for closing.
pub(crate) fn cross(p: &Painter, c: Pos2, r: f32, stroke: Stroke) {
    line(p, c, r, &[(-1.0, -1.0), (1.0, 1.0)], stroke);
    line(p, c, r, &[(-1.0, 1.0), (1.0, -1.0)], stroke);
}

/// `‹` (`dir` = -1) or `›` (1).
pub(crate) fn chevron(p: &Painter, c: Pos2, r: f32, dir: f32, stroke: Stroke) {
    line(
        p,
        c,
        r,
        &[(-0.5 * dir, -1.0), (0.5 * dir, 0.0), (-0.5 * dir, 1.0)],
        stroke,
    );
}

/// Unfolds (`dir` = 1, points down) or folds (-1).
pub(crate) fn fold(p: &Painter, c: Pos2, r: f32, dir: f32, stroke: Stroke) {
    line(
        p,
        c,
        r,
        &[(-1.0, -0.5 * dir), (0.0, 0.5 * dir), (1.0, -0.5 * dir)],
        stroke,
    );
}

/// The arrow of the send button.
pub(crate) fn send(p: &Painter, c: Pos2, r: f32) {
    polygon(p, c, r, &[(-0.8, -0.8), (1.0, 0.0), (-0.35, -0.1)], TEXT);
    polygon(p, c, r, &[(-0.35, 0.1), (1.0, 0.0), (-0.8, 0.8)], TEXT);
}

/// The settings cog.
pub(crate) fn gear(p: &Painter, c: Pos2, r: f32, color: Color32) {
    for i in 0..8 {
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / 8.0).sin_cos();
        line(
            p,
            c,
            r,
            &[(0.5 * cos, 0.5 * sin), (cos, sin)],
            Stroke::new(0.3 * r, color),
        );
    }
    p.circle_stroke(c, 0.52 * r, Stroke::new(0.3 * r, color));
}

/// Petal and inner color of the blossom.
pub(crate) fn blossom_colors(color: BlossomColor) -> [Color32; 2] {
    let rgb = Color32::from_rgb;
    match color {
        BlossomColor::Pink => [rgb(255, 158, 194), rgb(255, 219, 235)],
        BlossomColor::White => [rgb(219, 224, 240), rgb(255, 255, 255)],
        BlossomColor::Yellow => [rgb(255, 184, 64), rgb(255, 235, 140)],
        BlossomColor::Blue => [rgb(107, 140, 250), rgb(199, 222, 255)],
    }
}

pub(crate) fn blossom(p: &Painter, c: Pos2, r: f32, color: BlossomColor) {
    let [petal, inner] = blossom_colors(color);
    for i in 0..5 {
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / 5.0 - 1.57).sin_cos();
        p.circle_filled(at(c, r, 0.55 * cos, 0.55 * sin), 0.45 * r, petal);
    }
    p.circle_filled(c, 0.42 * r, inner);
    p.circle_filled(c, 0.22 * r, Color32::from_rgb(255, 209, 77));
}
