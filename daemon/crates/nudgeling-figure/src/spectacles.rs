//! Where glasses belong on a face. The eyelids tell where the eyes are and how
//! large they are, the face itself (without the hair) how far in front the
//! lenses have to be.

use glam::{Affine3A, Quat, Vec3, vec3};

use crate::blossom::{distance, rest_corners};
use crate::model::{Model, NodeId};
use crate::skeleton::Skeleton;

/// The lenses look outwards a little, as the face is round.
const WRAP: f32 = 0.17;
/// Between the lenses and the lashes, compared to the height of the figure.
const GAP: f32 = 0.0015;
/// Corners that the lids move less than this share of the most do not count.
const MOVES: f32 = 0.35;
/// Radius of a lens compared to half the width of the eye.
const LENS: f32 = 0.88;
/// The lens hangs lower than the middle of the eye by this share of its radius.
const HANGS: f32 = 0.08;

/// Glasses in rest, model space. The left one is first.
#[derive(Debug, Clone)]
pub(crate) struct Spectacles {
    pub centers: [Vec3; 2],
    pub radius: f32,
    /// Behind it the ears hold the temples: half the width of the face.
    pub temple: f32,
}

/// Turn of the lens on this side (1 = left, -1 = right).
pub(crate) fn wrap(side: f32) -> Quat {
    Quat::from_rotation_y(side * WRAP)
}

impl Spectacles {
    /// `None` if the face cannot blink: then nothing tells where the eyes are.
    pub(crate) fn fit(
        model: &Model,
        skeleton: &Skeleton,
        head: NodeId,
        middle: Vec3,
        height: f32,
    ) -> Option<Self> {
        let face = Face::find(model, skeleton, head)?;
        let [left, right] = face.eyes(model, middle.x)?;
        let apart = (left.at.x - right.at.x) * 0.5;
        let radius = (left.wide.max(right.wide) * 0.5 * LENS).min(apart * 0.88);
        if apart <= 0.0 || radius <= height * 0.004 {
            return None;
        }
        let y = (left.at.y + right.at.y) * 0.5 - radius * HANGS;
        let mut centers = [1.0, -1.0].map(|side| {
            let from = vec3(middle.x + side * apart, y, middle.z);
            let normal = wrap(side) * Vec3::Z;
            let ahead = face.ahead(from, side, radius)?;
            // Along the lens the face is nowhere further out than this.
            Some(from + Vec3::Z * ((ahead + height * GAP) / normal.z))
        });
        // Nobody wears them askew.
        let z = centers.iter().flatten().map(|c| c.z).reduce(f32::max)?;
        for center in centers.iter_mut().flatten() {
            center.z = z;
        }
        let ear = vec3(middle.x, y, middle.z);
        let temple = [Vec3::X, Vec3::NEG_X]
            .into_iter()
            .filter_map(|way| face.far(ear, way))
            .reduce(f32::max)
            .unwrap_or(0.0)
            .clamp(apart + radius * 0.85, apart + radius * 1.05);
        Some(Self {
            centers: [centers[0]?, centers[1]?],
            radius,
            temple,
        })
    }
}

/// An eye with its lids.
struct Eye {
    at: Vec3,
    wide: f32,
}

/// The parts of the figure that blink, in rest.
struct Face {
    /// Index of the primitive and its corners.
    parts: Vec<(usize, Vec<Vec3>)>,
    triangles: Vec<[Vec3; 3]>,
    /// Mesh and morph target of every part of the blink.
    blinks: Vec<(usize, usize)>,
}

impl Face {
    fn find(model: &Model, skeleton: &Skeleton, head: NodeId) -> Option<Self> {
        let blink = model.expressions.get("blink")?;
        let blinks: Vec<_> = blink
            .morphs
            .iter()
            .map(|bind| (bind.instance, bind.morph))
            .collect();
        let mut parts = Vec::new();
        let mut triangles = Vec::new();
        for (index, primitive) in model.primitives.iter().enumerate() {
            if !blinks.iter().any(|(i, _)| *i == primitive.instance) {
                continue;
            }
            let Some(corners) = rest_corners(model, skeleton, primitive, head) else {
                continue;
            };
            let of = primitive.indices.as_chunks::<3>().0;
            triangles.extend(of.iter().map(|t| t.map(|i| corners[i as usize])));
            parts.push((index, corners));
        }
        (!triangles.is_empty()).then_some(Self {
            parts,
            triangles,
            blinks,
        })
    }

    /// Left and right one.
    fn eyes(&self, model: &Model, middle: f32) -> Option<[Eye; 2]> {
        let mut moved: Vec<(Vec3, f32)> = Vec::new();
        for (index, corners) in &self.parts {
            let primitive = &model.primitives[*index];
            for (instance, morph) in &self.blinks {
                let Some(morph) = primitive
                    .morphs
                    .get(*morph)
                    .filter(|_| *instance == primitive.instance)
                else {
                    continue;
                };
                moved.extend(
                    morph
                        .vertices
                        .iter()
                        .zip(&morph.positions)
                        .map(|(corner, way)| (corners[*corner as usize], way.length())),
                );
            }
        }
        let most = moved.iter().map(|(_, way)| *way).fold(0.0, f32::max);
        let eye = |is_left: bool| {
            let of = moved
                .iter()
                .filter(|(at, way)| *way > most * MOVES && (at.x > middle) == is_left)
                .map(|(at, _)| (*at, *at));
            let (low, high) = of.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
            Some(Eye {
                at: (low + high) * 0.5,
                wide: high.x - low.x,
            })
        };
        Some([eye(true)?, eye(false)?])
    }

    /// The outermost point of the face along `way`.
    fn far(&self, from: Vec3, way: Vec3) -> Option<f32> {
        self.triangles
            .iter()
            .filter_map(|t| distance(from, way, *t))
            .reduce(f32::max)
    }

    /// How far a lens has to be from `from` along its normal to be in front of
    /// everything behind it.
    fn ahead(&self, from: Vec3, side: f32, radius: f32) -> Option<f32> {
        let turn = Affine3A::from_quat(wrap(side));
        let normal = turn.transform_vector3(Vec3::Z);
        let spots = std::iter::once((0.0, 0.0)).chain((0..12_u8).flat_map(|i| {
            let (sin, cos) = (std::f32::consts::TAU * f32::from(i) / 12.0).sin_cos();
            [(cos, sin), (cos * 0.55, sin * 0.55)]
        }));
        spots
            .filter_map(|(x, y)| {
                let at = turn.transform_vector3(vec3(x, y, 0.0) * radius);
                self.far(from + at, normal)
            })
            .reduce(f32::max)
    }
}
