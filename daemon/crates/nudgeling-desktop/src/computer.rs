//! What the computer has to offer to local models.

use std::path::Path;

use nudgeling_protocol::UiLanguage;

/// A graphics card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicsCard {
    /// As its driver calls it.
    pub name: String,
    /// Memory of its own in bytes; cards that share the computer's memory have
    /// hardly any.
    pub memory: u64,
    /// Made by NVIDIA.
    pub is_nvidia: bool,
}

/// The cards, the one with the most memory first. Empty if the system does not
/// tell (only Windows does so far). May block shortly.
#[must_use]
pub fn graphics_cards() -> Vec<GraphicsCard> {
    #[cfg(windows)]
    let mut cards = crate::windows::computer::graphics_cards();
    #[cfg(not(windows))]
    let mut cards: Vec<GraphicsCard> = Vec::new();
    cards.sort_by_key(|card| std::cmp::Reverse(card.memory));
    cards
}

/// How full a graphics card is, in bytes and counting all programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicsMemory {
    /// All it has.
    pub total: u64,
    /// Not in use.
    pub free: u64,
}

/// How full the card with the most memory is. `None` if the system does not
/// tell (Windows does, Linux only for AMD). May block shortly.
#[must_use]
pub fn graphics_memory() -> Option<GraphicsMemory> {
    #[cfg(windows)]
    let (total, used) = crate::windows::computer::graphics_memory()?;
    #[cfg(target_os = "linux")]
    let (total, used) = crate::linux::graphics_memory()?;
    #[cfg(not(any(windows, target_os = "linux")))]
    let (total, used) = (0_u64, 0);
    (total > 0).then(|| GraphicsMemory {
        total,
        free: total.saturating_sub(used),
    })
}

/// Lets other programs go first on the graphics card, or not any more. For
/// processes of this user; `false` if it did not work (only Windows can).
pub fn set_aside(process_id: u32, aside: bool) -> bool {
    #[cfg(windows)]
    return crate::windows::graphics_priority::set_aside(process_id, aside);
    #[cfg(not(windows))]
    {
        let _ = (process_id, aside);
        false
    }
}

/// Bytes the user may still write into `folder`, which need not exist yet.
/// `None` if the system does not tell.
#[must_use]
pub fn free_space(folder: &Path) -> Option<u64> {
    let existing = folder.ancestors().find(|f| f.is_dir())?;
    #[cfg(windows)]
    return crate::windows::computer::free_space(existing);
    #[cfg(not(windows))]
    {
        let _ = existing;
        None
    }
}

/// The language in which the user reads the menus of the system. English where
/// there is no translation.
#[must_use]
pub fn menu_language() -> UiLanguage {
    #[cfg(windows)]
    return crate::windows::computer::menu_language();
    #[cfg(not(windows))]
    match std::env::var("LANG") {
        Ok(lang) if lang.starts_with("de") => UiLanguage::De,
        Ok(lang) if lang.starts_with("zh") => UiLanguage::Zh,
        _ => UiLanguage::En,
    }
}

/// Whether the libraries are installed that programs built with Visual C++
/// need (`VCRUNTIME140.dll`). A fresh Windows lacks them. Other systems need
/// none.
#[must_use]
pub fn has_cpp_runtime() -> bool {
    #[cfg(windows)]
    {
        const NAMES: [&str; 4] = [
            "vcruntime140.dll",
            "vcruntime140_1.dll",
            "msvcp140.dll",
            "vcomp140.dll",
        ];
        // The package of the Store brings them along, see
        // [`crate::bring_cpp_runtime`].
        if crate::store_package().is_some()
            && let Ok(this) = std::env::current_exe()
            && NAMES.iter().all(|name| this.with_file_name(name).is_file())
        {
            return true;
        }
        let Ok(key) = windows_registry::LOCAL_MACHINE
            .open(r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64")
        else {
            return false;
        };
        let number = |name| key.get_u32(name).unwrap_or(0);
        let folder = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let folder = std::path::Path::new(&folder).join("System32");
        let is_there = NAMES.iter().all(|name| folder.join(name).is_file());
        is_there && number("Installed") == 1 && is_new_enough(number("Major"), number("Minor"))
    }
    #[cfg(not(windows))]
    true
}

/// Programs built since 2024 crash with older libraries than 14.40.
#[cfg(any(windows, test))]
const fn is_new_enough(major: u32, minor: u32) -> bool {
    major > 14 || major == 14 && minor >= 40
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_steps_aside_and_comes_back() {
        let me = std::process::id();
        assert_eq!(set_aside(me, true), cfg!(windows));
        assert_eq!(set_aside(me, false), cfg!(windows));
        assert!(!set_aside(0, true), "nobody");
    }

    #[test]
    fn looks_without_failing() {
        let cards = graphics_cards();
        assert!(cards.is_sorted_by(|a, b| a.memory >= b.memory));
        if let Some(memory) = graphics_memory() {
            assert!(memory.free <= memory.total && memory.total > 0);
        }
        let folder = std::env::temp_dir().join("not/there/yet");
        assert_eq!(free_space(&folder).is_some(), cfg!(windows));
    }

    #[test]
    fn old_libraries_do_not_count() {
        assert!(is_new_enough(14, 44) && is_new_enough(15, 0));
        assert!(!is_new_enough(14, 38) && !is_new_enough(0, 0));
    }
}
