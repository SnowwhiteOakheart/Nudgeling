//! # nudgeling-protocol
//!
//! Typed IPC contract between the Rust companion daemon and the stage.
//!
//! * [`DaemonToStage`] — commands and state the daemon pushes to the stage.
//! * [`StageToDaemon`] — acknowledgements, user input and status from the stage.
//!
//! ## Wire format
//!
//! Every message is a single JSON object, internally tagged by a `"type"`
//! field in `snake_case` (e.g. `{"type":"push_window", ...}`). All other
//! fields are flat on the same object. The GDScript client dispatches on the
//! `type` string, so **renaming a variant is a breaking protocol change** and
//! requires bumping [`PROTOCOL_VERSION`]. Golden tests in `tests/golden.rs`
//! pin the exact wire representation.
//!
//! The encoding is abstracted behind [`codec::Codec`] so a MessagePack codec
//! can be added later without touching message definitions. To keep that
//! possible, message types must not use `#[serde(untagged)]` or
//! `#[serde(flatten)]`.
//!
//! ## Coordinate system
//!
//! All screen coordinates are **physical desktop pixels** in the virtual
//! desktop space of the OS (origin = top-left of the primary monitor, may be
//! negative on multi-monitor setups). The stage converts them into overlay
//! local coordinates using the overlay geometry it reports in
//! [`StageToDaemon::Hello`].

pub mod base64;
mod cards;
pub mod codec;
mod geometry;
mod messages;

pub use cards::{
    Card, CardAct, CardGame, CardHand, CardMove, CardOutcome, CardPick, CardPlayer, CardSeat,
    CardTable, CardWish, HandCard, Paint, Rank, Suit,
};
pub use geometry::{HorizontalDirection, ScreenPoint, ScreenRect, WindowId};
pub use messages::*;

/// Version of the wire protocol. Bump on every breaking change.
pub const PROTOCOL_VERSION: u32 = 3;

/// Default TCP port of the daemon's WebSocket IPC endpoint (loopback only).
pub const DEFAULT_IPC_PORT: u16 = 47_800;
