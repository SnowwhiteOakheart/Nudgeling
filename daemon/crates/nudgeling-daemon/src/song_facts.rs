//! Year, album and genre of a song, from MusicBrainz: a free database without
//! a key. It wants no more than one question per second and is often busy, so
//! it has to do without the answer sometimes.
//!
//! Only the names of the song and the artist go out. Live recordings,
//! collections and versions of others have years of their own, so only what
//! fits exactly counts.
//!
//! Years and albums are free of rights (CC0). Genres are tags of the users (CC
//! BY-NC-SA 3.0): allowed in a free program that names the source, which the
//! bubble does.

use std::sync::Arc;
use std::time::Duration;

use nudgeling_protocol::WebPage;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep_until, timeout};

use crate::song_info::{parts, words};
use crate::web;

const SERVICE: &str = "https://musicbrainz.org/ws/2/";
/// It wants to reach whoever wrote the program. Says nothing about the user.
const WHO: &str = concat!(
    "Nudgeling/",
    env!("CARGO_PKG_VERSION"),
    " ( https://github.com/SnowwhiteOakheart/Nudgeling )"
);
/// A well-known song is on hundreds of releases.
const MOST_BYTES: usize = 3 * 1024 * 1024;
/// The user waits for it.
const PATIENCE: Duration = Duration::from_secs(6);
const BETWEEN: Duration = Duration::from_millis(1100);
/// So many users must agree on a genre, and so many genres are told.
const LEAST_VOTES: i64 = 2;
const MOST_GENRES: usize = 3;
const LONGEST_NAME: usize = 80;

/// What is known for sure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// When it came out.
    pub year: Option<u16>,
    /// The album it was on.
    pub album: Option<String>,
    /// As the users of the database call them, in English.
    pub genres: Vec<String>,
    /// Where the user can look at it.
    pub page: Option<WebPage>,
}

impl Facts {
    /// For the model; `None` if nothing is known.
    #[must_use]
    pub fn told(&self) -> Option<String> {
        let parts = [
            self.year.map(|year| format!("released in {year}")),
            (self.album.as_ref()).map(|album| format!("on the album \"{album}\"")),
            (!self.genres.is_empty()).then(|| format!("genre: {}", self.genres.join(", "))),
        ];
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}

/// Where it asks. Clones wait for each other.
#[derive(Debug, Clone)]
pub struct Archive {
    address: String,
    between: Duration,
    /// When the next question is allowed.
    next: Arc<Mutex<Instant>>,
}

impl Default for Archive {
    fn default() -> Self {
        Self {
            address: SERVICE.into(),
            between: BETWEEN,
            next: Arc::new(Mutex::new(Instant::now())),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Credit {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct Tag {
    #[serde(default)]
    count: i64,
    #[serde(default)]
    name: String,
}

/// A single, an album and so on, with all its editions.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
struct Group {
    id: String,
    title: String,
    primary_type: Option<String>,
    /// Live, compilation, remix, ...
    secondary_types: Option<Vec<String>>,
    first_release_date: Option<String>,
    artist_credit: Vec<Credit>,
    tags: Vec<Tag>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
struct Release {
    date: Option<String>,
    artist_credit: Vec<Credit>,
    release_group: Group,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
struct Recording {
    id: String,
    title: String,
    /// "live, 1986-08-09: ...", "music video", ...
    disambiguation: Option<String>,
    artist_credit: Vec<Credit>,
    releases: Vec<Release>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
struct Groups {
    release_groups: Vec<Group>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Recordings {
    recordings: Vec<Recording>,
}

/// As a phrase of the search; nothing in it is an order.
fn phrase(text: &str) -> String {
    format!("\"{}\"", text.replace(['"', '\\'], " "))
}

fn is_by(credits: &[Credit], artist: &str) -> bool {
    let all: Vec<&str> = credits.iter().map(|c| c.name.as_str()).collect();
    let artist = words(artist);
    words(&all.join(" ")) == artist || all.len() == 1 && words(all[0]) == artist
}

fn year_of(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok().filter(|year| *year > 1000)
}

/// One line of something others wrote.
fn shown(name: &str) -> String {
    let line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(LONGEST_NAME).collect()
}

fn page(kind: &str, id: &str, title: &str) -> Option<WebPage> {
    let is_id = !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let url = format!("https://musicbrainz.org/{kind}/{id}");
    (is_id.then(|| web::page(&format!("{title} – MusicBrainz"), &url))).flatten()
}

impl Group {
    fn is_plain(&self, kind: &str) -> bool {
        self.primary_type.as_deref() == Some(kind)
            && self.secondary_types.as_ref().is_none_or(Vec::is_empty)
    }
}

/// The first single with this name.
fn single<'a>(groups: &'a [Group], artist: &str, title: &str) -> Option<(&'a Group, u16)> {
    let fits = |group: &&Group| {
        (group.is_plain("Single") || group.is_plain("EP"))
            && words(&group.title) == words(title)
            && is_by(&group.artist_credit, artist)
    };
    groups
        .iter()
        .filter(fits)
        .filter_map(|group| {
            let date = group.first_release_date.as_deref()?;
            Some((date, (group, year_of(date)?)))
        })
        .min_by_key(|(date, _)| *date)
        .map(|(_, found)| found)
}

/// The first album of the artist with it.
fn album<'a>(
    recordings: &'a [Recording],
    artist: &str,
    title: &str,
) -> Option<(&'a Recording, &'a str)> {
    recordings
        .iter()
        .filter(|one| {
            one.disambiguation.as_ref().is_none_or(String::is_empty)
                && words(&one.title) == words(title)
                && is_by(&one.artist_credit, artist)
        })
        .flat_map(|one| one.releases.iter().map(move |release| (one, release)))
        .filter(|(_, release)| {
            release.release_group.is_plain("Album")
                && (release.artist_credit.is_empty() || is_by(&release.artist_credit, artist))
        })
        .filter_map(|(one, release)| {
            let date = release.date.as_deref().filter(|date| !date.is_empty())?;
            Some((date, (one, release.release_group.title.as_str())))
        })
        .min_by_key(|(date, _)| *date)
        .map(|(_, found)| found)
}

impl Archive {
    /// Asks another server without waiting in between, for tests.
    #[must_use]
    pub fn at(address: &str) -> Self {
        Self {
            address: address.into(),
            between: Duration::ZERO,
            ..Self::default()
        }
    }

    /// Asks again as long as the server is busy, one question after the other.
    async fn ask<T: DeserializeOwned>(&self, what: &str, query: &str, limit: &str) -> Option<T> {
        let address = format!("{}{what}", self.address);
        let question = [("query", query), ("fmt", "json"), ("limit", limit)];
        loop {
            let answer = {
                let mut next = self.next.lock().await;
                sleep_until(*next).await;
                let answer = web::ask_for(&address, &question, WHO, MOST_BYTES).await;
                *next = Instant::now() + self.between;
                answer
            };
            match answer {
                Ok(answer) => return Some(answer),
                Err(err) if err.status() == Some(503) => tokio::task::yield_now().await,
                Err(err) => {
                    tracing::info!(%err, "MusicBrainz not asked");
                    return None;
                }
            }
        }
    }

    /// What is known about the song `name` (as [`crate::songs::name`] writes
    /// it), in time; empty if nothing is.
    pub async fn look_up(&self, name: &str) -> Facts {
        let mut facts = Facts::default();
        // Without the artist it could be any song of that name.
        let (Some(artist), title) = parts(name) else {
            return facts;
        };
        // What it has by then counts.
        if timeout(PATIENCE, self.find(artist, title, &mut facts))
            .await
            .is_err()
        {
            tracing::info!("MusicBrainz takes too long");
        }
        facts
    }

    async fn find(&self, artist: &str, title: &str, facts: &mut Facts) {
        let by = format!("artist:{}", phrase(artist));
        let query = format!("releasegroup:{} AND {by}", phrase(title));
        let Some(groups) = self.ask::<Groups>("release-group", &query, "10").await else {
            return;
        };
        let mut years = String::new();
        if let Some((group, year)) = single(&groups.release_groups, artist, title) {
            facts.year = Some(year);
            facts.page = page("release-group", &group.id, &group.title);
            let mut tags: Vec<&Tag> = (group.tags.iter())
                .filter(|tag| tag.count >= LEAST_VOTES)
                .collect();
            tags.sort_by_key(|tag| -tag.count);
            facts.genres = (tags.iter().take(MOST_GENRES))
                .map(|tag| shown(&tag.name))
                .collect();
            // Recordings of later years are other ones.
            years = format!(" AND firstreleasedate:[{} TO {}]", year - 1, year + 2);
        }
        let query = format!(
            "recording:{} AND {by} AND status:official AND primarytype:album{years}",
            phrase(title)
        );
        let Some(found) = self.ask::<Recordings>("recording", &query, "5").await else {
            return;
        };
        if let Some((recording, album)) = album(&found.recordings, artist, title) {
            facts.album = Some(shown(album));
            if facts.page.is_none() {
                facts.page = page("recording", &recording.id, &recording.title);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUPS: &str = r#"{"release-groups": [
        {"id": "a1", "title": "Regen", "primary-type": "Single", "first-release-date": "1992-03",
         "secondary-types": ["Compilation"], "artist-credit": [{"name": "Ada"}]},
        {"id": "a2", "title": "Regen", "primary-type": "Single", "first-release-date": "1977",
         "artist-credit": [{"name": "Ada"}],
         "tags": [{"count": 2, "name": "pop"}, {"count": 1, "name": "x"}, {"count": 5, "name": "rock"}]},
        {"id": "a3", "title": "Regen", "primary-type": "Single", "first-release-date": "1970",
         "artist-credit": [{"name": "Bo"}]},
        {"id": "a4", "title": "Regen (remix)", "primary-type": "Single", "first-release-date": "1971",
         "artist-credit": [{"name": "Ada"}]},
        {"id": "a5", "title": "Regen", "primary-type": "Single", "artist-credit": [{"name": "Ada"}]}
    ]}"#;
    const RECORDINGS: &str = r#"{"recordings": [
        {"id": "b1", "title": "Regen", "disambiguation": "live", "artist-credit": [{"name": "Ada"}],
         "releases": [{"date": "1970", "release-group": {"title": "Live", "primary-type": "Album"}}]},
        {"id": "b2", "title": "Regen", "artist-credit": [{"name": "Ada"}], "releases": [
            {"date": "1976", "artist-credit": [{"name": "Various Artists"}],
             "release-group": {"title": "Hits", "primary-type": "Album"}},
            {"date": "1975", "release-group": {"title": "Best", "primary-type": "Album",
             "secondary-types": ["Compilation"]}},
            {"date": "", "release-group": {"title": "Undated", "primary-type": "Album"}},
            {"date": "1999", "release-group": {"title": "Wetter (new)", "primary-type": "Album"}},
            {"date": "1977-05-01", "artist-credit": [{"name": "Ada"}],
             "release-group": {"title": "Wetter", "primary-type": "Album"}}]}
    ]}"#;

    #[test]
    fn takes_the_first_release_and_no_collection() {
        let groups: Groups = serde_json::from_str(GROUPS).expect("groups");
        let (group, year) = single(&groups.release_groups, "ada", "Regen").expect("single");
        assert_eq!((group.id.as_str(), year), ("a2", 1977));
        assert!(single(&groups.release_groups, "Cleo", "Regen").is_none());
        let found: Recordings = serde_json::from_str(RECORDINGS).expect("recordings");
        let (recording, name) = album(&found.recordings, "Ada", "Regen").expect("album");
        assert_eq!((recording.id.as_str(), name), ("b2", "Wetter"));
    }

    #[test]
    fn tells_only_what_it_knows() {
        assert_eq!(Facts::default().told(), None);
        let facts = Facts {
            year: Some(1977),
            album: Some("Wetter".into()),
            genres: vec!["rock".into(), "pop".into()],
            page: None,
        };
        assert_eq!(
            facts.told().as_deref(),
            Some("released in 1977; on the album \"Wetter\"; genre: rock, pop")
        );
        assert_eq!(phrase("a\" OR \\b"), "\"a  OR  b\"");
        assert_eq!(page("recording", "../evil", "x"), None);
    }
}
