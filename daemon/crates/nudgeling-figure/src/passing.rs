//! Soft ways from one pose to another. Most poses ease in and out by
//! themselves; this catches what does not: a gesture that is broken off, a
//! hand that lets go, a body that begins to fall.

use glam::{Affine3A, Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::smoothstep;
use crate::model::NodeId;
use crate::skeleton::Skeleton;

/// Seconds until nothing of the old pose is left.
const PASSES_S: f32 = 0.3;
/// What the user sees jump. The bones turn abruptly now and then without
/// anything being elsewhere, so their turns say nothing.
const SEEN: [B; 12] = [
    B::Hips,
    B::Head,
    B::LeftLowerArm,
    B::RightLowerArm,
    B::LeftHand,
    B::RightHand,
    B::LeftMiddleDistal,
    B::RightMiddleDistal,
    B::LeftLowerLeg,
    B::RightLowerLeg,
    B::LeftFoot,
    B::RightFoot,
];
/// It jumps if in one frame it goes this much farther than in the one before
/// (body heights, and body heights per second for long frames).
const JUMPS: (f32, f32) = (0.015, 1.2);
/// The same for a body that whirls or is limp, which is abrupt by itself.
const WILD_JUMPS: (f32, f32) = (0.035, 3.0);

/// How the body moves without this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manner {
    Calm,
    /// Turns over: a flip, a cartwheel.
    Wild,
    /// Falls or hangs.
    Limp,
}

/// A bone of the body as shown last, and what is added to its turn as long as
/// it passes over.
#[derive(Debug, Clone)]
struct Limb {
    node: NodeId,
    wanted: Quat,
    shown: Quat,
    from: Quat,
}

/// A place on the body: where it is and its way in a second.
#[derive(Debug, Clone)]
struct Mark {
    node: NodeId,
    in_model: (Vec3, Vec3),
    in_world: (Vec3, Vec3),
}

/// Remembers the pose of the frame before.
#[derive(Debug, Clone)]
pub(crate) struct Passing {
    limbs: Vec<Limb>,
    marks: Vec<Mark>,
    hips: Option<NodeId>,
    height: f32,
    hips_shown: Vec3,
    hips_from: Vec3,
    root: Affine3A,
    manner: Manner,
    /// There is a frame before.
    is_known: bool,
    /// Seconds since the last jump.
    age: f32,
}

impl Passing {
    pub(crate) fn new(skeleton: &Skeleton, height: f32) -> Self {
        let nodes = B::ALL.iter().filter_map(|b| skeleton.bone(*b));
        let marks = SEEN.iter().filter_map(|b| skeleton.bone(*b));
        Self {
            limbs: nodes
                .map(|node| Limb {
                    node,
                    wanted: Quat::IDENTITY,
                    shown: Quat::IDENTITY,
                    from: Quat::IDENTITY,
                })
                .collect(),
            marks: marks
                .map(|node| Mark {
                    node,
                    in_model: Default::default(),
                    in_world: Default::default(),
                })
                .collect(),
            hips: skeleton.bone(B::Hips),
            height,
            hips_shown: Vec3::ZERO,
            hips_from: Vec3::ZERO,
            root: Affine3A::IDENTITY,
            manner: Manner::Calm,
            is_known: false,
            age: PASSES_S,
        }
    }

    /// Forgets the frame before: the next pose is taken as it is.
    pub(crate) fn forget(&mut self) {
        self.is_known = false;
        self.age = PASSES_S;
    }

    /// Softens the pose if it jumps. `root`: from model space to the world.
    pub(crate) fn apply(
        &mut self,
        skeleton: &mut Skeleton,
        root: &Affine3A,
        manner: Manner,
        delta: f32,
    ) {
        let Some(hips) = self.hips else { return };
        let place = skeleton.locals[hips].translation;
        for limb in &mut self.limbs {
            limb.wanted = skeleton.locals[limb.node].rotation;
        }
        self.age += delta;
        self.blend(skeleton, hips, place);
        // Where the feet of a limp body would be jumps now and then, but the
        // body itself does not.
        let was_limp = self.manner == Manner::Limp;
        let is_loose = manner == Manner::Limp || was_limp;
        let falls = manner == Manner::Limp && !was_limp;
        let seen_from = is_loose.then_some(root);
        if self.is_known && delta > 0.0 && (falls || self.jumps(skeleton, seen_from, manner, delta))
        {
            let moved = if is_loose {
                root.inverse() * self.root
            } else {
                Affine3A::IDENTITY
            };
            self.begin(skeleton, hips, place, &moved);
            self.age = delta;
            self.blend(skeleton, hips, place);
        }
        for limb in &mut self.limbs {
            limb.shown = skeleton.locals[limb.node].rotation;
        }
        self.hips_shown = skeleton.locals[hips].translation;
        for mark in &mut self.marks {
            let at = skeleton.at(mark.node);
            let there = root.transform_point3(at);
            for (last, now) in [(&mut mark.in_model, at), (&mut mark.in_world, there)] {
                if delta > 0.0 {
                    last.1 = (now - last.0) / delta;
                }
                last.0 = now;
            }
        }
        self.root = *root;
        self.manner = manner;
        self.is_known = true;
    }

    /// From here on it passes over from what was shown last. `moved`: from the
    /// model space of then to that of now.
    fn begin(&mut self, skeleton: &Skeleton, hips: NodeId, place: Vec3, moved: &Affine3A) {
        // The hips hang on other nodes in some files.
        let above = skeleton.parent(hips).map(|p| skeleton.globals[p]);
        let above = above.unwrap_or(Affine3A::IDENTITY);
        let moved = above.inverse() * *moved * above;
        let turned = Quat::from_mat3a(&moved.matrix3).normalize();
        for limb in &mut self.limbs {
            let shown = if limb.node == hips {
                turned * limb.shown
            } else {
                limb.shown
            };
            limb.from = shown * limb.wanted.inverse();
        }
        self.hips_from = moved.transform_point3(self.hips_shown) - place;
    }

    /// What is left of the old pose on top of the wanted one.
    fn blend(&self, skeleton: &mut Skeleton, hips: NodeId, place: Vec3) {
        let left = 1.0 - smoothstep(0.0, PASSES_S, self.age);
        if left <= 0.0 {
            return;
        }
        for limb in &self.limbs {
            let turn = Quat::IDENTITY.slerp(limb.from, left) * limb.wanted;
            skeleton.locals[limb.node].rotation = turn.normalize();
        }
        skeleton.locals[hips].translation = place + self.hips_from * left;
        skeleton.update();
    }

    /// `seen_from`: to the world, if it counts how it moves there.
    fn jumps(
        &self,
        skeleton: &Skeleton,
        seen_from: Option<&Affine3A>,
        manner: Manner,
        delta: f32,
    ) -> bool {
        // What it was in counts too: it comes out of it with a swing.
        let is_calm = manner == Manner::Calm && self.manner == Manner::Calm;
        let (least, per_s) = if is_calm { JUMPS } else { WILD_JUMPS };
        let most = (least + per_s * delta) * self.height;
        self.marks.iter().any(|mark| {
            let at = skeleton.at(mark.node);
            let (now, (before, speed)) = match seen_from {
                Some(root) => (root.transform_point3(at), mark.in_world),
                None => (at, mark.in_model),
            };
            now.distance(before + speed * delta) > most
        })
    }
}
