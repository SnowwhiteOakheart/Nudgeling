//! What crosses its face in the middle of a sentence. The words tell: a
//! question raises a brow, an exclamation opens the face, a pause narrows the
//! eyes. Works for whatever is said, in every language it speaks.

use std::time::Duration;

use nudgeling_protocol::Expression;

/// Characters it says in a second, roughly; one of the Chinese, Japanese and
/// Korean scripts takes as long as [`WIDE`] others.
const PER_SECOND: f32 = 14.0;
const WIDE: f32 = 2.4;
/// Characters it says in a second at `pace` percent.
pub(crate) fn per_second(pace: u8) -> f32 {
    PER_SECOND * f32::from(pace.clamp(50, 200)) / 100.0
}

/// How long a character takes, compared with a letter.
pub(crate) const fn said(c: char) -> f32 {
    if c >= '\u{3040}' { WIDE } else { 1.0 }
}

/// Before the first and between two of them.
const LEAST_GAP: Duration = Duration::from_millis(900);
/// How long one shows.
pub const SHOWS: Duration = Duration::from_millis(1100);
/// More of them would be grimaces.
const MOST: usize = 3;

/// A face at some time in a sentence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nuance {
    /// After the sentence began.
    pub at: Duration,
    /// Which one.
    pub face: Expression,
    /// How strongly.
    pub weight: f32,
}

/// Those of `text`, said at `pace` percent. `cheeky`: it smirks a lot.
#[must_use]
pub fn of(text: &str, pace: u8, cheeky: bool) -> Vec<Nuance> {
    let mut found: Vec<Nuance> = Vec::new();
    let mut said = 0.0;
    let speed = per_second(pace);
    let mut before = ' ';
    for c in text.chars() {
        let face = match c {
            '?' | '？' => Some((Expression::Doubt, 0.7, 0.6)),
            '!' | '！' if cheeky => Some((Expression::Smirk, 0.7, 0.4)),
            '!' | '！' => Some((Expression::Surprised, 0.25, 0.4)),
            '…' => Some((Expression::Squint, 0.5, 0.0)),
            '.' if before == '.' => Some((Expression::Squint, 0.5, 0.0)),
            // Something is added: a small change is enough.
            ',' | '、' | '，' | ':' | '：' | '–' if cheeky => {
                Some((Expression::Smirk, 0.4, 0.0))
            }
            ',' | '、' | '，' | ':' | '：' | '–' => Some((Expression::Doubt, 0.35, 0.0)),
            _ => None,
        };
        if let Some((face, weight, sooner)) = face {
            // A question shows before its mark is reached.
            let at = Duration::from_secs_f32((said / speed - sooner).max(0.0));
            let last = found.last().map_or(Duration::ZERO, |n| n.at + SHOWS);
            if at >= last + LEAST_GAP && found.len() < MOST {
                found.push(Nuance { at, face, weight });
            }
        }
        if !c.is_whitespace() || !before.is_whitespace() {
            said += self::said(c);
        }
        before = c;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces(text: &str) -> Vec<Expression> {
        of(text, 100, false).into_iter().map(|n| n.face).collect()
    }

    #[test]
    fn the_words_move_its_face() {
        assert_eq!(
            faces("Ich war heute angeln, und willst du wissen, was da an der Leine hing?"),
            [Expression::Doubt, Expression::Doubt]
        );
        assert_eq!(
            faces("Das glaubst du mir bestimmt nie!"),
            [Expression::Surprised]
        );
        assert_eq!(
            faces("今日はとてもいい天気ですね。散歩に行きませんか？"),
            [Expression::Doubt]
        );
        assert_eq!(faces("Hm, ja."), [], "too short for that");
        assert_eq!(faces(&"Und dann, ".repeat(40)).len(), MOST);
    }

    #[test]
    fn the_cheeky_smirk_and_the_fast_are_faster() {
        let text = "Das hätte ich dir auch gleich sagen können!";
        let slow = of(text, 80, true);
        let fast = of(text, 120, true);
        assert_eq!(slow[0].face, Expression::Smirk);
        assert!(slow[0].at > fast[0].at);
    }
}
