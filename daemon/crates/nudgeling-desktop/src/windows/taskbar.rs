//! Where the clock of the taskbar is. Only frames are read.

use nudgeling_protocol::ScreenRect;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible,
};
use windows::core::{PCWSTR, w};

/// Since Windows 11 the clock has no window of its own: it is at the end of the
/// corner with the icons, about so wide for each pixel the taskbar is high.
const WIDE: f32 = 1.4;

/// `None` if the taskbar is hidden or stands upright.
pub(super) fn clock() -> Option<ScreenRect> {
    // SAFETY: plain query with a static name.
    let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
    let corner = child(bar, w!("TrayNotifyWnd"))?;
    let (whole, corner_at) = (frame(bar)?, frame(corner)?);
    let monitor = super::monitor_rect(bar)?;
    // One that hides itself leaves a line of two pixels.
    let seen = whole.bottom().min(monitor.bottom()) - whole.y.max(monitor.y);
    if whole.width < whole.height || seen * 2 < whole.height {
        return None;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
