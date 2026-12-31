//! The connection between the program on the computer and the user's own
//! devices, such as the phone, in the network at home.
//!
//! Both sides use this crate, so that there is one place that decides who gets
//! in. A device is paired once with a code the user reads from the screen of the
//! computer and types in ([`code`]); from then on both know each other's key.
//! Everything is encrypted by the Noise protocol ([`secure`]). A device can only
//! send what is in [`messages::ToHome`]: there is no console, no path of a file
//! and no window in it.

pub mod client;
pub mod code;
pub mod discovery;
pub mod keys;
pub mod messages;
pub mod secure;

pub use client::{Client, Event, Home, Refusal, Target};
pub use code::PairingCode;
pub use keys::{Keys, PublicKey};
pub use messages::{
    Ability, Clip, Figure, Hello, Place, Played, Speaker, ToDevice, ToHome, Welcome,
    bytes_to_samples, samples_to_bytes,
};

/// Where the computer listens for devices, TCP and UDP.
pub const PORT: u16 = 47_801;

/// Version of the messages. Additions need no new one: what a side does not know
/// it passes over.
pub const LINK_VERSION: u32 = 1;

/// What can go wrong with a connection.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    /// The network.
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    /// The other side is not who it should be, or somebody changed the data.
    #[error("encryption: {0}")]
    Noise(#[from] snow::Error),
    /// Not one of ours, or another version.
    #[error("the other side speaks something else")]
    Foreign,
    /// Nobody is being paired right now.
    #[error("no pairing is open")]
    NotPairing,
    /// The code was not the right one.
    #[error("wrong pairing code")]
    WrongCode,
    /// Not a device of this user.
    #[error("unknown device")]
    Stranger,
    /// Longer than anything that is sent.
    #[error("message too long")]
    TooLong,
    /// A message that is none.
    #[error("unreadable message: {0}")]
    Unreadable(#[from] serde_json::Error),
    /// Took too long.
    #[error("no answer in time")]
    TimedOut,
}
