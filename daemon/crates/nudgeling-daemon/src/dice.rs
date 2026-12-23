//! Tossing a coin and rolling dice by voice or text. The model would only
//! make a result up; here it is drawn, and the model is told.

use nudgeling_protocol::Gesture;

const MAX_DICE: usize = 6;
const NUMBERS: [&str; MAX_DICE] = ["ein", "zwei", "drei", "vier", "fünf", "sechs"];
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
fn wish(text: &str) -> Option<usize> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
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
    /// Throws if the user asked for it.
    #[must_use]
    pub fn hear(text: &str) -> Option<Self> {
        Some(match wish(text)? {
            0 => Self::Coin(roll()? % 2 == 0),
            dice => Self::Dice((0..dice).map(|_| roll()).collect::<Option<_>>()?),
        })
    }

    fn result(&self) -> String {
        match self {
            Self::Coin(true) => "Kopf".into(),
            Self::Coin(false) => "Zahl".into(),
            Self::Dice(dice) => {
                let each: Vec<String> = dice.iter().map(u8::to_string).collect();
                match dice.len() {
                    1 => each.concat(),
                    _ => {
                        let sum: u32 = dice.iter().copied().map(u32::from).sum();
                        format!("{}, zusammen {sum}", each.join(" und "))
                    }
                }
            }
        }
    }

    /// What the model has to know.
    #[must_use]
    pub fn note(&self) -> String {
        let what = match self {
            Self::Coin(_) => "eine Münze geworfen",
            Self::Dice(_) => "gewürfelt",
        };
        let result = self.result();
        format!("[Du hast gerade {what}. Ergebnis: {result}. Sag genau dieses Ergebnis, kurz.]")
    }

    /// The same for the speech bubble, always right.
    #[must_use]
    pub fn bubble(&self) -> String {
        match self {
            Self::Coin(_) => format!("🪙 {}!", self.result()),
            Self::Dice(_) => format!("🎲 {}!", self.result()),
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
            assert_eq!(wish(text), dice, "{text}");
        }
    }

    #[test]
    fn tells_what_fell() {
        assert!(
            Throw::Dice(vec![2, 5])
                .note()
                .contains("2 und 5, zusammen 7")
        );
        assert_eq!(Throw::Coin(false).bubble(), "🪙 Zahl!");
        assert_eq!(Throw::Dice(vec![6, 6]).gesture(), Some(Gesture::Cheer));
        for _ in 0..50 {
            let Some(Throw::Dice(dice)) = Throw::hear("Wirf sechs Würfel") else {
                panic!("dice");
            };
            assert!(dice.len() == 6 && dice.iter().all(|d| (1..=6).contains(d)));
        }
    }
}
