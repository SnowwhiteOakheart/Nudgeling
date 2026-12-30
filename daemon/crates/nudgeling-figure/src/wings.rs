//! Wings that move by the clips of their figure's file: folded on the back,
//! beating, gliding. The feather springs run after this.

use glam::Quat;

use crate::{
    clip::NodeMotion,
    ease::{move_toward, smoothstep},
    skeleton::Skeleton,
};

/// Seconds to fold, to spread and to spread in a hurry before flying.
const FOLD_S: f32 = 1.2;
const SPREAD_S: f32 = 1.2;
const TAKE_OFF_S: f32 = 0.4;
/// Seconds between resting and flying, and between beating and gliding.
const BLEND_S: f32 = 0.35;
/// Beats per second: the clip has one beat.
const BEATS: f32 = 1.6;
/// Folded only after this long (s), not for every few steps.
const FOLD_AFTER_S: f32 = 0.6;
/// They fold and spread through the whole clip; flying takes over when they
/// are open this far (0 = open).
const OPEN_ENOUGH: f32 = 0.35;

/// What the wings should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wish {
    Open,
    Folded,
    Beat,
    Glide,
}

#[derive(Debug, Clone)]
pub(crate) struct Wings {
    fold: NodeMotion,
    rest: NodeMotion,
    beat: NodeMotion,
    glide: NodeMotion,
    /// 0 open, 1 folded.
    folded: f32,
    /// How much they breathe while folded.
    resting: f32,
    flying: f32,
    gliding: f32,
    wished_for: f32,
    /// Seconds within the beat and within the slow loops.
    beat_time: f32,
    slow_time: f32,
}

impl Wings {
    /// None unless the file has all clips, for the same nodes.
    pub(crate) fn new(motions: &[NodeMotion]) -> Option<Self> {
        let find = |name: &str| motions.iter().find(|m| m.name == name).cloned();
        let fold = find("Wings_Fold")?;
        let fits = |m: &NodeMotion| m.nodes().eq(fold.nodes());
        let [rest, beat, glide] = ["Wings_Folded_Idle", "Wings_Flap", "Wings_Glide"]
            .map(|name| find(name).filter(|m| fits(m)));
        Some(Self {
            rest: rest?,
            beat: beat?,
            glide: glide?,
            fold,
            folded: 0.0,
            resting: 0.0,
            flying: 0.0,
            gliding: 0.0,
            wished_for: 0.0,
            beat_time: 0.0,
            slow_time: 0.0,
        })
    }

    /// Spread and still, as in the file.
    pub(crate) fn is_open(&self) -> bool {
        self.folded <= 0.0 && self.flying <= 0.0
    }

    pub(crate) fn update(&mut self, s: &mut Skeleton, delta: f32, wish: Wish) {
        let flies = matches!(wish, Wish::Beat | Wish::Glide);
        self.wished_for = if wish == Wish::Folded {
            self.wished_for + delta
        } else {
            0.0
        };
        if self.wished_for > FOLD_AFTER_S {
            // First out of the air, then together.
            if self.flying < 0.5 {
                self.folded = move_toward(self.folded, 1.0, delta / FOLD_S);
            }
        } else if wish != Wish::Folded {
            let time = if flies { TAKE_OFF_S } else { SPREAD_S };
            self.folded = move_toward(self.folded, 0.0, delta / time);
        }
        let flying = if flies && self.folded < OPEN_ENOUGH {
            1.0
        } else {
            0.0
        };
        if self.flying <= 0.0 {
            // Starts with the wings up, whatever it wants to do then.
            self.beat_time = 0.0;
            self.gliding = f32::from(u8::from(wish == Wish::Glide));
        }
        self.flying = move_toward(self.flying, flying, delta / BLEND_S);
        if flies {
            let gliding = f32::from(u8::from(wish == Wish::Glide));
            self.gliding = move_toward(self.gliding, gliding, delta / BLEND_S);
        }
        let resting = f32::from(u8::from(self.folded >= 1.0));
        self.resting = move_toward(self.resting, resting, delta / BLEND_S);
        self.beat_time = (self.beat_time + delta * BEATS * self.beat.length) % self.beat.length;
        // A whole number of both loops.
        self.slow_time = (self.slow_time + delta) % (self.rest.length * self.glide.length);
        if self.is_open() {
            return;
        }
        let blend = |from: Quat, to: Quat, share: f32| from.slerp(to, smoothstep(0.0, 1.0, share));
        for (i, node) in self.fold.nodes().enumerate() {
            let mut turn = self.fold.turn(i, self.folded * self.fold.length);
            if self.resting > 0.0 {
                let rest = self.rest.turn(i, self.slow_time % self.rest.length);
                turn = blend(turn, rest, self.resting);
            }
            if self.flying > 0.0 {
                let beat = self.beat.turn(i, self.beat_time);
                let glide = self.glide.turn(i, self.slow_time % self.glide.length);
                turn = blend(turn, blend(beat, glide, self.gliding), self.flying);
            }
            s.locals[node].rotation = turn.normalize();
        }
        s.update();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Avatar,
        rig::{BodyState, Rig},
    };
    use glam::Vec3;

    fn snowwhite() -> Avatar {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../avatars/snowwhite_oakheart.vrm");
        Avatar::new(crate::load_file(&file).expect("bundled Snowwhite")).expect("rig")
    }

    fn tips(a: &Avatar) -> [Vec3; 2] {
        ["Snowwhite_Wing_End.L", "Snowwhite_Wing_End.R"].map(|name| {
            let id = a.model().nodes.iter().position(|n| n.name == name);
            a.pose().globals[id.expect("wing tip")].translation.into()
        })
    }

    /// Plays on; the lowest and highest point of the left tip, and its longest way in a frame.
    fn play(a: &mut Avatar, seconds: f32) -> (f32, f32, f32) {
        let (mut low, mut high, mut most) = (f32::MAX, f32::MIN, 0.0f32);
        let mut before = tips(a)[0];
        for _ in 0..(seconds * 60.0) as usize {
            a.update(1.0 / 60.0);
            let [left, right] = tips(a);
            assert!(left.is_finite() && right.is_finite());
            (low, high) = (low.min(left.y), high.max(left.y));
            most = most.max(left.distance(before));
            before = left;
        }
        (low, high, most)
    }

    #[test]
    fn wings_fold_beat_and_glide() {
        let mut a = snowwhite();
        let model = a.model();
        assert_eq!(model.motions.len(), 5);
        assert!(Wings::new(&model.motions).is_some());
        assert!(Wings::new(&model.motions[..2]).is_none());
        let span = |a: &Avatar| tips(a)[0].x - tips(a)[1].x;
        play(&mut a, 0.5);
        let open = span(&a);

        a.set_body_state(BodyState::Sit);
        let (.., jerk) = play(&mut a, 3.0);
        assert!(span(&a) < open * 0.5, "{} of {open}", span(&a));
        assert!(jerk < 0.05, "folds smoothly: {jerk}");

        a.set_body_state(BodyState::Float);
        let (.., jerk) = play(&mut a, 1.0);
        assert!(jerk < 0.16, "takes off smoothly: {jerk}");
        let (low, high, _) = play(&mut a, 1.0);
        assert!(high - low > 0.4, "beats: {low} to {high}");
        assert!(a.visible_aabb().max.y > high, "nothing is cut off");

        a.set_body_state(BodyState::Fall);
        play(&mut a, 1.0);
        let (low, high, _) = play(&mut a, 1.0);
        assert!(high - low < 0.15, "glides: {low} to {high}");
        assert!(span(&a) > open, "with wide wings");

        a.set_body_state(BodyState::Land);
        play(&mut a, 0.7);
        a.set_body_state(BodyState::Idle);
        play(&mut a, 1.0);
        assert!((span(&a) - open).abs() < 0.1, "back to rest");

        a.set_airborne(true);
        a.set_body_state(BodyState::Strain);
        play(&mut a, 1.0);
        let (low, high, _) = play(&mut a, 1.0);
        assert!(high - low > 0.4, "pushes in the air");
    }

    #[test]
    fn folds_them_now_and_then_but_not_for_a_few_steps() {
        let mut a = snowwhite();
        play(&mut a, 0.5);
        let open = tips(&a)[0].x;
        a.set_body_state(BodyState::Walk);
        play(&mut a, 0.5);
        // The shoulders turn with the steps, and the wings with them.
        assert!(tips(&a)[0].x > open * 0.8);
        a.set_body_state(BodyState::Idle);
        let mut folded = 0;
        for _ in 0..100 {
            play(&mut a, 1.0);
            folded += usize::from(tips(&a)[0].x < open * 0.6);
        }
        assert!((15..=60).contains(&folded), "{folded} of 100 s");
    }
}
