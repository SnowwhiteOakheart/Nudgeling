//! It knows where it is touched: every part of its body has an answer of its
//! own. How much of it the user may do is decided in [`super::touch`].

use nudgeling_protocol::{Expression, Gesture, PromptLanguage, TouchKind, TouchZone};

use super::character::words::Moment;
use super::lines::Topic;
use super::{Companion, Now, Reaction};
use crate::mood::Stimulus;

/// It mentions what the part is with this probability.
const SPEAKS: f32 = 0.7;
/// The language model hears this long of a touch.
const FRESH_MS: i64 = 3 * 60_000;

/// The last touch.
#[derive(Debug, Clone, Copy)]
pub(super) struct LastTouch {
    at_ms: i64,
    touch: TouchKind,
    zone: TouchZone,
}

/// Whether a touch there is meant kindly. A poke is not, nor is tickling
/// without end.
#[must_use]
pub const fn is_kind(touch: TouchKind, zone: TouchZone) -> bool {
    use TouchZone as Z;
    match zone {
        Z::Head | Z::Nose | Z::Cheek | Z::Ear | Z::Hand => true,
        Z::Leg | Z::Knee | Z::Foot | Z::Side => false,
        _ => !matches!(touch, TouchKind::Tap),
    }
}

/// Whether it giggles when touched there.
#[must_use]
pub const fn is_ticklish(zone: TouchZone) -> bool {
    use TouchZone as Z;
    matches!(zone, Z::Foot | Z::Side | Z::Belly | Z::Neck)
}

impl Companion {
    /// Touched somewhere definite. `usual`: what it does about being petted or
    /// poked anywhere; it stays with that if it is sulking or has had enough.
    pub fn touched_at(
        &mut self,
        now: Now,
        (touch, zone, is_left): (TouchKind, TouchZone, bool),
        usual: Reaction,
    ) -> Reaction {
        use {Expression as E, Gesture as G, TouchZone as Z};
        self.last_touch = Some(LastTouch {
            at_ms: now.ms,
            touch,
            zone,
        });
        let is_tap = touch == TouchKind::Tap;
        let is_pull = touch == TouchKind::Pull;
        if zone == Z::Foot && usual.stimulus == Some(Stimulus::Annoyed) {
            // It laughs, but it means it.
            let is_enough = usual.gesture == Some(G::Flinch);
            return Reaction {
                gesture: usual
                    .gesture
                    .map(|g| if is_enough { G::PushAway } else { g }),
                line: Some(self.words(if is_pull {
                    Topic::PullFoot
                } else {
                    Topic::TouchFootEnough
                })),
                ..usual
            };
        }
        let is_petted = usual.stimulus == Some(Stimulus::Petted) && usual.gesture.is_none();
        let is_startled =
            usual.stimulus == Some(Stimulus::Startled) && usual.gesture == Some(G::Flinch);
        if !is_petted && !is_startled {
            return usual;
        }
        let tilts = [G::TiltHeadLeft, G::TiltHeadRight][self.rng.next_index(2)];
        let lifts = if is_left {
            G::PullLeftFoot
        } else {
            G::PullRightFoot
        };
        let (topic, face, ms, gesture) = match zone {
            Z::Foot if is_pull => (Topic::PullFoot, E::Surprised, 2200, None),
            Z::Hand if is_pull => (Topic::PullHand, E::Happy, 2600, None),
            Z::Foot => (Topic::TouchFoot, E::Happy, 2600, Some(lifts)),
            Z::Side => return self.side_poked(usual),
            Z::Belly => (Topic::TouchBelly, E::Happy, 2600, Some(G::TouchBelly)),
            Z::Neck => (Topic::TouchNeck, E::Happy, 2200, Some(G::Flinch)),
            Z::Knee if is_tap => (Topic::TouchKnee, E::Surprised, 1800, Some(G::Kick)),
            Z::Leg | Z::Knee => (Topic::TouchLeg, E::Doubt, 2600, Some(G::LookDown)),
            Z::Back if is_tap => (Topic::TouchBack, E::Surprised, 1800, None),
            Z::Back => (Topic::TouchBack, E::Relaxed, 3500, None),
            Z::Shoulder if !is_tap => (
                Topic::TouchShoulder,
                E::Relaxed,
                3500,
                Some(G::CircleShoulders),
            ),
            Z::Arm if !is_tap => (Topic::TouchArm, E::Happy, 2600, Some(tilts)),
            Z::Hand if is_tap => (Topic::TouchHand, E::Happy, 2600, Some(G::WiggleFingers)),
            Z::Hand => (Topic::TouchHand, E::Relaxed, 3500, Some(tilts)),
            Z::Nose => (Topic::TouchNose, E::Squint, 1800, Some(G::TouchNose)),
            Z::Cheek => (Topic::TouchCheek, E::Relaxed, 3000, Some(tilts)),
            Z::Ear => (Topic::TouchEar, E::Happy, 2400, Some(G::TouchEars)),
            Z::Head | Z::Body | Z::Private | Z::Shoulder | Z::Arm => return usual,
        };
        // Some have their own way to be ticklish.
        let own = if zone == Z::Foot && !is_pull && self.rng.next_f32() < 0.3 {
            self.character_words(Moment::SidePoked, 0.9)
        } else {
            None
        };
        let speaks = self.rng.next_f32() < SPEAKS;
        Reaction {
            stimulus: if zone == Z::Foot {
                Some(Stimulus::Petted)
            } else {
                usual.stimulus
            },
            face: Some((face, ms)),
            gesture,
            line: own.or_else(|| speaks.then(|| self.words(topic))),
        }
    }

    /// Where the user has just touched it, for the language model.
    pub(super) fn touch_note(&self, now: Now, language: PromptLanguage) -> Option<String> {
        use TouchZone as Z;
        let last = self.last_touch?;
        if now.ms - last.at_ms > FRESH_MS {
            return None;
        }
        let part = match last.zone {
            Z::Head => ("am Kopf", "on the head"),
            Z::Shoulder => ("an der Schulter", "on the shoulder"),
            Z::Side => (
                "an der Seite, wo du kitzlig bist",
                "at your side, where you are ticklish",
            ),
            Z::Nose => ("an der Nase", "on the nose"),
            Z::Cheek => ("an der Wange", "on the cheek"),
            Z::Ear => ("am Ohr", "on the ear"),
            Z::Neck => ("am Hals", "on the neck"),
            Z::Arm => ("am Arm", "on the arm"),
            Z::Hand => ("an der Hand", "on the hand"),
            Z::Belly => ("am Bauch", "on the belly"),
            Z::Back => ("am Rücken", "on the back"),
            Z::Leg => ("am Bein", "on the leg"),
            Z::Knee => ("am Knie", "on the knee"),
            Z::Foot => (
                "am Fuß, wo du sehr kitzlig bist",
                "on the foot, where you are very ticklish",
            ),
            Z::Body | Z::Private => return None,
        };
        let part = language.pick(part.0, part.1);
        let how = match last.touch {
            TouchKind::Tap => language.pick("angestupst", "poked"),
            _ => language.pick("gestreichelt", "stroked"),
        };
        Some(match language {
            PromptLanguage::De if last.touch == TouchKind::Pull => {
                let part = if last.zone == Z::Foot {
                    "am Fuß"
                } else {
                    "an der Hand"
                };
                format!("Der Nutzer hat dich gerade {part} genommen und daran gezogen.")
            }
            PromptLanguage::De => format!("Der Nutzer hat dich gerade {part} {how}."),
            _ if last.touch == TouchKind::Pull => {
                let part = if last.zone == Z::Foot { "foot" } else { "hand" };
                format!("The user has just taken you by the {part} and pulled at it.")
            }
            _ => format!("The user has just {how} you {part}."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    use super::super::CompanionState;
    use super::super::needs::Temperament;

    const PARTS: [TouchZone; 12] = [
        TouchZone::Foot,
        TouchZone::Knee,
        TouchZone::Leg,
        TouchZone::Belly,
        TouchZone::Side,
        TouchZone::Back,
        TouchZone::Neck,
        TouchZone::Arm,
        TouchZone::Hand,
        TouchZone::Nose,
        TouchZone::Cheek,
        TouchZone::Ear,
    ];

    fn figure() -> Companion {
        Companion::new(CompanionState::default(), Temperament::default(), 5, at(0))
    }

    fn at(seconds: i64) -> Now {
        let start = date(2026, 3, 2)
            .at(14, 0, 0, 0)
            .in_tz("UTC")
            .expect("a time");
        let mut now = Now::at(&start);
        now.ms += seconds * 1000;
        now
    }

    fn touch(c: &mut Companion, s: i64, touch: TouchKind, zone: TouchZone) -> Reaction {
        let usual = c.touched(at(s), is_kind(touch, zone), false, None);
        c.touched_at(at(s), (touch, zone, true), usual)
    }

    #[test]
    fn every_part_has_its_own_answer() {
        for kind in [TouchKind::Tap, TouchKind::Stroke] {
            for zone in PARTS {
                let mut c = figure();
                let told: Vec<_> = (0..12).map(|i| touch(&mut c, i * 60, kind, zone)).collect();
                // At its side only characters have something to say.
                let speaks = told.iter().any(|r| r.line.is_some());
                assert!(speaks || zone == TouchZone::Side, "{zone:?}");
                assert!(
                    told.iter().all(|r| r.stimulus != Some(Stimulus::Annoyed)),
                    "{zone:?} once a minute is fine"
                );
            }
        }
    }

    #[test]
    fn its_feet_are_ticklish_until_it_has_had_enough() {
        let mut c = figure();
        let first = touch(&mut c, 0, TouchKind::Stroke, TouchZone::Foot);
        assert_eq!(first.gesture, Some(Gesture::PullLeftFoot));
        assert_eq!(first.face.map(|f| f.0), Some(Expression::Happy));
        let all: Vec<_> = (1..5)
            .map(|i| touch(&mut c, i, TouchKind::Stroke, TouchZone::Foot))
            .collect();
        assert!(all.iter().any(|r| r.gesture == Some(Gesture::PushAway)));
        assert!(all.iter().any(|r| r.gesture == Some(Gesture::Sulk)));
        assert!(is_ticklish(TouchZone::Foot) && !is_ticklish(TouchZone::Hand));
    }

    #[test]
    fn has_something_to_say_when_it_is_pulled() {
        for zone in [TouchZone::Hand, TouchZone::Foot] {
            let mut c = figure();
            let told: Vec<_> = (0..8)
                .map(|i| touch(&mut c, i * 60, TouchKind::Pull, zone))
                .collect();
            assert!(told.iter().any(|r| r.line.is_some()), "{zone:?}");
            // Its hands and feet are not free for a gesture.
            assert!(told.iter().all(|r| r.gesture.is_none()), "{zone:?}");
            let note = c.touch_note(at(421), PromptLanguage::En);
            assert!(note.is_some_and(|note| note.contains("pulled at it")));
        }
    }

    #[test]
    fn the_model_hears_where_but_not_for_long() {
        let mut c = figure();
        assert_eq!(c.touch_note(at(0), PromptLanguage::De), None);
        touch(&mut c, 0, TouchKind::Stroke, TouchZone::Hand);
        let note = c.touch_note(at(5), PromptLanguage::De);
        let said = "Der Nutzer hat dich gerade an der Hand gestreichelt.";
        assert_eq!(note.as_deref(), Some(said));
        assert_eq!(c.touch_note(at(600), PromptLanguage::De), None);
    }
}
