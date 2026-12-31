//! Small wishes, one at a time. Granting one makes it happy and is good for
//! the bond; otherwise it is simply forgotten after a while.

use nudgeling_protocol::{Food, UiLanguage};
use serde::{Deserialize, Serialize};

use super::lines::Topic;
use super::needs::{Character as _, Levels, Taste, Temperament};
use crate::mood::XorShift;

/// It forgets a wish after this time.
const LASTS_MS: i64 = 60 * 60_000;
/// Shortest time between two wishes and how much longer it can be.
const PAUSE_MS: f32 = 40.0 * 60_000.0;
const MORE_PAUSE_MS: f32 = 60.0 * 60_000.0;
/// It does not start with a wish.
const FIRST_AFTER_MS: i64 = 15 * 60_000;

/// Something it would like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wish {
    /// To be petted.
    Petting,
    /// To talk.
    Talk,
    /// To play something.
    Play,
    /// To play hide and seek.
    Hide,
    /// This snack.
    Snack(Food),
}

impl Wish {
    /// How it asks for it.
    #[must_use]
    pub const fn topic(self) -> Topic {
        match self {
            Self::Petting => Topic::WishPetting,
            Self::Talk => Topic::WishTalk,
            Self::Play => Topic::WishPlay,
            Self::Hide => Topic::WishHide,
            Self::Snack(Food::Apple) => Topic::WishApple,
            Self::Snack(Food::Cake) => Topic::WishCake,
            Self::Snack(Food::Onigiri) => Topic::WishOnigiri,
            Self::Snack(Food::Tea) => Topic::WishTea,
        }
    }

    /// Name for the menu.
    #[must_use]
    pub const fn name(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Petting => language.pick("gestreichelt werden", "to be petted", "被摸摸头"),
            Self::Talk => language.pick("mit dir reden", "to talk with you", "和你聊天"),
            Self::Play => language.pick("mit dir spielen", "to play with you", "和你一起玩"),
            Self::Hide => language.pick("Verstecken spielen", "to play hide and seek", "玩捉迷藏"),
            Self::Snack(Food::Apple) => language.pick("einen Apfel", "an apple", "一个苹果"),
            Self::Snack(Food::Cake) => {
                language.pick("ein Stück Kuchen", "a piece of cake", "一块蛋糕")
            }
            Self::Snack(Food::Onigiri) => language.pick("ein Onigiri", "a rice ball", "一个饭团"),
            Self::Snack(Food::Tea) => language.pick("eine Tasse Tee", "a cup of tea", "一杯茶"),
        }
    }

    /// The same where nobody can talk to it or look for it.
    #[must_use]
    pub(super) const fn on_phone(self) -> Self {
        match self {
            Self::Talk => Self::Petting,
            Self::Hide => Self::Play,
            other => other,
        }
    }

    /// Whether `deed` is what it wished for. Hide and seek is a game, too.
    const fn is_granted_by(self, deed: Self) -> bool {
        match (self, deed) {
            (Self::Petting, Self::Petting)
            | (Self::Talk, Self::Talk)
            | (Self::Play, Self::Play | Self::Hide)
            | (Self::Hide, Self::Hide) => true,
            (Self::Snack(wanted), Self::Snack(got)) => wanted as u8 == got as u8,
            _ => false,
        }
    }

    /// Out of its needs.
    fn think_of(levels: Levels, temperament: Temperament, rng: &mut XorShift) -> Self {
        let snack = *[Food::Apple, Food::Cake, Food::Onigiri, Food::Tea]
            .iter()
            .filter(|f| temperament.taste(**f, &[]) != Taste::Disliked)
            .max_by_key(|f| {
                let favorite = temperament.taste(**f, &[]) == Taste::Favorite;
                let share = rng.next_f32() + if favorite { 0.4 } else { 0.0 };
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let order = (share * 1000.0) as u32;
                order
            })
            .unwrap_or(&Food::Apple);
        let options = [
            (Self::Petting, levels.closeness),
            (Self::Talk, levels.closeness * 0.7),
            (Self::Play, levels.play),
            (Self::Hide, levels.play * 0.6),
            (Self::Snack(snack), levels.food * 1.3),
        ];
        let mut roll = rng.next_f32() * options.iter().map(|(_, w)| w + 0.05).sum::<f32>();
        options
            .iter()
            .find(|(_, w)| {
                roll -= w + 0.05;
                roll < 0.0
            })
            .map_or(Self::Petting, |(wish, _)| *wish)
    }
}

/// The current wish and when the next one may come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Wishes {
    /// The wish and until when it lasts.
    current: Option<(Wish, i64)>,
    next_ms: i64,
}

impl Wishes {
    /// What it wishes for.
    #[must_use]
    pub fn current(&self, now_ms: i64) -> Option<Wish> {
        self.current
            .filter(|(_, until)| (now_ms..=now_ms + LASTS_MS).contains(until))
            .map(|(wish, _)| wish)
    }

    /// A new wish, if it is time for one.
    pub(super) fn think(
        &mut self,
        now_ms: i64,
        levels: Levels,
        temperament: Temperament,
        rng: &mut XorShift,
    ) -> Option<Wish> {
        if self.current(now_ms).is_some() {
            return None;
        }
        self.current = None;
        if self.next_ms == 0 {
            self.next_ms = now_ms + FIRST_AFTER_MS;
        }
        if now_ms < self.next_ms {
            return None;
        }
        let wish = Wish::think_of(levels, temperament, rng);
        self.current = Some((wish, now_ms + LASTS_MS));
        #[allow(clippy::cast_possible_truncation)]
        let pause = (PAUSE_MS + MORE_PAUSE_MS * rng.next_f32()) as i64;
        self.next_ms = now_ms + pause;
        Some(wish)
    }

    /// It wishes for this from now on, whatever it wanted before.
    pub(super) fn wants(&mut self, now_ms: i64, wish: Wish) {
        self.current = Some((wish, now_ms + LASTS_MS));
    }

    /// The user did `deed`; `true` if that was the wish.
    pub(super) fn grant(&mut self, now_ms: i64, deed: Wish) -> bool {
        let granted = self
            .current(now_ms)
            .is_some_and(|wish| wish.is_granted_by(deed));
        if granted {
            self.current = None;
        }
        granted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::needs::Needs;

    const MIN: i64 = 60_000;

    #[test]
    fn one_wish_at_a_time_that_fades() {
        let (mut wishes, mut rng) = (Wishes::default(), XorShift::new(4));
        let levels = Needs::default().levels;
        let mut made = Vec::new();
        for m in 1..=600 {
            if let Some(wish) = wishes.think(m * MIN, levels, Temperament::Curious, &mut rng) {
                assert_eq!(wishes.current(m * MIN), Some(wish));
                made.push(m);
            }
        }
        assert!((5..=14).contains(&made.len()), "{made:?}");
        assert!(made[0] >= 15 && made.windows(2).all(|m| m[1] - m[0] >= 40));
        assert_eq!(wishes.current(5000 * MIN), None, "forgotten");
    }

    #[test]
    fn only_the_right_thing_grants_it() {
        let mut wishes = Wishes {
            current: Some((Wish::Snack(Food::Cake), 60 * MIN)),
            next_ms: 90 * MIN,
        };
        assert!(!wishes.grant(10 * MIN, Wish::Snack(Food::Apple)));
        assert!(!wishes.grant(10 * MIN, Wish::Petting));
        assert!(wishes.grant(10 * MIN, Wish::Snack(Food::Cake)));
        assert!(!wishes.grant(10 * MIN, Wish::Snack(Food::Cake)), "once");
        wishes.current = Some((Wish::Play, 60 * MIN));
        assert!(wishes.grant(10 * MIN, Wish::Hide), "that is playing, too");
    }

    #[test]
    fn hungry_it_wants_to_eat() {
        let mut rng = XorShift::new(9);
        let levels = Levels {
            food: 1.0,
            play: 0.0,
            closeness: 0.0,
            ..Needs::default().levels
        };
        let snacks = (0..200)
            .filter(|_| {
                let wish = Wish::think_of(levels, Temperament::Lazy, &mut rng);
                assert_ne!(wish, Wish::Snack(Food::Apple), "it does not like them");
                matches!(wish, Wish::Snack(_))
            })
            .count();
        assert!(snacks > 140, "{snacks}");
    }
}
