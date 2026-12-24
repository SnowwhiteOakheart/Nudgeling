//! Makes the icon of the programs from its picture (from `daemon/`):
//! `cargo run -p nudgeling-setup --example icon -- assets/nudgeling.png assets/nudgeling.ico`.

use std::fs::File;

use anyhow::Context;
use image::ExtendedColorType;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::{FilterType, resize};

/// Sizes Windows asks for.
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let picture = arguments.next().context("which picture?")?;
    let icon = arguments.next().context("which icon?")?;
    let picture = image::open(picture)?.into_rgba8();
    let frames = SIZES
        .iter()
        .map(|&size| {
            let small = resize(&picture, size, size, FilterType::Lanczos3);
            IcoFrame::as_png(&small, size, size, ExtendedColorType::Rgba8)
        })
        .collect::<Result<Vec<_>, _>>()?;
    IcoEncoder::new(File::create(icon)?).encode_images(&frames)?;
    Ok(())
}
