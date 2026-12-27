//! Playing without a menu, and pranks: what it makes of a shaken window, a tap
//! on the shoulder, a pointer waved at it; and what it learns from how the user
//! takes its own jokes.

use nudgeling_protocol::{Expression, Gesture, Loss, Ride, Shake};

use super::character::words::{Moment, Thread};
use super::character::{Lesson, Trait};
use super::lines::fill;
use super::progress::Skill;
use super::wishes::Wish;
use super::{Companion, Now, Reaction};
use crate::mood::Stimulus;

/// How the user takes a prank shows within this time.
const ANSWERED_WITHIN_MS: i64 = 90_000;
/// Between two pranks, and until the first.
const PRANK_PAUSE_MS: i64 = 14 * 60_000;
const FIRST_PRANK_MS: i64 = 4 * 60_000;
/// The chance for one when it looks for something to do: for anybody, and more
/// for the cheeky and the cocky.
const PRANK_CHANCE: f32 = 0.05;
const CHEEKY_CHANCE: f32 = 0.3;
/// It does not run after every wave, nor come to every click.
const WAVE_PAUSE_MS: i64 = 25_000;
const BECKON_PAUSE_MS: i64 = 12_000;
/// Between two runs after a dragged window, and if it did not feel like it.
const RUN_PAUSE_MS: i64 = 5 * 60_000;
const NO_RUN_PAUSE_MS: i64 = 60_000;
/// It comments being squeezed no more often than this.
const SQUEEZE_PAUSE_MS: i64 = 45_000;
/// So fast (px/s) a window is pulled away from under it and it keeps its balance.
const STEADY_PX: f32 = 1500.0;
/// More taps on the shoulder within this time are pokes.
const TAPS: usize = 2;
const TAPS_WITHIN_MS: i64 = 20_000;
/// A trait this strong decides.
const DECIDES: f32 = 0.5;
const MATTERS: f32 = 0.35;

/// A harmless joke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prank {
    /// Shoves the mouse pointer away.
    Pointer,
    /// Steps in front of the window the user works in.
    Front,
    /// Swaps icons on the desktop.
    Icons,
}

/// What it does when the pointer is waved at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tease {
    /// Runs after it.
    Chases,
    /// Shoves it away.
    Swats,
}

/// What it remembers of the last jokes.
#[derive(Debug, Clone, Default)]
pub(super) struct Playing {
    /// The user allows pranks.
    may_prank: bool,
    next_prank_ms: Option<i64>,
    /// The last one, until the user answered it.
    last: Option<(Prank, i64)>,
    /// It wants to undo it.
    puts_back: bool,
    next_wave_ms: i64,
    next_beckon_ms: i64,
    next_run_ms: i64,
    next_squeeze_ms: i64,
    taps: Vec<i64>,
}

impl Companion {
    fn has(&self, what: Trait, least: f32) -> bool {
        self.traits().of(what) >= least
    }

    /// How it takes it when its window is shaken.
    #[must_use]
    pub fn ride(&self) -> Ride {
        let traits = self.traits();
        let bold = traits.of(Trait::Cheeky).max(traits.of(Trait::Cocky));
        let timid = traits.of(Trait::Shy).max(traits.of(Trait::Affectionate));
        if bold >= DECIDES && bold >= timid {
            Ride::Enjoys
        } else if timid >= DECIDES {
            Ride::Clings
        } else {
            Ride::Balances
        }
    }

    /// The user shakes the window it sits on.
    pub fn shaken(&mut self, now: Now, how: Shake) -> Reaction {
        self.user_active(now);
        self.postpone_idle(now);
        let enjoys = self.ride() == Ride::Enjoys;
        if how == Shake::ThrownOff {
            self.learns(Lesson::Dropped, now);
            if self.has(Trait::Moody, DECIDES) || self.has(Trait::Proud, DECIDES) {
                self.sulks(now);
            }
            let face = if self.has(Trait::Shy, DECIDES) {
                Expression::Sad
            } else {
                Expression::Angry
            };
            return Reaction {
                stimulus: Some(Stimulus::Startled),
                face: Some((face, 3000)),
                gesture: None,
                line: self.character_words(Moment::ThrownOff, 1.6),
            };
        }
        if enjoys && how == Shake::Rocks {
            self.learns(Lesson::Played, now);
        }
        Reaction {
            stimulus: Some(if enjoys {
                Stimulus::Petted
            } else {
                Stimulus::Startled
            }),
            face: Some(if enjoys {
                (Expression::Happy, 2500)
            } else {
                (Expression::Surprised, 1800)
            }),
            gesture: None,
            line: self.character_words(Moment::Shaken, 1.0),
        }
    }

    /// So fast (px/s) a window it leans on may be pulled away without making it
    /// fall: a good acrobat is steady, tired or shy it is not.
    #[must_use]
    pub fn steadiness(&self) -> f32 {
        let skill = self.state().skills.mastery(Skill::Acrobatics);
        let tired = (f32::from(self.need_bars().rest) - 50.0).max(0.0) / 50.0;
        let shy = self.traits().of(Trait::Shy);
        STEADY_PX + 600.0 * skill - 900.0 * tired - 200.0 * shy
    }

    /// The window it leaned, lay or sat on was taken away. Shy it is
    /// embarrassed, otherwise indignant; if it kept its balance it only got a
    /// fright.
    pub fn support_lost(&mut self, now: Now, how: Loss) -> Reaction {
        if how == Loss::Stumbled {
            self.user_active(now);
            self.postpone_idle(now);
            return Reaction {
                stimulus: Some(Stimulus::Startled),
                face: Some((Expression::Surprised, 1800)),
                gesture: None,
                line: self.character_words(Moment::Stumbled, 1.2),
            };
        }
        self.user_active(now);
        self.postpone_idle(now);
        let traits = self.traits();
        let gentle = traits.of(Trait::Shy).max(traits.of(Trait::Affectionate));
        let bold = [Trait::Cheeky, Trait::Cocky, Trait::Proud, Trait::Moody]
            .map(|t| traits.of(t))
            .into_iter()
            .fold(0.0, f32::max);
        Reaction {
            stimulus: Some(Stimulus::Startled),
            face: Some(if gentle > bold {
                (Expression::Blush, 3200)
            } else {
                (Expression::Angry, 2600)
            }),
            gesture: None,
            line: if how == Loss::Seat {
                self.character_words(Moment::SeatLost, 1.8)
            } else {
                self.character_words(Moment::SupportLost, 2.0)
            },
        }
    }

    /// Two windows have it between them. `None`: that just happened.
    pub fn wedged_in(&mut self, now: Now) -> Option<Reaction> {
        if now.ms < self.playing.next_squeeze_ms {
            return None;
        }
        self.playing.next_squeeze_ms = now.ms + SQUEEZE_PAUSE_MS;
        self.user_active(now);
        self.postpone_idle(now);
        let face = match self.ride() {
            Ride::Enjoys => Expression::Smirk,
            Ride::Clings => Expression::Blush,
            Ride::Balances => Expression::Squint,
        };
        Some(Reaction {
            stimulus: Some(Stimulus::Startled),
            face: Some((face, 3000)),
            gesture: None,
            line: self.character_words(Moment::Squeezed, 1.6),
        })
    }

    /// The user drags a window along: does it run after it? Asked once for each
    /// window; the playful and the curious do so more often, the tired never.
    pub fn follows_window(&mut self, now: Now) -> Option<Reaction> {
        if now.ms < self.playing.next_run_ms || self.is_sulking(now) {
            return None;
        }
        let bars = self.need_bars();
        let chance = match self.ride() {
            Ride::Enjoys => 0.6,
            Ride::Balances => 0.4,
            Ride::Clings => 0.2,
        } + f32::from(bars.play) / 100.0 * 0.3;
        if bars.rest > 85 || self.rng.next_f32() >= chance {
            self.playing.next_run_ms = now.ms + NO_RUN_PAUSE_MS;
            return None;
        }
        self.playing.next_run_ms = now.ms + RUN_PAUSE_MS;
        self.postpone_idle(now);
        Some(Reaction {
            stimulus: None,
            face: Some((Expression::Happy, 2500)),
            gesture: None,
            line: self.character_words(Moment::FollowsWindow, 0.8),
        })
    }

    /// Somebody taps it on the shoulder: it turns and asks. `None`: too often,
    /// now that is a poke.
    pub fn tapped(&mut self, now: Now) -> Option<Reaction> {
        self.playing.taps.retain(|at| now.ms - at < TAPS_WITHIN_MS);
        if self.playing.taps.len() >= TAPS || self.is_sulking(now) {
            return None;
        }
        self.playing.taps.push(now.ms);
        self.user_active(now);
        self.postpone_idle(now);
        let tilts = [Gesture::TiltHeadLeft, Gesture::TiltHeadRight];
        Some(Reaction {
            stimulus: None,
            face: Some((Expression::Doubt, 2400)),
            gesture: Some(tilts[self.rng.next_index(tilts.len())]),
            line: self.character_words(Moment::Tapped, 0.9),
        })
    }

    /// Poked in its side. `usual`: what it does about a poke. It is ticklish as
    /// long as it is in the mood for that.
    pub fn side_poked(&mut self, usual: Reaction) -> Reaction {
        if usual.stimulus != Some(Stimulus::Startled) {
            return usual;
        }
        if self.has(Trait::Moody, DECIDES) && self.rng.next_f32() < 0.6 {
            return Reaction {
                face: Some((Expression::Angry, 1500)),
                gesture: Some(Gesture::PushAway),
                line: self.character_words(Moment::SidePoked, 1.2),
                ..usual
            };
        }
        Reaction {
            stimulus: Some(Stimulus::Petted),
            face: Some((Expression::Happy, 1800)),
            gesture: Some(Gesture::Flinch),
            line: self.character_words(Moment::SidePoked, 0.9),
        }
    }

    /// Its head was stroked slowly. `usual`: what it does about petting.
    pub fn caressed(&mut self, usual: Reaction) -> Reaction {
        if usual.stimulus != Some(Stimulus::Petted) || usual.gesture.is_some() {
            return usual;
        }
        Reaction {
            face: Some((Expression::Relaxed, 4000)),
            gesture: Some(Gesture::Nuzzle),
            line: self.character_words(Moment::Caressed, 0.9),
            ..usual
        }
    }

    /// The pointer is waved right in front of it. `None`: it has had enough of
    /// that for now, or sulks. `tired`: it does not run any more.
    pub fn waved_at(&mut self, now: Now, tired: bool) -> Option<(Tease, Reaction)> {
        if now.ms < self.playing.next_wave_ms || self.is_sulking(now) {
            return None;
        }
        self.playing.next_wave_ms = now.ms + WAVE_PAUSE_MS;
        self.user_active(now);
        self.postpone_idle(now);
        let snaps = tired || (self.has(Trait::Moody, DECIDES) && self.rng.next_f32() < 0.6);
        let (tease, face) = if snaps {
            (Tease::Swats, (Expression::Squint, 2500))
        } else {
            (Tease::Chases, (Expression::Happy, 2500))
        };
        Some((
            tease,
            Reaction {
                stimulus: None,
                face: Some(face),
                gesture: None,
                line: self.character_words(Moment::WavedAt, 0.9),
            },
        ))
    }

    /// A chase after the pointer is over.
    pub fn chased(&mut self, now: Now, caught: bool) -> Reaction {
        self.played(now);
        let answer = self.answers_prank(now, true);
        let (moment, face, gesture) = if caught {
            (Moment::Caught, Expression::Happy, Gesture::Cheer)
        } else {
            (Moment::Escaped, Expression::Squint, Gesture::Shrug)
        };
        let line = self.character_words(moment, 1.0);
        Reaction {
            stimulus: Some(Stimulus::Petted),
            face: Some((face, 2500)),
            gesture: Some(gesture),
            line: line.or(answer.and_then(|answer| answer.line)),
        }
    }

    /// It hops for the firefly in vain, the user holds it too high.
    pub fn reaches_in_vain(&mut self, now: Now) -> Reaction {
        self.user_active(now);
        Reaction {
            face: Some((Expression::Doubt, 2000)),
            // However faint its character is, it does not keep that to itself.
            line: self.character_words(Moment::TooHigh, f32::INFINITY),
            ..Reaction::default()
        }
    }

    /// The user clicked along to the music: `hits` of `beats`, 0 = it heard no
    /// beat. `hears`: it may listen to the music.
    pub fn rhythm_over(&mut self, now: Now, hits: u8, beats: u8, hears: bool) -> Reaction {
        self.user_active(now);
        if beats == 0 {
            return Reaction {
                face: Some((Expression::Doubt, 2500)),
                gesture: Some(Gesture::Shrug),
                line: self.thread_words(if hears {
                    Thread::RhythmNoMusic
                } else {
                    Thread::RhythmDeaf
                }),
                ..Reaction::default()
            };
        }
        self.played_together(now, Wish::Play);
        self.practised(Skill::Games);
        let is_good = u16::from(hits) * 3 >= u16::from(beats) * 2;
        let (thread, gesture) = if is_good {
            (Thread::RhythmGood, Gesture::Cheer)
        } else {
            (Thread::RhythmBad, Gesture::Clap)
        };
        let (hits, beats) = (hits.to_string(), beats.to_string());
        let line = self.thread_words(thread);
        Reaction {
            stimulus: Some(Stimulus::Petted),
            face: Some((Expression::Happy, 2500)),
            gesture: Some(gesture),
            line: line.map(|line| fill(&line, &[("{hits}", &hits), ("{beats}", &beats)])),
        }
    }

    /// The user knocked on a free spot. `None`: it does not come.
    pub fn beckoned(&mut self, now: Now) -> Option<Reaction> {
        if now.ms < self.playing.next_beckon_ms || self.is_sulking(now) {
            return None;
        }
        self.playing.next_beckon_ms = now.ms + BECKON_PAUSE_MS;
        self.user_active(now);
        self.postpone_idle(now);
        Some(Reaction {
            stimulus: None,
            face: Some((Expression::Surprised, 1400)),
            gesture: None,
            line: self.character_words(Moment::Beckoned, 0.5),
        })
    }

    // --- Pranks -------------------------------------------------------------

    /// Whether the user allows pranks.
    pub const fn set_may_prank(&mut self, may: bool) {
        self.playing.may_prank = may;
    }

    /// Feels like a prank, now that it looks for something to do.
    pub(super) fn wants_prank(&mut self, now: Now) -> Option<Prank> {
        if !self.playing.may_prank {
            return None;
        }
        let next = *self
            .playing
            .next_prank_ms
            .get_or_insert(now.ms + FIRST_PRANK_MS);
        let traits = self.traits();
        let bold = traits
            .of(Trait::Cheeky)
            .max(0.7 * traits.of(Trait::Cocky))
            .max(if self.is_sulking(now) { 0.6 } else { 0.0 });
        if now.ms < next || self.rng.next_f32() >= PRANK_CHANCE + CHEEKY_CHANCE * bold {
            return None;
        }
        let roll = self.rng.next_f32();
        Some(if self.is_sulking(now) || roll < 0.4 {
            Prank::Pointer
        } else if roll < 0.75 {
            Prank::Front
        } else {
            Prank::Icons
        })
    }

    /// It did it; now it waits for how the user takes it.
    pub fn pranked(&mut self, now: Now, prank: Prank) -> Reaction {
        self.playing.next_prank_ms = Some(now.ms + PRANK_PAUSE_MS);
        self.playing.last = Some((prank, now.ms));
        self.playing.puts_back = false;
        Reaction {
            stimulus: Some(Stimulus::Petted),
            face: Some((Expression::Smirk, 4000)),
            gesture: None,
            line: self.character_words(Moment::Prank, 1.2),
        }
    }

    /// The user reacts right after a prank; `None` if there was none. The user's
    /// answer shapes it: praise makes it cheekier, a scolding shyer.
    pub fn answers_prank(&mut self, now: Now, liked: bool) -> Option<Reaction> {
        let (prank, _) = (self.playing.last.take())
            .filter(|(_, at)| (0..ANSWERED_WITHIN_MS).contains(&(now.ms - at)))?;
        let traits = self.traits();
        if liked {
            self.learns(Lesson::PrankLiked, now);
            return Some(Reaction {
                stimulus: Some(Stimulus::UserPraised),
                face: Some((Expression::Happy, 3000)),
                gesture: None,
                line: self.character_words(Moment::PrankLiked, 1.6),
            });
        }
        self.learns(Lesson::PrankMinded, now);
        let bold = traits.of(Trait::Cheeky).max(traits.of(Trait::Cocky));
        let stubborn = bold.max(traits.of(Trait::Moody)).max(MATTERS);
        let gives_in = traits.of(Trait::Shy).max(traits.of(Trait::Affectionate)) > stubborn;
        if gives_in {
            self.playing.puts_back = prank == Prank::Icons;
            let moment = if self.playing.puts_back {
                Moment::PutsBack
            } else {
                Moment::PrankMinded
            };
            return Some(Reaction {
                stimulus: Some(Stimulus::UserScolded),
                face: Some((Expression::Sad, 3000)),
                gesture: Some(Gesture::Bow),
                line: self.character_words(moment, 1.6),
            });
        }
        let grins = bold >= traits.of(Trait::Moody);
        Some(Reaction {
            stimulus: None,
            face: Some(if grins {
                (Expression::Smirk, 3500)
            } else {
                (Expression::Angry, 3000)
            }),
            gesture: (!grins).then_some(Gesture::Sulk),
            line: self.character_words(Moment::PrankMinded, 1.6),
        })
    }

    /// It wants to undo its last prank now.
    pub const fn take_puts_back(&mut self) -> bool {
        std::mem::replace(&mut self.playing.puts_back, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::CompanionState;
    use crate::dates::moment;
    use jiff::ToSpan as _;
    use nudgeling_protocol::Temperament;

    fn at(seconds: i64) -> Now {
        Now::at(&(moment(3, 1, 15, 0) + seconds.seconds()))
    }

    fn figure(file: &str) -> Companion {
        let mut c = Companion::new(CompanionState::default(), Temperament::default(), 5, at(0));
        c.is_figure(file);
        c
    }

    #[test]
    fn takes_a_shaken_window_as_it_is() {
        assert_eq!(figure("finn_flinkfuss.vrm").ride(), Ride::Enjoys);
        assert_eq!(figure("lyra_sternenhain.vrm").ride(), Ride::Clings);
        assert_eq!(figure("leo_winter.vrm").ride(), Ride::Balances);
        let mut c = figure("leo_winter.vrm");
        c.shaken(at(1), Shake::Rocks);
        assert!(!c.is_sulking(at(2)));
        assert!(c.shaken(at(3), Shake::ThrownOff).line.is_some());
        assert!(c.is_sulking(at(4)), "that hurt its pride");
    }

    #[test]
    fn runs_after_windows_now_and_then_and_minds_being_squeezed() {
        let mut runs = 0;
        let mut c = figure("cheeky.vrm");
        for minute in 0..200 {
            let now = at(minute * 60);
            runs += usize::from(c.follows_window(now).is_some());
            assert!(c.follows_window(now).is_none(), "not twice in a row");
        }
        assert!((5..=40).contains(&runs), "{runs}");
        assert!(c.wedged_in(at(20_000)).is_some());
        assert!(c.wedged_in(at(20_010)).is_none(), "says so once");
        assert!(c.wedged_in(at(20_100)).is_some());
        let steady = c.steadiness();
        assert!((400.0..=2200.0).contains(&steady), "{steady}");
        let kept = c.support_lost(at(20_200), Loss::Stumbled);
        assert_eq!(kept.face.map(|f| f.0), Some(Expression::Surprised));
        let fell = c.support_lost(at(20_300), Loss::Seat);
        assert_ne!(fell.face.map(|f| f.0), Some(Expression::Surprised));
    }

    #[test]
    fn a_tap_is_a_question_and_many_are_pokes() {
        let mut c = figure("nia_quill.vrm");
        let asks = c.tapped(at(0)).expect("turns around");
        assert_eq!(asks.face.map(|f| f.0), Some(Expression::Doubt));
        assert!(c.tapped(at(2)).is_some());
        assert_eq!(c.tapped(at(4)), None);
        assert!(c.tapped(at(60)).is_some());
        let usual = c.touched(at(100), false, false, None);
        assert_eq!(usual.face.map(|f| f.0), Some(Expression::Surprised));
        let giggles = c.side_poked(usual);
        assert_eq!(giggles.face.map(|f| f.0), Some(Expression::Happy));
        let petted = c.touched(at(200), true, false, None);
        let calm = c.caressed(petted);
        assert_eq!(calm.face.map(|f| f.0), Some(Expression::Relaxed));
    }

    #[test]
    fn runs_after_the_pointer_but_not_all_the_time() {
        let mut c = figure("finn_flinkfuss.vrm");
        assert_eq!(c.waved_at(at(0), false).map(|w| w.0), Some(Tease::Chases));
        assert_eq!(c.waved_at(at(5), false), None);
        assert_eq!(c.waved_at(at(60), true).map(|w| w.0), Some(Tease::Swats));
        assert_eq!(
            c.chased(at(70), true).face.map(|f| f.0),
            Some(Expression::Happy)
        );
        for _ in 0..20 {
            assert!(c.reaches_in_vain(at(75)).line.is_some());
        }
        assert!(c.beckoned(at(80)).is_some() && c.beckoned(at(81)).is_none());
        c.scolded(at(100));
        assert_eq!(c.beckoned(at(120)), None, "it sulks");
    }

    #[test]
    fn pranks_only_if_allowed_and_learns_from_the_answer() {
        let mut c = figure("finn_flinkfuss.vrm");
        let wants = |c: &mut Companion, from: i64| {
            (0..200).any(|i| c.wants_prank(at(from + i * 60)).is_some())
        };
        assert!(!wants(&mut c, 0));
        c.set_may_prank(true);
        assert!(wants(&mut c, 0));
        assert_eq!(c.answers_prank(at(20_000), false), None, "there was none");

        let before = c.traits().of(Trait::Cheeky);
        c.pranked(at(20_000), Prank::Icons);
        let grins = c.scolded(at(20_010));
        assert_eq!(grins.face.map(|f| f.0), Some(Expression::Smirk));
        assert!(!c.take_puts_back());
        assert!(c.traits().of(Trait::Cheeky) < before);

        let mut shy = figure("lyra_sternenhain.vrm");
        shy.pranked(at(0), Prank::Icons);
        shy.scolded(at(20));
        assert!(shy.take_puts_back() && !shy.take_puts_back());
        let before = shy.traits().of(Trait::Cheeky);
        shy.pranked(at(1000), Prank::Pointer);
        shy.touched(at(1010), true, false, None);
        assert!(shy.traits().of(Trait::Cheeky) > before, "the user liked it");
    }
}
