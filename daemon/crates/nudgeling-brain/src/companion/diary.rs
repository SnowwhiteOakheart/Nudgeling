//! What makes tomorrow different from today: small talk by day and hour,
//! getting to know the user, the list of tasks, practice and first times.

use jiff::civil::Date;
use nudgeling_protocol::{Activity, Catch, Expression, Gesture, MoodLabel};

use super::bond::Care;
use super::journal::Notes;
use super::lines::{self, Topic, fill};
use super::needs::Temperament;
use super::pastimes::Pastime;
use super::profile::{self, About, Heard};
use super::progress::{Collection, First, Skill};
use super::tasks::Task;
use super::wishes::Wish;
use super::{Companion, Now, Reaction, calendar};
use crate::mood::Stimulus;

/// It waits so long for the answer to its question.
const LISTENS_MS: i64 = 2 * 60_000;
/// Time between two thoughts said aloud, at least and at most.
const THOUGHT_EVERY_MS: (f32, f32) = (18.0 * 60_000.0, 40.0 * 60_000.0);
/// Share of thoughts about something the user told it.
const RECALLS: f32 = 0.2;
/// Share of thoughts about an open task.
const REMINDS: f32 = 0.2;
/// Share of thoughts about a friend that visited it.
const FRIENDS: f32 = 0.12;
/// Share of friendly lines with a short word before them.
const FLAVORED: f32 = 0.3;
/// Shorter pastimes are no practice.
const PRACTICE_SHARE: f32 = 0.5;

fn says(face: Expression, line: String) -> Reaction {
    Reaction {
        face: Some((face, 3500)),
        line: Some(line),
        ..Reaction::default()
    }
}

/// `first second`, without a space where the script has none.
pub(super) fn joined(first: &str, second: &str) -> String {
    let dense = first.ends_with(['。', '！', '？', '…', '、', '，', '～', '：'])
        && !first.ends_with(" …")
        && !first.is_ascii()
        && second.chars().next().is_some_and(|c| c >= '\u{3000}');
    let gap = if dense { "" } else { " " };
    format!("{first}{gap}{second}")
}

impl Companion {
    /// Its mood colors what it says.
    pub fn set_mood(&mut self, mood: MoodLabel) {
        self.mood = mood;
    }

    /// Sometimes puts a short word that fits its mood or character first.
    pub(super) fn flavored(&mut self, line: String) -> String {
        if line.is_empty() || self.speaker.roll() >= FLAVORED {
            return line;
        }
        let mood = match self.mood {
            MoodLabel::Sleepy | MoodLabel::Bored => Topic::FlavorSleepy,
            MoodLabel::Playful => Topic::FlavorPlayful,
            MoodLabel::Cheerful | MoodLabel::Excited => Topic::FlavorHappy,
            // Grumpy it does not chirp.
            MoodLabel::Grumpy => return line,
            MoodLabel::Calm => self.manner(),
        };
        let topic = match self.speaker.roll() {
            r if r < 0.5 => mood,
            r if r < 0.8 || self.state.bond.level() < 2 => self.manner(),
            _ => Topic::FlavorFriend,
        };
        let word = self.words(topic);
        let first = |s: &str| {
            let word = s
                .split(|c: char| !c.is_alphanumeric())
                .find(|w| !w.is_empty());
            word.unwrap_or_default().to_lowercase()
        };
        if word.is_empty() || first(&word) == first(&line) {
            return line;
        }
        joined(&word, &line)
    }

    fn manner(&self) -> Topic {
        match self.temperament() {
            Temperament::Curious => Topic::FlavorCurious,
            Temperament::Lazy => Topic::FlavorSleepy,
            Temperament::Playful => Topic::FlavorPlayful,
            Temperament::Cuddly => Topic::FlavorCuddly,
            Temperament::Shy => Topic::FlavorShy,
        }
    }

    // --- Small talk -------------------------------------------------------------

    /// A birthday, a round number of days together or a holiday, once each.
    pub fn take_occasion(&mut self, now: Now) -> Option<Reaction> {
        if !self.user_present(now) || self.is_asleep() {
            return None;
        }
        let days = self.state.bond.days;
        // Nobody else has to know.
        let birthday = !self.discreet
            && self
                .state
                .profile
                .birthday()
                .is_some_and(|date| calendar::is_birthday(now.day, date));
        let occasions = [
            birthday.then_some(Topic::Birthday),
            calendar::is_anniversary(days).then_some(Topic::Anniversary),
            calendar::holiday(now.day),
        ];
        let (day, celebrated) = self.state.celebrated.unwrap_or((now.day, 0));
        let celebrated = if day == now.day { celebrated } else { 0 };
        let next = (0u8..)
            .zip(occasions)
            .find(|(i, topic)| topic.is_some() && celebrated & (1 << i) == 0);
        let (index, topic) = next?;
        self.state.celebrated = Some((now.day, celebrated | 1 << index));
        self.dirty = true;
        let topic = topic?;
        if topic == Topic::Birthday {
            self.first(now, First::Birthday);
        }
        let line = fill(&self.words(topic), &[("{days}", &days.to_string())]);
        Some(Reaction {
            stimulus: Some(Stimulus::UserPraised),
            gesture: Some(if topic == Topic::Birthday {
                Gesture::Cheer
            } else {
                Gesture::Heart
            }),
            ..says(Expression::Happy, line)
        })
    }

    /// It thinks aloud, comes back to something the user told it, reminds of a
    /// task or asks something, if it is time for that.
    pub fn take_thought(&mut self, now: Now) -> Option<Reaction> {
        if now.ms < self.next_thought_ms || !self.user_present(now) || self.is_asleep() {
            return None;
        }
        let (least, most) = THOUGHT_EVERY_MS;
        #[allow(clippy::cast_possible_truncation)]
        let pause = (least + (most - least) * self.speaker.roll()) as i64;
        self.next_thought_ms = now.ms + pause;
        self.dirty = true;
        if let Some(goal) = self.sets_a_goal(now) {
            return Some(goal);
        }
        if self.discreet {
            // Neither questions nor what it knows about the user.
            return Some(self.muses(now));
        }
        if let Some(question) = self.asks(now) {
            return Some(says(Expression::Happy, question));
        }
        let line = match self.speaker.roll() {
            r if r < RECALLS => self.recalls(),
            r if r < RECALLS + REMINDS => self.reminds(),
            r if r < RECALLS + REMINDS + FRIENDS => self.thinks_of_a_friend(now),
            _ => None,
        };
        Some(match line {
            Some(line) => says(Expression::Relaxed, line),
            None => self.muses(now),
        })
    }

    /// Thinks aloud about the day or nothing in particular.
    fn muses(&mut self, now: Now) -> Reaction {
        let mut topics = calendar::thoughts(now.day, now.minute);
        // There are more thoughts that always fit.
        topics.extend([Topic::MuseAny; 3]);
        let topic = topics[self.rng.next_index(topics.len())];
        let line = self.words(topic);
        says(Expression::Relaxed, self.flavored(line))
    }

    fn recalls(&mut self) -> Option<String> {
        let known: Vec<(Topic, String)> = self
            .state
            .profile
            .iter()
            .filter_map(|(about, text)| Some((about.recall()?, text.to_owned())))
            .collect();
        let (topic, what) = known.get(self.rng.next_index(known.len()))?;
        Some(fill(&self.words(*topic), &[("{what}", what)]))
    }

    fn reminds(&mut self) -> Option<String> {
        let task = self.state.tasks.iter().next()?.text.clone();
        Some(fill(&self.words(Topic::TasksOpen), &[("{task}", &task)]))
    }

    // --- Getting to know the user -------------------------------------------------

    /// One question a day about the user.
    fn asks(&mut self, now: Now) -> Option<String> {
        if self.state.asked_on == Some(now.day) {
            return None;
        }
        let about = self.state.profile.ask()?;
        self.state.asked_on = Some(now.day);
        self.asked = Some((about, now.ms));
        Some(self.words(about.question()))
    }

    /// What it waits for an answer to.
    #[must_use]
    pub fn asked(&self, now: Now) -> Option<About> {
        let (about, at) = self.asked?;
        (now.ms - at < LISTENS_MS).then_some(about)
    }

    /// The user tells it something about themselves, maybe because it asked.
    /// Returns what it learned and what it says.
    pub fn listens(&mut self, now: Now, text: &str) -> Option<(Heard, Reaction)> {
        let heard = profile::listen(text, self.asked(now), self.language)?;
        self.asked = None;
        self.state.profile.hear(&heard);
        self.dirty = true;
        let line = match &heard {
            Heard::Learned(about, text) => {
                if *about == About::Name {
                    self.first(now, First::Name);
                }
                fill(&self.words(Topic::Learned), &[("{answer}", text)])
            }
            Heard::Declined(_) => self.words(Topic::AskDeclined),
        };
        Some((heard, says(Expression::Happy, line)))
    }

    /// Whether it knows the user's name.
    pub fn says_name(&mut self) -> String {
        match self.state.profile.name().map(str::to_owned) {
            Some(name) => fill(&self.words(Topic::KnowName), &[("{name}", &name)]),
            None => self.words(Topic::KnowNothing),
        }
    }

    /// What it knows about the user.
    pub fn says_profile(&mut self) -> String {
        let known: Vec<&str> = self.state.profile.iter().map(|(_, text)| text).collect();
        if known.is_empty() {
            return self.words(Topic::KnowNothing);
        }
        let list = known.join(", ");
        fill(&self.words(Topic::AboutUser), &[("{list}", &list)])
    }

    /// Forgets `about`, or everything it knows about the user and wants to ask.
    pub fn forget_user(&mut self, about: Option<About>) -> bool {
        self.dirty = true;
        self.asked = None;
        if let Some(about) = about {
            return self.state.profile.forget(about);
        }
        let mut forgot = self.state.closing.plan.take().is_some();
        for about in About::ALL {
            forgot |= self.state.profile.forget(about);
        }
        forgot | self.state.open_topics.clear()
    }

    // --- Tasks -------------------------------------------------------------------------

    /// Puts something on the user's list.
    pub fn add_task(&mut self, text: &str) -> String {
        let Some(task) = self.state.tasks.add(text) else {
            return self.words(Topic::TaskUnknown);
        };
        self.dirty = true;
        fill(&self.words(Topic::TaskAdded), &[("{task}", &task.text)])
    }

    /// The user did what `text` says.
    pub fn finish_task_called(&mut self, now: Now, text: &str) -> Reaction {
        let id = self.state.tasks.meant(text).map(|task| task.id);
        id.and_then(|id| self.finish_task(now, id))
            .unwrap_or_else(|| {
                let line = self.words(Topic::TaskUnknown);
                says(Expression::Surprised, line)
            })
    }

    /// The user ticked off a task.
    pub fn finish_task(&mut self, now: Now, id: u32) -> Option<Reaction> {
        let task: Task = self.state.tasks.remove(id)?;
        self.care(now, Care::Talk);
        self.first(now, First::Task);
        let line = fill(&self.words(Topic::TaskDone), &[("{task}", &task.text)]);
        Some(Reaction {
            stimulus: Some(Stimulus::TaskSucceeded),
            gesture: Some(Gesture::Cheer),
            ..says(Expression::Happy, line)
        })
    }

    /// Takes a task off the list without a word; `false` if there is none.
    pub fn drop_task(&mut self, id: u32) -> bool {
        let removed = self.state.tasks.remove(id).is_some();
        self.dirty |= removed;
        removed
    }

    /// Reads the list out.
    pub fn says_tasks(&mut self) -> String {
        let list: Vec<&str> = self.state.tasks.iter().map(|t| t.text.as_str()).collect();
        if list.is_empty() {
            return self.words(Topic::TasksNone);
        }
        let list = list.join(", ");
        fill(&self.words(Topic::TasksAre), &[("{list}", &list)])
    }

    // --- Practice and first times ---------------------------------------------------------

    /// Notes a first time in the album.
    pub fn first(&mut self, now: Now, first: First) {
        if self.state.album.note(first, now.day) {
            self.new_firsts.push(first);
        } else {
            self.wants_picture(first, now.day);
        }
        self.state.journal.note(first, now.day);
        self.dirty = true;
    }

    /// What happened for the first time since the last call.
    pub fn take_new_firsts(&mut self) -> Vec<First> {
        std::mem::take(&mut self.new_firsts)
    }

    /// The day it should write into its diary about now, if any. `quiet_from`:
    /// minute at which its quiet hours begin.
    pub fn journal_due(&mut self, now: Now, quiet_from: u16) -> Option<Notes> {
        if self.waits_for_evening(now) {
            return None;
        }
        let state = &mut self.state;
        let told = state.evening.told.as_ref().map(|(day, _)| *day);
        state
            .journal
            .due(now.day, now.minute, quiet_from, &state.album, told)
    }

    /// Writes a page into its diary.
    pub fn write_page(&mut self, day: Date, text: &str) {
        self.state.journal.write(day, text);
        self.state.evening.told.take_if(|(then, _)| *then <= day);
        self.dirty = true;
    }

    /// The days with a page.
    #[must_use]
    pub fn pages_of_days(&self) -> std::collections::BTreeSet<Date> {
        self.state.journal.pages().map(|page| page.day).collect()
    }

    /// Removes a page of its diary; `false` if there is none.
    pub fn tear_out(&mut self, day: Date) -> bool {
        let was_there = self.state.journal.tear_out(day);
        self.dirty |= self.state.friends.forget_day(day) || was_there;
        was_there
    }

    /// Practised something; it tells about a new level later.
    pub fn practised(&mut self, skill: Skill) {
        self.dirty = true;
        if let Some(level) = self.state.skills.practise(skill) {
            self.skill_up = Some((skill, level));
        }
    }

    /// Its pride about a new level, once.
    pub fn take_skill_up(&mut self) -> Option<Reaction> {
        let (skill, level) = self.skill_up.take()?;
        let name = &lines::of(self.language).skills[skill as usize];
        let line = fill(
            &self.words(Topic::SkillUp),
            &[("{skill}", name), ("{level}", &level.to_string())],
        );
        Some(Reaction {
            stimulus: Some(Stimulus::UserPraised),
            gesture: Some(Gesture::Cheer),
            ..says(Expression::Happy, line)
        })
    }

    /// Something is at the hook while it fishes. It counts once it is done.
    pub fn hooks(&mut self) -> Catch {
        let level = self.state.skills.level(Skill::Fishing);
        let kind = Collection::bites(level, &mut self.rng);
        self.hooked = Some(kind);
        Catch::ALL.get(kind).copied().unwrap_or(Catch::Boot)
    }

    /// "ein alter Stiefel".
    #[must_use]
    pub fn name_of_catch(&self, catch: Catch) -> Option<String> {
        let kind = Catch::ALL.iter().position(|c| *c == catch)?;
        lines::of(self.language).catches.get(kind).cloned()
    }

    /// It did `activity` for this share of the planned time. Returns what it
    /// says about it if it went on to the end.
    pub fn pastime_done(&mut self, now: Now, activity: Activity, share: f32) -> Option<Reaction> {
        self.pastime_over(activity, share);
        let hooked = self.hooked.take();
        if share < PRACTICE_SHARE {
            return None;
        }
        let line = match activity {
            Activity::Fish => {
                self.practised(Skill::Fishing);
                self.first(now, First::Caught);
                let level = self.state.skills.level(Skill::Fishing);
                let kind = hooked.unwrap_or_else(|| Collection::bites(level, &mut self.rng));
                let is_new = self.state.catches.add(kind);
                let name = lines::of(self.language).catches.get(kind)?;
                let topic = if is_new {
                    Topic::CatchNew
                } else {
                    Topic::CatchAgain
                };
                fill(&self.words(topic), &[("{catch}", name)])
            }
            _ => {
                if activity == Activity::Read {
                    self.practised(Skill::Reading);
                }
                self.words(Pastime::of(activity).ends)
            }
        };
        if share < 1.0 {
            return None;
        }
        self.worked_on_goal(now, activity)
            .or_else(|| Some(says(Expression::Happy, line)))
    }

    /// It danced, `to_music` or just so.
    pub fn danced(&mut self, now: Now, to_music: bool) {
        self.practised(Skill::Dancing);
        if to_music {
            self.first(now, First::Danced);
        }
    }

    /// It got down from a window by itself.
    pub fn climbed(&mut self, now: Now) {
        self.practised(Skill::Climbing);
        self.first(now, First::Climbed);
    }

    /// It stands on its hands.
    pub fn upside_down(&mut self, now: Now) {
        self.first(now, First::Handstand);
    }

    /// It tried a handstand, a somersault or the like.
    pub fn exercised(&mut self) {
        self.practised(Skill::Acrobatics);
    }

    /// The user threw the ball: it caught or missed it.
    pub fn ball(&mut self, now: Now, caught: bool) -> Option<Reaction> {
        /// It does not comment on every throw.
        const TALKS: f32 = 0.4;
        self.user_active(now);
        self.played_together(now, Wish::Play);
        self.first(now, First::Ball);
        self.practised(Skill::Ball);
        let (face, gesture, topic) = if caught {
            (Expression::Happy, Some(Gesture::Cheer), Topic::BallCaught)
        } else {
            (Expression::Surprised, None, Topic::BallMissed)
        };
        let talks = self.speaker.roll() < TALKS;
        Some(Reaction {
            stimulus: Some(Stimulus::Petted),
            gesture,
            line: talks.then(|| self.words(topic)),
            face: Some((face, 2000)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::CompanionState;
    use super::*;
    use crate::dates::moment;
    use jiff::{ToSpan as _, ZonedDateTime};
    use std::collections::BTreeSet;

    fn time(month: u32, day: u32, hour: u32) -> ZonedDateTime {
        moment(month, day, hour, 0)
    }

    fn companion(at: Now) -> Companion {
        let mut c = Companion::new(CompanionState::default(), Temperament::Curious, 7, at);
        c.user_active(at);
        c
    }

    #[test]
    fn celebrates_once() {
        let now = Now::at(&time(12, 24, 14));
        let mut c = companion(now);
        c.state
            .profile
            .hear(&Heard::Learned(About::Birthday, "24.12.".into()));
        c.state.bond.days = 100;
        let lines: BTreeSet<_> = (0..3).filter_map(|_| c.take_occasion(now)?.line).collect();
        assert_eq!(lines.len(), 3, "birthday, 100 days, Christmas: {lines:?}");
        assert!(lines.iter().any(|l| l.contains("100")), "{lines:?}");
        assert_eq!(c.take_occasion(now), None);
        assert!(c.state.album.day(First::Birthday).is_some());
    }

    #[test]
    fn asks_once_a_day_and_remembers() {
        let start = time(3, 2, 14);
        let mut c = companion(Now::at(&start));
        let mut asked = 0;
        let mut thoughts = 0;
        for minute in 0..8 * 60 {
            let now = Now::at(&(&start + minute.minutes()));
            c.user_active(now);
            thoughts += usize::from(c.take_thought(now).is_some());
            if c.asked(now) == Some(About::Name) && asked == 0 {
                asked += 1;
                let (heard, _) = c.listens(now, "Kim").expect("an answer");
                assert_eq!(heard, Heard::Learned(About::Name, "Kim".into()));
            }
            assert_eq!(c.asked(now), None, "one question a day");
        }
        assert_eq!(asked, 1);
        assert!((10..30).contains(&thoughts), "{thoughts}");
        assert!(c.says_name().contains("Kim") && c.says_profile().contains("Kim"));
        assert!(c.forget_user(None) && !c.forget_user(None));
        assert!(!c.says_name().contains("Kim"));
    }

    #[test]
    fn keeps_the_list_of_tasks() {
        let now = Now::at(&time(3, 2, 14));
        let mut c = companion(now);
        assert!(c.add_task("Müll rausbringen").contains("Müll"));
        assert!(c.says_tasks().contains("Müll"));
        assert_eq!(c.finish_task_called(now, "Katze füttern").gesture, None);
        assert!(c.finish_task_called(now, "müll").gesture.is_some());
        assert!(!c.says_tasks().contains("Müll"));
    }

    #[test]
    fn practice_shows() {
        let now = Now::at(&time(3, 2, 14));
        let mut c = companion(now);
        assert_eq!(c.pastime_done(now, Activity::Fish, 0.1), None);
        assert_eq!(c.take_skill_up(), None);
        for _ in 0..4 {
            assert!(c.pastime_done(now, Activity::Fish, 1.0).is_some());
        }
        let line = c.take_skill_up().and_then(|r| r.line).expect("level 1");
        assert!(line.contains('1'), "{line}");
        assert!(c.state.album.day(First::Caught).is_some());
    }

    #[test]
    fn joins_words_as_the_script_wants() {
        assert_eq!(joined("Hihi!", "Hallo"), "Hihi! Hallo");
        assert_eq!(joined("嘻嘻！", "你好"), "嘻嘻！你好");
    }
}
