//! Puts one picture of the film together out of images that lie on the
//! virtual screen.

use std::path::Path;

use anyhow::{Context as _, Result};
use glam::Vec2;

/// Colors that contain their alpha already.
#[derive(Debug)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    /// From a PNG file.
    pub fn read(path: &Path) -> Result<Self> {
        let file = image::open(path).with_context(|| path.display().to_string())?;
        let picture = file.into_rgba8();
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let mut rgba = picture.into_raw();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            for i in 0..3 {
                pixel[i] = (u16::from(pixel[i]) * u16::from(pixel[3]) / 255) as u8;
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// The ring that shows a click, `size` pixels wide.
    pub fn ring(size: usize) -> Self {
        let mut rgba = Vec::with_capacity(size * size * 4);
        let half = size as f32 / 2.0;
        for y in 0..size {
            for x in 0..size {
                let to = Vec2::new(x as f32 + 0.5 - half, y as f32 + 0.5 - half).length() / half;
                let line = (1.0 - ((to - 0.86) / 0.1).abs()).clamp(0.0, 1.0);
                let fill = if to < 0.86 { 0.25 } else { 0.0 };
                let alpha = line.max(fill);
                rgba.extend([1.0, 0.86, 0.5, 1.0].map(|c| (c * alpha * 255.0) as u8));
            }
        }
        Self {
            width: size,
            height: size,
            rgba,
        }
    }

    fn at(&self, x: i32, y: i32) -> [f32; 4] {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return [0.0; 4];
        };
        if x >= self.width || y >= self.height {
            return [0.0; 4];
        }
        let i = (y * self.width + x) * 4;
        [0, 1, 2, 3].map(|c| f32::from(self.rgba[i + c]))
    }

    /// Between the pixels.
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let (x, y) = (x - 0.5, y - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (u, v) = (x - left, y - top);
        let (x, y) = (left as i32, top as i32);
        let corners = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| self.at(x + i, y + j));
        let shares = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
        let mut out = [0.0; 4];
        for (corner, share) in corners.iter().zip(shares) {
            for (sum, c) in out.iter_mut().zip(corner) {
                *sum += c * share;
            }
        }
        out
    }
}

/// An image on the virtual screen.
#[derive(Debug, Clone, Copy)]
pub struct Layer<'a> {
    pub image: &'a Image,
    /// Its upper left corner.
    pub at: Vec2,
    pub opacity: f32,
    /// Pixels of the screen for each pixel of the image.
    pub scale: f32,
}

/// The part of the screen that is seen.
#[derive(Debug, Clone, Copy)]
pub struct View {
    /// Its upper left corner on the screen.
    pub from: Vec2,
    /// Pixels of the screen for each pixel of the film.
    pub step: f32,
    /// The rows of the film that it fills.
    pub top: usize,
    pub height: usize,
}

/// Draws `layers`, from back to front, over `frame` (RGB, `width` pixels wide).
pub fn compose(frame: &mut [u8], width: usize, view: View, layers: &[Layer<'_>]) {
    const THREADS: usize = 8;
    let row = width * 3;
    let part = &mut frame[view.top * row..(view.top + view.height) * row];
    let rows = view.height.div_ceil(THREADS);
    std::thread::scope(|scope| {
        for (i, chunk) in part.chunks_mut(rows * row).enumerate() {
            scope.spawn(move || {
                for (j, line) in chunk.chunks_mut(row).enumerate() {
                    draw_row(line, i * rows + j, view, layers);
                }
            });
        }
    });
}

fn draw_row(line: &mut [u8], row: usize, view: View, layers: &[Layer<'_>]) {
    let y = (row as f32 + 0.5).mul_add(view.step, view.from.y);
    for layer in layers {
        let image = layer.image;
        let step = view.step / layer.scale;
        let v = (y - layer.at.y) / layer.scale;
        if v < -1.0 || v > image.height as f32 + 1.0 || layer.opacity <= 0.0 {
            continue;
        }
        let start = (layer.at.x - view.from.x) / view.step;
        let end = start + image.width as f32 / step;
        let pixels = line.as_chunks_mut::<3>().0;
        let from = (start.max(1.0) - 1.0) as usize;
        let to = ((end + 1.0).max(0.0) as usize).min(pixels.len());
        for (x, pixel) in pixels.iter_mut().enumerate().take(to).skip(from) {
            let u = (x as f32 + 0.5 - start) * step;
            // Smaller than it is: four looks into the pixel of the film.
            let color = if step > 1.2 {
                let d = step / 4.0;
                let looks = [(-d, -d), (d, -d), (-d, d), (d, d)];
                let mut sum = [0.0; 4];
                for (du, dv) in looks {
                    for (s, c) in sum.iter_mut().zip(image.sample(u + du, v + dv)) {
                        *s += c / 4.0;
                    }
                }
                sum
            } else {
                image.sample(u, v)
            };
            if color[3] < 0.5 {
                continue;
            }
            let rest = color[3].mul_add(-layer.opacity / 255.0, 1.0);
            for (under, over) in pixel.iter_mut().zip(color) {
                let mixed = f32::from(*under).mul_add(rest, over * layer.opacity);
                *under = mixed.round().min(255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_covers_only_its_place() {
        let image = Image {
            width: 2,
            height: 2,
            rgba: [200, 100, 50, 255].repeat(4),
        };
        let mut frame = vec![10; 6 * 6 * 3];
        let view = View {
            from: Vec2::ZERO,
            step: 1.0,
            top: 0,
            height: 6,
        };
        let layer = Layer {
            image: &image,
            at: Vec2::new(2.0, 3.0),
            opacity: 1.0,
            scale: 1.0,
        };
        compose(&mut frame, 6, view, &[layer]);
        let pixel = |x: usize, y: usize| frame[(y * 6 + x) * 3];
        assert_eq!((pixel(2, 3), pixel(3, 4)), (200, 200));
        assert_eq!(
            (pixel(1, 3), pixel(4, 3), pixel(2, 2), pixel(2, 5)),
            (10, 10, 10, 10)
        );
    }
}
