//! Making faces: the bolder its character, the more readily it sticks out its
//! tongue, rolls its eyes or laughs from above. A shy one pokes its fingers
//! together instead.

use nudgeling_protocol::{Expression, Gesture};

use super::character::Trait;
use super::{Companion, Reaction};

/// Milder than this it does nothing of the kind by itself.
const SHOWS_FROM: f32 = 0.3;
/// Chance of the boldest when it is teased, has won or shall do something.
const CHANCE: f32 = 0.7;
/// The same out of nothing, when it looks for something to do.
const IDLE_CHANCE: f32 = 0.16;
/// Chance of the shyest when it is petted.
const SHY_CHANCE: f32 = 0.35;

/// From so much of it on it is a bad loser, and from so much it adores the user.
const LOSES_BADLY: f32 = 0.4;
const CLINGS: f32 = 0.4;

/// What makes it do so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// Somebody pokes it.
    Teased,
    /// It has won.
    Gloats,
    /// It shall do something and does not want to.
    Nagged,
    /// It is bored.
    Idle,
}

impl Companion {
    /// How bold and snippy it is, 0..1.
    #[must_use]
    pub fn sass(&self) -> f32 {
        let traits = self.traits();
        let of = |what| traits.of(what);
        let bold = of(Trait::Cheeky)
            .max(0.8 * of(Trait::Cocky))
            .max(0.8 * of(Trait::Moody))
            .max(0.5 * of(Trait::Proud));
        (bold - 0.5 * of(Trait::Shy)).clamp(0.0, 1.0)
    }

    /// How timid it is, 0..1.
    #[must_use]
    pub fn shyness(&self) -> f32 {
        self.traits().of(Trait::Shy)
    }

    /// The face it makes now, if its character is like that and it feels like it.
    pub fn antic(&mut self, cue: Cue) -> Option<Gesture> {
        let sass = self.sass();
        if sass < SHOWS_FROM {
            return None;
        }
        let chance = if cue == Cue::Idle {
            IDLE_CHANCE
        } else {
            CHANCE
        };
        if self.roll() >= chance * sass {
            return None;
        }
        let traits = self.traits();
        let of = |what| traits.of(what);
        let haughty = of(Trait::Cocky).max(of(Trait::Proud));
        let (cheeky, moody) = (of(Trait::Cheeky), of(Trait::Moody));
        let all = match cue {
            Cue::Teased => [
                (Gesture::PullEyelid, 0.3 + cheeky),
                (Gesture::StickOutTongue, 0.3 + cheeky),
                (Gesture::RollEyes, moody + 0.5 * haughty),
            ],
            Cue::Gloats => [
                (Gesture::NobleLaugh, 0.1 + 1.5 * haughty),
                (Gesture::StickOutTongue, cheeky),
                (Gesture::MakeFace, 0.5 * cheeky),
            ],
            Cue::Nagged => [
                (Gesture::RollEyes, 0.5 + moody),
                (Gesture::Facepalm, 0.4 + 0.5 * haughty),
                (Gesture::StickOutTongue, 0.5 * cheeky),
            ],
            Cue::Idle => [
                (Gesture::MakeFace, 0.2 + cheeky),
                (Gesture::StickOutTongue, 0.2 + cheeky),
                (Gesture::NobleLaugh, 0.5 * haughty),
            ],
        };
        let mut at = self.roll() * all.iter().map(|(_, often)| often).sum::<f32>();
        all.into_iter()
            .find(|(_, often)| {
                at -= often;
                at < 0.0
            })
            .map(|(gesture, _)| gesture)
    }

    /// The same as an answer: a face says it instead of words.
    pub(super) fn makes_a_face(&mut self, cue: Cue, reaction: Reaction) -> Reaction {
        match self.antic(cue) {
            Some(gesture) => Reaction {
                gesture: Some(gesture),
                face: None,
                line: None,
                ..reaction
            },
            None => reaction,
        }
    }

    /// How it looks when it has lost a game, if it is a bad loser: the one so
    /// sure of itself is in tears, the proud and the moody one is cross.
    pub(super) fn takes_it_badly(&self) -> Option<Expression> {
        let traits = self.traits();
        let sure = traits.of(Trait::Cocky);
        let cross = traits.of(Trait::Proud).max(traits.of(Trait::Moody));
        if sure.max(cross) < LOSES_BADLY {
            None
        } else if sure > cross {
            Some(Expression::Weep)
        } else {
            Some(Expression::Pout)
        }
    }

    /// Petted for long it is all happy; a clingy one has hearts in its eyes.
    pub(super) fn melts_with(&self) -> Expression {
        if self.traits().of(Trait::Affectionate) >= CLINGS {
            Expression::Love
        } else {
            Expression::Relaxed
        }
    }

    /// Petted it does not know where to look, if it is shy.
    pub(super) fn is_bashful(&mut self) -> bool {
        let shy = self.shyness();
        shy >= SHOWS_FROM && self.roll() < SHY_CHANCE * shy
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::{CompanionState, Now};
    use crate::dates::moment;
    use nudgeling_protocol::Temperament;

    fn figure(file: &str) -> Companion {
        let now = Now::at(&moment(3, 1, 15, 0));
        let mut c = Companion::new(CompanionState::default(), Temperament::default(), 5, now);
        c.is_figure(file);
        c
    }

    fn made(c: &mut Companion, cue: Cue) -> Vec<Gesture> {
        (0..300).filter_map(|_| c.antic(cue)).collect()
    }

    #[test]
    fn only_the_bold_make_faces() {
        let mut bold = figure("finn_flinkfuss.vrm");
        let mut shy = figure("lyra_sternenhain.vrm");
        assert!(bold.sass() > shy.sass());
        assert!(shy.sass() < SHOWS_FROM && made(&mut shy, Cue::Teased).is_empty());
        let teased = made(&mut bold, Cue::Teased);
        assert!((50..260).contains(&teased.len()), "{}", teased.len());
        assert!(teased.contains(&Gesture::StickOutTongue));
        assert!(made(&mut bold, Cue::Idle).len() < teased.len() / 2);
        assert!(made(&mut bold, Cue::Nagged).contains(&Gesture::RollEyes));
    }

    #[test]
    fn a_face_takes_the_place_of_the_words() {
        let mut bold = figure("finn_flinkfuss.vrm");
        let said = || Reaction {
            line: Some("Hey!".into()),
            ..Reaction::default()
        };
        let all: Vec<_> = (0..50)
            .map(|_| bold.makes_a_face(Cue::Teased, said()))
            .collect();
        assert!(all.iter().all(|r| r.gesture.is_some() != r.line.is_some()));
        assert!(all.iter().any(|r| r.gesture.is_some()));
        assert!(all.iter().any(|r| r.line.is_some()));
    }
}
