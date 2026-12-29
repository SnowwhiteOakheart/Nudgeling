//! Optional dances from a third party. Never bundled and never fetched by
//! itself: the user asks for them in the menu, sees source, size and licence
//! and agrees with a click. Every file is checked against its SHA-256.
//! Registry and checks ported from OtakuSoul (`motion_packs.rs`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt as _;
use nudgeling_protocol::UiLanguage;
use sha2::{Digest as _, Sha256};

/// Where the files are.
pub const SOURCE: &str = "https://raw.githubusercontent.com/SnowwhiteOakheart/otakusoul-data/main/avatars/motions/cmu-dances";

/// What the user agrees to.
#[must_use]
pub const fn question(language: UiLanguage) -> &'static str {
    language.pick(
        "Acht Tänze laden? 0,4 MB von GitHub (SnowwhiteOakheart/otakusoul-data). \
         Die Bewegungen stammen von der Carnegie Mellon University (mocap.cs.cmu.edu). \
         Lizenz: frei nutzbar, die Daten dürfen aber nicht weiterverkauft werden. \
         Mit Ja stimmst du dem zu.",
        "Load eight dances? 0.4 MB from GitHub (SnowwhiteOakheart/otakusoul-data). \
         The motions come from Carnegie Mellon University (mocap.cs.cmu.edu). \
         License: free to use, but the data must not be resold. \
         With Yes you agree to that.",
        "要下载八支舞蹈吗？从 GitHub 下载 0.4 MB（SnowwhiteOakheart/otakusoul-data）。\
         动作来自卡内基梅隆大学（mocap.cs.cmu.edu）。许可：可自由使用，但不得转售这些数据。\
         选择“是”即表示同意。",
    )
}

/// A file of the pack.
#[derive(Debug, Clone, Copy)]
pub struct DanceFile {
    /// Plain file name.
    pub name: &'static str,
    /// Bytes.
    pub size: u64,
    /// Lower-case hex.
    pub sha256: &'static str,
}

/// The pack.
pub const FILES: &[DanceFile] = &[
    DanceFile {
        name: "Macarena.vrma",
        size: 93_768,
        sha256: "1d705d8e8d54af826fef9ffcfaa8670b85ad93d1111c7112a7d3ef346ae881be",
    },
    DanceFile {
        name: "Twist.vrma",
        size: 41_480,
        sha256: "d3a1082c438ff3c40519c951664c03fce6fc538a1256fffece2149bd7db0b784",
    },
    DanceFile {
        name: "Cabbage_Patch.vrma",
        size: 35_228,
        sha256: "7f9c12f35ac92f03c79c0a241137c8cd550a9f2a91b8deb549a5e07ab6d38557",
    },
    DanceFile {
        name: "Egyptian_Walk.vrma",
        size: 35_584,
        sha256: "5877de8618dc8307a250275f9e547a265e117094ed6f351f75838f29c40a84fc",
    },
    DanceFile {
        name: "Charleston.vrma",
        size: 52_168,
        sha256: "74abe4bb18eec6905b5b82b4797c1ab33c99dce1ee46c2f90debdae185415625",
    },
    DanceFile {
        name: "Chicken_Dance.vrma",
        size: 63_216,
        sha256: "ee3cf1cbcf0a6472d24383212eb3035ca2c5889fc15b1580eff2806352318ca9",
    },
    DanceFile {
        name: "Indian_Dance.vrma",
        size: 67_644,
        sha256: "49b45a50ecd6517b6a04759e168f647fefe7cc90925a947045496fd4caabfa91",
    },
    DanceFile {
        name: "Salsa.vrma",
        size: 36_320,
        sha256: "488161c29f109ae90fe310df40de0eb4364b361ba629aaa372dbc6e94edcf216",
    },
];

/// The pack could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum DanceError {
    /// Server or connection.
    #[error("download failed: {0}")]
    Download(#[from] reqwest::Error),
    /// Not the file that was agreed to.
    #[error("{0} is not the expected file")]
    WrongFile(&'static str),
    /// Disk.
    #[error("cannot store the dances: {0}")]
    Io(#[from] std::io::Error),
}

/// Folder of the dances below the data directory.
#[must_use]
pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("dances")
}

/// Full paths of the dances in `folder`; empty unless all are there.
#[must_use]
pub fn installed(folder: &Path, files: &[DanceFile]) -> Vec<String> {
    let paths: Vec<PathBuf> = files.iter().map(|f| folder.join(f.name)).collect();
    if paths.iter().all(|p| p.is_file()) {
        paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    } else {
        Vec::new()
    }
}

/// Loads `files` from `source` into `folder`; present ones are kept.
///
/// # Errors
/// [`DanceError`]; files loaded before that stay and are not loaded again.
pub async fn download(source: &str, files: &[DanceFile], folder: &Path) -> Result<(), DanceError> {
    tokio::fs::create_dir_all(folder).await?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .build()?;
    for file in files {
        let target = folder.join(file.name);
        if target.is_file() {
            continue;
        }
        let response = client
            .get(format!("{source}/{}", file.name))
            .send()
            .await?
            .error_for_status()?;
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk?);
            if bytes.len() as u64 > file.size {
                return Err(DanceError::WrongFile(file.name));
            }
        }
        if sha256_hex(&bytes) != file.sha256 {
            return Err(DanceError::WrongFile(file.name));
        }
        let partial = folder.join(format!("{}.part", file.name));
        tokio::fs::write(&partial, &bytes).await?;
        tokio::fs::rename(&partial, &target).await?;
    }
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pack_is_what_the_question_says() {
        assert_eq!(FILES.len(), 8);
        let total: u64 = FILES.iter().map(|f| f.size).sum();
        assert!((350_000..450_000).contains(&total), "{total}");
        assert!(SOURCE.starts_with("https://"));
        for f in FILES {
            assert!(!f.name.contains(['/', '\\', ':']), "{}", f.name);
            assert_eq!(f.sha256.len(), 64);
        }
    }
}
