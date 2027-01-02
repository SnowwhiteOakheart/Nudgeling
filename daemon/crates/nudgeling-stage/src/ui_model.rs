//! What the UI shows and what the user does there, without any UI library.
//! Positions are pixels in the stage window, y down.
//!
//! The UI itself knows how long a bubble stays, whether a question is open and
//! which page the menu shows; it is told by [`UiCommand`]s.

use glam::Vec2;
use nudgeling_protocol::{
    Accessory, AlarmItem, AppointmentItem, AudioDevice, CatchItem, DaemonToStage, DiaryPage,
    FirstItem, Food, KeyUse, MemoryItem, MoodLabel, NeedBars, NoteLook, OnlineFigure, PackItem,
    SkillItem, StageToDaemon, TalkItem, TaskItem, Thing, VoiceProblem, VoiceState, WeatherProblem,
};

use nudgeling_stage_ui::{Nook, Page};

use crate::geom::Rect;

/// Everything that is to be shown. Filled anew by every `Stage::update`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UiModel {
    /// Copy of a desktop icon it plays with.
    pub icon: Option<IconInHand>,
    /// Connected to the daemon. Without it there is nothing to change.
    pub online: bool,
    /// The figure; the menu is placed beside it, the bubble above it.
    pub figure: Rect,
    /// Part of the window on the figure's monitor; everything stays inside.
    pub area: Rect,
    /// That monitor down to its taskbar, window pixels, also beyond the window.
    pub screen: Rect,
    /// Where the user has put the menu, window pixels.
    pub menu_at: Option<Vec2>,
    /// Scale of that monitor, 1.0 = 100 %.
    pub scale: f32,
    pub food: Option<FoodInHand>,
    /// In place of the mouse pointer.
    pub hand: Option<HandOnFigure>,

    // For the menu.
    /// The last [`DaemonToStage::StageSettings`].
    pub settings: Option<DaemonToStage>,
    pub voice: Option<Voice>,
    pub mood: Option<MoodLabel>,
    pub bond: Option<Bond>,
    pub inner: Option<InnerLife>,
    /// See [`DaemonToStage::Character`].
    pub character: Vec<String>,
    pub character_changed: bool,
    pub traits: nudgeling_protocol::TraitLevels,
    pub story: String,
    pub alarms: Vec<AlarmItem>,
    pub everyday: Everyday,
    pub tasks: Vec<TaskItem>,
    pub weather: WeatherPlace,
    /// How it searches the internet.
    pub search: nudgeling_stage_ui::SearchAccess,
    /// Missing until the menu asked for them.
    pub audio: Option<AudioDevices>,
    /// Missing where keys cannot be watched.
    pub shortcuts: Option<Shortcuts>,
    /// The figure is behind the windows.
    pub is_behind: bool,
    pub album: Album,
    /// See [`nudgeling_stage_ui::UiInput::nook`].
    pub nook: Nook,
    /// What it may wear.
    pub accessories: Vec<Accessory>,
    /// From content folders, and which one it wears.
    pub things: Vec<Thing>,
    pub worn_thing: Option<String>,
    /// What the file of the figure brings to wear.
    pub wardrobe: Vec<nudgeling_figure::Garment>,
    /// How the pomodoro stands, if one runs.
    pub pomodoro: Option<String>,
    pub memories: Vec<MemoryItem>,
    pub talks: Vec<TalkItem>,
    /// What it searched the internet for last.
    pub sources: Option<std::sync::Arc<nudgeling_stage_ui::Sources>>,
    pub figures: Vec<Figure>,
    /// File name of the present model.
    pub current_figure: String,
    /// What its file says it is called, and what the user calls it.
    pub own_name: String,
    pub chosen_name: Option<String>,
    /// Those on the internet, once the daemon looked; empty if it failed.
    pub online_figures: Option<Vec<OnlineFigure>>,
    /// The edition of the Microsoft Store.
    pub is_from_store: bool,
    /// It is face to face with the user, or on its way there.
    pub is_close: bool,
    /// Content folders, and what the user looks into.
    pub packs: Vec<String>,
    /// The content folders the daemon knows.
    pub gallery: Vec<PackItem>,
    pub inspecting: Option<nudgeling_stage_ui::InspectTarget>,
    pub inspected: Option<nudgeling_stage_ui::Inspected>,
    /// A round of charades.
    pub charades: Option<nudgeling_stage_ui::CharadesView>,
    /// The cards that are played, and what they must not lie on (window pixels).
    pub cards: Option<std::sync::Arc<nudgeling_protocol::CardTable>>,
    pub cards_beside: Option<Rect>,
    /// Where the user has put them, and the monitor they are on, like `menu_at`
    /// and `screen`.
    pub cards_at: Option<Vec2>,
    pub cards_screen: Rect,
    /// Shared, as it is handed on every frame.
    pub notepad: Option<std::sync::Arc<nudgeling_stage_ui::NotepadView>>,
    /// What to do with something the user dropped.
    pub dropped: Option<nudgeling_stage_ui::DropView>,
}

/// See [`DaemonToStage::Everyday`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Everyday {
    pub appointments: Vec<AppointmentItem>,
    pub meeting: Option<String>,
    pub morning_summary: bool,
    pub evening_chat: bool,
    pub closes_at: u16,
    pub drink_minutes: u16,
    pub eyes_minutes: u16,
    pub moves_minutes: u16,
    pub stays_on_monitor: bool,
    pub in_public: bool,
    pub still_in_public: bool,
}

/// See [`DaemonToStage::WeatherPlace`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WeatherPlace {
    pub name: Option<String>,
    pub is_located: bool,
    pub can_locate: bool,
    pub problem: Option<WeatherProblem>,
}

/// See [`DaemonToStage::AudioDevices`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioDevices {
    pub outputs: Vec<AudioDevice>,
    pub inputs: Vec<AudioDevice>,
    pub output: Option<AudioDevice>,
    pub input: Option<AudioDevice>,
}

/// See [`DaemonToStage::Shortcuts`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shortcuts {
    pub talk: Option<String>,
    pub layer: Option<String>,
    pub hide: Option<String>,
    pub choosing: Option<KeyUse>,
    pub needs_modifier: bool,
}

/// See [`DaemonToStage::Album`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Album {
    pub skills: Vec<SkillItem>,
    pub catches: Vec<CatchItem>,
    pub finds: Vec<CatchItem>,
    pub firsts: Vec<FirstItem>,
    pub pages: Vec<DiaryPage>,
}

/// A snack in the figure's hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodInHand {
    pub food: Food,
    pub center: Vec2,
    /// As large as it is whole.
    pub size: f32,
    /// Share that is left, `0.0..=1.0`: a snack gets smaller, a cup emptier.
    pub left: f32,
}

impl FoodInHand {
    /// Where it takes clicks.
    #[must_use]
    pub fn rect(&self) -> Rect {
        let size = Vec2::splat(self.size * if self.food.is_drink() { 1.0 } else { self.left });
        Rect::at(self.center - size * 0.5, size)
    }
}

/// The hand the mouse pointer turns into over the figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandOnFigure {
    /// Window pixels.
    pub at: Vec2,
    /// Pixels.
    pub figure_height: f32,
    /// Where the fingers point: radians from the left upwards.
    pub angle: f32,
    /// How far the fingers are apart, 0 to 1.
    pub spread: f32,
    /// It carries her.
    pub is_closed: bool,
    pub is_pressed: bool,
}

/// See [`DaemonToStage::VoiceStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voice {
    pub state: VoiceState,
    pub can_listen: bool,
    pub thinks: bool,
    pub problem: Option<VoiceProblem>,
}

/// See [`DaemonToStage::InnerLife`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InnerLife {
    pub needs: NeedBars,
    pub feeling: String,
    pub wish: Option<String>,
}

/// See [`DaemonToStage::Bond`].
#[derive(Debug, Clone, PartialEq)]
pub struct Bond {
    pub title: String,
    pub days: u32,
    pub progress: f32,
}

/// A model to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure {
    pub file: String,
    /// Readable name.
    pub title: String,
}

/// A small sign as in a comic, see `nudgeling_stage_ui::Effect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Heart,
    Sweat,
    Note,
    Question,
    Steam,
    Vein,
    Drop,
    Gloom,
    Bubble,
    Bulb,
    Exclaim,
}

/// What the UI has to do once.
#[derive(Debug, Clone, PartialEq)]
pub enum UiCommand {
    /// Shows a text in the bubble. A question that is open stays instead.
    ShowBubble {
        text: String,
        duration_ms: u32,
    },
    /// The same as a letter that comes flying or on a sign.
    ShowNote {
        text: String,
        duration_ms: u32,
        look: NoteLook,
    },
    /// Shows [`UiModel::sources`] below the bubble.
    ShowSources {
        duration_ms: u32,
    },
    /// Asks for permission with two buttons, or three with one for as long as
    /// the program runs; void after `timeout_ms`.
    Ask {
        id: u64,
        text: String,
        timeout_ms: u32,
        offers_session: bool,
    },
    /// Takes this question off the screen.
    CloseQuestion(u64),
    /// Takes back whatever is asked.
    CloseAnyQuestion,
    /// Small signs as in a comic appear at this place (window pixels) and fly
    /// to a side: -1 left, 1 right. Some are as large as its `head` asks for
    /// (window pixels).
    Effect {
        what: Effect,
        at: Vec2,
        side: f32,
        head: f32,
    },
    /// Opens the menu on this page, or turns to it.
    OpenMenu(Page),
    CloseMenu,
    /// The ring around the figure.
    OpenRing,
    CloseRing,
}

/// What the user did in the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// The menu closed, however it happened.
    MenuClosed,
    /// The user moves the menu from now on.
    MenuGrabbed,
    MenuDropped,
    /// The same for the cards.
    CardsGrabbed,
    CardsDropped,
    /// Passed on to the daemon as it is: `user_text`, `change_settings`,
    /// `confirmation_answered`, `board_game`, `request_memories`,
    /// `forget_memory`, `request_talks`, `forget_talks`, `request_online_figures`, `load_figure`, `do_together`.
    Tell(StageToDaemon),
    /// See [`nudgeling_stage_ui::UiEvent::Inspect`].
    Inspect(Option<nudgeling_stage_ui::InspectTarget>),
    FoodChosen(Food),
    HideAndSeekWanted,
    /// This page of the menu.
    MenuWanted(Page),
    /// The ring instead of the menu.
    RingWanted,
    /// The user writes in the ring.
    RingUsed,
    /// The ring closed.
    RingClosed,
    FigureChosen(String),
    /// A part of its wardrobe (`id`) goes on or off.
    GarmentSwitched {
        id: String,
        on: bool,
    },
    /// Open the folder for own figures in the file manager.
    OpenFigureFolder,
    /// Open the folder with settings and logs.
    OpenDataFolder,
    /// Tell the makers about an answer that should not have been given.
    ReportWanted,
    /// Open a page that a search found.
    SourceWanted(nudgeling_protocol::WebPage),
    /// Opens the folder with the content folders.
    OpenPacksFolder,
    /// End the whole program.
    QuitWanted,
}

/// Copy of a desktop icon, window pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct IconInHand {
    pub copy: crate::icon_play::Copy,
    pub center: Vec2,
    pub size: f32,
    pub alpha: f32,
}
