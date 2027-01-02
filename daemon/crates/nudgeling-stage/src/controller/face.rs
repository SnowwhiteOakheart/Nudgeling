//! Expressions, mood, gaze, breath, lip-sync, and the hands and effort of a
//! window interaction.

use std::collections::HashMap;

use glam::{Vec2, Vec3, vec3};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::{
    Expression, FloorPose, LookTarget, MoodLabel, Posture, Viseme, VisemeFrame,
};

use super::Controller;
use super::carry::{Carry, SWING_SPEED};
use crate::body::blinker::Blinker;
use crate::body::gaze::{GazeAttention, Target};
use crate::body::saccade::GazeMotion;
use crate::geom::{Rng, from_point, move_toward, smoothstep};
use crate::touch::Touch;
use nudgeling_figure::Breathing;
use nudgeling_figure::Gesture;
use nudgeling_figure::antics::FACES;

/// So much of the way to what it holds the head goes along with the eyes.
const WATCHES_WITH_HEAD: f32 = 0.55;
/// From so far out of breath on the mouth is open, and how far at most.
const PANTS_FROM: f32 = 0.2;
const PANTS_OPEN: f32 = 0.45;
/// How sad it looks when it begs, and how fast that comes and goes.
const BEG_WEIGHT: f32 = 0.9;
const BEG_FADE_MS: f32 = 400.0;
/// Gaze shifts beyond this angle (radians) may come with a blink.
const BLINK_SHIFT: f32 = 0.3;
const BLINK_SHIFT_SHARE: f32 = 0.6;
const MOOD_FADE_MS: u32 = 600;
/// The blood comes quickly, stays (s) and goes slowly (1/s).
const BLUSH_COMES: f32 = 2.2;
const BLUSH_STAYS_S: f32 = 4.0;
const BLUSH_GOES: f32 = 0.35;
/// Now and then something crosses its face by itself: so often, so long (s)
/// and so strongly.
const FLICKER_EVERY: (f32, f32) = (9.0, 26.0);
const FLICKER_S: f32 = 1.8;
const FLICKER_WEIGHT: f32 = 0.55;
/// Turned away it glances at the user after so many seconds, for so long.
const PEEKS_EVERY: (f32, f32) = (3.5, 8.0);
const PEEK_S: f64 = 0.9;
/// It does so more often while the user talks to it.
const PEEKS_LISTENING: f32 = 0.5;
/// What it says for longer than this is no sound without words (ms).
const LONGEST_SOUND_MS: u32 = 2200;
/// The faces of its antics come and go so fast at most (1/s).
const ANTIC_FADE: f32 = 7.0;
/// The faces as in a manga, and what they are without the small signs.
const DRAWN: [(Expression, Expression); 6] = [
    (Expression::Sparkle, Expression::Happy),
    (Expression::Love, Expression::Happy),
    (Expression::Dizzy, Expression::Surprised),
    (Expression::Pout, Expression::Angry),
    (Expression::Weep, Expression::Sad),
    (Expression::Gloom, Expression::Angry),
];
/// After turning around itself it is dizzy so often, and for so long (s).
const DIZZY_SHARE: f32 = 0.6;
const DIZZY_S: f64 = 2.4;
/// How far it turns to a friend beside it; the head does the rest.
const TO_FRIEND: f32 = 0.42;

/// Red cheeks.
#[derive(Debug, Clone, Copy, Default)]
struct Blush {
    shown: f32,
    wanted: f32,
    left_s: f32,
}

impl Blush {
    fn show(&mut self, weight: f32) {
        self.wanted = weight.clamp(0.0, 1.0);
        self.left_s = BLUSH_STAYS_S;
    }

    /// The new weight if it changed.
    fn update(&mut self, delta: f32) -> Option<f32> {
        self.left_s -= delta;
        if self.left_s <= 0.0 {
            self.wanted = 0.0;
        }
        let before = self.shown;
        let rate = if self.wanted > before {
            BLUSH_COMES
        } else {
            BLUSH_GOES
        };
        self.shown = move_toward(before, self.wanted, rate * delta);
        #[allow(clippy::float_cmp)]
        (self.shown != before).then_some(self.shown)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Fade {
    current: f32,
    target: f32,
    /// 1/s.
    rate: f32,
}

/// What crosses its face by itself, and the glances of who has turned away.
#[derive(Debug, Clone, Copy, Default)]
struct Play {
    /// Next change of the face, and which one shows until then.
    at: f64,
    shows: Option<Expression>,
    /// It looks at the user from here until [`PEEK_S`] later.
    peeks: f64,
}

#[derive(Debug)]
struct Speech {
    utterance: u64,
    frames: Vec<VisemeFrame>,
    /// Where it began, in milliseconds.
    missed: u32,
    /// Set by the first frame that shows it.
    start: Option<f64>,
}

impl Speech {
    /// Milliseconds of its audio, once it began.
    fn at(&self, now: f64) -> Option<u32> {
        Some(self.missed + ((now - self.start?) * 1000.0) as u32)
    }
}

#[derive(Debug)]
pub(super) struct Face {
    expressions: HashMap<Expression, Fade>,
    mood: Option<(MoodLabel, f32)>,
    mood_expression: Option<Expression>,
    posture: Posture,
    play: Play,
    pub(super) look: LookTarget,
    /// It sees itself in the mirror.
    in_mirror: bool,
    blush: Blush,
    /// Begs the user: sad eyes on them, whatever the mood is.
    begs: Fade,
    /// The [`FACES`] of its antics, and its tongue.
    antics: ([f32; FACES.len()], f32),
    /// It shows no faces as in a manga.
    plain: bool,
    /// Everything turns until then.
    dizzy_until: Option<f64>,
    /// See [`Controller::hold_face_up`].
    face_up: bool,
    /// See [`Controller::watch`].
    watched: Option<Vec3>,
    speech: Option<Speech>,
    attention: GazeAttention,
    blinker: Blinker,
    breathing: Breathing,
    /// The mouth is open to pant.
    pants: bool,
    rng: Rng,
    pub gaze: GazeMotion,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            expressions: HashMap::new(),
            mood: None,
            mood_expression: None,
            posture: Posture::Natural,
            play: Play::default(),
            look: LookTarget::Cursor,
            in_mirror: false,
            blush: Blush::default(),
            begs: Fade::default(),
            antics: Default::default(),
            plain: false,
            dizzy_until: None,
            face_up: false,
            watched: None,
            speech: None,
            attention: GazeAttention::new(Rng::default()),
            blinker: Blinker::new(Rng::default()),
            breathing: Breathing::default(),
            pants: false,
            rng: Rng::default(),
            gaze: GazeMotion::new(Rng::default()),
        }
    }
}

const fn expression_name(expression: Expression) -> &'static str {
    match expression {
        Expression::Neutral => "neutral",
        Expression::Happy => "happy",
        Expression::Angry => "angry",
        Expression::Sad => "sad",
        Expression::Relaxed => "relaxed",
        Expression::Surprised => "surprised",
        Expression::Strain => "strain",
        Expression::Focused => "focused",
        Expression::Blink => "blink",
        Expression::Blush => "blush",
        Expression::Doubt => "doubt",
        Expression::Smirk => "smirk",
        Expression::Squint => "squint",
        Expression::Sparkle => "sparkle",
        Expression::Love => "love",
        Expression::Dizzy => "dizzy",
        Expression::Pout => "pout",
        Expression::Weep => "weep",
        Expression::Gloom => "gloom",
    }
}

const fn viseme_name(viseme: Viseme) -> &'static str {
    match viseme {
        Viseme::Sil => "sil",
        Viseme::Aa => "aa",
        Viseme::Ih => "ih",
        Viseme::Ou => "ou",
        Viseme::Ee => "ee",
        Viseme::Oh => "oh",
    }
}

/// Name for the rig and the face that goes with it.
const fn mood_face(label: MoodLabel) -> (&'static str, Expression, f32) {
    match label {
        MoodLabel::Cheerful => ("cheerful", Expression::Happy, 0.35),
        MoodLabel::Playful => ("playful", Expression::Happy, 0.55),
        MoodLabel::Excited => ("excited", Expression::Happy, 0.8),
        MoodLabel::Calm => ("calm", Expression::Relaxed, 0.3),
        MoodLabel::Sleepy => ("sleepy", Expression::Relaxed, 0.6),
        MoodLabel::Bored => ("bored", Expression::Sad, 0.25),
        MoodLabel::Grumpy => ("grumpy", Expression::Angry, 0.45),
    }
}

/// Name for the rig, the face that goes with a posture, what crosses it now
/// and then, and how fast it walks.
const fn posture_face(
    posture: Posture,
) -> Option<(&'static str, (Expression, f32), Expression, f32)> {
    use Expression as E;
    match posture {
        Posture::Natural => None,
        Posture::Sulky => Some(("sulky", (E::Angry, 0.4), E::Squint, 1.1)),
        Posture::Confident => Some(("confident", (E::Happy, 0.5), E::Smirk, 1.25)),
        Posture::Proud => Some(("proud", (E::Relaxed, 0.35), E::Doubt, 1.0)),
        Posture::Tender => Some(("tender", (E::Relaxed, 0.5), E::Happy, 0.85)),
        Posture::Shy => Some(("shy", (E::Sad, 0.2), E::Happy, 0.85)),
    }
}

impl Controller {
    /// Holds itself like this from now on.
    pub fn set_posture(&mut self, posture: Posture) {
        self.face.posture = posture;
        self.face.play.peeks = self.time;
        self.take_posture();
        self.wear_face();
    }

    pub(super) const fn posture(&self) -> Posture {
        self.face.posture
    }

    pub(super) fn mood(&self) -> Option<MoodLabel> {
        self.face.mood.map(|(label, _)| label)
    }

    /// Only its face matters: in the mirror, or held up to be seen.
    pub(super) const fn is_seen_alone(&self) -> bool {
        self.face.in_mirror || self.face.face_up
    }

    /// Factor on its walking speed.
    pub(super) fn pace(&self) -> f32 {
        match (posture_face(self.face.posture), self.face.mood) {
            (Some((.., pace)), _) => pace,
            (None, Some((MoodLabel::Sleepy, _))) => 0.75,
            (None, Some((MoodLabel::Excited, _))) => 1.2,
            _ => 1.0,
        }
    }

    /// Whether it shows faces as in a manga, or plain ones instead.
    pub const fn draw_faces(&mut self, on: bool) {
        self.face.plain = !on;
    }

    /// It has turned around itself: now and then everything goes on turning.
    pub(super) fn grows_dizzy(&mut self) {
        if self.face.rng.range(0.0, 1.0) < DIZZY_SHARE {
            self.set_expression(Expression::Dizzy, 1.0, 200);
            self.face.dizzy_until = Some(self.time + DIZZY_S);
        }
    }

    pub fn set_expression(&mut self, expression: Expression, weight: f32, fade_ms: u32) {
        let plain = DRAWN.iter().find(|(e, _)| *e == expression);
        let expression = match plain {
            // One that shows already may go.
            Some((_, plain)) if self.face.plain && self.felt(expression) <= 0.0 => *plain,
            _ => expression,
        };
        if expression == Expression::Pout && weight > 0.0 {
            // Holding its breath.
            self.face.blush.show(0.75 * weight);
        }
        if expression == Expression::Blush {
            self.face.blush.show(weight);
        } else if expression == Expression::Neutral {
            let all: Vec<_> = self.face.expressions.keys().copied().collect();
            for expression in all {
                self.fade(expression, 0.0, fade_ms);
            }
            // What it feels stays in its face.
            self.wear_face();
        } else {
            self.fade(expression, weight, fade_ms);
            if weight <= 0.0 && self.face.mood_expression == Some(expression) {
                self.wear_face();
            }
        }
    }

    /// Where this face is heading.
    pub(crate) fn felt(&self, expression: Expression) -> f32 {
        (self.face.expressions.get(&expression)).map_or(0.0, |fade| fade.target)
    }

    fn fade(&mut self, expression: Expression, target: f32, fade_ms: u32) {
        let entry = self.face.expressions.entry(expression).or_default();
        entry.target = target.clamp(0.0, 1.0);
        entry.rate = 1000.0 / (fade_ms as f32).max(1.0);
    }

    /// Looks at the user with a sad face until it is told to stop.
    pub fn beg(&mut self, on: bool) {
        self.face.begs.target = if on { 1.0 } else { 0.0 };
        self.face.begs.rate = 1000.0 / BEG_FADE_MS;
        self.take_posture();
    }

    /// Holds its face up: nothing else of it can be seen.
    pub fn hold_face_up(&mut self, on: bool) {
        self.face.face_up = on;
        self.take_posture();
    }

    /// Looks at something in its hands, in the world, whatever else is there to
    /// look at.
    pub const fn watch(&mut self, at: Option<Vec3>) {
        self.face.watched = at;
    }

    fn take_posture(&mut self) {
        let (name, energy) = match self.face.mood {
            _ if self.face.face_up => ("face_up", 0.0),
            _ if self.is_begging() => ("sad", 0.0),
            _ if let Some((name, ..)) = posture_face(self.face.posture) => (name, 0.5),
            Some((label, energy)) => (mood_face(label).0, energy),
            None => ("calm", 0.5),
        };
        self.rig.set_mood(name, energy);
    }

    #[must_use]
    pub fn is_begging(&self) -> bool {
        self.face.begs.target > 0.0
    }

    pub fn set_mood(&mut self, label: MoodLabel, energy: f32) {
        self.face.mood = Some((label, energy));
        self.wear_mood();
    }

    /// Shows the last mood, also on a new model.
    pub(super) fn wear_mood(&mut self) {
        self.take_posture();
        self.wear_face();
    }

    /// The face of its posture, or else of its mood.
    fn wear_face(&mut self) {
        let of_mood = || self.face.mood.map(|(label, _)| mood_face(label));
        let face = posture_face(self.face.posture)
            .map(|(_, face, ..)| face)
            .or_else(|| of_mood().map(|(_, expression, weight)| (expression, weight)));
        let Some((expression, weight)) = face else {
            return;
        };
        if let Some(before) = self.face.mood_expression.replace(expression) {
            self.fade(before, 0.0, MOOD_FADE_MS);
        }
        self.fade(expression, weight, MOOD_FADE_MS);
    }

    pub(super) fn update_expressions(&mut self, delta: f32) {
        if let Some(weight) = self.face.blush.update(delta) {
            self.rig.set_expression("blush", weight);
        }
        let begs = &mut self.face.begs;
        begs.current = move_toward(begs.current, begs.target, begs.rate * delta);
        let begs = begs.current;
        if begs > 0.0 {
            self.face.expressions.entry(Expression::Sad).or_default();
        }
        self.play_with_face();
        if (self.face.dizzy_until).is_some_and(|until| self.time >= until) {
            self.face.dizzy_until = None;
            self.fade(Expression::Dizzy, 0.0, 500);
        }
        let antic = self.update_antics(delta);
        // Only one face at a time, and those as in a manga come first.
        let drawn = DRAWN
            .iter()
            .filter_map(|(e, _)| self.face.expressions.get(e));
        let drawn = drawn.map(|fade| fade.current).fold(0.0, f32::max);
        // No face stands still while somebody talks.
        let lively = if self.is_talking() {
            let t = self.time;
            #[allow(clippy::cast_possible_truncation)]
            let wave = ((t * 1.9).sin() + 0.6 * (t * 4.3).sin()) as f32;
            1.0 - 0.13 * (1.6 + wave)
        } else {
            1.0
        };
        let mut requested = 0.0;
        for (expression, fade) in &mut self.face.expressions {
            fade.current = move_toward(fade.current, fade.target, fade.rate * delta);
            if *expression == Expression::Blink {
                requested = fade.current;
            } else {
                let is_drawn = DRAWN.iter().any(|(e, _)| e == expression);
                let left = if is_drawn {
                    1.0
                } else {
                    lively * (1.0 - drawn)
                };
                let mut weight = fade.current * (1.0 - begs) * left * (1.0 - antic);
                if *expression == Expression::Sad {
                    weight += BEG_WEIGHT * begs;
                }
                self.rig
                    .set_expression(expression_name(*expression), weight);
            }
        }
        // It blinks by itself on top of what is asked for.
        let time = self.gesture.time;
        let shut = (self.gesture.motion).map_or(0.0, |gesture| gesture.shuts_eyes(time));
        let shut = shut.max(self.shuts_eyes(delta));
        let blinks = self.face.blinker.update(self.time);
        self.rig
            .set_expression("blink", blinks.max(requested).max(shut));
    }

    /// The face that belongs to its gesture, as long as it does not talk.
    /// Returns how much of its face that takes.
    fn update_antics(&mut self, delta: f32) -> f32 {
        let motion = self.gesture.motion.filter(|_| !self.says_a_sentence());
        let time = self.gesture.time;
        let (shown, tongue) = &mut self.face.antics;
        let mut most = 0.0_f32;
        for (face, shown) in FACES.into_iter().zip(shown) {
            let wanted = motion.map_or(0.0, |m| m.antic_face(face, time));
            *shown = move_toward(*shown, wanted, ANTIC_FADE * delta);
            self.rig.set_expression(face, *shown);
            if face != "blinkLeft" {
                most = most.max(*shown);
            }
        }
        let wanted = motion.map_or(0.0, |m| m.tongue(time));
        *tongue = move_toward(*tongue, wanted, ANTIC_FADE * delta);
        self.rig.set_tongue(*tongue);
        most
    }

    /// Lets something cross its face now and then, so that it is never empty.
    fn play_with_face(&mut self) {
        let play = self.face.play;
        if self.time < play.at {
            return;
        }
        if let Some(shown) = play.shows {
            // A face that was asked for meanwhile stays.
            let asked = (self.face.expressions.get(&shown))
                .is_some_and(|f| (f.target - FLICKER_WEIGHT).abs() > 1e-3);
            if !asked {
                self.fade(shown, 0.0, 700);
            }
            self.face.play.shows = None;
            let (from, to) = FLICKER_EVERY;
            self.face.play.at = self.time + f64::from(self.face.rng.range(from, to));
            return;
        }
        let shown = match posture_face(self.face.posture) {
            Some((_, _, shown, _)) => shown,
            None if self.face.rng.share() < 0.5 => Expression::Doubt,
            None => Expression::Smirk,
        };
        let is_quiet = play.at > 0.0
            && self.is_free()
            && self.gesture.motion.is_none()
            && !self.is_begging()
            // Whatever it feels right now is stronger.
            && self.face.expressions.values().all(|f| f.target < 0.9)
            && self.face.expressions.get(&shown).is_none_or(|f| f.target == 0.0);
        if is_quiet {
            self.fade(shown, FLICKER_WEIGHT, 500);
            self.face.play.shows = Some(shown);
            self.face.play.at = self.time + f64::from(FLICKER_S);
        } else {
            let (from, to) = FLICKER_EVERY;
            self.face.play.at = self.time + f64::from(self.face.rng.range(from, to));
        }
    }

    /// Where somebody looks who has turned away: aside, with short glances.
    fn sulks_at(&mut self, eyes: Vec3, user: Vec3) -> Vec3 {
        let every = if self.attends() { PEEKS_LISTENING } else { 1.0 };
        let play = &mut self.face.play;
        if self.time > play.peeks + PEEK_S {
            let (from, to) = PEEKS_EVERY;
            play.peeks = self.time + f64::from(self.face.rng.range(from, to) * every);
        }
        if self.time >= play.peeks {
            user
        } else {
            eyes + vec3(0.75, 0.0, 0.8)
        }
    }

    pub(super) fn blink(&mut self) {
        self.face.blinker.soon(self.time);
    }

    pub(super) fn update_breath(&mut self, delta: f32) {
        let effort = if matches!(self.carry.state, Carry::Held | Carry::Falling) {
            (self.carry.body.velocity.length() / SWING_SPEED).clamp(0.0, 1.0)
        } else if self.walk.is_moving || self.busy {
            0.45
        } else {
            0.0
        };
        let workout = self.workout();
        let is_sleepy = matches!(self.face.mood, Some((MoodLabel::Sleepy, _)));
        let breath =
            self.face
                .breathing
                .update(delta, effort, workout, if is_sleepy { 1.0 } else { 0.0 });
        self.rig.set_breath(breath);
        self.pant(breath);
    }

    /// Out of breath it breathes through the mouth, unless it needs that for
    /// something else.
    fn pant(&mut self, breath: f32) {
        let needs_mouth = self.is_talking()
            || self.is_mouth_full()
            || matches!(
                self.gesture.motion,
                Some(Gesture::Yawn | Gesture::BreatheGlass)
            );
        let pants = self.is_panting() && !needs_mouth;
        if pants {
            let spent = self.out_of_breath();
            // Widest while the air goes out.
            let open = PANTS_OPEN * spent * (1.0 - 0.3 * breath / (1.0 + breath.abs()));
            self.rig.set_viseme("aa", open);
        } else if self.face.pants && !needs_mouth {
            self.rig.set_viseme("sil", 0.0);
        }
        self.face.pants = pants;
    }

    /// `0.0..=1.0`.
    #[must_use]
    pub const fn out_of_breath(&self) -> f32 {
        self.face.breathing.spent()
    }

    #[must_use]
    pub fn is_panting(&self) -> bool {
        self.out_of_breath() > PANTS_FROM
    }

    // --- Gaze -----------------------------------------------------------------

    pub fn set_look_target(&mut self, target: LookTarget) {
        let was = std::mem::replace(&mut self.face.look, target);
        let is_friend = |look| matches!(look, LookTarget::Friend { .. });
        if is_friend(was) && !is_friend(target) && self.may_turn() {
            self.rig.set_facing(0.0);
        }
    }

    /// Turns to whoever looks at the screen, unless it is busy.
    pub fn turn_to_user(&mut self) {
        if self.may_turn() {
            self.rig.set_facing(0.0);
        }
    }

    /// It stands there and does nothing that has a direction of its own.
    pub(super) fn may_turn(&self) -> bool {
        self.is_free() && !self.walk.is_moving && !self.is_gesturing() && !self.stands_sideways()
    }

    /// Turns a little to the friend it looks at.
    pub(super) fn turn_to_friend(&mut self) {
        if self.attends() {
            return;
        }
        if let LookTarget::Friend { point } = self.face.look {
            let side = from_point(point).x - self.anchor.x;
            if side.abs() > 1.0 && self.may_turn() {
                self.rig.set_facing(side.signum() * TO_FRIEND);
            }
        }
    }

    /// Looks straight ahead as long as it is in front of the mirror.
    pub fn look_in_mirror(&mut self, on: bool) {
        self.face.in_mirror = on;
    }

    pub(super) fn update_look(&mut self, delta: f32) {
        let gesture = self.gesture.motion;
        if gesture == Some(Gesture::Sulk) || self.carry.doll.is_some() {
            self.rig.set_look_target(Vec3::ZERO, 0.0);
            return;
        }
        let eyes = self.rig.eye_position();
        let side = self.gesture.motion.map_or(0.0, |m| m.pointing_side());
        let trip_look = self.trip.trip.as_ref().and_then(|trip| trip.look);
        let trip_look = trip_look.or(self.ladder.look().map(|at| at - self.perch.seat));
        let user = self.space.camera().position;
        let attentive = self.attentive_look(eyes, user);
        // A head that does not go all the way with the eyes.
        let mut head = None;
        let at = if side != 0.0 {
            eyes + vec3(side * 0.8, -0.05, 1.0)
        } else if self.face.in_mirror || self.floor_pose() == Some(FloorPose::Meditation) {
            eyes + Vec3::Z
        } else if let Some(hand) = self.watched_hand(eyes) {
            hand
        } else if let Some(at) = self.face.watched {
            // The eyes go further down than the head.
            let to = (at - eyes).normalize_or(Vec3::Z);
            let ahead = (user - eyes).normalize_or(Vec3::Z);
            head = Some(eyes + ahead.lerp(to, WATCHES_WITH_HEAD));
            at
        } else if let Some(limb) = self.held_limb() {
            // Now and then up to who does it.
            let to = (limb - eyes).normalize_or(Vec3::Z);
            let up = if self.time.rem_euclid(3.6) > 2.2 {
                1.0
            } else {
                0.6
            };
            eyes + to.lerp((user - eyes).normalize_or(Vec3::Z), up)
        } else if let Some(friend) = self.friend(eyes) {
            friend
        } else if self.is_begging()
            || self.looks_over()
            || matches!(gesture, Some(Gesture::Nod | Gesture::ShakeHead))
        {
            user
        } else if let Some(look) = trip_look {
            self.space.screen_to_world(self.perch.seat + look, 0.1)
        } else {
            match self.face.look {
                LookTarget::Cursor if self.face.posture == Posture::Sulky => {
                    self.sulks_at(eyes, user)
                }
                LookTarget::Cursor | LookTarget::Friend { .. }
                    if let Some((at, turned, _)) = attentive =>
                {
                    head = Some(turned);
                    at
                }
                LookTarget::Cursor if let Some(side) = self.aims_to() => {
                    eyes + vec3(side, -0.15, 0.6)
                }
                LookTarget::Cursor => self.attention_point(eyes),
                LookTarget::Screen { point } => self.space.screen_to_world(from_point(point), 0.6),
                LookTarget::Friend { point } => self.space.screen_to_world(from_point(point), 0.0),
                LookTarget::User | LookTarget::Forward => user,
            }
        };
        let Some(goal) = (at - eyes).try_normalize() else {
            return;
        };
        let head = head.map_or(goal, |at| (at - eyes).normalize_or(goal));
        let jump = self.face.gaze.update(delta, goal, head, at == user);
        if jump.is_some_and(|way| way > BLINK_SHIFT) && self.face.rng.share() < BLINK_SHIFT_SHARE {
            self.face.blinker.soon(self.time);
        }
        // Seen from behind the user is nowhere to be looked at.
        let turned = if gesture == Some(Gesture::TurnAround) {
            Gesture::TurnAround.weight(self.gesture.time)
        } else {
            0.0
        };
        let gaze = &self.face.gaze;
        self.rig.set_look_target(eyes + gaze.eyes, 1.0 - turned);
        self.rig.set_head_target(Some(eyes + gaze.head()));
    }

    /// Its own hand, while it follows that with its eyes.
    fn watched_hand(&self, eyes: Vec3) -> Option<Vec3> {
        let is_left = self.gesture.motion?.watches_hand(self.gesture.time)?;
        let hand = Vec3::from(self.rig.hand_frame(is_left).translation);
        // Right below its eyes it squints at it instead of bowing its head.
        let user = (self.space.camera().position - eyes).normalize_or(Vec3::Z);
        let far = eyes.distance(hand) / self.rig.height();
        let share = smoothstep(0.05, 0.3, far).max(0.45);
        let to = (hand - eyes).try_normalize()?;
        Some(eyes + user.lerp(to, share))
    }

    /// World point the relaxed figure looks at: pointer, user or somewhere else.
    fn attention_point(&mut self, eyes: Vec3) -> Vec3 {
        let (mouse, body) = (self.pointer, self.height_px());
        let is_on_figure = Touch::is_on_figure(self, mouse);
        let is_talking = self.is_talking();
        let attention = &mut self.face.attention;
        attention.faces_user = match self.face.posture {
            Posture::Shy => 0.35,
            Posture::Proud => 0.5,
            Posture::Tender => 0.95,
            _ => 0.7,
        };
        attention.see(self.time, is_on_figure, mouse / body);
        match attention.update(self.time, is_talking) {
            Target::Pointer => self.space.screen_to_world(mouse, 0.6),
            Target::Away => eyes + attention.away.extend(1.0),
            Target::User => self.space.camera().position,
        }
    }

    // --- Lip-sync ---------------------------------------------------------------

    #[must_use]
    pub fn is_talking(&self) -> bool {
        self.face.speech.is_some()
    }

    /// It says more than a sound like "Bleh!".
    fn says_a_sentence(&self) -> bool {
        self.face.speech.as_ref().is_some_and(|speech| {
            let last = speech.frames.last();
            last.is_some_and(|f| f.start_ms.saturating_add(f.duration_ms) > LONGEST_SOUND_MS)
        })
    }

    /// More frames of the sentence it says already are added to it.
    pub fn speak(&mut self, utterance: u64, frames: Vec<VisemeFrame>) {
        if let Some(speech) = &mut self.face.speech
            && speech.utterance == utterance
        {
            speech.frames.extend(frames);
            return;
        }
        self.rig.set_talking(!frames.is_empty());
        if self.attends() && !frames.is_empty() {
            // The answer is for the user.
            self.face.attention.meet(self.time);
            self.talking.listening.speaks();
        }
        // Frames that come too late begin now.
        let missed = frames.first().map_or(0, |f| f.start_ms);
        self.face.speech = (!frames.is_empty()).then_some(Speech {
            utterance,
            frames,
            missed,
            start: None,
        });
    }

    /// The utterance it says, and how far it is (ms).
    pub(super) fn says(&self) -> Option<(u64, u32)> {
        let speech = self.face.speech.as_ref()?;
        Some((speech.utterance, speech.at(self.time)?))
    }

    pub fn stop_speaking(&mut self, utterance: u64) {
        self.stop_beats(utterance);
        if self
            .face
            .speech
            .as_ref()
            .is_some_and(|s| s.utterance == utterance)
        {
            self.fall_silent();
        }
    }

    fn fall_silent(&mut self) {
        self.face.speech = None;
        self.rig.set_viseme("sil", 0.0);
        self.rig.set_talking(false);
    }

    pub(super) fn update_visemes(&mut self) {
        let Some(speech) = &mut self.face.speech else {
            return;
        };
        speech.start.get_or_insert(self.time);
        let t = speech.at(self.time).unwrap_or(speech.missed);
        let end = |f: &VisemeFrame| f.start_ms.saturating_add(f.duration_ms);
        if speech.frames.iter().all(|f| t >= end(f)) {
            self.fall_silent();
        } else if let Some(frame) = speech
            .frames
            .iter()
            .rev()
            .find(|f| t >= f.start_ms && t < end(f))
        {
            self.rig.set_viseme(viseme_name(frame.viseme), frame.weight);
        }
    }

    // --- Moving a window ----------------------------------------------------------

    pub fn set_hands_px(&mut self, left: Vec2, right: Vec2, weight: f32) {
        let left = self.space.screen_to_world(left, 0.15);
        let right = self.space.screen_to_world(right, -0.15);
        self.rig.set_hand_targets(left, right, weight);
    }

    /// Both hands in front of the body, desktop pixels.
    pub fn hold_in_front(&mut self, left: Vec2, right: Vec2, weight: f32) {
        let depth = self.rig.height() * 0.16;
        let [left, right] = [left, right].map(|at| self.space.screen_to_world(at, depth));
        self.rig.set_hand_targets(left, right, weight);
    }

    pub fn set_effort(&mut self, lean: f32, strain: f32) {
        self.rig.set_effort(lean, strain);
        if !self.is_led() {
            self.rig.set_body_state(if strain > 0.05 {
                BodyState::Strain
            } else {
                BodyState::Idle
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Blush;

    #[test]
    fn a_blush_fades_by_itself() {
        let mut blush = Blush::default();
        assert_eq!(blush.update(0.1), None, "nothing to do");
        blush.show(1.0);
        let shown: Vec<_> = (0..100).map(|_| blush.update(0.1)).collect();
        assert_eq!(shown[9], None, "stays");
        assert!((blush.shown).abs() < 1e-6, "gone after ten seconds");
        assert_eq!(shown[99], None);
        assert!(shown.contains(&Some(1.0)) && shown.contains(&Some(0.0)));
    }
}
