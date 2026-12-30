//! The microphone without what its driver does to the sound.

use crate::Result;

/// Records until it is dropped.
#[derive(Debug)]
pub struct RawMicrophone {
    #[cfg(windows)]
    _inner: crate::windows::raw_microphone::Recording,
}

impl RawMicrophone {
    /// Whether this system can do it at all.
    #[must_use]
    pub const fn is_supported() -> bool {
        cfg!(windows)
    }

    /// Opens the device `id` (as the sound system of Windows names it), or that
    /// of the system. `hear` gets the samples, channel after channel, with the
    /// number of channels and the sample rate. `gone` is called if it ends by
    /// itself: the device is not there any more, or the system uses another one
    /// now.
    ///
    /// # Errors
    /// [`crate::DesktopError::Unsupported`] on other systems; there is no such device, or
    /// its driver gives no such sound.
    pub fn open(
        id: Option<&str>,
        hear: impl FnMut(&[f32], usize, u32) + Send + 'static,
        gone: impl FnOnce() + Send + 'static,
    ) -> Result<Self> {
        #[cfg(windows)]
        return crate::windows::raw_microphone::Recording::open(id, hear, gone)
            .map(|inner| Self { _inner: inner });
        #[cfg(not(windows))]
        {
            let _ = (id, hear, gone);
            Err(crate::DesktopError::Unsupported {
                backend: crate::platform_adapter().backend(),
                operation: "raw_microphone",
                hint: "the microphone is opened as always",
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens no real one.
    #[test]
    fn an_unknown_microphone_is_an_error() {
        assert!(RawMicrophone::open(Some("no such microphone"), |_, _, _| {}, || {}).is_err());
    }
}
