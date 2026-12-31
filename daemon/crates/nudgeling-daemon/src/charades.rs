//! Charades: the figure acts something out with a gesture or an activity and
//! the user guesses, by text, by voice or from four answers. It needs no
//! language model. This is only the state of the game; [`crate::reflexes`]
//! carries it to the stage.

use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use nudgeling_brain::companion::lines::fill;
use nudgeling_protocol::{Activity, DaemonToStage, Gesture, Language, UiLanguage};
use serde::Deserialize;

/// Rounds of one game.
const ROUNDS: u8 = 5;
/// Answers to choose from.
const CHOICES: usize = 4;
/// A gesture is over quickly, so it is shown again.
const AGAIN: Duration = Duration::from_secs(8);
/// So long there is time to guess.
const PATIENCE: Duration = Duration::from_secs(40);
/// Between two rounds.
const PAUSE: Duration = Duration::from_secs(4);
/// So many rounds without a right answer and nobody plays any more.
const MOST_MISSED: u8 = 2;
/// How long a sentence of the game stays.
const BUBBLE_MS: u32 = 6_000;
/// Longer sentences are about something else.
const MOST_WORDS: usize = 12;
/// The same for languages without spaces between words.
const MOST_LETTERS: usize = 30;
/// So short it may mean "stop" or "I give up".
const SHORT_WORDS: usize = 5;

/// What the figure does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Show {
    Gesture(Gesture),
    Activity(Activity),
}

/// Something to guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Act {
    /// Name of its words.
    key: &'static str,
    show: Show,
    /// Two of the same group look too alike to be offered together.
    group: u8,
}

const fn gesture(key: &'static str, gesture: Gesture, group: u8) -> Act {
    Act {
        key,
        show: Show::Gesture(gesture),
        group,
    }
}

const fn activity(key: &'static str, activity: Activity) -> Act {
    Act {
        key,
        show: Show::Activity(activity),
        group: 0,
    }
}

const ACTS: [Act; 21] = [
    gesture("wave", Gesture::Wave, 0),
    gesture("stretch", Gesture::Stretch, 1),
    gesture("yawn", Gesture::Yawn, 1),
    gesture("cheer", Gesture::Cheer, 2),
    gesture("startle", Gesture::Flinch, 3),
    gesture("sulk", Gesture::Sulk, 0),
    gesture("bow", Gesture::Bow, 0),
    gesture("heart", Gesture::Heart, 0),
    gesture("think", Gesture::Think, 0),
    gesture("dance", Gesture::Dance, 2),
    gesture("clap", Gesture::Clap, 2),
    gesture("shrug", Gesture::Shrug, 0),
    gesture("shiver", Gesture::Shiver, 3),
    gesture("fan", Gesture::Fan, 0),
    gesture("shelter", Gesture::Shelter, 0),
    gesture("push_ups", Gesture::PushUps, 0),
    gesture("kick", Gesture::Kick, 0),
    gesture("pirouette", Gesture::Pirouette, 2),
    activity("read", Activity::Read),
    activity("tea", Activity::Tea),
    activity("work", Activity::Work),
];

/// The words of one act in one language.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActWords {
    name: String,
    /// An entry that ends in `*` is the beginning of a word.
    words: Vec<String>,
    hint: String,
}

/// Two different acts with their names, for two figures that play it with each
/// other: what is shown and what else it might be. The rolls are 0..1.
pub(crate) fn acted(language: Language, roll: f32, other: f32) -> [(Gesture, &'static str); 2] {
    let words = words_of(language);
    let gestures: Vec<(Gesture, &'static str)> = ACTS
        .iter()
        .filter_map(|act| match act.show {
            Show::Gesture(gesture) => Some((gesture, words.acts.get(act.key)?.name.as_str())),
            Show::Activity(_) => None,
        })
        .collect();
    let count = gestures.len().max(1);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let index = |roll: f32, of: usize| ((roll * of as f32) as usize).min(of.saturating_sub(1));
    let first = index(roll, count);
    // Any but the first one.
    let second = (first + 1 + index(other, count - 1)) % count;
    let act = |i: usize| gestures.get(i).copied().unwrap_or((Gesture::Wave, ""));
    [act(first), act(second)]
}

/// Everything said and heard in one language.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    acts: BTreeMap<String, ActWords>,
    start: String,
    ask: Vec<String>,
    right: Vec<String>,
    wrong: Vec<String>,
    hint: String,
    reveal: String,
    over: String,
    stopped: String,
    stop_words: Vec<String>,
    hint_words: Vec<String>,
    give_up_words: Vec<String>,
    /// What makes a sentence a guess even if it names nothing known.
    guess_marks: Vec<String>,
}

fn source(language: Language) -> &'static str {
    match language {
        Language::De => include_str!("charades/de.json"),
        Language::En => include_str!("charades/en.json"),
        Language::Fr => include_str!("charades/fr.json"),
        Language::Es => include_str!("charades/es.json"),
        Language::It => include_str!("charades/it.json"),
        Language::Pt => include_str!("charades/pt.json"),
        Language::Ru => include_str!("charades/ru.json"),
        Language::Zh => include_str!("charades/zh.json"),
        Language::Ja => include_str!("charades/ja.json"),
        Language::Ko => include_str!("charades/ko.json"),
    }
}

fn words_of(language: Language) -> &'static Words {
    static ALL: LazyLock<[Words; 10]> = LazyLock::new(|| {
        // A test reads every file.
        Language::ALL.map(|l| serde_json::from_str(source(l)).unwrap_or_default())
    });
    let at = Language::ALL.iter().position(|l| *l == language);
    &ALL[at.unwrap_or_default()]
}

/// A number below `below`, which is not zero.
fn drawn(below: usize) -> usize {
    let mut bytes = [0_u8; 4];
    if getrandom::fill(&mut bytes).is_err() {
        return 0;
    }
    u32::from_le_bytes(bytes) as usize % below
}

/// Takes one of them out.
fn take<T>(from: &mut Vec<T>) -> Option<T> {
    (!from.is_empty()).then(|| from.swap_remove(drawn(from.len())))
}

fn one_of(lines: &[String]) -> &str {
    lines
        .get(drawn(lines.len().max(1)))
        .map_or("", String::as_str)
}

/// What the user said, without punctuation.
struct Said {
    /// The words between spaces, with one at each end.
    spaced: String,
    words: usize,
    letters: usize,
    /// The language writes no spaces, or glues endings to its words.
    glued: bool,
}

impl Said {
    fn new(text: &str, language: Language) -> Self {
        let lower = text.to_lowercase().replace('ё', "е");
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        Self {
            letters: words.iter().map(|w| w.chars().count()).sum(),
            words: words.len(),
            spaced: format!(" {} ", words.join(" ")),
            glued: matches!(language, Language::Zh | Language::Ja | Language::Ko),
        }
    }

    fn has(&self, entry: &str) -> bool {
        let entry = entry.to_lowercase().replace('ё', "е");
        if self.glued {
            return self.spaced.contains(entry.trim_end_matches('*').trim());
        }
        match entry.strip_suffix('*') {
            Some(stem) => self.spaced.contains(&format!(" {stem}")),
            None => self.spaced.contains(&format!(" {} ", entry.trim())),
        }
    }

    fn has_any(&self, entries: &[String]) -> bool {
        entries.iter().any(|e| self.has(e))
    }

    /// Whether the sentence begins like one of them; where no spaces separate
    /// the words, whether it has one of them.
    fn starts_like(&self, entries: &[String]) -> bool {
        entries.iter().any(|entry| {
            let entry = entry.to_lowercase().replace('ё', "е");
            if self.glued {
                self.spaced.contains(&entry)
            } else {
                self.spaced.starts_with(&format!(" {} ", entry.trim()))
            }
        })
    }

    fn is_short(&self) -> bool {
        if self.glued {
            self.letters <= MOST_LETTERS / 2
        } else {
            self.words <= SHORT_WORDS
        }
    }

    fn may_be_a_guess(&self) -> bool {
        if self.glued {
            self.letters <= MOST_LETTERS
        } else {
            self.words <= MOST_WORDS
        }
    }
}

/// What the game heard in a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// The name of an act, as an index into all of them.
    Guess(usize),
    /// Some guess that names none.
    Nonsense,
    Hint,
    GiveUp,
    Stop,
}

#[derive(Debug)]
enum Phase {
    Acting {
        act: usize,
        since: Instant,
        shown: Instant,
        choices: Vec<usize>,
        wrong: Vec<u8>,
    },
    Pause {
        until: Instant,
    },
}

#[derive(Debug)]
struct Running {
    /// What the figure speaks.
    language: Language,
    /// What the answers are written in.
    shown: Language,
    /// Acts that were not yet shown.
    left: Vec<usize>,
    /// All that it may be about.
    acts: Vec<usize>,
    round: u8,
    score: u8,
    missed: u8,
    phase: Phase,
}

/// What a move of the game brings about.
#[derive(Debug, Default, PartialEq)]
pub struct Moves {
    /// For the stage, in this order.
    pub send: Vec<DaemonToStage>,
    /// The sentence among them, if there is one.
    pub line: Option<String>,
    /// The game was played to its end.
    pub finished: bool,
}

impl Act {
    /// Can be guessed while only head and chest are in the picture.
    const fn shows_close(&self) -> bool {
        match self.show {
            Show::Gesture(gesture) => gesture.shows_close(),
            Show::Activity(_) => false,
        }
    }
}

impl Moves {
    fn say(&mut self, line: String) {
        self.send.push(DaemonToStage::ShowBubble {
            text: line.clone(),
            duration_ms: BUBBLE_MS,
        });
        self.line = Some(match self.line.take() {
            Some(before) => format!("{before} {line}"),
            None => line,
        });
    }
}

/// One game, or none.
#[derive(Debug, Default)]
pub struct Game(Option<Running>);

impl Game {
    /// Whether one is going on.
    #[must_use]
    pub const fn runs(&self) -> bool {
        self.0.is_some()
    }

    /// What it says when a game begins.
    #[must_use]
    pub fn opening(language: Language) -> &'static str {
        &words_of(language).start
    }

    /// Begins a new one. The figure speaks `language`, the answers are written
    /// as the menus are, in `shown`; guesses count in both. `is_close`: the user
    /// only sees head and chest, so it is about nothing else.
    pub fn start(
        &mut self,
        language: Language,
        shown: UiLanguage,
        is_close: bool,
        now: Instant,
    ) -> Moves {
        let mut moves = self.end();
        let words = words_of(language);
        let acts: Vec<usize> = (0..ACTS.len())
            .filter(|act| !is_close || ACTS[*act].shows_close())
            .collect();
        let mut running = Running {
            language,
            shown: shown.spoken(),
            left: acts.clone(),
            acts,
            round: 0,
            score: 0,
            missed: 0,
            phase: Phase::Pause { until: now },
        };
        moves.say(words.start.clone());
        running.next(now, &mut moves);
        self.0 = Some(running);
        moves
    }

    /// Time passes.
    pub fn tick(&mut self, now: Instant) -> Moves {
        let mut moves = Moves::default();
        let Some(running) = &mut self.0 else {
            return moves;
        };
        match &mut running.phase {
            Phase::Pause { until } if now >= *until => {
                if running.round >= ROUNDS {
                    return self.over(true);
                }
                running.next(now, &mut moves);
            }
            Phase::Pause { .. } => {}
            Phase::Acting { since, .. } if now - *since >= PATIENCE => {
                return self.miss(now);
            }
            Phase::Acting { act, shown, .. } => {
                if let Show::Gesture(gesture) = ACTS[*act].show
                    && now - *shown >= AGAIN
                {
                    *shown = now;
                    moves.send.push(DaemonToStage::PlayGesture { gesture });
                }
            }
        }
        moves
    }

    /// Whether `text` belongs to the game. A sentence that names nothing known
    /// only counts if `rest` says that nothing else wanted it.
    #[must_use]
    pub fn hear(&self, text: &str, rest: bool) -> Option<Heard> {
        let running = self.0.as_ref()?;
        hear_in(running.language, text, rest).or_else(|| {
            (running.shown != running.language)
                .then(|| hear_in(running.shown, text, rest))
                .flatten()
        })
    }

    /// Does what was heard.
    pub fn take(&mut self, heard: Heard, now: Instant) -> Moves {
        match heard {
            Heard::Guess(act) => self.guess(Some(act), now),
            Heard::Nonsense => self.guess(None, now),
            Heard::Hint => self.hint(),
            Heard::GiveUp => self.miss(now),
            Heard::Stop => self.stop(),
        }
    }

    /// The user chose one of the four answers.
    pub fn choose(&mut self, index: u8, now: Instant) -> Moves {
        let act = match self.0.as_ref().map(|r| &r.phase) {
            Some(Phase::Acting { choices, wrong, .. }) if !wrong.contains(&index) => {
                choices.get(usize::from(index)).copied()
            }
            _ => None,
        };
        match act {
            Some(act) => self.guess(Some(act), now),
            None => Moves::default(),
        }
    }

    fn guess(&mut self, guessed: Option<usize>, now: Instant) -> Moves {
        let mut moves = Moves::default();
        let Some(running) = &mut self.0 else {
            return moves;
        };
        let Phase::Acting {
            act,
            choices,
            wrong,
            ..
        } = &mut running.phase
        else {
            return moves;
        };
        let words = words_of(running.language);
        if guessed == Some(*act) {
            let act = *act;
            running.score += 1;
            running.missed = 0;
            let right = fill(one_of(&words.right), &[("{act}", name(words, act))]);
            running.rest(act, now, &mut moves);
            moves.send.push(DaemonToStage::PlayGesture {
                gesture: Gesture::Cheer,
            });
            moves.say(right);
            return moves;
        }
        let tried = choices.iter().position(|c| Some(*c) == guessed);
        if let Some(tried) = tried.and_then(|t| u8::try_from(t).ok())
            && !wrong.contains(&tried)
        {
            wrong.push(tried);
            let board = running.board();
            moves.send.extend(board);
        }
        moves.say(one_of(&words.wrong).to_owned());
        moves
    }

    /// A little help.
    pub fn hint(&mut self) -> Moves {
        let mut moves = Moves::default();
        if let Some(running) = &self.0
            && let Phase::Acting { act, .. } = running.phase
        {
            let words = words_of(running.language);
            let hint = words.acts.get(ACTS[act].key).map_or("", |a| &a.hint);
            moves.say(fill(&words.hint, &[("{hint}", hint)]));
        }
        moves
    }

    /// Nobody got it: it says what it was.
    fn miss(&mut self, now: Instant) -> Moves {
        let mut moves = Moves::default();
        let Some(running) = &mut self.0 else {
            return moves;
        };
        let Phase::Acting { act, .. } = running.phase else {
            return moves;
        };
        let words = words_of(running.language);
        running.missed += 1;
        let reveal = fill(&words.reveal, &[("{act}", name(words, act))]);
        running.rest(act, now, &mut moves);
        moves.say(reveal);
        if running.missed >= MOST_MISSED {
            let over = self.over(false);
            moves.send.extend(over.send);
            if let (Some(line), Some(over)) = (&mut moves.line, over.line) {
                line.push(' ');
                line.push_str(&over);
            }
        }
        moves
    }

    /// The user has had enough.
    pub fn stop(&mut self) -> Moves {
        let Some(running) = &self.0 else {
            return Moves::default();
        };
        let line = running.tally(&words_of(running.language).stopped);
        let mut moves = self.end();
        moves.say(line);
        moves
    }

    fn over(&mut self, finished: bool) -> Moves {
        let Some(running) = &self.0 else {
            return Moves::default();
        };
        let line = running.tally(&words_of(running.language).over);
        let mut moves = self.end();
        moves.say(line);
        moves.finished = finished;
        moves
    }

    /// Ends without a word.
    pub fn end(&mut self) -> Moves {
        let mut moves = Moves::default();
        if let Some(running) = self.0.take() {
            if let Phase::Acting { act, .. } = running.phase {
                quiet(act, &mut moves);
            }
            moves.send.push(DaemonToStage::CharadesOver);
        }
        moves
    }
}

/// What `text` means to the game in one language.
fn hear_in(language: Language, text: &str, rest: bool) -> Option<Heard> {
    let words = words_of(language);
    let said = Said::new(text, language);
    if !said.may_be_a_guess() || said.words == 0 {
        return None;
    }
    if rest {
        return said
            .starts_like(&words.guess_marks)
            .then_some(Heard::Nonsense);
    }
    if said.is_short() {
        if said.has_any(&words.stop_words) {
            return Some(Heard::Stop);
        }
        if said.has_any(&words.give_up_words) {
            return Some(Heard::GiveUp);
        }
        if said.has_any(&words.hint_words) {
            return Some(Heard::Hint);
        }
    }
    let mut named = ACTS
        .iter()
        .enumerate()
        .filter(|(_, act)| (words.acts.get(act.key)).is_some_and(|a| said.has_any(&a.words)));
    match (named.next(), named.next()) {
        (Some((act, _)), None) => Some(Heard::Guess(act)),
        _ => None,
    }
}

/// Stops what takes until it is stopped.
fn quiet(act: usize, moves: &mut Moves) {
    if matches!(ACTS[act].show, Show::Activity(_)) {
        moves.send.push(DaemonToStage::StopActivity);
    }
}

fn name(words: &Words, act: usize) -> &str {
    words.acts.get(ACTS[act].key).map_or("", |a| &a.name)
}

impl Running {
    fn tally(&self, line: &str) -> String {
        // A round that still runs does not count.
        let played = match self.phase {
            Phase::Acting { .. } => self.round.saturating_sub(1),
            Phase::Pause { .. } => self.round,
        };
        fill(
            line,
            &[
                ("{score}", &self.score.to_string()),
                ("{rounds}", &played.to_string()),
            ],
        )
    }

    fn next(&mut self, now: Instant, moves: &mut Moves) {
        let Some(act) = take(&mut self.left) else {
            return;
        };
        self.round += 1;
        let mut others: Vec<usize> = (self.acts.iter().copied()).filter(|a| *a != act).collect();
        let mut choices = vec![act];
        while choices.len() < CHOICES
            && let Some(other) = take(&mut others)
        {
            let group = ACTS[other].group;
            if group == 0 || choices.iter().all(|c| ACTS[*c].group != group) {
                choices.push(other);
            }
        }
        // The right one is not always the first.
        let first = drawn(choices.len());
        choices.swap(0, first);
        self.phase = Phase::Acting {
            act,
            since: now,
            shown: now,
            choices,
            wrong: Vec::new(),
        };
        moves.send.push(match ACTS[act].show {
            Show::Gesture(gesture) => DaemonToStage::PlayGesture { gesture },
            Show::Activity(activity) => DaemonToStage::StartActivity {
                activity,
                at: None,
                show: None,
            },
        });
        moves.send.extend(self.board());
        // The first round was just announced.
        if self.round > 1 {
            moves.say(one_of(&words_of(self.language).ask).to_owned());
        }
    }

    fn board(&self) -> Option<DaemonToStage> {
        let Phase::Acting { choices, wrong, .. } = &self.phase else {
            return None;
        };
        let words = words_of(self.shown);
        Some(DaemonToStage::Charades {
            choices: choices.iter().map(|c| name(words, *c).to_owned()).collect(),
            wrong: wrong.clone(),
            round: self.round,
            rounds: ROUNDS,
            score: self.score,
        })
    }

    fn rest(&mut self, act: usize, now: Instant, moves: &mut Moves) {
        quiet(act, moves);
        moves.send.push(DaemonToStage::CharadesOver);
        self.phase = Phase::Pause { until: now + PAUSE };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acting(game: &Game) -> (usize, &[usize]) {
        match game.0.as_ref().map(|r| &r.phase) {
            Some(Phase::Acting { act, choices, .. }) => (*act, choices),
            _ => panic!("no round"),
        }
    }

    fn position(key: &str) -> usize {
        ACTS.iter().position(|a| a.key == key).expect("an act")
    }

    #[test]
    fn every_language_has_words_for_every_act() {
        for language in Language::ALL {
            let words: Words = serde_json::from_str(source(language)).expect("words");
            assert_eq!(words.acts.len(), ACTS.len(), "{language:?}");
            for act in ACTS {
                let act_words = &words.acts[act.key];
                assert!(!act_words.name.is_empty(), "{language:?} {}", act.key);
                assert!(!act_words.hint.is_empty(), "{language:?} {}", act.key);
                // Who says the name of an answer has guessed it, and only it.
                let mut game = Game::default();
                game.start(language, UiLanguage::De, false, Instant::now());
                assert_eq!(
                    game.hear(&act_words.name, false),
                    Some(Heard::Guess(position(act.key))),
                    "{language:?} {}",
                    act.key
                );
            }
            for lines in [&words.ask, &words.right, &words.wrong] {
                assert!(!lines.is_empty(), "{language:?}");
            }
            assert!(words.right.iter().all(|l| l.contains("{act}")));
            assert!(words.hint.contains("{hint}") && words.reveal.contains("{act}"));
            for line in [&words.over, &words.stopped] {
                assert!(line.contains("{score}") && line.contains("{rounds}"));
            }
        }
    }

    #[test]
    fn face_to_face_it_is_about_what_can_be_seen_there() {
        for _ in 0..20 {
            let mut game = Game::default();
            game.start(Language::En, UiLanguage::En, true, Instant::now());
            let (act, choices) = acting(&game);
            assert!(choices.contains(&act) && choices.len() == CHOICES);
            assert!(choices.iter().all(|c| ACTS[*c].shows_close()));
        }
        let shown = ACTS.iter().filter(|act| act.shows_close()).count();
        assert!(shown > usize::from(ROUNDS), "enough for a game");
    }

    #[test]
    fn the_answers_are_written_as_the_menus_are() {
        let mut game = Game::default();
        let moves = game.start(Language::En, UiLanguage::De, false, Instant::now());
        let (_, shown) = acting(&game);
        let german: Vec<String> = (shown.iter())
            .map(|act| name(words_of(Language::De), *act).to_owned())
            .collect();
        let sent = moves.send.iter().find_map(|m| match m {
            DaemonToStage::Charades { choices, .. } => Some(choices),
            _ => None,
        });
        assert_eq!(sent, Some(&german));
        assert_eq!(moves.line.as_deref(), Some(Game::opening(Language::En)));
        // Said in either language.
        let wave = Some(Heard::Guess(position("wave")));
        assert_eq!(game.hear("Winken", false), wave);
        assert_eq!(game.hear("Waving", false), wave);
    }

    #[test]
    fn five_rounds_with_four_different_answers() {
        let mut game = Game::default();
        let mut now = Instant::now();
        game.start(Language::En, UiLanguage::En, false, now);
        for round in 1..=ROUNDS {
            let (act, choices) = acting(&game);
            assert_eq!(choices.len(), CHOICES);
            assert!(choices.contains(&act));
            let index = choices.iter().position(|c| *c == act).expect("among them");
            let mut unique = choices.to_vec();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), CHOICES);
            let moves = game.choose(u8::try_from(index).expect("small"), now);
            assert!(moves.line.is_some(), "round {round}");
            now += PAUSE;
            let moves = game.tick(now);
            if round == ROUNDS {
                assert!(moves.finished);
                assert!(moves.line.expect("score").contains("5 of 5"));
            }
        }
        assert!(!game.runs());
    }

    #[test]
    fn a_wrong_answer_is_crossed_out() {
        let mut game = Game::default();
        let now = Instant::now();
        game.start(Language::En, UiLanguage::En, false, now);
        let (act, choices) = acting(&game);
        let index = choices.iter().position(|c| *c != act).expect("another");
        let index = u8::try_from(index).expect("small");
        let moves = game.choose(index, now);
        assert!(
            moves
                .send
                .iter()
                .any(|m| matches!(m, DaemonToStage::Charades { wrong, .. } if *wrong == [index]))
        );
        // Twice does nothing.
        assert_eq!(game.choose(index, now), Moves::default());
    }

    #[test]
    fn nobody_answers_and_it_ends() {
        let mut game = Game::default();
        let mut now = Instant::now();
        game.start(Language::De, UiLanguage::De, false, now);
        now += PATIENCE;
        let first = game.tick(now);
        assert!(first.line.expect("reveal").starts_with("Das war"));
        now += PAUSE;
        game.tick(now);
        now += PATIENCE;
        let second = game.tick(now);
        assert!(second.send.contains(&DaemonToStage::CharadesOver));
        assert!(!second.finished);
        assert!(!game.runs());
    }

    #[test]
    fn it_hears_guesses_and_leaves_talk_alone() {
        let mut game = Game::default();
        game.start(Language::De, UiLanguage::De, false, Instant::now());
        let wave = Some(Heard::Guess(position("wave")));
        assert_eq!(game.hear("Du winkst!", false), wave);
        assert_eq!(game.hear("Stopp", false), Some(Heard::Stop));
        assert_eq!(game.hear("Keine Ahnung.", false), Some(Heard::GiveUp));
        assert_eq!(game.hear("Gib mir einen Tipp", false), Some(Heard::Hint));
        assert_eq!(game.hear("Bist du ein Vogel?", true), Some(Heard::Nonsense));
        assert_eq!(game.hear("Wie spät ist es?", false), None);
        assert_eq!(game.hear("Wie spät ist es?", true), None);
        let long = "Ich habe gestern beim Winken mit meiner Oma lange über das Wetter und die Schule geredet";
        assert_eq!(game.hear(long, false), None);
        game.stop();
        assert_eq!(game.hear("winken", false), None);
    }
}
