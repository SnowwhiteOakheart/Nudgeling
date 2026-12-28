//! How it feels and why, in words for the menu.

use nudgeling_protocol::{Activity, MoodLabel, UiLanguage};

use super::lines::Topic;
use super::needs::Need;

/// How it feels, the strongest reason first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feeling {
    /// Lies down, only food helps (strict needs).
    Exhausted,
    /// Is doing something.
    Busy(Activity),
    /// Was poked too often.
    Offended,
    /// This need is strong.
    Lacks(Need),
    /// Something nice just happened.
    Pleased(Pleasure),
    /// Nothing special.
    Mood(MoodLabel),
}

/// What made it happy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pleasure {
    /// Was petted.
    Petted,
    /// Talked with the user.
    Talked,
    /// Played with the user.
    Played,
    /// Ate something.
    Ate,
    /// Got a wish granted.
    Wish,
}

impl Feeling {
    /// For the menu.
    #[must_use]
    pub const fn text(self, language: UiLanguage) -> &'static str {
        let (german, english) = match self {
            Self::Exhausted => ("völlig entkräftet vor Hunger", "exhausted with hunger"),
            Self::Busy(Activity::Read) => ("liest gerade", "is reading"),
            Self::Busy(Activity::Tea) => ("trinkt gerade Tee", "is having tea"),
            Self::Busy(Activity::Fish) => ("angelt gerade", "is fishing"),
            Self::Busy(Activity::Work) => ("arbeitet mit dir mit", "is working along with you"),
            Self::Busy(Activity::Watch) => ("schaut dir beim Spielen zu", "is watching you play"),
            Self::Busy(Activity::Television) => ("schaut gerade fern", "is watching television"),
            Self::Busy(Activity::Cards) => ("spielt gerade Karten", "is playing cards"),
            Self::Busy(Activity::Sleep) => ("schläft", "is asleep"),
            Self::Offended => (
                "beleidigt, weil du so viel gestupst hast",
                "offended because you poked so much",
            ),
            Self::Lacks(Need::Rest) => (
                "müde, weil der Tag schon lang ist",
                "tired because it has been a long day",
            ),
            Self::Lacks(Need::Food) => (
                "hungrig, die letzte Mahlzeit ist lange her",
                "hungry, the last meal was long ago",
            ),
            Self::Lacks(Need::Closeness) => (
                "etwas einsam und möchte Nähe",
                "a little lonely and wants company",
            ),
            Self::Lacks(Need::Play) => (
                "gelangweilt, weil keiner spielt",
                "bored because nobody plays",
            ),
            Self::Lacks(Need::Curiosity) => (
                "unruhig und will etwas Neues sehen",
                "restless and wants to see something new",
            ),
            Self::Pleased(Pleasure::Petted) => (
                "glücklich, weil du gestreichelt hast",
                "happy because you petted it",
            ),
            Self::Pleased(Pleasure::Talked) => (
                "gut gelaunt, weil ihr geredet habt",
                "cheerful because you talked",
            ),
            Self::Pleased(Pleasure::Played) => (
                "vergnügt, weil ihr gespielt habt",
                "merry because you played",
            ),
            Self::Pleased(Pleasure::Ate) => ("satt und zufrieden", "full and content"),
            Self::Pleased(Pleasure::Wish) => (
                "überglücklich, weil ein Wunsch wahr wurde",
                "overjoyed because a wish came true",
            ),
            Self::Mood(MoodLabel::Cheerful) => ("fröhlich", "cheerful"),
            Self::Mood(MoodLabel::Playful) => ("in Spiellaune", "playful"),
            Self::Mood(MoodLabel::Excited) => ("ganz aufgedreht", "excited"),
            Self::Mood(MoodLabel::Calm) => ("entspannt", "relaxed"),
            Self::Mood(MoodLabel::Sleepy) => ("schläfrig", "sleepy"),
            Self::Mood(MoodLabel::Bored) => ("etwas gelangweilt", "a little bored"),
            Self::Mood(MoodLabel::Grumpy) => ("schlecht gelaunt", "in a bad mood"),
        };
        language.pick(german, english)
    }

    /// What it answers to "How are you?".
    #[must_use]
    pub const fn topic(self) -> Topic {
        match self {
            Self::Exhausted => Topic::Starving,
            Self::Offended | Self::Mood(MoodLabel::Grumpy) => Topic::FeelGrumpy,
            Self::Lacks(Need::Food) => Topic::FeelHungry,
            Self::Lacks(Need::Rest)
            | Self::Busy(Activity::Sleep)
            | Self::Mood(MoodLabel::Sleepy) => Topic::FeelSleepy,
            Self::Lacks(_) | Self::Mood(MoodLabel::Bored) => Topic::FeelBored,
            Self::Busy(_) | Self::Mood(MoodLabel::Calm) => Topic::FeelCalm,
            Self::Pleased(_) | Self::Mood(_) => Topic::FeelHappy,
        }
    }
}
