//! Graphics cards and free space.

use std::path::Path;

use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::HSTRING;

use crate::GraphicsCard;

const NVIDIA: u32 = 0x10DE;

pub(crate) fn graphics_cards() -> Vec<GraphicsCard> {
    // SAFETY: no arguments; the result is checked.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    let mut cards: Vec<GraphicsCard> = Vec::new();
    for index in 0.. {
        // SAFETY: `factory` is alive; the end of the list is an error.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: `adapter` is alive.
        let Ok(about) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let length = about.Description.iter().position(|c| *c == 0);
        let name = &about.Description[..length.unwrap_or(about.Description.len())];
        let card = GraphicsCard {
            name: String::from_utf16_lossy(name).trim().to_owned(),
            memory: about.DedicatedVideoMemory as u64,
            is_nvidia: about.VendorId == NVIDIA,
        };
        // A card with several outputs may be listed twice.
        if !cards.contains(&card) {
            cards.push(card);
        }
    }
    cards
}

pub(crate) fn free_space(folder: &Path) -> Option<u64> {
    let folder = HSTRING::from(folder);
    let mut free = 0_u64;
    // SAFETY: `folder` is null-terminated, `free` outlives the call.
    unsafe { GetDiskFreeSpaceExW(&folder, Some(&raw mut free), None, None) }.ok()?;
    Some(free)
}

pub(crate) fn speaks_german() -> bool {
    /// The lower ten bits of a language id.
    const PRIMARY: u16 = 0x3FF;
    const GERMAN: u16 = 0x07;
    // SAFETY: no arguments, no failure.
    unsafe { GetUserDefaultUILanguage() & PRIMARY == GERMAN }
}
