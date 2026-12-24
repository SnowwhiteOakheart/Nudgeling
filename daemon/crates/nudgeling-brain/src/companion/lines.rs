//! Fixed lines, spoken without the language model, in every language the
//! figure knows (`lines/*.json`).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use super::Opinion;
use super::needs::Taste;
use super::presence::Greeting;
use super::touch::TouchReaction;
use crate::mood::XorShift;
use nudgeling_protocol::{BoardResult, Descent, HideState, Language};
use serde::Deserialize;

/// Declares [`Topic`] and the list of all.
macro_rules! topics {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// What a line is about.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Topic {
            $($(#[$doc])* $name,)*
        }

        impl Topic {
            /// All of them.
            pub const ALL: &'static [Self] = &[$(Self::$name),*];
        }
    };
}

topics! {
    /// Answers a greeting.
    Hello,
    /// Answers a farewell.
    Bye,
    /// Answers thanks.
    Welcome,
    /// Was praised.
    Praised,
    /// Was scolded.
    Scolded,
    /// How it is: fine.
    FeelHappy,
    /// How it is: calm.
    FeelCalm,
    /// How it is: tired.
    FeelSleepy,
    /// How it is: bored.
    FeelBored,
    /// How it is: in a bad mood.
    FeelGrumpy,
    /// How it is: hungry.
    FeelHungry,
    /// Today's `{day}` and `{month}`.
    Date,
    /// An alarm is set for `{when}`.
    TimerSet,
    /// There are no alarms.
    AlarmsNone,
    /// The `{list}` of alarms.
    AlarmsAre,
    /// All alarms are removed.
    AlarmsGone,
    /// An alarm could not be set.
    AlarmFailed,
    /// A pomodoro starts.
    PomodoroOn,
    /// The pomodoro is stopped.
    PomodoroOff,
    /// Does not do it: tired.
    RefuseTired,
    /// Does not do it: bad mood.
    RefuseGrumpy,
    /// Does not do it: no desire.
    RefuseNoDesire,
    /// Not possible right now.
    Cannot,
    /// What it understands.
    CanDo,
    /// A joke.
    Joke,
    /// Did not understand.
    NotUnderstood,
    /// Asks for the user's hand.
    RpsInvite,
    /// It won a round.
    RpsWon,
    /// The user won a round.
    RpsLost,
    /// Begins to read.
    Read,
    /// Begins to drink tea.
    Tea,
    /// Begins to fish.
    Fish,
    /// Falls asleep.
    Doze,
    /// Stops reading.
    ReadDone,
    /// Finished its tea.
    TeaDone,
    /// Stops fishing.
    FishDone,
    /// Wants to be petted.
    WishPetting,
    /// Wants to talk.
    WishTalk,
    /// Wants to play.
    WishPlay,
    /// Wants to play hide and seek.
    WishHide,
    /// Wants an apple.
    WishApple,
    /// Wants cake.
    WishCake,
    /// Wants a rice ball.
    WishOnigiri,
    /// Wants tea.
    WishTea,
    /// A wish came true.
    WishGranted,
    /// The user watches something.
    SeeVideo,
    /// The user listens to music.
    SeeMusic,
    /// The user writes a program.
    SeeCode,
    /// The user plays a game.
    SeeGame,
    /// The user writes a text.
    SeeWriting,
    /// The user reads mail.
    SeeMail,
    /// The user has typed for long.
    TypingLong,
    /// Strict needs: hungry.
    Hungry,
    /// Strict needs: starving.
    Starving,
    /// Strict needs: got food at last.
    Revived,
    /// Strict needs: neglected.
    Neglected,
    /// Strict needs: alone for `{days}`.
    LeftAlone,
}

/// The lines of one language. `{…}` are places for [`fill`]; of a list one is
/// drawn.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lines {
    /// The bond rose.
    pub level_up: String,
    /// The bond reached the level that brings the blossom.
    pub blossom: String,
    /// The bond reached the level that brings its colors.
    pub colors: String,
    /// Break suggestion.
    pub break_hint: String,
    /// A work phase ended.
    pub pomodoro_break: String,
    /// A break ended.
    pub pomodoro_work: String,
    first: String,
    long_away: String,
    punctual: Vec<String>,
    morning: Vec<String>,
    new_day: String,
    back: Vec<String>,
    blush: Vec<String>,
    melt: Vec<String>,
    startle: Vec<String>,
    annoyed: Vec<String>,
    sulk: Vec<String>,
    woken: Vec<String>,
    nudged: Vec<String>,
    peeking: Vec<String>,
    squeezed: Vec<String>,
    icon_good: Vec<String>,
    icon_fine: Vec<String>,
    icon_trash: Vec<String>,
    icon_was_a_copy: Vec<String>,
    picked_up: Vec<String>,
    counting: Vec<String>,
    found: Vec<String>,
    not_found: Vec<String>,
    user_won: Vec<String>,
    avatar_won: Vec<String>,
    draw: Vec<String>,
    edge_high: Vec<String>,
    edge_low: Vec<String>,
    jump: Vec<String>,
    climb: Vec<String>,
    rope: Vec<String>,
    favorite: Vec<String>,
    fine: Vec<String>,
    again: Vec<String>,
    disliked: Vec<String>,
    dizzy: Vec<String>,
    /// An alarm without a text rings at `{time}`.
    pub clock: String,
    /// A timer without a text is over.
    pub time_is_up: String,
    /// An alarm rings later than `{when}`; it was about `{what}`.
    pub late: String,
    /// `{what}` of an alarm without a text.
    pub your_alarm: String,
    /// No known time.
    pub sometime: String,
    /// With `{time}`.
    pub yesterday: String,
    /// With `{time}`.
    pub today: String,
    /// With `{time}`.
    pub tomorrow: String,
    /// With `{day}`, `{month}` and `{time}`.
    pub on_day: String,
    /// It starts to do what was asked.
    pub will_do: String,
    /// It keeps something in mind.
    pub will_remember: String,
    /// It understood.
    pub all_right: String,
    /// The user has to agree in the speech bubble first.
    pub agree_in_bubble: String,
    /// Hand of rock-paper-scissors.
    pub rock: String,
    /// Hand of rock-paper-scissors.
    pub paper: String,
    /// Hand of rock-paper-scissors.
    pub scissors: String,
    /// It shows its `{hand}`.
    pub shows_hand: String,
    /// Side of a coin.
    pub heads: String,
    /// Side of a coin.
    pub tails: String,
    /// Between two dice.
    pub and: String,
    /// Several `{dice}` and their `{sum}`.
    pub dice_sum: String,
    /// Its number goes up to `{highest}`.
    pub guess_start: String,
    /// A guess beyond `{highest}`.
    pub guess_range: String,
    /// Its number is higher than `{number}`.
    pub guess_higher: String,
    /// Its number is lower than `{number}`.
    pub guess_lower: String,
    /// The user found `{number}`.
    pub guess_right: String,
    /// The user gave up; it was `{number}`.
    pub guess_was: String,
    topics: BTreeMap<Topic, Vec<String>>,
}

/// In the order of [`Language::ALL`].
const FILES: [&str; Language::ALL.len()] = [
    include_str!("lines/de.json"),
    include_str!("lines/en.json"),
    include_str!("lines/fr.json"),
    include_str!("lines/es.json"),
    include_str!("lines/it.json"),
    include_str!("lines/pt.json"),
    include_str!("lines/ru.json"),
    include_str!("lines/zh.json"),
    include_str!("lines/ja.json"),
    include_str!("lines/ko.json"),
];

/// The lines in `language`.
#[must_use]
pub fn of(language: Language) -> &'static Lines {
    // The files are part of the program; a test reads them all.
    static ALL: LazyLock<[Lines; FILES.len()]> =
        LazyLock::new(|| FILES.map(|json| serde_json::from_str(json).unwrap_or_default()));
    &ALL[language as usize]
}

/// Puts values into the places of a line: `("{number}", "7")`.
#[must_use]
pub fn fill(line: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(line.to_owned(), |line, (place, value)| {
        line.replace(place, value)
    })
}

fn pick(rng: &mut XorShift, lines: &[String]) -> String {
    let index = rng.next_index(lines.len());
    lines.get(index).cloned().unwrap_or_default()
}

impl Lines {
    /// One of the lines about `topic`.
    pub(super) fn about(&self, topic: Topic, rng: &mut XorShift) -> String {
        let lines = self.topics.get(&topic);
        lines.map_or_else(String::new, |lines| pick(rng, lines))
    }

    /// Words when a board game or a round ends in a draw.
    pub(super) fn drawn(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.draw)
    }

    /// Words for a greeting on day number `days`.
    pub(super) fn greeting(
        &self,
        greeting: Greeting,
        punctual: bool,
        days: u32,
        rng: &mut XorShift,
    ) -> String {
        let with_days = |line: &str, days: i64| fill(line, &[("{days}", &days.to_string())]);
        match greeting {
            Greeting::First => self.first.clone(),
            Greeting::LongAway { days } => with_days(&self.long_away, days),
            Greeting::Morning | Greeting::NewDay if punctual => pick(rng, &self.punctual),
            Greeting::Morning => pick(rng, &self.morning),
            Greeting::NewDay => with_days(&self.new_day, i64::from(days)),
            Greeting::Back => pick(rng, &self.back),
        }
    }

    /// Words for a touch.
    pub(super) fn touch(&self, reaction: TouchReaction, rng: &mut XorShift) -> String {
        pick(
            rng,
            match reaction {
                TouchReaction::Blush => &self.blush,
                TouchReaction::Melt => &self.melt,
                TouchReaction::Startle => &self.startle,
                TouchReaction::Annoyed => &self.annoyed,
                TouchReaction::Sulk => &self.sulk,
                TouchReaction::Woken => &self.woken,
            },
        )
    }

    /// Words after pushing a window for attention.
    pub(super) fn nudged(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.nudged)
    }

    /// Words while peeking over a window.
    pub(super) fn peeking(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.peeking)
    }

    /// The real icon is still there.
    pub(super) fn icon_was_a_copy(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.icon_was_a_copy)
    }

    /// What it says about the program `name` on the desktop.
    pub(super) fn icon(&self, opinion: Opinion, name: &str, rng: &mut XorShift) -> String {
        let lines = match opinion {
            Opinion::Good => &self.icon_good,
            Opinion::Fine => &self.icon_fine,
            Opinion::Trash => &self.icon_trash,
        };
        fill(&pick(rng, lines), &[("{name}", name)])
    }

    /// Words after making a window narrower.
    pub(super) fn squeezed(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.squeezed)
    }

    /// Words for being lifted.
    pub(super) fn picked_up(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.picked_up)
    }

    /// Words for hide and seek.
    pub(super) fn hiding(&self, state: HideState, rng: &mut XorShift) -> String {
        pick(
            rng,
            match state {
                HideState::Counting => &self.counting,
                HideState::Found => &self.found,
                HideState::NotFound => &self.not_found,
            },
        )
    }

    /// Words at the end of a board game.
    pub(super) fn board(&self, result: BoardResult, rng: &mut XorShift) -> String {
        pick(
            rng,
            match result {
                BoardResult::UserWon => &self.user_won,
                BoardResult::AvatarWon => &self.avatar_won,
                BoardResult::Draw => &self.draw,
            },
        )
    }

    /// What it thinks at the edge of a window.
    pub(super) fn at_the_edge(
        &self,
        descent: Option<Descent>,
        high: bool,
        rng: &mut XorShift,
    ) -> String {
        pick(
            rng,
            match (descent, high) {
                (None, true) => &self.edge_high,
                (None, false) => &self.edge_low,
                (Some(Descent::Jump), _) => &self.jump,
                (Some(Descent::Climb), _) => &self.climb,
                (Some(Descent::Rope), _) => &self.rope,
            },
        )
    }

    /// Words after a snack.
    pub(super) fn eaten(&self, taste: Taste, rng: &mut XorShift) -> String {
        pick(
            rng,
            match taste {
                Taste::Favorite => &self.favorite,
                Taste::Fine => &self.fine,
                Taste::Again => &self.again,
                Taste::Disliked => &self.disliked,
            },
        )
    }

    /// Words after a hard landing.
    pub(super) fn dizzy(&self, rng: &mut XorShift) -> String {
        pick(rng, &self.dizzy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeMap;

    /// Places like `{time}` in a line or all lines of a list.
    fn places(value: &Value) -> Vec<String> {
        let text = value.to_string();
        let mut places: Vec<String> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}'))
            .map(|(name, _)| name.to_owned())
            .collect();
        places.sort();
        places
    }

    #[test]
    fn every_language_has_every_line() {
        let read = |json: &str| -> BTreeMap<String, Value> {
            serde_json::from_str(json).expect("an object")
        };
        let german = read(FILES[0]);
        for (language, json) in Language::ALL.into_iter().zip(FILES) {
            serde_json::from_str::<Lines>(json)
                .unwrap_or_else(|err| panic!("{}: {err}", language.name()));
            for (key, value) in read(json) {
                if key == "topics" {
                    // The languages may differ in how many lines they have.
                    for topic in Topic::ALL {
                        let lines = &of(language).topics[topic];
                        assert!(!lines.is_empty(), "{language:?} {topic:?}");
                        let wanted =
                            places(&Value::from(of(Language::De).topics[topic][0].clone()));
                        for line in lines {
                            assert!(!line.is_empty(), "{language:?} {topic:?}");
                            assert_eq!(places(&Value::from(line.clone())), wanted, "{line}");
                        }
                    }
                    continue;
                }
                let words = match &value {
                    Value::Array(lines) => lines.iter().all(|l| l.as_str() != Some("")),
                    line => line.as_str() != Some(""),
                };
                assert!(words && value != Value::Array(vec![]), "{language:?} {key}");
                assert_eq!(places(&value), places(&german[&key]), "{language:?} {key}");
            }
        }
        assert_eq!(of(Language::En).rock, "rock");
        assert_eq!(of(Language::Ko).scissors, "가위");
    }
}
