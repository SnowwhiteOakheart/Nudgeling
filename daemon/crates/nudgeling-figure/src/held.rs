//! What the hands hold while the figure eats or drinks: where the thing is from
//! the lips, and how the hand lies around it. The hand and the picture of the
//! thing both come from here, so they always fit.

use std::f32::consts::TAU;

use glam::{Affine3A, Quat, Vec3, vec3};

use crate::ease::{lerp, smoothstep};
use crate::gesture::{Gesture, cup_tilt, sip, straw_sip, toast};

/// From the wrist to what a closed hand holds: along it and off its palm.
const AROUND_HANDLE: (f32, f32) = (0.05, 0.016);
/// The handle of the cup, from the middle of the cup.
pub const CUP_HANDLE: Vec3 = vec3(-0.043, 0.0, 0.0);
/// The edge of the cup at the lips.
const CUP_EDGE: Vec3 = vec3(0.0, 0.022, -0.03);
const CUP_TILTS: f32 = 0.65;

/// The glass of water, in body heights from its middle: how high and wide it is,
/// where the straw stands in it, bends and ends.
pub const GLASS: (f32, f32) = (0.068, 0.04);
pub const STRAW: [Vec3; 3] = [
    vec3(0.004, -0.028, 0.011),
    vec3(-0.001, 0.05, -0.014),
    vec3(-0.002, 0.066, -0.036),
];
/// The hand around the glass.
const AROUND_GLASS: (f32, f32) = (0.052, 0.027);

/// Something small on the open hand.
const ON_PALM: (f32, f32) = (0.055, 0.013);

/// Around a whole apple or a rice ball, and around what is left of the apple.
const AROUND_SNACK: (f32, f32) = (0.053, 0.034);
const AROUND_CORE: (f32, f32) = (0.053, 0.028);
/// How far the apple is turned for the next bite.
const APPLE_TURNS: f32 = TAU / 5.0;
/// Between two bites it shows where it was bitten.
const APPLE_SHOWS: f32 = 0.5;
/// The core flies away (s).
pub const CORE_FLIES_S: f32 = 10.2;

/// The piece of cake, in body heights: its tip is at +x, the crust at -x. After
/// each bite it ends here.
pub const CAKE_ENDS: [f32; 5] = [0.033, 0.013, 0.0, -0.014, -0.03];
pub const CAKE_HIGH: f32 = 0.034;
/// Where the fingers hold it.
const CAKE_GRIP: Vec3 = vec3(-0.018, 0.006, 0.0);
/// From the lips to the middle of the plate, and from there to the piece.
const PLATE_AT: Vec3 = vec3(0.03, -0.165, 0.15);
pub const CAKE_ON_PLATE: Vec3 = vec3(0.0, 0.022, 0.0);
/// The way of one bite, seconds before and after it: reaches out, has it, lifts
/// it, is at the mouth, leaves, has laid it down, has let go.
const CAKE_WAY_S: [f32; 7] = [-1.35, -0.8, -0.65, -0.12, 0.2, 0.75, 1.15];

/// How far it looks down at what it shows, before it looks at the user.
pub(crate) fn looks_down(t: f32) -> f32 {
    1.0 - smoothstep(1.7, 2.5, t)
}

/// Something in a hand, in body heights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// Its middle, from the lips.
    pub at: Vec3,
    pub turn: Quat,
    /// From its middle to the wrist, and where fingers and palm point.
    grip: Vec3,
    fingers: Vec3,
    palm: Vec3,
}

impl Held {
    /// A hand with `spot` of the thing so far `along` it and `off` its palm.
    fn new(
        (at, turn): (Vec3, Quat),
        spot: Vec3,
        (along, off): (f32, f32),
        fingers: Vec3,
        palm: Vec3,
    ) -> Self {
        let fingers = fingers.normalize_or(Vec3::Z);
        let palm = palm.reject_from(fingers).normalize_or(Vec3::NEG_Y);
        Self {
            at,
            turn,
            grip: turn * spot - fingers * along - palm * off,
            fingers,
            palm,
        }
    }

    /// Where the wrist belongs, from the lips.
    #[must_use]
    pub fn wrist(self) -> Vec3 {
        self.at + self.grip
    }

    /// Where the fingers and the palm point.
    #[must_use]
    pub fn aim(self) -> (Vec3, Vec3) {
        (self.fingers, self.palm)
    }

    /// The thing, seen from the wrist.
    #[must_use]
    pub fn from_wrist(self) -> Affine3A {
        Affine3A::from_rotation_translation(self.turn, -self.grip)
    }
}

/// How close the snack is to the mouth: there for every bite.
fn near(bites: &[f32], t: f32) -> f32 {
    bites
        .iter()
        .map(|bite| 1.0 - smoothstep(0.1, 0.55, (t - bite).abs()))
        .fold(0.0, f32::max)
}

/// Whether the right hand holds the piece of cake; else it lies on the plate.
#[must_use]
pub fn has_cake_in_hand(t: f32) -> bool {
    let [_, has, .., laid, _] = CAKE_WAY_S;
    Gesture::EatCake
        .bites()
        .iter()
        .any(|bite| (bite + has..bite + laid).contains(&t))
}

/// The apple on its upright axis: `(sin, 0, cos)` of this points to the mouth
/// at the bite with this number, seen from the apple.
#[must_use]
pub fn bitten_from(bite: u8) -> f32 {
    MOUTH_FROM_APPLE + APPLE_TURNS * f32::from(bite)
}

/// The same while it is not turned.
const MOUTH_FROM_APPLE: f32 = 2.6;

fn apple(t: f32) -> Held {
    let bites = Gesture::EatApple.bites();
    let near = near(bites, t);
    let mut turned = 0.0;
    for (i, bite) in bites.iter().enumerate() {
        turned += APPLE_TURNS * smoothstep(bite + 0.35, bite + 0.95, t);
        if let Some(next) = bites.get(i + 1) {
            turned += APPLE_SHOWS
                * smoothstep(bite + 0.35, bite + 0.95, t)
                * (1.0 - smoothstep(next - 0.75, next - 0.25, t));
        }
    }
    let eaten = 1.0 - Gesture::EatApple.food_left(t);
    // Looks at the core, winds up and throws it over the shoulder.
    let winds = smoothstep(CORE_FLIES_S - 0.75, CORE_FLIES_S - 0.3, t);
    let throws = smoothstep(CORE_FLIES_S - 0.22, CORE_FLIES_S + 0.18, t);
    let rests = smoothstep(CORE_FLIES_S + 0.35, CORE_FLIES_S + 1.1, t);
    let at = vec3(-0.05, -0.085, 0.1)
        .lerp(vec3(-0.006, -0.008, 0.024 - 0.006 * eaten), near)
        .lerp(vec3(-0.06, -0.06, 0.13), winds)
        .lerp(vec3(-0.17, 0.03, 0.06), throws)
        .lerp(vec3(-0.11, -0.16, 0.1), rests);
    let fingers = vec3(0.2, 0.3, 0.93)
        .lerp(vec3(0.3, 0.6, 0.74), near)
        .lerp(vec3(-0.35, 0.95, 0.1), throws)
        .lerp(vec3(0.1, 0.2, 0.95), rests);
    let palm = vec3(0.95, 0.25, -0.28)
        .lerp(vec3(1.0, 0.25, -0.2), near)
        .lerp(vec3(0.3, 0.2, 1.0), throws)
        .lerp(vec3(0.9, 0.1, 0.0), rests);
    let slim = smoothstep(0.3, 1.0, eaten);
    let around = (
        lerp(AROUND_SNACK.0, AROUND_CORE.0, slim),
        lerp(AROUND_SNACK.1, AROUND_CORE.1, slim),
    );
    let turn = Quat::from_rotation_y(-turned);
    Held::new((at, turn), Vec3::ZERO, around, fingers, palm)
}

/// The right hand and the piece of cake; `lifts`: on its way to the mouth.
fn cake(t: f32) -> Held {
    let [reaches, has, lifts, there, leaves, laid, gone] = CAKE_WAY_S;
    let mut at = PLATE_AT + CAKE_ON_PLATE;
    let mut turn = 0.0;
    let mut holds = 0.0;
    let mut up = 0.0;
    for (i, bite) in Gesture::EatCake.bites().iter().enumerate() {
        let now = t - bite;
        holds += smoothstep(reaches, has, now) * (1.0 - smoothstep(laid, gone, now));
        let lifted = smoothstep(lifts, there, now) * (1.0 - smoothstep(leaves, laid, now));
        if lifted > 0.0 {
            // The end of the piece between the lips.
            turn = 0.7 * lifted;
            let end = vec3(CAKE_ENDS[i + 1] + 0.006, 0.0, 0.0);
            let mouth = vec3(0.0, -0.004, 0.004) - Quat::from_rotation_y(turn) * end;
            at = at.lerp(mouth, lifted) + Vec3::Z * 0.03 * lifted * (1.0 - lifted);
            up = lifted;
        }
    }
    let turn = Quat::from_rotation_y(turn);
    // Waits beside the plate.
    let waits = vec3(-0.055, 0.02, 0.012) * (1.0 - holds);
    // The fingers along its front, the thumb over it to the back.
    let fingers = turn * vec3(1.0, -0.2 + 0.3 * up, -0.1);
    let palm = turn * vec3(0.0, -0.5, -0.85);
    let mut held = Held::new((at, turn), CAKE_GRIP, (0.07, 0.023), fingers, palm);
    held.grip += waits;
    held
}

impl Gesture {
    /// What the right or the left hand holds at `t`, if it eats, drinks or shows
    /// something.
    #[must_use]
    pub fn holds(self, is_left: bool, t: f32) -> Option<Held> {
        match self {
            Self::EatCake if is_left => Some(Held::new(
                (PLATE_AT, Quat::IDENTITY),
                Vec3::ZERO,
                (0.062, 0.016),
                vec3(-0.5, 0.0, 0.85),
                Vec3::Y,
            )),
            _ if is_left => None,
            Self::EatCake => Some(cake(t)),
            Self::EatApple => Some(apple(t)),
            Self::Eat => {
                // From the side and a little below, so that it can be seen.
                let near = near(self.bites(), t);
                let down = vec3(0.0, -0.02 * (1.0 - self.food_left(t)), 0.0);
                Some(Held::new(
                    (
                        vec3(-0.03, -0.085, 0.09).lerp(vec3(-0.004, -0.017, 0.02) - down, near),
                        Quat::IDENTITY,
                    ),
                    vec3(-0.004, -0.015, 0.0),
                    AROUND_SNACK,
                    vec3(0.2, 0.35, 0.92).lerp(vec3(0.3, 0.62, 0.72), near),
                    vec3(1.0, 0.3, -0.25),
                ))
            }
            Self::Drink => {
                let up = sip(t);
                let turn = Quat::from_rotation_x(-CUP_TILTS * cup_tilt(t));
                // The hand comes round to the front with the cup, or it would
                // be in its own face.
                let (sin, cos) = (0.3 + 0.5 * up).sin_cos();
                Some(Held::new(
                    (vec3(-0.03, -0.14, 0.1).lerp(-(turn * CUP_EDGE), up), turn),
                    CUP_HANDLE,
                    AROUND_HANDLE,
                    turn * vec3(sin, 0.0, cos),
                    turn * vec3(cos, 0.0, -sin),
                ))
            }
            Self::DrinkWater => {
                let (near, up) = (straw_sip(t), toast(t));
                // Tilted a little to the user it drinks to.
                let turn = Quat::from_rotation_x(0.16 * up);
                let at = vec3(-0.035, -0.17, 0.12)
                    .lerp(-STRAW[2] + vec3(0.0, 0.007, 0.001), near)
                    .lerp(vec3(-0.075, -0.07, 0.2), up);
                Some(Held::new(
                    (at, turn),
                    Vec3::ZERO,
                    AROUND_GLASS,
                    turn * vec3(0.72, 0.0, 0.69),
                    turn * vec3(0.69, 0.0, -0.72),
                ))
            }
            // On the open hand, held out to the user after a look at it.
            Self::ShowFind => {
                let shows = 1.0 - looks_down(t);
                let at = vec3(-0.055, -0.15, 0.17).lerp(vec3(-0.08, -0.108, 0.2), shows);
                Some(Held::new(
                    (at, Quat::IDENTITY),
                    Vec3::ZERO,
                    ON_PALM,
                    vec3(0.35, 0.0, 0.94),
                    Vec3::Y,
                ))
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
        for gesture in [
            Gesture::Eat,
            Gesture::EatApple,
            Gesture::EatCake,
            Gesture::Drink,
            Gesture::DrinkWater,
            Gesture::ShowFind,
        ] {
            let mut last = gesture.holds(false, 0.0).expect("holds it").wrist();
            let mut t = 0.0;
            while t < gesture.duration() {
                let held = gesture.holds(false, t).expect("holds it");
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
                t += 0.01;
            }
        }
        assert_eq!(Gesture::Wave.holds(false, 1.0), None);
        assert_eq!(Gesture::EatApple.holds(true, 1.0), None);
    }

    #[test]
    fn bites_and_sips_are_at_the_lips() {
        for gesture in [Gesture::Eat, Gesture::EatApple] {
            for bite in gesture.bites() {
                let held = gesture.holds(false, *bite).expect("holds it");
                assert!(held.at.length() < 0.035, "{gesture:?} at {bite}");
                let away = gesture.holds(false, bite + 0.8).expect("holds it");
                assert!(away.at.length() > 0.06, "chews in between");
            }
        }
        let cup = Gesture::Drink.holds(false, 1.4).expect("holds it");
        assert!((cup.at + cup.turn * CUP_EDGE).length() < 1e-4);
        assert!((cup.turn * Vec3::Y).z < -0.5, "tilted to the face");
        let glass = Gesture::DrinkWater.holds(false, 5.0).expect("holds it");
        let straw = glass.at + glass.turn * STRAW[2];
        assert!(straw.length() < 0.01, "the straw between the lips");
        assert_eq!(glass.turn, Quat::IDENTITY, "nothing is spilt");
    }

    #[test]
    fn the_cake_goes_from_the_plate_to_the_mouth_and_back() {
        let on_plate = PLATE_AT + CAKE_ON_PLATE;
        let holds = |t| Gesture::EatCake.holds(false, t).expect("holds it");
        for (i, bite) in Gesture::EatCake.bites().iter().enumerate() {
            let held = holds(*bite);
            let end = held.at + held.turn * vec3(CAKE_ENDS[i + 1], 0.0, 0.0);
            assert!(end.length() < 0.015, "bite {i} at the lips: {end}");
            assert!(has_cake_in_hand(*bite));
            for t in [bite - 1.0, bite + 1.0] {
                assert!(!has_cake_in_hand(t) && holds(t).at.distance(on_plate) < 1e-5);
            }
        }
        let plate = Gesture::EatCake.holds(true, 3.0).expect("the plate");
        assert!(plate.aim().1.y > 0.99 && plate.wrist().y < plate.at.y);
    }

    #[test]
    fn a_fresh_side_of_the_apple_is_at_the_mouth_for_each_bite() {
        for (i, bite) in (0..).zip(Gesture::EatApple.bites()) {
            let held = Gesture::EatApple.holds(false, *bite).expect("holds it");
            let (sin, cos) = bitten_from(i).sin_cos();
            let to = held.turn * vec3(sin, 0.0, cos);
            assert!(to.dot(-held.at.with_y(0.0).normalize()) > 0.8, "{i}: {to}");
        }
    }
}
