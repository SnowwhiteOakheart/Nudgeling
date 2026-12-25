//! Wide sleeves that hang and swing. Most files fix the cloth to the forearm
//! like a pipe. [`loosen`] gives such sleeves a ring of bones along the arm,
//! which [`crate::springs`] then moves like hair and skirts. Tight sleeves and
//! those that have bones of their own stay as they are.
//!
//! Lengths are shares of the forearm.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use glam::{Affine3A, Mat4, Vec3, Vec4};

use crate::bones::HumanBone as B;
use crate::ease::smoothstep;
use crate::model::{Collider, Model, Node, NodeId, SpringChain, SpringJoint, Trs};

/// Name of the spring chains made here.
pub(crate) const SLEEVE: &str = "Loose sleeve";

/// Bones around the arm.
const ROUND: usize = 8;
/// Cloth this far from the arm's axis is loose; closer than the first it is
/// not.
const LOOSE: (f32, f32) = (0.2, 0.3);
/// A sleeve is wide if it gets this far away from the axis ...
const WIDE: f32 = 0.42;
/// ... and is loose on so many sides of the arm.
const SIDES: usize = 6;
/// The part of the sleeve that moves, from the cuff.
const LENGTH: f32 = 0.75;
/// Looks for sleeves from here to there; the wrist is at 1.
const CUFF: (f32, f32) = (0.5, 1.8);
/// How thick arm and hand are, with some air.
const ARM_RADIUS: f32 = 0.17;
const HIT_RADIUS: f32 = 0.02;
const STIFFNESS: f32 = 0.45;
const GRAVITY: f32 = 0.4;
const DRAG: f32 = 0.3;
/// So far above the floor stays the cloth of an arm that stands on it, in
/// lengths of a bone: the hand can be seen.
const CLEAR: f32 = 0.8;

/// The forearm at rest.
struct Arm {
    lower: NodeId,
    hand: NodeId,
    elbow: Vec3,
    along: Vec3,
    /// Two directions around it.
    round: [Vec3; 2],
    length: f32,
}

/// Where cloth lies around the arm.
#[derive(Clone, Copy)]
struct Spot {
    along: f32,
    /// 0..1 around the arm.
    round: f32,
    away: f32,
}

impl Arm {
    fn new(model: &Model, globals: &[Affine3A], lower: B, hand: B) -> Option<Self> {
        let (lower, hand) = (model.bone(lower)?, model.bone(hand)?);
        let elbow = Vec3::from(globals[lower].translation);
        let way = Vec3::from(globals[hand].translation) - elbow;
        let along = way.try_normalize()?;
        let round = along.any_orthonormal_pair();
        Some(Self {
            lower,
            hand,
            elbow,
            along,
            round: [round.0, round.1],
            length: way.length(),
        })
    }

    fn spot(&self, at: Vec3) -> Spot {
        let way = (at - self.elbow) / self.length;
        let (x, y) = (way.dot(self.round[0]), way.dot(self.round[1]));
        Spot {
            along: way.dot(self.along),
            round: (y.atan2(x) / TAU).rem_euclid(1.0),
            away: x.hypot(y),
        }
    }

    fn at(&self, spot: Spot) -> Vec3 {
        let (sin, cos) = (spot.round * TAU).sin_cos();
        let away = (self.round[0] * cos + self.round[1] * sin) * spot.away;
        self.elbow + (self.along * spot.along + away) * self.length
    }
}

/// How far apart two places around the arm are.
fn apart(a: f32, b: f32) -> f32 {
    let way = (a - b).abs();
    way.min(1.0 - way)
}

/// A corner of a surface that moves with the forearm or the hand.
struct Corner {
    primitive: usize,
    index: usize,
    spot: Spot,
}

/// Lets the wide sleeves of the figure swing.
pub(crate) fn loosen(model: &mut Model) {
    let globals = model.rest_globals();
    for [lower, hand] in [
        [B::LeftLowerArm, B::LeftHand],
        [B::RightLowerArm, B::RightHand],
    ] {
        if let Some(arm) = Arm::new(model, &globals, lower, hand)
            && !has_own_bones(model, arm.lower)
        {
            loosen_one(model, &globals, &arm);
        }
    }
}

fn is_within(model: &Model, mut node: NodeId, top: NodeId) -> bool {
    loop {
        if node == top {
            return true;
        }
        match model.nodes[node].parent {
            Some(parent) => node = parent,
            None => return false,
        }
    }
}

fn has_own_bones(model: &Model, lower: NodeId) -> bool {
    let firsts = model.springs.iter().filter_map(|c| c.joints.first());
    firsts.into_iter().any(|j| is_within(model, j.node, lower))
}

/// From the space of a skinned mesh to that of the model, at rest.
fn to_model(model: &Model, globals: &[Affine3A], skin: usize, lower: NodeId) -> Option<Mat4> {
    let skin = &model.skins[skin];
    let slot = skin.joints.iter().position(|j| *j == lower)?;
    Some(Mat4::from(globals[lower]) * *skin.inverse_binds.get(slot)?)
}

/// Everything around the forearm but skin and hair.
fn cloth(model: &Model, globals: &[Affine3A], arm: &Arm) -> Vec<Corner> {
    let within: Vec<bool> = (0..model.nodes.len())
        .map(|node| is_within(model, node, arm.lower))
        .collect();
    let mut corners = Vec::new();
    for (index, primitive) in model.primitives.iter().enumerate() {
        let name = &model.materials[primitive.material].name;
        let words = crate::wardrobe::words(name);
        if words.iter().any(|w| w == "skin" || w == "hair") {
            continue;
        }
        let Some(skin) = model.instances[primitive.instance].skin else {
            continue;
        };
        let Some(place) = to_model(model, globals, skin, arm.lower) else {
            continue;
        };
        let joints = &model.skins[skin].joints;
        let all = primitive.joints.iter().zip(&primitive.weights);
        for (corner, (slots, weights)) in all.enumerate() {
            let on_arm = |slot: &u16| joints.get(usize::from(*slot)).is_some_and(|j| within[*j]);
            let share: f32 = slots
                .iter()
                .zip(weights.to_array())
                .filter(|(slot, _)| on_arm(slot))
                .map(|(_, weight)| weight)
                .sum();
            let Some(at) = primitive.positions.get(corner).filter(|_| share > 0.5) else {
                continue;
            };
            corners.push(Corner {
                primitive: index,
                index: corner,
                spot: arm.spot(place.transform_point3(*at)),
            });
        }
    }
    corners
}

#[allow(clippy::cast_precision_loss)]
fn side(index: usize) -> f32 {
    index as f32 / ROUND as f32
}

fn loosen_one(model: &mut Model, globals: &[Affine3A], arm: &Arm) {
    let corners = cloth(model, globals, arm);
    let loose: Vec<Spot> = corners
        .iter()
        .map(|c| c.spot)
        .filter(|s| (CUFF.0..CUFF.1).contains(&s.along) && s.away > LOOSE.1)
        .collect();
    let half = side(1) * 0.5;
    let near = |s: &&Spot, round: f32| apart(s.round, round) <= half;
    let sides = (0..ROUND).filter(|i| loose.iter().any(|s| near(&s, side(*i))));
    if sides.count() < SIDES || !loose.iter().any(|s| s.away > WIDE) {
        return;
    }
    let end = loose.iter().map(|s| s.along).fold(0.0, f32::max);
    let start = (end - LENGTH).max(0.15);

    // The bones lie on the cloth.
    let away = |round: f32, along: f32| {
        let here = corners
            .iter()
            .map(|c| c.spot)
            .filter(|s| apart(s.round, round) <= half && (s.along - along).abs() < LENGTH / 4.0);
        here.map(|s| s.away).fold(LOOSE.1, f32::max)
    };
    let group = model.collider_groups.len();
    model.collider_groups.push(colliders(globals, arm));
    let mut bones = Vec::new();
    for index in 0..ROUND {
        let round = side(index);
        let steps = [start, f32::midpoint(start, end), end];
        let places = steps.map(|along| {
            arm.at(Spot {
                along,
                round,
                away: away(round, along),
            })
        });
        bones.push(add_chain(model, globals, arm, places, group));
    }

    // Every skin gets the new bones after its own.
    let mut slots: BTreeMap<usize, usize> = BTreeMap::new();
    for corner in &corners {
        let primitive = &model.primitives[corner.primitive];
        let Some(skin) = model.instances[primitive.instance].skin else {
            continue;
        };
        let first = if let Some(first) = slots.get(&skin) {
            *first
        } else {
            let Some(place) = to_model(model, globals, skin, arm.lower) else {
                continue;
            };
            let first = model.skins[skin].joints.len();
            for (node, at) in bones.iter().flatten() {
                model.skins[skin].joints.push(*node);
                let bind = Mat4::from(at.inverse()) * place;
                model.skins[skin].inverse_binds.push(bind);
            }
            slots.insert(skin, first);
            first
        };
        let shares = shares(corner.spot, start, end);
        let primitive = &mut model.primitives[corner.primitive];
        let slots = &mut primitive.joints[corner.index];
        let weights = &mut primitive.weights[corner.index];
        (*slots, *weights) = mixed(*slots, *weights, first, &shares);
    }
}

/// Cloth that would go through the `floor` spreads out around the hand on it.
/// `from`: where its bone begins, `length`: how long that is.
pub(crate) fn above_floor(end: Vec3, from: Vec3, floor: f32, length: f32, straight: Vec3) -> Vec3 {
    // Only an arm that stands on the floor pushes the cloth up over its wrist.
    let lowest = floor + CLEAR * length * (-straight.y).clamp(0.0, 1.0);
    if end.y >= lowest {
        return end;
    }
    let down = (from.y - lowest).clamp(0.0, length);
    let wide = (length * length - down * down).max(0.0).sqrt();
    let out = (end - from).with_y(0.0);
    let out = out.try_normalize().unwrap_or(Vec3::X);
    (from + out * wide).with_y(from.y - down)
}

/// Arm and hand, which the cloth does not go through.
fn colliders(globals: &[Affine3A], arm: &Arm) -> Vec<Collider> {
    let capsule = |node: NodeId, from: f32, to: f32| {
        let local = |along: f32| {
            let at = arm.elbow + arm.along * along * arm.length;
            globals[node].inverse().transform_point3(at)
        };
        Collider {
            node,
            offset: local(from),
            radius: ARM_RADIUS * arm.length,
            tail: Some(local(to)),
        }
    };
    vec![capsule(arm.lower, 0.0, 1.0), capsule(arm.hand, 1.0, 1.5)]
}

/// Three nodes in a row; the last one is only the end. Returns the first two
/// with their place.
fn add_chain(
    model: &mut Model,
    globals: &[Affine3A],
    arm: &Arm,
    places: [Vec3; 3],
    group: usize,
) -> [(NodeId, Affine3A); 2] {
    let turn = globals[arm.lower].to_scale_rotation_translation().1;
    let (mut parent, mut before) = (arm.lower, globals[arm.lower]);
    let nodes = places.map(|place| {
        let at = Affine3A::from_rotation_translation(turn, place);
        let (scale, rotation, translation) =
            (before.inverse() * at).to_scale_rotation_translation();
        let node = model.nodes.len();
        model.nodes.push(Node {
            name: SLEEVE.to_owned(),
            parent: Some(parent),
            rest: Trs {
                translation,
                rotation,
                scale,
            },
        });
        (parent, before) = (node, at);
        (node, at)
    });
    let joints = nodes.map(|(node, _)| SpringJoint {
        node,
        hit_radius: HIT_RADIUS * arm.length,
        stiffness: STIFFNESS,
        gravity_power: GRAVITY,
        gravity_dir: Vec3::NEG_Y,
        drag: DRAG,
    });
    model.springs.push(SpringChain {
        name: SLEEVE.to_owned(),
        joints: joints.into(),
        collider_groups: vec![group],
        open_end: false,
        center: None,
    });
    [nodes[0], nodes[1]]
}

/// How much which of the new bones moves the cloth here.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn shares(spot: Spot, start: f32, end: f32) -> [(usize, f32); 4] {
    let along = (spot.along - start) / (end - start);
    let all = smoothstep(0.0, 0.3, along) * smoothstep(LOOSE.0, LOOSE.1, spot.away);
    let second = smoothstep(0.35, 0.75, along);
    let round = spot.round * ROUND as f32;
    let (one, between) = (round as usize % ROUND, round.fract());
    let other = (one + 1) % ROUND;
    [
        (one * 2, all * (1.0 - between) * (1.0 - second)),
        (other * 2, all * between * (1.0 - second)),
        (one * 2 + 1, all * (1.0 - between) * second),
        (other * 2 + 1, all * between * second),
    ]
}

/// The old bones give way to the new ones, whose slots begin at `first`. The
/// four strongest stay.
fn mixed(
    slots: [u16; 4],
    weights: Vec4,
    first: usize,
    shares: &[(usize, f32); 4],
) -> ([u16; 4], Vec4) {
    let new: f32 = shares.iter().map(|(_, share)| share).sum();
    if new < 0.001 {
        return (slots, weights);
    }
    let sum = weights.element_sum().max(1e-6);
    let old = slots.into_iter().zip(weights.to_array());
    let mut all: Vec<(u16, f32)> = old.map(|(s, w)| (s, w / sum * (1.0 - new))).collect();
    all.extend(shares.iter().filter_map(|(bone, share)| {
        let slot = u16::try_from(first + bone).ok()?;
        Some((slot, *share))
    }));
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(4);
    let kept: f32 = all.iter().map(|(_, w)| w).sum();
    let slot = |i: usize| all[i].0;
    let weight = |i: usize| all[i].1 / kept.max(1e-6);
    (
        [slot(0), slot(1), slot(2), slot(3)],
        Vec4::new(weight(0), weight(1), weight(2), weight(3)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::Skeleton;
    use crate::springs::{Springs, Whirl};

    fn figure(name: &str) -> Model {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../avatars");
        crate::load_file(&folder.join(name)).expect("bundled figure")
    }

    fn sleeves(model: &Model) -> Vec<&SpringChain> {
        model.springs.iter().filter(|c| c.name == SLEEVE).collect()
    }

    #[test]
    fn only_wide_sleeves_get_bones() {
        for (name, count) in [
            ("snowwhite_oakheart.vrm", 2 * ROUND),
            ("lyra_sternenhain.vrm", 2 * ROUND),
            ("leo_winter.vrm", 0),
            ("nia_quill.vrm", 0),
            // It has its own.
            ("finn_flinkfuss.vrm", 0),
        ] {
            let model = figure(name);
            assert_eq!(sleeves(&model).len(), count, "{name}");
            for primitive in &model.primitives {
                let Some(skin) = model.instances[primitive.instance].skin else {
                    continue;
                };
                let skin = &model.skins[skin];
                assert_eq!(skin.joints.len(), skin.inverse_binds.len());
                for (slots, weights) in primitive.joints.iter().zip(&primitive.weights) {
                    assert!(slots.iter().all(|s| usize::from(*s) < skin.joints.len()));
                    assert!((weights.element_sum() - 1.0).abs() < 0.02, "{name}");
                }
            }
        }
    }

    #[test]
    fn cloth_lies_around_a_hand_on_the_floor() {
        let from = Vec3::new(0.0, 0.1, 0.0);
        let end = above_floor(Vec3::new(0.02, 0.0, 0.0), from, 0.0, 0.1, Vec3::NEG_Y);
        assert!(end.y > 0.05 && end.x > 0.07, "{end}");
        assert!((end.distance(from) - 0.1).abs() < 1e-4);
        let high = Vec3::new(0.02, 0.9, 0.0);
        let from = Vec3::Y;
        assert_eq!(above_floor(high, from, 0.0, 0.1, Vec3::NEG_Y), high);
    }

    #[test]
    fn a_sleeve_hangs_down_from_a_stretched_arm() {
        let model = figure("snowwhite_oakheart.vrm");
        let mut skeleton = Skeleton::new(&model);
        let mut springs = Springs::new(&model, &skeleton);
        let ends: Vec<NodeId> = sleeves(&model).iter().map(|c| c.joints[2].node).collect();
        let root = Affine3A::IDENTITY;
        // The arms are stretched to the sides at rest.
        let mut wait = |skeleton: &mut Skeleton, root: Affine3A| {
            for _ in 0..180 {
                skeleton.reset();
                skeleton.update();
                springs.update(skeleton, &root, &root, Whirl::default(), 1.0 / 60.0);
            }
        };
        wait(&mut skeleton, root);
        let sinks: Vec<f32> = ends
            .iter()
            .map(|n| skeleton.rest_at(*n).y - skeleton.at(*n).y)
            .collect();
        assert!(sinks.iter().all(|s| (-0.005..0.2).contains(s)), "{sinks:?}");
        assert!(sinks.iter().any(|s| *s > 0.03), "{sinks:?}");
    }
}
