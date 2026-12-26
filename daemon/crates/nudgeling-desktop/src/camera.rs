//! One picture from the webcam. The device is only open while it is taken.

use std::sync::mpsc;
use std::time::Duration;

use crate::Picture;

/// A camera that is used by someone else may never answer.
const PATIENCE: Duration = Duration::from_secs(12);

/// Why there is no picture.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CameraError {
    /// No camera, or none that this system gives access to.
    #[error("there is no camera")]
    NoCamera,
    /// The system's privacy settings forbid it.
    #[error(
        "the system does not allow this program to use the camera (privacy settings, or on Linux the rights on /dev/video)"
    )]
    NotAllowed,
    /// It did not deliver in time.
    #[error("the camera does not answer, maybe another program uses it")]
    NoAnswer,
    /// Anything else.
    #[error("the camera failed: {0}")]
    Failed(String),
}

/// Takes pictures. Replaced in tests, so that they never open a camera.
pub trait Camera: Send + Sync + std::fmt::Debug {
    /// `true` if there is one. Does not open it.
    fn is_there(&self) -> bool;
    /// Opens it, takes one picture and closes it again. Blocks.
    ///
    /// # Errors
    /// See [`CameraError`].
    fn take_picture(&self) -> Result<Picture, CameraError>;
}

/// The first camera of this computer (on Windows and Linux).
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemCamera;

#[cfg(windows)]
use crate::windows::camera as backend;

#[cfg(target_os = "linux")]
use crate::linux::camera as backend;

#[cfg(not(any(windows, target_os = "linux")))]
mod backend {
    use super::{CameraError, Picture};

    pub(super) const fn is_there() -> bool {
        false
    }

    pub(super) const fn take_picture() -> Result<Picture, CameraError> {
        Err(CameraError::NoCamera)
    }
}

impl Camera for SystemCamera {
    fn is_there(&self) -> bool {
        in_time(PATIENCE, backend::is_there).unwrap_or(false)
    }

    fn take_picture(&self) -> Result<Picture, CameraError> {
        in_time(PATIENCE, backend::take_picture).unwrap_or(Err(CameraError::NoAnswer))
    }
}

/// Runs `work` on a thread of its own; `None` if it takes too long.
pub(crate) fn in_time<T: Send + 'static>(
    patience: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(patience).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only lists devices: no camera is opened.
    #[test]
    fn looks_for_a_camera_without_opening_it() {
        let _ = SystemCamera.is_there();
    }

    /// Opens the real camera, so only on request:
    /// `cargo test -p nudgeling-desktop real_camera -- --ignored`
    #[test]
    #[ignore = "opens the webcam"]
    fn real_camera() {
        let picture = SystemCamera.take_picture().expect("picture");
        assert!(picture.width >= 160 && picture.height >= 120, "{picture:?}");
        let sum: u64 = picture.rgb.iter().copied().map(u64::from).sum();
        assert!(sum > 0, "all black");
    }
}
