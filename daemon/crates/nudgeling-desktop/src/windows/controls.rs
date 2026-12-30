//! The controls of a window through UI Automation, and a frame around one.
//!
//! The way of asking (one request with everything cached, short timeouts, a
//! second look because browsers only then begin to tell) follows BUA Dive by
//! Ali Sharjeell, <https://github.com/AliSharjeell/BUADive>, MIT.

use std::time::Duration;

use nudgeling_protocol::ScreenRect;
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, RGN_DIFF, SetWindowRgn,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationElement, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_DataItemControlTypeId, UIA_EditControlTypeId, UIA_HyperlinkControlTypeId,
    UIA_IsEnabledPropertyId, UIA_IsOffscreenPropertyId, UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId, UIA_NamePropertyId, UIA_ProgressBarControlTypeId,
    UIA_RadioButtonControlTypeId, UIA_RangeValueMaximumPropertyId, UIA_RangeValueMinimumPropertyId,
    UIA_RangeValueValuePropertyId, UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId,
    UIA_TextControlTypeId, UIA_TreeItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, LWA_ALPHA, MSG,
    PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, SetTimer,
    ShowWindow, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use crate::controls::{Control, ControlKind};
use crate::{DesktopError, Result, WindowId};

/// All of it together; a program that hangs never answers.
const PATIENCE: Duration = Duration::from_secs(6);
/// For each question to the program, in milliseconds.
const ANSWERS_WITHIN_MS: u32 = 2500;
/// A web page may have many thousands.
const MOST: i32 = 3000;
/// Browsers start to tell what is on a page only when somebody asks.
const FEW: usize = 8;
const WAKES_UP: Duration = Duration::from_millis(700);
const MOST_LETTERS: usize = 200;

/// Every visible control of the window `id`.
pub(super) fn of(id: WindowId) -> Result<Vec<Control>> {
    let hwnd = super::to_hwnd(id);
    if !super::window_exists(hwnd) {
        return Err(DesktopError::WindowNotFound(id));
    }
    let look = move || {
        // SAFETY: this thread is new and has no COM yet; `ask` drops every
        // object before it is uninitialized.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        let found = ask(id);
        // SAFETY: belongs to the successful call above.
        unsafe { CoUninitialize() };
        found
    };
    match crate::camera::in_time(PATIENCE, look) {
        Some(found) => found.map_err(|err| super::os_error(&err)),
        None => Err(DesktopError::Os {
            code: -1,
            message: "the window does not tell what it shows".into(),
        }),
    }
}

fn ask(id: WindowId) -> windows::core::Result<Vec<Control>> {
    let hwnd = super::to_hwnd(id);
    let window = super::rect_from(super::visible_frame(hwnd)?);
    // SAFETY: COM is initialized on this thread; all arguments live long enough.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(ANSWERS_WITHIN_MS)?;
        automation.SetTransactionTimeout(ANSWERS_WITHIN_MS)?;
        let wanted = automation.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_RangeValueValuePropertyId,
            UIA_RangeValueMinimumPropertyId,
            UIA_RangeValueMaximumPropertyId,
        ] {
            wanted.AddProperty(property)?;
        }
        let visible =
            automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        let root = automation.ElementFromHandle(hwnd)?;
        let look = || -> windows::core::Result<Vec<Control>> {
            let all = root.FindAllBuildCache(TreeScope_Descendants, &visible, &wanted)?;
            let count = all.Length()?.min(MOST);
            Ok((0..count)
                .filter_map(|i| control(&all.GetElement(i).ok()?, window))
                .collect())
        };
        let found = look()?;
        if found.len() >= FEW {
            return Ok(found);
        }
        std::thread::sleep(WAKES_UP);
        look()
    }
}

/// `None` for what is only there to hold other things or lies outside.
fn control(element: &IUIAutomationElement, window: ScreenRect) -> Option<Control> {
    // SAFETY: plain reads of what was cached with the element.
    let (kind, area, name, is_enabled) = unsafe {
        (
            element.CachedControlType().ok()?,
            element.CachedBoundingRectangle().ok()?,
            element.CachedName().unwrap_or_default(),
            element.CachedIsEnabled().is_ok_and(|on| on.as_bool()),
        )
    };
    let kind = match kind_of(kind)? {
        ControlKind::Progress(_) => ControlKind::Progress(percent(element)),
        kind => kind,
    };
    let name = String::from_utf16_lossy(&name);
    let name: String = name.trim().chars().take(MOST_LETTERS).collect();
    if name.is_empty() && !matches!(kind, ControlKind::Progress(_)) {
        return None;
    }
    Some(Control {
        name,
        kind,
        area: overlap(super::rect_from(area), window)?,
        is_enabled,
    })
}

fn overlap(a: ScreenRect, b: ScreenRect) -> Option<ScreenRect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (right, bottom) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    (right - x > 1 && bottom - y > 1).then(|| ScreenRect::new(x, y, right - x, bottom - y))
}

#[allow(non_upper_case_globals)] // Names of the system.
const fn kind_of(id: UIA_CONTROLTYPE_ID) -> Option<ControlKind> {
    Some(match id {
        UIA_ButtonControlTypeId
        | UIA_SplitButtonControlTypeId
        | UIA_HyperlinkControlTypeId
        | UIA_MenuItemControlTypeId
        | UIA_TabItemControlTypeId
        | UIA_CheckBoxControlTypeId
        | UIA_RadioButtonControlTypeId => ControlKind::Press,
        UIA_EditControlTypeId | UIA_ComboBoxControlTypeId => ControlKind::Field,
        UIA_ListItemControlTypeId | UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId => {
            ControlKind::Entry
        }
        UIA_TextControlTypeId => ControlKind::Text,
        UIA_ProgressBarControlTypeId => ControlKind::Progress(None),
        _ => return None,
    })
}

fn percent(element: &IUIAutomationElement) -> Option<u8> {
    let read = |property| {
        // SAFETY: plain read of what was cached with the element.
        let value = unsafe { element.GetCachedPropertyValue(property) }.ok()?;
        f64::try_from(&value).ok().filter(|value| value.is_finite())
    };
    share(
        read(UIA_RangeValueValuePropertyId)?,
        read(UIA_RangeValueMinimumPropertyId)?,
        read(UIA_RangeValueMaximumPropertyId)?,
    )
}

/// Rounded down: 100 only if it is really over.
fn share(value: f64, from: f64, to: f64) -> Option<u8> {
    if to <= from {
        return None;
    }
    let percent = ((value - from) / (to - from) * 100.0).clamp(0.0, 100.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 100.
    Some(percent as u8)
}

/// How thick the frame is, and how far it keeps from what it surrounds.
const THICK: i32 = 5;
const GAP: i32 = 4;
const PINK: COLORREF = COLORREF(0x00B4_69FF);
const CLASS_NAME: windows::core::PCWSTR = w!("NudgelingFrame");

/// Draws a frame around `area` for `time`. The mouse goes through it, and it
/// takes no keyboard.
pub(super) fn frame(area: ScreenRect, time: Duration) -> Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("nudgeling-frame".into())
        .spawn(move || {
            let shown = show(area, time);
            let is_shown = shown.is_ok();
            let _ = tx.send(shown);
            if is_shown {
                until_it_closes();
            }
        })
        .map_err(|err| DesktopError::Os {
            code: -1,
            message: err.to_string(),
        })?;
    match rx.recv() {
        Ok(shown) => shown.map_err(|err| super::os_error(&err)),
        Err(_) => Err(DesktopError::Os {
            code: -1,
            message: "the frame ended unexpectedly".into(),
        }),
    }
}

fn show(area: ScreenRect, time: Duration) -> windows::core::Result<()> {
    let out = THICK + GAP;
    let (width, height) = (area.width + 2 * out, area.height + 2 * out);
    // SAFETY: all pointers refer to statics; the region belongs to the window
    // once `SetWindowRgn` has it; the window lives on this thread.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hbrBackground: CreateSolidBrush(PINK),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassW(&raw const class) == 0 {
            let error = GetLastError();
            let _ = DeleteObject(class.hbrBackground.into());
            if error != ERROR_CLASS_ALREADY_EXISTS {
                return Err(error.into());
            }
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            None,
            WS_POPUP,
            area.x - out,
            area.y - out,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 230, LWA_ALPHA)?;
        let ring = CreateRectRgn(0, 0, width, height);
        let hole = CreateRectRgn(THICK, THICK, width - THICK, height - THICK);
        let _ = CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        let _ = SetWindowRgn(hwnd, Some(ring), false);
        let ms = u32::try_from(time.as_millis()).unwrap_or(u32::MAX);
        if SetTimer(Some(hwnd), 1, ms, None) == 0 {
            let error = windows::core::Error::from_thread();
            let _ = DestroyWindow(hwnd);
            return Err(error);
        }
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

fn until_it_closes() {
    let mut message = MSG::default();
    // SAFETY: the ordinary message loop of the thread that owns the window.
    unsafe {
        while GetMessageW(&raw mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&raw const message);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: calls about the window this message is for, on its thread.
    unsafe {
        match message {
            WM_TIMER => {
                let _ = DestroyWindow(hwnd);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_in_percent() {
        assert_eq!(share(5.0, 0.0, 10.0), Some(50));
        assert_eq!(share(99.9, 0.0, 100.0), Some(99));
        assert_eq!(share(300.0, 100.0, 200.0), Some(100));
        assert_eq!(share(0.0, 0.0, 0.0), None);
    }

    #[test]
    fn keeps_to_the_window() {
        let window = ScreenRect::new(0, 0, 100, 100);
        assert_eq!(
            overlap(ScreenRect::new(90, -5, 50, 20), window),
            Some(ScreenRect::new(90, 0, 10, 15))
        );
        assert_eq!(overlap(ScreenRect::new(200, 0, 5, 5), window), None);
    }

    #[test]
    fn a_window_that_is_gone_has_none() {
        let gone = of(WindowId(0xDEAD_BEEF));
        assert!(matches!(gone, Err(DesktopError::WindowNotFound(_))));
    }

    /// Far outside every monitor, so that nobody sees it.
    #[test]
    fn draws_a_frame_and_takes_it_away() {
        let area = ScreenRect::new(-30_000, -30_000, 20, 10);
        frame(area, Duration::from_millis(10)).expect("a frame");
        frame(area, Duration::from_millis(10)).expect("another one");
    }

    /// Reads the taskbar and tells only how much there is:
    /// `cargo test -p nudgeling-desktop --lib reads_the_taskbar -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a desktop"]
    fn reads_the_taskbar() {
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        // Real pixels only from here on.
        let _ = super::super::Win32Desktop::new();
        // SAFETY: the class name is a static string.
        let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.expect("a taskbar");
        let since = std::time::Instant::now();
        let found = of(super::super::to_id(bar)).expect("controls");
        println!("{} in {} ms", found.len(), since.elapsed().as_millis());
        assert!(found.iter().any(|c| c.kind == ControlKind::Press));
    }
}
