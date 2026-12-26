//! Icons on the desktop, read through the shell's documented interfaces.
//!
//! [`place`] gives icons another place, and only that: nothing here selects or
//! opens an icon or changes a file or a setting, and nothing touches the memory
//! of the Explorer. Everything else only reads.

use nudgeling_protocol::{ScreenPoint, ScreenRect};
use windows::Win32::Foundation::{HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, MapWindowPoints,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, FOLDERVIEWMODE, FWF_AUTOARRANGE, FWF_NOICONS, IFolderView2, IShellBrowser,
    IShellItem, IShellItemImageFactory, IShellView, IShellWindows, SHCreateItemFromIDList,
    SHCreateItemFromParsingName, SID_STopLevelBrowser, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING,
    SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP,
    SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetShellWindow, IsHungAppWindow, IsWindowVisible,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use crate::{DesktopIcon, IconPicture};

/// The recycle bin is the same everywhere.
const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

/// Sides of the pictures the shell is asked for.
const PICTURE_SIDES: std::ops::RangeInclusive<u32> = 16..=256;

/// COM on this thread for the time of one call.
pub(super) struct Com {
    is_ours: bool,
}

impl Com {
    pub(super) fn start() -> Self {
        // SAFETY: balanced in `drop` on the same thread, as `Com` stays in one
        // function. If the thread already uses COM in another way, that way is
        // fine as well and not ours to end.
        let result =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self {
            is_ours: result.is_ok(),
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.is_ours {
            // SAFETY: balances the successful CoInitializeEx.
            unsafe { CoUninitialize() };
        }
    }
}

/// An item of the desktop as the shell names it, freed on drop.
pub(super) struct Pidl(pub(super) *mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: allocated by the shell for us, freed once.
        unsafe { CoTaskMemFree(Some(self.0.cast_const().cast())) };
    }
}

/// The user's icons; empty if there are none to see.
pub(super) fn all() -> Result<Vec<DesktopIcon>> {
    with_view(|view| {
        let (folder, list) = (view.folder, view.list);
        let (mut mode, mut side) = (FOLDERVIEWMODE::default(), 0);
        // SAFETY: both out pointers are valid during the call.
        unsafe { folder.GetViewModeAndIconSize(&raw mut mode, &raw mut side) }?;
        // SAFETY: plain query on a live interface.
        let count = unsafe { folder.ItemCount(SVGIO_ALLVIEW) }?;
        // An icon that vanishes in between is left out.
        Ok((0..count)
            .filter_map(|index| icon(folder, list, side, index).ok())
            .collect())
    })
    .map(Option::unwrap_or_default)
}

/// Gives the icons with these keys another place, all at once. `false` if
/// there are none to see or the desktop arranges them by itself.
pub(super) fn place(places: &[(String, ScreenPoint)]) -> Result<bool> {
    let placed = with_view(|view| {
        let (folder, list) = (view.folder, view.list);
        if view.flags & FWF_AUTOARRANGE.0 as u32 != 0 {
            return Ok(false);
        }
        let (mut mode, mut side) = (FOLDERVIEWMODE::default(), 0);
        // SAFETY: both out pointers are valid during the call.
        unsafe { folder.GetViewModeAndIconSize(&raw mut mode, &raw mut side) }?;
        // SAFETY: plain query on a live interface.
        let count = unsafe { folder.ItemCount(SVGIO_ALLVIEW) }?;
        let (mut items, mut points) = (Vec::new(), Vec::new());
        for index in 0..count {
            // SAFETY: plain query; the result is freed by `Pidl`.
            let Ok(pidl) = (unsafe { folder.Item(index) }).map(Pidl) else {
                continue;
            };
            // SAFETY: `pidl` is alive, see `icon`.
            let item: Result<IShellItem> = unsafe { SHCreateItemFromIDList(pidl.0) };
            let Ok(id) = item.and_then(|item| name(&item, SIGDN_DESKTOPABSOLUTEPARSING)) else {
                continue;
            };
            if let Some((_, to)) = places.iter().find(|(wanted, _)| *wanted == id) {
                points.push(in_list(list, *to, side));
                items.push(pidl);
            }
        }
        if items.is_empty() {
            return Ok(false);
        }
        let names: Vec<*const ITEMIDLIST> = items.iter().map(|p| p.0.cast_const()).collect();
        // SAFETY: both arrays hold one entry per item and outlive the call, the
        // names in `items` as well. The flag says: position only.
        unsafe {
            folder.SelectAndPositionItems(
                u32::try_from(names.len()).unwrap_or(0),
                names.as_ptr(),
                Some(points.as_ptr()),
                SVSI_POSITIONITEM.0 as u32,
            )
        }?;
        Ok(true)
    })?;
    Ok(placed.unwrap_or(false))
}

/// The desktop while somebody looks at its icons.
struct View<'a> {
    folder: &'a IFolderView2,
    list: HWND,
    flags: u32,
}

/// `None` if there are no icons to see.
fn with_view<T>(task: impl FnOnce(&View<'_>) -> Result<T>) -> Result<Option<T>> {
    // SAFETY: plain queries. Calls into a program that hangs would hang too.
    let shell = unsafe { GetShellWindow() };
    // SAFETY: as above.
    if shell.is_invalid() || unsafe { IsHungAppWindow(shell) }.as_bool() {
        return Ok(None);
    }
    // Before all interfaces, so that it is dropped after them.
    let _com = Com::start();
    let Some(view) = desktop_view()? else {
        return Ok(None);
    };
    // SAFETY: plain query on a live interface.
    let window = unsafe { view.GetWindow() }?;
    // SAFETY: plain query; the names are static.
    let list =
        unsafe { FindWindowExW(Some(window), None, w!("SysListView32"), None) }.unwrap_or(window);
    let folder: IFolderView2 = view.cast()?;
    // SAFETY: plain query on a live interface.
    let flags = unsafe { folder.GetCurrentFolderFlags() }?;
    // SAFETY: plain query on a handle.
    let visible = unsafe { IsWindowVisible(list) }.as_bool();
    if !visible || flags & FWF_NOICONS.0 as u32 != 0 {
        return Ok(None);
    }
    task(&View {
        folder: &folder,
        list,
        flags,
    })
    .map(Some)
}

/// The other way round than [`on_screen`].
fn in_list(list: HWND, at: ScreenPoint, side: i32) -> POINT {
    let mut corners = [
        POINT { x: at.x, y: at.y },
        POINT {
            x: at.x + side,
            y: at.y + side,
        },
    ];
    // SAFETY: the slice carries its length.
    unsafe { MapWindowPoints(None, Some(list), &mut corners) };
    let [a, b] = corners;
    POINT {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
    }
}

/// The view of the desktop; `None` if no Explorer shows one.
fn desktop_view() -> Result<Option<IShellView>> {
    // SAFETY: COM is running on this thread (see `all`).
    let windows: IShellWindows = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL) }?;
    let desktop = VARIANT::from(CSIDL_DESKTOP.cast_signed());
    let mut handle = 0;
    // SAFETY: all pointers reference live locals.
    let found = unsafe {
        windows.FindWindowSW(
            &raw const desktop,
            &VARIANT::default(),
            SWC_DESKTOP,
            &raw mut handle,
            SWFO_NEEDDISPATCH,
        )
    };
    let dispatch = match found {
        Ok(dispatch) => dispatch,
        // "Nothing found" is a success without a result.
        Err(err) if err.code().is_ok() => return Ok(None),
        Err(err) => return Err(err),
    };
    let provider: IServiceProvider = dispatch.cast()?;
    // SAFETY: live interfaces; the service id is a static.
    unsafe {
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView().map(Some)
    }
}

fn icon(folder: &IFolderView2, list: HWND, side: i32, index: i32) -> Result<DesktopIcon> {
    // SAFETY: plain query; the result is freed by `Pidl`.
    let pidl = Pidl(unsafe { folder.Item(index) }?);
    // SAFETY: `pidl` is alive and names an item of this folder.
    let at = unsafe { folder.GetItemPosition(pidl.0) }?;
    // SAFETY: `pidl` is alive. The desktop is the root of all names, so its
    // items need no parent.
    let item: IShellItem = unsafe { SHCreateItemFromIDList(pidl.0) }?;
    let id = name(&item, SIGDN_DESKTOPABSOLUTEPARSING)?;
    Ok(DesktopIcon {
        name: name(&item, SIGDN_NORMALDISPLAY)?,
        rect: on_screen(list, at, side),
        is_recycle_bin: id.eq_ignore_ascii_case(RECYCLE_BIN),
        id,
    })
}

/// Square of `side` pixels at `at` in the window `list`. Both corners are
/// mapped, as windows for right-to-left languages are mirrored.
fn on_screen(list: HWND, at: POINT, side: i32) -> ScreenRect {
    let mut corners = [
        at,
        POINT {
            x: at.x + side,
            y: at.y + side,
        },
    ];
    // SAFETY: the slice carries its length.
    unsafe { MapWindowPoints(Some(list), None, &mut corners) };
    let [a, b] = corners;
    ScreenRect::new(a.x.min(b.x), a.y.min(b.y), side, side)
}

fn name(item: &IShellItem, kind: SIGDN) -> Result<String> {
    // SAFETY: the text is valid until it is freed right here, once.
    unsafe {
        let text = item.GetDisplayName(kind)?;
        let name = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        Ok(name)
    }
}

/// Picture of the icon with the key `id`, `size` pixels a side; `None` if the
/// shell delivers something unreadable.
pub(super) fn picture(id: &str, size: u16) -> Result<Option<IconPicture>> {
    let side = u32::from(size)
        .clamp(*PICTURE_SIDES.start(), *PICTURE_SIDES.end())
        .cast_signed();
    let _com = Com::start();
    // SAFETY: COM is running; the text outlives the call.
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(HSTRING::from(id).as_ptr()), None) }?;
    // SAFETY: live interface; the result is freed by `Bitmap`.
    let bitmap = Bitmap(unsafe { factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY) }?);
    Ok(bitmap.read())
}

/// A bitmap that belongs to us, freed on drop.
struct Bitmap(HBITMAP);

impl Bitmap {
    fn read(&self) -> Option<IconPicture> {
        let mut about = BITMAP::default();
        let size = i32::try_from(size_of::<BITMAP>()).ok()?;
        // SAFETY: `about` is a valid out struct of exactly `size` bytes.
        if unsafe { GetObjectW(self.0.into(), size, Some((&raw mut about).cast())) } != size {
            return None;
        }
        let (width, height) = (about.bmWidth, about.bmHeight.abs());
        let side = 1..=PICTURE_SIDES.end().cast_signed();
        if !side.contains(&width) || !side.contains(&height) {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
                biWidth: width,
                // Negative: rows from the top.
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
        // SAFETY: `data` holds `height` rows of `width` 32-bit pixels, which is
        // what `info` describes. The context is created and freed right here.
        let copied = unsafe {
            let context = CreateCompatibleDC(None);
            let copied = GetDIBits(
                context,
                self.0,
                0,
                rows,
                Some(data.as_mut_ptr().cast()),
                &raw mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(context);
            copied
        };
        if copied != height {
            return None;
        }
        IconPicture::from_bgra(&data, width, height)
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: ours, freed once, selected nowhere.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DesktopAdapter;
    use crate::windows::Win32Desktop;

    /// Reads the user's desktop and prints no names.
    #[test]
    #[ignore = "depends on the user's desktop; prints only numbers"]
    fn real_icons() {
        let desk = Win32Desktop::new();
        let start = std::time::Instant::now();
        let icons = desk.desktop_icons().expect("icons");
        println!("{} icons in {:?}", icons.len(), start.elapsed());
        println!(
            "recycle bins: {}, without a name: {}",
            icons.iter().filter(|i| i.is_recycle_bin).count(),
            icons.iter().filter(|i| i.name.is_empty()).count()
        );
        for icon in &icons {
            let start = std::time::Instant::now();
            let picture = desk.icon_picture(icon, 96).ok().flatten();
            let clear = picture.as_ref().map(|p| {
                let alpha = p.pixels.iter().map(|p| p >> 24);
                let (mut clear, mut half) = (0, 0);
                for a in alpha {
                    clear += u32::from(a == 0);
                    half += u32::from(a != 0 && a != 255);
                }
                (clear, half)
            });
            println!(
                "{icon:?} {picture:?} clear/half {clear:?} {:?}",
                start.elapsed()
            );
        }
        for size in [1, 32, 256, 9999] {
            if let Some(icon) = icons.first() {
                println!("{size}: {:?}", desk.icon_picture(icon, size));
            }
        }
    }

    #[test]
    fn unknown_icon_has_no_picture() {
        let icon = DesktopIcon {
            id: "::{00000000-0000-0000-0000-000000000001}".into(),
            name: String::new(),
            rect: ScreenRect::new(0, 0, 48, 48),
            is_recycle_bin: false,
        };
        assert!(Win32Desktop::new().icon_picture(&icon, 48).is_err());
    }

    #[test]
    fn recycle_bin_has_a_picture() {
        let icon = DesktopIcon {
            id: RECYCLE_BIN.into(),
            name: String::new(),
            rect: ScreenRect::new(0, 0, 48, 48),
            is_recycle_bin: true,
        };
        let picture = Win32Desktop::new()
            .icon_picture(&icon, 9999)
            .expect("shell")
            .expect("picture");
        assert!((1..=256).contains(&picture.side));
        assert_eq!(picture.pixels.len(), usize::from(picture.side).pow(2));
        // Something is drawn, and not over everything.
        let alpha: Vec<u32> = picture.pixels.iter().map(|p| p >> 24).collect();
        assert!(alpha.contains(&0) && alpha.contains(&255));
    }
}
