//! Picture of a single window, also if others cover it, or of a monitor.

use nudgeling_protocol::{ScreenRect, WindowId};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, IsIconic, PW_RENDERFULLCONTENT};

use crate::{DesktopError, Picture, Result};

/// Larger windows are not real.
const MAX_SIDE: i32 = 16_384;

/// Device contexts and bitmap of one capture, freed on drop.
struct Canvas {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Option<Self> {
        // SAFETY: plain GDI object creation; every result is checked below and
        // freed in `drop`.
        let canvas = unsafe {
            let screen = GetDC(None);
            Self {
                screen,
                memory: CreateCompatibleDC(Some(screen)),
                bitmap: CreateCompatibleBitmap(screen, width, height),
            }
        };
        let complete = !canvas.screen.is_invalid()
            && !canvas.memory.is_invalid()
            && !canvas.bitmap.is_invalid();
        complete.then_some(canvas)
    }

    /// Lets the window draw itself; `false` if it does not.
    fn draw(&self, hwnd: HWND) -> bool {
        // SAFETY: own memory context and bitmap; the bitmap is deselected
        // again, as GetDIBits demands.
        unsafe {
            let previous = SelectObject(self.memory, self.bitmap.into());
            let drawn = PrintWindow(hwnd, self.memory, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));
            SelectObject(self.memory, previous);
            drawn.as_bool()
        }
    }

    /// Copies what is on the screen from `left`, `top` on.
    fn copy_screen(&self, left: i32, top: i32, width: i32, height: i32) -> bool {
        // SAFETY: as in `draw`; the screen is only read.
        unsafe {
            let previous = SelectObject(self.memory, self.bitmap.into());
            let from = Some(self.screen);
            let done = BitBlt(self.memory, 0, 0, width, height, from, left, top, SRCCOPY);
            SelectObject(self.memory, previous);
            done.is_ok()
        }
    }

    /// Rows from the top, four bytes (blue, green, red, unused) per pixel.
    fn pixels(&self, width: i32, height: i32) -> Option<Vec<u8>> {
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = u32::try_from(height).ok()?;
        let mut data = vec![0_u8; usize::try_from(width).ok()? * usize::try_from(height).ok()? * 4];
        // SAFETY: `data` holds `height` rows of `width` 32-bit pixels, which
        // is what `info` describes.
        let copied = unsafe {
            GetDIBits(
                self.memory,
                self.bitmap,
                0,
                rows,
                Some(data.as_mut_ptr().cast()),
                &raw mut info,
                DIB_RGB_COLORS,
            )
        };
        (copied == height).then_some(data)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: created in `new`, used by nobody else; invalid handles are
        // refused by GDI.
        unsafe {
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory);
            ReleaseDC(None, self.screen);
        }
    }
}

/// What is on the screen inside of `whole`.
pub(super) fn screen(whole: ScreenRect) -> Option<Picture> {
    let (width, height) = (whole.width, whole.height);
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return None;
    }
    let canvas = Canvas::new(width, height)?;
    if !canvas.copy_screen(whole.x, whole.y, width, height) {
        return None;
    }
    Picture::from_bgrx(&canvas.pixels(width, height)?, width, height)
}

/// Picture of the visible `frame` of `hwnd`, which spans `outer`.
pub(super) fn window(
    id: WindowId,
    hwnd: HWND,
    outer: ScreenRect,
    frame: ScreenRect,
) -> Result<Picture> {
    let refused = |reason| DesktopError::WindowStateRefused { window: id, reason };
    // SAFETY: plain queries on a handle.
    let (minimized, hung) = unsafe { (IsIconic(hwnd), IsHungAppWindow(hwnd)) };
    if minimized.as_bool() {
        return Err(refused("minimized"));
    }
    if hung.as_bool() {
        return Err(refused("not responding"));
    }
    let (width, height) = (outer.width, outer.height);
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return Err(refused("no size"));
    }
    let failed = || refused("does not let itself be captured");
    let canvas = Canvas::new(width, height).ok_or_else(failed)?;
    if !canvas.draw(hwnd) {
        return Err(failed());
    }
    let data = canvas.pixels(width, height).ok_or_else(failed)?;
    Picture::from_bgrx(&data, width, height)
        .and_then(|whole| {
            whole.crop(ScreenRect::new(
                frame.x - outer.x,
                frame.y - outer.y,
                frame.width,
                frame.height,
            ))
        })
        .ok_or_else(failed)
}
