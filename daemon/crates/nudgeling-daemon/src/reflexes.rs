//! What it does and answers without a language model: small games, moves,
//! alarms and a little small talk.
//!
//! With a model only the games and moves run here ([`Reflexes::play_or_move`])
//! and the model talks about them. Without one, or if it fails,
//! [`Reflexes::answer`] has the last word. Requests are recognised in German
//! and English, the answers come in every language the figure speaks.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Datelike as _, Local, TimeZone, Timelike as _};
use nudgeling_brain::companion::alarms::{AlarmWish, ClockTime};
use nudgeling_brain::companion::lines::{self, Topic, fill};
use nudgeling_brain::companion::{Now, Reaction};
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine as _};
use nudgeling_protocol::{Activity, DaemonToStage, Expression, Gesture, Language, Together};

use crate::body::{self, Ability, Answer, Body};
use crate::dice::Throw;
use crate::guessing::{self, number_word};
use crate::ipc::StageHub;
use crate::life::{self, SharedCompanion};
use crate::rps::{self, Round};
use crate::settings::SharedSettings;

const GAME_BUBBLE_MS: u32 = 4000;
/// Longer sentences are no small talk.
const SMALL_TALK_WORDS: usize = 6;

/// What the language model has to know about something that was handled here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForModel {
    /// Goes to the end of the user's message.
    Note(String),
    /// As if the model had moved the body itself.
    Moved(&'static Ability, Answer),
}

/// Something that was handled without the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handled {
    /// For the model, if there is one.
    pub for_model: ForModel,
    /// What the figure says without one.
    pub line: String,
}

/// An answer without the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// What the figure says.
    pub line: String,
    /// `false`: it did not know what the user wants.
    pub understood: bool,
}

/// How the user speaks to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// "Gut gemacht!"
    Praise,
    /// "Du bist doof."
    Scolding,
}

#[derive(Debug, Default)]
struct Games {
    hands: rps::Game,
    guessing: guessing::Game,
}

/// Answers without a language model. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Reflexes {
    hub: StageHub,
    companion: SharedCompanion,
    body: Option<Body>,
    settings: SharedSettings,
    mood: Arc<Mutex<DefaultMoodEngine>>,
    games: Arc<Mutex<Games>>,
}

impl Reflexes {
    /// No game is going on yet. Without a `body` it does not move.
    #[must_use]
    pub fn new(
        hub: StageHub,
        companion: SharedCompanion,
        body: Option<Body>,
        settings: SharedSettings,
        mood: Arc<Mutex<DefaultMoodEngine>>,
    ) -> Self {
        Self {
            hub,
            companion,
            body,
            settings,
            mood,
            games: Arc::default(),
        }
    }

    fn language(&self) -> Language {
        self.settings.get().figure_language
    }

    fn games(&self) -> MutexGuard<'_, Games> {
        self.games.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn words(&self, topic: Topic) -> String {
        life::lock(&self.companion).words(topic)
    }

    fn show(&self, gesture: Option<Gesture>, bubble: String) {
        if let Some(gesture) = gesture {
            self.hub.send(DaemonToStage::PlayGesture { gesture });
        }
        self.hub.send(DaemonToStage::ShowBubble {
            text: bubble,
            duration_ms: GAME_BUBBLE_MS,
        });
    }

    /// Plays along or moves if `text` asks for it.
    pub fn play_or_move(&self, text: &str) -> Option<Handled> {
        let language = self.language();
        let event = self.games().guessing.hear(text, language);
        if let Some(event) = event {
            return Some(self.guessed(event));
        }
        let (round, waits) = {
            let mut games = self.games();
            let round = games.hands.hear(text, language);
            (round, games.hands.waits_for_hand())
        };
        if let Some(round) = round {
            return Some(self.played(round));
        }
        if waits {
            return Some(Handled {
                for_model: ForModel::Note(rps::invitation(language).to_owned()),
                line: self.words(Topic::RpsInvite),
            });
        }
        if let Some(throw) = Throw::hear(text, language) {
            return Some(self.threw(&throw));
        }
        let body = self.body.as_ref()?;
        let ability = body::hear(text, language)?;
        let answer = body.asked(ability);
        let line = ability.line(&answer, &self.companion);
        Some(Handled {
            for_model: ForModel::Moved(ability, answer),
            line,
        })
    }

    fn guessed(&self, event: guessing::Event) -> Handled {
        let language = self.language();
        let bubble = event.bubble(language);
        self.show(event.gesture(), bubble.clone());
        if matches!(event, guessing::Event::Found { .. }) {
            life::lock(&self.companion).played(Now::at(&Local::now()));
        }
        Handled {
            for_model: ForModel::Note(event.note(language)),
            line: bubble,
        }
    }

    fn played(&self, round: Round) -> Handled {
        tracing::info!(?round, "rock-paper-scissors");
        let language = self.language();
        let shown = fill(
            &lines::of(language).shows_hand,
            &[("{hand}", rps::hand_name(round.buddy, language))],
        );
        self.show(Some(round.gesture()), shown.clone());
        let result = {
            let mut companion = life::lock(&self.companion);
            companion.played(Now::at(&Local::now()));
            companion.round_over(round.user_won())
        };
        Handled {
            for_model: ForModel::Note(round.note(language)),
            line: format!("{shown} {result}"),
        }
    }

    fn threw(&self, throw: &Throw) -> Handled {
        let language = self.language();
        let bubble = throw.bubble(language);
        self.show(throw.gesture(), bubble.clone());
        Handled {
            for_model: ForModel::Note(throw.note(language)),
            line: bubble,
        }
    }

    /// Answers `text` on its own.
    #[must_use]
    pub fn answer(&self, text: &str) -> Reply {
        self.answer_after(text, self.play_or_move(text))
    }

    /// The same if [`Self::play_or_move`] was asked already.
    #[must_use]
    pub fn answer_after(&self, text: &str, handled: Option<Handled>) -> Reply {
        let line = handled
            .map(|handled| handled.line)
            .or_else(|| self.obey(text));
        let understood = line.is_some();
        Reply {
            line: line.unwrap_or_else(|| self.words(Topic::NotUnderstood)),
            understood,
        }
    }

    /// Alarms, questions and small talk.
    fn obey(&self, text: &str) -> Option<String> {
        let now = Local::now();
        let line = match hear(text)? {
            Order::Alarm { wish, text } => self.set_alarm(wish, &text, &now),
            Order::UnclearAlarm => self.words(Topic::AlarmFailed),
            Order::ListAlarms => self.list_alarms(&now),
            Order::ClearAlarms => {
                let mut companion = life::lock(&self.companion);
                let topic = if companion.cancel_all_alarms() {
                    Topic::AlarmsGone
                } else {
                    Topic::AlarmsNone
                };
                companion.words(topic)
            }
            Order::Pomodoro(on) => self.pomodoro(on),
            Order::Time => {
                let time = format!("{:02}:{:02}", now.hour(), now.minute());
                fill(&lines::of(self.language()).clock, &[("{time}", &time)])
            }
            Order::Date => fill(
                &self.words(Topic::Date),
                &[
                    ("{day}", &now.day().to_string()),
                    ("{month}", &now.month().to_string()),
                ],
            ),
            Order::HowAreYou => {
                let mood = self.mood.lock().unwrap_or_else(PoisonError::into_inner);
                let label = mood.snapshot().label;
                drop(mood);
                let mut companion = life::lock(&self.companion);
                let feeling = companion.feeling(Now::at(&now), label, None);
                companion.words(feeling.topic())
            }
            Order::Say(topic) => self.words(topic),
        };
        Some(line)
    }

    fn set_alarm<Tz: TimeZone>(&self, wish: AlarmWish, text: &str, now: &DateTime<Tz>) -> String {
        let mut companion = life::lock(&self.companion);
        match companion.add_alarm(wish, text, now) {
            Ok(alarm) => {
                let when = alarm.when(now, companion.language());
                fill(&companion.words(Topic::TimerSet), &[("{when}", &when)])
            }
            Err(err) => {
                tracing::info!(%err, "alarm not set");
                companion.words(Topic::AlarmFailed)
            }
        }
    }

    fn list_alarms<Tz: TimeZone>(&self, now: &DateTime<Tz>) -> String {
        let mut companion = life::lock(&self.companion);
        let language = companion.language();
        let list: Vec<String> = companion
            .state()
            .alarms
            .iter()
            .map(|alarm| {
                let when = alarm.when(now, language);
                if alarm.text.is_empty() {
                    when
                } else {
                    format!("{when} ({})", alarm.text)
                }
            })
            .collect();
        if list.is_empty() {
            return companion.words(Topic::AlarmsNone);
        }
        // The user's words go in last: they may look like a place.
        fill(
            &companion.words(Topic::AlarmsAre),
            &[("{list}", &list.join(", "))],
        )
    }

    fn pomodoro(&self, on: bool) -> String {
        let mut companion = life::lock(&self.companion);
        if on {
            companion.start_pomodoro(Now::at(&Local::now()));
            companion.words(Topic::PomodoroOn)
        } else {
            companion.stop_pomodoro();
            companion.words(Topic::PomodoroOff)
        }
    }

    /// Reacts to praise and harsh words; what it says about them is up to the
    /// caller.
    pub fn hear_tone(&self, text: &str) -> Option<Reaction> {
        let now = Now::at(&Local::now());
        let tone = tone(&words(&text.to_lowercase()))?;
        let mut companion = life::lock(&self.companion);
        Some(match tone {
            Tone::Praise => companion.praised(now),
            Tone::Scolding => companion.scolded(now),
        })
    }

    /// The user chose something on the page "Zusammen". Returns what it says
    /// about it.
    pub fn together(&self, what: Together) -> Option<Reaction> {
        let line = match what {
            Together::Timer { minutes } => {
                self.set_alarm(AlarmWish::In { minutes }, "", &Local::now())
            }
            Together::CancelAlarm { id } => {
                life::lock(&self.companion).cancel_alarm(id);
                return None;
            }
            Together::Pomodoro { on } => self.pomodoro(on),
            Together::ShowHand { hand } => self.played(Round::against(hand)?).line,
            Together::Coin => self.threw(&Throw::coin()?).line,
            Together::Dice => self.threw(&Throw::dice(1)?).line,
            Together::GuessNumber => {
                let event = self.games().guessing.start()?;
                self.guessed(event).line
            }
            Together::Dance => return self.moves("dance"),
            Together::Activity { activity } => {
                return self.moves(match activity {
                    Activity::Read => "read_a_book",
                    Activity::Tea => "drink_tea",
                    Activity::Fish => "go_fishing",
                    Activity::Sleep => "sleep",
                });
            }
        };
        Some(says(line))
    }

    fn moves(&self, name: &str) -> Option<Reaction> {
        let ability = body::ability(name)?;
        let answer = self.body.as_ref()?.asked_in_menu(ability);
        Some(says(ability.line(&answer, &self.companion)))
    }
}

fn says(line: String) -> Reaction {
    Reaction {
        face: Some((Expression::Happy, 2000)),
        line: Some(line),
        ..Reaction::default()
    }
}

/// What the user wants.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Order {
    Alarm {
        wish: AlarmWish,
        text: String,
    },
    /// An alarm without a time.
    UnclearAlarm,
    ListAlarms,
    ClearAlarms,
    Pomodoro(bool),
    Time,
    Date,
    HowAreYou,
    Say(Topic),
}

/// Lower-case words; a colon or point between digits belongs to the word.
fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == ':' || c == '.'))
        .map(|w| w.trim_matches([':', '.']))
        .filter(|w| !w.is_empty())
        .collect()
}

fn has(words: &[&str], any: &[&str]) -> bool {
    words.iter().any(|w| any.contains(w))
}

/// `phrase` as neighbouring words.
fn says_so(words: &[&str], phrase: &str) -> bool {
    let phrase: Vec<&str> = phrase.split(' ').collect();
    words.windows(phrase.len()).any(|w| w == phrase)
}

fn any_phrase(words: &[&str], phrases: &[&str]) -> bool {
    phrases.iter().any(|p| says_so(words, p))
}

fn hear(text: &str) -> Option<Order> {
    let lower = text.to_lowercase();
    let words = words(&lower);
    if let Some(order) = hear_clocks(text, &words) {
        return Some(order);
    }
    let asks = [
        (
            Order::Time,
            &[
                "wie spät",
                "viel uhr",
                "wieviel uhr",
                "uhrzeit",
                "what time",
                "the time",
            ] as &[&str],
        ),
        (
            Order::Date,
            &[
                "welcher tag",
                "welchen tag",
                "welches datum",
                "das datum",
                "der wievielte",
                "what day",
                "the date",
                "what date",
            ],
        ),
        (
            Order::Say(Topic::CanDo),
            &[
                "was kannst du",
                "kannst du alles",
                "what can you do",
                "hilfe",
                "help",
            ],
        ),
        (Order::Say(Topic::Joke), &["witz", "joke"]),
        (
            Order::HowAreYou,
            &[
                "wie geht",
                "wie gehts",
                "alles gut",
                "alles klar",
                "bist du müde",
                "bist du hungrig",
                "hast du hunger",
                "how are you",
                "how do you feel",
                "are you okay",
                "are you tired",
                "are you hungry",
            ],
        ),
    ];
    if words.len() <= 9
        && let Some((order, _)) = asks.into_iter().find(|(_, p)| any_phrase(&words, p))
    {
        return Some(order);
    }
    if let Some(tone) = tone(&words) {
        return Some(Order::Say(match tone {
            Tone::Praise => Topic::Praised,
            Tone::Scolding => Topic::Scolded,
        }));
    }
    small_talk(&lower, &words).map(Order::Say)
}

/// Greetings and thanks, a few of them in every language it speaks.
fn small_talk(lower: &str, words: &[&str]) -> Option<Topic> {
    const THANKS: &[&str] = &[
        "danke",
        "dankeschön",
        "thanks",
        "thank",
        "merci",
        "gracias",
        "grazie",
        "obrigado",
        "obrigada",
        "спасибо",
    ];
    const BYE: &[&str] = &[
        "tschüss",
        "tschüs",
        "ciao",
        "bye",
        "goodbye",
        "wiedersehen",
        "au revoir",
        "adiós",
        "arrivederci",
        "tchau",
        "пока",
        "bis bald",
        "bis später",
        "bis morgen",
        "bis dann",
        "see you",
    ];
    const HELLO: &[&str] = &[
        "hallo",
        "hi",
        "hey",
        "moin",
        "servus",
        "hello",
        "guten morgen",
        "guten tag",
        "guten abend",
        "good morning",
        "good evening",
        "bonjour",
        "salut",
        "hola",
        "buongiorno",
        "olá",
        "привет",
        "здравствуй",
    ];
    // Written without spaces between the words.
    let holds = |any: &[&str]| any.iter().any(|w| lower.contains(w));
    if words.len() > SMALL_TALK_WORDS {
        return None;
    }
    if any_phrase(words, THANKS) || holds(&["谢谢", "ありがとう", "고마워", "감사"]) {
        Some(Topic::Welcome)
    } else if any_phrase(words, BYE) || holds(&["再见", "さようなら", "またね", "잘 가"])
    {
        Some(Topic::Bye)
    } else if any_phrase(words, HELLO) || holds(&["你好", "こんにちは", "おはよう", "안녕"])
    {
        Some(Topic::Hello)
    } else {
        None
    }
}

/// Praise or harsh words for the figure itself.
fn tone(words: &[&str]) -> Option<Tone> {
    const PRAISE: &[&str] = &[
        "gut gemacht",
        "super gemacht",
        "toll gemacht",
        "hab dich lieb",
        "habe dich lieb",
        "mag dich",
        "liebe dich",
        "well done",
        "good job",
        "love you",
        "i like you",
    ];
    const NICE: &[&str] = &[
        "süß",
        "lieb",
        "toll",
        "super",
        "klasse",
        "großartig",
        "brav",
        "schlau",
        "niedlich",
        "witzig",
        "lustig",
        "cute",
        "sweet",
        "great",
        "awesome",
        "clever",
        "funny",
        "adorable",
        "amazing",
    ];
    const SCOLDING: &[&str] = &[
        "du nervst",
        "halt den mund",
        "halt die klappe",
        "hasse dich",
        "schäm dich",
        "shut up",
        "hate you",
        "you annoy me",
    ];
    const NASTY: &[&str] = &[
        "doof",
        "blöd",
        "dumm",
        "böse",
        "hässlich",
        "nervig",
        "gemein",
        "unnütz",
        "stupid",
        "dumb",
        "ugly",
        "annoying",
        "useless",
    ];
    if words.len() > 8
        || has(
            words,
            &["nicht", "nie", "not", "don", "never", "warum", "why"],
        )
    {
        return None;
    }
    let about_it = any_phrase(
        words,
        &["du bist", "bist du", "you are", "you re", "are you"],
    ) || words.len() == 1;
    if any_phrase(words, SCOLDING) || about_it && has(words, NASTY) {
        Some(Tone::Scolding)
    } else if any_phrase(words, PRAISE) || about_it && has(words, NICE) {
        Some(Tone::Praise)
    } else {
        None
    }
}

fn hear_clocks(text: &str, words: &[&str]) -> Option<Order> {
    let stops = has(
        words,
        &[
            "aus",
            "stopp",
            "stop",
            "stoppe",
            "lösch",
            "lösche",
            "löschen",
            "abbrechen",
            "brich",
            "beende",
            "weg",
            "cancel",
            "delete",
            "clear",
            "remove",
            "off",
            "end",
        ],
    );
    if has(words, &["pomodoro", "pomodoros"]) {
        return Some(Order::Pomodoro(!stops));
    }
    let clock = has(
        words,
        &[
            "timer",
            "wecker",
            "alarm",
            "alarme",
            "alarms",
            "kurzzeitwecker",
            "stoppuhr",
            "erinnerung",
            "erinnerungen",
            "reminder",
            "reminders",
        ],
    );
    let reminds = has(words, &["erinner", "erinnere", "remind"])
        || has(words, &["weck", "wecke", "wake"]) && has(words, &["mich", "me"]);
    if !clock && !reminds || has(words, &["nicht", "not", "don"]) {
        return None;
    }
    if let Some((wish, used)) = when(words, clock) {
        let text = if reminds {
            about(text, words, &used)
        } else {
            String::new()
        };
        return Some(Order::Alarm { wish, text });
    }
    if stops {
        return Some(Order::ClearAlarms);
    }
    let asks = [
        "welche", "welcher", "was", "wann", "wie", "zeig", "zeige", "gibt", "läuft", "laufen",
        "which", "what", "when", "show", "list", "any",
    ];
    if has(words, &asks) {
        return Some(Order::ListAlarms);
    }
    Some(Order::UnclearAlarm)
}

/// "7", "sieben", "7:30"; the article counts only before a unit.
fn number(word: &str) -> Option<u32> {
    word.parse().ok().or_else(|| number_word(word))
}

/// The time in `words` and which of them it takes. `alone`: a number without a
/// unit counts as minutes.
fn when(words: &[&str], alone: bool) -> Option<(AlarmWish, std::ops::Range<usize>)> {
    duration(words)
        .map(|(minutes, used)| (AlarmWish::In { minutes }, used))
        .or_else(|| {
            let (clock, used) = clock(words)?;
            let daily = has(words, &["täglich", "jeden", "every", "daily"]);
            Some((AlarmWish::At { clock, daily }, used))
        })
        .or_else(|| {
            let i = words.iter().position(|w| alone && number(w).is_some())?;
            // "Wecker 7:30" was a time of day above.
            let minutes = number(words[i])?;
            Some((AlarmWish::In { minutes }, i..i + 1))
        })
}

/// "10 Minuten", "eine halbe Stunde", "1 Stunde 30 Minuten".
fn duration(words: &[&str]) -> Option<(u32, std::ops::Range<usize>)> {
    let unit = |word: &str| match word {
        "minute" | "minuten" | "min" | "minutes" | "mins" => Some(1),
        "stunde" | "stunden" | "std" | "h" | "hour" | "hours" => Some(60),
        _ => None,
    };
    let (mut total, mut from, mut to) = (0_u32, None, 0);
    for (i, word) in words.iter().enumerate() {
        let whole = match *word {
            "viertelstunde" => Some(15),
            "dreiviertelstunde" => Some(45),
            _ => None,
        };
        // "10min"
        let digits = word.trim_end_matches(char::is_alphabetic);
        let joined = (!digits.is_empty() && digits.len() < word.len())
            .then(|| Some(digits.parse::<u32>().ok()? * unit(&word[digits.len()..])?))
            .flatten();
        let (minutes, start) = if let Some(minutes) = whole.or(joined) {
            (minutes, i)
        } else if let (Some(unit), Some(before)) = (unit(word), i.checked_sub(1)) {
            match words[before] {
                "halbe" | "halben" | "half" => (unit / 2, before),
                "anderthalb" | "eineinhalb" => (unit + unit / 2, before),
                "a" | "an" | "ein" | "eine" | "einer" | "one"
                    if before > 0 && words[before - 1] == "half" =>
                {
                    (unit / 2, before - 1)
                }
                "a" | "an" | "ein" | "eine" | "einer" | "one" => (unit, before),
                number_text => {
                    let count = number(number_text)?;
                    (count.checked_mul(unit)?, before)
                }
            }
        } else {
            continue;
        };
        total = total.checked_add(minutes)?;
        from.get_or_insert(start);
        to = i + 1;
    }
    from.filter(|_| total > 0).map(|from| (total, from..to))
}

/// "um 7:30", "um halb acht", "7 Uhr 30", "at 6 pm".
fn clock(words: &[&str]) -> Option<(ClockTime, std::ops::Range<usize>)> {
    for (i, word) in words.iter().enumerate() {
        let next = |n: usize| words.get(i + n).copied().unwrap_or_default();
        let named = i > 0 && matches!(words[i - 1], "um" | "at" | "gegen" | "für" | "for");
        if *word == "halb"
            && let Some(hour) = number(next(1)).filter(|h| (1..=24).contains(h))
        {
            let clock = ClockTime {
                hour: hour - 1,
                minute: 30,
            };
            return Some((clock, i..i + 2));
        }
        let half = |hour: u32| match (next(1), hour) {
            ("pm", 1..=11) => hour + 12,
            ("am", 12) => 0,
            _ => hour,
        };
        if word.contains([':', '.']) {
            let mut clock = ClockTime::parse(word)?;
            clock.hour = half(clock.hour);
            return Some((clock, i..i + 2));
        }
        let oclock = matches!(next(1), "uhr" | "am" | "pm" | "o");
        let Some(hour) = number(word).filter(|h| (named || oclock) && *h < 24) else {
            continue;
        };
        let minute = (next(1) == "uhr")
            .then(|| number(next(2)).filter(|m| *m < 60))
            .flatten();
        let clock = ClockTime {
            hour: half(hour),
            minute: minute.unwrap_or(0),
        };
        return Some((
            clock,
            i..i + 1 + usize::from(oclock) + usize::from(minute.is_some()),
        ));
    }
    None
}

/// What to be reminded of, as the user wrote it: "an den Tee", "to call mum".
fn about(text: &str, lower: &[&str], time: &std::ops::Range<usize>) -> String {
    let original = words(text);
    // Upper and lower case have the same words, except in very rare cases.
    if original.len() != lower.len() {
        return String::new();
    }
    let me = lower
        .iter()
        .position(|w| matches!(*w, "mich" | "me"))
        .map_or(0, |i| i + 1);
    let kept: Vec<(usize, &str)> = (me..lower.len())
        .filter(|i| !time.contains(i))
        .filter(|i| {
            // "in", "um" or "at" belongs to the time.
            i + 1 != time.start || !matches!(lower[*i], "in" | "um" | "at" | "gegen")
        })
        .map(|i| (i, original[i]))
        .collect();
    let extra = |w: &str| {
        matches!(
            w.to_lowercase().as_str(),
            "an" | "daran"
                | "to"
                | "of"
                | "about"
                | "that"
                | "bitte"
                | "please"
                | "mal"
                | "dass"
                | "up"
                | "auf"
                | "täglich"
                | "jeden"
                | "tag"
                | "every"
                | "day"
                | "daily"
                | "morgen"
        )
    };
    let start = kept.iter().position(|(_, w)| !extra(w));
    let Some(start) = start else {
        return String::new();
    };
    let mut kept = &kept[start..];
    while let [rest @ .., (_, last)] = kept
        && extra(last)
    {
        kept = rest;
    }
    kept.iter().map(|(_, w)| *w).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::companion::needs::Temperament;
    use nudgeling_brain::mood::Personality;
    use nudgeling_protocol::Hand;

    fn alarm(text: &str) -> Option<(AlarmWish, String)> {
        match hear(text) {
            Some(Order::Alarm { wish, text }) => Some((wish, text)),
            _ => None,
        }
    }

    #[test]
    fn hears_timers() {
        for (text, minutes, about) in [
            ("Timer 10 Minuten", 10, ""),
            ("Stell einen Timer auf zehn Minuten", 10, ""),
            ("Timer 5", 5, ""),
            ("Stell bitte einen Timer für eine halbe Stunde", 30, ""),
            ("Timer eine Stunde 30 Minuten", 90, ""),
            ("Timer 25min", 25, ""),
            ("Wecker in einer Viertelstunde", 15, ""),
            ("Weck mich in einer Stunde", 60, ""),
            ("Erinner mich in 20 Minuten an den Tee", 20, "den Tee"),
            (
                "Erinnere mich an die Wäsche in 45 Minuten",
                45,
                "die Wäsche",
            ),
            ("Set a timer for twenty minutes", 20, ""),
            ("Remind me in half an hour to call Anna", 30, "call Anna"),
        ] {
            let wish = AlarmWish::In { minutes };
            assert_eq!(alarm(text), Some((wish, about.into())), "{text}");
        }
    }

    #[test]
    fn hears_alarms_at_a_time() {
        for (text, hour, minute, daily, about) in [
            ("Weck mich um 7:30", 7, 30, false, ""),
            ("Wecker um halb acht", 7, 30, false, ""),
            ("Stell den Wecker auf 6 Uhr 45", 6, 45, false, ""),
            ("Weck mich jeden Tag um sieben Uhr", 7, 0, true, ""),
            ("Wake me up at 6 pm", 18, 0, false, ""),
            (
                "Erinnere mich um 14 Uhr an das Meeting",
                14,
                0,
                false,
                "das Meeting",
            ),
        ] {
            let wish = AlarmWish::At {
                clock: ClockTime { hour, minute },
                daily,
            };
            assert_eq!(alarm(text), Some((wish, about.into())), "{text}");
        }
    }

    #[test]
    fn hears_the_other_orders() {
        for (text, order) in [
            ("Timer", Order::UnclearAlarm),
            ("Welche Wecker sind gestellt?", Order::ListAlarms),
            ("Lösch den Timer", Order::ClearAlarms),
            ("Starte einen Pomodoro", Order::Pomodoro(true)),
            ("Pomodoro stopp", Order::Pomodoro(false)),
            ("Wie spät ist es?", Order::Time),
            ("Welcher Tag ist heute?", Order::Date),
            ("Wie geht's dir?", Order::HowAreYou),
            ("How are you?", Order::HowAreYou),
            ("Was kannst du?", Order::Say(Topic::CanDo)),
            ("Erzähl mir einen Witz", Order::Say(Topic::Joke)),
            ("Hallo!", Order::Say(Topic::Hello)),
            ("Bonjour !", Order::Say(Topic::Hello)),
            ("Danke dir", Order::Say(Topic::Welcome)),
            ("ありがとう", Order::Say(Topic::Welcome)),
            ("Bis später", Order::Say(Topic::Bye)),
            ("Du bist süß", Order::Say(Topic::Praised)),
            ("Gut gemacht!", Order::Say(Topic::Praised)),
            ("Du bist doof", Order::Say(Topic::Scolded)),
        ] {
            assert_eq!(hear(text), Some(order), "{text}");
        }
        for text in [
            "Du bist nicht doof",
            "Mein Chef war heute gemein zu mir",
            "Was hältst du von Rom?",
            "Ich brauche keinen Kaffee",
            "",
        ] {
            assert_eq!(hear(text), None, "{text}");
        }
    }

    fn reflexes() -> Reflexes {
        Reflexes::new(
            StageHub::new(),
            life::load_companion(None, Temperament::Curious, 3),
            None,
            SharedSettings::default(),
            Arc::new(Mutex::new(DefaultMoodEngine::new(
                Personality::default(),
                1,
            ))),
        )
    }

    #[test]
    fn answers_and_acts_without_a_model() {
        let it = reflexes();
        let reply = it.answer("Timer 10 Minuten");
        assert!(reply.understood && !reply.line.contains('{'), "{reply:?}");
        let set = |it: &Reflexes| life::lock(&it.companion).state().alarms.iter().count();
        assert_eq!(set(&it), 1);
        assert!(it.answer("Welche Timer laufen?").line.contains("um "));
        assert!(it.answer("Lösche alle Timer").understood);
        assert_eq!(set(&it), 0);
        let reply = it.answer("Schere, Stein, Papier: Stein!");
        assert!(reply.line.contains("Schnick"), "{reply:?}");
        assert!(!it.answer("Was hältst du von Rom?").understood);
        assert!(it.answer("Wie spät ist es?").line.contains("Uhr"));
    }

    #[test]
    fn the_menu_starts_the_same_things() {
        let it = reflexes();
        for what in [
            Together::Timer { minutes: 3 },
            Together::Pomodoro { on: true },
            Together::ShowHand { hand: Hand::Paper },
            Together::Coin,
            Together::Dice,
            Together::GuessNumber,
        ] {
            let reaction = it.together(what).expect("a reaction");
            assert!(reaction.line.is_some_and(|l| !l.is_empty()), "{what:?}");
        }
        // The number is the same one that is guessed by voice.
        assert!(matches!(
            it.play_or_move("Ist es die 50?").map(|h| h.for_model),
            Some(ForModel::Note(_))
        ));
        assert!(it.together(Together::CancelAlarm { id: 1 }).is_none());
        assert_eq!(life::lock(&it.companion).state().alarms.iter().count(), 0);
    }
}
