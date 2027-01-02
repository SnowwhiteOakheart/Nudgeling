//! Runs the buddy's inner life ([`nudgeling_brain::companion`]): feeds it with
//! touches and the user's presence, shows its reactions on the stage, speaks
//! its fixed lines, lets it act by itself and rings the user's alarms.
//!
//! Proactive things (greetings, break hints, strolls) stay silent while a
//! fullscreen application is active, a conversation is going on or the user is
//! typing. In the quiet hours it sleeps and starts nothing by itself. Alarms are
//! the user's own wish and always ring.

mod drag;
mod mischief;
pub(crate) mod sight;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use jiff::civil::Date;
use nudgeling_brain::companion::alarms::{Alarm, Phase};
use nudgeling_brain::companion::bond::Gifts;
use nudgeling_brain::companion::friends::cards::{CardMoment, must_call};
use nudgeling_brain::companion::friends::door::AtDoor;
use nudgeling_brain::companion::friends::words::Say;
use nudgeling_brain::companion::hello::{News, Wants};
use nudgeling_brain::companion::lines::Topic;
use nudgeling_brain::companion::needs::{IdleAction, Lounge, Temperament};
use nudgeling_brain::companion::nook;
use nudgeling_brain::companion::parts;
use nudgeling_brain::companion::pastimes::Pastime;
use nudgeling_brain::companion::progress::{First, Skill};
use nudgeling_brain::companion::recurrence::Habit;
use nudgeling_brain::companion::rests::Rests;
use nudgeling_brain::companion::{
    Companion, CompanionState, Now, Opinion, Reaction, Slumber, book, lines,
};
use nudgeling_brain::initiative::{AWAY, Gate, Initiative, Situation, is_quiet};
use nudgeling_brain::memory::{MemoryStore, SongRemark};
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine, Stimulus};
use nudgeling_desktop::{
    DesktopAdapter, DesktopIcon, Picture, Playing, WindowInfo, graphics_memory,
};
use nudgeling_protocol::{
    ActionOutcome, Activity, AlarmItem, BallState, BoardMoment, BoardResult, CardGame, CardPlayer,
    CarryState, CatchItem, CloseThing, DaemonToStage, Descent, DiaryPage, Expression, Find,
    FirstItem, Food, Gesture, Greeting, HandstandState, HideState, HorizontalDirection, Keepsake,
    Language, Locomotion, LookTarget, MoodLabel, NookNeed, NookPiece, OneLeg, PromptLanguage,
    ScreenPoint, ScreenRect, Shown, SkillItem, TaskItem, Together, TouchKind, TouchZone,
    UiLanguage, WindowId,
};
use nudgeling_voice::beat::BeatListener;
use tokio::sync::{Notify, oneshot, watch};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

pub(crate) use self::mischief::Knock;
use crate::actions::{ActionRunner, InteractionKind, WindowAction};
use crate::around::{Computer, Music, Step, TypesAlong};
use crate::body::Body;
use crate::card_table::{self, Cards};
use crate::card_talk;
use crate::console::Attention;
use crate::conversation::{Conversation, GuestVoice};
use crate::discretion::{self, Discretion};
use crate::everyday::Everyday;
use crate::eyes::{Eyes, View};
use crate::flashing::Flashing;
use crate::foley::Foley;
use crate::ipc::StageHub;
use crate::near::{self, Near};
use crate::noises::Noise;
use crate::notes::Notes;
use crate::pastimes::Pastimes;
use crate::perch::{Onto, PerchError, Percher};
use crate::photos::{self, Photos};
use crate::playtime::is_short;
use crate::recess::Recess;
use crate::recollection;
use crate::reflexes::{Games, Reflexes};
use crate::senses::{self, Keep, Scene, Typing, Usage, Watcher, title_to_keep};
use crate::settings::{Settings, SharedSettings};
use crate::songs;
use crate::weather::{Stir, Weather};

/// Shared handle to the companion's state.
pub type SharedCompanion = Arc<Mutex<Companion>>;

/// Two remarks about moves on the board are so far apart.
const BOARD_REMARK_EVERY: Duration = Duration::from_secs(7);
/// How often it finds words of its own for a special moment with the cards.
const OWN_WORDS: f32 = 0.6;
/// Key of the stored state in the memory's fact table.
const STATE_KEY: &str = "companion_state";
const TICK: Duration = Duration::from_secs(1);
/// Input at most this long ago counts as "the user is active".
const ACTIVE_WITHIN: Duration = Duration::from_secs(3);
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// Wait after a failed save or an alarm nobody could hear.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// How long an alarm waits for a running conversation before it is only shown.
const ALARM_PATIENCE: Duration = Duration::from_secs(30);
const ALARM_BUBBLE_MS: u32 = 20_000;
/// Red cheeks for a while; the stage lets them fade.
pub const BLUSH: DaemonToStage = DaemonToStage::SetExpression {
    expression: Expression::Blush,
    weight: 1.0,
    fade_ms: 300,
};
/// Longest wait for the voice to load before things are only shown.
const VOICE_PATIENCE: Duration = Duration::from_secs(120);
const STROLL_SPEED_PX: f32 = 160.0;
/// Longest wait for a hidden figure to be back.
/// A greeting waits this long for the weather ...
const LOOKS_OUT_FOR: Duration = Duration::from_secs(6);
/// ... and for a sentence of the language model about the days before.
const THINKS_BACK_FOR: Duration = Duration::from_secs(10);
const COMES_WITHIN: Duration = Duration::from_secs(15);

/// Running number of the day, for the windows in use.
#[must_use]
pub fn today() -> i64 {
    nudgeling_brain::dates::number_of(ZonedDateTime::now().date())
}

/// Locks the companion; a poisoned lock is still usable.
pub fn lock(companion: &SharedCompanion) -> MutexGuard<'_, Companion> {
    companion.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Loads the stored state; a missing or unreadable one starts afresh.
#[must_use]
pub fn load_companion(
    memory: Option<&dyn MemoryStore>,
    temperament: Temperament,
    seed: u64,
) -> SharedCompanion {
    let stored = memory.and_then(|m| match m.get_fact(STATE_KEY) {
        Ok(json) => json,
        Err(err) => {
            tracing::warn!(%err, "cannot load the companion state");
            None
        }
    });
    let state = stored
        .and_then(|json| match serde_json::from_str(&json) {
            Ok(state) => Some(state),
            Err(err) => {
                tracing::warn!(%err, "unreadable companion state, starting afresh");
                None
            }
        })
        .unwrap_or_default();
    Arc::new(Mutex::new(Companion::new(
        state,
        temperament,
        seed,
        Now::at(&ZonedDateTime::now()),
    )))
}

/// It says something about a game after this time, and then again after one to
/// two times the other.
const FIRST_COMMENT: Duration = Duration::from_secs(90);
const COMMENTS_EVERY: Duration = Duration::from_secs(4 * 60);

/// With full access it looks over the user's shoulder after this time, and
/// then again after one to two times the other.
const FIRST_LOOK: Duration = Duration::from_secs(2 * 60);
const LOOKS_EVERY: Duration = Duration::from_secs(8 * 60);
/// Whoever did nothing for so long is not busy with anything.
const BUSY: Duration = Duration::from_secs(60);

/// What it looks at by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Glance {
    Window(WindowId),
    Screen,
}

/// The window in use or, about as often, the whole screen. Private browser
/// windows and password managers it leaves alone even with full access: what
/// it sees by itself it says aloud.
fn what_to_see(windows: &[WindowInfo], roll: f32) -> Option<Glance> {
    let is_private = |w: &WindowInfo| senses::is_private(&w.title, &w.app_id);
    let front = windows.iter().find(|w| w.is_foreground);
    if front.is_some_and(is_private) {
        return None;
    }
    let screen = (!windows.iter().any(is_private)).then_some(Glance::Screen);
    let window = front.map(|w| Glance::Window(w.id));
    if roll < 0.5 {
        screen.or(window)
    } else {
        window.or(screen)
    }
}

/// A picture of what it chose. Nothing if another window came to the front
/// meanwhile, or a private one onto the screen: it may be in the picture.
fn glimpse(
    windows: impl Fn() -> nudgeling_desktop::Result<Vec<WindowInfo>>,
    capture: impl FnOnce(Glance) -> nudgeling_desktop::Result<Picture>,
    roll: f32,
) -> nudgeling_desktop::Result<Option<(Glance, Picture)>> {
    let Some(glance) = what_to_see(&windows()?, roll) else {
        return Ok(None);
    };
    let picture = capture(glance)?;
    let is_same = what_to_see(&windows()?, roll) == Some(glance);
    Ok(is_same.then_some((glance, picture)))
}

fn question_about_work(language: PromptLanguage, glance: Glance, said: &[String]) -> String {
    let shown = match glance {
        Glance::Window(_) => language.pick(
            "Das Bild zeigt das Fenster, das der Nutzer gerade benutzt. ",
            "The picture shows the window the user is using right now. ",
        ),
        Glance::Screen => language.pick(
            "Das Bild zeigt den ganzen Bildschirm; die kleine Figur darauf bist du selbst, erwähne \
             sie nicht. ",
            "The picture shows the whole screen; the small figure on it is you, do not mention it. ",
        ),
    };
    shown.to_owned() + &question_about_game(language, said)
}

/// Keeps the last few things it said.
fn note_said(said: &mut Vec<String>, line: &str) {
    said.push(line.to_owned());
    if said.len() > 3 {
        said.remove(0);
    }
}

fn question_about_game(language: PromptLanguage, said: &[String]) -> String {
    let mut question = language
        .pick("Was sagst du dazu?", "What do you say to that?")
        .to_owned();
    if !said.is_empty() {
        question.push_str(language.pick(
            " Das hast du schon gesagt, sag etwas anderes: ",
            " You said this already, say something else: ",
        ));
        question.push_str(&said.join(" | "));
    }
    question
}

/// What the model said about a game, if it is worth saying.
fn comment(answer: &str) -> Option<String> {
    /// More is not a remark any more.
    const MAX_CHARS: usize = 200;
    let line = answer.trim().trim_matches(['"', '„', '“', '”']).trim();
    let bare = line.trim_end_matches(['.', '!', '…']);
    let small = bare.to_lowercase();
    // Told to say so in German or English, it translates it now and then.
    let is_nothing = [
        "nichts",
        "nothing",
        "rien",
        "nada",
        "niente",
        "ничего",
        "没有",
        "什么都没有",
        "何もない",
        "なし",
        "없음",
        "아무것도 없어",
    ]
    .iter()
    .filter_map(|word| small.strip_prefix(word))
    // "Nichts, nur ein leerer Desktop", but not "Nichts geht über Tee".
    .any(|rest| rest.is_empty() || rest.starts_with([',', '.', ':', ';', '。', '、', '，']))
        || ["NICHTS", "NOTHING"]
            .iter()
            .any(|word| line.starts_with(word));
    let is_remark = !is_nothing && line.chars().filter(|c| c.is_alphabetic()).count() > 3;
    (is_remark && line.chars().count() <= MAX_CHARS).then(|| line.to_owned())
}

/// Nearly black all over.
fn is_dark(rgb: &[u8]) -> bool {
    !rgb.iter().step_by(97).any(|&value| value > 24)
}

/// From where it can watch a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Here,
    /// On another monitor, at this point.
    Over(ScreenPoint),
    /// The game has the only monitor.
    Nowhere,
}

/// The monitor next to `game`, near the side where the game is. `at`: where it
/// stands.
fn place_to_watch(screens: &[ScreenRect], game: ScreenRect, at: ScreenPoint) -> Place {
    const FROM_THE_EDGE_PX: i32 = 420;
    // Its feet are on the lower edge or just above the taskbar.
    let is_on =
        |s: &ScreenRect| (s.x..s.right()).contains(&at.x) && (s.y + 1..=s.bottom()).contains(&at.y);
    let middle = |s: &ScreenRect| s.x + s.width / 2;
    let others = || screens.iter().filter(|s| **s != game);
    if others().any(is_on) {
        return Place::Here;
    }
    let Some(next) = others().min_by_key(|s| (middle(s) - middle(&game)).abs()) else {
        return Place::Nowhere;
    };
    let inset = FROM_THE_EDGE_PX.min(next.width / 3);
    let x = if middle(next) < middle(&game) {
        next.right() - inset
    } else {
        next.x + inset
    };
    Place::Over(ScreenPoint::new(x, next.bottom()))
}

/// How much it is evening, `0.0..=1.0` in steps nobody sees. Who has set the
/// desktop to dark gets softer light all day.
fn evening(time: &ZonedDateTime, is_dark: bool) -> f32 {
    const DARK_DESKTOP: f32 = 0.6;
    const STEPS: f32 = 20.0;
    let hour = f32::from(time.hour()) + f32::from(time.minute()) / 60.0;
    let morning = 1.0 - ((hour - 6.5) / 2.0).clamp(0.0, 1.0);
    let night = ((hour - 18.0) / 2.5).clamp(0.0, 1.0);
    let most = morning
        .max(night)
        .max(if is_dark { DARK_DESKTOP } else { 0.0 });
    (most * STEPS).round() / STEPS
}

/// How often it takes a ladder to get onto a window, where there is room.
pub(crate) const TAKES_LADDER: f32 = 0.5;

/// Where an avatar stands and how large it is, desktop pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stand {
    pub at: ScreenPoint,
    pub height: i32,
}

impl Stand {
    /// About where its eyes are.
    pub(crate) const fn head(self) -> ScreenPoint {
        ScreenPoint::new(self.at.x, self.at.y - self.height * 9 / 10)
    }
}

/// Where the avatar is, as last reported by the stage.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct StageView {
    overlay: Option<ScreenRect>,
    /// The monitor it stays on, if it has to.
    home: Option<ScreenRect>,
    stand: Option<Stand>,
    busy: bool,
    /// It is only busy because its menu is open.
    in_menu: bool,
    /// It stands face to face with the user.
    pub(crate) close: bool,
    /// There it does nothing but stand.
    at_ease: bool,
    /// It holds one leg up.
    pub(crate) one_leg: bool,
    /// What it says about its acrobatics.
    pub(crate) stunt: Option<Stunt>,
}

/// A remark on what it is just doing with its body.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stunt {
    topic: Topic,
    /// Not before this, and not later than that.
    from: Instant,
    until: Instant,
}

impl Stunt {
    /// What there is to say about a gesture that begins now.
    pub(crate) fn of(gesture: Gesture) -> Option<Self> {
        // The stage tells how a handstand goes.
        let (topic, from, until) = match gesture {
            Gesture::Backflip | Gesture::Frontflip => (Topic::StuntDone, 2.0, 8.0),
            Gesture::Cartwheel => (Topic::StuntDone, 4.0, 10.0),
            Gesture::Pirouette => (Topic::SpunAround, 3.8, 10.0),
            _ => return None,
        };
        Some(Self::within(topic, from, until))
    }

    /// `from` and `until`: seconds from now.
    fn within(topic: Topic, from: f32, until: f32) -> Self {
        let now = Instant::now();
        Self {
            topic,
            from: now + Duration::from_secs_f32(from),
            until: now + Duration::from_secs_f32(until),
        }
    }
}

impl StageView {
    #[cfg(test)]
    pub(crate) const fn at(overlay: ScreenRect, x: i32, busy: bool) -> Self {
        Self {
            overlay: Some(overlay),
            home: None,
            stand: Some(Stand {
                at: ScreenPoint::new(x, overlay.y + overlay.height),
                height: 300,
            }),
            busy,
            in_menu: false,
            close: false,
            at_ease: false,
            one_leg: false,
            stunt: None,
        }
    }

    /// It does something that must not be cut short. An open menu is nothing
    /// like that: the user types there what it is to do.
    pub(crate) const fn is_busy(&self) -> bool {
        self.busy && !self.in_menu
    }

    /// The same with its menu open.
    #[cfg(test)]
    pub(crate) const fn with_menu(mut self) -> Self {
        self.busy = true;
        self.in_menu = true;
        self
    }

    /// Where it stands, desktop pixels.
    pub(crate) fn x(&self) -> Option<i32> {
        self.stand.map(|stand| stand.at.x)
    }

    /// Where it stands and how tall it is.
    pub(crate) const fn stand(&self) -> Option<Stand> {
        self.stand
    }

    /// Where it may go: the whole desktop or its monitor.
    fn ground(&self) -> Option<ScreenRect> {
        self.home.or(self.overlay)
    }

    /// Where it may go and where it stands there.
    pub(crate) fn place(&self) -> Option<(ScreenRect, i32)> {
        Some((self.ground()?, self.x()?))
    }

    /// Position on the floor, 0 left .. 1 right.
    #[allow(clippy::cast_precision_loss)]
    fn spot(&self) -> Option<f32> {
        let rect = self.ground().filter(|r| r.width > 0)?;
        let share = (self.x()? - rect.x) as f32 / rect.width as f32;
        Some(share.clamp(0.0, 1.0))
    }

    /// Screen point for a position on the floor. The stage puts walks onto
    /// its floor line itself, so the height is only a hint.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn point(&self, share: f32) -> Option<ScreenPoint> {
        let rect = self.ground()?;
        Some(ScreenPoint::new(
            rect.x + (share * rect.width as f32) as i32,
            rect.y + rect.height,
        ))
    }
}

/// State of ringing alarms.
#[derive(Debug)]
struct Bell {
    /// Not before this.
    next: Instant,
    /// Taken from the list, but the user was not told yet.
    ringing: Option<Alarm>,
}

impl Bell {
    fn new() -> Self {
        Self {
            next: Instant::now(),
            ringing: None,
        }
    }
}

/// The pieces for its own place, with what they are made of.
fn nook_page(state: &CompanionState, is_settled: bool, language: UiLanguage) -> DaemonToStage {
    let words = lines::of(language.spoken());
    let owned = nook::owned(state);
    let need = |(find, count): &(Find, u32)| {
        let has = state.finds.count(*find);
        let index = Find::ALL.iter().position(|f| f == find);
        let name = index.and_then(|index| words.finds.get(index));
        NookNeed {
            // What it never found stays a secret.
            name: name.filter(|_| has > 0).cloned().unwrap_or_default(),
            count: *count,
            has: has.min(*count),
        }
    };
    DaemonToStage::Nook {
        pieces: (Keepsake::ALL.into_iter().zip(&words.pieces))
            .map(|(what, name)| NookPiece {
                what,
                name: name.clone(),
                is_there: owned.contains(&what),
                needs: nook::needs(what).iter().map(need).collect(),
            })
            .collect(),
        is_settled,
    }
}

/// What it learned, caught and saw for the first time.
fn album(
    state: &CompanionState,
    photos: Option<&Photos>,
    today: Date,
    language: UiLanguage,
) -> DaemonToStage {
    let words = lines::of(language.spoken());
    let names = &words.catches;
    // What it does not have yet stays a secret.
    let item = |name: &String, count: u32| CatchItem {
        name: if count > 0 {
            name.clone()
        } else {
            String::new()
        },
        count,
    };
    DaemonToStage::Album {
        skills: Skill::ALL
            .into_iter()
            .map(|skill| SkillItem {
                name: skill.name(language).to_owned(),
                level: u8::try_from(state.skills.level(skill)).unwrap_or(u8::MAX),
                progress: state.skills.progress(skill),
            })
            .collect(),
        catches: names
            .iter()
            .enumerate()
            .map(|(kind, name)| item(name, state.catches.count(kind)))
            .collect(),
        finds: Find::ALL
            .into_iter()
            .zip(&words.finds)
            .map(|(find, name)| item(name, state.finds.count(find)))
            .collect(),
        firsts: First::ALL
            .into_iter()
            .map(|first| FirstItem {
                title: first.title(language).to_owned(),
                day: state.album.day(first).map(|day| {
                    day.strftime(language.pick("%d.%m.%Y", "%Y-%m-%d", "%Y年%-m月%-d日"))
                        .to_string()
                }),
                photo: None,
            })
            .collect(),
        pages: book::entries(state, today, language)
            .into_iter()
            .map(|entry| DiaryPage {
                photos: photos.map_or_else(Vec::new, |photos| {
                    let most = if entry.looks_back { 4 } else { 2 };
                    photos.between(entry.days, &state.album, most, language)
                }),
                id: entry.id,
                day: entry.title,
                text: entry.text,
                looks_back: entry.looks_back,
                doodles: entry.doodles,
            })
            .collect(),
    }
}

/// How long a line stays readable.
pub(crate) fn bubble_ms(text: &str) -> u32 {
    let chars = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    chars.saturating_mul(70).clamp(2500, 12_000)
}

/// How far it pushes a window for attention.
const NUDGE_PX: i32 = 60;
/// Pixels per row and rows of an icon's picture.
const ICON_SIDE: u16 = 64;
/// How much room it makes for itself.
const SQUEEZE_PX: i32 = 260;
const PEEK_FOR: Duration = Duration::from_secs(20);
/// It says something about it, but not every time.
const PEEKS_SILENTLY_FOR: Duration = Duration::from_secs(10 * 60);
/// How often it looks over a window instead of sitting down on it.
const LOOKS_OVER: f32 = 0.3;
/// How often it looks at new windows at most.
const NOTICES_EVERY: Duration = Duration::from_secs(60);
/// How far beside the pointer it comes.
const CLOSE_PX: i32 = 170;

/// The topmost window it may push unasked: not the one in use, not
/// maximized, not a tiny one, on the overlay and not hidden behind another.
fn nudge_target(windows: &[WindowInfo], overlay: ScreenRect) -> Option<&WindowInfo> {
    let covers = |above: &ScreenRect, r: &ScreenRect| {
        above.x <= r.x
            && above.y <= r.y
            && above.right() >= r.right()
            && above.bottom() >= r.bottom()
    };
    windows.iter().enumerate().find_map(|(i, w)| {
        let r = &w.rect;
        let fits = !w.is_foreground
            && !w.is_maximized
            && r.width >= 200
            && r.height >= 120
            && covers(&overlay, r)
            && !windows[..i].iter().any(|above| covers(&above.rect, r));
        fits.then_some(w)
    })
}

fn middle(r: &ScreenRect) -> ScreenPoint {
    ScreenPoint::new(r.x + r.width / 2, r.y + r.height / 2)
}

/// One of the icons no window covers, except the recycle bin.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn pick_icon<'a>(
    icons: &'a [DesktopIcon],
    windows: &[WindowInfo],
    roll: f32,
) -> Option<&'a DesktopIcon> {
    let is_free = |icon: &&DesktopIcon| {
        let at = middle(&icon.rect);
        let covers =
            |r: &ScreenRect| (r.x..r.right()).contains(&at.x) && (r.y..r.bottom()).contains(&at.y);
        !icon.is_recycle_bin && !windows.iter().any(|w| covers(&w.rect))
    };
    let free: Vec<&DesktopIcon> = icons.iter().filter(is_free).collect();
    let index = (roll.clamp(0.0, 1.0) * free.len() as f32) as usize;
    free.get(index.min(free.len().checked_sub(1)?)).copied()
}

/// From then on (minute of the day) nobody needs an umbrella for the day.
const EVENING: u16 = 18 * 60;
/// How often it shows how the weather feels, and how long its face does.
const FEELS_EVERY_MS: i64 = 45 * 60_000;
const FEELS_MS: u32 = 3500;

/// Handles needed to live. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Life {
    desktop: Arc<dyn DesktopAdapter>,
    hub: StageHub,
    mood: Arc<Mutex<DefaultMoodEngine>>,
    memory: Option<Arc<dyn MemoryStore>>,
    conversation: Arc<OnceLock<Arc<Conversation>>>,
    companion: SharedCompanion,
    percher: Percher,
    stage: Arc<Mutex<StageView>>,
    /// Counts faces, so an old timer does not wipe a newer face.
    faces: Arc<AtomicU64>,
    /// Counts the glances: only the last one ends with a look at the pointer.
    glances: Arc<AtomicU64>,
    /// Bubbles, letters and signs take turns.
    notes: Arc<Notes>,
    /// The voice is still loading; greetings and alarms wait until then.
    voice_wait: Arc<Mutex<Option<Instant>>>,
    /// What it finds out for the greeting that is due.
    news: Arc<Mutex<Option<oneshot::Receiver<News>>>>,
    initiative: Arc<Mutex<Initiative>>,
    nudges: Option<(Arc<ActionRunner>, SharedSettings)>,
    notices: Arc<Mutex<Notices>>,
    pastimes: Pastimes,
    games: Arc<Mutex<Games>>,
    senses: Arc<Mutex<Senses>>,
    weather: Weather,
    everyday: Everyday,
    /// The user took it somewhere: where it stands then is its monitor.
    carried: Arc<Mutex<Option<Instant>>>,
    /// Open while music plays.
    ears: Arc<Mutex<Option<BeatListener>>>,
    /// Small sounds of what it does.
    foley: Foley,
    /// With them it sees the game it watches.
    eyes: Arc<OnceLock<Eyes>>,
    /// A friend is there: it stays and starts nothing by itself.
    has_visitor: Arc<AtomicBool>,
    /// What the menu shows of its inner life and its alarms.
    shown: Arc<Mutex<[Option<DaemonToStage>; 11]>>,
    /// The pictures in its album.
    photos: Arc<OnceLock<Photos>>,
    /// What the stage knows of its keepsakes.
    keepsakes: Arc<Mutex<Option<DaemonToStage>>>,
    /// The user put it away: no stage, and it keeps quiet until an alarm.
    hidden: Arc<watch::Sender<bool>>,
    wants_front: Arc<Notify>,
    /// It is on a device of the user, which shows what the stage is told.
    on_device: Arc<AtomicBool>,
    /// It runs after the pointer to shove it, as a prank.
    swats: Arc<Mutex<bool>>,
    /// When it last said something about a move on the board.
    board_remark: Arc<Mutex<Option<Instant>>>,
    /// It still has to say that the firefly is too high.
    reaches: Arc<AtomicBool>,
    /// Counts the lines of games it reads aloud; only the latest one counts.
    reading: Arc<AtomicU64>,
    /// The icons it moved.
    untidy: Arc<Mutex<mischief::Untidy>>,
    /// It has an eye on a window the user drags.
    watches_drag: Arc<AtomicBool>,
    /// The break it takes with the user.
    recess: Recess,
    near: Arc<Mutex<Near>>,
}

/// What it notices of the user's work.
#[derive(Debug, Default)]
struct Senses {
    watcher: Watcher,
    typing: Typing,
    usage: Usage,
    /// Whether key presses are counted; `None` until it was asked for.
    counts_keys: Option<bool>,
    flashing: Flashing,
    music: Music,
    computer: Computer,
    types_along: TypesAlong,
    /// The game of the user and the monitor it fills.
    game: Option<(WindowId, ScreenRect)>,
    /// When it looks closer at the game and says something.
    next_comment: Option<Instant>,
    /// What it said about the game last.
    comments: Vec<String>,
    /// When it looks over the user's shoulder again.
    next_look: Option<Instant>,
    /// What it said about their work last.
    said_of_work: Vec<String>,
    /// It walked away from this game; it does so only once.
    made_way: bool,
    /// It does something else, so it does not watch before this.
    next_watch: Option<Instant>,
    /// It is on its way back to its monitor; not again before this.
    next_way_home: Option<Instant>,
    sight: sight::Sight,
    /// The weather it wants to mention, on that day.
    sky: Option<(Date, Stir)>,
    /// When it shows again how the weather feels (ms).
    feels_at: Option<i64>,
    /// It said so already; not again before this.
    next_song: Option<Instant>,
    /// How often songs are played, if the user agreed.
    song_usage: Usage,
    plays: songs::Plays,
    /// What it wants to say about the song that plays, and not before this.
    often: Option<(SongRemark, String)>,
    next_often: Option<Instant>,
    /// What plays, and when to ask again.
    playing: Option<(Instant, Option<Playing>)>,
}

/// What it noticed on the desktop.
#[derive(Debug, Default)]
struct Notices {
    /// Windows that were there before; `None` until it looked once.
    windows: Option<HashSet<WindowId>>,
    /// Not again before this.
    next: Option<Instant>,
    /// It said something about peeking already.
    greeted: bool,
    /// Until then it says nothing about it.
    next_greeting: Option<Instant>,
}

impl Life {
    /// Creates the runner; `conversation` may be filled later.
    #[must_use]
    pub fn new(
        desktop: Arc<dyn DesktopAdapter>,
        hub: StageHub,
        mood: Arc<Mutex<DefaultMoodEngine>>,
        memory: Option<Arc<dyn MemoryStore>>,
        conversation: Arc<OnceLock<Arc<Conversation>>>,
        companion: SharedCompanion,
    ) -> Self {
        let percher = Percher::new(Arc::clone(&desktop), hub.clone());
        Self {
            pastimes: Pastimes::new(hub.clone(), Arc::clone(&companion), percher.clone()),
            games: Arc::default(),
            senses: Arc::default(),
            weather: Weather::default(),
            everyday: Everyday::load(SharedSettings::default(), Arc::clone(&companion), None),
            carried: Arc::default(),
            ears: Arc::default(),
            foley: Foley::default(),
            eyes: Arc::default(),
            has_visitor: Arc::default(),
            shown: Arc::default(),
            photos: Arc::default(),
            keepsakes: Arc::default(),
            hidden: Arc::default(),
            wants_front: Arc::default(),
            on_device: Arc::default(),
            percher,
            desktop,
            hub,
            mood,
            memory,
            conversation,
            companion,
            stage: Arc::default(),
            faces: Arc::default(),
            glances: Arc::default(),
            notes: Arc::default(),
            voice_wait: Arc::default(),
            news: Arc::default(),
            initiative: Arc::new(Mutex::new(Initiative::new(
                Now::at(&ZonedDateTime::now()).ms,
            ))),
            nudges: None,
            notices: Arc::default(),
            swats: Arc::default(),
            board_remark: Arc::default(),
            reaches: Arc::default(),
            reading: Arc::default(),
            untidy: Arc::default(),
            watches_drag: Arc::default(),
            recess: Recess::default(),
            near: Arc::default(),
        }
    }

    /// Lets it push windows by itself, as far as `settings` allow.
    #[must_use]
    pub fn with_nudges(mut self, runner: Arc<ActionRunner>, settings: SharedSettings) -> Self {
        self.nudges = Some((runner, settings));
        self
    }

    /// It mentions this weather by itself.
    #[must_use]
    pub fn with_weather(mut self, weather: Weather) -> Self {
        self.weather = weather;
        self
    }

    /// The user's day, and what holds it back.
    #[must_use]
    pub fn with_everyday(mut self, everyday: Everyday) -> Self {
        self.everyday = everyday;
        self
    }

    /// Keeps it on its monitor as long as it has to, and brings it back there.
    fn keeps_home(&self, held: Discretion) {
        /// By then the stage told where it is.
        const SETTLES: Duration = Duration::from_secs(2);
        let stage = *self.lock_stage();
        let is_put = {
            let mut carried = self.lock_carried();
            match *carried {
                Some(since) if stage.busy || since.elapsed() < SETTLES => return,
                Some(_) => carried.take().is_some(),
                None => false,
            }
        };
        if held.may_change_monitor() {
            self.set_home(None);
            return;
        }
        let settings = self.settings();
        let chosen = if settings.stays_on_monitor {
            settings.home
        } else {
            stage.home
        };
        let at = stage.stand.map(|stand| stand.at);
        let screens = self.percher.all_screens();
        let Some(home) = discretion::home(chosen.filter(|_| !is_put), &screens, at) else {
            return;
        };
        if settings.stays_on_monitor
            && settings.home != Some(home)
            && let Some((_, settings)) = &self.nudges
        {
            // The program stores it.
            settings.change(|s| s.home = Some(home));
        }
        self.set_home(Some(home));
        if let Some(at) = at
            && discretion::monitor_at(&screens, at) != Some(home)
        {
            self.goes_home(home, at, stage);
        }
    }

    /// The user sends it to another monitor: if it has to stay on one, it is
    /// that from now on.
    pub(crate) fn moves_home(&self, to: ScreenRect) {
        const WALKS: Duration = Duration::from_secs(20);
        if self.everyday.discretion().may_change_monitor() {
            return;
        }
        if self.settings().stays_on_monitor
            && let Some((_, settings)) = &self.nudges
        {
            settings.change(|s| s.home = Some(to));
        }
        self.set_home(Some(to));
        // It is on its way already.
        self.lock_senses().next_way_home = Some(Instant::now() + WALKS);
    }

    fn set_home(&self, home: Option<ScreenRect>) {
        self.lock_stage().home = home;
        self.percher.stays_on(home);
    }

    /// It got onto another monitor, as at the start: walks back.
    fn goes_home(&self, home: ScreenRect, at: ScreenPoint, stage: StageView) {
        const AGAIN_AFTER: Duration = Duration::from_secs(20);
        const FROM_THE_EDGE_PX: i32 = 240;
        let has_time = !stage.busy
            && !stage.one_leg
            && !self.is_talking()
            && !self.percher.is_sitting()
            && self.pastimes.doing().is_none();
        {
            let mut senses = self.lock_senses();
            let now = Instant::now();
            if !has_time || senses.next_way_home.is_some_and(|next| now < next) {
                return;
            }
            senses.next_way_home = Some(now + AGAIN_AFTER);
        }
        let inset = FROM_THE_EDGE_PX.min(home.width / 3);
        let x = at.x.clamp(home.x + inset, home.right() - inset);
        tracing::debug!("goes back to its monitor");
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(x, home.bottom()),
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX,
        });
    }

    fn lock_carried(&self) -> MutexGuard<'_, Option<Instant>> {
        self.carried.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the user put it away; send `true` to do so.
    #[must_use]
    pub const fn hidden(&self) -> &Arc<watch::Sender<bool>> {
        &self.hidden
    }

    /// Tells when it has something so important that it must not stay behind the
    /// windows, as an alarm.
    #[must_use]
    pub const fn wants_front(&self) -> &Arc<Notify> {
        &self.wants_front
    }

    fn is_hidden(&self) -> bool {
        *self.hidden.borrow()
    }

    /// It is about to be put away: ends what it does and gives windows back.
    pub(crate) fn drops_everything(&self) {
        self.pastimes.stop();
        self.percher.leave();
        if let Some((runner, _)) = &self.nudges {
            runner.give_back(true);
        }
    }

    /// Whether it is on a device that is connected right now: then it tells
    /// there what it has to tell. See [`crate::devices`].
    pub(crate) fn is_on_device(&self, is_there: bool) {
        self.on_device.store(is_there, Ordering::Relaxed);
    }

    /// Comes back if it was put away, and waits until it is there.
    async fn come_out(&self) {
        if self.on_device.load(Ordering::Relaxed) {
            return;
        }
        self.wants_front.notify_one();
        if !self.is_hidden() {
            return;
        }
        tracing::info!("comes back by itself");
        self.hidden.send_replace(false);
        let deadline = Instant::now() + COMES_WITHIN;
        while self.hub.connected_stages() == 0 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // It still has to load its figure.
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    pub(crate) fn settings(&self) -> Settings {
        self.nudges
            .as_ref()
            .map_or_else(Settings::default, |(_, settings)| settings.get())
    }

    fn lock_initiative(&self) -> MutexGuard<'_, Initiative> {
        self.initiative
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether it may push a window unasked right now.
    ///
    /// # Errors
    /// What holds it back.
    pub fn may_nudge(&self) -> Result<(), Gate> {
        self.check_gates(Now::at(&ZonedDateTime::now()))
    }

    fn check_gates(&self, now: Now) -> Result<(), Gate> {
        let settings = self.settings();
        let stage_busy = {
            let stage = self.lock_stage();
            stage.busy || stage.one_leg
        };
        let drive = self.lock_mood().initiative_drive();
        let situation = Situation {
            now_ms: now.ms,
            minute: now.minute,
            allowed: settings.nudges_windows,
            quiet: (settings.quiet_hours.from, settings.quiet_hours.to),
            // Unknown counts as fullscreen.
            fullscreen: self.desktop.is_fullscreen_active().unwrap_or(true),
            busy: self.is_talking() || stage_busy || self.percher.is_sitting(),
            idle: self.desktop.idle_time().ok(),
            drive,
        };
        self.lock_initiative().check(&situation)
    }

    /// Seeks attention if every gate is open: pushes a window, makes it narrower
    /// for a while or peeks over it. `true` if it starts.
    fn seek_attention(&self, now: Now) -> bool {
        if self.nudges.is_none() || self.check_gates(now).is_err() {
            return false;
        }
        let (what, place) = {
            let mut companion = lock(&self.companion);
            (companion.roll(), companion.roll())
        };
        if what < 0.35 && self.percher.peek(place, PEEK_FOR).is_ok() {
            self.lock_initiative().acted(now.ms);
            return true;
        }
        (what > 0.7 && self.squeeze_a_window(now)) || self.nudge_a_window(now)
    }

    /// Seeks attention whatever holds it back, for debugging; as it likes, or
    /// `how`. `true` if it starts.
    pub fn seek_attention_now(&self, how: Option<Attention>) -> bool {
        let now = Now::at(&ZonedDateTime::now());
        match how {
            Some(Attention::Push) => self.push_a_window(now),
            Some(Attention::Squeeze) => self.squeeze_a_window(now),
            Some(Attention::Peek) => self.percher.peek(0.5, PEEK_FOR).is_ok(),
            None => {
                self.squeeze_a_window(now)
                    || self.push_a_window(now)
                    || self.percher.peek(0.5, PEEK_FOR).is_ok()
            }
        }
    }

    /// Makes room for itself: the nearer edge of a window gives way.
    fn squeeze_a_window(&self, now: Now) -> bool {
        let Some((runner, _)) = &self.nudges else {
            return false;
        };
        let stage = *self.lock_stage();
        let (Some(overlay), Some(x)) = (stage.ground(), stage.x()) else {
            return false;
        };
        if runner.has_room() || !self.desktop.capabilities().resize_windows {
            return false;
        }
        let Ok(windows) = self.desktop.get_visible_windows() else {
            return false;
        };
        let Some(window) = nudge_target(&windows, overlay).filter(|w| w.rect.width >= 700) else {
            return false;
        };
        self.lock_initiative().acted(now.ms);
        tracing::info!(window = %window.id, "makes room for itself");
        let action = WindowAction {
            kind: InteractionKind::Squeeze,
            window: window.id,
            direction: if window.rect.x + window.rect.width / 2 < x {
                HorizontalDirection::Left
            } else {
                HorizontalDirection::Right
            },
            distance_px: SQUEEZE_PX,
            duration: Duration::from_millis(1600),
            effort: 0.6,
        };
        let (life, runner) = (self.clone(), Arc::clone(runner));
        tokio::spawn(async move {
            match runner.execute(action).await {
                Ok(report) if report.outcome == ActionOutcome::Completed => {
                    let reaction = lock(&life.companion).squeezed();
                    life.react(reaction);
                }
                Ok(_) => {}
                Err(err) => tracing::debug!(%err, "no room to be had"),
            }
        });
        true
    }

    /// The user guesses what it acts right now.
    fn acts_charades(&self) -> bool {
        let games = self.games.lock().unwrap_or_else(PoisonError::into_inner);
        games.charades.runs()
    }

    /// Whether it may liven things up unasked. Touches no windows, so it needs
    /// less than [`Self::may_nudge`].
    fn may_be_lively(&self, now: Now) -> bool {
        if self.lock_stage().one_leg {
            return false;
        }
        let settings = self.settings();
        let quiet = (settings.quiet_hours.from, settings.quiet_hours.to);
        settings.lively && !is_quiet(now.minute, quiet)
    }

    /// Looks at `target` for a while, then follows the pointer again.
    pub(crate) fn glance(&self, target: LookTarget, time: Duration) {
        let mine = self.glances.fetch_add(1, Ordering::Relaxed) + 1;
        self.hub.send(DaemonToStage::LookAt { target });
        let hub = self.hub.clone();
        let glances = Arc::clone(&self.glances);
        tokio::spawn(async move {
            tokio::time::sleep(time).await;
            if glances.load(Ordering::Relaxed) == mine {
                hub.send(DaemonToStage::LookAt {
                    target: LookTarget::Cursor,
                });
            }
        });
    }

    fn lock_notices(&self) -> MutexGuard<'_, Notices> {
        self.notices.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Glances at a window that was not there before. Returns roughly what the
    /// user is busy with and the title that tells it, if `reads_titles`.
    fn notice_windows(&self, may_look: bool, reads_titles: bool) -> Option<(Scene, String)> {
        let windows = self.desktop.get_visible_windows().ok()?;
        self.glance_at_new_ones(&windows, may_look);
        let used = windows
            .into_iter()
            .find(|w| reads_titles && w.is_foreground)?;
        Some((Scene::of(&used.title, &used.app_id)?, used.title))
    }

    /// What plays, asked every few seconds at most.
    async fn what_plays(&self) -> Option<Playing> {
        const EVERY: Duration = Duration::from_secs(5);
        /// A player hangs: every question would wait in vain.
        const RESTS: Duration = Duration::from_secs(60);
        if let Some((until, playing)) = &self.lock_senses().playing
            && Instant::now() < *until
        {
            return playing.clone();
        }
        let (playing, wait) = match songs::playing(&self.desktop).await {
            Ok(playing) => (playing, EVERY),
            Err(_) => (None, RESTS),
        };
        self.lock_senses().playing = Some((Instant::now() + wait, playing.clone()));
        playing
    }

    /// A page with videos plays songs as well: then it is music, and the song
    /// may have a name.
    async fn hear_song(&self, seen: Option<(Scene, String)>) -> (Option<Scene>, Option<String>) {
        let Some((scene, title)) = seen else {
            return (None, None);
        };
        if !matches!(scene, Scene::Video | Scene::Music) {
            return (Some(scene), None);
        }
        let playing = self.what_plays().await;
        let has_beat = self.lock_senses().music.has_beat();
        let song = playing
            // Else it is another window that plays.
            .filter(|p| scene == Scene::Music || title.contains(&p.title))
            .filter(|p| songs::is_song(p, has_beat));
        match song {
            Some(song) => (Some(Scene::Music), songs::name(&song)),
            None => (Some(scene), None),
        }
    }

    /// Writes down what window is in use, if the user agreed; deletes all of it
    /// as soon as they do not.
    async fn keep_titles(&self, now: Now, agreed: bool, idle: Option<Duration>) {
        let Some(memory) = self.memory.clone() else {
            return;
        };
        let keep = self.lock_senses().usage.next(now.ms, agreed);
        let done = match keep {
            Keep::Wait => return,
            Keep::Forget => tokio::task::spawn_blocking(move || memory.forget_windows()).await,
            Keep::Note(_) if idle.is_some_and(|idle| idle >= AWAY) => return,
            Keep::Note(ms) => {
                let windows = self.desktop.get_visible_windows().unwrap_or_default();
                let Some((title, app)) = windows
                    .into_iter()
                    .find(|w| w.is_foreground)
                    .and_then(|w| Some((title_to_keep(&w.title, &w.app_id)?, w.app_id)))
                else {
                    return;
                };
                let day = today();
                tokio::task::spawn_blocking(move || memory.note_window(day, &title, &app, ms)).await
            }
        };
        if !matches!(done, Ok(Ok(()))) {
            tracing::warn!(?keep, "window titles not kept or deleted");
            if keep == Keep::Forget {
                self.lock_senses().usage.not_forgotten();
            }
        }
    }

    /// Counts which songs are played, if the user agreed; deletes all of it as
    /// soon as they do not.
    async fn keep_songs(&self, now: Now, agreed: bool) {
        let Some(memory) = self.memory.clone() else {
            return;
        };
        let keep = self.lock_senses().song_usage.next(now.ms, agreed);
        match keep {
            Keep::Wait => {}
            Keep::Forget => {
                {
                    let mut senses = self.lock_senses();
                    senses.plays = songs::Plays::default();
                    senses.often = None;
                }
                let done = tokio::task::spawn_blocking(move || memory.forget_songs()).await;
                if !matches!(done, Ok(Ok(()))) {
                    tracing::warn!("songs not deleted");
                    self.lock_senses().song_usage.not_forgotten();
                }
            }
            Keep::Note(_) => {
                let playing = self.what_plays().await;
                let song = {
                    let mut senses = self.lock_senses();
                    let has_beat = senses.music.has_beat();
                    let song = playing.filter(|p| songs::is_song(p, has_beat));
                    let song = song.as_ref().and_then(songs::name);
                    // It is over: too late to say something.
                    if senses.often.as_ref().map(|(_, name)| name) != song.as_ref() {
                        senses.often = None;
                    }
                    let counts = senses.plays.hears(now.ms, song.as_deref());
                    song.filter(|_| counts)
                };
                let Some(song) = song else { return };
                let (day, name) = (today(), song.clone());
                let noted = tokio::task::spawn_blocking(move || memory.note_song(day, &name)).await;
                let Ok(Ok(heard)) = noted else {
                    tracing::warn!("song not counted");
                    return;
                };
                let remark = songs::remark(&heard, day);
                self.lock_senses().often = remark.map(|remark| (remark, song));
            }
        }
    }

    /// The song that plays comes often: what it says about that, seldom.
    async fn mention_song(&self, may_talk: bool) -> Option<Reaction> {
        /// Not about the next one right away.
        const EVERY: Duration = Duration::from_secs(60 * 60);
        let (remark, song) = {
            let mut senses = self.lock_senses();
            let rests = senses.next_often.is_some_and(|next| Instant::now() < next);
            if !may_talk || rests {
                return None;
            }
            let often = senses.often.take()?;
            senses.next_often = Some(Instant::now() + EVERY);
            often
        };
        if let Some(memory) = self.memory.clone() {
            let (day, name) = (today(), song.clone());
            let noted =
                tokio::task::spawn_blocking(move || memory.song_remarked(day, &name, remark)).await;
            if !matches!(noted, Ok(Ok(()))) {
                tracing::warn!("it may say that about the song again");
            }
        }
        tracing::info!(?remark, "a song comes often");
        let topic = match remark {
            SongRemark::Often => Topic::SongOften,
            SongRemark::Favourite => Topic::SongFavourite,
        };
        Some(lock(&self.companion).remarks_on(topic, &song))
    }

    fn glance_at_new_ones(&self, windows: &[WindowInfo], may_look: bool) {
        let mut notices = self.lock_notices();
        let known = notices
            .windows
            .replace(windows.iter().map(|w| w.id).collect());
        let Some(known) = known else { return };
        let now = Instant::now();
        let Some(new) = windows.iter().find(|w| !known.contains(&w.id)) else {
            return;
        };
        if !may_look || notices.next.is_some_and(|next| now < next) {
            return;
        }
        notices.next = Some(now + NOTICES_EVERY);
        drop(notices);
        let rect = new.rect;
        let point = ScreenPoint::new(rect.x + rect.width / 2, rect.y + rect.height / 3);
        self.glance(LookTarget::Screen { point }, Duration::from_secs(4));
        self.face(Expression::Surprised, 1500);
    }

    /// Walks to where the user works and says hello with its body.
    fn come_closer(&self, stage: StageView) {
        let at = self.desktop.get_cursor_position().ok();
        let (Some(at), Some((overlay, x))) = (at, stage.place()) else {
            self.hub.send(DaemonToStage::PlayGesture {
                gesture: Gesture::Wave,
            });
            return;
        };
        // Beside the pointer, not below it.
        let side = if x < at.x { -CLOSE_PX } else { CLOSE_PX };
        // Not over to another monitor if it stays on this one.
        let beside = (at.x + side).clamp(overlay.x, overlay.right().max(overlay.x));
        let target = ScreenPoint::new(beside, overlay.y + overlay.height);
        let Some(target) = self.goes_in_sight(target, stage) else {
            return;
        };
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target,
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX,
        });
        #[allow(clippy::cast_precision_loss)]
        let way = Duration::from_secs_f32((target.x - x).abs() as f32 / STROLL_SPEED_PX);
        let roll = lock(&self.companion).roll();
        let life = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(way.min(Duration::from_secs(30)) + Duration::from_millis(400)).await;
            let stage = *life.lock_stage();
            // Carried away meanwhile, or called somewhere else.
            if stage.busy
                || life.is_talking()
                || stage.x().is_none_or(|x| (x - target.x).abs() > 60)
            {
                return;
            }
            life.glance(LookTarget::User, Duration::from_secs(5));
            life.hub.send(DaemonToStage::PlayGesture {
                gesture: if roll < 0.4 {
                    Gesture::Wave
                } else if roll < 0.7 {
                    Gesture::Jump
                } else {
                    Gesture::Clap
                },
            });
        });
    }

    /// Fetches a copy of an icon it can see, says what it thinks of it and throws
    /// the copy away or puts it back.
    ///
    /// # Errors
    /// Why it does not.
    pub async fn play_with_icon(&self) -> Result<(), &'static str> {
        let stage = *self.lock_stage();
        let (ground, x) = stage.place().ok_or("no stage")?;
        if stage.busy || self.percher.is_sitting() {
            return Err("busy with something else");
        }
        let desktop = Arc::clone(&self.desktop);
        let roll = lock(&self.companion).roll();
        // The shell may take its time.
        let found = tokio::task::spawn_blocking(move || {
            let windows = desktop.get_visible_windows().ok()?;
            let mut icons = desktop.desktop_icons().ok()?;
            icons.retain(|i| (ground.x..ground.right()).contains(&middle(&i.rect).x));
            let icon = pick_icon(&icons, &windows, roll)?;
            let picture = desktop.icon_picture(icon, ICON_SIDE).ok()??;
            let bin = icons
                .iter()
                .find(|i| i.is_recycle_bin)
                .map(|i| middle(&i.rect));
            Some((icon.clone(), picture, bin))
        });
        let (icon, picture, bin) = found.await.ok().flatten().ok_or("no icon in sight")?;
        let opinion = Opinion::of(&icon.name);
        let at = middle(&icon.rect);
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: at,
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX,
        });
        #[allow(clippy::cast_precision_loss)]
        let way = Duration::from_secs_f32((at.x - x).abs() as f32 / STROLL_SPEED_PX);
        let life = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(way.min(Duration::from_secs(30)) + Duration::from_millis(400)).await;
            if life.lock_stage().busy || life.is_talking() {
                return;
            }
            let throws = opinion == Opinion::Trash && bin.is_some();
            life.hub.send(DaemonToStage::PlayWithIcon {
                side: picture.side,
                pixels: picture.pixels,
                at,
                bin: bin.filter(|_| throws),
            });
            tokio::time::sleep(Duration::from_millis(1600)).await;
            let reaction = lock(&life.companion).judged(opinion, &icon.name);
            life.react(reaction);
            if throws {
                // By then the copy is in the bin.
                tokio::time::sleep(Duration::from_millis(5200)).await;
                if !life.lock_stage().busy && !life.is_talking() {
                    let reaction = lock(&life.companion).threw_away();
                    life.react(reaction);
                }
            }
        });
        Ok(())
    }

    /// Looks in from a corner of the screen with a very large head, sometimes
    /// with a word about it.
    fn peek_from_corner(&self) {
        const TELLS: f32 = 0.5;
        /// By then it looks at the user.
        const LOOKS_IN: Duration = Duration::from_millis(3800);
        tracing::info!("looks in from a corner");
        self.hub.send(DaemonToStage::PeekFromCorner);
        if lock(&self.companion).roll() >= TELLS {
            return;
        }
        let life = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(LOOKS_IN).await;
            // Not if something else came up meanwhile.
            if life.lock_stage().busy && !life.is_talking() {
                let reaction = lock(&life.companion).peeking();
                life.react(reaction);
            }
        });
    }

    /// Looks at the window the user works in.
    fn watch(&self) {
        let windows = self.desktop.get_visible_windows().unwrap_or_default();
        if let Some(window) = windows.iter().find(|w| w.is_foreground) {
            let r = window.rect;
            let point = ScreenPoint::new(r.x + r.width / 2, r.y + r.height / 2);
            self.glance(LookTarget::Screen { point }, Duration::from_secs(8));
        }
    }

    /// Pushes a window a little if every gate is open; `true` if it starts.
    fn nudge_a_window(&self, now: Now) -> bool {
        self.check_gates(now).is_ok() && self.push_a_window(now)
    }

    fn push_a_window(&self, now: Now) -> bool {
        let Some((runner, _)) = &self.nudges else {
            return false;
        };
        let stage = *self.lock_stage();
        let (Some(overlay), Some(x)) = (stage.ground(), stage.x()) else {
            return false;
        };
        let Ok(windows) = self.desktop.get_visible_windows() else {
            return false;
        };
        let Some(window) = nudge_target(&windows, overlay) else {
            return false;
        };
        // Counts even if it fails, so that it does not try all the time.
        self.lock_initiative().acted(now.ms);
        tracing::info!(window = %window.id, "bored, pushes a window for attention");
        let action = WindowAction {
            kind: InteractionKind::Push,
            window: window.id,
            direction: if window.rect.x + window.rect.width / 2 < x {
                HorizontalDirection::Left
            } else {
                HorizontalDirection::Right
            },
            distance_px: NUDGE_PX,
            duration: Duration::from_millis(900),
            effort: 0.4,
        };
        let (life, runner) = (self.clone(), Arc::clone(runner));
        tokio::spawn(async move {
            match runner.execute(action).await {
                Ok(_) => {
                    let reaction = lock(&life.companion).nudged();
                    life.react(reaction);
                }
                Err(err) => tracing::debug!(%err, "the nudge came to nothing"),
            }
        });
        true
    }

    /// The voice starts loading: hold greetings and alarms for a while, so
    /// they are spoken and not only shown.
    pub fn voice_loading(&self) {
        *self.lock_voice_wait() = Some(Instant::now() + VOICE_PATIENCE);
    }

    /// The voice is ready or will not come.
    pub fn voice_settled(&self) {
        *self.lock_voice_wait() = None;
    }

    fn lock_voice_wait(&self) -> MutexGuard<'_, Option<Instant>> {
        self.voice_wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn waits_for_voice(&self) -> bool {
        self.lock_voice_wait()
            .is_some_and(|until| Instant::now() < until)
    }

    /// The shared companion.
    #[must_use]
    pub const fn companion(&self) -> &SharedCompanion {
        &self.companion
    }

    /// Its body, for requests of the user.
    #[must_use]
    pub fn body(&self) -> Body {
        Body {
            desktop: Arc::clone(&self.desktop),
            hub: self.hub.clone(),
            mood: Arc::clone(&self.mood),
            companion: Arc::clone(&self.companion),
            percher: self.percher.clone(),
            stage: Arc::clone(&self.stage),
            pastimes: self.pastimes.clone(),
            games: Arc::clone(&self.games),
            life: Some(Box::new(self.clone())),
        }
    }

    /// The break it takes with the user.
    pub(crate) const fn recess(&self) -> &Recess {
        &self.recess
    }

    /// How long nobody has touched keyboard or mouse, if the system tells.
    pub(crate) fn without_input(&self) -> Option<Duration> {
        self.desktop.idle_time().ok()
    }

    /// It can be seen, and the user is in no meeting.
    pub(crate) fn can_take_break(&self) -> bool {
        let is_seen = !self.is_hidden() && self.hub.connected_stages() > 0;
        is_seen && self.everyday.discretion().may_begin()
    }

    /// Its hands are free for something else.
    pub(crate) fn puts_all_aside(&self) {
        self.pastimes.stop();
    }

    /// Its conversation, once there is one.
    pub(crate) fn conversation(&self) -> Option<&Arc<Conversation>> {
        self.conversation.get()
    }

    /// Seats it on windows.
    #[must_use]
    pub const fn percher(&self) -> &Percher {
        &self.percher
    }

    fn lock_near(&self) -> MutexGuard<'_, Near> {
        self.near.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Face to face with the user, who sees only head and chest: a small gesture
    /// now and then, or something it found.
    fn stirs_close(&self, now: Now, quiet: bool, at_ease: bool) {
        let typing = self.lock_senses().typing.is_typing(now.ms);
        let finds = self.settings().finds;
        if at_ease && finds && !quiet && !typing {
            let found = {
                let mut companion = lock(&self.companion);
                (!companion.has_reminded(now))
                    .then(|| companion.take_find(now))
                    .flatten()
            };
            if let Some((find, says)) = found {
                tracing::info!(?find, "found something");
                self.hub.send(DaemonToStage::ShowFind { find });
                self.react(says);
                return;
            }
        }
        let label = self.lock_mood().snapshot().label;
        let (sass, shyness, sulks) = {
            let companion = lock(&self.companion);
            (
                companion.sass(),
                companion.shyness(),
                companion.is_sulking(now),
            )
        };
        let moment = near::Moment {
            now: now.ms,
            at_ease,
            is_tired: label == MoodLabel::Sleepy,
            is_cross: sulks || label == MoodLabel::Grumpy,
            sass,
            shyness,
            is_calm: quiet || typing,
        };
        let rolls = [near::share(), near::share()];
        let gesture = self.lock_near().take(moment, rolls);
        if gesture.is_some()
            && !quiet
            && near::share() < near::TEA
            && self.pastimes.start(Activity::Tea, near::TEA_LASTS).is_ok()
        {
            let line = lock(&self.companion).words(Topic::SipTea);
            self.react(Reaction {
                line: Some(line),
                ..Reaction::default()
            });
            return;
        }
        if gesture.is_some() {
            self.react(Reaction {
                gesture,
                ..Reaction::default()
            });
        }
    }

    fn lock_stage(&self) -> MutexGuard<'_, StageView> {
        self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_mood(&self) -> MutexGuard<'_, DefaultMoodEngine> {
        self.mood.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Applies a stimulus and tells the stage if the mood changed.
    pub fn apply_mood(&self, stimulus: Stimulus) {
        let changed = self.lock_mood().apply(stimulus);
        if let Some(snapshot) = changed {
            tracing::info!(label = ?snapshot.label, "mood changed");
            self.hub.send(DaemonToStage::SetMood(snapshot));
        }
    }

    /// A stage connected.
    pub fn stage_connected(&self, overlay: ScreenRect) {
        *self.lock_stage() = StageView {
            overlay: Some(overlay),
            ..StageView::default()
        };
        *self.lock_shown() = [const { None }; 11];
        *self.lock_keepsakes() = None;
        self.pastimes.stage_connected();
        if let Some(table) = self.cards().message() {
            self.hub.send(table);
        }
    }

    fn lock_shown(&self) -> MutexGuard<'_, [Option<DaemonToStage>; 11]> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_senses(&self) -> MutexGuard<'_, Senses> {
        self.senses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells the menu how it is and which alarms are set, if that changed.
    fn update_menu(&self, now: Now) {
        let language = self.settings().ui_language;
        let mood = self.lock_mood().snapshot().label;
        let doing = self.pastimes.doing();
        let day = self.everyday.for_stage(&ZonedDateTime::now());
        let news = {
            let companion = lock(&self.companion);
            let state = companion.state();
            let time = ZonedDateTime::now();
            let inner = DaemonToStage::InnerLife {
                needs: companion.need_bars(),
                feeling: companion
                    .feeling(now, mood, doing)
                    .text(language)
                    .to_owned(),
                wish: companion.wish(now).map(|w| w.name(language).to_owned()),
            };
            let portrait = companion.portrait(language);
            let character = DaemonToStage::Character {
                lines: portrait.lines,
                has_changed: portrait.has_changed,
                traits: portrait.traits,
                story: portrait.story,
            };
            let posture = DaemonToStage::SetPosture {
                posture: companion.posture(now, mood),
            };
            #[allow(clippy::cast_possible_truncation)]
            self.percher.set_steadiness(companion.steadiness() as i32);
            let ride = DaemonToStage::SetRide {
                how: companion.ride(),
            };
            let light = DaemonToStage::SetLight {
                evening: evening(&time, self.desktop.prefers_dark().unwrap_or(false)),
            };
            let clocks = DaemonToStage::Clocks {
                alarms: state
                    .alarms
                    .iter()
                    .map(|alarm| AlarmItem {
                        id: alarm.id,
                        text: alarm.summary(&time, language),
                    })
                    .collect(),
                pomodoro: state.pomodoro.as_ref().map(|p| {
                    let phase = match p.phase {
                        Phase::Work => language.pick("Arbeit", "Work", "工作"),
                        Phase::Break => language.pick("Pause", "Break", "休息"),
                    };
                    let left = language.pick("noch", "left:", "还剩");
                    let minutes = language.pick("min", "min", "分钟");
                    format!("{phase}, {left} {} {minutes}", p.minutes_left(now.ms))
                }),
            };
            let tasks = DaemonToStage::Tasks {
                items: state
                    .tasks
                    .iter()
                    .map(|task| TaskItem {
                        id: task.id,
                        text: task.text.clone(),
                    })
                    .collect(),
            };
            let fitness = DaemonToStage::Fitness {
                skill: state.skills.mastery(Skill::Acrobatics),
            };
            let photos = self.photos.get();
            let mut album = album(state, photos, now.day, language);
            if let Some(photos) = photos {
                photos.stick_into(&mut album);
            }
            let nook = nook_page(state, companion.is_settled(), language);
            [
                inner, character, posture, ride, light, clocks, day, tasks, album, fitness, nook,
            ]
        };
        let mut shown = self.lock_shown();
        for (shown, new) in shown.iter_mut().zip(news) {
            if shown.as_ref() != Some(&new) {
                self.hub.send(new.clone());
                *shown = Some(new);
            }
        }
        self.tell_keepsakes();
        self.photographs();
    }

    /// From now on there are pictures of what happens for the first time.
    pub fn keeps_photos(&self, photos: Photos) {
        // Only at the start.
        let _ = self.photos.set(photos);
    }

    /// The pictures in its album, if it keeps any.
    #[must_use]
    pub fn photos(&self) -> Option<&Photos> {
        self.photos.get()
    }

    /// Wants a picture of what just happened for the first time.
    fn photographs(&self) {
        let (new, days) = {
            let mut companion = lock(&self.companion);
            (companion.take_new_firsts(), companion.take_snapshots())
        };
        if self.photos.get().is_none() {
            return;
        }
        for (day, what) in days {
            if let Some(after_ms) = what.photo_after_ms() {
                let id = photos::id_of_day(day, what);
                self.hub.send(DaemonToStage::TakePhoto { id, after_ms });
            }
        }
        for first in new {
            if let Some(after_ms) = first.photo_after_ms() {
                let id = first.id().to_owned();
                self.hub.send(DaemonToStage::TakePhoto { id, after_ms });
            }
        }
    }

    /// Removes pictures of days that are not in the diary.
    pub fn tidies_photos(&self, today: Date) {
        if let Some(photos) = self.photos.get() {
            let pages = lock(&self.companion).pages_of_days();
            photos.tidy(&pages, today);
        }
    }

    /// The user has the diary open, at the page with this id or just now.
    pub fn diary_is_read(&self, id: Option<&str>) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        if self.is_talking() {
            return;
        }
        let reaction = lock(&self.companion).reads_diary(now, id);
        if let Some(reaction) = reaction {
            self.react(reaction);
        }
    }

    fn lock_keepsakes(&self) -> MutexGuard<'_, Option<DaemonToStage>> {
        self.keepsakes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// What stands at its favourite place, if that has changed.
    fn tell_keepsakes(&self) {
        let (items, spot) = {
            let companion = lock(&self.companion);
            let state = companion.state();
            (nook::arranged(state), state.favorite_spot())
        };
        let spot = spot.and_then(|share| self.lock_stage().point(share));
        let new = DaemonToStage::Keepsakes { items, spot };
        let mut told = self.lock_keepsakes();
        if told.as_ref() != Some(&new) {
            self.hub.send(new.clone());
            *told = Some(new);
        }
    }

    /// The user furnishes its place; `change` also gets where it stands.
    pub fn nook_changes(
        &self,
        change: impl FnOnce(&mut Companion, Now, Option<f32>) -> Option<Reaction>,
    ) {
        let now = Now::at(&ZonedDateTime::now());
        let share = self.lock_stage().spot();
        let says = change(&mut lock(&self.companion), now, share);
        self.update_menu(now);
        if let Some(says) = says {
            self.react(says);
        }
    }

    /// It goes to its own place, down from a window if it has to.
    pub fn visits_nook(&self) {
        let share = lock(&self.companion).state().favorite_spot();
        let target = share.and_then(|share| self.lock_stage().point(share));
        let Some(target) = target else {
            return;
        };
        self.percher.leave();
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target,
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX,
        });
    }

    /// Its character and whether its needs are strict.
    pub fn set_character(&self, temperament: Temperament, strict: bool) {
        let mut companion = lock(&self.companion);
        companion.set_temperament(temperament);
        companion.set_strict(strict);
    }

    /// Its needs draw the mood, for the time since the last call.
    pub fn needs_draw_the_mood(&self, passed: Duration) {
        let pull = lock(&self.companion).pull(passed.as_secs_f32() / 60.0);
        self.apply_mood(pull);
    }

    /// Another figure is shown, whose file calls it `name`: it has its own
    /// friendship, needs and mood. Returns the file it had first, see
    /// [`Companion::first_file`].
    pub fn figure_moves_in(&self, file: &str, name: Option<&str>) -> String {
        let (mood, resting) = {
            let engine = self.lock_mood();
            (engine.vector(), engine.baseline())
        };
        let now = Now::at(&ZonedDateTime::now());
        let (its_mood, first_file) = {
            let mut companion = lock(&self.companion);
            let mood = companion.moves_in(file, name, now, mood, resting);
            (mood, companion.first_file().to_owned())
        };
        if let Some(mood) = its_mood {
            let snapshot = self.lock_mood().set(mood);
            self.hub.send(DaemonToStage::SetMood(snapshot));
            self.hub.send(self.bond());
        }
        first_file
    }

    /// The user chose something to do together in the menu.
    pub fn do_together(&self, reflexes: &Reflexes, what: Together) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        lock(&self.companion).rouse(now);
        if let Some(reaction) = reflexes.together(what) {
            self.react(reaction);
        }
    }

    /// The user woke it: it gets up at once.
    fn wake_up(&self) {
        let sleeps = self.pastimes.doing() == Some(Activity::Sleep);
        if sleeps && !lock(&self.companion).is_asleep() {
            self.pastimes.stop();
        }
    }

    /// Counts key presses if the user allows it. Never which keys.
    fn feel_typing(&self, now: Now, wanted: bool) {
        let mut senses = self.lock_senses();
        if senses.counts_keys != Some(wanted) {
            senses.counts_keys = Some(wanted);
            senses.typing.forget();
            if let Err(err) = self.desktop.watch_key_presses(wanted) {
                tracing::debug!(%err, "typing goes unnoticed");
            }
        }
        if wanted && let Ok(count) = self.desktop.key_presses() {
            senses.typing.counted(now.ms, count);
        }
    }

    /// Hears which program flashes in the taskbar, if the user allows it.
    fn hear_flashing(&self, wanted: bool) {
        let mut senses = self.lock_senses();
        if senses.flashing.listens != Some(wanted) {
            senses.flashing.listens = Some(wanted);
            senses.flashing.forget();
            if let Err(err) = self.desktop.watch_flashing(wanted) {
                tracing::debug!(%err, "flashing programs go unnoticed");
            }
        }
        if wanted && let Ok(windows) = self.desktop.flashed() {
            senses.flashing.heard(Instant::now(), windows);
        }
    }

    /// Goes to the program that flashes in the taskbar and points at it. Which
    /// one it is, it does not say. `false`: nothing to tell.
    async fn points_at_flashing(&self) -> bool {
        let Some(window) = self.lock_senses().flashing.due(Instant::now()) else {
            return false;
        };
        let is_open = match self.desktop.window_info(window) {
            Ok(info) if info.is_foreground => {
                self.lock_senses().flashing.looked_at(window);
                return false;
            }
            Ok(_) => true,
            Err(_) => false,
        };
        let desktop = Arc::clone(&self.desktop);
        let button = if is_open {
            tokio::task::spawn_blocking(move || desktop.taskbar_button(window))
                .await
                .ok()
                .and_then(|button| {
                    button
                        .inspect_err(|err| tracing::debug!(%err, "no button in the taskbar"))
                        .ok()
                })
                .flatten()
        } else {
            None
        };
        let goes = button.is_some_and(|button| self.body().points_at_button(button));
        self.lock_senses()
            .flashing
            .told(Instant::now(), window, goes);
        if goes {
            tracing::debug!("goes to a program that flashes");
            self.remark_on(None, Topic::Flashing, Topic::Flashing);
        }
        goes
    }

    /// Dances as long as the computer plays music. Only how loud it is counts;
    /// nothing of it is kept.
    async fn hear_music(&self, now: Now, may_dance: bool) {
        // Its own voice is no music, and neither are its steps.
        let talks = self.is_talking() || self.foley.is_sounding();
        let level = may_dance
            .then(|| self.desktop.output_level().ok())
            .flatten();
        let level = level.map(|level| if talks { 0.0 } else { level });
        let beat = self.lock_ears().as_ref().and_then(BeatListener::beat);
        let step = self
            .lock_senses()
            .music
            .goes_on(Instant::now(), level, beat);
        match step {
            Step::Wait => {}
            Step::Open => match tokio::task::spawn_blocking(BeatListener::start).await {
                Ok(Ok(listener)) => *self.lock_ears() = Some(listener),
                failed => {
                    tracing::debug!(?failed, "cannot hear the music");
                    self.lock_senses().music.failed(Instant::now());
                }
            },
            Step::Close { danced } => {
                let listener = self.lock_ears().take();
                // Waits for its thread.
                tokio::task::spawn_blocking(move || drop(listener));
                if danced {
                    self.hub.send(DaemonToStage::Music { beat: None });
                }
            }
            Step::Pause => self.hub.send(DaemonToStage::Music { beat: None }),
            Step::Tell { beat, begins } => {
                self.hub.send(DaemonToStage::Music { beat: Some(beat) });
                if begins {
                    self.begins_to_dance(now).await;
                }
            }
        }
    }

    async fn begins_to_dance(&self, now: Now) {
        /// Not a word about every song.
        const SONGS_EVERY: Duration = Duration::from_secs(60 * 60);
        tracing::debug!("music, it dances along");
        lock(&self.companion).danced(now, true);
        self.photographs();
        let is_new = {
            let mut senses = self.lock_senses();
            let is_new = senses.next_song.is_none_or(|next| Instant::now() >= next);
            if is_new {
                senses.next_song = Some(Instant::now() + SONGS_EVERY);
            }
            is_new && !senses.typing.is_typing(now.ms)
        };
        if is_new {
            let may_tell = self.everyday.discretion().may_tell_private();
            let song = if self.settings().sees_titles() && may_tell {
                self.what_plays().await
            } else {
                None
            };
            let song = song.filter(|p| songs::is_song(p, true));
            self.remark_on(
                song.as_ref().and_then(songs::name),
                Topic::SongDance,
                Topic::MusicDance,
            );
        }
    }

    /// Says something about the `song`, or `without` its name. What it is
    /// called stays between the two of them.
    fn remark_on(&self, song: Option<String>, topic: Topic, without: Topic) {
        let Some(song) = song else {
            let reaction = lock(&self.companion).remarks(without);
            self.react(reaction);
            return;
        };
        let reaction = lock(&self.companion).remarks_on(topic, &song);
        self.react_with(reaction, false);
    }

    /// Small sounds of what it does.
    pub(crate) const fn foley(&self) -> &Foley {
        &self.foley
    }

    fn lock_ears(&self) -> MutexGuard<'_, Option<BeatListener>> {
        self.ears.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What it says about battery and processor, if anything.
    fn look_at_computer(&self, now: Now, wanted: bool) -> Option<Topic> {
        if !wanted || !self.lock_senses().computer.is_due(now.ms) {
            return None;
        }
        let power = self.desktop.power().ok().flatten();
        let time = self.desktop.processor_time().ok();
        self.lock_senses().computer.sees(now.ms, power, time)
    }

    /// The ball came back, or they stopped playing.
    pub fn played_ball(&self, state: BallState) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let reaction = {
            let mut companion = lock(&self.companion);
            match state {
                BallState::Caught => companion.ball(now, true),
                BallState::Missed => companion.ball(now, false),
                BallState::Over => Some(companion.remarks(Topic::BallOver)),
            }
        };
        if let Some(reaction) = reaction {
            self.react(reaction);
        }
    }

    /// It stands on one leg, asks whether it may stop, or fell over.
    pub fn on_one_leg(&self, state: OneLeg) {
        self.lock_stage().one_leg = matches!(state, OneLeg::Stands | OneLeg::Wobbles);
        let topic = match state {
            OneLeg::Wobbles => Topic::MayLowerLeg,
            OneLeg::Fell => Topic::FellOver,
            OneLeg::Stands | OneLeg::Down => return,
        };
        let line = lock(&self.companion).words(topic);
        let face = if state == OneLeg::Fell {
            Expression::Surprised
        } else {
            Expression::Strain
        };
        self.react(Reaction {
            face: Some((face, 3000)),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// It is upside down, came down again or did not make it.
    pub fn on_its_hands(&self, state: HandstandState, held_s: f32) {
        /// It is proud of itself from here on.
        const LONG_S: f32 = 8.0;
        tracing::info!(?state, held_s, "handstand");
        self.lock_stage().stunt = match state {
            HandstandState::Up => Some(Stunt::within(Topic::UpsideDown, 0.4, 2.5)),
            HandstandState::Down if held_s >= LONG_S => {
                Some(Stunt::within(Topic::StuntDone, 0.4, 6.0))
            }
            HandstandState::Down | HandstandState::Failed | HandstandState::Fell => None,
        };
        if state == HandstandState::Up {
            lock(&self.companion).upside_down(Now::at(&ZonedDateTime::now()));
            self.photographs();
        } else {
            // One learns from the failed ones too.
            let went_well = state == HandstandState::Down;
            let about =
                lock(&self.companion).handstand_over(Now::at(&ZonedDateTime::now()), went_well);
            if let Some(reaction) = about {
                self.lock_stage().stunt = None;
                self.react(reaction);
                return;
            }
        }
        if matches!(state, HandstandState::Failed | HandstandState::Fell) {
            let line = lock(&self.companion).words(Topic::HandstandLost);
            self.react(Reaction {
                face: Some((Expression::Surprised, 2500)),
                line: Some(line),
                ..Reaction::default()
            });
        }
    }

    /// It rests its hands on its knees. Instead of any pride about what it did.
    pub fn out_of_breath(&self) {
        self.lock_stage().stunt = Some(Stunt::within(Topic::OutOfBreath, 0.5, 4.0));
    }

    /// Says something about its acrobatics, once nobody else talks.
    fn comments_on_stunt(&self) {
        let is_talking = self.is_talking();
        let topic = {
            let mut stage = self.lock_stage();
            let Some(stunt) = stage.stunt else { return };
            let now = Instant::now();
            // Something came in between.
            if now > stunt.until || stage.busy {
                stage.stunt = None;
                return;
            }
            if now < stunt.from || is_talking {
                return;
            }
            stage.stunt = None;
            stunt.topic
        };
        let line = lock(&self.companion).words(topic);
        self.react(Reaction {
            face: Some((Expression::Happy, 2500)),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// The user sees how a throw or a round ended; now it talks about it.
    pub fn shown(&self, reflexes: &Reflexes, what: Shown) {
        self.lock_initiative()
            .attention(Now::at(&ZonedDateTime::now()).ms);
        let Some(reaction) = reflexes.shown(what) else {
            return;
        };
        let life = self.clone();
        tokio::spawn(async move {
            // It may still be saying "Rock, paper or scissors?".
            let since = tokio::time::Instant::now();
            while reaction.line.is_some()
                && life.is_talking()
                && since.elapsed() < Duration::from_secs(5)
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            life.react(reaction);
        });
    }

    /// Whether a friend may drop in: the user is there, nothing is going on.
    pub(crate) fn may_receive(&self) -> bool {
        let idle = self.desktop.idle_time().unwrap_or_default();
        self.may_chat()
            && self.pastimes.doing().is_none()
            && idle < AWAY
            && !self.must_be_alone(false)
    }

    /// Neither talking to the user nor busy.
    pub(crate) fn may_chat(&self) -> bool {
        self.hub.connected_stages() > 0
            && self.everyday.discretion().may_begin()
            && !self.is_talking()
            && !self.lock_stage().busy
    }

    /// The visitor has to go; an invited one may stay in the quiet hours.
    pub(crate) fn must_be_alone(&self, invited: bool) -> bool {
        let hours = self.settings().quiet_hours;
        let minute = Now::at(&ZonedDateTime::now()).minute;
        (!invited && is_quiet(minute, (hours.from, hours.to)))
            || self.hub.connected_stages() == 0
            || !self.everyday.discretion().may_begin()
            || self.desktop.is_fullscreen_active().unwrap_or(false)
    }

    /// The desktop and where it stands on it.
    pub(crate) fn place(&self) -> Option<(ScreenRect, i32)> {
        self.lock_stage().place()
    }

    /// Where it stands, if it has time for a friend.
    pub(crate) fn stand(&self) -> Option<Stand> {
        let stage = self.lock_stage();
        stage.stand.filter(|_| !stage.busy)
    }

    /// Where its head is, whatever it does.
    pub(crate) fn head(&self) -> Option<ScreenPoint> {
        self.lock_stage().stand.map(Stand::head)
    }

    /// Whether a bell would disturb nobody. Who must be alone gets no visit at
    /// all.
    pub(crate) fn may_ring(&self) -> bool {
        !self.is_hidden() && self.everyday.discretion().may_speak()
    }

    /// Hears the bell.
    pub(crate) fn hears_bell(&self) {
        let line = lock(&self.companion).visit_words(Say::Rings);
        self.react(Reaction {
            face: Some((Expression::Surprised, 2500)),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// Somebody rang: what it does about it, not knowing who it is.
    pub(crate) fn decides_at_door(&self, celebrates: bool) -> AtDoor {
        let mood = self.lock_mood().snapshot().label;
        lock(&self.companion).at_door(Now::at(&ZonedDateTime::now()), mood, celebrates)
    }

    /// Lets nobody in and says so: in a bad mood, or very quietly.
    pub(crate) fn keeps_door_shut(&self, cross: bool) {
        let (what, expression, gesture) = if cross {
            (Say::ShutsCross, Expression::Angry, Gesture::ShakeHead)
        } else {
            (Say::ShutsQuiet, Expression::Relaxed, Gesture::FingerToLips)
        };
        let line = lock(&self.companion).visit_words(what);
        self.react(Reaction {
            face: Some((expression, 3500)),
            gesture: Some(gesture),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// Walks along the floor to `x`, no slower than `within`.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn walks_along(&self, x: i32, within: Duration) {
        let Some((ground, at)) = self.place() else {
            return;
        };
        let speed = (x - at).abs() as f32 / within.as_secs_f32();
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(x, ground.bottom()),
            locomotion: Locomotion::Walk,
            speed_px_per_s: speed.max(STROLL_SPEED_PX),
        });
    }

    /// Greets the friend with its hands.
    pub(crate) fn greets(&self, how: Greeting, meet: ScreenPoint) {
        self.hub.send(DaemonToStage::GreetFriend { how, meet });
    }

    /// It holds this on its open hand.
    pub(crate) fn shows_find(&self, find: Find) {
        self.hub.send(DaemonToStage::ShowFind { find });
    }

    /// A friend comes or is gone.
    pub(crate) fn receives(&self, visitor: bool) {
        self.has_visitor.store(visitor, Ordering::Relaxed);
        self.cards().take_wanted();
        if visitor {
            // Also out of bed, if the user invited somebody in the night.
            lock(&self.companion).rouse(Now::at(&ZonedDateTime::now()));
            self.wake_up();
            self.pastimes.stop();
        }
    }

    /// A friend is there.
    pub(crate) fn has_company(&self) -> bool {
        self.has_visitor.load(Ordering::Relaxed)
    }

    /// What goes on with the cards.
    pub(crate) fn cards(&self) -> Cards {
        let games = self.games.lock().unwrap_or_else(PoisonError::into_inner);
        games.cards.clone()
    }

    /// Says hello to the friend and waves.
    pub(crate) fn welcomes(&self) {
        tracing::info!("welcomes the visitor");
        let reaction = {
            let mut companion = lock(&self.companion);
            companion.first(Now::at(&ZonedDateTime::now()), First::Visit);
            companion.remarks(Topic::FriendComes)
        };
        self.photographs();
        self.react(Reaction {
            gesture: Some(Gesture::Wave),
            ..reaction
        });
    }

    /// Says goodbye to the friend.
    pub(crate) fn sees_off(&self) {
        if !self.may_chat() {
            return;
        }
        let reaction = lock(&self.companion).remarks(Topic::FriendLeaves);
        self.react(Reaction {
            gesture: Some(Gesture::Wave),
            ..reaction
        });
    }

    /// Answers the friend.
    pub(crate) fn answers(&self, line: &str) {
        self.react(Reaction {
            face: Some((Expression::Happy, 2500)),
            line: Some(line.to_owned()),
            ..Reaction::default()
        });
    }

    /// The friend says something aloud, as far as the figure may speak now.
    pub(crate) fn friend_says(&self, line: &str, guest: GuestVoice) {
        if self.is_hidden() || !self.everyday.discretion().may_speak() {
            return;
        }
        let conversation = self.conversation.get().filter(|c| c.has_voice());
        if let Some(conversation) = conversation.cloned() {
            let line = line.to_owned();
            tokio::spawn(async move {
                if let Err(err) = conversation.say_as_guest(&line, &guest).await {
                    tracing::warn!("the visitor cannot speak: {err:#}");
                }
            });
        }
    }

    /// Moves along with the friend.
    pub(crate) fn plays(&self, gesture: Gesture) {
        self.hub.send(DaemonToStage::PlayGesture { gesture });
    }

    /// It changed its clothes because the user asked for it.
    pub fn looks_different(&self) {
        lock(&self.companion).looks_different(Now::at(&ZonedDateTime::now()));
    }

    /// The user gave it something to wear.
    pub fn dressed(&self) {
        let now = Now::at(&ZonedDateTime::now());
        let mut reaction = lock(&self.companion).dressed(now);
        if self.looks_into_mirror() {
            // Its hands are full.
            reaction.gesture = None;
            reaction.line = Some(lock(&self.companion).asks_opinion(now));
        }
        self.react(reaction);
    }

    /// Face to face with the user it takes a mirror and looks at itself.
    /// `false`: it stands somewhere else or has something else in its hands.
    pub(crate) fn looks_into_mirror(&self) -> bool {
        let may = self.lock_stage().close && self.pastimes.doing().is_none();
        if may {
            let thing = Some(CloseThing::Mirror);
            self.hub.send(DaemonToStage::HoldClose { thing });
        }
        may
    }

    /// Face to face with the user it holds a book while it reads aloud.
    pub(crate) fn reads_from_book(&self, on: bool) {
        if !self.lock_stage().close {
            return;
        }
        let thing = on.then_some(CloseThing::Book);
        self.hub.send(DaemonToStage::HoldClose { thing });
        if !on {
            // It takes up again what it had before.
            self.pastimes.stage_connected();
        }
    }

    /// The user put something on their list.
    pub fn add_task(&self, text: &str) {
        let line = {
            let mut companion = lock(&self.companion);
            let line = companion.add_task(text);
            if companion.is_discreet() {
                lines::of(companion.language()).all_right.clone()
            } else {
                line
            }
        };
        self.react(Reaction {
            face: Some((Expression::Happy, 1500)),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// Several at once came of something the user gave it.
    pub fn add_tasks(&self, tasks: &[String], done: String) {
        if let [task] = tasks {
            self.add_task(task);
            return;
        }
        {
            let mut companion = lock(&self.companion);
            for task in tasks {
                companion.add_task(task);
            }
        }
        self.react(Reaction {
            face: Some((Expression::Happy, 1500)),
            line: Some(done),
            ..Reaction::default()
        });
    }

    /// The user ticked something off.
    pub fn finish_task(&self, id: u32) {
        let reaction = {
            let mut companion = lock(&self.companion);
            let is_discreet = companion.is_discreet();
            let all_right = &lines::of(companion.language()).all_right;
            let reaction = companion.finish_task(Now::at(&ZonedDateTime::now()), id);
            reaction.map(|reaction| Reaction {
                line: if is_discreet {
                    Some(all_right.clone())
                } else {
                    reaction.line
                },
                ..reaction
            })
        };
        if let Some(reaction) = reaction {
            self.react(reaction);
        }
    }

    /// How close it is to the user, for the menu.
    #[must_use]
    pub fn bond(&self) -> DaemonToStage {
        let companion = lock(&self.companion);
        let bond = &companion.state().bond;
        DaemonToStage::Bond {
            title: bond.title(self.settings().ui_language).to_owned(),
            days: bond.days.max(1),
            progress: bond.progress(),
        }
    }

    /// What the bond brought so far.
    #[must_use]
    pub fn gifts(&self) -> Gifts {
        lock(&self.companion).state().bond.gifts()
    }

    /// The avatar moved or became busy/free.
    pub fn avatar_state(&self, anchor: ScreenPoint, height: i32, busy: bool) {
        let mut stage = self.lock_stage();
        stage.stand = Some(Stand { at: anchor, height });
        stage.busy = busy;
    }

    /// Whether it is only busy because its menu is open.
    pub fn in_menu(&self, only: bool) {
        self.lock_stage().in_menu = only;
    }

    /// Whether it stands face to face with the user.
    /// and does nothing else there.
    pub fn is_close(&self, close: bool, at_ease: bool) {
        self.pastimes.is_close(close);
        let mut stage = self.lock_stage();
        stage.close = close;
        stage.at_ease = at_ease;
    }

    /// Reads a line of a game aloud whose bubble is there already; not in the
    /// quiet hours or a meeting. `cuts_in`: the user did something, so what it
    /// is saying is out of date. Otherwise it finishes first.
    pub(crate) fn reads_aloud(&self, line: String, cuts_in: bool) {
        /// Later than that nobody knows any more what it is about.
        const PATIENCE: Duration = Duration::from_secs(8);
        let turn = self.forgets_reading();
        let hours = self.settings().quiet_hours;
        let minute = Now::at(&ZonedDateTime::now()).minute;
        let may = self.everyday.discretion().may_speak()
            && !is_quiet(minute, (hours.from, hours.to))
            && !self.is_hidden();
        let conversation = self.conversation.get();
        let Some(conversation) = conversation.filter(|c| may && c.has_voice()).cloned() else {
            return;
        };
        if cuts_in {
            conversation.interrupt();
        }
        let reading = Arc::clone(&self.reading);
        tokio::spawn(async move {
            let since = Instant::now();
            while conversation.is_busy() {
                if since.elapsed() > PATIENCE {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if reading.load(Ordering::Relaxed) != turn {
                return;
            }
            if let Err(err) = conversation.say_in_private(&line).await {
                tracing::warn!("cannot read a line of a game aloud: {err:#}");
            }
        });
    }

    /// What still waits to be read aloud is out of date. Returns the turn of
    /// what comes instead.
    pub(crate) fn forgets_reading(&self) -> u64 {
        self.reading.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The user petted or poked the avatar.
    /// `is_left`: on its own left side.
    pub fn touched(&self, touch: TouchKind, zone: TouchZone, is_left: bool) {
        let petted = parts::is_kind(touch, zone);
        let mood = self.lock_mood().snapshot().label;
        let sleepy = mood == MoodLabel::Sleepy;
        let spot = self.lock_stage().spot();
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let (reaction, blushes) = {
            let mut companion = lock(&self.companion);
            let sleepy = sleepy || companion.is_asleep();
            if zone == TouchZone::Private {
                let reaction = companion.touched_private(now, mood == MoodLabel::Grumpy, sleepy);
                let is_shy = reaction.stimulus == Some(Stimulus::Startled);
                (reaction, is_shy)
            } else {
                let asks_there = matches!(zone, TouchZone::Shoulder | TouchZone::Arm);
                let asks = (asks_there && !petted && !sleepy)
                    .then(|| companion.tapped(now))
                    .flatten();
                let reaction = asks.unwrap_or_else(|| {
                    let usual = companion.touched(now, petted, sleepy, spot);
                    if touch == TouchKind::Caress {
                        companion.caressed(usual)
                    } else {
                        companion.touched_at(now, (touch, zone, is_left), usual)
                    }
                });
                let is_petted = reaction.stimulus == Some(Stimulus::Petted);
                (companion.take_granted().unwrap_or(reaction), is_petted)
            }
        };
        if blushes && parts::is_ticklish(zone) && reaction.line.is_none() {
            self.makes(Noise::Giggle);
        }
        self.react(reaction);
        if blushes && !self.is_hidden() {
            self.hub.send(BLUSH);
        }
    }

    /// The user has a snack in the hand: it may come for it.
    pub fn sees_food(&self, food: Food) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let wants = lock(&self.companion).sees_food(now, food);
        if let Some(reaction) = wants {
            self.hub.send(DaemonToStage::WantsFood { food });
            self.react(reaction);
        }
    }

    /// The user offers it a snack: it takes it or says no.
    pub fn offered(&self, food: Food) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let declines = lock(&self.companion).offered(now, food);
        match declines {
            Some(reaction) => self.react(reaction),
            None => self.hub.send(DaemonToStage::TakeFood { food }),
        }
    }

    /// It finished a snack from the user.
    pub fn fed(&self, food: Food) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let reaction = {
            let mut companion = lock(&self.companion);
            let reaction = companion.fed(now, food);
            companion.take_granted().unwrap_or(reaction)
        };
        self.react(reaction);
    }

    /// They play hide and seek.
    pub fn hid(&self, state: HideState) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        self.pastimes.stop();
        if state == HideState::Counting {
            self.hides_behind_window();
        }
        let reaction = lock(&self.companion).hid(now, state);
        self.react(reaction);
    }

    /// While it counts it may find a window to hide behind; else it takes an
    /// edge of the desktop.
    fn hides_behind_window(&self) {
        const OFTEN: f32 = 0.85;
        /// Longer than the game.
        const HIDES_FOR: Duration = Duration::from_secs(70);
        let (may, place) = {
            let mut companion = lock(&self.companion);
            (companion.roll() < OFTEN, companion.roll())
        };
        if may && let Err(err) = self.percher.peek(place, HIDES_FOR) {
            tracing::debug!(%err, "no window to hide behind");
        }
    }

    /// The user or the figure made a move on the board in the menu. It may say
    /// something about that, more or less often depending on its character.
    pub fn moved_on_board(&self, moment: BoardMoment, by_user: bool) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let mut last = self
            .board_remark
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.is_talking() || last.is_some_and(|at| at.elapsed() < BOARD_REMARK_EVERY) {
            return;
        }
        let Some(line) = lock(&self.companion).comments_on_move(moment, by_user) else {
            return;
        };
        *last = Some(Instant::now());
        drop(last);
        let face = match (moment, by_user) {
            (BoardMoment::Threatens | BoardMoment::Traps, true) => Expression::Surprised,
            _ => Expression::Happy,
        };
        self.react(Reaction {
            face: Some((face, 2500)),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// The user plays cards with it, and something happened at the table. What
    /// it says about that depends on its character; a special moment it may
    /// put into words of its own.
    pub(crate) fn sees_cards(&self, game: CardGame, moment: CardMoment, is_own: bool) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let calls = is_own && must_call(game, moment);
        let mut last = self
            .board_remark
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let is_early = last.is_some_and(|at| at.elapsed() < BOARD_REMARK_EVERY);
        if !calls && (is_early || self.is_talking()) {
            return;
        }
        let line = lock(&self.companion).comments_on_cards(game, moment, is_own);
        let Some(line) = line else { return };
        *last = Some(Instant::now());
        drop(last);
        if calls && self.is_talking() {
            // It has to, even if it is talking.
            self.bubble(&line, bubble_ms(&line));
            return;
        }
        let face = match (moment, is_own) {
            (CardMoment::Draws | CardMoment::Bust, true) => Expression::Sad,
            (CardMoment::LastCard | CardMoment::TwentyOne, false) => Expression::Surprised,
            (CardMoment::Draws | CardMoment::Bust, false) | (CardMoment::MakesDraw, true) => {
                Expression::Smirk
            }
            _ => Expression::Happy,
        };
        let fixed = Reaction {
            face: Some((face, 2500)),
            line: Some(line),
            ..Reaction::default()
        };
        if calls || !moment.is_big() || lock(&self.companion).roll() >= OWN_WORDS {
            self.react(fixed);
            return;
        }
        let life = self.clone();
        tokio::spawn(async move {
            let own = life.words_on_cards(game, moment, is_own).await;
            life.react(own.unwrap_or(fixed));
        });
    }

    /// What its language model makes of a special moment.
    async fn words_on_cards(
        &self,
        game: CardGame,
        moment: CardMoment,
        is_own: bool,
    ) -> Option<Reaction> {
        let conversation = Arc::clone(self.conversation.get()?);
        let llm = conversation.llm()?;
        let language = conversation.language();
        let prompts = language.of_prompts();
        let traits = lock(&self.companion).traits().showing();
        let nature: Vec<&str> = traits
            .iter()
            .take(2)
            .map(|t| t.name(prompts.shown()))
            .collect();
        let moment = card_talk::Moment {
            speaker: &conversation.figure_name(),
            nature: &nature.join(", "),
            game,
            what: moment,
            who: (!is_own).then(|| card_table::called(CardPlayer::User, None, prompts)),
        };
        let said = card_talk::remark(llm.as_ref(), &moment, language);
        let said = card_table::soon(card_talk::WITHIN, said).await;
        // It pushed the usual prompt out of the server's cache.
        tokio::spawn(async move { conversation.warm_up().await });
        let (line, feeling) = said?;
        Some(Reaction {
            face: feeling.face().map(|(face, _)| (face, 3000)),
            line: Some(line),
            ..Reaction::default()
        })
    }

    /// A game on the board in the menu is over.
    pub fn finished_board(&self, result: BoardResult) {
        *self
            .board_remark
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let reaction = lock(&self.companion).finished_board(now, result);
        self.react(reaction);
    }

    /// The user carries the avatar around or let go of it.
    pub fn carried(&self, state: CarryState, drop_px: u32) {
        let spot = self.lock_stage().spot();
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        *self.lock_carried() = Some(Instant::now());
        // The user may put it anywhere.
        self.set_home(None);
        let reaction = {
            let mut companion = lock(&self.companion);
            match state {
                CarryState::PickedUp => {
                    drop(companion);
                    self.pastimes.stop();
                    lock(&self.companion).picked_up(now)
                }
                CarryState::Landed => companion.landed(now, drop_px, spot),
            }
        };
        self.react(reaction);
    }

    /// Speaks `language` from now on.
    pub fn set_language(&self, language: Language) {
        lock(&self.companion).set_language(language);
    }

    /// Says `line` about something the user just chose.
    pub fn confirms(&self, line: String) {
        self.react(Reaction {
            face: Some((Expression::Happy, 2000)),
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// Lets the user hear the language they just chose.
    pub fn confirm_language(&self) {
        let language = lock(&self.companion).language();
        self.react(Reaction {
            face: Some((Expression::Happy, 1500)),
            line: Some(lines::of(language).all_right.clone()),
            ..Reaction::default()
        });
    }

    /// `true` while a turn or a fixed line is being prepared or spoken.
    pub(crate) fn is_talking(&self) -> bool {
        self.conversation.get().is_some_and(|c| c.is_busy())
    }

    /// Shows a reaction; its line is dropped if a conversation is going on.
    pub fn react(&self, reaction: Reaction) {
        self.react_with(reaction, true);
    }

    /// `model_may_know`: the language model hears of what it said.
    pub(crate) fn react_with(&self, reaction: Reaction, model_may_know: bool) {
        if self.is_hidden() {
            if let Some(stimulus) = reaction.stimulus {
                self.apply_mood(stimulus);
            }
            return;
        }
        self.wake_up();
        self.show(&reaction);
        let Some(line) = reaction.line else { return };
        if self.is_talking() {
            return;
        }
        let may_speak = self.everyday.discretion().may_speak();
        let conversation = self.conversation.get();
        let conversation = conversation.filter(|c| may_speak && c.has_voice());
        // What it says aloud is a bubble, and so is what it only shows in a meeting.
        if conversation.is_some() || !may_speak {
            self.bubble(&line, bubble_ms(&line));
        } else {
            self.hub.send(self.notes.message(&line, bubble_ms(&line)));
        }
        if let Some(conversation) = conversation.cloned() {
            tokio::spawn(async move {
                let said = if model_may_know {
                    conversation.say(&line).await
                } else {
                    conversation.say_in_private(&line).await
                };
                if let Err(err) = said {
                    tracing::warn!("cannot speak a fixed line: {err:#}");
                }
            });
        }
    }

    /// Mood, face and gesture of a reaction.
    fn show(&self, reaction: &Reaction) {
        if let Some(stimulus) = reaction.stimulus {
            self.apply_mood(stimulus);
        }
        if let Some((expression, hold_ms)) = reaction.face {
            self.face(expression, hold_ms);
        }
        if let Some(gesture) = reaction.gesture {
            self.hub.send(DaemonToStage::PlayGesture { gesture });
        }
        if let Some(noise) = Noise::of(reaction) {
            self.makes(noise);
        }
    }

    /// Makes a sound without words, unless it would disturb.
    pub(crate) fn makes(&self, noise: Noise) {
        let settings = self.settings();
        let hours = settings.quiet_hours;
        let minute = Now::at(&ZonedDateTime::now()).minute;
        let held = self.everyday.discretion();
        let may = settings.noises
            && settings.noises_volume > 0
            && !is_quiet(minute, (hours.from, hours.to))
            && !self.is_hidden()
            && held.may_speak()
            && !held.public
            && !self.desktop.is_fullscreen_active().unwrap_or(false);
        if let Some(conversation) = self.conversation.get().filter(|_| may) {
            conversation.makes(noise, settings.noises_volume);
        }
    }

    fn face(&self, expression: Expression, hold_ms: u32) {
        let mine = self.faces.fetch_add(1, Ordering::Relaxed) + 1;
        self.hub.send(DaemonToStage::SetExpression {
            expression,
            weight: 1.0,
            fade_ms: 150,
        });
        let faces = Arc::clone(&self.faces);
        let hub = self.hub.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(u64::from(hold_ms))).await;
            if faces.load(Ordering::Relaxed) == mine {
                hub.send(DaemonToStage::SetExpression {
                    expression: Expression::Neutral,
                    weight: 1.0,
                    fade_ms: 400,
                });
            }
        });
    }

    fn bubble(&self, text: &str, duration_ms: u32) {
        self.hub.send(DaemonToStage::ShowBubble {
            text: text.to_owned(),
            duration_ms,
        });
    }

    /// Speaks as soon as the conversation is free; `false` if it never was
    /// or there is no voice.
    async fn speak_when_free(&self, text: &str) -> bool {
        let Some(conversation) = self.conversation.get().filter(|c| c.has_voice()) else {
            return false;
        };
        let deadline = Instant::now() + ALARM_PATIENCE;
        loop {
            match conversation.say(text).await {
                Ok(true) => return true,
                Ok(false) if Instant::now() < deadline => tokio::time::sleep(TICK).await,
                Ok(false) => return false,
                Err(err) => {
                    tracing::warn!("cannot speak: {err:#}");
                    return false;
                }
            }
        }
    }

    /// Tells the user something they asked to be told. `false` if there was
    /// neither a stage nor a voice.
    async fn announce(&self, reaction: &Reaction) -> bool {
        if !self.everyday.discretion().may_speak() {
            return self.whispers(reaction);
        }
        self.come_out().await;
        lock(&self.companion).rouse(Now::at(&ZonedDateTime::now()));
        self.wake_up();
        self.show(reaction);
        let line = reaction.line.as_deref().unwrap_or_default();
        self.hub.send(self.notes.message(line, ALARM_BUBBLE_MS));
        let shown = self.hub.connected_stages() > 0 || self.on_device.load(Ordering::Relaxed);
        self.speak_when_free(line).await || shown
    }

    /// Only writes it, from where it is: the user is in a meeting. `false` if
    /// nobody could see that.
    fn whispers(&self, reaction: &Reaction) -> bool {
        let is_here = !self.is_hidden() && self.hub.connected_stages() > 0;
        if !is_here && !self.on_device.load(Ordering::Relaxed) {
            return false;
        }
        if let Some((face, hold_ms)) = reaction.face {
            self.face(face, hold_ms);
        }
        let line = reaction.line.as_deref().unwrap_or_default();
        self.bubble(line, ALARM_BUBBLE_MS);
        true
    }

    /// Tells the user something important about itself.
    pub(crate) async fn tells(&self, line: String) {
        self.announce(&Reaction {
            line: Some(line),
            ..Reaction::default()
        })
        .await;
    }

    async fn ring(&self, alarm: Alarm) -> bool {
        tracing::info!(id = alarm.id, "alarm rings");
        let held = self.everyday.discretion();
        let habit = alarm.habit();
        let (line, is_secret) = {
            let mut companion = lock(&self.companion);
            match habit {
                Some(Habit::Drink) => (companion.words(Topic::HabitDrink), false),
                Some(Habit::Stretch) => (companion.words(Topic::HabitStretch), false),
                None if !held.may_tell_private() && !alarm.text.is_empty() => {
                    (companion.words(Topic::AlarmDiscreet), true)
                }
                None => (
                    alarm.words(&ZonedDateTime::now(), companion.language()),
                    false,
                ),
            }
        };
        let told = self
            .announce(&Reaction {
                stimulus: None,
                face: Some((Expression::Happy, 3000)),
                gesture: Some(match habit {
                    Some(Habit::Stretch) => Gesture::Stretch,
                    _ => Gesture::Wave,
                }),
                line: Some(line.clone()),
            })
            .await;
        if !told {
            tracing::warn!(
                id = alarm.id,
                "nobody there to hear the alarm, trying again"
            );
            lock(&self.companion).put_back_alarm(alarm);
            return false;
        }
        if habit.is_none() {
            self.goes_to_clock();
        }
        // It says so once more when it may: behind the windows, or without its
        // text, it is easy to miss.
        if habit.is_none() && (is_secret || !held.may_speak()) {
            let text = if alarm.text.is_empty() {
                line
            } else {
                alarm.text
            };
            lock(&self.companion).withhold(text);
        }
        if habit == Some(Habit::Drink) && held.may_wander() {
            self.has_a_tea();
        }
        true
    }

    /// Nobody minds if it walks around now.
    pub(crate) fn may_wander(&self) -> bool {
        self.everyday.discretion().may_wander()
    }

    /// Goes to the clock of the taskbar and points at it, if it has time.
    fn goes_to_clock(&self) {
        // Behind the windows it goes where it is seen.
        if self.settings().is_behind {
            return;
        }
        if let Ok(Some(clock)) = self.desktop.taskbar_clock() {
            self.body().joins(clock);
        }
    }

    /// It has just sat down on `window`, which gives way a little under it if
    /// it may move windows.
    pub(crate) fn lands_on(&self, window: WindowId) {
        let Some((runner, settings)) = &self.nudges else {
            return;
        };
        if !settings.get().nudges_windows {
            return;
        }
        let runner = Arc::clone(runner);
        tokio::spawn(async move {
            if let Err(err) = runner.dips(window).await {
                tracing::debug!(%err, "the window does not give way");
            }
        });
    }

    /// Drinks something itself, if it has time.
    fn has_a_tea(&self) {
        if self.pastimes.doing().is_some() || self.lock_stage().busy {
            return;
        }
        let seconds = lock(&self.companion).pastime_length(Activity::Tea);
        let length = Duration::from_secs(seconds.into());
        if let Err(err) = self.pastimes.start(Activity::Tea, length) {
            tracing::debug!(%err, "no tea");
        }
    }

    /// Reminds the user of an appointment; `false` if nobody was there.
    async fn reminds(&self, id: u32, line: String) -> bool {
        tracing::info!(id, "an appointment begins soon");
        let told = self
            .announce(&Reaction {
                face: Some((Expression::Happy, 3000)),
                gesture: Some(Gesture::Wave),
                line: Some(line.clone()),
                ..Reaction::default()
            })
            .await;
        if told {
            self.goes_to_clock();
        }
        if !told {
            self.everyday.put_back(id);
        } else if !self.everyday.discretion().may_speak() {
            lock(&self.companion).withhold(line);
        }
        told
    }

    /// Lives until `shutdown`.
    pub async fn run(self, shutdown: CancellationToken) {
        let mut interval = tokio::time::interval(TICK);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut next_save = Instant::now();
        let mut bell = Bell::new();
        self.tidies_up_at_start().await;
        loop {
            tokio::select! {
                () = shutdown.cancelled() => break,
                _ = interval.tick() => {}
            }
            tokio::select! {
                () = shutdown.cancelled() => break,
                () = self.tick(&mut bell) => {}
            }
            if Instant::now() >= next_save {
                let wait = if self.save().await {
                    SAVE_EVERY
                } else {
                    RETRY_AFTER
                };
                next_save = Instant::now() + wait;
            }
        }
        if let Some((runner, _)) = &self.nudges {
            runner.give_back(true);
        }
        self.puts_icons_back().await;
        self.feel_typing(Now::at(&ZonedDateTime::now()), false);
        self.hear_flashing(false);
        let ears = self.lock_ears().take();
        drop(ears);
        // Shut down before the user was told: it rings after the restart.
        if let Some(alarm) = bell.ringing.take() {
            lock(&self.companion).put_back_alarm(alarm);
        }
        self.save().await;
    }

    async fn tick(&self, bell: &mut Bell) {
        self.comments_on_stunt();
        let now = Now::at(&ZonedDateTime::now());
        // Without idle detection the user counts as there; only touching or
        // talking then counts as an arrival.
        let idle = self.desktop.idle_time().ok();
        {
            let mut companion = lock(&self.companion);
            companion.drift(now);
            if idle.is_some_and(|idle| idle <= ACTIVE_WITHIN) {
                companion.user_active(now);
            }
        }
        let settings = self.settings();
        let held = self.everyday.discretion_at(now.ms);
        lock(&self.companion).set_discreet(!held.may_tell_private());
        lock(&self.companion).set_asks_back(settings.remembers_talks);
        self.everyday.clear_past(now.ms);
        lock(&self.companion).set_may_prank(settings.mischief);
        self.keeps_home(held);
        self.tidies().await;
        let quiet = is_quiet(
            now.minute,
            (settings.quiet_hours.from, settings.quiet_hours.to),
        );
        let is_hidden = self.is_hidden();
        self.feel_typing(now, settings.sees_typing() && !is_hidden);
        self.hear_flashing(settings.notices_flashing && !is_hidden);
        // Put away it does not watch. "Not agreed" would delete the titles.
        if !is_hidden || !settings.keeps_titles() {
            self.keep_titles(now, settings.keeps_titles(), idle).await;
        }
        if !is_hidden || !settings.keeps_songs() {
            self.keep_songs(now, settings.keeps_songs()).await;
        }
        if self.hub.connected_stages() > 0 {
            self.update_menu(now);
        }

        if self.waits_for_voice() {
            return;
        }
        let has_stage = self.hub.connected_stages() > 0;
        if !has_stage && !is_hidden && self.conversation.get().is_none() {
            return; // Nobody could notice anything; alarms wait.
        }
        if Instant::now() >= bell.next {
            let due = lock(&self.companion).take_due_alarm(&ZonedDateTime::now(), quiet);
            if let Some(alarm) = due {
                bell.ringing = Some(alarm.clone());
                if !self.ring(alarm).await {
                    bell.next = Instant::now() + RETRY_AFTER;
                }
                bell.ringing = None;
                return;
            }
            let phase = lock(&self.companion).take_pomodoro(now);
            if let Some(reaction) = phase {
                if held.may_wander() {
                    self.follow_pomodoro();
                }
                self.announce(&reaction).await;
                return;
            }
            if let Some((id, line)) = self.everyday.take_reminder(&ZonedDateTime::now()) {
                if !self.reminds(id, line).await {
                    bell.next = Instant::now() + RETRY_AFTER;
                }
                return;
            }
        }

        if self.is_hidden() {
            self.hear_music(now, false).await;
            return;
        }
        let stage = *self.lock_stage();
        self.percher.knows(stage.stand, settings.is_behind);
        if !stage.close {
            self.lock_near().leaves();
        }
        if self.is_talking() {
            self.lock_initiative().attention(now.ms);
        }
        if let Some((runner, _)) = &self.nudges {
            runner.give_back(false);
        }
        if !held.may_begin() {
            self.hear_music(now, false).await;
            // What it was doing may end, but without a word.
            let _ = self.pastimes.tick();
            return;
        }
        if self.recess.runs() {
            return;
        }
        if has_stage && !self.is_talking() {
            let asks = lock(&self.companion).take_check_in(now);
            if let Some(reaction) = asks {
                self.react(reaction);
                return;
            }
        }
        let dances = settings.dances_along
            && has_stage
            && !quiet
            && !self.desktop.is_fullscreen_active().unwrap_or(false);
        self.hear_music(now, dances).await;
        self.wake_up();
        let stretch = self.lock_senses().typing.stretch_ms(now.ms);
        let works = self.pastimes.doing() == Some(Activity::Work);
        if self
            .lock_senses()
            .types_along
            .leaves(now.ms, stretch, works)
        {
            self.pastimes.stop();
        }
        if let Some(reaction) = self.pastimes.tick() {
            if !quiet {
                self.react(reaction);
            }
            return;
        }
        // Nothing of its own while the user guesses what it acts.
        if self.has_visitor.load(Ordering::Relaxed) || self.acts_charades() {
            return;
        }
        // Before it could fall asleep: a gamepad does not count as activity.
        if self.watch_game(settings.watches_games && has_stage && !quiet, stage) {
            let is_watching = self.pastimes.doing() == Some(Activity::Watch);
            if is_watching && settings.talks_about_games() {
                self.comment_on_game();
            }
            return;
        }
        // To bed it would have to walk.
        let may_sleep = held.may_wander() || lock(&self.companion).is_asleep();
        if has_stage && !stage.busy && may_sleep && self.sleep_or_wake(now, quiet, idle) {
            return;
        }
        let is_up = self.percher.is_peeking();
        let (greets, tells) = {
            let now = Instant::now();
            let mut notices = self.lock_notices();
            let greets = is_up && !notices.greeted;
            notices.greeted = is_up;
            let tells = greets && notices.next_greeting.is_none_or(|next| now >= next);
            if tells {
                notices.next_greeting = Some(now + PEEKS_SILENTLY_FOR);
            }
            (greets, tells)
        };
        if greets {
            self.glance(LookTarget::User, PEEK_FOR);
            if tells {
                let reaction = lock(&self.companion).peeking();
                self.react(reaction);
            }
            return;
        }
        let goes_behind = has_stage && settings.is_behind && held.may_wander();
        if goes_behind && self.comes_into_sight(stage) {
            return;
        }
        if has_stage && held.may_wander() && self.seek_attention(now) {
            return;
        }
        if self.is_talking() || stage.busy || self.desktop.is_fullscreen_active().unwrap_or(false) {
            // Face to face it always counts as busy.
            let is_seen = has_stage && idle.is_none_or(|idle| idle < AWAY);
            if stage.close && is_seen {
                self.stirs_close(now, quiet, stage.at_ease && !self.is_talking());
            }
            return;
        }
        let is_busy = idle.is_none_or(|idle| idle < BUSY) && !lock(&self.companion).is_asleep();
        let may_look = has_stage && !quiet && held.may_begin();
        self.look_over_shoulder(now, settings.looks_freely(), may_look && is_busy);
        let lively = has_stage && self.may_be_lively(now);
        let seen = self.notice_windows(
            lively && idle.is_none_or(|idle| idle < AWAY),
            settings.sees_titles() && held.may_tell_private(),
        );
        let (scene, song) = self.hear_song(seen).await;
        // With idle detection it knows whether anybody is there to be greeted.
        let is_there = idle.is_none() || lock(&self.companion).user_present(now);
        let news = if is_there {
            let Some(news) = self.news_for_greeting(now) else {
                return;
            };
            news
        } else {
            News::default()
        };
        // In the quiet hours it answers and greets without a sound, but starts
        // nothing.
        if quiet {
            let joy = lock(&self.companion).take_granted();
            if let Some(joy) = joy {
                self.react(joy);
                return;
            }
            let withheld = if is_there && has_stage {
                lock(&self.companion).take_withheld()
            } else {
                None
            };
            if let Some(withheld) = withheld {
                self.greets_quietly(&withheld);
                return;
            }
            // Without a figure nobody would see it.
            let may_greet = is_there && has_stage;
            let greeting = may_greet
                .then(|| {
                    let mut companion = lock(&self.companion);
                    companion
                        .take_greeting(now, &news)
                        .or_else(|| companion.take_late(now))
                })
                .flatten();
            if let Some(greeting) = greeting {
                self.greets_quietly(&greeting);
            }
            return;
        }
        let (drive, mood) = {
            let engine = self.lock_mood();
            (engine.initiative_drive(), engine.snapshot().label)
        };
        let typing = self.lock_senses().typing.is_typing(now.ms);
        let doing = self.pastimes.doing();
        // Behind the windows nobody would see where it points.
        let may_go = has_stage && !settings.is_behind && held.may_wander();
        let can_wait = self.pastimes.can_wait();
        if may_go && is_there && !typing && can_wait && self.points_at_flashing().await {
            return;
        }
        let mut every = settings.rests_every();
        if !has_stage || !held.may_wander() {
            every.moves = 0;
        }
        if !has_stage {
            every.eyes = 0;
        }
        let mut rests = None;
        let mut found = None;
        let (reaction, idea) = {
            let mut companion = lock(&self.companion);
            if !is_there {
                return;
            }
            companion.set_mood(mood);
            let mut reaction = companion
                .take_granted()
                .or_else(|| companion.take_withheld())
                .or_else(|| companion.take_greeting(now, &news))
                .or_else(|| companion.take_level_up())
                .or_else(|| companion.take_skill_up())
                .or_else(|| companion.take_occasion(now))
                .or_else(|| companion.take_late(now));
            // Whoever types is thinking.
            if reaction.is_none() && !typing {
                let evening = settings.evening_chat && has_stage;
                let closes_at = if has_stage { settings.closes_at } else { 0 };
                reaction = companion
                    .take_closing(now, closes_at)
                    .or_else(|| {
                        evening
                            .then(|| companion.take_evening(now, settings.quiet_hours.from))
                            .flatten()
                    })
                    .or_else(|| {
                        let may_find = settings.finds;
                        (settings.daily && has_stage && doing.is_none())
                            .then(|| {
                                companion
                                    .take_month(now)
                                    .or_else(|| companion.take_daily(now, may_find))
                            })
                            .flatten()
                    })
                    .inspect(|_| companion.wants_something(now))
                    .or_else(|| companion.take_break_hint(now, every));
                if reaction.is_none() {
                    rests = companion.take_rests(now, every);
                }
                if reaction.is_none() && rests.is_none() && !companion.has_reminded(now) {
                    reaction = companion
                        .take_complaint(now)
                        .or_else(|| companion.take_rematch(now))
                        .or_else(|| companion.take_need(now))
                        .or_else(|| companion.take_wish(now));
                    if reaction.is_some() {
                        companion.wants_something(now);
                    }
                }
                let looks = settings.finds && has_stage && doing.is_none();
                if looks
                    && reaction.is_none()
                    && rests.is_none()
                    && !companion.has_reminded(now)
                    && let Some((find, says)) = companion.take_find(now)
                {
                    found = Some(find);
                    reaction = Some(says);
                }
                if looks && settings.keepsakes && reaction.is_none() && rests.is_none() {
                    reaction = companion.take_piece(now);
                }
                let is_free = reaction.is_none() && rests.is_none();
                if is_free && lively && doing != Some(Activity::Sleep) {
                    reaction = companion
                        .take_open_question(now)
                        .or_else(|| companion.take_thought(now));
                }
            }
            if let Some(Rests {
                moves: false,
                eyes: false,
                ..
            }) = rests
            {
                reaction = Some(companion.drinks_along());
                rests = None;
            }
            let has_time =
                reaction.is_none() && rests.is_none() && has_stage && !typing && doing.is_none();
            let idea = has_time.then(|| companion.take_idle(now, drive)).flatten();
            (reaction, idea)
        };
        if let Some(find) = found {
            tracing::info!(?find, "found something");
            self.hub.send(DaemonToStage::ShowFind { find });
        }
        if let Some(rests) = rests {
            self.takes_break(rests, false);
            return;
        }
        let may_mention = reaction.is_none() && lively && !typing && held.may_tell_private();
        if let Some(reaction) = reaction {
            self.react(reaction);
        } else if let Some(reaction) = self.mention_song(may_mention).await {
            // The user agreed that the model knows: they may answer it.
            self.react(reaction);
            return;
        } else if let Some(topic) = self
            .look_at_computer(now, settings.notices_computer)
            .or_else(|| self.remark(now, scene, lively && !typing))
        {
            if topic == Topic::BatteryLow {
                // Its icon is beside the clock.
                self.goes_to_clock();
            }
            let song = song.filter(|_| topic == Topic::SeeMusic);
            self.remark_on(song, Topic::SeeSong, topic);
            return;
        } else if let Some(stir) = self.mention_weather(now, lively && !typing) {
            let reaction = lock(&self.companion).remarks(stir.topic);
            self.react(Reaction {
                face: Some((stir.face, FEELS_MS)),
                gesture: doing.is_none().then_some(stir.gesture),
                ..reaction
            });
            return;
        }
        if doing.is_some() {
            return;
        }
        if let Some(stir) = self.feel_weather(now, lively && !typing) {
            self.show(&Reaction {
                face: Some((stir.face, FEELS_MS)),
                gesture: Some(stir.gesture),
                ..Reaction::default()
            });
            return;
        }
        if lively && held.may_wander() && self.lock_senses().types_along.joins(now.ms, stretch) {
            // Until the user stops, or an hour at most.
            self.body().works_along(Duration::from_secs(3600));
            return;
        }
        if self.percher.take_time_over() {
            if let Err(err) = self.explore(true, None) {
                tracing::debug!(%err, "hops down instead");
                self.percher.leave();
            }
            return;
        }
        if let Some(idea) = idea
            && self.act(idea.action, stage, lively).await
        {
            lock(&self.companion).did(idea);
        }
    }

    /// The user plays this game, which fills that monitor, or none.
    pub fn sees_game(&self, game: Option<(WindowId, ScreenRect)>) {
        let mut senses = self.lock_senses();
        if senses.game.map(|g| g.1) != game.map(|g| g.1) {
            senses.made_way = false;
        }
        if game.is_none() {
            senses.next_comment = None;
            senses.comments.clear();
        }
        senses.game = game;
    }

    /// There is a model on this machine that can see.
    pub fn gets_eyes(&self, eyes: Eyes) {
        let _ = self.eyes.set(eyes);
    }

    /// What it can tell in the greeting that is due; `None` while it still
    /// looks for that. It looks in the background, so nothing waits for it.
    fn news_for_greeting(&self, now: Now) -> Option<News> {
        let mut pending = self.news.lock().unwrap_or_else(PoisonError::into_inner);
        let wants = lock(&self.companion).greeting_due(now).unwrap_or_default();
        let may_tell = self.everyday.discretion_at(now.ms).may_tell_private();
        let settings = self.settings();
        let hours = (settings.quiet_hours.from, settings.quiet_hours.to);
        // In the quiet hours it is only written: no time for a question.
        let asks_back = wants.past
            && may_tell
            && !is_quiet(now.minute, hours)
            && lock(&self.companion).has_due_topic(now);
        let wants = Wants {
            past: wants.past && may_tell && !asks_back,
            day: wants.day && may_tell && settings.morning_summary,
            ..wants
        };
        if wants == Wants::default() {
            *pending = None;
            return Some(News {
                asks_back,
                ..News::default()
            });
        }
        if let Some(answer) = pending.as_mut() {
            let news = match answer.try_recv() {
                Ok(news) => news,
                Err(oneshot::error::TryRecvError::Empty) => return None,
                Err(oneshot::error::TryRecvError::Closed) => News::default(),
            };
            *pending = None;
            return Some(news);
        }
        let (tell, answer) = oneshot::channel();
        *pending = Some(answer);
        let life = self.clone();
        tokio::spawn(async move {
            let (weather, past) = tokio::join!(
                async {
                    let look = tokio::time::timeout(LOOKS_OUT_FOR, life.looks_out(now));
                    look.await.ok().flatten()
                },
                async {
                    let think = tokio::time::timeout(THINKS_BACK_FOR, life.thinks_back(now));
                    think.await.ok().flatten()
                },
            );
            let _ = tell.send(News {
                weather: weather.filter(|_| wants.weather),
                past: past.filter(|_| wants.past),
                day: wants
                    .day
                    .then(|| life.everyday.day_ahead(&ZonedDateTime::now())),
                asks_back,
            });
        });
        None
    }

    /// The weather for a greeting, if the user named a place.
    async fn looks_out(&self, now: Now) -> Option<Topic> {
        if !self.weather.has_place() {
            return None;
        }
        let report = match self.weather.report().await {
            Ok(report) => report,
            Err(err) => {
                tracing::debug!("a greeting without the weather: {err}");
                return None;
            }
        };
        let topic = report.greets(now.hour().into());
        // Said once is enough for the day.
        if report.today.stirs().is_some() && report.today.sky == report.sky {
            self.lock_senses().feels_at = Some(now.ms + FEELS_EVERY_MS);
            // The day of the figure begins later than that of the weather.
            let today = ZonedDateTime::now().date();
            self.weather.thought_about(today).await;
        }
        topic
    }

    /// A sentence about what they talked about on the days before, if it may
    /// remember that and has a language model. Gives way if the user talks.
    async fn thinks_back(&self, now: Now) -> Option<String> {
        let settings = self.settings();
        let memory = self.memory.clone().filter(|_| settings.remembers_talks)?;
        let conversation = self.conversation.get()?;
        let llm = conversation.llm()?;
        let pages = lock(&self.companion)
            .state()
            .journal
            .pages()
            .map(|page| (page.day, page.text.clone()))
            .collect();
        let talks = async {
            while !conversation.is_busy() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        let language = settings.figure_language;
        let sentence = tokio::select! {
            biased;
            () = talks => return None,
            sentence = recollection::picks_up(llm.as_ref(), memory, pages, now.day, language) => {
                sentence
            }
        };
        // It pushed the usual prompt out of the server's cache.
        let again = Arc::clone(conversation);
        tokio::spawn(async move { again.warm_up().await });
        sentence.unwrap_or_else(|err| {
            tracing::debug!("a greeting without the language model: {err:#}");
            None
        })
    }

    /// Greets in the quiet hours: one sees it, but hears nothing.
    fn greets_quietly(&self, greeting: &Reaction) {
        self.show(greeting);
        if let Some(line) = &greeting.line {
            self.hub.send(self.notes.message(line, bubble_ms(line)));
        }
    }

    /// The game to say something about, if it is time, and what it said before.
    fn game_to_comment(&self) -> Option<(WindowId, Vec<String>)> {
        if self.is_talking() {
            return None;
        }
        let time = Instant::now();
        let mut senses = self.lock_senses();
        let (window, _) = senses.game?;
        if time < *senses.next_comment.get_or_insert(time + FIRST_COMMENT) {
            return None;
        }
        let roll = lock(&self.companion).roll();
        senses.next_comment = Some(time + COMMENTS_EVERY.mul_f32(1.0 + roll));
        Some((window, senses.comments.clone()))
    }

    /// Now and then says something about the game it watches. The picture goes
    /// to the model on this machine and is dropped; neither the diary nor the
    /// conversation hears of the words.
    fn comment_on_game(&self) {
        let Some(eyes) = self.eyes.get().filter(|e| e.are_open()).cloned() else {
            return;
        };
        let Some((window, said)) = self.game_to_comment() else {
            return;
        };
        let life = self.clone();
        tokio::spawn(async move {
            match life.look_at_game(&eyes, window, &said).await {
                Ok(Some(line)) => life.says_about_game(line),
                Ok(None) => {}
                Err(err) => tracing::debug!("says nothing about the game: {err:#}"),
            }
        });
    }

    /// Now and then it looks what the user is doing and says something about
    /// it. Only with full access (`is_free`); the picture goes to the model on
    /// this machine and is dropped.
    fn look_over_shoulder(&self, now: Now, is_free: bool, may: bool) {
        let mut senses = self.lock_senses();
        if !is_free {
            senses.next_look = None;
            return;
        }
        let time = Instant::now();
        let is_time = time >= *senses.next_look.get_or_insert(time + FIRST_LOOK);
        // Whoever types is thinking.
        if !is_time || !may || senses.typing.is_typing(now.ms) {
            return;
        }
        let Some(eyes) = self.eyes.get().filter(|e| e.are_open()).cloned() else {
            return;
        };
        let (wait, roll) = {
            let mut companion = lock(&self.companion);
            (companion.roll(), companion.roll())
        };
        senses.next_look = Some(time + LOOKS_EVERY.mul_f32(1.0 + wait));
        let said = senses.said_of_work.clone();
        drop(senses);
        let life = self.clone();
        tokio::spawn(async move {
            match life.look_at_work(&eyes, roll, &said).await {
                Ok(Some(line)) => life.says_about_work(line),
                Ok(None) => {}
                Err(err) => tracing::debug!("says nothing about the user's work: {err:#}"),
            }
        });
    }

    async fn look_at_work(
        &self,
        eyes: &Eyes,
        roll: f32,
        said: &[String],
    ) -> anyhow::Result<Option<String>> {
        let desktop = Arc::clone(&self.desktop);
        let look = move || {
            anyhow::ensure!(
                desktop.capabilities().capture,
                "no pictures without a question"
            );
            let is_full = graphics_memory().is_none_or(|m| is_short(m, 0));
            anyhow::ensure!(!is_full, "the graphics card is full");
            let capture = |glance| match glance {
                Glance::Window(id) => desktop.capture_window(id),
                Glance::Screen => desktop.capture_screen(),
            };
            Ok(glimpse(|| desktop.get_visible_windows(), capture, roll)?)
        };
        let Some((glance, picture)) = tokio::task::spawn_blocking(look).await?? else {
            return Ok(None);
        };
        anyhow::ensure!(!is_dark(&picture.rgb), "the picture is dark");
        let language = lock(&self.companion).language();
        let question = question_about_work(language.of_prompts(), glance, said);
        let answer = eyes.look(View::Work, picture, &question, language).await?;
        Ok(comment(&answer))
    }

    fn says_about_work(&self, line: String) {
        // Something may have changed while it was thinking.
        let may = self.settings().looks_freely() && self.everyday.discretion().may_begin();
        if !may || self.is_talking() {
            return;
        }
        note_said(&mut self.lock_senses().said_of_work, &line);
        // The user may want to answer, so the conversation knows of it.
        self.react(Reaction {
            line: Some(line),
            ..Reaction::default()
        });
    }

    async fn look_at_game(
        &self,
        eyes: &Eyes,
        window: WindowId,
        said: &[String],
    ) -> anyhow::Result<Option<String>> {
        let desktop = Arc::clone(&self.desktop);
        let picture = tokio::task::spawn_blocking(move || {
            // The game goes first, also if the card does not tell.
            let is_full = graphics_memory().is_none_or(|m| is_short(m, 0));
            anyhow::ensure!(!is_full, "the graphics card is full");
            Ok(desktop.capture_window(window)?)
        })
        .await??;
        // Some games let nobody take a picture.
        anyhow::ensure!(!is_dark(&picture.rgb), "the picture is dark");
        let language = lock(&self.companion).language();
        let question = question_about_game(language.of_prompts(), said);
        let answer = eyes.look(View::Game, picture, &question, language).await?;
        Ok(comment(&answer))
    }

    fn says_about_game(&self, line: String) {
        let is_watching = self.pastimes.doing() == Some(Activity::Watch);
        if !is_watching || !self.settings().talks_about_games() || self.is_talking() {
            return;
        }
        {
            let mut senses = self.lock_senses();
            note_said(&mut senses.comments, &line);
        }
        let reaction = Reaction {
            line: Some(line),
            ..Reaction::default()
        };
        self.react_with(reaction, false);
    }

    /// Watches the game of the user from another monitor; `true` while it does. On the one with the game it would be in the way.
    fn watch_game(&self, may: bool, stage: StageView) -> bool {
        /// So long it rests from something else before it sits down.
        const SETTLES: Duration = Duration::from_secs(5);
        let is_watching = self.pastimes.doing() == Some(Activity::Watch);
        let mut senses = self.lock_senses();
        let Some((_, game)) = senses.game.filter(|_| may) else {
            drop(senses);
            if is_watching {
                self.pastimes.stop();
            }
            return false;
        };
        if is_watching {
            return true;
        }
        let time = Instant::now();
        let has_time = self.pastimes.doing().is_none() && !stage.busy && !stage.one_leg;
        if !has_time || self.is_talking() || lock(&self.companion).is_asleep() {
            senses.next_watch = Some(time + SETTLES);
            return false;
        }
        if senses.next_watch.is_some_and(|next| time < next) {
            return false;
        }
        let Some(stand) = stage.stand else {
            return false;
        };
        let place = place_to_watch(&self.percher.screens(), game, stand.at);
        let way = match place {
            Place::Nowhere => return false,
            Place::Here => {
                drop(senses);
                let middle = ScreenPoint::new(game.x + game.width / 2, game.y + game.height / 2);
                let seconds = lock(&self.companion).pastime_length(Activity::Watch);
                self.pastimes
                    .watch(middle, Duration::from_secs(u64::from(seconds)));
                return true;
            }
            // Whoever put it there wants it there, or there is no way.
            Place::Over(_) if senses.made_way => return false,
            Place::Over(_) if !self.everyday.discretion().may_wander() => return false,
            Place::Over(way) => way,
        };
        senses.made_way = true;
        senses.next_watch = Some(time + SETTLES);
        drop(senses);
        self.percher.leave();
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: way,
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX,
        });
        true
    }

    /// Gets its laptop for work and puts it away for the break.
    fn follow_pomodoro(&self) {
        let left = {
            let companion = lock(&self.companion);
            let pomodoro = companion.state().pomodoro.as_ref();
            pomodoro
                .filter(|p| p.phase == Phase::Work)
                .map(|p| p.minutes_left(Now::at(&ZonedDateTime::now()).ms))
        };
        match left.and_then(|minutes| u64::try_from(minutes).ok()) {
            Some(minutes) => self.body().works_along(Duration::from_secs(minutes * 60)),
            None => self.body().stops_work(),
        }
    }

    /// The weather of the day, if that is worth a word. It looks out once a
    /// day, while the user is there; what it sees comes a little later.
    fn mention_weather(&self, now: Now, may_talk: bool) -> Option<Stir> {
        if !may_talk || now.minute >= EVENING {
            return None;
        }
        let today = ZonedDateTime::now().date();
        let seen = self.lock_senses().sky.take();
        // What it did not get to say yesterday is no news any more.
        if let Some((_, stir)) = seen.filter(|(day, _)| *day == today) {
            self.lock_senses().feels_at = Some(now.ms + FEELS_EVERY_MS);
            return Some(stir);
        }
        if self.weather.is_curious(today) {
            let life = self.clone();
            tokio::spawn(async move {
                match life.weather.report().await {
                    Ok(report) => {
                        let stir = report.today.stirs();
                        life.lock_senses().sky = stir.map(|stir| (today, stir));
                        life.weather.thought_about(today).await;
                    }
                    Err(err) => tracing::debug!("no weather: {err}"),
                }
            });
        }
        None
    }

    /// Now and then one sees by day how the weather feels, without a word and
    /// without asking for it again.
    fn feel_weather(&self, now: Now, may: bool) -> Option<Stir> {
        if !may || now.minute >= EVENING {
            return None;
        }
        let stir = self.weather.feels(ZonedDateTime::now().date())?;
        let mut senses = self.lock_senses();
        let is_time = senses.feels_at.is_some_and(|at| now.ms >= at);
        if is_time || senses.feels_at.is_none() {
            senses.feels_at = Some(now.ms + FEELS_EVERY_MS);
        }
        is_time.then_some(stir)
    }

    /// What it says about what the user does, if anything.
    fn remark(&self, now: Now, scene: Option<Scene>, may_talk: bool) -> Option<Topic> {
        let mut senses = self.lock_senses();
        let seen = senses.watcher.sees(now.ms, scene, may_talk);
        seen.or_else(|| (may_talk && senses.typing.take_long(now.ms)).then_some(Topic::TypingLong))
    }

    /// Lies down or gets up when it is time; `true` while it sleeps or if
    /// something changed.
    fn sleep_or_wake(&self, now: Now, quiet: bool, idle: Option<Duration>) -> bool {
        if !self.is_talking() {
            let idle_ms = idle.map_or(0, |i| i64::try_from(i.as_millis()).unwrap_or(i64::MAX));
            let slumber = lock(&self.companion).take_slumber(now, quiet, idle_ms);
            match slumber {
                Some(Slumber::Begins(words)) => {
                    if self.percher.is_peeking() {
                        self.percher.leave();
                    }
                    if let Err(err) = self.pastimes.start(Activity::Sleep, Duration::ZERO) {
                        tracing::debug!(%err, "cannot sleep");
                    }
                    if let Some(reaction) = words {
                        self.react(reaction);
                    }
                    return true;
                }
                Some(Slumber::Ends(reaction)) => {
                    self.react(reaction);
                    return true;
                }
                None => {}
            }
        }
        lock(&self.companion).is_asleep()
    }

    /// Does what it feels like; `false` if it came to nothing.
    async fn act(&self, action: IdleAction, stage: StageView, lively: bool) -> bool {
        let instead = |gesture| {
            self.hub.send(DaemonToStage::PlayGesture { gesture });
            false
        };
        let held = self.everyday.discretion();
        match action {
            // There is no room for that up there.
            IdleAction::Gesture(Gesture::Handstand) if !lively || self.percher.is_sitting() => {
                false
            }
            IdleAction::Gesture(gesture) => {
                self.hub.send(DaemonToStage::PlayGesture { gesture });
                if let Some(noise) = Noise::with(gesture) {
                    self.makes(noise);
                }
                true
            }
            // It stays where it is.
            action if !held.may_wander() && action != IdleAction::Watch => false,
            // It would say what the icon is called.
            IdleAction::Icon if !held.may_tell_private() => instead(Gesture::Clap),
            IdleAction::Icon if lively && !self.percher.is_sitting() => {
                match self.play_with_icon().await {
                    Ok(()) => true,
                    Err(why) => {
                        tracing::debug!(why, "claps instead");
                        instead(Gesture::Clap)
                    }
                }
            }
            IdleAction::Icon => instead(Gesture::Clap),
            // There a window could be before it.
            IdleAction::PeekFromCorner if self.settings().is_behind => false,
            IdleAction::PeekFromCorner if lively && !self.percher.is_sitting() => {
                self.peek_from_corner();
                true
            }
            IdleAction::PeekFromCorner => false,
            IdleAction::Prank(prank) => match self.prank(prank).await {
                Ok(()) => true,
                Err(why) => {
                    tracing::debug!(why, ?prank, "no prank");
                    false
                }
            },
            IdleAction::Watch => {
                if lively {
                    self.watch();
                }
                lively
            }
            IdleAction::ComeCloser if lively && !self.percher.is_sitting() => {
                self.come_closer(stage);
                true
            }
            IdleAction::ComeCloser => {
                instead(Gesture::Wave);
                true
            }
            IdleAction::Pastime { activity, seconds } => self.pass_time(activity, seconds),
            IdleAction::Stroll { .. } | IdleAction::Sit { .. } | IdleAction::Lounge { .. }
                if self.percher.is_sitting() =>
            {
                /// Now and then it changes the window instead of getting down.
                const HOPS: f32 = 0.35;
                const STAYS: Duration = Duration::from_secs(150);
                if lock(&self.companion).roll() < HOPS {
                    match self.percher.hop(STAYS) {
                        Ok(window) => {
                            tracing::info!(window = %window.id, "jumps to another window");
                            return true;
                        }
                        Err(err) => tracing::debug!(%err, "no window to jump to"),
                    }
                }
                match self.explore(false, None) {
                    Ok(_) => true,
                    Err(err) => {
                        tracing::debug!(%err, "comfortable where it is");
                        false
                    }
                }
            }
            IdleAction::Sit { share, seconds } => self.sit_down(share, seconds),
            IdleAction::Lounge { how, seconds } if !self.is_seen_there(how, stage) => {
                tracing::debug!(?how, "looks over a window instead");
                self.look_over(seconds)
            }
            IdleAction::Lounge { how, seconds } => {
                match self.lounge(how, Duration::from_secs(u64::from(seconds))) {
                    Ok(_) => {
                        tracing::info!(?how, seconds, "gets comfortable");
                        true
                    }
                    Err(err) => {
                        tracing::debug!(%err, ?how, "sits down instead");
                        self.sit_down(0.5, seconds)
                    }
                }
            }
            IdleAction::Stroll { share } => {
                let target = stage.point(share);
                let Some(target) = target.and_then(|to| self.goes_in_sight(to, stage)) else {
                    return false;
                };
                self.hub.send(DaemonToStage::MoveAvatar {
                    action_id: 0,
                    target,
                    locomotion: Locomotion::Walk,
                    speed_px_per_s: STROLL_SPEED_PX,
                });
                true
            }
        }
    }

    /// Starts a pastime by itself, sometimes with a word about it.
    fn pass_time(&self, activity: Activity, seconds: u16) -> bool {
        /// It does not announce everything.
        const TELLS: f32 = 0.35;
        let length = Duration::from_secs(u64::from(seconds));
        if let Err(err) = self.pastimes.start(activity, length) {
            tracing::debug!(%err, ?activity, "nothing to do that with");
            return false;
        }
        let words = {
            let mut companion = lock(&self.companion);
            if activity == Activity::Sleep {
                companion.lie_down(Now::at(&ZonedDateTime::now()));
            }
            let tells = companion.roll() < TELLS;
            tells.then(|| companion.remarks(Pastime::of(activity).begins))
        };
        if let Some(reaction) = words {
            self.react(reaction);
        }
        true
    }

    /// Walks around on its window; how it gets down is up to its mood, or
    /// `wanted`. `must`: it does not stay.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn explore(
        &self,
        must: bool,
        wanted: Option<Descent>,
    ) -> Result<Option<Descent>, PerchError> {
        self.body().explore(must, wanted)
    }

    /// Lies down on a window or the floor, or leans against a window for `stay`.
    /// Returns the title of the window.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn lounge(&self, how: Lounge, stay: Duration) -> Result<String, PerchError> {
        self.body().lounge(how, stay)
    }

    /// Climbs onto a window with a ladder and sits there for `stay`. Returns
    /// the title of the window.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn climb_ladder(&self, stay: Duration) -> Result<String, PerchError> {
        self.body().climb_ladder(Onto::Any, stay)
    }

    /// Pulls itself up behind a window and looks over it.
    fn look_over(&self, seconds: u16) -> bool {
        let roll = lock(&self.companion).roll();
        match self
            .percher
            .peek(roll, Duration::from_secs(u64::from(seconds)))
        {
            Ok(window) => {
                tracing::info!(window = %window.id, seconds, "looks over a window");
                true
            }
            Err(err) => {
                tracing::debug!(%err, "no window to look over");
                false
            }
        }
    }

    /// Sits down on a window or looks over it, or stretches if there is none to
    /// sit on.
    fn sit_down(&self, share: f32, seconds: u16) -> bool {
        let stay = Duration::from_secs(u64::from(seconds));
        // Behind the windows its legs would be covered up there.
        if self.settings().is_behind {
            return self.look_over(seconds);
        }
        if lock(&self.companion).roll() < LOOKS_OVER && self.look_over(seconds) {
            return true;
        }
        if lock(&self.companion).roll() < TAKES_LADDER
            && let Ok(window) = self.climb_ladder(stay)
        {
            tracing::info!(window, seconds, "climbs a ladder");
            return true;
        }
        match self.percher.sit(None, share, stay) {
            Ok(window) => {
                tracing::info!(window = %window.id, seconds, "sits down on a window");
                true
            }
            Err(err) => {
                tracing::debug!(%err, "nowhere to sit");
                self.hub.send(DaemonToStage::PlayGesture {
                    gesture: Gesture::Stretch,
                });
                false
            }
        }
    }

    /// Stores the state if it changed; `false` on failure.
    async fn save(&self) -> bool {
        let Some(memory) = self.memory.clone() else {
            return true;
        };
        let Some(state) = lock(&self.companion).take_unsaved() else {
            return true;
        };
        let stored = tokio::task::spawn_blocking(move || store(memory.as_ref(), &state)).await;
        let error = match stored {
            Ok(Ok(())) => return true,
            Ok(Err(err)) => format!("{err:#}"),
            Err(err) => err.to_string(),
        };
        tracing::warn!(%error, "cannot store the companion state");
        lock(&self.companion).mark_unsaved();
        false
    }
}

fn store(memory: &dyn MemoryStore, state: &CompanionState) -> anyhow::Result<()> {
    memory.set_fact(STATE_KEY, &serde_json::to_string(state)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan as _;
    use nudgeling_brain::companion::alarms::{AlarmWish, ClockTime};
    use nudgeling_brain::companion::play::Prank;
    use nudgeling_brain::memory::SqliteMemoryStore;
    use nudgeling_brain::mood::Personality;
    use nudgeling_desktop::MockDesktop;
    use nudgeling_protocol::WindowId;

    fn life(desktop: Arc<MockDesktop>, memory: Arc<dyn MemoryStore>) -> Life {
        let companion = load_companion(Some(memory.as_ref()), Temperament::Curious, 3);
        Life::new(
            desktop,
            StageHub::new(),
            Arc::new(Mutex::new(DefaultMoodEngine::new(
                Personality::default(),
                1,
            ))),
            Some(memory),
            Arc::default(),
            companion,
        )
    }

    fn memory() -> Arc<dyn MemoryStore> {
        Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"))
    }

    #[tokio::test]
    async fn state_survives_a_restart() {
        let memory = memory();
        let first = life(Arc::new(MockDesktop::new()), Arc::clone(&memory));
        first.touched(TouchKind::Tap, TouchZone::Head, false);
        lock(first.companion())
            .add_alarm(AlarmWish::in_minutes(5), "Tee", &ZonedDateTime::now())
            .expect("alarm");
        let before = lock(first.companion()).state().clone();
        assert!(first.save().await);

        let second = life(Arc::new(MockDesktop::new()), memory);
        assert_eq!(*lock(second.companion()).state(), before);
        assert!(before.bond.points > 0);
    }

    fn window(id: u64, x: i32, foreground: bool) -> WindowInfo {
        WindowInfo {
            id: WindowId(id),
            title: format!("w{id}"),
            app_id: "test".into(),
            process_id: 1,
            rect: ScreenRect::new(x, 100, 500, 400),
            is_maximized: false,
            is_foreground: foreground,
        }
    }

    #[tokio::test]
    async fn moved_icons_find_their_way_home_after_a_crash() {
        let icon = |id: &str, x: i32| DesktopIcon {
            id: id.into(),
            name: id.into(),
            rect: ScreenRect::new(x, 10, 48, 48),
            is_recycle_bin: false,
        };
        let desktop = Arc::new(MockDesktop::new());
        // They were swapped when the program ended, and noted before.
        desktop.set_icons(vec![icon("a", 200), icon("b", 0)], false);
        let memory = memory();
        let noted = r#"[{"id":"a","from":{"x":0,"y":10},"to":{"x":200,"y":10}},
            {"id":"b","from":{"x":200,"y":10},"to":{"x":0,"y":10}}]"#;
        memory.set_fact("moved_icons", noted).expect("fact");
        let life = life(Arc::clone(&desktop), Arc::clone(&memory));
        life.tidies_up_at_start().await;
        let home = vec![icon("a", 0), icon("b", 200)];
        assert_eq!(desktop.desktop_icons().expect("icons"), home);
        assert!(!life.puts_icons_back().await, "nothing left to do");
        let left = memory.get_fact("moved_icons").expect("fact");
        assert_eq!(left.as_deref(), Some("[]"));
        assert_eq!(
            life.may_prank(),
            Err("the user has not allowed pranks in the settings")
        );
        let refused = life.prank(Prank::Icons).await;
        assert!(refused.is_err());
        assert_eq!(desktop.desktop_icons().expect("icons"), home);
    }

    #[tokio::test]
    async fn weather_is_felt_now_and_then_and_old_news_is_dropped() {
        use crate::weather::{Day, Sky};
        let frost = Day {
            sky: Sky::Clear,
            low: -9,
            high: -2,
        };
        let stir = frost.stirs().expect("cold");
        assert_eq!(stir.gesture, Gesture::Shiver);
        let memory = Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let life = life(Arc::new(MockDesktop::new()), memory);
        let life = life.with_weather(Weather::knowing(frost));
        let at = |minutes: i64, minute| Now {
            ms: minutes * 60_000,
            minute,
            ..Now::at(&ZonedDateTime::now())
        };
        assert_eq!(life.feel_weather(at(0, 600), true), None, "not at once");
        assert_eq!(life.feel_weather(at(46, 600), false), None, "typing");
        assert_eq!(life.feel_weather(at(46, EVENING), true), None);
        assert_eq!(life.feel_weather(at(46, 600), true), Some(stir));
        assert_eq!(life.feel_weather(at(47, 600), true), None);

        let today = ZonedDateTime::now().date();
        life.weather.thought_about(today).await;
        life.lock_senses().sky = Some((today, stir));
        assert_eq!(life.mention_weather(at(48, 600), true), Some(stir));
        assert_eq!(life.mention_weather(at(49, 600), true), None, "once");
        let yesterday = today.yesterday().expect("day");
        life.lock_senses().sky = Some((yesterday, stir));
        assert_eq!(life.mention_weather(at(50, 600), true), None);
    }

    #[tokio::test]
    async fn a_song_on_a_video_page_is_music() {
        let desktop = Arc::new(MockDesktop::new());
        let life = life(Arc::clone(&desktop), memory());
        let ask = async |title: &str| {
            desktop.insert_window(WindowInfo {
                title: title.into(),
                ..window(1, 0, true)
            });
            life.lock_senses().playing = None;
            life.hear_song(life.notice_windows(false, true)).await
        };
        let page = "(2) Ada - Regen (Official Video) - YouTube";
        assert_eq!(ask(page).await, (Some(Scene::Video), None), "paused");
        desktop.set_playing(Some(Playing {
            title: "Ada - Regen (Official Video)".into(),
            ..Playing::default()
        }));
        let song = Some("Ada - Regen".to_owned());
        assert_eq!(ask(page).await, (Some(Scene::Music), song));
        let other = ask("Garten - YouTube").await;
        assert_eq!(other, (Some(Scene::Video), None), "plays elsewhere");
        assert_eq!(ask("main.rs - Code.exe").await, (Some(Scene::Code), None));
        assert_eq!(life.notice_windows(false, false), None, "not allowed");
    }

    #[test]
    fn plays_only_with_icons_in_sight() {
        let icon = |name: &str, x, is_recycle_bin| DesktopIcon {
            id: name.into(),
            name: name.into(),
            rect: ScreenRect::new(x, 0, 48, 48),
            is_recycle_bin,
        };
        let icons = [
            icon("bin", 0, true),
            icon("a", 100, false),
            icon("b", 200, false),
        ];
        let name =
            |windows: &[WindowInfo], roll| pick_icon(&icons, windows, roll).map(|i| i.name.clone());
        assert_eq!(name(&[], 0.0).as_deref(), Some("a"));
        assert_eq!(name(&[], 1.0).as_deref(), Some("b"));
        let cover = |width| WindowInfo {
            id: WindowId(1),
            title: String::new(),
            app_id: String::new(),
            process_id: 1,
            rect: ScreenRect::new(90, 0, width, 500),
            is_maximized: false,
            is_foreground: false,
        };
        assert_eq!(name(&[cover(80)], 0.0).as_deref(), Some("b"));
        assert_eq!(name(&[cover(800)], 0.0), None);
        // Its opinion does not change, and it has more than one.
        assert_eq!(Opinion::of("Editor"), Opinion::of("editor"));
        let opinions = [
            "Editor", "Mail", "Musik", "Spiel", "Karten", "Foto", "Rechner",
        ]
        .map(Opinion::of);
        assert!(opinions.contains(&Opinion::Trash) && opinions.contains(&Opinion::Good));
    }

    #[test]
    fn nudges_only_a_visible_window_not_in_use() {
        let overlay = ScreenRect::new(0, 0, 1920, 1080);
        let pick = |windows: &[WindowInfo]| nudge_target(windows, overlay).map(|w| w.id.0);
        let used = window(1, 100, true);
        let other = window(2, 900, false);
        assert_eq!(pick(&[used.clone(), other.clone()]), Some(2));
        assert_eq!(pick(std::slice::from_ref(&used)), None);
        // Hidden behind the one in use, maximized, tiny, on another monitor.
        assert_eq!(pick(&[used.clone(), window(3, 100, false)]), None);
        let mut maximized = other.clone();
        maximized.is_maximized = true;
        let mut tiny = other.clone();
        tiny.rect.width = 50;
        assert_eq!(pick(&[used, maximized, tiny, window(4, 3000, false)]), None);
    }

    #[tokio::test]
    async fn pushes_a_window_only_when_allowed_and_lonely() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(window(2, 900, false));
        desktop.set_idle_time(Duration::from_secs(20));
        let settings = SharedSettings::new(Settings {
            quiet_hours: nudgeling_protocol::QuietHours { from: 0, to: 0 },
            ..Settings::default()
        });
        let runner = Arc::new(ActionRunner::new(
            Arc::clone(&desktop) as Arc<dyn DesktopAdapter>,
            StageHub::new(),
            crate::actions::ActionConfig::default(),
        ));
        let life = life(Arc::clone(&desktop), memory()).with_nudges(runner, settings.clone());
        life.stage_connected(ScreenRect::new(0, 0, 1920, 1080));
        life.avatar_state(ScreenPoint::new(400, 1080), 300, false);
        life.apply_mood(Stimulus::Custom {
            energy: 0.5,
            valence: 0.0,
            playfulness: 0.8,
        });

        let mut later = Now::at(&ZonedDateTime::now());
        later.ms += 31 * 60_000;
        assert_eq!(
            life.check_gates(later),
            Err(Gate::SwitchedOff),
            "off by default"
        );
        settings.change(|s| s.nudges_windows = true);
        assert_eq!(life.may_nudge(), Err(Gate::NotLonely));
        assert!(life.nudge_a_window(later));
        assert_eq!(life.check_gates(later), Err(Gate::TooOften));
        assert!(!life.nudge_a_window(later));

        // Being touched counts as attention.
        life.touched(TouchKind::Tap, TouchZone::Head, false);
        assert_eq!(life.may_nudge(), Err(Gate::NotLonely));
    }

    #[tokio::test]
    async fn keeps_titles_only_while_the_user_agrees() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(window(2, 0, true));
        let memory = memory();
        let life = life(desktop, Arc::clone(&memory));
        let mut now = Now::at(&ZonedDateTime::now());
        let day = today();
        let kept = || memory.windows_of(day, 9).expect("windows");
        memory.note_window(day, "alt", "x", 1).expect("note");
        life.keep_titles(now, false, None).await;
        assert!(kept().is_empty(), "left over from before");
        life.keep_titles(now, true, None).await;
        assert_eq!(kept()[0].title, "w2");
        now.ms += 60_000;
        life.keep_titles(now, true, Some(AWAY)).await;
        assert_eq!(kept()[0].total_ms, Usage::EVERY_MS, "nobody was there");
        life.keep_titles(now, false, None).await;
        assert!(kept().is_empty());
    }

    #[tokio::test]
    async fn asks_about_a_song_only_while_the_user_agrees() {
        let desktop = Arc::new(MockDesktop::new());
        let memory = memory();
        let life = life(Arc::clone(&desktop), Arc::clone(&memory));
        let plays = |title: &str| {
            desktop.set_playing(Some(Playing {
                title: title.into(),
                album: "Wetter".into(),
                ..Playing::default()
            }));
            life.lock_senses().playing = None;
        };
        let mut now = Now::at(&ZonedDateTime::now());
        let day = today();
        let heard = || memory.songs_heard(day, 9).expect("songs");
        plays("Regen");
        life.keep_songs(now, false).await;
        assert!(heard().is_empty(), "not allowed");
        for _ in 0..2 {
            memory.note_song(day, "Regen").expect("note");
        }
        for _ in 0..7 {
            now.ms += 10_000;
            life.keep_songs(now, true).await;
        }
        assert_eq!(heard()[0].today, 3);
        assert!(life.mention_song(false).await.is_none());
        let line = life.mention_song(true).await.and_then(|r| r.line);
        assert!(line.expect("a line").contains("Regen"));
        assert_eq!(heard()[0].remarked, Some(day));
        assert!(life.mention_song(true).await.is_none(), "once");

        life.lock_senses().next_often = None;
        life.lock_senses().often = Some((SongRemark::Often, "Regen".into()));
        plays("Wind");
        now.ms += 10_000;
        life.keep_songs(now, true).await;
        assert!(life.mention_song(true).await.is_none(), "it is over");
        now.ms += 10_000;
        life.keep_songs(now, false).await;
        assert!(heard().is_empty());
    }

    #[tokio::test]
    async fn unreadable_state_starts_afresh() {
        let memory = memory();
        memory.set_fact(STATE_KEY, "{broken").expect("set");
        let life = life(Arc::new(MockDesktop::new()), memory);
        assert_eq!(*lock(life.companion()).state(), CompanionState::default());
    }

    #[tokio::test]
    async fn alarms_wait_until_somebody_can_notice() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        let past = ZonedDateTime::now() - 10.minutes();
        lock(life.companion())
            .add_alarm(AlarmWish::in_minutes(5), "Tee", &past)
            .expect("alarm");
        // No stage, no voice: it stays in the list.
        life.tick(&mut Bell::new()).await;
        assert_eq!(lock(life.companion()).state().alarms.iter().count(), 1);
        // Even if it was already taken.
        let alarm = lock(life.companion())
            .take_due_alarm(&ZonedDateTime::now(), false)
            .expect("due");
        assert!(!life.ring(alarm).await);
        assert_eq!(lock(life.companion()).state().alarms.iter().count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn put_away_it_keeps_quiet_but_comes_back_for_an_alarm() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        life.hidden().send_replace(true);
        life.tick(&mut Bell::new()).await;
        assert!(life.is_hidden(), "nothing to tell");
        let past = ZonedDateTime::now() - 10.minutes();
        lock(life.companion())
            .add_alarm(AlarmWish::in_minutes(5), "Tee", &past)
            .expect("alarm");
        life.tick(&mut Bell::new()).await;
        assert!(!life.is_hidden(), "it wants to be seen");
        // Nobody came in this test, so the alarm is not lost.
        assert_eq!(lock(life.companion()).state().alarms.iter().count(), 1);
    }

    /// The user is in a meeting for the next hour.
    fn in_a_meeting(life: Life) -> Life {
        let everyday = Everyday::load(
            SharedSettings::default(),
            Arc::clone(life.companion()),
            None,
        );
        let starts = ZonedDateTime::now() - 1.minutes();
        let wish = nudgeling_brain::companion::appointments::AppointmentWish {
            day: starts.date(),
            clock: ClockTime {
                hour: u32::try_from(starts.hour()).expect("hour"),
                minute: u32::try_from(starts.minute()).expect("minute"),
            },
            minutes: Some(60),
            title: "Planung".into(),
            is_meeting: Some(true),
        };
        let before = &starts - 2.minutes();
        everyday.add(&wish, &before).expect("appointment");
        life.with_everyday(everyday)
    }

    #[tokio::test(start_paused = true)]
    async fn an_alarm_in_a_meeting_is_only_written_and_told_afterwards() {
        let life = in_a_meeting(life(Arc::new(MockDesktop::new()), memory()));
        life.hub.pretend_stage();
        let mut sent = life.hub.subscribe_commands();
        let past = ZonedDateTime::now() - 10.minutes();
        lock(life.companion())
            .add_alarm(AlarmWish::in_minutes(5), "Tee", &past)
            .expect("alarm");
        let alarm = lock(life.companion())
            .take_due_alarm(&ZonedDateTime::now(), false)
            .expect("due");
        assert!(life.ring(alarm).await);
        let mut bubbles = 0;
        while let Ok(message) = sent.try_recv() {
            match message {
                DaemonToStage::ShowBubble { text, .. } => {
                    assert!(text.contains("Tee"), "{text}");
                    bubbles += 1;
                }
                DaemonToStage::SetExpression { .. } => {}
                other => panic!("nothing else may happen: {other:?}"),
            }
        }
        assert_eq!(bubbles, 1);
        let later = lock(life.companion()).take_withheld().expect("not lost");
        assert!(later.line.expect("line").contains("Tee"));
    }

    #[tokio::test(start_paused = true)]
    async fn put_away_in_a_meeting_an_alarm_waits() {
        let life = in_a_meeting(life(Arc::new(MockDesktop::new()), memory()));
        life.hub.pretend_stage();
        life.hidden().send_replace(true);
        let past = ZonedDateTime::now() - 10.minutes();
        lock(life.companion())
            .add_alarm(AlarmWish::in_minutes(5), "Tee", &past)
            .expect("alarm");
        let alarm = lock(life.companion())
            .take_due_alarm(&ZonedDateTime::now(), false)
            .expect("due");
        assert!(!life.ring(alarm).await);
        assert!(life.is_hidden(), "it does not come out");
        assert_eq!(lock(life.companion()).state().alarms.iter().count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn stays_on_its_monitor_until_the_user_carries_it_away() {
        let (left, right) = (
            ScreenRect::new(-1920, 0, 1920, 1080),
            ScreenRect::new(0, 0, 2560, 1440),
        );
        let desktop = Arc::new(MockDesktop::new());
        let settings = SharedSettings::default();
        let runner = Arc::new(ActionRunner::new(
            Arc::clone(&desktop) as Arc<dyn DesktopAdapter>,
            StageHub::new(),
            crate::actions::ActionConfig::default(),
        ));
        let life = life(desktop, memory()).with_nudges(runner, settings.clone());
        life.stage_connected(ScreenRect::new(-1920, 0, 4480, 1440));
        life.percher.stage_connected(left, vec![right, left]);
        let mut sent = life.hub.subscribe_commands();
        let mut walks_to = || {
            let mut to = None;
            while let Ok(message) = sent.try_recv() {
                if let DaemonToStage::MoveAvatar { target, .. } = message {
                    to = Some(target.x);
                }
            }
            to
        };
        let keeps = || life.keeps_home(Discretion::of(&settings.get(), false));

        life.avatar_state(ScreenPoint::new(-500, 1080), 300, false);
        keeps();
        assert_eq!(settings.get().home, None, "nobody asked it to stay");
        settings.change(|s| s.stay(true));
        keeps();
        assert_eq!(settings.get().home, Some(left));
        assert_eq!(walks_to(), None);

        // As after a restart: it stands on the other one.
        life.avatar_state(ScreenPoint::new(900, 1440), 300, false);
        keeps();
        let to = walks_to().expect("goes back");
        assert!(left.x < to && to < left.right(), "{to}");
        assert_eq!(settings.get().home, Some(left));

        life.carried(CarryState::PickedUp, 0);
        life.carried(CarryState::Landed, 0);
        tokio::time::advance(Duration::from_secs(3)).await;
        keeps();
        assert_eq!(settings.get().home, Some(right), "the user put it there");
        tokio::time::advance(Duration::from_secs(30)).await;
        keeps();
        assert_eq!(walks_to(), None);
    }

    #[tokio::test]
    async fn input_counts_as_presence_and_idleness_does_not() {
        let desktop = Arc::new(MockDesktop::new());
        let life = life(Arc::clone(&desktop), memory());
        desktop.set_idle_time(Duration::from_secs(600));
        life.tick(&mut Bell::new()).await;
        assert_eq!(lock(life.companion()).state().bond.days, 0);
        desktop.set_idle_time(Duration::ZERO);
        life.tick(&mut Bell::new()).await;
        assert_eq!(lock(life.companion()).state().bond.days, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn waits_for_the_voice_but_not_forever() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        assert!(!life.waits_for_voice());
        life.voice_loading();
        assert!(life.waits_for_voice());
        tokio::time::advance(VOICE_PATIENCE).await;
        assert!(!life.waits_for_voice());
        life.voice_loading();
        life.voice_settled();
        assert!(!life.waits_for_voice());
    }

    /// Reaches the point where a greeting on a new day is due.
    fn comes_on_a_new_day(life: &Life) -> Now {
        let before = Now::at(&ZonedDateTime::now());
        let mut next = before;
        next.ms += 24 * 3_600_000;
        next.day = before.day.tomorrow().expect("day");
        let mut companion = lock(life.companion());
        companion.user_active(before);
        companion.take_greeting(before, &News::default());
        companion.user_active(next);
        drop(companion);
        next
    }

    #[tokio::test]
    async fn a_greeting_waits_for_the_weather_and_mentions_it_once() {
        use crate::weather::{Day, Sky};
        let snow = Day {
            sky: Sky::Snow,
            low: -3,
            high: 1,
        };
        let life = life(Arc::new(MockDesktop::new()), memory());
        let life = life.with_weather(Weather::knowing(snow));
        let nothing = Some(News::default());
        let now = Now::at(&ZonedDateTime::now());
        assert_eq!(life.news_for_greeting(now), nothing, "nobody came");
        let now = comes_on_a_new_day(&life);
        assert_eq!(life.news_for_greeting(now), None, "looks out first");
        let news = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                tokio::time::sleep(Duration::from_millis(5)).await;
                if let Some(news) = life.news_for_greeting(now) {
                    return news;
                }
            }
        })
        .await
        .expect("an answer");
        assert_eq!(news.weather, Some(Topic::GreetSnow));
        assert_eq!(news.past, None, "without a language model");
        let today = ZonedDateTime::now().date();
        assert!(!life.weather.is_curious(today), "said so already");
        let greeting = lock(life.companion()).take_greeting(now, &news);
        assert!(greeting.and_then(|g| g.line).is_some());
        assert_eq!(life.news_for_greeting(now), nothing);
    }

    #[tokio::test]
    async fn a_greeting_asks_about_something_open_only_when_it_may() {
        let open = |quiet: (u16, u16), remembers_talks: bool, in_public: bool| {
            let settings = SharedSettings::new(Settings {
                quiet_hours: nudgeling_protocol::QuietHours {
                    from: quiet.0,
                    to: quiet.1,
                },
                remembers_talks,
                in_public,
                morning_summary: false,
                ..Settings::default()
            });
            let desktop = Arc::new(MockDesktop::new());
            let runner = Arc::new(ActionRunner::new(
                Arc::clone(&desktop) as Arc<dyn DesktopAdapter>,
                StageHub::new(),
                crate::actions::ActionConfig::default(),
            ));
            let life = life(desktop, memory()).with_nudges(runner, settings.clone());
            let companion = Arc::clone(life.companion());
            let life = life.with_everyday(Everyday::load(settings, companion, None));
            let now = comes_on_a_new_day(&life);
            let draft = nudgeling_brain::companion::open_topics::Draft {
                day: now.day.yesterday().expect("day"),
                text: "Prüfung".into(),
                question: "Wie lief deine Prüfung?".into(),
            };
            let mut companion = lock(life.companion());
            companion.keeps_open(vec![draft], Language::De);
            companion.set_asks_back(remembers_talks);
            drop(companion);
            (life, now)
        };
        let asks = async |(life, now): (Life, Now)| {
            let look = async {
                loop {
                    if let Some(news) = life.news_for_greeting(now) {
                        return news.asks_back;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let wait = tokio::time::timeout(Duration::from_secs(5), look);
            wait.await.expect("an answer")
        };
        let minute = Now::at(&ZonedDateTime::now()).minute;
        // Two hours that are not now.
        let other = ((minute + 600) % 1440, (minute + 720) % 1440);
        assert!(asks(open(other, true, false)).await);
        assert!(!asks(open(other, false, false)).await, "switched off");
        assert!(!asks(open(other, true, true)).await, "others watch");
        assert!(!asks(open((0, 1440), true, false)).await, "quiet hours");
    }

    #[tokio::test]
    async fn greets_in_the_quiet_hours_without_starting_anything() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.set_idle_time(Duration::ZERO);
        let settings = SharedSettings::new(Settings {
            quiet_hours: nudgeling_protocol::QuietHours { from: 0, to: 1440 },
            ..Settings::default()
        });
        let runner = Arc::new(ActionRunner::new(
            Arc::clone(&desktop) as Arc<dyn DesktopAdapter>,
            StageHub::new(),
            crate::actions::ActionConfig::default(),
        ));
        let life = life(desktop, memory()).with_nudges(runner, settings);
        let mut commands = life.hub.subscribe_commands();
        let mut bubbles = move || {
            let mut said = 0;
            while let Ok(command) = commands.try_recv() {
                said += usize::from(matches!(
                    command,
                    DaemonToStage::ShowBubble { .. } | DaemonToStage::ShowNote { .. }
                ));
            }
            said
        };
        life.hub.pretend_stage();
        life.tick(&mut Bell::new()).await;
        assert_eq!(bubbles(), 1);
        life.tick(&mut Bell::new()).await;
        assert_eq!(bubbles(), 0, "once");
    }

    #[tokio::test]
    async fn sleeps_in_the_quiet_hours_until_it_is_touched() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        let mut now = Now::at(&ZonedDateTime::now());
        now.ms += 4 * 60_000;
        assert!(!life.sleep_or_wake(now, false, Some(Duration::ZERO)));
        assert!(life.sleep_or_wake(now, true, Some(Duration::ZERO)));
        assert_eq!(life.pastimes.doing(), Some(Activity::Sleep));
        assert!(life.sleep_or_wake(now, true, Some(Duration::ZERO)));
        life.touched(TouchKind::Tap, TouchZone::Body, false);
        assert_eq!(life.pastimes.doing(), None);
        assert!(!lock(life.companion()).is_asleep());
    }

    #[tokio::test]
    async fn gets_up_for_a_visitor() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        let mut now = Now::at(&ZonedDateTime::now());
        now.ms += 4 * 60_000;
        assert!(life.sleep_or_wake(now, true, Some(Duration::ZERO)));
        life.receives(true);
        assert_eq!(life.pastimes.doing(), None);
        assert!(!lock(life.companion()).is_asleep());
        life.welcomes();
        let day = lock(life.companion()).state().album.day(First::Visit);
        assert!(day.is_some());
    }

    #[tokio::test]
    async fn counts_keys_only_if_the_user_wants_it() {
        let desktop = Arc::new(MockDesktop::new());
        let life = life(Arc::clone(&desktop), memory());
        let mut now = Now::at(&ZonedDateTime::now());
        life.feel_typing(now, true);
        desktop.press_keys(5);
        now.ms += 1000;
        life.feel_typing(now, true);
        assert!(life.lock_senses().typing.is_typing(now.ms));
        life.feel_typing(now, false);
        assert!(!life.lock_senses().typing.is_typing(now.ms));
        assert!(desktop.key_presses().is_err(), "nobody counts any more");
    }

    #[tokio::test]
    async fn notices_the_battery() {
        let desktop = Arc::new(MockDesktop::new());
        let life = life(Arc::clone(&desktop), memory());
        let mut now = Now::at(&ZonedDateTime::now());
        desktop.set_power(Some(nudgeling_desktop::Power {
            percent: 9,
            is_plugged_in: false,
        }));
        assert_eq!(life.look_at_computer(now, false), None);
        assert_eq!(life.look_at_computer(now, true), Some(Topic::BatteryLow));
        now.ms += 60_000;
        assert_eq!(life.look_at_computer(now, true), None);
    }

    /// Behind the windows on one monitor, and what it was told since.
    fn behind(desktop: &Arc<MockDesktop>, is_behind: bool) -> Life {
        let settings = SharedSettings::default();
        settings.change(|s| s.is_behind = is_behind);
        let runner = Arc::new(ActionRunner::new(
            Arc::clone(desktop) as Arc<dyn DesktopAdapter>,
            StageHub::new(),
            crate::actions::ActionConfig::default(),
        ));
        let life = life(Arc::clone(desktop), memory()).with_nudges(runner, settings);
        life.percher
            .stage_connected(ScreenRect::new(0, 0, 1920, 1080), vec![]);
        life.hub.has_stage_for_test();
        life
    }

    #[tokio::test(start_paused = true)]
    async fn behind_the_windows_it_goes_where_it_is_seen() {
        let desktop = Arc::new(MockDesktop::new());
        let full = |rect| WindowInfo {
            rect,
            ..window(1, 0, true)
        };
        desktop.insert_window(full(ScreenRect::new(300, 100, 900, 980)));
        let screen = ScreenRect::new(0, 0, 1920, 1080);
        let at = |x| StageView::at(screen, x, false);
        let wait = || tokio::time::advance(Duration::from_secs(4));

        let target = ScreenPoint::new(700, 1080);
        let in_front = behind(&desktop, false).goes_in_sight(target, at(1500));
        assert_eq!(in_front, Some(target), "nothing covers it");

        let life = behind(&desktop, true);
        let mut sent = life.hub.subscribe_commands();
        let mut walks_to = || {
            let mut to = None;
            while let Ok(message) = sent.try_recv() {
                if let DaemonToStage::MoveAvatar { target, .. } = message {
                    to = Some(target.x);
                }
            }
            to
        };
        assert!(!life.comes_into_sight(at(1500)), "it is seen there");
        assert!(!life.comes_into_sight(at(1000)), "maybe it only passes by");
        wait().await;
        assert!(!life.comes_into_sight(StageView::at(screen, 1000, true)));
        assert!(!life.comes_into_sight(at(1000)));
        wait().await;
        assert!(life.comes_into_sight(at(1000)));
        assert_eq!(walks_to(), Some(1200 + 75 + 45));
        wait().await;
        assert!(!life.comes_into_sight(at(1100)), "is on its way");
        let stroll = life.goes_in_sight(ScreenPoint::new(700, 1080), at(1500));
        assert_eq!(stroll.map(|to| to.x), Some(300 - 75 - 45));

        // The floor is covered from side to side: it looks over that window.
        desktop.insert_window(full(ScreenRect::new(0, 500, 1920, 580)));
        tokio::time::advance(Duration::from_secs(60)).await;
        assert!(
            life.goes_in_sight(ScreenPoint::new(700, 1080), at(0))
                .is_none()
        );
        assert!(life.comes_into_sight(at(1000)));
        assert!(life.percher.is_up() && walks_to().is_none());
        life.percher.leave();

        // Nothing helps: it stays.
        desktop.insert_window(full(screen));
        tokio::time::advance(Duration::from_secs(60)).await;
        assert!(!life.comes_into_sight(at(1000)));
        wait().await;
        assert!(!life.comes_into_sight(at(1000)) && !life.percher.is_sitting());
    }

    #[tokio::test(start_paused = true)]
    async fn goes_to_the_clock_if_it_has_time() {
        let desktop = Arc::new(MockDesktop::new());
        let walks = |life: &Life| {
            let mut sent = life.hub.subscribe_commands();
            life.goes_to_clock();
            std::iter::from_fn(|| sent.try_recv().ok()).find_map(|message| match message {
                DaemonToStage::MoveAvatar { target, .. } => Some(target.x),
                _ => None,
            })
        };
        let screen = ScreenRect::new(0, 0, 1920, 1080);
        let life = behind(&desktop, false);
        *life.lock_stage() = StageView::at(screen, 400, false);
        assert_eq!(walks(&life), None, "no clock to be seen");
        desktop.set_taskbar_clock(Some(ScreenRect::new(1830, 1032, 80, 48)));
        let x = walks(&life).expect("goes there");
        assert!((1500..1830).contains(&x), "beside it: {x}");
        *life.lock_stage() = StageView::at(screen, 400, true);
        assert_eq!(walks(&life), None, "has something else to do");
        let life = behind(&desktop, true);
        *life.lock_stage() = StageView::at(screen, 400, false);
        assert_eq!(walks(&life), None, "a window may be there");
    }

    #[tokio::test(start_paused = true)]
    async fn points_at_a_program_that_flashes() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(window(1, 300, false));
        desktop.insert_window(window(2, 300, true));
        let life = behind(&desktop, false);
        let screen = ScreenRect::new(0, 0, 1920, 1080);
        *life.lock_stage() = StageView::at(screen, 400, false);
        let button = ScreenRect::new(1200, 1032, 50, 48);
        let wait = || tokio::time::advance(Duration::from_secs(10));
        let mut sent = life.hub.subscribe_commands();
        let mut walks_to = || {
            std::iter::from_fn(|| sent.try_recv().ok()).find_map(|message| match message {
                DaemonToStage::MoveAvatar { target, .. } => Some(target.x),
                _ => None,
            })
        };
        life.hear_flashing(false);
        desktop.flash(WindowId(1), Some(button));
        life.hear_flashing(true);
        wait().await;
        assert!(!life.points_at_flashing().await, "nobody listened then");

        desktop.flash(WindowId(2), Some(button));
        life.hear_flashing(true);
        wait().await;
        assert!(!life.points_at_flashing().await, "the user is there");

        desktop.flash(WindowId(1), None);
        life.hear_flashing(true);
        assert!(!life.points_at_flashing().await, "they may look themself");
        wait().await;
        life.hub.has_stage_for_test();
        let long = Duration::from_secs(600);
        life.pastimes.start(Activity::Work, long).expect("a seat");
        assert!(life.points_at_flashing().await);
        assert_eq!(life.pastimes.doing(), None, "puts that aside");
        tokio::time::sleep(Duration::from_secs(2)).await;
        let x = walks_to().expect("goes there");
        assert!((1000..1200).contains(&x), "right beside it: {x}");

        desktop.flash(WindowId(1), None);
        life.hear_flashing(true);
        wait().await;
        assert!(!life.points_at_flashing().await, "told already");
        life.hear_flashing(false);
        assert!(desktop.flashed().is_err(), "nobody listens any more");
    }

    #[tokio::test(start_paused = true)]
    async fn a_window_gives_way_only_if_it_may() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(window(1, 300, true));
        let life = behind(&desktop, false);
        life.lands_on(WindowId(1));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(
            desktop.recorded_moves().is_empty(),
            "the user does not want that"
        );
        let (_, settings) = life.nudges.clone().expect("nudges");
        settings.change(|s| s.nudges_windows = true);
        let was = desktop.window_info(WindowId(1)).expect("window").rect;
        life.lands_on(WindowId(1));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!desktop.recorded_moves().is_empty());
        assert_eq!(desktop.window_info(WindowId(1)).expect("window").rect, was);
    }

    #[tokio::test(start_paused = true)]
    async fn finds_a_window_to_hide_behind_while_it_counts() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(WindowInfo {
            rect: ScreenRect::new(300, 400, 900, 640),
            ..window(1, 0, true)
        });
        let life = behind(&desktop, false);
        let mut often = 0;
        for _ in 0..40 {
            life.hid(HideState::Counting);
            often += usize::from(life.percher.is_sitting());
            life.percher.leave();
        }
        assert!((10..40).contains(&often), "now and then: {often}");
        life.hid(HideState::Found);
        assert!(!life.percher.is_sitting());
    }

    #[tokio::test(start_paused = true)]
    async fn watches_a_game_from_the_other_monitor() {
        let (left, right) = (
            ScreenRect::new(-1920, 0, 1920, 1080),
            ScreenRect::new(0, 0, 2560, 1440),
        );
        let life = life(Arc::new(MockDesktop::new()), memory());
        life.percher.stage_connected(left, vec![right, left]);
        let at = |x, busy| StageView::at(ScreenRect::new(-1920, 0, 4480, 1080), x, busy);
        let second = Duration::from_secs(1);
        assert!(!life.watch_game(true, at(-500, false)), "there is no game");
        life.sees_game(Some((WindowId(1), right)));
        assert!(!life.watch_game(false, at(-500, false)), "not wanted");
        assert!(!life.watch_game(true, at(-500, true)), "has no time");
        assert!(!life.watch_game(true, at(-500, false)), "settles first");
        tokio::time::advance(second * 6).await;
        // It stands in front of the game: goes over first.
        assert!(life.watch_game(true, at(900, false)));
        assert_eq!(life.pastimes.doing(), None);
        tokio::time::advance(second * 6).await;
        assert!(!life.watch_game(true, at(900, false)), "only once");
        assert!(life.watch_game(true, at(-420, false)));
        assert_eq!(life.pastimes.doing(), Some(Activity::Watch));
        life.sees_game(None);
        assert!(!life.watch_game(true, at(-420, false)));
        assert_eq!(life.pastimes.doing(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn talks_about_the_game_only_now_and_then() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        assert!(life.game_to_comment().is_none(), "there is no game");
        let game = Some((WindowId(1), ScreenRect::new(0, 0, 2560, 1440)));
        life.sees_game(game);
        assert!(life.game_to_comment().is_none(), "looks for a while first");
        tokio::time::advance(FIRST_COMMENT).await;
        assert!(life.game_to_comment().is_some());
        tokio::time::advance(COMMENTS_EVERY - Duration::from_secs(1)).await;
        assert!(life.game_to_comment().is_none());
        tokio::time::advance(COMMENTS_EVERY + Duration::from_secs(1)).await;
        assert!(life.game_to_comment().is_some());
        // Without a yes in the settings, nothing is said.
        life.says_about_game("Schicke Burg!".into());
        assert!(life.lock_senses().comments.is_empty());
    }

    fn titled(id: u64, title: &str, is_foreground: bool) -> WindowInfo {
        WindowInfo {
            title: title.into(),
            ..window(id, 0, is_foreground)
        }
    }

    #[test]
    fn looks_at_the_window_or_the_screen_but_never_at_secrets() {
        let work = titled(1, "Brief", true);
        let see = |windows: &[WindowInfo], roll| what_to_see(windows, roll);
        assert_eq!(see(std::slice::from_ref(&work), 0.2), Some(Glance::Screen));
        let front = Some(Glance::Window(WindowId(1)));
        assert_eq!(see(std::slice::from_ref(&work), 0.8), front);
        assert_eq!(see(&[], 0.8), Some(Glance::Screen));
        let vault = titled(2, "Bitwarden", false);
        assert_eq!(see(&[work, vault], 0.2), front, "it lies on the screen");
        assert_eq!(see(&[titled(2, "KeePass", true)], 0.8), None);
    }

    #[test]
    fn drops_the_picture_if_something_private_came_up_meanwhile() {
        let has_picture = |later: Vec<WindowInfo>, roll| {
            let shown = std::cell::RefCell::new(vec![titled(1, "Brief", true)]);
            let capture = |_| {
                *shown.borrow_mut() = later;
                Ok(Picture {
                    width: 1,
                    height: 1,
                    rgb: vec![90; 3],
                })
            };
            let seen = glimpse(|| Ok(shown.borrow().clone()), capture, roll);
            seen.expect("a picture").is_some()
        };
        for roll in [0.2, 0.8] {
            assert!(has_picture(vec![titled(1, "Brief 2", true)], roll));
            assert!(!has_picture(vec![titled(1, "Bitwarden", true)], roll));
        }
        let both = vec![titled(1, "Brief", true), titled(2, "KeePass", false)];
        assert!(!has_picture(both, 0.2), "it lies on the screen");
    }

    #[test]
    fn knows_a_remark_about_a_game() {
        assert_eq!(
            comment(" „Der Drache sieht hungrig aus!“ ").as_deref(),
            Some("Der Drache sieht hungrig aus!")
        );
        assert!(
            comment("NICHTS.").is_none()
                && comment("Nichts.").is_none()
                && comment("Rien.").is_none()
                && comment("何もない。").is_none()
                && comment("Nichts, da ist nur ein leerer Desktop.").is_none()
                && comment("-").is_none()
                && comment(&"lang ".repeat(60)).is_none()
        );
        assert!(comment("Nichts geht über so eine Burg!").is_some());
        let asked = question_about_game(PromptLanguage::De, &["Schicke Burg!".into()]);
        assert!(asked.contains("Schicke Burg!"));
        assert!(is_dark(&[3; 900]) && !is_dark(&[90; 900]));
    }

    #[test]
    fn finds_a_place_beside_the_game() {
        let screen = |x| ScreenRect::new(x, 0, 1920, 1080);
        let at = |x| ScreenPoint::new(x, 1040);
        let two = [screen(0), screen(1920)];
        let place = |x| place_to_watch(&two, screen(0), at(x));
        assert_eq!(place(2500), Place::Here);
        assert_eq!(place(500), Place::Over(ScreenPoint::new(2340, 1080)));
        let alone = place_to_watch(&two[..1], screen(0), at(500));
        assert_eq!(alone, Place::Nowhere);
    }

    #[tokio::test]
    async fn gets_its_laptop_for_work_and_puts_it_away() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        lock(life.companion()).start_pomodoro(Now::at(&ZonedDateTime::now()));
        life.follow_pomodoro();
        assert_eq!(life.pastimes.doing(), Some(Activity::Work));
        lock(life.companion()).stop_pomodoro();
        life.follow_pomodoro();
        assert_eq!(life.pastimes.doing(), None);
    }

    #[tokio::test]
    async fn keeps_tasks_and_album() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        life.add_task("Milch kaufen");
        life.played_ball(BallState::Caught);
        life.dressed();
        let id = {
            let companion = lock(life.companion());
            let state = companion.state();
            assert!(state.album.day(First::Ball).is_some());
            assert!(state.album.day(First::Dressed).is_some());
            let DaemonToStage::Album { firsts, skills, .. } = album(
                state,
                None,
                Now::at(&ZonedDateTime::now()).day,
                UiLanguage::De,
            ) else {
                panic!("the album");
            };
            assert!(firsts.iter().filter(|f| f.day.is_some()).count() >= 2);
            assert_eq!(skills.len(), Skill::ALL.len());
            state.tasks.iter().next().expect("the task").id
        };
        life.finish_task(id);
        assert_eq!(lock(life.companion()).state().tasks.iter().len(), 0);
    }

    #[test]
    fn evenings_come_and_go_slowly() {
        use jiff::tz::TimeZone;
        let at = |hour, minute, dark| {
            let time = jiff::civil::date(2026, 3, 10).at(hour, minute, 0, 0);
            let time = time.to_zoned_datetime(TimeZone::system());
            evening(&time.expect("a time"), dark)
        };
        assert_eq!(at(12, 0, false), 0.0);
        assert_eq!(at(23, 0, false), 1.0);
        assert_eq!(at(3, 0, true), 1.0);
        assert!((0.3..0.7).contains(&at(19, 15, false)));
        assert!(at(7, 0, false) > at(8, 0, false));
        assert_eq!(at(12, 0, true), 0.6, "a dark desktop");
    }

    #[tokio::test]
    async fn a_need_stays_if_nothing_came_of_it() {
        let life = life(Arc::new(MockDesktop::new()), memory());
        let stage = StageView::default();
        // No window to sit on, no desktop to walk on.
        for action in [
            IdleAction::Sit {
                share: 0.5,
                seconds: 60,
            },
            IdleAction::Stroll { share: 0.5 },
            IdleAction::Lounge {
                how: Lounge::Floor,
                seconds: 60,
            },
            IdleAction::Pastime {
                activity: Activity::Fish,
                seconds: 60,
            },
        ] {
            assert!(!life.act(action, stage, true).await, "{action:?}");
        }
        for action in [
            IdleAction::Gesture(Gesture::Nod),
            IdleAction::PeekFromCorner,
        ] {
            assert!(life.act(action, stage, true).await, "{action:?}");
        }
        // Not if the user wants it calm.
        assert!(!life.act(IdleAction::PeekFromCorner, stage, false).await);
    }

    #[tokio::test(start_paused = true)]
    async fn talks_about_its_acrobatics() {
        assert!(Stunt::of(Gesture::Wave).is_none());
        let life = life(Arc::new(MockDesktop::new()), memory());
        let waits = |life: &Life| life.lock_stage().stunt.is_some();
        let mut events = life.hub.subscribe_commands();
        life.lock_stage().stunt = Stunt::of(Gesture::Frontflip);
        life.comments_on_stunt();
        assert!(waits(&life), "not in the air");
        tokio::time::advance(Duration::from_secs(3)).await;
        life.comments_on_stunt();
        assert!(!waits(&life));
        let mut said = false;
        while let Ok(command) = events.try_recv() {
            said |= matches!(
                command,
                DaemonToStage::ShowBubble { .. } | DaemonToStage::ShowNote { .. }
            );
        }
        assert!(said);

        let skill = || {
            let companion = lock(life.companion());
            companion.state().skills.mastery(Skill::Acrobatics)
        };
        let before = skill();
        let takes = |command: Result<DaemonToStage, _>| matches!(command, Ok(DaemonToStage::TakePhoto { id, .. }) if id == "handstand");
        let nowhere = std::env::temp_dir().join("nudgeling-no-photos");
        life.keeps_photos(Photos::in_data(&nowhere));
        life.on_its_hands(HandstandState::Up, 0.0);
        assert!(takes(events.try_recv()), "the first one");
        assert!(skill() <= before, "not over yet");
        tokio::time::advance(Duration::from_secs(7)).await;
        life.comments_on_stunt();
        assert!(!waits(&life) && events.try_recv().is_err(), "too late");
        life.on_its_hands(HandstandState::Down, 2.0);
        assert!(!waits(&life), "nothing special");
        life.on_its_hands(HandstandState::Down, 12.0);
        assert!(waits(&life), "proud");
        assert!(skill() > before, "practises");
        life.out_of_breath();
        tokio::time::advance(Duration::from_secs(1)).await;
        life.comments_on_stunt();
        assert!(!waits(&life) && events.try_recv().is_ok(), "pants");
        life.on_its_hands(HandstandState::Fell, 3.0);
        let mut said = false;
        while let Ok(command) = events.try_recv() {
            said |= matches!(
                command,
                DaemonToStage::ShowBubble { .. } | DaemonToStage::ShowNote { .. }
            );
        }
        assert!(said && !waits(&life));
    }

    #[test]
    fn spots_map_to_the_overlay() {
        let view = StageView {
            overlay: Some(ScreenRect::new(-1000, 0, 1000, 800)),
            home: None,
            stand: Some(Stand {
                at: ScreenPoint::new(-250, 0),
                height: 300,
            }),
            busy: false,
            in_menu: false,
            close: false,
            at_ease: false,
            one_leg: false,
            stunt: None,
        };
        assert_eq!(view.spot(), Some(0.75));
        assert_eq!(view.point(0.5), Some(ScreenPoint::new(-500, 800)));
        assert_eq!(StageView::default().spot(), None);
    }
}
