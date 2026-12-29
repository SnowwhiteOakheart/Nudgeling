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
        let (german, english, chinese) = match self {
            Self::Exhausted => (
                "völlig entkräftet vor Hunger",
                "exhausted with hunger",
                "饿得完全没力气了",
            ),
            Self::Busy(Activity::Read) => ("liest gerade", "is reading", "正在看书"),
            Self::Busy(Activity::Tea) => ("trinkt gerade Tee", "is having tea", "正在喝茶"),
            Self::Busy(Activity::Fish) => ("angelt gerade", "is fishing", "正在钓鱼"),
            Self::Busy(Activity::Work) => (
                "arbeitet mit dir mit",
                "is working along with you",
                "正在陪你一起工作",
            ),
            Self::Busy(Activity::Watch) => (
                "schaut dir beim Spielen zu",
                "is watching you play",
                "正在看你玩游戏",
            ),
            Self::Busy(Activity::Television) => {
                ("schaut gerade fern", "is watching television", "正在看电视")
            }
            Self::Busy(Activity::Cards) => ("spielt gerade Karten", "is playing cards", "正在打牌"),
            Self::Busy(Activity::Sleep) => ("schläft", "is asleep", "睡着了"),
            Self::Offended => (
                "beleidigt, weil du so viel gestupst hast",
                "offended because you poked so much",
                "生气了，因为你戳了它太多次",
            ),
            Self::Lacks(Need::Rest) => (
                "müde, weil der Tag schon lang ist",
                "tired because it has been a long day",
                "累了，今天已经过了很久",
            ),
            Self::Lacks(Need::Food) => (
                "hungrig, die letzte Mahlzeit ist lange her",
                "hungry, the last meal was long ago",
                "饿了，上一顿是很久以前的事了",
            ),
            Self::Lacks(Need::Closeness) => (
                "etwas einsam und möchte Nähe",
                "a little lonely and wants company",
                "有点孤单，想有人陪",
            ),
            Self::Lacks(Need::Play) => (
                "gelangweilt, weil keiner spielt",
                "bored because nobody plays",
                "无聊，因为没人陪它玩",
            ),
            Self::Lacks(Need::Curiosity) => (
                "unruhig und will etwas Neues sehen",
                "restless and wants to see something new",
                "坐不住了，想看点新鲜的",
            ),
            Self::Pleased(Pleasure::Petted) => (
                "glücklich, weil du gestreichelt hast",
                "happy because you petted it",
                "很开心，因为你摸了摸它",
            ),
            Self::Pleased(Pleasure::Talked) => (
                "gut gelaunt, weil ihr geredet habt",
                "cheerful because you talked",
                "心情很好，因为你们聊了天",
            ),
            Self::Pleased(Pleasure::Played) => (
                "vergnügt, weil ihr gespielt habt",
                "merry because you played",
                "很快活，因为你们一起玩了",
            ),
            Self::Pleased(Pleasure::Ate) => {
                ("satt und zufrieden", "full and content", "吃饱了，心满意足")
            }
            Self::Pleased(Pleasure::Wish) => (
                "überglücklich, weil ein Wunsch wahr wurde",
                "overjoyed because a wish came true",
                "开心极了，因为愿望实现了",
            ),
            Self::Mood(MoodLabel::Cheerful) => ("fröhlich", "cheerful", "开心"),
            Self::Mood(MoodLabel::Playful) => ("in Spiellaune", "playful", "想玩"),
            Self::Mood(MoodLabel::Excited) => ("ganz aufgedreht", "excited", "非常兴奋"),
            Self::Mood(MoodLabel::Calm) => ("entspannt", "relaxed", "放松"),
            Self::Mood(MoodLabel::Sleepy) => ("schläfrig", "sleepy", "犯困"),
            Self::Mood(MoodLabel::Bored) => ("etwas gelangweilt", "a little bored", "有点无聊"),
            Self::Mood(MoodLabel::Grumpy) => ("schlecht gelaunt", "in a bad mood", "心情不好"),
        };
        language.pick(german, english, chinese)
    }

    /// What it answers to "How are you?".
    #[must_use]
    pub const fn topic(self) -> Topic {
        match self {
            Self::Exhausted => Topic::Starving,
            Self::Offended | Self::Mood(MoodLabel::Grumpy) => Topic::FeelGrumpy,
            Self::Lacks(need) => need.topic(),
            Self::Busy(Activity::Sleep) | Self::Mood(MoodLabel::Sleepy) => Topic::FeelSleepy,
            Self::Mood(MoodLabel::Bored) => Topic::FeelBored,
            Self::Busy(_) | Self::Mood(MoodLabel::Calm) => Topic::FeelCalm,
            Self::Pleased(_) | Self::Mood(_) => Topic::FeelHappy,
        }
    }
}
