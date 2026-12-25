//! Asks Windows whether a key is down right now. Nothing is recorded.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VK_CONTROL, VK_LWIN,
    VK_MENU, VK_RWIN, VK_SHIFT,
};

use crate::KeyChord;

fn is_down(key: u16) -> bool {
    // SAFETY: takes a number, touches no memory. The sign says "down".
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn win() -> bool {
    is_down(VK_LWIN.0) || is_down(VK_RWIN.0)
}

pub(crate) fn is_held(chord: KeyChord) -> bool {
    is_down(chord.key)
        && (!chord.ctrl || is_down(VK_CONTROL.0))
        && (!chord.alt || is_down(VK_MENU.0))
        && (!chord.shift || is_down(VK_SHIFT.0))
        && (!chord.win || win())
}

pub(crate) fn pressed() -> Option<KeyChord> {
    /// Without the left and right mouse button.
    const FIRST: u16 = 0x04;
    const LAST: u16 = 0xFE;
    let is_modifier = |key: u16| matches!(key, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
    let chord = (FIRST..=LAST)
        .find(|&key| !is_modifier(key) && is_down(key))
        .map(|key| KeyChord {
            ctrl: is_down(VK_CONTROL.0),
            alt: is_down(VK_MENU.0),
            shift: is_down(VK_SHIFT.0),
            win: win(),
            key,
        });
    // AltGr is a left Ctrl and a right Alt: the last one counts.
    chord.or_else(|| {
        (0xA0..=0xA5)
            .rev()
            .find(|&key| is_down(key))
            .map(KeyChord::only)
    })
}

pub(crate) fn name(key: u16) -> Option<String> {
    let mut text = [0; 40];
    // SAFETY: plain call with numbers.
    let code = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC_EX) };
    let is_extended = code & 0xFF00 != 0 || matches!(key, 0x21..=0x28 | 0x2D | 0x2E);
    #[allow(clippy::cast_possible_wrap)]
    let place = ((code & 0xFF) << 16 | u32::from(is_extended) << 24) as i32;
    // SAFETY: the buffer is alive and knows its length.
    let length = unsafe { GetKeyNameTextW(place, &mut text) };
    let name = String::from_utf16_lossy(text.get(..usize::try_from(length).ok()?)?);
    (!name.is_empty()).then_some(name)
}
