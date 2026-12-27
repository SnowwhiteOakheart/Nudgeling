//! Things to wear on the head, made of a few simple shapes. Like the blossom
//! they find out how large the head with its hair is, so they fit everybody.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Affine3A, Quat, Vec3, vec3};

use crate::blossom::{HEAD_MIDDLE, surface};
use crate::bones::HumanBone;
use crate::model::{Model, NodeId};
use crate::rig::{Prop, PropShape};
use crate::skeleton::Skeleton;
use crate::spectacles::{Spectacles, wrap};
use crate::thing::{Place, Thing};

const DARK: [f32; 4] = [0.13, 0.13, 0.17, 1.0];
const GLASS: [f32; 4] = [0.75, 0.88, 1.0, 0.14];
const RED: [f32; 4] = [0.8, 0.18, 0.22, 1.0];
const GOLD: [f32; 4] = [1.0, 0.78, 0.24, 1.0];
const PARTY: [[f32; 4]; 2] = [[0.95, 0.42, 0.6, 1.0], [0.99, 0.86, 0.35, 1.0]];
const CUSHION: [f32; 4] = [0.42, 0.75, 0.9, 1.0];

/// Things from files are made for a figure of this height (m).
const USUAL_HEIGHT: f32 = 1.6;

/// From the head bone up to the eyes, compared to the height, as most have it.
const EYES_ABOVE: f32 = 0.0365;

/// Measures of a head in rest, in the space of the head bone. The figure looks
/// along +z, its left is +x.
#[derive(Debug, Clone)]
pub(crate) struct Head {
    pub(crate) node: NodeId,
    /// World -> head bone, in rest.
    into: Affine3A,
    pub(crate) middle: Vec3,
    pub(crate) spectacles: Spectacles,
    /// From the middle to the top and to the sides, hair included.
    top: f32,
    side: f32,
    /// Of a usual figure with a head like this.
    height: f32,
}

impl Head {
    /// `None` without a head bone.
    pub(crate) fn measure(model: &Model, skeleton: &Skeleton, height: f32) -> Option<Self> {
        let node = skeleton.bone(HumanBone::Head)?;
        // Some have a larger head than others: the eyes tell.
        let eyes_above = skeleton.bone(HumanBone::LeftEye).map_or(0.0, |eye| {
            skeleton.rest_at(eye).y - skeleton.rest_at(node).y
        });
        let height = height * (eyes_above / (height * EYES_ABOVE)).clamp(1.0, 1.8);
        let middle = skeleton.rest_at(node) + Vec3::Y * height * HEAD_MIDDLE;
        let far = |from: Vec3, way: Vec3, usual: f32| {
            surface(model, skeleton, node, from, way, height * 0.25)
                .unwrap_or(height * usual)
                .max(height * usual * 0.7)
        };
        let eye = |bone, side: f32| {
            skeleton
                .bone(bone)
                .map_or(middle + vec3(side * 0.021, 0.0, 0.045) * height, |eye| {
                    skeleton.rest_at(eye)
                })
        };
        let eyes = [eye(HumanBone::LeftEye, 1.0), eye(HumanBone::RightEye, -1.0)];
        let between = (eyes[0] + eyes[1]) * 0.5;
        let start = vec3(middle.x, between.y, middle.z);
        // Fringes hang over the face: from the eyes themselves.
        let front = (between.z - middle.z + height * 0.012)
            .max(far(start - Vec3::Y * height * 0.012, Vec3::Z, 0.05).min(height * 0.085));
        let spectacles =
            Spectacles::fit(model, skeleton, node, middle, height).unwrap_or_else(|| {
                let apart = (eyes[0].x - eyes[1].x).abs().max(height * 0.036) * 0.5;
                let radius = (apart * 0.84).min(height * 0.024);
                Spectacles {
                    centers: [1.0, -1.0].map(|side| {
                        middle + vec3(side * apart, between.y - middle.y, front + height * 0.004)
                    }),
                    radius,
                    temple: height * 0.05,
                }
            });
        Some(Self {
            node,
            into: skeleton.rest_globals[node].inverse(),
            middle,
            spectacles,
            top: far(middle, Vec3::Y, 0.09),
            // The wider side, lest one ear cup hides in the hair.
            side: far(middle, Vec3::X, 0.065).max(far(middle, Vec3::NEG_X, 0.065)),
            height,
        })
    }

    /// `name`: as in the protocol; nothing for others.
    pub(crate) fn props(&self, name: &str, globals: &[Affine3A], root: &Affine3A) -> Vec<Prop> {
        let whole = *root * globals[self.node] * self.into;
        let scale = root.transform_vector3(Vec3::Y).length();
        let mut wear = Wear {
            whole,
            unit: self.height,
            scale,
            props: Vec::new(),
        };
        match name {
            "glasses" | "glasses_gold" | "glasses_cat" => self.glasses(&mut wear, name),
            "headphones" => self.headphones(&mut wear),
            "party_hat" => self.party_hat(&mut wear),
            "top_hat" => self.top_hat(&mut wear),
            "crown" => self.crown(&mut wear),
            _ => {}
        }
        wear.props
    }

    /// Something from a file.
    pub(crate) fn wears(&self, thing: &Thing, globals: &[Affine3A], root: &Affine3A) -> Vec<Prop> {
        let place = match thing.place {
            Place::Head => self.on_top(0.0),
            Place::Eyes => {
                let [left, right] = self.spectacles.centers;
                Affine3A::from_translation((left + right) * 0.5)
            }
        };
        let size = Affine3A::from_scale(Vec3::splat(self.height / USUAL_HEIGHT));
        let transform = *root * globals[self.node] * self.into * place * size;
        thing
            .parts
            .iter()
            .map(|(mesh, color)| Prop {
                shape: PropShape::Mesh(Arc::clone(mesh)),
                transform,
                color: *color,
            })
            .collect()
    }

    /// On the head, tilted a little; how wide a hat has to be there.
    fn on_top(&self, sinks: f32) -> Affine3A {
        Affine3A::from_rotation_translation(
            Quat::from_rotation_z(-0.1) * Quat::from_rotation_x(-0.06),
            self.middle + Vec3::Y * (self.top - sinks * self.height),
        )
    }

    fn glasses(&self, wear: &mut Wear, name: &str) {
        let frame = match name {
            "glasses_gold" => GOLD,
            "glasses_cat" => [0.59, 0.13, 0.33, 1.],
            _ => DARK,
        };
        const FRAME: f32 = 0.0013;
        let h = self.height;
        let Spectacles {
            centers,
            radius,
            temple,
        } = self.spectacles;
        let x = self.middle.x;
        for (side, center) in [(1.0_f32, centers[0]), (-1.0, centers[1])] {
            let turn = wrap(side);
            let ring = (0..=32_u8).map(|i| {
                let (sin, cos) = (TAU * f32::from(i) / 32.0).sin_cos();
                let lift = if name == "glasses_cat" {
                    (cos * side).max(0.).powi(4) * 0.36
                } else {
                    0.
                };
                let corner = if name == "glasses" {
                    1. / (sin.powi(4) + cos.powi(4)).sqrt().sqrt()
                } else {
                    1.
                };
                center + turn * vec3(cos * radius * corner, (sin * corner + lift) * radius, 0.)
            });
            wear.tube(ring, FRAME, frame);
            wear.part(
                PropShape::Cylinder,
                vec3(radius * 1.97, h * 0.0006, radius * 1.97),
                turn * Quat::from_rotation_x(PI * 0.5),
                center,
                GLASS,
            );
            // Straight along the temple, then down behind the ear.
            let hinge = center + turn * vec3(side * radius * 0.96, radius * 0.28, 0.0);
            let beside = vec3(x + side * temple, hinge.y, hinge.z - radius * 0.7);
            let ear = vec3(x + side * temple, hinge.y - radius * 0.05, self.middle.z);
            let end = ear + vec3(-side * h * 0.002, -h * 0.012, -h * 0.01);
            wear.tube([hinge, beside, ear, end], FRAME * 0.85, frame);
        }
        // Arched over the nose.
        let [left, right] = [(1.0, centers[0]), (-1.0, centers[1])].map(|(side, center)| {
            center + wrap(side) * vec3(-side * radius * 0.96, radius * 0.28, 0.0)
        });
        let arch = (0..=8_u8).map(|i| {
            let share = f32::from(i) / 8.0;
            let up = (PI * share).sin() * radius * 0.16;
            left.lerp(right, share) + vec3(0.0, up, up * 0.4)
        });
        wear.tube(arch, FRAME, frame);
    }

    fn headphones(&self, wear: &mut Wear) {
        let h = self.height;
        let ears = self.middle - Vec3::Y * h * 0.012;
        let (wide, high) = (self.side + h * 0.006, self.top + h * 0.022);
        let arch = (0..=18_u8).map(|i| {
            let (sin, cos) = (PI * f32::from(i) / 18.0).sin_cos();
            // Rounder than an ellipse, as hair is wide above the ears.
            ears + vec3(cos * wide, sin.powf(0.8) * high, 0.0)
        });
        wear.tube(arch, 0.0065, DARK);
        for side in [-1., 1.] {
            let ear = |x: f32, y: f32| ears + vec3(side * wide * x, high * y, h * 0.009);
            let corners = [ear(0.24, 0.97), ear(0.81, 1.32), ear(0.88, 0.65)];
            wear.tube(corners, 0.009, DARK);
            wear.tube(
                corners.map(|p| p + Vec3::Z * h * 0.008),
                0.0045,
                [1., 0.37, 0.8, 1.],
            );
            let glow = ear(0.66, 1.02);
            wear.part(
                PropShape::Soft,
                Vec3::splat(h * 0.092),
                Quat::IDENTITY,
                glow,
                [1., 0.22, 0.72, 0.46],
            );
        }
        let mic = ears + vec3(-h * 0.019, -h * 0.027, h * 0.071);
        wear.tube(
            [
                ears - Vec3::X * wide,
                ears + vec3(-wide, -h * 0.027, h * 0.043),
                mic,
            ],
            0.0035,
            DARK,
        );
        wear.part(
            PropShape::Sphere,
            vec3(0.021, 0.012, 0.012) * h,
            Quat::IDENTITY,
            mic,
            CUSHION,
        );
        for side in [1.0_f32, -1.0] {
            let at = ears + Vec3::X * side * wide;
            let turn = Quat::from_rotation_z(PI * 0.5);
            let disc = |r: f32, d: f32| vec3(h * r, h * d, h * r);
            wear.part(PropShape::Cylinder, disc(0.05, 0.016), turn, at, DARK);
            let inside = at - Vec3::X * side * h * 0.008;
            wear.part(PropShape::Sphere, disc(0.054, 0.022), turn, inside, CUSHION);
            let outside = at + Vec3::X * side * h * 0.008;
            wear.part(PropShape::Sphere, disc(0.03, 0.01), turn, outside, CUSHION);
        }
    }

    fn party_hat(&self, wear: &mut Wear) {
        const RINGS: u8 = 14;
        let h = self.height;
        let place = self.on_top(0.014);
        for ring in 0..RINGS {
            let share = f32::from(ring) / f32::from(RINGS);
            let wide = h * 0.075 * (1.0 - share);
            let at = place.transform_point3(Vec3::Y * h * 0.11 * share);
            let turn = Quat::from_mat3a(&place.matrix3);
            let color = PARTY[usize::from(ring / 3 % 2)];
            let size = vec3(wide, h * 0.0086, wide);
            wear.part(PropShape::Cylinder, size, turn, at, color);
        }
        let tip = place.transform_point3(Vec3::Y * h * 0.112);
        let size = Vec3::splat(h * 0.02);
        wear.part(PropShape::Sphere, size, Quat::IDENTITY, tip, CUSHION);
    }

    fn top_hat(&self, wear: &mut Wear) {
        let h = self.height;
        let place = self.on_top(0.012);
        let turn = Quat::from_mat3a(&place.matrix3);
        for (wide, high, y, color) in [
            (0.135, 0.005, 0.0, DARK),
            (0.084, 0.085, 0.044, DARK),
            (0.086, 0.014, 0.01, RED),
            (0.09, 0.004, 0.087, DARK),
        ] {
            let at = place.transform_point3(Vec3::Y * h * y);
            let size = vec3(wide, high, wide) * h;
            wear.part(PropShape::Cylinder, size, turn, at, color);
        }
    }

    fn crown(&self, wear: &mut Wear) {
        const POINTS: u8 = 7;
        let h = self.height;
        let place = self.on_top(0.016);
        let around = |angle: f32, r: f32, y: f32| {
            place.transform_point3(vec3(angle.sin() * r, y, angle.cos() * r) * h)
        };
        for y in [0.0, 0.007, 0.014] {
            let ring = (0..=24_u8).map(|i| around(TAU * f32::from(i) / 24.0, 0.04, y));
            wear.tube(ring, 0.0045, GOLD);
        }
        let turn = Quat::from_mat3a(&place.matrix3);
        for point in 0..POINTS {
            let angle = TAU * f32::from(point) / f32::from(POINTS);
            let half = TAU / f32::from(POINTS) * 0.42;
            let tip = around(angle, 0.044, 0.044);
            wear.tube(
                [
                    around(angle - half, 0.04, 0.014),
                    tip,
                    around(angle + half, 0.04, 0.014),
                ],
                0.0036,
                GOLD,
            );
            wear.part(PropShape::Sphere, Vec3::splat(h * 0.012), turn, tip, GOLD);
            let gem = around(angle, 0.0445, 0.007);
            let color = if point % 2 == 0 { RED } else { CUSHION };
            let facing = turn * Quat::from_rotation_y(angle) * Quat::from_rotation_z(PI * 0.25);
            wear.part(
                PropShape::Cube,
                vec3(0.015, 0.015, 0.006) * h,
                facing,
                gem,
                GOLD,
            );
            wear.part(
                PropShape::Cube,
                vec3(0.011, 0.011, 0.01) * h,
                facing,
                gem,
                color,
            );
            wear.part(
                PropShape::Sphere,
                Vec3::splat(h * 0.009),
                turn,
                around(angle, 0.043, 0.029),
                color,
            );
            wear.tube(
                [
                    around(angle - half, 0.04, 0.014),
                    around(angle, 0.042, 0.022),
                    around(angle + half, 0.04, 0.014),
                ],
                0.002,
                GOLD,
            );
        }
    }
}

/// Collects the parts, given in rest at the place of the head.
struct Wear {
    whole: Affine3A,
    /// Height of the figure in rest, unit of the thickness of tubes.
    unit: f32,
    scale: f32,
    props: Vec<Prop>,
}

impl Wear {
    fn part(&mut self, shape: PropShape, size: Vec3, turn: Quat, at: Vec3, color: [f32; 4]) {
        self.props.push(Prop {
            shape,
            transform: self.whole * Affine3A::from_scale_rotation_translation(size, turn, at),
            color,
        });
    }

    fn tube(&mut self, points: impl IntoIterator<Item = Vec3>, radius: f32, color: [f32; 4]) {
        let points = points.into_iter();
        self.props.push(Prop {
            shape: PropShape::Tube {
                points: points.map(|p| self.whole.transform_point3(p)).collect(),
                radius: radius * self.unit * self.scale,
            },
            transform: Affine3A::IDENTITY,
            color,
        });
    }
}
