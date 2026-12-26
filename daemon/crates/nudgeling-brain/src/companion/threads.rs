//! What goes on for days: something it wants to achieve, how the user's hours
//! run, and who keeps losing at games.

use chrono::NaiveDate;
use nudgeling_protocol::{Activity, Expression, Gesture, UiLanguage};
use serde::{Deserialize, Serialize};

use super::character::words::{Moment, Thread, Words};
use super::character::{Trait, Traits};
use super::needs::{Idea, IdleAction, Need};
use super::pastimes::Pastime;
use super::wishes::Wish;
use super::{Companion, Now, Reaction};
use crate::mood::{Stimulus, XorShift};

/// It works on its goal this often a day at most, so that it takes days.
const TIMES_A_DAY: u8 = 2;
/// Good turns until it is there.
const LEAST_TURNS: u8 = 5;
const MORE_TURNS: usize = 4;
/// Reading and fishing do not always go well.
const GOES_WELL: f32 = 0.75;
/// Share of idle moments it uses for its goal while there is something to do.
const PRACTISES: f32 = 0.25;
/// Share of thoughts in which it sets itself a new goal.
const STARTS: f32 = 0.5;
/// Days without a goal after it reached one.
const RESTS_DAYS: i64 = 2;
/// Share of good turns it talks about.
const TELLS: f32 = 0.6;

/// Lost this often in a row, it wants a rematch ...
const RANKLES: u8 = 3;
/// ... which it asks for again after so many days ...
const ASKS_AGAIN_DAYS: i64 = 3;
/// ... until it has forgotten about it.
const FORGETS_DAYS: i64 = 21;

/// The hours at which staying up is late.
const LATE: std::ops::Range<u16> = 1..4;
/// It says something about that after the user was there for this long.
const LATE_AFTER_MS: i64 = 5 * 60_000;

/// Something it wants to achieve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    /// Read a thick book to its end.
    Book,
    /// Stand on its hands without falling.
    Handstand,
    /// Catch a fish nobody has caught yet.
    Fish,
}

impl Goal {
    const ALL: [Self; 3] = [Self::Book, Self::Handstand, Self::Fish];

    /// How much it suits somebody with these traits.
    fn suits(self, traits: Traits) -> f32 {
        let of = |a, b| traits.of(a) + traits.of(b);
        0.2 + match self {
            Self::Book => of(Trait::Shy, Trait::Affectionate),
            Self::Handstand => of(Trait::Cocky, Trait::Cheeky),
            Self::Fish => of(Trait::Proud, Trait::Moody),
        }
    }

    /// For the language model: "it wants to ...".
    const fn name(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Book => language.pick("ein dickes Buch zu Ende lesen", "finish a thick book"),
            Self::Handstand => language.pick(
                "einen langen Handstand schaffen, ohne umzufallen",
                "manage a long handstand without falling over",
            ),
            Self::Fish => language.pick(
                "den sagenhaften Goldkarpfen fangen",
                "catch the legendary golden carp",
            ),
        }
    }

    const fn threads(self) -> [Thread; 4] {
        match self {
            Self::Book => [
                Thread::BookBegins,
                Thread::BookGoesOn,
                Thread::BookStuck,
                Thread::BookDone,
            ],
            Self::Handstand => [
                Thread::HandstandBegins,
                Thread::HandstandGoesOn,
                Thread::HandstandStuck,
                Thread::HandstandDone,
            ],
            Self::Fish => [
                Thread::FishBegins,
                Thread::FishGoesOn,
                Thread::FishStuck,
                Thread::FishDone,
            ],
        }
    }
}

/// How a turn at it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Good,
    Bad,
    Done,
}

/// Its goal and how far it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    goal: Goal,
    done: u8,
    needed: u8,
    /// How often it worked on it on that day.
    last: (NaiveDate, u8),
}

impl Project {
    fn turns_on(&self, day: NaiveDate) -> u8 {
        if self.last.0 == day { self.last.1 } else { 0 }
    }

    /// Works on it; `None` if that was enough for the day.
    fn turn(&mut self, day: NaiveDate, went_well: bool) -> Option<Turn> {
        let today = self.turns_on(day);
        if today >= TIMES_A_DAY {
            return None;
        }
        self.last = (day, today + 1);
        if !went_well {
            return Some(Turn::Bad);
        }
        self.done = self.done.saturating_add(1);
        Some(if self.done >= self.needed {
            Turn::Done
        } else {
            Turn::Good
        })
    }
}

/// The goals of one figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Goals {
    now: Option<Project>,
    /// What it reached last, and when.
    reached: Option<(Goal, NaiveDate)>,
}

impl Goals {
    fn begin(&mut self, day: NaiveDate, traits: Traits, rng: &mut XorShift) -> Option<Goal> {
        let rests = |(_, then): (Goal, NaiveDate)| (day - then).num_days() < RESTS_DAYS;
        if self.now.is_some() || self.reached.is_some_and(rests) {
            return None;
        }
        let last = self.reached.map(|(goal, _)| goal);
        let mut open = Goal::ALL.into_iter().filter(|goal| Some(*goal) != last);
        let mut roll = rng.next_f32() * open.clone().map(|goal| goal.suits(traits)).sum::<f32>();
        let goal = open
            .clone()
            .find(|goal| {
                roll -= goal.suits(traits);
                roll < 0.0
            })
            .or_else(|| open.next_back())?;
        #[allow(clippy::cast_possible_truncation)]
        let more = rng.next_index(MORE_TURNS) as u8;
        self.now = Some(Project {
            goal,
            done: 0,
            needed: LEAST_TURNS + more,
            last: (day, 0),
        });
        Some(goal)
    }
}

/// How the games against the user went lately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rivalry {
    /// How often it lost in a row.
    losses: u8,
    lost_on: Option<NaiveDate>,
    asked_on: Option<NaiveDate>,
}

impl Rivalry {
    /// Lost again.
    fn lost(&mut self, day: NaiveDate) {
        self.losses = self.losses.saturating_add(1);
        self.lost_on = Some(day);
    }

    /// Won; `true` if that was overdue.
    fn won(&mut self) -> bool {
        std::mem::take(self).losses >= RANKLES
    }

    fn rankles(&self, day: NaiveDate) -> bool {
        self.losses >= RANKLES
            && self
                .lost_on
                .is_some_and(|then| (day - then).num_days() <= FORGETS_DAYS)
    }

    /// It sleeps on it first.
    fn wants_rematch(&self, day: NaiveDate) -> bool {
        self.rankles(day)
            && self.lost_on.is_some_and(|then| then < day)
            && self
                .asked_on
                .is_none_or(|then| (day - then).num_days() >= ASKS_AGAIN_DAYS)
    }
}

fn with(face: Expression, gesture: Option<Gesture>, line: Option<String>) -> Reaction {
    Reaction {
        face: Some((face, 3000)),
        gesture,
        line,
        ..Reaction::default()
    }
}

impl Companion {
    /// One of the lines about what goes on for days; `None` in a language that
    /// has none.
    pub(super) fn thread_words(&mut self, thread: Thread) -> Option<String> {
        let lines = Words::of(self.language)?.thread(thread);
        lines.get(self.rng.next_index(lines.len().max(1))).cloned()
    }

    fn project(&self) -> Option<&Project> {
        self.state.characters.nature()?.goals.now.as_ref()
    }

    /// Sets itself a new goal, if it has none and feels like it.
    pub(super) fn sets_a_goal(&mut self, now: Now) -> Option<Reaction> {
        if self.speaker.roll() >= STARTS {
            return None;
        }
        let traits = self.traits();
        let goals = &mut self.state.characters.nature_mut()?.goals;
        let goal = goals.begin(now.day, traits, &mut self.rng)?;
        self.dirty = true;
        let line = self.thread_words(goal.threads()[0]);
        Some(with(Expression::Focused, Some(Gesture::Think), line))
    }

    /// It uses a free moment for its goal.
    pub(super) fn practises(&mut self, now: Now) -> Option<Idea> {
        let project = *self.project()?;
        if project.turns_on(now.day) >= TIMES_A_DAY || self.rng.next_f32() >= PRACTISES {
            return None;
        }
        let activity = match project.goal {
            Goal::Handstand => {
                return Some(Idea {
                    action: IdleAction::Gesture(Gesture::Handstand),
                    need: Need::Play,
                });
            }
            Goal::Book => Activity::Read,
            Goal::Fish => Activity::Fish,
        };
        Some(Idea {
            action: IdleAction::Pastime {
                activity,
                seconds: self.pastime_length(activity),
            },
            need: Pastime::of(activity).need,
        })
    }

    /// It read or fished to the end: what it says about its goal, if that is
    /// what it did it for.
    pub(super) fn worked_on_goal(&mut self, now: Now, activity: Activity) -> Option<Reaction> {
        let goal = match activity {
            Activity::Read => Goal::Book,
            Activity::Fish => Goal::Fish,
            _ => return None,
        };
        let went_well = self.rng.next_f32() < GOES_WELL;
        self.worked_on(now, goal, went_well)
    }

    /// A handstand is over: it came down by itself or fell.
    pub fn handstand_over(&mut self, now: Now, went_well: bool) -> Option<Reaction> {
        self.exercised();
        self.worked_on(now, Goal::Handstand, went_well)
    }

    fn worked_on(&mut self, now: Now, goal: Goal, went_well: bool) -> Option<Reaction> {
        let goals = &mut self.state.characters.nature_mut()?.goals;
        let project = goals.now.as_mut().filter(|project| project.goal == goal)?;
        let turn = project.turn(now.day, went_well)?;
        if turn == Turn::Done {
            goals.now = None;
            goals.reached = Some((goal, now.day));
        }
        self.dirty = true;
        let [_, goes_on, stuck, done] = goal.threads();
        match turn {
            Turn::Good if self.speaker.roll() >= TELLS => None,
            Turn::Good => {
                let line = self.thread_words(goes_on)?;
                Some(with(Expression::Happy, None, Some(line)))
            }
            Turn::Bad => {
                let line = self.thread_words(stuck)?;
                Some(with(Expression::Sad, Some(Gesture::Sigh), Some(line)))
            }
            Turn::Done => {
                let line = self.thread_words(done);
                Some(Reaction {
                    stimulus: Some(Stimulus::UserPraised),
                    ..with(Expression::Happy, Some(Gesture::Cheer), line)
                })
            }
        }
    }

    /// The user is up at an hour that is not usual for them: once a night.
    pub fn take_late(&mut self, now: Now) -> Option<Reaction> {
        let is_late = self.is_late(now)
            && self.user_present(now)
            && self.presence.stays_ms(now.ms) >= LATE_AFTER_MS
            && self.state.habits.late_on != Some(now.day);
        if !is_late || self.is_asleep() {
            return None;
        }
        self.state.habits.late_on = Some(now.day);
        self.dirty = true;
        let plain = self.thread_words(Thread::Late)?;
        let line = self.in_character(Moment::StaysUpLate, plain);
        Some(with(Expression::Doubt, Some(Gesture::Yawn), Some(line)))
    }

    fn is_late(&self, now: Now) -> bool {
        LATE.contains(&now.hour()) && !self.state.habits.is_used_to(now.hour())
    }

    /// A whole game against the user is over; `line` is what it would say.
    pub fn match_over(&mut self, now: Now, user_won: bool, line: String) -> String {
        self.dirty = true;
        if user_won {
            self.state.rivalry.lost(now.day);
            return self.has_lost(now, line);
        }
        if !self.state.rivalry.won() {
            return self.has_won(now, line);
        }
        let plain = self.thread_words(Thread::FinallyWon);
        self.has_won(now, String::new());
        self.in_character(Moment::FinallyWon, plain.unwrap_or(line))
    }

    /// It lost too often and asks for a rematch on another day.
    pub fn take_rematch(&mut self, now: Now) -> Option<Reaction> {
        if !self.state.rivalry.wants_rematch(now.day) || !self.user_present(now) {
            return None;
        }
        self.state.rivalry.asked_on = Some(now.day);
        self.state.wishes.wants(now.ms, Wish::Play);
        self.dirty = true;
        let plain = self.thread_words(Thread::Rematch)?;
        let line = self.in_character(Moment::Rematch, plain);
        Some(with(
            Expression::Focused,
            Some(Gesture::HandsOnHips),
            Some(line),
        ))
    }

    /// Its goal, for the language model.
    pub(super) fn goal_note(&self, language: UiLanguage) -> Option<String> {
        let project = self.project()?;
        let (goal, done, needed) = (project.goal.name(language), project.done, project.needed);
        Some(match language {
            UiLanguage::De => format!(
                "Dein eigenes Vorhaben seit ein paar Tagen: {goal} (geschafft: {done} von \
                 {needed} Etappen)."
            ),
            UiLanguage::En => format!(
                "Your own goal for some days now: {goal} (done: {done} of {needed} stages)."
            ),
        })
    }

    /// The user's hours and their games, for the language model.
    pub(super) fn rhythm_note(&self, now: Now, language: UiLanguage) -> Option<String> {
        let mut notes = Vec::new();
        if self.is_late(now) {
            notes.push(
                language
                    .pick(
                        "Um diese Zeit ist der Nutzer sonst nicht am Rechner; es ist spät.",
                        "The user is not usually at the computer at this hour; it is late.",
                    )
                    .to_owned(),
            );
        }
        if let Some(usual) = self.state.habits.usual_arrival() {
            let time = format!("{:02}:{:02}", usual / 60, usual % 60);
            notes.push(match language {
                UiLanguage::De => format!("Meist kommt der Nutzer gegen {time} Uhr."),
                UiLanguage::En => format!("The user usually comes around {time}."),
            });
        }
        if self.state.rivalry.rankles(now.day) {
            let losses = self.state.rivalry.losses;
            notes.push(match language {
                UiLanguage::De => format!(
                    "Du hast {losses}-mal hintereinander gegen den Nutzer verloren und willst \
                     Revanche."
                ),
                UiLanguage::En => {
                    format!("You lost {losses} games in a row to the user and want a rematch.")
                }
            });
        }
        (!notes.is_empty()).then(|| notes.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::CompanionState;
    use crate::companion::needs::Temperament;
    use chrono::Datelike as _;
    use nudgeling_protocol::Language;

    const MIN: i64 = 60_000;

    fn at(day: u32, hour: u16) -> Now {
        let day = NaiveDate::from_ymd_opt(2026, 3, day).expect("date");
        Now {
            ms: i64::from(day.num_days_from_ce()) * 86_400_000 + i64::from(hour) * 60 * MIN,
            day,
            minute: hour * 60,
        }
    }

    fn companion(figure: &str) -> Companion {
        let mut c = Companion::new(
            CompanionState::default(),
            Temperament::Curious,
            7,
            at(1, 12),
        );
        c.is_figure(figure);
        c.set_language(Language::De);
        c
    }

    #[test]
    fn a_goal_takes_days_and_ends_in_joy() {
        let mut c = companion("Snowwhite");
        let begun = (0..50).find_map(|_| c.sets_a_goal(at(1, 12)));
        assert!(begun.expect("a goal").line.is_some());
        assert!((0..50).all(|_| c.sets_a_goal(at(1, 13)).is_none()), "one");
        assert!(c.goal_note(UiLanguage::De).is_some());
        let goal = c.project().expect("a goal").goal;
        let mut stuck = 0;
        let (days, done) = 'done: {
            for day in 1..=28 {
                for turn in 0..5 {
                    assert!(turn < TIMES_A_DAY || c.practises(at(day, 14)).is_none());
                    let Some(reaction) = c.worked_on(at(day, 14), goal, day % 3 != 0) else {
                        continue;
                    };
                    match reaction.gesture {
                        Some(Gesture::Cheer) => break 'done (day, reaction),
                        Some(Gesture::Sigh) => stuck += 1,
                        _ => {}
                    }
                }
            }
            panic!("never done");
        };
        assert!(days >= 3 && stuck > 0, "{days} days, stuck {stuck} times");
        assert!(done.line.is_some());
        assert!(
            (0..50).all(|_| c.sets_a_goal(at(days, 15)).is_none()),
            "rests"
        );
        let next = (0..50).find_map(|_| c.sets_a_goal(at(days + 2, 12)));
        assert!(next.is_some());
        assert_ne!(c.project().expect("another").goal, goal);
    }

    #[test]
    fn the_goal_suits_the_character() {
        let mut traits = Traits::default();
        traits.0[Trait::Cocky as usize] = 1.0;
        traits.0[Trait::Cheeky as usize] = 1.0;
        let day = at(1, 12).day;
        let mut rng = XorShift::new(3);
        let handstands = (0..200)
            .filter(|_| Goals::default().begin(day, traits, &mut rng) == Some(Goal::Handstand))
            .count();
        assert!(handstands > 130, "{handstands}");
    }

    #[test]
    fn lost_too_often_it_wants_a_rematch_on_another_day() {
        let mut c = companion("Snowwhite");
        for _ in 0..3 {
            c.match_over(at(2, 12), true, "lost".to_owned());
        }
        c.user_active(at(2, 13));
        assert!(c.take_rematch(at(2, 13)).is_none(), "sleeps on it");
        c.user_active(at(3, 13));
        assert!(c.take_rematch(at(3, 13)).is_some_and(|r| r.line.is_some()));
        assert_eq!(c.wish(at(3, 13)), Some(Wish::Play));
        assert!(c.take_rematch(at(3, 14)).is_none(), "once");
        let note = c.rhythm_note(at(3, 14), UiLanguage::De);
        assert!(note.is_some_and(|note| note.contains("Revanche")));
        let line = c.match_over(at(3, 14), false, "won".to_owned());
        assert_ne!(line, "won", "at last");
        assert_eq!(c.state.rivalry, Rivalry::default());
    }

    #[test]
    fn it_notices_a_late_night_once_unless_that_is_usual() {
        let mut c = companion("Snowwhite");
        let stays = |c: &mut Companion, day| {
            for minute in 0..=8 {
                let mut now = at(day, 3);
                now.ms += minute * MIN;
                c.user_active(now);
                if let Some(said) = c.take_late(now) {
                    return said.line;
                }
            }
            None
        };
        assert!(stays(&mut c, 2).is_some());
        assert!(stays(&mut c, 2).is_none(), "once a night");
        for day in 3..12 {
            stays(&mut c, day);
        }
        assert!(stays(&mut c, 12).is_none(), "a night owl");
        assert!(c.take_late(at(13, 12)).is_none(), "noon");
    }
}
