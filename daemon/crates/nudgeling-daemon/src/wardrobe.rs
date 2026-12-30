//! What the user changed about the clothes that the files of their figures bring.

use std::collections::BTreeMap;

use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::ScreenPoint;

/// What a part of a figure is called, and whether it is on.
pub type Parts = BTreeMap<String, bool>;

/// Figure (file name) and where the shoes stand that it took off.
pub type ShoePlaces = BTreeMap<String, ScreenPoint>;

const KEY: &str = "wardrobe";
const SHOES_KEY: &str = "shoe_places";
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

/// Where the shoes stand that figures took off.
///
/// # Errors
/// The memory fails.
pub fn load_shoes(memory: &dyn MemoryStore) -> anyhow::Result<ShoePlaces> {
    let Some(json) = memory.get_fact(SHOES_KEY)? else {
        return Ok(ShoePlaces::new());
    };
    Ok(serde_json::from_str(&json).unwrap_or_else(|err| {
        tracing::warn!(%err, "unreadable places of shoes, they stand beside the figures");
        ShoePlaces::new()
    }))
}

/// Remembers where the shoes of this figure stand, `None`: it has them on.
///
/// # Errors
/// There are too many, or the memory fails.
pub fn store_shoes(
    memory: &dyn MemoryStore,
    figure: String,
    at: Option<ScreenPoint>,
) -> anyhow::Result<()> {
    let mut all = load_shoes(memory)?;
    match at {
        Some(at) => all.insert(figure, at),
        None => all.remove(&figure),
    };
    anyhow::ensure!(all.len() <= MOST_FIGURES, "too many figures");
    memory.set_fact(SHOES_KEY, &serde_json::to_string(&all)?)?;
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

    #[test]
    fn remembers_where_shoes_stand() {
        let memory = SqliteMemoryStore::open_in_memory().expect("memory");
        let at = |x| Some(ScreenPoint::new(x, 1040));
        store_shoes(&memory, "a.glb".into(), at(100)).expect("stores");
        store_shoes(&memory, "b.glb".into(), at(-300)).expect("stores");
        store_shoes(&memory, "a.glb".into(), None).expect("stores");
        let all = load_shoes(&memory).expect("loads");
        assert_eq!(
            all,
            [("b.glb".to_owned(), ScreenPoint::new(-300, 1040))].into()
        );
    }
}
