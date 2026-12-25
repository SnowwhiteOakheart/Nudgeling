//! What the user changed about the clothes that the files of their figures bring.

use std::collections::BTreeMap;

use nudgeling_brain::memory::MemoryStore;

/// What a part of a figure is called, and whether it is on.
pub type Parts = BTreeMap<String, bool>;

const KEY: &str = "wardrobe";
/// No figure has more, and no name is longer (bytes).
const MOST_PARTS: usize = 64;
const LONGEST: usize = 256;
const MOST_FIGURES: usize = 200;

/// Figure (file name) and what differs from its file.
///
/// # Errors
/// The memory fails.
pub fn load(memory: &dyn MemoryStore) -> anyhow::Result<BTreeMap<String, Parts>> {
    let Some(json) = memory.get_fact(KEY)? else {
        return Ok(BTreeMap::new());
    };
    Ok(serde_json::from_str(&json).unwrap_or_else(|err| {
        tracing::warn!(%err, "unreadable wardrobe, all figures wear what their files say");
        BTreeMap::new()
    }))
}

/// Remembers `parts` for this figure.
///
/// # Errors
/// They are no wardrobe, or the memory fails.
pub fn store(memory: &dyn MemoryStore, figure: String, parts: Parts) -> anyhow::Result<()> {
    let fits = parts.len() <= MOST_PARTS && parts.keys().all(|name| name.len() <= LONGEST);
    anyhow::ensure!(fits, "too much for a wardrobe");
    let mut all = load(memory)?;
    if parts.is_empty() {
        all.remove(&figure);
    } else {
        all.insert(figure, parts);
    }
    anyhow::ensure!(all.len() <= MOST_FIGURES, "too many figures");
    memory.set_fact(KEY, &serde_json::to_string(&all)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::SqliteMemoryStore;

    #[test]
    fn remembers_every_figure() {
        let memory = SqliteMemoryStore::open_in_memory().expect("memory");
        let off = |name: &str| Parts::from([(name.to_owned(), false)]);
        store(&memory, "a.glb".into(), off("hat")).expect("stores");
        store(&memory, "b.glb".into(), off("coat")).expect("stores");
        store(&memory, "a.glb".into(), Parts::new()).expect("stores");
        let all = load(&memory).expect("loads");
        assert_eq!(all, [("b.glb".to_owned(), off("coat"))].into());
        assert!(store(&memory, "b.glb".into(), off(&"x".repeat(300))).is_err());
        memory.set_fact(KEY, "broken").expect("stores");
        assert!(load(&memory).expect("loads").is_empty());
    }
}
