//! A simple figure built in code, so that everything works without a figure
//! file: capsules and spheres on the usual bones, two swinging pigtails.

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

use crate::bones::HumanBone as B;
use crate::model::{
    Collider, Material, MeshInstance, Model, Morph, MorphBind, Node, NodeId, OutlineMode,
    Primitive, Skin, SpringChain, SpringJoint, Toon, Trs,
};

const RINGS: u16 = 12;
const SEGMENTS: u16 = 20;

/// Materials: name, sRGB color.
const COLORS: [(&str, [f32; 3]); 7] = [
    ("Skin", [1.0, 0.86, 0.76]),
    ("Cloth", [0.35, 0.55, 0.95]),
    ("Hair", [0.45, 0.28, 0.2]),
    ("Shoes", [0.3, 0.32, 0.45]),
    ("Eyes", [0.13, 0.13, 0.2]),
    ("Mouth", [0.72, 0.22, 0.28]),
    ("Shine", [1.0, 1.0, 1.0]),
];
const SKIN: usize = 0;
const CLOTH: usize = 1;
const HAIR: usize = 2;
const SHOES: usize = 3;
const EYES: usize = 4;
const MOUTH: usize = 5;
const SHINE: usize = 6;

const BODY: usize = 0;
const FACE: usize = 1;

/// How a face changes: size of the eyes (up), of the mouth (sideways, up), and
/// how far the corners of the mouth go up.
const FACES: [(&str, f32, Vec2, f32); 11] = [
    ("happy", 0.75, Vec2::new(1.5, 1.3), 0.014),
    ("angry", 0.65, Vec2::new(0.9, 1.0), -0.008),
    ("sad", 0.8, Vec2::new(0.8, 1.0), -0.01),
    ("relaxed", 0.7, Vec2::new(1.2, 1.0), 0.008),
    ("surprised", 1.25, Vec2::new(0.7, 3.0), 0.0),
    ("blink", 0.08, Vec2::ONE, 0.0),
    ("aa", 1.0, Vec2::new(1.0, 4.0), 0.0),
    ("ih", 1.0, Vec2::new(1.3, 2.0), 0.0),
    ("ou", 1.0, Vec2::new(0.5, 2.5), 0.0),
    ("ee", 1.0, Vec2::new(1.4, 1.8), 0.0),
    ("oh", 1.0, Vec2::new(0.6, 3.5), 0.0),
];

const EYE: Vec3 = Vec3::new(0.052, 1.375, 0.126);
const LIPS: Vec3 = Vec3::new(0.0, 1.302, 0.121);

struct Builder {
    model: Model,
    /// Positions of the nodes; nothing is rotated at rest.
    at: Vec<Vec3>,
}

impl Builder {
    fn node(&mut self, name: &str, parent: Option<NodeId>, at: Vec3) -> NodeId {
        let from = parent.map_or(Vec3::ZERO, |p| self.at[p]);
        let rest = Trs {
            translation: at - from,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        self.model.nodes.push(Node {
            name: name.to_owned(),
            parent,
            rest,
        });
        self.at.push(at);
        self.at.len() - 1
    }

    fn bone(&mut self, bone: B, parent: NodeId, x: f32, y: f32, z: f32) -> NodeId {
        let id = self.node(bone.name(), Some(parent), Vec3::new(x, y, z));
        self.model.humanoid.insert(bone, id);
        id
    }

    /// A capsule from `a` to `b` (or a sphere), `radius` per axis, that
    /// moves with `node`.
    fn capsule(
        &mut self,
        (instance, material): (usize, usize),
        node: NodeId,
        a: Vec3,
        b: Vec3,
        scale: Vec3,
    ) {
        let model = &mut self.model;
        let found = model
            .primitives
            .iter()
            .position(|p| p.instance == instance && p.material == material);
        let slot = found.unwrap_or_else(|| {
            model.primitives.push(Primitive {
                instance,
                material,
                ..Primitive::default()
            });
            model.primitives.len() - 1
        });
        let mesh = &mut model.primitives[slot];
        let up = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or(Vec3::Y));
        let first = u32::try_from(mesh.positions.len()).unwrap_or(0);
        for ring in 0..=RINGS {
            let tilt = std::f32::consts::PI * f32::from(ring) / f32::from(RINGS);
            // The upper half around `b`, the lower one around `a`.
            let end = if ring * 2 < RINGS { b } else { a };
            for segment in 0..=SEGMENTS {
                let around = std::f32::consts::TAU * f32::from(segment) / f32::from(SEGMENTS);
                let normal = Vec3::new(
                    tilt.sin() * around.sin(),
                    tilt.cos(),
                    tilt.sin() * around.cos(),
                );
                mesh.positions.push(end + up * (normal * scale));
                mesh.normals.push(up * (normal / scale).normalize());
                mesh.uvs.push(Vec2::new(
                    f32::from(segment) / f32::from(SEGMENTS),
                    f32::from(ring) / f32::from(RINGS),
                ));
                mesh.joints
                    .push([u16::try_from(node).unwrap_or(0), 0, 0, 0]);
                mesh.weights.push(Vec4::X);
            }
        }
        let row = u32::from(SEGMENTS) + 1;
        for ring in 0..u32::from(RINGS) {
            for segment in 0..u32::from(SEGMENTS) {
                let i = first + ring * row + segment;
                mesh.indices
                    .extend([i, i + row, i + row + 1, i, i + row + 1, i + 1]);
            }
        }
    }

    fn limb(&mut self, material: usize, node: NodeId, to: NodeId, radius: f32) {
        let (a, b) = (self.at[node], self.at[to]);
        self.capsule((BODY, material), node, a, b, Vec3::splat(radius));
    }

    fn ball(&mut self, part: (usize, usize), node: NodeId, at: Vec3, x: f32, y: f32, z: f32) {
        self.capsule(part, node, at, at, Vec3::new(x, y, z));
    }
}

/// About 1.5 m high, faces +Z in a T-pose.
#[must_use]
pub fn model() -> Model {
    let mut b = Builder {
        model: Model::default(),
        at: Vec::new(),
    };
    let root = b.node("Root", None, Vec3::ZERO);
    let hips = b.bone(B::Hips, root, 0.0, 0.78, 0.0);
    let spine = b.bone(B::Spine, hips, 0.0, 0.88, 0.0);
    let chest = b.bone(B::Chest, spine, 0.0, 0.98, 0.0);
    let upper = b.bone(B::UpperChest, chest, 0.0, 1.08, 0.0);
    let neck = b.bone(B::Neck, upper, 0.0, 1.2, 0.0);
    let head = b.bone(B::Head, neck, 0.0, 1.29, 0.0);

    b.ball(
        (BODY, CLOTH),
        hips,
        Vec3::new(0.0, 0.79, 0.0),
        0.125,
        0.1,
        0.095,
    );
    b.ball(
        (BODY, CLOTH),
        spine,
        Vec3::new(0.0, 0.92, 0.0),
        0.105,
        0.11,
        0.08,
    );
    b.ball(
        (BODY, CLOTH),
        upper,
        Vec3::new(0.0, 1.07, 0.0),
        0.125,
        0.125,
        0.09,
    );
    b.limb(SKIN, neck, head, 0.04);
    b.ball(
        (BODY, SKIN),
        head,
        Vec3::new(0.0, 1.365, 0.0),
        0.14,
        0.145,
        0.135,
    );
    b.ball(
        (BODY, HAIR),
        head,
        Vec3::new(0.0, 1.39, -0.025),
        0.158,
        0.15,
        0.15,
    );
    for left in [true, false] {
        side(&mut b, left, (hips, upper, head));
    }
    b.ball((FACE, MOUTH), head, LIPS, 0.026, 0.0055, 0.012);
    finish(b.model, &b.at, head, neck)
}

/// An arm, a leg, an eye and a pigtail.
fn side(b: &mut Builder, left: bool, (hips, upper, head): (NodeId, NodeId, NodeId)) {
    let s = if left { 1.0 } else { -1.0 };
    let of = |bone: B| if left { bone } else { bone.mirrored() };

    let shoulder = b.bone(of(B::LeftShoulder), upper, 0.04 * s, 1.15, 0.0);
    let arm = b.bone(of(B::LeftUpperArm), shoulder, 0.12 * s, 1.15, 0.0);
    let forearm = b.bone(of(B::LeftLowerArm), arm, 0.34 * s, 1.15, 0.0);
    let hand = b.bone(of(B::LeftHand), forearm, 0.55 * s, 1.15, 0.0);
    b.limb(CLOTH, arm, forearm, 0.042);
    b.limb(SKIN, forearm, hand, 0.032);
    b.ball(
        (BODY, SKIN),
        hand,
        Vec3::new(0.585 * s, 1.15, 0.0),
        0.045,
        0.02,
        0.036,
    );
    let fingers = [
        [
            B::LeftThumbMetacarpal,
            B::LeftThumbProximal,
            B::LeftThumbDistal,
        ],
        [
            B::LeftIndexProximal,
            B::LeftIndexIntermediate,
            B::LeftIndexDistal,
        ],
        [
            B::LeftMiddleProximal,
            B::LeftMiddleIntermediate,
            B::LeftMiddleDistal,
        ],
        [
            B::LeftRingProximal,
            B::LeftRingIntermediate,
            B::LeftRingDistal,
        ],
        [
            B::LeftLittleProximal,
            B::LeftLittleIntermediate,
            B::LeftLittleDistal,
        ],
    ];
    for (joints, i) in fingers.into_iter().zip([0.0f32, 1.0, 2.0, 3.0, 4.0]) {
        let thumb = i == 0.0;
        let step = if thumb {
            Vec3::new(0.018 * s, 0.0, 0.016)
        } else {
            Vec3::new(0.02 * s, 0.0, 0.0)
        };
        let from = if thumb {
            Vec3::new(0.565 * s, 1.15, 0.025)
        } else {
            Vec3::new(0.62 * s, 1.15, 0.045 - 0.018 * i)
        };
        let (mut parent, mut at) = (hand, from);
        for joint in joints {
            parent = b.bone(of(joint), parent, at.x, at.y, at.z);
            b.capsule((BODY, SKIN), parent, at, at + step, Vec3::splat(0.0095));
            at += step;
        }
    }

    let thigh = b.bone(of(B::LeftUpperLeg), hips, 0.07 * s, 0.74, 0.0);
    let shin = b.bone(of(B::LeftLowerLeg), thigh, 0.07 * s, 0.41, 0.0);
    let foot = b.bone(of(B::LeftFoot), shin, 0.07 * s, 0.08, 0.0);
    let toes = b.bone(of(B::LeftToes), foot, 0.07 * s, 0.03, 0.09);
    b.limb(CLOTH, thigh, shin, 0.06);
    b.limb(SKIN, shin, foot, 0.046);
    b.ball(
        (BODY, SHOES),
        foot,
        Vec3::new(0.07 * s, 0.05, 0.02),
        0.052,
        0.05,
        0.075,
    );
    b.ball(
        (BODY, SHOES),
        toes,
        Vec3::new(0.07 * s, 0.036, 0.09),
        0.05,
        0.036,
        0.055,
    );

    let eye = b.bone(of(B::LeftEye), head, EYE.x * s, EYE.y, 0.05);
    b.ball(
        (FACE, EYES),
        eye,
        EYE * Vec3::new(s, 1.0, 1.0),
        0.019,
        0.03,
        0.012,
    );
    b.ball(
        (FACE, SHINE),
        eye,
        Vec3::new(EYE.x * s + 0.006, EYE.y + 0.011, EYE.z + 0.009),
        0.006,
        0.008,
        0.005,
    );

    let mut joints = Vec::new();
    let (mut parent, mut at) = (head, Vec3::new(0.16 * s, 1.42, -0.04));
    for (i, radius) in [0.034f32, 0.032, 0.026, 0.018].into_iter().enumerate() {
        parent = b.node(
            &format!("Pigtail{}{i}", if left { "L" } else { "R" }),
            Some(parent),
            at,
        );
        let next = at + Vec3::new(0.012 * s, -0.065, 0.0);
        b.capsule((BODY, HAIR), parent, at, next, Vec3::splat(radius));
        at = next;
        joints.push(SpringJoint {
            node: parent,
            hit_radius: radius,
            stiffness: 0.8,
            gravity_power: 0.3,
            gravity_dir: Vec3::NEG_Y,
            drag: 0.3,
        });
    }
    b.model.springs.push(SpringChain {
        name: "Pigtail".to_owned(),
        joints,
        collider_groups: vec![0],
        open_end: true,
        center: None,
    });
}

/// Skin, materials, faces and what the hair does not pass through.
fn finish(mut model: Model, at: &[Vec3], head: NodeId, neck: NodeId) -> Model {
    let sphere = |node: NodeId, center: Vec3, radius: f32| Collider {
        node,
        offset: center - at[node],
        radius,
        tail: None,
    };
    model.collider_groups = vec![vec![
        sphere(head, Vec3::new(0.0, 1.37, 0.0), 0.12),
        sphere(neck, Vec3::new(0.0, 1.08, 0.0), 0.1),
    ]];
    model.skins.push(Skin {
        joints: (0..at.len()).collect(),
        inverse_binds: at.iter().map(|p| Mat4::from_translation(-*p)).collect(),
    });
    model.instances = vec![
        MeshInstance {
            node: 0,
            skin: Some(0),
            ..MeshInstance::default()
        },
        MeshInstance {
            node: 0,
            skin: Some(0),
            morph_names: FACES.iter().map(|f| f.0.to_owned()).collect(),
            morph_weights: vec![0.0; FACES.len()],
        },
    ];
    for (morph, face) in FACES.iter().enumerate() {
        let bind = MorphBind {
            instance: FACE,
            morph,
            weight: 1.0,
        };
        model
            .expressions
            .insert(face.0.to_owned(), vec![bind].into());
    }
    for mesh in model.primitives.iter_mut().filter(|p| p.instance == FACE) {
        for (_, eyes, lips, smile) in FACES {
            let mut morph = Morph::default();
            for (i, p) in (0u32..).zip(&mesh.positions) {
                let by = if mesh.material == MOUTH {
                    let from = *p - LIPS;
                    let corners = (from.x / 0.026).powi(2) * smile;
                    Vec3::new(
                        from.x * (lips.x - 1.0),
                        from.y * (lips.y - 1.0) + corners,
                        0.0,
                    )
                } else {
                    Vec3::new(0.0, (p.y - EYE.y) * (eyes - 1.0), 0.0)
                };
                if by != Vec3::ZERO {
                    morph.vertices.push(i);
                    morph.positions.push(by);
                    morph.normals.push(Vec3::ZERO);
                }
            }
            mesh.morphs.push(morph);
        }
    }
    model.materials = COLORS
        .iter()
        .map(|(name, color)| material(name, *color))
        .collect();
    model
}

fn material(name: &str, color: [f32; 3]) -> Material {
    let color = Vec3::from(color.map(|c| c.powf(2.2)));
    // Eyes and mouth are too small for an outline.
    let outlined = ["Skin", "Cloth", "Hair", "Shoes"].contains(&name);
    Material {
        name: name.to_owned(),
        base_color: color.extend(1.0),
        toon: Some(Toon {
            shade_color: color * Vec3::new(0.72, 0.62, 0.68),
            shading_shift: -0.05,
            shading_toony: 0.9,
            outline: if outlined {
                OutlineMode::World
            } else {
                OutlineMode::None
            },
            outline_width: if outlined { 0.002 } else { 0.0 },
            outline_color: color * 0.25,
            ..Toon::default()
        }),
        ..Material::default()
    }
}
