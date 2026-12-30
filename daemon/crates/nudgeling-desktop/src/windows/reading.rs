//! Text in pictures through `Windows.Media.Ocr`, with the languages the user
//! has installed.

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

use crate::Picture;
use crate::reading::ReadingError;

pub(crate) fn is_supported() -> bool {
    OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
}

pub(crate) fn read(picture: &Picture) -> Result<String, ReadingError> {
    let engine =
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| ReadingError::Unsupported)?;
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600).max(1);
    let (width, height, pixels) = smaller(picture, most)
        .ok_or_else(|| ReadingError::Failed("the data does not fit the size".into()))?;
    recognize(&engine, width, height, &pixels).map_err(|err| ReadingError::Failed(err.to_string()))
}

fn recognize(
    engine: &OcrEngine,
    width: i32,
    height: i32,
    pixels: &[u8],
) -> windows::core::Result<String> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(pixels)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        width,
        height,
    )?;
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in found.Lines()? {
        lines.push(line.Text()?.to_string_lossy());
    }
    Ok(lines.join("\n"))
}

/// Four bytes per pixel (blue, green, red, opaque), no side longer than
/// `most`; `None` if the data is too short.
fn smaller(picture: &Picture, most: u32) -> Option<(i32, i32, Vec<u8>)> {
    let step = picture.width.max(picture.height).div_ceil(most).max(1);
    let (width, height) = (picture.width / step, picture.height / step);
    let index = |v: u32| usize::try_from(v).ok();
    let (full, step_by) = (index(picture.width)?, index(step)?);
    if picture.rgb.len() < full.checked_mul(index(picture.height)?)?.checked_mul(3)? {
        return None;
    }
    let mut pixels = Vec::with_capacity(index(width)?.checked_mul(index(height)?)?.checked_mul(4)?);
    let count = u32::try_from(step_by * step_by).ok()?;
    for y in 0..index(height)? {
        for x in 0..index(width)? {
            // The average, so that thin letters do not get lost.
            let mut sums = [0_u32; 3];
            for dy in 0..step_by {
                let from = ((y * step_by + dy) * full + x * step_by) * 3;
                for pixel in picture.rgb[from..from + step_by * 3].as_chunks::<3>().0 {
                    for (sum, part) in sums.iter_mut().zip(pixel) {
                        *sum += u32::from(*part);
                    }
                }
            }
            let [red, green, blue] = sums.map(|s| u8::try_from(s / count).unwrap_or(u8::MAX));
            pixels.extend([blue, green, red, 255]);
        }
    }
    Some((
        i32::try_from(width).ok()?,
        i32::try_from(height).ok()?,
        pixels,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_pictures_get_smaller() {
        let picture = Picture {
            width: 4,
            height: 2,
            rgb: [[0, 10, 20], [100, 110, 120]].concat().repeat(4),
        };
        let (width, height, pixels) = smaller(&picture, 2).expect("fits");
        assert_eq!((width, height), (2, 1));
        assert_eq!(pixels, [70, 60, 50, 255].repeat(2));
        assert_eq!(smaller(&picture, 9).expect("fits").2.len(), 4 * 2 * 4);
    }
}
