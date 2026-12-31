//! A tongue for figures that have none to stick out. The face itself tells
//! where the mouth opens and how wide.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Affine3A, Vec3, vec3};

use crate::blossom::{distance, rest_corners};
use crate::bones::HumanBone as B;
use crate::ease::smoothstep;
use crate::model::{Model, MorphBind, NodeId};
use crate::rig::{Prop, PropMesh, PropShape};
use crate::skeleton::Skeleton;

/// From the head bone up to the eyes, compared to the height, as most have it.
const EYES_ABOVE: f32 = 0.0365;
/// The mouth is so far below the eyes, at least and at most (body heights).
const BELOW_EYES: (f32, f32) = (0.02, 0.062);
/// Steps of the search from top to bottom, and to the side.
const STEP: f32 = 0.0006;
/// Deeper than the lips by this it is the inside of the mouth (body heights).
const INSIDE: f32 = 0.0022;
/// Half as wide it is at most, and at least (body heights).
const HALF_WIDTH: (f32, f32) = (0.0042, 0.0068);
/// All of its length, and what is inside of the mouth (its half widths).
const LENGTH: f32 = 4.2;
const HIDDEN: f32 = 1.3;
const THICK: f32 = 0.3;
const RINGS: u16 = 16;
const AROUND: u16 = 14;
const COLOR: [f32; 4] = [0.95, 0.45, 0.5, 1.0];

/// Where a tongue comes out, in rest.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tongue {
    head: NodeId,
    /// The upper edge of the lower lip, in the space of the head bone.
    lip: Affine3A,
    half: f32,
}

impl Tongue {
    /// `open`: the shapes that open the mouth for it. `None` if the figure has
    /// a tongue of its own for that, or no head.
    pub(crate) fn fit(
        model: &Model,
        skeleton: &Skeleton,
        height: f32,
        open: &[MorphBind],
    ) -> Option<Self> {
        let named = |name: &String| name.eq_ignore_ascii_case("tongueOut");
        if model
            .instances
            .iter()
            .any(|i| i.morph_names.iter().any(named))
        {
            return None;
        }
        let head = skeleton.bone(B::Head)?;
        let head_at = skeleton.rest_at(head);
        let eye = skeleton.bone(B::LeftEye).map(|eye| skeleton.rest_at(eye));
        let above = eye.map_or(0.0, |eye| eye.y - head_at.y);
        let unit = height * (above / (height * EYES_ABOVE)).clamp(1.0, 1.8);
        let eyes = head_at.y
            + if above > 0.0 {
                above
            } else {
                EYES_ABOVE * unit
            };
        let face = shaped(model, skeleton, head, open);
        let depth = |x: f32, y: f32| {
            let from = vec3(head_at.x + x, y, head_at.z + unit * 0.5);
            face.iter()
                .filter_map(|t| distance(from, Vec3::NEG_Z, *t))
                .filter(|d| *d > 0.0)
                .reduce(f32::min)
                .map_or(f32::MIN, |d| from.z - d)
        };
        let usual = Self {
            head,
            lip: skeleton.rest_globals[head].inverse()
                * Affine3A::from_translation(vec3(
                    head_at.x,
                    eyes - 0.041 * unit,
                    head_at.z + 0.062 * unit,
                )),
            half: 0.005 * unit,
        };
        let steps = ((BELOW_EYES.1 - BELOW_EYES.0) / STEP) as u16;
        let rows: Vec<(f32, f32)> = (0..steps)
            .map(|i| {
                let y = eyes - (BELOW_EYES.0 + STEP * f32::from(i)) * unit;
                (y, depth(0.0, y))
            })
            .collect();
        let Some((y, z)) = lower_lip(&rows, INSIDE * unit) else {
            return Some(usual);
        };
        // Just above the lip: to the sides until there is skin again.
        let wide = (1..20_u8)
            .map(|i| f32::from(i) * STEP * unit)
            .take_while(|x| depth(*x, y + STEP * 2.0 * unit) < z - INSIDE * 0.5 * unit)
            .last()
            .unwrap_or(0.0);
        Some(Self {
            lip: skeleton.rest_globals[head].inverse()
                * Affine3A::from_translation(vec3(head_at.x, y, z)),
            half: (wide * 0.72).clamp(HALF_WIDTH.0 * unit, HALF_WIDTH.1 * unit),
            ..usual
        })
    }

    /// `out`: how far, 0 to 1.
    pub(crate) fn prop(&self, out: f32, globals: &[Affine3A], root: &Affine3A) -> Prop {
        Prop {
            shape: PropShape::Mesh(Arc::new(mesh(out))),
            transform: *root
                * globals[self.head]
                * self.lip
                * Affine3A::from_scale(Vec3::splat(self.half)),
            color: COLOR,
        }
    }
}

/// The triangles of a face that move with the head, in these shapes.
pub(crate) fn shaped(
    model: &Model,
    skeleton: &Skeleton,
    head: NodeId,
    open: &[MorphBind],
) -> Vec<[Vec3; 3]> {
    let mut all = Vec::new();
    for primitive in &model.primitives {
        let binds = || open.iter().filter(|b| b.instance == primitive.instance);
        if binds().next().is_none() {
            continue;
        }
        let Some(mut corners) = rest_corners(model, skeleton, primitive, head) else {
            continue;
        };
        for bind in binds() {
            let Some(morph) = primitive.morphs.get(bind.morph) else {
                continue;
            };
            for (corner, way) in morph.vertices.iter().zip(&morph.positions) {
                if let Some(at) = corners.get_mut(*corner as usize) {
                    *at += *way * bind.weight;
                }
            }
        }
        let triangles = primitive.indices.as_chunks::<3>().0.iter();
        all.extend(triangles.filter_map(|t| {
            let [a, b, c] = t.map(|i| corners.get(i as usize).copied());
            Some([a?, b?, c?])
        }));
    }
    all
}

/// The first row below the opening of the mouth: from top to bottom, how high
/// and how far in front each one is.
fn lower_lip(rows: &[(f32, f32)], inside: f32) -> Option<(f32, f32)> {
    let front = |rows: &[(f32, f32)]| rows.iter().map(|(_, z)| *z).fold(f32::MIN, f32::max);
    let deep = |i: usize| {
        let (above, below) = (front(&rows[..i]), front(&rows[i + 1..]));
        above.min(below) - rows[i].1
    };
    let deepest = (1..rows.len().saturating_sub(1)).max_by(|a, b| deep(*a).total_cmp(&deep(*b)))?;
    if deep(deepest) < inside {
        return None;
    }
    (deepest..rows.len() - 1)
        .find(|i| deep(*i) < inside)
        .map(|i| rows[i])
}

/// Its middle line, from inside of the mouth over the lip and down.
fn line(at: f32) -> Vec3 {
    let hangs = smoothstep(0.0, 1.0, at / 1.6);
    if at < 0.0 {
        vec3(0.0, 0.18 + 0.1 * at, at + 0.12)
    } else {
        vec3(
            0.0,
            0.18 - 0.75 * at * hangs,
            0.12 + 0.62 * at - 0.13 * at * at,
        )
    }
}

/// In half widths, the lip is at zero.
fn mesh(out: f32) -> PropMesh {
    let tip = out.clamp(0.0, 1.0) * (LENGTH - HIDDEN) - HIDDEN * 0.2;
    let mut mesh = PropMesh::default();
    for ring in 0..RINGS {
        // Closer to each other where it gets round.
        let share = (f32::from(ring) / f32::from(RINGS - 1) * PI * 0.5).sin();
        let at = -HIDDEN + (tip + HIDDEN) * share;
        let round = 1.0 - ((tip - at) / 1.1).min(1.0);
        let wide = (1.0 - round * round).max(0.0).sqrt();
        let (from, to) = (line(at - 0.02), line(at + 0.02));
        let along = (to - from).normalize_or(Vec3::Z);
        let up = along.cross(Vec3::X).normalize_or(Vec3::Y);
        let up = if up.y + up.z < 0.0 { -up } else { up };
        for step in 0..AROUND {
            let (sin, cos) = (f32::from(step) / f32::from(AROUND) * TAU).sin_cos();
            // A furrow along the middle.
            let furrow = if sin > 0.0 {
                1.0 - 0.45 * (1.0 - smoothstep(0.0, 0.45, cos.abs())) * wide
            } else {
                1.0
            };
            let high = THICK * wide.sqrt() * sin * furrow;
            mesh.positions
                .push(line(at) + Vec3::X * cos * wide + up * high);
            let normal = Vec3::X * cos * THICK + up * sin + along * round * 0.8;
            mesh.normals.push(normal.normalize_or(up));
            let shade = 0.8 + 0.2 * (furrow - 0.55) / 0.45;
            mesh.colors.push([1.0, shade, shade]);
        }
    }
    let around = u32::from(AROUND);
    for ring in 0..u32::from(RINGS) - 1 {
        for step in 0..around {
            let next = (step + 1) % around;
            let (a, b) = (ring * around + step, ring * around + next);
            let (c, d) = (a + around, b + around);
            mesh.indices.extend([a, b, d, a, d, c]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_lip_below_an_open_mouth() {
        // Nose, upper lip, mouth, lower lip, chin.
        let depths = [9.0, 8.0, 8.2, 5.0, 4.8, 5.2, 8.1, 7.6, 7.9];
        let rows: Vec<_> = (0..9_u8)
            .map(|i| (-f32::from(i), depths[usize::from(i)]))
            .collect();
        assert_eq!(lower_lip(&rows, 1.0), Some((-6.0, 8.1)));
        let shut: Vec<_> = rows.iter().map(|(y, _)| (*y, 8.0)).collect();
        assert_eq!(lower_lip(&shut, 1.0), None);
    }

    #[test]
    fn hangs_over_the_lip_when_it_is_out() {
        let low = |out| {
            let all = mesh(out).positions;
            all.iter().map(|at| at.y).fold(f32::MAX, f32::min)
        };
        assert!(low(1.0) < -1.2, "{}", low(1.0));
        assert!(low(0.0) > -0.4, "nothing is seen of it");
        let mesh = mesh(1.0);
        assert!(mesh.positions.iter().all(|at| at.is_finite()));
        assert_eq!(mesh.normals.len(), mesh.positions.len());
    }
}
