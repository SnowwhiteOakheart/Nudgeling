//! Where every part of the body is right now, so that a touch on the picture
//! can be told from any other, whatever it does: standing, sitting or lying.

use glam::{Affine3A, Vec3};

use crate::bones::HumanBone as B;
use crate::skeleton::Skeleton;
use crate::touch::{self, Spot, Touch};

/// A part of the body that somebody can touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Head,
    Nose,
    Cheek,
    Ear,
    Neck,
    Shoulder,
    Arm,
    Hand,
    /// The upper body in front.
    Chest,
    Side,
    Belly,
    Back,
    Leg,
    Knee,
    Foot,
}

/// Where a part is: everything around the line from `from` to `to`, world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub part: Part,
    /// On its own left side.
    pub is_left: bool,
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
    /// Small parts count although a larger one is as near to the viewer (m).
    pub ahead: f32,
}

/// Turned away further than this (cosine) it shows its back.
const BACK_FROM: f32 = -0.25;

struct Places<'a> {
    skeleton: &'a Skeleton,
    root: Affine3A,
    height: f32,
    found: Vec<Place>,
}

impl Places<'_> {
    fn at(&self, bone: B) -> Option<Vec3> {
        let node = self.skeleton.bone(bone)?;
        Some(self.root.transform_point3(self.skeleton.at(node)))
    }

    /// `radius` and `ahead` in body heights.
    fn add(&mut self, part: Part, is_left: bool, ends: [Option<Vec3>; 2], sizes: (f32, f32)) {
        if let [Some(from), Some(to)] = ends {
            self.found.push(Place {
                part,
                is_left,
                from,
                to,
                radius: sizes.0 * self.height,
                ahead: sizes.1 * self.height,
            });
        }
    }
}

pub(crate) fn places(
    skeleton: &Skeleton,
    touch: &Touch,
    root: Affine3A,
    height: f32,
) -> Vec<Place> {
    let mut all = Places {
        skeleton,
        root,
        height,
        found: Vec::new(),
    };
    let spot = |spot, is_left| {
        let at = touch.spot(skeleton, spot, is_left)?;
        Some(root.transform_point3(at))
    };
    let ears = [false, true].map(|is_left| spot(Spot::Ear, is_left));
    // Half as wide the head is; some have a large one.
    let wide = match ears {
        [Some(right), Some(left)] => (right.distance(left) * 0.5 / height).clamp(0.05, 0.13),
        _ => 0.06,
    };
    let head = all.at(B::Head);
    let middle = match ears {
        [Some(right), Some(left)] => Some((right + left) * 0.5),
        _ => head,
    };
    let crown = spot(Spot::Crown, false).or(middle);
    all.add(Part::Head, false, [middle, crown], (wide * 1.05, 0.0));
    let nose = spot(Spot::Nose, false);
    all.add(Part::Nose, false, [nose; 2], (wide * 0.24, wide * 0.6));
    let neck = all.at(B::Neck);
    // The chin hides the rest.
    let throat = neck.zip(head).map(|(neck, head)| neck.lerp(head, 0.3));
    all.add(Part::Neck, false, [neck, throat], (0.024, 0.06));
    for (is_left, ear) in [(false, ears[0]), (true, ears[1])] {
        let pick = |left, right| if is_left { left } else { right };
        let cheek = spot(Spot::Cheek, is_left);
        all.add(Part::Cheek, is_left, [cheek; 2], (wide * 0.36, wide * 0.45));
        all.add(Part::Ear, is_left, [ear; 2], (wide * 0.32, wide * 0.8));
        let shoulder = all.at(pick(B::LeftUpperArm, B::RightUpperArm));
        let elbow = all.at(pick(B::LeftLowerArm, B::RightLowerArm));
        let wrist = all.at(pick(B::LeftHand, B::RightHand));
        let tip = touch
            .part(skeleton, touch::Part::Tip, is_left)
            .map(|at| root.transform_point3(at));
        all.add(Part::Shoulder, is_left, [shoulder; 2], (0.036, 0.02));
        all.add(Part::Arm, is_left, [shoulder, elbow], (0.028, 0.0));
        all.add(Part::Arm, is_left, [elbow, wrist], (0.026, 0.0));
        all.add(Part::Hand, is_left, [wrist, tip], (0.022, 0.01));
        let hip = all.at(pick(B::LeftUpperLeg, B::RightUpperLeg));
        let knee = all.at(pick(B::LeftLowerLeg, B::RightLowerLeg));
        let ankle = all.at(pick(B::LeftFoot, B::RightFoot));
        let toes = all.at(pick(B::LeftToes, B::RightToes)).or(ankle);
        all.add(Part::Leg, is_left, [hip, knee], (0.045, 0.0));
        all.add(Part::Leg, is_left, [knee, ankle], (0.034, 0.0));
        all.add(Part::Knee, is_left, [knee; 2], (0.034, 0.02));
        all.add(Part::Foot, is_left, [ankle, toes], (0.034, 0.02));
    }
    trunk(&mut all);
    all.found
}

/// Belly, sides and chest, or the back if that is what one sees.
fn trunk(all: &mut Places<'_>) {
    let bone = |b| all.skeleton.bone(b);
    let (Some(hips), Some(neck), Some(node)) = (
        all.at(B::Hips),
        all.at(B::Neck).or(all.at(B::Head)),
        bone(B::Chest).or(bone(B::Spine)).or(bone(B::Hips)),
    ) else {
        return;
    };
    let turn = all.skeleton.turn(node) * all.skeleton.rest_turns[node].inverse();
    let out = all.root.transform_vector3(turn * Vec3::X);
    let is_away = all.root.transform_vector3(turn * Vec3::Z).z < BACK_FROM;
    let seen = |part| if is_away { Part::Back } else { part };
    let at = |share: f32| Some(hips.lerp(neck, share));
    all.add(seen(Part::Belly), false, [at(0.1), at(0.5)], (0.05, 0.0));
    all.add(seen(Part::Chest), false, [at(0.65), at(0.95)], (0.05, 0.0));
    for (is_left, sign) in [(false, -1.0), (true, 1.0)] {
        let aside = out * sign * 0.052 * all.height;
        let ends = [at(0.2), at(0.6)].map(|p| p.map(|p| p + aside));
        all.add(seen(Part::Side), is_left, ends, (0.028, 0.02));
    }
}
