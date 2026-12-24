//! The body while the user carries or drops it: feet in desktop pixels,
//! thrown with the speed of the mouse, falling onto the desktop floor.

use glam::Vec2;

use crate::geom::{Rect, follow};

const GRAVITY: f32 = 2600.0;
const MAX_FALL: f32 = 2400.0;
const MAX_THROW: f32 = 1800.0;
const AIR_DRAG: f32 = 0.6;
/// The feet keep this distance from the screen's left and right border.
pub const SIDE_MARGIN: f32 = 40.0;
/// How quickly the throw speed follows the mouse (1/s).
const VELOCITY_FOLLOW: f32 = 18.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct CarryPhysics {
    pub feet: Vec2,
    pub velocity: Vec2,
    /// Highest point since the last drop (desktop y).
    pub drop_from: f32,
}

impl CarryPhysics {
    /// Follows the mouse while held.
    pub fn hold(&mut self, target: Vec2, area: Rect, floor_y: f32, delta: f32) {
        let before = self.feet;
        self.feet = Vec2::new(
            clamp_x(target.x, area),
            target.y.min(floor_y).max(area.min.y),
        );
        if delta > 0.0 {
            let speed = (self.feet - before) / delta;
            self.velocity = self
                .velocity
                .lerp(speed, follow(VELOCITY_FOLLOW, delta))
                .clamp_length_max(MAX_THROW);
        }
        self.drop_from = self.feet.y;
    }

    /// One step of free fall; true when the feet reach the floor.
    pub fn fall(&mut self, area: Rect, floor_y: f32, delta: f32) -> bool {
        self.velocity.y = (self.velocity.y + GRAVITY * delta).min(MAX_FALL);
        self.velocity.x *= (1.0 - AIR_DRAG).powf(delta);
        self.feet += self.velocity * delta;
        self.feet.x = clamp_x(self.feet.x, area);
        self.drop_from = self.drop_from.min(self.feet.y);
        if self.feet.y < floor_y {
            return false;
        }
        self.feet.y = floor_y;
        self.velocity = Vec2::ZERO;
        true
    }

    /// Height of the last fall in pixels.
    #[must_use]
    pub fn drop_height(&self) -> f32 {
        (self.feet.y - self.drop_from).max(0.0)
    }
}

fn clamp_x(x: f32, area: Rect) -> f32 {
    x.min(area.max.x - SIDE_MARGIN)
        .max(area.min.x + SIDE_MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    #[test]
    fn is_thrown_and_lands() {
        let area = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let mut body = CarryPhysics {
            feet: vec2(900.0, 1000.0),
            ..Default::default()
        };
        for i in 0..30 {
            body.hold(
                vec2(900.0 + i as f32 * 10.0, 500.0),
                area,
                1040.0,
                1.0 / 60.0,
            );
        }
        assert!(body.velocity.x > 400.0, "a drag gives it a throw speed");
        let steps = (0..600)
            .take_while(|_| !body.fall(area, 1040.0, 1.0 / 60.0))
            .count();
        assert!(
            steps < 120 && body.feet.y == 1040.0,
            "lands within two seconds"
        );
        assert!(
            body.feet.x > 1190.0 && body.feet.x <= 1880.0,
            "flies on, but stays on screen"
        );
        assert!(body.drop_height() >= 540.0, "measures the fall");
        body.hold(vec2(-500.0, 3000.0), area, 1040.0, 1.0 / 60.0);
        assert_eq!(
            body.feet,
            vec2(SIDE_MARGIN, 1040.0),
            "cannot be dragged off the screen"
        );
    }
}
