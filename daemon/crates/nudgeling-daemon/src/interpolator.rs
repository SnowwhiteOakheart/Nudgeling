//! Time-based window movement interpolator (default 60 Hz).
//!
//! The position is a pure function of *elapsed wall time*, never of the tick
//! count, so timer jitter (Windows' ~15.6 ms default resolution, scheduler
//! hiccups) cannot change the overall speed; late ticks are skipped instead
//! of bunched up. Every tick moves the real OS window and reports a [`Tick`]
//! so the stage can glue the avatar's hands to the window edge.
//!
//! A periodic *drift check* compares the real window position with the last
//! commanded one; if they diverge (user grabbed the window, elevated window
//! silently ignoring moves) the push is aborted.

use std::time::Duration;

use nudgeling_desktop::{DesktopAdapter, DesktopError};
use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

/// Default tick rate.
pub const DEFAULT_TICK_RATE_HZ: u32 = 60;
/// Check the real window position every N ticks.
const DRIFT_CHECK_EVERY: u32 = 6;
/// Minimum drift tolerance in pixels.
const MIN_DRIFT_TOLERANCE_PX: f32 = 48.0;

/// Progress curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Easing {
    /// Constant speed.
    Linear,
    /// Smooth start and stop (cubic Hermite).
    SmoothStep,
    /// Heavy object: smooth start/stop plus `effort`-scaled surges, like
    /// repeated shoves. Monotonic (never moves backwards).
    Struggle {
        /// `0..=1`
        effort: f32,
    },
}

const SURGES: f32 = 3.0;

impl Easing {
    /// Maps linear time `t ∈ [0,1]` to progress `∈ [0,1]` with exact endpoints.
    #[must_use]
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let smooth = |x: f32| x * x * (3.0 - 2.0 * x);
        match self {
            Self::Linear => t,
            Self::SmoothStep => smooth(t),
            Self::Struggle { effort } => {
                // t - a·sin(2πkt)/(2πk) has derivative 1 - a·cos(2πkt) ≥ 0
                // for a ≤ 1 and equals t at both ends for integer k.
                let a = effort.clamp(0.0, 1.0) * 0.85;
                let w = std::f32::consts::TAU * SURGES;
                let surged = t - a * (w * t).sin() / w;
                smooth(surged.clamp(0.0, 1.0))
            }
        }
    }
}

/// What to move, where and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PushPlan {
    /// The window is squeezed instead of moved: only the pushed edge gives way,
    /// from this rect on.
    pub squeeze: Option<ScreenRect>,
    /// The window changes its size instead: all edges go from the first rect to
    /// the second.
    pub resize: Option<(ScreenRect, ScreenRect)>,
    /// Window to move.
    pub window: WindowId,
    /// Start position (visible frame top-left).
    pub start: ScreenPoint,
    /// End position.
    pub end: ScreenPoint,
    /// Duration of the move.
    pub duration: Duration,
    /// Progress curve.
    pub easing: Easing,
    /// Tick rate in Hz (clamped to 1..=240).
    pub tick_rate_hz: u32,
}

/// Per-tick state reported to the caller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    /// Commanded window position.
    pub position: ScreenPoint,
    /// Normalized progress `0..=1`.
    pub progress: f32,
    /// Horizontal velocity (pixels/second, signed).
    pub velocity_px_per_s: f32,
}

/// How a push ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    /// Reached the end position.
    Completed {
        /// Final commanded position.
        position: ScreenPoint,
    },
    /// Cancelled via token.
    Cancelled {
        /// Last commanded position.
        position: ScreenPoint,
    },
}

/// Push failures.
#[derive(Debug, thiserror::Error)]
pub enum PushError {
    /// Desktop backend error (window gone, access denied, ...).
    #[error(transparent)]
    Desktop(#[from] DesktopError),
    /// The real window does not follow the commanded position.
    #[error("window does not follow (expected {expected:?}, actual {actual:?})")]
    WindowNotFollowing {
        /// Commanded position.
        expected: ScreenPoint,
        /// Observed position.
        actual: ScreenPoint,
    },
}

fn lerp_i32(a: i32, b: i32, t: f32) -> i32 {
    let v = f64::from(a) + (f64::from(b) - f64::from(a)) * f64::from(t);
    // Rounded and bounded by the endpoints, so the cast cannot overflow.
    #[allow(clippy::cast_possible_truncation)]
    let v = v.round() as i32;
    v
}

impl PushPlan {
    fn period(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.tick_rate_hz.clamp(1, 240)))
    }

    /// Position and progress at `elapsed` (pure function of time).
    #[must_use]
    pub fn position_at(&self, elapsed: Duration) -> (ScreenPoint, f32) {
        let t = if self.duration.is_zero() {
            1.0
        } else {
            #[allow(clippy::cast_possible_truncation)]
            let t = (elapsed.as_secs_f64() / self.duration.as_secs_f64()).min(1.0) as f32;
            t
        };
        let p = self.easing.apply(t);
        (
            ScreenPoint::new(
                lerp_i32(self.start.x, self.end.x, p),
                lerp_i32(self.start.y, self.end.y, p),
            ),
            p,
        )
    }

    /// The window when its pushed edge has come as far as `position`.
    #[must_use]
    pub fn squeezed(&self, from: ScreenRect, position: ScreenPoint) -> ScreenRect {
        let gone = position.x - self.start.x;
        let mut rect = from;
        if self.end.x > self.start.x {
            // Its left edge moves to the right.
            rect.x += gone;
            rect.width -= gone;
        } else {
            rect.width += gone;
        }
        rect
    }

    /// The window at `progress` of a change of its size.
    #[must_use]
    pub fn resized(from: ScreenRect, to: ScreenRect, progress: f32) -> ScreenRect {
        let at = |a, b| lerp_i32(a, b, progress);
        let (x, y) = (at(from.x, to.x), at(from.y, to.y));
        let (right, bottom) = (at(from.right(), to.right()), at(from.bottom(), to.bottom()));
        ScreenRect::new(x, y, right - x, bottom - y)
    }

    fn drift_tolerance(&self) -> f32 {
        let distance =
            f64::from((self.end.x - self.start.x).abs() + (self.end.y - self.start.y).abs());
        let secs = self.duration.as_secs_f64().max(0.05);
        let per_tick = distance / secs * self.period().as_secs_f64();
        // Async moves may lag a few ticks behind; allow for that.
        #[allow(clippy::cast_possible_truncation)]
        let tol = (per_tick * f64::from(DRIFT_CHECK_EVERY) * 1.5) as f32;
        tol.max(MIN_DRIFT_TOLERANCE_PX)
    }
}

/// Moves the window along `plan`, calling `on_tick` after each OS move.
///
/// # Errors
/// [`PushError`] if the backend refuses a move or the window stops following.
pub async fn run_push(
    plan: &PushPlan,
    desktop: &dyn DesktopAdapter,
    cancel: &CancellationToken,
    mut on_tick: impl FnMut(&Tick),
) -> Result<PushOutcome, PushError> {
    let mut interval = tokio::time::interval(plan.period());
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let verify = desktop.capabilities().enumerate_windows;
    let tolerance = plan.drift_tolerance();

    let started = Instant::now();
    let mut last_commanded = plan.start;
    let mut last_time = Duration::ZERO;
    let mut ticks: u32 = 0;

    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Ok(PushOutcome::Cancelled { position: last_commanded });
            }
            _ = interval.tick() => {}
        }

        let elapsed = started.elapsed().min(plan.duration);
        let (position, progress) = plan.position_at(elapsed);
        if let Some((from, to)) = plan.resize {
            let rect = PushPlan::resized(from, to, progress);
            desktop.set_window_rect(plan.window, rect)?;
        } else if position != last_commanded || ticks == 0 {
            match plan.squeeze {
                Some(from) => {
                    desktop.set_window_rect(plan.window, plan.squeezed(from, position))?
                }
                None => desktop.set_window_position(plan.window, position)?,
            }
        }

        let dt = (elapsed - last_time).as_secs_f32();
        #[allow(clippy::cast_precision_loss)]
        let velocity = if dt > 0.0 {
            (position.x - last_commanded.x) as f32 / dt
        } else {
            0.0
        };
        last_commanded = position;
        last_time = elapsed;
        ticks = ticks.wrapping_add(1);

        on_tick(&Tick {
            position,
            progress,
            velocity_px_per_s: velocity,
        });

        if verify && ticks.is_multiple_of(DRIFT_CHECK_EVERY) {
            let mut actual = desktop.window_info(plan.window)?.rect.origin();
            if let Some(from) = plan.squeeze {
                // Where the pushed edge would have brought the whole window.
                let rect = desktop.window_info(plan.window)?.rect;
                let wanted = plan.squeezed(from, position);
                let off = (rect.x - wanted.x).abs() + (rect.right() - wanted.right()).abs();
                actual = ScreenPoint::new(position.x + off, position.y + rect.y - from.y);
            }
            #[allow(clippy::cast_precision_loss)]
            let drift = ((actual.x - position.x).abs() + (actual.y - position.y).abs()) as f32;
            if drift > tolerance {
                return Err(PushError::WindowNotFollowing {
                    expected: position,
                    actual,
                });
            }
        }

        if elapsed >= plan.duration {
            return Ok(PushOutcome::Completed { position });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::{MockDesktop, WindowInfo};
    use nudgeling_protocol::ScreenRect;

    #[test]
    fn easing_endpoints_and_monotonicity() {
        for easing in [
            Easing::Linear,
            Easing::SmoothStep,
            Easing::Struggle { effort: 0.0 },
            Easing::Struggle { effort: 1.0 },
        ] {
            assert!(easing.apply(0.0).abs() < 1e-6, "{easing:?} start");
            assert!((easing.apply(1.0) - 1.0).abs() < 1e-5, "{easing:?} end");
            let mut prev = 0.0;
            for i in 0..=1000 {
                #[allow(clippy::cast_precision_loss)]
                let p = easing.apply(i as f32 / 1000.0);
                assert!(p + 1e-5 >= prev, "{easing:?} not monotonic at {i}");
                prev = p;
            }
        }
    }

    #[test]
    fn position_is_function_of_time() {
        let plan = PushPlan {
            squeeze: None,
            resize: None,
            window: WindowId(1),
            start: ScreenPoint::new(100, 50),
            end: ScreenPoint::new(500, 50),
            duration: Duration::from_millis(1000),
            easing: Easing::Linear,
            tick_rate_hz: 60,
        };
        assert_eq!(
            plan.position_at(Duration::ZERO).0,
            ScreenPoint::new(100, 50)
        );
        assert_eq!(
            plan.position_at(Duration::from_millis(500)).0,
            ScreenPoint::new(300, 50)
        );
        assert_eq!(
            plan.position_at(Duration::from_secs(5)),
            (ScreenPoint::new(500, 50), 1.0)
        );
    }

    fn mock_with_window() -> MockDesktop {
        let desk = MockDesktop::new();
        desk.insert_window(WindowInfo {
            id: WindowId(9),
            title: "test".into(),
            app_id: "test".into(),
            process_id: 1,
            rect: ScreenRect::new(100, 100, 400, 300),
            is_maximized: false,
            is_foreground: false,
        });
        desk
    }

    #[tokio::test]
    async fn run_push_reaches_end() {
        let desk = mock_with_window();
        let plan = PushPlan {
            squeeze: None,
            resize: None,
            window: WindowId(9),
            start: ScreenPoint::new(100, 100),
            end: ScreenPoint::new(400, 100),
            duration: Duration::from_millis(250),
            easing: Easing::Struggle { effort: 0.7 },
            tick_rate_hz: 60,
        };
        let mut ticks = 0;
        let outcome = run_push(&plan, &desk, &CancellationToken::new(), |_| ticks += 1)
            .await
            .expect("push");
        assert_eq!(
            outcome,
            PushOutcome::Completed {
                position: ScreenPoint::new(400, 100)
            }
        );
        assert!(ticks >= 5, "only {ticks} ticks");
        assert_eq!(
            desk.window_info(WindowId(9)).expect("info").rect.origin(),
            ScreenPoint::new(400, 100)
        );
    }

    #[tokio::test]
    async fn run_push_can_be_cancelled() {
        let desk = mock_with_window();
        let plan = PushPlan {
            squeeze: None,
            resize: None,
            window: WindowId(9),
            start: ScreenPoint::new(100, 100),
            end: ScreenPoint::new(400, 100),
            duration: Duration::from_secs(10),
            easing: Easing::Linear,
            tick_rate_hz: 60,
        };
        let cancel = CancellationToken::new();
        let token = cancel.clone();
        let outcome = run_push(&plan, &desk, &cancel, move |tick| {
            if tick.progress > 0.0 {
                token.cancel();
            }
        })
        .await
        .expect("push");
        assert!(matches!(outcome, PushOutcome::Cancelled { .. }));
    }

    #[tokio::test]
    async fn missing_window_fails() {
        let desk = MockDesktop::new();
        let plan = PushPlan {
            squeeze: None,
            resize: None,
            window: WindowId(404),
            start: ScreenPoint::new(0, 0),
            end: ScreenPoint::new(10, 0),
            duration: Duration::from_millis(50),
            easing: Easing::Linear,
            tick_rate_hz: 60,
        };
        let err = run_push(&plan, &desk, &CancellationToken::new(), |_| {})
            .await
            .expect_err("must fail");
        assert!(matches!(
            err,
            PushError::Desktop(DesktopError::WindowNotFound(_))
        ));
    }
}
