//! Small sounds of what the figure does: the stage tells the moment, here it is
//! decided whether anybody should hear it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nudgeling_brain::initiative::is_quiet;
use nudgeling_protocol::FoleySound;
use nudgeling_voice::devices::DeviceChoice;
use nudgeling_voice::foley::FoleyPlayer;

use crate::settings::Settings;

/// What else is going on.
#[derive(Debug, Clone, Copy, Default)]
pub struct Moment {
    /// Of the day.
    pub minute: u16,
    /// The user put the figure away.
    pub is_hidden: bool,
    /// It only writes, as in a meeting.
    pub is_muted: bool,
    /// It speaks or is about to.
    pub is_talking: bool,
    /// The user holds the key to talk.
    pub user_talks: bool,
    /// A film, a game or slides fill the screen.
    pub is_screen_full: bool,
}

/// Whether one may hear it now.
#[must_use]
pub fn may_sound(settings: &Settings, now: Moment) -> bool {
    let hours = settings.quiet_hours;
    settings.foley
        && settings.foley_volume > 0
        && !is_quiet(now.minute, (hours.from, hours.to))
        && !now.is_hidden
        && !now.is_muted
        && !now.is_talking
        && !now.user_talks
        && !now.is_screen_full
}

/// The player, which begins with the first sound. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct Foley(Arc<Mutex<Player>>);

/// It is not tried again earlier than this after the speakers did not open.
const RETRY: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
struct Player {
    player: Option<FoleyPlayer>,
    failed: Option<Instant>,
}

impl Foley {
    fn player(&self) -> MutexGuard<'_, Player> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Plays `sound` on `device`, `volume` in percent.
    pub fn play(&self, sound: FoleySound, volume: u8, device: &DeviceChoice) {
        let mut it = self.player();
        if it.player.is_none() {
            if it.failed.is_some_and(|at| at.elapsed() < RETRY) {
                return;
            }
            it.player = FoleyPlayer::start(device)
                .inspect_err(|err| tracing::warn!(%err, "no small sounds"))
                .ok();
            it.failed = it.player.is_none().then(Instant::now);
        }
        if let Some(player) = &it.player {
            player.set_volume(volume);
            player.play(sound);
        }
    }

    /// What the speakers play may be one of these sounds, not music.
    #[must_use]
    pub fn is_sounding(&self) -> bool {
        self.player()
            .player
            .as_ref()
            .is_some_and(FoleyPlayer::is_sounding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_only_heard_where_it_disturbs_nobody() {
        let day = Moment {
            minute: 12 * 60,
            ..Moment::default()
        };
        assert!(!may_sound(&Settings::default(), day), "off at first");
        let settings = Settings {
            foley: true,
            ..Settings::default()
        };
        assert!(may_sound(&settings, day));
        let silent = [
            Moment {
                minute: 23 * 60,
                ..day
            },
            Moment {
                is_hidden: true,
                ..day
            },
            Moment {
                is_muted: true,
                ..day
            },
            Moment {
                is_talking: true,
                ..day
            },
            Moment {
                user_talks: true,
                ..day
            },
            Moment {
                is_screen_full: true,
                ..day
            },
        ];
        for moment in silent {
            assert!(!may_sound(&settings, moment), "{moment:?}");
        }
        assert!(!Foley::default().is_sounding(), "nothing is opened");
    }
}
