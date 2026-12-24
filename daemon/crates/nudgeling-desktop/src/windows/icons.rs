//! The icons on the desktop, only to look at: the shell is asked for names,
//! places and pictures. Nothing is ever changed.

use nudgeling_protocol::ScreenRect;
use windows::Win32::Foundation::{HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, DIB_RGB_COLORS, DeleteObject, GetDC,
    GetDIBits, HBITMAP, ReleaseDC,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, IFolderView2, IShellBrowser, IShellFolder, IShellItem, IShellItemImageFactory,
    IShellWindows, SHCreateItemWithParent, SID_STopLevelBrowser, SIGDN,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY, SVGIO_ALLVIEW, SWC_DESKTOP,
    SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::core::Interface;

use crate::{DesktopIcon, IconPicture};

const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Side of an icon on a monitor at 100 %.
const ICON_PX: i32 = 48;
/// A desktop with more is only looked at in part.
const MOST: i32 = 300;

/// COM for this thread, as long as it lives.
struct Com;

impl Com {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: balanced by `drop`.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: only exists after a successful initialization.
        unsafe { CoUninitialize() };
    }
}

fn name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: the shell allocates the text; it is freed once it was copied.
    unsafe {
        let text = item.GetDisplayName(kind).ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

/// The view that shows the desktop, and its window.
fn view() -> windows::core::Result<(IFolderView2, HWND)> {
    let mut hwnd = 0;
    // SAFETY: documented way to the desktop's view; every result is checked.
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let desktop = VARIANT::from(CSIDL_DESKTOP.cast_signed());
        let found = shell.FindWindowSW(
            &raw const desktop,
            &VARIANT::default(),
            SWC_DESKTOP,
            &raw mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = found
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        Ok((view.cast()?, view.GetWindow()?))
    }
}

/// Calls `take` with every icon.
fn each(mut take: impl FnMut(DesktopIcon, &IShellItem)) -> windows::core::Result<()> {
    let (view, hwnd) = view()?;
    // SAFETY: valid window of the shell; ids are freed after use.
    unsafe {
        let mut origin = POINT::default();
        ClientToScreen(hwnd, &raw mut origin).ok()?;
        let side = ICON_PX * i32::try_from(GetDpiForWindow(hwnd)).unwrap_or(96).max(96) / 96;
        let folder: IShellFolder = view.GetFolder()?;
        for index in 0..view.ItemCount(SVGIO_ALLVIEW)?.min(MOST) {
            let Ok(id) = view.Item(index) else { continue };
            let at = view.GetItemPosition(id);
            let item = SHCreateItemWithParent::<_, IShellItem>(None, &folder, id);
            CoTaskMemFree(Some(id.cast_const().cast()));
            let (Ok(at), Ok(item)) = (at, item) else {
                continue;
            };
            let Some(title) = name(&item, SIGDN_NORMALDISPLAY) else {
                continue;
            };
            let icon = DesktopIcon {
                name: title,
                rect: ScreenRect::new(origin.x + at.x, origin.y + at.y, side, side),
                is_recycle_bin: name(&item, SIGDN_DESKTOPABSOLUTEPARSING)
                    .is_some_and(|n| n.eq_ignore_ascii_case(RECYCLE_BIN)),
            };
            take(icon, &item);
        }
    }
    Ok(())
}

pub fn all() -> windows::core::Result<Vec<DesktopIcon>> {
    let _com = Com::new()?;
    let mut icons = Vec::new();
    each(|icon, _| icons.push(icon))?;
    Ok(icons)
}

/// Picture of the icon called `wanted`.
pub fn picture(wanted: &str, side: u16) -> windows::core::Result<Option<IconPicture>> {
    let _com = Com::new()?;
    let mut picture = None;
    each(|icon, item| {
        if picture.is_none() && icon.name == wanted {
            picture = draw(item, side);
        }
    })?;
    Ok(picture)
}

fn draw(item: &IShellItem, side: u16) -> Option<IconPicture> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let size = SIZE {
        cx: side.into(),
        cy: side.into(),
    };
    // SAFETY: the bitmap belongs to us and is deleted below.
    let bitmap = unsafe { factory.GetImage(size, SIIGBF_ICONONLY) }.ok()?;
    let pixels = pixels(bitmap, side);
    // SAFETY: as above.
    let _ = unsafe { DeleteObject(bitmap.into()) };
    Some(IconPicture {
        side,
        pixels: pixels?,
    })
}

/// Rows from the top, `0xAARRGGBB` multiplied by alpha.
fn pixels(bitmap: HBITMAP, side: u16) -> Option<Vec<u32>> {
    let rows = i32::from(side);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
            biWidth: rows,
            biHeight: -rows,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    let mut pixels = vec![0u32; usize::from(side) * usize::from(side)];
    // SAFETY: the buffer holds `side` rows of `side` pixels of 32 bits.
    let read = unsafe {
        let screen = GetDC(None);
        let read = GetDIBits(
            screen,
            bitmap,
            0,
            side.into(),
            Some(pixels.as_mut_ptr().cast()),
            &raw mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        read
    };
    (read == rows && pixels.iter().any(|p| p >> 24 != 0)).then_some(pixels)
}
