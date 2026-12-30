//! Reads the text in a picture with what the system brings along, on this
//! computer and without a model of our own.

use std::time::Duration;

use crate::Picture;

/// A large picture full of text takes a few seconds.
const PATIENCE: Duration = Duration::from_secs(20);

/// Why no text was read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadingError {
    /// This system cannot do it, or has no language for it installed.
    #[error("this system cannot read text in pictures")]
    Unsupported,
    /// It took too long.
    #[error("reading the picture takes too long")]
    NoAnswer,
    /// Anything else.
    #[error("the picture cannot be read: {0}")]
    Failed(String),
}

#[cfg(windows)]
use crate::windows::reading as backend;

#[cfg(not(windows))]
mod backend {
    use super::{Picture, ReadingError};

    pub(super) const fn is_supported() -> bool {
        false
    }

    pub(super) fn read(_picture: &Picture) -> Result<String, ReadingError> {
        Err(ReadingError::Unsupported)
    }
}

/// Whether text in pictures can be read here. May block for a moment.
#[must_use]
pub fn reads_pictures() -> bool {
    crate::camera::in_time(PATIENCE, backend::is_supported).unwrap_or(false)
}

/// The text in `picture`, line by line; empty if there is none. Blocks.
///
/// # Errors
/// See [`ReadingError`].
pub fn read_picture(picture: Picture) -> Result<String, ReadingError> {
    crate::camera::in_time(PATIENCE, move || backend::read(&picture))
        .unwrap_or(Err(ReadingError::NoAnswer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_picture_has_no_text() {
        let white = Picture {
            width: 200,
            height: 100,
            rgb: vec![255; 200 * 100 * 3],
        };
        match read_picture(white) {
            Ok(text) => assert_eq!(text, ""),
            Err(err) => assert_eq!(err, ReadingError::Unsupported),
        }
    }

    #[test]
    fn a_broken_picture_is_refused() {
        let broken = Picture {
            width: 4000,
            height: 4000,
            rgb: vec![0; 12],
        };
        assert!(read_picture(broken).is_err());
    }
}
