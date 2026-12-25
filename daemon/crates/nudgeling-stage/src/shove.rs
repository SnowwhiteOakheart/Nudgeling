//! Moves the mouse pointer with the hand: a gentle push aside, or a fling to
//! the edge of the screen. Whatever the user does with the mouse meanwhile adds
//! to it, and it never pulls at the pointer while a button is down (that would
//! drag something along) or while it is elsewhere.

use glam::{Vec2, vec2};

/// How the hand moves the pointer.
#[derive(Debug, Clone, Copy)]
struct Swing {
    /// The hand needs this long to get there (s).
    reaches: f32,
    /// So long the pointer moves.
    moves: f32,
    /// The higher, the faster at first.
    power: i32,
}

const GENTLE: Swing = Swing {
    reaches: 0.2,
    moves: 0.4,
    power: 2,
};
const FLING: Swing = Swing {
    reaches: 0.34,
    moves: 0.4,
    power: 3,
};
/// How far a gentle push goes, compared to the height of the figure.
const FAR: Vec2 = vec2(0.34, -0.05);

/// Where a fling goes (desktop pixels).
#[derive(Debug, Clone, Copy)]
pub struct Flight {
    pub to: Vec2,
    /// It stays between these corners: on its screen.
    pub within: (Vec2, Vec2),
}

#[derive(Debug, Default)]
pub struct Shove {
    running: Option<Running>,
}

#[derive(Debug)]
struct Running {
    swing: Swing,
    time: f32,
    /// Whole way in pixels.
    way: Vec2,
    flight: Option<Flight>,
    done: Vec2,
}

impl Shove {
    /// A gentle push. `side`: -1 to the left, 1 to the right.
    pub fn push(&mut self, side: f32, height_px: f32) {
        self.start(GENTLE, vec2(side, 1.0) * FAR * height_px, None);
    }

    /// Flings it to the end of the `flight`, from wherever the hand catches it.
    pub fn fling(&mut self, flight: Flight) {
        self.start(FLING, Vec2::ZERO, Some(flight));
    }

    fn start(&mut self, swing: Swing, way: Vec2, flight: Option<Flight>) {
        self.running = Some(Running {
            swing,
            time: 0.0,
            way,
            flight,
            done: Vec2::ZERO,
        });
    }

    /// Where the pointer, now `at`, has to go in this frame. `on_figure` counts until the hand has caught it, `is_held` (a button is
    /// down) always.
    pub fn update(&mut self, delta: f32, at: Vec2, on_figure: bool, is_held: bool) -> Option<Vec2> {
        let run = self.running.as_mut()?;
        run.time += delta;
        let share = ((run.time - run.swing.reaches) / run.swing.moves).clamp(0.0, 1.0);
        if share <= 0.0 {
            return None;
        }
        if is_held || (!on_figure && run.done == Vec2::ZERO) {
            self.running = None;
            return None;
        }
        if let Some(flight) = run.flight
            && run.done == Vec2::ZERO
        {
            run.way = flight.to - at;
        }
        // Fast at first, then it rolls to a stop.
        let there = (run.way * (1.0 - (1.0 - share).powi(run.swing.power))).round();
        let step = there - run.done;
        run.done = there;
        let to = match run.flight {
            Some(Flight { within, .. }) => (at + step).clamp(within.0, within.1),
            None => at + step,
        };
        if share >= 1.0 {
            self.running = None;
        }
        (step != Vec2::ZERO).then_some(to)
    }

    pub fn stop(&mut self) {
        self.running = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(mut shove: Shove, on: impl Fn(usize) -> bool, held: impl Fn(usize) -> bool) -> Vec2 {
        (0..60).fold(Vec2::ZERO, |at, i| {
            shove.update(1.0 / 60.0, at, on(i), held(i)).unwrap_or(at)
        })
    }

    fn push(side: f32) -> Shove {
        let mut shove = Shove::default();
        shove.push(side, 300.0);
        shove
    }

    #[test]
    fn pushes_to_its_side_and_stops() {
        let never = |_| false;
        assert_eq!(moved(push(1.0), |_| true, never), vec2(102.0, -15.0));
        assert_eq!(moved(push(-1.0), |_| true, never), vec2(-102.0, -15.0));
        // Once caught it slides off the figure.
        assert_eq!(moved(push(1.0), |i| i < 15, never), vec2(102.0, -15.0));
        assert_eq!(moved(push(1.0), |i| i < 5, never), Vec2::ZERO, "gone");
    }

    #[test]
    fn lets_go_when_a_button_goes_down() {
        let way = vec2(-900.0, -40.0);
        let fling = || {
            let mut shove = Shove::default();
            shove.fling(Flight {
                to: way,
                within: (way, vec2(500.0, 500.0)),
            });
            shove
        };
        assert_eq!(moved(fling(), |_| true, |_| false), way);
        assert_eq!(moved(fling(), |_| true, |_| true), Vec2::ZERO);
        let part = moved(fling(), |_| true, |i| i > 25);
        assert!(part.x < 0.0 && part.x > way.x, "{part}");
    }
}
