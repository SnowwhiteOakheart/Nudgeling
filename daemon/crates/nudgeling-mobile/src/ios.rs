//! The bridge to Swift, as far as the trial needs it: whether figure, behaviour
//! and renderer build and draw into the view of an app.
//!
//! Swift calls everything on the main thread; the room lives there.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;

use glam::vec2;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    UiKitWindowHandle, WindowHandle,
};

use crate::{Room, Touch};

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

/// Reads the figure; `false` if that fails.
///
/// # Safety
/// `figure` points to `length` bytes that stay as they are during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nudgeling_open(
    figure: *const u8,
    length: usize,
    width: u32,
    height: u32,
) -> bool {
    if figure.is_null() {
        return false;
    }
    // SAFETY: that is what the caller promises.
    let bytes = unsafe { std::slice::from_raw_parts(figure, length) };
    let room = Room::new(bytes, (width, height), false).ok();
    let is_open = room.is_some();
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
