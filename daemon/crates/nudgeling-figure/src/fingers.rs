//! Bends the fingers for a gesture. Works from the rest pose (T-pose, palms
//! down), so it does not depend on how a figure's finger bones are rolled.

use glam::{Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::{lerp, smoothstep};
use crate::gesture::{COIN_CAUGHT_S, COIN_UP_S, Gesture, shows_hand};
use crate::held::{CORE_FLIES_S, has_cake_in_hand};
use crate::model::NodeId;
use crate::moves::wiggling;
use crate::skeleton::Skeleton;

/// Bend of each joint at a full curl (radians).
const FULL_CURL: [f32; 3] = [1.35, 1.6, 1.0];
const FULL_THUMB_CURL: [f32; 3] = [0.35, 0.6, 0.8];

/// Curl per finger, thumb first: 0 = straight, 1 = fist.
pub(crate) type Curls = [f32; 5];
pub(crate) const OPEN: Curls = [0.0, 0.03, 0.03, 0.05, 0.08];
const FLAT: Curls = [0.1, 0.0, 0.0, 0.0, 0.0];
/// A fist with the thumb on top.
const FLICKS: Curls = [0.2, 0.9, 1.0, 1.0, 1.0];
pub(crate) const SOFT: Curls = [0.15, 0.2, 0.25, 0.3, 0.35];
pub(crate) const FIST: Curls = [0.9, 1.0, 1.0, 1.0, 1.0];
pub(crate) const POINTING: Curls = [0.5, 0.1, 0.85, 0.95, 1.0];
/// How far each of the two fingers of a V goes to its side (radians).
const SPREADS: f32 = 0.24;
const SCISSORS: Curls = [0.9, 0.0, 0.0, 1.0, 1.0];
/// Around something round.
pub(crate) const CUPPED: Curls = [0.1, 0.12, 0.12, 0.12, 0.14];
/// Each hand half of a heart.
const HALF_A_HEART: Curls = [0.6, 0.67, 0.67, 0.67, 0.67];
/// Around a handle.
pub(crate) const HOLDS: Curls = [0.6, 0.75, 0.8, 0.8, 0.8];
/// Around a snack.
const AROUND: Curls = [0.35, 0.29, 0.3, 0.32, 0.35];
/// The thumb stands out of the fist.
const THUMB: Curls = [0.0, 1.0, 1.0, 1.0, 1.0];
/// Fingers and thumb around a piece of cake, and flat below its plate.
const PINCHES: Curls = [0.75, 0.16, 0.16, 0.18, 0.22];
const BELOW_PLATE: Curls = [0.1, 0.1, 0.08, 0.1, 0.14];
pub(crate) const CURVED: Curls = [0.1, 0.35, 0.35, 0.35, 0.35];

const LEFT: [[B; 3]; 5] = [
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
const RIGHT: [[B; 3]; 5] = [
    [
        B::RightThumbMetacarpal,
        B::RightThumbProximal,
        B::RightThumbDistal,
    ],
    [
        B::RightIndexProximal,
        B::RightIndexIntermediate,
        B::RightIndexDistal,
    ],
    [
        B::RightMiddleProximal,
        B::RightMiddleIntermediate,
        B::RightMiddleDistal,
    ],
    [
        B::RightRingProximal,
        B::RightRingIntermediate,
        B::RightRingDistal,
    ],
    [
        B::RightLittleProximal,
        B::RightLittleIntermediate,
        B::RightLittleDistal,
    ],
];

/// Curls for a gesture at `t`; `None` = the fingers stay as they are.
pub(crate) fn curls(gesture: Gesture, is_left: bool, t: f32) -> Option<Curls> {
    use Gesture as G;
    if gesture.is_hand_game() && !shows_hand(t) {
        return Some(FIST);
    }
    match gesture {
        G::Wave | G::Stretch | G::Flinch | G::Bow | G::Paper | G::Clap | G::Shrug => Some(OPEN),
        _ if gesture.is_on_one_leg() => Some(OPEN),
        G::Pirouette | G::CoverEyes | G::PullLeftFoot | G::PullRightFoot => Some(OPEN),
        G::Fan => Some(FIST),
        G::Shelter if gesture.umbrella(t) > 0.4 => Some(if is_left { OPEN } else { FIST }),
        G::Shelter | G::PushUps | G::TouchToes | G::LookAfar => Some(FLAT),
        G::Handstand | G::HandstandFront | G::CartwheelLeft | G::CartwheelRight => Some(FLAT),
        G::HandstandFails | G::HandstandFrontFails => Some(FLAT),
        G::TouchNose | G::FingerToLips | G::TouchCheeks | G::TouchEars => Some(POINTING),
        G::TouchHead | G::TouchBelly | G::TouchKnees | G::CatchBreath => Some(CUPPED),
        G::TouchArm | G::TouchHands | G::TouchNeck => Some(CUPPED),
        G::TouchThighs | G::RubBottom => Some(CUPPED),
        G::TouchShoulders | G::Shoes => Some(SOFT),
        G::ThumbsUp => Some(THUMB),
        G::Victory => Some(SCISSORS),
        G::SwayHips | G::CircleHips | G::BendSideways | G::Backflip => Some(CURVED),
        G::Frontflip | G::HandsOnHips => Some(CURVED),
        G::Kick => Some(FIST),
        G::WiggleFingers => Some(wiggling(t)),
        G::RaiseRightArm | G::RaiseLeftArm | G::RaiseArms | G::JumpUp => Some(OPEN),
        G::PushAwayLeft | G::PushAwayRight | G::FlingAwayLeft | G::FlingAwayRight => Some(OPEN),
        G::Cheer | G::RubEyes | G::Rock => Some(FIST),
        G::Sulk | G::Yawn | G::Crouch | G::Jump | G::Shiver => Some(SOFT),
        G::Eat => Some(AROUND),
        G::EatApple => Some(around_apple(t)),
        G::EatCake if is_left => Some(BELOW_PLATE),
        G::EatCake if has_cake_in_hand(t) => Some(PINCHES),
        G::EatCake => Some(SOFT),
        G::Drink => Some(HOLDS),
        G::DrinkWater => Some(AROUND),
        G::ShowFind => Some(BELOW_PLATE),
        G::BrushHair => Some(SOFT),
        G::RestChin => Some(BELOW_PLATE),
        G::PullEyelid | G::PokeFingers => Some(POINTING),
        G::MakeFace => Some(OPEN),
        G::Facepalm => Some(FLAT),
        G::NobleLaugh => Some(CURVED),
        G::KnockGlass => Some(FIST),
        G::BreatheGlass => Some(POINTING),
        G::HandOnGlassLeft | G::HandOnGlassRight => Some(OPEN),
        G::Think | G::PointLeft | G::PointRight => Some(POINTING),
        G::Heart => Some(HALF_A_HEART),
        G::Hug | G::HighFive => Some(OPEN),
        // It bursts after the bump.
        G::FistBump if t > 1.4 => Some(OPEN),
        G::FistBump => Some(FIST),
        G::TossCoin if is_left => Some(FLAT),
        G::TossCoin if t < COIN_UP_S => Some(FLICKS),
        G::TossCoin if (COIN_CAUGHT_S - 0.05..COIN_CAUGHT_S + 0.4).contains(&t) => Some(FIST),
        G::TossCoin => Some(OPEN),
        G::Scissors => Some(SCISSORS),
        // Without hands.
        _ => None,
    }
}

/// Closer around the core than around the whole apple, open once it flies.
fn around_apple(t: f32) -> Curls {
    let slim = smoothstep(0.3, 1.0, 1.0 - Gesture::EatApple.food_left(t));
    let lets_go = smoothstep(CORE_FLIES_S - 0.05, CORE_FLIES_S + 0.05, t);
    std::array::from_fn(|i| {
        let holds = lerp(AROUND[i], HOLDS[i], 0.25 * slim);
        lerp(holds, SOFT[i], lets_go)
    })
}

#[derive(Debug, Clone, Copy)]
struct Knuckle {
    node: NodeId,
    finger: usize,
    /// Local axis and bend at a full curl.
    axis: Vec3,
    full: f32,
}

/// The finger joints of both hands and how they bend.
#[derive(Debug, Clone)]
pub(crate) struct Fingers {
    left: Vec<Knuckle>,
    right: Vec<Knuckle>,
}

impl Fingers {
    pub(crate) fn new(skeleton: &Skeleton) -> Self {
        Self {
            left: knuckles(skeleton, &LEFT),
            right: knuckles(skeleton, &RIGHT),
        }
    }

    /// Moves the fingers of one hand towards `curls`; `weight` 1 = completely.
    pub(crate) fn apply(&self, skeleton: &mut Skeleton, is_left: bool, curls: &Curls, weight: f32) {
        if weight <= 0.001 {
            return;
        }
        for k in if is_left { &self.left } else { &self.right } {
            let bent = skeleton.rest[k.node].rotation
                * Quat::from_axis_angle(k.axis, k.full * curls[k.finger]);
            let now = skeleton.locals[k.node].rotation;
            skeleton.set_local_rotation(k.node, now.slerp(bent, weight));
        }
    }
}

/// Spreads the first two fingers to a V, so that it can be seen from afar.
pub(crate) fn spread(skeleton: &mut Skeleton, is_left: bool, weight: f32) {
    let (hand, bones, side) = if is_left {
        (B::LeftHand, &LEFT, 1.0)
    } else {
        (B::RightHand, &RIGHT, -1.0)
    };
    let Some(hand) = skeleton.bone(hand) else {
        return;
    };
    // At rest the palm is below.
    let back = skeleton.turn(hand) * skeleton.rest_turns[hand].inverse() * Vec3::Y;
    for (finger, way) in [(1, -1.0), (2, 1.0)] {
        if let Some(node) = skeleton.bone(bones[finger][0]) {
            let angle = SPREADS * way * side * weight;
            skeleton.rotate(node, Quat::from_axis_angle(back, angle));
        }
    }
}

/// Whether it shows a V at `t`.
pub(crate) fn shows_a_v(gesture: Gesture, is_left: bool, t: f32) -> bool {
    curls(gesture, is_left, t) == Some(SCISSORS)
}

fn knuckles(skeleton: &Skeleton, bones: &[[B; 3]; 5]) -> Vec<Knuckle> {
    let (Some(index), Some(little)) = (skeleton.bone(bones[1][0]), skeleton.bone(bones[4][0]))
    else {
        return Vec::new();
    };
    let across = (skeleton.rest_at(little) - skeleton.rest_at(index)).normalize_or_zero();
    let mut out = Vec::new();
    for (finger, joints) in bones.iter().enumerate() {
        // Fingers bend to the palm, the thumb also across it.
        let (inwards, bends) = if finger == 0 {
            (
                (Vec3::NEG_Y + across).normalize_or(Vec3::NEG_Y),
                FULL_THUMB_CURL,
            )
        } else {
            (Vec3::NEG_Y, FULL_CURL)
        };
        for (joint, full) in joints.iter().zip(bends) {
            let Some(node) = skeleton.bone(*joint) else {
                continue;
            };
            let axis = direction(skeleton, node).cross(inwards);
            if axis.length() >= 0.01 {
                let axis = (skeleton.rest_turns[node].inverse() * axis).normalize();
                out.push(Knuckle {
                    node,
                    finger,
                    axis,
                    full,
                });
            }
        }
    }
    out
}

/// Where the bone points at rest: to its child, or on from its parent.
fn direction(skeleton: &Skeleton, node: NodeId) -> Vec3 {
    let at = skeleton.rest_at(node);
    let to_child = skeleton
        .first_child(node)
        .map(|c| skeleton.rest_at(c) - at)
        .filter(|d| d.length() > 1e-4);
    to_child
        .or_else(|| skeleton.parent(node).map(|p| at - skeleton.rest_at(p)))
        .unwrap_or_default()
        .normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::{FIST, Fingers, LEFT, OPEN, SCISSORS, curls};
    use crate::bones::HumanBone;
    use crate::gesture::Gesture;
    use crate::model::{Model, Node, Trs};
    use crate::skeleton::Skeleton;
    use glam::{Affine3A, Quat, Vec3};

    /// A left hand along +X with bones rolled at random: a fist must bring every
    /// finger tip below the hand, an open hand leaves them straight.
    #[test]
    fn fingers_close_to_the_palm_however_they_are_rolled() {
        let mut model = Model::default();
        let hand = Affine3A::from_translation(Vec3::new(0.6, 1.4, 0.0));
        model.nodes.push(Node {
            rest: Trs {
                translation: hand.translation.into(),
                ..Trs::default()
            },
            ..Node::default()
        });
        model.humanoid.insert(HumanBone::LeftHand, 0);
        let mut tips = Vec::new();
        for (finger, joints) in LEFT.iter().enumerate() {
            let f = finger as f32;
            let mut at = Vec3::new(if finger == 0 { 0.02 } else { 0.09 }, 0.0, 0.05 - 0.02 * f);
            let (mut parent, mut above) = (0, hand);
            for i in 0..4 {
                let roll = Quat::from_axis_angle(
                    Vec3::new(1.0, 2.0, f - 1.5).normalize(),
                    0.7 * (i as f32 + 1.0),
                );
                let global =
                    Affine3A::from_rotation_translation(roll, Vec3::from(hand.translation) + at);
                let (scale, rotation, translation) =
                    (above.inverse() * global).to_scale_rotation_translation();
                model.nodes.push(Node {
                    name: String::new(),
                    parent: Some(parent),
                    rest: Trs {
                        translation,
                        rotation,
                        scale,
                    },
                });
                parent = model.nodes.len() - 1;
                above = global;
                at.x += 0.03;
                if let Some(bone) = joints.get(i) {
                    model.humanoid.insert(*bone, parent);
                }
            }
            tips.push(parent);
        }
        let mut skeleton = Skeleton::new(&model);
        let fingers = Fingers::new(&skeleton);
        fingers.apply(&mut skeleton, true, &FIST, 1.0);
        for tip in &tips[1..] {
            let moved = skeleton.at(*tip) - skeleton.rest_at(*tip);
            assert!(
                moved.y < -0.01 && moved.x < -0.05,
                "closes to the palm: {moved}"
            );
            assert!(moved.z.abs() < 0.001, "does not twist: {moved}");
        }
        fingers.apply(&mut skeleton, true, &OPEN, 1.0);
        assert!(
            skeleton.at(tips[1]).distance(skeleton.rest_at(tips[1])) < 0.012,
            "an open hand is straight"
        );
    }

    #[test]
    fn counts_with_the_fist_first() {
        assert_eq!(curls(Gesture::Scissors, false, 0.5), Some(FIST));
        assert_eq!(curls(Gesture::Scissors, false, 2.0), Some(SCISSORS));
        assert_eq!(curls(Gesture::Dance, false, 1.0), None);
    }
}
