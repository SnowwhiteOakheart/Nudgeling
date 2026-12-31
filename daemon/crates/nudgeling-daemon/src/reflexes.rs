//! What it does and answers without a language model: small games, moves,
//! alarms and a little small talk.
//!
//! With a model only the games and moves run here ([`Reflexes::play_or_move`])
//! and the model talks about them. Without one, or if it fails,
//! [`Reflexes::answer`] has the last word. Requests are recognised in German
//! and English, the answers come in every language the figure speaks.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use jiff::ZonedDateTime;
use nudgeling_brain::companion::alarms::{Alarm, AlarmWish, ClockTime};
use nudgeling_brain::companion::book;
use nudgeling_brain::companion::closing::is_nothing;
use nudgeling_brain::companion::friends::cards::wants_card;
use nudgeling_brain::companion::friends::words::Say;
use nudgeling_brain::companion::hearing;
use nudgeling_brain::companion::lines::{self, Topic, fill};
use nudgeling_brain::companion::profile::Heard;
use nudgeling_brain::companion::recurrence::Repeat;
use nudgeling_brain::companion::{Now, Reaction};
use nudgeling_brain::dates;
use nudgeling_brain::memory::MemoryStore;
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine as _};
use nudgeling_desktop::DesktopAdapter;
use nudgeling_protocol::{
    Activity, CardGame, CardPick, CharadesPick, DaemonToStage, Expression, Gesture, Language,
    MenuPage, PromptLanguage, Shown, Together,
};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::backup::Backups;
use crate::body::{self, Ability, Answer, Body};
use crate::card_table::Cards;
use crate::charades::{self, Heard as CharadesHeard};
use crate::closet::Closet;
use crate::cooking::Kitchen;
use crate::datebook;
use crate::dice::Throw;
use crate::errands::{self, Errands, Outcome};
use crate::everyday::{Everyday, Mode};
use crate::games::{self, Wish as GameWish};
use crate::gist::Gist;
use crate::guessing::{self, Picked, Range, number_word};
use crate::identity::{self, Identity};
use crate::ipc::StageHub;
use crate::life::{self, BLUSH, Life, SharedCompanion};
use crate::notepad::Notepad;
use crate::parlour::{self, Parlour};
use crate::recess;
use crate::reckon;
use crate::rps::{self, Round};
use crate::settings::SharedSettings;
use crate::songs;
use crate::tools::VoiceTools;
use crate::visit::door::{Asked, Door};
use crate::voice_config::DEFAULT_NAME;
use crate::weather::{Day, Report, Weather, WeatherError};

/// It works along for as long as the user does.
const WORK_PHASE: Duration = Duration::from_secs(25 * 60);
/// A stage that does not answer; hopping down from a window is included.
const SHOWN_WITHIN: Duration = Duration::from_secs(14);
pub(crate) const GAME_BUBBLE_MS: u32 = 4000;
/// So long an answer to a question of its own counts.
const ASKED_WITHIN: Duration = Duration::from_secs(90);
/// What it may offer if it did not quite understand: things it can do. Whether
/// the user is sad or it is praised is not guessed.
#[rustfmt::skip]
const OFFERS: &[&str] = &[
    "time", "date", "weather", "song", "needs", "can_do", "joke", "story", "sing", "encourage", "pomodoro_on",
    "pomodoro_off", "coin", "dice", "guess", "number", "rps", "ball", "games_are", "play_hide_and_seek",
    "play_tic_tac_toe", "play_four_in_a_row", "tasks_are", "appointments_are", "day_ahead", "day_back", "day_done", "finds", "stay_here", "stay_free",
    "next_screen", "work_along", "about_user", "wave", "dance", "jump", "clap", "turn_around", "stretch",
    "heart", "cheer", "sit_down", "get_down", "come_here", "jump_to_next_window", "read_a_book", "drink_tea",
    "go_fishing", "sleep", "move_together", "rest_eyes",
];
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

/// The games that run here. [`Body`] can begin them as well.
#[derive(Debug, Default)]
pub(crate) struct Games {
    pub(crate) hands: rps::Game,
    pub(crate) guessing: guessing::Game,
    pub(crate) charades: charades::Game,
    /// The table with the cards.
    pub(crate) cards: Cards,
    /// Counts what was asked of the body; what waits for its turn looks here.
    pub(crate) turn: u64,
    shows: Option<Shows>,
}

/// The stage shows a throw or a round right now. Until it can be seen nobody
/// talks about how it ended.
#[derive(Debug)]
struct Shows {
    what: Shown,
    then: Reaction,
}

/// An answer about the weather and how the figure takes it.
type Forecast = (String, Option<Gesture>);

/// It asked the user back and waits for the answer.
#[derive(Debug, Clone)]
struct Question {
    /// What the user can choose, and the words that stand for it.
    choices: Vec<(String, String)>,
    /// Stands before an answer that names a time.
    leads: Option<&'static str>,
    since: Instant,
}

/// Which of the alarms the user means.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Which {
    clock: Option<ClockTime>,
    /// 0 is the first, `usize::MAX` the last.
    place: Option<usize>,
    /// Words that may stand in what it is for.
    about: Vec<String>,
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
    /// Something was shown.
    shown: Arc<Notify>,
    backups: Option<Backups>,
    closet: Option<Closet>,
    identity: Identity,
    everyday: Everyday,
    desktop: Option<Arc<dyn DesktopAdapter>>,
    /// Name of what plays, since [`Self::listen`].
    song: Arc<Mutex<Option<String>>>,
    weather: Weather,
    /// Somebody may wait there.
    door: Door,
    /// What the user hears about it and how the figure takes it, since
    /// [`Self::listen`].
    forecast: Arc<Mutex<Option<Forecast>>>,
    errands: Errands,
    /// What came of an errand, since [`Self::listen`].
    errand: Arc<Mutex<Option<String>>>,
    parlour: Arc<Mutex<Parlour>>,
    kitchen: Kitchen,
    question: Arc<Mutex<Option<Question>>>,
    gist: Arc<Mutex<Option<Gist>>>,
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
        let games = body.as_ref().map(|body| Arc::clone(&body.games));
        let everyday = Everyday::load(settings.clone(), Arc::clone(&companion), None);
        Self {
            everyday,
            hub,
            companion,
            body,
            settings,
            mood,
            games: games.unwrap_or_default(),
            shown: Arc::default(),
            backups: None,
            closet: None,
            identity: Identity::default(),
            desktop: None,
            song: Arc::default(),
            weather: Weather::default(),
            door: Door::default(),
            forecast: Arc::default(),
            errands: Errands::default(),
            errand: Arc::default(),
            parlour: Arc::new(Mutex::new(Parlour::new(seed()))),
            kitchen: Kitchen::default(),
            question: Arc::default(),
            gist: Arc::default(),
        }
    }

    /// What the user wants forgotten disappears from `backups` as well.
    #[must_use]
    pub fn with_backups(mut self, backups: Backups) -> Self {
        self.backups = Some(backups);
        self
    }

    /// It keeps the user's appointments there and holds back as it says.
    #[must_use]
    pub fn with_everyday(mut self, everyday: Everyday) -> Self {
        self.everyday = everyday;
        self
    }

    /// The user's day.
    #[must_use]
    pub const fn everyday(&self) -> &Everyday {
        &self.everyday
    }

    /// It changes its clothes when it is asked.
    #[must_use]
    pub fn with_closet(mut self, closet: Closet) -> Self {
        self.closet = Some(closet);
        self
    }

    /// What it wears and could wear.
    #[must_use]
    pub const fn closet(&self) -> Option<&Closet> {
        self.closet.as_ref()
    }

    /// It is called and looks like this.
    #[must_use]
    pub fn with_identity(mut self, identity: Identity) -> Self {
        self.identity = identity;
        self
    }

    /// What it is called and looks like.
    #[must_use]
    pub const fn identity(&self) -> &Identity {
        &self.identity
    }

    /// It hears on `desktop` which song is playing.
    #[must_use]
    pub fn with_desktop(mut self, desktop: Arc<dyn DesktopAdapter>) -> Self {
        self.desktop = Some(desktop);
        self
    }

    /// It writes on this notepad and looks into this memory.
    #[must_use]
    pub fn with_notes(mut self, notepad: Notepad, memory: Option<Arc<dyn MemoryStore>>) -> Self {
        self.errands.notepad = Some(notepad);
        self.errands.memory = memory;
        self
    }

    /// It does small errands with `tools`, also without a language model.
    pub fn gets_tools(&self, tools: Arc<dyn VoiceTools>) {
        self.errands.gets_tools(tools);
    }

    /// It understands sentences by their meaning from now on.
    pub fn gets_gist(&self, gist: Gist) {
        *guard(&self.gist) = Some(gist);
    }

    /// It knows this weather.
    #[must_use]
    pub fn with_weather(mut self, weather: Weather) -> Self {
        self.weather = weather;
        self
    }

    /// The user can ask in or send away who waits at this door.
    #[must_use]
    pub fn with_door(mut self, door: Door) -> Self {
        self.door = door;
        self
    }

    /// Whether `text` answers somebody at the door or says how the user goes on
    /// in blackjack: then the figure is meant without being called by its name.
    #[must_use]
    pub fn is_awaited(&self, text: &str) -> bool {
        self.door.understands(text, &self.languages()).is_some() || self.card_call(text).is_some()
    }

    /// Whether the user, whose turn it is in blackjack, asks for another card,
    /// and at which step.
    fn card_call(&self, text: &str) -> Option<(u32, bool)> {
        let cards = self.games().cards.clone();
        let step = cards.waits_for_words()?;
        let text = self.identity.called_as_usual(text);
        let mut languages = self.languages().into_iter();
        let wants = languages.find_map(|language| wants_card(&text, language))?;
        Some((step, wants))
    }

    /// Deals the user another card in blackjack, or goes on itself.
    fn deals_on(&self, text: &str) -> Option<Handled> {
        let (step, wants) = self.card_call(text)?;
        let (pick, what, note) = if wants {
            (
                CardPick::Draw,
                Say::DealsOneMore,
                "You play blackjack and deal. The user asked for another card and you are just \
                 dealing it. Say so in one very short sentence. You do not know the card yet, so \
                 name neither card nor points.",
            )
        } else {
            (
                CardPick::Pass,
                Say::TakesOver,
                "You play blackjack and deal. The user has enough and takes no more cards, now it \
                 is your turn. Say so in one very short sentence, without cards or points.",
            )
        };
        self.hub.picks_card(step, pick);
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line: life::lock(&self.companion).visit_words(what),
        })
    }

    /// Plays another game with the cards on the table if `text` asks for it.
    fn changes_cards(&self, text: &str) -> Option<Handled> {
        self.asked(self.other_cards(text)?)
    }

    /// The game of cards `text` asks for instead of the one on the table.
    fn other_cards(&self, text: &str) -> Option<&'static Ability> {
        let running = self.games().cards.game()?;
        let called = self.identity.called_as_usual(text);
        let name = games::hear_at_cards(&called, running)?;
        // In Mau-Mau as well, somebody with one card left may say so.
        let is_last_card = name == games::ability_of(CardGame::Colors);
        if is_last_card && is_call(text) && running != CardGame::Blackjack {
            return None;
        }
        body::ability(name)
    }

    /// What it is doing, for the model.
    pub(crate) fn doing_note(&self, prompts: PromptLanguage) -> Option<String> {
        let body = self.body.as_ref()?;
        body.note_close(prompts)
            .or_else(|| body.pastimes.note(prompts))
    }

    /// The recipe that is being cooked, for the model.
    pub(crate) fn cooking_note(&self, prompts: PromptLanguage) -> Option<String> {
        self.kitchen.note(prompts, Instant::now())
    }

    /// The game of cards that is going on, for the model.
    pub(crate) fn card_note(&self) -> Option<String> {
        let cards = self.games().cards.clone();
        cards.note(self.language())
    }

    /// Asks in or sends away who waits at the door, or says whether the user
    /// plays cards with the two.
    fn answers_door(&self, text: &str) -> Option<Handled> {
        let asked = self.door.asked()?;
        let agrees = self.door.understands(text, &self.languages())?;
        if !self.door.answer(agrees) {
            return None;
        }
        let (what, note) = match (asked, agrees) {
            (Asked::In, true) => (
                Say::LetsIn,
                "A friend of yours rang at the door. The user just asked it in and it is coming in \
                 now. Call to it in one very short sentence that it may come in.",
            ),
            (Asked::In, false) => (
                Say::NotToday,
                "A friend of yours rang at the door. The user wants no visit today, so it goes home. \
                 Say in one very short sentence that this is all right.",
            ),
            (Asked::ToCards, true) => (
                Say::CardsJoined,
                "You and your visitor want to play cards and asked the user to join. The user plays \
                 along. Be glad about it in one very short sentence.",
            ),
            (Asked::ToCards, false) => (
                Say::CardsAlone,
                "You and your visitor want to play cards and asked the user to join. The user would \
                 rather not, so you two play alone. Say in one very short sentence that this is all \
                 right.",
            ),
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line: life::lock(&self.companion).visit_words(what),
        })
    }

    /// Finds out what plays or how the weather is if `text` asks for it; for
    /// before [`Self::answer`], which cannot wait.
    async fn listen(&self, text: &str) {
        // Nothing of an earlier sentence that nobody asked for any more.
        *guard(&self.errand) = None;
        let (order, mut meaning) = (hear(text), self.meaning(text));
        let is_sure = order.as_ref().is_some_and(Order::is_about_clocks);
        if is_sure || self.is_settled(text) {
            return;
        }
        let errand = self
            .spoken()
            .and_then(|language| Some((errands::hear(text)?, language)));
        let is_known = order.is_some() || meaning.is_some();
        if let Some((errand, language)) =
            errand.filter(|(errand, _)| errand.is_clear() || !is_known)
        {
            let line = match self.errands.run(errand, language, &self.settings).await {
                Some(Outcome::Says(line)) => Some(line),
                Some(Outcome::NotInPublic) => Some(self.words(Topic::NotInPublic)),
                None => None,
            };
            if line.is_some() {
                *guard(&self.errand) = line;
                return;
            }
        }
        let gist = guard(&self.gist).clone().filter(|_| !is_known);
        if let Some(gist) = gist {
            meaning = self.resembles(&gist, text).await;
        }
        if let Some(day) = self.day(meaning, text).await {
            *guard(&self.errand) = Some(day);
            return;
        }
        if order == Some(Order::Weather) || meaning == Some("weather") {
            let report = self.weather.report().await;
            let tomorrow = is_about_tomorrow(text);
            let today = report.as_ref().ok().filter(|_| !tomorrow).map(|r| r.today);
            let gesture = today.and_then(Day::stirs).map(|stir| stir.gesture);
            let line = self.about_weather(report, tomorrow);
            *self.forecast() = Some((line, gesture));
            return;
        }
        let asks = order == Some(Order::Song) || meaning == Some("song");
        let Some(desktop) = self.desktop.as_ref().filter(|_| asks) else {
            return;
        };
        let song = if self.settings.get().sees_titles() {
            songs::playing(desktop).await.ok().flatten()
        } else {
            None
        };
        *self.song() = song.as_ref().and_then(songs::name);
    }

    /// What today brings or how it was, if that is what `meaning` stands for.
    async fn day(&self, meaning: Option<&str>, text: &str) -> Option<String> {
        let meaning =
            meaning.filter(|m| matches!(*m, "day_ahead" | "day_back" | "day_done" | "finds"))?;
        let line = self.answer_to(meaning, text, &ZonedDateTime::now())?;
        let is_today = meaning == "day_ahead" && !is_about_tomorrow(text);
        if !is_today || !self.weather.has_place() || !self.everyday.discretion().may_tell_private()
        {
            return Some(line);
        }
        Some(match self.weather.report().await {
            Ok(report) => format!("{} {line}", self.about_weather(Ok(report), false)),
            Err(err) => {
                tracing::warn!("no weather for the day: {err}");
                line
            }
        })
    }

    /// What the user has to hear about the day if `text` asks for that, for a
    /// language model.
    pub async fn tells_day(&self, text: &str) -> Option<Handled> {
        if hear(text).is_some_and(|order| order.is_about_clocks()) {
            return None;
        }
        let line = self.day(self.meaning(text), text).await?;
        let label = self.language().of_prompts().pick(
            "Das weißt du dazu. Sag es dem Nutzer vollständig in deinen Worten",
            "This is what you know. Tell the user all of it in your words",
        );
        Some(Handled {
            for_model: ForModel::Note(format!("[{label}: {line}]")),
            line,
        })
    }

    /// It looks at its wrist if `text` asks for the time.
    pub fn checks_time(&self, text: &str) {
        let asks = hear(text) == Some(Order::Time) || self.meaning(text) == Some("time");
        if asks {
            self.looks_at_wrist();
        }
    }

    fn looks_at_wrist(&self) {
        if let Some(body) = &self.body {
            body.feels(Gesture::CheckTime);
        }
    }

    /// Whether [`Self::obey`] can answer without looking anything up.
    fn is_settled(&self, text: &str) -> bool {
        let now = ZonedDateTime::now();
        datebook::hear(text, &now).is_some()
            || parlour::is_wanted(text)
            || self
                .spoken()
                .is_some_and(|language| Kitchen::is_missing(text, language))
            || self
                .spoken()
                .is_some_and(|language| reckon::answer(text, language, now.date()).is_some())
    }

    /// What `text` resembles in meaning. What is only talk is taken as that,
    /// for everything that does something it asks first.
    async fn resembles(&self, gist: &Gist, text: &str) -> Option<&'static str> {
        let meaning = gist.meaning(text).await?;
        if !OFFERS.contains(&meaning) {
            let line = self.answer_to(meaning, text, &ZonedDateTime::now())?;
            *guard(&self.errand) = Some(line);
            return Some(meaning);
        }
        let language = self.spoken()?;
        let said = hearing::example(meaning, self.language())?;
        *guard(&self.errand) = Some(self.asks_back(vec![said.to_owned()], language));
        // It is looked up once the user agrees.
        None
    }

    /// The language of what only is there in German and English; `None` if the
    /// figure speaks another one.
    fn spoken(&self) -> Option<PromptLanguage> {
        matches!(self.language(), Language::De | Language::En).then(|| self.language().of_prompts())
    }

    /// "Meinst du ...?"
    fn asks_back(&self, said: Vec<String>, language: PromptLanguage) -> String {
        let named: Vec<String> = said
            .iter()
            .map(|said| match language {
                PromptLanguage::De => format!("„{}“", capitalized(said)),
                PromptLanguage::En => format!("“{}”", capitalized(said)),
            })
            .collect();
        *guard(&self.question) = Some(Question {
            choices: said.into_iter().map(|said| (said.clone(), said)).collect(),
            leads: None,
            since: Instant::now(),
        });
        match language {
            PromptLanguage::De => format!("Meinst du {}?", named.join(" oder ")),
            PromptLanguage::En => format!("Do you mean {}?", named.join(" or ")),
        }
    }

    /// The words for what the user chose, if it asked back; otherwise `text`.
    fn meant(&self, text: &str) -> String {
        let question = guard(&self.question).take();
        let Some(question) = question.filter(|q| q.since.elapsed() < ASKED_WITHIN) else {
            return text.to_owned();
        };
        let lower = text.to_lowercase();
        let said = words(&lower);
        let names_time = said.len() <= SMALL_TALK_WORDS && clock(&said).is_some();
        if let Some(leads) = question.leads.filter(|_| names_time) {
            return format!("{leads} {text}");
        }
        let agrees = || {
            question.choices.len() == 1 && parlour::agrees(&said) && said.len() <= SMALL_TALK_WORDS
        };
        let chosen = parlour::letter(&said, question.choices.len())
            .or_else(|| {
                question
                    .choices
                    .iter()
                    .position(|(label, _)| parlour::means(text, label))
            })
            .or_else(|| agrees().then_some(0));
        chosen.map_or_else(
            || text.to_owned(),
            |chosen| question.choices[chosen].1.clone(),
        )
    }

    fn about_weather(&self, report: Result<Report, WeatherError>, tomorrow: bool) -> String {
        let report = match report {
            Ok(report) => report,
            Err(WeatherError::NoPlace) => return self.words(Topic::WeatherNoPlace),
            Err(err) => {
                tracing::warn!("no weather: {err}");
                return self.words(Topic::WeatherUnknown);
            }
        };
        let lines = lines::of(self.language());
        let sky = |sky| lines.skies.get(sky as usize).map_or("", String::as_str);
        let (topic, day) = if tomorrow {
            (Topic::WeatherTomorrow, report.tomorrow)
        } else {
            (Topic::WeatherToday, report.today)
        };
        fill(
            &self.words(topic),
            &[
                ("{now}", &report.temperature.to_string()),
                ("{sky}", sky(report.sky)),
                ("{day}", sky(day.sky)),
                ("{low}", &day.low.to_string()),
                ("{high}", &day.high.to_string()),
                (
                    "{place}",
                    report
                        .place
                        .as_deref()
                        // Where the user lives is nobody's business.
                        .filter(|_| self.everyday.discretion().may_tell_private())
                        .unwrap_or(&lines.here),
                ),
            ],
        )
    }

    fn forecast(&self) -> MutexGuard<'_, Option<Forecast>> {
        self.forecast.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn song(&self) -> MutexGuard<'_, Option<String>> {
        self.song.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn language(&self) -> Language {
        self.settings.get().figure_language
    }

    /// What the user may speak or type to it: its own language, then that of
    /// the menus.
    fn languages(&self) -> [Language; 2] {
        let settings = self.settings.get();
        [settings.figure_language, settings.ui_language.spoken()]
    }

    fn games(&self) -> MutexGuard<'_, Games> {
        self.games.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn words(&self, topic: Topic) -> String {
        let line = life::lock(&self.companion).words(topic);
        // Only there it says its name.
        if topic == Topic::WhoAreYou {
            line.replace(DEFAULT_NAME, &self.identity.name())
        } else {
            line
        }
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

    /// Lets the stage show how something ends. Without a stage nobody waits.
    fn stages(&self, message: DaemonToStage, what: Shown, gesture: Option<Gesture>) {
        if self.hub.connected_stages() == 0 {
            return;
        }
        if let Some(body) = self.body.as_ref().filter(|_| what != Shown::Dice) {
            body.frees_hands();
        }
        self.games().shows = Some(Shows {
            what,
            then: Reaction {
                gesture,
                ..Reaction::default()
            },
        });
        self.hub.send(message);
    }

    /// Ends the turn of the menu: the line comes when it can be seen.
    fn once_shown(&self, line: String) -> Option<Reaction> {
        match &mut self.games().shows {
            Some(shows) => {
                shows.then.line = Some(line);
                shows.then.face = Some((Expression::Happy, 2000));
                None
            }
            None => Some(says(line)),
        }
    }

    /// The user can see now how it ended. Returns what goes with it.
    pub fn shown(&self, what: Shown) -> Option<Reaction> {
        let mut games = self.games();
        let is_over = what == Shown::HandsOver;
        if is_over {
            games.hands.over();
        }
        let shows = games
            .shows
            .take_if(|s| s.what == what || (is_over && s.what == Shown::Hands))?;
        drop(games);
        self.shown.notify_waiters();
        Some(shows.then)
    }

    /// Waits until the user can see how the game went that
    /// [`Self::play_or_move`] played.
    pub async fn until_shown(&self) {
        let wait = async {
            loop {
                let shown = self.shown.notified();
                tokio::pin!(shown);
                shown.as_mut().enable();
                if self.games().shows.is_none() {
                    return;
                }
                shown.await;
            }
        };
        if tokio::time::timeout(SHOWN_WITHIN, wait).await.is_err() {
            tracing::warn!("the stage did not show the game");
            self.games().shows = None;
        }
    }

    /// Where the two cook, for the tools of the model.
    pub(crate) const fn kitchen(&self) -> &Kitchen {
        &self.kitchen
    }

    /// Goes on with the recipe, or begins one.
    fn cooks(&self, text: &str) -> Option<Handled> {
        let language = self.spoken()?;
        let (now, order) = (Instant::now(), hear(text));
        // "Timer!" is the one of the recipe, "Timer zehn Minuten" is not.
        let is_its_timer = order == Some(Order::UnclearAlarm) && self.kitchen.waits_for_timer(now);
        if !is_its_timer && order.as_ref().is_some_and(Order::is_about_clocks) {
            return None;
        }
        let turn = self.kitchen.goes_on(text, now).or_else(|| {
            let is_else =
                hear_task(text).is_some() || datebook::hear(text, &ZonedDateTime::now()).is_some();
            let begun = (!is_else).then(|| self.kitchen.begins(text, language, now));
            begun.flatten()
        })?;
        let mut line = turn.line;
        if let Some((minutes, rings)) = turn.timer {
            let (wish, now) = (AlarmWish::in_minutes(minutes), ZonedDateTime::now());
            let mut companion = life::lock(&self.companion);
            if let Err(err) = companion.add_alarm(wish, &rings, &now) {
                tracing::info!(%err, "no timer for the recipe");
                line = companion.words(Topic::AlarmFailed);
            }
        }
        for task in turn.shopping {
            let mut companion = life::lock(&self.companion);
            companion.add_task(&task);
        }
        if turn.is_done
            && let Some(body) = &self.body
        {
            body.feels(Gesture::Cheer);
        }
        let label = language.pick(
            "Ihr kocht zusammen, das Programm führt durch das Rezept und stellt die Timer selbst. Sag \
             dem Nutzer jetzt genau das, vollständig und ohne weitere Schritte",
            "You are cooking together; the program goes through the recipe and sets the timers \
             itself. Tell the user exactly this now, all of it and no further steps",
        );
        Some(Handled {
            for_model: ForModel::Note(format!("[{label}: {line}]")),
            line,
        })
    }

    fn invites_to_hands(&self) -> String {
        self.games().hands.invite();
        if let Some(body) = &self.body {
            body.frees_hands();
        }
        self.hub.send(DaemonToStage::PlayHands);
        self.words(Topic::RpsInvite)
    }

    /// Plays along or moves if `text` asks for it.
    pub fn play_or_move(&self, text: &str) -> Option<Handled> {
        if let Some(handled) = self.answers_door(text) {
            return Some(handled);
        }
        if let Some(handled) = self.cooks(text) {
            return Some(handled);
        }
        if let Some(handled) = self.changes_cards(text) {
            return Some(handled);
        }
        if let Some(handled) = self.deals_on(text) {
            return Some(handled);
        }
        let language = self.language();
        let languages = self.languages();
        // English comes on top of German there.
        let [.., widest] = languages;
        let event = self.games().guessing.hear(
            text,
            if language == Language::De {
                widest
            } else {
                language
            },
        );
        if let Some(event) = event {
            return Some(self.guessed(event));
        }
        if let Some(handled) = self.guesses_charades(text, false) {
            return Some(handled);
        }
        if let Some(picked) = languages.iter().find_map(|l| Picked::hear(text, *l)) {
            return Some(self.picked(picked));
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
                line: self.invites_to_hands(),
            });
        }
        if let Some(throw) = languages.iter().find_map(|l| Throw::hear(text, *l)) {
            return Some(self.threw(&throw));
        }
        match games::hear(&self.identity.called_as_usual(text)) {
            // "Mau-Mau!" belongs to a game that is going on.
            Some(GameWish::Begin(_)) if is_call(text) && self.card_note().is_some() => {}
            Some(GameWish::Begin(name)) => {
                let begun = body::ability(name).and_then(|ability| self.asked(ability));
                if begun.is_some() {
                    return begun;
                }
            }
            Some(GameWish::List) => {
                return Some(Handled {
                    for_model: ForModel::Note(games::note(language.of_prompts())),
                    line: self.words(Topic::GamesAre),
                });
            }
            None => {}
        }
        if recess::is_enough(text) && self.life().is_some_and(|life| life.recess().end()) {
            let note = language.of_prompts().pick(
                "(Eure gemeinsame Pause ist beendet, wie der Nutzer es will. Bestätige es nur kurz.)",
                "(Your break together is over, as the user wants. Just confirm it briefly.)",
            );
            return Some(Handled {
                for_model: ForModel::Note(note.to_owned()),
                line: self.words(Topic::RestStopped),
            });
        }
        let called = self.identity.called_as_usual(text);
        let relief = self.body.as_ref().and_then(|b| b.hears_relief(text));
        relief
            .or_else(|| languages.iter().find_map(|l| body::hear(&called, *l)))
            .and_then(|ability| self.asked(ability))
            .or_else(|| self.takes_name(text))
            .or_else(|| self.changes_clothes(text))
            .or_else(|| self.task(text))
            .or_else(|| self.switches_mode(text))
            .or_else(|| self.pomodoro_goal(text))
            .or_else(|| self.hears_plan(text))
            .or_else(|| self.hears_evening(text))
            .or_else(|| self.hears_daily(text))
            .or_else(|| self.hears_opinion(text))
            .or_else(|| self.opens_page(text))
            .or_else(|| self.listens(text))
            .or_else(|| self.guesses_charades(text, true))
    }

    /// Takes `text` as a guess in charades. A sentence that names no act only
    /// counts as `rest`, after everything else has had its turn.
    fn guesses_charades(&self, text: &str, rest: bool) -> Option<Handled> {
        let heard = self.games().charades.hear(text, rest)?;
        if let Some(life) = self.life() {
            // The answer to this is spoken by the conversation.
            life.forgets_reading();
        }
        let moves = self.games().charades.take(heard, Instant::now());
        let line = self.moved_on(moves)?;
        let note = match (heard, self.language().of_prompts()) {
            (CharadesHeard::Stop, PromptLanguage::De) => {
                "(Ihr habt Scharade gespielt, das ist jetzt vorbei."
            }
            (CharadesHeard::Stop, PromptLanguage::En) => "(You played charades, it is over now.",
            (_, PromptLanguage::De) => "(Ihr spielt Scharade: du spielst vor, der Nutzer rät.",
            (_, PromptLanguage::En) => "(You play charades: you act, the user guesses.",
        };
        let said = match self.language().of_prompts() {
            PromptLanguage::De => "Das hast du gerade gesagt",
            PromptLanguage::En => "This is what you just said",
        };
        Some(Handled {
            for_model: ForModel::Note(format!("{note} {said}: \"{line}\")")),
            line,
        })
    }

    /// Carries a move of charades to the stage and gives what was said.
    fn moved_on(&self, moves: charades::Moves) -> Option<String> {
        for message in moves.send {
            self.hub.send(message);
        }
        if moves.finished {
            life::lock(&self.companion).played(Now::at(&ZonedDateTime::now()));
        }
        moves.line
    }

    fn life(&self) -> Option<&Life> {
        self.body.as_ref()?.life.as_deref()
    }

    /// The same for a move that nobody talked about: it says its line aloud
    /// itself. `cuts_in`: see [`Life::reads_aloud`].
    fn moves_on_aloud(&self, moves: charades::Moves, cuts_in: bool) {
        if let (Some(line), Some(life)) = (self.moved_on(moves), self.life()) {
            life.reads_aloud(line, cuts_in);
        }
    }

    /// A game of charades begins, from the menu.
    pub fn starts_charades(&self) {
        let is_close = self.body.as_ref().is_some_and(|b| b.view().close);
        if let Some(body) = self.body.as_ref().filter(|_| !is_close) {
            // It acts with all of its body.
            self.hub.send(DaemonToStage::ComeClose { on: false });
            body.frees_hands();
        }
        let language = self.language();
        let shown = self.settings.get().ui_language;
        let moves = (self.games().charades).start(language, shown, is_close, Instant::now());
        self.moves_on_aloud(moves, true);
    }

    /// The user pressed something beside the answers.
    pub fn picks_charades(&self, pick: CharadesPick) {
        let now = Instant::now();
        let moves = match pick {
            CharadesPick::Choice { index } => self.games().charades.choose(index, now),
            CharadesPick::Hint => self.games().charades.hint(),
            CharadesPick::Stop => self.games().charades.stop(),
        };
        self.moves_on_aloud(moves, true);
    }

    /// Lets time pass in charades. It ends without a word when nothing may be
    /// said or nobody can see it.
    pub fn charades_tick(&self, now: Instant) {
        if !self.games().charades.runs() {
            return;
        }
        let is_quiet = !self.everyday.discretion().may_speak() || self.hub.connected_stages() == 0;
        let moves = if is_quiet {
            self.games().charades.end()
        } else {
            self.games().charades.tick(now)
        };
        self.moves_on_aloud(moves, false);
    }

    /// Runs as long as the program does.
    pub async fn charades_clock(self, shutdown: CancellationToken) {
        let mut every = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = every.tick() => {}
            }
            self.charades_tick(Instant::now());
        }
    }

    /// "Bleib auf diesem Monitor", "Ich streame jetzt", "Das Meeting ist
    /// vorbei": the program has to do that, whatever the model says.
    fn switches_mode(&self, text: &str) -> Option<Handled> {
        let meaning = self.meaning(text)?;
        let line = self.mode(meaning)?;
        let note = match (meaning, self.language().of_prompts()) {
            ("meeting_over", PromptLanguage::De) => "(Du darfst wieder reden. Freu dich kurz.)",
            ("meeting_over", PromptLanguage::En) => {
                "(You may talk again. Be happy about it, briefly.)"
            }
            (_, PromptLanguage::De) => "(Das ist schon eingestellt. Bestätige es nur kurz.)",
            (_, PromptLanguage::En) => "(That is set already. Just confirm it briefly.)",
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line,
        })
    }

    fn mode(&self, meaning: &str) -> Option<String> {
        Some(match meaning {
            "meeting_over" => self
                .everyday
                .ends_meeting(ZonedDateTime::now().timestamp().as_millisecond()),
            "stay_here" => self.everyday.stays_for_now(),
            "stay_free" => self.everyday.switch(Mode::Stay, false),
            "stream_on" => self.everyday.switch(Mode::Public, true),
            "stream_off" => self.everyday.switch(Mode::Public, false),
            _ => return None,
        })
    }

    /// What a pomodoro is for, or that this is done.
    fn pomodoro_goal(&self, text: &str) -> Option<Handled> {
        let now = Now::at(&ZonedDateTime::now());
        let (runs, waits) = {
            let companion = life::lock(&self.companion);
            let runs = companion.state().pomodoro.is_some();
            (runs, companion.waits_for_goal(now))
        };
        let language = self.language();
        if waits && datebook::is_done(text, language) {
            let reaction = life::lock(&self.companion).reach_goal(now)?;
            if let Some(gesture) = reaction.gesture {
                self.hub.send(DaemonToStage::PlayGesture { gesture });
            }
            let note = language.of_prompts().pick(
                "(Das Ziel des Pomodoros ist geschafft und abgehakt. Feiert das kurz.)",
                "(The goal of the pomodoro is reached and ticked off. Celebrate it briefly.)",
            );
            return Some(Handled {
                for_model: ForModel::Note(note.to_owned()),
                line: reaction.line.unwrap_or_default(),
            });
        }
        let goal = datebook::goal(text, runs)?;
        let note = language.of_prompts().pick(
            "(Der Pomodoro läuft mit diesem Ziel: 25 Minuten Arbeit, dann 5 Minuten Pause. Sag \
             nur kurz Bescheid.)",
            "(The pomodoro runs with this goal: 25 minutes of work, then a break of 5 minutes. \
             Just say so.)",
        );
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line: self.pomodoro_for(&goal),
        })
    }

    /// What comes first tomorrow, if it asked for that.
    fn hears_plan(&self, text: &str) -> Option<Handled> {
        let now = Now::at(&ZonedDateTime::now());
        let is_question = text.trim_end().ends_with(['?', '？']);
        if is_question || !life::lock(&self.companion).waits_for_plan(now) || hear(text).is_some() {
            return None;
        }
        let prompts = self.language().of_prompts();
        let (line, note) = match self.meaning(text) {
            meaning if meaning == Some("disagree") || is_nothing(text) => (
                life::lock(&self.companion).no_plan(),
                prompts.pick(
                    "(Für morgen ist nichts geplant. Das ist in Ordnung, wünsch einen schönen Feierabend.)",
                    "(Nothing is planned for tomorrow. That is fine, wish the user a nice evening.)",
                ),
            ),
            Some(_) => return None,
            None => (
                life::lock(&self.companion).hears_plan(now, text),
                prompts.pick(
                    "(Das will der Nutzer morgen als Erstes tun; es ist gemerkt, und du erinnerst \
                     morgen früh daran. Bestätige es kurz und wünsch einen schönen Feierabend.)",
                    "(This is what the user wants to do first tomorrow; it is noted, and you will \
                     remind them in the morning. Confirm it briefly and wish them a nice evening.)",
                ),
            ),
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line,
        })
    }

    /// How the day was, if it asked for that.
    fn hears_evening(&self, text: &str) -> Option<Handled> {
        let now = Now::at(&ZonedDateTime::now());
        if !life::lock(&self.companion).waits_for_evening(now) || hear(text).is_some() {
            return None;
        }
        let german = self.language() == Language::De;
        let (line, note) = match self.meaning(text) {
            Some("disagree") => (
                life::lock(&self.companion).no_evening(),
                if german {
                    "(Das ist in Ordnung, frag nicht nach.)"
                } else {
                    "(That is fine, do not insist.)"
                },
            ),
            Some(_) => return None,
            None => (
                life::lock(&self.companion).hears_evening(now, text),
                if german {
                    "(So war der Tag des Nutzers; du schreibst es in dein Tagebuch. Geh kurz \
                     darauf ein.)"
                } else {
                    "(That was the user's day; you write it into your diary. Say something short \
                     about it.)"
                },
            ),
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line,
        })
    }

    /// "Zeig mir dein Tagebuch", or reads from it.
    fn opens_page(&self, text: &str) -> Option<Handled> {
        self.shows_page(self.meaning(text)?)
    }

    fn shows_page(&self, meaning: &str) -> Option<Handled> {
        let now = Now::at(&ZonedDateTime::now());
        let german = self.language() == Language::De;
        let mut companion = life::lock(&self.companion);
        let (line, note) = match meaning {
            "diary" => {
                // Said here, so not again once the book is open.
                let opened = companion.reads_diary(now, None);
                let line = (opened.and_then(|reaction| reaction.line))
                    .unwrap_or_else(|| companion.words(Topic::ReadOpens));
                let page = MenuPage::Diary;
                self.hub.send(DaemonToStage::ShowMenu { page });
                let note = if german {
                    "(Du schlägst dem Nutzer gerade dein Tagebuch auf, groß auf dem Bildschirm. Sag \
                     einen kurzen Satz dazu.)"
                } else {
                    "(You are opening your diary for the user, large on the screen. Say one short \
                     sentence about it.)"
                };
                (line, note.to_owned())
            }
            "nook" => {
                let page = MenuPage::Nook;
                self.hub.send(DaemonToStage::ShowMenu { page });
                let note = if german {
                    "(Du zeigst dem Nutzer im Menü deinen eigenen Platz, den ihr zusammen \
                     einrichtet. Sag einen kurzen Satz dazu.)"
                } else {
                    "(You are showing the user your own place in the menu, which you furnish \
                     together. Say one short sentence about it.)"
                };
                (companion.words(Topic::Welcome), note.to_owned())
            }
            "diary_aloud" => {
                let entries =
                    book::entries(companion.state(), now.day, self.settings.get().ui_language);
                let Some(entry) = entries.into_iter().next() else {
                    let line = companion.words(Topic::DayBackQuiet);
                    return Some(Handled {
                        for_model: ForModel::Note(format!("(Your diary is still empty: {line})")),
                        line,
                    });
                };
                let what = if german {
                    "Lies dem Nutzer diese Seite aus deinem Tagebuch vor, Wort für Wort"
                } else {
                    "Read this page of your diary to the user, word for word"
                };
                (
                    entry.text.clone(),
                    format!("({what}: \"{}. {}\")", entry.title, entry.text),
                )
            }
            _ => return None,
        };
        Some(Handled {
            for_model: ForModel::Note(note),
            line,
        })
    }

    /// The answer to its question of the day.
    fn hears_daily(&self, text: &str) -> Option<Handled> {
        let now = Now::at(&ZonedDateTime::now());
        if !life::lock(&self.companion).waits_for_daily(now) || hear(text).is_some() {
            return None;
        }
        let german = self.language() == Language::De;
        let (line, note) = match self.meaning(text) {
            Some("disagree") => (
                life::lock(&self.companion).no_daily(),
                if german {
                    "(Das ist in Ordnung, frag nicht nach.)"
                } else {
                    "(That is fine, do not insist.)"
                },
            ),
            Some(_) => return None,
            None => (
                life::lock(&self.companion).hears_daily(now, text),
                if german {
                    "(Das ist die Antwort auf deine Frage des Tages; du schreibst sie in dein \
                     Tagebuch. Geh kurz darauf ein.)"
                } else {
                    "(That is the answer to your question of the day; you write it into your \
                     diary. Say something short about it.)"
                },
            ),
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line,
        })
    }

    /// "Steht dir gut!", after it asked for that.
    fn hears_opinion(&self, text: &str) -> Option<Handled> {
        #[rustfmt::skip]
        const LIKES: &[&str] = &[
            "steht dir", "gefällt", "schick", "hübsch", "schön", "toll", "super", "cool", "süß", "klasse", "gut",
            "suits you", "like it", "love it", "pretty", "beautiful", "nice", "great", "lovely", "cute", "good",
        ];
        const NOT: &[&str] = &["nicht", "not", "nein", "no", "don't", "doesn't", "weniger"];
        let now = Now::at(&ZonedDateTime::now());
        if !life::lock(&self.companion).waits_for_opinion(now) {
            return None;
        }
        let lower = text.to_lowercase();
        let has_not = lower
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .any(|word| NOT.contains(&word));
        let likes = match self.meaning(text) {
            Some("agree" | "praised") => true,
            Some("disagree") => false,
            _ if LIKES.iter().any(|word| lower.contains(word)) => !has_not,
            _ => return None,
        };
        let note = match (self.language() == Language::De, likes) {
            (true, true) => "(Dem Nutzer gefällt, was du anhast. Freu dich kurz.)",
            (true, false) => {
                "(Dem Nutzer gefällt nicht so, was du anhast. Nimm es leicht und frag, was du \
                 anziehen sollst.)"
            }
            (false, true) => "(The user likes what you are wearing. Be happy about it, briefly.)",
            (false, false) => {
                "(The user does not quite like what you are wearing. Take it lightly and ask what \
                 to put on.)"
            }
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line: life::lock(&self.companion).hears_opinion(likes),
        })
    }

    /// "Ich nenne dich Lumi."
    fn takes_name(&self, text: &str) -> Option<Handled> {
        self.identity.give(&identity::hear_name(text)?);
        let name = self.identity.name();
        let language = self.language();
        let note = match language.of_prompts() {
            PromptLanguage::De => {
                format!("(Du heißt jetzt {name}, das ist schon gemerkt. Freu dich kurz.)")
            }
            PromptLanguage::En => format!(
                "(You are called {name} now, it is remembered. Be happy about it, briefly.)"
            ),
        };
        Some(Handled {
            for_model: ForModel::Note(note),
            line: format!("{name}! {}", lines::of(language).all_right),
        })
    }

    /// "Setz die Krone auf": the model often only claims to do it.
    fn changes_clothes(&self, text: &str) -> Option<Handled> {
        let closet = self.closet.as_ref()?;
        let language = self.language();
        let heard = self.languages();
        let (piece, on) = heard.iter().find_map(|l| closet.hear(text, *l))?;
        let told = closet.told(&piece, on, language.of_prompts());
        // Nobody has to wait for it.
        drop(closet.wish(piece, on));
        Some(Handled {
            for_model: ForModel::Note(told),
            line: lines::of(language).all_right.clone(),
        })
    }

    fn asked(&self, ability: &'static Ability) -> Option<Handled> {
        let answer = self.body.as_ref()?.asked(ability);
        let line = ability.line(&answer, &self.companion);
        Some(Handled {
            for_model: ForModel::Moved(ability, answer),
            line,
        })
    }

    /// The user's list of tasks.
    fn task(&self, text: &str) -> Option<Handled> {
        let mut companion = life::lock(&self.companion);
        let wish = hear_task(text)?;
        // "Das ist erledigt" may be about anything.
        let is_known = |text| companion.state().tasks.meant(text).is_some();
        if let TaskWish::Done(text) = &wish
            && !is_known(text)
        {
            return None;
        }
        let german = companion.language() == Language::De;
        let (line, note) = match wish {
            TaskWish::Add(text) => (
                companion.add_task(&text),
                if german {
                    "(Steht schon auf der Aufgabenliste. Sag nur kurz Bescheid.)"
                } else {
                    "(It is on the list of tasks already. Just say so.)"
                },
            ),
            TaskWish::Done(text) => {
                let reaction = companion.finish_task_called(Now::at(&ZonedDateTime::now()), &text);
                (
                    reaction.line.unwrap_or_default(),
                    if german {
                        "(Die Aufgabe ist abgehakt. Freu dich kurz mit.)"
                    } else {
                        "(The task is ticked off. Be happy about it, briefly.)"
                    },
                )
            }
        };
        Some(Handled {
            for_model: ForModel::Note(note.to_owned()),
            line,
        })
    }

    /// Something about the user, told by the way or as an answer.
    fn listens(&self, text: &str) -> Option<Handled> {
        let now = Now::at(&ZonedDateTime::now());
        let mut companion = life::lock(&self.companion);
        let language = companion.language();
        let text = if companion.asked(now).is_some() {
            match hearing::meaning(text, language) {
                Some("disagree") => language.of_prompts().pick("nein", "no"),
                None if hear(text).is_none() => text,
                _ => return None,
            }
        } else {
            text
        };
        let (heard, reaction) = companion.listens(now, text)?;
        let german = language == Language::De;
        let note = match heard {
            Heard::Learned(about, what) => {
                let name = about.name(language.of_prompts().shown());
                if german {
                    format!("(Du hast es dir gemerkt. {name}: {what}. Geh kurz darauf ein.)")
                } else {
                    format!("(You remember it now. {name}: {what}. Say something short about it.)")
                }
            }
            Heard::Declined(_) if german => "(Das ist in Ordnung, frag nicht nach.)".to_owned(),
            Heard::Declined(_) => "(That is fine, do not insist.)".to_owned(),
        };
        Some(Handled {
            for_model: ForModel::Note(note),
            line: reaction.line.unwrap_or_default(),
        })
    }

    fn picked(&self, picked: Picked) -> Handled {
        let language = self.language();
        let line = picked.line(language);
        self.show(None, line.clone());
        Handled {
            for_model: ForModel::Note(picked.note(language)),
            line,
        }
    }

    fn guessed(&self, event: guessing::Event) -> Handled {
        let language = self.language();
        let bubble = event.bubble(language);
        self.show(event.gesture(), bubble.clone());
        if matches!(event, guessing::Event::Found { .. }) {
            life::lock(&self.companion).played(Now::at(&ZonedDateTime::now()));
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
            &[(
                "{hand}",
                &capitalized(rps::hand_name(round.buddy, language)),
            )],
        );
        let (wins, is_last) = self.games().hands.count(round);
        let picture = DaemonToStage::HandRound {
            user: round.user,
            buddy: round.buddy,
            count: lines::of(language).hand_count.clone(),
            wins,
            is_last,
        };
        self.stages(picture, Shown::Hands, None);
        let result = {
            let mut companion = life::lock(&self.companion);
            companion.played(Now::at(&ZonedDateTime::now()));
            match round.user_won().filter(|_| is_last) {
                Some(user_won) => {
                    let line = companion.words(if user_won {
                        Topic::RpsGameLost
                    } else {
                        Topic::RpsGameWon
                    });
                    companion.match_over(Now::at(&ZonedDateTime::now()), user_won, line)
                }
                None => companion.round_over(Now::at(&ZonedDateTime::now()), round.user_won()),
            }
        };
        Handled {
            for_model: ForModel::Note(round.note(language)),
            line: format!("{shown} {result}"),
        }
    }

    fn threw(&self, throw: &Throw) -> Handled {
        let language = self.language();
        let (picture, what) = throw.picture();
        self.stages(picture, what, throw.gesture());
        Handled {
            for_model: ForModel::Note(throw.note(language)),
            line: throw.told(&self.words(throw.topic()), language),
        }
    }

    /// Answers `text` on its own: plays, does and looks up what it can.
    pub async fn reply(&self, text: &str) -> Reply {
        if let Some(line) = self.plays_on(text) {
            return Reply {
                line,
                understood: true,
            };
        }
        let text = self.meant(text);
        let handled = self.play_or_move(&text);
        self.reply_after(&text, handled).await
    }

    /// The same if [`Self::play_or_move`] was asked already.
    pub async fn reply_after(&self, text: &str, handled: Option<Handled>) -> Reply {
        if handled.is_none() {
            self.listen(text).await;
        }
        self.answer_after(text, handled)
    }

    /// The next move in the quiz, the riddle or the story that is going on.
    fn plays_on(&self, text: &str) -> Option<String> {
        let now = Instant::now();
        if !guard(&self.parlour).is_on(now) {
            return None;
        }
        // Whoever asks for the time gets it, and the game waits.
        let order = hear(text);
        let is_else = order.is_some_and(|order| !matches!(order, Order::Say(_)))
            || self.is_settled(text)
            || self
                .meaning(text)
                .is_some_and(|m| !matches!(m, "agree" | "disagree"));
        let turn = guard(&self.parlour).hear(text, is_else, now)?;
        Some(self.takes_turn(turn))
    }

    fn takes_turn(&self, turn: parlour::Turn) -> String {
        if turn.was_right == Some(true) {
            self.hub.send(DaemonToStage::PlayGesture {
                gesture: Gesture::Cheer,
            });
        }
        if turn.is_over {
            life::lock(&self.companion).played(Now::at(&ZonedDateTime::now()));
        }
        turn.line
    }

    #[cfg(test)]
    fn answer(&self, text: &str) -> Reply {
        self.answer_after(text, self.play_or_move(text))
    }

    fn answer_after(&self, text: &str, handled: Option<Handled>) -> Reply {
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
        let now = ZonedDateTime::now();
        let done = guard(&self.errand).take();
        if done.is_some() {
            return done;
        }
        let spoken = self.spoken();
        if let Some(line) = spoken.and_then(|language| reckon::answer(text, language, now.date())) {
            return Some(line);
        }
        if let Some(wish) = datebook::hear(text, &now) {
            return Some(self.appointment(wish, &now));
        }
        if let Some(line) =
            spoken.and_then(|language| self.kitchen.knows_not(text, language, Instant::now()))
        {
            return Some(line);
        }
        let game =
            spoken.and_then(|language| guard(&self.parlour).begin(text, language, Instant::now()));
        if let Some(turn) = game {
            return Some(self.takes_turn(turn));
        }
        let order = hear(text);
        // Keywords are only sure about clocks.
        let sure = order.as_ref().is_some_and(Order::is_about_clocks);
        if !sure && let Some(line) = self.understand(text, &now) {
            return Some(line);
        }
        match order {
            Some(order) => self.follow(order, &now),
            None => self.guesses_meaning(text, spoken?),
        }
    }

    /// Asks back if `text` resembles something it can do.
    fn guesses_meaning(&self, text: &str, language: PromptLanguage) -> Option<String> {
        let mut near = hearing::near(text, self.language());
        near.retain(|(meaning, _)| OFFERS.contains(meaning));
        near.truncate(2);
        if near.is_empty() {
            return None;
        }
        let said = near
            .into_iter()
            .map(|(_, example)| example.to_owned())
            .collect();
        Some(self.asks_back(said, language))
    }

    /// Does or answers what `text` means.
    fn understand(&self, text: &str, now: &ZonedDateTime) -> Option<String> {
        let meaning = self.meaning(text)?;
        tracing::debug!(meaning, "understood without a model");
        self.answer_to(meaning, text, now)
    }

    /// Like the keywords also in German and English.
    fn meaning(&self, text: &str) -> Option<&'static str> {
        [self.language(), Language::De, Language::En]
            .into_iter()
            .find_map(|language| hearing::meaning(text, language))
    }

    fn appointment(&self, wish: datebook::Wish, now: &ZonedDateTime) -> String {
        match wish {
            datebook::Wish::Note(wish) => self.everyday.notes(&wish, now),
            datebook::Wish::Unclear => self.words(Topic::AppointmentFailed),
            datebook::Wish::List => self.everyday.says_appointments(now),
            datebook::Wish::Cancel(title) => self
                .everyday
                .cancels(&title, now.timestamp().as_millisecond()),
        }
    }

    fn answer_to(&self, meaning: &str, text: &str, now: &ZonedDateTime) -> Option<String> {
        // Others hear it as well.
        if !self.everyday.discretion().may_tell_private()
            && matches!(
                meaning,
                "tasks_are" | "know_name" | "about_user" | "day_ahead" | "day_back" | "day_done"
            )
        {
            return Some(self.words(Topic::NotInPublic));
        }
        if let Some(line) = self.mode(meaning) {
            return Some(line);
        }
        if let Some(ability) = body::ability(meaning) {
            return Some(self.asked(ability)?.line);
        }
        let moment = Now::at(now);
        let order = match meaning {
            "time" => Order::Time,
            "date" => Order::Date,
            "song" => Order::Song,
            "weather" => Order::Weather,
            "how_are_you" => Order::HowAreYou,
            "needs" => Order::Needs,
            "hungry" => Order::Hungry,
            "pomodoro_on" => Order::Pomodoro(true),
            "pomodoro_off" => Order::Pomodoro(false),
            "coin" => return Some(self.threw(&Throw::coin()?).line),
            "dice" => return Some(self.threw(&Throw::dice(1)?).line),
            "number" => return Some(self.picked(Picked::from(text)?).line),
            "guess" => {
                let event = self.games().guessing.start(Range::hear(text))?;
                return Some(self.guessed(event).line);
            }
            "rps" => {
                return Some(self.invites_to_hands());
            }
            "ball" => return Some(self.asked(body::ability("play_ball")?)?.line),
            "appointments_are" => return Some(self.everyday.says_appointments(now)),
            "day_ahead" if is_about_tomorrow(text) => {
                return Some(self.everyday.says_appointments(now));
            }
            "day_ahead" => {
                let mut day = self.everyday.day_ahead(now);
                day.yesterday = None;
                return Some(life::lock(&self.companion).says_day_ahead(&day, now));
            }
            "day_back" => {
                let over = self.everyday.day_back(now);
                return Some(life::lock(&self.companion).says_day_back(&over, moment));
            }
            "day_done" => return Some(life::lock(&self.companion).closes_day(moment)),
            "finds" => {
                let (last, line) = life::lock(&self.companion).says_finds();
                if let Some(find) = last {
                    self.hub.send(DaemonToStage::ShowFind { find });
                }
                return Some(line);
            }
            "diary" | "diary_aloud" | "nook" => return self.shows_page(meaning).map(|h| h.line),
            "tasks_are" => return Some(life::lock(&self.companion).says_tasks()),
            "know_name" => return Some(life::lock(&self.companion).says_name()),
            "about_user" => return Some(life::lock(&self.companion).says_profile()),
            "forgot_user" => {
                let mut companion = life::lock(&self.companion);
                companion.forget_user(None);
                if let Some(backups) = &self.backups {
                    backups.forget();
                }
                return Some(companion.words(Topic::ForgotUser));
            }
            "forgiven" => return life::lock(&self.companion).reconciled(moment).line,
            "back" => Order::Say(Topic::Hello),
            _ => Order::Say(Topic::named(meaning)?),
        };
        self.follow(order, now)
    }

    fn follow(&self, order: Order, now: &ZonedDateTime) -> Option<String> {
        let line = match order {
            Order::Alarm { wish, text } => self.set_alarm(wish, &text, now),
            Order::UnclearAlarm => self.words(Topic::AlarmFailed),
            Order::ListAlarms => self.list_alarms(now),
            Order::CancelAlarm(which) => return self.cancels_alarm(&which, now),
            Order::ClearAlarms => {
                let mut companion = life::lock(&self.companion);
                self.forgets_words_of(&companion, None);
                let topic = if companion.cancel_all_alarms() {
                    Topic::AlarmsGone
                } else {
                    Topic::AlarmsNone
                };
                companion.words(topic)
            }
            Order::Pomodoro(on) => self.pomodoro(on),
            Order::Time => {
                self.looks_at_wrist();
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
                let feeling = companion.feeling(Now::at(now), label, None);
                companion.words(feeling.topic())
            }
            Order::Needs => life::lock(&self.companion).says_what_it_needs(),
            Order::Hungry => life::lock(&self.companion).says_if_hungry(),
            Order::Song => {
                let song = self.song().take();
                song.map_or_else(
                    || self.words(Topic::SongUnknown),
                    |song| fill(&self.words(Topic::SongIs), &[("{what}", &song)]),
                )
            }
            Order::Weather => {
                let forecast = self.forecast().take();
                let Some((line, gesture)) = forecast else {
                    return Some(self.words(Topic::WeatherUnknown));
                };
                if let (Some(body), Some(gesture)) = (&self.body, gesture) {
                    body.feels(gesture);
                }
                line
            }
            Order::Say(topic) => self.words(topic),
        };
        Some(line)
    }

    fn set_alarm(&self, wish: AlarmWish, text: &str, now: &ZonedDateTime) -> String {
        let mut companion = life::lock(&self.companion);
        match companion.add_alarm(wish, text, now) {
            Ok(alarm) => {
                let language = companion.language();
                let when = alarm.when(now, language);
                if alarm.repeat == Repeat::Once {
                    return fill(&companion.words(Topic::TimerSet), &[("{when}", &when)]);
                }
                let repeat = alarm.repeat.words(lines::of(language));
                fill(
                    &companion.words(Topic::RepeatSet),
                    &[("{when}", &when), ("{repeat}", &repeat)],
                )
            }
            Err(err) => {
                tracing::info!(%err, "alarm not set");
                companion.words(Topic::AlarmFailed)
            }
        }
    }

    /// Cancels the alarm the user means, or asks which one.
    fn cancels_alarm(&self, which: &Which, now: &ZonedDateTime) -> Option<String> {
        let mut companion = life::lock(&self.companion);
        let language = companion.language();
        let mut alarms: Vec<_> = companion.state().alarms.iter().cloned().collect();
        alarms.sort_by_key(|alarm| alarm.at_ms);
        if alarms.is_empty() {
            return Some(companion.words(Topic::AlarmsNone));
        }
        let rings = |alarm: &Alarm| {
            alarm.clock.or_else(|| {
                let at = dates::local(alarm.at_ms, now.time_zone())?;
                Some(ClockTime {
                    hour: u32::try_from(at.hour()).ok()?,
                    minute: u32::try_from(at.minute()).ok()?,
                })
            })
        };
        let is_named = |alarm: &&Alarm| {
            let text = alarm.text.to_lowercase();
            which.about.iter().any(|word| text.contains(word.as_str()))
        };
        let meant: Vec<Alarm> = if let Some(clock) = which.clock {
            let at = |hour: u32| {
                let same = |alarm: &&Alarm| {
                    rings(alarm).is_some_and(|c| (c.hour, c.minute) == (hour, clock.minute))
                };
                alarms.iter().filter(same).cloned().collect::<Vec<_>>()
            };
            let found = at(clock.hour);
            // "Um sieben" may be in the evening.
            if found.is_empty() && clock.hour < 12 {
                at(clock.hour + 12)
            } else {
                found
            }
        } else if let Some(place) = which.place {
            let place = place.min(if place == usize::MAX {
                alarms.len() - 1
            } else {
                place
            });
            alarms.get(place).cloned().into_iter().collect()
        } else if alarms.iter().any(|alarm| is_named(&alarm)) {
            alarms.iter().filter(is_named).cloned().collect()
        } else {
            alarms.clone()
        };
        let when = |alarm: &Alarm| alarm.when(now, language);
        let spoken = matches!(language, Language::De | Language::En).then(|| language.of_prompts());
        if let [alarm] = meant.as_slice() {
            self.forgets_words_of(&companion, Some(alarm.id));
            let when = when(alarm);
            companion.cancel_alarm(alarm.id);
            return Some(match spoken {
                Some(PromptLanguage::De) => format!("Gut, der Wecker {when} ist gelöscht."),
                Some(PromptLanguage::En) => format!("Fine, the alarm {when} is gone."),
                None => lines::of(language).all_right.clone(),
            });
        }
        drop(companion);
        let choices = if meant.is_empty() { &alarms } else { &meant };
        *guard(&self.question) = Some(Question {
            choices: choices
                .iter()
                .map(|alarm| {
                    let place = alarms
                        .iter()
                        .position(|a| a.id == alarm.id)
                        .unwrap_or_default()
                        + 1;
                    let said = language
                        .of_prompts()
                        .pick("Lösch den Wecker Nummer", "Cancel the alarm number");
                    let label = if alarm.text.is_empty() {
                        when(alarm)
                    } else {
                        alarm.text.clone()
                    };
                    (label, format!("{said} {place}"))
                })
                .collect(),
            leads: Some(
                language
                    .of_prompts()
                    .pick("Lösch den Wecker", "Cancel the alarm"),
            ),
            since: Instant::now(),
        });
        let list = self.list_alarms(now);
        Some(match spoken {
            Some(PromptLanguage::De) if meant.is_empty() => {
                format!("Den finde ich nicht. {list} Welchen meinst du?")
            }
            Some(PromptLanguage::En) if meant.is_empty() => {
                format!("I cannot find that one. {list} Which one do you mean?")
            }
            Some(PromptLanguage::De) => format!("{list} Welchen meinst du?"),
            Some(PromptLanguage::En) => format!("{list} Which one do you mean?"),
            None => list,
        })
    }

    /// Before an alarm goes, or all: what the user wrote for it must not live on
    /// in the backups. A mere timer is not worth losing them.
    fn forgets_words_of(&self, companion: &nudgeling_brain::companion::Companion, id: Option<u32>) {
        if let Some(backups) = &self.backups
            && companion.alarm_has_words(id)
        {
            backups.forget();
        }
    }

    fn list_alarms(&self, now: &ZonedDateTime) -> String {
        if !self.everyday.discretion().may_tell_private() {
            return self.words(Topic::NotInPublic);
        }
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
        if let Some(body) = &self.body {
            if on {
                body.works_along(WORK_PHASE);
            } else {
                body.stops_work();
            }
        }
        let mut companion = life::lock(&self.companion);
        if on {
            companion.stop_pomodoro();
            companion.start_pomodoro_for(Now::at(&ZonedDateTime::now()), "")
        } else {
            companion.stop_pomodoro();
            companion.words(Topic::PomodoroOff)
        }
    }

    /// Starts a pomodoro for `goal`, or gives the one that runs this goal.
    pub fn pomodoro_for(&self, goal: &str) -> String {
        let runs = life::lock(&self.companion).state().pomodoro.is_some();
        if !runs && let Some(body) = &self.body {
            body.works_along(WORK_PHASE);
        }
        life::lock(&self.companion).start_pomodoro_for(Now::at(&ZonedDateTime::now()), goal)
    }

    /// The user set a reminder in the menu.
    pub fn reminds(&self, wish: AlarmWish, text: &str) -> Reaction {
        says(self.set_alarm(wish, text, &ZonedDateTime::now()))
    }

    /// Reacts to praise and harsh words; what it says about them is up to the
    /// caller.
    pub fn hear_tone(&self, text: &str) -> Option<Reaction> {
        let now = Now::at(&ZonedDateTime::now());
        let tone = tone(&words(&text.to_lowercase()))?;
        if tone == Tone::Praise {
            self.hub.send(BLUSH);
        }
        let mut companion = life::lock(&self.companion);
        Some(match tone {
            Tone::Praise => companion.praised(now),
            Tone::Scolding => companion.scolded(now),
        })
    }

    /// The user chose something on the page "Zusammen". Returns what it says
    /// about it.
    pub fn together(&self, what: Together) -> Option<Reaction> {
        // Something else to do ends the guessing.
        if matches!(
            what,
            Together::Hands
                | Together::ShowHand { .. }
                | Together::GuessNumber
                | Together::Ball
                | Together::Firefly
                | Together::Rhythm
                | Together::Cards { .. }
        ) {
            let moves = self.games().charades.end();
            self.moved_on(moves);
        }
        let line = match what {
            Together::Charades => {
                self.starts_charades();
                return None;
            }
            Together::Timer { minutes } => {
                self.set_alarm(AlarmWish::in_minutes(minutes), "", &ZonedDateTime::now())
            }
            Together::CancelAlarm { id } => {
                let mut companion = life::lock(&self.companion);
                self.forgets_words_of(&companion, Some(id));
                companion.cancel_alarm(id);
                return None;
            }
            Together::Pomodoro { on } => self.pomodoro(on),
            Together::Hands => self.invites_to_hands(),
            Together::ShowHand { hand } => {
                let line = self.played(Round::against(hand)?).line;
                return self.once_shown(line);
            }
            Together::Coin => {
                let line = self.threw(&Throw::coin()?).line;
                return self.once_shown(line);
            }
            Together::Dice => {
                let line = self.threw(&Throw::dice(1)?).line;
                return self.once_shown(line);
            }
            Together::GuessNumber => {
                let event = self.games().guessing.start(Range::default())?;
                self.guessed(event).line
            }
            Together::Dance => return self.moves("dance"),
            Together::Activity { activity } => {
                return self.moves(match activity {
                    Activity::Read => "read_a_book",
                    Activity::Tea => "drink_tea",
                    Activity::Fish => "go_fishing",
                    Activity::Television => "watch_television",
                    Activity::Sleep => "sleep",
                    Activity::Work => "work_along",
                    // By itself, once a game runs; with cards there is one to choose.
                    Activity::Watch | Activity::Cards => return None,
                });
            }
            Together::Cards { game } => {
                return self.moves(match game {
                    CardGame::MauMau => "play_mau_mau",
                    CardGame::Blackjack => "play_blackjack",
                    CardGame::Colors => "play_last_card",
                });
            }
            Together::Ball => return self.moves("play_ball"),
            Together::Firefly => return self.moves("chase_firefly"),
            Together::Rhythm => return self.moves("play_rhythm"),
            Together::ComeClose { on: true } => return self.moves("come_close"),
            Together::ComeClose { on: false } => return self.moves("step_back"),
            // The daemon starts the visitor itself.
            Together::Invite => return None,
        };
        Some(says(line))
    }

    fn moves(&self, name: &str) -> Option<Reaction> {
        let ability = body::ability(name)?;
        let answer = self.body.as_ref()?.asked_in_menu(ability);
        Some(says(ability.line(&answer, &self.companion)))
    }
}

fn guard<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Another order of the questions after each start.
fn seed() -> u64 {
    u64::try_from(ZonedDateTime::now().timestamp().as_microsecond()).unwrap_or(1)
}

/// Two words are called out and do not ask for a game.
fn is_call(text: &str) -> bool {
    text.split_whitespace().count() <= 2
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    let first = chars.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(chars).collect()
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
    CancelAlarm(Which),
    Pomodoro(bool),
    Time,
    Date,
    /// Which song is playing.
    Song,
    /// How the weather is or will be.
    Weather,
    HowAreYou,
    /// What it needs.
    Needs,
    Hungry,
    Say(Topic),
}

impl Order {
    const fn is_about_clocks(&self) -> bool {
        matches!(
            self,
            Self::Alarm { .. }
                | Self::UnclearAlarm
                | Self::ListAlarms
                | Self::ClearAlarms
                | Self::CancelAlarm(_)
                | Self::Pomodoro(_)
        )
    }
}

/// Whether the question about the weather is about the next day.
fn is_about_tomorrow(text: &str) -> bool {
    const TOMORROW: &[&str] = &[
        "morgen",
        "tomorrow",
        "demain",
        "mañana",
        "domani",
        "amanhã",
        "завтра",
    ];
    // "Heute Morgen", "esta mañana".
    const THIS_MORNING: &[&str] = &["heute morgen", "esta mañana", "guten morgen"];
    let lower = text.to_lowercase();
    let words = words(&lower);
    let is_said = has(&words, TOMORROW) && !any_phrase(&words, THIS_MORNING);
    is_said
        || ["明天", "明日", "あした", "내일"]
            .iter()
            .any(|w| lower.contains(w))
}

/// What the user wants with their list of tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TaskWish {
    Add(String),
    Done(String),
}

/// "Setz Milch auf die Liste", "Milch ist erledigt", "add milk to my list".
fn hear_task(text: &str) -> Option<TaskWish> {
    /// What stands before and after the task.
    #[rustfmt::skip]
    const ADDS: &[(&str, &[&str])] = &[
        ("neue aufgabe", &[""]), ("aufgabe:", &[""]), ("new task", &[""]), ("task:", &[""]),
        ("setz ", ON_THE_LIST), ("setze ", ON_THE_LIST), ("schreib ", ON_THE_LIST),
        ("schreibe ", ON_THE_LIST), ("pack ", ON_THE_LIST), ("tu ", ON_THE_LIST), ("notier ", ON_THE_LIST),
        ("notiere ", ON_THE_LIST), ("add ", ON_THE_LIST), ("put ", ON_THE_LIST),
    ];
    #[rustfmt::skip]
    const ON_THE_LIST: &[&str] = &[
        " auf die liste", " auf meine liste", " auf die aufgabenliste", " auf meine aufgabenliste",
        " auf die to-do-liste", " auf meine to-do-liste", " auf die todo-liste", " auf meine todo-liste",
        " to the list", " to my list", " on the list", " on my list", " to my tasks",
        " to my to-do list", " on my to-do list", " to my todo list",
    ];
    #[rustfmt::skip]
    const DONE: &[(&str, &str)] = &[
        ("", " ist erledigt"), ("", " ist fertig"), ("", " ist geschafft"), ("ich habe ", " erledigt"),
        ("ich hab ", " erledigt"), ("ich habe ", " gemacht"), ("ich hab ", " gemacht"), ("hak ", " ab"),
        ("hake ", " ab"), ("streich ", " von der liste"), ("", " is done"), ("", " is finished"),
        ("i finished ", ""), ("i have finished ", ""), ("i did ", ""), ("check off ", ""), ("cross off ", ""),
    ];
    let text = text.trim().trim_end_matches(['.', '!']);
    let lower = text.to_lowercase();
    // Lower case may take another number of bytes.
    if lower.len() != text.len() || text.contains('?') {
        return None;
    }
    let between = |start: &str, end: &str| {
        let inner = lower.strip_prefix(start)?.strip_suffix(end)?;
        let from = start.len();
        let task = text.get(from..from + inner.len())?;
        let task = task.trim_matches([' ', ':', ',', '"', '„', '“']);
        (!task.is_empty()).then(|| task.to_owned())
    };
    let mut adds = ADDS
        .iter()
        .flat_map(|(start, ends)| ends.iter().map(move |end| (start, end)));
    if let Some(task) = adds.find_map(|(start, end)| between(start, end)) {
        return Some(TaskWish::Add(task));
    }
    DONE.iter()
        .find_map(|(start, end)| between(start, end))
        .map(TaskWish::Done)
}

/// Lower-case words; a colon or point between digits belongs to the word.
pub(crate) fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == ':' || c == '.'))
        .map(|w| w.trim_matches([':', '.']))
        .filter(|w| !w.is_empty())
        .collect()
}

pub(crate) fn has(words: &[&str], any: &[&str]) -> bool {
    words.iter().any(|w| any.contains(w))
}

/// `phrase` as neighbouring words.
fn says_so(words: &[&str], phrase: &str) -> bool {
    let phrase: Vec<&str> = phrase.split(' ').collect();
    words.windows(phrase.len()).any(|w| w == phrase)
}

pub(crate) fn any_phrase(words: &[&str], phrases: &[&str]) -> bool {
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
            Order::Song,
            &[
                "welches lied läuft",
                "welches lied ist",
                "welcher song",
                "wie heißt das lied",
                "wie heißt der song",
                "was läuft gerade",
                "what song is",
                "which song is",
                "name of this song",
                "what s playing",
            ],
        ),
        (
            Order::Weather,
            &[
                "wetter",
                "regnet es",
                "es regnen",
                "schneit es",
                "es schneien",
                "einen schirm",
                "einen regenschirm",
                "weather",
                "it rain",
                "it raining",
                "it snow",
                "it snowing",
                "an umbrella",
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
            Order::Needs,
            &[
                "was brauchst du",
                "brauchst du was",
                "brauchst du etwas",
                "brauchst du irgendwas",
                "was fehlt dir",
                "fehlt dir was",
                "fehlt dir etwas",
                "deine bedürfnisse",
                "what do you need",
                "do you need anything",
                "do you need something",
                "your needs",
            ],
        ),
        (
            Order::Hungry,
            &[
                "bist du hungrig",
                "hast du hunger",
                "bist du satt",
                "are you hungry",
                "are you full",
            ],
        ),
        (
            Order::HowAreYou,
            &[
                "wie geht",
                "wie gehts",
                "alles gut",
                "alles klar",
                "bist du müde",
                "how are you",
                "how do you feel",
                "are you okay",
                "are you tired",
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
    // "Stell den Wecker aus", but not "Stell einen Wecker, das Licht ist aus".
    let puts_off = !has(words, &["einen", "ein", "a", "an", "neuen", "new"])
        && has(
            words,
            &[
                "stell", "stelle", "schalt", "schalte", "mach", "mache", "turn", "switch",
            ],
        );
    let is_plain = duration_s(words).is_none() && self::clock(words).is_none();
    if clock && !reminds && (cancels(words) || stops && (puts_off || is_plain)) {
        return Some(which_alarm(words).map_or(Order::ClearAlarms, Order::CancelAlarm));
    }
    if let Some((wish, used)) = when(words, clock) {
        let text = if reminds {
            about(text, words, &used)
        } else {
            String::new()
        };
        return Some(Order::Alarm { wish, text });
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

/// Words that end an alarm, whatever else there is.
fn cancels(words: &[&str]) -> bool {
    #[rustfmt::skip]
    const CANCELS: &[&str] = &[
        "lösch", "lösche", "löschen", "entferne", "entfern", "abbrechen", "brich", "beende", "stopp", "stoppe",
        "stop", "cancel", "delete", "clear", "remove",
    ];
    has(words, CANCELS)
}

/// Which alarm is to go; `None`: all of them.
fn which_alarm(words: &[&str]) -> Option<Which> {
    const ALL: &[&str] = &["alle", "alles", "sämtliche", "all", "every", "everything"];
    /// Say nothing about which one.
    #[rustfmt::skip]
    const LITTLE: &[&str] = &[
        "timer", "wecker", "alarm", "alarme", "alarms", "timers", "kurzzeitwecker", "stoppuhr", "erinnerung",
        "erinnerungen", "reminder", "reminders", "den", "die", "der", "das", "dem", "the", "my", "mein", "meine",
        "meinen", "bitte", "please", "um", "at", "uhr", "am", "pm", "für", "for", "an", "about", "to", "mit", "von",
        "ab", "aus", "weg", "off", "mal", "wieder", "nummer", "number", "kannst", "du", "can", "you", "stell",
        "stelle", "schalt", "schalte", "mach", "mache", "turn", "switch", "one", "mich", "me", "und", "and",
    ];
    if has(words, ALL) {
        return None;
    }
    let clock = clock(words).map(|(clock, _)| clock);
    let place = words.iter().enumerate().find_map(|(i, word)| {
        let before = i.checked_sub(1).map_or("", |i| words[i]);
        let is_led = matches!(before, "den" | "die" | "der" | "the");
        match *word {
            "ersten" | "erste" | "first" if is_led => Some(0),
            "zweiten" | "zweite" | "second" if is_led => Some(1),
            "dritten" | "dritte" | "third" if is_led => Some(2),
            "letzten" | "letzte" | "last" if is_led => Some(usize::MAX),
            word if matches!(before, "nummer" | "number") => {
                usize::try_from(number(word)?).ok()?.checked_sub(1)
            }
            _ => None,
        }
    });
    let says_more = |word: &&&str| {
        word.chars().count() >= 3
            && !LITTLE.contains(word)
            && !cancels(&[word])
            && !word.starts_with(|c: char| c.is_ascii_digit())
    };
    Some(Which {
        clock,
        place,
        about: words
            .iter()
            .filter(says_more)
            .map(|w| (*w).to_owned())
            .collect(),
    })
}

/// "7", "sieben", "7:30"; the article counts only before a unit.
pub(crate) fn number(word: &str) -> Option<u32> {
    word.parse().ok().or_else(|| number_word(word))
}

/// The time in `words` and which of them it takes. `alone`: a number without a
/// unit counts as minutes.
fn when(words: &[&str], alone: bool) -> Option<(AlarmWish, std::ops::Range<usize>)> {
    datebook::every(words)
        .or_else(|| {
            let (seconds, used) = duration_s(words)?;
            Some((AlarmWish::In { seconds }, used))
        })
        .or_else(|| {
            let (clock, used) = clock(words)?;
            let repeat = datebook::repeat(words);
            Some((AlarmWish::At { clock, repeat }, used))
        })
        .or_else(|| {
            let i = words.iter().position(|w| alone && number(w).is_some())?;
            // "Wecker 7:30" was a time of day above.
            let minutes = number(words[i])?;
            Some((AlarmWish::in_minutes(minutes), i..i + 1))
        })
}

/// Whole minutes, see [`duration_s`].
pub(crate) fn duration(words: &[&str]) -> Option<(u32, std::ops::Range<usize>)> {
    let (seconds, used) = duration_s(words)?;
    (seconds % 60 == 0).then_some((seconds / 60, used))
}

/// "10 Sekunden", "eine halbe Stunde", "1 Stunde 30 Minuten", in seconds.
fn duration_s(words: &[&str]) -> Option<(u32, std::ops::Range<usize>)> {
    let unit = |word: &str| match word {
        "sekunde" | "sekunden" | "sek" | "s" | "second" | "seconds" | "sec" | "secs" => Some(1),
        "minute" | "minuten" | "min" | "minutes" | "mins" => Some(60),
        "stunde" | "stunden" | "std" | "h" | "hour" | "hours" => Some(3600),
        _ => None,
    };
    let (mut total, mut from, mut to) = (0_u32, None, 0);
    for (i, word) in words.iter().enumerate() {
        let whole = match *word {
            "viertelstunde" => Some(15 * 60),
            "dreiviertelstunde" => Some(45 * 60),
            _ => None,
        };
        // "10min"
        let digits = word.trim_end_matches(char::is_alphabetic);
        let joined = (!digits.is_empty() && digits.len() < word.len())
            .then(|| {
                let count = digits.parse::<u32>().ok()?;
                count.checked_mul(unit(&word[digits.len()..])?)
            })
            .flatten();
        let (seconds, start) = if let Some(seconds) = whole.or(joined) {
            (seconds, i)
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
                    // "mom's": no number, no duration.
                    let Some(count) = number(number_text) else {
                        continue;
                    };
                    (count.checked_mul(unit)?, before)
                }
            }
        } else {
            continue;
        };
        total = total.checked_add(seconds)?;
        from.get_or_insert(start);
        to = i + 1;
    }
    from.filter(|_| total > 0).map(|from| (total, from..to))
}

/// "um 7:30", "um halb acht", "7 Uhr 30", "at 6 pm".
pub(crate) fn clock(words: &[&str]) -> Option<(ClockTime, std::ops::Range<usize>)> {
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
            // "z.B." is no time of day, but one may follow.
            let Some(mut clock) = ClockTime::parse(word) else {
                continue;
            };
            clock.hour = half(clock.hour);
            let has_unit = matches!(next(1), "uhr" | "am" | "pm");
            return Some((clock, i..i + 1 + usize::from(has_unit)));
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
            "an" | "ans"
                | "daran"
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
                | "on"
                | "morgen"
        ) || datebook::is_about_days(&w.to_lowercase())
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
    use nudgeling_brain::companion::recurrence::Weekdays;
    use nudgeling_brain::mood::Personality;
    use nudgeling_desktop::{MockDesktop, Playing};
    use nudgeling_protocol::{Hand, UiLanguage};

    use crate::settings::Settings;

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
            let wish = AlarmWish::in_minutes(minutes);
            assert_eq!(alarm(text), Some((wish, about.into())), "{text}");
        }
    }

    #[test]
    fn a_word_that_is_no_number_hides_no_time() {
        for (text, minutes) in [
            ("Remind me of mom's s in 10 minutes", 10),
            ("Timer paar Minuten, also 5 Minuten", 5),
        ] {
            let (wish, _) = alarm(text).expect(text);
            assert_eq!(wish, AlarmWish::in_minutes(minutes), "{text}");
        }
        for (text, on) in [
            ("Erinnere mich, z.B. um 7 Uhr", 7),
            ("Remind me, e.g. at 7 pm", 19),
        ] {
            let (wish, _) = alarm(text).expect(text);
            assert!(
                matches!(wish, AlarmWish::At { clock, .. } if (clock.hour, clock.minute) == (on, 0)),
                "{text}"
            );
        }
    }

    #[test]
    fn hears_timers_of_seconds() {
        for (text, seconds, about) in [
            ("Timer 10 Sekunden", 10, ""),
            ("Stell einen Timer auf zehn Sekunden", 10, ""),
            ("10 Sekunden Timer", 10, ""),
            ("Timer 45s", 45, ""),
            ("Timer eine halbe Minute", 30, ""),
            ("Timer eine Minute 30 Sekunden", 90, ""),
            ("Erinner mich in 20 Sekunden an den Tee", 20, "den Tee"),
            ("Set a timer for ten seconds", 10, ""),
        ] {
            let wish = AlarmWish::In { seconds };
            assert_eq!(alarm(text), Some((wish, about.into())), "{text}");
        }
        let words = ["in", "90", "sekunden"];
        assert_eq!(duration(&words), None, "no whole minutes");
    }

    #[test]
    fn hears_alarms_at_a_time() {
        let workdays = Repeat::On(Weekdays::WORKDAYS);
        for (text, hour, minute, repeat, about) in [
            ("Weck mich um 7:30", 7, 30, Repeat::Once, ""),
            ("Wecker um halb acht", 7, 30, Repeat::Once, ""),
            ("Stell den Wecker auf 6 Uhr 45", 6, 45, Repeat::Once, ""),
            ("Weck mich jeden Tag um sieben Uhr", 7, 0, Repeat::Daily, ""),
            ("Weck mich werktags um 6:45", 6, 45, workdays, ""),
            ("Wake me up at 6 pm", 18, 0, Repeat::Once, ""),
            (
                "Erinnere mich jeden Montag um 8 an den Müll",
                8,
                0,
                Repeat::On([jiff::civil::Weekday::Monday].into_iter().collect()),
                "den Müll",
            ),
            (
                "Erinnere mich um 14 Uhr an das Meeting",
                14,
                0,
                Repeat::Once,
                "das Meeting",
            ),
        ] {
            let wish = AlarmWish::At {
                clock: ClockTime { hour, minute },
                repeat,
            };
            assert_eq!(alarm(text), Some((wish, about.into())), "{text}");
        }
    }

    #[test]
    fn hears_what_comes_again_and_again() {
        for (text, minutes, about) in [
            (
                "Erinnere mich alle zwei Stunden ans Trinken",
                120,
                "Trinken",
            ),
            ("Remind me every 45 minutes to stretch", 45, "stretch"),
            ("Erinner mich stündlich an eine Pause", 60, "eine Pause"),
        ] {
            let wish = AlarmWish::Every { minutes };
            assert_eq!(alarm(text), Some((wish, about.into())), "{text}");
        }
    }

    #[test]
    fn hears_the_other_orders() {
        for (text, order) in [
            ("Timer", Order::UnclearAlarm),
            ("Welche Wecker sind gestellt?", Order::ListAlarms),
            ("Lösch den Timer", Order::CancelAlarm(Which::default())),
            ("Lösche alle Wecker", Order::ClearAlarms),
            ("Starte einen Pomodoro", Order::Pomodoro(true)),
            ("Pomodoro stopp", Order::Pomodoro(false)),
            ("Wie spät ist es?", Order::Time),
            ("Welcher Tag ist heute?", Order::Date),
            ("Welches Lied läuft da gerade?", Order::Song),
            ("What's playing?", Order::Song),
            ("Wie wird das Wetter morgen?", Order::Weather),
            ("Do I need an umbrella today?", Order::Weather),
            ("Wie geht's dir?", Order::HowAreYou),
            ("How are you?", Order::HowAreYou),
            ("Was brauchst du gerade?", Order::Needs),
            ("Do you need anything?", Order::Needs),
            ("Hast du Hunger?", Order::Hungry),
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

    #[test]
    fn hears_tasks() {
        let add = |t: &str| Some(TaskWish::Add(t.into()));
        let done = |t: &str| Some(TaskWish::Done(t.into()));
        for (text, wish) in [
            (
                "Setz Müll rausbringen auf die Liste!",
                add("Müll rausbringen"),
            ),
            ("Neue Aufgabe: Milch kaufen", add("Milch kaufen")),
            ("Add buy milk to my list", add("buy milk")),
            ("Milch kaufen ist erledigt.", done("Milch kaufen")),
            ("Ich hab den Müll erledigt", done("den Müll")),
            ("Setz dich hin", None),
            ("Was steht auf der Liste?", None),
        ] {
            assert_eq!(hear_task(text), wish, "{text}");
        }
    }

    #[test]
    fn opens_the_diary_and_hears_the_answer_of_the_day() {
        let it = reflexes();
        for (text, name) in [
            ("Zeig mir dein Tagebuch!", "Tagebuch"),
            ("Lass uns deinen Platz einrichten", "Platz"),
        ] {
            let ForModel::Note(note) = it.play_or_move(text).expect(text).for_model else {
                panic!("a note");
            };
            assert!(note.contains(name), "{note}");
        }
        assert!(
            it.hears_daily("Am liebsten am Meer.").is_none(),
            "nothing asked"
        );
        let now = Now::at(&ZonedDateTime::now());
        life::lock(&it.companion).asks_question(now);
        let heard = it.play_or_move("Am liebsten am Meer.").expect("the answer");
        assert!(!heard.line.is_empty());
        let companion = life::lock(&it.companion);
        let (_, answer) = companion.answered_on(now.day).expect("kept");
        assert_eq!(answer, "Am liebsten am Meer.");
    }

    #[tokio::test]
    async fn wants_to_know_whether_it_suits_it() {
        let it = reflexes();
        assert!(
            it.hears_opinion("Ja, steht dir gut!").is_none(),
            "not asked"
        );
        let words = |topic| life::lock(&it.companion).words(topic);
        let all = |topic| (0..12).map(|_| words(topic)).collect::<Vec<_>>();
        let (likes, not) = (all(Topic::MirrorPraised), all(Topic::MirrorNo));
        for (text, expected) in [
            ("Ja, steht dir gut!", &likes),
            ("Das gefällt mir nicht so", &not),
            ("Nein", &not),
        ] {
            let _ = life::lock(&it.companion).asks_opinion(Now::at(&ZonedDateTime::now()));
            assert!(it.hears_opinion("Wie spät ist es?").is_none());
            let line = it.hears_opinion(text).map(|handled| handled.line);
            assert!(line.is_some_and(|line| expected.contains(&line)), "{text}");
        }
        assert!(it.hears_opinion("Nein").is_none(), "only once");
    }

    #[test]
    fn has_an_answer_for_every_meaning() {
        let it = reflexes();
        for meaning in hearing::meanings() {
            if body::ability(meaning).is_some() || meaning == "ball" {
                continue;
            }
            let line = it.answer_to(meaning, "", &ZonedDateTime::now());
            let line = line.unwrap_or_default();
            assert!(!line.is_empty() && !line.contains('{'), "{meaning}: {line}");
        }
    }

    #[tokio::test]
    async fn tells_what_the_day_brings_and_how_it_was() {
        let it = reflexes();
        it.answer("Setz Müll rausbringen auf die Liste");
        let line = it.reply("Was steht heute an?").await.line;
        assert!(line.contains("Müll") && !line.contains('{'), "{line}");
        let line = it.reply("Gib mir einen Tagesrückblick").await.line;
        assert!(line.contains("ruhig"), "{line}");
        it.answer("Der Müll ist erledigt");
        let now = Now::at(&ZonedDateTime::now());
        life::lock(&it.companion).played(now);
        let line = it.reply("Wie war unser Tag?").await.line;
        assert!(
            line.contains("Aufgaben: 1") && line.contains("Heute"),
            "{line}"
        );
        let handled = it.tells_day("Wie war unser Tag?").await;
        assert!(handled.is_some_and(|h| matches!(h.for_model, ForModel::Note(_))));
        assert!(it.tells_day("Erzähl mir einen Witz").await.is_none());
        assert!(it.tells_day("Welche Termine habe ich?").await.is_none());
    }

    #[tokio::test]
    async fn cooks_with_the_user_and_sets_the_timers() {
        let it = reflexes();
        let alarms = || life::lock(&it.companion).state().alarms.iter().count();
        let line = it.reply("Rezept für Lasagne").await.line;
        assert!(line.contains("kenne ich leider nicht"), "{line}");
        let line = it.reply("Lass uns Pfannkuchen machen").await.line;
        assert!(line.contains("Gramm Mehl"), "{line}");
        it.reply("Setz die Zutaten auf die Liste").await;
        assert!(
            it.reply("Was muss ich noch machen?")
                .await
                .line
                .contains("Mehl")
        );
        it.reply("weiter").await;
        let line = it.reply("weiter").await.line;
        assert!(line.contains("15 Minuten") && alarms() == 0, "{line}");
        it.reply("Timer 3 Minuten").await;
        assert_eq!(alarms(), 1, "one of the user's own");
        it.reply("Timer!").await;
        assert_eq!(alarms(), 2);
        assert!(it.reply("Wie spät ist es?").await.line.contains("Uhr"));
        let handled = it.play_or_move("Und weiter!").expect("the next step");
        assert!(matches!(&handled.for_model, ForModel::Note(n) if n.contains("Schritt 3")));
        assert!(it.cooking_note(PromptLanguage::De).is_some());
    }

    #[test]
    fn gets_to_know_the_user() {
        let it = reflexes();
        assert!(it.answer("Ich heiße Kim").line.contains("Kim"));
        assert!(
            it.answer("Weißt du noch, wie ich heiße?")
                .line
                .contains("Kim")
        );
        assert!(
            it.answer("Setz Müll rausbringen auf die Liste")
                .line
                .contains("Müll")
        );
        assert!(it.answer("Was muss ich noch machen?").line.contains("Müll"));
        assert!(it.answer("Der Müll ist erledigt").understood);
        assert!(!it.answer("Der Müll ist erledigt").understood);
        assert!(it.answer("Vergiss alles über mich").understood);
        assert!(!it.answer("Weißt du, wie ich heiße?").line.contains("Kim"));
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
        let hands = ["Schere!", "Stein!", "Papier!"];
        assert!(hands.iter().any(|h| reply.line.starts_with(h)), "{reply:?}");
        assert!(!it.answer("Was hältst du von Rom?").understood);
        assert!(it.answer("Wie spät ist es?").line.contains("Uhr"));
    }

    #[test]
    fn cancels_one_alarm() {
        let it = reflexes();
        let set = || life::lock(&it.companion).state().alarms.iter().count();
        assert!(it.answer("Lösch den Wecker").understood, "there is none");
        for text in [
            "Weck mich um 7 Uhr",
            "Weck mich um 21 Uhr",
            "Erinnere mich um 15 Uhr an den Müll",
        ] {
            assert!(it.answer(text).understood);
        }
        assert_eq!(set(), 3);
        assert!(it.answer("Lösch den Wecker um 7 Uhr").line.contains("7:00"));
        assert_eq!(set(), 2);
        assert!(it.answer("Lösch die Erinnerung an den Müll").understood);
        assert_eq!(set(), 1);
        it.answer("Weck mich um 6 Uhr");
        let asked = it.answer("Lösch den Wecker").line;
        assert!(asked.contains("Welchen") && set() == 2, "{asked}");
        assert!(it.answer(&it.meant("Den um neun")).line.contains("21:00"));
        assert_eq!(set(), 1);
        it.answer("Erinnere mich um 22 Uhr daran, den Müll abzuholen");
        it.answer("Lösch den Wecker");
        assert!(it.answer(&it.meant("Den zweiten")).understood);
        assert_eq!(set(), 1);
        // To be reminded of something that goes is no order to cancel.
        assert!(
            it.answer("Erinnere mich in 5 Minuten, der Müll muss weg")
                .understood
        );
        assert_eq!(set(), 2);
    }

    #[tokio::test]
    async fn asks_back_instead_of_giving_up() {
        let it = reflexes();
        let asked = it.reply("Wie wäre es mit einem kleinen Witz").await;
        assert!(asked.understood, "{asked:?}");
        let near = it.reply("Wirfst du für mich eine Münze oder so").await;
        assert!(near.understood, "{near:?}");
        *guard(&it.question) = Some(Question {
            choices: vec![(
                "erzähl mir einen witz".into(),
                "erzähl mir einen witz".into(),
            )],
            leads: None,
            since: Instant::now(),
        });
        assert_eq!(it.meant("Ja, genau"), "erzähl mir einen witz");
        assert_eq!(it.meant("Ja, genau"), "Ja, genau", "asked only once");
        for text in [
            "Was hältst du von Rom?",
            "Der Zug nach Bern fährt um acht ab",
            "Mein Chef war heute gemein",
        ] {
            assert!(!it.reply(text).await.understood, "{text}");
        }
    }

    #[tokio::test]
    async fn plays_and_reckons_without_a_model() {
        let it = reflexes();
        assert_eq!(it.reply("Was ist 12 mal 7?").await.line, "Das macht 84.");
        assert!(
            it.reply("Lass uns ein Quiz spielen")
                .await
                .line
                .contains("A:")
        );
        assert!(it.reply("Wie spät ist es?").await.line.contains("Uhr"));
        let next = it.reply("B").await.line;
        assert!(next.contains("A:"), "{next}");
        assert!(it.reply("Stopp").await.understood);
        assert!(!guard(&it.parlour).is_on(Instant::now()));
        // Another language: only what was there before.
        it.settings.change(|s| s.figure_language = Language::Fr);
        assert!(!it.reply("Was ist 12 mal 7?").await.understood);
    }

    #[tokio::test]
    async fn understands_by_meaning_and_asks_before_it_acts() {
        use nudgeling_brain::embedding::EmbeddingClient;
        let it = reflexes();
        let client = EmbeddingClient::new(&crate::gist::tests::model().await, "").expect("client");
        let gist = Gist::new(client);
        gist.clone().learn().await;
        it.gets_gist(gist);
        assert!(
            it.reply("Mir fällt die Decke auf den Kopf")
                .await
                .understood
        );
        let asked = it.reply("Ich könnte was zum Lachen vertragen").await.line;
        assert!(asked.starts_with("Meinst du"), "{asked}");
        assert!(it.reply("ja").await.understood);
        assert!(!it.reply("Was hältst du von Rom?").await.understood);
    }

    #[test]
    fn hears_the_language_of_the_menus_too() {
        let it = reflexes();
        let sees = |figure, menus, text: &str| {
            it.settings.change(|s| {
                s.figure_language = figure;
                s.ui_language = menus;
            });
            let heard = it.languages();
            heard
                .iter()
                .find_map(|l| body::hear(text, *l))
                .map(|a| a.name)
        };
        let lies = Some("lie_on_window");
        for (figure, menus, text, name) in [
            (
                Language::En,
                UiLanguage::De,
                "Leg dich auf ein Fenster",
                lies,
            ),
            (Language::De, UiLanguage::En, "Lie on a window", lies),
            (
                Language::Ja,
                UiLanguage::De,
                "Leg dich auf ein Fenster",
                lies,
            ),
            (Language::De, UiLanguage::De, "Lie on a window", None),
        ] {
            assert_eq!(sees(figure, menus, text), name, "{figure:?} {text}");
        }
        it.settings.change(|s| s.ui_language = UiLanguage::En);
        assert!(it.play_or_move("Let's play guess the number").is_some());
        assert!(it.play_or_move("Flip a coin").is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn blackjack_is_played_by_talking() {
        use crate::card_table::{Player, Table};
        use nudgeling_protocol::CardPlayer;
        let it = reflexes();
        for text in ["Noch eine", "Genug"] {
            assert!(!it.is_awaited(text), "nobody plays");
        }
        let player = |who| Player { who, name: None };
        let everybody = || vec![player(CardPlayer::Host), player(CardPlayer::User)];
        let (cards, hub) = (it.games().cards.clone(), it.hub.clone());
        let deal =
            |game, seed| Table::deal(cards.clone(), game, everybody(), hub.clone(), None, seed);
        let held = || {
            let table = match cards.message() {
                Some(DaemonToStage::CardTable { table: Some(table) }) => table,
                other => panic!("no table: {other:?}"),
            };
            let count = table.hand.as_ref().map_or(0, |hand| hand.cards.len());
            (count, table.turn)
        };
        let user = Some(CardPlayer::User);
        // Somebody may have 21 at once or after a card.
        let mut stood = 0;
        for seed in 0..8 {
            let mut table = deal(CardGame::Blackjack, seed);
            if held() != (2, user) {
                continue;
            }
            assert!(it.is_awaited("Ich will noch eine ziehen"));
            assert!(!it.is_awaited("Wie geht es dir?"));
            let said = it
                .play_or_move("Ich will noch eine ziehen")
                .expect("a card");
            assert!(!said.line.is_empty());
            table.next().await;
            assert_eq!(held().0, 3, "one more card");
            if held().1 != user {
                continue;
            }
            it.play_or_move("Nein, genug!").expect("it goes on");
            table.next().await;
            assert_eq!(held().0, 3, "no more cards");
            assert_ne!(held().1, user);
            assert!(!it.is_awaited("Noch eine"), "too late");
            stood += 1;
        }
        assert!(stood > 0);
        // The other games are played with the mouse.
        let _table = deal(CardGame::MauMau, 1);
        assert!(!it.is_awaited("Noch eine"));
    }

    #[tokio::test(start_paused = true)]
    async fn another_game_of_cards_is_started_by_talking() {
        use crate::card_table::{Player, Table};
        use nudgeling_protocol::CardPlayer;
        let it = reflexes();
        let player = |who| Player { who, name: None };
        let everybody = vec![player(CardPlayer::Host), player(CardPlayer::User)];
        let cards = it.games().cards.clone();
        assert!(it.other_cards("Lieber Blackjack").is_none(), "no table");
        let hub = it.hub.clone();
        let _table = Table::deal(cards.clone(), CardGame::MauMau, everybody, hub, None, 1);
        for text in ["Mau-Mau!", "Last Card!", "Lieber nicht Blackjack"] {
            assert!(it.other_cards(text).is_none(), "{text}");
        }
        for text in ["Lieber Blackjack", "Lass uns Blackjack spielen"] {
            let name = it.other_cards(text).map(|ability| ability.name);
            assert_eq!(name, Some("play_blackjack"), "{text}");
        }
    }

    #[test]
    fn charades_is_started_and_guessed_by_talking() {
        let it = reflexes();
        it.hub.pretend_stage();
        let mut sent = it.hub.subscribe_commands();
        it.together(Together::Charades);
        assert!(it.games().charades.runs());
        let choices = std::iter::from_fn(|| sent.try_recv().ok()).find_map(|m| match m {
            DaemonToStage::Charades { choices, .. } => Some(choices),
            _ => None,
        });
        assert_eq!(choices.expect("answers").len(), 4);
        // Other questions are still answered.
        assert!(it.answer("Wie spät ist es?").line.contains("Uhr"));
        assert!(it.games().charades.runs());
        assert!(it.answer("Stopp").understood);
        assert!(!it.games().charades.runs());
        it.together(Together::Charades);
        assert!(it.games().charades.runs());
        it.together(Together::GuessNumber);
        assert!(!it.games().charades.runs());
    }

    #[tokio::test]
    async fn names_the_song_that_plays() {
        let desktop = Arc::new(MockDesktop::new());
        let it = reflexes().with_desktop(Arc::clone(&desktop) as Arc<dyn DesktopAdapter>);
        let ask = async |text: &str| it.reply(text).await.line;
        assert!(!ask("Welches Lied läuft gerade?").await.contains("Regen"));
        desktop.set_playing(Some(Playing {
            title: "Ada - Regen (Official Video)".into(),
            ..Playing::default()
        }));
        for text in ["Welches Lied läuft gerade?", "Was ist das für ein Lied?"] {
            let line = ask(text).await;
            assert!(
                line.contains("Ada - Regen") && !line.contains('('),
                "{line}"
            );
        }
        // The user does not want titles to be read.
        let settings = Settings {
            reads_titles: false,
            ..Settings::default()
        };
        let mut it = it;
        it.settings = SharedSettings::new(settings);
        it.listen("Welches Lied läuft gerade?").await;
        let line = it.answer("Welches Lied läuft gerade?").line;
        assert!(!line.contains("Regen"), "{line}");
    }

    #[tokio::test]
    async fn tells_the_weather() {
        use crate::weather::Sky;
        let it = reflexes();
        let text = "Wie wird das Wetter morgen?";
        it.listen(text).await;
        assert!(it.answer(text).line.contains("Menü"), "no place yet");
        let day = |sky, low, high| Day { sky, low, high };
        let report = |place: Option<&str>| Report {
            place: place.map(Into::into),
            sky: Sky::Cloudy,
            temperature: 6,
            today: day(Sky::Rain, -1, 8),
            tomorrow: day(Sky::Snow, -4, 1),
        };
        let today = it.about_weather(Ok(report(Some("Bern"))), false);
        for part in ["Bern", "Wolken", "6", "Regen", "-1 bis 8"] {
            assert!(today.contains(part), "{today}");
        }
        let tomorrow = it.about_weather(Ok(report(None)), true);
        for part in ["Bei dir", "Schnee", "-4 bis 1"] {
            assert!(tomorrow.contains(part), "{tomorrow}");
        }
        assert!(!today.contains('{') && !tomorrow.contains('{'));
        for (text, wanted) in [
            (text, true),
            ("明天天气怎么样", true),
            ("Wie ist das Wetter heute Morgen?", false),
            ("How is the weather?", false),
        ] {
            assert_eq!(is_about_tomorrow(text), wanted, "{text}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn talks_about_a_throw_when_it_can_be_seen() {
        let it = reflexes();
        it.until_shown().await;
        // As if a stage were there.
        let shows = |what| Shows {
            what,
            then: Reaction::default(),
        };
        it.games().shows = Some(shows(Shown::Coin));
        assert!(it.once_shown("Kopf!".into()).is_none(), "not yet");
        assert!(it.shown(Shown::Dice).is_none(), "something else");
        let waits = tokio::spawn({
            let it = it.clone();
            async move { it.until_shown().await }
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!waits.is_finished());
        let then = it.shown(Shown::Coin).expect("a reaction");
        assert_eq!(then.line.as_deref(), Some("Kopf!"));
        waits.await.expect("ends");
        // Closing the game shows the last round as well.
        it.games().shows = Some(shows(Shown::Hands));
        assert!(it.shown(Shown::HandsOver).is_some());
        // A stage that says nothing does not keep it silent.
        it.games().shows = Some(shows(Shown::Dice));
        it.until_shown().await;
        assert!(it.games().shows.is_none());
    }

    #[test]
    fn the_menu_starts_the_same_things() {
        let it = reflexes();
        for what in [
            Together::Timer { minutes: 3 },
            Together::Pomodoro { on: true },
            Together::Hands,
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
