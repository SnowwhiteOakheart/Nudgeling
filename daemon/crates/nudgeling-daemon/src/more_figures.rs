//! More figures from the project's collection `otakusoul-data` on GitHub.
//! Nothing is fetched by itself: the list when the user opens its page, a
//! figure after they saw size, maker and licence and agreed. The list is
//! somebody's file on the internet, so whatever is odd about an entry drops it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt as _;
use nudgeling_protocol::{OnlineFigure, UiLanguage};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use tokio::io::AsyncWriteExt as _;

/// Everything has to come from below this address.
pub const SOURCE: &str = "https://raw.githubusercontent.com/SnowwhiteOakheart/otakusoul-data/main/";

const LIST: &str = "avatars_registry.json";
/// The list has about 220 kB.
const LIST_MAX: usize = 4 * 1024 * 1024;
/// The largest figure has 18 MB.
const FIGURE_MAX: u64 = 80 * 1024 * 1024;
const TEXT_MAX: usize = 1000;

/// A figure that can be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Name in the list.
    pub id: String,
    /// Readable name.
    pub title: String,
    /// Plain name of the `.vrm` file.
    pub file: String,
    /// Who made it.
    pub author: String,
    /// Short name of the licence.
    pub license: String,
    /// Its text.
    pub license_url: String,
    /// What else has to be said, for example that it is a fan figure.
    pub note: String,
    /// Bytes.
    pub size: u64,
    url: String,
    sha256: String,
}

/// Why there is no list or no figure.
#[derive(Debug, thiserror::Error)]
pub enum FigureError {
    /// Server or connection.
    #[error("download failed: {0}")]
    Download(#[from] reqwest::Error),
    /// Not the list or not the file it promised.
    #[error("{0} is not what was expected")]
    Unexpected(String),
    /// Disk.
    #[error("cannot store the figure: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Deserialize)]
struct List {
    avatars: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    kind: String,
    name: String,
    author: String,
    license: String,
    #[serde(default)]
    license_url: String,
    #[serde(default)]
    license_note: String,
    /// Without a word about it a figure is not offered.
    nsfw: bool,
    files: Vec<EntryFile>,
}

#[derive(Deserialize)]
struct EntryFile {
    path: String,
    url: String,
    sha256: String,
    size_bytes: u64,
}

impl Entry {
    /// `None` for what is no single, harmless VRM file from `source`.
    fn offer(self, source: &str) -> Option<Offer> {
        let [file] = <[EntryFile; 1]>::try_from(self.files).ok()?;
        let texts = [
            &self.id,
            &self.name,
            &self.author,
            &self.license,
            &self.license_url,
            &self.license_note,
        ];
        let is_plain = texts
            .iter()
            .all(|t| t.len() <= TEXT_MAX && !t.contains(char::is_control));
        let is_named = texts[..4].iter().all(|t| !t.trim().is_empty());
        let is_fine = self.kind == "vrm"
            && !self.nsfw
            && is_plain
            && is_named
            && is_model_name(&file.path)
            && file
                .url
                .strip_prefix(source)
                .is_some_and(|rest| !rest.contains("..") && !rest.contains(['?', '#', '\\']))
            && file.sha256.len() == 64
            && file.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && (1..=FIGURE_MAX).contains(&file.size_bytes);
        is_fine.then(|| Offer {
            id: self.id,
            title: self.name,
            file: file.path,
            author: self.author,
            license: self.license,
            license_url: self.license_url,
            note: self.license_note,
            size: file.size_bytes,
            url: file.url,
            sha256: file.sha256.to_ascii_lowercase(),
        })
    }
}

/// A plain `.vrm` name that every system can store.
fn is_model_name(name: &str) -> bool {
    let is_vrm = Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vrm"));
    is_vrm
        && name.len() <= 120
        && !name.starts_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.contains(char::is_control)
}

impl Offer {
    /// For the menu.
    #[must_use]
    pub fn shown(&self) -> OnlineFigure {
        OnlineFigure {
            id: self.id.clone(),
            title: self.title.clone(),
            megabytes: self.megabytes(),
            is_fan_made: self.is_fan_made(),
        }
    }

    fn megabytes(&self) -> u32 {
        u32::try_from(self.size.div_ceil(1_000_000)).unwrap_or(u32::MAX)
    }

    /// The collection has a note about the rights exactly for those.
    #[must_use]
    pub fn is_fan_made(&self) -> bool {
        !self.note.is_empty()
    }

    /// What the user agrees to.
    #[must_use]
    pub fn question(&self, language: UiLanguage) -> String {
        let (title, author, license) = (&self.title, &self.author, &self.license);
        let size = self.megabytes();
        let fan = match (self.is_fan_made(), language) {
            (false, _) => "",
            (true, UiLanguage::De) => {
                " Es ist eine inoffizielle Fan-Figur, die Rechte am Vorbild haben andere."
            }
            (true, UiLanguage::En) => {
                " It is an unofficial fan figure, others hold the rights to the original."
            }
            (true, UiLanguage::Zh) => "这是非官方的同人角色，原作的权利属于他人。",
        };
        match language {
            UiLanguage::De => format!(
                "{title} laden? {size} MB von GitHub (SnowwhiteOakheart/otakusoul-data). \
                 Von {author}, Lizenz {license}.{fan}"
            ),
            UiLanguage::En => format!(
                "Load {title}? {size} MB from GitHub (SnowwhiteOakheart/otakusoul-data). \
                 By {author}, license {license}.{fan}"
            ),
            UiLanguage::Zh => format!(
                "要下载 {title} 吗？从 GitHub 下载 {size} MB（SnowwhiteOakheart/otakusoul-data）。\
                 作者：{author}，许可：{license}。{fan}"
            ),
        }
    }

    /// Goes beside the figure: the licences ask to name the maker.
    fn credits(&self) -> String {
        let mut text = format!(
            "{}\nBy {}\nLicense: {} {}\nSource: {}\n",
            self.title, self.author, self.license, self.license_url, self.url
        );
        if !self.note.is_empty() {
            text.push_str(&self.note);
            text.push('\n');
        }
        text
    }
}

fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

/// What there is below `source`; own figures of the collection first, each
/// part by name.
///
/// # Errors
/// [`FigureError`] without a connection or if it is no such list.
pub async fn list(source: &str) -> Result<Vec<Offer>, FigureError> {
    let url = format!("{source}{LIST}");
    let response = client()?.get(url).send().await?;
    let mut stream = successful(response, LIST)?.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() > LIST_MAX {
            return Err(FigureError::Unexpected(LIST.into()));
        }
    }
    parse(&bytes, source).ok_or_else(|| FigureError::Unexpected(LIST.into()))
}

fn parse(bytes: &[u8], source: &str) -> Option<Vec<Offer>> {
    let list: List = serde_json::from_slice(bytes).ok()?;
    let mut offers: Vec<Offer> = list
        .avatars
        .into_iter()
        .filter_map(|entry| Entry::deserialize(entry).ok()?.offer(source))
        .collect();
    offers.sort_by_cached_key(|o| (o.is_fan_made(), o.title.to_lowercase()));
    Some(offers)
}

/// Redirects are not followed, so they are no success either.
fn successful(response: reqwest::Response, what: &str) -> Result<reqwest::Response, FigureError> {
    let response = response.error_for_status()?;
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(FigureError::Unexpected(what.into()))
    }
}

/// Loads the figure into `folder`, with its credits beside it. One that is
/// there already stays as it is.
///
/// # Errors
/// [`FigureError`]; then nothing is left in the folder.
pub async fn download(offer: &Offer, folder: &Path) -> Result<PathBuf, FigureError> {
    let target = folder.join(&offer.file);
    if target.is_file() {
        return Ok(target);
    }
    tokio::fs::create_dir_all(folder).await?;
    let partial = folder.join(format!("{}.part", offer.file));
    let loaded = fetch(offer, &partial).await;
    if let Err(err) = loaded {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(err);
    }
    let credits = folder.join(format!("{}.license.txt", offer.file));
    tokio::fs::write(credits, offer.credits()).await?;
    tokio::fs::rename(&partial, &target).await?;
    Ok(target)
}

async fn fetch(offer: &Offer, partial: &Path) -> Result<(), FigureError> {
    let wrong = || FigureError::Unexpected(offer.file.clone());
    let response = client()?.get(&offer.url).send().await?;
    let mut stream = successful(response, &offer.file)?.bytes_stream();
    let mut file = tokio::fs::File::create(partial).await?;
    let (mut hash, mut size) = (Sha256::new(), 0_u64);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        size += chunk.len() as u64;
        if size > offer.size {
            return Err(wrong());
        }
        hash.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.sync_all().await?;
    let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if found == offer.sha256 {
        Ok(())
    } else {
        Err(wrong())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const FROM: &str = "https://example.org/data/";

    fn entry() -> Value {
        json!({
            "id": "vrm-mia", "kind": "vrm", "name": "Mia", "author": "Somebody",
            "license": "CC BY 4.0", "nsfw": false, "entry": "Mia.vrm",
            "files": [{
                "path": "Mia.vrm", "url": "https://example.org/data/avatars/Mia.vrm",
                "sha256": "a".repeat(64), "size_bytes": 14_632_816
            }]
        })
    }

    fn offers(entries: &[Value]) -> Vec<Offer> {
        let list = json!({"version": 4, "avatars": entries}).to_string();
        parse(list.as_bytes(), FROM).expect("a list")
    }

    #[test]
    fn own_figures_come_first_and_say_what_they_are() {
        let mut fan = entry();
        fan["name"] = "Ada".into();
        fan["license_note"] = "Fan figure.".into();
        let found = offers(&[fan, entry()]);
        assert_eq!(
            found.iter().map(|o| &o.title[..]).collect::<Vec<_>>(),
            ["Mia", "Ada"]
        );
        assert_eq!(
            found[0].shown(),
            OnlineFigure {
                id: "vrm-mia".into(),
                title: "Mia".into(),
                megabytes: 15,
                is_fan_made: false,
            }
        );
        let question = found[1].question(UiLanguage::De);
        for part in [
            "Ada",
            "15 MB",
            "GitHub",
            "Somebody",
            "CC BY 4.0",
            "Fan-Figur",
        ] {
            assert!(question.contains(part), "{part} in {question}");
        }
        assert!(!found[0].question(UiLanguage::En).contains("fan"));
    }

    #[test]
    fn odd_entries_are_left_out() {
        let odd: &[(&str, Value)] = &[
            ("/kind", "live2d".into()),
            ("/nsfw", true.into()),
            ("/nsfw", Value::Null),
            ("/name", " ".into()),
            ("/author", "a\nb".into()),
            ("/files", json!([])),
            ("/files/0/path", "../Mia.vrm".into()),
            ("/files/0/path", "Mia.exe".into()),
            ("/files/0/path", "C:Mia.vrm".into()),
            ("/files/0/url", "https://example.com/Mia.vrm".into()),
            ("/files/0/url", "http://example.org/data/Mia.vrm".into()),
            ("/files/0/url", "https://example.org/data/../Mia.vrm".into()),
            ("/files/0/sha256", "abc".into()),
            ("/files/0/size_bytes", 0.into()),
            ("/files/0/size_bytes", 9_000_000_000_u64.into()),
        ];
        for (place, value) in odd {
            let mut bad = entry();
            *bad.pointer_mut(place).expect("place") = value.clone();
            assert_eq!(offers(&[bad, entry()]).len(), 1, "{place} = {value}");
        }
        assert_eq!(parse(b"<html>", FROM), None);
    }
}
