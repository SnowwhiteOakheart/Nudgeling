//! The language packs of the light speech recognition ([`nudgeling_voice::light`]):
//! which there are, whether they are on the disk, and how they get there.
//!
//! Nothing is loaded before the user has chosen it, see [`nudgeling_protocol::Ears`].

use std::fs::File;
use std::io::{BufReader, Read, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};
use nudgeling_protocol::Language;
use tokio_util::sync::CancellationToken;

use crate::download::{self, Wanted};

/// Where the packs come from: the revision that goes with `vendor/tinyasr`.
pub const FROM: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/c9188f4fb1fc75333a4e3141d91e841c4d7965c9/models";
/// More than any pack has once unpacked.
const MOST_BYTES: u64 = 100 * 1024 * 1024;

/// A compressed file of theirs.
#[derive(Debug, PartialEq, Eq)]
struct Pack {
    name: &'static str,
    size: u64,
    /// SHA-256 of the compressed file.
    sha256: &'static str,
    /// Bytes once unpacked.
    unpacked: u64,
}

const FR_DE: Pack = Pack {
    name: "fr-de.tzf",
    size: 32_274_593,
    sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
    unpacked: 37_013_290,
};
const EN_ES_IT_PT: Pack = Pack {
    name: "en-es-it-pt.tzf",
    size: 32_201_841,
    sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
    unpacked: 36_923_569,
};
const EN_RU_UK: Pack = Pack {
    name: "en-ru-uk.tzf",
    size: 33_400_935,
    sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
    unpacked: 38_257_705,
};
const ZH: Pack = Pack {
    name: "zh.tzf",
    size: 37_248_428,
    sha256: "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
    unpacked: 49_852_403,
};
const JA: Pack = Pack {
    name: "ja.tzf",
    size: 38_764_152,
    sha256: "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7",
    unpacked: 43_302_166,
};
const KO: Pack = Pack {
    name: "ko.tzf",
    size: 37_771_646,
    sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
    unpacked: 42_241_406,
};
/// Tells speech from silence; every pack needs it.
const DETECTOR: Pack = Pack {
    name: "silero_vad.onnx",
    size: 1_936_861,
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    unpacked: 2_204_103,
};

const fn pack_of(language: Language) -> &'static Pack {
    match language {
        Language::De | Language::Fr => &FR_DE,
        Language::En | Language::Es | Language::It | Language::Pt => &EN_ES_IT_PT,
        Language::Ru => &EN_RU_UK,
        Language::Zh => &ZH,
        Language::Ja => &JA,
        Language::Ko => &KO,
    }
}

impl Pack {
    fn path(&self, folder: &Path) -> PathBuf {
        folder.join(self.name)
    }

    fn is_there(&self, folder: &Path) -> bool {
        download::is_there(&self.path(folder), self.unpacked)
    }
}

/// The packs on the disk.
#[derive(Debug, Clone)]
pub struct EarPacks {
    folder: PathBuf,
}

impl EarPacks {
    /// Those in the data directory `data_dir`.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            folder: data_dir.join("models").join("ears"),
        }
    }

    /// Whether everything for `language` is there.
    #[must_use]
    pub fn has(&self, language: Language) -> bool {
        pack_of(language).is_there(&self.folder) && DETECTOR.is_there(&self.folder)
    }

    /// The pack for `language` and the speech detector, there or not.
    #[must_use]
    pub fn files(&self, language: Language) -> (PathBuf, PathBuf) {
        (
            pack_of(language).path(&self.folder),
            DETECTOR.path(&self.folder),
        )
    }

    /// Megabytes that are still to be loaded for `language`.
    #[must_use]
    pub fn megabytes(&self, language: Language) -> u64 {
        let missing = [pack_of(language), &DETECTOR]
            .into_iter()
            .filter(|pack| !pack.is_there(&self.folder));
        missing
            .map(|pack| pack.size)
            .sum::<u64>()
            .div_ceil(1_000_000)
    }

    /// Loads and unpacks what is missing for `language`.
    ///
    /// # Errors
    /// No connection, a wrong checksum or a full disk.
    pub async fn fetch(
        &self,
        language: Language,
        cancel: &CancellationToken,
    ) -> anyhow::Result<()> {
        let http = download::client()?;
        for pack in [&DETECTOR, pack_of(language)] {
            if pack.is_there(&self.folder) {
                continue;
            }
            let url = format!("{FROM}/{}.gz", pack.name);
            let archive = self.folder.join(format!("{}.gz", pack.name));
            let wanted = Wanted {
                url: &url,
                size: pack.size,
                sha256: pack.sha256,
                target: &archive,
            };
            download::fetch(&http, wanted, cancel, &mut |_| {}).await?;
            let (target, size) = (pack.path(&self.folder), pack.unpacked);
            tokio::task::spawn_blocking(move || unpack(&archive, &target, size)).await??;
        }
        Ok(())
    }
}

/// Unpacks `archive` (gzip) to `target`, which only appears once it is
/// complete, and removes the archive.
fn unpack(archive: &Path, target: &Path, size: u64) -> anyhow::Result<()> {
    let part = target.with_extension("part");
    let packed = BufReader::new(File::open(archive)?);
    let mut file = File::create(&part)?;
    let mut content = flate2::read::GzDecoder::new(packed).take(MOST_BYTES);
    let written = std::io::copy(&mut content, &mut file)
        .with_context(|| format!("cannot unpack {}", archive.display()))?;
    file.flush()?;
    drop(file);
    if written != size {
        let _ = std::fs::remove_file(&part);
    }
    ensure!(written == size, "{} is not complete", archive.display());
    std::fs::rename(&part, target)?;
    let _ = std::fs::remove_file(archive);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("folder");
        folder
    }

    #[test]
    fn every_language_has_a_complete_pack() {
        for language in Language::ALL {
            let pack = pack_of(language);
            assert!(pack.size > 30_000_000 && pack.size < pack.unpacked);
            assert!(pack.unpacked < MOST_BYTES);
            assert!(pack.sha256.len() == 64 && pack.name.ends_with(".tzf"));
        }
    }

    #[test]
    fn unpacks_only_what_is_complete() {
        let folder = folder("ear-packs");
        let (archive, target) = (folder.join("a.gz"), folder.join("a.tzf"));
        let pack = || {
            let file = File::create(&archive).expect("archive");
            let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
            gz.write_all(b"words and sounds").expect("content");
            gz.finish().expect("end");
        };
        pack();
        assert!(unpack(&archive, &target, 99).is_err());
        assert!(!target.exists() && !folder.join("a.part").exists());
        unpack(&archive, &target, 16).expect("complete");
        assert_eq!(std::fs::read(&target).expect("file"), b"words and sounds");
        assert!(!archive.exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn knows_what_is_missing() {
        let folder = folder("ear-packs-missing");
        let packs = EarPacks::new(&folder);
        assert!(!packs.has(Language::De));
        assert_eq!(packs.megabytes(Language::De), 35);
        let _ = std::fs::remove_dir_all(folder);
    }
}
