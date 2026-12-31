//! The figure on a phone. [`Room`] puts the behaviour of the desktop stage into
//! a room as large as the screen; `android` and `ios` are the bridges to the app.
//!
//! Without the daemon it has a small life of its own, see [`life`]. Paired with
//! the user's computer (`home`), the figure moves between the two, and the
//! computer thinks and speaks for it (`sound`).

#[cfg(target_os = "android")]
mod android;
mod home;
#[cfg(target_os = "ios")]
mod ios;
pub mod life;
pub mod pace;
pub mod room;
pub mod sound;

pub use life::Care;
pub use pace::{Pace, Report};
pub use room::{Resident, Room, Touch, View};
pub use sound::Sound;
