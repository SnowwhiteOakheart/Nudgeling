//! The icon beside the clock. A hidden window of its own thread gets the
//! clicks and shows the menu.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use nudgeling_protocol::WindowId;
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIM_ADD, NIM_DELETE, NIS_HIDDEN, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, HICON, HMENU, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadIconW, LoadImageW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_APP, WM_CLOSE, WM_DESTROY, WM_ENDSESSION, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::tray::{OnTrayEvent, TrayEntry, TrayEvent};
use crate::{DesktopError, Result};

const CLASS_NAME: PCWSTR = w!("NudgelingTray");
/// Something happened to the icon; `lparam` is a mouse message.
const WM_ICON: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
/// `winresource` gives the program's icon this number.
const ICON_RESOURCE: usize = 1;

/// So long the end of the session waits for the program to end. Windows itself
/// loses patience after five seconds.
const LAST_WORDS: Duration = Duration::from_secs(4);

type Menu = Arc<Mutex<Vec<TrayEntry>>>;

/// Belongs to the thread of the window.
struct State {
    title: String,
    menu: Menu,
    on_event: OnTrayEvent,
    session_ends: Arc<AtomicBool>,
    /// The Explorer sends this when it starts again; the icons are gone then.
    taskbar_created: u32,
    /// For tests: there, but nobody sees it.
    invisible: bool,
    /// The next release of the button belongs to a double click.
    was_double: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Runs `f` with the state. It must not send messages to the window.
fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|state| state.try_borrow_mut().ok()?.as_mut().map(f))
}

fn tell(event: TrayEvent) {
    with_state(|state| (state.on_event)(event));
}

/// The icon and its thread.
#[derive(Debug)]
pub(crate) struct TrayIcon {
    window: WindowId,
    menu: Menu,
    /// Its thread holds up the end of the session.
    session_ends: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn failed(message: String) -> DesktopError {
    DesktopError::Os { code: -1, message }
}

impl TrayIcon {
    pub(crate) fn start(title: &str, on_event: OnTrayEvent, invisible: bool) -> Result<Self> {
        let menu = Menu::default();
        let session_ends = Arc::new(AtomicBool::new(false));
        let state = State {
            title: title.to_owned(),
            menu: Arc::clone(&menu),
            on_event,
            session_ends: Arc::clone(&session_ends),
            // SAFETY: a static, null-terminated string.
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            invisible,
            was_double: false,
        };
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("nudgeling-tray".into())
            .spawn(move || run(state, &tx))
            .map_err(|e| failed(format!("no thread for the icon: {e}")))?;
        let started: std::result::Result<WindowId, String> = rx
            .recv()
            .unwrap_or_else(|_| Err("the icon ended at once".into()));
        match started {
            Ok(window) => Ok(Self {
                window,
                menu,
                session_ends,
                thread: Some(thread),
            }),
            Err(message) => {
                let _ = thread.join();
                Err(failed(message))
            }
        }
    }

    pub(crate) fn set_menu(&self, entries: Vec<TrayEntry>) {
        *self.menu.lock().unwrap_or_else(PoisonError::into_inner) = entries;
    }

    fn post(&self, message: u32, wparam: WPARAM, lparam: LPARAM) {
        let hwnd = super::to_hwnd(self.window);
        // SAFETY: posting to a possibly already destroyed window is harmless.
        let _ = unsafe { PostMessageW(Some(hwnd), message, wparam, lparam) };
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.session_ends.load(Ordering::Relaxed) {
            // It waits for this process to end.
            return;
        }
        self.post(WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(state: State, tx: &mpsc::Sender<std::result::Result<WindowId, String>>) {
    STATE.set(Some(state));
    let hwnd = match create_window() {
        Ok(hwnd) => hwnd,
        Err(err) => {
            let _ = tx.send(Err(err.message()));
            return;
        }
    };
    // Right after logging in there may be no taskbar yet. It tells when it is there.
    if !show_icon(hwnd) {
        tracing::warn!("no icon beside the clock yet");
    }
    let _ = tx.send(Ok(super::to_id(hwnd)));
    let mut msg = MSG::default();
    // SAFETY: standard message loop on the thread that owns the window.
    while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` was filled by GetMessageW.
        unsafe { DispatchMessageW(&raw const msg) };
    }
}

/// Never shown. No message-only window: those neither hear of a new taskbar
/// nor can they own a menu.
fn create_window() -> windows::core::Result<HWND> {
    // SAFETY: all pointers passed below reference live locals or statics.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassW(&raw const class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn program_icon() -> HICON {
    // SAFETY: the number stands for a resource, it is not followed as a pointer.
    // Shared or loaded once per start; the system frees it with the process.
    unsafe {
        let own = GetModuleHandleW(None).and_then(|instance| {
            LoadImageW(
                Some(instance.into()),
                PCWSTR(std::ptr::without_provenance(ICON_RESOURCE)),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            )
        });
        match own {
            Ok(icon) => HICON(icon.0),
            Err(_) => LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
        }
    }
}

fn icon_of(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    }
}

fn show_icon(hwnd: HWND) -> bool {
    let Some((title, invisible)) = with_state(|s| (s.title.clone(), s.invisible)) else {
        return false;
    };
    let mut icon = icon_of(hwnd);
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    icon.uCallbackMessage = WM_ICON;
    icon.hIcon = program_icon();
    // The last one stays zero.
    let room = icon.szTip.len() - 1;
    for (to, from) in icon.szTip[..room].iter_mut().zip(title.encode_utf16()) {
        *to = from;
    }
    if invisible {
        icon.uFlags |= NIF_STATE;
        icon.dwState = NIS_HIDDEN;
        icon.dwStateMask = NIS_HIDDEN;
    }
    // SAFETY: the structure is initialized and has its own size in it.
    unsafe { Shell_NotifyIconW(NIM_ADD, &raw const icon) }.as_bool()
}

fn remove_icon(hwnd: HWND) {
    let icon = icon_of(hwnd);
    // SAFETY: as above.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &raw const icon) };
}

/// Builds the menu. Submenus belong to it and are destroyed with it.
fn build(entries: &[TrayEntry]) -> windows::core::Result<HMENU> {
    // SAFETY: plain call without pointers.
    let menu = unsafe { CreatePopupMenu() }?;
    let filled = entries.iter().try_for_each(|entry| match entry {
        TrayEntry::Choice {
            id,
            text,
            checked,
            enabled,
        } => {
            let mut flags = MF_STRING;
            if *checked {
                flags |= MF_CHECKED;
            }
            if !enabled {
                flags |= MF_GRAYED;
            }
            // SAFETY: the menu is alive, the text outlives the call and is copied.
            unsafe { AppendMenuW(menu, flags, usize::from(*id), &label(text)) }
        }
        TrayEntry::More { text, entries } => {
            let more = build(entries)?;
            let mut flags = MF_POPUP;
            if entries.is_empty() {
                flags |= MF_GRAYED;
            }
            // SAFETY: as above; the handle of the submenu goes over to the menu.
            unsafe { AppendMenuW(menu, flags, more.0.addr(), &label(text)) }
        }
        // SAFETY: as above, without a text.
        TrayEntry::Line => unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, None) },
    });
    match filled {
        Ok(()) => Ok(menu),
        Err(err) => {
            // SAFETY: nobody else has the menu.
            let _ = unsafe { DestroyMenu(menu) };
            Err(err)
        }
    }
}

/// A single `&` would underline the next letter.
fn label(text: &str) -> HSTRING {
    HSTRING::from(text.replace('&', "&&"))
}

fn show_menu(hwnd: HWND) {
    let entries = with_state(|s| {
        s.menu
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    });
    let menu = match build(&entries.unwrap_or_default()) {
        Ok(menu) => menu,
        Err(err) => {
            tracing::warn!(%err, "no menu for the icon");
            return;
        }
    };
    let mut at = POINT::default();
    // SAFETY: window and menu are alive and belong to this thread. Without the
    // focus the menu would stay when the user clicks elsewhere, and without
    // the empty message after it the next one would close at once. The state is
    // not borrowed: the menu has a message loop of its own.
    let chosen = unsafe {
        let _ = GetCursorPos(&raw mut at);
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0
    };
    if let Some(id) = u16::try_from(chosen).ok().filter(|id| *id != 0) {
        tell(TrayEvent::Chosen(id));
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ICON => {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            match lparam.0 as u32 {
                WM_LBUTTONUP => {
                    let second = with_state(|s| std::mem::take(&mut s.was_double));
                    if second == Some(false) {
                        tell(TrayEvent::Clicked);
                    }
                }
                WM_LBUTTONDBLCLK => {
                    with_state(|s| s.was_double = true);
                }
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            return LRESULT(0);
        }
        // Zero: somebody stopped it, the session goes on.
        WM_ENDSESSION if wparam.0 != 0 => {
            with_state(|s| s.session_ends.store(true, Ordering::Relaxed));
            remove_icon(hwnd);
            tell(TrayEvent::SessionEnds);
            // Once this returns, Windows may end the process at any time.
            std::thread::sleep(LAST_WORDS);
            return LRESULT(0);
        }
        WM_DESTROY => {
            remove_icon(hwnd);
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    if with_state(|s| s.taskbar_created) == Some(msg) {
        show_icon(hwnd);
        return LRESULT(0);
    }
    // SAFETY: default processing for all other messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use windows::Win32::UI::Shell::NIM_MODIFY;
    use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuState, MF_BYPOSITION};

    fn choice(id: u16, checked: bool, enabled: bool) -> TrayEntry {
        TrayEntry::Choice {
            id,
            text: "Tee & Kekse".into(),
            checked,
            enabled,
        }
    }

    /// The icon is hidden.
    #[test]
    fn tells_what_happens_to_the_icon() {
        let (tx, rx) = mpsc::channel();
        let on_event = Box::new(move |event| {
            let _ = tx.send(event);
        });
        let tray = TrayIcon::start("Nudgeling", on_event, true).expect("icon");
        // Only an icon that is there can be changed.
        let mut icon = icon_of(super::super::to_hwnd(tray.window));
        icon.uFlags = NIF_TIP;
        // SAFETY: the structure is initialized and has its own size in it.
        let is_there = unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const icon) };
        assert!(is_there.as_bool());
        let mouse = |message: u32| tray.post(WM_ICON, WPARAM(0), LPARAM(message as isize));
        mouse(WM_LBUTTONUP);
        // The second release of a double click does not count.
        mouse(WM_LBUTTONUP);
        mouse(WM_LBUTTONDBLCLK);
        mouse(WM_LBUTTONUP);
        mouse(WM_LBUTTONUP);
        let mut events = Vec::new();
        for _ in 0..3 {
            events.push(rx.recv_timeout(Duration::from_secs(5)).expect("event"));
        }
        let clicked = TrayEvent::Clicked;
        assert_eq!(events, [clicked, clicked, clicked]);
        drop(tray);
        assert!(rx.recv().is_err(), "nothing else, and the thread is gone");
    }

    #[test]
    fn tells_when_the_session_ends() {
        let (tx, rx) = mpsc::channel();
        let on_event = Box::new(move |event| {
            let _ = tx.send(event);
        });
        let tray = TrayIcon::start("Nudgeling", on_event, true).expect("icon");
        // Somebody stopped the shutdown.
        tray.post(WM_ENDSESSION, WPARAM(0), LPARAM(0));
        tray.post(WM_ICON, WPARAM(0), LPARAM(WM_LBUTTONUP as isize));
        tray.post(WM_ENDSESSION, WPARAM(1), LPARAM(0));
        let next = || rx.recv_timeout(Duration::from_secs(5)).expect("event");
        assert_eq!(
            [next(), next()],
            [TrayEvent::Clicked, TrayEvent::SessionEnds]
        );
        let started = Instant::now();
        drop(tray);
        assert!(started.elapsed() < LAST_WORDS / 2, "the program may end");
    }

    #[test]
    fn builds_the_menu() {
        let menu = build(&[
            choice(1, true, true),
            TrayEntry::Line,
            choice(2, false, false),
            TrayEntry::More {
                text: "Mehr".into(),
                entries: vec![choice(3, false, true)],
            },
        ])
        .expect("menu");
        // SAFETY: the menu is alive and destroyed at the end.
        unsafe {
            assert_eq!(GetMenuItemCount(Some(menu)), 4);
            let state = |at| GetMenuState(menu, at, MF_BYPOSITION);
            assert_eq!(state(0) & MF_CHECKED.0, MF_CHECKED.0);
            assert_eq!(state(2) & MF_GRAYED.0, MF_GRAYED.0);
            assert_eq!(state(3) & MF_POPUP.0, MF_POPUP.0);
            DestroyMenu(menu).expect("destroyed");
        }
        assert_eq!(label("Tee & Kekse"), "Tee && Kekse");
    }
}
