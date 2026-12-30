//! Snowwhite Oakheart's VRoid rig. Idle wing timing and axes ported from
//! OtakuSoul's wingIdle.ts, on top of the clips in her file (see `wings`).
//! Feather springs still run after the hinges.

use crate::{
    HumanBone as B, Model,
    ease::{lerp, smoothstep},
    model::NodeId,
    rng::Rng,
    skeleton::Skeleton,
    wings::{Wings, Wish},
};
use glam::{Quat, Vec3};

// (elapsed seconds, sweep in degrees, lift in degrees)
const KEYS: [(f32, f32, f32); 5] = [
    (0.0, 0.0, 0.0),
    (0.6, 8.0, 2.0),
    (1.25, -13.0, -3.0),
    (2.35, 5.0, 1.5),
    (3.0, 0.0, 0.0),
];

/// Standing around, the wings stay open and folded this long (s).
const OPEN_S: (f32, f32) = (35.0, 60.0);
const FOLDED_S: (f32, f32) = (20.0, 35.0);

/// The skirt is fitted to thighs that point aside this far (radians).
const FITS_OPEN: f32 = 0.1;
/// ... and down this far
const FITS_DOWN: f32 = 0.15;
/// ... and up this far, crossed
const FITS_UP: f32 = 0.12;
/// ... and goes aside so far from there.
const MOST_OPEN: f32 = 0.6;
/// Radians for each metre that it is higher on the knees.
const SAGS: f32 = 6.0;

#[derive(Debug, Clone)]
pub(crate) struct Costume {
    /// Older files of her have no clips.
    wings: Option<Wings>,
    /// Folded for a while although there is no reason, and for how long yet.
    folds: bool,
    until_change: f32,
    roots: [NodeId; 2],
    panels: Vec<Panel>,
    thighs: [NodeId; 2],
    knees: [NodeId; 2],
    rng: Rng,
    // A negative time counts down the idle interval. A positive time
    // completes the stroke even if speech or another activity starts.
    time: f32,
}

/// A fold's fitted position relative to the seat, in model space.
#[derive(Debug, Clone)]
struct Panel {
    id: NodeId,
    at: Vec3,
    turn: Quat,
    /// The thigh it lies on, and how far it goes along with that.
    side: usize,
    follows: f32,
    /// So much higher it lies on a knee that points aside (m).
    lift: f32,
    /// Tucked under the seat, whatever the legs do.
    is_back: bool,
    is_side: bool,
}

impl Costume {
    pub(crate) fn new(model: &Model, skeleton: &Skeleton) -> Option<Self> {
        let find = |name: &str| model.nodes.iter().position(|n| n.name == name);
        let roots = [
            find("Snowwhite_Wing_Root.L")?,
            find("Snowwhite_Wing_Root.R")?,
        ];
        let mut rng = Rng::default();
        let thighs = [
            skeleton.bone(B::LeftUpperLeg)?,
            skeleton.bone(B::RightUpperLeg)?,
        ];
        let knees = [
            skeleton.bone(B::LeftLowerLeg)?,
            skeleton.bone(B::RightLowerLeg)?,
        ];
        let seat = (skeleton.rest_at(thighs[0]) + skeleton.rest_at(thighs[1])) * 0.5;
        // Fitted to this costume. The first row wraps the hips. The second
        // carries the hem over the knees and tucks the back under the seat.
        // Angles in degrees, offsets in metres relative to the hip hinge.
        let mut panels = Vec::new();
        for (id, node) in model.nodes.iter().enumerate() {
            let Some((_, part)) = node.name.split_once("_Skirt") else {
                continue;
            };
            let Some((row, _)) = part.split_once('_') else {
                continue;
            };
            let (bend, fold, dy, dz): (f32, f32, _, _) = match row {
                "Front1" => (68., 0., 0., 0.),
                "Front2" => (68., 94., -0.095, 0.245),
                "Side1" => (60., 0., 0., 0.),
                "Side2" => (60., 10., -0.07, 0.155),
                "Back1" => (80., 0., 0., 0.),
                "Back2" => (80., -12., 0.115, 0.),
                _ => continue,
            };
            // How far they go aside with the thigh, and up onto bent knees.
            let (follows, lift) = match row {
                "Front1" => (0.6, 0.0),
                "Front2" => (0.85, 0.08),
                "Side1" => (0.7, 0.03),
                "Side2" => (1.0, 0.12),
                "Back1" => (0.2, 0.0),
                _ => (0.45, 0.0),
            };
            let mut at = Quat::from_rotation_x(-bend.to_radians()) * (skeleton.rest_at(id) - seat);
            at.x *= 0.77;
            let turn = Quat::from_rotation_x((fold - bend).to_radians()) * skeleton.rest_turns[id];
            panels.push(Panel {
                id,
                at: at + Vec3::new(0., dy, dz),
                turn,
                side: usize::from(node.name.contains("_R_")),
                follows,
                lift,
                is_back: row.starts_with("Back"),
                is_side: row.starts_with("Side"),
            });
        }
        Some(Self {
            wings: Wings::new(&model.motions),
            folds: false,
            until_change: rng.range(OPEN_S.0, OPEN_S.1),
            thighs,
            knees,
            roots,
            panels,
            time: -rng.range(5.0, 9.0),
            rng,
        })
    }

    /// Moves the wings. `wish`: `None` if it is up to them, on the ground with
    /// nothing to do. `idle`: a soft stroke now and then would not disturb.
    pub(crate) fn spread(&mut self, s: &mut Skeleton, delta: f32, wish: Option<Wish>, idle: bool) {
        if wish.is_some() || !idle {
            self.folds = false;
            self.until_change = self.rng.range(OPEN_S.0, OPEN_S.1);
        } else {
            self.until_change -= delta;
            if self.until_change <= 0.0 {
                self.folds = !self.folds;
                let (from, to) = if self.folds { FOLDED_S } else { OPEN_S };
                self.until_change = self.rng.range(from, to);
            }
        }
        let mut is_open = true;
        if let Some(wings) = &mut self.wings {
            let own = if self.folds { Wish::Folded } else { Wish::Open };
            wings.update(s, delta, wish.unwrap_or(own));
            is_open = wings.is_open();
        }
        self.flap(s, delta, idle && is_open);
    }

    fn flap(&mut self, s: &mut Skeleton, delta: f32, idle: bool) {
        if self.time <= 0.0 && !idle {
            return;
        }
        self.time += delta;
        if self.time <= 0.0 {
            return;
        }
        let Some(&[(a, x, y), (b, u, v)]) = KEYS.windows(2).find(|pair| self.time < pair[1].0)
        else {
            self.time = -self.rng.range(11.0, 19.0);
            return;
        };
        let t = smoothstep(a, b, self.time);
        for (id, side) in self.roots.into_iter().zip([1.0, -1.0]) {
            let inverse = s.rest_turns[id].inverse();
            let sweep = Quat::from_axis_angle(inverse * Vec3::Y, side * lerp(x, u, t).to_radians());
            let lift = Quat::from_axis_angle(inverse * Vec3::Z, side * lerp(y, v, t).to_radians());
            s.set_local_rotation(id, (s.locals[id].rotation * sweep * lift).normalize());
        }
    }

    /// Lying on its belly the wings stand up over its back. Else they would
    /// cover its head.
    pub(crate) fn raise_wings(&self, s: &mut Skeleton, share: f32) {
        const UP: f32 = 0.95;
        if share > 0.0 {
            for id in self.roots {
                s.rotate(id, Quat::from_rotation_x(-UP * share));
            }
        }
    }

    /// Bring knees together and rest empty hands on top of the fabric.
    /// Let IK control hands holding a book, laptop or other prop.
    pub(crate) fn sit(&self, s: &mut Skeleton, share: f32, free: bool) {
        if share <= 0.0 {
            return;
        }
        let weight = smoothstep(0., 1., share);
        for (id, yaw) in self.thighs.into_iter().zip([-0.21, 0.21]) {
            s.rotate(id, Quat::from_rotation_y(yaw * weight));
        }
        if free {
            for arm in [B::LeftLowerArm, B::RightLowerArm] {
                s.rotate_bone(arm, Vec3::X, -0.27 * weight);
            }
        }
    }

    /// Blend out the independent skirt springs only while seated.
    pub(crate) fn drape(&self, s: &mut Skeleton, share: f32, knee_up: f32) {
        if share <= 0.0 {
            return;
        }
        let pivot = (s.at(self.thighs[0]) + s.at(self.thighs[1])) * 0.5;
        let weight = smoothstep(0., 1., share);
        // Thighs that point aside take their half of the skirt along.
        let hips = self.thighs.map(|thigh| s.at(thigh) - pivot);
        let opens = [0, 1].map(|side| {
            let along = s.at(self.knees[side]) - s.at(self.thighs[side]);
            let aside = hips[side].x.signum();
            let out = (along.x * aside).atan2(along.z.max(0.0));
            let open = (out - FITS_OPEN).clamp(0.0, 1.4);
            let lift = smoothstep(0.0, 0.4, open);
            // Legs in line with the trunk are no lap.
            let bent = along.y.atan2(along.with_y(0.0).length());
            // The cloth goes down and up with them.
            let up = (bent - FITS_UP).max(0.0) * (1.0 - knee_up);
            let down = (-bent - FITS_DOWN).max(0.0) - up;
            let lift = lift.max(smoothstep(0.0, 0.25, up));
            (
                open,
                lift,
                aside,
                down,
                weight * smoothstep(-1.2, -0.7, bent),
            )
        });
        for panel in &self.panels {
            let Panel { id, side, .. } = *panel;
            let (open, lift, aside, down, weight) = opens[side];
            // On the way there a knee swings out further. The front stays closed.
            let (open, lift) = if panel.is_side {
                (open, lift)
            } else {
                let most = 1.0 - smoothstep(MOST_OPEN - 0.1, MOST_OPEN + 0.2, open);
                (open.min(MOST_OPEN), lift * most)
            };
            // The cloth sags between the legs.
            let sags = Quat::from_rotation_z(aside * panel.lift * SAGS * lift);
            let lift = Vec3::Y * panel.lift * lift;
            let open = Quat::from_rotation_y(open * aside * panel.follows)
                * Quat::from_rotation_x(if panel.is_back { 0.0 } else { down });
            let at = hips[side] + open * (panel.at - hips[side]) + lift;
            let turn = open * sags * panel.turn;
            s.move_to(id, s.at(id).lerp(pivot + at, weight));
            s.set_turn(id, s.turn(id).slerp(turn, weight));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Avatar,
        rig::{BodyState, Rig},
    };

    #[test]
    fn idle_stroke_finishes_even_when_interrupted_and_skirt_follows_lap() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../avatars/snowwhite_oakheart.vrm");
        let model = crate::load_file(&file).expect("bundled Snowwhite");
        let mut s = Skeleton::new(&model);
        let mut costume = Costume::new(&model, &s).expect("both hinges");
        let start = costume.time;
        assert!((-9.0..=-5.0).contains(&start));
        costume.flap(&mut s, 10.0, false);
        assert_eq!(costume.time, start);
        costume.flap(&mut s, -start + 0.6, true);
        for id in costume.roots {
            assert!(s.locals[id].rotation.angle_between(s.rest[id].rotation) > 0.13);
        }
        s.reset();
        costume.flap(&mut s, 0.65, false);
        for id in costume.roots {
            assert!(s.locals[id].rotation.angle_between(s.rest[id].rotation) > 0.22);
        }
        s.reset();
        costume.flap(&mut s, 1.8, false);
        assert!((-19.0..=-11.0).contains(&costume.time));
        for id in costume.roots {
            assert_eq!(s.locals[id].rotation, s.rest[id].rotation);
        }
        let mut avatar = Avatar::new(model).expect("rig");
        avatar.set_body_state(BodyState::Sit);
        for _ in 0..90 {
            avatar.update(1.0 / 60.0);
        }
        let pose = avatar.pose();
        let at = |id: usize| Vec3::from(pose.globals[id].translation);
        let knee = at(s.bone(B::LeftLowerLeg).expect("knee"));
        let front = avatar
            .model()
            .nodes
            .iter()
            .position(|n| n.name == "J_Sec_L_SkirtFront2_01")
            .expect("front panel");
        assert!(at(front).y > knee.y && at(front).z > knee.z);
        assert!(knee.x.abs() < 0.09);
    }

    #[test]
    fn skirt_goes_along_with_open_thighs() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../avatars/snowwhite_oakheart.vrm");
        let model = crate::load_file(&file).expect("bundled Snowwhite");
        let mut avatar = Avatar::new(model).expect("rig");
        let mut wide = |state| {
            avatar.set_body_state(state);
            for _ in 0..180 {
                avatar.update(1.0 / 60.0);
            }
            let nodes = &avatar.model().nodes;
            let at = |name: &str| {
                let id = nodes.iter().position(|n| n.name == name).expect("bone");
                Vec3::from(avatar.pose().globals[id].translation)
            };
            let wide = |row| {
                at(&format!("J_Sec_L_Skirt{row}2_01")).x - at(&format!("J_Sec_R_Skirt{row}2_01")).x
            };
            let knee = at("J_Bip_L_LowerLeg");
            let front = at("J_Sec_L_SkirtFront2_01");
            assert!(front.y > knee.y, "{front} lies on {knee}");
            (wide("Front"), wide("Side"))
        };
        let chair = wide(BodyState::Sit);
        let crossed = wide(BodyState::Meditate);
        assert!(crossed.0 > chair.0 * 1.8, "{crossed:?} {chair:?}");
        assert!(crossed.1 > chair.1 * 1.3, "{crossed:?} {chair:?}");
    }
}
