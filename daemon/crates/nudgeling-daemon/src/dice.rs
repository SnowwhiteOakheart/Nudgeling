//! Tossing a coin and rolling dice by voice or text. The model would only
//! make a result up; here it is drawn, and the model is told. Understands
//! German and, unless the figure speaks German, English.

use nudgeling_brain::companion::lines::{self, Topic, fill};
use nudgeling_protocol::{DaemonToStage, Gesture, Language, PromptLanguage, Shown};

const MAX_DICE: usize = 6;
const NUMBERS: [&str; MAX_DICE] = ["ein", "zwei", "drei", "vier", "fünf", "sechs"];
const NUMBERS_EN: [&str; MAX_DICE] = ["one", "two", "three", "four", "five", "six"];
/// Longer sentences only mention a coin or a die.
const MAX_WORDS: usize = 9;

/// What fell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Throw {
    /// `true` = heads.
    Coin(bool),
    /// One number for each die.
    Dice(Vec<u8>),
}

/// How many dice the user wants thrown (0 = a coin), if any.
fn wish(text: &str, language: Language) -> Option<usize> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let english = || match language {
        // "Die" is a German article.
        Language::De => None,
        _ => english_wish(&words),
    };
    german_wish(&words).or_else(english)
}

fn english_wish(words: &[&str]) -> Option<usize> {
    let has = |options: &[&str]| words.iter().any(|w| options.contains(w));
    let no_request = [
        "not", "don", "never", "have", "had", "did", "why", "how", "who",
    ];
    if words.len() > MAX_WORDS || has(&no_request) {
        return None;
    }
    if (has(&["coin"]) && has(&["flip", "toss", "throw"])) || (has(&["heads"]) && has(&["tails"])) {
        return Some(0);
    }
    if !has(&["die", "dice"]) || !has(&["roll", "throw", "toss"]) {
        return None;
    }
    // Not the six of "a six-sided die".
    let counts = |i: usize| words.get(i + 1) != Some(&"sided");
    let number = words.iter().enumerate().find_map(|(i, word)| {
        let spoken = NUMBERS_EN.iter().position(|n| n == word).map(|n| n + 1);
        let written = word.parse().ok().filter(|n| (1..=MAX_DICE).contains(n));
        spoken.or(written).filter(|_| counts(i))
    });
    Some(number.unwrap_or(1))
}

fn german_wish(words: &[&str]) -> Option<usize> {
    let has = |options: &[&str]| words.iter().any(|w| options.contains(w));
    // "Ich habe gewürfelt", "nicht würfeln" and the like are no requests.
    if words.len() > MAX_WORDS || has(&["nicht", "kein", "keine", "habe", "hab", "warum", "wie"]) {
        return None;
    }
    let throws = has(&["wirf", "werfe", "werfen", "wirfst", "schmeiß"]);
    let coin = has(&["münze", "geldstück", "münzwurf"]);
    if (coin && throws) || has(&["münzwurf"]) || (has(&["kopf"]) && has(&["zahl"])) {
        return Some(0);
    }
    let rolls = has(&["würfel", "würfle", "würfeln", "würfelst"]);
    // "Würfel" is the thing as well as the order.
    let ordered = throws
        || has(&["würfle", "würfeln", "würfelst"])
        || words.first() == Some(&"würfel")
        || (rolls && has(&["mal", "bitte", "nochmal"]));
    (rolls && ordered).then(|| {
        words
            .iter()
            .find_map(|word| {
                let spoken = NUMBERS.iter().position(|n| {
                    let ending = word.strip_prefix(n);
                    ending.is_some_and(|e| matches!(e, "" | "en" | "em" | "e"))
                });
                let written = word.parse().ok().filter(|n| (1..=MAX_DICE).contains(n));
                spoken.map(|i| i + 1).or(written)
            })
            .unwrap_or(1)
    })
}

/// 1 to 6, fairly drawn; `None` without a source of randomness.
fn roll() -> Option<u8> {
    let mut byte = [0_u8];
    loop {
        getrandom::fill(&mut byte).ok()?;
        // 252 is the last multiple of 6: beyond it low numbers came more often.
        if byte[0] < 252 {
            return Some(byte[0] % 6 + 1);
        }
    }
}

impl Throw {
    /// Throws if the user asked a figure that speaks `language` for it.
    #[must_use]
    pub fn hear(text: &str, language: Language) -> Option<Self> {
        match wish(text, language)? {
            0 => Self::coin(),
            dice => Self::dice(dice),
        }
    }

    /// Tosses a coin; `None` without a source of randomness.
    #[must_use]
    pub fn coin() -> Option<Self> {
        Some(Self::Coin(roll()? % 2 == 0))
    }

    /// Rolls this many dice; `None` without a source of randomness.
    #[must_use]
    pub fn dice(count: usize) -> Option<Self> {
        Some(Self::Dice(
            (0..count).map(|_| roll()).collect::<Option<_>>()?,
        ))
    }

    fn result(&self, language: Language) -> String {
        let lines = lines::of(language);
        match self {
            Self::Coin(true) => lines.heads.clone(),
            Self::Coin(false) => lines.tails.clone(),
            Self::Dice(dice) => {
                let each: Vec<String> = dice.iter().map(u8::to_string).collect();
                match dice.len() {
                    1 => each.concat(),
                    _ => {
                        let sum: u32 = dice.iter().copied().map(u32::from).sum();
                        let dice = each.join(&lines.and);
                        fill(
                            &lines.dice_sum,
                            &[("{dice}", &dice), ("{sum}", &sum.to_string())],
                        )
                    }
                }
            }
        }
    }

    /// What the model has to know.
    #[must_use]
    pub fn note(&self, language: Language) -> String {
        let prompts = language.of_prompts();
        let what = match self {
            Self::Coin(_) => prompts.pick("eine Münze geworfen", "tossed a coin"),
            Self::Dice(_) => prompts.pick("gewürfelt", "rolled the dice"),
        };
        let result = self.result(language);
        match prompts {
            PromptLanguage::De => format!(
                "[Du hast gerade {what}. Ergebnis: {result}. Sag genau dieses Ergebnis in \
                 einem kurzen Satz.]"
            ),
            PromptLanguage::En => {
                format!(
                    "[You just {what}. Result: {result}. Say exactly this result in one short sentence.]"
                )
            }
        }
    }

    /// What the figure says about it.
    #[must_use]
    pub fn topic(&self) -> Topic {
        match self {
            Self::Coin(_) => Topic::CoinShows,
            Self::Dice(dice) if dice.len() == 1 => Topic::DieShows,
            Self::Dice(_) => Topic::DiceShow,
        }
    }

    /// Puts the result into a line about [`Self::topic`].
    #[must_use]
    pub fn told(&self, line: &str, language: Language) -> String {
        let result = self.result(language);
        let place = match self.topic() {
            Topic::CoinShows => "{side}",
            Topic::DieShows => "{n}",
            _ => "{dice}",
        };
        fill(line, &[(place, &result)])
    }

    /// The picture that goes with it, and what the stage reports afterwards.
    #[must_use]
    pub fn picture(&self) -> (DaemonToStage, Shown) {
        match self {
            Self::Coin(heads) => (DaemonToStage::TossCoin { heads: *heads }, Shown::Coin),
            Self::Dice(dice) => {
                let numbers = dice.clone();
                (DaemonToStage::RollDice { numbers }, Shown::Dice)
            }
        }
    }

    /// Goes with it.
    #[must_use]
    pub fn gesture(&self) -> Option<Gesture> {
        let is_best = matches!(self, Self::Dice(dice) if dice.iter().all(|d| *d == 6));
        is_best.then_some(Gesture::Cheer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_what_to_throw() {
        for (text, dice) in [
            ("Wirf mal eine Münze!", Some(0)),
            ("Kopf oder Zahl?", Some(0)),
            ("Würfel mal bitte", Some(1)),
            ("Kannst du würfeln?", Some(1)),
            ("Wirf zwei Würfel", Some(2)),
            ("Würfle mit 3 Würfeln", Some(3)),
            ("Ich habe heute eine Münze gefunden", None),
            ("Das ist ein Würfel", None),
            ("Wie wirft man eine Münze?", None),
            ("Bitte nicht würfeln", None),
            ("Wirf das Fenster nach rechts", None),
        ] {
            assert_eq!(wish(text, Language::De), dice, "{text}");
        }
    }

    #[test]
    fn understands_english() {
        for (text, dice) in [
            ("Flip a coin!", Some(0)),
            ("Heads or tails?", Some(0)),
            ("Can you roll the dice?", Some(1)),
            ("Roll two dice, please", Some(2)),
            ("Throw 3 dice", Some(3)),
            ("Roll a six-sided die", Some(1)),
            ("Würfel mal bitte", Some(1)),
            ("Don't roll the dice", None),
            ("I found a coin today", None),
            ("Did you flip the coin?", None),
        ] {
            assert_eq!(wish(text, Language::En), dice, "{text}");
        }
        assert_eq!(wish("Roll die Decke auf", Language::De), None);
    }

    #[test]
    fn tells_what_fell() {
        let dice = Throw::Dice(vec![2, 5]);
        assert!(dice.note(Language::De).contains("2 und 5, zusammen 7"));
        assert!(dice.note(Language::Fr).contains("2 et 5, 7 au total"));
        for throw in [Throw::Coin(false), Throw::Dice(vec![4]), dice] {
            for language in Language::ALL {
                for line in lines::of(language).all_about(throw.topic()) {
                    let told = throw.told(line, language);
                    assert!(!told.contains('{'), "{told}");
                    assert!(told.contains(&throw.result(language)), "{told}");
                }
            }
        }
        assert_eq!(Throw::Dice(vec![6, 6]).gesture(), Some(Gesture::Cheer));
        for _ in 0..50 {
            let Some(Throw::Dice(dice)) = Throw::hear("Wirf sechs Würfel", Language::De) else {
                panic!("dice");
            };
            assert!(dice.len() == 6 && dice.iter().all(|d| (1..=6).contains(d)));
        }
    }
}
