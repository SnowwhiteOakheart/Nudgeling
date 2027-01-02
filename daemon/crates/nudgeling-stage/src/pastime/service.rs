//! Both stages see the same tabletop point in desktop pixels. Each builds its
//! own half of the table: whoever spoke last lies in front with its window, and
//! would cover the cup or the table of the other. Each stage takes its own cup
//! up to its mouth, the host pours for both.
use super::{AHEAD, BRASS, Body, CUP, PALM, Pose, TEA, blend, part, placed_cup, sips, tea};
use crate::{controller::Controller, geom::smoothstep};
use glam::{Affine3A, Quat, Vec2, Vec3, vec3};
use nudgeling_figure::rig::{Grip, Prop, PropShape};
use std::f32::consts::PI;

pub(super) const SECOND_POUR: f32 = 2.35;
const SPOUT: Vec3 = vec3(0.113, 0.049, 0.);
const HANDLE: Vec3 = vec3(-0.084, 0.013, 0.);
/// How far its half of a shared table goes beyond the middle, where the
/// armchair of the other one may end. The saucers begin behind it.
const OVERLAPS: f32 = 0.03;
const PORCELAIN: [f32; 4] = [0.19, 0.18, 0.37, 1.];

pub(super) struct Seat {
    frame: Body,
    depth: f32,
    shared: bool,
    guest: bool,
    side: f32,
}

impl Seat {
    pub(super) fn new(c: &Controller, table: Option<Vec2>, visitor: bool) -> Self {
        let h = c.height_px();
        let shared = table.is_some();
        let center = table.unwrap_or_else(|| {
            let y = if c.seated_on().is_some() {
                c.seat_px().y - h * 0.087
            } else {
                c.anchor.y - h * 0.452
            };
            Vec2::new(c.anchor.x, y)
        });
        let pixels = if shared {
            ((center.x - c.anchor.x).abs() * 4.).clamp(h * 0.65, h * 1.45)
        } else {
            h
        };
        let z = c.rig().height() * 0.245;
        let top = c.space.screen_to_world(center, z);
        let scale = (c.space.screen_to_world(center + Vec2::X * pixels, z) - top).length();
        let depth = if c.seated_on().is_some() {
            0.105
        } else {
            (c.anchor.y - center.y) / pixels
        };
        let guest = visitor && shared;
        let toward = if center.x < c.anchor.x { -1. } else { 1. };
        Self {
            frame: Body {
                frame: part(Vec3::splat(scale), Quat::IDENTITY, top),
                height: scale,
            },
            depth,
            shared,
            guest,
            side: if guest { -toward } else { toward },
        }
    }

    pub(super) fn serve(
        &self,
        body: &Body,
        time: f32,
        out: f32,
        design: usize,
        props: &mut Vec<Prop>,
    ) -> Pose {
        let local = |p| body.frame.inverse().transform_point3(self.frame.at(p));
        let own = if self.shared { -0.103 } else { 0.053 };
        let delay = if self.shared { SECOND_POUR } else { 0. };
        let drink = (time - delay).max(0.);
        let pour = if self.guest { time } else { time - delay };
        let saucer = local(Vec3::X * (if self.guest { -own } else { own }) * self.side);
        let cup = placed_cup(saucer, drink);
        let mut pose = drinking_pose(saucer, cup, drink);
        // Keep sleeves and fingers behind the rim until the pot is down.
        let take = smoothstep(3.85, 4.48, drink);
        let mut waits = saucer + vec3(-0.072, 0.018, -0.104);
        if self.guest {
            // A smaller visitor can have the tabletop at chest height.
            // Keep both hands in the lap until it is time to lift the cup.
            pose.left = vec3(0.095, -0.31, 0.115);
            waits = vec3(-0.095, -0.31, 0.115);
        }
        let holds = (pose.right, pose.grips[0].unwrap_or(resting(-1.)));
        let (right, grip) = blend((waits, resting(-1.)), holds, take);
        pose.right = right;
        pose.grips[0] = Some(grip);
        let fill = smoothstep(1.46, 2.66, pour);
        if !self.guest {
            let (pot, weight) = pot_at(time, delay, own, self.side, out);
            let spout = pot.transform_point3(SPOUT);
            // Around the handle from outside, with the wrist behind it.
            let palm = self
                .frame
                .frame
                .transform_vector3(pot.transform_vector3(Vec3::X));
            let palm = body
                .frame
                .inverse()
                .transform_vector3(palm)
                .normalize_or(Vec3::X);
            let hand = local(pot.transform_point3(HANDLE)) - Vec3::Z * PALM.x - palm * PALM.y;
            let rest = saucer + vec3(0.068 * self.side, 0.018, -0.104);
            let around = Grip {
                fingers: Vec3::Z,
                palm,
                weight: 1.0,
                curl: 1.0,
            };
            let is_left = self.side < 0.;
            let active = if is_left {
                &mut pose.left
            } else {
                &mut pose.right
            };
            let grip = &mut pose.grips[usize::from(is_left)];
            let before = (*active, grip.unwrap_or(around));
            let (at, holds) = blend(before, (hand, around), weight);
            *active = at;
            *grip = Some(holds);
            if weight > 0. {
                let other = if self.side > 0. {
                    &mut pose.left
                } else {
                    &mut pose.right
                };
                *other = other.lerp(rest, weight);
                pose.looks_at = Some(local(spout));
                pose.lean = 0.13 * weight;
            }
            self.pot(pot, props);
            let (x, t) = if self.shared && time < 3.25 {
                (-own, time)
            } else {
                (own, pour)
            };
            let flow = smoothstep(1.4, 1.64, t) * (1. - smoothstep(2.52, 2.77, t));
            if flow > 0. {
                let target = vec3(x * self.side, 0.059, 0.);
                let stream = (0..=12u8).map(|i| {
                    let u = f32::from(i) / 12.;
                    let p = spout.lerp(target, u);
                    p.with_y(spout.y + (target.y - spout.y) * u * u)
                });
                props.push(self.frame.tube(stream, 0.005 * flow, TEA));
            }
        }
        props.extend(tea(body, drink, out, design, saucer, fill));
        pose
    }

    /// The table, of a shared one only the half on its own side. `out`: how
    /// large it is.
    pub(super) fn table(&self, out: f32, props: &mut Vec<Prop>) {
        let w = if self.shared { 0.744 } else { 0.49 };
        let wood = [0.43, 0.215, 0.16, 1.];
        let edge = [0.25, 0.12, 0.13, 1.];
        let frame = Affine3A::from_scale(Vec3::splat(out));
        let mut add = |shape, size, at, color| {
            props.push(
                self.frame
                    .prop(shape, frame * part(size, Quat::IDENTITY, at), color),
            )
        };
        // Of the guest the side is its own, of the host that of the guest.
        let own = if self.guest { self.side } else { -self.side };
        // Its width and its middle.
        let board = |w: f32| {
            if self.shared {
                (w * 0.5 + OVERLAPS, (w * 0.25 - OVERLAPS * 0.5) * own)
            } else {
                (w, 0.)
            }
        };
        let (wide, middle) = board(w);
        for (y, d, tint) in [
            (-0.016, 0.029, wood),
            (-0.034, 0.007, BRASS),
            (-0.044, 0.014, edge),
        ] {
            add(
                PropShape::Cube,
                vec3(wide, d, 0.238),
                vec3(middle, y, 0.),
                tint,
            );
        }
        let (wide, middle) = board(w * 0.45);
        add(
            PropShape::Cube,
            vec3(wide, 0.004, 0.244),
            Vec3::X * middle,
            PORCELAIN,
        );
        for s in [-1., 1.] {
            if self.shared && s != own {
                continue;
            }
            add(
                PropShape::Cube,
                vec3(0.007, 0.005, 0.245),
                Vec3::X * s * w * 0.205,
                BRASS,
            );
            for z in [-0.079, 0.079] {
                let foot = vec3(s * (w * 0.5 - 0.042), 0., z);
                let len = (self.depth - 0.046).max(0.01);
                add(
                    PropShape::Cylinder,
                    vec3(0.031, len, 0.031),
                    foot - Vec3::Y * (0.046 + len * 0.5),
                    wood,
                );
                for y in [0.065, self.depth - 0.014] {
                    add(
                        PropShape::Cylinder,
                        vec3(0.038, 0.015, 0.038),
                        foot - Vec3::Y * y,
                        BRASS,
                    );
                }
            }
        }
    }

    fn pot(&self, pot: Affine3A, props: &mut Vec<Prop>) {
        for (shape, w, h, y, color) in [
            (PropShape::Sphere, 0.137, 0.113, 0., PORCELAIN),
            (PropShape::Cylinder, 0.078, 0.012, -0.053, BRASS),
            (PropShape::Cylinder, 0.092, 0.009, 0.044, BRASS),
            (PropShape::Sphere, 0.091, 0.029, 0.05, CUP),
            (PropShape::Sphere, 0.024, 0.022, 0.071, BRASS),
        ] {
            props.push(self.frame.prop(
                shape,
                pot * part(vec3(w, h, w), Quat::IDENTITY, Vec3::Y * y),
                color,
            ));
        }
        let p = |v| pot.transform_point3(v);
        let scale = pot.transform_vector3(Vec3::Y).length();
        let handle = (0..=20u8).map(|i| {
            let (s, c) = (PI * f32::from(i) / 20.).sin_cos();
            p(vec3(-0.048 - 0.042 * s, 0.038 * c, 0.))
        });
        props.push(self.frame.tube(handle, 0.008 * scale, BRASS));
        let neck = vec3(0.084, 0.008, 0.);
        props.push(self.frame.tube(
            [p(vec3(0.045, -0.021, 0.)), p(neck)],
            0.018 * scale,
            PORCELAIN,
        ));
        props.push(self.frame.tube([p(neck), p(SPOUT)], 0.012 * scale, CUP));
        props.push(
            self.frame
                .tube([p(neck.lerp(SPOUT, 0.8)), p(SPOUT)], 0.013 * scale, BRASS),
        );
        for a in [0., PI * 0.5] {
            props.push(self.frame.prop(
                PropShape::Sphere,
                pot * part(
                    vec3(0.012, 0.054, 0.009),
                    Quat::from_rotation_z(a),
                    Vec3::Z * 0.067,
                ),
                BRASS,
            ));
        }
    }
}

fn pot_at(t: f32, delay: f32, own: f32, side: f32, out: f32) -> (Affine3A, f32) {
    let last = t - delay;
    let reach = smoothstep(0.46, 0.93, t) * (1. - smoothstep(3.57, 4.15, last));
    let up = smoothstep(0.85, 1.45, t) * (1. - smoothstep(2.78, 3.7, last));
    let tilt = |time| smoothstep(1.15, 1.57, time) * (1. - smoothstep(2.61, 3., time));
    let angle = -0.93 * tilt(t).max(tilt(last));
    let target = if delay > 0. {
        -own + 2. * own * smoothstep(2.8, 3.65, t)
    } else {
        own
    };
    let home = vec3(own - 0.183, 0.061, 0.);
    let raised = vec3(target - 0.113, 0.187, 0.);
    let pos = home.lerp(raised, up);
    let turn = if side < 0. {
        Quat::from_rotation_y(PI)
    } else {
        Quat::IDENTITY
    };
    (
        part(
            Vec3::splat(out),
            turn * Quat::from_rotation_z(angle),
            pos.with_x(pos.x * side),
        ),
        reach,
    )
}

/// A hand that lies on the table or in the lap.
fn resting(side: f32) -> Grip {
    Grip {
        fingers: vec3(-0.25 * side, 0., 1.).normalize(),
        palm: Vec3::NEG_Y,
        weight: 1.,
        curl: 0.2,
    }
}

/// The right hand closes around the handle of the cup and comes round to the
/// front with it, or it would be in its own face.
pub(super) fn around_cup(cup: Affine3A, time: f32) -> (Vec3, Grip) {
    const HANDLE: Vec3 = vec3(-0.043, 0., 0.);
    let (sin, cos) = (0.3 + 0.5 * sips(time)).sin_cos();
    let grip = Grip {
        fingers: cup.transform_vector3(vec3(sin, 0., cos)),
        palm: cup.transform_vector3(vec3(cos, 0., -sin)),
        weight: 1.,
        curl: 1.,
    };
    let at = cup.transform_point3(HANDLE);
    (at - grip.fingers * PALM.x - grip.palm * PALM.y, grip)
}

pub(super) fn drinking_pose(saucer: Vec3, cup: Affine3A, time: f32) -> Pose {
    let (right, holds) = around_cup(cup, time);
    Pose {
        left: saucer + vec3(0.078, 0.018, -0.102),
        right,
        looks_at: if sips(time) > 0. {
            Some(AHEAD)
        } else {
            Some(saucer)
        },
        lean: 0.04,
        grips: [Some(holds), Some(resting(1.))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pours_for_the_guest_first_from_either_side_then_sets_the_pot_down() {
        for side in [-1., 1.] {
            let pot = |t| pot_at(t, SECOND_POUR, -0.103, side, 1.).0;
            for (time, x) in [(2., 0.103), (2. + SECOND_POUR, -0.103)] {
                let tip = pot(time).transform_point3(SPOUT);
                assert!((tip.x - x * side).abs() < 0.008);
                assert!(tip.y > 0.06);
                assert_eq!(sips((time - SECOND_POUR).max(0.)), 0.);
            }
            assert_eq!(pot(0.), pot(SECOND_POUR + 4.5));
        }
    }
}
