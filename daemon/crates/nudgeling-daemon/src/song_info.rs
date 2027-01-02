//! Looks up a song in the Wikipedia, when the user asks about it.
//!
//! Only the names of the song and the artist go out. What comes back was
//! written by others: it goes to the model as text and no other tool runs in
//! that turn (`Tool::outside`).

use nudgeling_protocol::{Language, WebPage};
use serde::Deserialize;

use crate::web::{self, Found, WebError};

/// `{}` is the language.
const WIKIPEDIA: &str = "https://{}.wikipedia.org/w/api.php";
/// So much of a page is enough for a short answer.
const MOST_CHARS: usize = 600;
/// Two sentences together are no longer than this when they are said aloud.
const MOST_SPOKEN: usize = 320;

/// What is known about a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// About the song itself.
    Song(Found),
    /// Only about who plays it.
    Artist(Found),
}

/// Where songs are looked up.
#[derive(Debug, Clone)]
pub struct Library {
    address: String,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            address: WIKIPEDIA.into(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Answer {
    #[serde(default)]
    query: Pages,
}

#[derive(Debug, Default, Deserialize)]
struct Pages {
    #[serde(default)]
    pages: Vec<Page>,
}

#[derive(Debug, Deserialize)]
struct Page {
    title: String,
    /// Place in the list of results; the pages come in any order.
    #[serde(default)]
    index: i64,
    #[serde(default)]
    extract: String,
}

/// Small letters and digits, a space around each word.
pub(crate) fn words(text: &str) -> String {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    format!(" {} ", words.join(" "))
}

/// "Regen (Lied)" is about "Regen", and what is in the brackets.
fn split_title(title: &str) -> (&str, &str) {
    title
        .split_once(" (")
        .map_or((title, ""), |(name, kind)| (name, kind))
}

/// "Ada – Regen feat. Bo" as artist and title.
pub(crate) fn parts(name: &str) -> (Option<&str>, &str) {
    let found = [" – ", " — ", " - "]
        .iter()
        .find_map(|dash| name.split_once(dash));
    let (artist, title) = found.map_or((None, name), |(artist, title)| (Some(artist), title));
    let lower = title.to_ascii_lowercase();
    let end = [" feat", " ft.", " ft ", " (", " ["]
        .iter()
        .filter_map(|sign| lower.find(sign))
        .filter(|end| *end > 0)
        .min();
    (artist, title[..end.unwrap_or(title.len())].trim())
}

/// The page about this song, not about a film or another song of that name.
fn about_song<'a>(pages: &'a [Page], artist: Option<&str>, title: &str) -> Option<&'a Page> {
    let title = words(title);
    pages.iter().find(|page| {
        let (name, kind) = split_title(&page.title);
        let text = words(&page.extract);
        let kind = words(kind);
        let is_other = [" film ", " movie ", " roman ", " novel ", " album "];
        words(name) == title
            && !is_other.iter().any(|other| kind.contains(other))
            && artist.is_some_and(|artist| text.contains(&words(artist)))
    })
}

/// Where the page with this title is.
fn page_of(title: &str, language: &str) -> Option<WebPage> {
    let mut url = reqwest::Url::parse(&format!("https://{language}.wikipedia.org/wiki/")).ok()?;
    (url.path_segments_mut().ok()?)
        .pop_if_empty()
        .push(&title.replace(' ', "_"));
    web::page(&format!("{title} – Wikipedia"), url.as_str())
}

fn shortened(page: &Page) -> Option<String> {
    let text = page
        .extract
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then(|| text.chars().take(MOST_CHARS).collect())
}

/// What the page begins with, and where it is.
fn found(page: &Page, language: &str) -> Option<Found> {
    Some(Found {
        text: shortened(page)?,
        page: page_of(&page.title, language),
    })
}

const fn code(language: Language) -> &'static str {
    match language {
        Language::De => "de",
        Language::En => "en",
        Language::Fr => "fr",
        Language::Es => "es",
        Language::It => "it",
        Language::Pt => "pt",
        Language::Ru => "ru",
        Language::Zh => "zh",
        Language::Ja => "ja",
        Language::Ko => "ko",
    }
}

/// The page with exactly this title, or the first one whose title has all of
/// these words and hardly any other: "Einstein" is "Albert Einstein".
fn page_about<'a>(pages: &'a [Page], wanted: &str) -> Option<&'a Page> {
    let wanted = words(wanted);
    let parts: Vec<&str> = wanted.split_whitespace().collect();
    // "Axolotls" is an axolotl, too.
    let same = |a: &str, b: &str| {
        let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
        a == b
            || short.chars().count() >= 4
                && long.starts_with(short)
                && long.len() - short.len() <= 2
    };
    let fits = |page: &&Page| {
        let title = words(split_title(&page.title).0);
        let title: Vec<&str> = title.split_whitespace().collect();
        !parts.is_empty()
            && title.len() <= parts.len() + 1
            && parts
                .iter()
                .all(|part| title.iter().any(|word| same(part, word)))
            && first_sentences(&page.extract).is_some()
    };
    let is_exact = |page: &&Page| words(&page.title) == wanted;
    let mut found = pages.iter().filter(fits);
    let first = found.clone().next();
    found.find(is_exact).or(first)
}

/// One or two whole sentences to say aloud, without what stands in brackets.
/// `None` for a page that only lists others.
fn first_sentences(extract: &str) -> Option<String> {
    let mut depth = 0_u32;
    let bare: String = extract
        .chars()
        .filter(|c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth = depth.saturating_sub(1);
                    return false;
                }
                _ => {}
            }
            depth == 0
        })
        .collect();
    let text = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text
        .replace(" ,", ",")
        .replace(" .", ".")
        .replace(" ;", ";");
    let mut end = 0;
    let mut sentences = 0;
    for (at, _) in text.match_indices('.') {
        let (before, after) = (&text[..at], &text[at + 1..]);
        let word = before.rsplit([' ', '.']).next().unwrap_or_default();
        // "z. B.", "Dr." and "1. Januar" end no sentence.
        let is_end = word.chars().count() >= 4
            && !word.starts_with(|c: char| c.is_ascii_digit() && word.len() < 4);
        let goes_on = after
            .strip_prefix(' ')
            .is_some_and(|rest| !rest.starts_with(char::is_lowercase));
        if !is_end || !(after.is_empty() || goes_on) {
            continue;
        }
        if sentences > 0 && before.chars().count() > MOST_SPOKEN {
            break;
        }
        end = at + 1;
        sentences += 1;
        if sentences == 2 {
            break;
        }
    }
    let lists_others = text.trim_end().ends_with(':')
        || [
            " steht für:",
            " bezeichnet:",
            " ist der Name ",
            " may refer to",
            " can refer to",
        ]
        .iter()
        .any(|sign| text.contains(sign));
    (end > 0 && !lists_others).then(|| text[..end].to_owned())
}

impl Library {
    /// Asks another server, for tests. `{}` in it stands for the language.
    #[must_use]
    pub fn at(address: &str) -> Self {
        Self {
            address: address.into(),
        }
    }

    async fn search(&self, language: &str, wanted: &str) -> Result<Vec<Page>, WebError> {
        let answer: Answer = web::ask(
            &self.address.replace("{}", language),
            &[
                ("action", "query"),
                ("format", "json"),
                ("formatversion", "2"),
                ("generator", "search"),
                ("gsrsearch", wanted),
                ("gsrlimit", "5"),
                ("prop", "extracts"),
                ("exintro", "1"),
                ("explaintext", "1"),
                ("exchars", "600"),
                ("exlimit", "5"),
            ],
        )
        .await?;
        let mut pages = answer.query.pages;
        pages.sort_by_key(|page| page.index);
        Ok(pages)
    }

    /// What the pages that fit `wanted` best begin with, in `language`.
    ///
    /// # Errors
    /// [`WebError`].
    pub async fn about(&self, wanted: &str, language: Language) -> Result<Vec<Found>, WebError> {
        let language = code(language);
        let pages = self.search(language, wanted).await?;
        let texts = pages.iter().take(2).filter_map(|page| {
            let text = shortened(page)?;
            Some(Found {
                text: format!("{}: {text}", page.title),
                page: page_of(&page.title, language),
            })
        });
        Ok(texts.collect())
    }

    /// The first sentences about `wanted` itself, not about something that only
    /// has its name in it. `None`: it is not known.
    ///
    /// # Errors
    /// [`WebError`].
    pub async fn explain(
        &self,
        wanted: &str,
        language: Language,
    ) -> Result<Option<String>, WebError> {
        let pages = self.search(code(language), wanted).await?;
        Ok(page_about(&pages, wanted).and_then(|page| first_sentences(&page.extract)))
    }

    /// Looks up the song `name` (as [`crate::songs::name`] writes it), first
    /// in `language`, then in English. `None`: it is not known.
    ///
    /// # Errors
    /// [`WebError`].
    pub async fn look_up(&self, name: &str, language: Language) -> Result<Option<Known>, WebError> {
        let (artist, title) = parts(name);
        let mut languages = vec![code(language)];
        if language != Language::En {
            languages.push("en");
        }
        let wanted = artist.map_or_else(|| title.to_owned(), |artist| format!("{title} {artist}"));
        for language in &languages {
            let pages = self.search(language, &wanted).await?;
            let page = about_song(&pages, artist, title);
            if let Some(found) = page.and_then(|page| found(page, language)) {
                return Ok(Some(Known::Song(found)));
            }
        }
        let Some(artist) = artist else {
            return Ok(None);
        };
        for language in &languages {
            let pages = self.search(language, artist).await?;
            let page = pages
                .iter()
                .find(|page| words(split_title(&page.title).0) == words(artist));
            if let Some(found) = page.and_then(|page| found(page, language)) {
                return Ok(Some(Known::Artist(found)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_a_page_is() {
        let url = |title| page_of(title, "de").map(|page| page.url);
        assert_eq!(
            url("Bo (Hund)").as_deref(),
            Some("https://de.wikipedia.org/wiki/Bo_(Hund)")
        );
        assert_eq!(
            url("AC/DC? Österreich").as_deref(),
            Some("https://de.wikipedia.org/wiki/AC%2FDC%3F_%C3%96sterreich")
        );
    }

    #[test]
    fn takes_names_apart() {
        assert_eq!(parts("Ada – Regen"), (Some("Ada"), "Regen"));
        assert_eq!(parts("Ada - Regen feat. Bo"), (Some("Ada"), "Regen"));
        assert_eq!(parts("Regen (Bo Remix)"), (None, "Regen"));
    }

    #[test]
    fn explains_only_what_was_asked_for() {
        let page = |title: &str, extract: &str| Page {
            title: title.into(),
            index: 0,
            extract: extract.into(),
        };
        let pages = [
            page("Axolotl (Band)", "Axolotl war eine Band aus Bremen."),
            page(
                "Axolotl",
                "Der Axolotl (Ambystoma mexicanum) ist ein Schwanzlurch aus Mexiko. Er wurde am 1. Mai \
                 beschrieben, z. B. von Dr. Shaw. Ein dritter Satz folgt hier.",
            ),
            page("Albert Einstein", "Albert Einstein war ein Physiker."),
            page("Bank", "Bank steht für: ein Möbel."),
        ];
        let about =
            |wanted: &str| page_about(&pages, wanted).and_then(|p| first_sentences(&p.extract));
        assert_eq!(
            about("Axolotl").as_deref(),
            Some(
                "Der Axolotl ist ein Schwanzlurch aus Mexiko. Er wurde am 1. Mai beschrieben, z. B. von \
                 Dr. Shaw."
            )
        );
        assert!(about("Axolotls").is_some() && about("Einstein").is_some());
        for wanted in ["Bank", "Rom", "Einstein und die Bank von England", ""] {
            assert_eq!(about(wanted), None, "{wanted}");
        }
        assert_eq!(first_sentences("Ein Satz, der mitten drin"), None);
    }

    #[test]
    fn takes_only_the_page_about_the_song() {
        let page = |title: &str, extract: &str| Page {
            title: title.into(),
            index: 0,
            extract: extract.into(),
        };
        let pages = [
            page("Regen (Film)", "Ein Film mit Musik von Ada."),
            page("Regen", "Niederschlag aus Wolken."),
            page("Regen (Lied)", "Ein Lied von Ada aus dem Jahr 1999."),
        ];
        let found = |artist| about_song(&pages, artist, "Regen").map(|p| p.title.as_str());
        assert_eq!(found(Some("Ada")), Some("Regen (Lied)"));
        assert_eq!(found(Some("Bo")), None);
        assert_eq!(found(None), None, "it could be anything");
    }
}
