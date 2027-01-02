//! Plain data going in and out of the UI.

use std::sync::Arc;

use egui::{Pos2, Rect};
use nudgeling_protocol::{
    Accessory, AlarmItem, AppointmentItem, AudioDevice, AudioUse, BlossomColor, BoardMoment,
    BoardResult, CardPick, CardTable, CatchItem, CharadesPick, DaemonToStage, DiaryPage, DropUse,
    Ears, FigureVoice, FirstItem, Food, Keepsake, KeyUse, Language, MakesRoom, MemoryItem,
    MoodLabel, NeedBars, NookPiece, OnlineFigure, OpenSheet, PackItem, QuietHours, SearchProblem,
    Secret, SheetItem, SkillItem, StageToDaemon, TalkItem, TaskItem, Thing, Together, UiLanguage,
    VoiceProblem, VoiceState, WeatherProblem,
};

use crate::menu::Page;

macro_rules! settings {
    ($($(#[$doc:meta])* $name:ident: $type:ty),+ ; $($(#[$odoc:meta])* $optional:ident: $otype:ty),+) => {
        /// The daemon's `stage_settings`.
        #[derive(Debug, Clone, PartialEq)]
        pub struct Settings {
            $($(#[$doc])* pub $name: $type,)+
            $($(#[$odoc])* pub $optional: Option<$otype>,)+
        }

        /// The fields of `change_settings`: only what the user changed.
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct SettingsChange {
            $($(#[$doc])* pub $name: Option<$type>,)+
            $($(#[$odoc])* pub $optional: Option<$otype>,)+
        }

        impl SettingsChange {
            /// Takes over everything `newer` changes.
            pub fn merge(&mut self, newer: &Self) {
                $(if newer.$name.is_some() { self.$name = newer.$name; })+
                $(if newer.$optional.is_some() { self.$optional = newer.$optional; })+
            }

            /// Puts the changes into `settings`.
            pub fn apply_to(&self, settings: &mut Settings) {
                $(if let Some(value) = self.$name { settings.$name = value; })+
                $(if self.$optional.is_some() { settings.$optional = self.$optional; })+
            }

            /// The message for the daemon.
            #[must_use]
            pub fn into_message(self) -> StageToDaemon {
                StageToDaemon::ChangeSettings {
                    $($name: self.$name.map(Wire::to_wire),)+
                    $($optional: self.$optional,)+
                }
            }
        }

        impl Settings {
            /// Reads `stage_settings`; `None` for every other message.
            #[must_use]
            pub fn from_message(message: &DaemonToStage) -> Option<Self> {
                let DaemonToStage::StageSettings { $($name,)+ $($optional,)+ accessories: _ } = message else {
                    return None;
                };
                Some(Self {
                    $($name: Wire::from_wire(*$name),)+
                    $($optional: *$optional,)+
                })
            }
        }
    };
}

settings!(
    /// Hangs and falls limply.
    ragdoll_falls: bool,
    /// Pushes windows when bored.
    nudges_windows: bool,
    /// Runs after windows the user drags, or is caught between them.
    follows_windows: bool,
    shoved_in_front: bool,
    /// Comes closer, watches and jumps about by itself.
    lively: bool,
    /// The microphone is open.
    microphone: bool,
    /// Writes down conversations.
    remembers_talks: bool,
    /// Leaner renderer.
    lean_graphics: bool,
    /// Silent hours.
    quiet_hours: Hours,
    /// Percent.
    volume: u8,
    /// Percent of its usual pace.
    pace: u8,
    /// Small sounds of what it does.
    foley: bool,
    /// Percent.
    foley_volume: u8,
    /// It giggles, sighs and huffs.
    noises: bool,
    /// How loud that is, in percent.
    noises_volume: u8,
    /// Percent.
    figure_size: u8,
    /// May be interrupted.
    barge_in: bool,
    /// Listens to its name only.
    needs_name: bool,
    /// Language of the menu.
    ui_language: UiLanguage,
    /// Language of the figure.
    figure_language: Language,
    /// It can starve and feel neglected.
    strict_needs: bool,
    /// Looks at the titles of windows.
    reads_titles: bool,
    /// Notices that the user types, never what.
    notices_typing: bool,
    /// Window titles are stored and given to the language model.
    remembers_titles: bool,
    /// Songs are counted, stored and given to the language model.
    remembers_songs: bool,
    /// Days whole conversations are kept, 0: not at all.
    kept_talk_days: u16,
    /// Dances when the computer plays music.
    dances_along: bool,
    /// Hearts, notes and the like rise from it.
    comic_effects: bool,
    /// What it collected lies about.
    keepsakes: bool,
    /// It finds small things while the user works.
    finds: bool,
    /// Every day something small and new.
    daily: bool,
    /// Watches the user play.
    watches_games: bool,
    /// Talks about the game.
    comments_games: bool,
    /// Notices battery and load.
    notices_computer: bool,
    /// Notices programs that flash in the taskbar.
    notices_flashing: bool,
    /// What it wears.
    accessory: Accessory,
    /// A friend visits now and then.
    has_visitors: bool,
    /// It may play harmless pranks.
    mischief: bool,
    /// It may look up a song on the internet when the user asks about it.
    looks_up: bool,
    /// Looks for newer versions of its programs.
    looks_for_updates: bool,
    /// When the models leave the graphics card to a game.
    makes_room: MakesRoom,
    /// Which speech recognition understands the user.
    ears: Ears
    ;
    /// Starts with the session; `None` where that is impossible.
    starts_with_system: bool,
    /// Hears the microphone as it is, without what the driver does to it; `None`
    /// where that is impossible.
    raw_microphone: bool,
    /// Looks at everything without asking; `None` where a model on the internet
    /// could hear of it.
    full_access: bool,
    /// Wears the blossom; `None` until the bond allows it.
    blossom: bool,
    /// Color of the blossom; `None` until the bond allows a choice.
    blossom_color: BlossomColor,
    /// Its voice; `None` where there is no choice.
    figure_voice: FigureVoice
);

/// What the menu shows before the daemon reported: everything off, full size.
impl Default for Settings {
    fn default() -> Self {
        Self {
            ragdoll_falls: false,
            nudges_windows: false,
            follows_windows: false,
            shoved_in_front: false,
            lively: false,
            microphone: false,
            remembers_talks: false,
            lean_graphics: false,
            quiet_hours: Hours::default(),
            volume: 100,
            pace: 100,
            foley: false,
            foley_volume: 100,
            noises: false,
            noises_volume: 100,
            figure_size: 100,
            barge_in: false,
            needs_name: false,
            ui_language: UiLanguage::default(),
            figure_language: Language::default(),
            strict_needs: false,
            reads_titles: false,
            notices_typing: false,
            remembers_titles: false,
            remembers_songs: false,
            kept_talk_days: 0,
            dances_along: false,
            comic_effects: true,
            keepsakes: true,
            finds: true,
            daily: true,
            watches_games: false,
            comments_games: false,
            notices_computer: false,
            notices_flashing: false,
            accessory: Accessory::None,
            has_visitors: false,
            mischief: false,
            makes_room: MakesRoom::default(),
            ears: Ears::default(),
            looks_up: true,
            looks_for_updates: true,
            starts_with_system: None,
            raw_microphone: None,
            full_access: None,
            blossom: None,
            blossom_color: None,
            figure_voice: None,
        }
    }
}

/// How the voice is doing (`voice_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voice {
    /// Whether it can talk.
    pub state: VoiceState,
    /// Whether there is speech recognition.
    pub can_listen: bool,
    /// Whether a language model answers.
    pub thinks: bool,
    /// What the user should know about it.
    pub problem: Option<VoiceProblem>,
}

/// How it is (`inner_life`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InnerLife {
    /// What it lacks.
    pub needs: NeedBars,
    /// How it feels and why.
    pub feeling: String,
    /// What it would like right now.
    pub wish: Option<String>,
}

/// What it learned, caught and lived through (`album`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Album {
    /// What it practises.
    pub skills: Vec<SkillItem>,
    /// What it fished.
    pub catches: Vec<CatchItem>,
    /// What it found while the user worked.
    pub finds: Vec<CatchItem>,
    /// What happened for the first time.
    pub firsts: Vec<FirstItem>,
    /// Its diary, newest first.
    pub pages: Vec<DiaryPage>,
}

/// Its own place, which the two furnish.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Nook {
    /// All pieces there are.
    pub pieces: Vec<NookPiece>,
    /// What stands where, from left to right and the last one on the floor.
    pub spots: Vec<Option<Keepsake>>,
    /// It has a place.
    pub has_place: bool,
    /// The user chose where that is.
    pub is_settled: bool,
}

/// How close the two are (`bond`).
#[derive(Debug, Clone, PartialEq)]
pub struct Bond {
    /// Name of the level, as the daemon sends it.
    pub title: String,
    /// Days together.
    pub days: u32,
    /// Way to the next level, `0..=1`.
    pub progress: f32,
}

/// Something that the file of a figure brings to wear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GarmentEntry {
    /// Sent back in [`UiEvent::GarmentSwitched`].
    pub id: String,
    /// From the file; empty for the look it starts with.
    pub title: String,
    /// It wears it.
    pub is_on: bool,
    /// It would be bare without it.
    pub is_needed: bool,
    /// One of several looks, of which one is on.
    pub is_look: bool,
}

/// A model the user can choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureEntry {
    /// File name, sent back in [`UiEvent::FigureChosen`].
    pub file: String,
    /// Name shown.
    pub title: String,
}

/// Something the user wants to look into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectTarget {
    /// File name of a figure, or name of a content folder.
    pub key: String,
    /// A content folder.
    pub is_pack: bool,
}

/// The notepad that the user and the figure write in together.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotepadView {
    /// All sheets, the open one first.
    pub sheets: Vec<SheetItem>,
    /// The one on top.
    pub open: Option<OpenSheet>,
    /// The figure is writing on it.
    pub is_writing: bool,
    /// The last thing the figure wrote can be taken back.
    pub can_undo: bool,
    /// The figure is reading it aloud.
    pub is_reading: bool,
}

/// Something the user dropped onto the figure, which asks what to do with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropView {
    /// Name of the file.
    pub name: String,
    /// The figure can say something about it.
    pub can_look: bool,
    /// It can read aloud what is written there.
    pub can_read: bool,
}

/// The answers to choose from in a game of charades.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharadesView {
    /// What it could be.
    pub choices: Vec<String>,
    /// Places in `choices` that are wrong.
    pub wrong: Vec<u8>,
    /// Which round, from 1.
    pub round: u8,
    /// How many there are.
    pub rounds: u8,
    /// Guessed so far.
    pub score: u8,
}

/// Whether a figure has wings that move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WingClips {
    /// No clips for wings.
    None,
    /// All of them.
    Complete,
    /// Some are missing.
    Incomplete,
}

/// What a figure file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureReport {
    /// Size of the file.
    pub bytes: u64,
    /// Triangles to draw.
    pub triangles: usize,
    /// Titles of what it brings to put on or take off.
    pub garments: Vec<String>,
    /// Its wings.
    pub wings: WingClips,
    /// Faces it can make.
    pub expressions: Vec<String>,
    /// Bones it lacks, as Blender users know them.
    pub missing_bones: Vec<String>,
    /// Why it cannot be used as a figure.
    pub unusable: Option<String>,
}

/// A file in a content folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackFile {
    /// Name of the file.
    pub name: String,
    /// Size of the file.
    pub bytes: u64,
    /// Why it is left out.
    pub problem: Option<String>,
}

/// What a content folder holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackReport {
    /// Its title, or the name of the folder.
    pub title: String,
    /// Who made it.
    pub author: String,
    /// Under which licence.
    pub license: String,
    /// Why the whole folder is left out.
    pub problem: Option<String>,
    /// Things to wear.
    pub things: Vec<PackFile>,
    /// Dances.
    pub dances: Vec<PackFile>,
    /// Lines to say.
    pub lines: Vec<PackFile>,
}

/// What was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// A figure.
    Figure(FigureReport),
    /// A content folder.
    Pack(PackReport),
    /// The file cannot be read; the reason for who made it.
    Broken(String),
}

/// The answer to [`UiEvent::Inspect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspected {
    /// What it is about.
    pub target: InspectTarget,
    /// What it holds.
    pub report: Report,
}

/// The hand in place of the mouse pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandView {
    /// Where the pointer is.
    pub at: Pos2,
    /// Height of the figure in points.
    pub figure_height: f32,
    /// Where the fingers point: radians from the left upwards.
    pub angle: f32,
    /// How far the fingers are apart, 0 to 1.
    pub spread: f32,
    /// It holds the figure.
    pub is_closed: bool,
    /// The button is down.
    pub is_pressed: bool,
}

/// Last `search_access`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchAccess {
    /// The user gave it a key of their own.
    pub has_key: bool,
    /// Why the last search did not work.
    pub problem: Option<SearchProblem>,
}

/// Last `weather_place`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeatherPlace {
    /// The town, if the user named one.
    pub name: Option<String>,
    /// It is wherever the computer is.
    pub is_located: bool,
    /// The system can tell where it is.
    pub can_locate: bool,
    /// Why the place they want is not taken.
    pub problem: Option<WeatherProblem>,
}

/// Last `everyday`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Everyday {
    /// Those that are not over.
    pub appointments: Vec<AppointmentItem>,
    /// Until when a meeting keeps the figure silent.
    pub meeting: Option<String>,
    /// The first greeting of a day says what is ahead.
    pub morning_summary: bool,
    /// It asks in the evening how the day was.
    pub evening_chat: bool,
    /// Minute of the day at which it asks what comes first tomorrow; 0 = never.
    pub closes_at: u16,
    /// It reminds the user to drink after so many minutes, 0 = never.
    pub drink_minutes: u16,
    /// The same for a rest of the eyes together.
    pub eyes_minutes: u16,
    /// The same for a minute of exercises together.
    pub moves_minutes: u16,
    /// It does not change to another monitor by itself.
    pub stays_on_monitor: bool,
    /// Others watch: private things stay private.
    pub in_public: bool,
    /// Then it also stays where it is.
    pub still_in_public: bool,
}

/// Last `audio_devices`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioDevices {
    /// Speakers that are there.
    pub outputs: Vec<AudioDevice>,
    /// Microphones that are there.
    pub inputs: Vec<AudioDevice>,
    /// The chosen speakers; `None` = those of the system.
    pub output: Option<AudioDevice>,
    /// The chosen microphone; `None` = that of the system.
    pub input: Option<AudioDevice>,
}

impl AudioDevices {
    /// Those for `what`, and the chosen one.
    #[must_use]
    pub fn of(&self, what: AudioUse) -> (&[AudioDevice], Option<&AudioDevice>) {
        match what {
            AudioUse::Output => (&self.outputs, self.output.as_ref()),
            AudioUse::Input => (&self.inputs, self.input.as_ref()),
        }
    }
}

/// Last `shortcuts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shortcuts {
    /// Name of the key to talk.
    pub talk: Option<String>,
    /// Name of the key that puts the figure behind the windows and back.
    pub layer: Option<String>,
    /// Name of the key that hides the figure and lets it come back.
    pub hide: Option<String>,
    /// The next key pressed is for this.
    pub choosing: Option<KeyUse>,
    /// The last key pressed is needed to type.
    pub needs_modifier: bool,
}

/// Everything the UI needs to know for one frame.
#[derive(Debug, Clone)]
pub struct UiInput {
    /// The bubble sits above this point (top of the head).
    pub anchor: Pos2,
    /// Body of the figure; the menu goes beside it.
    pub body: Rect,
    /// Visible part of the window; bubbles and small panels stay inside.
    pub area: Rect,
    /// The monitor down to its taskbar, also beyond the window: menu and ring may
    /// be anywhere on it, the window grows for them.
    pub screen: Rect,
    /// Where the user has put the menu (its corner); `None`: beside the figure.
    pub menu_at: Option<Pos2>,
    /// The daemon is there.
    pub connected: bool,
    /// Last `stage_settings`.
    pub settings: Settings,
    /// Last `voice_status`.
    pub voice: Option<Voice>,
    /// Last `set_mood`.
    pub mood: Option<MoodLabel>,
    /// Last `bond`.
    pub bond: Option<Bond>,
    /// Last `inner_life`.
    pub inner: Option<InnerLife>,
    /// What it is like, in short sentences (`character`).
    pub character: Vec<String>,
    /// It is no longer as it was at first.
    pub character_changed: bool,
    /// How strong its traits are.
    pub traits: nudgeling_protocol::TraitLevels,
    /// What the user wrote about who it is.
    pub story: String,
    /// What it may wear so far.
    pub accessories: Vec<Accessory>,
    /// More of that from content folders.
    pub things: Vec<Thing>,
    /// `name` of the one it wears instead of an accessory.
    pub worn_thing: Option<String>,
    /// What the file of the figure brings to wear.
    pub wardrobe: Vec<GarmentEntry>,
    /// The user's list.
    pub tasks: Vec<TaskItem>,
    /// Where the user wants to know the weather.
    pub weather: WeatherPlace,
    /// How it searches the internet.
    pub search: SearchAccess,
    /// Speakers and microphones; `None` until they come.
    pub audio: Option<AudioDevices>,
    /// The keys that work everywhere; `None` where there are none.
    pub shortcuts: Option<Shortcuts>,
    /// The figure is behind the windows.
    pub is_behind: bool,
    /// Last `album`.
    pub album: Album,
    /// What stands at its own place.
    pub nook: Nook,
    /// The alarms that are set.
    pub alarms: Vec<AlarmItem>,
    /// Appointments and what it does around the day.
    pub everyday: Everyday,
    /// How the pomodoro stands, if one runs.
    pub pomodoro: Option<String>,
    /// Last `memories`.
    pub memories: Vec<MemoryItem>,
    /// Last `talks`.
    pub talks: Vec<TalkItem>,
    /// What it searched the internet for last, shared as it is handed on every
    /// frame.
    pub sources: Option<std::sync::Arc<crate::Sources>>,
    /// Models to choose from.
    pub figures: Vec<FigureEntry>,
    /// File of the model on screen.
    pub current_figure: String,
    /// Its face as a square picture; the icon of the program stands in for it.
    pub face: Option<egui::TextureId>,
    /// What its file says it is called.
    pub own_name: String,
    /// What the user calls it, if not that.
    pub chosen_name: Option<String>,
    /// Last `online_figures`; `None` until it comes.
    pub online_figures: Option<Vec<OnlineFigure>>,
    /// Version of the program, shown under System.
    pub version: String,
    /// The edition of the Microsoft Store: the Store brings new versions, and
    /// there is a way to report answers.
    pub is_from_store: bool,
    /// Names of the content folders.
    pub packs: Vec<String>,
    /// The content folders the daemon knows, with what they hold.
    pub gallery: Vec<PackItem>,
    /// What the user looks into right now.
    pub inspecting: Option<InspectTarget>,
    /// What was found in it, or in what was looked at before.
    pub inspected: Option<Inspected>,
    /// It is face to face with the user: there is no room for most things.
    pub is_close: bool,
    /// A round of charades waits for a guess.
    pub charades: Option<CharadesView>,
    /// Cards are played; shown if it has the hand of the user.
    pub cards: Option<Arc<CardTable>>,
    /// Sofa and table, also those of a visitor: the cards of the user stay
    /// beside them. `None`: beside the body.
    pub cards_beside: Option<Rect>,
    /// Where the user has put them (their corner), instead of there.
    pub cards_at: Option<Pos2>,
    /// The monitor they are on, like `screen`.
    pub cards_screen: Rect,
    /// Last `notepad`; shared, as it may be long.
    pub notepad: Option<Arc<NotepadView>>,
    /// Something dropped waits for an answer.
    pub dropped: Option<DropView>,
}

impl Default for UiInput {
    fn default() -> Self {
        let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let body = Rect::from_min_size(egui::pos2(580.0, 420.0), egui::vec2(120.0, 300.0));
        Self {
            anchor: body.center_top(),
            body,
            area,
            screen: area,
            nook: Nook::default(),
            menu_at: None,
            face: None,
            connected: false,
            settings: Settings::default(),
            voice: None,
            mood: None,
            bond: None,
            inner: None,
            character: Vec::new(),
            character_changed: false,
            traits: nudgeling_protocol::TraitLevels::default(),
            story: String::new(),
            accessories: Vec::new(),
            things: Vec::new(),
            worn_thing: None,
            wardrobe: Vec::new(),
            tasks: Vec::new(),
            weather: WeatherPlace::default(),
            search: SearchAccess::default(),
            audio: None,
            shortcuts: None,
            is_behind: false,
            album: Album::default(),
            alarms: Vec::new(),
            everyday: Everyday::default(),
            pomodoro: None,
            memories: Vec::new(),
            talks: Vec::new(),
            sources: None,
            figures: Vec::new(),
            current_figure: String::new(),
            own_name: String::new(),
            chosen_name: None,
            online_figures: None,
            version: String::new(),
            is_from_store: false,
            packs: Vec::new(),
            gallery: Vec::new(),
            inspecting: None,
            inspected: None,
            charades: None,
            cards: None,
            cards_beside: None,
            cards_at: None,
            cards_screen: area,
            is_close: false,
            notepad: None,
            dropped: None,
        }
    }
}

/// What the user did.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// Typed something.
    Text(String),
    /// Changed settings.
    SettingsChanged(SettingsChange),
    /// Looks at what is remembered.
    MemoriesRequested,
    /// Deleted a memory.
    MemoryForgotten(i64),
    /// Looks at the conversations that were kept.
    TalksRequested,
    /// Deleted one of them, `None`: all.
    TalksForgotten(Option<i64>),
    /// The user decides what it is like.
    CharacterShaped {
        traits: Option<nudgeling_protocol::TraitLevels>,
        story: Option<String>,
    },
    /// Takes its character back to how it was at first.
    CharacterReset,
    /// Removes this page of the diary.
    DiaryPageRemoved(String),
    /// Reads this page of the diary, `None`: opened the book.
    DiaryRead(Option<String>),
    /// The figure is to read this page of the diary aloud.
    DiaryReadAloud(String),
    /// Put a piece into this spot of its own place, or nothing.
    NookArranged {
        /// From left to right, the last one is the floor.
        spot: u8,
        /// `None`: it is to be free.
        piece: Option<Keepsake>,
    },
    /// The place is where the figure stands, or where it likes to be.
    NookSettled(bool),
    /// The figure is to go there.
    NookVisited,
    /// Removes this picture from the album.
    PhotoRemoved(String),
    /// Chose a model.
    FigureChosen(String),
    /// A [`GarmentEntry`] goes on or off.
    GarmentSwitched {
        /// Its `id`.
        id: String,
        /// Whether it is on now.
        on: bool,
    },
    /// Looks at the figures on the internet.
    OnlineFiguresRequested,
    /// Wants one of them, by its `id`.
    OnlineFigureWanted(String),
    /// Wants to do this together, or to see it done.
    Together(Together),
    /// Wants to know whether its programs are up to date.
    UpdatesRequested,
    /// Looks at the speakers and microphones.
    AudioDevicesRequested,
    /// Chose one by its `id`, or that of the system.
    AudioDeviceChosen(AudioUse, Option<String>),
    /// Wants to choose a key for this.
    KeyWanted(KeyUse),
    /// Wants no key for this.
    KeyDropped(KeyUse),
    /// Does not want to choose a key after all.
    KeysKept,
    /// Something from a content folder to wear, by its `name`.
    ThingChosen(String),
    /// Wants to see the content folders and what is in the current figure
    /// (`None`), or what is in this.
    Inspect(Option<InspectTarget>),
    /// Guesses, asks for help or gives up in charades.
    Charades(CharadesPick),
    /// Does something with the cards.
    CardPicked {
        /// Of the table the user saw.
        step: u32,
        /// What.
        pick: CardPick,
    },
    /// Offers a snack.
    FoodServed(Food),
    /// Wants to play hide and seek.
    HideAndSeek,
    /// Wants this page of the menu; asked for in the ring.
    MenuWanted(Page),
    /// Wants the ring back instead of the menu.
    RingWanted,
    /// Writes in the ring, which therefore stays longer.
    RingUsed,
    /// Wants the figure behind the windows, or in front of them.
    BehindWanted(bool),
    /// Wants the figure put away.
    HideWanted,
    /// The ring around the figure closed, however it happened.
    RingClosed,
    /// Reminders, appointments, a pomodoro with a goal and the switches of
    /// [`Everyday`], as the daemon wants to hear it.
    Everyday(StageToDaemon),
    /// Wrote on the notepad or wants something there, as the daemon wants to
    /// hear it.
    Notepad(StageToDaemon),
    /// Decided what to do with something dropped.
    DropUsed(DropUse),
    /// Puts something on the list of tasks.
    TaskAdded(String),
    /// Gives the figure a name; empty: the one in its file again.
    FigureNamed(String),
    /// Gives it a key for the web search; empty: takes it away.
    SearchKeyGiven(Secret),
    /// Wants to know the weather there; empty: nowhere any more.
    WeatherPlaceNamed(String),
    /// Wants to know the weather wherever the computer is.
    WeatherLocated,
    /// Did one of the tasks.
    TaskDone(u32),
    /// Takes a task off the list.
    TaskDropped(u32),
    /// Somebody made a move on the board, and the game goes on.
    BoardMoved {
        /// What was special about it.
        moment: BoardMoment,
        /// The user did.
        by_user: bool,
    },
    /// A game on the board is over.
    BoardGameOver(BoardResult),
    /// Pressed yes or no.
    ConfirmationAnswered {
        /// The question.
        id: u64,
        /// Yes.
        accepted: bool,
        /// Until the program ends.
        for_session: bool,
    },
    /// Open the folder for own models.
    OpenFiguresFolder,
    /// Wants what is in this content folder, or not.
    PackSwitched {
        /// The name of the folder.
        name: String,
        /// From now on.
        on: bool,
    },
    /// Opened the gallery: there may be new content folders.
    PacksWanted,
    /// Wants to see the folder with the content folders.
    OpenPacksFolder,
    /// Open the data folder.
    OpenDataFolder,
    /// Wants to tell the makers about an answer that should not have been given.
    ReportWanted,
    /// Clicked a page that a search found.
    SourceWanted(nudgeling_protocol::WebPage),
    /// End the whole program; the figure asks back first.
    QuitRequested,
    /// The menu closed, however it happened.
    MenuClosed,
    /// The user holds the menu at its head and moves it.
    MenuGrabbed,
    /// And lets it go.
    MenuDropped,
    /// The same for the cards.
    CardsGrabbed,
    CardsDropped,
}

/// [`QuietHours`] that can be a field of a `Default` struct.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hours {
    /// Start, minutes of the day.
    pub from: u16,
    /// End.
    pub to: u16,
}

/// Field types as they travel: only the hours differ.
trait Wire {
    type Wire;
    fn to_wire(self) -> Self::Wire;
    fn from_wire(value: Self::Wire) -> Self;
}

macro_rules! same_on_the_wire {
    ($($type:ty),+) => {$(
        impl Wire for $type {
            type Wire = Self;
            fn to_wire(self) -> Self {
                self
            }
            fn from_wire(value: Self) -> Self {
                value
            }
        }
    )+};
}

same_on_the_wire!(
    bool, u8, u16, UiLanguage, Language, Accessory, MakesRoom, Ears
);

impl Wire for Hours {
    type Wire = QuietHours;
    fn to_wire(self) -> QuietHours {
        QuietHours {
            from: self.from,
            to: self.to,
        }
    }
    fn from_wire(value: QuietHours) -> Self {
        Self {
            from: value.from,
            to: value.to,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_fields_are_sent() {
        let change = SettingsChange {
            volume: Some(40),
            ..SettingsChange::default()
        };
        let StageToDaemon::ChangeSettings {
            volume,
            figure_size,
            quiet_hours,
            blossom,
            ..
        } = change.into_message()
        else {
            panic!("wrong message");
        };
        assert_eq!(volume, Some(40));
        assert_eq!((figure_size, quiet_hours, blossom), (None, None, None));
    }

    #[test]
    fn changes_merge_and_apply() {
        let mut change = SettingsChange {
            volume: Some(40),
            blossom: Some(true),
            ..SettingsChange::default()
        };
        change.merge(&SettingsChange {
            volume: Some(50),
            quiet_hours: Some(Hours { from: 60, to: 120 }),
            ..SettingsChange::default()
        });
        let mut settings = Settings::default();
        change.apply_to(&mut settings);
        assert_eq!(settings.volume, 50);
        assert_eq!(settings.blossom, Some(true));
        assert_eq!(settings.blossom_color, None);
        assert_eq!(settings.quiet_hours, Hours { from: 60, to: 120 });
    }

    #[test]
    fn settings_come_from_their_message_only() {
        let message = DaemonToStage::StageSettings {
            ragdoll_falls: true,
            nudges_windows: false,
            follows_windows: false,
            shoved_in_front: false,
            lively: true,
            microphone: true,
            remembers_talks: false,
            lean_graphics: false,
            quiet_hours: QuietHours { from: 1, to: 2 },
            volume: 80,
            pace: 90,
            foley: true,
            foley_volume: 60,
            noises: true,
            noises_volume: 80,
            figure_size: 100,
            barge_in: false,
            needs_name: true,
            blossom: None,
            blossom_color: Some(BlossomColor::Blue),
            figure_voice: Some(FigureVoice::Eric),
            ui_language: UiLanguage::En,
            figure_language: Language::Ja,
            strict_needs: true,
            reads_titles: true,
            notices_typing: false,
            remembers_titles: true,
            remembers_songs: true,
            kept_talk_days: 30,
            dances_along: true,
            comic_effects: false,
            keepsakes: true,
            finds: true,
            daily: true,
            watches_games: true,
            comments_games: false,
            notices_computer: false,
            notices_flashing: false,
            starts_with_system: Some(false),
            full_access: Some(true),
            accessory: Accessory::Crown,
            accessories: vec![Accessory::Crown],
            has_visitors: false,
            mischief: false,
            makes_room: MakesRoom::Always,
            ears: Ears::Auto,
            looks_up: false,
            raw_microphone: Some(true),
            looks_for_updates: false,
        };
        let settings = Settings::from_message(&message).unwrap_or_default();
        assert_eq!(settings.quiet_hours, Hours { from: 1, to: 2 });
        assert_eq!(settings.blossom_color, Some(BlossomColor::Blue));
        assert_eq!(settings.ui_language, UiLanguage::En);
        assert_eq!(settings.accessory, Accessory::Crown);
        let other = DaemonToStage::Dances { files: Vec::new() };
        assert_eq!(Settings::from_message(&other), None);
    }
}
