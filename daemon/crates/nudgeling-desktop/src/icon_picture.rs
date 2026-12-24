//! Pixels of a desktop icon.

/// A square picture with transparency.
#[derive(Clone, PartialEq, Eq)]
pub struct IconPicture {
    /// Pixels per row and rows.
    pub side: u16,
    /// `0xAARRGGBB`, multiplied by alpha, rows from the top.
    pub pixels: Vec<u32>,
}

impl std::fmt::Debug for IconPicture {
    /// Never the pixels.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IconPicture({})", self.side)
    }
}

impl IconPicture {
    /// From four bytes (blue, green, red, alpha) per pixel, centered in a
    /// square; `None` if the data is too short for the size.
    ///
    /// Systems deliver three kinds: without alpha (all zero, taken as opaque),
    /// colors multiplied by alpha and plain ones. A color brighter than its
    /// alpha only exists in plain ones.
    #[must_use]
    pub fn from_bgra(data: &[u8], width: i32, height: i32) -> Option<Self> {
        let (width, height) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
        let bytes = width.checked_mul(height)?.checked_mul(4)?;
        let given = data.get(..bytes)?.as_chunks::<4>().0;
        let side = width.max(height);
        let has_alpha = given.iter().any(|p| p[3] != 0);
        let is_plain = given.iter().any(|p| p[..3].iter().any(|&c| c > p[3]));
        let mut pixels = vec![0; side.checked_mul(side)?];
        let (left, top) = ((side - width) / 2, (side - height) / 2);
        for (i, &[b, g, r, a]) in given.iter().enumerate() {
            let color = |c: u8| {
                if is_plain && has_alpha {
                    u8::try_from((u16::from(c) * u16::from(a) + 127) / 255).unwrap_or(a)
                } else {
                    c
                }
            };
            let alpha = if has_alpha { a } else { u8::MAX };
            pixels[(top + i / width) * side + left + i % width] =
                u32::from_be_bytes([alpha, color(r), color(g), color(b)]);
        }
        Some(Self {
            side: u16::try_from(side).ok()?,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_all_kinds_of_alpha() {
        let row = |data: &[u8]| {
            let picture = IconPicture::from_bgra(data, 2, 1).expect("picture");
            assert_eq!((picture.side, &picture.pixels[2..]), (2, &[0, 0][..]));
            [picture.pixels[0], picture.pixels[1]]
        };
        // Without alpha.
        assert_eq!(row(&[1, 2, 3, 0, 4, 5, 6, 0]), [0xFF03_0201, 0xFF06_0504]);
        // Multiplied already.
        assert_eq!(row(&[128, 128, 128, 128, 0, 0, 0, 0]), [0x8080_8080, 0]);
        // Plain.
        assert_eq!(
            row(&[0, 0, 255, 128, 0, 0, 0, 255]),
            [0x8080_0000, 0xFF00_0000]
        );
        assert_eq!(IconPicture::from_bgra(&[0; 7], 2, 1), None);
        assert_eq!(IconPicture::from_bgra(&[0; 8], -2, 1), None);
    }
}
