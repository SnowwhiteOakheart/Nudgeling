//! Makes the logos of the Microsoft Store edition from the picture of the
//! icon, as `package-msix.ps1` puts them into the package (from `daemon/`):
//! `cargo run -p nudgeling-setup --example store_images -- assets/nudgeling.png <folder> [tile.png]`.
//! The tile is the picture for the page in the Store, 300 × 300.

use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use image::RgbaImage;
use image::imageops::{FilterType, overlay, resize};

/// Name, width and height at 100 %, and how much of the height the picture
/// takes, in percent.
const LOGOS: [(&str, u32, u32, u32); 5] = [
    ("AppList", 44, 44, 100),
    ("SmallTile", 71, 71, 76),
    ("MedTile", 150, 150, 72),
    ("WideTile", 310, 150, 72),
    ("StoreLogo", 50, 50, 100),
];
/// Percent.
const SCALES: [u32; 5] = [100, 125, 150, 200, 400];
/// Pixels. The bar at the bottom and lists take these.
const SIZES: [u32; 14] = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256];
/// Without a plate behind it, for dark and for light backgrounds.
const FORMS: [&str; 3] = ["", "_altform-unplated", "_altform-lightunplated"];

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let picture = arguments.next().context("which picture?")?;
    let folder = PathBuf::from(arguments.next().context("which folder?")?);
    let picture = image::open(picture)?.into_rgba8();
    std::fs::create_dir_all(&folder)?;

    for (name, width, height, share) in LOGOS {
        for scale in SCALES {
            // Windows rounds halves up.
            let scaled = |length: u32| (length * scale + 50) / 100;
            let size = scaled(height) * share / 100;
            let logo = on_canvas(&picture, scaled(width), scaled(height), size)?;
            save(&logo, &folder.join(format!("{name}.scale-{scale}.png")))?;
        }
    }
    for size in SIZES {
        let logo = on_canvas(&picture, size, size, size)?;
        for form in FORMS {
            let name = format!("AppList.targetsize-{size}{form}.png");
            save(&logo, &folder.join(name))?;
        }
    }
    if let Some(tile) = arguments.next() {
        save(&on_canvas(&picture, 300, 300, 276)?, Path::new(&tile))?;
    }
    Ok(())
}

/// The picture, `size` pixels high, in the middle of a transparent one.
fn on_canvas(picture: &RgbaImage, width: u32, height: u32, size: u32) -> anyhow::Result<RgbaImage> {
    ensure!(
        size <= picture.height() && picture.width() == picture.height(),
        "the picture has to be square and at least {size} pixels high"
    );
    let mut canvas = RgbaImage::new(width, height);
    let small = resize(picture, size, size, FilterType::Lanczos3);
    let middle = |length: u32| i64::from((length - size) / 2);
    overlay(&mut canvas, &small, middle(width), middle(height));
    Ok(canvas)
}

fn save(picture: &RgbaImage, file: &Path) -> anyhow::Result<()> {
    picture
        .save(file)
        .with_context(|| format!("{} not written", file.display()))
}
