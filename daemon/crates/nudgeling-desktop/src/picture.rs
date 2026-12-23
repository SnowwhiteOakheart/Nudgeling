//! Pixels of a captured window.

use nudgeling_protocol::ScreenRect;

/// An uncompressed picture, three bytes (red, green, blue) per pixel.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    /// Pixels per row.
    pub width: u32,
    /// Rows.
    pub height: u32,
    /// `width * height * 3` bytes, rows from the top.
    pub rgb: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    /// Never the pixels.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

impl Picture {
    /// From four bytes (blue, green, red, anything) per pixel; `None` if the
    /// data is too short for the size.
    #[must_use]
    pub fn from_bgrx(data: &[u8], width: i32, height: i32) -> Option<Self> {
        let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        let bytes = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        let rgb = data
            .get(..bytes)?
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        Some(Self { width, height, rgb })
    }

    /// The part within `area`, limited to the picture; `None` if nothing is
    /// left.
    #[must_use]
    pub fn crop(&self, area: ScreenRect) -> Option<Self> {
        let (width, height) = (
            i32::try_from(self.width).ok()?,
            i32::try_from(self.height).ok()?,
        );
        let (left, right) = (area.x.max(0), area.right().min(width));
        let (top, bottom) = (area.y.max(0), area.bottom().min(height));
        if left >= right || top >= bottom {
            return None;
        }
        let at = |v: i32| usize::try_from(v).ok();
        let row = at(width)? * 3;
        let (from, to) = (at(left)? * 3, at(right)? * 3);
        let rgb = self
            .rgb
            .chunks_exact(row)
            .take(at(bottom)?)
            .skip(at(top)?)
            .flat_map(|r| r[from..to].iter().copied())
            .collect();
        Some(Self {
            width: u32::try_from(right - left).ok()?,
            height: u32::try_from(bottom - top).ok()?,
            rgb,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_crops() {
        // 3x2, the red channel counts up.
        let data: Vec<u8> = (0..6).flat_map(|i| [100, 50, i, 0]).collect();
        let picture = Picture::from_bgrx(&data, 3, 2).expect("picture");
        assert_eq!(picture.rgb[..6], [0, 50, 100, 1, 50, 100]);
        let part = picture.crop(ScreenRect::new(1, 1, 50, 50)).expect("part");
        assert_eq!((part.width, part.height), (2, 1));
        assert_eq!(part.rgb, [4, 50, 100, 5, 50, 100]);
        assert_eq!(
            picture.crop(ScreenRect::new(-9, -9, 100, 100)),
            Some(picture.clone())
        );
        assert_eq!(picture.crop(ScreenRect::new(3, 0, 5, 5)), None);
        assert_eq!(Picture::from_bgrx(&data, 3, 3), None);
        assert_eq!(Picture::from_bgrx(&data, -1, 1), None);
        assert_eq!(format!("{picture:?}"), "Picture(3x2)");
    }
}
