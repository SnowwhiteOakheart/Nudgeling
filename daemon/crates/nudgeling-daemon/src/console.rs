//! Developer console: line-based commands typed into the daemon's stdin
//! (and later re-used as the target of LLM tool calls).

use std::time::Duration;

use nudgeling_brain::companion::alarms::{AlarmWish, ClockTime, parse_minutes, parse_seconds};
use nudgeling_brain::companion::needs::Lounge;
use nudgeling_brain::companion::recurrence::Repeat;
use nudgeling_protocol::{Descent, Expression, Gesture, HorizontalDirection, LookTarget};

use crate::actions::InteractionKind;

/// Help text printed by `help`.
pub const HELP: &str = "\
commands:
  windows                                   list visible windows
  push <left|right> <px> [ms] <title...>    push window whose title contains <title>
  pull <left|right> <px> [ms] <title...>    pull window whose title contains <title>
  grow | shrink <title...>                  make that window bigger or smaller
  nudge [push|squeeze|peek]                 do now what it does to windows when it is bored
  expr <neutral|happy|angry|sad|relaxed|surprised|strain|focused|
        sparkle|love|dizzy|pout|weep|gloom> [weight]
  look <cursor|user|forward>
  gesture <wave|stretch|cheer|flinch|sulk|nuzzle|yawn|rub_eyes|bow|heart|think|sigh|dance|
           raise_right_arm|raise_left_arm|raise_arms|point_left|point_right|nod|shake_head|
           clap|shrug|crouch|jump|turn_around|push_away|fling_away|shiver|fan|shelter|
           raise_right_leg|raise_left_leg|push_ups|show_back|face_user|turn_left|turn_right|
           tilt_head_left|tilt_head_right|look_up|look_down|look_left|look_right|circle_head|sway_hips|
           circle_hips|circle_shoulders|bend_sideways|touch_toes|wiggle_fingers|kick|
           pirouette|backflip|frontflip|handstand|handstand_front|handstand_side|cartwheel|
           touch_nose|finger_to_lips|touch_cheeks|touch_ears|cover_eyes|touch_head|
           touch_belly|touch_shoulders|touch_knees|touch_arm|touch_hands|touch_neck|
           touch_thighs|rub_bottom|hands_on_hips|thumbs_up|victory|check_time|
           drink_water|look_afar|brush_hair|rest_chin|knock_glass|breathe_glass|
           stick_out_tongue|pull_eyelid|make_face|roll_eyes|facepalm|noble_laugh|poke_fingers>
  sit [title...]                            sit down on a window
  ladder                                    climb onto a window with a ladder
  rest <belly|ground|floor|beside>          lie on a window or the floor, or sit or stand against its side
  rest <flat|front|side|away>               lie on the floor on its back, belly or side
  rest <meditation|yoga>                    do that on the floor
  stand                                     get up from it
  peek                                      hide behind a window and look over it
  corner                                    look in from a corner with a giant head
  icon                                      play with an icon of the desktop
  ragdoll <on|off>                          tumble physically when dropped
  explore [down|jump|climb|rope]            walk around on the window it sits on
  lean <on|off>                             leaner renderer, restarts the stage
  nudges [on|off]                           may push a window when bored; alone: what holds it back
  mic <on|off>                              open or close the microphone
  quiet <HH:MM> <HH:MM>                     from when to when it does nothing unasked
  memories                                  the last things it remembers, with numbers
  forget <number>                           delete one of them for good
  audit                                     what the model did lately
  mood                                      print current mood
  bond                                      print bond, habits and needs
  alarm <minutes>|<seconds>s [text...]      timer, e.g. alarm 25 Tee, alarm 30s
  alarm [daily] <HH:MM> [text...]           alarm at a time of day
  alarms                                    list alarms
  alarm cancel <number>                     remove an alarm
  pomodoro <start|stop>                     25 min work, 5 min break, ...
  hide | show                               put the figure away, let it come back
  mute <on|off>                             only write instead of speaking
  backup                                    copy the memory now
  backups                                   list the copies
  restore <file>                            go back to a copy; starts again
  pair                                      show a code for a phone, or stop waiting for one
  devices                                   list paired phones
  unpair <number>                           separate one of them
  say <text>                                talk to the buddy (voice loop)
  quit                                      shut down";

/// What it should do on the window it sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExploreWish {
    /// As it feels.
    Any,
    /// Get down, in this way or as it feels.
    Down(Option<Descent>),
}

/// How it seeks attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attention {
    /// Pushes a window a little.
    Push,
    /// Makes one narrower for a minute.
    Squeeze,
    /// Looks over the edge of one.
    Peek,
}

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
    /// Seeks attention now, whatever holds it back.
    Nudge(Option<Attention>),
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
    /// Play a gesture.
    Gesture(Gesture),
    /// Sit down on the window with this title, or on any.
    Sit(Option<String>),
    /// Walk around on the window it sits on.
    Explore(ExploreWish),
    /// Get up from the window.
    Stand,
    /// Show the latest tool calls.
    Audit,
    /// Print the newest memories.
    Memories,
    /// Delete a memory.
    Forget(i64),
    /// Switch ragdoll falls on or off.
    Ragdoll(bool),
    /// Allow pushing windows unasked, or tell what holds it back.
    Nudges(Option<bool>),
    /// Lie down on a window or lean against one.
    Lounge(Lounge),
    /// Climb onto a window with a ladder.
    Ladder,
    /// Hide behind a window and peek over its edge.
    Peek,
    /// Play with an icon of the desktop.
    Icon,
    /// Look in from a corner of the screen with a very large head.
    Corner,
    /// Open or close the microphone.
    Microphone(bool),
    /// Switch the leaner renderer on or off; restarts the stage.
    LeanGraphics(bool),
    /// Quiet hours in minutes of the day.
    Quiet(u16, u16),
    /// Set an alarm.
    Alarm {
        /// When.
        wish: AlarmWish,
        /// What to say.
        text: String,
    },
    /// List alarms.
    Alarms,
    /// Remove an alarm by number.
    CancelAlarm(u32),
    /// Start (`true`) or stop the pomodoro.
    Pomodoro(bool),
    /// Hide the figure (`true`) or let it come back.
    Hide(bool),
    /// Wait for a new device, or not any more.
    Pair,
    /// List the paired ones.
    Devices,
    /// Separate one of them.
    Unpair(usize),
    /// Only write.
    Mute(bool),
    /// Copy the memory.
    BackUp,
    /// List the copies of the memory.
    Backups,
    /// Go back to the copy with this file name.
    Restore(String),
    /// Print bond, habits and needs.
    Bond,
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
        "blush" => Expression::Blush,
        "sparkle" => Expression::Sparkle,
        "love" => Expression::Love,
        "dizzy" => Expression::Dizzy,
        "pout" => Expression::Pout,
        "weep" => Expression::Weep,
        "gloom" => Expression::Gloom,
        other => return err(format!("unknown expression '{other}'")),
    })
}

/// Reads a gesture by its wire name.
#[must_use]
pub fn parse_gesture(name: &str) -> Option<Gesture> {
    serde_json::from_value(name.to_ascii_lowercase().into()).ok()
}

fn parse_alarm(words: &[&str]) -> Result<ConsoleCommand, ParseError> {
    const USAGE: &str = "usage: alarm <minutes>|<seconds>s|[daily] <HH:MM>|every <minutes> [text...] | alarm cancel <number>";
    let (daily, words) = match words {
        ["cancel", id] => {
            return id
                .parse()
                .map(ConsoleCommand::CancelAlarm)
                .map_err(|_| ParseError(format!("invalid alarm number '{id}'")));
        }
        ["every", time, text @ ..] => {
            let minutes = parse_minutes(time).ok_or_else(|| ParseError(USAGE.to_owned()))?;
            return Ok(ConsoleCommand::Alarm {
                wish: AlarmWish::Every { minutes },
                text: text.join(" "),
            });
        }
        ["daily", rest @ ..] => (true, rest),
        _ => (false, words),
    };
    let [time, text @ ..] = words else {
        return err(USAGE);
    };
    let clock = time.contains(':').then(|| ClockTime::parse(time)).flatten();
    let wish = match (clock, parse_seconds(time)) {
        (Some(clock), _) => AlarmWish::At {
            clock,
            repeat: if daily { Repeat::Daily } else { Repeat::Once },
        },
        (None, Some(seconds)) if !daily && !time.contains(':') => AlarmWish::In { seconds },
        _ => return err(USAGE),
    };
    Ok(ConsoleCommand::Alarm {
        wish,
        text: text.join(" "),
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
        "bond" => ConsoleCommand::Bond,
        "sit" => ConsoleCommand::Sit((!rest.is_empty()).then(|| rest.join(" "))),
        "explore" => ConsoleCommand::Explore(match rest.as_slice() {
            [] => ExploreWish::Any,
            ["down"] => ExploreWish::Down(None),
            ["jump"] => ExploreWish::Down(Some(Descent::Jump)),
            ["climb"] => ExploreWish::Down(Some(Descent::Climb)),
            ["rope"] => ExploreWish::Down(Some(Descent::Rope)),
            _ => return err("usage: explore [down|jump|climb|rope]"),
        }),
        "rest" => ConsoleCommand::Lounge(match rest.as_slice() {
            ["belly"] => Lounge::Belly,
            ["ground"] => Lounge::Ground,
            ["floor"] => Lounge::Floor,
            ["beside"] => Lounge::Beside,
            ["flat"] => Lounge::Flat,
            ["front"] => Lounge::Front,
            ["side"] => Lounge::Side,
            ["away"] => Lounge::SideAway,
            ["meditation"] => Lounge::Meditation,
            ["yoga"] => Lounge::Yoga,
            _ => {
                return err(
                    "usage: rest <belly|ground|floor|beside|flat|front|side|away|meditation|yoga>",
                );
            }
        }),
        "ladder" => ConsoleCommand::Ladder,
        "peek" => ConsoleCommand::Peek,
        "icon" => ConsoleCommand::Icon,
        "corner" => ConsoleCommand::Corner,
        "stand" => ConsoleCommand::Stand,
        "audit" => ConsoleCommand::Audit,
        "memories" => ConsoleCommand::Memories,
        "forget" => match rest.as_slice() {
            [number] => match number.parse() {
                Ok(id) => ConsoleCommand::Forget(id),
                Err(_) => return err("usage: forget <number from 'memories'>"),
            },
            _ => return err("usage: forget <number from 'memories'>"),
        },
        "ragdoll" => match rest.as_slice() {
            ["on"] => ConsoleCommand::Ragdoll(true),
            ["off"] => ConsoleCommand::Ragdoll(false),
            _ => return err("usage: ragdoll <on|off>"),
        },
        "nudges" => match rest.as_slice() {
            [] => ConsoleCommand::Nudges(None),
            ["on"] => ConsoleCommand::Nudges(Some(true)),
            ["off"] => ConsoleCommand::Nudges(Some(false)),
            _ => return err("usage: nudges [on|off]"),
        },
        "mic" => match rest.as_slice() {
            ["on"] => ConsoleCommand::Microphone(true),
            ["off"] => ConsoleCommand::Microphone(false),
            _ => return err("usage: mic <on|off>"),
        },
        "hide" => ConsoleCommand::Hide(true),
        "show" => ConsoleCommand::Hide(false),
        "mute" => match rest.as_slice() {
            ["on"] => ConsoleCommand::Mute(true),
            ["off"] => ConsoleCommand::Mute(false),
            _ => return err("usage: mute <on|off>"),
        },
        "backup" => ConsoleCommand::BackUp,
        "pair" => ConsoleCommand::Pair,
        "devices" => ConsoleCommand::Devices,
        "unpair" => match rest.as_slice() {
            [number] => match number.parse() {
                Ok(number) => ConsoleCommand::Unpair(number),
                Err(_) => return err("usage: unpair <number from 'devices'>"),
            },
            _ => return err("usage: unpair <number from 'devices'>"),
        },
        "backups" => ConsoleCommand::Backups,
        "restore" => match rest.as_slice() {
            [name] => ConsoleCommand::Restore((*name).to_owned()),
            _ => return err("usage: restore <file from 'backups'>"),
        },
        "lean" => match rest.as_slice() {
            ["on"] => ConsoleCommand::LeanGraphics(true),
            ["off"] => ConsoleCommand::LeanGraphics(false),
            _ => return err("usage: lean <on|off>"),
        },
        "quiet" => match rest.as_slice() {
            [from, to] => match (minute_of_day(from), minute_of_day(to)) {
                (Some(from), Some(to)) => ConsoleCommand::Quiet(from, to),
                _ => return err("times look like 22:00"),
            },
            _ => return err("usage: quiet <HH:MM> <HH:MM>"),
        },
        "alarms" => ConsoleCommand::Alarms,
        "alarm" => parse_alarm(&rest)?,
        "pomodoro" => match rest.as_slice() {
            ["start"] => ConsoleCommand::Pomodoro(true),
            ["stop"] => ConsoleCommand::Pomodoro(false),
            _ => return err("usage: pomodoro <start|stop>"),
        },
        "gesture" => match rest.first().and_then(|name| parse_gesture(name)) {
            Some(gesture) => ConsoleCommand::Gesture(gesture),
            None => return err("usage: gesture <name> (see 'help')"),
        },
        "say" => {
            if rest.is_empty() {
                return err("usage: say <text>");
            }
            ConsoleCommand::Say(rest.join(" "))
        }
        "quit" | "exit" => ConsoleCommand::Quit,
        "grow" | "shrink" => {
            if rest.is_empty() {
                return err(format!("usage: {head} <title...>"));
            }
            ConsoleCommand::Interact {
                kind: if head.eq_ignore_ascii_case("grow") {
                    InteractionKind::Grow
                } else {
                    InteractionKind::Shrink
                },
                direction: HorizontalDirection::Left,
                distance_px: 0,
                duration: Duration::from_millis(1500),
                title: rest.join(" "),
            }
        }
        "nudge" => ConsoleCommand::Nudge(match rest.first() {
            None => None,
            Some(&"push") => Some(Attention::Push),
            Some(&"squeeze") => Some(Attention::Squeeze),
            Some(&"peek") => Some(Attention::Peek),
            Some(_) => return err("usage: nudge [push|squeeze|peek]"),
        }),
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

fn minute_of_day(text: &str) -> Option<u16> {
    let time = jiff::civil::Time::strptime("%H:%M", text).ok()?;
    Some(nudgeling_brain::dates::minute_of_day(time))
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
        assert!(parse("grow").is_err() && parse("nudge hard").is_err());
        assert_eq!(parse("   ").expect("ok"), None);
    }

    #[test]
    fn parses_alarms_and_gestures() {
        assert_eq!(
            parse("alarm 25 Tee holen").expect("ok"),
            Some(ConsoleCommand::Alarm {
                wish: AlarmWish::in_minutes(25),
                text: "Tee holen".into(),
            })
        );
        assert_eq!(
            parse("alarm daily 7:30").expect("ok"),
            Some(ConsoleCommand::Alarm {
                wish: AlarmWish::At {
                    clock: ClockTime {
                        hour: 7,
                        minute: 30
                    },
                    repeat: Repeat::Daily
                },
                text: String::new(),
            })
        );
        assert_eq!(
            parse("alarm every 90 Trinken").expect("ok"),
            Some(ConsoleCommand::Alarm {
                wish: AlarmWish::Every { minutes: 90 },
                text: "Trinken".into(),
            })
        );
        assert_eq!(
            parse("alarm cancel 2").expect("ok"),
            Some(ConsoleCommand::CancelAlarm(2))
        );
        for bad in [
            "alarm",
            "alarm 25:00",
            "alarm daily 25",
            "alarm every",
            "alarm cancel x",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(
            parse("gesture rub_eyes").expect("ok"),
            Some(ConsoleCommand::Gesture(Gesture::RubEyes))
        );
        assert!(parse("gesture moonwalk").is_err());
        assert_eq!(parse("sit").expect("ok"), Some(ConsoleCommand::Sit(None)));
        assert_eq!(
            parse("sit My Editor").expect("ok"),
            Some(ConsoleCommand::Sit(Some("My Editor".into())))
        );
        assert_eq!(
            parse("ragdoll on").expect("ok"),
            Some(ConsoleCommand::Ragdoll(true))
        );
        assert_eq!(
            parse("explore rope").expect("ok"),
            Some(ConsoleCommand::Explore(ExploreWish::Down(Some(
                Descent::Rope
            ))))
        );
        assert!(parse("explore up").is_err());
        assert!(parse("ragdoll").is_err());
        assert_eq!(
            parse("lean on").expect("ok"),
            Some(ConsoleCommand::LeanGraphics(true))
        );
        assert_eq!(
            parse("forget 12").expect("ok"),
            Some(ConsoleCommand::Forget(12))
        );
        assert!(parse("forget alles").is_err() && parse("unpair x").is_err());
        assert_eq!(
            parse("unpair 2").expect("ok"),
            Some(ConsoleCommand::Unpair(2))
        );
        assert_eq!(
            parse("show").expect("ok"),
            Some(ConsoleCommand::Hide(false))
        );
        assert_eq!(
            parse("restore a.sqlite3").expect("ok"),
            Some(ConsoleCommand::Restore("a.sqlite3".into()))
        );
        assert!(parse("restore").is_err() && parse("mute").is_err());
        assert_eq!(
            parse("nudges on").expect("ok"),
            Some(ConsoleCommand::Nudges(Some(true)))
        );
        assert_eq!(
            parse("nudges").expect("ok"),
            Some(ConsoleCommand::Nudges(None))
        );
        assert_eq!(
            parse("quiet 22:30 07:00").expect("ok"),
            Some(ConsoleCommand::Quiet(1350, 420))
        );
        assert_eq!(
            parse("mic off").expect("ok"),
            Some(ConsoleCommand::Microphone(false))
        );
        assert!(parse("quiet 25:00 07:00").is_err());
        assert_eq!(parse("stand").expect("ok"), Some(ConsoleCommand::Stand));
        let squeeze = Some(ConsoleCommand::Nudge(Some(Attention::Squeeze)));
        assert_eq!(parse("nudge squeeze").expect("ok"), squeeze);
        assert!(matches!(
            parse("shrink my editor").expect("ok"),
            Some(ConsoleCommand::Interact { kind: InteractionKind::Shrink, title, .. })
                if title == "my editor"
        ));
        assert_eq!(parse("peek").expect("ok"), Some(ConsoleCommand::Peek));
        assert_eq!(
            parse("rest floor").expect("ok"),
            Some(ConsoleCommand::Lounge(Lounge::Floor))
        );
        assert_eq!(
            parse("rest yoga").expect("ok"),
            Some(ConsoleCommand::Lounge(Lounge::Yoga))
        );
        assert_eq!(parse("ladder").expect("ok"), Some(ConsoleCommand::Ladder));
        assert!(parse("rest").is_err());
        assert_eq!(parse("icon").expect("ok"), Some(ConsoleCommand::Icon));
        assert_eq!(parse("corner").expect("ok"), Some(ConsoleCommand::Corner));
        assert_eq!(
            parse("pomodoro start").expect("ok"),
            Some(ConsoleCommand::Pomodoro(true))
        );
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
