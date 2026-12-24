//! A coarse picture of what the figure covers in the stage window: one bit per
//! cell of 8 px.

use glam::Vec2;

use crate::geom::Rect;

const CELL: f32 = 8.0;
const WORD: usize = 64;

#[derive(Debug, Clone)]
pub struct ClickMask {
    /// Words per row.
    words: usize,
    rows: usize,
    bits: Vec<u64>,
}

impl ClickMask {
    /// For a window of `size` pixels.
    #[must_use]
    pub fn new(size: Vec2) -> Self {
        let cells = (size / CELL).ceil().max(Vec2::ZERO);
        let (words, rows) = ((cells.x as usize).div_ceil(WORD), cells.y as usize);
        Self {
            words,
            rows,
            bits: vec![0; words * rows],
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bits.iter().all(|w| *w == 0)
    }

    #[must_use]
    pub fn contains(&self, at: Vec2) -> bool {
        let cell = (at / CELL).floor();
        if cell.cmplt(Vec2::ZERO).any() {
            return false;
        }
        let (x, y) = (cell.x as usize, cell.y as usize);
        x < self.words * WORD
            && y < self.rows
            && self.bits[y * self.words + x / WORD] >> (x % WORD) & 1 == 1
    }

    pub fn add_rect(&mut self, rect: Rect) {
        let from = (rect.min.y / CELL).floor().max(0.0) as usize;
        let to = ((rect.max.y / CELL).ceil().max(0.0) as usize).min(self.rows);
        for y in from..to {
            self.add_span(y, rect.min.x, rect.max.x);
        }
    }

    /// Every cell that the convex hull of `points` touches.
    pub fn add_hull(&mut self, points: &[Vec2]) {
        let hull = convex_hull(points);
        if hull.len() < 2 || self.rows == 0 {
            return;
        }
        let bounds = Rect::around(hull.iter().copied());
        if bounds.max.y < 0.0 || bounds.min.y >= self.rows as f32 * CELL {
            return;
        }
        let row = |y: f32| ((y / CELL).floor().max(0.0) as usize).min(self.rows - 1);
        let (first, last) = (row(bounds.min.y), row(bounds.max.y));
        let mut spans = vec![(f32::INFINITY, f32::NEG_INFINITY); last - first + 1];
        for (i, a) in hull.iter().enumerate() {
            let b = &hull[(i + 1) % hull.len()];
            let (a, b) = if a.y > b.y { (b, a) } else { (a, b) };
            if b.y < 0.0 || a.y >= self.rows as f32 * CELL {
                continue;
            }
            let slope = if b.y - a.y > 0.001 {
                (b.x - a.x) / (b.y - a.y)
            } else {
                0.0
            };
            for y in row(a.y)..=row(b.y) {
                let x1 = a.x + ((y as f32 * CELL).max(a.y) - a.y) * slope;
                let x2 = if slope == 0.0 {
                    b.x
                } else {
                    a.x + (((y + 1) as f32 * CELL).min(b.y) - a.y) * slope
                };
                let span = &mut spans[y - first];
                *span = (span.0.min(x1).min(x2), span.1.max(x1).max(x2));
            }
        }
        for (i, (left, right)) in spans.into_iter().enumerate() {
            if left <= right {
                self.add_span(first + i, left, right);
            }
        }
    }

    fn add_span(&mut self, y: usize, from_px: f32, to_px: f32) {
        let to = (to_px / CELL).floor();
        if to < 0.0 || self.words == 0 {
            return;
        }
        let from = (from_px / CELL).floor().max(0.0) as usize;
        let to = (to as usize).min(self.words * WORD - 1);
        for x in from..=to {
            self.bits[y * self.words + x / WORD] |= 1 << (x % WORD);
        }
    }

    /// The same with one cell more on every side.
    #[must_use]
    pub fn grown(&self) -> Self {
        let mut wider = self.clone();
        for y in 0..self.rows {
            for w in 0..self.words {
                let at = y * self.words + w;
                let word = self.bits[at];
                if word == 0 {
                    continue;
                }
                wider.bits[at] |= word << 1 | word >> 1;
                if w > 0 {
                    wider.bits[at - 1] |= word << (WORD - 1);
                }
                if w + 1 < self.words {
                    wider.bits[at + 1] |= word >> (WORD - 1);
                }
                if y > 0 {
                    wider.bits[at - self.words] |= word;
                }
                if y + 1 < self.rows {
                    wider.bits[at + self.words] |= word;
                }
            }
        }
        wider
    }
}

/// Andrew's monotone chain.
fn convex_hull(points: &[Vec2]) -> Vec<Vec2> {
    let mut sorted: Vec<Vec2> = points.iter().copied().filter(|p| p.is_finite()).collect();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut chain: Vec<Vec2> = Vec::new();
        for p in points {
            while let [.., a, b] = chain[..] {
                if (b - a).perp_dot(p - a) > 0.0 {
                    break;
                }
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        chain
    };
    let mut hull = half(&mut sorted.iter().copied());
    hull.extend(half(&mut sorted.iter().rev().copied()));
    hull
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    fn hull(mask: &mut ClickMask, points: &[(f32, f32)]) {
        mask.add_hull(&points.iter().map(|p| Vec2::from(*p)).collect::<Vec<_>>());
    }

    #[test]
    fn covers_the_figure_and_nothing_between() {
        // Spread wings, the body below and a feather that touches nothing.
        let mut body = ClickMask::new(vec2(892.0, 768.0));
        assert!(body.is_empty());
        hull(
            &mut body,
            &[
                (400.0, 200.0),
                (480.0, 600.0),
                (480.0, 200.0),
                (400.0, 600.0),
                (440.0, 300.0),
            ],
        );
        hull(&mut body, &[(410.0, 300.0), (200.0, 100.0), (240.0, 80.0)]);
        hull(&mut body, &[(470.0, 300.0), (680.0, 100.0), (640.0, 80.0)]);
        hull(&mut body, &[(700.0, 60.0), (720.0, 60.0), (720.0, 90.0)]);
        for inside in [
            (440.0, 400.0),
            (225.0, 100.0),
            (655.0, 100.0),
            (330.0, 210.0),
            (715.0, 70.0),
        ] {
            assert!(body.contains(inside.into()), "covered at {inside:?}");
        }
        for free in [
            (300.0, 400.0),
            (580.0, 400.0),
            (440.0, 100.0),
            (210.0, 300.0),
        ] {
            assert!(!body.grown().contains(free.into()), "free at {free:?}");
        }
        assert!(!body.contains(vec2(490.0, 500.0)) && body.grown().contains(vec2(490.0, 500.0)));
    }

    #[test]
    fn is_cut_off_at_the_border() {
        let mut edge = ClickMask::new(vec2(892.0, 768.0));
        hull(
            &mut edge,
            &[(-50.0, -50.0), (900.0, -50.0), (900.0, 20.0), (-50.0, 20.0)],
        );
        assert!(edge.contains(vec2(5.0, 5.0)) && edge.contains(vec2(885.0, 5.0)));
        assert!(!edge.contains(vec2(400.0, 40.0)) && !edge.contains(vec2(-5.0, 5.0)));
        hull(&mut edge, &[(10.0, 900.0), (20.0, 900.0), (20.0, 950.0)]);
        assert!(!edge.contains(vec2(15.0, 765.0)), "nothing from outside");
        edge.add_rect(Rect::new(500.0, 100.0, 30.0, 30.0));
        // Across the border of two words (512 px).
        assert!(edge.contains(vec2(505.0, 110.0)) && edge.contains(vec2(525.0, 110.0)));
        assert!(!edge.contains(vec2(545.0, 110.0)));
    }
}
