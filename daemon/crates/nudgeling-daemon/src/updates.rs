//! Newer versions of the programs the models run in: llama.cpp and CrispASR.
//!
//! GitHub is asked what there is, the user decides, and only then something is
//! loaded. It goes into a folder of its own beside the old one, which stays
//! until the new program has proved itself. Programs that lie elsewhere are the
//! user's own and are left alone.

pub mod itself;

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, bail, ensure};
use futures_util::StreamExt as _;
use nudgeling_protocol::UiLanguage;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;

use crate::download::{self, Wanted};
use crate::unpack;
use crate::voice_config::VoiceConfig;

/// Folder of the programs in the data directory.
const RUNTIMES: &str = "runtimes";
/// In a folder whose program was replaced: it goes with the next start.
const REPLACED: &str = "replaced.txt";
/// The list of a release with all its files has about 130 kB.
const MOST_BYTES: usize = 4 * 1024 * 1024;
/// More than any of the programs has.
const MOST_TO_LOAD: u64 = 4 * 1024 * 1024 * 1024;
/// A stable version of llama.cpp has no programs. This file tells which build
/// it was made from.
const BUILD_OF: &str = "nightly-tag.txt";

/// The two programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Llama,
    Crisp,
}

impl Kind {
    const fn title(self) -> &'static str {
        match self {
            Self::Llama => "llama.cpp",
            Self::Crisp => "CrispASR",
        }
    }

    /// Beginning of its folders.
    const fn prefix(self) -> &'static str {
        match self {
            Self::Llama => "llama.cpp-",
            Self::Crisp => "crispasr-",
        }
    }

    const fn repository(self) -> &'static str {
        match self {
            Self::Llama => "ggml-org/llama.cpp",
            Self::Crisp => "CrispStrobe/CrispASR",
        }
    }
}

/// `v0.8.61` or `b13665` as numbers; `None` for anything else.
fn numbers(tag: &str) -> Option<Vec<u32>> {
    let tag = tag.strip_prefix(['v', 'b'])?;
    // `parse` would take a sign, too.
    let is_plain = |part: &&str| part.bytes().all(|b| b.is_ascii_digit());
    tag.split('.')
        .map(|part| Some(part).filter(is_plain)?.parse().ok())
        .collect()
}

/// A program in the data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Installed {
    kind: Kind,
    tag: String,
    /// For which kind of graphics card, e.g. `cuda-13.5` or `vulkan`.
    flavour: String,
    /// The program in its folder.
    inside: PathBuf,
}

impl Installed {
    /// Reads it off the path of the program, if it is one of ours.
    fn at(program: &str, data_dir: &Path) -> Option<Self> {
        let path = Path::new(program)
            .strip_prefix(data_dir.join(RUNTIMES))
            .ok()?;
        let mut parts = path.components();
        let Component::Normal(folder) = parts.next()? else {
            return None;
        };
        let (kind, tag, flavour) = named(folder.to_str()?)?;
        let inside = parts.as_path().to_owned();
        let is_plain = inside
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        (is_plain && inside.file_name().is_some()).then_some(Self {
            kind,
            tag,
            flavour,
            inside,
        })
    }

    /// Names of the archives of version `tag`.
    fn archives(&self, tag: &str) -> Vec<String> {
        let flavour = &self.flavour;
        match self.kind {
            Kind::Crisp => vec![format!("crispasr-windows-x86_64-{flavour}.zip")],
            Kind::Llama => {
                let mut names = vec![format!("llama-{tag}-bin-win-{flavour}-x64.zip")];
                if flavour.starts_with("cuda") {
                    names.push(format!("cudart-llama-bin-win-{flavour}-x64.zip"));
                }
                names
            }
        }
    }

    fn folder_of(&self, tag: &str) -> String {
        format!("{}{tag}-{}", self.kind.prefix(), self.flavour)
    }
}

/// Program, version and flavour from the name of a folder.
fn named(folder: &str) -> Option<(Kind, String, String)> {
    let (kind, rest) = [Kind::Llama, Kind::Crisp]
        .into_iter()
        .find_map(|kind| Some((kind, folder.strip_prefix(kind.prefix())?)))?;
    let (tag, flavour) = rest.split_once('-')?;
    numbers(tag)?;
    Some((kind, tag.to_owned(), flavour.to_owned()))
}

/// Whether the setup or an update put this folder into `runtimes`.
#[must_use]
pub fn is_ours(folder: &str) -> bool {
    named(folder).is_some()
}

/// A version as GitHub describes it.
#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// `sha256:…`
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

impl Asset {
    fn sha256(&self) -> Option<&str> {
        let sum = self.digest.as_deref()?.strip_prefix("sha256:")?;
        (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sum)
    }
}

/// A newer version of a program that is in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    old: Installed,
    tag: String,
    files: Vec<Asset>,
}

impl Update {
    /// Name and version, e.g. `CrispASR v0.9.0`.
    #[must_use]
    pub fn title(&self) -> String {
        format!("{} {}", self.old.kind.title(), self.tag)
    }

    /// Bytes to load.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    fn folder(&self, data_dir: &Path) -> PathBuf {
        data_dir.join(RUNTIMES).join(self.old.folder_of(&self.tag))
    }

    /// Removes what [`Self::load`] brought. Blocks.
    pub fn discard(&self, data_dir: &Path) {
        if let Err(err) = std::fs::remove_dir_all(self.folder(data_dir)) {
            tracing::warn!(%err, "a program that does not work stays");
        }
    }

    /// Loads and unpacks it; the program in use is not touched. Blocks.
    ///
    /// # Errors
    /// No connection, a wrong checksum, a full disk, or an archive without the
    /// program.
    pub fn load(
        &self,
        source: &Source,
        data_dir: &Path,
        cancel: &CancellationToken,
        runtime: &tokio::runtime::Handle,
    ) -> anyhow::Result<()> {
        let folder = self.folder(data_dir);
        if folder.join(&self.old.inside).is_file() {
            // It was unpacked before but not put into use.
            return Ok(());
        }
        let downloads = data_dir.join("downloads");
        let mut archives = Vec::new();
        for file in &self.files {
            let target = downloads.join(&file.name);
            let wanted = Wanted {
                url: &file.browser_download_url,
                size: file.size,
                sha256: file.sha256().context("no checksum")?,
                target: &target,
            };
            runtime.block_on(download::fetch(&source.http, wanted, cancel, &mut |_| {}))?;
            archives.push(target);
        }
        let is_done = unpack::into_new_folder(&archives, &folder, cancel)?;
        ensure!(is_done, "cancelled");
        for archive in archives {
            let _ = std::fs::remove_file(archive);
        }
        // Only if nothing else is in it.
        let _ = std::fs::remove_dir(downloads);
        if !folder.join(&self.old.inside).is_file() {
            std::fs::remove_dir_all(&folder)?;
            bail!("{} has another structure", self.title());
        }
        Ok(())
    }
}

/// What the user is asked.
#[must_use]
pub fn question(updates: &[Update], language: UiLanguage) -> String {
    let titles: Vec<String> = updates.iter().map(Update::title).collect();
    let megabytes = updates.iter().map(Update::size).sum::<u64>() / 1_000_000;
    match language {
        UiLanguage::De => format!(
            "Es gibt etwas Neues für meine Modelle: {}. Soll ich das laden und einrichten? \
             ({megabytes} MB von GitHub)",
            titles.join(" und ")
        ),
        UiLanguage::En => format!(
            "There is something new for my models: {}. Shall I load it and set it up? \
             ({megabytes} MB from GitHub)",
            titles.join(" and ")
        ),
        UiLanguage::Zh => format!(
            "我的模型有新东西了：{}。要我下载并安装吗？（从 GitHub 下载 {megabytes} MB）",
            titles.join("、")
        ),
    }
}

/// Where new versions come from.
#[derive(Debug, Clone)]
pub struct Source {
    http: reqwest::Client,
    api: String,
    files: String,
}

impl Source {
    /// GitHub, only encrypted.
    ///
    /// # Errors
    /// If TLS cannot be set up.
    pub fn github() -> reqwest::Result<Self> {
        Ok(Self {
            http: download::client()?,
            api: "https://api.github.com/repos".into(),
            files: "https://github.com".into(),
        })
    }

    /// Another server, for tests.
    #[must_use]
    pub fn at(address: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            api: format!("{address}/repos"),
            files: address.into(),
        }
    }

    async fn read(&self, url: &str) -> anyhow::Result<Vec<u8>> {
        let request = self.http.get(url).send().await;
        let response = request
            .and_then(reqwest::Response::error_for_status)
            .map_err(reqwest::Error::without_url)?;
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk.map_err(reqwest::Error::without_url)?);
            ensure!(bytes.len() <= MOST_BYTES, "the answer is too long");
        }
        Ok(bytes)
    }

    async fn json<T: DeserializeOwned>(&self, url: &str) -> anyhow::Result<T> {
        Ok(serde_json::from_slice(&self.read(url).await?)?)
    }

    /// The latest stable version that has programs.
    async fn latest(&self, kind: Kind) -> anyhow::Result<Release> {
        let releases = format!("{}/{}/releases", self.api, kind.repository());
        let release: Release = self.json(&format!("{releases}/latest")).await?;
        let Some(hint) = release.assets.iter().find(|asset| asset.name == BUILD_OF) else {
            return Ok(release);
        };
        ensure!(
            self.is_from(hint, kind.repository()),
            "a file from somewhere else"
        );
        let build = self.read(&hint.browser_download_url).await?;
        let build = String::from_utf8(build)?.trim().to_owned();
        ensure!(numbers(&build).is_some(), "an unknown name of a build");
        self.json(&format!("{releases}/tags/{build}")).await
    }

    fn is_from(&self, asset: &Asset, repository: &str) -> bool {
        let place = format!("{}/{repository}/releases/download/", self.files);
        asset.browser_download_url.starts_with(&place)
    }

    /// Newer versions of the programs that `config` uses.
    ///
    /// # Errors
    /// If GitHub does not answer.
    pub async fn look(&self, config: &VoiceConfig, data_dir: &Path) -> anyhow::Result<Vec<Update>> {
        let mut updates = Vec::new();
        for old in in_use(config, data_dir) {
            let release = self.latest(old.kind).await?;
            updates.extend(self.newer(old, &release));
        }
        Ok(updates)
    }

    /// `None` if it is not newer or not complete.
    fn newer(&self, old: Installed, release: &Release) -> Option<Update> {
        if numbers(&release.tag_name)? <= numbers(&old.tag)? {
            return None;
        }
        let files = old
            .archives(&release.tag_name)
            .iter()
            .map(|name| {
                let asset = release.assets.iter().find(|asset| asset.name == *name)?;
                let is_good =
                    asset.sha256().is_some() && self.is_from(asset, old.kind.repository());
                is_good.then(|| asset.clone())
            })
            .collect::<Option<Vec<_>>>();
        let Some(files) = files else {
            tracing::info!(program = old.kind.title(), "newer, but not for this card");
            return None;
        };
        let update = Update {
            old,
            tag: release.tag_name.clone(),
            files,
        };
        (update.size() <= MOST_TO_LOAD).then_some(update)
    }
}

/// The programs `config` starts that lie in the data directory, each once.
fn in_use(config: &VoiceConfig, data_dir: &Path) -> Vec<Installed> {
    let mut found: Vec<Installed> = Vec::new();
    for program in programs(config) {
        if let Some(installed) = Installed::at(program, data_dir)
            && !found.contains(&installed)
        {
            found.push(installed);
        }
    }
    found
}

const fn programs(config: &VoiceConfig) -> [&String; 3] {
    [&config.llm.server, &config.tts.server, &config.stt.server]
}

/// Whether there is anything that can be kept up to date.
#[must_use]
pub fn has_programs(config: &VoiceConfig, data_dir: &Path) -> bool {
    cfg!(windows) && !in_use(config, data_dir).is_empty()
}

/// `config` with the programs of `updates`.
#[must_use]
pub fn with_updates(config: &VoiceConfig, updates: &[Update], data_dir: &Path) -> VoiceConfig {
    let mut config = config.clone();
    for program in [
        &mut config.llm.server,
        &mut config.tts.server,
        &mut config.stt.server,
    ] {
        let Some(old) = Installed::at(program, data_dir) else {
            continue;
        };
        if let Some(update) = updates.iter().find(|update| update.old == old) {
            let new = update.folder(data_dir).join(&old.inside);
            *program = new.to_string_lossy().replace('\\', "/");
        }
    }
    config
}

/// `text`, a `voice.toml`, with the programs of `after` instead of those of
/// `before`. Everything else the user wrote stays, comments as well. `None` if
/// that cannot be done safely.
fn rewritten(text: &str, before: &VoiceConfig, after: &VoiceConfig) -> Option<String> {
    let mut new = text.to_owned();
    for (old, now) in programs(before).into_iter().zip(programs(after)) {
        if old != now {
            // Between simple or double quotation marks.
            new = new.replace(old.as_str(), now);
            new = new.replace(&old.replace('\\', "\\\\"), now);
        }
    }
    let mut expected: VoiceConfig = toml::from_str(text).ok()?;
    if programs(&expected) != programs(before) {
        // The user changed the file since it was read.
        return None;
    }
    expected.llm.server.clone_from(&after.llm.server);
    expected.tts.server.clone_from(&after.tts.server);
    expected.stt.server.clone_from(&after.stt.server);
    let is_right = toml::from_str(&new).is_ok_and(|read: VoiceConfig| read == expected);
    is_right.then_some(new)
}

/// Writes the new programs into `voice.toml` and marks the folders of the old
/// ones. Blocks.
///
/// # Errors
/// Files that cannot be written, or a `voice.toml` that was changed meanwhile.
pub fn keep(before: &VoiceConfig, after: &VoiceConfig, data_dir: &Path) -> anyhow::Result<()> {
    let path = data_dir.join("voice.toml");
    let text = std::fs::read_to_string(&path)?;
    let text = rewritten(&text, before, after).context("voice.toml was changed")?;
    let new = data_dir.join("voice.toml.new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, &path)?;
    let still = in_use(after, data_dir);
    for old in in_use(before, data_dir) {
        if !still.contains(&old) {
            let folder = data_dir.join(RUNTIMES).join(old.folder_of(&old.tag));
            std::fs::write(folder.join(REPLACED), "Replaced by an update.\n")?;
        }
    }
    Ok(())
}

/// Removes programs that an update replaced and that `config` does not use.
/// Blocks.
pub fn clean_up(config: &VoiceConfig, data_dir: &Path) {
    let used = in_use(config, data_dir);
    let Ok(folders) = std::fs::read_dir(data_dir.join(RUNTIMES)) else {
        return;
    };
    for folder in folders.flatten() {
        let name = folder.file_name();
        let Some(name) = name.to_str().filter(|name| is_ours(name)) else {
            continue;
        };
        let is_used = used.iter().any(|it| it.folder_of(&it.tag) == name);
        if is_used || !folder.path().join(REPLACED).is_file() {
            continue;
        }
        match std::fs::remove_dir_all(folder.path()) {
            Ok(()) => tracing::info!(name, "replaced program removed"),
            Err(err) => tracing::warn!(name, %err, "replaced program not removed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "runtimes/llama.cpp-b100-cuda-13.5/llama-server.exe";
    const VOICE: &str = "runtimes/crispasr-v0.8.61-cuda13/crispasr-windows/crispasr.exe";

    fn config(data_dir: &Path) -> VoiceConfig {
        let mut config = VoiceConfig::default();
        config.llm.server = data_dir.join(OLD).display().to_string();
        config.tts.server = data_dir.join(VOICE).display().to_string();
        config.stt.server.clone_from(&config.tts.server);
        config
    }

    fn update(data_dir: &Path) -> Update {
        Update {
            old: Installed::at(&config(data_dir).llm.server, data_dir).expect("ours"),
            tag: "b200".into(),
            files: Vec::new(),
        }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(numbers("v0.10.0") > numbers("v0.9.9"));
        assert!(numbers("b13710") > numbers("b9999"));
        for odd in ["v1.0-rc1", "", "main", "v1..2", "../b1"] {
            assert_eq!(numbers(odd), None, "{odd}");
        }
    }

    #[test]
    fn finds_only_its_own_programs() {
        let data = Path::new("/data");
        let found = in_use(&config(data), data);
        assert_eq!(found.len(), 2, "voice and ears share one");
        assert_eq!(found[0].flavour, "cuda-13.5");
        assert_eq!(
            found[0].archives("b200"),
            [
                "llama-b200-bin-win-cuda-13.5-x64.zip",
                "cudart-llama-bin-win-cuda-13.5-x64.zip"
            ]
        );
        assert_eq!(found[1].folder_of("v0.9.0"), "crispasr-v0.9.0-cuda13");
        for other in [
            "/elsewhere/llama.cpp-b100-vulkan/llama-server.exe",
            "/data/runtimes/mine/llama-server.exe",
            "/data/runtimes/llama.cpp-b100-vulkan",
            "/data/runtimes/llama.cpp-b100-vulkan/../x.exe",
            "",
        ] {
            assert_eq!(Installed::at(other, data), None, "{other}");
        }
    }

    #[test]
    fn changes_only_the_programs_in_the_file() {
        let data = Path::new("/data");
        let before = config(data);
        let after = with_updates(&before, &[update(data)], data);
        assert!(after.llm.server.contains("b200"));
        assert_eq!(after.tts, before.tts);
        for quoted in [
            format!("'{}'", before.llm.server),
            format!("\"{}\"", before.llm.server.replace('\\', "\\\\")),
        ] {
            let speech = &before.tts.server;
            let text = format!(
                "# mine\n[llm]\nserver = {quoted}\n[tts]\nserver = '{speech}'\n[stt]\nserver = '{speech}'\n"
            );
            let new = rewritten(&text, &before, &after).expect("changed");
            assert!(new.starts_with("# mine") && new.contains("b200"), "{new}");
            assert!(!new.contains("b100") && new.contains("v0.8.61"), "{new}");
        }
        assert_eq!(rewritten("[llm]\nserver = 'x'", &before, &after), None);
    }

    #[test]
    fn the_old_program_goes_with_the_next_start() {
        let data = std::env::temp_dir().join(format!("nudgeling-updates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let before = config(&data);
        let after = with_updates(&before, &[update(&data)], &data);
        for program in programs(&before).into_iter().chain(programs(&after)) {
            let program = Path::new(program);
            std::fs::create_dir_all(program.parent().expect("folder")).expect("folder");
            std::fs::write(program, "x").expect("program");
        }
        std::fs::write(
            data.join("voice.toml"),
            toml::to_string_pretty(&before).expect("toml"),
        )
        .expect("config");
        clean_up(&before, &data);
        assert!(data.join(OLD).is_file(), "nothing was replaced");
        keep(&before, &after, &data).expect("kept");
        let read = VoiceConfig::load_or_create(&data.join("voice.toml")).expect("config");
        assert_eq!(read, after);
        clean_up(&before, &data);
        assert!(data.join(OLD).is_file(), "in use again");
        clean_up(&after, &data);
        assert!(!data.join(OLD).exists());
        assert!(data.join(VOICE).is_file() && Path::new(&after.llm.server).is_file());
        assert!(keep(&before, &after, &data).is_err(), "another file");
        std::fs::remove_dir_all(data).expect("cleaned");
    }
}
