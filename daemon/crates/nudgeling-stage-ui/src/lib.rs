//! Menu, speech bubble and small drawings of the stage (egui).
//!
//! The crate draws and reports; it talks to nobody. The stage fills
//! [`UiInput`] every frame, calls [`Ui::show`] and acts on the [`UiEvent`]s.
//! All positions are egui points inside the overlay window.

mod bubble;
pub mod card_art;
mod cards;
mod changes;
mod charades;
mod draw;
mod drop_offer;
mod effects;
mod hand;
mod menu;
mod model;
mod notes;
mod radial;
mod random;
mod sources;
pub mod style;
mod talk;
pub mod text;
mod ui;
pub mod widgets;

pub use bubble::{Question, place as place_bubble};
pub use effects::Effect;
pub use menu::{BoardScene, Page, Pieces, page_height, place as place_menu};
pub use model::{
    Album, AudioDevices, Bond, CharadesView, DropView, Everyday, FigureEntry, FigureReport,
    GarmentEntry, HandView, Hours, InnerLife, InspectTarget, Inspected, Nook, NotepadView,
    PackFile, PackReport, Report, SearchAccess, Settings, SettingsChange, Shortcuts, UiEvent,
    UiInput, Voice, WeatherPlace, WingClips,
};
pub use notes::Look;
pub use nudgeling_games::{Sign, four, tictactoe};
pub use sources::Sources;
pub use ui::Ui;
