//! The games the figure knows: what it says about them and how it hears which
//! one the user wants. Rock, paper, scissors, guessing, coins and dice are
//! heard in more detail by [`crate::rps`], [`crate::guessing`] and
//! [`crate::dice`] before.

use nudgeling_protocol::{CardGame, PromptLanguage};

/// Longer sentences are about something else.
const MOST_WORDS: usize = 9;
/// The same for "Lass uns …": that is clear however long it is.
const MOST_WORDS_OF_A_PROPOSAL: usize = 18;
/// So short it is only the name of a game: "Verstecken, bitte!"
const JUST_THE_NAME: usize = 2;

/// What the user wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// To play this one; name of the ability of [`crate::body`].
    Begin(&'static str),
    /// To play anything, or to know what there is.
    List,
}

struct Known {
    /// Of [`crate::body`].
    ability: &'static str,
    german: &'static str,
    english: &'static str,
    /// What the user calls it.
    names: &'static [&'static str],
}

const GAMES: [Known; 12] = [
    Known {
        ability: "play_mau_mau",
        german: "Mau-Mau",
        english: "Mau-Mau",
        names: &["mau mau", "maumau", "crazy eights", "karten", "cards"],
    },
    Known {
        ability: "play_blackjack",
        german: "Blackjack",
        english: "blackjack",
        names: &["blackjack", "black jack", "siebzehn und vier", "17 und 4"],
    },
    Known {
        ability: "play_last_card",
        german: "Last Card (Karten)",
        english: "Last Card (cards)",
        names: &["last card", "lastcard", "uno"],
    },
    Known {
        ability: "play_rock_paper_scissors",
        german: "Schere, Stein, Papier",
        english: "rock, paper, scissors",
        names: &[
            "schere stein papier",
            "stein schere papier",
            "schnick schnack schnuck",
            "rock paper scissors",
        ],
    },
    Known {
        ability: "guess_the_number",
        german: "Zahlenraten",
        english: "guess the number",
        names: &["zahlenraten", "zahlen raten", "guess the number"],
    },
    Known {
        ability: "play_charades",
        german: "Scharade",
        english: "charades",
        names: &["scharade", "scharaden", "pantomime", "charades"],
    },
    Known {
        ability: "play_hide_and_seek",
        german: "Verstecken",
        english: "hide and seek",
        names: &[
            "verstecken",
            "verstecke",
            "versteckspiel",
            "versteckspielen",
            "hide and seek",
        ],
    },
    Known {
        ability: "play_tic_tac_toe",
        german: "Tic-Tac-Toe",
        english: "tic-tac-toe",
        names: &[
            "tic tac toe",
            "tictactoe",
            "drei gewinnt",
            "3 gewinnt",
            "noughts and crosses",
        ],
    },
    Known {
        ability: "play_four_in_a_row",
        german: "Vier gewinnt",
        english: "four in a row",
        names: &[
            "vier gewinnt",
            "viergewinnt",
            "4 gewinnt",
            "vier in einer reihe",
            "four in a row",
            "4 in a row",
            "connect four",
            "connect 4",
        ],
    },
    Known {
        ability: "play_ball",
        german: "Ball",
        english: "ball",
        names: &["ball", "fangen", "catch"],
    },
    Known {
        ability: "chase_firefly",
        german: "Glühwürmchen jagen",
        english: "firefly chase",
        names: &["glühwürmchen", "firefly", "fireflies"],
    },
    Known {
        ability: "play_rhythm",
        german: "Rhythmusspiel (zu Musik)",
        english: "rhythm game (to music)",
        names: &["rhythmusspiel", "rhythmus spiel", "rhythm game"],
    },
];

/// The names of all of them.
fn list(language: PromptLanguage) -> String {
    GAMES
        .iter()
        .map(|game| language.pick(game.german, game.english))
        .collect::<Vec<_>>()
        .join("; ")
}

/// For the system prompt.
#[must_use]
pub fn guide(language: PromptLanguage) -> String {
    let list = list(language);
    match language {
        PromptLanguage::De => format!(
            " Spiele, die du kennst und mit use_body startest: {list}. Außerdem wirfst du eine Münze \
             oder würfelst, wenn der Nutzer das sagt. Andere Spiele kannst du nicht, biete sie nicht an."
        ),
        PromptLanguage::En => format!(
            " Games you know and start with use_body: {list}. You also flip a coin or roll dice when \
             the user says so. You cannot play other games, do not offer them."
        ),
    }
}

/// For the model, when the user asks what there is to play.
#[must_use]
pub fn note(language: PromptLanguage) -> String {
    let list = list(language);
    match language {
        PromptLanguage::De => format!(
            "[Diese Spiele kannst du starten: {list}; dazu Münze werfen und Würfeln. Nenne sie kurz \
             und frag, welches es sein soll. Es läuft noch keines.]"
        ),
        PromptLanguage::En => format!(
            "[These are the games you can start: {list}; also flipping a coin and rolling dice. Name \
             them briefly and ask which one it shall be. None is running yet.]"
        ),
    }
}

/// Recognises "Lass uns Verstecken spielen", "Starte Vier gewinnt" and "What
/// games do you know?", in German and English.
#[must_use]
pub fn hear(text: &str) -> Option<Wish> {
    const NO: [&str; 24] = [
        "nicht",
        "nie",
        "kein",
        "keine",
        "keinen",
        "ohne",
        "warum",
        "wann",
        "regeln",
        "gern",
        "gerne",
        "gestern",
        "aufhören",
        "stopp",
        "not",
        "don",
        "never",
        "no",
        "why",
        "when",
        "how",
        "rules",
        "stop",
        "yesterday",
    ];
    const BEGIN: [&str; 21] = [
        "spiel", "spiele", "spielen", "spielst", "spielt", "starte", "start", "starten", "beginne",
        "beginnen", "öffne", "öffnen", "mach", "machen", "wäre", "wär", "wärs", "play", "begin",
        "open", "about",
    ];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let suggests = has(&["wäre", "wär", "wärs", "about"]);
    let proposes = proposes(&words);
    let most = if proposes {
        MOST_WORDS_OF_A_PROPOSAL
    } else {
        MOST_WORDS
    };
    if words.is_empty()
        || words.len() > most
        || (has(&NO) && !suggests)
        || (has(&["wie"]) && !suggests)
        // Tells what they are doing.
        || (has(&["ich"]) && has(&["spiel", "spiele"]) && !proposes)
        || (has(&["i"]) && !has(&["want", "wanna", "like", "can"]) && !proposes)
    {
        return None;
    }
    if (words.len() <= 5 && hides(&words)) || its_turn_to_hide(&words) {
        return Some(Wish::Begin("play_hide_and_seek"));
    }
    let padded = format!(" {} ", words.join(" "));
    let named = |known: &&Known| {
        let name = |name: &&str| padded.contains(&format!(" {name} "));
        known.names.iter().any(name)
    };
    if let Some(known) = GAMES.iter().find(named) {
        // A word that means many other things as well.
        let is_plain = known.ability == "play_ball"
            || !(known.names.iter())
                .any(|name| !["karten", "cards"].contains(name) && padded.contains(name));
        let length = known.names.iter().filter(|n| padded.contains(**n));
        let length = length.map(|n| n.split(' ').count()).max().unwrap_or(1);
        let is_just_the_name = !is_plain && words.len() < length + JUST_THE_NAME;
        return (has(&BEGIN) || proposes || is_just_the_name).then_some(Wish::Begin(known.ability));
    }
    (asks_for_list(&words) || wants_any(&words)).then_some(Wish::List)
}

/// What the user wants to play while the cards lie on the table: the ability
/// of another game of cards for "Lieber Blackjack" or "Let's switch to Last
/// Card", or `running` itself for "Lass uns Karten spielen".
#[must_use]
pub fn hear_at_cards(text: &str, running: CardGame) -> Option<&'static str> {
    const CHANGES: [&str; 22] = [
        "lieber",
        "stattdessen",
        "statt",
        "anstatt",
        "wechseln",
        "wechsel",
        "wechsle",
        "wechselt",
        "umsteigen",
        "jetzt",
        "nun",
        "danach",
        "nächstes",
        "zu",
        "instead",
        "rather",
        "switch",
        "change",
        "now",
        "next",
        "to",
        "bitte",
    ];
    // Asks about a game or tells of one.
    const TALKS: [&str; 24] = [
        "wie",
        "warum",
        "wieso",
        "wann",
        "wer",
        "regeln",
        "regel",
        "gestern",
        "gewonnen",
        "verloren",
        "gespielt",
        "kennst",
        "kann",
        "how",
        "why",
        "when",
        "who",
        "rules",
        "yesterday",
        "won",
        "lost",
        "played",
        "know",
        "nie",
    ];
    const NO: [&str; 8] = [
        "nicht", "kein", "keine", "keinen", "not", "don", "no", "never",
    ];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let begun = match hear(text) {
        Some(Wish::Begin(name)) => Some(name),
        _ => None,
    };
    // The words before a game that is named, or all if it is not.
    let before = |known: &Known| {
        let names = known.names.iter();
        let names = names.filter(|name| !["karten", "cards"].contains(name));
        names
            .filter_map(|name| {
                let name: Vec<&str> = name.split(' ').collect();
                words.windows(name.len()).position(|w| w == name)
            })
            .min()
    };
    let of_cards = || CardGame::ALL.into_iter().map(ability_of);
    let is_named = |ability| {
        GAMES
            .iter()
            .any(|g| g.ability == ability && before(g).is_some())
    };
    let own = ability_of(running);
    if begun == Some(ability_of(CardGame::MauMau)) && !of_cards().any(is_named) {
        return Some(own);
    }
    let mut others = GAMES
        .iter()
        .filter(|game| game.ability != own && of_cards().any(|a| a == game.ability))
        .filter_map(|game| Some((game.ability, before(game)?)));
    let (other, at) = others.next()?;
    let is_clear = others.next().is_none() && words.len() <= MOST_WORDS_OF_A_PROPOSAL;
    // "Nicht mehr Mau-Mau, lieber Blackjack", but "lieber nicht Blackjack".
    let refused = words[at.saturating_sub(3)..at]
        .iter()
        .any(|w| NO.contains(w));
    let changes = has(&CHANGES) && !has(&TALKS) && words.len() <= MOST_WORDS + 3;
    (is_clear && !refused && (changes || begun == Some(other))).then_some(other)
}

/// The ability of [`crate::body`] that begins a game of cards.
#[must_use]
pub const fn ability_of(game: CardGame) -> &'static str {
    match game {
        CardGame::MauMau => "play_mau_mau",
        CardGame::Blackjack => "play_blackjack",
        CardGame::Colors => "play_last_card",
    }
}

/// "Lass uns …", "Wollen wir …", "Let's …"
fn proposes(words: &[&str]) -> bool {
    const PAIRS: [[&str; 2]; 13] = [
        ["lass", "uns"],
        ["lasst", "uns"],
        ["wollen", "wir"],
        ["können", "wir"],
        ["sollen", "wir"],
        ["wir", "könnten"],
        ["könnten", "wir"],
        ["let", "s"],
        ["let", "us"],
        ["shall", "we"],
        ["can", "we"],
        ["could", "we"],
        ["we", "could"],
    ];
    words.windows(2).any(|w| PAIRS.iter().any(|p| w == p))
}

/// "Du bist dran mit Verstecken", "Jetzt versteckst du dich"
fn its_turn_to_hide(words: &[&str]) -> bool {
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let you_hide = has(&["versteck", "verstecke", "verstecken", "versteckst", "hide"]);
    let is_you = has(&["du", "dich", "you", "your", "yourself"]);
    let is_now = has(&["dran", "reihe", "turn", "jetzt", "now"]);
    // "Ich bin dran", "it is my turn", "you cannot hide from me".
    you_hide && is_you && is_now && !has(&["ich", "mich", "mir", "i", "me", "my", "cannot"])
}

/// "Versteck dich!"
fn hides(words: &[&str]) -> bool {
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    (has(&["versteck", "verstecke", "verstecken"]) && has(&["dich"]))
        || (has(&["hide"]) && has(&["go", "yourself"]))
}

/// "Welche Spiele kennst du?"
fn asks_for_list(words: &[&str]) -> bool {
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    has(&["welche", "welches", "was", "what", "which"])
        && has(&["spiele", "spiel", "spielen", "games", "game", "play"])
        && has(&[
            "kennst", "kannst", "können", "könnten", "wollen", "sollen", "know", "can", "could",
            "shall",
        ])
        && has(&["du", "wir", "you", "we"])
        && !has(&[
            "ich",
            "mir",
            "empfehlen",
            "steam",
            "pc",
            "recommend",
            "computer",
            "musik",
            "music",
            "lied",
            "song",
        ])
}

/// "Lass uns was spielen!"
fn wants_any(words: &[&str]) -> bool {
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let pair = |a: &str, b: &str| words.windows(2).any(|w| w == [a, b]);
    has(&["spiel", "spiele", "spielen", "spielst", "play"])
        && (has(&["was", "etwas", "something"]) || pair("ein", "spiel") || pair("a", "game"))
        && (has(&["uns", "wir", "us", "we"])
            || pair("let", "s")
            || pair("mit", "mir")
            || pair("with", "me"))
        && !has(&[
            "vor", "von", "musik", "lied", "song", "music", "by", "auf", "on",
        ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body;

    #[test]
    fn hears_which_game_the_user_wants() {
        for (text, name) in [
            ("Lass uns Verstecken spielen!", "play_hide_and_seek"),
            ("Versteck dich mal", "play_hide_and_seek"),
            ("Wollen wir Verstecken spielen?", "play_hide_and_seek"),
            ("Verstecken!", "play_hide_and_seek"),
            ("Lass uns Scharade spielen", "play_charades"),
            ("Starte Tic-Tac-Toe", "play_tic_tac_toe"),
            ("Ich will Vier gewinnt spielen", "play_four_in_a_row"),
            ("Wie wäre es mit Vier gewinnt?", "play_four_in_a_row"),
            ("Vier gewinnt bitte", "play_four_in_a_row"),
            ("Können wir Ball spielen?", "play_ball"),
            ("Spiel mit mir Fangen", "play_ball"),
            ("Du bist dran mit Verstecken", "play_hide_and_seek"),
            ("Jetzt versteckst du dich", "play_hide_and_seek"),
            (
                "Du bist jetzt an der Reihe mit dem Verstecken",
                "play_hide_and_seek",
            ),
            ("Now it's your turn to hide", "play_hide_and_seek"),
            ("Lass uns eine Runde Hide and Seek", "play_hide_and_seek"),
            (
                "Lass uns nebenbei Verstecken spielen, während ich hier weiter spiele",
                "play_hide_and_seek",
            ),
            (
                "Wollen wir nebenher vielleicht noch eine Runde Hide and Seek spielen?",
                "play_hide_and_seek",
            ),
            ("Starte Zahlenraten", "guess_the_number"),
            ("Let's play hide and seek", "play_hide_and_seek"),
            ("Start connect four", "play_four_in_a_row"),
            ("I want to play tic-tac-toe", "play_tic_tac_toe"),
        ] {
            assert_eq!(hear(text), Some(Wish::Begin(name)), "{text}");
            assert!(body::ability(name).is_some(), "{name}");
        }
        for text in [
            "Welche Spiele kennst du?",
            "Was kannst du alles spielen?",
            "Lass uns was spielen",
            "Spiel was mit mir!",
            "Wollen wir ein Spiel spielen?",
            "What games do you know?",
            "Let's play something",
        ] {
            assert_eq!(hear(text), Some(Wish::List), "{text}");
        }
    }

    #[test]
    fn hears_the_card_games() {
        for (text, ability) in [
            ("Lass uns Mau-Mau spielen", "mau_mau"),
            ("Spiel Blackjack mit mir", "blackjack"),
            ("Let's play last card", "last_card"),
            ("Lass uns Uno spielen", "last_card"),
            ("Lass uns Karten spielen", "mau_mau"),
            ("Let's play cards", "mau_mau"),
        ] {
            let heard = hear(text).map(|heard| format!("{heard:?}"));
            assert!(
                heard.as_ref().is_some_and(|heard| heard.contains(ability)),
                "{text}: {heard:?}"
            );
        }
    }

    #[test]
    fn hears_that_another_game_of_cards_is_wanted() {
        use CardGame::{Blackjack, Colors, MauMau};
        for (running, text, wanted) in [
            (Blackjack, "Lass uns lieber Mau-Mau spielen", MauMau),
            (Blackjack, "Jetzt Mau-Mau bitte", MauMau),
            (MauMau, "Lieber Blackjack", Blackjack),
            (MauMau, "Wechseln wir zu Last Card", Colors),
            (MauMau, "Können wir zu Blackjack wechseln?", Blackjack),
            (MauMau, "Blackjack!", Blackjack),
            (
                Colors,
                "Ich will nicht mehr Last Card, lieber Blackjack",
                Blackjack,
            ),
            (Colors, "Blackjack statt Last Card", Blackjack),
            (Colors, "Let's switch to blackjack", Blackjack),
            (Blackjack, "I'd rather play Uno", Colors),
            // Only cards: the ones on the table.
            (Colors, "Lass uns Karten spielen", Colors),
        ] {
            let heard = hear_at_cards(text, running);
            assert_eq!(heard, Some(ability_of(wanted)), "{text}");
        }
        for (running, text) in [
            (MauMau, "Lieber nicht Blackjack"),
            (MauMau, "Ich habe jetzt keine Lust auf Blackjack"),
            (MauMau, "Wie spielt man Blackjack?"),
            (MauMau, "Blackjack habe ich gestern gewonnen"),
            (MauMau, "Mau-Mau!"),
            (Colors, "Last Card!"),
            (Blackjack, "Blackjack!"),
            (Blackjack, "Noch eine Karte bitte"),
            (Blackjack, "Lass uns Verstecken spielen"),
        ] {
            assert_eq!(hear_at_cards(text, running), None, "{text}");
        }
    }

    #[test]
    fn leaves_the_rest_alone() {
        for text in [
            "",
            "Wie spielt man Vier gewinnt?",
            "Ich spiele gerade Vier gewinnt",
            "Ich will nicht Verstecken spielen",
            "Kennst du Tic-Tac-Toe?",
            "Der Ball ist rund",
            "Karten",
            "Ich will Karten für das Konzert kaufen",
            "Kannst du mir Karten bestellen?",
            "Wo sind meine Karten?",
            "Ball",
            "Spiel was von Queen",
            "Welche Spiele habe ich gestern gespielt?",
            "Welche Spiele kannst du mir empfehlen?",
            "Wir haben gestern Verstecken gespielt",
            "Ich bin dran mit Verstecken",
            "Lass uns nicht Verstecken spielen",
            "Er hat vier Kinder und gewinnt immer",
            "I play hide and seek with my kids",
            "Verstecke das Fenster hinter dem Browser und mach dann weiter",
        ] {
            assert_eq!(hear(text), None, "{text}");
        }
    }

    #[test]
    fn tells_the_model_what_it_can_start() {
        for game in &GAMES {
            assert!(body::ability(game.ability).is_some(), "{}", game.ability);
            assert!(body::guide(PromptLanguage::De).contains(game.german));
            assert!(note(PromptLanguage::En).contains(game.english));
        }
    }
}
