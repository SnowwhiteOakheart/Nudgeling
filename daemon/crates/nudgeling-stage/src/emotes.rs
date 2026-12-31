//! When small signs as in a comic appear at the figure's head: sweat while it
//! exerts itself, notes while it dances, a question mark while it thinks,
//! steam while it sulks, a vein when it is angry, a drop when something is
//! embarrassing, lines of gloom when it is sad, a bubble at its nose while it
//! sleeps, a light bulb when it has an idea, an exclamation mark when it gets a
//! fright, hearts where it is petted and
//! from the heart it makes with its hands. The UI draws them.

use glam::{Vec2, vec2};
use nudgeling_figure::parts::Part;
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::Expression;

use crate::controller::Controller;
use crate::geom::Rng;
use crate::ui_model::{Effect, UiCommand};

/// An answer that comes faster needs no question mark (s).
const THINKS_AFTER_S: f32 = 1.3;
/// Upside down for this long it begins to sweat (s).
const SWEATS_AFTER_S: f32 = 1.5;
/// A face as strong as this shows a feeling of the moment.
const FEELS: f32 = 0.95;
/// So long after it came to it an idea may still show (s).
const IDEA_S: f32 = 1.2;
/// One breath of its bubble (s).
const BREATH_S: f32 = 3.4;

#[derive(Debug)]
pub struct Emotes {
    is_on: bool,
    /// The daemon looks for an answer, for so long (s).
    thinks: Option<f32>,
    /// It has thought of something: for so long yet (s).
    idea: f32,
    /// It thinks with a hand at its chin.
    ponders: bool,
    doing: Option<Effect>,
    /// Until the next sign (s).
    wait: f32,
    side: f32,
    rng: Rng,
}

impl Default for Emotes {
    fn default() -> Self {
        Self {
            is_on: true,
            thinks: None,
            idea: 0.0,
            ponders: false,
            doing: None,
            wait: 0.0,
            side: 1.0,
            rng: Rng::default(),
        }
    }
}

impl Emotes {
    pub const fn switch(&mut self, on: bool) {
        self.is_on = on;
    }

    /// Whether it looks for an answer to the user.
    pub fn thinks(&mut self, on: bool) {
        if !on && self.thinks.is_some_and(|waited| waited > THINKS_AFTER_S) {
            self.idea = IDEA_S;
        }
        self.thinks = on.then_some(self.thinks.unwrap_or(0.0));
    }

    /// Hearts at `at` (window pixels).
    pub fn petted(&self, at: Vec2) -> Option<UiCommand> {
        self.is_on.then_some(UiCommand::Effect {
            what: Effect::Heart,
            at,
            side: 0.0,
            head: 0.0,
        })
    }

    /// One frame. `dances` to the music of the user, `strains` at a window,
    /// `sleeps` in its bed.
    pub fn update(
        &mut self,
        delta: f32,
        dances: bool,
        strains: bool,
        sleeps: bool,
        c: &Controller,
    ) -> Option<UiCommand> {
        if let Some(waited) = &mut self.thinks {
            *waited += delta;
        }
        self.idea -= delta;
        let ponders = c.gesture() == Some(Gesture::Think);
        if self.ponders && c.gesture().is_none() {
            self.idea = IDEA_S;
        }
        self.ponders = ponders;
        let doing = if self.is_on && c.visible && !c.is_carried() {
            sleeps
                .then_some(Effect::Bubble)
                .or_else(|| self.reason(dances, strains, c))
        } else {
            None
        };
        if doing != self.doing {
            self.doing = doing;
            self.wait = 0.25;
        }
        let what = doing?;
        self.wait -= delta;
        if self.wait > 0.0 {
            return None;
        }
        self.wait = match what {
            Effect::Sweat => self.rng.range(0.4, 0.75),
            Effect::Note => self.rng.range(0.55, 0.95),
            Effect::Steam => self.rng.range(0.35, 0.5),
            // One at a time.
            Effect::Question | Effect::Exclaim | Effect::Bulb => 4.5,
            Effect::Bubble => BREATH_S,
            Effect::Heart => 1.2,
            Effect::Vein => 1.4,
            Effect::Drop | Effect::Gloom => 2.6,
        };
        self.side = -self.side;
        let (at, head) = place(what, self.side, c);
        Some(UiCommand::Effect {
            what,
            at,
            side: self.side,
            head,
        })
    }

    fn reason(&self, dances: bool, strains: bool, c: &Controller) -> Option<Effect> {
        let time = c.gesture_time();
        Some(match c.gesture() {
            Some(g) if g.is_handstand() && g.tumble(time).angle() > 2.2 => {
                return (time > SWEATS_AFTER_S).then_some(Effect::Sweat);
            }
            Some(Gesture::PushUps) if time > SWEATS_AFTER_S => Effect::Sweat,
            Some(Gesture::CatchBreath) => Effect::Sweat,
            Some(Gesture::Dance) => Effect::Note,
            Some(Gesture::Think) => Effect::Question,
            Some(Gesture::Sulk) => Effect::Steam,
            Some(Gesture::Heart) if time > 0.3 && time < 2.8 => Effect::Heart,
            Some(Gesture::Facepalm) if (0.6..3.4).contains(&time) => Effect::Drop,
            Some(Gesture::PokeFingers) if (0.5..3.6).contains(&time) => Effect::Drop,
            _ if self.idea > 0.0 => Effect::Bulb,
            _ if c.felt(Expression::Surprised) >= FEELS => Effect::Exclaim,
            _ if c.felt(Expression::Pout) >= FEELS => Effect::Steam,
            _ if c.felt(Expression::Gloom) >= FEELS => Effect::Gloom,
            _ if strains => Effect::Sweat,
            _ if dances => Effect::Note,
            // Only when it shows all of it, not in a bad mood.
            _ if c.felt(Expression::Angry) >= FEELS => Effect::Vein,
            _ if c.felt(Expression::Sad) >= FEELS && !c.is_begging() => Effect::Gloom,
            _ => {
                let waits = self.thinks.is_some_and(|waited| waited > THINKS_AFTER_S);
                return (waits && !c.is_talking()).then_some(Effect::Question);
            }
        })
    }
}

/// Beside or above the head, however the figure is turned, and how large the
/// head is (window pixels).
fn place(what: Effect, side: f32, c: &Controller) -> (Vec2, f32) {
    let (neck, top) = (c.joint_px(Joint::Neck), c.joint_px(Joint::HeadTop));
    let mut up = top - neck;
    let mut base = neck;
    if up.length() < 1.0 {
        // A stand-in without a head.
        up = vec2(0.0, -0.16 * c.height_px());
        base = c.anchor - vec2(0.0, 0.84 * c.height_px());
    }
    let size = up.length();
    let middle = base + up * 0.55;
    let at = match what {
        // Out of its hands.
        Effect::Heart => base - up * 0.5,
        // From the forehead.
        Effect::Sweat => middle + up * 0.2 + vec2(side * size * 0.42, 0.0),
        Effect::Note => middle + vec2(side * size * 0.75, -size * 0.1),
        Effect::Question | Effect::Exclaim | Effect::Bulb => middle - vec2(0.0, size * 0.72),
        Effect::Bubble => nose(c).unwrap_or(middle),
        // Always on the same side.
        Effect::Vein => middle + up * 0.36 + vec2(size * 0.36, 0.0),
        Effect::Drop => middle + up * 0.3 + vec2(size * 0.52, 0.0),
        Effect::Gloom => middle + up * 0.62,
        Effect::Steam => middle + vec2(side * size * 0.55, -size * 0.15),
    };
    (c.space.to_local(at), size)
}

/// The tip of its nose on the screen.
fn nose(c: &Controller) -> Option<Vec2> {
    let place = (c.rig().places().into_iter()).find(|place| place.part == Part::Nose)?;
    Some(c.space.world_to_screen(place.to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller};

    /// What appears within `seconds`.
    fn signs(e: &mut Emotes, c: &mut Controller, seconds: f32, dances: bool) -> Vec<Effect> {
        let mut all = Vec::new();
        for _ in 0..(seconds / DT) as u32 {
            c.update(DT);
            if let Some(UiCommand::Effect { what, .. }) = e.update(DT, dances, false, false, c) {
                all.push(what);
            }
        }
        all
    }

    #[test]
    fn only_shows_signs_when_there_is_a_reason() {
        let (mut e, mut c) = (Emotes::default(), controller());
        assert_eq!(signs(&mut e, &mut c, 10.0, false), []);
        let notes = signs(&mut e, &mut c, 5.0, true);
        assert!((4..=10).contains(&notes.len()));
        assert!(notes.iter().all(|n| *n == Effect::Note));
        c.play(Gesture::Think);
        assert_eq!(
            signs(&mut e, &mut c, 4.0, false),
            [Effect::Question, Effect::Bulb]
        );
        c.play(Gesture::Heart);
        let hearts = signs(&mut e, &mut c, 3.4, false);
        assert!((2..=4).contains(&hearts.len()), "{hearts:?}");
        assert!(hearts.iter().all(|s| *s == Effect::Heart));
        c.play(Gesture::Sulk);
        assert!(signs(&mut e, &mut c, 4.0, false).contains(&Effect::Steam));
        c.play(Gesture::Facepalm);
        assert!(signs(&mut e, &mut c, 4.5, false).contains(&Effect::Drop));
        c.set_expression(Expression::Angry, 0.5, 100);
        assert_eq!(signs(&mut e, &mut c, 3.0, false), [], "a mood is no sign");
        c.set_expression(Expression::Angry, 1.0, 100);
        assert!(signs(&mut e, &mut c, 1.0, false).contains(&Effect::Vein));
        c.set_expression(Expression::Neutral, 1.0, 100);
        c.set_expression(Expression::Sad, 1.0, 100);
        assert!(signs(&mut e, &mut c, 1.0, false).contains(&Effect::Gloom));
        c.set_expression(Expression::Neutral, 1.0, 100);
        c.set_expression(Expression::Surprised, 1.0, 100);
        assert_eq!(signs(&mut e, &mut c, 1.0, false), [Effect::Exclaim]);
        c.set_expression(Expression::Neutral, 1.0, 100);
        c.play(Gesture::PushUps);
        assert!(signs(&mut e, &mut c, 7.0, false).contains(&Effect::Sweat));
    }

    #[test]
    fn a_quick_answer_needs_no_question_mark() {
        let (mut e, mut c) = (Emotes::default(), controller());
        e.thinks(true);
        assert_eq!(signs(&mut e, &mut c, 1.0, false), []);
        e.thinks(true);
        assert_eq!(signs(&mut e, &mut c, 1.5, false), [Effect::Question]);
        e.thinks(false);
        assert_eq!(signs(&mut e, &mut c, 9.0, false), [Effect::Bulb]);
        e.thinks(true);
        e.thinks(false);
        assert_eq!(signs(&mut e, &mut c, 2.0, false), [], "it knew at once");
    }

    #[test]
    fn a_bubble_comes_with_every_breath_of_its_sleep() {
        let (mut e, mut c) = (Emotes::default(), controller());
        let mut bubbles = 0;
        for _ in 0..(10.0 / DT) as u32 {
            c.update(DT);
            if let Some(UiCommand::Effect { what, .. }) = e.update(DT, false, false, true, &c) {
                assert_eq!(what, Effect::Bubble);
                bubbles += 1;
            }
        }
        assert_eq!(bubbles, 3);
    }

    #[test]
    fn can_be_switched_off() {
        let (mut e, mut c) = (Emotes::default(), controller());
        e.switch(false);
        assert_eq!(e.petted(Vec2::ZERO), None);
        assert_eq!(signs(&mut e, &mut c, 5.0, true), []);
    }
}
