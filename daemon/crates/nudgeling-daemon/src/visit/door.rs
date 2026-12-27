//! At the door: the bell, and how the user answers it. A click counts, and so
//! do words, spoken or typed. Elsewhere only clicks do ([`crate::confirm`]),
//! but a visitor who came in by mistake does no harm.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nudgeling_brain::companion::friends::door::lets_in;
use nudgeling_protocol::{AudioUse, FoleySound, Language};
use tokio::sync::oneshot;

use crate::audio_devices::AudioSettings;
use crate::life::Life;

/// Lets the user answer with words while somebody waits. Cheap to clone; all
/// clones are the same door.
#[derive(Debug, Clone, Default)]
pub struct Door(Arc<Mutex<Option<oneshot::Sender<bool>>>>);

/// Somebody waits at the door until this is dropped.
#[derive(Debug)]
pub(super) struct Waiting {
    door: Door,
    answer: oneshot::Receiver<bool>,
}

impl Door {
    fn lock(&self) -> MutexGuard<'_, Option<oneshot::Sender<bool>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn waits(&self) -> Waiting {
        let (tell, answer) = oneshot::channel();
        *self.lock() = Some(tell);
        Waiting {
            door: self.clone(),
            answer,
        }
    }

    /// What `text` means for somebody who waits; `None` if nobody does or it is
    /// about something else.
    #[must_use]
    pub fn understands(&self, text: &str, languages: &[Language]) -> Option<bool> {
        self.lock().as_ref()?;
        languages.iter().find_map(|l| lets_in(text, *l))
    }

    /// Answers whoever waits. `false`: nobody does any more.
    pub fn answer(&self, comes_in: bool) -> bool {
        let tell = self.lock().take();
        tell.is_some_and(|tell| tell.send(comes_in).is_ok())
    }
}

impl Waiting {
    /// `None`: never answered with words.
    pub(super) async fn answered(&mut self) -> Option<bool> {
        (&mut self.answer).await.ok()
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        *self.door.lock() = None;
    }
}

/// Rings, as loud as the figure speaks.
#[derive(Debug, Clone, Default)]
pub struct Bell {
    /// Where it is heard; without it stays silent, as in tests.
    pub audio: Option<AudioSettings>,
    /// The user wants to hear nothing.
    pub muted: Arc<AtomicBool>,
}

impl Bell {
    pub(super) fn rings(&self, life: &Life, volume: u8) {
        let Some(audio) = &self.audio else { return };
        if !self.muted.load(Ordering::Relaxed) && life.may_ring() {
            let device = audio.choices().of(AudioUse::Output);
            life.foley().play(FoleySound::Bell, volume, device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn words_count_only_while_somebody_waits() {
        let door = Door::default();
        let languages = [Language::De, Language::En];
        assert_eq!(door.understands("Komm rein", &languages), None);
        assert!(!door.answer(true));
        let mut waiting = door.waits();
        assert_eq!(door.understands("Come in!", &languages), Some(true));
        assert_eq!(door.understands("Wie spät ist es?", &languages), None);
        assert!(door.clone().answer(false));
        assert_eq!(waiting.answered().await, Some(false));
        assert_eq!(door.understands("Komm rein", &languages), None, "once");
        drop(door.waits());
        assert!(!door.answer(true), "gone again");
    }
}
