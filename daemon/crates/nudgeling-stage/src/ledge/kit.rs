//! Peg, hammer and rope for getting down from a window. Only shows what a
//! [`LedgeTrip`] is doing.

use std::f32::consts::TAU;

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropShape};

use super::rope::Rope;
use super::trip::{LedgeTrip, ROPE_FLIES_S, Step};
use crate::geom::{lerp, smoothstep};
use crate::space::Space;

const PEG_COLOR: [f32; 3] = [0.72, 0.5, 0.3];
const HANDLE_COLOR: [f32; 3] = [0.6, 0.4, 0.22];
const IRON_COLOR: [f32; 3] = [0.42, 0.45, 0.5];
const ROPE_COLOR: [f32; 3] = [0.93, 0.78, 0.48];
/// Sizes in body heights.
const HAMMER_REACH: f32 = 0.16;
const HANDLE_WIDTH: f32 = 0.024;
const ROPE_WIDTH: f32 = 0.011;
const PEG_WIDTH: f32 = 0.032;
const ROPE_SPARE: f32 = 0.22;
const PEG_TILT: f32 = 0.22;
/// From the top of the peg to the knot.
const KNOT: f32 = 0.022;
/// Loose rope and peg are gone after this long (s).
const FADE_S: (f32, f32) = (0.9, 1.5);
/// Corners of the loop around the peg.
const LOOP_POINTS: u8 = 16;

#[derive(Debug, Clone, Default)]
pub struct AbseilKit {
    rope: Option<Rope>,
    props: Vec<Prop>,
    loose_time: f32,
}

impl AbseilKit {
    /// What is to be drawn now.
    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    pub fn put_away(&mut self) {
        *self = Self::default();
    }

    /// Follows `trip` on the window whose seat is at `seat` (desktop pixels).
    /// `hand`: where its right hand is.
    pub fn follow(
        &mut self,
        trip: &LedgeTrip,
        seat: Vec2,
        floor_y: f32,
        hand: Vec2,
        space: &Space,
        delta: f32,
    ) {
        if !trip.has_kit() {
            self.put_away();
            return;
        }
        if trip.is_rope_loose() {
            self.loose_time += delta;
        }
        let alpha = 1.0 - smoothstep(FADE_S.0, FADE_S.1, self.loose_time);
        // Meters per body height.
        let size = trip.height / space.pixels_per_meter();
        let peg = seat + trip.peg_top();
        let knot = peg + vec2(0.0, KNOT * trip.height);
        self.props.clear();
        self.props.push(self::peg(trip, seat, peg, size, space));
        if trip.step == Step::Hammer && trip.hand_weight > 0.6 {
            self.props.extend(hammer(trip, hand, peg, size, space));
        }
        if (!trip.is_rope_loose() && trip.step > Step::Tie)
            || (trip.step == Step::Tie && trip.time > 0.6)
        {
            self.props.push(tube(
                circle(space.screen_to_world(knot, 0.0), size),
                ROPE_WIDTH * 0.8 * size,
            ));
        }
        if trip.step >= Step::Tie {
            let length = floor_y - seat.y + ROPE_SPARE * trip.height;
            let rope = self.rope.get_or_insert_with(|| Rope::new(knot, length));
            move_rope(rope, trip, seat, floor_y, hand, knot, delta);
            let points: Vec<Vec3> = rope
                .points
                .iter()
                .map(|p| space.screen_to_world(*p, 0.02))
                .collect();
            // Wind a second strand around the simulated centreline.
            let mut braid = Vec::new();
            let mut distance = 0.;
            for segment in points.windows(2) {
                let d = segment[1] - segment[0];
                let across = d.cross(Vec3::Z).normalize_or(Vec3::X);
                let length = d.length();
                for j in 0..8u8 {
                    let t = f32::from(j) / 8.;
                    let angle = (distance + length * t) * TAU / (size * 0.035).max(0.0001);
                    braid.push(
                        segment[0]
                            + d * t
                            + (Vec3::Z * angle.cos() + across * angle.sin()) * size * 0.005,
                    );
                }
                distance += length;
            }
            self.props.push(tube(points, ROPE_WIDTH * 0.5 * size));
            if braid.len() > 1 {
                self.props.push(solid(
                    [0.48, 0.23, 0.12],
                    PropShape::Tube {
                        points: braid,
                        radius: size * 0.0027,
                    },
                    Affine3A::IDENTITY,
                ));
            }
            if !trip.is_rope_loose() {
                let center = space.screen_to_world(knot, 0.025);
                let clip = (0..=20u8)
                    .map(|i| {
                        let (s, c) = (TAU * f32::from(i) / 20.).sin_cos();
                        center + vec3(s * 0.019, c * 0.034 - 0.019, 0.) * size
                    })
                    .collect();
                self.props.push(solid(
                    [0.34, 0.72, 0.82],
                    PropShape::Tube {
                        points: clip,
                        radius: 0.005 * size,
                    },
                    Affine3A::IDENTITY,
                ));
                self.props.push(solid(
                    IRON_COLOR,
                    PropShape::Cylinder,
                    Affine3A::from_scale_rotation_translation(
                        vec3(0.014, 0.03, 0.014) * size,
                        Quat::IDENTITY,
                        center + vec3(0.018, -0.02, 0.) * size,
                    ),
                ));
            }
        }
        if alpha <= 0.0 {
            self.props.clear();
        }
        for prop in &mut self.props {
            prop.color[3] = alpha;
        }
    }
}

fn solid([r, g, b]: [f32; 3], shape: PropShape, transform: Affine3A) -> Prop {
    Prop {
        shape,
        transform,
        color: [r, g, b, 1.0],
    }
}

fn tube(points: Vec<Vec3>, radius: f32) -> Prop {
    solid(
        ROPE_COLOR,
        PropShape::Tube { points, radius },
        Affine3A::IDENTITY,
    )
}

/// Around the peg, seen from the side.
fn circle(center: Vec3, size: f32) -> Vec<Vec3> {
    let radius = (PEG_WIDTH * 0.45 + ROPE_WIDTH * 0.8) * size;
    (0..=LOOP_POINTS)
        .map(|i| {
            let (sin, cos) = (TAU * f32::from(i) / f32::from(LOOP_POINTS)).sin_cos();
            center + vec3(cos, 0.0, sin) * radius
        })
        .collect()
}

/// Only what sticks out of the window frame.
fn peg(trip: &LedgeTrip, seat: Vec2, peg: Vec2, size: f32, space: &Space) -> Prop {
    let out = (seat.y - peg.y) / space.pixels_per_meter();
    let transform = Affine3A::from_scale_rotation_translation(
        vec3(PEG_WIDTH * size, out, PEG_WIDTH * size),
        Quat::from_rotation_z(trip.side * PEG_TILT),
        space.screen_to_world(peg, 0.0) - Vec3::Y * out * 0.5,
    );
    solid(PEG_COLOR, PropShape::Cylinder, transform)
}

fn hammer(trip: &LedgeTrip, hand: Vec2, peg: Vec2, size: f32, space: &Space) -> Vec<Prop> {
    // The head meets the peg, whatever the arms can reach.
    let way = peg - vec2(trip.side * 0.01, 0.025) * trip.height - hand;
    let hits = (way.x * trip.side).atan2(-way.y);
    let whole = Affine3A::from_scale_rotation_translation(
        Vec3::splat(size),
        Quat::from_rotation_z(-trip.side * lerp(hits, 0.1, trip.hammer_raised())),
        space.screen_to_world(hand, 0.04),
    );
    let part = |scale: Vec3, y: f32| {
        whole * Affine3A::from_scale_rotation_translation(scale, Quat::IDENTITY, Vec3::Y * y)
    };
    let handle = part(
        vec3(HANDLE_WIDTH, HAMMER_REACH + 0.03, HANDLE_WIDTH),
        HAMMER_REACH * 0.5,
    );
    let head = part(vec3(0.085, 0.045, 0.045), HAMMER_REACH);
    vec![
        solid(HANDLE_COLOR, PropShape::Cylinder, handle),
        solid(IRON_COLOR, PropShape::Cube, head),
        solid(
            [0.28, 0.13, 0.08],
            PropShape::Cylinder,
            part(vec3(0.029, 0.072, 0.029), 0.021),
        ),
        solid(
            [0.96, 0.63, 0.21],
            PropShape::Cylinder,
            part(vec3(0.031, 0.011, 0.031), 0.057),
        ),
        solid(
            [0.25, 0.29, 0.34],
            PropShape::Cylinder,
            part(vec3(0.032, 0.023, 0.032), 0.132),
        ),
        solid(
            [0.75, 0.79, 0.84],
            PropShape::Cylinder,
            whole
                * Affine3A::from_scale_rotation_translation(
                    vec3(0.052, 0.018, 0.052),
                    Quat::from_rotation_z(TAU * 0.25),
                    vec3(trip.side * 0.047, HAMMER_REACH, 0.),
                ),
        ),
        solid(
            [0.92, 0.65, 0.28],
            PropShape::Sphere,
            whole
                * Affine3A::from_scale_rotation_translation(
                    Vec3::splat(0.017),
                    Quat::IDENTITY,
                    vec3(0., HAMMER_REACH, 0.023),
                ),
        ),
    ]
}

fn move_rope(
    rope: &mut Rope,
    trip: &LedgeTrip,
    seat: Vec2,
    floor_y: f32,
    hand: Vec2,
    knot: Vec2,
    delta: f32,
) {
    rope.corner = seat + vec2(trip.edge_x, 0.0);
    rope.side = trip.side;
    rope.floor_y = floor_y;
    rope.top = (!trip.is_rope_loose()).then_some(knot);
    let flies = trip.step > Step::Throw || (trip.step == Step::Throw && trip.time >= ROPE_FLIES_S);
    if !flies {
        rope.held = Some(hand);
    } else if rope.coiled {
        rope.throw(vec2(trip.side * 420.0, -420.0));
    } else {
        let grips = trip.hand_weight > 0.9 && trip.step >= Step::Swing && !trip.is_rope_loose();
        rope.held = grips.then(|| seat + trip.hold_point());
    }
    rope.step(delta);
}
