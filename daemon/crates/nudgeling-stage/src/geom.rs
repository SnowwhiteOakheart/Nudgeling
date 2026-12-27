//! Small pieces of geometry and chance that everything here uses.

use glam::Vec2;
use nudgeling_protocol::{ScreenPoint, ScreenRect};

/// Rectangle in pixels, y grows downwards.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    #[must_use]
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self::at(Vec2::new(x, y), Vec2::new(width, height))
    }

    #[must_use]
    pub fn at(min: Vec2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }

    #[must_use]
    pub fn around(points: impl IntoIterator<Item = Vec2>) -> Self {
        let mut all = points.into_iter();
        let first = all.next().unwrap_or_default();
        all.fold(
            Self {
                min: first,
                max: first,
            },
            |r, p| Self {
                min: r.min.min(p),
                max: r.max.max(p),
            },
        )
    }

    #[must_use]
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    #[must_use]
    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Right and lower edge do not belong to it.
    #[must_use]
    pub fn contains(&self, p: Vec2) -> bool {
        p.cmpge(self.min).all() && p.cmplt(self.max).all()
    }

    #[must_use]
    pub fn encloses(&self, other: &Self) -> bool {
        other.min.cmpge(self.min).all() && other.max.cmple(self.max).all()
    }

    /// The smallest area with both in it.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    #[must_use]
    pub fn grow(&self, by: f32) -> Self {
        Self {
            min: self.min - by,
            max: self.max + by,
        }
    }

    /// Empty where they do not touch.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Self {
        let min = self.min.max(other.min);
        let max = self.max.min(other.max);
        if min.cmplt(max).all() {
            Self { min, max }
        } else {
            Self::default()
        }
    }

    #[must_use]
    pub fn moved(&self, by: Vec2) -> Self {
        Self {
            min: self.min + by,
            max: self.max + by,
        }
    }

    /// Whole pixels, cut off.
    #[must_use]
    pub fn to_screen(&self) -> ScreenRect {
        let size = self.size();
        ScreenRect::new(
            self.min.x as i32,
            self.min.y as i32,
            size.x as i32,
            size.y as i32,
        )
    }
}

impl From<ScreenRect> for Rect {
    fn from(r: ScreenRect) -> Self {
        Self::new(r.x as f32, r.y as f32, r.width as f32, r.height as f32)
    }
}

#[must_use]
pub fn to_point(p: Vec2) -> ScreenPoint {
    ScreenPoint::new(p.x.round() as i32, p.y.round() as i32)
}

#[must_use]
pub fn from_point(p: ScreenPoint) -> Vec2 {
    Vec2::new(p.x as f32, p.y as f32)
}

/// 0 at `from`, 1 at `to`, eased.
#[must_use]
pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[must_use]
pub fn lerp(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// `from` a step of `by` closer to `to`, not beyond it.
#[must_use]
pub fn move_toward(from: f32, to: f32, by: f32) -> f32 {
    if (to - from).abs() <= by {
        to
    } else {
        from + (to - from).signum() * by
    }
}

/// Share of the way to go in `delta` seconds when following at `rate` (1/s).
#[must_use]
pub fn follow(rate: f32, delta: f32) -> f32 {
    1.0 - (-rate * delta).exp()
}

/// -1, 0 or 1.
#[must_use]
pub fn sign(x: f32) -> f32 {
    if x == 0.0 { 0.0 } else { x.signum() }
}

/// Chance for small things; not for secrets.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        Self::new(getrandom::u64().unwrap_or(1))
    }
}

impl Rng {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// `SplitMix64`.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `0.0..1.0`.
    pub fn share(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1_u32 << 24) as f32
    }

    pub fn range(&mut self, from: f32, to: f32) -> f32 {
        lerp(from, to, self.share())
    }

    /// Index below `count`.
    pub fn pick(&mut self, count: usize) -> usize {
        (self.next() >> 33) as usize % count.max(1)
    }
}
