//! Its body in a talk: listens, thinks, and moves hands and head with its words.

use glam::Vec3;
use nudgeling_figure::talking::Talk;
use nudgeling_protocol::{Attention, LookTarget, MoodLabel, Posture, SpeechBeat};

use super::Controller;
use super::perch::Perch;
use crate::body::attention::{Eyes, Listening, Manner};
use crate::body::beats::Beats;
use crate::geom::Rng;

/// Thinking it turns its head only this share of the way to where its eyes go.
const HEAD_GOES_ALONG: f32 = 0.6;

/// What else keeps it busy, as the stage knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Engaged {
    #[default]
    No,
    /// Its hands hold something or play: only the head takes part in a talk.
    Hands,
    /// Lies in bed.
    Wholly,
}

#[derive(Debug)]
pub(super) struct Talking {
    pub listening: Listening,
    beats: Beats,
    engaged: Engaged,
}

impl Default for Talking {
    fn default() -> Self {
        Self {
            listening: Listening::new(Rng::default()),
            beats: Beats::new(Rng::default()),
            engaged: Engaged::No,
        }
    }
}

/// How large its movements are while it talks.
const fn size_of(posture: Posture, mood: Option<MoodLabel>) -> f32 {
    match (posture, mood) {
        (Posture::Confident, _) => 1.25,
        (Posture::Proud | Posture::Tender, _) => 0.8,
        (Posture::Sulky, _) => 0.6,
        (Posture::Shy, _) => 0.5,
        (Posture::Natural, Some(MoodLabel::Excited)) => 1.2,
        (Posture::Natural, Some(MoodLabel::Playful)) => 1.1,
        (Posture::Natural, Some(MoodLabel::Calm | MoodLabel::Grumpy)) => 0.9,
        (Posture::Natural, Some(MoodLabel::Bored)) => 0.7,
        (Posture::Natural, Some(MoodLabel::Sleepy)) => 0.45,
        (Posture::Natural, Some(MoodLabel::Cheerful) | None) => 1.0,
    }
}

impl Controller {
    /// Listens to the user, or thinks about what they said.
    pub fn set_attention(&mut self, attention: Attention) {
        let manner = self.manner();
        let talking = &mut self.talking;
        talking.listening.set(attention, self.time, manner);
        // From a friend back to the user.
        let is_with_friend = matches!(self.face.look, LookTarget::Friend { .. });
        if attention != Attention::Free && is_with_friend && self.may_turn() {
            self.rig.set_facing(0.0);
        }
    }

    /// Told by the stage in every frame.
    pub fn set_engaged(&mut self, engaged: Engaged) {
        self.talking.engaged = engaged;
    }

    /// The user talks to it, it thinks about that, or it talks itself.
    #[must_use]
    pub fn is_in_talk(&self) -> bool {
        self.is_talking() || self.attends()
    }

    /// The same without its own words.
    pub(super) fn attends(&self) -> bool {
        self.talking.listening.state() != Attention::Free
    }

    /// Moves so much in a talk that every frame counts.
    pub(super) fn moves_in_talk(&self) -> bool {
        let talking = &self.talking;
        talking.beats.is_moving()
            || (self.attends() && (talking.listening.is_moving() || self.face.gaze.is_moving()))
    }

    /// What hands and head do while it says that utterance.
    pub fn set_beats(&mut self, utterance: u64, beats: Vec<SpeechBeat>) {
        self.talking.beats.add(utterance, beats, self.time);
    }

    /// No word of that utterance follows.
    pub(super) fn stop_beats(&mut self, utterance: u64) {
        self.talking.beats.stop(utterance, self.time);
    }

    fn manner(&self) -> Manner {
        let is_sleepy = self.mood() == Some(MoodLabel::Sleepy);
        Manner::of(self.posture(), is_sleepy)
    }

    /// Its body has nothing more important to do than to talk.
    fn takes_part(&self) -> bool {
        let sits_or_stands = matches!(
            self.perch.state,
            Perch::None | Perch::Approach | Perch::Seated | Perch::Lean
        );
        self.visible
            && !self.busy
            && !self.is_carried()
            && self.carry.doll.is_none()
            && sits_or_stands
            && !self.is_stumbling()
            && !self.is_squeezed()
            && !self.is_gesturing()
            && !self.is_begging()
            && !self.is_seen_alone()
            && self.talking.engaged != Engaged::Wholly
    }

    /// Where it looks in a talk: its eyes, its head, and whether that is the
    /// face of the user.
    pub(super) fn attentive_look(&self, eyes: Vec3, user: Vec3) -> Option<(Vec3, Vec3, bool)> {
        let to = (user - eyes).normalize_or(Vec3::Z);
        Some(match self.talking.listening.eyes()? {
            Eyes::User => (user, user, true),
            Eyes::Aside(at) => {
                let aside = (to + at.extend(0.0)).normalize_or(Vec3::Z);
                let head = to.lerp(aside, HEAD_GOES_ALONG).normalize_or(Vec3::Z);
                (eyes + aside, eyes + head, false)
            }
        })
    }

    /// After the lip-sync, whose clock the words have.
    pub(super) fn update_talk(&mut self, delta: f32) {
        let (manner, takes_part) = (self.manner(), self.takes_part());
        let says = self.says();
        let size = size_of(self.posture(), self.mood());
        let is_free = takes_part
            && self.talking.engaged == Engaged::No
            && self.perch.state == Perch::None
            && !self.walk.is_moving;
        let talking = &mut self.talking;
        talking
            .listening
            .update(self.time, delta, manner, takes_part);
        talking.beats.update(self.time, says, size);
        let strokes = if takes_part {
            talking.beats.strokes(self.time)
        } else {
            Default::default()
        };
        self.rig.set_talk(&Talk {
            lean: talking.listening.lean(),
            head: talking.listening.head(self.time),
            is_free,
            strokes,
        });
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec3, vec2};
    use nudgeling_figure::Gesture;
    use nudgeling_protocol::{
        Attention, BeatKind, LookTarget, Posture, ScreenPoint, SpeechBeat, Viseme, VisemeFrame,
    };

    use super::Engaged;
    use crate::controller::Controller;
    use crate::test_rig::{DT, Seen, controller_and_rig, run};

    fn sentence(ms: u32) -> Vec<VisemeFrame> {
        let frame = |i| VisemeFrame {
            start_ms: i * 100,
            duration_ms: 100,
            viseme: Viseme::Aa,
            weight: 0.6,
        };
        (0..ms / 100).map(frame).collect()
    }

    fn beat(at_ms: u32) -> SpeechBeat {
        SpeechBeat {
            at_ms,
            kind: BeatKind::Open,
            strength: 1.0,
        }
    }

    fn moves(seen: &Seen) -> bool {
        seen.talk.strokes.iter().flatten().any(|s| s.share() > 0.1)
    }

    /// Share of the next seconds its eyes are on the user.
    fn on_user(c: &mut Controller, seen: &std::cell::RefCell<Seen>, seconds: f32) -> f32 {
        let steps = (seconds / DT) as usize;
        let on = (0..steps).filter(|_| {
            c.update(DT);
            let eyes = c.rig().eye_position();
            let user = (c.space.camera().position - eyes).normalize();
            (seen.borrow().look.0 - eyes).angle_between(user) < 0.06
        });
        on.count() as f32 / steps as f32
    }

    #[test]
    fn turns_from_a_friend_to_the_user_who_speaks() {
        let (mut c, seen) = controller_and_rig();
        let point = ScreenPoint::new(c.anchor.x as i32 - 400, 1200);
        c.set_look_target(LookTarget::Friend { point });
        run(&mut c, 1.0);
        assert!(seen.borrow().facing < 0.0);
        c.set_attention(Attention::Listens);
        run(&mut c, 0.3);
        assert_eq!(seen.borrow().facing, 0.0);
        assert!(on_user(&mut c, &seen, 20.0) > 0.8);
        assert!(seen.borrow().talk.lean > 0.02, "leans in");
        c.set_attention(Attention::Free);
        run(&mut c, 2.0);
        assert!(seen.borrow().facing < 0.0, "back to the friend");
        assert!(seen.borrow().talk.lean.abs() < 0.005);
    }

    #[test]
    fn thinks_until_it_speaks() {
        let (mut c, seen) = controller_and_rig();
        c.set_attention(Attention::Thinks);
        let share = on_user(&mut c, &seen, 20.0);
        assert!((0.02..0.6).contains(&share), "looks away: {share}");
        c.speak(1, sentence(1200));
        assert!(!c.attends());
        run(&mut c, 0.3);
        assert!(on_user(&mut c, &seen, 0.8) > 0.9, "tells it the user");
    }

    #[test]
    fn a_sulky_one_listens_with_glances() {
        let (mut c, seen) = controller_and_rig();
        c.set_posture(Posture::Sulky);
        c.set_attention(Attention::Listens);
        run(&mut c, 2.0);
        let share = on_user(&mut c, &seen, 50.0);
        assert!((0.08..0.5).contains(&share), "{share}");
        assert!(seen.borrow().talk.lean.abs() < 0.01);
    }

    #[test]
    fn a_talk_needs_every_frame_only_while_something_moves() {
        let (mut c, _) = controller_and_rig();
        run(&mut c, 2.0);
        c.set_attention(Attention::Listens);
        let steps = 40 * 60;
        let lively = (0..steps).filter(|_| {
            c.update(DT);
            c.is_lively()
        });
        let share = lively.count() as f32 / steps as f32;
        assert!((0.005..0.4).contains(&share), "{share}");
        c.set_attention(Attention::Free);
        run(&mut c, 4.0);
        for _ in 0..steps {
            c.update(DT);
            assert!(!c.is_lively(), "nobody talks");
        }
    }

    #[test]
    fn hands_go_along_with_its_words() {
        let (mut c, seen) = controller_and_rig();
        c.set_beats(1, vec![beat(400), beat(2500)]);
        run(&mut c, 0.5);
        assert!(!moves(&seen.borrow()), "it does not speak yet");
        c.speak(1, sentence(3000));
        run(&mut c, 0.4);
        assert!(moves(&seen.borrow()) && seen.borrow().talk.is_free);
        c.stop_speaking(1);
        run(&mut c, 0.4);
        assert!(!moves(&seen.borrow()) && !c.is_lively());
        // The beats come after the first visemes.
        c.speak(2, sentence(2000));
        run(&mut c, 0.2);
        c.set_beats(2, vec![beat(600)]);
        run(&mut c, 0.45);
        assert!(moves(&seen.borrow()));
    }

    #[test]
    fn whatever_it_does_goes_on() {
        let part = |prepare: fn(&mut Controller)| {
            let (mut c, seen) = controller_and_rig();
            prepare(&mut c);
            c.set_attention(Attention::Listens);
            c.speak(1, sentence(3000));
            c.set_beats(1, vec![beat(500)]);
            run(&mut c, 0.55);
            let seen = seen.borrow();
            let gesture = c.gesture();
            (moves(&seen), seen.talk.is_free, seen.talk.lean, gesture)
        };
        assert!(part(|_| {}).1);
        let (moves, _, lean, gesture) = part(|c| c.play(Gesture::Dance));
        assert!(!moves && lean == 0.0 && gesture == Some(Gesture::Dance));
        let (moves, _, lean, _) = part(|c| c.set_engaged(Engaged::Wholly));
        assert!(!moves && lean == 0.0, "it sleeps");
        assert!(!part(|c| c.busy = true).0);
        assert!(!part(|c| c.pick_up(c.anchor)).0);
        let (moves, is_free, ..) = part(|c| c.set_engaged(Engaged::Hands));
        assert!(moves && !is_free, "only its head");
        let walks =
            part(|c| c.move_to(vec2(300.0, 0.0), nudgeling_protocol::Locomotion::Walk, 90.0));
        assert!(!walks.1, "its arms swing");
    }

    #[test]
    fn the_head_comes_after_the_eyes() {
        let (mut c, seen) = controller_and_rig();
        c.set_look_target(LookTarget::User);
        run(&mut c, 2.0);
        c.set_look_target(LookTarget::Screen {
            point: ScreenPoint::new(-2000, 600),
        });
        run(&mut c, 0.1);
        let eyes = c.rig().eye_position();
        let (look, head) = (seen.borrow().look.0 - eyes, seen.borrow().head);
        let head = head.map_or(Vec3::ZERO, |at| at - eyes);
        assert!(look.x < head.x - 0.2, "{look} {head}");
        run(&mut c, 1.0);
        let head = seen.borrow().head.map_or(Vec3::ZERO, |at| at - eyes);
        assert!((look - head).length() < 0.1, "{look} {head}");
    }
}
