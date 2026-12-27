//! What the figure takes out for the weather, as long as the gesture about it
//! lasts: an umbrella in the rain, a hand fan in the heat, a scarf in the
//! frost, where its breath can be seen as well.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, LazyLock};

use glam::{Affine3A, Quat, Vec3, vec3};
use nudgeling_figure::rig::{Prop, PropMesh, PropShape};
use nudgeling_figure::{Gesture, Joint};

use crate::controller::Controller;
use crate::geom::smoothstep;
use crate::pastime::Body;

const CORAL: [f32; 4] = [0.9, 0.33, 0.33, 1.0];
const CREAM: [f32; 4] = [0.98, 0.93, 0.84, 1.0];
const STEEL: [f32; 4] = [0.55, 0.57, 0.62, 1.0];
const WOOD: [f32; 4] = [0.52, 0.34, 0.2, 1.0];
const PAPER: [f32; 4] = [0.36, 0.72, 0.76, 1.0];
const WOOL: [f32; 4] = [0.82, 0.24, 0.26, 1.0];
const STRIPE: [f32; 4] = [0.97, 0.94, 0.88, 1.0];

/// Middle of the open umbrella, in body heights from between the eyes.
const ROOF: Vec3 = vec3(-0.03, 0.2, 0.03);
const ROOF_WIDE: f32 = 0.24;
const ROOF_HIGH: f32 = 0.1;
/// The fan reaches this far out of the hand.
const FAN_LONG: f32 = 0.125;
/// A breath this often (s).
const BREATH_S: f32 = 1.3;

/// Everything for the gesture of this frame.
#[must_use]
pub fn props(c: &Controller) -> Vec<Prop> {
    let Some(gesture) = c.gesture() else {
        return Vec::new();
    };
    let time = c.gesture_time();
    let out = smoothstep(0.35, 1.0, gesture.weight(time));
    if out <= 0.0 {
        return Vec::new();
    }
    match gesture {
        Gesture::Shelter => umbrella(c, gesture.umbrella(time)),
        Gesture::Fan => fan(c, out),
        Gesture::Shiver => frost(c, time, out),
        _ => Vec::new(),
    }
}

/// So far the umbrella stands above the head, in body heights.
#[must_use]
pub fn above(c: &Controller) -> f32 {
    c.gesture()
        .map_or(0.0, |gesture| 0.17 * gesture.umbrella(c.gesture_time()))
}

fn umbrella(c: &Controller, open: f32) -> Vec<Prop> {
    if open <= 0.0 {
        return Vec::new();
    }
    let body = Body::of(c);
    let height = c.rig().height();
    let hand = c.rig().hand_frame(false).transform_point3(Vec3::ZERO);
    let roof = body.at(ROOF);
    let way = (roof - hand).normalize_or(Vec3::Y);
    // Closed, it stands in the hand; the top rises while it opens.
    let top = hand + (roof - hand) * (0.45 + 0.55 * open);
    let turn = Quat::from_rotation_arc(Vec3::Y, way);
    let wide = ROOF_WIDE * (0.14 + 0.86 * open);
    let high = ROOF_HIGH * (2.0 - open);
    let canopy = Affine3A::from_scale_rotation_translation(
        vec3(wide, high, wide) * height,
        turn,
        top - way * high * height * 0.9,
    );
    let mut props: Vec<Prop> = GORES
        .iter()
        .zip(
            [
                [CORAL, CREAM],
                [[0.21, 0.14, 0.46, 1.], [0.55, 0.32, 0.79, 1.]],
                [[0.05, 0.42, 0.48, 1.], CREAM],
            ][c.umbrella_pattern()],
        )
        .map(|(mesh, color)| mesh_at(mesh, canopy, color))
        .collect();
    for i in 0..COUNT {
        let a = TAU * f32::from(i) / f32::from(COUNT);
        let rib = (0..=6u8).map(|j| {
            let r = f32::from(j) / 6.;
            canopy.transform_point3(vec3(
                a.sin() * r,
                1. - r * r * (0.45 + 0.55 * r),
                a.cos() * r,
            ))
        });
        props.push(tube(rib, height * 0.0026, CREAM));
        let edge = canopy.transform_point3(vec3(a.sin(), 0., a.cos()));
        props.push(tube(
            [edge, edge - way * height * 0.012],
            height * 0.0045,
            STEEL,
        ));
        if open > 0.7 {
            let age = (c.gesture_time() * 1.8 + f32::from(i) * 0.38).fract();
            let drop = edge - Vec3::Y * height * age * age * 0.18;
            props.push(Prop {
                shape: PropShape::Sphere,
                transform: Affine3A::from_scale_rotation_translation(
                    vec3(0.012, 0.023, 0.012) * height,
                    Quat::IDENTITY,
                    drop,
                ),
                color: [0.55, 0.84, 1., (1. - age) * 0.92],
            });
            let mid = a + PI / f32::from(COUNT);
            for j in 0..=c.umbrella_pattern() {
                let r = 0.69 + j as f32 * 0.085;
                let x = r * (1. - 0.07 * r * r);
                let dot = canopy.transform_point3(vec3(
                    mid.sin() * x,
                    1.03 - r * r * (0.32 + 0.55 * r),
                    mid.cos() * x,
                ));
                props.push(Prop {
                    shape: PropShape::Sphere,
                    transform: Affine3A::from_scale_rotation_translation(
                        Vec3::splat(0.013 * height),
                        turn,
                        dot,
                    ),
                    color: [1., 0.76, 0.34, 1.],
                });
            }
        }
    }
    let tip = top + way * height * 0.03;
    props.push(tube([hand, tip], 0.0045 * height, STEEL));
    // The crook below the hand.
    let across = turn * Vec3::X;
    let crook = (0..=8_u8).map(|i| {
        let (sin, cos) = (PI * f32::from(i) / 8.0).sin_cos();
        hand - way * height * (0.05 + 0.017 * sin) + across * height * 0.017 * (1.0 - cos)
    });
    let handle = std::iter::once(hand + way * height * 0.025).chain(crook);
    props.push(tube(handle, 0.0075 * height, WOOD));
    props
}

fn fan(c: &Controller, out: f32) -> Vec<Prop> {
    let height = c.rig().height();
    let frame = c.rig().hand_frame(false);
    // Along its fingers; the user sees the paper, not its edge.
    let up = frame.transform_vector3(Vec3::NEG_X).normalize_or(Vec3::Y);
    let across = up.cross(Vec3::Z).normalize_or(Vec3::X);
    let turn = Affine3A::from_mat3(glam::Mat3::from_cols(across, up, across.cross(up)));
    let whole = Affine3A::from_translation(frame.transform_point3(Vec3::ZERO))
        * turn
        * Affine3A::from_scale(vec3(out, 1.0, 1.0) * height * FAN_LONG);
    let mut props = vec![mesh_at(&PLEATS, whole, PAPER)];
    for i in 0..=FOLDS / 2 {
        let angle = fold(i * 2);
        let points = [0.0, 0.42, 1.0]
            .map(|r| whole.transform_point3(vec3(angle.sin() * r, angle.cos() * r, 0.03)));
        props.push(tube(points, 0.0022 * height, WOOD));
    }
    for (x, y) in [(-0.51, 0.57), (0., 0.8), (0.46, 0.56)] {
        for i in 0..5u8 {
            let a = f32::from(i) * TAU / 5.;
            let pos = vec3(x + 0.084 * a.sin(), y + 0.084 * a.cos(), 0.078);
            props.push(Prop {
                shape: PropShape::Sphere,
                transform: whole
                    * Affine3A::from_scale_rotation_translation(
                        vec3(0.11, 0.17, 0.034),
                        Quat::from_rotation_z(-a),
                        pos,
                    ),
                color: [1., 0.68, 0.78, 1.],
            });
        }
        props.push(Prop {
            shape: PropShape::Sphere,
            transform: whole
                * Affine3A::from_scale_rotation_translation(
                    Vec3::splat(0.086),
                    Quat::IDENTITY,
                    vec3(x, y, 0.097),
                ),
            color: CREAM,
        });
    }
    props
}

fn frost(c: &Controller, time: f32, out: f32) -> Vec<Prop> {
    let height = c.rig().height();
    let body = Body::of(c);
    let Some(neck) = c.joint(Joint::Neck) else {
        return Vec::new();
    };
    let (_, turn, _) = c.rig().pose().root.to_scale_rotation_translation();
    let at = |x: f32, y: f32, z: f32| neck + turn * (vec3(x, y, z) * height);
    let mut props = Vec::new();
    // Twice around the neck, a little askew.
    for (lift, wide, slope) in [(0.012, 0.05, 0.008), (0.028, 0.045, -0.006)] {
        let ring = (0..=24_u8).map(|i| {
            let (sin, cos) = (TAU * f32::from(i) / 24.0).sin_cos();
            at(
                sin * wide,
                lift + slope * sin - 0.008 * cos,
                cos * wide * 0.95 + 0.004,
            )
        });
        props.push(tube(ring, 0.0145 * height * out, WOOL));
    }
    // One end hangs down in front, with stripes.
    let sway = 0.004 * (time * 5.0).sin();
    let end = |share: f32| {
        at(
            0.03 + 0.012 * share + sway * share,
            0.01 - 0.13 * share * out,
            0.056 + 0.03 * (share * PI * 0.6).sin(),
        )
    };
    let bits = 7_u8;
    for bit in 0..bits {
        let from = f32::from(bit) / f32::from(bits);
        let points = [end(from), end(from + 1.0 / f32::from(bits))];
        let color = if bit % 3 == 2 { STRIPE } else { WOOL };
        props.push(tube(points, 0.0135 * height * out, color));
    }
    for n in -3i8..=3 {
        let x = f32::from(n) * 0.004;
        let a = end(1.) + turn * Vec3::X * x * height * out;
        let b = a + turn * vec3(x * 0.45 + sway, -0.028, 0.003) * height * out;
        props.push(tube(
            [a, b],
            0.0018 * height * out,
            if n % 2 == 0 { STRIPE } else { WOOL },
        ));
    }
    for i in 0..12u8 {
        let mid = end((f32::from(i) + 0.5) / 12.) + turn * Vec3::Z * 0.013 * height * out;
        let v = [-1., 0., 1.]
            .map(|s: f32| mid + turn * vec3(s * 0.006, s.abs() * 0.005, 0.) * height * out);
        props.push(tube(v, height * 0.0016 * out, [0.97, 0.5, 0.44, 1.]));
    }
    // Little clouds in front of its mouth.
    for puff in 0..5_u8 {
        let age = time / BREATH_S - f32::from(puff) * 0.09;
        let (breath, age) = (age.floor(), age.rem_euclid(1.0));
        if breath < 0.0 {
            continue;
        }
        let alpha = 0.55 * smoothstep(0.0, 0.12, age) * (1.0 - smoothstep(0.3, 0.95, age)) * out;
        if alpha < 0.01 {
            continue;
        }
        let far = 1.0 - (1.0 - age) * (1.0 - age);
        let wave = f32::from(puff) - 2.0;
        let place = vec3(
            0.01 + 0.085 * far,
            -0.068 + 0.03 * far * far + 0.006 * wave * far,
            0.1 + 0.07 * far,
        );
        let size = Vec3::splat(0.012 + 0.034 * far);
        let part = Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, place);
        props.push(body.prop(PropShape::Sphere, part, [0.95, 0.97, 1.0, alpha]));
    }
    props
}

pub(crate) fn tube(points: impl IntoIterator<Item = Vec3>, radius: f32, color: [f32; 4]) -> Prop {
    Prop {
        shape: PropShape::Tube {
            points: points.into_iter().collect(),
            radius,
        },
        transform: Affine3A::IDENTITY,
        color,
    }
}

pub(crate) fn mesh_at(mesh: &Arc<PropMesh>, transform: Affine3A, color: [f32; 4]) -> Prop {
    Prop {
        shape: PropShape::Mesh(Arc::clone(mesh)),
        transform,
        color,
    }
}

// --- Meshes ---------------------------------------------------------------------

/// The canopy, 1 in radius and 1 high, its rim at 0: every other gore each.
static GORES: LazyLock<[Arc<PropMesh>; 2]> =
    LazyLock::new(|| [0, 1].map(|first| Arc::new(gores(first))));
/// The paper of the fan, 1 long, its grip at 0.
static PLEATS: LazyLock<Arc<PropMesh>> = LazyLock::new(|| Arc::new(pleats()));

const COUNT: u8 = 8;
const FOLDS: u8 = 16;

fn gores(first: u8) -> PropMesh {
    const RINGS: u8 = 6;
    const ACROSS: u8 = 4;
    let mut mesh = PropMesh::default();
    for gore in (first..COUNT).step_by(2) {
        let point = |ring: u8, step: u8| {
            let share = f32::from(step) / f32::from(ACROSS);
            let angle = TAU * (f32::from(gore) + share) / f32::from(COUNT);
            let r = f32::from(ring) / f32::from(RINGS);
            // Between the ribs the cloth is pulled in and up.
            let sag = (PI * share).sin() * r * r;
            let wide = r * (1.0 - 0.07 * sag);
            vec3(
                angle.sin() * wide,
                1.0 - r * r * (0.45 + 0.55 * r) + 0.13 * sag,
                angle.cos() * wide,
            )
        };
        for ring in 0..RINGS {
            for step in 0..ACROSS {
                let corners = [
                    point(ring, step),
                    point(ring + 1, step),
                    point(ring + 1, step + 1),
                    point(ring, step + 1),
                ];
                quad(&mut mesh, corners);
            }
        }
    }
    mesh
}

/// Angle of a fold, 0 is the middle.
fn fold(i: u8) -> f32 {
    (f32::from(i) / f32::from(FOLDS) - 0.5) * 2.3
}

fn pleats() -> PropMesh {
    let mut mesh = PropMesh::default();
    let point = |i: u8, r: f32| {
        let z = if i.is_multiple_of(2) { 0.0 } else { 0.05 * r };
        vec3(fold(i).sin() * r, fold(i).cos() * r, z)
    };
    for i in 0..FOLDS {
        let corners = [
            point(i, 0.42),
            point(i, 1.0),
            point(i + 1, 1.0),
            point(i + 1, 0.42),
        ];
        quad(&mut mesh, corners);
    }
    mesh
}

/// Seen from both sides.
pub(crate) fn quad(mesh: &mut PropMesh, [a, b, c, d]: [Vec3; 4]) {
    let normal = (c - a).cross(d - b).normalize_or(Vec3::Y);
    for (corners, normal) in [([a, b, c, d], normal), ([d, c, b, a], -normal)] {
        #[allow(clippy::cast_possible_truncation)]
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(corners);
        mesh.normals.extend([normal; 4]);
        let triangles = [0, 1, 2, 0, 2, 3];
        mesh.indices.extend(triangles.map(|i| first + i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{controller, run};

    #[test]
    fn takes_its_things_out_only_for_the_weather() {
        let mut c = controller();
        assert!(props(&c).is_empty());
        for (gesture, at_least) in [
            (Gesture::Shelter, 4),
            (Gesture::Fan, 5),
            (Gesture::Shiver, 9),
        ] {
            c.play(gesture);
            run(&mut c, 2.0);
            let all = props(&c);
            assert!(all.len() >= at_least, "{gesture:?}: {}", all.len());
            assert!(all.iter().all(|p| p.transform.is_finite()));
            run(&mut c, 6.0);
            assert!(props(&c).is_empty(), "{gesture:?} puts it away");
        }
        c.play(Gesture::Wave);
        run(&mut c, 0.8);
        assert!(props(&c).is_empty());
    }
}
