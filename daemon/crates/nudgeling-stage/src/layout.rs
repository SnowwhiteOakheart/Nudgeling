//! The monitors the figure can use: where they are, where their floor is and
//! which ones it can walk between. Pure geometry in desktop pixels.
//!
//! Two monitors are neighbours if they touch side by side. Their floors may
//! differ: the step between them is a short ramp on the monitor with the
//! deeper floor, because only there the figure stays visible on the way.

use glam::Vec2;
use nudgeling_protocol::ScreenRect;

use crate::geom::{Rect, lerp, smoothstep};

/// Monitors this close (px) count as touching.
const TOUCH_PX: i32 = 8;
/// Shortest and longest ramp between two floors.
const RAMP_MIN: f32 = 60.0;
const RAMP_MAX: f32 = 320.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];

    /// -1 or 1.
    #[must_use]
    pub const fn sign(self) -> f32 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub rect: ScreenRect,
    /// Floor line (top edge of the taskbar), desktop y.
    pub floor: f32,
}

/// Never empty: the first screen is the figure's home.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    screens: Vec<Screen>,
}

impl Layout {
    /// `None` without a screen.
    #[must_use]
    pub fn new(screens: Vec<Screen>) -> Option<Self> {
        (!screens.is_empty()).then_some(Self { screens })
    }

    #[must_use]
    pub fn one(screen: Screen) -> Self {
        Self {
            screens: vec![screen],
        }
    }

    #[must_use]
    pub fn screens(&self) -> &[Screen] {
        &self.screens
    }

    #[must_use]
    pub fn home(&self) -> Screen {
        self.screens[0]
    }

    /// Smallest rect around all monitors.
    #[must_use]
    pub fn bounds(&self) -> ScreenRect {
        let home = self.home().rect;
        self.screens.iter().fold(home, |all, s| {
            let (x, y) = (all.x.min(s.rect.x), all.y.min(s.rect.y));
            ScreenRect::new(
                x,
                y,
                all.right().max(s.rect.right()) - x,
                all.bottom().max(s.rect.bottom()) - y,
            )
        })
    }

    /// Monitor that shows `p`, or the closest one.
    #[must_use]
    pub fn index_at(&self, p: Vec2) -> usize {
        let mut best = (0, f32::INFINITY);
        for (i, screen) in self.screens.iter().enumerate() {
            let rect = Rect::from(screen.rect);
            if rect.contains(p) {
                return i;
            }
            let distance = p.distance_squared(p.clamp(rect.min, rect.max));
            if distance < best.1 {
                best = (i, distance);
            }
        }
        best.0
    }

    #[must_use]
    pub fn screen_at(&self, p: Vec2) -> Rect {
        self.screens[self.index_at(p)].rect.into()
    }

    #[must_use]
    pub fn floor_at(&self, p: Vec2) -> f32 {
        self.screens[self.index_at(p)].floor
    }

    #[must_use]
    pub fn neighbour(&self, index: usize, side: Side) -> Option<usize> {
        let own = self.screens[index].rect;
        let mut best = (None, 0);
        for (i, screen) in self.screens.iter().enumerate() {
            let other = screen.rect;
            let gap = match side {
                Side::Right => other.x - own.right(),
                Side::Left => own.x - other.right(),
            };
            if i == index || gap.abs() > TOUCH_PX {
                continue;
            }
            let overlap = own.bottom().min(other.bottom()) - own.y.max(other.y);
            if overlap > best.1 {
                best = (Some(i), overlap);
            }
        }
        best.0
    }

    /// Monitors one can walk between from `index`, left to right.
    #[must_use]
    pub fn walkway(&self, index: usize) -> Vec<usize> {
        let mut chain = vec![index];
        for side in Side::BOTH {
            let mut next = self.neighbour(index, side);
            while let Some(i) = next.filter(|i| !chain.contains(i)) {
                match side {
                    Side::Left => chain.insert(0, i),
                    Side::Right => chain.push(i),
                }
                next = self.neighbour(i, side);
            }
        }
        chain
    }

    #[must_use]
    pub fn can_walk(&self, from: Vec2, to: Vec2) -> bool {
        self.walkway(self.index_at(from))
            .contains(&self.index_at(to))
    }

    /// Closest x to `x` one can walk to from `from`, `margin` away from the ends.
    #[must_use]
    pub fn walkable_x(&self, from: Vec2, x: f32, margin: f32) -> f32 {
        let chain = self.walkway(self.index_at(from));
        let (first, last) = (chain[0], chain[chain.len() - 1]);
        let left = self.screens[first].rect.x as f32 + margin;
        let right = self.screens[last].rect.right() as f32 - margin;
        x.clamp(left, right.max(left))
    }

    /// Height of the feet at `x` while walking on the walkway of monitor
    /// `index`: the floor of the monitor at `x`, with ramps where two floors meet.
    #[must_use]
    pub fn walk_height(&self, index: usize, x: f32) -> f32 {
        let chain = self.walkway(index);
        let at = chain
            .iter()
            .copied()
            .find(|i| x < self.screens[*i].rect.right() as f32)
            .unwrap_or(chain[chain.len() - 1]);
        let own = self.screens[at].floor;
        let mut height = own;
        for side in Side::BOTH {
            let Some(floor) = self
                .neighbour(at, side)
                .map(|i| self.screens[i].floor)
                .filter(|f| *f < own)
            else {
                continue;
            };
            let rect = self.screens[at].rect;
            let edge = match side {
                Side::Right => rect.right(),
                Side::Left => rect.x,
            } as f32;
            let ramp = ((own - floor) * 0.6).clamp(RAMP_MIN, RAMP_MAX);
            let share = (1.0 - (edge - x).abs() / ramp).clamp(0.0, 1.0);
            height = height.min(lerp(own, floor, smoothstep(0.0, 1.0, share)));
        }
        height
    }

    /// How far furniture that covers `area` around `p` can move if it is asked
    /// to go `by` pixels to the right: it stays on the monitors beside each other
    /// whose floor is at the same height. What sticks out already may only come
    /// back.
    #[must_use]
    pub fn slides_by(&self, p: Vec2, area: &Rect, by: f32) -> f32 {
        let own = self.index_at(p);
        let is_level = |i: usize| (self.screens[i].floor - self.screens[own].floor).abs() < 1.0;
        let chain = self.walkway(own);
        let at = chain.iter().position(|i| *i == own).unwrap_or(0);
        let last = (chain[at..].iter().take_while(|i| is_level(**i)).last()).map_or(own, |i| *i);
        let first = (chain[..=at].iter().rev())
            .take_while(|i| is_level(**i))
            .last()
            .map_or(own, |i| *i);
        let left = self.screens[first].rect.x as f32 - area.min.x;
        let right = self.screens[last].rect.right() as f32 - area.max.x;
        by.clamp(left.min(0.0), right.max(0.0))
    }

    /// Area in which something at `p` can move sideways: its monitor, widened
    /// over neighbours that are visible at that height too.
    #[must_use]
    pub fn free_area(&self, p: Vec2) -> Rect {
        let index = self.index_at(p);
        let mut area = Rect::from(self.screens[index].rect);
        let y = p.y.clamp(area.min.y, area.max.y);
        for side in Side::BOTH {
            let mut at = index;
            for _ in 0..self.screens.len() {
                let Some(next) = self.neighbour(at, side) else {
                    break;
                };
                let rect = Rect::from(self.screens[next].rect);
                if y < rect.min.y || y > rect.max.y {
                    break;
                }
                area.min.x = area.min.x.min(rect.min.x);
                area.max.x = area.max.x.max(rect.max.x);
                at = next;
            }
        }
        area
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::two_screens;
    use glam::vec2;

    #[test]
    fn neighbours_floors_and_ramps() {
        let two = two_screens();
        assert_eq!(two.bounds(), ScreenRect::new(-2400, 0, 4960, 1600));
        assert_eq!((two.walkway(0), two.walkway(1)), (vec![1, 0], vec![1, 0]));
        assert_eq!(two.floor_at(vec2(-100.0, 1200.0)), 1290.0);
        assert_eq!(two.floor_at(vec2(100.0, 1200.0)), 1540.0);
        assert_eq!(two.walk_height(0, -1.0), 1290.0);
        assert_eq!(two.walk_height(1, 1000.0), 1540.0);
        let mut last = 1290.0;
        for x in -300..600 {
            let x = x as f32;
            let y = two.walk_height(0, x);
            assert!(
                y <= two.floor_at(vec2(x, y)) + 0.01,
                "ramp stays above the floor at {x}"
            );
            assert!((y - last).abs() < 6.0, "a ramp, not a jump at {x}");
            last = y;
        }
        assert_eq!(two.walkable_x(vec2(100.0, 1540.0), -9000.0, 40.0), -2360.0);
        assert_eq!(
            two.free_area(vec2(100.0, 500.0)),
            Rect::new(-2400.0, 0.0, 4960.0, 1600.0)
        );
        assert_eq!(
            two.free_area(vec2(100.0, 1500.0)).min.x,
            0.0,
            "no way below the smaller monitor"
        );
    }

    #[test]
    fn furniture_stays_on_its_floor() {
        let screen = |x, floor| Screen {
            rect: ScreenRect::new(x, 0, 1000, 800),
            floor,
        };
        // The third floor is lower.
        let three = Layout::new(vec![
            screen(0, 760.0),
            screen(1000, 760.0),
            screen(2000, 780.0),
        ])
        .expect("screens");
        let (at, sofa) = (vec2(500.0, 760.0), Rect::new(400.0, 600.0, 200.0, 160.0));
        assert_eq!(three.slides_by(at, &sofa, 50.0), 50.0);
        assert_eq!(three.slides_by(at, &sofa, -900.0), -400.0);
        assert_eq!(three.slides_by(at, &sofa, 5000.0), 1400.0);
        let low = Rect::new(2400.0, 600.0, 200.0, 160.0);
        assert_eq!(three.slides_by(vec2(2500.0, 780.0), &low, -5000.0), -400.0);
        // Half outside it can only come back.
        let out = Rect::new(-50.0, 600.0, 200.0, 160.0);
        assert_eq!(three.slides_by(at, &out, -10.0), 0.0);
        assert_eq!(three.slides_by(at, &out, 80.0), 80.0);
    }

    #[test]
    fn stacked_monitors_are_no_walkway() {
        let screen = |x, y, floor| Screen {
            rect: ScreenRect::new(x, y, 1000, 800),
            floor,
        };
        let apart = Layout::new(vec![
            screen(0, 0, 760.0),
            screen(0, 800, 1560.0),
            screen(1000, 900, 1660.0),
        ])
        .expect("screens");
        assert_eq!(apart.walkway(0), [0]);
        assert_eq!(apart.walkway(1), [1, 2]);
        assert!(!apart.can_walk(vec2(500.0, 760.0), vec2(500.0, 1560.0)));
        assert_ne!(
            apart.index_at(vec2(1500.0, 300.0)),
            1,
            "gaps belong to a neighbour"
        );
        assert!(Layout::new(Vec::new()).is_none());
    }
}
