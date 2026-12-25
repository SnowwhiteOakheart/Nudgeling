//! Playing gestures.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::Gesture;
use nudgeling_figure::gesture::{FALLS_S, LEG_DOWN_S, WOBBLES_S, eating_mouth};
use nudgeling_protocol as protocol;

use super::perch::{Perch, SEAT_FACING};
use super::{Controller, Event};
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

#[derive(Debug, Default)]
pub(super) struct Playing {
    pub motion: Option<Gesture>,
    pub time: f32,
    length: f32,
    /// Height of a hop (m) and bent knees of a gesture. Only for the picture:
    /// the anchor stays on the floor.
    pub hop: f32,
    pub squat: f32,
    /// Where it touches the friend it greets.
    meet: Vec2,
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
        P::Pirouette => Gesture::Pirouette,
        P::Backflip => Gesture::Backflip,
        // Choose once, before the controller starts the motion.
        P::Handstand if crate::geom::Rng::default().share() < 0.5 => Gesture::HandstandFront,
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

impl Controller {
    /// Ignored while it is occupied or carried.
    pub fn play(&mut self, mut motion: Gesture) {
        if self.busy || self.is_carried() || self.perch.state == Perch::Explore {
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
        self.stop_gesture();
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
            if motion.faces_user() {
                self.rig.set_facing(0.0);
            }
        } else if motion.is_standing_only() {
            motion = Gesture::Cheer;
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
        if motion.is_from_the_side() {
            // Seen from the side, with the head where there is more room.
            self.rig.set_facing(self.roomier_side());
        }
        if motion.is_on_one_leg() {
            self.events.push(Event::OneLeg(protocol::OneLeg::Stands));
        }
        self.gesture.motion = Some(motion);
        self.gesture.length = length;
    }

    /// Puts the raised leg down again.
    pub fn lower_leg(&mut self) {
        if self.gesture.motion.is_some_and(Gesture::is_on_one_leg) {
            let puts_down = self.gesture.length - LEG_DOWN_S;
            self.gesture.time = self.gesture.time.max(puts_down);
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
    fn roomier_side(&self) -> f32 {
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

    #[must_use]
    pub fn is_eating(&self) -> bool {
        self.gesture.motion == Some(Gesture::Eat)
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
        let finished = self.gesture.time >= self.gesture.length;
        self.gesture.time = 0.0;
        if motion.is_from_the_side() && !self.walk.is_moving {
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
        self.rig.set_gesture("", 0.0);
        if motion.is_on_one_leg() {
            self.events.push(Event::OneLeg(protocol::OneLeg::Down));
        }
        if motion == Gesture::Eat {
            if !self.is_talking() {
                self.rig.set_viseme("sil", 0.0);
            }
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
        self.gesture.time += delta;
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
                let side = if motion == Gesture::RaiseLeftLeg {
                    1.0
                } else {
                    -1.0
                };
                self.topple(side);
                return;
            }
        }
        self.rig.set_gesture(motion.name(), time);
        if motion == Gesture::Eat && !self.is_talking() {
            self.rig.set_viseme("aa", eating_mouth(time));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::dance_length;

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
