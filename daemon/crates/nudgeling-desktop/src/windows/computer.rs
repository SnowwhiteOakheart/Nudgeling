//! Graphics cards and free space.

use std::path::Path;

use nudgeling_protocol::UiLanguage;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::GraphicsCard;

const NVIDIA: u32 = 0x10DE;

pub(crate) fn graphics_cards() -> Vec<GraphicsCard> {
    let mut cards: Vec<GraphicsCard> = Vec::new();
    for (card, _) in adapters() {
        // A card with several outputs may be listed twice.
        if !cards.contains(&card) {
            cards.push(card);
        }
    }
    cards
}

/// The cards and how the performance counters call them.
fn adapters() -> Vec<(GraphicsCard, String)> {
    // SAFETY: no arguments; the result is checked.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    let mut cards = Vec::new();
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
        let luid = about.AdapterLuid;
        let counter = format!("luid_0x{:08x}_0x{:08x}_", luid.HighPart, luid.LowPart);
        cards.push((card, counter));
    }
    cards
}

/// Total and used memory of the largest card.
pub(crate) fn graphics_memory() -> Option<(u64, u64)> {
    let (card, counter) = adapters().into_iter().max_by_key(|(card, _)| card.memory)?;
    let used = used_memory()?;
    let mut parts = used
        .iter()
        .filter(|(name, _)| name.starts_with(&counter))
        .map(|(_, bytes)| *bytes)
        .peekable();
    parts.peek()?;
    Some((card.memory, parts.sum()))
}

/// Closes the query on every way out.
struct Query(PDH_HQUERY);

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: opened by `used_memory`, closed only here.
        unsafe { PdhCloseQuery(self.0) };
    }
}

/// Memory in use on each card, by the lower-case name of its counter.
fn used_memory() -> Option<Vec<(String, u64)>> {
    let mut query = PDH_HQUERY::default();
    // SAFETY: `query` outlives the call; no source means this computer.
    if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut query) } != 0 {
        return None;
    }
    let query = Query(query);
    let mut counter = PDH_HCOUNTER::default();
    let path = w!("\\GPU Adapter Memory(*)\\Dedicated Usage");
    // SAFETY: the query is open, `counter` outlives the call.
    let is_ready = unsafe {
        PdhAddEnglishCounterW(query.0, path, 0, &raw mut counter) == 0
            && PdhCollectQueryData(query.0) == 0
    };
    if !is_ready {
        return None;
    }
    let (mut bytes, mut count) = (0_u32, 0_u32);
    // SAFETY: without a buffer it only tells the size.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &raw mut bytes, &raw mut count, None)
    };
    if status != PDH_MORE_DATA {
        return None;
    }
    // The names lie behind the items, so this is more than `count` items.
    let room = (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
    let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); room];
    // SAFETY: `items` has at least `bytes` bytes and is aligned for them.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_LARGE,
            &raw mut bytes,
            &raw mut count,
            Some(items.as_mut_ptr()),
        )
    };
    if status != 0 {
        return None;
    }
    let read = |item: &PDH_FMT_COUNTERVALUE_ITEM_W| {
        // SAFETY: the call filled the first `count` items; the names point into
        // `items`, and the format above makes the value a large one.
        let (name, value) =
            unsafe { (item.szName.to_string(), item.FmtValue.Anonymous.largeValue) };
        Some((name.ok()?.to_lowercase(), u64::try_from(value).ok()?))
    };
    Some(items.iter().take(count as usize).filter_map(read).collect())
}

pub(crate) fn free_space(folder: &Path) -> Option<u64> {
    let folder = HSTRING::from(folder);
    let mut free = 0_u64;
    // SAFETY: `folder` is null-terminated, `free` outlives the call.
    unsafe { GetDiskFreeSpaceExW(&folder, Some(&raw mut free), None, None) }.ok()?;
    Some(free)
}

pub(crate) fn menu_language() -> UiLanguage {
    /// The lower ten bits of a language id.
    const PRIMARY: u16 = 0x3FF;
    const CHINESE: u16 = 0x04;
    const GERMAN: u16 = 0x07;
    // SAFETY: no arguments, no failure.
    match unsafe { GetUserDefaultUILanguage() } & PRIMARY {
        GERMAN => UiLanguage::De,
        CHINESE => UiLanguage::Zh,
        _ => UiLanguage::En,
    }
}
