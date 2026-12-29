//! The mat it does yoga and meditates on: rolls out below it and up again.

use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Quat, Vec3, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::FloorPose;

use crate::controller::Controller;
use crate::geom::{move_toward, smoothstep};

/// Seconds until it lies there.
const ROLLS_S: f32 = 0.9;
/// Length, thickness and depth in body heights.
const SIZE: Vec3 = vec3(1.16, 0.012, 0.44);
/// Radius of the roll with all of it and with nothing on it.
const ROLL: (f32, f32) = (0.05, 0.014);
const COLOR: [f32; 4] = [0.36, 0.62, 0.66, 1.0];
const EDGE: [f32; 4] = [0.27, 0.49, 0.55, 1.0];

/// See the module.
#[derive(Debug, Default)]
pub struct Mat {
    share: f32,
    place: Vec3,
}

impl Mat {
    /// One frame.
    pub fn update(&mut self, delta: f32, c: &Controller) {
        let is_on = matches!(
            c.floor_pose(),
            Some(FloorPose::Yoga | FloorPose::Meditation)
        );
        if is_on && self.share <= 0.0 {
            self.place = c.ground();
        }
        let to = if is_on && c.visible { 1.0 } else { 0.0 };
        self.share = move_toward(self.share, to, delta / ROLLS_S);
    }

    /// It rolls out or up.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.share > 0.0 && self.share < 1.0
    }

    /// What is to be drawn.
    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        if self.share <= 0.0 {
            return Vec::new();
        }
        let height = c.rig().height();
        let share = smoothstep(0.0, 1.0, self.share);
        let size = SIZE * height;
        let left = self.place - Vec3::X * size.x * 0.5;
        let length = (size.x * share).max(0.001);
        let mut props = vec![Prop {
            shape: PropShape::Cube,
            transform: Affine3A::from_scale_rotation_translation(
                vec3(length, size.y, size.z),
                Quat::IDENTITY,
                left + vec3(length * 0.5, -size.y * 0.5, 0.0),
            ),
            color: COLOR,
        }];
        if self.share < 1.0 {
            let radius = (ROLL.0 + (ROLL.1 - ROLL.0) * share) * height;
            props.push(Prop {
                shape: PropShape::Cylinder,
                transform: Affine3A::from_scale_rotation_translation(
                    vec3(2.0 * radius, size.z, 2.0 * radius),
                    Quat::from_rotation_x(FRAC_PI_2),
                    left + vec3(length, radius - size.y, 0.0),
                ),
                color: EDGE,
            });
        }
        props
    }
}

#[cfg(test)]
mod tests {
    use glam::vec2;

    use super::*;
    use crate::test_rig::controller;

    #[test]
    fn lies_there_only_for_yoga() {
        let mut c = controller();
        let mut mat = Mat::default();
        let mut after = |c: &mut Controller, pose| {
            c.lie_on_floor(vec2(c.anchor.x, c.anchor.y), pose);
            for _ in 0..120 {
                c.update(1.0 / 60.0);
                mat.update(1.0 / 60.0, c);
            }
            mat.props(c).len()
        };
        assert_eq!(after(&mut c, FloorPose::Yoga), 1);
        assert_eq!(after(&mut c, FloorPose::Meditation), 1);
        assert_eq!(after(&mut c, FloorPose::Back), 0);
    }
}
