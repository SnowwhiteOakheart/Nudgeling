//! Newer versions of Nudgeling itself.
//!
//! The figure tells the user, who decides. The installer of the new version is
//! loaded, checked against the checksum GitHub names, and does the rest once
//! this program has ended: see `nudgeling-setup --update`.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use nudgeling_protocol::UiLanguage;
use tokio_util::sync::CancellationToken;

use super::{Asset, MOST_TO_LOAD, Release, Source, numbers};
use crate::download::{self, Wanted};

const REPOSITORY: &str = "SnowwhiteOakheart/Nudgeling";
const INSTALLER: &str = "Nudgeling-Setup.exe";
/// Start of the name it gets here. The version follows, so that half a file of
/// one version is never taken for the beginning of another.
const LOADED: &str = "Nudgeling-Setup-";

/// What can be done about a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The program was installed, so the new installer can replace it.
    Installs,
    /// It only lies in a folder: the user gets the page with the files.
    ShowsPage,
}

/// A version newer than this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVersion {
    /// Without the `v`.
    pub number: String,
    installer: Option<Asset>,
}

/// Whether version `number` is not newer than `current`.
#[must_use]
pub fn is_reached(number: &str, current: &str) -> bool {
    let read = |number: &str| numbers(&format!("v{number}"));
    read(number).is_some_and(|wanted| read(current).is_some_and(|now| wanted <= now))
}

impl Source {
    /// The latest stable version of Nudgeling if it is newer than `current`.
    ///
    /// # Errors
    /// If GitHub does not answer.
    pub async fn newer_than(&self, current: &str) -> anyhow::Result<Option<NewVersion>> {
        let url = format!("{}/{REPOSITORY}/releases/latest", self.api);
        let release: Release = self.json(&url).await?;
        let Some(number) = release.tag_name.strip_prefix('v') else {
            return Ok(None);
        };
        if numbers(&release.tag_name).is_none() || is_reached(number, current) {
            return Ok(None);
        }
        let installer = release.assets.iter().find(|asset| {
            asset.name == INSTALLER
                && asset.sha256().is_some()
                && asset.size <= MOST_TO_LOAD
                && self.is_from(asset, REPOSITORY)
        });
        Ok(Some(NewVersion {
            number: number.to_owned(),
            installer: installer.cloned(),
        }))
    }
}

impl NewVersion {
    /// What is possible here: without an installer only the page is left.
    #[must_use]
    pub const fn way(&self, way: Way) -> Way {
        if self.installer.is_some() {
            way
        } else {
            Way::ShowsPage
        }
    }

    /// Where the user finds it.
    #[must_use]
    pub fn page(&self) -> String {
        format!(
            "https://github.com/{REPOSITORY}/releases/tag/v{}",
            self.number
        )
    }

    /// What the figure says aloud while it asks.
    #[must_use]
    pub const fn news(language: UiLanguage) -> &'static str {
        language.pick(
            "Hey, schau mal! Es gibt eine neue Version von mir!",
            "Hey, look! There is a new version of me!",
            "嘿，快看！我有新版本了！",
        )
    }

    /// What the user is asked.
    #[must_use]
    pub fn question(&self, way: Way, language: UiLanguage) -> String {
        let number = &self.number;
        let size = self.installer.as_ref().map_or(0, |file| file.size);
        let megabytes = size.div_ceil(1_000_000);
        match (self.way(way), language) {
            (Way::Installs, UiLanguage::De) => format!(
                "Es gibt eine neue Version von mir: {number}!\nSoll ich mich aktualisieren? \
                 ({megabytes} MB von GitHub, danach starte ich neu)"
            ),
            (Way::Installs, UiLanguage::En) => format!(
                "There is a new version of me: {number}!\nShall I update myself? \
                 ({megabytes} MB from GitHub, then I start again)"
            ),
            (Way::ShowsPage, UiLanguage::De) => format!(
                "Es gibt eine neue Version von mir: {number}!\nSoll ich dir die Seite zum \
                 Herunterladen öffnen?"
            ),
            (Way::ShowsPage, UiLanguage::En) => format!(
                "There is a new version of me: {number}!\nShall I open the page where you can \
                 download it?"
            ),
            (Way::Installs, UiLanguage::Zh) => format!(
                "我有新版本了：{number}！\n要我更新吗？（从 GitHub 下载 {megabytes} MB，\
                 然后我会重新启动）"
            ),
            (Way::ShowsPage, UiLanguage::Zh) => {
                format!("我有新版本了：{number}！\n要我打开下载页面吗？")
            }
        }
    }

    /// Loads the installer and says where it is.
    ///
    /// # Errors
    /// No connection, a wrong checksum or a full disk.
    pub async fn load(
        &self,
        source: &Source,
        data_dir: &Path,
        cancel: &CancellationToken,
    ) -> anyhow::Result<PathBuf> {
        let file = self.installer.as_ref().context("there is no installer")?;
        let name = format!("{LOADED}{}.exe", self.number);
        let target = data_dir.join("downloads").join(name);
        if target.exists() {
            // Whatever happened to it since: only what was just checked runs.
            std::fs::remove_file(&target)?;
        }
        let wanted = Wanted {
            url: &file.browser_download_url,
            size: file.size,
            sha256: file.sha256().context("no checksum")?,
            target: &target,
        };
        download::fetch(&source.http, wanted, cancel, &mut |_| {}).await?;
        Ok(target)
    }
}

/// Removes installers of versions that `current` has reached, also half
/// loaded ones, and whole ones of a version that did not get here: they are
/// loaded anew anyway. Blocks.
pub fn clean_up(data_dir: &Path, current: &str) {
    let folder = data_dir.join("downloads");
    for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let number = name
            .to_str()
            .and_then(|name| name.strip_prefix(LOADED)?.split_once(".exe"));
        if number.is_some_and(|(number, rest)| rest.is_empty() || is_reached(number, current)) {
            let _ = std::fs::remove_file(file.path());
        }
    }
    // Only if nothing else is in it.
    let _ = std::fs::remove_dir(folder);
}

/// Starts the loaded `installer`. It waits until this program has ended,
/// replaces what is in `folder` and starts it again. What goes wrong stands in
/// `log`.
///
/// # Errors
/// If it cannot be started.
pub fn hand_over(
    installer: &Path,
    folder: &Path,
    data_dir: &Path,
    log: &Path,
) -> std::io::Result<()> {
    std::process::Command::new(installer)
        .arg("--update")
        .arg("--folder")
        .arg(folder)
        .arg("--data-dir")
        .arg(data_dir)
        // Not in the folder that changes.
        .current_dir(data_dir)
        .stderr(std::fs::File::create(log)?)
        .spawn()
        .map(drop)
}
