//! What the right hand holds while the figure eats or drinks: where the thing
//! is before the lips, and how the hand lies around it. The hand and the picture
//! of the thing both come from here, so they always fit.

use glam::{Affine3A, Quat, Vec3, vec3};

use crate::ease::smoothstep;
use crate::gesture::{BITES_S, Gesture, cup_tilt, sip};

/// From the wrist to what a closed hand holds: along it and off its palm.
const AROUND_HANDLE: (f32, f32) = (0.05, 0.016);
const AROUND_SNACK: (f32, f32) = (0.058, 0.03);
/// The handle of the cup, from the middle of the cup.
pub const CUP_HANDLE: Vec3 = vec3(-0.043, 0.0, 0.0);
/// The edge of the cup at the lips.
const CUP_EDGE: Vec3 = vec3(0.0, 0.022, -0.03);
const CUP_TILTS: f32 = 0.65;

/// Something in the right hand, in body heights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// Its middle, from the lips.
    pub at: Vec3,
    pub turn: Quat,
    /// Where the hand is around it, and where fingers and palm point, all as if
    /// the thing stood upright.
    grip: Vec3,
    fingers: Vec3,
    palm: Vec3,
}

impl Held {
    /// Where the wrist belongs, from the lips.
    #[must_use]
    pub fn wrist(self) -> Vec3 {
        self.at + self.turn * self.grip
    }

    /// Where the fingers and the palm point.
    #[must_use]
    pub fn aim(self) -> (Vec3, Vec3) {
        (self.turn * self.fingers, self.turn * self.palm)
    }

    /// The thing, seen from the wrist.
    #[must_use]
    pub fn from_wrist(self) -> Affine3A {
        Affine3A::from_rotation_translation(self.turn, -(self.turn * self.grip))
    }

    /// Where the palm is, from the middle of the thing.
    #[must_use]
    pub fn to_palm(self) -> Vec3 {
        -self.palm
    }
}

/// How close the snack is to the mouth: there for every bite.
fn bites(t: f32) -> f32 {
    BITES_S
        .iter()
        .map(|bite| 1.0 - smoothstep(0.08, 0.36, (t - bite).abs()))
        .fold(0.0, f32::max)
}

impl Gesture {
    /// What it holds at `t`, if it eats or drinks.
    #[must_use]
    pub fn holds(self, t: f32) -> Option<Held> {
        let hand = |fingers: Vec3, palm: Vec3| {
            let fingers = fingers.normalize();
            (fingers, palm.reject_from(fingers).normalize())
        };
        match self {
            Self::Eat => {
                // From the side and a little below, so that it can be seen.
                let (fingers, palm) = hand(vec3(0.3, 0.62, 0.72), vec3(1.0, 0.25, -0.2));
                let (along, off) = AROUND_SNACK;
                Some(Held {
                    at: vec3(-0.012, -0.06, 0.05).lerp(vec3(-0.004, -0.008, 0.026), bites(t)),
                    turn: Quat::IDENTITY,
                    grip: -fingers * along - palm * off,
                    fingers,
                    palm,
                })
            }
            Self::Drink => {
                let up = sip(t);
                let turn = Quat::from_rotation_x(-CUP_TILTS * cup_tilt(t));
                // The hand comes round to the front with the cup, or it would
                // be in its own face.
                let (sin, cos) = (0.3 + 0.5 * up).sin_cos();
                let (fingers, palm) = (vec3(sin, 0.0, cos), vec3(cos, 0.0, -sin));
                let (along, off) = AROUND_HANDLE;
                Some(Held {
                    at: vec3(-0.03, -0.14, 0.1).lerp(-(turn * CUP_EDGE), up),
                    turn,
                    grip: CUP_HANDLE - fingers * along - palm * off,
                    fingers,
                    palm,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_stays_around_what_it_holds() {
        for gesture in [Gesture::Eat, Gesture::Drink] {
            let mut last = gesture.holds(0.0).expect("holds it").wrist();
            for step in 0..=500u16 {
                let t = f32::from(step) * 0.01;
                let held = gesture.holds(t).expect("holds it");
                assert!(
                    held.wrist().distance(last) < 0.012,
                    "{gesture:?} jumps at {t}"
                );
                last = held.wrist();
                let thing = held.wrist() + Vec3::from(held.from_wrist().translation);
                assert!(thing.distance(held.at) < 1e-5);
                let (fingers, palm) = held.aim();
                assert!(fingers.dot(palm).abs() < 1e-4);
                // Before the face or beside it and below, never in it.
                let at = held.wrist();
                assert!(
                    at.z > 0.0 || at.x < -0.04 && at.y < -0.03 && at.z > -0.03,
                    "{gesture:?} at {t}: {at}"
                );
            }
        }
        assert_eq!(Gesture::Wave.holds(1.0), None);
    }

    #[test]
    fn bites_and_sips_are_at_the_lips() {
        for bite in BITES_S {
            let held = Gesture::Eat.holds(bite).expect("holds it");
            assert!(held.at.length() < 0.03);
        }
        let away = Gesture::Eat.holds(1.15).expect("holds it");
        assert!(away.at.length() > 0.06, "chews in between");
        let cup = Gesture::Drink.holds(1.4).expect("holds it");
        assert!((cup.at + cup.turn * CUP_EDGE).length() < 1e-4);
        assert!((cup.turn * Vec3::Y).z < -0.5, "tilted to the face");
    }
}
