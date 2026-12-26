//! It sulks after it was hurt, and holds itself like that until somebody makes
//! up for it. Petting it once is not enough; the second try, a favourite snack
//! or an apology is. And how it holds itself otherwise, out of its character.

use nudgeling_protocol::{Expression, Gesture, MoodLabel, Posture};

use super::character::Trait;
use super::character::words::Moment;
use super::lines::Topic;
use super::touch::TouchReaction;
use super::{Companion, Now, Reaction};
use crate::mood::Stimulus;

/// It gets over it by itself after this long; the moody take longer.
const LASTS_MS: i64 = 3 * 60_000;
const MOODY_LASTS_MS: i64 = 12 * 60_000;
/// Strokes at most this far apart are one try.
const ONE_TRY_MS: i64 = 1500;
/// So long it holds itself as it was asked to.
const POSES_MS: i64 = 10 * 60_000;
/// A trait this strong shows in how it stands when it feels like nothing in
/// particular ...
const SHOWS_CALM: f32 = 0.5;
/// ... and from here on when the mood goes the same way.
const SHOWS_ANYWAY: f32 = 0.35;

/// What it holds against the user.
#[derive(Debug, Clone, Copy)]
pub(super) struct Grudge {
    until_ms: i64,
    /// The last stroke of the first try to make up.
    tried_ms: Option<i64>,
}

#[cfg(test)]
impl Grudge {
    pub(super) const fn for_test(until_ms: i64) -> Self {
        Self {
            until_ms,
            tried_ms: None,
        }
    }
}

impl Companion {
    /// It was hurt and lets the user feel it.
    pub(super) fn sulks(&mut self, now: Now) {
        let traits = self.traits();
        let moody = traits.of(Trait::Moody).max(0.8 * traits.of(Trait::Proud));
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let lasts = LASTS_MS + ((MOODY_LASTS_MS - LASTS_MS) as f32 * moody) as i64;
        self.grudge = Some(Grudge {
            until_ms: now.ms + lasts,
            tried_ms: None,
        });
    }

    /// It sulks and has not made up yet.
    #[must_use]
    pub fn is_sulking(&self, now: Now) -> bool {
        self.grudge.is_some_and(|g| now.ms < g.until_ms)
    }

    /// Petted while it sulks: it turns away first and gives in at the second
    /// try. `None`: it does not sulk.
    pub(super) fn petted_while_sulking(&mut self, now: Now) -> Option<Reaction> {
        if !self.is_sulking(now) {
            self.grudge = None;
            return None;
        }
        let grudge = self.grudge.as_mut()?;
        let last = grudge.tried_ms.replace(now.ms);
        self.postpone_idle(now);
        match last {
            // The same stroke goes on.
            Some(at) if now.ms - at < ONE_TRY_MS => Some(Reaction::default()),
            None => {
                let usual = self.lines().touch(TouchReaction::Sulk, &mut self.speaker);
                let aside = if self.rng.next_f32() < 0.5 {
                    Gesture::LookLeft
                } else {
                    Gesture::LookRight
                };
                Some(Reaction {
                    stimulus: None,
                    face: Some((Expression::Angry, 2200)),
                    gesture: Some(aside),
                    line: Some(self.in_character(Moment::TurnsAway, usual)),
                })
            }
            Some(_) => {
                self.grudge = None;
                self.offended_ms = None;
                Some(Reaction {
                    stimulus: Some(Stimulus::Petted),
                    face: Some((Expression::Smirk, 3000)),
                    gesture: Some(Gesture::Nuzzle),
                    line: Some(self.gives_in()),
                })
            }
        }
    }

    /// A snack while it sulks. True: that made up for it. A favourite does at
    /// once, anything else is a first try.
    pub(super) fn fed_while_sulking(&mut self, favorite: bool) -> bool {
        let Some(grudge) = &mut self.grudge else {
            return false;
        };
        if favorite || grudge.tried_ms.is_some() {
            self.grudge = None;
            return true;
        }
        grudge.tried_ms = Some(0);
        false
    }

    /// Its words when it stops sulking.
    pub(super) fn gives_in(&mut self) -> String {
        let usual = self.words(Topic::Forgiven);
        self.in_character(Moment::Softens, usual)
    }

    /// Asked to hold itself like this; [`Posture::Natural`] ends it.
    pub fn poses(&mut self, now: Now, posture: Posture) {
        if posture == Posture::Natural {
            self.grudge = None;
            self.asked_posture = None;
        } else {
            self.asked_posture = Some((posture, now.ms + POSES_MS));
        }
    }

    /// How it holds itself in this mood.
    #[must_use]
    pub fn posture(&self, now: Now, mood: MoodLabel) -> Posture {
        if let Some((posture, _)) = self.asked_posture.filter(|(_, until)| now.ms < *until) {
            return posture;
        }
        if self.is_sulking(now) {
            return Posture::Sulky;
        }
        let traits = self.traits();
        let has = |what: Trait, least: f32| traits.of(what) >= least;
        match mood {
            MoodLabel::Grumpy if has(Trait::Moody, SHOWS_ANYWAY) => Posture::Sulky,
            MoodLabel::Playful | MoodLabel::Excited
                if has(Trait::Cocky, SHOWS_ANYWAY) || has(Trait::Cheeky, SHOWS_CALM) =>
            {
                Posture::Confident
            }
            MoodLabel::Calm | MoodLabel::Cheerful => {
                let postures = [
                    (Trait::Cocky, Posture::Confident),
                    (Trait::Proud, Posture::Proud),
                    (Trait::Affectionate, Posture::Tender),
                    (Trait::Shy, Posture::Shy),
                ];
                postures
                    .into_iter()
                    .filter(|(what, _)| has(*what, SHOWS_CALM))
                    .max_by(|a, b| traits.of(a.0).total_cmp(&traits.of(b.0)))
                    .map_or(Posture::Natural, |(_, posture)| posture)
            }
            // The mood says enough.
            _ => Posture::Natural,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::CompanionState;
    use chrono::{Duration, Local, TimeZone};
    use nudgeling_protocol::{Food, Temperament};

    fn at(seconds: i64) -> Now {
        let first = Local.with_ymd_and_hms(2026, 3, 1, 15, 0, 0);
        Now::at(&(first.single().expect("time") + Duration::seconds(seconds)))
    }

    fn figure(file: &str) -> Companion {
        let mut c = Companion::new(CompanionState::default(), Temperament::default(), 5, at(0));
        c.is_figure(file);
        c
    }

    #[test]
    fn the_first_stroke_is_not_enough() {
        let mut c = figure("leo_winter.vrm");
        c.scolded(at(0));
        assert_eq!(c.posture(at(1), MoodLabel::Cheerful), Posture::Sulky);
        let away = c.touched(at(10), true, false, None);
        assert_eq!(away.face.map(|f| f.0), Some(Expression::Angry));
        assert!(away.line.is_some());
        assert_eq!(c.touched(at(11), true, false, None), Reaction::default());
        assert!(c.is_sulking(at(12)), "one long stroke is one try");
        let soft = c.touched(at(15), true, false, None);
        assert_eq!(soft.gesture, Some(Gesture::Nuzzle));
        assert!(!c.is_sulking(at(16)));
        let usual = c.touched(at(30), true, false, None);
        assert_eq!(usual.face.map(|f| f.0), Some(Expression::Happy));
    }

    #[test]
    fn a_favourite_snack_or_time_heals_it() {
        let mut c = figure("nia_quill.vrm");
        let favorite = [Food::Apple, Food::Cake, Food::Onigiri, Food::Tea]
            .into_iter()
            .find(|f| {
                let mut fresh = figure("nia_quill.vrm");
                fresh.tastes(*f, at(0)) == crate::companion::needs::Taste::Favorite
            })
            .expect("a favourite");
        c.scolded(at(0));
        c.fed(at(5), favorite);
        assert!(!c.is_sulking(at(6)));
        c.scolded(at(10));
        assert!(!c.is_sulking(at(10 + 13 * 60)));
        c.scolded(at(1000));
        c.reconciled(at(1001));
        assert!(!c.is_sulking(at(1002)));
    }

    #[test]
    fn stands_as_it_is() {
        let stands = |file: &str, mood| figure(file).posture(at(0), mood);
        use MoodLabel::{Calm, Excited, Grumpy, Sleepy};
        assert_eq!(stands("finn_flinkfuss.vrm", Calm), Posture::Confident);
        assert_eq!(stands("lyra_sternenhain.vrm", Calm), Posture::Shy);
        assert_eq!(stands("snowwhite_oakheart.vrm", Calm), Posture::Tender);
        assert_eq!(stands("leo_winter.vrm", Calm), Posture::Proud);
        assert_eq!(stands("nia_quill.vrm", Calm), Posture::Natural);
        assert_eq!(stands("nia_quill.vrm", Excited), Posture::Confident);
        assert_eq!(stands("leo_winter.vrm", Grumpy), Posture::Sulky);
        assert_eq!(stands("leo_winter.vrm", Sleepy), Posture::Natural);
        let mut c = figure("nia_quill.vrm");
        c.poses(at(0), Posture::Proud);
        assert_eq!(c.posture(at(60), Calm), Posture::Proud);
        assert_eq!(c.posture(at(3600), Calm), Posture::Natural);
    }
}
