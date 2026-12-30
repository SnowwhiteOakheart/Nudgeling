//! Sews pajamas for a figure when it is loaded: a loose shirt, trousers and
//! socks around the body its file has, moved by the same bones. They are more
//! primitives of the model, which nobody sees until it goes to bed.

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::blossom::rest_corners;
use crate::bones::HumanBone as B;
use crate::ease::{lerp, smoothstep};
use crate::faces::Faces;
use crate::gesture::side;
use crate::ik::{ARMS, LEGS};
use crate::model::{Alpha, Map, Material, MeshInstance, Model, NodeId, Primitive, Skin, Texture};
use crate::skeleton::Skeleton;
use crate::wardrobe::{FOOTWEAR, words};

/// Corners around a sleeve, a leg or the trunk.
const AROUND: usize = 28;
/// From one ring of corners to the next (shares of the height).
const STEP: f32 = 0.016;
/// How loose it is.
const EASE: f32 = 0.009;
/// The pattern is as large as this (share of the height), and has so many pixels.
const PATTERN: f32 = 0.085;
const PIXELS: u32 = 96;
/// In no look the file knows, see [`Primitive::looks`].
const NO_LOOK: usize = usize::MAX;
/// Cloth, its shade and trimming (sRGB).
const COLORS: [[[u8; 3]; 3]; 5] = [
    [[150, 178, 232], [108, 130, 196], [250, 246, 255]],
    [[238, 172, 196], [204, 126, 164], [255, 247, 250]],
    [[160, 208, 184], [112, 166, 146], [250, 255, 248]],
    [[190, 168, 230], [146, 122, 198], [252, 248, 255]],
    [[244, 208, 142], [214, 164, 100], [255, 251, 240]],
];

/// What belongs to the pajamas, and what the figure takes off for them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pajamas {
    /// Primitives, as indices into [`Model::primitives`].
    parts: Vec<usize>,
    off: BTreeSet<usize>,
    /// Lowest point of the socks (m).
    pub(crate) sole: f32,
    pub(crate) is_on: bool,
}

/// A point of the body or of its clothes, model space.
struct Point {
    at: Vec3,
    /// Joints of the new skin.
    joints: [u16; 4],
    weights: Vec4,
}

/// A surface that grows ring by ring.
#[derive(Default)]
struct Cloth {
    positions: Vec<Vec3>,
    uvs: Vec<Vec2>,
    indices: Vec<u32>,
}

/// A cut through the body: its middle, two directions across, and how far it
/// goes in each of them.
#[derive(Clone)]
struct Ring {
    middle: Vec3,
    across: (Vec3, Vec3),
    radii: [f32; AROUND],
}

impl Ring {
    fn way(&self, i: usize) -> Vec3 {
        let (sin, cos) = (i as f32 / AROUND as f32 * TAU).sin_cos();
        self.across.0 * cos + self.across.1 * sin
    }

    fn corner(&self, i: usize) -> Vec3 {
        self.middle + self.way(i % AROUND) * self.radii[i % AROUND]
    }

    /// No farther out than the legs are at this height, by `room`.
    fn stays_at(&mut self, legs: &[Vec<Ring>], band: f32, room: f32) {
        let mut around = Self {
            radii: [0.0; AROUND],
            ..self.clone()
        };
        around.goes_around(legs, band, room);
        for (i, r) in self.radii.iter_mut().enumerate() {
            // Between both legs there are none.
            let near = [i + AROUND - 1, i, i + 1].map(|j| around.radii[j % AROUND]);
            let most = near.into_iter().fold(0.0, f32::max);
            if most > 0.0 {
                *r = r.min(most);
            }
        }
    }

    /// Over what else is worn at this height, by `room`.
    fn goes_around(&mut self, others: &[Vec<Ring>], band: f32, room: f32) {
        for other in others.iter().flatten() {
            if (other.middle.y - self.middle.y).abs() > band {
                continue;
            }
            for corner in (0..AROUND).map(|i| other.corner(i) - self.middle) {
                let flat = Vec2::new(corner.dot(self.across.0), corner.dot(self.across.1));
                let turn = flat.y.atan2(flat.x).rem_euclid(TAU) / TAU * AROUND as f32;
                // Both corners between which it is.
                for place in [turn.floor(), turn.ceil()] {
                    let r = &mut self.radii[place as usize % AROUND];
                    *r = r.max(flat.length() + room);
                }
            }
        }
    }

    fn widened(&self, by: f32) -> Self {
        let radii = self.radii.map(|r| r + by);
        Self {
            radii,
            ..self.clone()
        }
    }
}

struct Tailor<'a> {
    skeleton: &'a Skeleton,
    height: f32,
    /// Joints of the arms and legs, and on which side they are.
    limbs: HashMap<u16, f32>,
    /// Joints of the hips and of the right and left thigh, and how high up
    /// the legs begin.
    hips: Option<(u16, [u16; 2], f32)>,
    /// Bare skin, and what is worn close to it.
    skin: Vec<Point>,
    worn: Vec<Point>,
}

impl Tailor<'_> {
    fn bone(&self, bone: B) -> Option<Vec3> {
        self.skeleton
            .bone(bone)
            .map(|node| self.skeleton.rest_at(node))
    }

    /// Cuts through the body. `most`: nothing farther away belongs to it.
    fn cut(
        &self,
        middle: Vec3,
        across: (Vec3, Vec3),
        most: f32,
        belongs: &dyn Fn(Vec3) -> bool,
    ) -> Ring {
        let along = across.0.cross(across.1);
        let band = self.height * 0.011;
        let mut skin = [0.0_f32; AROUND];
        let mut worn = [f32::MAX; AROUND];
        let around = |points: &[Point], tell: &mut dyn FnMut(usize, f32)| {
            for point in points {
                let from = point.at - middle;
                if from.dot(along).abs() > band || !belongs(point.at) {
                    continue;
                }
                let flat = Vec2::new(from.dot(across.0), from.dot(across.1));
                if flat.length() > most {
                    continue;
                }
                let turn = flat.y.atan2(flat.x).rem_euclid(TAU) / TAU;
                let place = (turn * AROUND as f32).round() as usize % AROUND;
                tell(place, flat.length());
            }
        };
        around(&self.skin, &mut |i, r| skin[i] = skin[i].max(r));
        // Of several layers the innermost.
        around(&self.worn, &mut |i, r| worn[i] = worn[i].min(r));
        let known: Vec<(usize, f32)> = (0..AROUND)
            .filter_map(|i| match (skin[i], worn[i]) {
                (r, _) if r > 0.0 => Some((i, r)),
                (_, r) if r < f32::MAX => Some((i, r)),
                _ => None,
            })
            .collect();
        // Between two known places as far as both of them.
        let radii = std::array::from_fn(|i| {
            let away = |j: usize| (j + AROUND - i) % AROUND;
            let next = known.iter().min_by_key(|(j, _)| away(*j));
            let last = known
                .iter()
                .min_by_key(|(j, _)| (AROUND - away(*j)) % AROUND);
            match (last, next) {
                (Some(&(a, x)), Some(&(b, y))) if a != b => {
                    let (before, after) = ((AROUND - away(a)) % AROUND, away(b));
                    lerp(x, y, before as f32 / (before + after).max(1) as f32)
                }
                (Some(&(_, x)), _) => x,
                _ => 0.0,
            }
        });
        Ring {
            middle,
            across,
            radii,
        }
    }

    /// Evens out what one ring has and its neighbours have not.
    fn even(rings: &mut [Ring]) {
        for _ in 0..2 {
            let old: Vec<[f32; AROUND]> = rings.iter().map(|r| r.radii).collect();
            for (k, ring) in rings.iter_mut().enumerate() {
                for i in 0..AROUND {
                    let own = &old[k];
                    let near = (own[(i + 1) % AROUND] + own[(i + AROUND - 1) % AROUND]) * 0.5;
                    let above = old[k.saturating_sub(1)][i];
                    let below = old[(k + 1).min(old.len() - 1)][i];
                    let mean = own[i] * 0.4 + near * 0.25 + (above + below) * 0.175;
                    // Never tighter than the body.
                    ring.radii[i] = mean.max(own[i] - 0.002);
                }
            }
        }
    }

    /// Rings around the way from one point to another.
    fn tube(
        &self,
        points: &[Vec3],
        across: (Vec3, Vec3),
        most: f32,
        belongs: &dyn Fn(Vec3) -> bool,
    ) -> Vec<Ring> {
        let mut rings = Vec::new();
        for (part, ends) in points.windows(2).enumerate() {
            let steps = (ends[0].distance(ends[1]) / (self.height * STEP))
                .ceil()
                .clamp(1.0, 200.0) as usize;
            for step in usize::from(part > 0)..=steps {
                let middle = ends[0].lerp(ends[1], step as f32 / steps as f32);
                rings.push(self.cut(middle, across, most, belongs));
            }
        }
        // What has nothing around it at all goes on like its neighbours.
        let known = |r: &Ring| r.radii.iter().all(|r| *r > 0.0);
        if let Some(first) = rings.iter().find(|r| known(r)).map(|r| r.radii) {
            let mut last = first;
            for ring in &mut rings {
                if known(ring) {
                    last = ring.radii;
                } else {
                    ring.radii = last;
                }
            }
        }
        Self::even(&mut rings);
        rings
    }

    fn sleeve(&self, is_left: bool) -> Option<Vec<Ring>> {
        let [upper, lower, hand] = ARMS[usize::from(is_left)].map(|b| self.bone(b));
        let (upper, lower, hand) = (upper?, lower?, hand?);
        let h = self.height;
        let out = side(is_left);
        let start = upper - Vec3::X * out * 0.012 * h;
        // Arms are stretched out to the sides.
        let across = (Vec3::Y, Vec3::Z * out);
        let mut rings = self.tube(&[start, lower, hand], across, 0.055 * h, &|p| {
            p.x * out > start.x * out - 0.02 * h
        });
        let count = rings.len();
        for (k, ring) in rings.iter_mut().enumerate() {
            let share = k as f32 / count as f32;
            for r in &mut ring.radii {
                *r = r.max(0.021 * h).min(0.05 * h) + lerp(EASE * 0.6, EASE * 1.2, share) * h;
            }
        }
        Some(rings)
    }

    fn leg(&self, is_left: bool) -> Option<Vec<Ring>> {
        let [upper, lower, foot] = LEGS[usize::from(is_left)].map(|b| self.bone(b));
        let (upper, lower, foot) = (upper?, lower?, foot?);
        let h = self.height;
        let out = side(is_left);
        let start = upper + Vec3::Y * 0.01 * h;
        let end = foot + Vec3::Y * 0.004 * h;
        let mut rings = self.tube(
            &[start, lower, end],
            (Vec3::X, Vec3::NEG_Z),
            0.085 * h,
            &|p| p.x * out > 0.0,
        );
        let count = rings.len();
        for (k, ring) in rings.iter_mut().enumerate() {
            let share = k as f32 / count as f32;
            for i in 0..AROUND {
                let loose = lerp(EASE * 0.7, EASE * 1.1, share) * h;
                // Below a long skirt there may be no legs to measure.
                let r = ring.radii[i].min(lerp(0.058, 0.038, smoothstep(0.0, 0.6, share)) * h);
                let r = r.max(lerp(0.0, 0.033, smoothstep(0.4, 0.8, share)) * h);
                ring.radii[i] = r + loose;
                // The other leg is there.
                let across = ring.middle.x * out + ring.way(i).x * out * ring.radii[i];
                if across < 0.001 * h {
                    let room = ring.middle.x * out - 0.001 * h;
                    let inwards = (-ring.way(i).x * out).max(0.05);
                    ring.radii[i] = (room / inwards).clamp(0.01 * h, ring.radii[i]);
                }
            }
        }
        Some(rings)
    }

    /// The trunk between two heights, from top to bottom.
    fn trunk(&self, top: f32, bottom: f32) -> Option<Vec<Ring>> {
        let h = self.height;
        let hips = self.bone(B::Hips)?;
        let neck = self.bone(B::Neck).or_else(|| self.bone(B::Head))?;
        let arm = self.bone(B::LeftUpperArm)?;
        let shoulder = arm.x.abs() + 0.004 * h;
        // Hips may be wider than shoulders; only the arms do not belong to it.
        let armpit = arm.y - 0.07 * h;
        let place = |y: f32| {
            let share = ((y - hips.y) / (neck.y - hips.y)).clamp(0.0, 1.0);
            Vec3::new(0.0, y, lerp(hips.z, neck.z, share))
        };
        let across = (Vec3::X, Vec3::NEG_Z);
        Some(
            self.tube(&[place(top), place(bottom)], across, 0.2 * h, &|p| {
                p.x.abs() < shoulder || p.y < armpit
            }),
        )
    }

    /// The skin of the feet, or whatever is worn there if it has none.
    fn socks(&self, model: &Model, source: &[usize]) -> Option<Cloth> {
        let ankle = self.bone(B::LeftFoot)?.y.max(self.bone(B::RightFoot)?.y);
        let top = ankle + 0.035 * self.height;
        let mut out = Cloth::default();
        for &place in source {
            let primitive = &model.primitives[place];
            let corners = rest_corners(model, self.skeleton, primitive, 0)?;
            let normals = smooth(&corners, &primitive.indices);
            let mut taken: HashMap<u32, u32> = HashMap::new();
            for triangle in primitive.indices.as_chunks::<3>().0 {
                if !triangle.iter().all(|i| corners[*i as usize].y < top) {
                    continue;
                }
                for &i in triangle {
                    let next = out.positions.len() as u32;
                    let index = *taken.entry(i).or_insert(next);
                    if index == next {
                        let at = corners[i as usize] + normals[i as usize] * 0.003 * self.height;
                        out.positions.push(at);
                        out.uvs.push(Vec2::ZERO);
                    }
                    out.indices.push(index);
                }
            }
        }
        (out.indices.len() > 60).then_some(out)
    }

    /// The skin without what the pajamas hide. `has_socks`: neither are the
    /// feet to be seen.
    fn uncovered(&self, model: &Model, place: usize, has_socks: bool) -> Option<Primitive> {
        let primitive = &model.primitives[place];
        let corners = rest_corners(model, self.skeleton, primitive, 0)?;
        let h = self.height;
        let top = self.bone(B::Neck).or_else(|| self.bone(B::Head))?.y - 0.015 * h;
        let hand = self.bone(B::LeftHand)?.x.abs() - 0.03 * h;
        let ankle = if has_socks {
            f32::MIN
        } else {
            self.bone(B::LeftFoot)?.y + 0.03 * h
        };
        let is_hidden = |i: &u32| {
            let at = corners[*i as usize];
            at.y < top && at.y > ankle && at.x.abs() < hand
        };
        let triangles = primitive.indices.as_chunks::<3>().0;
        let seen = triangles.iter().filter(|t| !t.iter().all(is_hidden));
        Some(Primitive {
            indices: seen.flatten().copied().collect(),
            looks: vec![NO_LOOK],
            ..primitive.clone()
        })
    }

    /// Around the hips cloth hangs evenly over both legs: in the middle it
    /// follows half of each, or it would tear open there.
    fn drape(&self, at: Vec3, all: &mut Vec<(u16, f32)>) {
        let Some((hips, legs, y)) = self.hips else {
            return;
        };
        let h = self.height;
        let own = smoothstep(y + 0.09 * h, y + 0.05 * h, at.y);
        // Socks are far below.
        if own <= 0.0 || at.y < y - 0.12 * h {
            return;
        }
        let sum: f32 = all.iter().map(|(_, w)| w).sum::<f32>().max(1e-9);
        for (_, weight) in all.iter_mut() {
            *weight *= (1.0 - own) / sum;
        }
        let follows = smoothstep(y + 0.05 * h, y - 0.05 * h, at.y) * 0.9;
        let left = smoothstep(-0.06 * h, 0.06 * h, at.x * side(true));
        for (joint, weight) in [
            (hips, 1.0 - follows),
            (legs[0], follows * (1.0 - left)),
            (legs[1], follows * left),
        ] {
            match all.iter_mut().find(|(j, _)| *j == joint) {
                Some((_, sum)) => *sum += weight * own,
                None => all.push((joint, weight * own)),
            }
        }
    }

    /// The bones of the nearest points move it.
    fn moved_by(&self, at: Vec3, is_leg: Option<f32>) -> ([u16; 4], Vec4) {
        const NEAREST: usize = 5;
        let mut near: Vec<(f32, &Point)> = Vec::with_capacity(NEAREST + 1);
        for point in self.skin.iter().chain(&self.worn) {
            if is_leg.is_some_and(|out| point.at.x * out < 0.0) {
                continue;
            }
            let d = point.at.distance_squared(at);
            if near.len() < NEAREST || near.last().is_some_and(|(most, _)| d < *most) {
                let place = near.partition_point(|(other, _)| *other < d);
                near.insert(place, (d, point));
                near.truncate(NEAREST);
            }
        }
        let mut all: Vec<(u16, f32)> = Vec::new();
        for (d, point) in near {
            let counts = 1.0 / (d + 1e-5);
            for (joint, weight) in point.joints.iter().zip(point.weights.to_array()) {
                // A dress hangs on both legs, trousers do not.
                let other = self.limbs.get(joint).copied().unwrap_or_default();
                if is_leg.is_some_and(|out| other * out < 0.0) {
                    continue;
                }
                match all.iter_mut().find(|(j, _)| j == joint) {
                    Some((_, sum)) => *sum += weight * counts,
                    None => all.push((*joint, weight * counts)),
                }
            }
        }
        if is_leg.is_none() {
            self.drape(at, &mut all);
        }
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all.truncate(4);
        let sum: f32 = all.iter().map(|(_, w)| w).sum::<f32>().max(1e-9);
        let mut joints = [0; 4];
        let mut weights = [0.0; 4];
        for (i, (joint, weight)) in all.into_iter().enumerate() {
            joints[i] = joint;
            weights[i] = weight / sum;
        }
        (joints, Vec4::from_array(weights))
    }
}

impl Cloth {
    /// Rings joined to a surface. `flips`: seen from outside the other way round.
    fn wrap(&mut self, rings: &[Ring], flips: bool, size: f32) {
        let first = self.positions.len() as u32;
        let wide = rings.iter().map(|r| r.radii[0]).fold(0.0, f32::max);
        // The pattern meets itself where it began.
        let around = (wide * TAU / size).round().max(1.0);
        let mut down = 0.0;
        for (k, ring) in rings.iter().enumerate() {
            if k > 0 {
                down += ring.middle.distance(rings[k - 1].middle);
            }
            for i in 0..=AROUND {
                self.positions.push(ring.corner(i));
                let u = i as f32 / AROUND as f32 * around;
                self.uvs.push(Vec2::new(u, down / size));
            }
        }
        let wide = AROUND as u32 + 1;
        for k in 0..(rings.len() as u32).saturating_sub(1) {
            for i in 0..AROUND as u32 {
                let a = first + k * wide + i;
                let (b, c, d) = (a + 1, a + wide, a + wide + 1);
                self.indices.extend(if flips {
                    [a, b, c, b, d, c]
                } else {
                    [a, c, b, b, c, d]
                });
            }
        }
    }

    /// Closes the last ring.
    fn close(&mut self, ring: &Ring, flips: bool) {
        let first = self.positions.len() as u32;
        self.positions.push(ring.middle);
        self.uvs.push(Vec2::ZERO);
        for i in 0..AROUND {
            self.positions.push(ring.corner(i));
            self.uvs.push(ring.corner(i).truncate());
        }
        for i in 0..AROUND as u32 {
            let (a, b) = (first + 1 + i, first + 1 + (i + 1) % AROUND as u32);
            self.indices
                .extend(if flips { [first, a, b] } else { [first, b, a] });
        }
    }

    /// A flat round button.
    fn button(&mut self, at: Vec3, ahead: Vec3, size: f32) {
        const CORNERS: u32 = 10;
        let first = self.positions.len() as u32;
        let right = Vec3::X;
        let up = ahead.cross(right).normalize_or(Vec3::Y);
        self.positions.push(at + ahead * size * 0.5);
        self.uvs.push(Vec2::ZERO);
        for i in 0..CORNERS {
            let (sin, cos) = (i as f32 / CORNERS as f32 * TAU).sin_cos();
            self.positions.push(at + (right * cos + up * sin) * size);
            self.uvs.push(Vec2::ZERO);
        }
        for i in 0..CORNERS {
            self.indices
                .extend([first, first + 1 + i, first + 1 + (i + 1) % CORNERS]);
        }
    }
}

/// Normals of a surface; corners at the same place get the same one.
fn smooth(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let key = |p: Vec3| (p * 20_000.0).round().as_ivec3();
    let mut sums: HashMap<glam::IVec3, Vec3> = HashMap::new();
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| positions[i as usize]);
        let normal = (b - a).cross(c - a);
        for p in [a, b, c] {
            *sums.entry(key(p)).or_default() += normal;
        }
    }
    let of = |p: &Vec3| sums.get(&key(*p)).copied().unwrap_or_default();
    positions
        .iter()
        .map(|p| of(p).normalize_or(Vec3::Z))
        .collect()
}

/// Small stars and dots on a plain ground.
fn pattern([ground, _, trim]: [[u8; 3]; 3]) -> Texture {
    let size = PIXELS as f32;
    // Middle and size (shares of the picture): stars, and dots between them.
    let stars = [(0.25, 0.25, 0.13), (0.75, 0.75, 0.13)];
    let dots = [(0.75, 0.25, 0.035), (0.25, 0.75, 0.035)];
    let share = |x: f32, y: f32| {
        let mut most: f32 = 0.0;
        for (mx, my, r) in stars {
            let from = Vec2::new(x - mx, y - my);
            let turn = from.x.atan2(-from.y);
            // Five rounded points.
            let edge = r * (0.68 + 0.32 * (turn * 5.0).cos());
            most = most.max(smoothstep(0.012, -0.012, from.length() - edge));
        }
        for (mx, my, r) in dots {
            let from = Vec2::new(x - mx, y - my);
            most = most.max(smoothstep(0.012, -0.012, from.length() - r));
        }
        most
    };
    let mut rgba = Vec::with_capacity((PIXELS * PIXELS * 4) as usize);
    for y in 0..PIXELS {
        for x in 0..PIXELS {
            let s = share((x as f32 + 0.5) / size, (y as f32 + 0.5) / size);
            for i in 0..3 {
                rgba.push(lerp(f32::from(ground[i]), f32::from(trim[i]), s).round() as u8);
            }
            rgba.push(255);
        }
    }
    Texture {
        width: PIXELS,
        height: PIXELS,
        rgba,
        repeat: true,
    }
}

fn linear(color: [u8; 3]) -> Vec3 {
    Vec3::from_array(color.map(|c| (f32::from(c) / 255.0).powf(2.2)))
}

/// Lit like the clothes of the figure, in other colors.
fn dyed(like: &Material, name: &str, color: Vec3, shade: Vec3, texture: Option<usize>) -> Material {
    let toon = like.toon.clone().map(|toon| crate::model::Toon {
        shade_color: shade,
        shade_texture: texture,
        matcap: Vec3::ZERO,
        matcap_texture: None,
        rim_texture: None,
        // The pieces lie in each other, and so would their outlines.
        outline: crate::model::OutlineMode::None,
        outline_texture: None,
        ..toon
    });
    Material {
        name: name.into(),
        base_color: color.extend(1.0),
        base_texture: texture,
        alpha: Alpha::Opaque,
        double_sided: true,
        toon,
        roughness: 1.0,
        unlit: like.unlit,
        uv: [crate::model::UvTransform::default(); Map::COUNT],
        ..Material::default()
    }
}

/// What of the figure is skin, and what it can take off.
struct Sorted {
    skin: Vec<usize>,
    cloth: Vec<usize>,
    shoes: Vec<usize>,
    /// Small things and pieces of their own.
    extras: Vec<usize>,
    /// Any of these that only other looks have.
    elsewhere: Vec<usize>,
}

impl Sorted {
    fn put(&mut self, is_here: bool, place: usize, to: fn(&mut Self) -> &mut Vec<usize>) {
        let to = if is_here {
            to(self)
        } else {
            &mut self.elsewhere
        };
        to.push(place);
    }
}

fn sort(model: &Model, faces: &Faces, extras: &[usize]) -> Sorted {
    let mut out = Sorted {
        skin: Vec::new(),
        cloth: Vec::new(),
        shoes: Vec::new(),
        extras: Vec::new(),
        elsewhere: Vec::new(),
    };
    for (place, primitive) in model.primitives.iter().enumerate() {
        if faces.moves(primitive.instance) {
            continue;
        }
        let is_here = primitive.is_in(0);
        if extras.contains(&primitive.instance) {
            // Wings and tails are part of it.
            let name = words(&model.nodes[model.instances[primitive.instance].node].name);
            let grows = [
                "wing", "wings", "tail", "feather", "feathers", "horn", "horns",
            ];
            if !name.iter().any(|w| grows.contains(&w.as_str())) {
                out.put(is_here, place, |out| &mut out.extras);
            }
            continue;
        }
        let words = words(&model.materials[primitive.material].name);
        let is = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
        if is(&["skin"]) {
            if !primitive.joints.is_empty() {
                out.put(is_here, place, |out| &mut out.skin);
            }
        } else if is(&FOOTWEAR) {
            out.put(is_here, place, |out| &mut out.shoes);
        } else if is(&["cloth", "clothes"]) {
            out.put(is_here, place, |out| &mut out.cloth);
        }
    }
    out
}

/// The bones of the body, and for each node of the model the one it hangs on.
fn bones(model: &Model, skeleton: &Skeleton) -> (Vec<NodeId>, Vec<u16>) {
    let own: Vec<NodeId> = model.humanoid.values().copied().collect();
    let hips = skeleton.bone(B::Hips).unwrap_or_default();
    let place = |node: NodeId| own.iter().position(|n| *n == node);
    let of = (0..model.nodes.len())
        .map(|node| {
            let mut at = Some(node);
            while let Some(this) = at {
                if let Some(place) = place(this) {
                    return place as u16;
                }
                at = skeleton.parent(this);
            }
            place(hips).unwrap_or_default() as u16
        })
        .collect();
    (own, of)
}

impl Pajamas {
    /// Adds them to the model. `extras`: mesh instances that are something to
    /// wear. `None` if its file does not tell skin and clothes apart.
    pub(crate) fn sew(
        model: &mut Model,
        skeleton: &Skeleton,
        height: f32,
        faces: &Faces,
        extras: &[usize],
    ) -> Option<Self> {
        let sorted = sort(model, faces, extras);
        let like = *sorted.cloth.first()?;
        if sorted.skin.is_empty() {
            return None;
        }
        let (joints, hangs_on) = bones(model, skeleton);
        let points = |places: &[usize]| -> Vec<Point> {
            let mut out = Vec::new();
            for &place in places {
                let primitive = &model.primitives[place];
                let skin = model.instances[primitive.instance].skin;
                let (Some(skin), Some(corners)) =
                    (skin, rest_corners(model, skeleton, primitive, 0))
                else {
                    continue;
                };
                let skin = &model.skins[skin];
                let used: BTreeSet<u32> = primitive.indices.iter().copied().collect();
                for i in used.into_iter().map(|i| i as usize) {
                    let to = |j: u16| skin.joints.get(usize::from(j)).map_or(0, |n| hangs_on[*n]);
                    out.push(Point {
                        at: corners[i],
                        joints: primitive.joints[i].map(to),
                        weights: primitive.weights[i],
                    });
                }
            }
            out
        };
        let worn: Vec<usize> = [&sorted.cloth[..], &sorted.shoes].concat();
        let mut limbs = HashMap::new();
        for is_left in [true, false] {
            for bone in ARMS[usize::from(is_left)]
                .iter()
                .chain(&LEGS[usize::from(is_left)])
            {
                let place = skeleton
                    .bone(*bone)
                    .and_then(|node| joints.iter().position(|n| *n == node));
                limbs.extend(place.map(|place| (place as u16, side(is_left))));
            }
        }
        let joint = |bone: B| {
            let node = skeleton.bone(bone)?;
            let place = joints.iter().position(|n| *n == node)?;
            Some((place as u16, skeleton.rest_at(node).y))
        };
        let hips = || {
            let (left, y) = joint(B::LeftUpperLeg)?;
            Some((joint(B::Hips)?.0, [joint(B::RightUpperLeg)?.0, left], y))
        };
        let tailor = Tailor {
            hips: hips(),
            limbs,
            skeleton,
            height,
            skin: points(&sorted.skin),
            worn: points(&worn),
        };
        let h = height;
        let size = PATTERN * h;
        let leg = tailor.bone(B::LeftUpperLeg)?;
        let neck = tailor.bone(B::Neck).or_else(|| tailor.bone(B::Head))?;

        let (mut cloth, mut trim) = (Cloth::default(), Cloth::default());
        let legs = [tailor.leg(false)?, tailor.leg(true)?];
        // The shirt hangs down over the trousers, straight below the chest.
        let mut shirt = tailor.trunk(neck.y + 0.016 * h, leg.y - 0.035 * h)?;
        // A skirt is wider than what is below it.
        for ring in &mut shirt {
            ring.stays_at(&legs, STEP * h, 0.004 * h);
        }
        for k in 1..shirt.len() {
            let above = shirt[k - 1].radii;
            for (r, above) in shirt[k].radii.iter_mut().zip(above) {
                *r = r.max(above - 0.0035 * h);
            }
        }
        let count = shirt.len();
        for (k, ring) in shirt.iter_mut().enumerate() {
            let share = k as f32 / count as f32;
            *ring = ring.widened(lerp(EASE * 0.7, EASE * 1.5, share) * h);
            ring.goes_around(&legs, STEP * h, 0.004 * h);
        }
        cloth.wrap(&shirt, false, size);
        let collar: Vec<Ring> = shirt[..2.min(count)]
            .iter()
            .map(|r| r.widened(0.0035 * h))
            .collect();
        trim.wrap(&collar, false, size);
        let hem: Vec<Ring> = shirt[count - 2..]
            .iter()
            .map(|r| r.widened(0.0015 * h))
            .collect();
        trim.wrap(&hem, false, size);
        // The front is a quarter before the end: across.1 points back.
        let front = AROUND * 3 / 4;
        for share in [0.24, 0.42, 0.6, 0.78] {
            let ring = &shirt[(share * count as f32) as usize];
            trim.button(
                ring.corner(front) + Vec3::Z * 0.0015 * h,
                Vec3::Z,
                0.0068 * h,
            );
        }

        let skin_low = tailor
            .skin
            .iter()
            .filter(|p| p.at.x.abs() < 0.006 * h && (p.at.y - leg.y).abs() < 0.1 * h)
            .map(|p| p.at.y)
            .fold(f32::MAX, f32::min);
        let crotch = if skin_low < f32::MAX {
            skin_low
        } else {
            leg.y - 0.04 * h
        };
        let mut waist = tailor.trunk(leg.y + 0.07 * h, crotch - 0.008 * h)?;
        for ring in &mut waist {
            ring.stays_at(&legs, STEP * h, 0.0);
        }
        let waist: Vec<Ring> = waist.iter().map(|r| r.widened(EASE * 0.6 * h)).collect();
        cloth.wrap(&waist, false, size);
        cloth.close(waist.last()?, false);

        for is_left in [true, false] {
            let sleeve = tailor.sleeve(is_left)?;
            // Both go outwards, and so once with and once against the turn.
            cloth.wrap(&sleeve, is_left, size);
            let cuff: Vec<Ring> = sleeve[sleeve.len() - 3..]
                .iter()
                .map(|r| r.widened(0.002 * h))
                .collect();
            trim.wrap(&cuff, is_left, size);
        }
        let has_feet = |places: &[usize]| {
            let foot = tailor.bone(B::LeftFoot).map_or(0.0, |p| p.y);
            let points = points(places);
            let low = points.iter().filter(|p| p.at.y < foot * 0.6);
            low.count() > 20
        };
        let feet = if has_feet(&sorted.skin) {
            &sorted.skin
        } else {
            &sorted.shoes
        };
        let socks = tailor.socks(model, feet);
        let has_socks = socks.is_some();
        let sole = socks.as_ref().map_or(0.0, |s| {
            s.positions.iter().map(|p| p.y).fold(f32::MAX, f32::min)
        });

        let letters = model
            .name
            .bytes()
            .fold(0_usize, |all, b| (all * 49 + usize::from(b)) % 9973);
        let colors = COLORS[letters % COLORS.len()];
        let mut sewn: Vec<(Cloth, usize, Option<f32>)> = vec![(cloth, 0, None), (trim, 1, None)];
        for (is_left, rings) in legs.into_iter().enumerate() {
            let mut leg = Cloth::default();
            leg.wrap(&rings, false, size);
            sewn.push((leg, 0, Some(side(is_left == 1))));
        }
        sewn.extend(socks.map(|socks| (socks, 1, None)));
        let sewn: Vec<Primitive> = sewn
            .into_iter()
            .map(|(cloth, material, is_leg)| {
                let moved = cloth
                    .positions
                    .iter()
                    .map(|at| tailor.moved_by(*at, is_leg));
                let (joints, weights) = moved.unzip();
                Primitive {
                    instance: model.instances.len(),
                    material: model.materials.len() + material,
                    normals: smooth(&cloth.positions, &cloth.indices),
                    positions: cloth.positions,
                    uvs: cloth.uvs,
                    joints,
                    weights,
                    indices: cloth.indices,
                    looks: vec![NO_LOOK],
                    ..Primitive::default()
                }
            })
            .collect();

        // What nobody sees of the skin would only come through when it bends.
        let bare: Vec<Primitive> = sorted
            .skin
            .iter()
            .filter_map(|&place| tailor.uncovered(model, place, has_socks))
            .collect();

        let texture = model.textures.len();
        model.textures.push(pattern(colors));
        let like = model.materials[model.primitives[like].material].clone();
        let tint = linear(colors[1]) / linear(colors[0]);
        let shade = linear(colors[2]) * 0.72;
        model
            .materials
            .push(dyed(&like, "Pajamas", Vec3::ONE, tint, Some(texture)));
        model
            .materials
            .push(dyed(&like, "Pajamas trim", linear(colors[2]), shade, None));
        model.instances.push(MeshInstance {
            node: joints.first().copied().unwrap_or_default(),
            skin: Some(model.skins.len()),
            ..MeshInstance::default()
        });
        let inverse = |node: &NodeId| Mat4::from(skeleton.rest_globals[*node].inverse());
        model.skins.push(Skin {
            inverse_binds: joints.iter().map(inverse).collect(),
            joints,
        });
        let first = model.primitives.len();
        model.primitives.extend(sewn);
        model.primitives.extend(bare);
        Some(Self {
            parts: (first..model.primitives.len()).collect(),
            off: [worn, sorted.extras, sorted.skin, sorted.elsewhere]
                .concat()
                .into_iter()
                .collect(),
            sole,
            is_on: false,
        })
    }

    /// Dresses for the night: changes which primitives cannot be seen.
    pub(crate) fn cover(&self, hidden: &mut [bool]) {
        if self.is_on {
            for &place in &self.off {
                hidden[place] = true;
            }
            for &place in &self.parts {
                hidden[place] = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::rig::Rig as _;

    #[test]
    fn everybody_has_pajamas_that_fit() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../avatars");
        for name in [
            "snowwhite_oakheart",
            "finn_flinkfuss",
            "nia_quill",
            "lyra_sternenhain",
            "leo_winter",
        ] {
            let model = crate::load_file(&folder.join(format!("{name}.vrm"))).expect(name);
            let bare = model.primitives.len();
            let mut avatar = crate::Avatar::new(model).expect(name);
            let model = avatar.model();
            let sewn = &model.primitives[bare..];
            assert!(sewn.len() > 5, "{name}: skin");
            // Shirt, trimming, two legs and socks.
            let sewn = &sewn[..5];
            let height = avatar.height();
            for part in sewn {
                assert!(!part.is_in(0) && !part.is_in(1), "{name}: nobody sees them");
                assert_eq!(part.positions.len(), part.weights.len());
                assert!(
                    part.indices
                        .iter()
                        .all(|i| (*i as usize) < part.positions.len())
                );
                for (at, weights) in part.positions.iter().zip(&part.weights) {
                    assert!(
                        at.is_finite() && at.y > -0.05 && at.y < height,
                        "{name}: {at}"
                    );
                    assert!((weights.element_sum() - 1.0).abs() < 1e-3, "{name}");
                }
            }
            avatar.dress(&std::collections::BTreeMap::new());
            let day = avatar.pose().hidden.clone();
            assert!(day[bare..].iter().all(|hidden| *hidden), "{name}");
            avatar.set_pajamas(true);
            let night = &avatar.pose().hidden;
            assert!(night[bare..].iter().all(|hidden| !hidden), "{name}");
            assert!(
                night[..bare].iter().filter(|hidden| **hidden).count() > 3,
                "{name}"
            );
            avatar.set_pajamas(false);
            assert_eq!(avatar.pose().hidden, day, "{name}: dressed as before");
        }
    }

    #[test]
    fn whoever_has_no_clothes_of_its_own_gets_none() {
        let mut model = crate::placeholder::model();
        for material in &mut model.materials {
            material.name = "Body".into();
        }
        let count = model.primitives.len();
        let mut avatar = crate::Avatar::new(model).expect("figure");
        avatar.set_pajamas(true);
        assert_eq!(avatar.model().primitives.len(), count);
    }
}
