//! Plain data going in and out of the UI.

use egui::{Pos2, Rect};
use nudgeling_protocol::{
    AlarmItem, BlossomColor, BoardResult, DaemonToStage, Food, Language, MemoryItem, MoodLabel,
    NeedBars, QuietHours, StageToDaemon, Temperament, Together, UiLanguage, VoiceState,
};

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
                let DaemonToStage::StageSettings { $($name,)+ $($optional,)+ } = message else {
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
    /// Its character.
    temperament: Temperament,
    /// It can starve and feel neglected.
    strict_needs: bool,
    /// Looks at the titles of windows.
    reads_titles: bool,
    /// Notices that the user types, never what.
    notices_typing: bool,
    /// Window titles are stored and given to the language model.
    remembers_titles: bool
    ;
    /// Wears the blossom; `None` until the bond allows it.
    blossom: bool,
    /// Color of the blossom; `None` until the bond allows a choice.
    blossom_color: BlossomColor
);

/// What the menu shows before the daemon reported: everything off, full size.
impl Default for Settings {
    fn default() -> Self {
        Self {
            ragdoll_falls: false,
            nudges_windows: false,
            lively: false,
            microphone: false,
            remembers_talks: false,
            lean_graphics: false,
            quiet_hours: Hours::default(),
            volume: 100,
            figure_size: 100,
            barge_in: false,
            needs_name: false,
            ui_language: UiLanguage::default(),
            figure_language: Language::default(),
            temperament: Temperament::default(),
            strict_needs: false,
            reads_titles: false,
            notices_typing: false,
            remembers_titles: false,
            blossom: None,
            blossom_color: None,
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

/// A model the user can choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureEntry {
    /// File name, sent back in [`UiEvent::FigureChosen`].
    pub file: String,
    /// Name shown.
    pub title: String,
}

/// The snack in the figure's hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodView {
    /// What it is.
    pub food: Food,
    /// Middle of the picture.
    pub center: Pos2,
    /// Height of the figure; the picture is sized by it.
    pub figure_height: f32,
    /// How much is left, `1` whole, `0` eaten.
    pub left: f32,
}

/// Everything the UI needs to know for one frame.
#[derive(Debug, Clone)]
pub struct UiInput {
    /// The bubble sits above this point (top of the head).
    pub anchor: Pos2,
    /// Body of the figure; the menu goes beside it.
    pub body: Rect,
    /// Visible part of the window; panels stay inside.
    pub area: Rect,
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
    /// The alarms that are set.
    pub alarms: Vec<AlarmItem>,
    /// How the pomodoro stands, if one runs.
    pub pomodoro: Option<String>,
    /// Last `memories`.
    pub memories: Vec<MemoryItem>,
    /// Models to choose from.
    pub figures: Vec<FigureEntry>,
    /// File of the model on screen.
    pub current_figure: String,
    /// The optional dances are not loaded yet: offer them.
    pub offers_dances: bool,
    /// Version of the program, shown under System.
    pub version: String,
}

impl Default for UiInput {
    fn default() -> Self {
        let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let body = Rect::from_min_size(egui::pos2(580.0, 420.0), egui::vec2(120.0, 300.0));
        Self {
            anchor: body.center_top(),
            body,
            area,
            connected: false,
            settings: Settings::default(),
            voice: None,
            mood: None,
            bond: None,
            inner: None,
            alarms: Vec::new(),
            pomodoro: None,
            memories: Vec::new(),
            figures: Vec::new(),
            current_figure: String::new(),
            offers_dances: false,
            version: String::new(),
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
    /// Chose a model.
    FigureChosen(String),
    /// Wants to do this together, or to see it done.
    Together(Together),
    /// Wants the optional dances.
    MoreDancesRequested,
    /// Offers a snack.
    FoodServed(Food),
    /// Wants to play hide and seek.
    HideAndSeek,
    /// A game of tic-tac-toe is over.
    BoardGameOver(BoardResult),
    /// Pressed yes or no.
    ConfirmationAnswered {
        /// The question.
        id: u64,
        /// Yes.
        accepted: bool,
    },
    /// Open the folder for own models.
    OpenFiguresFolder,
    /// Open the data folder.
    OpenDataFolder,
    /// End the whole program.
    QuitRequested,
    /// The menu closed, however it happened.
    MenuClosed,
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

same_on_the_wire!(bool, u8, UiLanguage, Language, Temperament);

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
            lively: true,
            microphone: true,
            remembers_talks: false,
            lean_graphics: false,
            quiet_hours: QuietHours { from: 1, to: 2 },
            volume: 80,
            figure_size: 100,
            barge_in: false,
            needs_name: true,
            blossom: None,
            blossom_color: Some(BlossomColor::Blue),
            ui_language: UiLanguage::En,
            figure_language: Language::Ja,
            temperament: Temperament::Shy,
            strict_needs: true,
            reads_titles: true,
            notices_typing: false,
            remembers_titles: true,
        };
        let settings = Settings::from_message(&message).unwrap_or_default();
        assert_eq!(settings.quiet_hours, Hours { from: 1, to: 2 });
        assert_eq!(settings.blossom_color, Some(BlossomColor::Blue));
        assert_eq!(settings.ui_language, UiLanguage::En);
        let other = DaemonToStage::Dances { files: Vec::new() };
        assert_eq!(Settings::from_message(&other), None);
    }
}
