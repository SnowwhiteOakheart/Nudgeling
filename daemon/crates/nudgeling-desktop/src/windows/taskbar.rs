//! Where the clock of the taskbar and the buttons of the programs are.
//!
//! For the clock only frames are read. The buttons have no windows of their own
//! and are asked for through UI Automation; what they are called is compared
//! with the window that is looked for, and nothing of it is kept.

use std::time::Duration;

use nudgeling_protocol::{ScreenRect, WindowId};
use windows::Win32::Foundation::{CloseHandle, HWND, MAX_PATH, PROPERTYKEY, RECT};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, TreeScope_Descendants, UIA_AutomationIdPropertyId,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_ClassNamePropertyId,
    UIA_ControlTypePropertyId, UIA_NamePropertyId,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible,
};
use windows::core::{BSTR, GUID, PCWSTR, PWSTR, w};

use crate::{DesktopError, Result};

/// Since Windows 11 the clock has no window of its own: it is at the end of the
/// corner with the icons, about so wide for each pixel the taskbar is high.
const WIDE: f32 = 1.4;

/// For the whole question about a button, and for each part in milliseconds.
const PATIENCE: Duration = Duration::from_secs(3);
const ANSWERS_WITHIN_MS: u32 = 1500;
const ASKS_AGAIN: Duration = Duration::from_millis(300);
const MOST: i32 = 300;
/// What Windows 11 writes in front of the id of a program.
const APP_ID: &str = "Appid: ";
/// Shorter names fit too many things.
const LEAST_LETTERS: usize = 4;
/// `PKEY_AppUserModel_ID`
static WINDOW_APP_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C_2855_9F79_4B39_A8D0_E1D4_2DE1_D5F3),
    pid: 5,
};

/// The taskbar and its frame; `None` if it is hidden or stands upright.
fn bar() -> Option<(HWND, ScreenRect)> {
    // SAFETY: plain query with a static name.
    let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
    let whole = frame(bar)?;
    let monitor = super::monitor_rect(bar)?;
    // One that hides itself leaves a line of two pixels.
    let seen = whole.bottom().min(monitor.bottom()) - whole.y.max(monitor.y);
    if whole.width < whole.height || seen * 2 < whole.height {
        return None;
    }
    Some((bar, whole))
}

/// `None` if the taskbar is hidden or stands upright.
pub(super) fn clock() -> Option<ScreenRect> {
    let corner = child(bar()?.0, w!("TrayNotifyWnd"))?;
    let corner_at = frame(corner)?;
    Some(
        child(corner, w!("TrayClockWClass"))
            .and_then(frame)
            .unwrap_or_else(|| at_end(corner_at)),
    )
}

fn at_end(corner: ScreenRect) -> ScreenRect {
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // Pixels.
    let width = ((corner.height as f32 * WIDE) as i32).min(corner.width);
    ScreenRect::new(corner.right() - width, corner.y, width, corner.height)
}

fn child(of: HWND, class: PCWSTR) -> Option<HWND> {
    // SAFETY: plain queries; a window that is gone is only not found.
    unsafe {
        let found = FindWindowExW(Some(of), None, class, PCWSTR::null()).ok()?;
        IsWindowVisible(found).as_bool().then_some(found)
    }
}

fn frame(window: HWND) -> Option<ScreenRect> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer.
    unsafe { GetWindowRect(window, &raw mut rect) }.ok()?;
    let rect = super::rect_from(rect);
    (!rect.is_empty()).then_some(rect)
}

/// What is known of a window to find its button.
#[derive(Debug, Default)]
struct Wanted {
    /// As the program calls itself, if it does.
    app_id: Option<String>,
    /// Name of the program's file without the ending.
    program: String,
    title: String,
}

/// A button as the taskbar describes it.
#[derive(Debug)]
struct Button {
    app_id: String,
    name: String,
    area: ScreenRect,
}

/// The button of the window `id`; `None` if the taskbar is hidden or has none.
pub(super) fn button(id: WindowId) -> Result<Option<ScreenRect>> {
    let hwnd = super::to_hwnd(id);
    if !super::window_exists(hwnd) {
        return Err(DesktopError::WindowNotFound(id));
    }
    let look = move || {
        // SAFETY: this thread is new and has no COM yet; `find` drops every
        // object before it is uninitialized.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        // It may refuse while somebody else asks it, too.
        let found = find(id).or_else(|_| {
            std::thread::sleep(ASKS_AGAIN);
            find(id)
        });
        // SAFETY: belongs to the successful call above.
        unsafe { CoUninitialize() };
        found
    };
    match crate::camera::in_time(PATIENCE, look) {
        Some(found) => found.map_err(|err| super::os_error(&err)),
        None => Err(DesktopError::Os {
            code: -1,
            message: "the taskbar does not tell what is on it".into(),
        }),
    }
}

fn find(id: WindowId) -> windows::core::Result<Option<ScreenRect>> {
    let Some((bar, whole)) = bar() else {
        return Ok(None);
    };
    let wanted = describe(super::to_hwnd(id));
    Ok(which(&buttons(bar)?, &wanted).filter(|area| {
        // One that moved out of sight is of no use.
        let (x, y) = (area.x + area.width / 2, area.y + area.height / 2);
        (whole.x..whole.right()).contains(&x) && (whole.y..whole.bottom()).contains(&y)
    }))
}

fn text(of: windows::core::Result<BSTR>) -> String {
    String::from_utf16_lossy(&of.unwrap_or_default())
}

fn buttons(bar: HWND) -> windows::core::Result<Vec<Button>> {
    // SAFETY: COM is initialized on this thread; all arguments live long enough.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(ANSWERS_WITHIN_MS)?;
        automation.SetTransactionTimeout(ANSWERS_WITHIN_MS)?;
        let cached = automation.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_AutomationIdPropertyId,
            UIA_ClassNamePropertyId,
            UIA_BoundingRectanglePropertyId,
        ] {
            cached.AddProperty(property)?;
        }
        let is_button = automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )?;
        let root = automation.ElementFromHandle(bar)?;
        let all = root.FindAllBuildCache(TreeScope_Descendants, &is_button, &cached)?;
        let one = |i| {
            let element = all.GetElement(i).ok()?;
            let class = text(element.CachedClassName());
            // Start, search and the icons beside the clock.
            if class == "ToggleButton" || class.starts_with("SystemTray") {
                return None;
            }
            let app_id = text(element.CachedAutomationId());
            Some(Button {
                app_id: app_id.strip_prefix(APP_ID).unwrap_or(&app_id).to_owned(),
                name: text(element.CachedName()),
                area: super::rect_from(element.CachedBoundingRectangle().ok()?),
            })
        };
        Ok((0..all.Length()?.min(MOST)).filter_map(one).collect())
    }
}

/// The button that fits best: of the same program, and if that has several, or
/// does not tell its id, the one with the title of the window.
fn which(buttons: &[Button], wanted: &Wanted) -> Option<ScreenRect> {
    let has_title = |button: &&Button| {
        wanted.title.chars().count() >= LEAST_LETTERS && button.name.starts_with(&wanted.title)
    };
    let pick = |of: Vec<&Button>| {
        let titled = of.iter().find(|b| has_title(b)).copied();
        titled.or_else(|| of.first().copied()).map(|b| b.area)
    };
    let program = wanted.program.to_lowercase();
    let same_id = |button: &&Button| {
        let id = button.app_id.to_lowercase();
        let own = wanted
            .app_id
            .as_ref()
            .is_some_and(|w| w.to_lowercase() == id);
        // Without an id of its own a program is known by its path.
        own || (!program.is_empty() && id.ends_with(&format!("\\{program}.exe")))
    };
    pick(buttons.iter().filter(same_id).collect())
        .or_else(|| buttons.iter().find(has_title).map(|b| b.area))
        .or_else(|| {
            let alike: Vec<&Button> = buttons
                .iter()
                .filter(|b| {
                    program.len() >= LEAST_LETTERS && b.app_id.to_lowercase().contains(&program)
                })
                .collect();
            // Two that are alike could be anything.
            let first = alike.first()?;
            alike
                .iter()
                .all(|b| b.app_id == first.app_id)
                .then(|| pick(alike.clone()))?
        })
}

fn describe(hwnd: HWND) -> Wanted {
    let (of_process, program) = process_of(super::window_pid(hwnd)).unwrap_or_default();
    Wanted {
        app_id: app_id_of(hwnd).or(of_process),
        program,
        title: super::window_title(hwnd),
    }
}

/// What the window says itself about which program it belongs to.
fn app_id_of(hwnd: HWND) -> Option<String> {
    // SAFETY: COM is initialized on this thread; the store lives until the end.
    let value = unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        store.GetValue(&raw const WINDOW_APP_ID).ok()?
    };
    let id = value.to_string();
    (!id.is_empty()).then_some(id)
}

/// Id of a packaged program, and the name of its file without the ending.
fn process_of(process_id: u32) -> Option<(Option<String>, String)> {
    let mut path = [0_u16; 2 * MAX_PATH as usize];
    let mut id = [0_u16; 2 * MAX_PATH as usize];
    let (mut path_len, mut id_len) = (path.len() as u32, id.len() as u32);
    // SAFETY: the handle is checked, used only here and closed once; the
    // lengths are those of the buffers.
    let (has_path, has_id) = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let has_path = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &raw mut path_len,
        );
        let has_id =
            GetApplicationUserModelId(process, &raw mut id_len, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        (has_path.is_ok(), has_id.is_ok())
    };
    let text = |of: &[u16], len: u32| {
        let of = of.get(..len as usize).unwrap_or_default();
        String::from_utf16_lossy(of)
            .trim_end_matches('\0')
            .to_owned()
    };
    let path = if has_path {
        text(&path, path_len)
    } else {
        String::new()
    };
    let program = std::path::Path::new(&path).file_stem();
    Some((
        has_id
            .then(|| text(&id, id_len))
            .filter(|id| !id.is_empty()),
        program
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_button_of_a_window() {
        let button = |x: i32, app_id: &str, name: &str| Button {
            app_id: app_id.into(),
            name: name.into(),
            area: ScreenRect::new(x, 0, 50, 50),
        };
        let bar = [
            button(0, "MSEdge", "Edge - 1 running window"),
            button(1, "Vendor.Chat_abc!App", "Chat"),
            button(2, "{6D809377}\\Writer\\Writer.exe", "First letter - Writer"),
            button(
                3,
                "{6D809377}\\Writer\\Writer.exe",
                "Second letter - Writer",
            ),
            button(4, "Company.VisualPainter", "Painter"),
            button(5, "Some.Thing", "Holiday pictures - 1 running window"),
        ];
        let x = |app_id: Option<&str>, program: &str, title: &str| {
            let wanted = Wanted {
                app_id: app_id.map(Into::into),
                program: program.into(),
                title: title.into(),
            };
            which(&bar, &wanted).map(|area| area.x)
        };
        assert_eq!(
            x(Some("vendor.chat_abc!App"), "host", "New message"),
            Some(1)
        );
        assert_eq!(x(None, "writer", "Second letter"), Some(3));
        assert_eq!(x(None, "Writer", "Third letter"), Some(2), "the same group");
        assert_eq!(x(None, "Painter", "Untitled"), Some(4), "part of the id");
        assert_eq!(x(None, "viewer", "Holiday pictures"), Some(5));
        assert_eq!(x(None, "a", "b"), None, "too short to tell");
        assert_eq!(x(None, "unknown", "Nothing"), None);
    }

    /// Looks at the real windows, so only on request. Tells no titles:
    /// `cargo test -p nudgeling-desktop real_buttons -- --ignored --nocapture`
    #[test]
    #[ignore = "depends on what is open"]
    fn real_buttons() {
        use crate::DesktopAdapter as _;
        let desktop = super::super::Win32Desktop::new();
        for window in desktop.get_visible_windows().expect("windows") {
            let program = describe(super::super::to_hwnd(window.id)).program;
            println!("{program}: {:?}", button(window.id));
        }
    }

    #[test]
    fn the_real_taskbar_answers() {
        // A computer without a desktop has none.
        assert!(button(WindowId(0x7FFF_0003)).is_err());
        // SAFETY: plain query with a static name.
        let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) };
        if let Ok(bar) = bar {
            assert!(button(super::super::to_id(bar)).is_ok());
        }
    }

    #[test]
    fn the_clock_is_at_the_end() {
        let corner = ScreenRect::new(2124, 1540, 436, 60);
        assert_eq!(at_end(corner), ScreenRect::new(2476, 1540, 84, 60));
        let tiny = ScreenRect::new(0, 0, 20, 60);
        assert_eq!(at_end(tiny), tiny);
    }

    #[test]
    fn the_real_one_lies_on_a_monitor() {
        // A computer without a desktop has none.
        if let Some(clock) = clock() {
            assert!(clock.width > 0 && clock.height > 0, "{clock:?}");
        }
    }
}
