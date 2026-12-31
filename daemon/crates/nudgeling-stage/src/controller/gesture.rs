//! Playing gestures.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::Gesture;
use nudgeling_figure::gesture::{FALLS_S, LEG_DOWN_S, WOBBLES_S, cup_tilt, draws, straw_sip};
use nudgeling_figure::glass::{LEAVES_GLASS_S, breath_on_glass};
use nudgeling_protocol::{self as protocol, HandstandState, LookTarget};

use super::perch::{Perch, SEAT_FACING};
use super::{Controller, Event};
use crate::geom::{Rng, lerp};
use crate::shove::Flight;

/// Asked again after this long to turn around, it turns back.
const SHOWS_BACK_S: f32 = 4.0;
/// How far it turns to a friend, 1 = completely.
const FRIEND_FACING: f32 = 0.86;
/// Shortest and longest dance (s).
const DANCE_S: (f32, f32) = (6.0, 20.0);
/// Broken off in a hop or crouch it comes down (body heights/s) and gets up
/// (1/s) this fast. A gesture itself is never faster.
const HOP_SINKS: f32 = 3.0;
const SQUAT_RISES: f32 = 9.0;
/// So often a handstand does not get up, and ends in a fall: at the first try
/// and after a lot of practice.
const FAILS: (f32, f32) = (0.32, 0.04);
const FALLS: (f32, f32) = (0.36, 0.08);
/// Shortest handstand, how much longer the longest is, and how rare those are.
const HOLDS_S: (f32, f32) = (1.4, 3.0);
const LONGER_S: (f32, f32) = (7.0, 24.0);
const LONG_ONES: f32 = 1.8;
/// Out of breath it has so much less of its skill.
const TIRED: f32 = 0.6;
/// So far out of breath it has to rest, this long after its last move (s), but
/// not if it could not for that long.
const RESTS_FROM: f32 = 0.6;
const RESTS_AFTER_S: f32 = 0.5;
const FORGETS_REST_S: f32 = 8.0;
/// The hands are at the shoes (s).
const AT_SHOES_S: f32 = 1.7;

/// How a handstand turns out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fate {
    pub gets_up: bool,
    pub holds_s: f32,
    /// Loses the balance in the end.
    pub falls: bool,
}

impl Fate {
    /// `skill`: 0 = never did it before, 1 = as good as it gets.
    fn roll(skill: f32, rng: &mut Rng) -> Self {
        let by_skill = |(new, trained): (f32, f32)| lerp(new, trained, skill);
        let longer = by_skill(LONGER_S) * rng.share().powf(LONG_ONES);
        Self {
            gets_up: rng.share() >= by_skill(FAILS),
            holds_s: by_skill(HOLDS_S) + longer,
            falls: rng.share() < by_skill(FALLS),
        }
    }

    /// Time in the gesture after `clock` seconds: it stays upside down for as
    /// long as it can, and sways back and forth meanwhile.
    fn time(self, (from, to): (f32, f32), clock: f32) -> f32 {
        if clock <= from {
            return clock;
        }
        let share = (clock - from) / self.holds_s;
        if share >= 1.0 {
            return to + clock - from - self.holds_s;
        }
        // An odd number of ways from one end to the other.
        let ways = 1.0 + 2.0 * (0.5 * (self.holds_s / (to - from) - 1.0)).round().max(0.0);
        let there = 0.5 - 0.5 * (share * ways * std::f32::consts::PI).cos();
        from + (to - from) * there
    }
}

#[derive(Debug, Default)]
pub(super) struct Playing {
    pub motion: Option<Gesture>,
    pattern: usize,
    pub time: f32,
    length: f32,
    /// Height of a hop (m) and bent knees of a gesture. Only for the picture:
    /// the anchor stays on the floor.
    pub hop: f32,
    pub squat: f32,
    /// Of a handstand that gets up, and the seconds since it began.
    fate: Option<Fate>,
    clock: f32,
    /// Where it touches the friend it greets.
    meet: Vec2,
    /// How well it does acrobatics, 0..1.
    fitness: f32,
    /// It needs a rest, for so long now (s).
    needs_rest: Option<f32>,
    /// Side it was told to turn to and to stay: -1 left, 1 right, 0 = the user.
    stance: f32,
}

/// The gesture as the figure knows it.
#[must_use]
pub fn gesture_of(gesture: protocol::Gesture) -> Gesture {
    use protocol::Gesture as P;
    match gesture {
        P::Wave => Gesture::Wave,
        P::Stretch => Gesture::Stretch,
        P::Cheer => Gesture::Cheer,
        P::Flinch => Gesture::Flinch,
        P::Sulk => Gesture::Sulk,
        P::Nuzzle => Gesture::Nuzzle,
        P::Yawn => Gesture::Yawn,
        P::RubEyes => Gesture::RubEyes,
        P::Bow => Gesture::Bow,
        P::Heart => Gesture::Heart,
        P::Think => Gesture::Think,
        P::Sigh => Gesture::Sigh,
        P::Dance => Gesture::Dance,
        P::Rock => Gesture::Rock,
        P::Paper => Gesture::Paper,
        P::Scissors => Gesture::Scissors,
        P::RaiseRightArm => Gesture::RaiseRightArm,
        P::RaiseLeftArm => Gesture::RaiseLeftArm,
        P::RaiseArms => Gesture::RaiseArms,
        P::PointLeft => Gesture::PointLeft,
        P::PointRight => Gesture::PointRight,
        P::Nod => Gesture::Nod,
        P::ShakeHead => Gesture::ShakeHead,
        P::Clap => Gesture::Clap,
        P::Shrug => Gesture::Shrug,
        P::Crouch => Gesture::Crouch,
        P::Jump => Gesture::Jump,
        P::TurnAround => Gesture::TurnAround,
        // `Controller::play` takes the hand on the side of the pointer.
        P::PushAway => Gesture::PushAwayRight,
        P::FlingAway => Gesture::FlingAwayRight,
        P::Shiver => Gesture::Shiver,
        P::Fan => Gesture::Fan,
        P::Shelter => Gesture::Shelter,
        P::RaiseRightLeg => Gesture::RaiseRightLeg,
        P::RaiseLeftLeg => Gesture::RaiseLeftLeg,
        P::PushUps => Gesture::PushUps,
        P::ShowBack => Gesture::ShowBack,
        P::FaceUser => Gesture::FaceUser,
        P::TurnLeft => Gesture::TurnLeft,
        P::TurnRight => Gesture::TurnRight,
        P::TiltHeadLeft => Gesture::TiltHeadLeft,
        P::TiltHeadRight => Gesture::TiltHeadRight,
        P::LookUp => Gesture::LookUp,
        P::LookDown => Gesture::LookDown,
        P::LookLeft => Gesture::LookLeft,
        P::LookRight => Gesture::LookRight,
        P::CircleHead => Gesture::CircleHead,
        P::SwayHips => Gesture::SwayHips,
        P::CircleHips => Gesture::CircleHips,
        P::CircleShoulders => Gesture::CircleShoulders,
        P::BendSideways => Gesture::BendSideways,
        P::TouchToes => Gesture::TouchToes,
        P::WiggleFingers => Gesture::WiggleFingers,
        P::Kick => Gesture::Kick,
        P::PullLeftFoot => Gesture::PullLeftFoot,
        P::PullRightFoot => Gesture::PullRightFoot,
        P::Pirouette => Gesture::Pirouette,
        P::Backflip => Gesture::Backflip,
        P::Frontflip => Gesture::Frontflip,
        P::TouchNose => Gesture::TouchNose,
        P::FingerToLips => Gesture::FingerToLips,
        P::TouchCheeks => Gesture::TouchCheeks,
        P::TouchEars => Gesture::TouchEars,
        P::CoverEyes => Gesture::CoverEyes,
        P::TouchHead => Gesture::TouchHead,
        P::TouchBelly => Gesture::TouchBelly,
        P::TouchShoulders => Gesture::TouchShoulders,
        P::TouchKnees => Gesture::TouchKnees,
        P::TouchArm => Gesture::TouchArm,
        P::TouchHands => Gesture::TouchHands,
        P::TouchNeck => Gesture::TouchNeck,
        P::TouchThighs => Gesture::TouchThighs,
        P::RubBottom => Gesture::RubBottom,
        P::HandsOnHips => Gesture::HandsOnHips,
        P::ThumbsUp => Gesture::ThumbsUp,
        P::Victory => Gesture::Victory,
        P::CheckTime => Gesture::CheckTime,
        P::LookAfar => Gesture::LookAfar,
        P::BrushHair => Gesture::BrushHair,
        P::RestChin => Gesture::RestChin,
        P::KnockGlass => Gesture::KnockGlass,
        P::BreatheGlass => Gesture::BreatheGlass,
        P::StickOutTongue => Gesture::StickOutTongue,
        P::PullEyelid => Gesture::PullEyelid,
        P::MakeFace => Gesture::MakeFace,
        P::RollEyes => Gesture::RollEyes,
        P::Facepalm => Gesture::Facepalm,
        P::NobleLaugh => Gesture::NobleLaugh,
        P::PokeFingers => Gesture::PokeFingers,
        P::DrinkWater => Gesture::DrinkWater,
        // Choose once, before the controller starts the motion.
        P::Handstand if Rng::default().share() < 0.5 => Gesture::HandstandFront,
        P::Handstand | P::HandstandSide => Gesture::Handstand,
        P::HandstandFront => Gesture::HandstandFront,
        // `Controller::play` takes the side with more room.
        P::Cartwheel => Gesture::CartwheelRight,
    }
}

/// The pointer is flung up to this close to the edge of the screen, and so far
/// up on its way (shares of the height of the figure).
const EDGE_SHARE: f32 = 0.04;
const RISE_SHARE: f32 = 0.3;

/// Whole rounds of a clip, so that a dance does not break off in the middle.
fn dance_length(clip: f32) -> f32 {
    ((DANCE_S.0 / clip).ceil() * clip).min(DANCE_S.1)
}

/// To sit up from lying down, before it eats.
const SITS_UP_S: f32 = 0.9;

impl Controller {
    /// Ignored while it is occupied or carried.
    pub fn play(&mut self, motion: Gesture) {
        let skill = self.gesture.fitness * (1.0 - TIRED * self.out_of_breath());
        self.play_with(motion, Fate::roll(skill, &mut Rng::default()));
    }

    /// See [`protocol::DaemonToStage::Fitness`].
    pub const fn set_fitness(&mut self, skill: f32) {
        self.gesture.fitness = skill.clamp(0.0, 1.0);
    }

    /// How much of its breath a second of what it does takes.
    pub(super) fn workout(&self) -> f32 {
        let effort = self.gesture.motion.map_or(0.0, Gesture::workout);
        // Whoever is in training has more of it.
        effort * (1.0 - 0.5 * self.gesture.fitness)
    }

    /// After too much acrobatics it puts its hands on its knees for a while.
    pub(super) fn rest_a_little(&mut self, delta: f32) {
        if self.workout() > 0.0 {
            let is_spent = self.out_of_breath() >= RESTS_FROM;
            self.gesture.needs_rest = is_spent.then_some(0.0);
            return;
        }
        let Some(waited) = &mut self.gesture.needs_rest else {
            return;
        };
        *waited += delta;
        let waited = *waited;
        if waited > FORGETS_REST_S {
            self.gesture.needs_rest = None;
        } else if waited >= RESTS_AFTER_S
            && self.is_free()
            && self.visible
            && !self.walk.is_moving
            && !self.is_gesturing()
        {
            self.gesture.needs_rest = None;
            self.play(Gesture::CatchBreath);
            if self.gesture.motion == Some(Gesture::CatchBreath) {
                self.events.push(Event::OutOfBreath);
            }
        }
    }

    /// The same, but it is known how a handstand turns out.
    pub fn play_with(&mut self, mut motion: Gesture, fate: Fate) {
        if self.busy || self.is_carried() || self.perch.state == Perch::Explore {
            return;
        }
        if self.is_pulled().is_some() && !self.pulls_away_for(motion) {
            return;
        }
        if matches!(motion, Gesture::ShowBack | Gesture::FaceUser)
            && self.gesture.motion == Some(Gesture::ShowBack)
        {
            // Told twice at once, by the ear and by the model, it stays.
            if motion == Gesture::ShowBack && self.gesture.time < SHOWS_BACK_S {
                return;
            }
            let turns_back = Gesture::ShowBack.turns_back_at();
            self.gesture.time = self.gesture.time.max(turns_back);
            return;
        }
        let both = (self.gesture.motion).and_then(|now| now.together_with(motion));
        if let Some(both) = both.filter(|_| self.perch.state == Perch::None) {
            let stands = self.gesture.motion.is_some_and(Gesture::is_on_one_leg);
            let puts_down = self.gesture.time >= self.gesture.length - LEG_DOWN_S;
            if stands && !puts_down {
                // It goes on standing there and only moves its arms, or the
                // other leg comes up after a moment.
                let is_same_leg =
                    self.gesture.motion.and_then(Gesture::raised_leg) == both.raised_leg();
                self.gesture.motion = Some(both);
                if !is_same_leg {
                    self.gesture.time = 0.0;
                }
                return;
            }
            motion = both;
        }
        self.stop_gesture();
        if self.perch.state == Perch::None {
            let before = self.gesture.stance;
            if motion.turns_to() != 0.0 {
                if motion.turns_to() == before {
                    return;
                }
                self.gesture.stance = motion.turns_to();
                self.rig.set_facing(motion.turns_to());
            } else if matches!(motion, Gesture::ShowBack | Gesture::FaceUser) {
                self.gesture.stance = 0.0;
                if motion == Gesture::FaceUser && before != 0.0 {
                    self.rig.set_facing(0.0);
                    // The same small steps, back the other way.
                    motion = if before > 0.0 {
                        Gesture::TurnLeft
                    } else {
                        Gesture::TurnRight
                    };
                }
            }
        }
        motion = match motion {
            Gesture::CartwheelRight if self.roomier_side() < 0.0 => Gesture::CartwheelLeft,
            Gesture::PushAwayRight if self.pushes_to() < 0.0 => Gesture::PushAwayLeft,
            Gesture::FlingAwayRight if self.flings_to().to.x < self.pointer.x => {
                Gesture::FlingAwayLeft
            }
            _ => motion,
        };
        if self.perch.state == Perch::None {
            if self.walk.is_moving {
                // Not while walking: it stops for it.
                self.stop_moving();
            }
            let is_with_friend = matches!(self.face.look, LookTarget::Friend { .. });
            if motion.faces_user() || (motion.is_for_company() && !is_with_friend) {
                self.rig.set_facing(0.0);
            }
        } else if motion.is_standing_only() {
            // A leg cannot come up there: it only draws it in.
            motion = match motion {
                Gesture::PullLeftFoot | Gesture::PullRightFoot | Gesture::Kick => Gesture::Flinch,
                _ => Gesture::Cheer,
            };
        }
        if !fate.gets_up {
            motion = motion.failing();
        }
        let mut length = motion.duration();
        if motion == Gesture::Dance {
            let clip = self.rig.choose_dance();
            if clip > 0.0 {
                length = dance_length(clip);
            }
        }
        if motion == Gesture::Sulk {
            // Turned away from the user.
            self.rig.set_facing(-0.6);
        }
        if motion == Gesture::RubBottom {
            // So that the user sees where it hurts.
            self.rig.set_facing(0.55 * self.roomier_side());
        }
        if motion == Gesture::LookAfar {
            // Away from the screen.
            self.rig.set_facing(0.6 * self.roomier_side());
        }
        if motion.is_from_the_side() {
            // Seen from the side, with the head where there is more room.
            self.rig.set_facing(self.roomier_side());
        }
        if motion.is_on_one_leg() {
            self.events.push(Event::OneLeg(protocol::OneLeg::Stands));
        }
        if motion == Gesture::Shelter {
            self.gesture.pattern = Rng::default().pick(3);
        }
        if motion.fills_mouth() && self.rig.lies() {
            // Sits up first.
            self.gesture.time = -SITS_UP_S;
        }
        self.gesture.motion = Some(motion);
        self.gesture.length = length;
        self.gesture.fate = motion.hold().map(|_| fate);
        self.gesture.clock = 0.0;
    }

    /// Turns for something it is about to do: that ends how it was told to stand.
    pub fn turn_to(&mut self, facing: f32) {
        self.gesture.stance = 0.0;
        self.rig.set_facing(facing);
    }

    /// It was told to stand turned to a side of the screen.
    #[must_use]
    pub fn stands_sideways(&self) -> bool {
        self.gesture.stance != 0.0
    }

    /// Back to how it was told to stand, after a walk or a gesture that faces
    /// the user. Taken away from there it forgets about it.
    pub(super) fn keep_stance(&mut self) {
        if self.gesture.stance == 0.0 {
            return;
        }
        if self.is_carried() || self.is_seat_bound() {
            self.gesture.stance = 0.0;
        } else if !self.busy && !self.walk.is_moving && !self.is_gesturing() {
            self.rig.set_facing(self.gesture.stance);
        }
    }

    /// Bends down to its shoes, turned to `side` (-1 left, 1 right), if it stands
    /// there and has time for it; see [`Event::HandsAtShoes`].
    pub fn changes_shoes(&mut self, side: f32) -> bool {
        if !self.is_free() || !self.visible || self.is_mouth_full() {
            return false;
        }
        self.play(Gesture::Shoes);
        let bends = self.gesture.motion == Some(Gesture::Shoes);
        if bends {
            self.rig.set_facing(side);
        }
        bends
    }

    /// While it bends down for its shoes: seconds until its hands are there,
    /// negative afterwards.
    #[must_use]
    pub fn hands_at_shoes_in(&self) -> Option<f32> {
        let bends = self.gesture.motion == Some(Gesture::Shoes);
        bends.then_some(AT_SHOES_S - self.gesture.time)
    }

    /// Puts the raised leg down again.
    pub fn lower_leg(&mut self) {
        if self.gesture.motion.is_some_and(Gesture::is_on_one_leg) {
            let puts_down = self.gesture.length - LEG_DOWN_S;
            self.gesture.time = self.gesture.time.max(puts_down);
        }
    }

    /// Its hand leaves the glass, if it lies there.
    pub fn takes_hand_off_glass(&mut self) {
        let lies = matches!(
            self.gesture.motion,
            Some(Gesture::HandOnGlassLeft | Gesture::HandOnGlassRight)
        );
        if lies {
            let leaves = self.gesture.length - LEAVES_GLASS_S;
            self.gesture.time = self.gesture.time.max(leaves);
        }
    }

    /// Greets the friend on the other side of `meet` (desktop pixels), where
    /// their hands touch.
    pub fn greet(&mut self, how: protocol::Greeting, meet: Vec2) {
        if !self.is_free() {
            return;
        }
        let motion = match how {
            protocol::Greeting::Hug => Gesture::Hug,
            protocol::Greeting::FistBump => Gesture::FistBump,
            protocol::Greeting::HighFive => Gesture::HighFive,
        };
        self.play(motion);
        if self.gesture.motion != Some(motion) {
            return;
        }
        self.gesture.meet = meet;
        self.rig
            .set_meeting(Some(self.space.screen_to_world(meet, 0.0)));
        // Not quite: one still sees the faces.
        let side = if meet.x < self.anchor.x { -1.0 } else { 1.0 };
        self.rig.set_facing(side * FRIEND_FACING);
    }

    /// Eyes of the friend it greets, about, for its own `eyes`.
    pub(super) fn friend(&self, eyes: Vec3) -> Option<Vec3> {
        self.gesture.motion.filter(|m| m.greets())?;
        let x = 2.0 * self.gesture.meet.x - self.anchor.x;
        let at = self
            .space
            .screen_to_world(vec2(x, self.gesture.meet.y), 0.0);
        Some(at.with_y(eyes.y))
    }

    /// Side of its screen that is farther away: -1 left, 1 right.
    #[allow(clippy::cast_precision_loss)]
    #[must_use]
    pub fn roomier_side(&self) -> f32 {
        let layout = &self.space.layout;
        let screen = layout.screens()[layout.index_at(self.anchor)].rect;
        let middle = screen.x as f32 + screen.width as f32 * 0.5;
        if self.anchor.x > middle { -1.0 } else { 1.0 }
    }

    /// Side of the figure the pointer is on, where it pushes it away to.
    #[must_use]
    pub fn pushes_to(&self) -> f32 {
        if self.pointer.x < self.anchor.x {
            -1.0
        } else {
            1.0
        }
    }

    /// Flight of the pointer to the edge of its screen, a little upwards. It
    /// goes to its side of the figure, or across if that edge is too close.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn flings_to(&self) -> Flight {
        let (at, height) = (self.pointer, self.height_px());
        let layout = &self.space.layout;
        let screen = layout.screens()[layout.index_at(at)].rect;
        let margin = height * EDGE_SHARE;
        let min = vec2(screen.x as f32, screen.y as f32) + margin;
        let size = vec2(screen.width as f32, screen.height as f32);
        let max = (min + size - 2.0 * margin).max(min);
        let (near, far) = if self.pushes_to() < 0.0 {
            (min.x, max.x)
        } else {
            (max.x, min.x)
        };
        let is_too_close = (near - at.x).abs() < height && (far - at.x).abs() > (near - at.x).abs();
        let x = if is_too_close { far } else { near };
        Flight {
            to: vec2(x, at.y - height * RISE_SHARE).clamp(min, max),
            within: (min, max),
        }
    }

    #[must_use]
    pub fn is_pushing_away(&self) -> bool {
        matches!(
            self.gesture.motion,
            Some(Gesture::PushAwayLeft | Gesture::PushAwayRight)
        )
    }

    #[must_use]
    pub fn is_flinging_away(&self) -> bool {
        matches!(
            self.gesture.motion,
            Some(Gesture::FlingAwayLeft | Gesture::FlingAwayRight)
        )
    }

    #[must_use]
    pub fn is_gesturing(&self) -> bool {
        self.gesture.motion.is_some()
    }

    /// What it plays right now.
    #[must_use]
    pub fn gesture(&self) -> Option<Gesture> {
        self.gesture.motion
    }

    /// Also while it drinks.
    #[must_use]
    pub fn is_eating(&self) -> bool {
        self.gesture.motion.is_some_and(Gesture::is_meal)
    }

    /// It eats or drinks, given to it or its own.
    #[must_use]
    pub fn is_mouth_full(&self) -> bool {
        self.gesture.motion.is_some_and(Gesture::fills_mouth)
    }

    /// Stays fixed through opening and closing.
    pub(crate) fn umbrella_pattern(&self) -> usize {
        self.gesture.pattern
    }

    /// Seconds since the current gesture began.
    #[must_use]
    pub fn gesture_time(&self) -> f32 {
        self.gesture.time
    }

    pub fn stop_gesture(&mut self) {
        let Some(motion) = self.gesture.motion.take() else {
            return;
        };
        let time = std::mem::take(&mut self.gesture.time);
        let finished = time >= self.gesture.length;
        let is_turned = matches!(motion, Gesture::RubBottom | Gesture::LookAfar);
        if (motion.is_from_the_side() || is_turned) && !self.walk.is_moving {
            self.rig.set_facing(0.0);
        }
        if motion == Gesture::Sulk && !self.walk.is_moving {
            self.rig.set_facing(if self.perch.state == Perch::Seated {
                SEAT_FACING
            } else {
                0.0
            });
        }
        if motion.greets() {
            self.rig.set_meeting(None);
            if !self.walk.is_moving {
                self.rig.set_facing(0.0);
            }
        }
        if motion.touches_glass() {
            self.rig.set_glass(None);
        }
        self.rig.set_gesture("", 0.0);
        if motion.is_on_one_leg() {
            self.events.push(Event::OneLeg(protocol::OneLeg::Down));
        }
        if motion == Gesture::Shoes && time < AT_SHOES_S {
            // Broken off: they change all the same.
            self.events.push(Event::HandsAtShoes);
        }
        if motion.is_handstand() && finished {
            let held = self.gesture.fate.map(|fate| fate.holds_s);
            let state = held.map_or(HandstandState::Failed, |_| HandstandState::Down);
            self.events
                .push(Event::Handstand(state, held.unwrap_or_default()));
        }
        let turns = matches!(
            motion,
            Gesture::Pirouette | Gesture::CartwheelLeft | Gesture::CartwheelRight
        );
        if finished && turns {
            self.grows_dizzy();
        }
        let had_mouth_open = motion.fills_mouth() || motion == Gesture::BreatheGlass;
        if had_mouth_open && !self.is_talking() {
            self.rig.set_viseme("sil", 0.0);
        }
        if motion.is_meal() {
            // The core and the empty plate do not count.
            let finished = finished || motion.bites().last().is_some_and(|last| time >= *last);
            self.events.push(Event::MealOver { finished });
        }
    }

    /// Hop and bent knees of the gesture, or what is left of them.
    pub(super) fn update_offsets(&mut self, delta: f32) {
        let height = self.rig.height();
        let (motion, time) = (self.gesture.motion, self.gesture.time);
        let hop = motion.map_or(0.0, |m| m.hop(time)) * height;
        let hop = hop.max(self.gesture.hop - HOP_SINKS * height * delta);
        if hop != self.gesture.hop {
            self.gesture.hop = hop;
            self.sync_position();
        }
        if self.trip.trip.is_some() {
            // Bends its knees itself.
            self.gesture.squat = 0.0;
            return;
        }
        let squat = motion
            .map_or(0.0, |m| m.squat(time))
            .max(self.gesture.squat - SQUAT_RISES * delta);
        if squat != self.gesture.squat {
            self.gesture.squat = squat;
            self.rig.set_crouch(squat);
        }
    }

    pub(super) fn update_gesture(&mut self, delta: f32) {
        let Some(motion) = self.gesture.motion else {
            return;
        };
        let before = self.gesture.time;
        self.gesture.clock += delta;
        self.gesture.time = match (self.gesture.fate, motion.hold()) {
            (Some(fate), Some(hold)) => fate.time(hold, self.gesture.clock),
            _ => before + delta,
        };
        let time = self.gesture.time;
        let lost_floor = (self.is_carried() || self.is_seat_bound()) && motion.is_standing_only();
        if self.busy || self.walk.is_moving || lost_floor || time >= self.gesture.length {
            self.stop_gesture();
            return;
        }
        if motion.is_on_one_leg() {
            let passes = |at: f32| before < at && time >= at;
            if passes(WOBBLES_S) {
                self.events.push(Event::OneLeg(protocol::OneLeg::Wobbles));
            }
            if passes(FALLS_S) && time < self.gesture.length - LEG_DOWN_S {
                // To the side of the leg in the air.
                let side = if motion.raised_leg() == Some(true) {
                    1.0
                } else {
                    -1.0
                };
                self.topple(side);
                self.events.push(Event::OneLeg(protocol::OneLeg::Fell));
                return;
            }
        }
        if motion
            .blinks_at()
            .is_some_and(|at| before < at && time >= at)
        {
            self.blink();
        }
        if motion == Gesture::Shoes && before < AT_SHOES_S && time >= AT_SHOES_S {
            self.events.push(Event::HandsAtShoes);
        }
        if let (Some(fate), Some((up, _))) = (self.gesture.fate, motion.hold()) {
            let clock = self.gesture.clock;
            let passes = |at: f32| clock - delta < at && clock >= at;
            if passes(up) {
                self.events.push(Event::Handstand(HandstandState::Up, 0.0));
            }
            if fate.falls && passes(up + fate.holds_s) {
                // On over its back, or to a side.
                let side = self.roomier_side();
                self.topple(side);
                self.events
                    .push(Event::Handstand(HandstandState::Fell, fate.holds_s));
                return;
            }
        }
        self.rig.set_gesture(motion.name(), time);
        if motion.eats() && !self.is_talking() {
            self.rig.set_viseme("aa", motion.eating_mouth(time));
        }
        if motion == Gesture::BreatheGlass && !self.is_talking() {
            self.rig.set_viseme("oh", 0.6 * breath_on_glass(time));
        }
        if motion == Gesture::Drink && !self.is_talking() {
            self.rig.set_viseme("ou", 0.45 * cup_tilt(time));
        }
        if motion == Gesture::DrinkWater && !self.is_talking() {
            self.rig
                .set_viseme("ou", 0.45 * straw_sip(time) + 0.2 * draws(time));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Fate, dance_length};
    use crate::geom::Rng;

    #[test]
    fn every_handstand_is_different() {
        let mut rng = Rng::new(7);
        let mut try_often =
            |skill| -> Vec<Fate> { (0..400).map(|_| Fate::roll(skill, &mut rng)).collect() };
        let share = |all: &[Fate], of: fn(&Fate) -> bool| all.iter().filter(|f| of(f)).count();
        let (new, all) = (try_often(0.0), try_often(1.0));
        let fails: fn(&Fate) -> bool = |f| !f.gets_up;
        assert!(
            (90..170).contains(&share(&new, fails)),
            "many fail at first"
        );
        assert!((4..40).contains(&share(&all, fails)), "even the best fail");
        assert!(share(&new, |f| f.falls) > 2 * share(&all, |f| f.falls));
        assert_eq!(share(&new, |f| f.holds_s > 9.0), 0);
        assert!(share(&all, |f| f.holds_s > 12.0) > 80);
        assert!(share(&all, |f| f.holds_s < 6.0) > 80, "not always long");
        for fate in all.iter().take(50) {
            let end = 2.0 + fate.holds_s + 2.0;
            let mut before = 0.0;
            for i in 0..2000_u16 {
                let clock = f32::from(i) * 0.01;
                let now = fate.time((2.0, 5.6), clock);
                assert!((now - before).abs() < 0.05, "no jump: {fate:?} at {clock}");
                let is_up = clock > 2.0 && clock < 2.0 + fate.holds_s;
                assert!(!is_up || (2.0..=5.6).contains(&now));
                before = now;
            }
            assert!((fate.time((2.0, 5.6), end) - 7.6).abs() < 1e-3);
        }
    }

    #[test]
    fn dances_whole_rounds() {
        assert!(
            (dance_length(2.5) - 7.5).abs() < 1e-4,
            "short dances go round"
        );
        assert!(
            (dance_length(7.8) - 7.8).abs() < 1e-4,
            "a long one is danced once"
        );
        assert_eq!(dance_length(90.0), 20.0, "no dance goes on forever");
    }
}
