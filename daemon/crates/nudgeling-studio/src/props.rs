//! The drawn windows, the background and the pointer. `film/window.html`
//! draws them; Edge takes the picture without showing anything.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, ensure};

use crate::shoot::DENSE;
use crate::story::Story;

/// Around a window, for its shadow, in pixels of the story.
pub const MARGIN: f32 = 40.0;

/// The picture of a window of this size.
pub fn file(what: &str, width: f32, height: f32) -> String {
    format!("{what}_{width}x{height}.png")
}

fn browser() -> Result<PathBuf> {
    let homes = ["ProgramFiles(x86)", "ProgramFiles"].into_iter();
    let mut found = homes
        .filter_map(std::env::var_os)
        .map(|home| PathBuf::from(home).join(r"Microsoft\Edge\Application\msedge.exe"));
    found.find(|path| path.exists()).context("Edge is missing")
}

/// Draws all that the story needs and that is not there yet.
pub fn draw(story: &Story, film: &Path, work: &Path) -> Result<()> {
    let folder = work.join("props");
    std::fs::create_dir_all(&folder)?;
    let mut wanted = BTreeSet::from(
        [
            ("back.png".to_owned(), "back".to_owned(), 1920, 1080, DENSE),
            (
                "pointer.png".to_owned(),
                "pointer".to_owned(),
                32,
                32,
                DENSE,
            ),
            (
                "around.png".to_owned(),
                "around".to_owned(),
                1080,
                1920,
                1.0,
            ),
        ]
        .map(|(file, what, width, height, dense)| (file, what, width, height, dense as u32)),
    );
    for (what, _, _, width, height) in story.part.iter().flat_map(|p| &p.windows) {
        let size = |side: f32| 2.0f32.mul_add(MARGIN, side) as u32;
        wanted.insert((
            file(what, *width, *height),
            what.clone(),
            size(*width),
            size(*height),
            DENSE as u32,
        ));
    }
    let edge = browser()?;
    let page = film.join("window.html").canonicalize()?;
    let page = page
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    for (name, what, width, height, dense) in wanted {
        let png = folder.join(&name);
        if png.exists() {
            continue;
        }
        // Edge does not make its window smaller than this.
        let (wide, high) = (width.max(520), height.max(200));
        let status = Command::new(&edge)
            .args([
                "--headless=new",
                "--disable-gpu",
                "--hide-scrollbars",
                "--no-first-run",
                "--allow-file-access-from-files",
            ])
            .arg(format!("--user-data-dir={}", work.join("edge").display()))
            .arg(format!("--force-device-scale-factor={dense}"))
            .arg("--default-background-color=00000000")
            .arg(format!("--window-size={wide},{high}"))
            .arg(format!("--screenshot={}", png.display()))
            .arg(format!("file:///{page}?what={what}&w={width}&h={height}"))
            .status()?;
        ensure!(status.success() && png.exists(), "Edge did not draw {name}");
        let whole = image::open(&png)?;
        whole
            .crop_imm(0, 0, width * dense, height * dense)
            .save(&png)?;
        println!("{name}");
    }
    Ok(())
}
