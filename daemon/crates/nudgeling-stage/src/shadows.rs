//! Soft shadows where the figure touches the floor or a window. They lie flat
//! before the desktop, just behind the figure.

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::FloorPose;

use crate::controller::Controller;
use crate::geom::smoothstep;

/// Darkness in the middle of a shadow by day; evenings have softer ones.
const STRENGTH: f32 = 0.42;
const IN_THE_EVENING: f32 = 0.65;
/// Behind the figure, in body heights.
const BEHIND: f32 = -0.12;
/// Ankles of a standing figure, and where a foot has no shadow any more.
const ANKLE: f32 = 0.06;
const TOO_HIGH: f32 = 0.24;

/// An ellipse on the desktop: middle, half its size (body heights), how dark.
type Spot = (Vec2, Vec2, f32);

/// The shadows of the figure as it was posed last. `evening`: see
/// [`Ambience`](crate::light::Ambience).
#[must_use]
pub fn props(c: &Controller, evening: f32) -> Vec<Prop> {
    if !c.visible {
        return Vec::new();
    }
    let dark = STRENGTH * (1.0 - (1.0 - IN_THE_EVENING) * evening);
    let height = c.height_px();
    let depth = BEHIND * c.rig().height();
    let place = |(at, half, share): Spot| {
        let [low, high] =
            [-1.0, 1.0].map(|s| c.space.screen_to_world(at + half * height * s, depth));
        let size = (high - low).abs();
        Prop {
            shape: PropShape::Soft,
            transform: Affine3A::from_scale_rotation_translation(
                vec3(size.x, size.y, 1.0),
                Quat::IDENTITY,
                (low + high) * 0.5,
            ),
            color: [0.0, 0.0, 0.0, dark * share],
        }
    };
    spots(c, height)
        .into_iter()
        .filter(|(_, _, share)| *share > 0.01)
        .map(place)
        .collect()
}

fn spots(c: &Controller, height: f32) -> Vec<Spot> {
    let to_side = |x: f32| vec2(x * height, 0.0);
    let is_upright = match c.floor_pose() {
        Some(FloorPose::Yoga) => return feet(c, height),
        pose => pose == Some(FloorPose::Meditation),
    };
    if is_upright {
        return vec![(c.anchor, vec2(0.27, 0.035), 1.0)];
    }
    if c.lies_on_window() {
        let ahead = c.lies_towards();
        return vec![(c.anchor + to_side(ahead * 0.06), vec2(0.4, 0.035), 1.0)];
    }
    if let Some((touch, half)) = c.leans_at() {
        let mut all = vec![(touch, vec2(0.035, half / height * 1.25), 0.85)];
        if c.sits_on_floor() {
            let away = (c.anchor.x - touch.x).signum();
            all.push((c.anchor + to_side(away * 0.14), vec2(0.33, 0.035), 1.0));
        } else {
            all.extend(feet(c, height));
        }
        return all;
    }
    if c.is_at_rest() {
        return vec![(c.seat_px(), vec2(0.17, 0.032), 1.0)];
    }
    if c.is_seat_bound() && !c.is_on_the_way() {
        return Vec::new();
    }
    feet(c, height)
}

/// Below each foot, fainter the higher it is, and a wide one below the body.
fn feet(c: &Controller, height: f32) -> Vec<Spot> {
    let layout = &c.space.layout;
    let floor = layout.walk_height(layout.index_at(c.anchor), c.anchor.x);
    let Some(feet) = c.rig().feet() else {
        return Vec::new();
    };
    let near = |up: f32| 1.0 - smoothstep(0.0, TOO_HIGH, up);
    let up = |y: f32| (floor - y) / height;
    let mut all: Vec<Spot> = feet
        .map(|foot: Vec3| {
            let at = c.space.world_to_screen(foot);
            let up = (up(at.y) - ANKLE).max(0.0);
            (vec2(at.x, floor), vec2(0.075, 0.022) * (1.0 + up), near(up))
        })
        .into();
    all.push((
        vec2(c.anchor.x, floor),
        vec2(0.17, 0.034),
        0.5 * near(up(c.anchor.y).max(0.0)),
    ));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller;

    #[test]
    fn shadows_stay_flat_and_faint() {
        let mut c = controller();
        c.update(0.1);
        let day = props(&c, 0.0);
        let evening = props(&c, 1.0);
        for (d, e) in day.iter().zip(&evening) {
            assert!(d.transform.is_finite() && d.color[3] <= STRENGTH);
            assert!(e.color[3] < d.color[3], "softer light, softer shadows");
        }
        c.visible = false;
        assert!(props(&c, 0.0).is_empty());
    }
}
