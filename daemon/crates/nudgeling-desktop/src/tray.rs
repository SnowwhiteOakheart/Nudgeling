//! An icon beside the clock with a menu. Windows only so far.

use crate::Result;

/// One line of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEntry {
    /// Something to choose.
    Choice {
        /// Comes back in [`TrayEvent::Chosen`]; not 0.
        id: u16,
        /// What it says.
        text: String,
        /// With a tick.
        checked: bool,
        /// Can be chosen.
        enabled: bool,
    },
    /// Opens another menu; grey if that is empty.
    More {
        /// What it says.
        text: String,
        /// What is in there.
        entries: Vec<TrayEntry>,
    },
    /// Separates what is above from what is below.
    Line,
}

/// What the user did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// Clicked the icon.
    Clicked,
    /// Chose this entry of the menu.
    Chosen(u16),
    /// Logs off or shuts the computer down: the program has a few seconds to
    /// end by itself.
    SessionEnds,
}

/// Gets the events, on a thread of the icon. Must return at once.
pub type OnTrayEvent = Box<dyn Fn(TrayEvent) + Send>;

/// The icon; gone when dropped.
#[derive(Debug)]
pub struct Tray {
    #[cfg(windows)]
    icon: crate::windows::tray::TrayIcon,
}

impl Tray {
    /// Shows the icon of this program, still without a menu.
    ///
    /// # Errors
    /// The system has no such place, or refuses.
    #[cfg_attr(not(windows), allow(clippy::needless_pass_by_value))]
    pub fn start(title: &str, on_event: OnTrayEvent) -> Result<Self> {
        #[cfg(windows)]
        {
            let icon = crate::windows::tray::TrayIcon::start(title, on_event, false)?;
            Ok(Self { icon })
        }
        #[cfg(not(windows))]
        {
            let _ = (title, on_event);
            Err(crate::DesktopError::Os {
                code: -1,
                message: "no icon beside the clock on this system".into(),
            })
        }
    }

    /// What the menu shows from now on.
    pub fn set_menu(&self, entries: Vec<TrayEntry>) {
        #[cfg(windows)]
        self.icon.set_menu(entries);
        #[cfg(not(windows))]
        drop(entries);
    }
}
