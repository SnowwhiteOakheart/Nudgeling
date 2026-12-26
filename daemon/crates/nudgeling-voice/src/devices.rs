//! Which speakers and which microphone it uses: those of the system, or some
//! the user chose. While the chosen one is not there, that of the system stands
//! in for it.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use nudgeling_protocol::{AudioDevice, AudioUse};

use crate::audio::AudioError;

/// While another device stands in, the chosen one is looked for this often.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// The device the user wants for one purpose; none = that of the system. Cheap
/// to clone, a change reaches whoever has the device open.
#[derive(Debug, Clone, Default)]
pub struct DeviceChoice(Arc<Mutex<Option<AudioDevice>>>);

impl DeviceChoice {
    /// What the user chose.
    #[must_use]
    pub fn get(&self) -> Option<AudioDevice> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Uses `device` from now on.
    pub fn set(&self, device: Option<AudioDevice>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = device;
    }

    fn id(&self) -> Option<String> {
        self.get().map(|device| device.id)
    }
}

/// The choice for every purpose. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct AudioChoices {
    output: DeviceChoice,
    input: DeviceChoice,
}

impl AudioChoices {
    /// The choice for `what`.
    #[must_use]
    pub const fn of(&self, what: AudioUse) -> &DeviceChoice {
        match what {
            AudioUse::Output => &self.output,
            AudioUse::Input => &self.input,
        }
    }
}

/// The devices for `what` that are there right now, by name. Blocks shortly.
#[must_use]
pub fn list(what: AudioUse) -> Vec<AudioDevice> {
    let host = cpal::default_host();
    let named = |device: cpal::Device| {
        Some(AudioDevice {
            id: device.id().ok()?.to_string(),
            name: device.description().ok()?.name().to_owned(),
        })
    };
    let found: Result<Vec<_>, _> = match what {
        AudioUse::Output => host
            .output_devices()
            .map(|all| all.filter_map(named).collect()),
        AudioUse::Input => host
            .input_devices()
            .map(|all| all.filter_map(named).collect()),
    };
    let mut devices = found.unwrap_or_else(|err| {
        tracing::warn!(?what, %err, "audio devices not listed");
        Vec::new()
    });
    devices.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    devices
}

fn find(id: &str) -> Option<cpal::Device> {
    cpal::default_host().device_by_id(&id.parse().ok()?)
}

fn of_system(what: AudioUse) -> Result<cpal::Device, AudioError> {
    let host = cpal::default_host();
    match what {
        AudioUse::Output => host.default_output_device(),
        AudioUse::Input => host.default_input_device(),
    }
    .ok_or(AudioError::NoDevice(match what {
        AudioUse::Output => "output",
        AudioUse::Input => "input",
    }))
}

/// What was wanted when the present device was opened.
#[derive(Debug)]
struct Opened {
    wanted: Option<String>,
    /// The wanted one was not there.
    is_missing: bool,
    next_look: Instant,
}

/// Opens the device of a [`DeviceChoice`] and tells when it is time for another.
/// Lives on the thread of the stream.
#[derive(Debug)]
pub(crate) struct Follower {
    what: AudioUse,
    choice: DeviceChoice,
    opened: RefCell<Opened>,
}

impl Follower {
    pub(crate) fn new(what: AudioUse, choice: DeviceChoice) -> Self {
        Self {
            what,
            choice,
            opened: RefCell::new(Opened {
                wanted: None,
                is_missing: false,
                next_look: Instant::now(),
            }),
        }
    }

    /// Lets `open` have the chosen device, or that of the system if the chosen
    /// one is not there or does not work.
    pub(crate) fn open<S>(
        &self,
        open: impl Fn(&cpal::Device) -> Result<S, AudioError>,
    ) -> Result<S, AudioError> {
        let wanted = self.choice.id();
        let chosen = wanted.as_deref().and_then(find);
        self.note(wanted, chosen.is_some());
        if let Some(device) = chosen {
            match open(&device) {
                Ok(stream) => return Ok(stream),
                Err(err) => {
                    tracing::warn!(what = ?self.what, %err, "the chosen audio device does not work");
                }
            }
        }
        open(&of_system(self.what)?)
    }

    fn note(&self, wanted: Option<String>, is_there: bool) {
        *self.opened.borrow_mut() = Opened {
            is_missing: wanted.is_some() && !is_there,
            wanted,
            next_look: Instant::now() + LOOK_EVERY,
        };
    }

    /// The user chose another device, or the chosen one is back.
    pub(crate) fn is_outdated(&self) -> bool {
        self.is_outdated_at(Instant::now(), |id| find(id).is_some())
    }

    fn is_outdated_at(&self, now: Instant, is_there: impl FnOnce(&str) -> bool) -> bool {
        let mut opened = self.opened.borrow_mut();
        if self.choice.id() != opened.wanted {
            return true;
        }
        if !opened.is_missing || now < opened.next_look {
            return false;
        }
        opened.next_look = now + LOOK_EVERY;
        opened.wanted.as_deref().is_some_and(is_there)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str) -> Option<AudioDevice> {
        Some(AudioDevice {
            id: id.into(),
            name: "Headset".into(),
        })
    }

    #[test]
    fn follows_the_choice_and_waits_for_a_missing_device() {
        let choices = AudioChoices::default();
        let choice = choices.of(AudioUse::Input).clone();
        let follower = Follower::new(AudioUse::Input, choice.clone());
        let later = |s| Instant::now() + Duration::from_secs(s);
        follower.note(None, false);
        assert!(!follower.is_outdated_at(later(9), |_| true), "the system's");
        choices.of(AudioUse::Output).set(device("a"));
        assert!(!follower.is_outdated_at(later(9), |_| true), "not its own");
        choice.set(device("a"));
        assert!(follower.is_outdated_at(later(0), |_| false), "chosen");

        follower.note(choice.id(), false);
        assert!(!follower.is_outdated_at(later(0), |_| true), "not so often");
        assert!(!follower.is_outdated_at(later(9), |_| false), "still away");
        assert!(!follower.is_outdated_at(later(10), |_| true), "just looked");
        assert!(follower.is_outdated_at(later(20), |id| id == "a"), "back");

        follower.note(choice.id(), true);
        assert!(!follower.is_outdated_at(later(9), |_| true), "has it");
        choice.set(None);
        assert!(follower.is_outdated_at(later(0), |_| true));
    }

    #[test]
    fn a_strange_id_is_no_device() {
        assert!(find("").is_none());
        assert!(find("nonsense").is_none());
        // Machines without any have none, but nothing panics.
        let _ = (list(AudioUse::Output), list(AudioUse::Input));
    }
}
