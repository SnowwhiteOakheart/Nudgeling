//! What the [`Door`](super::Door) looks like: a round arch of light plaster,
//! boards with brass straps, a small round window, ivy, a lantern and a warm
//! hall behind it. Everything is in heights of the figure around the middle of
//! the threshold; the leaf has its origin at the hinge and extends to -x.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, LazyLock};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropMesh, PropShape};

use super::{FRAME, KNOB, TALL, WIDE};
use crate::weather_props::{mesh_at, quad};

type Color = [f32; 4];

const PLASTER: Color = [0.95, 0.89, 0.79, 1.0];
const STONE: Color = [0.80, 0.74, 0.68, 1.0];
/// The boards take turns.
const BOARDS: [Color; 3] = [
    [0.13, 0.41, 0.45, 1.0],
    [0.16, 0.46, 0.50, 1.0],
    [0.12, 0.37, 0.42, 1.0],
];
const GAPS: Color = [0.05, 0.19, 0.23, 1.0];
const BRASS: Color = [1.0, 0.74, 0.32, 1.0];
const IRON: Color = [0.22, 0.18, 0.24, 1.0];
const GLASS: Color = [1.0, 0.9, 0.62, 1.0];
const WALL: Color = [1.0, 0.83, 0.55, 1.0];
const FLOOR: Color = [0.72, 0.43, 0.25, 1.0];
const SKIRTING: Color = [0.99, 0.92, 0.76, 1.0];
const MAT: Color = [0.55, 0.34, 0.22, 1.0];
const MAT_RIM: Color = [0.36, 0.21, 0.16, 1.0];
const IVY: [Color; 2] = [[0.20, 0.47, 0.27, 1.0], [0.36, 0.62, 0.31, 1.0]];
const BLOSSOM: Color = [0.97, 0.56, 0.70, 1.0];
const POT: Color = [0.80, 0.41, 0.28, 1.0];
const GLOW: Color = [1.0, 0.78, 0.40, 0.5];

/// How much of the height is the arch.
const RISE: f32 = 0.25;
const ARCH_STEPS: u8 = 20;
const BOARD_COUNT: u8 = 5;
/// The window, from the floor, and its radius.
const WINDOW: f32 = 0.86;
const PANE: f32 = 0.112;
/// The lantern beside the arch.
const LANTERN: Vec3 = vec3(-0.45, 0.86, 0.075);

/// Height of the opening at `x` from its middle, for a door `half` as wide.
fn arch(x: f32, half: f32, tall: f32) -> f32 {
    let share = (x / half).clamp(-1.0, 1.0);
    tall - RISE + RISE * (1.0 - share * share).max(0.0).sqrt()
}

/// From the foot on the left over the arch to the foot on the right.
fn outline(half: f32, tall: f32, rise: f32) -> Vec<Vec2> {
    let mut points = vec![vec2(-half, 0.0)];
    points.extend((0..=ARCH_STEPS).map(|i| {
        let (sin, cos) = (PI * f32::from(i) / f32::from(ARCH_STEPS)).sin_cos();
        vec2(-half * cos, tall - rise + rise * sin)
    }));
    points.push(vec2(half, 0.0));
    points
}

/// The frame around the opening, thicker at its inner edge.
static SURROUND: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    let mut mesh = PropMesh::default();
    let half = WIDE * 0.5;
    let line = |by: f32| outline(half + by, TALL + by, RISE + by);
    let (inner, middle, outer) = (line(0.0), line(FRAME * 0.45), line(FRAME));
    let at = |line: &[Vec2], i: usize, z: f32| line[i].extend(z);
    for i in 0..inner.len() - 1 {
        for (a, near, b, far) in [
            (&inner, -0.05, &inner, 0.062),
            (&inner, 0.062, &middle, 0.062),
            (&middle, 0.062, &middle, 0.046),
            (&middle, 0.046, &outer, 0.046),
            (&outer, 0.046, &outer, -0.05),
        ] {
            let corners = [
                at(a, i, near),
                at(a, i + 1, near),
                at(b, i + 1, far),
                at(b, i, far),
            ];
            quad(&mut mesh, corners);
        }
    }
    Arc::new(mesh)
});

/// What is seen through the opening.
static HALL: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    let mut mesh = PropMesh::default();
    // A little larger, so that it ends behind the frame.
    let line = outline(
        WIDE * 0.5 + FRAME * 0.4,
        TALL + FRAME * 0.4,
        RISE + FRAME * 0.4,
    );
    for pair in line[1..line.len() - 1].windows(2) {
        let foot = |p: Vec2| vec3(p.x, 0.0, 0.0);
        let top = |p: Vec2| p.extend(0.0);
        quad(
            &mut mesh,
            [foot(pair[0]), foot(pair[1]), top(pair[1]), top(pair[0])],
        );
    }
    Arc::new(mesh)
});

/// Boards side by side whose tops follow the arch, with their middle at x = 0.
static LEAF: LazyLock<[Arc<PropMesh>; BOARD_COUNT as usize]> = LazyLock::new(|| {
    std::array::from_fn(|n| {
        let half = WIDE * 0.5 - 0.006;
        let wide = 2.0 * half / f32::from(BOARD_COUNT);
        #[allow(clippy::cast_precision_loss)]
        let left = -half + wide * n as f32;
        board(left + 0.003, left + wide - 0.003, half)
    })
});

/// One of them, with a bevel along its sides.
fn board(left: f32, right: f32, half: f32) -> Arc<PropMesh> {
    const STEPS: u8 = 6;
    const THICK: f32 = 0.017;
    const BEVEL: f32 = 0.006;
    let mut mesh = PropMesh::default();
    let top = |x: f32| arch(x, half, TALL - 0.008);
    let x_at = |i: u8, from: f32, to: f32| from + (to - from) * f32::from(i) / f32::from(STEPS);
    let (from, to) = (left + BEVEL, right - BEVEL);
    for z in [-THICK, THICK] {
        for i in 0..STEPS {
            let (a, b) = (x_at(i, from, to), x_at(i + 1, from, to));
            let corners = [
                vec3(a, 0.006, z),
                vec3(b, 0.006, z),
                vec3(b, top(b) - BEVEL, z),
                vec3(a, top(a) - BEVEL, z),
            ];
            quad(&mut mesh, corners);
        }
        let side = THICK - BEVEL;
        for (x, edge) in [(from, left), (to, right)] {
            let corners = [
                vec3(x, 0.006, z),
                vec3(edge, 0.006, side * z.signum()),
                vec3(edge, top(edge), side * z.signum()),
                vec3(x, top(x) - BEVEL, z),
            ];
            quad(&mut mesh, corners);
        }
    }
    // Its narrow sides and its top.
    let side = THICK - BEVEL;
    for edge in [left, right] {
        let corners = [
            vec3(edge, 0.006, -side),
            vec3(edge, 0.006, side),
            vec3(edge, top(edge), side),
            vec3(edge, top(edge), -side),
        ];
        quad(&mut mesh, corners);
    }
    for i in 0..STEPS {
        let (a, b) = (x_at(i, from, to), x_at(i + 1, from, to));
        let corners = [
            vec3(a, top(a) - BEVEL, -THICK),
            vec3(b, top(b) - BEVEL, -THICK),
            vec3(b, top(b) - BEVEL, THICK),
            vec3(a, top(a) - BEVEL, THICK),
        ];
        quad(&mut mesh, corners);
    }
    Arc::new(mesh)
}

/// A small pointed leaf that hangs in the direction of `way`.
fn ivy_leaf(mesh: &mut PropMesh, at: Vec3, way: Vec2, size: f32) {
    let along = way.normalize_or(Vec2::NEG_Y);
    let across = along.perp();
    let point = |a: f32, b: f32, z: f32| at + ((along * a + across * b) * size).extend(z * size);
    let (root, tip) = (point(-0.5, 0.0, 0.0), point(0.7, 0.0, 0.1));
    for side in [-1.0, 1.0] {
        let corners = [
            root,
            point(-0.25, 0.5 * side, 0.15),
            point(0.2, 0.38 * side, 0.2),
            tip,
        ];
        quad(mesh, corners);
    }
}

/// Always the same number in 0..1 for `i`.
fn scatter(i: u16, salt: f32) -> f32 {
    ((f32::from(i) * 12.989 + salt * 78.233).sin() * 43_758.547).rem_euclid(1.0)
}

/// Along the outer edge of the frame: from the floor on the right over the arch
/// and a little down on the left. `share`: 0..1.
fn vine(share: f32) -> Vec2 {
    let line = outline(
        WIDE * 0.5 + FRAME * 0.8,
        TALL + FRAME * 0.8,
        RISE + FRAME * 0.8,
    );
    // The straight parts count as long as they are.
    let lengths: Vec<f32> = line.windows(2).map(|p| p[0].distance(p[1])).collect();
    let mut left = lengths.iter().sum::<f32>() * share;
    for (i, length) in lengths.iter().enumerate().rev() {
        if left <= *length {
            return line[i + 1].lerp(line[i], left / length.max(1e-6));
        }
        left -= length;
    }
    line[0]
}

/// How far the ivy has grown.
const GROWN: f32 = 0.74;

static LEAVES: LazyLock<[Arc<PropMesh>; 2]> = LazyLock::new(|| {
    std::array::from_fn(|shade| {
        let mut mesh = PropMesh::default();
        for i in 0..88u16 {
            if usize::from(i % 2) != shade {
                continue;
            }
            let share = f32::from(i) / 88.0;
            let off = vec2(scatter(i, 1.0) - 0.4, scatter(i, 2.0) - 0.5) * 0.075;
            let at = (vine(share * GROWN) + off).max(vec2(-9.0, 0.03));
            let way = vec2(scatter(i, 3.0) - 0.5, -0.7);
            // Smaller towards its end.
            let size = (0.052 + 0.022 * scatter(i, 4.0)) * (1.0 - 0.45 * share);
            let z = 0.066 + 0.014 * scatter(i, 5.0);
            ivy_leaf(&mut mesh, at.extend(z), way, size);
        }
        Arc::new(mesh)
    })
});

/// A bush of leaves for the pot.
static BUSH: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    let mut mesh = PropMesh::default();
    for i in 0..26u16 {
        let angle = TAU * scatter(i, 6.0);
        let far = scatter(i, 7.0).sqrt();
        let way = vec2(angle.cos(), angle.sin().abs() * 0.9 + 0.2);
        let at = vec3(
            way.x * far * 0.055,
            way.y * far * 0.075,
            0.03 * scatter(i, 8.0),
        );
        ivy_leaf(&mut mesh, at, way, 0.055);
    }
    Arc::new(mesh)
});

/// Collects the parts.
struct Parts<'a>(&'a mut Vec<Prop>);

impl Parts<'_> {
    fn add(&mut self, shape: PropShape, to: Affine3A, size: Vec3, at: Vec3, color: Color) {
        self.turned(shape, to, size, at, Quat::IDENTITY, color);
    }

    fn turned(
        &mut self,
        shape: PropShape,
        to: Affine3A,
        size: Vec3,
        at: Vec3,
        turn: Quat,
        color: Color,
    ) {
        self.0.push(Prop {
            shape,
            transform: to * Affine3A::from_scale_rotation_translation(size, turn, at),
            color,
        });
    }

    fn mesh(&mut self, mesh: &Arc<PropMesh>, to: Affine3A, color: Color) {
        self.0.push(mesh_at(mesh, to, color));
    }

    fn tube(&mut self, to: Affine3A, points: &[Vec3], radius: f32, color: Color) {
        let scale = to.transform_vector3(Vec3::Y).length();
        self.0.push(Prop {
            shape: PropShape::Tube {
                points: points.iter().map(|p| to.transform_point3(*p)).collect(),
                radius: radius * scale,
            },
            transform: Affine3A::IDENTITY,
            color,
        });
    }
}

/// Everything that stands still: arch, step, mat, bell, lantern, ivy and pot.
pub(super) fn surround(frame: Affine3A, props: &mut Vec<Prop>) {
    let mut p = Parts(props);
    let side = (WIDE + FRAME) * 0.5;
    p.mesh(&SURROUND, frame, PLASTER);
    for x in [-side, side] {
        let foot = vec3(FRAME * 1.3, 0.1, 0.135);
        p.add(PropShape::Cube, frame, foot, vec3(x, 0.05, 0.003), STONE);
    }
    // The stone in the middle of the arch.
    let key = vec3(0.085, 0.115, 0.135);
    let top = vec3(0.0, TALL + FRAME * 0.55, 0.004);
    p.add(PropShape::Cube, frame, key, top, STONE);
    let sill = vec3(WIDE, 0.012, 0.12);
    p.add(PropShape::Cube, frame, sill, Vec3::Y * 0.006, STONE);
    let edge = vec3(WIDE, 0.004, 0.02);
    p.add(PropShape::Cube, frame, edge, vec3(0.0, 0.014, 0.0), BRASS);
    for (wide, deep, y, color) in [
        (0.84, 0.19, 0.004, MAT_RIM),
        (0.76, 0.15, 0.007, MAT),
        (0.56, 0.016, 0.009, MAT_RIM),
    ] {
        let size = vec3(WIDE * wide, 0.008, deep);
        p.add(PropShape::Cube, frame, size, vec3(0.0, y, 0.17), color);
    }
    // The bell the visitor rang.
    let flat = Quat::from_rotation_x(PI * 0.5);
    let bell = vec3(-side, 0.6, 0.066);
    for (wide, deep, z, color) in [(0.056, 0.012, 0.0, BRASS), (0.030, 0.012, 0.008, IRON)] {
        let size = vec3(wide, deep, wide);
        p.turned(
            PropShape::Cylinder,
            frame,
            size,
            bell + Vec3::Z * z,
            flat,
            color,
        );
    }
    let button = bell + Vec3::Z * 0.016;
    p.add(PropShape::Sphere, frame, Vec3::splat(0.02), button, GLASS);
    lantern(frame, &mut p);
    let stem: Vec<Vec3> = (0..=26u8)
        .map(|i| {
            vine(f32::from(i) / 26.0 * GROWN).extend(0.062)
                + Vec3::X * 0.012 * (f32::from(i) * 1.7).sin()
        })
        .collect();
    p.tube(frame, &stem, 0.006, MAT_RIM);
    for (mesh, color) in LEAVES.iter().zip(IVY) {
        p.mesh(mesh, frame, color);
    }
    for i in 0..9u16 {
        let off = vec2(scatter(i, 9.0) - 0.4, scatter(i, 10.0) - 0.5) * 0.06;
        let at = (vine((0.06 + 0.1 * f32::from(i)) * GROWN) + off).extend(0.09);
        p.add(
            PropShape::Sphere,
            frame,
            vec3(0.03, 0.03, 0.018),
            at,
            BLOSSOM,
        );
        let heart = at + Vec3::Z * 0.007;
        p.add(PropShape::Sphere, frame, Vec3::splat(0.012), heart, GLASS);
    }
    pot(frame, &mut p);
    let ground = vec3(WIDE + 0.45, 0.09, 1.0);
    // Upright like all soft shapes: before the desktop, behind the frame.
    let shade = [0.0, 0.0, 0.0, 0.4];
    let below = vec3(0.0, 0.0, -0.06);
    p.add(PropShape::Soft, frame, ground, below, shade);
}

fn lantern(frame: Affine3A, p: &mut Parts<'_>) {
    let at = |x: f32, y: f32, z: f32| LANTERN + vec3(x, y, z);
    // It hangs from an arm on the frame.
    let arm = [
        vec3(-0.35, LANTERN.y + 0.03, 0.05),
        vec3(-0.36, LANTERN.y + 0.10, 0.07),
        vec3(-0.41, LANTERN.y + 0.125, 0.075),
        at(0.0, 0.115, 0.0),
        at(0.0, 0.07, 0.0),
    ];
    p.tube(frame, &arm, 0.007, IRON);
    for (wide, tall, y, color) in [
        (0.030, 0.018, 0.066, IRON),
        (0.078, 0.014, 0.052, IRON),
        (0.054, 0.088, 0.0, GLASS),
        (0.072, 0.014, -0.05, IRON),
    ] {
        let size = vec3(wide, tall, wide);
        p.add(PropShape::Cylinder, frame, size, at(0.0, y, 0.0), color);
    }
    for (x, z) in [(-0.026, 0.012), (0.026, 0.012), (0.0, 0.029)] {
        let bar = vec3(0.005, 0.096, 0.005);
        p.add(PropShape::Cube, frame, bar, at(x, 0.0, z), IRON);
    }
    let glow = vec3(0.24, 0.24, 1.0);
    p.add(PropShape::Soft, frame, glow, at(0.0, 0.0, 0.04), GLOW);
}

fn pot(frame: Affine3A, p: &mut Parts<'_>) {
    let at = |y: f32| vec3(-0.47, y, 0.03);
    for (wide, tall, y, color) in [
        (0.088, 0.03, 0.015, POT),
        (0.102, 0.05, 0.05, POT),
        (0.122, 0.024, 0.084, POT),
        (0.100, 0.006, 0.095, MAT_RIM),
    ] {
        let size = vec3(wide, tall, wide);
        p.add(PropShape::Cylinder, frame, size, at(y), color);
    }
    let bush = frame * Affine3A::from_translation(at(0.10));
    p.mesh(&BUSH, bush, IVY[0]);
    for (x, y) in [(-0.045, 0.045), (0.005, 0.085), (0.045, 0.04), (0.0, 0.03)] {
        let size = vec3(0.034, 0.034, 0.02);
        let blossom = vec3(x, y, 0.045);
        p.add(PropShape::Sphere, bush, size, blossom, BLOSSOM);
        let heart = blossom + Vec3::Z * 0.008;
        p.add(PropShape::Sphere, bush, Vec3::splat(0.013), heart, GLASS);
    }
}

/// The hall behind the open door, seen flat like a picture.
pub(super) fn hall(room: Affine3A, props: &mut Vec<Prop>) {
    let mut p = Parts(props);
    let wide = WIDE + FRAME * 0.7;
    p.mesh(&HALL, room, WALL);
    let before = |x: f32, y: f32, z: f32| vec3(x, y, 0.004 * z);
    let floor = vec3(wide, 0.17, 0.002);
    p.add(PropShape::Cube, room, floor, before(0.0, 0.085, 1.0), FLOOR);
    let skirting = vec3(wide, 0.03, 0.002);
    let above = before(0.0, 0.185, 1.0);
    p.add(PropShape::Cube, room, skirting, above, SKIRTING);
    // A picture on the wall and a lamp.
    for (w, h, z, color) in [
        (0.15, 0.19, 1.0, MAT),
        (0.12, 0.16, 2.0, SKIRTING),
        (0.12, 0.06, 3.0, IVY[1]),
    ] {
        let y = if z > 2.5 { 0.59 } else { 0.64 };
        let size = vec3(w, h, 0.002);
        p.add(PropShape::Cube, room, size, before(-0.12, y, z), color);
    }
    let cord = [before(0.08, TALL, 2.0), before(0.08, 0.93, 2.0)];
    p.tube(room, &cord, 0.004, IRON);
    let shade = vec3(0.13, 0.07, 0.004);
    p.add(PropShape::Sphere, room, shade, before(0.08, 0.92, 2.0), POT);
    let glow = vec3(0.6, 0.6, 1.0);
    p.add(PropShape::Soft, room, glow, before(0.08, 0.88, 4.0), GLOW);
}

/// The leaf, the same on both sides.
pub(super) fn leaf(leaf: Affine3A, props: &mut Vec<Prop>) {
    let mut p = Parts(props);
    let middle = |y: f32, z: f32| vec3(-WIDE * 0.5, y, z);
    let boards = leaf * Affine3A::from_translation(middle(0.0, 0.0));
    for (i, board) in LEAF.iter().enumerate() {
        p.mesh(board, boards, BOARDS[(i * 2) % 3]);
    }
    // What is seen between them.
    let gaps = vec3(WIDE - 0.03, TALL - RISE, 0.018);
    let low = middle((TALL - RISE) * 0.5 + 0.003, 0.0);
    p.add(PropShape::Cube, leaf, gaps, low, GAPS);
    let flat = Quat::from_rotation_x(PI * 0.5);
    for z in [-1.0, 1.0_f32] {
        // Straps from the hinges, with a tip like a spade.
        for y in [0.2, 0.68] {
            let strap = vec3(WIDE * 0.62, 0.032, 0.008);
            let at = vec3(-WIDE * 0.32, y, 0.02 * z);
            p.add(PropShape::Cube, leaf, strap, at, BRASS);
            let tip = vec3(-WIDE * 0.65, y, 0.02 * z);
            p.add(
                PropShape::Sphere,
                leaf,
                vec3(0.06, 0.052, 0.012),
                tip,
                BRASS,
            );
            for x in [0.08, 0.32, 0.56] {
                let nail = vec3(-WIDE * x, y, 0.025 * z);
                p.add(PropShape::Sphere, leaf, Vec3::splat(0.013), nail, IRON);
            }
        }
        let kick = vec3(WIDE * 0.86, 0.075, 0.006);
        let low = middle(0.062, 0.019 * z);
        p.add(PropShape::Cube, leaf, kick, low, BRASS);
        // The round window.
        for (radius, deep, out, color) in [
            (PANE + 0.032, 0.012, 0.018, BRASS),
            (PANE + 0.018, 0.014, 0.020, PLASTER),
            (PANE, 0.016, 0.0215, GLASS),
        ] {
            let size = vec3(radius * 2.0, deep, radius * 2.0);
            let at = middle(WINDOW, out * z);
            p.turned(PropShape::Cylinder, leaf, size, at, flat, color);
        }
        let shine = vec3(0.07, 0.05, 0.004);
        let at = middle(WINDOW + 0.045, 0.0295 * z) - Vec3::X * 0.045;
        p.add(PropShape::Sphere, leaf, shine, at, SKIRTING);
        for bar in [vec3(PANE * 2.0, 0.013, 0.01), vec3(0.013, PANE * 2.0, 0.01)] {
            p.add(
                PropShape::Cube,
                leaf,
                bar,
                middle(WINDOW, 0.029 * z),
                BOARDS[2],
            );
        }
        // Knob and keyhole.
        let plate = vec3(-KNOB.x, KNOB.y - 0.02, 0.02 * z);
        let size = vec3(0.046, 0.13, 0.008);
        p.add(PropShape::Cube, leaf, size, plate, BRASS);
        let hole = plate - Vec3::Y * 0.035 + Vec3::Z * 0.005 * z;
        p.add(
            PropShape::Sphere,
            leaf,
            vec3(0.013, 0.02, 0.004),
            hole,
            IRON,
        );
        let stem = vec3(-KNOB.x, KNOB.y, 0.032 * z);
        p.turned(
            PropShape::Cylinder,
            leaf,
            vec3(0.022, 0.03, 0.022),
            stem,
            flat,
            IRON,
        );
        let knob = vec3(-KNOB.x, KNOB.y, 0.05 * z);
        p.add(PropShape::Sphere, leaf, Vec3::splat(0.05), knob, BRASS);
    }
    for y in [0.2, 0.68] {
        let hinge = vec3(0.026, 0.075, 0.026);
        p.add(PropShape::Cylinder, leaf, hinge, vec3(0.0, y, 0.022), IRON);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_into_the_arch() {
        for mesh in LEAF.iter() {
            for at in &mesh.positions {
                let half = WIDE * 0.5;
                assert!(at.x.abs() < half && at.y < arch(at.x, half, TALL), "{at}");
            }
        }
        for mesh in LEAF.iter().chain(LEAVES.iter()).chain([&*SURROUND, &*HALL]) {
            assert_eq!(mesh.positions.len(), mesh.normals.len());
            assert!(mesh.positions.iter().all(|p| p.is_finite() && p.y > -0.01));
            assert!(!mesh.indices.is_empty());
        }
    }

    #[test]
    fn the_ivy_climbs_from_the_right_over_the_arch() {
        assert!(vine(0.0).x > 0.3 && vine(0.0).y < 0.01);
        assert!(vine(0.5).y > TALL && vine(0.5).x.abs() < 0.05);
        assert!(vine(1.0).x < -0.3);
    }
}
