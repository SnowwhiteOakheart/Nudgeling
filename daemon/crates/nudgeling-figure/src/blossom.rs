//! A blossom for the hair, made of a few flat spheres. `wear` finds out where
//! the hair (or a hat) of a figure is and puts it on there.

use glam::{Affine3A, Mat3, Quat, Vec3};

use crate::bones::HumanBone;
use crate::model::{Model, NodeId, Primitive};
use crate::rig::{Prop, PropShape};
use crate::skeleton::Skeleton;

/// Radius compared to the figure's height.
const RADIUS_SHARE: f32 = 0.019;
const PETALS: u8 = 5;
const CENTER_COLOR: [f32; 4] = [1.0, 0.82, 0.3, 1.0];
/// From the head bone to the middle of the head, compared to the height.
pub(crate) const HEAD_MIDDLE: f32 = 0.05;

/// Color of the petals at the root and at the tip.
fn petals(color: &str) -> [[f32; 4]; 2] {
    match color {
        "white" => [[0.86, 0.88, 0.94, 1.0], [1.0, 1.0, 1.0, 1.0]],
        "yellow" => [[1.0, 0.72, 0.25, 1.0], [1.0, 0.92, 0.55, 1.0]],
        "blue" => [[0.42, 0.55, 0.98, 1.0], [0.78, 0.87, 1.0, 1.0]],
        _ => [[1.0, 0.62, 0.76, 1.0], [1.0, 0.86, 0.92, 1.0]],
    }
}

/// Where the blossom sits: in the space of the head bone.
#[derive(Debug, Clone)]
pub(crate) struct Blossom {
    head: NodeId,
    /// The blossom has radius 1 and opens along +Z.
    place: Affine3A,
}

impl Blossom {
    /// `None` without a head bone.
    pub(crate) fn wear(model: &Model, skeleton: &Skeleton, height: f32) -> Option<Self> {
        let head = skeleton.bone(HumanBone::Head)?;
        let middle = skeleton.rest_at(head) + Vec3::Y * height * HEAD_MIDDLE;
        // Above the left temple, visible from the front.
        let outward = Vec3::new(0.8, 0.75, 0.6).normalize();
        let far = surface(model, skeleton, head, middle, outward, height * 0.25)
            .unwrap_or(0.0)
            .max(height * 0.06);
        let right = Vec3::Y.cross(outward).normalize();
        let facing = Mat3::from_cols(right, outward.cross(right), outward);
        let place = Affine3A::from_scale_rotation_translation(
            Vec3::splat(height * RADIUS_SHARE),
            Quat::from_mat3(&facing),
            middle + outward * (far + height * 0.002),
        );
        Some(Self {
            head,
            place: skeleton.rest_globals[head].inverse() * place,
        })
    }

    pub(crate) fn props(&self, color: &str, globals: &[Affine3A], root: &Affine3A) -> Vec<Prop> {
        let whole = *root * globals[self.head] * self.place;
        let sphere = |size: Vec3, turn: Quat, at: Vec3, color: [f32; 4]| Prop {
            shape: PropShape::Sphere,
            transform: whole * Affine3A::from_scale_rotation_translation(size, turn, at),
            color,
        };
        let [root_color, tip_color] = petals(color);
        let mut out = Vec::with_capacity(usize::from(PETALS) * 2 + 1);
        for petal in 0..PETALS {
            let around =
                Quat::from_rotation_z(std::f32::consts::TAU * f32::from(petal) / f32::from(PETALS));
            // The tips bend forward.
            let turn = around * Quat::from_rotation_x(0.22);
            out.push(sphere(
                Vec3::new(0.76, 0.84, 0.12),
                turn,
                around * Vec3::new(0.0, 0.56, 0.12),
                tip_color,
            ));
            out.push(sphere(
                Vec3::new(0.4, 0.5, 0.12),
                turn,
                around * Vec3::new(0.0, 0.34, 0.12),
                root_color,
            ));
        }
        out.push(sphere(
            Vec3::new(0.44, 0.44, 0.3),
            Quat::IDENTITY,
            Vec3::Z * 0.15,
            CENTER_COLOR,
        ));
        out
    }
}

/// How far the outermost point of the head is from `middle` along `outward`.
pub(crate) fn surface(
    model: &Model,
    skeleton: &Skeleton,
    head: NodeId,
    middle: Vec3,
    outward: Vec3,
    reach: f32,
) -> Option<f32> {
    let mut best: Option<f32> = None;
    for primitive in &model.primitives {
        let Some(corners) = rest_corners(model, skeleton, primitive, head) else {
            continue;
        };
        for triangle in primitive.indices.as_chunks::<3>().0 {
            let hit = distance(middle, outward, triangle.map(|i| corners[i as usize]));
            if let Some(d) = hit.filter(|d| *d <= reach) {
                best = Some(best.map_or(d, |b| b.max(d)));
            }
        }
    }
    best
}

/// Corners of a mesh in rest, model space; `None` for a rigid one that is not
/// part of the head.
pub(crate) fn rest_corners(
    model: &Model,
    skeleton: &Skeleton,
    primitive: &Primitive,
    head: NodeId,
) -> Option<Vec<Vec3>> {
    let mesh = &model.instances[primitive.instance];
    let Some(skin) = mesh.skin.filter(|_| !primitive.joints.is_empty()) else {
        let place = skeleton.rest_globals[mesh.node];
        return skeleton.is_within(mesh.node, head).then(|| {
            let corners = primitive.positions.iter();
            corners.map(|at| place.transform_point3(*at)).collect()
        });
    };
    let skin = &model.skins[skin];
    let joints: Vec<Affine3A> = skin
        .joints
        .iter()
        .zip(&skin.inverse_binds)
        .map(|(node, bind)| skeleton.rest_globals[*node] * Affine3A::from_mat4(*bind))
        .collect();
    let corners = primitive.positions.iter().enumerate().map(|(i, at)| {
        primitive.joints[i]
            .iter()
            .zip(primitive.weights[i].to_array())
            .filter_map(|(joint, weight)| {
                Some(joints.get(usize::from(*joint))?.transform_point3(*at) * weight)
            })
            .sum()
    });
    Some(corners.collect())
}

/// Where a ray hits a triangle (Möller-Trumbore), from either side.
pub(crate) fn distance(from: Vec3, along: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = along.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = from - a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = along.dot(q) / det;
    let d = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && d > 0.0).then_some(d)
}
