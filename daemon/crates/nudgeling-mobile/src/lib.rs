//! The figure on a phone. [`Room`] puts the behaviour of the desktop stage into
//! a room as large as the screen; `android` and `ios` are the bridges to the app.
//!
//! Without the daemon it has a small life of its own, see [`life`]. So far a
//! trial: no connection to the PC, so no talks and no voice.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;
pub mod life;
pub mod pace;
pub mod room;

pub use life::Care;
pub use pace::{Pace, Report};
pub use room::{Resident, Room, Touch, View};
