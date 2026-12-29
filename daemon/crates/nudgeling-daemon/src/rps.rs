//! Rock-paper-scissors by voice or text.
//!
//! Runs without the model: it often made its hand up instead of calling a
//! tool, and got the rules wrong. The daemon hears the user's hand, draws the
//! buddy's and only tells the model how the round went.

use nudgeling_brain::companion::lines;
use nudgeling_protocol::{Hand, Language, PromptLanguage};

/// After a round, a hand named within this many turns starts the next one.
const PATIENCE: u8 = 2;
/// Who wins so many rounds wins the game.
const NEEDED: u8 = 2;
/// A next round is only a few words long ("Nochmal, ich nehme Stein").
const MAX_WORDS: usize = 6;

/// Each one beats the one before it, the first beats the last.
const HANDS: [Hand; 3] = [Hand::Rock, Hand::Paper, Hand::Scissors];

/// German, English or in the figure's language.
fn hand_from_word(word: &str, language: Language) -> Option<Hand> {
    match word {
        "stein" | "rock" => Some(Hand::Rock),
        "papier" | "paper" => Some(Hand::Paper),
        "schere" | "scissors" => Some(Hand::Scissors),
        _ => HANDS.into_iter().find(|h| hand_name(*h, language) == word),
    }
}

/// Fairly drawn; `None` without a source of randomness.
fn draw() -> Option<Hand> {
    loop {
        let mut byte = [0_u8];
        getrandom::fill(&mut byte).ok()?;
        // 255 of the 256 values divide evenly.
        if byte[0] < 255 {
            return Some(HANDS[usize::from(byte[0] % 3)]);
        }
    }
}

/// Its name.
#[must_use]
pub fn hand_name(hand: Hand, language: Language) -> &'static str {
    let lines = lines::of(language);
    match hand {
        Hand::Rock => &lines.rock,
        Hand::Paper => &lines.paper,
        Hand::Scissors => &lines.scissors,
    }
}

/// A played round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Round {
    /// The user's hand.
    pub user: Hand,
    /// The buddy's hand.
    pub buddy: Hand,
}

impl Round {
    /// The user shows `hand`; the buddy's is drawn.
    #[must_use]
    pub fn against(hand: Hand) -> Option<Self> {
        Some(Self {
            user: hand,
            buddy: draw()?,
        })
    }

    /// Who won; `None` = a draw.
    #[must_use]
    pub const fn user_won(self) -> Option<bool> {
        match (3 + self.user as u8 - self.buddy as u8) % 3 {
            0 => None,
            1 => Some(true),
            _ => Some(false),
        }
    }

    /// What the model has to know.
    #[must_use]
    pub fn note(self, language: Language) -> String {
        let prompts = language.of_prompts();
        let result = match self.user_won() {
            None => prompts.pick("unentschieden", "a draw"),
            Some(true) => prompts.pick(
                "der Nutzer hat gewonnen, du hast verloren",
                "the user won, you lost",
            ),
            Some(false) => prompts.pick(
                "du hast gewonnen, der Nutzer hat verloren",
                "you won, the user lost",
            ),
        };
        let (buddy, user) = (
            hand_name(self.buddy, language),
            hand_name(self.user, language),
        );
        match prompts {
            PromptLanguage::De => format!(
                "[Schere, Stein, Papier, eben gespielt: Du hast {buddy} gezeigt, der Nutzer {user}. \
                 Ergebnis: {result}. Sag genau das und reagiere kurz darauf.]"
            ),
            PromptLanguage::En => format!(
                "[Rock, paper, scissors, just played: you showed {buddy}, the user {user}. \
                 Result: {result}. Say exactly that and react to it briefly.]"
            ),
        }
    }
}

/// For the model when the game was named, but no hand yet.
#[must_use]
pub const fn invitation(language: Language) -> &'static str {
    language.of_prompts().pick(
        "[Schere, Stein, Papier: Frag den Nutzer nach seiner Hand. Deine wird danach ausgelost, \
         nenne also noch keine.]",
        "[Rock, paper, scissors: ask the user for their hand. Yours is drawn afterwards, so do not \
         name one yet.]",
    )
}

/// Listens for rounds.
#[derive(Debug, Default)]
pub struct Game {
    /// Turns left in which a hand counts without naming the game.
    open: u8,
    /// Rounds won in this game: by the user, by the buddy.
    wins: [u8; 2],
}

impl Game {
    /// Counts a round. Returns who has won how many, and whether the game is
    /// over; then the next one starts at zero.
    pub fn count(&mut self, round: Round) -> ([u8; 2], bool) {
        match round.user_won() {
            Some(true) => self.wins[0] += 1,
            Some(false) => self.wins[1] += 1,
            None => {}
        }
        let wins = self.wins;
        let is_over = wins.contains(&NEEDED);
        if is_over {
            self.over();
        }
        (wins, is_over)
    }

    /// They stopped playing.
    pub const fn over(&mut self) {
        self.wins = [0; 2];
        self.open = 0;
    }

    /// Whether the last text named the game without a hand.
    #[must_use]
    pub const fn waits_for_hand(&self) -> bool {
        self.open == PATIENCE
    }

    /// A hand counts from now on without naming the game.
    pub const fn invite(&mut self) {
        self.open = PATIENCE;
    }

    /// Plays a round if `text` names the user's hand in a game.
    pub fn hear(&mut self, text: &str, language: Language) -> Option<Round> {
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let (named, rest) = without_name(&words, language);
        if named {
            self.open = PATIENCE;
        } else {
            let was_open = self.open > 0 && words.len() <= MAX_WORDS;
            self.open = self.open.saturating_sub(1);
            if !was_open {
                return None;
            }
        }
        let mut hands = rest.iter().filter_map(|w| hand_from_word(w, language));
        let user = hands.next()?;
        if hands.any(|other| other != user) {
            return None;
        }
        self.open = PATIENCE;
        Round::against(user)
    }
}

/// Whether the game is named (its three words in a row, or "Schnick
/// Schnack"), and the words without that name.
fn without_name<'a>(words: &[&'a str], language: Language) -> (bool, Vec<&'a str>) {
    let is_name = |w: &[&str]| {
        let hand = |w: &&str| hand_from_word(w, language);
        let hands: Vec<Hand> = w.iter().filter_map(hand).collect();
        hands.len() == 3 && HANDS.iter().all(|h| hands.contains(h))
    };
    if let Some(at) = words.windows(3).position(is_name) {
        return (true, [&words[..at], &words[at + 3..]].concat());
    }
    let named = words.windows(2).any(|w| w == ["schnick", "schnack"]);
    (named, words.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(game: &mut Game, text: &str) -> Option<Hand> {
        game.hear(text, Language::De).map(|round| round.user)
    }

    #[test]
    fn knows_the_hands_of_its_language() {
        let mut game = Game::default();
        let hand = |game: &mut Game, text, language| game.hear(text, language).map(|r| r.user);
        assert_eq!(
            hand(&mut game, "Rock, paper, scissors: rock!", Language::En),
            Some(Hand::Rock)
        );
        let french = "Pierre, feuille, ciseaux ! Je prends feuille";
        assert_eq!(hand(&mut game, french, Language::Fr), Some(Hand::Paper));
        assert_eq!(hand(&mut Game::default(), french, Language::De), None);
    }

    #[test]
    fn hears_the_hand_only_in_a_game() {
        let mut game = Game::default();
        assert_eq!(heard(&mut game, "Ich brauche Papier."), None);
        assert_eq!(heard(&mut game, "Spielen wir Schere, Stein, Papier?"), None);
        assert!(game.waits_for_hand());
        assert_eq!(heard(&mut game, "Ich nehme Stein."), Some(Hand::Rock));
        assert_eq!(heard(&mut game, "Nochmal: Schere!"), Some(Hand::Scissors));
        assert_eq!(heard(&mut game, "Schere oder Stein?"), None);
        assert!(!game.waits_for_hand());
        assert_eq!(heard(&mut game, "Das war lustig."), None);
        assert_eq!(heard(&mut game, "Papier"), None, "the game is over");
        assert_eq!(
            heard(&mut game, "Schere Stein Papier, ich nehme Papier"),
            Some(Hand::Paper)
        );
        let long = "Kannst du mir sagen, wo ich gutes Papier für meinen Drucker kaufe?";
        assert_eq!(heard(&mut game, long), None);
    }

    #[test]
    fn two_rounds_win_the_game() {
        let mut game = Game::default();
        let round = |user| Round {
            user,
            buddy: Hand::Rock,
        };
        assert_eq!(game.count(round(Hand::Paper)), ([1, 0], false));
        assert_eq!(game.count(round(Hand::Rock)), ([1, 0], false));
        assert_eq!(game.count(round(Hand::Scissors)), ([1, 1], false));
        assert_eq!(game.count(round(Hand::Paper)), ([2, 1], true));
        assert_eq!(game.count(round(Hand::Rock)), ([0, 0], false));
    }

    #[test]
    fn results_and_luck_are_fair() {
        use Hand::{Paper, Rock, Scissors};
        for (user, buddy, result) in [
            (Rock, Scissors, "der Nutzer hat gewonnen"),
            (Paper, Rock, "der Nutzer hat gewonnen"),
            (Scissors, Paper, "der Nutzer hat gewonnen"),
            (Rock, Paper, "du hast gewonnen"),
            (Paper, Scissors, "du hast gewonnen"),
            (Scissors, Rock, "du hast gewonnen"),
            (Rock, Rock, "unentschieden"),
        ] {
            let note = Round { user, buddy }.note(Language::De);
            assert!(note.contains(&format!("Ergebnis: {result}")), "{note}");
        }
        let drawn: Vec<Hand> = (0..3000).filter_map(|_| draw()).collect();
        for hand in HANDS {
            let share = drawn.iter().filter(|h| **h == hand).count();
            assert!((800..1200).contains(&share), "{hand:?}: {share}");
        }
    }
}
