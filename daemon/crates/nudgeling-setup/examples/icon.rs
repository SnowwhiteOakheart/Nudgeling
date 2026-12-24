//! Makes the program icon from a picture of a face, see `assets/README.md`:
//! `cargo run -p nudgeling-setup --example icon -- <face.png> <folder>`.

use std::fs::File;
use std::path::PathBuf;

use anyhow::Context;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::{FilterType, overlay, resize};
use image::{ExtendedColorType, Rgba, RgbaImage};

/// Sizes Windows asks for.
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
/// Drawn at this size and made smaller.
const LARGE: u32 = 1024;
/// Violet of the menu, lighter at the top.
const TOP: [f32; 3] = [172.0, 160.0, 255.0];
const BOTTOM: [f32; 3] = [112.0, 94.0, 235.0];

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1).map(PathBuf::from);
    let face = arguments.next().context("which picture?")?;
    let folder = arguments.next().context("which folder?")?;
    let face = image::open(face)?.into_rgba8();

    let mut icon = RgbaImage::from_fn(LARGE, LARGE, |_, y| {
        let share = y as f32 / LARGE as f32;
        let mix = |i: usize| (TOP[i] + (BOTTOM[i] - TOP[i]) * share) as u8;
        Rgba([mix(0), mix(1), mix(2), 255])
    });
    let face = resize(&face, LARGE, LARGE, FilterType::Lanczos3);
    overlay(&mut icon, &face, 0, 0);
    round(&mut icon, LARGE as f32 * 0.22);

    let small = |size| resize(&icon, size, size, FilterType::Lanczos3);
    small(256).save(folder.join("nudgeling.png"))?;
    let frames = SIZES
        .iter()
        .map(|&size| IcoFrame::as_png(&small(size), size, size, ExtendedColorType::Rgba8))
        .collect::<Result<Vec<_>, _>>()?;
    IcoEncoder::new(File::create(folder.join("nudgeling.ico"))?).encode_images(&frames)?;
    Ok(())
}

/// Cuts the corners off.
fn round(picture: &mut RgbaImage, radius: f32) {
    let side = picture.width() as f32;
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let beyond = |at: f32| (radius - at).max(at - (side - radius)).max(0.0);
        let away = beyond(x as f32 + 0.5).hypot(beyond(y as f32 + 0.5));
        let cover = (radius - away + 0.5).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * cover) as u8;
    }
}
