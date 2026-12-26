//! Geometry primitives shared by the protocol and the desktop adapters.

use serde::{Deserialize, Serialize};

/// Opaque, OS-specific window identifier.
///
/// * Windows: the `HWND` value.
/// * Hyprland: the client address (`0x...`) parsed as integer.
/// * Other backends: backend-defined stable id.
///
/// Serialized as a plain JSON number. Values fit into a signed 64-bit integer
/// on all supported platforms, which keeps them lossless in GDScript `int`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WindowId(pub u64);

impl WindowId {
    /// No window but the floor: the avatar names it as its seat while it lies
    /// there.
    pub const FLOOR: Self = Self(0);
}

impl std::fmt::Display for WindowId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:x}", self.0)
    }
}

/// A point in physical desktop pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ScreenPoint {
    /// Horizontal position, grows to the right.
    pub x: i32,
    /// Vertical position, grows downwards.
    pub y: i32,
}

impl ScreenPoint {
    /// Creates a new point.
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Returns this point translated by `(dx, dy)` (saturating).
    #[must_use]
    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x.saturating_add(dx),
            y: self.y.saturating_add(dy),
        }
    }
}

/// An axis-aligned rectangle in physical desktop pixels.
///
/// For windows this is the **visible frame** (without invisible resize
/// borders/drop shadows), i.e. exactly where the avatar's hands should touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ScreenRect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width in pixels (non-negative).
    pub width: i32,
    /// Height in pixels (non-negative).
    pub height: i32,
}

impl ScreenRect {
    /// Creates a new rectangle.
    #[must_use]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Top-left corner.
    #[must_use]
    pub const fn origin(&self) -> ScreenPoint {
        ScreenPoint::new(self.x, self.y)
    }

    /// Right edge (exclusive).
    #[must_use]
    pub const fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// Bottom edge (exclusive).
    #[must_use]
    pub const fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Returns `true` if the rectangle has no area.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Returns a copy moved so that its top-left corner is at `origin`.
    #[must_use]
    pub const fn with_origin(self, origin: ScreenPoint) -> Self {
        Self {
            x: origin.x,
            y: origin.y,
            ..self
        }
    }

    /// Returns `true` if `self` fully covers `other`.
    #[must_use]
    pub const fn contains_rect(&self, other: &ScreenRect) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.right() >= other.right()
            && self.bottom() >= other.bottom()
    }
}

/// Horizontal movement direction of a window interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalDirection {
    /// Towards smaller x.
    Left,
    /// Towards larger x.
    Right,
}

impl HorizontalDirection {
    /// `-1` for left, `+1` for right.
    #[must_use]
    pub const fn sign(self) -> i32 {
        match self {
            Self::Left => -1,
            Self::Right => 1,
        }
    }

    /// The opposite direction.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_edges_and_containment() {
        let outer = ScreenRect::new(0, 0, 1920, 1080);
        let inner = ScreenRect::new(100, 100, 200, 100);
        assert_eq!(inner.right(), 300);
        assert_eq!(inner.bottom(), 200);
        assert!(outer.contains_rect(&inner));
        assert!(!inner.contains_rect(&outer));
        assert!(ScreenRect::new(0, 0, 0, 10).is_empty());
    }

    #[test]
    fn direction_sign() {
        assert_eq!(HorizontalDirection::Left.sign(), -1);
        assert_eq!(
            HorizontalDirection::Right.opposite(),
            HorizontalDirection::Left
        );
    }
}
