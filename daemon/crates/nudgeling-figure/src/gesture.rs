//! Timeline and geometry of the figure's gestures: how long each takes, how far
//! the hands are in the pose and where they go. Positions are in model space
//! (the figure faces +Z, its left side is +X), distances in body heights.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use crate::ease::{lerp, smoothstep};
use crate::glass::{LEAVES_GLASS_S, breath_on_glass, knocks};
use crate::held::{Held, looks_down};

macro_rules! gestures {
    ($($name:ident $text:literal $seconds:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Gesture { $($name),* }

        impl Gesture {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// Name in the protocol.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => $text),* }
            }

            /// `None` for unknown ones and for `""`.
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($text => Some(Self::$name),)* _ => None }
            }

            /// Length in seconds.
            #[must_use]
            pub const fn duration(self) -> f32 {
                match self { $(Self::$name => $seconds),* }
            }
        }
    };
}

gestures! {
    Wave "wave" 2.3,
    Stretch "stretch" 2.8,
    Cheer "cheer" 1.3,
    Flinch "flinch" 0.9,
    Sulk "sulk" 3.4,
    Nuzzle "nuzzle" 3.0,
    Yawn "yawn" 2.1,
    RubEyes "rub_eyes" 2.6,
    Bow "bow" 2.8,
    Heart "heart" 3.4,
    Think "think" 2.8,
    Sigh "sigh" 2.4,
    Dance "dance" 16.4,
    Rock "rock" 3.4,
    Paper "paper" 3.4,
    Scissors "scissors" 3.4,
    Eat "eat" 7.0,
    Drink "drink" 5.0,
    DrinkWater "drink_water" 9.6,
    RaiseRightArm "raise_right_arm" 5.2,
    RaiseLeftArm "raise_left_arm" 5.2,
    RaiseArms "raise_arms" 5.2,
    PointLeft "point_left" 3.2,
    PointRight "point_right" 3.2,
    Nod "nod" 1.65,
    ShakeHead "shake_head" 1.86,
    Clap "clap" 2.5,
    Shrug "shrug" 2.2,
    Crouch "crouch" 3.0,
    Jump "jump" 2.1,
    JumpUp "jump_up" 2.1,
    TurnAround "turn_around" 1.8,
    PushAwayLeft "push_away_left" 1.3,
    PushAwayRight "push_away_right" 1.3,
    FlingAwayLeft "fling_away_left" 1.4,
    FlingAwayRight "fling_away_right" 1.4,
    TossCoin "toss_coin" 6.0,
    Hug "hug" 4.4,
    FistBump "fist_bump" 2.6,
    HighFive "high_five" 2.4,
    Shiver "shiver" 3.2,
    Fan "fan" 4.2,
    Shelter "shelter" 5.4,
    RaiseRightLeg "raise_right_leg" 24.0,
    RaiseLeftLeg "raise_left_leg" 24.0,
    RaiseRightLegRightArm "raise_right_leg_right_arm" 24.0,
    RaiseRightLegLeftArm "raise_right_leg_left_arm" 24.0,
    RaiseRightLegArms "raise_right_leg_arms" 24.0,
    RaiseLeftLegRightArm "raise_left_leg_right_arm" 24.0,
    RaiseLeftLegLeftArm "raise_left_leg_left_arm" 24.0,
    RaiseLeftLegArms "raise_left_leg_arms" 24.0,
    PushUps "push_ups" 7.6,
    ShowBack "show_back" 30.0,
    FaceUser "face_user" 1.2,
    TurnLeft "turn_left" 0.9,
    TurnRight "turn_right" 0.9,
    TiltHeadLeft "tilt_head_left" 2.8,
    TiltHeadRight "tilt_head_right" 2.8,
    LookUp "look_up" 2.8,
    LookDown "look_down" 2.8,
    LookLeft "look_left" 2.8,
    LookRight "look_right" 2.8,
    CircleHead "circle_head" 3.6,
    SwayHips "sway_hips" 4.0,
    CircleHips "circle_hips" 4.8,
    CircleShoulders "circle_shoulders" 3.4,
    BendSideways "bend_sideways" 4.0,
    TouchToes "touch_toes" 4.0,
    WiggleFingers "wiggle_fingers" 3.2,
    Kick "kick" 2.0,
    PullLeftFoot "pull_left_foot" 2.2,
    PullRightFoot "pull_right_foot" 2.2,
    Pirouette "pirouette" 4.4,
    Backflip "backflip" 2.5,
    Frontflip "frontflip" 2.5,
    Handstand "handstand" 7.6,
    HandstandFront "handstand_front" 7.6,
    HandstandFails "handstand_fails" 5.2,
    HandstandFrontFails "handstand_front_fails" 5.9,
    CartwheelLeft "cartwheel_left" 4.4,
    CartwheelRight "cartwheel_right" 4.4,
    TouchNose "touch_nose" 3.4,
    FingerToLips "finger_to_lips" 3.4,
    TouchCheeks "touch_cheeks" 3.4,
    TouchEars "touch_ears" 3.4,
    CoverEyes "cover_eyes" 4.0,
    TouchHead "touch_head" 3.4,
    TouchBelly "touch_belly" 3.4,
    TouchShoulders "touch_shoulders" 3.4,
    TouchKnees "touch_knees" 3.8,
    TouchArm "touch_arm" 3.8,
    TouchHands "touch_hands" 3.8,
    TouchNeck "touch_neck" 3.8,
    TouchThighs "touch_thighs" 3.8,
    RubBottom "rub_bottom" 4.2,
    HandsOnHips "hands_on_hips" 4.0,
    ThumbsUp "thumbs_up" 3.0,
    Victory "victory" 3.0,
    CheckTime "check_time" 4.6,
    LookAfar "look_afar" 24.0,
    ShowFind "show_find" 7.0,
    BrushHair "brush_hair" 3.0,
    RestChin "rest_chin" 8.0,
    KnockGlass "knock_glass" 2.6,
    BreatheGlass "breathe_glass" 7.0,
    HandOnGlassLeft "hand_on_glass_left" 7.0,
    HandOnGlassRight "hand_on_glass_right" 7.0,
    StickOutTongue "stick_out_tongue" 3.0,
    PullEyelid "pull_eyelid" 3.4,
    MakeFace "make_face" 5.4,
    RollEyes "roll_eyes" 2.8,
    Facepalm "facepalm" 4.4,
    NobleLaugh "noble_laugh" 3.6,
    PokeFingers "poke_fingers" 4.6,
    Shoes "shoes" 3.6,
    CatchBreath "catch_breath" 6.0,
    EatApple "eat_apple" 11.8,
    EatCake "eat_cake" 13.4,
}

/// Roughly, from the head bone. Where they are known, they count instead.
const LIPS: Vec3 = Vec3::new(0.0, 0.01, 0.06);
/// Eating (stage only): when the bites are taken, of a rice ball, an apple and a
/// piece of cake.
const BITES_S: [f32; 4] = [1.0, 2.5, 4.0, 5.5];
const APPLE_BITES_S: [f32; 5] = [1.0, 2.8, 4.6, 6.4, 8.2];
const CAKE_BITES_S: [f32; 4] = [2.0, 5.0, 8.0, 11.0];
/// It chews this long after a bite.
const CHEWS_S: f32 = 1.3;
/// The mouth opens this long before a bite and shuts this fast.
const MOUTH_OPENS_S: f32 = 0.22;
const MOUTH_SHUTS_S: f32 = 0.08;
const CHEWS_PER_S: f32 = 2.2;
/// Drinking (stage only): when the cup leaves for the mouth, is there, leaves
/// it and is down again, for each sip.
const SIPS_S: [[f32; 4]; 2] = [[0.4, 0.9, 1.9, 2.4], [2.7, 3.2, 4.2, 4.7]];
/// It is tilted this fast once it is there.
const CUP_TILTS_S: f32 = 0.3;
/// The same for a glass of water with a straw. Before the first sip it raises the
/// glass to the user, and has time to say something.
const STRAW_SIPS_S: [[f32; 4]; 2] = [[3.4, 4.0, 5.5, 6.0], [6.6, 7.1, 8.5, 9.0]];
const TOASTS_S: [f32; 4] = [0.5, 1.1, 2.3, 3.0];
/// Tossing a coin (stage only): it leaves the right hand, is caught, lies on the
/// back of the left hand, and the right hand has uncovered it (s).
pub const COIN_UP_S: f32 = 0.8;
pub const COIN_CAUGHT_S: f32 = 1.8;
pub const COIN_LAID_S: f32 = 2.45;
pub const COIN_SHOWN_S: f32 = 3.3;
/// Rock-paper-scissors: three beats with the fist, then the hand is shown.
pub const BEAT_S: f32 = 0.45;
/// From the last beat until the hand is up where the user sees it.
const HAND_UP_S: f32 = 0.3;
/// An arm swings sideways from hanging down to straight up or to the side
/// (radians above the horizontal) within this long.
const ARM_DOWN: f32 = -1.3;
const ARM_UP: f32 = 1.3;
/// Stretched for something above it.
const ARM_REACHES: f32 = 1.5;
const ARM_SWING_S: f32 = 0.75;
/// Three times each, see their durations.
const NOD_S: f32 = 0.55;
const SHAKE_S: f32 = 0.62;
const CLAPS: f32 = 6.0;
const CLAP_S: f32 = 0.3;
const CLAPS_FROM_S: f32 = 0.35;
/// One hop: winds up, is in the air from .0 to .1, lands softly.
const HOPS: f32 = 2.0;
pub const HOP_S: f32 = 1.05;
pub const HOP_AIR: (f32, f32) = (0.28, 0.78);
pub const HOP_HEIGHT: f32 = 0.28;
/// How fast the hand fans and the body trembles (radians/s).
const FANS: f32 = TAU * 2.0;
const TREMBLES: f32 = TAU * 8.0;

/// Push-ups: squats, goes forward onto its hands, bends the arms this often, and
/// back again (s).
const PUSH_UPS: f32 = 4.0;
const PUSH_UP_S: f32 = 1.1;
const PRONE_FROM_S: f32 = 1.6;
/// The body from upright, arms straight and bent (radians).
const PRONE_HIGH: f32 = 1.25;
const PRONE_LOW: f32 = 1.45;
/// Shares of the body height: it lies on its toes, and its hands are so far
/// from them, so far apart and the wrists so high.
const TOES: f32 = 0.08;
const PRONE_HANDS: (f32, f32) = (0.11, 0.75);
pub(crate) const PRONE_WRIST: f32 = 0.025;
/// A leg is raised to the side this far (radians).
const LEG_UP: f32 = 0.85;
/// On one leg it begins to sway, asks whether it may put the other one down,
/// falls over in the end, or takes this long to put it down (s).
const SWAYS_FROM_S: f32 = 2.0;
pub const WOBBLES_S: f32 = 8.0;
pub const FALLS_S: f32 = 21.0;
pub const LEG_DOWN_S: f32 = 1.1;

impl Gesture {
    /// Counts with the fist first.
    #[must_use]
    pub const fn is_hand_game(self) -> bool {
        matches!(self, Self::Rock | Self::Paper | Self::Scissors)
    }

    /// Needs the floor below the feet; sitting it cheers instead.
    #[must_use]
    pub const fn is_standing_only(self) -> bool {
        matches!(
            self,
            Self::Dance
                | Self::Crouch
                | Self::Jump
                | Self::JumpUp
                | Self::TurnAround
                | Self::PushUps
                | Self::ShowBack
                | Self::TurnLeft
                | Self::TurnRight
                | Self::SwayHips
                | Self::CircleHips
                | Self::TouchToes
                | Self::Kick
                | Self::PullLeftFoot
                | Self::PullRightFoot
                | Self::Pirouette
                | Self::Backflip
                | Self::Frontflip
                | Self::Handstand
                | Self::HandstandFront
                | Self::HandstandFails
                | Self::HandstandFrontFails
                | Self::CartwheelLeft
                | Self::CartwheelRight
                | Self::TouchKnees
                | Self::RubBottom
                | Self::CatchBreath
                | Self::Shoes
        ) || self.is_on_one_leg()
    }

    /// How much of its breath a second of it takes from an untrained figure.
    #[must_use]
    pub const fn workout(self) -> f32 {
        match self {
            Self::Backflip | Self::Frontflip => 0.18,
            Self::CartwheelLeft | Self::CartwheelRight => 0.15,
            Self::PushUps => 0.13,
            Self::Handstand | Self::HandstandFront => 0.075,
            Self::HandstandFails | Self::HandstandFrontFails => 0.06,
            Self::Jump | Self::JumpUp => 0.12,
            Self::Pirouette | Self::Kick => 0.07,
            Self::Dance => 0.03,
            _ => 0.0,
        }
    }

    /// Greets a friend: turned to them, see [`Self::meets`].
    #[must_use]
    pub const fn greets(self) -> bool {
        matches!(self, Self::Hug | Self::FistBump | Self::HighFive)
    }

    /// How far a hand has come from its own pose to the friend.
    pub(crate) fn meets(self, t: f32) -> f32 {
        match self {
            Self::Hug => smoothstep(0.7, 1.3, t) * (1.0 - smoothstep(3.3, 3.9, t)),
            Self::FistBump => smoothstep(0.75, 0.95, t) * (1.0 - smoothstep(1.35, 1.7, t)),
            Self::HighFive => smoothstep(0.75, 0.92, t) * (1.0 - smoothstep(1.25, 1.6, t)),
            _ => 0.0,
        }
    }

    /// Wrist of a hand that touches the friend at `at`, with `to` pointing at
    /// the friend, level (model space).
    pub(crate) fn touches(self, is_left: bool, at: Vec3, to: Vec3, height: f32) -> Vec3 {
        let out = Vec3::Y.cross(to) * side(is_left);
        let (sideways, up, on) = match self {
            // One arm over the shoulder, one below, around the back.
            Self::Hug => (0.05, if is_left { -0.08 } else { 0.03 }, 0.14),
            Self::HighFive => (0.0, -0.05, -0.012),
            _ => (0.0, 0.0, -0.038),
        };
        at + (out * sideways + Vec3::Y * up + to * on) * height
    }

    /// Turns to the user first.
    #[must_use]
    pub const fn faces_user(self) -> bool {
        matches!(
            self,
            Self::RaiseRightArm
                | Self::RaiseLeftArm
                | Self::RaiseArms
                | Self::PointLeft
                | Self::PointRight
                | Self::Nod
                | Self::ShakeHead
                | Self::Clap
                | Self::Shrug
                | Self::Crouch
                | Self::Jump
                | Self::JumpUp
                | Self::TurnAround
                | Self::PushAwayLeft
                | Self::PushAwayRight
                | Self::FlingAwayLeft
                | Self::FlingAwayRight
                | Self::TossCoin
                | Self::Shiver
                | Self::Fan
                | Self::Shelter
                | Self::ShowBack
                | Self::FaceUser
                | Self::TiltHeadLeft
                | Self::TiltHeadRight
                | Self::LookUp
                | Self::LookDown
                | Self::LookLeft
                | Self::LookRight
                | Self::CircleHead
                | Self::SwayHips
                | Self::CircleHips
                | Self::CircleShoulders
                | Self::BendSideways
                | Self::TouchToes
                | Self::WiggleFingers
                | Self::Kick
                | Self::PullLeftFoot
                | Self::PullRightFoot
                | Self::Pirouette
                | Self::HandstandFront
                | Self::HandstandFrontFails
                | Self::CartwheelLeft
                | Self::CartwheelRight
                | Self::HandsOnHips
                | Self::ThumbsUp
                | Self::Victory
                | Self::CheckTime
                | Self::LookAfar
                | Self::RestChin
        ) || self.touches_itself()
            || self.is_at_the_glass()
            || self.is_an_antic()
            || self.is_on_one_leg()
    }

    /// Meant for whoever it is with: the user, or a friend it looks at.
    #[must_use]
    pub const fn is_for_company(self) -> bool {
        matches!(
            self,
            Self::Wave
                | Self::Cheer
                | Self::Bow
                | Self::Heart
                | Self::Rock
                | Self::Paper
                | Self::Scissors
        )
    }

    /// A hand goes to a place on its own body.
    #[must_use]
    pub const fn touches_itself(self) -> bool {
        matches!(
            self,
            Self::TouchNose
                | Self::FingerToLips
                | Self::TouchCheeks
                | Self::TouchEars
                | Self::CoverEyes
                | Self::TouchHead
                | Self::TouchBelly
                | Self::TouchShoulders
                | Self::TouchKnees
                | Self::TouchArm
                | Self::TouchHands
                | Self::TouchNeck
                | Self::TouchThighs
                | Self::RubBottom
                | Self::CatchBreath
                | Self::BrushHair
                | Self::PullEyelid
                | Self::Facepalm
        )
    }

    /// Holds this arm up, maybe with a leg.
    #[must_use]
    pub const fn raises_arm(self, is_left: bool) -> bool {
        match self {
            Self::RaiseArms | Self::RaiseRightLegArms | Self::RaiseLeftLegArms => true,
            Self::RaiseLeftArm | Self::RaiseRightLegLeftArm | Self::RaiseLeftLegLeftArm => is_left,
            Self::RaiseRightArm | Self::RaiseRightLegRightArm | Self::RaiseLeftLegRightArm => {
                !is_left
            }
            _ => false,
        }
    }

    const fn raises_arms(self) -> bool {
        self.raises_arm(true) || self.raises_arm(false)
    }

    /// The leg it holds up: `true` the left one.
    #[must_use]
    pub const fn raised_leg(self) -> Option<bool> {
        match self {
            Self::RaiseRightLeg
            | Self::RaiseRightLegRightArm
            | Self::RaiseRightLegLeftArm
            | Self::RaiseRightLegArms => Some(false),
            Self::RaiseLeftLeg
            | Self::RaiseLeftLegRightArm
            | Self::RaiseLeftLegLeftArm
            | Self::RaiseLeftLegArms => Some(true),
            _ => None,
        }
    }

    /// Both at once, if one of them raises a leg and the other one arms.
    /// `next` comes later: its leg counts.
    #[must_use]
    pub const fn together_with(self, next: Self) -> Option<Self> {
        let leg = match (self.raised_leg(), next.raised_leg()) {
            (_, Some(leg)) if self.raises_arms() => leg,
            (Some(leg), None) if next.raises_arms() => leg,
            _ => return None,
        };
        let left = self.raises_arm(true) || next.raises_arm(true);
        let right = self.raises_arm(false) || next.raises_arm(false);
        Some(match (leg, left, right) {
            (false, true, true) => Self::RaiseRightLegArms,
            (false, true, false) => Self::RaiseRightLegLeftArm,
            (false, false, _) => Self::RaiseRightLegRightArm,
            (true, true, true) => Self::RaiseLeftLegArms,
            (true, true, false) => Self::RaiseLeftLegLeftArm,
            (true, false, _) => Self::RaiseLeftLegRightArm,
        })
    }

    /// This shoulder goes up as well, see [`Self::shoulder_lift`].
    pub(crate) const fn lifts_shoulder(self, is_left: bool) -> bool {
        if self.raises_arms() {
            self.raises_arm(is_left)
        } else {
            self.uses_hand(is_left)
        }
    }

    /// Poses with the elbows out to the sides instead of down and back.
    pub(crate) const fn elbows_out(self) -> bool {
        matches!(
            self,
            Self::Stretch
                | Self::Heart
                | Self::Shelter
                | Self::SwayHips
                | Self::CircleHips
                | Self::BendSideways
                | Self::Pirouette
                | Self::HandsOnHips
                | Self::TouchCheeks
                | Self::TouchEars
                | Self::CoverEyes
                | Self::TouchHead
                | Self::TouchBelly
                | Self::TouchShoulders
                | Self::LookAfar
                | Self::BrushHair
                | Self::PullEyelid
                | Self::Facepalm
                | Self::MakeFace
                | Self::NobleLaugh
        )
    }

    /// The figure faces the user: its left hand is on the right of the screen.
    #[must_use]
    pub const fn uses_hand(self, is_left: bool) -> bool {
        match self {
            Self::Nuzzle
            | Self::Sigh
            | Self::Dance
            | Self::Nod
            | Self::ShakeHead
            | Self::TurnAround
            | Self::ShowBack
            | Self::FaceUser
            | Self::TurnLeft
            | Self::TurnRight
            | Self::TiltHeadLeft
            | Self::TiltHeadRight
            | Self::LookUp
            | Self::LookDown
            | Self::LookLeft
            | Self::LookRight
            | Self::CircleHead
            | Self::CircleShoulders
            | Self::StickOutTongue
            | Self::RollEyes
            // A clip moves its arm, see `Body::glance`.
            | Self::CheckTime => false,
            Self::RaiseLeftArm
            | Self::PointRight
            | Self::PushAwayRight
            | Self::FlingAwayRight
            | Self::HandOnGlassLeft => is_left,
            Self::Wave
            | Self::Yawn
            | Self::RubEyes
            | Self::Bow
            | Self::Think
            | Self::Rock
            | Self::Paper
            | Self::Scissors
            | Self::Eat
            | Self::EatApple
            | Self::Drink
            | Self::DrinkWater
            | Self::RaiseRightArm
            | Self::PointLeft
            | Self::PushAwayLeft
            | Self::FlingAwayLeft
            | Self::FistBump
            | Self::HighFive
            | Self::TouchNose
            | Self::FingerToLips
            | Self::TouchHead
            | Self::TouchArm
            | Self::TouchNeck
            | Self::ThumbsUp
            | Self::Victory
            | Self::LookAfar
            | Self::ShowFind
            | Self::BrushHair
            | Self::PullEyelid
            | Self::Facepalm
            | Self::NobleLaugh
            | Self::KnockGlass
            | Self::BreatheGlass
            | Self::HandOnGlassRight
            | Self::Fan => !is_left,
            _ => true,
        }
    }

    /// How far the pose is taken at `t` (0 resting, 1 there): eased in and out.
    #[must_use]
    pub fn weight(self, t: f32) -> f32 {
        let total = self.duration();
        if t <= 0.0 || t >= total {
            return 0.0;
        }
        let (rise, fall) = match self {
            Self::Flinch => (0.1, 0.5),
            Self::Cheer => (0.24, 0.4),
            Self::PushAwayLeft | Self::PushAwayRight => (0.18, 0.45),
            Self::FlingAwayLeft | Self::FlingAwayRight => (0.2, 0.45),
            Self::Stretch | Self::Nuzzle => (0.7, 0.6),
            Self::RubEyes => (0.7, 0.4),
            Self::RestChin => (0.8, 0.7),
            Self::HandOnGlassLeft | Self::HandOnGlassRight => (0.6, LEAVES_GLASS_S),
            Self::Yawn | Self::Clap => (0.3, 0.4),
            Self::RaiseRightArm
            | Self::RaiseLeftArm
            | Self::RaiseArms
            | Self::PointLeft
            | Self::PointRight => (0.25, 0.25),
            Self::Nod | Self::ShakeHead | Self::Jump | Self::JumpUp | Self::TurnAround => {
                (0.15, 0.2)
            }
            _ => (0.4, 0.4),
        };
        smoothstep(0.0, rise, t).min(smoothstep(0.0, fall, total - t))
    }

    /// Height of the feet above the floor in body heights.
    #[must_use]
    pub fn hop(self, t: f32) -> f32 {
        if self.flips() {
            return Self::flip_hop(t);
        }
        if !self.is_jump() || t <= 0.0 || t >= HOPS * HOP_S {
            return 0.0;
        }
        let share = ((t % HOP_S - HOP_AIR.0) / (HOP_AIR.1 - HOP_AIR.0)).clamp(0.0, 1.0);
        HOP_HEIGHT * 4.0 * share * (1.0 - share)
    }

    /// How far the knees are bent, see `Rig::set_crouch`.
    #[must_use]
    pub fn squat(self, t: f32) -> f32 {
        if t <= 0.0 || t >= self.duration() {
            return 0.0;
        }
        match self {
            // On the way down and on the way up.
            Self::PushUps => {
                let near = |t: f32| smoothstep(0.0, 0.75, t) * (1.0 - smoothstep(0.75, 1.6, t));
                1.3 * near(t).max(near(self.duration() - t))
            }
            Self::Backflip | Self::Frontflip => Self::flip_squat(t),
            Self::Shoes => {
                1.3 * smoothstep(0.1, 0.9, t) * smoothstep(0.1, 0.9, self.duration() - t)
            }
            Self::Crouch => 1.45 * smoothstep(0.1, 0.9, t) * (1.0 - smoothstep(2.0, 2.9, t)),
            Self::Jump | Self::JumpUp => {
                let (now, end) = (t % HOP_S, HOP_AIR.1);
                let winds_up = 0.8
                    * smoothstep(0.0, 0.2, now)
                    * (1.0 - smoothstep(0.2, HOP_AIR.0 + 0.04, now));
                let lands = 0.6
                    * smoothstep(end - 0.04, end + 0.07, now)
                    * (1.0 - smoothstep(end + 0.08, HOP_S, now));
                // The legs are drawn up a little in the air.
                winds_up.max(lands).max(0.35 * self.hop(t) / HOP_HEIGHT)
            }
            _ => 0.0,
        }
    }

    /// Stands on one leg until it may put the other one down.
    #[must_use]
    pub const fn is_on_one_leg(self) -> bool {
        self.raised_leg().is_some()
    }

    /// How hard it is to keep the balance, 0..1.
    fn struggle(self, t: f32) -> f32 {
        if self.is_on_one_leg() {
            smoothstep(SWAYS_FROM_S, FALLS_S - 3.0, t)
                * smoothstep(0.0, LEG_DOWN_S, self.duration() - t)
        } else {
            0.0
        }
    }

    /// How far the whole body leans to its side while it loses the balance,
    /// radians.
    #[must_use]
    pub fn sway(self, t: f32) -> f32 {
        let swings = 0.07 * (t * 3.1).sin() + 0.05 * (t * 5.3).sin();
        self.struggle(t) * swings
    }

    /// How far a leg is raised to the side, radians.
    #[must_use]
    pub fn leg_lift(self, is_left: bool, t: f32) -> f32 {
        if self.raised_leg() == Some(is_left) {
            let sinks = 1.0 - self.struggle(t) * (0.2 + 0.12 * (t * 4.1).sin());
            LEG_UP * sinks * smoothstep(0.1, 1.0, t) * smoothstep(0.1, 1.0, self.duration() - t)
        } else {
            0.0
        }
    }

    /// How far the whole body leans forward around its toes, radians.
    #[must_use]
    pub fn prone(self, t: f32) -> f32 {
        if self != Self::PushUps {
            return 0.0;
        }
        let there =
            smoothstep(0.7, PRONE_FROM_S, t) * smoothstep(0.7, PRONE_FROM_S, self.duration() - t);
        let bends = ((t - PRONE_FROM_S) / PUSH_UP_S).clamp(0.0, PUSH_UPS);
        let low = 0.5 - 0.5 * (bends * TAU).cos();
        there * lerp(PRONE_HIGH, PRONE_LOW, low)
    }

    /// How far the umbrella is open that it takes out once it has covered its
    /// head with its hands.
    #[must_use]
    pub fn umbrella(self, t: f32) -> f32 {
        if self == Self::Shelter {
            let left = self.duration() - t;
            smoothstep(1.1, 1.7, t) * smoothstep(0.15, 0.6, left)
        } else {
            0.0
        }
    }

    /// Side of the screen it points at: -1 left, 1 right, 0 = it does not point.
    #[must_use]
    pub const fn pointing_side(self) -> f32 {
        match self {
            Self::PointLeft => -1.0,
            Self::PointRight => 1.0,
            _ => 0.0,
        }
    }

    /// How far the shoulders are raised, radians.
    #[must_use]
    pub fn shoulder_lift(self, t: f32) -> f32 {
        if self == Self::Shrug {
            0.24 * self.weight(t)
        } else if self == Self::NobleLaugh {
            0.05 * (self.weight(t) + self.laughs(t))
        } else if self == Self::PokeFingers {
            0.07 * self.weight(t)
        } else if self == Self::Shiver {
            0.16 * self.weight(t)
        } else if self.raises_arms() {
            0.3 * self.arm_swing(t)
        } else if self == Self::JumpUp {
            0.3 * Self::reaches_up(t) * self.weight(t)
        } else {
            0.0
        }
    }

    /// Two hops on the spot; `JumpUp` stretches for something above it.
    const fn is_jump(self) -> bool {
        matches!(self, Self::Jump | Self::JumpUp)
    }

    /// `JumpUp`: how far the arms are up. They are there when it takes off and
    /// come down after it landed.
    fn reaches_up(t: f32) -> f32 {
        let now = t % HOP_S;
        smoothstep(0.06, HOP_AIR.0 + 0.1, now) * (1.0 - smoothstep(HOP_AIR.1, HOP_S, now))
    }

    /// An arm on its way from hanging (0) to where it is held (1) and back.
    fn arm_swing(self, t: f32) -> f32 {
        smoothstep(0.0, ARM_SWING_S, t) * smoothstep(0.0, ARM_SWING_S, self.duration() - t)
    }

    /// How high it holds a raised arm; on one leg it wavers when that gets hard.
    fn raised_angle(self, t: f32) -> f32 {
        let wavers = 0.22 * self.struggle(t) * (t * 6.4).sin();
        lerp(ARM_DOWN, ARM_UP - wavers.abs(), self.arm_swing(t))
    }

    /// Where the fingers and the palm point; `None` = the hand stays as the arm holds it.
    #[must_use]
    pub fn hand_aim(self, is_left: bool, t: f32) -> Option<(Vec3, Vec3)> {
        let out = side(is_left);
        if self.raises_arm(is_left) {
            let angle = self.raised_angle(t);
            return Some((
                Vec3::new(out * angle.cos(), angle.sin(), 0.0),
                Vec3::new(-out * 0.2, -0.2, 1.0),
            ));
        }
        match self {
            // The palm to the user, and the hand goes along with the arm.
            Self::Wave => Some((
                Vec3::new(out * (0.1 + 0.4 * (t * TAU * 2.2 - 0.5).sin()), 1.0, 0.1),
                Vec3::new(0.0, -0.1, 1.0),
            )),
            Self::JumpUp => {
                let angle = lerp(ARM_DOWN, ARM_REACHES, Self::reaches_up(t));
                Some((
                    Vec3::new(out * angle.cos(), angle.sin(), 0.0),
                    Vec3::new(-out * 0.2, -0.2, 1.0),
                ))
            }
            Self::PointLeft | Self::PointRight => {
                let angle = lerp(ARM_DOWN, 0.0, self.arm_swing(t));
                Some((
                    Vec3::new(out * angle.cos(), angle.sin(), 0.0),
                    Vec3::new(-out * 0.2, -1.0, 0.4),
                ))
            }
            // Wrists together, from there each hand is one half: outwards, and
            // the fingers around and back to the middle.
            Self::Heart => Some((
                Vec3::new(out * 0.57, 0.82, 0.0),
                Vec3::new(-out * 0.82, 0.57, 0.0),
            )),
            // The index finger at the chin.
            Self::Think => Some((Vec3::new(-out * 0.3, 1.0, -0.3), Vec3::NEG_Z)),
            // Flat before the mouth.
            Self::Yawn => Some((Vec3::new(-out, 0.25, 0.0), Vec3::NEG_Z)),
            // On the heart, however far the chest leans.
            Self::Bow => {
                let (sin, cos) = (0.55 * bow_bend(t)).sin_cos();
                Some((Vec3::new(-out, 0.3, 0.0), Vec3::new(0.0, sin, -cos)))
            }
            Self::Sulk => Some(crossed_aim(is_left)),
            Self::Cheer => Some((Vec3::new(out * 0.15, 1.0, 0.0), Vec3::new(-out, 0.0, 0.6))),
            Self::Clap => Some((Vec3::new(-out * 0.1, 0.75, 0.65), Vec3::new(-out, 0.0, 0.0))),
            // The palm against the pointer, the back of the hand to itself.
            Self::PushAwayLeft
            | Self::PushAwayRight
            | Self::FlingAwayLeft
            | Self::FlingAwayRight => Some((Vec3::new(0.0, 0.8, 0.5), Vec3::new(out, 0.0, 0.6))),
            Self::TossCoin => Some(coin_hand(is_left, t).1),
            Self::Hug => {
                let held = self.meets(t);
                let fingers = Vec3::new(out * 0.5, 0.2, 0.8).lerp(Vec3::new(-out, 0.1, 0.3), held);
                Some((fingers, Vec3::new(-out, 0.0, 0.1).lerp(Vec3::NEG_Z, held)))
            }
            Self::FistBump => Some((Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, -1.0, 0.0))),
            Self::HighFive => Some((Vec3::new(0.0, 1.0, 0.1), Vec3::Z)),
            // The knuckles to the user, the wrist gives way at each knock.
            Self::KnockGlass => {
                let back = 0.35 * (1.0 - knocks(t));
                Some((
                    Vec3::new(-out * 0.15, 0.8 + back, 0.6 - back),
                    Vec3::new(0.0, -0.6, 0.8),
                ))
            }
            // Antlers beside the head, the palms to the user.
            Self::MakeFace => {
                let sways = 0.22 * (t * TAU * 2.2).sin();
                Some((
                    Vec3::new(out * (0.55 + sways), 1.0, 0.05),
                    Vec3::new(out * 0.1, 0.0, 1.0),
                ))
            }
            // The back of the hand before the corner of the mouth.
            Self::NobleLaugh => Some((
                Vec3::new(-out * 0.75, 0.75, 0.05),
                Vec3::new(out * 0.45, 0.35, 0.8),
            )),
            // The tips of the index fingers meet.
            Self::PokeFingers => Some((
                Vec3::new(-out, 0.22, 0.12),
                Vec3::new(-out * 0.1, -0.7, -0.7),
            )),
            // Flat below the chin; the other one carries the elbow.
            Self::RestChin if is_left => {
                Some((Vec3::new(-out, 0.05, 0.05), Vec3::new(0.0, 0.8, -0.6)))
            }
            Self::RestChin => Some((
                Vec3::new(-out, 0.25, 0.15),
                Vec3::new(-out * 0.2, -1.0, 0.0),
            )),
            // A roof over the eyes.
            Self::LookAfar => Some((Vec3::new(-out, 0.15, 0.0), Vec3::new(0.0, -1.0, -0.2))),
            // The palm to its own face; the user sees the back of the hand.
            Self::Fan => Some((
                Vec3::new(-out * 0.3, 1.0, 0.05 + 0.4 * (t * FANS).sin()),
                Vec3::new(-out * 0.5, 0.0, -1.0),
            )),
            // Lying on the other arm.
            Self::Shiver => Some((Vec3::new(-out, 0.45, -0.25), Vec3::new(0.0, -0.1, -1.0))),
            // A roof; then the right hand holds the umbrella, and the left one
            // feels whether it still rains.
            Self::Shelter => {
                let holds = self.umbrella(t);
                let (fingers, palm) = if is_left {
                    (Vec3::new(out * 0.7, 0.05, 0.8), Vec3::Y)
                } else {
                    (Vec3::new(-out * 0.2, 0.1, 1.0), Vec3::new(-out, 0.0, 0.0))
                };
                Some((
                    Vec3::new(-out, 0.15, 0.2).lerp(fingers, holds),
                    // By way of the front.
                    Vec3::NEG_Y.lerp(palm, holds) + Vec3::Z * 0.5 * (holds * PI).sin(),
                ))
            }
            // Flat on the floor, whichever way the body leans.
            Self::PushUps => {
                let (sin, cos) = self.prone(t).sin_cos();
                Some((Vec3::new(0.0, sin, cos), Vec3::new(0.0, -cos, sin)))
            }
            // The user sees all fingers.
            Self::Rock | Self::Paper | Self::Scissors => Some((
                Vec3::new(out * 0.1, 1.0, 0.15),
                Vec3::new(-out * 0.15, 0.0, 1.0),
            )),
            Self::Shrug => Some((Vec3::new(out, -0.1, 0.5), Vec3::new(0.0, 0.9, 0.5))),
            Self::WiggleFingers => Some((Vec3::new(out * 0.15, 1.0, 0.1), Vec3::Z)),
            Self::ThumbsUp => Some((Vec3::new(-out * 0.35, 0.1, 1.0), Vec3::new(-out, 0.0, 0.0))),
            Self::Victory => Some((Vec3::new(out * 0.2, 1.0, 0.1), Vec3::Z)),
            // Before the belly, with the back of the hand to the front.
            Self::TouchHands => Some((Vec3::new(-out, -0.15, 0.1), Vec3::NEG_Z)),
            Self::Eat
            | Self::EatApple
            | Self::EatCake
            | Self::Drink
            | Self::DrinkWater
            | Self::ShowFind => self.holds(is_left, t).map(Held::aim),
            _ => self.tumbling_aim(t),
        }
    }

    /// Where the hand goes; `height` = body height.
    #[must_use]
    pub fn hand_target(self, is_left: bool, t: f32, head: Vec3, hips: Vec3, height: f32) -> Vec3 {
        let out = side(is_left);
        let from_head = |x: f32, y: f32, z: f32| head + Vec3::new(x, y, z) * height;
        let from_hips = |x: f32, y: f32, z: f32| hips + Vec3::new(x, y, z) * height;
        if let Some(at) = self.moving_hand(is_left, t, head, hips, height) {
            return at;
        }
        if let Some(held) = self.holds(is_left, t) {
            return head + (LIPS + held.wrist()) * height;
        }
        if self.raises_arm(is_left) {
            return swung(out, self.raised_angle(t), head, height);
        }
        match self {
            Self::Wave => from_head(out * (0.2 + 0.055 * (t * TAU * 2.2).sin()), 0.09, 0.06),
            Self::Stretch => from_head(out * 0.06, 0.24, 0.0),
            Self::Heart => from_hips(out * 0.012, 0.18, 0.22),
            Self::Cheer => from_hips(out * 0.09, 0.27, 0.11),
            Self::Flinch => from_hips(out * 0.05, 0.19, 0.11),
            Self::Sulk => crossed_arm(is_left, hips, height),
            Self::Yawn => from_head(out * 0.05, -0.05, 0.1),
            Self::Rock | Self::Paper | Self::Scissors => {
                // Down on every beat, then held up beside the head, where the
                // user sees the fingers best.
                let up = 0.07 * (t.min(3.0 * BEAT_S) / BEAT_S * PI).cos().abs();
                let shown = smoothstep(0.0, HAND_UP_S, t - 3.0 * BEAT_S);
                let beats = from_hips(out * 0.13, 0.17 + up, 0.17);
                beats.lerp(from_head(out * 0.17, -0.07, 0.13), shown)
            }
            Self::Think => from_head(out * 0.03, -0.115, 0.1),
            Self::RubEyes => {
                let circle = t * 13.0;
                from_head(
                    out * 0.035 + 0.007 * circle.cos(),
                    0.022 + 0.006 * circle.sin(),
                    0.075,
                )
            }
            Self::Bow => {
                let bent = bow_bend(t);
                from_hips(-0.025, 0.21 - 0.05 * bent, 0.09 + 0.08 * bent)
            }
            Self::PointLeft | Self::PointRight => {
                swung(out, lerp(ARM_DOWN, 0.02, self.arm_swing(t)), head, height)
            }
            Self::Clap => from_hips(out * (0.016 + 0.085 * clap_gap(t)), 0.16, 0.17),
            Self::PushAwayLeft | Self::PushAwayRight => {
                // Reaches the pointer in front of the body, then sweeps aside.
                let sweep = smoothstep(0.2, 0.55, t);
                from_hips(out * lerp(0.0, 0.2, sweep), 0.08 + 0.04 * sweep, 0.17)
            }
            Self::FlingAwayLeft | Self::FlingAwayRight => {
                // Winds up across the body, then hits out wide and high.
                let sweep = smoothstep(0.28, 0.42, t);
                let forward = lerp(0.17, 0.1, sweep);
                from_hips(
                    out * lerp(-0.05, 0.3, sweep),
                    lerp(0.1, 0.24, sweep),
                    forward,
                )
            }
            Self::TossCoin => {
                let at = coin_hand(is_left, t).0;
                from_hips(at.x, at.y, at.z)
            }
            Self::Shrug => from_hips(out * 0.22, 0.17, 0.09),
            Self::TouchHands => from_hips(out * 0.045, 0.09, 0.14),
            // Arms wide, or drawn back; from there to the friend.
            Self::Hug => from_hips(out * 0.2, 0.22, 0.14),
            Self::FistBump => from_hips(out * 0.1, 0.16, 0.08),
            Self::HighFive => from_head(out * 0.13, 0.03, 0.02),
            Self::LookAfar => from_head(out * 0.062, 0.055, 0.085),
            Self::KnockGlass => from_head(out * 0.1, -0.03, 0.1 + 0.035 * knocks(t)),
            Self::RestChin if is_left => from_head(-out * 0.03, -0.25, 0.11),
            Self::RestChin => from_head(out * 0.05, -0.065, 0.05),
            Self::MakeFace => from_head(out * 0.078, 0.012, 0.012),
            Self::NobleLaugh => from_head(out * 0.062, -0.045, 0.085),
            Self::PokeFingers => from_head(out * 0.08, -0.125, 0.15),
            // Until it is known where the glass is.
            Self::BreatheGlass | Self::HandOnGlassLeft | Self::HandOnGlassRight => {
                from_head(out * 0.12, -0.08, 0.12)
            }
            Self::Shiver => {
                // Each hand on the other arm, one above the other.
                let up = if is_left { 0.175 } else { 0.15 };
                let front = if is_left { 0.095 } else { 0.12 };
                from_hips(-out * 0.055 + 0.003 * tremble(t), up, front)
            }
            Self::Fan => from_head(out * 0.13, -0.15, 0.1),
            Self::Shelter => {
                let then = if is_left {
                    from_head(out * 0.2, -0.17, 0.14)
                } else {
                    from_head(out * 0.12, -0.19, 0.13)
                };
                from_head(out * 0.07, 0.15, 0.03).lerp(then, self.umbrella(t))
            }
            // For balance; they row when it gets hard.
            _ if self.is_on_one_leg() => {
                let rows = self.struggle(t) * (t * 6.4 + out).sin();
                from_hips(out * 0.26, 0.14 + 0.09 * rows, 0.04 + 0.05 * rows)
            }
            Self::PushUps => {
                let angle = self.prone(t);
                let (sin, cos) = angle.sin_cos();
                let (apart, ahead) = PRONE_HANDS;
                let up = PRONE_WRIST - toes(angle);
                Vec3::new(out * apart, up * cos + ahead * sin, ahead * cos - up * sin) * height
            }
            Self::ThumbsUp => from_hips(out * 0.11, 0.2, 0.17),
            Self::Victory => from_head(out * 0.13, -0.05, 0.1),
            // At its feet.
            Self::Shoes => Vec3::new(out * 0.075, 0.07, 0.1) * height,
            // On its knees.
            Self::Crouch => from_hips(out * 0.075, 0.03, 0.17),
            Self::Jump => {
                // The arms swing up with the hop, a little ahead of it.
                let (now, (leaves, lands)) = (t % HOP_S, HOP_AIR);
                let up = smoothstep(leaves - 0.12, leaves + 0.2, now)
                    * (1.0 - smoothstep(lands - 0.2, lands + 0.14, now));
                from_hips(out * (0.15 + 0.09 * up), 0.02 + 0.22 * up, 0.04 + 0.03 * up)
            }
            Self::JumpUp => {
                let angle = lerp(ARM_DOWN, ARM_REACHES, Self::reaches_up(t));
                swung(out, angle, head, height)
            }
            // Without hands.
            _ => hips,
        }
    }

    /// Extra head rotation (x = nod down, y = turn, z = tilt), radians.
    #[must_use]
    pub fn head_tilt(self, t: f32) -> Vec3 {
        let w = self.weight(t);
        w * match self {
            Self::Nuzzle => Vec3::new(-0.08, 0.0, 0.26),
            Self::Yawn | Self::RubEyes => Vec3::new(0.14, 0.0, 0.0),
            Self::Think => Vec3::new(0.1, 0.0, -0.08),
            Self::Eat | Self::EatApple | Self::EatCake => Vec3::new(0.1, 0.0, 0.0),
            Self::Drink => Vec3::new(0.06 - 0.16 * cup_tilt(t), 0.0, 0.0),
            // Its gaze takes the head down to it already, see `watches_hand`.
            Self::ShowFind => Vec3::new(-0.16 * looks_down(t), 0.0, 0.07 * (1.0 - looks_down(t))),
            // Along the horizon.
            Self::LookAfar => Vec3::new(-0.16, 0.3 * (t * 0.42).sin(), 0.0),
            // To the user first, then down to the straw.
            Self::DrinkWater => Vec3::new(0.09 * straw_sip(t), 0.0, -0.09 * toast(t)),
            Self::Heart => Vec3::new(-0.04, 0.0, 0.12),
            Self::Sulk => Vec3::new(-0.06, 0.0, 0.06),
            Self::Bow => Vec3::new(0.3 * bow_bend(t), 0.0, 0.0),
            Self::Sigh => {
                let lift = sigh_lift(t);
                Vec3::new(if lift > 0.0 { -0.12 } else { -0.3 } * lift, 0.0, 0.0)
            }
            Self::Nod => Vec3::new(0.46 * (0.5 - 0.5 * (t / NOD_S * TAU).cos()), 0.0, 0.0),
            Self::ShakeHead => Vec3::new(0.0, 0.45 * (t / SHAKE_S * TAU).sin(), 0.0),
            Self::Shrug => Vec3::new(-0.04, 0.0, 0.2),
            Self::Shiver => Vec3::new(0.02, 0.03 * tremble(t), 0.0),
            Self::Fan => Vec3::new(-0.1, 0.0, 0.08),
            Self::Shelter => Vec3::new(0.12, 0.0, 0.0),
            // Looks ahead, not at the floor.
            Self::PushUps => Vec3::new(-0.4 * self.prone(t), 0.0, 0.0),
            // Beside the head of the friend, who does the same.
            Self::Hug => Vec3::new(0.12, 0.0, -0.2) * self.meets(t),
            // Up to its hands on the floor.
            Self::Handstand | Self::HandstandFails => Vec3::X * -0.45,
            Self::HandstandFront | Self::HandstandFrontFails => Vec3::X * -0.15,
            Self::Backflip => Vec3::X * -0.2,
            // Chin to the chest.
            Self::Frontflip => Vec3::X * 0.35,
            Self::FingerToLips => Vec3::X * 0.08,
            Self::CoverEyes => Vec3::X * 0.18,
            Self::Victory => Vec3::Z * -0.14,
            // A little embarrassed.
            Self::TouchNeck => Vec3::new(0.14, 0.0, 0.1),
            Self::RubBottom => Vec3::X * 0.06,
            Self::StickOutTongue => Vec3::new(-0.05, 0.0, 0.17),
            Self::PullEyelid => Vec3::new(-0.07, 0.0, -0.08),
            Self::MakeFace => Vec3::new(-0.03, 0.0, 0.1 * (t * TAU * 1.3).sin()),
            Self::RollEyes => Vec3::new(-0.09, 0.12 * (t - 1.3), 0.08),
            // Into the hand, then it shakes its head.
            Self::Facepalm => {
                let shakes = smoothstep(2.4, 2.7, t) * (1.0 - smoothstep(3.5, 3.9, t));
                Vec3::new(0.12, 0.09 * shakes * (t * TAU * 1.5).sin(), 0.04)
            }
            Self::NobleLaugh => Vec3::new(-0.15 + 0.02 * self.laughs(t), 0.0, 0.07),
            Self::PokeFingers => Vec3::new(0.13, 0.12, 0.06),
            // To the hand.
            Self::BrushHair => Vec3::new(0.05, 0.0, 0.1),
            Self::RestChin => Vec3::new(-0.02, 0.0, 0.1),
            Self::KnockGlass => Vec3::new(0.03, 0.0, -0.08),
            // To the glass, and then a look at what it draws.
            Self::BreatheGlass => {
                let draws = smoothstep(1.9, 2.5, t) * (1.0 - smoothstep(5.0, 5.7, t));
                Vec3::new(0.03 + 0.05 * draws, 0.0, -0.1 * draws)
            }
            Self::HandOnGlassLeft => Vec3::Z * -0.07,
            Self::HandOnGlassRight => Vec3::Z * 0.07,
            Self::Shoes => Vec3::X * 0.2,
            _ => self.head_move(t),
        }
    }

    /// Forward bend of the spine in radians (negative = leaning back).
    #[must_use]
    pub fn spine_bend(self, t: f32) -> f32 {
        let w = self.weight(t);
        match self {
            Self::Stretch => -0.18 * w * smoothstep(0.5, 1.3, t),
            Self::Flinch => -0.12 * w,
            Self::PushAwayLeft | Self::PushAwayRight => -0.08 * w,
            // Leans into it.
            Self::FlingAwayLeft | Self::FlingAwayRight => 0.1 * w,
            Self::Sulk => -0.05 * w,
            Self::Hug => 0.1 * self.meets(t),
            Self::Shiver => (0.06 + 0.008 * tremble(t)) * w,
            Self::Shelter => 0.08 * w,
            Self::Bow => 0.55 * bow_bend(t) * w,
            Self::Sigh => -0.12 * sigh_lift(t) * w,
            Self::TouchToes => {
                0.75 * smoothstep(0.2, 1.2, t) * smoothstep(0.2, 1.2, self.duration() - t)
            }
            Self::Backflip | Self::Frontflip => 0.2 * self.squat(t),
            Self::Shoes => 0.45 * self.squat(t),
            Self::RubBottom => 0.14 * w,
            Self::TouchThighs => 0.1 * w,
            Self::TouchKnees | Self::CatchBreath => 0.4 * self.bows_to_its_knees(t),
            Self::Kick => -0.1 * w,
            Self::RestChin => 0.04 * w,
            Self::StickOutTongue | Self::PullEyelid | Self::MakeFace => 0.05 * w,
            Self::NobleLaugh => -0.07 * w,
            Self::PokeFingers => 0.05 * w,
            // Close to the glass with the mouth.
            Self::BreatheGlass => 0.03 * w + 0.09 * breath_on_glass(t),
            Self::HandOnGlassLeft | Self::HandOnGlassRight | Self::KnockGlass => 0.04 * w,
            // It doubles up with laughter.
            Self::PullLeftFoot | Self::PullRightFoot => (0.2 + 0.02 * tremble(t)) * w,
            Self::Crouch | Self::Jump | Self::JumpUp => 0.22 * self.squat(t),
            _ => 0.0,
        }
    }
}

/// How far the soles are above the floor while the body leans on its toes (body
/// heights).
#[must_use]
pub fn toes(prone: f32) -> f32 {
    TOES * prone.sin()
}

/// 1 on the left side of the body, which is at +X.
pub(crate) const fn side(is_left: bool) -> f32 {
    if is_left { 1.0 } else { -1.0 }
}

/// Where fingers and palm of a crossed arm point: they lie on the other arm.
pub(crate) fn crossed_aim(is_left: bool) -> (Vec3, Vec3) {
    (Vec3::new(-side(is_left), 0.2, -0.3), Vec3::NEG_Z)
}

pub(crate) fn crossed_arm(is_left: bool, hips: Vec3, height: f32) -> Vec3 {
    let (up, front) = if is_left { (0.15, 0.1) } else { (0.14, 0.125) };
    hips + Vec3::new(-side(is_left) * 0.04, up, front) * height
}

/// Hand of a straight arm at `angle` above the horizontal, out of reach so
/// that the elbow stays straight.
fn swung(out: f32, angle: f32, head: Vec3, height: f32) -> Vec3 {
    head + Vec3::new(
        out * (0.09 + 0.5 * angle.cos()),
        -0.07 + 0.5 * angle.sin(),
        0.05,
    ) * height
}

/// Bow: down, held a moment, up again (0..1).
fn bow_bend(t: f32) -> f32 {
    smoothstep(0.25, 0.95, t) * (1.0 - smoothstep(1.75, 2.5, t))
}

/// Trembling with cold, -1 to 1, in fits.
fn tremble(t: f32) -> f32 {
    (t * TREMBLES).sin() * (0.65 + 0.35 * (t * TAU * 0.9).sin())
}

/// Sigh: the chest rises breathing in (to 1), sinks breathing out (to -1).
pub(crate) fn sigh_lift(t: f32) -> f32 {
    smoothstep(0.0, 0.9, t) - 2.0 * smoothstep(1.0, 1.8, t) + smoothstep(1.9, 2.4, t)
}

/// Distance between the clapping hands, 1 = widest.
fn clap_gap(t: f32) -> f32 {
    let claps = ((t - CLAPS_FROM_S) / CLAP_S).clamp(0.0, CLAPS);
    0.5 + 0.5 * (claps * TAU).cos()
}

/// Whether the counting is over and the hand is out.
#[must_use]
pub fn shows_hand(t: f32) -> bool {
    t >= 3.0 * BEAT_S
}

/// A hand while tossing a coin: its wrist (body heights from the hips), and
/// where fingers and palm point.
fn coin_hand(is_left: bool, t: f32) -> (Vec3, (Vec3, Vec3)) {
    // The left hand waits below, then lies flat before the chest; in the end
    // its back is turned to the user.
    let shown = smoothstep(COIN_LAID_S + 0.35, COIN_SHOWN_S, t);
    if is_left {
        let here = smoothstep(COIN_CAUGHT_S - 0.2, COIN_LAID_S - 0.2, t);
        let at = Vec3::new(0.13, 0.03, 0.1).lerp(Vec3::new(0.075, 0.17, 0.17), here);
        let at = at + Vec3::Y * 0.05 * shown;
        let palm = Vec3::NEG_Y.lerp(Vec3::new(0.0, -0.35, -1.0), shown);
        return (at, (Vec3::new(-1.0, 0.05, 0.1), palm));
    }
    // Swings down a little, flicks, catches, lays it down and uncovers it.
    let swing = smoothstep(COIN_UP_S - 0.3, COIN_UP_S - 0.1, t)
        * (1.0 - smoothstep(COIN_UP_S - 0.1, COIN_UP_S, t));
    let gives = smoothstep(COIN_CAUGHT_S - 0.05, COIN_CAUGHT_S + 0.03, t)
        * (1.0 - smoothstep(COIN_CAUGHT_S + 0.03, COIN_CAUGHT_S + 0.2, t));
    let throws = Vec3::new(-0.07, 0.2 - 0.05 * swing - 0.03 * gives, 0.17);
    let lays = smoothstep(COIN_CAUGHT_S + 0.2, COIN_LAID_S, t);
    let covers = Vec3::new(-0.065, 0.2, 0.18);
    let aside = Vec3::new(-0.2, 0.13, 0.14);
    let at = throws.lerp(covers, lays).lerp(aside, shown);
    let fingers = Vec3::new(0.35, 0.1, 0.9)
        .lerp(Vec3::new(1.0, 0.0, 0.05), lays)
        .lerp(Vec3::new(-0.3, 0.3, 0.9), shown);
    // The thumb is above for the flick, the palm for the catch.
    let opens = smoothstep(COIN_UP_S + 0.1, COIN_CAUGHT_S - 0.4, t);
    let palm = Vec3::new(1.0, 0.1, 0.0)
        .lerp(Vec3::new(0.3, 1.0, 0.0), opens)
        .lerp(Vec3::new(0.0, -1.0, 0.0), lays)
        .lerp(Vec3::new(0.6, 0.6, 0.3), shown);
    (at, (fingers, palm))
}

/// How far the cup is on its way to the mouth while drinking.
#[must_use]
pub fn sip(t: f32) -> f32 {
    SIPS_S
        .iter()
        .map(|[leaves, there, back, down]| {
            smoothstep(*leaves, *there, t) * (1.0 - smoothstep(*back, *down, t))
        })
        .sum()
}

/// How far the cup is tilted at the mouth.
#[must_use]
pub fn cup_tilt(t: f32) -> f32 {
    SIPS_S
        .iter()
        .map(|[_, there, back, _]| {
            smoothstep(*there, there + CUP_TILTS_S, t)
                * (1.0 - smoothstep(back - CUP_TILTS_S, *back, t))
        })
        .sum()
}

/// Share of the drink that is left in the cup.
#[must_use]
pub fn drink_left(t: f32) -> f32 {
    SIPS_S.iter().fold(1.0, |left, [_, there, back, _]| {
        left - 0.5 * smoothstep(there + CUP_TILTS_S, back - CUP_TILTS_S, t)
    })
}

/// How close the straw is to the mouth.
#[must_use]
pub fn straw_sip(t: f32) -> f32 {
    STRAW_SIPS_S
        .iter()
        .map(|[leaves, there, back, down]| {
            smoothstep(*leaves, *there, t) * (1.0 - smoothstep(*back, *down, t))
        })
        .sum()
}

/// How hard it draws on the straw.
#[must_use]
pub fn draws(t: f32) -> f32 {
    STRAW_SIPS_S
        .iter()
        .map(|[_, there, back, _]| {
            smoothstep(*there, there + 0.2, t) * (1.0 - smoothstep(back - 0.2, *back, t))
        })
        .sum()
}

/// How far it raises the glass to the user.
#[must_use]
pub fn toast(t: f32) -> f32 {
    let [begins, up, ends, down] = TOASTS_S;
    smoothstep(begins, up, t) * (1.0 - smoothstep(ends, down, t))
}

/// Share of the water that is left in the glass: it does not drink it up.
#[must_use]
pub fn water_left(t: f32) -> f32 {
    STRAW_SIPS_S.iter().fold(1.0, |left, [_, there, back, _]| {
        left - 0.35 * ((t - there - 0.2) / (back - there - 0.4)).clamp(0.0, 1.0)
    })
}

impl Gesture {
    /// It eats something with this.
    #[must_use]
    pub const fn eats(self) -> bool {
        !self.bites().is_empty()
    }

    /// It has something in its mouth, given to it or its own: not lying down.
    #[must_use]
    pub fn fills_mouth(self) -> bool {
        self.is_meal() || self == Self::DrinkWater
    }

    /// It eats or drinks what the user gave it.
    #[must_use]
    pub fn is_meal(self) -> bool {
        self.eats() || self == Self::Drink
    }

    /// When the bites are taken; none if it does not eat.
    #[must_use]
    pub const fn bites(self) -> &'static [f32] {
        match self {
            Self::Eat => &BITES_S,
            Self::EatApple => &APPLE_BITES_S,
            Self::EatCake => &CAKE_BITES_S,
            _ => &[],
        }
    }

    /// How many bites it has taken.
    #[must_use]
    pub fn bites_taken(self, t: f32) -> usize {
        self.bites().iter().filter(|bite| t >= **bite).count()
    }

    /// Share of the food that is left while eating.
    #[must_use]
    pub fn food_left(self, t: f32) -> f32 {
        let bites = self.bites();
        let taken: f32 = (bites.iter())
            .map(|bite| smoothstep(*bite, bite + MOUTH_SHUTS_S, t))
            .sum();
        (1.0 - taken / bites.len().max(1) as f32).max(0.0)
    }

    /// How far the mouth is open while eating: wide before a bite, then chewing.
    #[must_use]
    pub fn eating_mouth(self, t: f32) -> f32 {
        let mut last = None;
        for &bite in self.bites() {
            if t >= bite - MOUTH_OPENS_S && t < bite {
                return 0.75 * smoothstep(bite - MOUTH_OPENS_S, bite, t);
            }
            if t >= bite {
                last = Some(bite);
            }
        }
        let Some(last) = last else { return 0.0 };
        let since = t - last;
        let chewing = 0.08 + 0.2 * (PI * CHEWS_PER_S * since).sin().abs();
        let shut = lerp(0.75, chewing, smoothstep(0.0, MOUTH_SHUTS_S, since));
        shut * (1.0 - smoothstep(CHEWS_S - 0.2, CHEWS_S, since))
    }
}

#[cfg(test)]
mod tests {
    use super::{Gesture as G, HOP_AIR, HOP_HEIGHT, HOP_S, toes};
    use super::{cup_tilt, draws, drink_left, sip, straw_sip, toast, water_left};
    use crate::fingers::curls;
    use glam::Vec3;
    use std::f32::consts::TAU;

    const HEAD: Vec3 = Vec3::new(0.0, 1.4, 0.0);
    const HIPS: Vec3 = Vec3::new(0.0, 0.85, 0.0);

    /// How often `value` of the time is highest for a moment.
    fn peaks(kind: G, value: impl Fn(f32) -> f32) -> usize {
        let mut t = 0.01;
        let mut count = 0;
        while t < kind.duration() {
            let now = value(t);
            let rises = now > value(t - 0.01) + 0.00001 && now >= value(t + 0.01) - 0.00001;
            count += usize::from(rises && now > value(0.0) + 0.02);
            t += 0.01;
        }
        count
    }

    #[test]
    fn gestures_start_and_end_at_rest() {
        for kind in G::ALL {
            let total = kind.duration();
            assert_eq!(G::from_name(kind.name()), Some(*kind));
            assert!(kind.weight(total * 0.45) > 0.95, "{kind:?} is fully taken");
            for t in [0.0, total] {
                assert!(
                    kind.weight(t) == 0.0 && kind.hop(t) == 0.0 && kind.squat(t) == 0.0,
                    "{kind:?} at {t}"
                );
                assert!(
                    kind.head_tilt(t).length() < 1e-5 && kind.spine_bend(t) == 0.0,
                    "{kind:?} at {t}"
                );
                assert!(kind.shoulder_lift(t).abs() < 1e-5, "{kind:?} at {t}");
            }
            let hands = kind.uses_hand(true) || kind.uses_hand(false);
            assert_eq!(
                curls(*kind, true, 1.0).is_some(),
                hands,
                "{kind:?} has fingers for its hands"
            );
        }
        assert!(
            !G::Wave.uses_hand(true) && G::Wave.uses_hand(false),
            "waves with the right hand"
        );
        assert_eq!(G::from_name("nope"), None);
    }

    #[test]
    fn hands_go_where_they_should() {
        let middle = G::RaiseArms.duration() * 0.5;
        for (is_left, out) in [(true, 1.0), (false, -1.0)] {
            let up = G::RaiseArms.hand_target(is_left, middle, HEAD, HIPS, 1.6);
            assert!(
                up.y > HEAD.y + 0.3 && up.x * out > 0.12,
                "beside and above the head: {up}"
            );
            let low = G::RaiseArms.hand_target(is_left, 0.05, HEAD, HIPS, 1.6);
            assert!(
                low.y < HIPS.y && low.x * out > 0.12,
                "starts hanging: {low}"
            );
            assert!(
                G::RaiseArms
                    .hand_aim(is_left, middle)
                    .is_some_and(|(_, palm)| palm.z > 0.9),
                "shows its palm"
            );
            let beside = G::Shrug.hand_target(is_left, 1.1, HEAD, HIPS, 1.6);
            assert!(beside.x * out > 0.3, "shrugs");
        }
        // The left of the screen is the figure's right, -X.
        for (kind, side) in [(G::PointLeft, -1.0), (G::PointRight, 1.0)] {
            let at = kind.hand_target(side > 0.0, 1.6, HEAD, HIPS, 1.6);
            assert!(
                at.x * side > 0.8 && (at.y - HEAD.y).abs() < 0.2,
                "{kind:?}: {at}"
            );
            assert!(
                kind.pointing_side() == side
                    && kind.uses_hand(side > 0.0)
                    && !kind.uses_hand(side < 0.0)
            );
            assert!(
                kind.hand_aim(side > 0.0, 1.6)
                    .is_some_and(|(fingers, _)| fingers.x * side > 0.99)
            );
        }
        for (kind, side) in [(G::FlingAwayLeft, -1.0), (G::FlingAwayRight, 1.0)] {
            let at = |t| kind.hand_target(side > 0.0, t, HEAD, HIPS, 1.6);
            assert!(at(0.25).x * side < 0.0, "winds up");
            assert!(at(0.45).x * side > 0.4, "hits out");
            assert!(kind.uses_hand(side > 0.0) && !kind.uses_hand(side < 0.0));
        }
        for i in 0..50u8 {
            let at = G::Clap.hand_target(true, f32::from(i) * 0.05, HEAD, HIPS, 1.6);
            assert!(at.x > 0.02, "the hands do not cross");
        }
        for (is_left, out) in [(true, 1.0), (false, -1.0)] {
            let at = |kind: G| kind.hand_target(is_left, 1.5, HEAD, HIPS, 1.6);
            assert!(at(G::Shiver).x * out < 0.0, "hugs itself");
            let at = |t| G::Shelter.hand_target(is_left, t, HEAD, HIPS, 1.6);
            assert!(at(0.8).y > HEAD.y + 0.2, "over the head");
            assert!(at(3.0).y < HEAD.y - 0.2, "holds the umbrella");
        }
        assert!(G::Shelter.umbrella(0.8) == 0.0 && G::Shelter.umbrella(3.0) > 0.99);
        assert!(G::Shelter.umbrella(5.35) == 0.0 && G::Fan.umbrella(2.0) == 0.0);
    }

    #[test]
    fn raises_a_leg_and_arms_at_once() {
        for (leg, is_left) in [(G::RaiseRightLeg, false), (G::RaiseLeftLeg, true)] {
            for arms in [G::RaiseRightArm, G::RaiseLeftArm, G::RaiseArms] {
                let both = leg.together_with(arms).expect("goes together");
                assert_eq!(arms.together_with(leg), Some(both));
                assert_eq!(both.raised_leg(), Some(is_left));
                assert!(both.is_on_one_leg() && both.is_standing_only() && both.faces_user());
                assert_eq!(both.duration(), leg.duration());
                assert!(both.leg_lift(is_left, 1.9) > 0.8 && both.leg_lift(!is_left, 1.9) == 0.0);
                for hand in [true, false] {
                    assert_eq!(both.raises_arm(hand), arms.raises_arm(hand));
                    let at = both.hand_target(hand, 1.9, HEAD, HIPS, 1.6);
                    // The other one keeps the balance.
                    assert_eq!(at.y > HEAD.y + 0.3, arms.raises_arm(hand), "{both:?}: {at}");
                    assert!(both.uses_hand(hand));
                }
            }
        }
        let one = G::RaiseLeftLegLeftArm;
        assert_eq!(
            one.together_with(G::RaiseRightArm),
            Some(G::RaiseLeftLegArms)
        );
        assert_eq!(
            one.together_with(G::RaiseRightLeg),
            Some(G::RaiseRightLegLeftArm)
        );
        assert_eq!(G::RaiseLeftLeg.together_with(G::RaiseRightLeg), None);
        assert_eq!(G::RaiseLeftLeg.together_with(G::Wave), None);
        assert_eq!(G::RaiseLeftArm.together_with(G::RaiseRightArm), None);
    }

    #[test]
    fn repeats_as_often_as_it_should() {
        assert_eq!(peaks(G::Nod, |t| G::Nod.head_tilt(t).x), 3);
        assert_eq!(peaks(G::ShakeHead, |t| G::ShakeHead.head_tilt(t).y), 3);
        assert_eq!(
            peaks(G::Clap, |t| -G::Clap
                .hand_target(true, t, HEAD, HIPS, 1.6)
                .x),
            6
        );
        assert_eq!(peaks(G::Jump, |t| G::Jump.hop(t)), 2);
        assert_eq!(peaks(G::JumpUp, |t| G::JumpUp.hop(t)), 2);
        for from in [0.0, HOP_S] {
            assert!((G::Jump.hop(from + (HOP_AIR.0 + HOP_AIR.1) * 0.5) - HOP_HEIGHT).abs() < 1e-4);
            assert!(
                G::Jump.hop(from + HOP_AIR.0 - 0.001) == 0.0
                    && G::Jump.hop(from + HOP_AIR.1 + 0.001) == 0.0
            );
            assert!(
                G::Jump.squat(from + 0.2) > 0.6 && G::Jump.squat(from + HOP_AIR.1 + 0.07) > 0.4
            );
        }
        assert_eq!(peaks(G::PushUps, |t| G::PushUps.prone(t)), 4);
        let middle = G::PushUps.duration() * 0.5;
        let hand = G::PushUps.hand_target(true, middle, HEAD, HIPS, 1.6);
        let (sin, cos) = G::PushUps.prone(middle).sin_cos();
        let above_the_floor = hand.y * cos - hand.z * sin + 1.6 * toes(G::PushUps.prone(middle));
        assert!(
            (0.0..0.06).contains(&above_the_floor),
            "{above_the_floor}: hands on the floor"
        );
        assert!(G::RaiseLeftLeg.leg_lift(true, 1.9) > 0.8 && G::RaiseLeftLeg.sway(1.9) == 0.0);
        assert!(G::RaiseLeftLeg.leg_lift(false, 1.9) == 0.0);
        let sways = |from: u8| {
            let times = (0..40_u8).map(|i| f32::from(from) + f32::from(i) * 0.05);
            times
                .map(|t| G::RaiseLeftLeg.sway(t).abs())
                .fold(0.0, f32::max)
        };
        assert!(sways(3) < sways(9) && sways(9) < sways(17), "ever more");
        assert!(sways(17) > 0.08);
        assert!(G::Crouch.squat(1.5) > 1.2 && G::Crouch.hop(1.5) == 0.0);
        let turns: Vec<f32> = (0..37u8)
            .map(|i| G::TurnAround.turn(f32::from(i) * 0.05))
            .collect();
        assert!(
            turns.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.4),
            "turns on evenly"
        );
        assert!(
            turns[0] == 0.0 && (turns[36] - TAU).abs() < 1e-4,
            "one full turn"
        );
    }

    #[test]
    fn drinks_in_sips() {
        let end = G::Drink.duration();
        assert!(drink_left(0.0) == 1.0 && drink_left(end) < 0.01);
        assert!(sip(0.0) == 0.0 && sip(end) == 0.0);
        let mut before = 1.0;
        let mut sips = 0;
        for t in (0..=100u8).map(|i| f32::from(i) * 0.05) {
            let left = drink_left(t);
            assert!(left <= before, "at {t}");
            // Nothing leaves the cup away from the mouth.
            assert!(cup_tilt(t) == 0.0 || sip(t) > 0.99, "at {t}");
            sips += u8::from(before > 0.75 && left <= 0.75 || before > 0.25 && left <= 0.25);
            before = left;
        }
        assert_eq!(sips, 2);
    }

    #[test]
    fn raises_the_glass_before_it_drinks() {
        let end = G::DrinkWater.duration();
        assert!(water_left(0.0) == 1.0 && (0.25..0.35).contains(&water_left(end)));
        let mut before = 1.0;
        for t in (0..=192u8).map(|i| f32::from(i) * 0.05) {
            assert!(toast(t) == 0.0 || straw_sip(t) == 0.0, "at {t}");
            let left = water_left(t);
            assert!(
                left <= before && (left == before || straw_sip(t) > 0.99),
                "at {t}"
            );
            assert!(draws(t) == 0.0 || straw_sip(t) > 0.99, "at {t}");
            before = left;
        }
        assert!(toast(1.7) == 1.0 && draws(5.0) == 1.0);
        assert!(!G::DrinkWater.is_meal() && G::DrinkWater.fills_mouth());
    }

    #[test]
    fn eats_in_bites() {
        for kind in [G::Eat, G::EatApple, G::EatCake] {
            let end = kind.duration();
            assert!(kind.food_left(0.0) == 1.0 && kind.food_left(end) < 0.01);
            let (mut t, mut before) = (0.0, 1.0);
            while t < end {
                let left = kind.food_left(t);
                assert!(
                    left <= before && (0.0..=0.75).contains(&kind.eating_mouth(t)),
                    "at {t}"
                );
                before = left;
                t += 0.05;
            }
            for bite in kind.bites() {
                assert!(kind.eating_mouth(bite - 0.01) > 0.7, "opens its mouth");
                assert!(kind.weight(*bite) == 1.0, "its hand is there");
            }
            assert!(kind.eating_mouth(end) == 0.0, "shuts its mouth at the end");
        }
        assert!(!G::Drink.eats() && G::Drink.food_left(1.0) == 1.0);
    }
}
