//! Where this computer is, from the location service of the system. Only asked
//! when the user switched it on.

use std::time::Duration;

use crate::camera::in_time;

/// Coordinates in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    /// North is positive.
    pub latitude: f64,
    /// East is positive.
    pub longitude: f64,
}

/// Why the system does not tell.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LocationError {
    /// This system has no such service, or none that is supported.
    #[error("this system does not tell where it is")]
    Unsupported,
    /// The system's privacy settings forbid it, or the user just did.
    #[error("the system's privacy settings do not allow it")]
    NotAllowed,
    /// It did not find out in time.
    #[error("the location service does not answer")]
    NoAnswer,
    /// Anything else.
    #[error("the location service failed: {0}")]
    Failed(String),
}

/// Finds out where the computer is. Replaced in tests, so that they never ask
/// the system.
pub trait Locator: Send + Sync + std::fmt::Debug {
    /// Whether there is such a service. Does not ask it.
    fn is_supported(&self) -> bool;
    /// Asks it. The system may ask the user first. Blocks, but not longer than
    /// `patience`.
    ///
    /// # Errors
    /// See [`LocationError`].
    fn locate(&self, patience: Duration) -> Result<Location, LocationError>;
}

/// The service of this system (so far on Windows only).
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemLocator;

#[cfg(windows)]
use crate::windows::location as backend;

#[cfg(not(windows))]
mod backend {
    use super::{Location, LocationError};

    pub(super) const fn locate() -> Result<Location, LocationError> {
        Err(LocationError::Unsupported)
    }
}

impl Locator for SystemLocator {
    fn is_supported(&self) -> bool {
        cfg!(windows)
    }

    fn locate(&self, patience: Duration) -> Result<Location, LocationError> {
        in_time(patience, backend::locate).unwrap_or(Err(LocationError::NoAnswer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows may ask the user, so only on request:
    /// `cargo test -p nudgeling-desktop real_location -- --ignored`
    #[test]
    #[ignore = "asks the system where it is"]
    fn real_location() {
        let found = SystemLocator.locate(Duration::from_secs(60));
        let found = found.expect("location");
        assert!(found.latitude.abs() <= 90.0 && found.longitude.abs() <= 180.0);
    }
}
