//! What is new in each version: `CHANGELOG.md` and its German twin, built into
//! the program.

use nudgeling_protocol::UiLanguage;

use crate::text::T;

const ENGLISH: &str = include_str!("../../../../CHANGELOG.md");
const GERMAN: &str = include_str!("../../../../docs/CHANGELOG.de.md");

/// What kind of change it is, by the headings of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Something new.
    Added,
    /// Works differently now.
    Changed,
    /// Is gone.
    Removed,
    /// Works again.
    Fixed,
    /// Closes a hole.
    Security,
}

impl Sort {
    fn of(heading: &str) -> Option<Self> {
        Some(match heading {
            "Added" => Self::Added,
            "Changed" => Self::Changed,
            "Removed" => Self::Removed,
            "Fixed" => Self::Fixed,
            "Security" => Self::Security,
            _ => return None,
        })
    }

    /// Name for the user.
    #[must_use]
    pub const fn title(self) -> T {
        match self {
            Self::Added => T::ChangesAdded,
            Self::Changed => T::ChangesChanged,
            Self::Removed => T::ChangesRemoved,
            Self::Fixed => T::ChangesFixed,
            Self::Security => T::ChangesSecurity,
        }
    }
}

/// One version of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// "0.5.0"; `None` = not released yet.
    pub number: Option<&'static str>,
    /// Year, month, day as in the file.
    pub date: Option<&'static str>,
    /// What changed, in the order of the file.
    pub changes: Vec<(Sort, &'static str)>,
}

impl Version {
    /// The date as `language` writes it.
    #[must_use]
    pub fn day(&self, language: UiLanguage) -> Option<String> {
        let date = self.date?;
        let parts: Vec<&str> = date.split('-').collect();
        Some(match (language, parts.as_slice()) {
            (UiLanguage::De, [year, month, day]) => format!("{day}.{month}.{year}"),
            (UiLanguage::Zh, [year, month, day]) => format!("{year}年{month}月{day}日"),
            _ => date.to_owned(),
        })
    }
}

/// Every version with changes, newest first.
#[must_use]
pub fn versions(language: UiLanguage) -> Vec<Version> {
    let mut versions = read(match language {
        UiLanguage::De => GERMAN,
        // There is no Chinese one.
        UiLanguage::En | UiLanguage::Zh => ENGLISH,
    });
    versions.retain(|version| !version.changes.is_empty());
    versions
}

/// One entry is one line.
fn read(file: &'static str) -> Vec<Version> {
    let mut versions: Vec<Version> = Vec::new();
    let mut sort = None;
    for line in file.lines() {
        if let Some(heading) = line.strip_prefix("## [") {
            let (number, date) = heading.split_once(']').unwrap_or((heading, ""));
            versions.push(Version {
                number: Some(number).filter(|n| *n != "Unreleased"),
                date: date.strip_prefix(" - ").map(str::trim),
                changes: Vec::new(),
            });
            sort = None;
        } else if let Some(heading) = line.strip_prefix("### ") {
            sort = Sort::of(heading.trim());
        } else if let (Some(words), Some(sort), Some(version)) =
            (line.strip_prefix("- "), sort, versions.last_mut())
        {
            version.changes.push((sort, words.trim()));
        }
    }
    versions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_version_is_in_the_changelog() {
        let newest = read(ENGLISH).into_iter().find(|v| v.number.is_some());
        let newest = newest.expect("a version");
        assert_eq!(newest.number, Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(newest.day(UiLanguage::En).map(|d| d.len()), Some(10));
    }

    /// The program would show less than the file says, or signs of Markdown.
    #[test]
    fn both_languages_tell_the_same_in_plain_words() {
        let (english, german) = (read(ENGLISH), read(GERMAN));
        let outline = |versions: &[Version]| -> Vec<_> {
            let sorts = |v: &Version| v.changes.iter().map(|(s, _)| *s).collect::<Vec<_>>();
            versions
                .iter()
                .map(|v| (v.number, v.date, sorts(v)))
                .collect()
        };
        assert_eq!(outline(&english), outline(&german));
        for (file, versions) in [(ENGLISH, &english), (GERMAN, &german)] {
            let shown: usize = versions.iter().map(|v| v.changes.len()).sum();
            let entries = file.lines().filter(|l| l.trim_start().starts_with("- "));
            assert_eq!(shown, entries.count(), "an entry without a known heading");
            assert_eq!(versions[0].number, None, "starts with [Unreleased]");
            for (_, words) in versions.iter().flat_map(|v| &v.changes) {
                assert!(!words.contains(['`', '*', '[', '_']), "{words}");
                assert!(words.ends_with('.'), "goes on in the next line? {words}");
            }
        }
    }

    #[test]
    fn writes_the_day_as_the_language_does() {
        let version = &read("## [1.2.3] - 2027-01-31\n### Fixed\n- Yes.\n")[0];
        assert_eq!(version.changes, [(Sort::Fixed, "Yes.")]);
        assert_eq!(version.day(UiLanguage::De).as_deref(), Some("31.01.2027"));
        assert_eq!(version.day(UiLanguage::En).as_deref(), Some("2027-01-31"));
        assert_eq!(
            version.day(UiLanguage::Zh).as_deref(),
            Some("2027年01月31日")
        );
    }
}
