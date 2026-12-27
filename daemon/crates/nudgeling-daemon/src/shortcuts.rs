//! The keys the user chose, which work everywhere: which one is to be chosen,
//! and what happens to those that are.

use std::time::{Duration, Instant};

use nudgeling_desktop::KeyChord;
use nudgeling_protocol::KeyUse;

/// What the user chooses a key for; also what the menu shows of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wanted {
    /// Nothing = the user is not choosing.
    pub what: Option<KeyUse>,
    /// The last key pressed is needed to type.
    pub needs_modifier: bool,
}

/// How a choice ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    /// This one.
    Key(KeyChord),
    /// None of them: Esc, or nothing for too long.
    Nothing,
}

/// The user is choosing a key.
#[derive(Debug)]
pub struct Choosing {
    /// What for.
    pub what: KeyUse,
    /// The last key pressed is needed to type.
    pub needs_modifier: bool,
    since: Instant,
    /// Everything was up once, so what is down now is meant.
    is_ready: bool,
    /// Ctrl, Alt or Shift: more may follow until it is up again.
    alone: Option<KeyChord>,
}

impl Choosing {
    const PATIENCE: Duration = Duration::from_secs(20);
    const ESCAPE: KeyChord = KeyChord::only(0x1B);

    /// Begins at `now`.
    #[must_use]
    pub const fn new(what: KeyUse, now: Instant) -> Self {
        Self {
            what,
            needs_modifier: false,
            since: now,
            is_ready: false,
            alone: None,
        }
    }

    /// `pressed`: what is down now. Returns how it ended, once it has.
    pub fn look(&mut self, pressed: Option<KeyChord>, now: Instant) -> Option<Chosen> {
        if now.saturating_duration_since(self.since) > Self::PATIENCE {
            return Some(Chosen::Nothing);
        }
        if !self.is_ready {
            self.is_ready = pressed.is_none();
            return None;
        }
        let chord = match pressed {
            Some(Self::ESCAPE) => return Some(Chosen::Nothing),
            Some(chord) if chord.is_modifier() => {
                self.alone.get_or_insert(chord);
                return None;
            }
            Some(chord) => chord,
            None => self.alone?,
        };
        if chord.is_out_of_the_way() {
            return Some(Chosen::Key(chord));
        }
        self.alone = None;
        self.is_ready = false;
        self.needs_modifier = true;
        None
    }
}

/// Follows whether one key is held.
#[derive(Debug, Default)]
pub struct Follower {
    chord: Option<KeyChord>,
    /// It was up since it was chosen: choosing it does not use it.
    is_ready: bool,
    is_held: bool,
}

impl Follower {
    /// Returns whether it is held, if that changed. `chord` is `None` while it
    /// must not do anything.
    pub fn look(
        &mut self,
        chord: Option<KeyChord>,
        is_held: impl FnOnce(KeyChord) -> bool,
    ) -> Option<bool> {
        if self.chord != chord {
            self.chord = chord;
            self.is_ready = false;
        }
        let is_down = chord.is_some_and(is_held);
        self.is_ready |= !is_down;
        let now = is_down && self.is_ready;
        (std::mem::replace(&mut self.is_held, now) != now).then_some(now)
    }
}

/// A key that does one thing when it goes down.
///
/// Asking for the keys gets no answer while a program with more rights is in
/// front, so it is registered with the system if that is possible, and only
/// watched otherwise. `K` keeps it registered.
#[derive(Debug)]
pub struct OneShot<K> {
    registered: Option<(KeyChord, Option<K>)>,
    follower: Follower,
}

impl<K> Default for OneShot<K> {
    fn default() -> Self {
        Self {
            registered: None,
            follower: Follower::default(),
        }
    }
}

impl<K> OneShot<K> {
    /// Whether `key` needs a look all the time; one that is registered with
    /// the system tells by itself.
    #[must_use]
    pub fn is_watched(&self, key: Option<KeyChord>) -> bool {
        let is_registered = matches!(&self.registered, Some((own, Some(_))) if Some(*own) == key);
        key.is_some() && !is_registered
    }

    /// Follows the choice of `key`. Returns whether a watched one was pressed;
    /// a registered one tells by itself. While the user `is_choosing` a key,
    /// none does anything.
    pub fn look(
        &mut self,
        key: Option<KeyChord>,
        is_choosing: bool,
        is_held: impl Fn(KeyChord) -> bool,
        register: impl FnOnce(KeyChord) -> Option<K>,
    ) -> bool {
        let usable = key.filter(|_| !is_choosing);
        if self.registered.as_ref().map(|(key, _)| *key) != key {
            // Given back first; the new one only once it was let go, choosing
            // it does not use it.
            self.registered = None;
            if let Some(key) = usable
                && !is_held(key)
            {
                self.registered = Some((key, register(key)));
            }
        }
        let is_registered = matches!(self.registered, Some((_, Some(_))));
        let watched = usable.filter(|_| !is_registered);
        self.follower.look(watched, is_held) == Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUSE: KeyChord = KeyChord::only(5);
    const RIGHT_CTRL: KeyChord = KeyChord::only(0xA3);
    const LETTER: KeyChord = KeyChord::only(0x41);

    fn choose(pressed: &[Option<KeyChord>]) -> (Option<Chosen>, bool) {
        let now = Instant::now();
        let mut choosing = Choosing::new(KeyUse::Talk, now);
        let end = pressed.iter().find_map(|p| choosing.look(*p, now));
        (end, choosing.needs_modifier)
    }

    #[test]
    fn takes_a_single_key_or_a_combination() {
        let with_ctrl = KeyChord {
            ctrl: true,
            ..LETTER
        };
        let key = |chord| (Some(Chosen::Key(chord)), false);
        assert_eq!(choose(&[None, Some(MOUSE)]), key(MOUSE));
        assert_eq!(
            choose(&[None, Some(RIGHT_CTRL), Some(with_ctrl)]),
            key(with_ctrl)
        );
        assert_eq!(choose(&[None, Some(RIGHT_CTRL), None]), key(RIGHT_CTRL));
        // Still held from before.
        assert_eq!(choose(&[Some(MOUSE), Some(MOUSE)]), (None, false));
    }

    #[test]
    fn only_looks_for_what_the_system_does_not_tell() {
        let mut key = OneShot::default();
        assert!(!key.is_watched(None));
        assert!(key.is_watched(Some(MOUSE)), "not registered yet");
        key.look(Some(MOUSE), false, |_| false, |_| Some(()));
        assert!(!key.is_watched(Some(MOUSE)));
        key.look(Some(LETTER), false, |_| false, |_| None);
        assert!(key.is_watched(Some(LETTER)), "taken by another program");
    }

    #[test]
    fn leaves_the_letters_alone() {
        assert_eq!(choose(&[None, Some(LETTER), Some(LETTER)]), (None, true));
        assert_eq!(
            choose(&[None, Some(LETTER), None, Some(MOUSE)]).0,
            Some(Chosen::Key(MOUSE))
        );
        let escape = Some(Choosing::ESCAPE);
        assert_eq!(choose(&[None, escape]).0, Some(Chosen::Nothing));
        let mut choosing = Choosing::new(KeyUse::Layer, Instant::now());
        let late = Instant::now() + Duration::from_secs(60);
        assert_eq!(choosing.look(None, late), Some(Chosen::Nothing));
    }

    #[test]
    fn tells_when_it_goes_down_and_up() {
        let mut follower = Follower::default();
        let mut look = |chord, is_down| follower.look(chord, |_| is_down);
        assert_eq!(look(Some(MOUSE), true), None, "just chosen");
        assert_eq!(look(Some(MOUSE), false), None);
        assert_eq!(look(Some(MOUSE), true), Some(true));
        assert_eq!(look(Some(MOUSE), true), None);
        assert_eq!(look(Some(MOUSE), false), Some(false));
        assert_eq!(look(Some(MOUSE), true), Some(true));
        assert_eq!(look(None, true), Some(false), "taken away while held");
    }

    #[test]
    fn is_registered_or_watched() {
        let mut key = OneShot::default();
        let none = |_| -> Option<()> { panic!("not now") };
        assert!(!key.look(Some(MOUSE), true, |_| false, none), "choosing");
        assert!(!key.look(Some(MOUSE), false, |_| true, none), "still held");
        assert!(!key.look(Some(MOUSE), false, |_| false, |_| Some(())));
        assert!(
            !key.look(Some(MOUSE), false, |_| true, none),
            "tells itself"
        );
        // Another one, which is taken by some program.
        assert!(!key.look(Some(RIGHT_CTRL), false, |_| false, |_| None));
        assert!(key.look(Some(RIGHT_CTRL), false, |_| true, none));
        assert!(!key.look(Some(RIGHT_CTRL), false, |_| true, none), "once");
        assert!(!key.look(None, false, |_| true, none));
    }
}
