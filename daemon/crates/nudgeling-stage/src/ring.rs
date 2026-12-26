//! The ring around the figure, opened with a right or a middle click:
//! when it goes away by itself. The UI draws it and says what was chosen.

use glam::Vec2;

use crate::geom::Rect;

/// So long it stays without the pointer (s).
pub const PATIENCE_S: f32 = 8.0;
/// And so long after something was written in it (s).
pub const WRITING_S: f32 = 45.0;
/// The pointer is still at it this far beside a button (pixels).
const NEAR: f32 = 24.0;

#[derive(Debug, Default)]
pub struct Ring {
    /// Time left without the pointer; `None` while it is closed.
    left: Option<f32>,
}

impl Ring {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.left.is_some()
    }

    pub const fn open(&mut self) {
        self.left = Some(PATIENCE_S);
    }

    /// Somebody writes in it.
    pub const fn used(&mut self) {
        if self.left.is_some() {
            self.left = Some(WRITING_S);
        }
    }

    /// Returns whether it was open.
    pub const fn close(&mut self) -> bool {
        self.left.take().is_some()
    }

    /// Returns whether it closes now, as the pointer left it too long.
    pub fn update(&mut self, delta: f32, is_near: bool) -> bool {
        let Some(left) = &mut self.left else {
            return false;
        };
        *left = if is_near {
            left.max(PATIENCE_S)
        } else {
            *left - delta
        };
        *left <= 0.0 && self.close()
    }

    /// Whether `at` is on or just beside one of the `buttons`.
    #[must_use]
    pub fn is_at(at: Vec2, buttons: &[Rect]) -> bool {
        buttons.iter().any(|r| {
            let wide = Vec2::splat(NEAR);
            let around = Rect {
                min: r.min - wide,
                max: r.max + wide,
            };
            at.cmpge(around.min).all() && at.cmple(around.max).all()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_away_without_the_pointer() {
        let mut ring = Ring::default();
        assert!(!ring.update(100.0, false), "closed");
        ring.open();
        assert!(!ring.update(PATIENCE_S - 1.0, false));
        assert!(!ring.update(0.1, true), "the pointer came back");
        assert!(!ring.update(PATIENCE_S - 1.0, false));
        assert!(ring.update(1.5, false));
        assert!(!ring.is_open());
        ring.used();
        assert!(!ring.is_open(), "does not open it");
        ring.open();
        ring.used();
        assert!(
            !ring.update(WRITING_S - 1.0, false),
            "thinks about the words"
        );
        assert!(ring.update(1.5, false));
    }
}
