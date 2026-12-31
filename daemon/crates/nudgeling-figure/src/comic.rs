//! Feelings drawn as in a manga: hearts, stars or spirals in the eyes, streams
//! of tears, a dark shadow over the face and puffed cheeks. No figure needs
//! anything for it: its face is measured once.

use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};

use crate::accessory::Head;
use crate::blossom::{distance, rest_corners};
use crate::blush::Cheeks;
use crate::bones::HumanBone as B;
use crate::ease::smoothstep;
use crate::model::{Model, Morph, MorphBind, NodeId};
use crate::rig::{GLOWS, Prop, PropMesh, PropShape};
use crate::skeleton::Skeleton;
use crate::tongue::shaped;

/// The faces that bring something drawn along, in the order of the weights.
pub(crate) const DRAWN: [&str; 5] = ["sparkle", "love", "dizzy", "weep", "gloom"];
const SPARKLE: usize = 0;
const LOVE: usize = 1;
const DIZZY: usize = 2;
const WEEP: usize = 3;
const GLOOM: usize = 4;

/// The shape that puffs its cheeks. Begins like those of `ARKit`, so that
/// nobody takes it for a piece of clothing.
pub(crate) const PUFF: &str = "cheekPuffDrawn";

/// Columns and rows of the measured face, and how far apart they are (radii
/// of an eye).
const COLUMNS: usize = 61;
const ROWS: usize = 73;
const CELL: f32 = 0.1;
/// The first row is so far above the eyes.
const ABOVE: f32 = 2.4;
/// Places across a stream where the lid is measured, and half its width.
const LID: usize = 9;
const STREAM: f32 = 0.36;
/// The middle of a shut lid is so far outside of the middle of the eye.
const OUTWARDS: f32 = 0.17;
/// Corners that the lids move less than this share of the most are no lid.
const MOVES: f32 = 0.35;
/// Without lids a stream begins so far below the middle of the eye.
const NO_LID: f32 = -0.45;
/// In front of the skin (radii).
const GAP: f32 = 0.04;

const PINK: [f32; 3] = [1.0, 0.24, 0.45];
const SHINE: [f32; 3] = [1.0, 0.86, 0.9];
const WHITE: [f32; 3] = [1.0; 3];
const INK: [f32; 3] = [0.12, 0.1, 0.16];
const WATER: [[f32; 3]; 2] = [[0.55, 0.82, 1.0], [0.86, 0.96, 1.0]];
const SHADOW: [f32; 3] = [0.08, 0.1, 0.3];

/// An iris at rest.
#[derive(Debug, Clone, Copy)]
struct Eye {
    node: NodeId,
    /// Its middle, in the space of the node.
    at: Affine3A,
    radius: f32,
}

/// How far in front the face is, in rest.
#[derive(Debug, Clone)]
struct Relief {
    /// Between the eyes.
    middle: Vec2,
    unit: f32,
    depths: Vec<Option<f32>>,
}

/// Where everything belongs on a face.
#[derive(Debug, Clone)]
pub(crate) struct Comic {
    head: NodeId,
    /// Model space in rest -> head bone.
    into: Affine3A,
    eyes: [Eye; 2],
    relief: Relief,
    /// From the middle to an eye.
    apart: f32,
    /// The edge of the shut lids, left and right.
    lids: [Lid; 2],
}

/// How high the edge of a shut lid is from side to side, under a stream of
/// tears (radii from between the eyes).
type Lid = [f32; LID];

impl Relief {
    fn measure(middle: Vec2, unit: f32, triangles: &[[Vec3; 3]]) -> Self {
        let mut depths: Vec<Option<f32>> = vec![None; COLUMNS * ROWS];
        let cell = unit * CELL;
        let column = |x: f32| (x - middle.x) / cell + (COLUMNS / 2) as f32;
        let row = |y: f32| (middle.y + ABOVE * unit - y) / cell;
        let range = |from: f32, to: f32, of: usize| {
            let from = from.ceil().max(0.0) as usize;
            from..((to.floor() + 1.0).max(0.0) as usize).min(of)
        };
        for t in triangles {
            let low = t[0].min(t[1]).min(t[2]);
            let high = t[0].max(t[1]).max(t[2]);
            for r in range(row(high.y), row(low.y), ROWS) {
                for c in range(column(low.x), column(high.x), COLUMNS) {
                    let at = Self::place(middle, cell, unit, c, r).extend(high.z + unit);
                    if let Some(far) = distance(at, Vec3::NEG_Z, *t) {
                        let depth = &mut depths[r * COLUMNS + c];
                        *depth = Some(depth.map_or(at.z - far, |d| d.max(at.z - far)));
                    }
                }
            }
        }
        Self {
            middle,
            unit,
            depths,
        }
    }

    fn place(middle: Vec2, cell: f32, unit: f32, column: usize, row: usize) -> Vec2 {
        middle
            + vec2(
                (column as f32 - (COLUMNS / 2) as f32) * cell,
                ABOVE * unit - row as f32 * cell,
            )
    }

    /// The front of the face around this place (radii from between the eyes).
    fn at(&self, x: f32, y: f32) -> Option<Vec3> {
        let c = (x / CELL).round() + (COLUMNS / 2) as f32;
        let r = ((ABOVE - y) / CELL).round();
        if c < 1.0 || r < 1.0 || c > (COLUMNS - 2) as f32 || r > (ROWS - 2) as f32 {
            return None;
        }
        let (c, r) = (c as usize, r as usize);
        // Lashes and wrinkles must not poke through.
        let front = (r - 1..=r + 1)
            .flat_map(|r| self.depths[r * COLUMNS + c - 1..=r * COLUMNS + c + 1].iter())
            .copied()
            .flatten()
            .reduce(f32::max);
        self.depths[r * COLUMNS + c]?;
        let at = self.middle + vec2(x, y) * self.unit;
        Some(at.extend(front? + GAP * self.unit))
    }
}

impl Comic {
    /// `blink`: the shapes that shut its eyes; their meshes are its face.
    pub(crate) fn fit(
        model: &Model,
        skeleton: &Skeleton,
        height: f32,
        blink: &[MorphBind],
    ) -> Option<Self> {
        let head = Head::measure(model, skeleton, height)?;
        let glasses = &head.spectacles;
        let unit = glasses.radius;
        let [left, right] = glasses.centers;
        let middle = vec2((left.x + right.x) * 0.5, (left.y + right.y) * 0.5);
        // With open and with shut eyes: the lids come forward.
        let open: Vec<MorphBind> = blink
            .iter()
            .map(|b| MorphBind { weight: 0.0, ..*b })
            .collect();
        let mut triangles = shaped(model, skeleton, head.node, &open);
        triangles.extend(shaped(model, skeleton, head.node, blink));
        let relief = Relief::measure(middle, unit, &triangles);
        let into = skeleton.rest_globals[head.node].inverse();
        let eyes = [(B::LeftEye, left), (B::RightEye, right)].map(|(bone, lens)| {
            iris(model, skeleton, bone, unit).unwrap_or_else(|| {
                let away = (lens - middle.extend(0.0)) / unit;
                let at = relief.at(away.x, away.y).unwrap_or(lens);
                Eye {
                    node: head.node,
                    at: into * Affine3A::from_translation(at),
                    radius: unit * 0.55,
                }
            })
        });
        let apart = (left.x - right.x) * 0.5 / unit;
        let moved = shut(model, skeleton, head.node, blink);
        let moved: Vec<Vec2> = moved
            .iter()
            .map(|at| (at.truncate() - middle) / unit)
            .collect();
        Some(Self {
            head: head.node,
            into,
            eyes,
            relief,
            apart,
            lids: [1.0, -1.0].map(|side| lid(&moved, side * (apart + OUTWARDS))),
        })
    }

    /// `weights`: how strongly each of [`DRAWN`] shows; `time` moves them (s).
    pub(crate) fn props(
        &self,
        weights: &[f32; DRAWN.len()],
        time: f32,
        globals: &[Affine3A],
        root: &Affine3A,
    ) -> Vec<Prop> {
        let mut props = Vec::new();
        // They pop up instead of fading.
        let shown = weights.map(|w| smoothstep(0.15, 0.65, w));
        for (i, eye) in self.eyes.iter().enumerate() {
            let side = if i == 0 { 1.0 } else { -1.0 };
            let mut draw = |mesh: PropMesh, turn: f32, size: f32| {
                props.push(Prop {
                    shape: PropShape::Mesh(Arc::new(mesh)),
                    transform: *root
                        * globals[eye.node]
                        * eye.at
                        * Affine3A::from_scale_rotation_translation(
                            Vec3::splat(eye.radius * size),
                            Quat::from_rotation_z(turn),
                            Vec3::ZERO,
                        ),
                    color: [1.0, 1.0, 1.0, GLOWS],
                });
            };
            if shown[LOVE] > 0.01 {
                let beats = 1.0 + 0.09 * (time * TAU * 1.5).sin();
                draw(heart(), 0.0, 1.12 * beats * shown[LOVE]);
            } else if shown[DIZZY] > 0.01 {
                draw(spiral(), -side * time * 5.0, 1.15 * shown[DIZZY]);
            } else if shown[SPARKLE] > 0.01 {
                draw(stars(time), 0.0, shown[SPARKLE]);
            }
        }
        let on_face = |mesh: PropMesh| Prop {
            shape: PropShape::Mesh(Arc::new(mesh)),
            transform: *root * globals[self.head] * self.into,
            // Not opaque, so that its corners count.
            color: [1.0, 1.0, 1.0, 0.99],
        };
        if shown[GLOOM] > 0.01 {
            props.push(on_face(self.shadow(shown[GLOOM])));
        }
        if weights[WEEP] > 0.01 {
            for side in [1.0, -1.0] {
                props.push(on_face(self.tears(side, weights[WEEP], time)));
            }
        }
        props
    }

    /// From the hair down over the eyes, fading out at the nose.
    fn shadow(&self, strength: f32) -> PropMesh {
        const ACROSS: usize = 40;
        const DOWN: usize = 32;
        let wide = self.apart + 1.7;
        self.sheet(ACROSS, DOWN, |u, v| {
            let y = 2.2 - 4.0 * v;
            let alpha = 0.8 * (1.0 - smoothstep(0.5, 1.0, v)) * strength;
            (vec2((2.0 * u - 1.0) * wide, y), SHADOW, alpha)
        })
    }

    /// A stream from the lower lid down to the chin; `out`: how far it runs.
    fn tears(&self, side: f32, out: f32, time: f32) -> PropMesh {
        const ACROSS: usize = 8;
        const DOWN: usize = 40;
        let lid = &self.lids[usize::from(side < 0.0)];
        let highest = lid.iter().copied().fold(f32::MIN, f32::max);
        // They run out softly before the chin ends.
        let chin = (0..=DOWN)
            .map(|row| row as f32 / DOWN as f32)
            .take_while(|v| {
                let x = side * (self.apart + OUTWARDS + 0.06 * v);
                [-0.47, 0.0, 0.47]
                    .iter()
                    .all(|by| self.relief.at(x + by, highest - v * 3.6).is_some())
            })
            .last()
            .unwrap_or(0.0);
        let out = out * chin;
        self.sheet(ACROSS, DOWN, |u, v| {
            let down = v * 3.6;
            let waves = 0.05 * (down * 5.0 - time * 14.0).sin();
            let wide = STREAM + 0.06 * v + waves * smoothstep(0.0, 0.1, v);
            let across = 2.0 * u - 1.0;
            let x = side * (self.apart + OUTWARDS + 0.06 * v) + across * wide;
            // Bright stripes run down in it.
            let stripe = (across * 7.0 + (down * 1.4 - time * 9.0).sin() * 0.8).sin();
            let share = smoothstep(0.1, 0.8, stripe);
            let color = std::array::from_fn(|i| WATER[0][i] + (WATER[1][i] - WATER[0][i]) * share);
            let ends = 1.0 - smoothstep(out - 0.12, out, v);
            let from = lid[((u * (LID - 1) as f32).round() as usize).min(LID - 1)];
            (vec2(x, from - down), color, 0.92 * ends)
        })
    }

    /// Lies on the face; `of` tells place, color and opacity from `0.0..=1.0`
    /// across and down.
    fn sheet(
        &self,
        across: usize,
        down: usize,
        of: impl Fn(f32, f32) -> (Vec2, [f32; 3], f32),
    ) -> PropMesh {
        let mut mesh = PropMesh::default();
        let mut there = Vec::new();
        for row in 0..=down {
            for column in 0..=across {
                let (at, color, alpha) =
                    of(column as f32 / across as f32, row as f32 / down as f32);
                let on = self.relief.at(at.x, at.y);
                there.push(on.is_some());
                mesh.positions.push(on.unwrap_or_default());
                mesh.normals.push(Vec3::Z);
                mesh.colors.push(color);
                mesh.alphas.push(alpha);
            }
        }
        for row in 0..down {
            for column in 0..across {
                let a = row * (across + 1) + column;
                let (b, c, d) = (a + 1, a + across + 1, a + across + 2);
                if [a, b, c, d].iter().all(|i| there[*i]) {
                    mesh.indices.extend([a, c, b, b, c, d].map(|i| i as u32));
                }
            }
        }
        mesh
    }
}

/// Where the corners of the lids are when they are shut, in rest.
fn shut(model: &Model, skeleton: &Skeleton, head: NodeId, blink: &[MorphBind]) -> Vec<Vec3> {
    let mut moved: Vec<(Vec3, f32)> = Vec::new();
    for primitive in &model.primitives {
        for bind in blink.iter().filter(|b| b.instance == primitive.instance) {
            let Some(morph) = primitive.morphs.get(bind.morph) else {
                continue;
            };
            let Some(corners) = rest_corners(model, skeleton, primitive, head) else {
                continue;
            };
            for (corner, way) in morph.vertices.iter().zip(&morph.positions) {
                if let Some(at) = corners.get(*corner as usize) {
                    let way = *way * bind.weight;
                    moved.push((*at + way, way.length()));
                }
            }
        }
    }
    let most = moved.iter().map(|(_, way)| *way).fold(0.0, f32::max);
    let lids = moved.into_iter().filter(|(_, way)| *way > most * MOVES);
    lids.map(|(at, _)| at).collect()
}

/// The lower edge of the shut lid around `x`.
fn lid(moved: &[Vec2], x: f32) -> Lid {
    let edge = |at: f32, around: f32| {
        let near = moved.iter().filter(|m| (m.x - at).abs() < around);
        near.map(|m| m.y).reduce(f32::min)
    };
    let usual = edge(x, STREAM).unwrap_or(NO_LID);
    let rough: Lid = std::array::from_fn(|i| {
        let across = 2.0 * i as f32 / (LID - 1) as f32 - 1.0;
        edge(x + across * STREAM, 0.12).unwrap_or(usual)
    });
    // Without the points of single lashes.
    std::array::from_fn(|i| {
        let around = &rough[i.saturating_sub(1)..(i + 2).min(LID)];
        around.iter().sum::<f32>() / around.len() as f32
    })
}

/// What moves with the bone of an eye and is not white: its middle and front.
fn iris(model: &Model, skeleton: &Skeleton, bone: B, unit: f32) -> Option<Eye> {
    let node = skeleton.bone(bone)?;
    let mut bounds: Option<(Vec3, Vec3)> = None;
    for primitive in &model.primitives {
        let Some(skin) = model.instances[primitive.instance].skin else {
            continue;
        };
        let Some(joint) = model.skins[skin].joints.iter().position(|n| *n == node) else {
            continue;
        };
        let moves = |i: usize| {
            let (joints, weights) = (primitive.joints.get(i), primitive.weights.get(i));
            joints.zip(weights).is_some_and(|(joints, weights)| {
                let of = joints.iter().zip(weights.to_array());
                of.filter(|(j, _)| usize::from(**j) == joint)
                    .map(|(_, w)| w)
                    .sum::<f32>()
                    > 0.5
            })
        };
        if !(0..primitive.positions.len()).any(moves) {
            continue;
        }
        let corners = rest_corners(model, skeleton, primitive, node)?;
        for (_, at) in corners.iter().enumerate().filter(|(i, _)| moves(*i)) {
            let (low, high) = bounds.unwrap_or((*at, *at));
            bounds = Some((low.min(*at), high.max(*at)));
        }
    }
    let (low, high) = bounds?;
    let size = high - low;
    let radius = (size.x.min(size.y) * 0.5).min(unit * 0.72);
    if radius < unit * 0.1 {
        return None;
    }
    let at = ((low + high) * 0.5).with_z(high.z + GAP * 0.5 * unit);
    Some(Eye {
        node,
        at: skeleton.rest_globals[node].inverse() * Affine3A::from_translation(at),
        radius,
    })
}

/// A flat shape around `middle`, all of it seen from there.
fn fan(mesh: &mut PropMesh, middle: Vec3, rim: &[Vec2], color: [f32; 3]) {
    let first = mesh.positions.len() as u32;
    let count = rim.len() as u32;
    mesh.positions.push(middle);
    mesh.positions
        .extend(rim.iter().map(|at| at.extend(middle.z)));
    for _ in 0..=count {
        mesh.normals.push(Vec3::Z);
        mesh.colors.push(color);
    }
    for i in 0..count {
        mesh.indices
            .extend([first, first + 1 + i, first + 1 + (i + 1) % count]);
    }
}

fn circle(middle: Vec2, radius: f32) -> Vec<Vec2> {
    (0..28_u8)
        .map(|i| middle + Vec2::from_angle(f32::from(i) / 28.0 * TAU) * radius)
        .collect()
}

fn heart() -> PropMesh {
    let mut mesh = PropMesh::default();
    let rim: Vec<Vec2> = (0..48_u8)
        .map(|i| {
            // Counterclockwise.
            let a = -f32::from(i) / 48.0 * TAU;
            let y =
                13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
            vec2(16.0 * a.sin().powi(3), y + 2.0) / 15.0
        })
        .collect();
    fan(&mut mesh, vec3(0.0, 0.1, 0.0), &rim, PINK);
    let shine = circle(vec2(-0.5, 0.52), 0.17);
    fan(&mut mesh, vec3(-0.5, 0.52, 0.02), &shine, SHINE);
    mesh
}

/// Two glints with four points each that twinkle in turn.
fn stars(time: f32) -> PropMesh {
    let mut mesh = PropMesh::default();
    let twinkles = |phase: f32| 1.0 + 0.18 * (time * 7.0 + phase).sin();
    for (x, y, size) in [
        (-0.26, 0.28, 0.6 * twinkles(0.0)),
        (0.36, -0.36, 0.34 * twinkles(2.4)),
        (-0.4, -0.46, 0.18 * twinkles(4.4)),
    ] {
        let middle = vec2(x, y);
        let rim: Vec<Vec2> = (0..32_u8)
            .map(|i| {
                let a = f32::from(i) / 32.0 * TAU;
                // An astroid: thin points, hollow sides.
                let (sin, cos) = a.sin_cos();
                middle + vec2(cos.powi(3), sin.powi(3) * 1.2) * size
            })
            .collect();
        fan(&mut mesh, middle.extend(0.0), &rim, WHITE);
        let core = circle(middle, size * 0.33);
        fan(&mut mesh, middle.extend(0.01), &core, WHITE);
    }
    mesh
}

fn spiral() -> PropMesh {
    const STEPS: u16 = 72;
    const TURNS: f32 = 2.6;
    let mut mesh = PropMesh::default();
    fan(&mut mesh, Vec3::ZERO, &circle(Vec2::ZERO, 1.0), WHITE);
    let first = mesh.positions.len() as u32;
    for i in 0..=STEPS {
        let share = f32::from(i) / f32::from(STEPS);
        let way = Vec2::from_angle(share * TURNS * TAU);
        let radius = 0.04 + 0.88 * share;
        for edge in [radius + 0.065, (radius - 0.065).max(0.0)] {
            mesh.positions.push((way * edge).extend(0.03));
            mesh.normals.push(Vec3::Z);
            mesh.colors.push(INK);
        }
    }
    for i in 0..u32::from(STEPS) {
        let [a, b, c, d] = [0, 1, 2, 3].map(|n| first + i * 2 + n);
        mesh.indices.extend([a, c, b, b, c, d]);
    }
    mesh
}

/// Gives the figure a shape that puffs its cheeks, unless it has one.
pub(crate) fn sew_cheeks(model: &mut Model, skeleton: &Skeleton, height: f32) {
    let has_one = |name: &String| name.eq_ignore_ascii_case("cheekPuff");
    if model
        .instances
        .iter()
        .any(|i| i.morph_names.iter().any(has_one))
    {
        return;
    }
    let Some(head) = Head::measure(model, skeleton, height) else {
        return;
    };
    let glasses = &head.spectacles;
    let Some(cheeks) = Cheeks::fit(model, skeleton, head.node, head.middle, glasses) else {
        return;
    };
    let faces: Vec<usize> = (model.expressions.get("blink"))
        .map(|blink| blink.morphs.iter().map(|b| b.instance).collect())
        .unwrap_or_default();
    let mut puffs: Vec<(usize, usize, Morph)> = Vec::new();
    for (index, primitive) in model.primitives.iter().enumerate() {
        if primitive.material != cheeks.material || !faces.contains(&primitive.instance) {
            continue;
        }
        let Some(corners) = rest_corners(model, skeleton, primitive, head.node) else {
            continue;
        };
        let mut morph = Morph::default();
        for (i, at) in corners.iter().enumerate() {
            let way = puffed(*at, glasses.centers, glasses.radius, head.middle.z);
            if way == Vec3::ZERO {
                continue;
            }
            morph.vertices.push(i as u32);
            morph
                .positions
                .push(turned_back(model, skeleton, index, i, way));
            morph.normals.push(Vec3::ZERO);
        }
        if !morph.vertices.is_empty() {
            puffs.push((index, primitive.instance, morph));
        }
    }
    let mut sewn: Vec<usize> = puffs.iter().map(|(_, instance, _)| *instance).collect();
    sewn.sort_unstable();
    sewn.dedup();
    for instance in sewn {
        let mesh = &mut model.instances[instance];
        let count = mesh.morph_names.len().max(mesh.morph_weights.len());
        mesh.morph_names.resize(count, String::new());
        mesh.morph_weights.resize(count, 0.0);
        mesh.morph_names.push(PUFF.to_owned());
        mesh.morph_weights.push(0.0);
        for (index, primitive) in model.primitives.iter_mut().enumerate() {
            if primitive.instance == instance {
                primitive.morphs.resize_with(count, Morph::default);
                let puff = puffs.iter_mut().find(|(of, ..)| *of == index);
                let morph = puff.map(|(.., morph)| std::mem::take(morph));
                primitive.morphs.push(morph.unwrap_or_default());
            }
        }
    }
}

/// How far a place on the face moves when the cheeks are full of air.
fn puffed(at: Vec3, eyes: [Vec3; 2], unit: f32, middle: f32) -> Vec3 {
    if at.z < middle {
        return Vec3::ZERO;
    }
    let between = (eyes[0].x + eyes[1].x) * 0.5;
    let apart = (eyes[0].x - eyes[1].x) * 0.5;
    [1.0, -1.0]
        .into_iter()
        .map(|side| {
            let x = (at.x - between) * side - (apart + 0.15 * unit);
            let y = at.y - (eyes[0].y - 1.85 * unit);
            let far = vec2(x / (0.95 * unit), y / (0.8 * unit)).length();
            let share = 1.0 - smoothstep(0.0, 1.0, far);
            vec3(side * 0.75, -0.08, 0.65) * share * 0.62 * unit
        })
        .sum()
}

/// A way in model space as the vertex has to go in the space of its mesh.
fn turned_back(model: &Model, skeleton: &Skeleton, of: usize, vertex: usize, way: Vec3) -> Vec3 {
    let primitive = &model.primitives[of];
    let mesh = &model.instances[primitive.instance];
    let skinned = mesh.skin.and_then(|skin| {
        let skin = &model.skins[skin];
        let weights = primitive.weights.get(vertex)?.to_array();
        let (joint, _) = (primitive.joints.get(vertex)?.iter())
            .zip(weights)
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let joint = usize::from(*joint);
        let bind = Affine3A::from_mat4(*skin.inverse_binds.get(joint)?);
        Some(skeleton.rest_globals[*skin.joints.get(joint)?] * bind)
    });
    let place = skinned.unwrap_or(skeleton.rest_globals[mesh.node]);
    place.inverse().transform_vector3(way)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat face, `z` in front.
    fn wall(z: f32) -> Relief {
        let corner = |x: f32, y: f32| vec3(x, y, z);
        let (a, b) = (corner(-9.0, -9.0), corner(9.0, -9.0));
        let (c, d) = (corner(-9.0, 9.0), corner(9.0, 9.0));
        Relief::measure(Vec2::ZERO, 1.0, &[[a, b, c], [b, d, c]])
    }

    #[test]
    fn finds_the_front_of_a_face() {
        let relief = wall(2.0);
        let at = relief.at(0.5, -1.0).expect("skin");
        assert!((at - vec3(0.5, -1.0, 2.0 + GAP)).length() < 1e-4, "{at}");
        assert_eq!(relief.at(50.0, 0.0), None);
        assert_eq!(relief.at(0.0, -50.0), None);
    }

    #[test]
    fn every_drawing_is_whole_and_faces_the_viewer() {
        for mesh in [heart(), stars(0.3), spiral()] {
            assert_eq!(mesh.positions.len(), mesh.normals.len());
            assert_eq!(mesh.positions.len(), mesh.colors.len());
            for t in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                assert!((b - a).cross(c - a).z > -1e-6);
            }
            assert!(mesh.positions.iter().all(|at| at.truncate().length() < 1.4));
        }
    }

    #[test]
    fn tears_begin_at_the_edge_of_the_lid() {
        // Lashes above, the edge as a bow that is lowest in the middle.
        let moved: Vec<Vec2> = (-20..=20_i8)
            .map(|i| f32::from(i) * 0.05)
            .flat_map(|x| [vec2(1.0 + x, 0.2), vec2(1.0 + x, -0.3 + x * x)])
            .collect();
        let found = lid(&moved, 1.0);
        assert!((found[LID / 2] + 0.3).abs() < 0.03, "{found:?}");
        assert!(found[0] > found[LID / 2] && found[LID - 1] > found[LID / 2]);
        assert!(lid(&[], 1.0).iter().all(|y| (y - NO_LID).abs() < 1e-5));
    }

    #[test]
    fn only_the_cheeks_puff() {
        let eyes = [vec3(1.3, 0.0, 1.0), vec3(-1.3, 0.0, 1.0)];
        let way = |x, y, z| puffed(vec3(x, y, z), eyes, 1.0, 0.0);
        let left = way(1.4, -1.75, 0.8);
        assert!(left.x > 0.1 && left.z > 0.1, "{left}");
        assert!((way(-1.4, -1.75, 0.8).x + left.x).abs() < 1e-5);
        assert_eq!(way(0.0, 0.5, 1.0), Vec3::ZERO, "the brow");
        assert_eq!(way(1.4, -1.75, -0.5), Vec3::ZERO, "the back of the head");
    }
}
