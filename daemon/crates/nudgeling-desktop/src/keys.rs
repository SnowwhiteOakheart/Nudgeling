//! Keys that work everywhere and tell how long they are held, mouse buttons
//! too. Windows only so far.
//!
//! Only the keys the user chose are looked at. All of them are only looked at
//! in [`pressed`], while the user is choosing one.

use nudgeling_protocol::UiLanguage;
use serde::{Deserialize, Serialize};

/// A key or mouse button, maybe together with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyChord {
    /// With Ctrl.
    #[serde(default)]
    pub ctrl: bool,
    /// With Alt.
    #[serde(default)]
    pub alt: bool,
    /// With Shift.
    #[serde(default)]
    pub shift: bool,
    /// With the Windows key.
    #[serde(default)]
    pub win: bool,
    /// Number of the key in Windows.
    pub key: u16,
}

const MIDDLE: u16 = 0x04;
const BACK: u16 = 0x05;
const FORWARD: u16 = 0x06;
const F1: u16 = 0x70;
const F24: u16 = 0x87;
/// Shift, Ctrl and Alt, left and right.
const MODIFIERS: std::ops::RangeInclusive<u16> = 0xA0..=0xA5;

impl KeyChord {
    /// Only this key.
    #[must_use]
    pub const fn only(key: u16) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key,
        }
    }

    /// Whether it is only Ctrl, Alt or Shift.
    #[must_use]
    pub fn is_modifier(&self) -> bool {
        MODIFIERS.contains(&self.key)
    }

    /// Whether nobody presses it while typing.
    #[must_use]
    pub fn is_out_of_the_way(&self) -> bool {
        const ALONE: [u16; 5] = [MIDDLE, BACK, FORWARD, 0x13, 0x91];
        self.ctrl
            || self.alt
            || self.win
            || ALONE.contains(&self.key)
            || (F1..=F24).contains(&self.key)
            || MODIFIERS.contains(&self.key) && !matches!(self.key, 0xA0 | 0xA1)
            // Media keys and those of the browser.
            || (0xA6..=0xB7).contains(&self.key)
    }

    /// As people write it, e.g. "Strg+Alt+U".
    #[must_use]
    pub fn name(&self, language: UiLanguage) -> String {
        let pick = |de, en, zh| language.pick(de, en, zh).to_owned();
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push(pick("Strg", "Ctrl", "Ctrl"));
        }
        if self.alt {
            parts.push("Alt".to_owned());
        }
        if self.shift {
            parts.push(pick("Umschalt", "Shift", "Shift"));
        }
        if self.win {
            parts.push("Win".to_owned());
        }
        parts.push(match self.key {
            MIDDLE => pick("Mittlere Maustaste", "Middle mouse button", "鼠标中键"),
            BACK => pick("Maustaste 4", "Mouse button 4", "鼠标侧键 4"),
            FORWARD => pick("Maustaste 5", "Mouse button 5", "鼠标侧键 5"),
            0xA0 => pick("Umschalt links", "Left Shift", "左 Shift"),
            0xA1 => pick("Umschalt rechts", "Right Shift", "右 Shift"),
            0xA2 => pick("Strg links", "Left Ctrl", "左 Ctrl"),
            0xA3 => pick("Strg rechts", "Right Ctrl", "右 Ctrl"),
            0xA4 => pick("Alt links", "Left Alt", "左 Alt"),
            0xA5 => pick("Alt rechts", "Right Alt", "右 Alt"),
            F1..=F24 => format!("F{}", self.key - F1 + 1),
            // Digits and letters have the number of their character.
            0x30..=0x39 | 0x41..=0x5A => char::from_u32(u32::from(self.key))
                .unwrap_or_default()
                .to_string(),
            key => system_name(key)
                .unwrap_or_else(|| format!("{} {key}", pick("Taste", "Key", "按键"))),
        });
        parts.join("+")
    }
}

/// Whether keys can be watched on this system.
#[must_use]
pub const fn can_watch_keys() -> bool {
    cfg!(windows)
}

/// A key combination of its own for this program: it works whatever program is
/// in front, and no other program gets it. Given back when dropped.
#[derive(Debug)]
pub struct HotKey {
    #[cfg(windows)]
    _key: crate::windows::hot_key::Registered,
}

impl HotKey {
    /// Calls `on_press`, which must return at once, on a thread of its own.
    /// Only for combinations with Ctrl, Alt or the Windows key: a key alone
    /// would be missing everywhere else.
    ///
    /// # Errors
    /// Another program has it already, or it cannot be registered.
    pub fn start(chord: KeyChord, on_press: Box<dyn Fn() + Send>) -> crate::Result<Self> {
        let refused = |message: &str| crate::DesktopError::Os {
            code: -1,
            message: message.into(),
        };
        let is_mouse = chord.key < 0x08;
        if is_mouse || !(chord.ctrl || chord.alt || chord.win) {
            return Err(refused("only a key together with Ctrl, Alt or Win"));
        }
        #[cfg(windows)]
        {
            let key = crate::windows::hot_key::Registered::start(chord, on_press)?;
            Ok(Self { _key: key })
        }
        #[cfg(not(windows))]
        {
            drop(on_press);
            Err(refused("not on this system"))
        }
    }
}

/// Whether `chord` is held right now. Other keys may be held too, for games.
#[must_use]
pub fn is_held(chord: KeyChord) -> bool {
    #[cfg(windows)]
    return crate::windows::keys::is_held(chord);
    #[cfg(not(windows))]
    {
        let _ = chord;
        false
    }
}

/// What is pressed right now, for choosing: a key with those it is pressed
/// with, or one of Ctrl, Alt and Shift alone. Never the left or right mouse
/// button, those are needed to click.
#[must_use]
pub fn pressed() -> Option<KeyChord> {
    #[cfg(windows)]
    return crate::windows::keys::pressed();
    #[cfg(not(windows))]
    None
}

fn system_name(key: u16) -> Option<String> {
    #[cfg(windows)]
    return crate::windows::keys::name(key);
    #[cfg(not(windows))]
    {
        let _ = key;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_a_name() {
        let chord = KeyChord {
            ctrl: true,
            alt: true,
            ..KeyChord::only(0x55)
        };
        assert_eq!(chord.name(UiLanguage::De), "Strg+Alt+U");
        assert_eq!(chord.name(UiLanguage::En), "Ctrl+Alt+U");
        assert_eq!(KeyChord::only(BACK).name(UiLanguage::De), "Maustaste 4");
        assert_eq!(KeyChord::only(0x7B).name(UiLanguage::De), "F12");
        assert!(
            !KeyChord::only(0x20).name(UiLanguage::De).is_empty(),
            "space"
        );
    }

    #[test]
    fn nobody_types_it_by_accident() {
        for key in [BACK, F1, 0xA3, 0xB3] {
            assert!(KeyChord::only(key).is_out_of_the_way(), "{key}");
        }
        for key in [0x41, 0x20, 0x0D, 0xA0] {
            assert!(!KeyChord::only(key).is_out_of_the_way(), "{key}");
        }
        let with_shift = KeyChord {
            shift: true,
            ..KeyChord::only(0x41)
        };
        assert!(!with_shift.is_out_of_the_way());
    }

    #[test]
    fn looking_does_no_harm() {
        let _ = (is_held(KeyChord::only(BACK)), pressed());
    }
}
