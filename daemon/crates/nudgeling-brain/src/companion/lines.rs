//! Fixed German lines, spoken without the language model.

use super::needs::Taste;
use super::presence::Greeting;
use super::touch::TouchReaction;
use crate::mood::XorShift;
use nudgeling_protocol::{BoardResult, Descent, HideState};

/// The bond rose.
pub const LEVEL_UP: &str = "Weißt du was? Ich mag dich noch ein bisschen mehr!";
/// The bond reached the level that brings the blossom.
pub const BLOSSOM: &str = "Weißt du was? Wir sind jetzt Freunde! Magst du mir eine Blüte ins Haar \
    stecken? Du findest sie in meinem Menü.";
/// The bond reached the level that brings its colors.
pub const COLORS: &str = "Weißt du was? Wir sind richtig gute Freunde! Du darfst dir jetzt die \
    Farbe meiner Blüte aussuchen.";
/// Break suggestion.
pub const BREAK_HINT: &str =
    "Du sitzt schon ewig dran. Kurze Pause? Strecken, trinken, Augen zu. Ich pass auf!";
/// A work phase ended.
pub const POMODORO_BREAK: &str = "Geschafft! Zeit für eine kurze Pause.";
/// A break ended.
pub const POMODORO_WORK: &str = "Pause vorbei, weiter geht's!";

fn pick(rng: &mut XorShift, lines: &[&str]) -> String {
    lines[rng.next_index(lines.len())].to_owned()
}

/// Words for a greeting on day number `days`.
pub(super) fn greeting(
    greeting: Greeting,
    punctual: bool,
    days: u32,
    rng: &mut XorShift,
) -> String {
    match greeting {
        Greeting::First => "Hallo! Schön, dich kennenzulernen.".to_owned(),
        Greeting::LongAway { days } => {
            format!("Da bist du ja! {days} Tage, ich hab dich vermisst!")
        }
        Greeting::Morning | Greeting::NewDay if punctual => pick(
            rng,
            &[
                "Pünktlich wie immer! Ich hab schon gewartet.",
                "Da bist du ja, genau deine Zeit!",
            ],
        ),
        Greeting::Morning => pick(
            rng,
            &[
                "Guten Morgen! Schön, dass du da bist.",
                "Morgen! Erst mal Kaffee für dich?",
            ],
        ),
        Greeting::NewDay => format!("Hallo! Tag {days} mit dir."),
        Greeting::Back => pick(
            rng,
            &["Wo warst du? Ich hab gewartet!", "Willkommen zurück!"],
        ),
    }
}

/// Words for a touch.
pub(super) fn touch(reaction: TouchReaction, rng: &mut XorShift) -> String {
    pick(
        rng,
        match reaction {
            TouchReaction::Blush => &["Mmh, das mag ich.", "Hehe, mach ruhig weiter."],
            TouchReaction::Melt => &["Mmmh, nicht aufhören.", "Hach, das tut gut."],
            TouchReaction::Startle => &["Hey! Das kitzelt!", "Huch! Was gibt's?"],
            TouchReaction::Annoyed => &["Hey! Lass das!", "Das reicht jetzt aber, ja?"],
            TouchReaction::Sulk => &[
                "Hmpf. Ich rede nicht mehr mit dir.",
                "Pff. Stups doch jemand anderen.",
            ],
            TouchReaction::Woken => &[
                "Mh? Ich hab nur kurz die Augen zugemacht.",
                "Bin wach. Fast.",
            ],
        },
    )
}

/// Words after pushing a window for attention.
pub(super) fn nudged(rng: &mut XorShift) -> String {
    pick(
        rng,
        &[
            "Hallo? Ich bin auch noch da!",
            "Hihi, das stand im Weg.",
            "Mir ist langweilig. Magst du kurz reden?",
        ],
    )
}

/// Words for being lifted.
pub(super) fn picked_up(rng: &mut XorShift) -> String {
    pick(rng, &["Hui, wohin geht's?", "Lass mich runter!"])
}

/// Words for hide and seek.
pub(super) fn hiding(state: HideState, rng: &mut XorShift) -> String {
    pick(
        rng,
        match state {
            HideState::Counting => &[
                "Augen zu! Ich versteck mich!",
                "Nicht gucken! Drei, zwei, eins …",
            ],
            HideState::Found => &["Oh nein, gefunden!", "Hihi, du hast mich!"],
            HideState::NotFound => &[
                "Hier bin ich! Gewonnen!",
                "Tadaa! Du hast mich nicht gefunden!",
            ],
        },
    )
}

/// Words at the end of a board game.
pub(super) fn board(result: BoardResult, rng: &mut XorShift) -> String {
    pick(
        rng,
        match result {
            BoardResult::UserWon => &["Oh! Gut gespielt!", "Na gut, die Runde geht an dich."],
            BoardResult::AvatarWon => &["Drei in einer Reihe! Jaa!", "Gewonnen! Revanche?"],
            BoardResult::Draw => &["Unentschieden. Noch eine?", "Keiner gewinnt. Wir sind gut!"],
        },
    )
}

/// What it thinks at the edge of a window.
pub(super) fn at_the_edge(descent: Option<Descent>, high: bool, rng: &mut XorShift) -> String {
    pick(
        rng,
        match (descent, high) {
            (None, true) => &[
                "Puh, ganz schön hoch … lieber nicht.",
                "Nee. Hier oben ist es auch schön.",
            ],
            (None, false) => &["Hm … ach, ich bleib noch.", "Später vielleicht."],
            (Some(Descent::Jump), _) => &["Das schaff ich! Hopp!", "Achtung, ich komme!"],
            (Some(Descent::Climb), _) => &[
                "Hm, da klettere ich lieber runter.",
                "Schön langsam, Hand für Hand …",
            ],
            (Some(Descent::Rope), _) => &[
                "Zum Springen zu hoch. Wo ist mein Seil?",
                "Heute wird abgeseilt!",
            ],
        },
    )
}

/// Words after a snack.
pub(super) fn eaten(taste: Taste, rng: &mut XorShift) -> String {
    pick(
        rng,
        match taste {
            Taste::Favorite => &[
                "Oh, mein Lieblingsessen! Danke!",
                "Mmmh! Woher wusstest du das?",
            ],
            Taste::Fine => &["Lecker, danke!", "Mjam. Das war gut."],
            Taste::Again => &[
                "Schon wieder das Gleiche? Na gut.",
                "Beim nächsten Mal gern was anderes.",
            ],
            Taste::Disliked => &[
                "Hm, nicht so meins. Aber danke.",
                "Uff. Das probier ich nicht nochmal.",
            ],
        },
    )
}

/// Words after a hard landing.
pub(super) fn dizzy(rng: &mut XorShift) -> String {
    pick(
        rng,
        &[
            "Ui, alles dreht sich.",
            "Aua! Wer hat den Boden so hart gemacht?",
        ],
    )
}
