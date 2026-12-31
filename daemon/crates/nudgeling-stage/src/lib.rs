//! The figure on the desktop. Everything but `app` works without window and
//! graphics card.
//!
//! [`stage::Stage`] ties everything together: messages of the daemon, the
//! mouse and the time go in; the pose of the rig, the place of the window, the
//! camera, what the UI shows and answers to the daemon come out.
//! [`ipc::Client`] is the link to the daemon.

pub mod app;
pub mod ball;
pub mod bedtime;
pub mod body;
pub mod caress;
pub mod chase;
pub mod click_mask;
pub mod clicks;
pub mod closeup;
pub mod controller;
pub mod corner;
pub mod door;
pub mod doorway;
pub mod emotes;
pub mod figures;
pub mod finds;
pub mod foley;
mod furniture;
pub mod geom;
pub mod glass;
pub mod groove;
pub mod hands;
pub mod hide_and_seek;
pub mod icon_play;
pub mod inspecting;
pub mod interaction;
pub mod ipc;
pub mod keepsakes;
pub mod layout;
pub mod ledge;
pub mod light;
pub mod mat;
pub mod meal;
pub mod options;
pub mod panel_place;
pub mod pastime;
pub mod paths;
pub mod photos;
pub mod relay;
pub mod rhythm;
pub mod ring;
pub mod shadows;
pub mod shoes;
pub mod shove;
mod snacks;
pub mod space;
pub mod stage;
#[cfg(feature = "window")]
pub mod starter;
#[cfg(test)]
mod test_rig;
pub mod throws;
pub mod toss;
mod touch;
pub mod treat;
pub mod ui_model;
pub mod weather_props;

pub use options::Options;
pub use stage::{Monitor, PointerEvent, Request, Stage};
