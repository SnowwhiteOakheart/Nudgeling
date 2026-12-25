//! What the computer has to offer to local models.

use std::path::Path;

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

/// Whether the user reads German menus.
#[must_use]
pub fn speaks_german() -> bool {
    #[cfg(windows)]
    return crate::windows::computer::speaks_german();
    #[cfg(not(windows))]
    std::env::var("LANG").is_ok_and(|lang| lang.starts_with("de"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
