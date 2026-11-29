//! Developer console: line-based commands typed into the daemon's stdin
//! (and later re-used as the target of LLM tool calls).

use std::time::Duration;

use nudgeling_protocol::{Expression, HorizontalDirection, LookTarget};

use crate::actions::InteractionKind;

/// Help text printed by `help`.
pub const HELP: &str = "\
commands:
  windows                                   list visible windows
  push <left|right> <px> [ms] <title...>    push window whose title contains <title>
  pull <left|right> <px> [ms] <title...>    pull window whose title contains <title>
  expr <neutral|happy|angry|sad|relaxed|surprised|strain|focused> [weight]
  look <cursor|user|forward>
  mood                                      print current mood
  say <text>                                talk to the buddy (voice loop)
  quit                                      shut down";

/// A parsed console command.
#[derive(Debug, Clone, PartialEq)]
pub enum ConsoleCommand {
    /// Print help.
    Help,
    /// List windows.
    Windows,
    /// Window interaction.
    Interact {
        /// Push or pull.
        kind: InteractionKind,
        /// Direction.
        direction: HorizontalDirection,
        /// Distance in pixels.
        distance_px: i32,
        /// Duration.
        duration: Duration,
        /// Case-insensitive title substring.
        title: String,
    },
    /// Set expression.
    Expression {
        /// Preset.
        expression: Expression,
        /// Weight.
        weight: f32,
    },
    /// Change gaze.
    Look(LookTarget),
    /// Talk to the buddy.
    Say(String),
    /// Print mood.
    Mood,
    /// Exit.
    Quit,
}

/// Console parse error (human readable).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ParseError(String);

fn err<T>(msg: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(msg.into()))
}

fn parse_direction(s: &str) -> Result<HorizontalDirection, ParseError> {
    match s.to_ascii_lowercase().as_str() {
        "left" | "l" | "links" => Ok(HorizontalDirection::Left),
        "right" | "r" | "rechts" => Ok(HorizontalDirection::Right),
        other => err(format!("unknown direction '{other}'")),
    }
}

fn parse_expression(s: &str) -> Result<Expression, ParseError> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "neutral" => Expression::Neutral,
        "happy" => Expression::Happy,
        "angry" => Expression::Angry,
        "sad" => Expression::Sad,
        "relaxed" => Expression::Relaxed,
        "surprised" => Expression::Surprised,
        "strain" => Expression::Strain,
        "focused" => Expression::Focused,
        "blink" => Expression::Blink,
        other => return err(format!("unknown expression '{other}'")),
    })
}

/// Parses one console line. Empty lines yield `Ok(None)`.
///
/// # Errors
/// [`ParseError`] with a human-readable message.
pub fn parse(line: &str) -> Result<Option<ConsoleCommand>, ParseError> {
    let mut words = line.split_whitespace();
    let Some(head) = words.next() else {
        return Ok(None);
    };
    let rest: Vec<&str> = words.collect();
    let cmd = match head.to_ascii_lowercase().as_str() {
        "help" | "?" => ConsoleCommand::Help,
        "windows" | "ls" => ConsoleCommand::Windows,
        "mood" => ConsoleCommand::Mood,
        "say" => {
            if rest.is_empty() {
                return err("usage: say <text>");
            }
            ConsoleCommand::Say(rest.join(" "))
        }
        "quit" | "exit" => ConsoleCommand::Quit,
        "push" | "pull" => {
            let kind = if head.eq_ignore_ascii_case("push") {
                InteractionKind::Push
            } else {
                InteractionKind::Pull
            };
            let [dir, px, tail @ ..] = rest.as_slice() else {
                return err(format!("usage: {head} <left|right> <px> [ms] <title...>"));
            };
            let direction = parse_direction(dir)?;
            let distance_px: i32 = px
                .parse()
                .map_err(|_| ParseError(format!("invalid distance '{px}'")))?;
            if !(1..=10_000).contains(&distance_px) {
                return err("distance must be 1..=10000 px");
            }
            let (duration, title_words) = match tail.split_first() {
                Some((ms, title)) if ms.parse::<u64>().is_ok() && !title.is_empty() => (
                    Duration::from_millis(ms.parse::<u64>().unwrap_or(1500).clamp(100, 30_000)),
                    title,
                ),
                _ => (Duration::from_millis(1500), tail),
            };
            if title_words.is_empty() {
                return err("missing window title");
            }
            ConsoleCommand::Interact {
                kind,
                direction,
                distance_px,
                duration,
                title: title_words.join(" "),
            }
        }
        "expr" => {
            let [name, tail @ ..] = rest.as_slice() else {
                return err("usage: expr <name> [weight]");
            };
            let weight = match tail.first() {
                Some(w) => w
                    .parse::<f32>()
                    .map_err(|_| ParseError(format!("invalid weight '{w}'")))?
                    .clamp(0.0, 1.0),
                None => 1.0,
            };
            ConsoleCommand::Expression {
                expression: parse_expression(name)?,
                weight,
            }
        }
        "look" => match rest.first().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("cursor") => ConsoleCommand::Look(LookTarget::Cursor),
            Some("user") => ConsoleCommand::Look(LookTarget::User),
            Some("forward") => ConsoleCommand::Look(LookTarget::Forward),
            _ => return err("usage: look <cursor|user|forward>"),
        },
        other => return err(format!("unknown command '{other}' (try 'help')")),
    };
    Ok(Some(cmd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_push_with_and_without_duration() {
        assert_eq!(
            parse("push right 400 Untitled - Notepad").expect("ok"),
            Some(ConsoleCommand::Interact {
                kind: InteractionKind::Push,
                direction: HorizontalDirection::Right,
                distance_px: 400,
                duration: Duration::from_millis(1500),
                title: "Untitled - Notepad".into(),
            })
        );
        assert_eq!(
            parse("pull links 200 900 editor").expect("ok"),
            Some(ConsoleCommand::Interact {
                kind: InteractionKind::Pull,
                direction: HorizontalDirection::Left,
                distance_px: 200,
                duration: Duration::from_millis(900),
                title: "editor".into(),
            })
        );
    }

    #[test]
    fn numeric_title_is_not_eaten_as_duration() {
        let Some(ConsoleCommand::Interact {
            title, duration, ..
        }) = parse("push right 100 2048").expect("ok")
        else {
            panic!("expected interact");
        };
        assert_eq!(title, "2048");
        assert_eq!(duration, Duration::from_millis(1500));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse("push up 10 x").is_err());
        assert!(parse("push right -5 x").is_err());
        assert!(parse("push right 10").is_err());
        assert!(parse("dance").is_err());
        assert_eq!(parse("   ").expect("ok"), None);
    }

    #[test]
    fn parses_expression_and_look() {
        assert_eq!(
            parse("expr strain 0.5").expect("ok"),
            Some(ConsoleCommand::Expression {
                expression: Expression::Strain,
                weight: 0.5
            })
        );
        assert_eq!(
            parse("look cursor").expect("ok"),
            Some(ConsoleCommand::Look(LookTarget::Cursor))
        );
    }
}
