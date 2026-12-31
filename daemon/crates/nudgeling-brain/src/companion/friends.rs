//! Other figures that come to visit: how each of them is, what it did with
//! them, who won and what they gave each other.
//!
//! Nothing in here is about the user, and nothing the user said, wrote or did
//! goes into it: a visitor hears only of the figure's own doings
//! ([`Companion::tells_of_its_day`]).

pub mod board;
pub mod cards;
pub mod door;
pub mod words;

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use nudgeling_protocol::{CardGame, Find, Keepsake, PromptLanguage, UiLanguage};
use serde::{Deserialize, Serialize};

use super::lines::fill;
use super::progress::{First, Skill};
use super::{Companion, Now, calendar};
use crate::mood::XorShift;
use words::{Fits, Say, Tell, Words};

/// Friends it keeps in mind; whoever was away longest is forgotten first.
const MOST_FRIENDS: usize = 60;
/// Pairs of lines that are not said again: those of about the last ten visits.
const NOT_AGAIN: usize = 40;
/// Kinds of presents; the first is a shell, the last a lantern, see
/// [`Companion::keeps_present`].
const PRESENTS: usize = 9;
/// Closeness from which on they are friends, good friends and best friends.
const LEVELS: [u32; 3] = [1, 10, 30];
/// Away for so many days is long.
const LONG_DAYS: i64 = 10;
/// It misses a friend after so many days, and talks about it for as long.
const MISSES_AFTER_DAYS: i64 = 4;
const FORGETS_AFTER_DAYS: i64 = 60;
/// What they did the last time is less likely now.
const NOT_TWICE: f32 = 0.35;
/// What each story that goes on brings in the end.
pub const ENDINGS: [Find; 3] = [Find::Coin, Find::Star, Find::Gem];
/// Visits it takes to tell one of them.
const CHAPTERS: usize = 4;
/// So many films, books and stories it keeps in mind with each friend.
const MOST_TOPICS: usize = 8;

/// What two figures do together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    /// Talk about the day.
    Talk,
    /// Dance.
    Dance,
    /// Guess a number.
    Guess,
    /// Rock-paper-scissors.
    Hands,
    /// Drink tea.
    Tea,
    /// Fish side by side.
    Fish,
    /// Sit on a window.
    Sit,
    /// Who stays on its hands for longer.
    Handstand,
    /// The visitor hides.
    Hide,
    /// Tic-tac-toe.
    TicTacToe,
    /// Four in a row.
    Four,
    /// Throw a ball to each other.
    Ball,
    /// Who can do more push-ups?
    PushUps,
    /// Show each other flips and the like.
    Tricks,
    /// Act something out for the other one to guess.
    Charades,
    /// Tell each other stories, or of films and books.
    Story,
    /// Read side by side.
    Read,
    /// Tease the user, if the user allows pranks.
    Prank,
    /// Watch television side by side on a sofa.
    Television,
    /// Mau-Mau on the sofa, also with the user.
    MauMau,
    /// Blackjack, the same way.
    Blackjack,
    /// Last Card: the cards in four colors.
    Colors,
}

impl Deed {
    /// All of them.
    pub const ALL: [Self; 22] = [
        Self::Talk,
        Self::Dance,
        Self::Guess,
        Self::Hands,
        Self::Tea,
        Self::Fish,
        Self::Sit,
        Self::Handstand,
        Self::Hide,
        Self::TicTacToe,
        Self::Four,
        Self::Ball,
        Self::PushUps,
        Self::Tricks,
        Self::Charades,
        Self::Story,
        Self::Read,
        Self::Prank,
        Self::Television,
        Self::MauMau,
        Self::Blackjack,
        Self::Colors,
    ];

    /// Somebody can win it.
    #[must_use]
    pub const fn is_contest(self) -> bool {
        matches!(
            self,
            Self::Dance
                | Self::Guess
                | Self::Hands
                | Self::Handstand
                | Self::TicTacToe
                | Self::Four
                | Self::PushUps
                | Self::MauMau
                | Self::Blackjack
                | Self::Colors
        )
    }

    /// The game, if they play it with cards.
    #[must_use]
    pub const fn cards(self) -> Option<CardGame> {
        match self {
            Self::MauMau => Some(CardGame::MauMau),
            Self::Blackjack => Some(CardGame::Blackjack),
            Self::Colors => Some(CardGame::Colors),
            _ => None,
        }
    }

    /// Playing this with cards.
    #[must_use]
    pub const fn with_cards(game: CardGame) -> Self {
        match game {
            CardGame::MauMau => Self::MauMau,
            CardGame::Blackjack => Self::Blackjack,
            CardGame::Colors => Self::Colors,
        }
    }

    /// For its diary.
    const fn in_diary(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Talk => language.pick("lange geredet", "talked for a long time", "聊了很久"),
            Self::Dance => language.pick("getanzt", "danced", "跳了舞"),
            Self::Guess => language.pick("Zahlen geraten", "guessed numbers", "猜了数字"),
            Self::Hands => language.pick(
                "Schere, Stein, Papier gespielt",
                "played rock, paper, scissors",
                "玩了石头剪刀布",
            ),
            Self::Tea => language.pick("Tee getrunken", "had tea", "喝了茶"),
            Self::Fish => language.pick("geangelt", "went fishing", "钓了鱼"),
            Self::Sit => language.pick(
                "auf einem Fenster gesessen",
                "sat on a window",
                "坐在了窗口上",
            ),
            Self::Handstand => language.pick("Handstand gemacht", "stood on our hands", "做了倒立"),
            Self::Hide => {
                language.pick("Verstecken gespielt", "played hide and seek", "玩了捉迷藏")
            }
            Self::TicTacToe => {
                language.pick("Tic-Tac-Toe gespielt", "played tic-tac-toe", "下了井字棋")
            }
            Self::Four => language.pick(
                "Vier gewinnt gespielt",
                "played four in a row",
                "下了四子棋",
            ),
            Self::Ball => language.pick("Ball gespielt", "played ball", "玩了球"),
            Self::PushUps => language.pick("Liegestütze gemacht", "did push-ups", "做了俯卧撑"),
            Self::Tricks => language.pick(
                "uns Kunststücke gezeigt",
                "showed each other tricks",
                "互相表演了绝活",
            ),
            Self::Charades => language.pick("Scharade gespielt", "played charades", "玩了你演我猜"),
            Self::Story => language.pick(
                "uns Geschichten erzählt",
                "told each other stories",
                "互相讲了故事",
            ),
            Self::Read => language.pick("zusammen gelesen", "read together", "一起看了书"),
            Self::Prank => language.pick("einen Streich gespielt", "played a prank", "搞了恶作剧"),
            Self::Television => language.pick(
                "zusammen ferngesehen",
                "watched television together",
                "一起看了电视",
            ),
            Self::MauMau => language.pick("Mau-Mau gespielt", "played Mau-Mau", "打了Mau-Mau"),
            Self::Blackjack => language.pick(
                "Blackjack um Kekse gespielt",
                "played blackjack for cookies",
                "玩了赌饼干的21点",
            ),
            Self::Colors => {
                language.pick("Last Card gespielt", "played Last Card", "玩了Last Card")
            }
        }
    }
}

/// How a figure is when it visits. Always the same for the same figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manner {
    /// Keeps its distance at first.
    Shy,
    /// Can do everything better.
    Boastful,
    /// Always wants to dance.
    Dancer,
    /// Asks a lot.
    Curious,
    /// Plays pranks.
    Joker,
    /// Daydreams.
    Dreamy,
}

impl Manner {
    /// All of them.
    pub const ALL: [Self; 6] = [
        Self::Shy,
        Self::Boastful,
        Self::Dancer,
        Self::Curious,
        Self::Joker,
        Self::Dreamy,
    ];

    /// That of the figure in this file.
    #[must_use]
    pub fn of(file: &str) -> Self {
        let sum = checksum(&file.to_lowercase());
        // The lowest bits of names that are alike are alike too.
        Self::ALL[((sum ^ (sum >> 15)) % 6) as usize]
    }

    /// When its own lines fit.
    #[must_use]
    pub const fn fits(self) -> Fits {
        match self {
            Self::Shy => Fits::Shy,
            Self::Boastful => Fits::Boastful,
            Self::Dancer => Fits::Dancer,
            Self::Curious => Fits::Curious,
            Self::Joker => Fits::Joker,
            Self::Dreamy => Fits::Dreamy,
        }
    }

    /// For the language model.
    #[must_use]
    pub const fn describe(self, language: PromptLanguage) -> &'static str {
        match self {
            Self::Shy => language.pick("schüchtern", "shy"),
            Self::Boastful => language.pick("ein kleiner Angeber", "a bit of a show-off"),
            Self::Dancer => language.pick("verrückt nach Tanzen", "crazy about dancing"),
            Self::Curious => language.pick("sehr neugierig", "very curious"),
            Self::Joker => language.pick("immer zu Streichen aufgelegt", "always up to pranks"),
            Self::Dreamy => language.pick("verträumt", "dreamy"),
        }
    }

    /// How much it likes to do something.
    const fn likes(self, what: Deed) -> f32 {
        // Dance, guess, hands, tea, fish, sit, handstand, hide; tic-tac-toe, four
        // in a row, ball, push-ups, tricks, charades, story, read, prank,
        // television, Mau-Mau, blackjack, colors.
        #[rustfmt::skip]
        let likes: [f32; 21] = match self {
            Self::Shy => [1.0, 2.0, 2.0, 4.0, 3.0, 3.0, 0.4, 1.0, 3.0, 3.0, 1.5, 0.4, 0.4, 0.6, 3.0, 4.0, 0.5, 3.5, 1.2, 0.8, 1.2],
            Self::Boastful => [2.0, 2.0, 2.0, 1.0, 2.0, 1.0, 5.0, 1.0, 2.0, 3.0, 2.0, 6.0, 5.0, 1.0, 2.0, 0.5, 2.0, 1.5, 0.8, 1.8, 1.2],
            Self::Dancer => [60.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 1.0, 1.0, 1.0, 3.0, 2.0, 4.0, 3.0, 1.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.8],
            Self::Curious => [1.0, 3.0, 1.5, 2.0, 3.0, 4.0, 1.0, 2.0, 3.0, 3.0, 2.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0, 3.0, 1.2, 1.0, 1.4],
            Self::Joker => [2.0, 1.5, 2.0, 1.0, 1.0, 1.0, 2.0, 5.0, 2.0, 2.0, 3.0, 1.5, 3.0, 4.0, 3.0, 0.5, 7.0, 2.5, 1.4, 1.0, 1.8],
            Self::Dreamy => [1.5, 1.0, 1.0, 4.0, 4.0, 5.0, 0.4, 1.0, 1.5, 1.5, 1.0, 0.4, 0.6, 1.0, 6.0, 5.0, 0.6, 4.0, 0.8, 0.5, 0.8],
        };
        match what {
            // They talk anyway.
            Deed::Talk => 0.0,
            other => likes[other as usize - 1],
        }
    }
}

/// How a contest ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    /// What they played.
    pub game: Deed,
    /// The visitor won.
    pub guest_won: bool,
}

/// What it knows of another figure.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Friend {
    /// What it was called the last time; empty = it has no name.
    pub name: String,
    /// How often it was there.
    pub visits: u32,
    closeness: u32,
    last: Option<Date>,
    did: Vec<Deed>,
    /// What they told each other of lately: films, books and stories.
    pub topics: Vec<String>,
    /// Their last contest with a winner.
    pub score: Option<Score>,
    /// A present of the visitor that it has not returned yet.
    pub owes_for: Option<u8>,
    /// Chapters it has told of its stories that go on.
    told: usize,
}

/// The part of a story a visitor tells this time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// What the story is called.
    pub title: String,
    /// What the visitor tells.
    pub says: String,
    /// What the figure answers.
    pub answers: String,
    /// The last one: the visitor gives this to the figure.
    pub brings: Option<Find>,
}

impl Friend {
    /// How close they are: 0 = strangers, 3 = best friends.
    #[must_use]
    pub fn level(&self) -> usize {
        LEVELS.iter().filter(|l| self.closeness >= **l).count()
    }

    /// It was not there for long.
    #[must_use]
    pub fn was_long_gone(&self, today: Date) -> bool {
        self.last
            .is_some_and(|last| crate::dates::days_since(today, last) >= LONG_DAYS)
    }

    /// What they do this time, in this order; they also talk. `pranks`: the
    /// user allows them.
    fn plan(&self, manner: Manner, has_music: bool, pranks: bool, rng: &mut XorShift) -> Vec<Deed> {
        let mut open: Vec<(Deed, f32)> = Deed::ALL
            .into_iter()
            .skip(1)
            .filter(|deed| pranks || *deed != Deed::Prank)
            .map(|deed| {
                let mut weight = manner.likes(deed);
                if has_music && deed == Deed::Dance {
                    weight += 50.0;
                } else if self.score.is_some_and(|s| s.game == deed) {
                    // There is something to win back.
                    weight *= 2.0;
                } else if self.did.contains(&deed) {
                    weight *= NOT_TWICE;
                }
                if self.visits == 0 && deed == Deed::Sit {
                    weight *= 2.0;
                }
                (deed, weight)
            })
            .collect();
        let mut plan = Vec::new();
        // Friends stay longer.
        for _ in 0..3 + self.level().min(2) {
            let mut roll = rng.next_f32() * open.iter().map(|(_, w)| w).sum::<f32>();
            let at = open.iter().position(|(_, weight)| {
                roll -= weight;
                roll < 0.0
            });
            let Some(at) = at else { break };
            let deed = open.swap_remove(at).0;
            plan.push(deed);
            if deed.cards().is_some() {
                // One game with cards is enough for a visit.
                open.retain(|(other, _)| other.cards().is_none());
            }
        }
        plan
    }
}

/// What happened during a visit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Visit {
    /// File of the figure that was there.
    pub file: String,
    /// What it is called.
    pub name: Option<String>,
    /// What they did, in this order.
    pub did: Vec<Deed>,
    /// The last contest somebody won.
    pub score: Option<Score>,
    /// The visitor brought this present.
    pub brought: Option<u8>,
    /// It gave something in return for the last one.
    pub returned: bool,
    /// Films, books and stories they talked about.
    pub topics: Vec<String>,
}

/// A visit for the diary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    name: String,
    did: Vec<Deed>,
    /// Who won the last contest: the visitor, or else it.
    guest_won: Option<bool>,
}

impl Guest {
    /// In its diary.
    pub(super) fn sentence(&self, language: UiLanguage) -> String {
        let name = if self.name.is_empty() {
            language.pick("Eine andere Figur", "Another figure", "另一个角色")
        } else {
            &self.name
        };
        let mut did: Vec<&str> = Vec::new();
        for deed in &self.did {
            let words = deed.in_diary(language);
            if !did.contains(&words) {
                did.push(words);
            }
        }
        let mut text = match language {
            UiLanguage::De => format!("{name} war zu Besuch."),
            UiLanguage::En => format!("{name} came to visit."),
            UiLanguage::Zh => format!("{name}来做客了。"),
        };
        if let Some((last, first)) = did.split_last() {
            let and = language.pick(" und ", " and ", "，还");
            let list = if first.is_empty() {
                (*last).to_owned()
            } else {
                format!("{}{and}{last}", first.join(language.pick(", ", ", ", "，")))
            };
            text += &match language {
                UiLanguage::De => format!(" Wir haben {list}."),
                UiLanguage::En => format!(" We {list}."),
                UiLanguage::Zh => format!("我们{list}。"),
            };
        }
        if let Some(guest_won) = self.guest_won {
            text += match (guest_won, language) {
                (true, UiLanguage::De) => " Gewonnen habe ich nicht, aber fast.",
                (true, UiLanguage::En) => " I didn't win, but almost.",
                (true, UiLanguage::Zh) => "我没赢，不过就差一点点。",
                (false, UiLanguage::De) => " Und ich habe gewonnen!",
                (false, UiLanguage::En) => " And I won!",
                (false, UiLanguage::Zh) => "而且我赢了！",
            };
        }
        text
    }
}

/// All its friends, by the file of the figure.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Friends {
    known: BTreeMap<String, Friend>,
    /// Checksums of the pairs that were said lately, newest last.
    said: Vec<u32>,
}

impl Friends {
    fn key(file: &str) -> String {
        file.to_lowercase()
    }

    fn note(&mut self, visit: &Visit, day: Date) {
        let friend = self.known.entry(Self::key(&visit.file)).or_default();
        friend.name = visit.name.clone().unwrap_or_default();
        friend.visits = friend.visits.saturating_add(1);
        let nice = u32::try_from(visit.did.len().min(3)).unwrap_or(0);
        friend.closeness = friend.closeness.saturating_add(1 + nice);
        friend.last = Some(day);
        friend.did.clone_from(&visit.did);
        friend.topics.extend_from_slice(&visit.topics);
        let old = friend.topics.len().saturating_sub(MOST_TOPICS);
        friend.topics.drain(..old);
        friend.score = visit.score.or(friend.score);
        if visit.returned {
            friend.owes_for = None;
        }
        friend.owes_for = visit.brought.or(friend.owes_for);
        while self.known.len() > MOST_FRIENDS {
            let oldest = self.known.iter().min_by_key(|(_, f)| f.last);
            let Some(oldest) = oldest.map(|(file, _)| file.clone()) else {
                break;
            };
            self.known.remove(&oldest);
        }
    }

    /// The user tore that day out of the diary: what they did then is gone
    /// from here as well. `true` if there was something.
    pub(super) fn forget_day(&mut self, day: Date) -> bool {
        let mut forgot = false;
        for friend in self.known.values_mut().filter(|f| f.last == Some(day)) {
            friend.did.clear();
            friend.topics.clear();
            friend.score = None;
            forgot = true;
        }
        forgot
    }

    /// None of `pairs` is new.
    fn said_all(&self, pairs: &[(&str, &str)]) -> bool {
        let is_old = |says: &str| self.said.contains(&checksum(says));
        pairs.iter().all(|(says, _)| is_old(says))
    }

    /// One of `pairs`, by number: one that was not said lately, or else the one
    /// said longest ago.
    fn choose(&mut self, pairs: &[(&str, &str)], rng: &mut XorShift) -> Option<usize> {
        let age = |says: &str| {
            let sum = checksum(says);
            self.said.iter().rposition(|s| *s == sum)
        };
        let ages: Vec<Option<usize>> = pairs.iter().map(|(says, _)| age(says)).collect();
        // `None`, not said, sorts first.
        let least = ages.iter().min()?;
        let open: Vec<usize> = (0..pairs.len()).filter(|i| ages[*i] == *least).collect();
        let index = open[rng.next_index(open.len())];
        self.said.push(checksum(pairs[index].0));
        let excess = self.said.len().saturating_sub(NOT_AGAIN);
        self.said.drain(..excess);
        Some(index)
    }
}

/// FNV-1a: must stay the same, the checksums are stored.
fn checksum(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |sum, byte| {
        (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// A day on which friends come by, if today is one.
#[must_use]
pub fn occasion(day: Date, birthday: Option<(u32, u32)>) -> Option<Fits> {
    if birthday.is_some_and(|date| calendar::is_birthday(day, date)) {
        return Some(Fits::Birthday);
    }
    match (day.month(), day.day()) {
        (12, 31) | (1, 1) => Some(Fits::NewYear),
        (12, 24..=26) => Some(Fits::Christmas),
        (10, 31) => Some(Fits::Halloween),
        _ => None,
    }
}

/// Lines that fit the hour and the season.
#[must_use]
pub fn moments(now: Now) -> Vec<Fits> {
    let season = match now.day.month() {
        12 | 1 | 2 => Fits::Winter,
        3..=5 => Fits::Spring,
        6..=8 => Fits::Summer,
        _ => Fits::Autumn,
    };
    let hour = match now.hour() {
        5..=10 => Some(Fits::Morning),
        17..=21 => Some(Fits::Evening),
        22.. | 0..=4 => Some(Fits::Night),
        _ => None,
    };
    hour.into_iter().chain([season]).collect()
}

/// What may be told to a visitor. `None`: it is about the user (what they
/// talked about, their name, birthday, tasks and work) and stays at home. A new
/// kind of event has to be decided here.
const fn may_tell(what: First) -> Option<Tell> {
    match what {
        First::Climbed => Some(Tell::Climbed),
        First::Caught => Some(Tell::Caught),
        First::Danced => Some(Tell::Danced),
        First::Dressed => Some(Tell::Dressed),
        First::Ball => Some(Tell::Ball),
        First::Hid => Some(Tell::Hid),
        First::Fed => Some(Tell::Fed),
        // Told as a skill, with how good it got.
        First::Handstand => None,
        First::Met
        | First::Petted
        | First::Talked
        | First::Played
        | First::Won
        | First::Wish
        | First::Worked
        | First::Task
        | First::Visit
        | First::Name
        | First::Birthday
        | First::Friends
        | First::BestFriends => None,
    }
}

impl Companion {
    /// What it knows of the figure in this file.
    #[must_use]
    pub fn friend(&self, file: &str) -> Friend {
        let known = self.state.friends.known.get(&Friends::key(file));
        known.cloned().unwrap_or_default()
    }

    /// Whether somebody was there on this day already.
    #[must_use]
    pub fn had_visit_on(&self, day: Date) -> bool {
        let friends = &self.state.friends;
        friends.known.values().any(|f| f.last == Some(day))
    }

    /// What they do when the figure of this file visits.
    pub fn plans_visit(&mut self, file: &str, has_music: bool, pranks: bool) -> Vec<Deed> {
        let manner = self.manner_of(file);
        let friend = self.friend(file);
        friend.plan(manner, has_music, pranks, &mut self.rng)
    }

    /// The visit is over: it keeps in mind what they did.
    pub fn was_visited(&mut self, now: Now, visit: &Visit) {
        if !visit.file.is_empty() {
            self.state.friends.note(visit, now.day);
        }
        self.state.journal.visited(
            Guest {
                name: visit.name.clone().unwrap_or_default(),
                did: visit.did.clone(),
                guest_won: visit.score.map(|s| s.guest_won),
            },
            now.day,
        );
        self.dirty = true;
    }

    /// Today is a day on which friends come by. The user's birthday is none
    /// while others watch.
    #[must_use]
    pub fn visiting_occasion(&self, now: Now) -> Option<Fits> {
        let birthday = self.state.profile.birthday();
        occasion(now.day, birthday.filter(|_| !self.is_discreet()))
    }

    /// One of the lines for `what`.
    pub fn visit_words(&mut self, what: Say) -> String {
        let lines = Words::of(self.language).lines(what);
        self.speaker.choose(lines)
    }

    /// What the visitor says and the answer, for one of the moments in `fits`
    /// and not said on the last visits. If all of those were, one that fits
    /// `usual`: whichever was said longest ago.
    pub fn small_talk(&mut self, fits: &[Fits], usual: &[Fits]) -> Option<(String, String)> {
        let words = Words::of(self.language);
        let all = |fits: &[Fits]| {
            let mut pairs: Vec<(&str, &str)> = fits
                .iter()
                .flat_map(|when| words.pairs(*when))
                .map(|(says, answers)| (says.as_str(), answers.as_str()))
                .collect();
            if fits.contains(&Fits::Any) {
                pairs.extend(words::old_pairs(self.language));
            }
            pairs
        };
        let mut pairs = all(fits);
        if self.state.friends.said_all(&pairs) {
            pairs = all(usual);
        }
        let index = self.state.friends.choose(&pairs, &mut self.rng)?;
        self.dirty = true;
        let (says, answers) = pairs[index];
        Some((says.to_owned(), answers.to_owned()))
    }

    /// How the story of this visitor goes on; it begins with the second visit.
    #[must_use]
    pub fn next_chapter(&self, file: &str) -> Option<Chapter> {
        let friend = self.friend(file);
        let (stories, chapter) = (friend.told / CHAPTERS, friend.told % CHAPTERS);
        if friend.visits == 0 || stories >= ENDINGS.len() {
            return None;
        }
        // Not every visitor begins with the same one.
        let first = checksum(&file.to_lowercase()) as usize % ENDINGS.len();
        let story = (first + stories) % ENDINGS.len();
        let tale = Words::of(self.language).stories.get(story)?;
        let (says, answers) = tale.chapters.get(chapter)?;
        let brings = (chapter + 1 == CHAPTERS).then(|| ENDINGS.get(story).copied());
        Some(Chapter {
            title: tale.title.clone(),
            says: says.clone(),
            answers: answers.clone(),
            brings: brings.flatten(),
        })
    }

    /// The visitor told that chapter.
    pub fn heard_chapter(&mut self, now: Now, file: &str, chapter: &Chapter) {
        let friend = self.state.friends.known.entry(Friends::key(file));
        friend.or_default().told += 1;
        if let Some(find) = chapter.brings {
            self.state.finds.add(find, now.day);
        }
        self.dirty = true;
    }

    /// What it did lately, for a visitor, the most recent first and at most
    /// `most` sentences. Only its own doings: see [`may_tell`]. Its diary pages
    /// are not used, as the user's talks are in there. `sky`: the weather.
    pub fn tells_of_its_day(&mut self, now: Now, sky: Option<Fits>, most: usize) -> Vec<String> {
        let words = Words::of(self.language);
        let lines = super::lines::of(self.language);
        let mut told: Vec<String> = Vec::new();
        let days = [Some(now.day), now.day.yesterday().ok()];
        let did: BTreeSet<Tell> = days
            .into_iter()
            .flatten()
            .map(|day| self.state.journal.of_day(day).filter_map(may_tell))
            .find_map(|did| {
                let did: BTreeSet<Tell> = did.collect();
                (!did.is_empty()).then_some(did)
            })
            .unwrap_or_default();
        let mut did: Vec<Tell> = did.into_iter().collect();
        while !did.is_empty() {
            let what = did.swap_remove(self.rng.next_index(did.len()));
            let line = words.tell(what);
            if what == Tell::Caught {
                // The most precious one it ever caught.
                let best = (0..lines.catches.len()).rfind(|k| self.state.catches.count(*k) > 0);
                if let Some(best) = best {
                    told.push(fill(line, &[("{what}", &lines.catches[best])]));
                }
            } else {
                told.push(line.to_owned());
            }
        }
        // Things to add if there is not much else.
        let mut more: Vec<String> = Vec::new();
        more.extend(
            match sky {
                Some(Fits::Sun) => Some(Tell::Sun),
                Some(Fits::Rain) => Some(Tell::Rain),
                Some(Fits::Snow) => Some(Tell::Snow),
                Some(Fits::Storm) => Some(Tell::Storm),
                _ => None,
            }
            .map(|sky| words.tell(sky).to_owned()),
        );
        let practised: Vec<usize> = Skill::ALL
            .into_iter()
            .filter(|skill| self.state.skills.mastery(*skill) > 0.0)
            .map(|skill| skill as usize)
            .collect();
        if let Some(skill) = practised.get(self.rng.next_index(practised.len())) {
            more.push(fill(
                words.tell(Tell::Skill),
                &[("{what}", &lines.skills[*skill])],
            ));
        }
        told.truncate(most.max(1));
        let room = most.saturating_sub(told.len());
        told.extend(more.into_iter().take(room));
        if told.is_empty() {
            told.push(words.tell(Tell::Nothing).to_owned());
        }
        told
    }

    /// Tells the visitor in `file` about another friend, if one was there
    /// lately.
    pub fn tells_of_another(&mut self, now: Now, file: &str) -> Option<String> {
        let name = self.lately(now, Some(file))?.name.clone();
        let line = Words::of(self.language).tell(Tell::Friend);
        Some(fill(line, &[("{name}", &name)]))
    }

    /// One of the friends with a name that were there in the last weeks, but
    /// not the one in `except`.
    fn lately(&mut self, now: Now, except: Option<&str>) -> Option<Friend> {
        let except = except.map(Friends::key);
        let friends: Vec<&Friend> = self
            .state
            .friends
            .known
            .iter()
            .filter(|(file, _)| Some(*file) != except.as_ref())
            .map(|(_, friend)| friend)
            .filter(|friend| {
                let is_recent =
                    |last: Date| crate::dates::days_since(now.day, last) <= FORGETS_AFTER_DAYS;
                !friend.name.is_empty() && friend.last.is_some_and(is_recent)
            })
            .collect();
        let index = self.rng.next_index(friends.len());
        friends.get(index).map(|friend| (*friend).clone())
    }

    /// Thinks aloud of a friend: what they did, or that it misses them.
    pub(super) fn thinks_of_a_friend(&mut self, now: Now) -> Option<String> {
        let friend = self.lately(now, None)?;
        let days = crate::dates::days_since(now.day, friend.last?);
        let words = Words::of(self.language);
        let recalled = friend.did.get(self.rng.next_index(friend.did.len()));
        let line = match recalled.and_then(|deed| words.deed(*deed)) {
            Some(about) if days < MISSES_AFTER_DAYS => about.recall.clone(),
            _ if days >= MISSES_AFTER_DAYS => self.visit_words(Say::Misses),
            _ => return None,
        };
        Some(fill(&line, &[("{name}", &friend.name)]))
    }

    /// What the visitor says when it goes: something about what they did.
    pub fn says_bye(&mut self, did: &[Deed]) -> String {
        // Talking is nothing special if there was something else.
        let special: Vec<Deed> = did.iter().copied().filter(|d| *d != Deed::Talk).collect();
        let did = if special.is_empty() { did } else { &special };
        let deed = did.get(self.rng.next_index(did.len()));
        match deed.and_then(|deed| Words::of(self.language).deed(*deed)) {
            Some(about) => about.bye.clone(),
            None => self.visit_words(Say::ByeShort),
        }
    }

    /// The visitor brought this present: some of them get a place where one
    /// sees them.
    pub fn keeps_present(&mut self, present: u8) {
        match present {
            0 => self.give_keepsake(Keepsake::Shell),
            8 => self.give_keepsake(Keepsake::Lantern),
            _ => return,
        };
    }

    /// Which present somebody gives.
    pub fn picks_present(&mut self) -> u8 {
        u8::try_from(self.rng.next_index(PRESENTS)).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::CompanionState;
    use super::super::needs::Temperament;
    use super::super::profile::{About, Heard};
    use super::*;
    use crate::dates::moment;
    use nudgeling_protocol::Language;

    fn now(day: u32) -> Now {
        Now::at(&moment(3, day, 15, 0))
    }

    fn companion(seed: u64) -> Companion {
        let state = CompanionState::default();
        Companion::new(state, Temperament::Curious, seed, now(1))
    }

    fn visit(did: &[Deed]) -> Visit {
        Visit {
            file: "Rin.glb".into(),
            name: Some("Rin".into()),
            did: did.to_vec(),
            ..Visit::default()
        }
    }

    #[test]
    fn a_story_goes_on_from_visit_to_visit() {
        let mut c = companion(3);
        assert_eq!(c.next_chapter("Rin.glb"), None, "first they get to know");
        let mut told = Vec::new();
        let mut brought = Vec::new();
        for day in 1..=15 {
            c.was_visited(now(day), &visit(&[Deed::Talk]));
            let Some(chapter) = c.next_chapter("rin.GLB") else {
                continue;
            };
            assert_eq!(c.next_chapter("Rin.glb").as_ref(), Some(&chapter));
            c.heard_chapter(now(day), "Rin.glb", &chapter);
            brought.extend(chapter.brings);
            told.push(chapter.says);
        }
        assert_eq!((told.len(), brought.len()), (12, 3));
        told.sort();
        told.dedup();
        assert_eq!(told.len(), 12, "nothing twice");
        assert!(ENDINGS.iter().all(|find| c.state().finds.count(*find) == 1));
    }

    #[test]
    fn a_present_that_can_stand_somewhere_is_kept() {
        let shown = |present| {
            let mut c = companion(1);
            c.keeps_present(present);
            super::super::keepsakes::of(c.state())
        };
        for language in [Language::De, Language::En] {
            assert_eq!(Words::of(language).presents.len(), PRESENTS);
        }
        assert!(shown(0).contains(&Keepsake::Shell));
        assert!(shown(8).contains(&Keepsake::Lantern));
        assert!(shown(2).is_empty(), "a cookie is eaten");
    }

    #[test]
    fn every_figure_has_its_manner() {
        assert_eq!(Manner::of("Rin.glb"), Manner::of("rin.GLB"));
        let found: Vec<Manner> = (0..60).map(|n| Manner::of(&format!("{n}.glb"))).collect();
        for manner in Manner::ALL {
            assert!(found.contains(&manner), "{manner:?}");
        }
    }

    #[test]
    fn friends_grow_closer_and_remember() {
        let mut c = companion(1);
        assert_eq!(c.friend("rin.glb").level(), 0);
        let mut first = visit(&[Deed::Talk, Deed::Hands]);
        first.score = Some(Score {
            game: Deed::Hands,
            guest_won: true,
        });
        first.brought = Some(3);
        c.was_visited(now(1), &first);
        let friend = c.friend("rin.glb");
        assert_eq!((friend.level(), friend.visits), (1, 1));
        assert_eq!((friend.score, friend.owes_for), (first.score, Some(3)));
        let mut second = visit(&[Deed::Tea]);
        second.returned = true;
        second.topics = (0..20).map(|n| format!("Film {n}")).collect();
        c.was_visited(now(2), &second);
        let friend = c.friend("rin.glb");
        assert_eq!((friend.score, friend.owes_for), (first.score, None));
        assert_eq!(friend.topics.len(), MOST_TOPICS);
        assert_eq!(friend.topics.last().map(String::as_str), Some("Film 19"));
        for day in 3..12 {
            c.was_visited(now(day), &visit(&[Deed::Talk, Deed::Tea]));
        }
        assert!(c.friend("rin.glb").level() >= 2);
        assert!(c.friend("rin.glb").was_long_gone(now(28).day));
        // It survives a restart.
        let json = serde_json::to_string(c.state()).expect("JSON");
        let state: CompanionState = serde_json::from_str(&json).expect("state");
        assert_eq!(state.friends, c.state().friends);
        // A page torn out takes along what they did on that day.
        c.write_page(now(11).day, "Rin war da.");
        assert!(c.tear_out(now(11).day));
        let friend = c.friend("rin.glb");
        assert!(friend.did.is_empty() && friend.topics.is_empty());
    }

    #[test]
    fn does_not_say_the_same_on_the_next_visits() {
        let mut c = companion(7);
        for language in Language::ALL {
            c.set_language(language);
            c.state.friends.said.clear();
            let fits = [Fits::Any, Fits::Morning, Fits::Spring];
            let count = 20;
            let said: BTreeSet<String> = (0..count)
                .filter_map(|_| Some(c.small_talk(&[Fits::Shy], &fits)?.0))
                .collect();
            assert_eq!(said.len(), count, "{language:?}");
        }
        assert_eq!(c.small_talk(&[], &[]), None);
    }

    #[test]
    fn plans_fit_the_figure_and_the_music() {
        let mut rng = XorShift::new(3);
        let friend = Friend::default();
        let mut did = BTreeSet::new();
        for _ in 0..400 {
            let plan = friend.plan(Manner::Dreamy, false, true, &mut rng);
            assert_eq!(plan.len(), 3);
            let once: BTreeSet<Deed> = plan.iter().copied().collect();
            assert_eq!(once.len(), plan.len(), "nothing twice");
            did.extend(once);
        }
        // They talk in any case.
        assert_eq!(did.len(), Deed::ALL.len() - 1, "sooner or later everything");
        for _ in 0..200 {
            let plan = friend.plan(Manner::Joker, false, false, &mut rng);
            assert!(!plan.contains(&Deed::Prank), "the user does not want any");
        }
        let dances = |manner, music, rng: &mut XorShift| {
            (0..100)
                .filter(|_| {
                    friend
                        .plan(manner, music, false, rng)
                        .contains(&Deed::Dance)
                })
                .count()
        };
        assert!(dances(Manner::Dancer, false, &mut rng) > 90);
        assert!(dances(Manner::Shy, true, &mut rng) > 80);
        assert!(dances(Manner::Shy, false, &mut rng) < 40);
    }

    /// Whatever the user told it, wrote or did must not reach a visitor.
    #[test]
    fn tells_a_visitor_nothing_about_the_user() {
        const SECRETS: [&str; 4] = ["Geheimname", "Geheimessen", "Steuer", "Kontostand"];
        let knows = |c: &mut Companion, about, text: &str| {
            c.state.profile.hear(&Heard::Learned(about, text.into()));
        };
        for language in Language::ALL {
            for seed in 1..40 {
                let mut c = companion(seed);
                c.set_language(language);
                knows(&mut c, About::Name, SECRETS[0]);
                knows(&mut c, About::Food, SECRETS[1]);
                c.add_task(SECRETS[2]);
                c.write_page(now(1).day, SECRETS[3]);
                for about_user in [
                    First::Met,
                    First::Talked,
                    First::Name,
                    First::Birthday,
                    First::Task,
                    First::Worked,
                    First::Wish,
                ] {
                    c.first(now(2), about_user);
                    assert_eq!(may_tell(about_user), None);
                }
                let nothing = Words::of(language).tell(Tell::Nothing);
                assert_eq!(c.tells_of_its_day(now(2), None, 2), [nothing]);
                for own in [First::Climbed, First::Dressed, First::Caught, First::Fed] {
                    c.first(now(2), own);
                }
                let told = c.tells_of_its_day(now(2), Some(Fits::Rain), 9).join(" ");
                assert!(told.contains(Words::of(language).tell(Tell::Climbed)));
                assert!(told.contains(Words::of(language).tell(Tell::Rain)));
                for secret in SECRETS {
                    assert!(!told.contains(secret), "{told}");
                }
                assert!(!told.contains('{'), "{told}");
            }
        }
    }

    #[test]
    fn thinks_of_friends_and_misses_them() {
        let mut c = companion(5);
        assert_eq!(c.thinks_of_a_friend(now(1)), None);
        c.was_visited(now(1), &visit(&[Deed::Dance]));
        let recall = &Words::of(Language::De)
            .deed(Deed::Dance)
            .expect("dance")
            .recall;
        let expected = fill(recall, &[("{name}", "Rin")]);
        assert_eq!(c.thinks_of_a_friend(now(2)), Some(expected));
        let misses = c.thinks_of_a_friend(now(9)).expect("misses it");
        assert!(misses.contains("Rin"), "{misses}");
        assert_eq!(c.tells_of_another(now(2), "rin.glb"), None);
        assert!(c.tells_of_another(now(2), "kai.glb").is_some());
    }

    #[test]
    fn a_visit_is_worth_a_page() {
        let mut c = companion(5);
        let mut nice = visit(&[Deed::Talk, Deed::Dance, Deed::Tea]);
        nice.score = Some(Score {
            game: Deed::Dance,
            guest_won: false,
        });
        c.first(now(1), First::Visit);
        c.was_visited(now(1), &nice);
        let mut evening = now(1);
        evening.minute = 21 * 60;
        let notes = c.journal_due(evening, 22 * 60).expect("a page");
        let page = notes.plainly(&c.state().album, UiLanguage::De);
        assert_eq!(
            page,
            "Rin war zu Besuch. Wir haben lange geredet, getanzt und Tee getrunken. Und ich habe \
             gewonnen! Ein schöner Tag."
        );
        let facts = notes.facts(&c.state().album, UiLanguage::En);
        assert!(facts.contains("- Rin came to visit. We talked"), "{facts}");
    }

    #[test]
    fn knows_the_days_to_come_by() {
        let day = |m, d| crate::dates::date(2026, m, d).expect("date");
        assert_eq!(occasion(day(12, 31), None), Some(Fits::NewYear));
        assert_eq!(occasion(day(5, 4), Some((5, 4))), Some(Fits::Birthday));
        assert_eq!(occasion(day(5, 5), Some((5, 4))), None);
    }
}
