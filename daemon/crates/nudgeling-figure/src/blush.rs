//! Where the cheeks turn red. No figure needs a shape for it: the face is
//! measured like for glasses, and the renderer tints its skin there.

use glam::{Affine3A, Vec3, vec3};

use crate::blossom::{distance, rest_corners};
use crate::model::{Model, NodeId};
use crate::rig::Blush;
use crate::skeleton::Skeleton;
use crate::spectacles::Spectacles;

/// Outwards from the eyes and below them, compared to the radius of the
/// glasses.
const OUT: f32 = 0.2;
const BELOW: f32 = 1.22;
/// Half as wide and high a cheek is.
const WIDE: f32 = 0.72;
const HIGH: f32 = 0.42;

/// The cheeks in rest.
#[derive(Debug, Clone)]
pub(crate) struct Cheeks {
    head: NodeId,
    /// Model space in rest -> cheeks: x and y in units of their size.
    into: Affine3A,
    apart: f32,
    /// The skin of the face.
    pub(crate) material: usize,
}

impl Cheeks {
    /// `None` if there is no skin where they should be.
    pub(crate) fn fit(
        model: &Model,
        skeleton: &Skeleton,
        head: NodeId,
        middle: Vec3,
        glasses: &Spectacles,
    ) -> Option<Self> {
        let [left, right] = glasses.centers;
        let radius = glasses.radius;
        let apart = (left.x - right.x) * 0.5 + radius * OUT;
        let x = (left.x + right.x) * 0.5;
        let y = left.y - radius * BELOW;
        let from = [1.0, -1.0].map(|side| vec3(x + side * apart, y, middle.z));
        let material = skin(model, skeleton, head, from)?;
        let size = vec3(radius * WIDE, radius * HIGH, radius);
        Some(Self {
            head,
            into: Affine3A::from_scale(size.recip())
                * Affine3A::from_translation(-vec3(x, y, middle.z)),
            apart: apart / size.x,
            material,
        })
    }

    pub(crate) fn blush(
        &self,
        skeleton: &Skeleton,
        globals: &[Affine3A],
        root: &Affine3A,
        strength: f32,
    ) -> Blush {
        let head = *root * globals[self.head] * skeleton.rest_globals[self.head].inverse();
        Blush {
            into: self.into * head.inverse(),
            apart: self.apart,
            material: self.material,
            strength,
        }
    }
}

/// The first surface in front of both cheeks. What lies further out is hair
/// or glasses; inside of a head there are eyes, teeth and nothing else, and
/// those are not there.
fn skin(model: &Model, skeleton: &Skeleton, head: NodeId, from: [Vec3; 2]) -> Option<usize> {
    let mut nearest: Option<(f32, usize)> = None;
    for primitive in &model.primitives {
        let Some(corners) = rest_corners(model, skeleton, primitive, head) else {
            continue;
        };
        for corner in primitive.indices.as_chunks::<3>().0 {
            let triangle = corner.map(|i| corners[i as usize]);
            for from in from {
                if let Some(far) = distance(from, Vec3::Z, triangle)
                    && nearest.is_none_or(|(before, _)| far < before)
                {
                    nearest = Some((far, primitive.material));
                }
            }
        }
    }
    nearest.map(|(_, material)| material)
}
