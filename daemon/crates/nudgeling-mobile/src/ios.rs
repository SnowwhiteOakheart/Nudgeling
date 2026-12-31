//! The bridge to Swift, as far as the trial needs it: whether figure, behaviour
//! and renderer build and draw into the view of an app.
//!
//! Swift calls everything on the main thread; the room lives there. Only
//! `nudgeling_play` and `nudgeling_hear` belong to the threads of the sound.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr::NonNull;
use std::time::Duration;

use glam::vec2;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    UiKitWindowHandle, WindowHandle,
};

use crate::room::language;
use crate::{Resident, Room, Sound, Touch};

thread_local! {
    static ROOM: RefCell<Option<Room>> = const { RefCell::new(None) };
}

/// A `UIView` of the app.
struct Screen(NonNull<c_void>);

// SAFETY: the pointer is only used while the surface is made and drawn, which
// `nudgeling_attach` demands to happen on the main thread.
unsafe impl Send for Screen {}
// SAFETY: as above.
unsafe impl Sync for Screen {}

impl HasWindowHandle for Screen {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = RawWindowHandle::UiKit(UiKitWindowHandle::new(self.0));
        // SAFETY: `nudgeling_attach` demands that the view lives until
        // `nudgeling_detach`, and the room holds the screen no longer.
        Ok(unsafe { WindowHandle::borrow_raw(handle) })
    }
}

impl HasDisplayHandle for Screen {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::uikit())
    }
}

/// `None`: no figure is open.
fn with_room<T>(act: impl FnOnce(&mut Room) -> T) -> Option<T> {
    ROOM.with_borrow_mut(|room| room.as_mut().map(act))
}

/// `None` for null and for anything that is not UTF-8.
///
/// # Safety
/// `text` is null or a C string that stays as it is for `'a`.
unsafe fn text<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        return None;
    }
    // SAFETY: that is what the caller promises.
    unsafe { CStr::from_ptr(text) }.to_str().ok()
}

/// For [`nudgeling_free`]; null for nothing.
fn hand_over(text: Option<String>) -> *mut c_char {
    text.and_then(|text| CString::new(text).ok())
        .map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Reads the figure; `false` if that fails. `file` is its name, `saved` what
/// [`nudgeling_take_saved`] gave or null, `tag` the language (`de`), `folder` one
/// that is private to the app, `device` the name of the phone.
///
/// # Safety
/// `figure` points to `length` bytes, the others are C strings or null; all of
/// them stay as they are during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_open(
    figure: *const u8,
    length: usize,
    file: *const c_char,
    saved: *const c_char,
    tag: *const c_char,
    folder: *const c_char,
    device: *const c_char,
    width: u32,
    height: u32,
) -> bool {
    if figure.is_null() {
        return false;
    }
    // SAFETY: that is what the caller promises, here and for the texts.
    let bytes = unsafe { std::slice::from_raw_parts(figure, length) };
    // SAFETY: as above.
    let (file, saved, tag) = unsafe { (text(file), text(saved), text(tag)) };
    // SAFETY: as above.
    let (folder, device) = unsafe { (text(folder), text(device)) };
    let resident = Resident {
        figure: bytes,
        file: file.unwrap_or_default(),
        saved,
        language: language(tag.unwrap_or_default()),
    };
    let folder = Path::new(folder.unwrap_or_default());
    let device = device.unwrap_or("iPhone");
    let room = Room::with_home(resident, (width, height), false, folder, device).ok();
    let is_open = room.is_some();
    Sound::share(room.as_ref().and_then(Room::sound));
    ROOM.set(room);
    is_open
}

/// `false` if the graphics card cannot draw there.
///
/// # Safety
/// Main thread only; `view` is a `UIView` that lives until [`nudgeling_detach`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_attach(view: *mut c_void, width: u32, height: u32) -> bool {
    NonNull::new(view).is_some_and(|view| {
        with_room(|room| room.attach(Screen(view), (width, height)).is_ok()).unwrap_or(false)
    })
}

// SAFETY: the name is used only once in the app.
#[unsafe(no_mangle)]
pub extern "C" fn nudgeling_detach() {
    with_room(Room::detach);
}

/// `false`: attach anew.
// SAFETY: as above.
#[unsafe(no_mangle)]
pub extern "C" fn nudgeling_frame() -> bool {
    with_room(|room| room.frame().is_ok()).unwrap_or(false)
}

/// `action`: 0 down, 1 moved, 2 up.
// SAFETY: as above.
#[unsafe(no_mangle)]
pub extern "C" fn nudgeling_touch(action: u32, x: f32, y: f32) {
    let touch = match action {
        0 => Touch::Down,
        1 => Touch::Moved,
        _ => Touch::Up,
    };
    with_room(|room| room.touch(touch, vec2(x, y)));
}

/// The saved state could not be read: put it aside before writing a new one.
// SAFETY: as above.
#[unsafe(no_mangle)]
pub extern "C" fn nudgeling_has_lost_state() -> bool {
    with_room(|room| room.has_lost_state()).unwrap_or(false)
}

/// See [`Room::act`].
///
/// # Safety
/// `what` is null or a C string that stays as it is during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_act(what: *const c_char) -> bool {
    // SAFETY: that is what the caller promises.
    let what = unsafe { text(what) };
    what.is_some_and(|what| with_room(|room| room.act(what)).unwrap_or(false))
}

/// See [`Sound::fill`]; from any thread. `false`: silence.
///
/// # Safety
/// `samples` is null or has room for `count` samples that nobody else uses
/// during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_play(
    samples: *mut i16,
    count: usize,
    rate: u32,
    waiting_ms: u32,
) -> bool {
    if samples.is_null() {
        return false;
    }
    // SAFETY: that is what the caller promises.
    let out = unsafe { std::slice::from_raw_parts_mut(samples, count) };
    out.fill(0);
    let waiting = Duration::from_millis(waiting_ms.into());
    Sound::shared().is_some_and(|sound| sound.fill(out, rate, waiting))
}

/// See [`Sound::hears`]; from any thread.
///
/// # Safety
/// `samples` is null or points to `count` samples that stay as they are during
/// the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_hear(samples: *const i16, count: usize) {
    if samples.is_null() {
        return;
    }
    // SAFETY: that is what the caller promises.
    let heard = unsafe { std::slice::from_raw_parts(samples, count) };
    if let Some(sound) = Sound::shared() {
        sound.hears(heard);
    }
}

/// See [`Room::home`].
///
/// # Safety
/// Both are null or C strings that stay as they are during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_home(what: *const c_char, words: *const c_char) -> bool {
    // SAFETY: that is what the caller promises.
    let (what, words) = unsafe { (text(what), text(words)) };
    let words = words.unwrap_or_default();
    what.is_some_and(|what| with_room(|room| room.home(what, words)).unwrap_or(false))
}

/// See [`Room::news`]; null: no figure is open. For [`nudgeling_free`].
// SAFETY: as above.
#[unsafe(no_mangle)]
pub extern "C" fn nudgeling_news() -> *mut c_char {
    hand_over(with_room(|room| room.news()))
}

/// See [`Room::take_saved`]; null: nothing changed. For [`nudgeling_free`].
// SAFETY: as above.
#[unsafe(no_mangle)]
pub extern "C" fn nudgeling_take_saved() -> *mut c_char {
    hand_over(with_room(Room::take_saved).flatten())
}

/// Gives a text back.
///
/// # Safety
/// `text` is null or came from one of the functions above, and is given back
/// only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: that is what the caller promises.
        drop(unsafe { CString::from_raw(text) });
    }
}
