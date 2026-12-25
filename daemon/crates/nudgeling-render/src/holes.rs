//! Finds the triangles of a cutout surface that have no holes.
//!
//! Many figures mark everything as cutout. Without holes the graphics card can
//! leave out what is hidden, which saves about a third of the time.

use std::collections::HashMap;

use glam::Vec2;
use nudgeling_figure::Model;
use nudgeling_figure::model::{Alpha, Map, Material, Primitive, Texture};

/// Texels per tile; also the margin for the filtering of smaller copies.
const TILE: usize = 16;
/// Triangles over more tiles are not worth the search.
const MOST: i32 = 64;

/// Which tiles of a texture are completely visible.
#[derive(Debug)]
struct Tiles {
    width: i32,
    height: i32,
    visible: Vec<bool>,
    /// Tiles per texture; not whole if the size is no multiple of a tile.
    size: Vec2,
    repeat: bool,
}

#[derive(Debug)]
pub(crate) struct Holes<'a> {
    model: &'a Model,
    tiles: HashMap<usize, Option<Tiles>>,
}

impl<'a> Holes<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            tiles: HashMap::new(),
        }
    }

    /// Moves the triangles without holes to the front and returns the number
    /// of their indices. `uvs` belongs to the vertices of `indices`.
    ///
    /// With `changes` ([`Model::holes_change`]) every triangle may get one.
    pub fn split(
        &mut self,
        p: &Primitive,
        m: &Material,
        changes: bool,
        indices: &mut [u32],
        uv: impl Fn(u32) -> Vec2,
    ) -> usize {
        // Alpha of vertices counts too, except for MToon.
        let faded = m.toon.is_none() && p.colors.iter().any(|c| c.w < 1.0);
        if changes
            || m.alpha != Alpha::Mask
            || m.base_color.w < 1.0
            || m.alpha_cutoff > 0.95
            || faded
        {
            return 0;
        }
        let tiles = match m.base_texture {
            None => return indices.len(),
            Some(i) => self
                .tiles
                .entry(i)
                .or_insert_with(|| self.model.textures.get(i).and_then(Tiles::new)),
        };
        let Some(tiles) = tiles else { return 0 };
        let place = m.uv[Map::Base as usize];
        let (whole, cut): (Vec<[u32; 3]>, Vec<[u32; 3]>) = indices
            .as_chunks::<3>()
            .0
            .iter()
            .partition(|t| tiles.whole(t.map(|i| place.apply(uv(i)))));
        for (to, from) in indices
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(whole.iter().chain(&cut))
        {
            *to = *from;
        }
        whole.len() * 3
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss
)]
impl Tiles {
    fn new(t: &Texture) -> Option<Self> {
        let (w, h) = (t.width as usize, t.height as usize);
        if w == 0 || h == 0 || t.rgba.len() != w * h * 4 {
            return None;
        }
        let (width, height) = (w.div_ceil(TILE), h.div_ceil(TILE));
        let mut visible = vec![true; width * height];
        for (y, row) in t.rgba.chunks_exact(w * 4).enumerate() {
            for (x, texels) in row.chunks(TILE * 4).enumerate() {
                if texels.as_chunks::<4>().0.iter().any(|c| c[3] < 250) {
                    visible[y / TILE * width + x] = false;
                }
            }
        }
        let size = Vec2::new(w as f32, h as f32) / TILE as f32;
        Some(Self {
            width: width as i32,
            height: height as i32,
            visible,
            size,
            repeat: t.repeat,
        })
    }

    fn whole(&self, uvs: [Vec2; 3]) -> bool {
        let low = (uvs[0].min(uvs[1]).min(uvs[2]) * self.size).floor() - 1.0;
        let high = (uvs[0].max(uvs[1]).max(uvs[2]) * self.size).floor() + 1.0;
        if !low.is_finite() || !high.is_finite() || low.abs().max(high.abs()).max_element() > 1e6 {
            return false;
        }
        let (x, y) = (low.x as i32..=high.x as i32, low.y as i32..=high.y as i32);
        if x.end() - x.start() > MOST || y.end() - y.start() > MOST {
            return false;
        }
        let place = |i: i32, n: i32| {
            if self.repeat {
                i.rem_euclid(n)
            } else {
                i.clamp(0, n - 1)
            }
        };
        y.into_iter().all(|y| {
            let row = place(y, self.height) * self.width;
            x.clone()
                .all(|x| self.visible[(row + place(x, self.width)) as usize])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_triangles_far_from_holes_are_whole() {
        // 128 x 128, invisible from x = 96.
        let rgba = (0..128 * 128)
            .flat_map(|i| [0, 0, 0, if i % 128 < 96 { 255 } else { 0 }])
            .collect();
        let texture = Texture {
            width: 128,
            height: 128,
            rgba,
            repeat: false,
        };
        let model = Model {
            textures: vec![texture],
            ..Model::default()
        };
        let m = Material {
            alpha: Alpha::Mask,
            base_texture: Some(0),
            ..Material::default()
        };
        let at = |x: f32| {
            [
                Vec2::new(x, 0.4),
                Vec2::new(x + 0.1, 0.4),
                Vec2::new(x, 0.5),
            ]
        };
        let uvs = [at(0.7), at(0.3), at(0.9)].concat();
        let mut indices: Vec<u32> = (0..9).collect();
        let p = Primitive::default();
        let split = |m: &Material, changes, indices: &mut [u32]| {
            Holes::new(&model).split(&p, m, changes, indices, |i| uvs[i as usize])
        };
        let whole = split(&m, false, &mut indices);
        assert_eq!(whole, 3);
        assert_eq!(indices, [3, 4, 5, 0, 1, 2, 6, 7, 8]);
        assert_eq!(split(&m, true, &mut indices), 0, "pictures that move");
        let mut moved = m.clone();
        moved.uv[Map::Base as usize].offset.x = 0.3;
        let mut order: Vec<u32> = (0..9).collect();
        assert_eq!(
            split(&moved, false, &mut order),
            0,
            "0.3 lies at the hole now"
        );
        moved.uv[Map::Base as usize].offset.x = -0.3;
        assert_eq!(
            split(&moved, false, &mut order),
            6,
            "0.7 and 0.9 do not any more"
        );
        let faded = Material {
            base_color: glam::Vec4::splat(0.5),
            ..m
        };
        assert_eq!(split(&faded, false, &mut indices), 0);
    }
}
