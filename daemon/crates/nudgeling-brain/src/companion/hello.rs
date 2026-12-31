//! What it says when the user comes or it starts: a greeting that fits the
//! hour, then the weather or the season, then something from the days before.

use jiff::civil::Date;
use nudgeling_protocol::{Expression, Gesture};

use super::character::words::Moment;
use super::diary::joined;
use super::lines::{self, Topic, fill};
use super::presence::Greeting;
use super::progress::First;
use super::routine::DayAhead;
use super::{Companion, Now, Reaction};
use crate::mood::Stimulus;

/// A greeting that could not be shown for this long is dropped.
const VALID_MS: i64 = 10 * 60_000;
/// Share of greetings with the name of the user.
const BY_NAME: f32 = 0.4;
/// Share of greetings on a new day that count the days together.
const COUNTS_DAYS: f32 = 0.25;
/// Share of greetings with a word about the season, if it does not know the
/// weather ...
const SEASON: f32 = 0.6;
/// ... or if that is nothing special.
const SEASON_ANYWAY: f32 = 0.3;
/// Share of memories from last week, if there are some of yesterday too.
const LAST_WEEK: f32 = 0.25;

/// What a greeting that is due can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wants {
    /// How the weather is.
    pub weather: bool,
    /// What they did on the days before.
    pub past: bool,
    /// It is the first greeting of the day: the look at what is ahead fits.
    pub day: bool,
}

/// What it knows for a greeting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct News {
    /// One of the `Greet…` topics about the weather.
    pub weather: Option<Topic>,
    /// A sentence about what they talked about; without it something from its
    /// diary takes the place.
    pub past: Option<String>,
    /// If the user wants to hear what is ahead.
    pub day: Option<DayAhead>,
    /// It may ask about something that was open. Not where nobody hears it.
    pub asks_back: bool,
}

/// How long ago something was, as an index into [`lines::Lines::when`]; `None`
/// if it is no news or too old.
#[must_use]
pub fn how_long_ago(day: Date, today: Date) -> Option<usize> {
    match crate::dates::days_since(today, day) {
        1 => Some(0),
        2..=6 => Some(1),
        7..=13 => Some(2),
        _ => None,
    }
}

const fn season(month: i8) -> Topic {
    match month {
        12 | 1 | 2 => Topic::GreetWinter,
        3..=5 => Topic::GreetSpring,
        6..=8 => Topic::GreetSummer,
        _ => Topic::GreetAutumn,
    }
}

/// What it says about something they did.
pub(super) const fn memory_of(what: First) -> Option<Topic> {
    Some(match what {
        First::Talked => Topic::PastTalked,
        First::Ball => Topic::PastBall,
        First::Hid => Topic::PastHid,
        First::Played => Topic::PastPlayed,
        First::Danced => Topic::PastDanced,
        First::Worked => Topic::PastWorked,
        First::Task => Topic::PastTask,
        First::Caught => Topic::PastCaught,
        First::Visit => Topic::PastVisit,
        First::Fed => Topic::PastFed,
        First::Petted => Topic::PastPetted,
        _ => return None,
    })
}

impl Companion {
    /// Whether a greeting is due, and what it could use.
    #[must_use]
    pub fn greeting_due(&self, now: Now) -> Option<Wants> {
        let (at, greeting, _) = self.greeting?;
        if now.ms - at > VALID_MS {
            return None;
        }
        Some(match greeting {
            Greeting::LongAway { .. } if self.strict => Wants::default(),
            Greeting::LongAway { .. } | Greeting::Morning | Greeting::NewDay => Wants {
                weather: true,
                past: !self.discreet,
                day: !self.discreet,
            },
            Greeting::Later => Wants {
                weather: true,
                past: false,
                day: false,
            },
            Greeting::First | Greeting::Back | Greeting::Again => Wants::default(),
        })
    }

    /// The greeting that is due, once.
    pub fn take_greeting(&mut self, now: Now, news: &News) -> Option<Reaction> {
        let wants = self.greeting_due(now);
        let (_, greeting, punctual) = self.greeting.take()?;
        let wants = wants?;
        if let (true, Greeting::LongAway { days }) = (self.strict, greeting) {
            let line = self.words(Topic::LeftAlone);
            return Some(Reaction {
                stimulus: Some(Stimulus::UserGreeted),
                face: Some((Expression::Sad, 4000)),
                gesture: Some(Gesture::Sigh),
                line: Some(fill(&line, &[("{days}", &days.to_string())])),
            });
        }
        let mut line = self.hello(now, greeting, punctual);
        let weather = wants.weather.then(|| self.outside(now, news.weather));
        let mut day = news.day.clone().filter(|_| wants.day);
        if let Some(day) = &mut day {
            day.yesterday.take_if(|title| self.knows_about(title));
        }
        // One question about the days before is enough.
        let yesterday = day.as_ref().and_then(|day| day.yesterday.as_deref());
        let past = if let Some(title) = yesterday {
            self.asks_about_appointment(now, title);
            self.looked_back(now);
            None
        } else if wants.past {
            Some(self.looks_back(now, news))
        } else {
            None
        };
        let day = day.map(|day| Some(self.looks_ahead(&day)));
        let plan = wants.day.then(|| self.says_plan(now.day));
        for more in [weather, past, day, plan].into_iter().flatten().flatten() {
            line = joined(&line, &more);
        }
        Some(Reaction {
            stimulus: Some(Stimulus::UserGreeted),
            face: Some((Expression::Happy, 2500)),
            gesture: Some(if greeting == Greeting::Morning {
                Gesture::Stretch
            } else {
                Gesture::Wave
            }),
            line: Some(line),
        })
    }

    /// Asks about something that was open, or picks up what they talked about or
    /// did.
    fn looks_back(&mut self, now: Now, news: &News) -> Option<String> {
        let asks = news.asks_back.then(|| self.asks_about_topic(now)).flatten();
        let asked_before = |past: &str| past.contains(['?', '？']) && self.knows_about(past);
        let line = asks
            .or_else(|| news.past.clone().filter(|past| !asked_before(past)))
            .or_else(|| self.anniversary(now.day))
            .or_else(|| self.remembers(now));
        if line.is_some() {
            self.looked_back(now);
        }
        line
    }

    /// The first words.
    fn hello(&mut self, now: Now, greeting: Greeting, punctual: bool) -> String {
        // By name now and then; a long absence deserves its own words.
        let has_own_words = matches!(greeting, Greeting::LongAway { .. } | Greeting::Again);
        let name = self.state.profile.name().map(str::to_owned);
        if let Some(name) = name.filter(|_| !has_own_words && self.speaker.roll() < BY_NAME) {
            return fill(&self.words(Topic::HelloName), &[("{name}", &name)]);
        }
        let counts = greeting == Greeting::NewDay && self.speaker.roll() < COUNTS_DAYS;
        let is_morning = (5..11).contains(&now.hour());
        match greeting {
            Greeting::Again => self.words(Topic::GreetAgain),
            Greeting::NewDay | Greeting::Later if !counts && !punctual && !is_morning => self
                .words(match now.hour() {
                    11..=16 => Topic::GreetDay,
                    17..=21 => Topic::GreetEvening,
                    _ => Topic::GreetNight,
                }),
            _ => {
                let days = self.state.bond.days;
                let line = self
                    .lines()
                    .greeting(greeting, punctual, days, &mut self.speaker);
                let Greeting::LongAway { days } = greeting else {
                    return line;
                };
                let line = self.in_character(Moment::LongAway, line);
                fill(&line, &[("{days}", &days.to_string())])
            }
        }
    }

    /// What they did today, at most `most` sentences.
    pub(super) fn did_today(&mut self, now: Now, most: usize) -> Vec<String> {
        let mut topics: Vec<Topic> = Vec::new();
        let journal = &self.state.journal;
        for topic in journal.of_day_by_worth(now.day).filter_map(memory_of) {
            // Tasks and pomodoros are counted instead.
            if !matches!(topic, Topic::PastTask | Topic::PastWorked) && !topics.contains(&topic) {
                topics.push(topic);
            }
        }
        topics.truncate(most);
        let when = &lines::of(self.language).when_today;
        topics
            .into_iter()
            .map(|topic| fill(&self.words(topic), &[("{when}", when)]))
            .collect()
    }

    /// A word about the weather or the season.
    fn outside(&mut self, now: Now, weather: Option<Topic>) -> Option<String> {
        let season = season(now.day.month());
        let topic = match weather {
            Some(plain @ (Topic::GreetSun | Topic::GreetClouds)) => {
                if self.speaker.roll() < SEASON_ANYWAY {
                    season
                } else {
                    plain
                }
            }
            Some(weather) => weather,
            None if self.speaker.roll() < SEASON => season,
            None => return None,
        };
        Some(self.words(topic)).filter(|line| !line.is_empty())
    }

    /// Something they did yesterday or last week.
    fn remembers(&mut self, now: Now) -> Option<String> {
        let memories: Vec<(usize, Topic)> = self
            .state
            .journal
            .past(now.day)
            .filter_map(|(day, what)| Some((how_long_ago(day, now.day)?, memory_of(what)?)))
            .collect();
        let latest = memories.iter().map(|(when, _)| *when).min()?;
        let is_older = |(when, _): &(usize, Topic)| *when == 2;
        let when = if memories.iter().any(is_older) && self.speaker.roll() < LAST_WEEK {
            2
        } else {
            latest
        };
        // What is worth most comes first.
        let mut topics: Vec<Topic> = Vec::new();
        for (_, topic) in memories.iter().filter(|(w, _)| *w == when) {
            if !topics.contains(topic) {
                topics.push(*topic);
            }
        }
        topics.truncate(3);
        let topic = *topics.get(self.rng.next_index(topics.len()))?;
        let when = lines::of(self.language).when.get(when)?;
        Some(fill(&self.words(topic), &[("{when}", when)]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::CompanionState;
    use super::super::needs::Temperament;
    use super::*;
    use crate::dates::moment;
    use jiff::{ToSpan as _, ZonedDateTime};
    use nudgeling_protocol::Language;

    fn time(day: u32, hour: u32) -> ZonedDateTime {
        moment(3, day, hour, 0)
    }

    /// Starts with `state` at `at` and greets the user.
    fn start(
        state: CompanionState,
        seed: u64,
        at: ZonedDateTime,
        news: &News,
    ) -> (String, CompanionState) {
        let now = Now::at(&at);
        let mut c = Companion::new(state, Temperament::Curious, seed, now);
        c.user_active(now);
        let line = c.take_greeting(now, news).and_then(|r| r.line);
        (line.expect("a greeting"), c.state().clone())
    }

    fn is_one_of(line: &str, topic: Topic) -> bool {
        let all = lines::of(Language::De).all_about(topic);
        all.iter().any(|l| line.contains(l.as_str()))
    }

    /// They met on the first and played ball then.
    fn acquainted() -> CompanionState {
        let now = Now::at(&time(1, 14));
        let mut c = Companion::new(CompanionState::default(), Temperament::Curious, 7, now);
        c.user_active(now);
        c.first(now, First::Ball);
        c.state().clone()
    }

    #[test]
    fn every_start_is_greeted_and_fits_the_hour() {
        let nothing = News::default();
        let (first, state) = start(CompanionState::default(), 7, time(1, 9), &nothing);
        assert_eq!(first, lines::of(Language::De).first_words());
        let soon = time(1, 9) + 3.minutes();
        let (again, _) = start(state.clone(), 7, soon, &nothing);
        assert!(is_one_of(&again, Topic::GreetAgain), "{again}");
        for (hour, topic) in [
            (14, Topic::GreetDay),
            (19, Topic::GreetEvening),
            (23, Topic::GreetNight),
        ] {
            let (line, _) = start(state.clone(), 7, time(1, hour), &nothing);
            assert!(is_one_of(&line, topic), "{hour}: {line}");
            assert!(!line.contains("Gestern"), "{line}");
        }
    }

    #[test]
    fn knows_the_weather_and_what_they_did() {
        let news = News {
            weather: Some(Topic::GreetRain),
            ..News::default()
        };
        let state = acquainted();
        let (line, _) = start(state.clone(), 3, time(2, 9), &news);
        assert!(is_one_of(&line, Topic::GreetRain), "{line}");
        assert!(line.contains("Gestern haben wir Ball gespielt."), "{line}");
        let (line, _) = start(state.clone(), 3, time(4, 9), &News::default());
        assert!(line.contains("Vor ein paar Tagen haben wir Ball"), "{line}");
        let (line, _) = start(state.clone(), 3, time(9, 9), &News::default());
        assert!(line.contains("Letzte Woche haben wir Ball"), "{line}");
        let (line, _) = start(state.clone(), 3, time(20, 9), &News::default());
        assert!(!line.contains("Ball"), "too long ago: {line}");
        let news = News {
            past: Some("Wie lief gestern die Prüfung?".into()),
            ..news
        };
        let (line, _) = start(state, 3, time(2, 9), &news);
        assert!(line.ends_with("Wie lief gestern die Prüfung?"), "{line}");
        assert!(!line.contains("Ball"), "{line}");
    }

    #[test]
    fn looks_at_the_day_in_the_same_breath_and_only_once_a_day() {
        let ahead = |appointments: &[&str], yesterday: Option<&str>| News {
            day: Some(DayAhead {
                appointments: appointments.iter().map(|&a| a.to_owned()).collect(),
                yesterday: yesterday.map(str::to_owned),
            }),
            ..News::default()
        };
        let mut state = acquainted();
        state.tasks.add("Müll rausbringen");
        let news = ahead(&["heute um 14:00 (Zahnarzt)"], Some("Kino"));
        let (line, state) = start(state, 3, time(2, 9), &news);
        for part in ["14:00 (Zahnarzt)", "Müll rausbringen", "gestern", "Kino"] {
            assert!(line.contains(part), "{part}: {line}");
        }
        assert!(!line.contains("Ball"), "one look back is enough: {line}");
        // Later on the same day it is only a greeting.
        let (line, _) = start(state.clone(), 3, time(2, 14), &news);
        assert!(!line.contains("Zahnarzt"), "{line}");
        let (line, _) = start(state, 3, time(3, 9), &ahead(&[], None));
        assert!(is_one_of(&line, Topic::DayFree), "{line}");
    }

    #[test]
    fn a_removed_page_is_not_mentioned() {
        let now = Now::at(&time(1, 21));
        let mut c = Companion::new(acquainted(), Temperament::Curious, 7, now);
        c.write_page(now.day, "Wir haben Ball gespielt.");
        assert!(c.tear_out(now.day));
        let state = c.state().clone();
        let (line, _) = start(state, 3, time(2, 9), &News::default());
        assert!(!line.contains("Gestern"), "{line}");
    }
}
