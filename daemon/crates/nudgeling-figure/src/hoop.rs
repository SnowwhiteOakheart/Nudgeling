//! Skirts keep the shape of a bell around the hips, as if there was a hoop in
//! them: that part of the cloth moves with the hips and not with the bones of
//! the skirt. On a figure that lies it would stand up like a big belly, or go
//! through the floor. [`loosen`] gives the cloth there bones of its own, and
//! [`Hoop`] presses it against the body with them.
//!
//! Lengths are shares of the body height.

use std::collections::BTreeMap;

use glam::{Affine3A, Mat4, Vec3, Vec4};

use crate::bones::HumanBone as B;
use crate::model::{Model, Node, NodeId, Primitive, Trs};
use crate::skeleton::Skeleton;

/// Name of the bones made here.
const HOOP: &str = "Skirt hoop";
/// What such cloth moves with.
const TRUNK: [B; 2] = [B::Hips, B::Spine];
/// The body and a little air: half its width, and how far it goes to the
/// front and to the back.
const HALF: f32 = 0.1;
const FRONT: f32 = 0.075;
const BACK: f32 = 0.07;
/// The bell is measured so far above and below the hips.
const BAND: f32 = 0.03;
/// The head bone sits this far up the body.
const HEAD_SHARE: f32 = 0.88;

/// The body in the bell, around the hips at rest.
#[derive(Debug, Clone, Copy)]
struct Bell {
    hips: Vec3,
    height: f32,
    /// So far goes the cloth: to a side, to the front, to the back.
    half: f32,
    front: f32,
    back: f32,
}

impl Bell {
    fn measure(model: &Model, globals: &[Affine3A]) -> Option<Self> {
        let hips = Vec3::from(globals[model.bone(B::Hips)?].translation);
        let height = globals[model.bone(B::Head)?].translation.y / HEAD_SHARE;
        let mut bell = Self {
            hips,
            height,
            half: HALF * height,
            front: FRONT * height,
            back: BACK * height,
        };
        for corner in cloth(model, globals) {
            let way = corner.at - hips;
            if way.y.abs() < BAND * height {
                bell.half = bell.half.max(way.x.abs());
                bell.front = bell.front.max(way.z);
                bell.back = bell.back.max(-way.z);
            }
        }
        Some(bell)
    }

    /// Presses `at` against the body: its sides, and front and back.
    fn press(&self, at: Vec3, sides: f32, depth: f32) -> Vec3 {
        let thin = self.pressed(sides, depth);
        thin.transform_point3(at)
    }

    /// The place on the bell that is outside of `at`.
    fn outside(&self, at: Vec3) -> Vec3 {
        let way = at - self.hips;
        let depth = if way.z > 0.0 { self.front } else { self.back };
        let share = (way.x / self.half).hypot(way.z / depth);
        if share < 0.3 {
            return at;
        }
        self.hips + way * Vec3::new(1.0 / share, 1.0, 1.0 / share).max(Vec3::ONE)
    }

    fn pressed(&self, sides: f32, depth: f32) -> Affine3A {
        let (front, back) = (FRONT * self.height, BACK * self.height);
        let thin = (front + back) / (self.front + self.back);
        let shift = front - self.front * thin;
        let scale = Vec3::new(
            1.0 + (HALF * self.height / self.half - 1.0) * sides,
            1.0,
            1.0 + (thin - 1.0) * depth,
        );
        Affine3A::from_translation(self.hips + Vec3::Z * shift * depth)
            * Affine3A::from_scale(scale)
            * Affine3A::from_translation(-self.hips)
    }

    /// How much of the press brings the cloth from `at` to the body and not
    /// into it.
    fn share(&self, at: Vec3) -> f32 {
        let around = |at: Vec3| {
            let way = (at - self.hips) / self.height;
            let depth = if way.z > 0.0 { FRONT } else { BACK };
            (way.x / HALF).hypot(way.z / depth)
        };
        let (now, then) = (around(at), around(self.press(at, 1.0, 1.0)));
        if now <= 1.0 || now - then < 0.01 {
            return 0.0;
        }
        ((now - 1.0) / (now - then)).min(1.0)
    }
}

/// A corner of cloth that moves with the trunk or the skirt.
struct Corner {
    primitive: usize,
    index: usize,
    at: Vec3,
}

/// Where the chains of a skirt begin that hangs from hips and thighs.
fn tops(model: &Model) -> Vec<NodeId> {
    let hips = model.bone(B::Hips);
    let others = [B::Spine, B::LeftLowerLeg, B::RightLowerLeg].map(|bone| model.bone(bone));
    // Often from the thighs, and with a bone that does not move in between.
    let hangs_from_hips = |node: NodeId| {
        let above = std::iter::successors(model.nodes[node].parent, |n| model.nodes[*n].parent);
        let mut ends = above.map(Some).filter(|n| *n == hips || others.contains(n));
        ends.next().is_some_and(|end| end == hips)
    };
    let firsts = model.springs.iter().filter_map(|c| c.joints.first());
    let mut tops: Vec<NodeId> = firsts
        .map(|joint| joint.node)
        .filter(|node| {
            let name = model.nodes[*node].name.to_lowercase();
            name.contains("skirt") && hangs_from_hips(*node)
        })
        .collect();
    tops.sort_unstable();
    tops.dedup();
    tops
}

/// Everything around the hips but skin and hair.
fn cloth(model: &Model, globals: &[Affine3A]) -> Vec<Corner> {
    let tops = tops(model);
    let trunk = TRUNK.map(|bone| model.bone(bone));
    let is_near = |node: NodeId| {
        let parent = model.nodes[node].parent;
        trunk.contains(&Some(node))
            || model.nodes[node].name == HOOP
            || tops.contains(&node)
            || parent.is_some_and(|parent| tops.contains(&parent))
    };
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
        let Some(place) = to_model(model, globals, skin) else {
            continue;
        };
        let joints = &model.skins[skin].joints;
        let all = primitive.joints.iter().zip(&primitive.weights);
        for (corner, (slots, weights)) in all.enumerate() {
            let near: f32 = (slots.iter().zip(weights.to_array()))
                .filter(|(slot, _)| joints.get(usize::from(**slot)).is_some_and(|j| is_near(*j)))
                .map(|(_, weight)| weight)
                .sum();
            if let Some(at) = primitive.positions.get(corner).filter(|_| near > 0.5) {
                corners.push(Corner {
                    primitive: index,
                    index: corner,
                    at: place.transform_point3(*at),
                });
            }
        }
    }
    corners
}

/// From the space of a skinned mesh to that of the model, at rest.
fn to_model(model: &Model, globals: &[Affine3A], skin: usize) -> Option<Mat4> {
    let hips = model.bone(B::Hips)?;
    let skin = &model.skins[skin];
    let slot = skin.joints.iter().position(|j| *j == hips)?;
    Some(Mat4::from(globals[hips]) * *skin.inverse_binds.get(slot)?)
}

/// Gives the cloth around the hips bones of its own. As long as nobody moves
/// them, everything looks as before.
pub(crate) fn loosen(model: &mut Model) {
    if tops(model).is_empty() {
        return;
    }
    let globals = model.rest_globals();
    let Some(bell) = Bell::measure(model, &globals) else {
        return;
    };
    let trunk = TRUNK.map(|bone| model.bone(bone));
    let bones: Vec<(NodeId, NodeId)> = (trunk.into_iter().flatten())
        .map(|parent| {
            model.nodes.push(Node {
                name: HOOP.to_owned(),
                parent: Some(parent),
                rest: Trs::default(),
            });
            (parent, model.nodes.len() - 1)
        })
        .collect();
    // For every skin the slots of the old bones and of those instead of them.
    let mut slots: BTreeMap<usize, Vec<(u16, u16)>> = BTreeMap::new();
    for corner in cloth(model, &globals) {
        let share = bell.share(corner.at);
        let Some(skin) = model.instances[model.primitives[corner.primitive].instance].skin else {
            continue;
        };
        if share < 0.01 {
            continue;
        }
        let instead = slots.entry(skin).or_insert_with(|| {
            let skin = &mut model.skins[skin];
            let added = bones.iter().filter_map(|(old, new)| {
                let slot = skin.joints.iter().position(|j| j == old)?;
                let bind = *skin.inverse_binds.get(slot)?;
                skin.joints.push(*new);
                skin.inverse_binds.push(bind);
                let last = u16::try_from(skin.joints.len() - 1).ok()?;
                Some((u16::try_from(slot).ok()?, last))
            });
            added.collect()
        });
        let primitive = &mut model.primitives[corner.primitive];
        let slots = &mut primitive.joints[corner.index];
        let weights = &mut primitive.weights[corner.index];
        (*slots, *weights) = shared(*slots, *weights, instead, share);
    }
}

/// `share` of what the old bones move is moved by the new ones. The four
/// strongest stay.
fn shared(slots: [u16; 4], weights: Vec4, instead: &[(u16, u16)], share: f32) -> ([u16; 4], Vec4) {
    let mut all: Vec<(u16, f32)> = Vec::with_capacity(8);
    for (slot, weight) in slots.into_iter().zip(weights.to_array()) {
        match instead.iter().find(|(old, _)| *old == slot) {
            Some((_, new)) if weight > 0.0 => {
                all.push((slot, weight * (1.0 - share)));
                all.push((*new, weight * share));
            }
            _ => all.push((slot, weight)),
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(4);
    let sum: f32 = all.iter().map(|(_, w)| w).sum();
    let weight = |i: usize| all[i].1 / sum.max(1e-6);
    (
        [all[0].0, all[1].0, all[2].0, all[3].0],
        Vec4::new(weight(0), weight(1), weight(2), weight(3)),
    )
}

/// The bones of [`loosen`] in a figure that moves.
#[derive(Debug, Clone)]
pub(crate) struct Hoop {
    bell: Bell,
    bones: Vec<NodeId>,
    tops: Vec<NodeId>,
    /// Primitives of the cloth that hangs on them.
    cloth: Vec<usize>,
    /// How far the cloth is outside of the bones in it.
    pub(crate) slack: f32,
    hips: NodeId,
}

impl Hoop {
    /// Whether the skirt is there in the look it has on. `hidden`: per
    /// primitive.
    pub(crate) fn is_worn(&self, hidden: &[bool]) -> bool {
        let is_hidden = |place: &usize| hidden.get(*place).copied().unwrap_or_default();
        !self.cloth.iter().all(is_hidden)
    }

    /// `None` without a skirt.
    pub(crate) fn new(model: &Model, skeleton: &Skeleton) -> Option<Self> {
        let names = model.nodes.iter().enumerate();
        let bones: Vec<NodeId> = names
            .filter(|(_, node)| node.name == HOOP && node.parent.is_some())
            .map(|(id, _)| id)
            .collect();
        (!bones.is_empty()).then_some(())?;
        let bell = Bell::measure(model, &model.rest_globals())?;
        let tops = tops(model);
        let slack = tops.iter().map(|top| {
            let at = skeleton.rest_at(*top);
            bell.outside(at).distance(at)
        });
        let hangs = |primitive: &Primitive| {
            let skin = model.instances[primitive.instance].skin;
            let joints = skin.map_or(&[][..], |skin| &model.skins[skin].joints);
            let mut all = primitive.joints.iter().zip(&primitive.weights);
            all.any(|(slots, weights)| {
                let mut slots = slots.iter().zip(weights.to_array());
                slots.any(|(slot, weight)| {
                    let node = joints.get(usize::from(*slot));
                    weight > 0.5 && node.is_some_and(|node| tops.contains(node))
                })
            })
        };
        let all = model.primitives.iter().enumerate();
        let cloth = all.filter(|(_, p)| hangs(p)).map(|(place, _)| place);
        Some(Self {
            cloth: cloth.collect(),
            slack: slack.fold(0.05 * bell.height, f32::min),
            bell,
            bones,
            tops,
            hips: skeleton.bone(B::Hips)?,
        })
    }

    /// Presses the cloth against the body, `0.0..=1.0`: its sides, and front
    /// and back. Before the springs, as the skirt hangs from there.
    pub(crate) fn press(&self, skeleton: &mut Skeleton, (sides, depth): (f32, f32)) {
        if sides <= 0.0 && depth <= 0.0 {
            return;
        }
        let pressed = self.bell.pressed(sides, depth);
        let at_rest =
            |s: &Skeleton, node: NodeId| s.globals[node] * s.rest_globals[node].inverse() * pressed;
        // Front and back the panels sink onto the legs by themselves; moved
        // as well they would end up inside of them.
        let narrowed = self.bell.pressed(sides, 0.0);
        for &top in &self.tops {
            let at = skeleton.rest_at(top);
            // The cloth is farther out than the bone in it.
            let cloth = self.bell.outside(at);
            let way = narrowed.transform_point3(cloth) - cloth;
            let turn = skeleton.turn(self.hips) * skeleton.rest_turns[self.hips].inverse();
            skeleton.move_to(top, skeleton.at(top) + turn * way);
        }
        for &bone in &self.bones {
            // Nothing is below these. At rest they are where their parents are.
            if let Some(parent) = skeleton.parent(bone) {
                skeleton.globals[bone] = at_rest(skeleton, parent) * skeleton.rest_globals[parent];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(name: &str) -> Model {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../avatars");
        crate::load_file(&folder.join(name)).expect("bundled figure")
    }

    #[test]
    fn presses_the_bell_of_a_skirt_against_the_body() {
        let model = figure("snowwhite_oakheart.vrm");
        let mut skeleton = Skeleton::new(&model);
        let hoop = Hoop::new(&model, &skeleton).expect("a skirt");
        let height = hoop.bell.height;
        assert!(hoop.bell.front > 0.09 * height, "{:?}", hoop.bell);
        let before = skeleton.globals.clone();
        hoop.press(&mut skeleton, (0.0, 0.0));
        assert_eq!(skeleton.globals, before, "standing nothing changes");
        hoop.press(&mut skeleton, (1.0, 1.0));
        let front = hoop.bell.hips + Vec3::Z * hoop.bell.front;
        let front = hoop.bell.pressed(1.0, 1.0).transform_point3(front) - hoop.bell.hips;
        assert!(front.z < 0.08 * height, "the belt lies flat: {front}");
        for &top in &hoop.tops {
            let way = skeleton.at(top) - hoop.bell.hips;
            assert!(way.x.abs() < 0.105 * height, "{way}");
        }
        for primitive in &model.primitives {
            for weights in &primitive.weights {
                assert!((weights.element_sum() - 1.0).abs() < 0.02);
            }
        }
    }

    #[test]
    fn trousers_have_no_hoop() {
        let model = figure("leo_winter.vrm");
        assert!(Hoop::new(&model, &Skeleton::new(&model)).is_none());
    }
}
