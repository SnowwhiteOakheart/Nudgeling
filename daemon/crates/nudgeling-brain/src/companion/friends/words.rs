//! What two figures say to each other during a visit, in every language the
//! figure knows (`lines/visits/*.json`). Lines that belong together stand
//! together: what the visitor says and the answer.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use nudgeling_protocol::Language;
use serde::Deserialize;

use super::Deed;
use crate::companion::lines::{self, Topic};

/// When a pair of lines fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fits {
    /// Always.
    Any,
    /// In the morning.
    Morning,
    /// In the evening.
    Evening,
    /// At night.
    Night,
    /// December to February.
    Winter,
    /// March to May.
    Spring,
    /// June to August.
    Summer,
    /// September to November.
    Autumn,
    /// The sun shines.
    Sun,
    /// It rains.
    Rain,
    /// It snows.
    Snow,
    /// There is a thunderstorm.
    Storm,
    /// The user's birthday.
    Birthday,
    /// New Year's Eve and New Year's Day.
    NewYear,
    /// Christmas.
    Christmas,
    /// Halloween.
    Halloween,
    /// The visitor is shy.
    Shy,
    /// The visitor brags.
    Boastful,
    /// The visitor always wants to dance.
    Dancer,
    /// The visitor asks a lot.
    Curious,
    /// The visitor plays pranks.
    Joker,
    /// The visitor daydreams.
    Dreamy,
    /// They tell each other a story, or of a film or a book.
    Story,
    /// They watch a film together.
    Tv,
}

/// A single line and what it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Say {
    /// The visitor is there for the first time and is called `{name}`.
    FirstTime,
    /// The visitor is back.
    Again,
    /// The same between good friends.
    Close,
    /// The same after a long time.
    LongGone,
    /// The visitor won `{game}` the last time.
    LastWon,
    /// The visitor lost `{game}` the last time.
    LastLost,
    /// The other one agrees to something.
    Accepts,
    /// Asks for a dance to the music.
    DanceAsk,
    /// The same without music.
    DanceAnyway,
    /// After the dance.
    DanceDone,
    /// Has thought of a number up to `{highest}`; there are `{tries}`.
    GuessAsk,
    /// Is it `{number}`?
    /// A whole sentence: alone, voices read numbers in another language.
    GuessTry,
    /// Rock-paper-scissors?
    HandsAsk,
    /// Who stays on its hands for longer?
    HandstandAsk,
    /// Won.
    Winner,
    /// Lost and sulks a little.
    Loser,
    /// Nobody won.
    Draw,
    /// Offers tea.
    TeaAsk,
    /// Invites the visitor to fish.
    FishAsk,
    /// Shows the visitor its favourite spot.
    SpotShow,
    /// The visitor likes it there.
    SpotLike,
    /// The visitor asks how the day was.
    HowWasDay,
    /// The visitor listens.
    Interested,
    /// The visitor hides: where is it?
    WhereAreYou,
    /// Here!
    FoundMe,
    /// Whispers because the pointer comes.
    Whisper,
    /// Giggles.
    Giggle,
    /// The visitor brought `{what}`.
    PresentBring,
    /// Thanks for a present.
    PresentThanks,
    /// Gives `{what}` in return for the last present.
    PresentBack,
    /// Says goodbye after a very short visit.
    ByeShort,
    /// Somebody rings at the door.
    Rings,
    /// The user asked the visitor in.
    LetsIn,
    /// The user wants no visit today.
    NotToday,
    /// Goes to open the door without asking the user.
    OpensDoor,
    /// Lets nobody in because it is in a bad mood.
    ShutsCross,
    /// Lets nobody in because it is shy or tired.
    ShutsQuiet,
    /// Wants to play `{game}` on a board.
    BoardAsk,
    /// Its own move was nothing special. These and the next ones are also said
    /// in a game with the user.
    OwnPlain,
    /// It wins with the next move.
    OwnThreatens,
    /// The same in two places.
    OwnTraps,
    /// It kept the other one from winning.
    OwnBlocks,
    /// The other one made a move that was nothing special.
    TheirPlain,
    /// The other one wins with the next move.
    TheirThreatens,
    /// The same in two places.
    TheirTraps,
    /// The other one kept it from winning.
    TheirBlocks,
    /// The other one did not see that it can win now.
    TheirOverlooks,
    /// Wants to throw a ball.
    BallAsk,
    /// Caught it.
    BallCaught,
    /// Did not catch it.
    BallMissed,
    /// Enough of that.
    BallDone,
    /// Who can do more push-ups?
    PushUpsAsk,
    /// Cannot do any more.
    GivesUp,
    /// Shows a trick.
    TrickAsk,
    /// Now the other one.
    TrickTurn,
    /// Likes the trick.
    TrickLike,
    /// Acts something out.
    ActAsk,
    /// Is it `{what}`?
    ActGuess,
    /// No.
    ActWrong,
    /// Yes.
    ActRight,
    /// Wants to tell something.
    StoryAsk,
    /// Shall they read?
    ReadAsk,
    /// Shall they watch a film?
    TvAsk,
    /// Has an idea for a prank on the user.
    PrankIdea,
    /// Agrees to it.
    PrankAgrees,
    /// They did it.
    PrankDone,
    /// Wants to play `{game}` with cards on the sofa.
    CardsAsk,
    /// The user joins in.
    CardsJoined,
    /// The user does not.
    CardsAlone,
    /// Deals the user another card in blackjack.
    DealsOneMore,
    /// The user has enough in blackjack: now it is its turn.
    TakesOver,
    /// It has a single card left. These and the next ones are also said in a
    /// game with the user.
    OwnLastCard,
    /// The same in the game that is called like that: there it has to call it.
    CallsLastCard,
    /// Somebody else has.
    TheirLastCard,
    /// Its card makes somebody draw.
    OwnMakesDraw,
    /// It has to draw several cards.
    OwnDraws,
    /// Somebody else has to.
    TheirDraws,
    /// Its card makes somebody miss a turn.
    OwnSkips,
    /// It has more than 21.
    OwnBust,
    /// Somebody else has.
    TheirBust,
    /// It has 21.
    OwnTwentyOne,
    /// Somebody else has.
    TheirTwentyOne,
    /// Misses `{name}`.
    Misses,
}

/// What it tells about its own day. Nothing here is about the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    /// It climbed down from a window.
    Climbed,
    /// It went fishing; its best catch so far is `{what}`.
    Caught,
    /// It danced.
    Danced,
    /// It dressed up.
    Dressed,
    /// It played ball.
    Ball,
    /// It played hide and seek.
    Hid,
    /// It ate something.
    Fed,
    /// It practises `{what}`.
    Skill,
    /// The sun shines.
    Sun,
    /// It rains.
    Rain,
    /// It snows.
    Snow,
    /// There is a thunderstorm.
    Storm,
    /// `{name}` was there lately.
    Friend,
    /// Nothing special.
    Nothing,
}

/// What is said about something the two did.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AboutDeed {
    /// The visitor, when it goes.
    pub bye: String,
    /// The figure later, about `{name}`.
    pub recall: String,
}

/// A story of the visitor's that goes on from one visit to the next.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tale {
    /// What it is called.
    pub title: String,
    /// What the visitor tells at each visit, and the answer. At the end it
    /// brings something precious.
    pub chapters: Vec<(String, String)>,
}

/// Everything of one language.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    pairs: BTreeMap<Fits, Vec<(String, String)>>,
    lines: BTreeMap<Say, Vec<String>>,
    tells: BTreeMap<Tell, String>,
    deeds: BTreeMap<Deed, AboutDeed>,
    /// Small presents.
    pub presents: Vec<String>,
    /// Names of what can be won.
    games: BTreeMap<Deed, String>,
    /// Stories that go on, in the order of [`super::ENDINGS`].
    pub stories: Vec<Tale>,
}

impl Words {
    /// Those of `language`.
    #[must_use]
    pub fn of(language: Language) -> &'static Self {
        // The files are part of the program; a test reads them all.
        static ALL: LazyLock<[Words; FILES.len()]> =
            LazyLock::new(|| FILES.map(|json| serde_json::from_str(json).unwrap_or_default()));
        &ALL[language as usize]
    }

    /// Pairs that fit `when`, each what the visitor says and the answer.
    pub(super) fn pairs(&self, when: Fits) -> impl Iterator<Item = &(String, String)> {
        self.pairs.get(&when).into_iter().flatten()
    }

    /// The lines for `what`.
    #[must_use]
    pub fn lines(&self, what: Say) -> &[String] {
        self.lines.get(&what).map_or(&[], Vec::as_slice)
    }

    pub(super) fn tell(&self, what: Tell) -> &str {
        self.tells.get(&what).map_or("", String::as_str)
    }

    pub(super) fn deed(&self, what: Deed) -> Option<&AboutDeed> {
        self.deeds.get(&what)
    }

    /// What a game is called.
    #[must_use]
    pub fn game(&self, what: Deed) -> &str {
        self.games.get(&what).map_or("", String::as_str)
    }
}

/// The older pairs, which stand with the other lines.
pub(super) fn old_pairs(language: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    let lines = lines::of(language);
    let answers = lines.all_about(Topic::FriendAnswers);
    let says = lines.all_about(Topic::FriendSays).iter();
    says.zip(answers).map(|(s, a)| (s.as_str(), a.as_str()))
}

/// In the order of [`Language::ALL`].
const FILES: [&str; Language::ALL.len()] = [
    include_str!("../lines/visits/de.json"),
    include_str!("../lines/visits/en.json"),
    include_str!("../lines/visits/fr.json"),
    include_str!("../lines/visits/es.json"),
    include_str!("../lines/visits/it.json"),
    include_str!("../lines/visits/pt.json"),
    include_str!("../lines/visits/ru.json"),
    include_str!("../lines/visits/zh.json"),
    include_str!("../lines/visits/ja.json"),
    include_str!("../lines/visits/ko.json"),
];

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    /// Places like `{name}` in a text.
    fn places(text: &str) -> Vec<&str> {
        let mut places: Vec<&str> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}'))
            .map(|(name, _)| name)
            .collect();
        places.sort_unstable();
        places
    }

    /// Every text with the way to it.
    fn texts(value: &Value, way: &str, all: &mut BTreeMap<String, String>) {
        match value {
            Value::Object(parts) => {
                for (name, part) in parts {
                    texts(part, &format!("{way}/{name}"), all);
                }
            }
            Value::Array(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    texts(part, &format!("{way}/{i}"), all);
                }
            }
            text => {
                let text = text.as_str().expect("only texts").to_owned();
                all.insert(way.to_owned(), text);
            }
        }
    }

    #[test]
    fn every_language_has_the_same_words() {
        let read = |json: &str| {
            let mut all = BTreeMap::new();
            let value = serde_json::from_str(json).expect("JSON");
            texts(&value, "", &mut all);
            all
        };
        let german = read(FILES[0]);
        assert!(german.keys().filter(|k| k.starts_with("/pairs")).count() >= 110);
        for (language, json) in Language::ALL.into_iter().zip(FILES) {
            serde_json::from_str::<Words>(json)
                .unwrap_or_else(|err| panic!("{}: {err}", language.name()));
            let all = read(json);
            assert!(
                all.keys().eq(german.keys()),
                "{}: {:?}",
                language.name(),
                all.keys()
                    .find(|k| !german.contains_key(*k))
                    .or_else(|| german.keys().find(|k| !all.contains_key(*k)))
            );
            for (way, text) in &all {
                assert!(!text.trim().is_empty(), "{} {way}", language.name());
                let wanted = places(&german[way]);
                assert_eq!(places(text), wanted, "{} {way}", language.name());
            }
            assert!(old_pairs(language).count() >= 4);
        }
    }

    #[test]
    fn everything_that_is_asked_for_is_there() {
        let words = Words::of(Language::De);
        for deed in Deed::ALL {
            assert!(words.deed(deed).is_some(), "{deed:?}");
            assert_eq!(!words.game(deed).is_empty(), deed.is_contest(), "{deed:?}");
        }
        // One of each at the end of its list: the file holds as many names.
        assert_eq!(words.lines.len(), Say::Misses as usize + 1);
        assert_eq!(words.pairs.len(), Fits::Tv as usize + 1);
        assert_eq!(words.tells.len(), Tell::Nothing as usize + 1);
        assert_eq!(words.presents.len(), super::super::PRESENTS);
        assert_eq!(words.stories.len(), super::super::ENDINGS.len());
        let chapters = words.stories.iter().map(|tale| tale.chapters.len());
        assert!(chapters.eq([super::super::CHAPTERS; 3]));
    }
}
