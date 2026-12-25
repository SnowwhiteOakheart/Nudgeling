//! Coupled folds of a skirt. Only the extra bend during a tumble is
//! simulated here. The regular springs still handle motion and contacts.

use crate::{HumanBone, Model, model::NodeId, skeleton::Skeleton};
use glam::{Affine3A, Quat, Vec3};

#[derive(Clone, Debug, Default)]
pub(super) struct Skirt {
    hips: Option<NodeId>,
    folds: Vec<Fold>,
    by_chain: Vec<Option<usize>>,
    turn: Quat,
    active: bool,
}

#[derive(Clone, Debug)]
struct Fold {
    chain: usize,
    outward: Vec3,
    rest_angle: f32,
    angle: f32,
    speed: f32,
}

impl Skirt {
    pub(super) fn new(model: &Model, skeleton: &Skeleton) -> Self {
        let Some(hips) = skeleton.bone(HumanBone::Hips) else {
            return Self::default();
        };
        let mut folds = Vec::new();
        for (chain, spring) in model.springs.iter().enumerate() {
            // VRoid also uses nodes named Skirt for sleeves. Check the
            // spring group itself, and require a movable second row.
            if !spring.name.eq_ignore_ascii_case("skirt") || spring.joints.len() < 3 {
                continue;
            }
            let offset = skeleton.rest_at(spring.joints[1].node) - skeleton.rest_at(hips);
            if let Some(outward) = offset.with_y(0.0).try_normalize() {
                let seam = skeleton.rest_at(spring.joints[2].node)
                    - skeleton.rest_at(spring.joints[1].node);
                folds.push(Fold {
                    chain,
                    outward,
                    rest_angle: seam.dot(outward).atan2(-seam.y).max(0.0),
                    angle: 0.0,
                    speed: 0.0,
                });
            }
        }
        // File order often alternates front, back and sides.
        folds.sort_by(|a, b| {
            let azimuth = |f: &Fold| f.outward.x.atan2(f.outward.z);
            azimuth(a).total_cmp(&azimuth(b))
        });
        let mut by_chain = vec![None; model.springs.len()];
        for (index, fold) in folds.iter().enumerate() {
            by_chain[fold.chain] = Some(index);
        }
        Self {
            hips: Some(hips),
            folds,
            by_chain,
            ..Self::default()
        }
    }

    pub(super) fn update(
        &mut self,
        skeleton: &Skeleton,
        root: &Affine3A,
        over: f32,
        delta: f32,
        fresh: bool,
    ) {
        let Some(hips) = self.hips else { return };
        if self.folds.is_empty() || (!self.active && over <= 0.0) {
            return;
        }
        self.turn = skeleton.turn(hips) * skeleton.rest_turns[hips].inverse();
        let down = (root.to_scale_rotation_translation().1 * self.turn).inverse() * Vec3::NEG_Y;
        let tilt = (1.0 - 2.0 * over).clamp(-1.0, 1.0).acos();
        let mut left = delta.max(0.0);
        // Small steps keep the damped spring stable at low frame rates.
        loop {
            let dt = left.min(1.0 / 120.0);
            let n = self.folds.len();
            for i in 0..n {
                let neighbours =
                    (self.folds[(i + n - 1) % n].angle + self.folds[(i + 1) % n].angle) * 0.5;
                let fold = &mut self.folds[i];
                // Follow gravity around the outside of the hips. At a half
                // turn the hem hangs down, less the flare already in the mesh.
                let target = (tilt - fold.rest_angle + 0.65 * over.sqrt() * down.dot(fold.outward))
                    .clamp(0.0, std::f32::consts::PI - fold.rest_angle);
                if fresh {
                    fold.angle = target;
                    fold.speed = 0.0;
                } else {
                    let pull = 105.0 * (target - fold.angle) + 80.0 * (neighbours - fold.angle);
                    fold.speed += dt * (pull - 14.0 * fold.speed);
                }
            }
            for fold in &mut self.folds {
                fold.angle = (fold.angle + dt * fold.speed).clamp(0.0, std::f32::consts::PI);
            }
            left -= dt;
            if fresh || left <= 0.0 {
                break;
            }
        }
        self.active = self
            .folds
            .iter()
            .any(|f| f.angle > 0.0001 || f.speed.abs() > 0.001);
    }

    /// The file may only supply leg contacts. Fit a capsule to the current
    /// spine and scale its radius with the separation of the hip joints.
    pub(super) fn torso(&self, s: &Skeleton, upright: &Affine3A) -> Option<super::Collider> {
        if !self.active {
            return None;
        }
        let hips = self.hips?;
        let left = s.bone(HumanBone::LeftUpperLeg)?;
        let right = s.bone(HumanBone::RightUpperLeg)?;
        let chest = s
            .bone(HumanBone::Chest)
            .or_else(|| s.bone(HumanBone::Spine))?;
        let from = upright.transform_point3(s.at(hips));
        let to = upright.transform_point3(s.at(chest));
        Some(super::Collider {
            node: hips,
            offset: Vec3::ZERO,
            tail: None,
            radius: 0.72 * s.rest_at(left).distance(s.rest_at(right)),
            at: [(from, to); 2],
        })
    }

    pub(super) fn bend(&self, chain: usize) -> Option<(Vec3, f32)> {
        if !self.active {
            return None;
        }
        let fold = &self.folds[self.by_chain[chain]?];
        (fold.angle > 0.0001).then(|| (self.turn * Vec3::NEG_Y.cross(fold.outward), fold.angle))
    }
}
