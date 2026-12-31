//! Faces as figures in cartoons make them: the tongue out, eyes that roll or
//! cross, a laugh behind the back of the hand. What the hands do is with the
//! other gestures; here is what happens in the face.

use std::f32::consts::{PI, TAU};

use crate::ease::smoothstep;
use crate::gesture::Gesture;

/// The faces only these gestures make, see `faces.rs`.
pub const FACES: [&str; 6] = ["bleh", "grimace", "weary", "laugh", "bashful", "blinkLeft"];

/// While it makes a face, the second one comes here (s).
const NEXT_FACE_S: f32 = 2.7;

/// 1 from `from` to `to` (s), with soft edges.
fn within(from: f32, to: f32, t: f32) -> f32 {
    smoothstep(from, from + 0.2, t) * (1.0 - smoothstep(to - 0.2, to, t))
}

impl Gesture {
    /// Its face is what matters.
    #[must_use]
    pub const fn is_an_antic(self) -> bool {
        matches!(
            self,
            Self::StickOutTongue
                | Self::PullEyelid
                | Self::MakeFace
                | Self::RollEyes
                | Self::Facepalm
                | Self::NobleLaugh
                | Self::PokeFingers
        )
    }

    /// How much of one of the [`FACES`] it shows at `t`.
    #[must_use]
    pub fn antic_face(self, face: &str, t: f32) -> f32 {
        let end = self.duration();
        match (self, face) {
            (Self::StickOutTongue, "bleh") => within(0.15, end - 0.15, t),
            (Self::StickOutTongue, "blinkLeft") => within(0.35, end - 0.3, t),
            (Self::PullEyelid, "bleh") => within(0.45, end - 0.35, t),
            (Self::MakeFace, "bleh") => within(0.4, NEXT_FACE_S + 0.1, t),
            (Self::MakeFace, "grimace") => within(NEXT_FACE_S, end - 0.3, t),
            (Self::RollEyes, "weary") => within(0.1, end - 0.1, t),
            (Self::Facepalm, "weary") => within(0.4, end - 0.2, t),
            (Self::NobleLaugh, "laugh") => within(0.2, end - 0.2, t),
            (Self::PokeFingers, "bashful") => within(0.2, end - 0.2, t),
            _ => 0.0,
        }
    }

    /// How far its tongue is out.
    #[must_use]
    pub fn tongue(self, t: f32) -> f32 {
        let end = self.duration();
        let (from, to) = match self {
            Self::StickOutTongue => (0.3, end - 0.25),
            Self::PullEyelid => (0.65, end - 0.5),
            Self::MakeFace => (0.6, NEXT_FACE_S),
            _ => return 0.0,
        };
        // It waggles.
        within(from, to, t) * (0.93 + 0.07 * (t * TAU * 1.6).sin())
    }

    /// How far both eyes look at its nose.
    pub(crate) fn crosses_eyes(self, t: f32) -> f32 {
        match self {
            Self::MakeFace => within(0.7, NEXT_FACE_S, t),
            _ => 0.0,
        }
    }

    /// Where its eyes roll, each `-1.0..=1.0` to its left and up, and how much
    /// of that they do.
    pub(crate) fn rolls_eyes(self, t: f32) -> Option<(f32, f32, f32)> {
        let (from, to) = match self {
            Self::RollEyes => (0.25, 2.2),
            Self::Facepalm => (0.9, 2.5),
            Self::PokeFingers => {
                // Down and aside, with a glance at the user in between.
                let glance = within(2.2, 3.1, t);
                return Some((0.75, -0.8, self.weight(t) * (1.0 - glance)));
            }
            _ => return None,
        };
        // Over the top from one side to the other; slowly where it is highest.
        let share = smoothstep(from + 0.2, to - 0.2, t);
        let angle = PI * (0.12 + 0.76 * share);
        Some((-angle.cos(), angle.sin(), within(from, to, t)))
    }

    /// How far the tips of its index fingers are from the middle while it pokes
    /// them together (body heights).
    pub(crate) fn tips_apart(self, t: f32) -> Option<f32> {
        (self == Self::PokeFingers).then(|| 0.001 + 0.007 * (0.5 + 0.5 * (t * TAU * 1.4).cos()))
    }

    /// Its shoulders and hands shake with laughter, -1 to 1.
    pub(crate) fn laughs(self, t: f32) -> f32 {
        match self {
            Self::NobleLaugh => within(0.5, self.duration() - 0.4, t) * (t * TAU * 3.2).sin(),
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_come_and_go_with_the_gesture() {
        for kind in Gesture::ALL.iter().filter(|g| g.is_an_antic()) {
            let end = kind.duration();
            let shown = |t: f32| FACES.iter().map(move |face| kind.antic_face(face, t));
            for t in [0.0, end] {
                assert!(shown(t).all(|w| w == 0.0), "{kind:?} at {t}");
                assert!(kind.tongue(t) == 0.0, "{kind:?} at {t}");
            }
            assert!(shown(end * 0.4).any(|w| w > 0.9), "{kind:?}");
        }
        assert!(
            FACES
                .iter()
                .all(|f| Gesture::Wave.antic_face(f, 1.0) == 0.0)
        );
    }

    #[test]
    fn eyes_roll_over_the_top() {
        let at = |t| Gesture::RollEyes.rolls_eyes(t).unwrap_or_default();
        assert!(at(0.5).0 < -0.5 && at(1.95).0 > 0.5);
        assert!(at(1.22).1 > 0.95);
        assert!(at(0.0).2 == 0.0 && at(2.8).2 == 0.0);
    }
}
