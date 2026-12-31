//! The figure on a phone. [`Room`] puts the behaviour of the desktop stage into
//! a room as large as the screen; `android` and `ios` are the bridges to the app.
//!
//! So far a trial: no connection to the daemon, no menu.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;
pub mod pace;
pub mod room;

pub use pace::{Pace, Report};
pub use room::{Room, Touch, View};
