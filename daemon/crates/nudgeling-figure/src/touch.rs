//! Where a figure can touch itself, measured on its meshes at rest, so that a
//! finger meets the nose of everybody and hands lie on the floor.

use glam::{Quat, Vec3, vec3};

use crate::blossom::{distance, rest_corners};
use crate::bones::HumanBone as B;
use crate::gesture::{Gesture, side};
use crate::model::{Model, NodeId, Primitive};
use crate::skeleton::Skeleton;

/// From the head bone up to the eyes, compared to the height, as most have it.
const EYES_ABOVE: f32 = 0.0365;
/// From the wrist to the middle of the palm (body heights).
const HALF_HAND: f32 = 0.045;
/// How thick a hand is below the wrist, and how much that may differ.
const PALM: (f32, f32, f32) = (0.012, 0.004, 0.03);
/// Before and after it touches, the hand is so far away (body heights).
const AWAY: f32 = 0.07;
/// Hair hangs in front of what is meant.
const HAIR: [&str; 6] = ["hair", "hairs", "bangs", "curl", "curls", "wings"];

/// Places on the own body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spot {
    Nose,
    Eye,
    Cheek,
    Ear,
    Crown,
    Belly,
    /// The upper end of the breastbone.
    Chest,
    Shoulder,
    Knee,
    /// The outside of the upper arm.
    Arm,
    /// The back of the hand.
    Hand,
    Nape,
    Thigh,
    Bottom,
}

const SPOTS: [Spot; 14] = [
    Spot::Nose,
    Spot::Eye,
    Spot::Cheek,
    Spot::Ear,
    Spot::Crown,
    Spot::Belly,
    Spot::Chest,
    Spot::Shoulder,
    Spot::Knee,
    Spot::Arm,
    Spot::Hand,
    Spot::Nape,
    Spot::Thigh,
    Spot::Bottom,
];

/// What of the hand touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Tip of the index finger.
    Tip,
    Palm,
}

/// How a hand touches a spot, for a body at rest (T-pose) that looks ahead.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Contact {
    pub(crate) spot: Spot,
    pub(crate) part: Part,
    /// Where fingers and palm point.
    pub(crate) fingers: Vec3,
    pub(crate) palm: Vec3,
    /// The spot is on the other side of the body than the hand.
    pub(crate) crosses: bool,
    /// Which way and how far it rubs there (body heights).
    pub(crate) rubs: Vec3,
    /// How far from the spot it is now, on its way over the skin (body heights).
    pub(crate) goes: Vec3,
}

/// A point that moves with a bone, in its space.
#[derive(Debug, Clone, Copy)]
struct Mark {
    node: NodeId,
    at: Vec3,
}

impl Mark {
    fn new(skeleton: &Skeleton, node: NodeId, at: Vec3) -> Self {
        let into = skeleton.rest_globals[node].inverse();
        Self {
            node,
            at: into.transform_point3(at),
        }
    }

    fn now(self, skeleton: &Skeleton) -> Vec3 {
        skeleton.globals[self.node].transform_point3(self.at)
    }
}

#[derive(Debug, Clone, Copy)]
struct Hand {
    tip: Mark,
    palm: Mark,
    /// The palm is so far below the wrist (m).
    depth: f32,
}

/// See the module.
#[derive(Debug, Clone, Default)]
pub(crate) struct Touch {
    /// Of its right and its left side, as in [`SPOTS`].
    spots: Vec<[Mark; 2]>,
    hands: [Option<Hand>; 2],
}

impl Touch {
    /// On what it wears: `hidden` as in [`crate::rig::Pose`], by primitive.
    pub(crate) fn measure(
        model: &Model,
        skeleton: &Skeleton,
        height: f32,
        hidden: &[bool],
    ) -> Self {
        let body = Surface::new(model, skeleton, hidden);
        Self {
            spots: spots(&body, skeleton, height).unwrap_or_default(),
            hands: [false, true].map(|is_left| hand(&body, skeleton, is_left, height)),
        }
    }

    /// Where a spot is now, model space.
    pub(crate) fn spot(&self, skeleton: &Skeleton, spot: Spot, is_left: bool) -> Option<Vec3> {
        let place = SPOTS.iter().position(|s| *s == spot)?;
        let marks = self.spots.get(place)?;
        Some(marks[usize::from(is_left)].now(skeleton))
    }

    /// How the part of the body with this spot is turned since the rest.
    pub(crate) fn turn(&self, skeleton: &Skeleton, spot: Spot, is_left: bool) -> Option<Quat> {
        let place = SPOTS.iter().position(|s| *s == spot)?;
        let node = self.spots.get(place)?[usize::from(is_left)].node;
        Some(skeleton.turn(node) * skeleton.rest_turns[node].inverse())
    }

    /// Where the mouth is now, model space: just below the point of the nose.
    pub(crate) fn lips(&self, skeleton: &Skeleton, height: f32) -> Option<Vec3> {
        let nose = self.spot(skeleton, Spot::Nose, false)?;
        Some(nose + vec3(0.0, -0.02, -0.008) * height)
    }

    /// Where the touching part of a hand is now, model space.
    pub(crate) fn part(&self, skeleton: &Skeleton, part: Part, is_left: bool) -> Option<Vec3> {
        let hand = self.hands[usize::from(is_left)]?;
        let mark = match part {
            Part::Tip => hand.tip,
            Part::Palm => hand.palm,
        };
        Some(mark.now(skeleton))
    }

    /// How high the wrist is above the floor if the hand lies on it (m).
    pub(crate) fn palm_depth(&self, is_left: bool, height: f32) -> f32 {
        self.hands[usize::from(is_left)].map_or(PALM.0 * height, |hand| hand.depth)
    }
}

/// Every triangle of the figure at rest, and which bone moves its corners.
struct Surface {
    corners: Vec<Vec3>,
    bones: Vec<NodeId>,
    triangles: Vec<([usize; 3], Kind)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Skin,
    Hair,
    Other,
}

impl Surface {
    fn new(model: &Model, skeleton: &Skeleton, hidden: &[bool]) -> Self {
        let mut top = skeleton.bone(B::Hips).unwrap_or_default();
        while let Some(parent) = skeleton.parent(top) {
            top = parent;
        }
        let mut out = Self {
            corners: Vec::new(),
            bones: Vec::new(),
            triangles: Vec::new(),
        };
        for (place, primitive) in model.primitives.iter().enumerate() {
            if hidden.get(place).copied().unwrap_or(!primitive.is_in(0)) {
                continue;
            }
            let Some(corners) = rest_corners(model, skeleton, primitive, top) else {
                continue;
            };
            let first = out.corners.len();
            let count = corners.len();
            let node = model.instances[primitive.instance].node;
            let names = [
                &model.nodes[node].name,
                &model.materials[primitive.material].name,
            ];
            let named = |list: &[&str]| {
                names.iter().any(|name| {
                    let words = crate::wardrobe::words(name);
                    words.iter().any(|w| list.contains(&w.as_str()))
                })
            };
            let kind = if named(&HAIR) {
                Kind::Hair
            } else if named(&["skin"]) {
                Kind::Skin
            } else {
                Kind::Other
            };
            out.bones
                .extend((0..count).map(|i| bone_of(model, primitive, i)));
            out.corners.extend(corners);
            let corners = primitive.indices.as_chunks::<3>().0.iter();
            out.triangles.extend(corners.filter_map(|c| {
                let c = [c[0] as usize, c[1] as usize, c[2] as usize];
                let is_whole = c.iter().all(|i| *i < count);
                is_whole.then(|| (c.map(|i| first + i), kind))
            }));
        }
        out
    }

    /// The first point of the figure on the way.
    fn hit(&self, from: Vec3, along: Vec3, with_hair: bool) -> Option<Vec3> {
        self.triangles
            .iter()
            .filter(|(_, kind)| with_hair || *kind != Kind::Hair)
            .filter_map(|(c, _)| distance(from, along, c.map(|i| self.corners[i])))
            .filter(|d| *d > 0.0)
            .min_by(f32::total_cmp)
            .map(|d| from + along * d)
    }

    /// Corners that move with `top` or what is below it; only the skin, without
    /// a wide sleeve, if the file says what that is.
    fn of(&self, skeleton: &Skeleton, top: NodeId) -> Vec<Vec3> {
        let some = |is_wanted: fn(Kind) -> bool| -> Vec<Vec3> {
            let triangles = self.triangles.iter().filter(|(_, kind)| is_wanted(*kind));
            let used = triangles.flat_map(|(corners, _)| corners);
            used.filter(|i| skeleton.is_within(self.bones[**i], top))
                .map(|i| self.corners[*i])
                .collect()
        };
        let skin = some(|kind| kind == Kind::Skin);
        if skin.is_empty() {
            some(|_| true)
        } else {
            skin
        }
    }
}

/// The bone that moves a corner most.
fn bone_of(model: &Model, primitive: &Primitive, corner: usize) -> NodeId {
    let mesh = &model.instances[primitive.instance];
    let (Some(skin), Some(joints)) = (mesh.skin, primitive.joints.get(corner)) else {
        return mesh.node;
    };
    let weights = primitive.weights[corner].to_array();
    let most = joints
        .iter()
        .zip(weights)
        .max_by(|a, b| a.1.total_cmp(&b.1));
    most.and_then(|(joint, _)| model.skins[skin].joints.get(usize::from(*joint)))
        .copied()
        .unwrap_or(mesh.node)
}

fn hand(body: &Surface, skeleton: &Skeleton, is_left: bool, height: f32) -> Option<Hand> {
    let (wrist, distal) = if is_left {
        (B::LeftHand, B::LeftIndexDistal)
    } else {
        (B::RightHand, B::RightIndexDistal)
    };
    let wrist = skeleton.bone(wrist)?;
    let at = skeleton.rest_at(wrist);
    let out = Vec3::X * side(is_left);
    let corners = body.of(skeleton, wrist);
    let depth = corners.iter().map(|c| at.y - c.y).fold(0.0, f32::max);
    let depth = if corners.is_empty() {
        PALM.0 * height
    } else {
        depth.clamp(PALM.1 * height, PALM.2 * height)
    };
    let finger = skeleton.bone(distal).unwrap_or(wrist);
    let far = |a: &Vec3, b: &Vec3| a.dot(out).total_cmp(&b.dot(out));
    let tip = body.of(skeleton, finger).into_iter().max_by(far);
    let tip = tip.unwrap_or(at + out * height * HALF_HAND * 2.2);
    Some(Hand {
        tip: Mark::new(skeleton, finger, tip),
        palm: Mark::new(
            skeleton,
            wrist,
            at + out * height * HALF_HAND - Vec3::Y * depth,
        ),
        depth,
    })
}

/// `None` without a head.
fn spots(body: &Surface, skeleton: &Skeleton, height: f32) -> Option<Vec<[Mark; 2]>> {
    let head = skeleton.bone(B::Head)?;
    let head_at = skeleton.rest_at(head);
    let eye = |bone| skeleton.bone(bone).map(|eye| skeleton.rest_at(eye));
    // Some have a larger head than others: the eyes tell.
    let above = eye(B::LeftEye).map_or(0.0, |eye| eye.y - head_at.y);
    let unit = height * (above / (height * EYES_ABOVE)).clamp(1.0, 1.8);
    let eyes = [(B::RightEye, -1.0), (B::LeftEye, 1.0)].map(|(bone, out)| {
        eye(bone).unwrap_or(head_at + vec3(out * 0.021, EYES_ABOVE, 0.045) * unit)
    });
    let level = eyes[0].y;
    let face = |x: f32, y: f32| {
        let from = vec3(head_at.x + x, y, head_at.z + unit * 0.5);
        body.hit(from, Vec3::NEG_Z, false)
            .filter(|at| at.z > head_at.z)
            .unwrap_or(vec3(head_at.x + x, y, eyes[0].z + unit * 0.012))
    };
    // The point of the nose is what comes out most between eyes and mouth.
    let nose = (4..=26_u8)
        .map(|down| face(0.0, level - unit * 0.001 * f32::from(down)))
        .max_by(|a, b| a.z.total_cmp(&b.z))?;
    let hips = skeleton.bone(B::Hips)?;
    let spine = skeleton.bone(B::Spine).unwrap_or(hips);
    let pick = |spot: Spot, is_left: bool| {
        let out = side(is_left);
        let bone = |left, right| skeleton.bone(if is_left { left } else { right });
        match spot {
            Spot::Nose => (head, nose),
            Spot::Eye => {
                let eye = eyes[usize::from(is_left)];
                (head, face(eye.x - head_at.x, eye.y))
            }
            Spot::Cheek => (head, face(out * unit * 0.024, nose.y - unit * 0.004)),
            Spot::Ear => {
                let level = vec3(head_at.x, level - unit * 0.008, head_at.z);
                let from = level + Vec3::X * out * unit * 0.5;
                let usual = level + Vec3::X * out * unit * 0.055;
                (head, body.hit(from, Vec3::X * -out, true).unwrap_or(usual))
            }
            Spot::Crown => {
                // On its side of the head, where the hand comes from.
                let aside = head_at + Vec3::X * out * unit * 0.03;
                let from = aside + Vec3::Y * unit * 0.5;
                let usual = aside + Vec3::Y * unit * 0.12;
                (head, body.hit(from, Vec3::NEG_Y, true).unwrap_or(usual))
            }
            Spot::Belly => {
                let at = skeleton.rest_at(hips) + vec3(out * 0.05, 0.065, 0.0) * height;
                let hit = body.hit(at + Vec3::Z * height * 0.5, Vec3::NEG_Z, false);
                (spine, hit.unwrap_or(at + Vec3::Z * height * 0.07))
            }
            Spot::Chest => {
                let upper = skeleton.bone(B::UpperChest).or(skeleton.bone(B::Chest));
                let arm = bone(B::LeftUpperArm, B::RightUpperArm).unwrap_or(spine);
                let at = vec3(head_at.x, skeleton.rest_at(arm).y, 0.0)
                    + vec3(out * 0.012, -0.035, 0.0) * height;
                let hit = body.hit(at + Vec3::Z * height * 0.5, Vec3::NEG_Z, false);
                (
                    upper.unwrap_or(spine),
                    hit.unwrap_or(at + Vec3::Z * height * 0.07),
                )
            }
            Spot::Shoulder => {
                let node = bone(B::LeftUpperArm, B::RightUpperArm).unwrap_or(spine);
                let at = skeleton.rest_at(node);
                let hit = body.hit(at + Vec3::Y * height * 0.3, Vec3::NEG_Y, false);
                // It moves with the chest, not with the arm.
                let node = skeleton.parent(node).unwrap_or(node);
                (node, hit.unwrap_or(at + Vec3::Y * height * 0.03))
            }
            Spot::Knee => {
                let node = bone(B::LeftLowerLeg, B::RightLowerLeg).unwrap_or(hips);
                let at = skeleton.rest_at(node);
                let hit = body.hit(at + Vec3::Z * height * 0.3, Vec3::NEG_Z, false);
                (node, hit.unwrap_or(at + Vec3::Z * height * 0.04))
            }
            // The upper side of an arm held out is the outside of one that hangs.
            Spot::Arm => {
                let node = bone(B::LeftUpperArm, B::RightUpperArm).unwrap_or(spine);
                let elbow = bone(B::LeftLowerArm, B::RightLowerArm).unwrap_or(node);
                let at = skeleton.rest_at(node).lerp(skeleton.rest_at(elbow), 0.6);
                let from = vec3(0.0, 0.6, 1.0).normalize() * height;
                let usual = at + from * 0.022;
                let hit = body.hit(at + from * 0.3, -from.normalize(), false);
                // Not on a cape or a wide sleeve that stands off.
                let hit = hit.filter(|hit| hit.distance(usual) < height * 0.03);
                (node, hit.unwrap_or(usual))
            }
            Spot::Hand => {
                let node = bone(B::LeftHand, B::RightHand).unwrap_or(spine);
                let at = skeleton.rest_at(node) + Vec3::X * out * height * HALF_HAND * 0.8;
                let hit = body.hit(at + Vec3::Y * height * 0.3, Vec3::NEG_Y, false);
                (node, hit.unwrap_or(at + Vec3::Y * height * 0.01))
            }
            Spot::Nape => {
                let neck = skeleton.bone(B::Neck).unwrap_or(head);
                let at = skeleton.rest_at(neck).lerp(head_at, 0.55);
                let at = at + Vec3::X * out * height * 0.012;
                let hit = body.hit(at - Vec3::Z * height * 0.5, Vec3::Z, false);
                let usual = at - Vec3::Z * height * 0.03;
                // Not on a collar or a hood that stands off.
                let hit = hit.filter(|hit| hit.distance(usual) < height * 0.03);
                (neck, hit.unwrap_or(usual))
            }
            Spot::Thigh => {
                let node = bone(B::LeftUpperLeg, B::RightUpperLeg).unwrap_or(hips);
                let knee = bone(B::LeftLowerLeg, B::RightLowerLeg).unwrap_or(node);
                let at = skeleton.rest_at(node).lerp(skeleton.rest_at(knee), 0.45)
                    + Vec3::X * out * height * 0.016;
                let hit = body.hit(at + Vec3::Z * height * 0.5, Vec3::NEG_Z, false);
                (node, hit.unwrap_or(at + Vec3::Z * height * 0.05))
            }
            Spot::Bottom => {
                let leg = bone(B::LeftUpperLeg, B::RightUpperLeg).unwrap_or(hips);
                let at = skeleton.rest_at(hips).with_y(skeleton.rest_at(leg).y)
                    + vec3(out * 0.05, 0.0, 0.0) * height;
                let hit = body.hit(at - Vec3::Z * height * 0.5, Vec3::Z, false);
                (hips, hit.unwrap_or(at - Vec3::Z * height * 0.07))
            }
        }
    };
    let mark = |spot, is_left| {
        let (node, at) = pick(spot, is_left);
        Mark::new(skeleton, node, at)
    };
    Some(
        SPOTS
            .iter()
            .map(|spot| [mark(*spot, false), mark(*spot, true)])
            .collect(),
    )
}

impl Spot {
    /// A hand there turns with this part of the body.
    const fn turns_the_hand(self) -> bool {
        !matches!(
            self,
            Self::Belly | Self::Chest | Self::Shoulder | Self::Knee
        )
    }
}

impl Contact {
    /// A palm on its chest: it means itself.
    pub(crate) fn chest(is_left: bool) -> Self {
        Self {
            spot: Spot::Chest,
            part: Part::Palm,
            fingers: vec3(-side(is_left), 0.3, 0.0),
            palm: Vec3::NEG_Z,
            crosses: false,
            rubs: Vec3::ZERO,
            goes: Vec3::ZERO,
        }
    }

    /// Turned as the part of the body with the spot is now, for this hand.
    pub(crate) fn turned(self, touch: &Touch, skeleton: &Skeleton, is_left: bool) -> Self {
        let Some(turn) = touch
            .turn(skeleton, self.spot, is_left != self.crosses)
            .filter(|_| self.spot.turns_the_hand())
        else {
            return self;
        };
        Self {
            goes: turn * self.goes,
            rubs: turn * self.rubs,
            fingers: turn * self.fingers,
            palm: turn * self.palm,
            ..self
        }
    }

    /// The way back from the spot until the hand touches it (body heights).
    pub(crate) fn away(self, near: f32) -> Vec3 {
        let to = match self.part {
            Part::Tip => self.fingers,
            Part::Palm => self.palm,
        };
        to.normalize_or_zero() * -AWAY * (1.0 - near)
    }
}

impl Gesture {
    /// What a hand touches in this gesture, if anything.
    pub(crate) fn contact(self, is_left: bool) -> Option<Contact> {
        let out = side(is_left);
        let (spot, part, fingers, palm) = match self {
            Self::TouchNose => (
                Spot::Nose,
                Part::Tip,
                vec3(-out * 0.45, 0.45, -0.8),
                vec3(-out * 0.6, -0.6, -0.3),
            ),
            // Upright before the lips.
            Self::FingerToLips => (
                Spot::Nose,
                Part::Tip,
                vec3(-out * 0.15, 1.0, -0.12),
                vec3(-out, 0.0, -0.5),
            ),
            Self::TouchCheeks => (
                Spot::Cheek,
                Part::Tip,
                vec3(-out * 0.6, 0.45, -0.7),
                vec3(-out * 0.5, -0.4, -0.6),
            ),
            Self::TouchEars => (
                Spot::Ear,
                Part::Tip,
                vec3(-out * 0.45, 0.9, -0.25),
                vec3(-out, -0.2, -0.2),
            ),
            Self::CoverEyes => (
                Spot::Eye,
                Part::Palm,
                vec3(-out * 0.45, 1.0, 0.0),
                Vec3::NEG_Z,
            ),
            Self::TouchHead => (
                Spot::Crown,
                Part::Palm,
                vec3(-out, 0.35, -0.2),
                vec3(-out * 0.4, -1.0, 0.0),
            ),
            Self::TouchBelly => (Spot::Belly, Part::Palm, vec3(-out, -0.15, 0.0), Vec3::NEG_Z),
            Self::TouchShoulders => (
                Spot::Shoulder,
                Part::Tip,
                vec3(-out * 0.75, -0.55, -0.3),
                vec3(-out * 0.5, -0.8, 0.0),
            ),
            Self::TouchKnees | Self::CatchBreath => {
                (Spot::Knee, Part::Palm, vec3(0.0, -1.0, 0.25), Vec3::NEG_Z)
            }
            // The right hand on the left arm, from the front around its outside.
            // `out` is that of the hand.
            Self::TouchArm => (
                Spot::Arm,
                Part::Palm,
                vec3(out * 0.12, 1.0, -0.6),
                vec3(0.0, -0.6, -1.0),
            ),
            // On the back of the left one, which it holds before its belly.
            Self::TouchHands if !is_left => {
                (Spot::Hand, Part::Palm, vec3(out, 0.0, -0.35), Vec3::NEG_Y)
            }
            // From the side, below the hair.
            Self::TouchNeck => (
                Spot::Nape,
                Part::Palm,
                vec3(-out, 0.15, -0.35),
                vec3(-out * 0.35, 0.0, 1.0),
            ),
            Self::TouchThighs => (
                Spot::Thigh,
                Part::Palm,
                vec3(out * 0.12, -1.0, 0.1),
                Vec3::NEG_Z,
            ),
            Self::RubBottom => (
                Spot::Bottom,
                Part::Palm,
                vec3(-out * 0.35, -1.0, 0.1),
                vec3(-out * 0.25, 0.1, 1.0),
            ),
            // From below, to pull down the lid.
            Self::PullEyelid => (
                Spot::Eye,
                Part::Tip,
                vec3(-out * 0.18, 0.85, -0.55),
                vec3(-out * 0.3, -0.5, -0.8),
            ),
            // The palm on the forehead, above the eyes.
            Self::Facepalm => (
                Spot::Eye,
                Part::Palm,
                vec3(-out, 0.42, -0.05),
                vec3(0.0, -0.12, -1.0),
            ),
            // The fingers go through the hair and lay it behind the ear.
            Self::BrushHair => (
                Spot::Ear,
                Part::Tip,
                vec3(-out * 0.5, 0.6, -0.65),
                vec3(-out, -0.35, 0.3),
            ),
            _ => return None,
        };
        // Along the arm, the thigh and so on.
        let rubs = match spot {
            Spot::Arm => Vec3::X * 0.028,
            Spot::Hand => Vec3::X * 0.012,
            Spot::Nape => vec3(0.006, 0.012, 0.0),
            Spot::Thigh => Vec3::Y * 0.022,
            Spot::Bottom => vec3(out * 0.005, 0.016, 0.0),
            _ => Vec3::ZERO,
        };
        let uses = self.uses_hand(is_left);
        uses.then_some(Contact {
            spot,
            part,
            fingers,
            palm,
            crosses: matches!(spot, Spot::Arm | Spot::Hand),
            rubs,
            goes: Vec3::ZERO,
        })
    }
}
