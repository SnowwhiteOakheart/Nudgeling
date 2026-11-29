//! Push/pull orchestration.
//!
//! The four visible phases of a window interaction are split between the
//! two processes:
//!
//! | Phase            | Stage                                 | Daemon                         |
//! |------------------|---------------------------------------|--------------------------------|
//! | 1. Approach      | walks/floats to the edge              | sends `push_window`/`pull_window` |
//! | 2. Dock          | IK hands onto the edge, then reports  | waits for `window_contact_reached` |
//! | 3. Strain        | follows `window_moved`, strain pose   | runs the 60 Hz interpolator    |
//! | 4. Release       | lets go, returns to idle              | sends `release_window`         |
//!
//! Without a connected stage (headless/dev), phases 1/2 are skipped.
//! `action_interrupted` from the stage cancels the move at any time.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use nudgeling_desktop::{DesktopAdapter, DesktopError, WindowInfo};
use nudgeling_protocol::{
    ActionId, ActionOutcome, DaemonToStage, HorizontalDirection, InterruptReason, ScreenPoint,
    ScreenRect, StageToDaemon, WindowId, WindowInteraction,
};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::interpolator::{self, Easing, PushError, PushOutcome, PushPlan};
use crate::ipc::{StageEvent, StageHub};

/// Push (avatar behind the window) or pull (avatar in front, dragging).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionKind {
    /// Shove the window away from the avatar.
    Push,
    /// Drag the window behind the avatar.
    Pull,
}

/// A requested window interaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowAction {
    /// Push or pull.
    pub kind: InteractionKind,
    /// Target window.
    pub window: WindowId,
    /// Movement direction.
    pub direction: HorizontalDirection,
    /// Requested distance (positive pixels).
    pub distance_px: i32,
    /// Move-phase duration.
    pub duration: Duration,
    /// Perceived weight `0..=1`.
    pub effort: f32,
}

/// Runner configuration.
#[derive(Debug, Clone, Copy)]
pub struct ActionConfig {
    /// Max time the stage may take for approach + dock.
    pub contact_timeout: Duration,
    /// Interpolator tick rate.
    pub tick_rate_hz: u32,
    /// Pixels of the window that must stay on screen.
    pub min_visible_px: i32,
}

impl Default for ActionConfig {
    fn default() -> Self {
        Self {
            contact_timeout: Duration::from_secs(10),
            tick_rate_hz: interpolator::DEFAULT_TICK_RATE_HZ,
            min_visible_px: 120,
        }
    }
}

/// Result of a finished interaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionReport {
    /// Action id.
    pub action_id: ActionId,
    /// Outcome sent to the stage.
    pub outcome: ActionOutcome,
    /// Window frame before the move.
    pub start_rect: ScreenRect,
    /// Last commanded top-left position.
    pub final_position: ScreenPoint,
    /// Interpolator ticks executed (0 if the move never started).
    pub ticks: u32,
    /// Wall time of the move phase.
    pub move_duration: Duration,
}

impl ActionReport {
    /// Measured tick rate of the move phase in Hz.
    #[must_use]
    pub fn measured_tick_rate_hz(&self) -> f64 {
        let secs = self.move_duration.as_secs_f64();
        if secs > 0.0 {
            f64::from(self.ticks) / secs
        } else {
            0.0
        }
    }
}

/// Interaction errors (the stage has already received `release_window`).
#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    /// Another interaction is running.
    #[error("another window interaction is already running")]
    Busy,
    /// Backend cannot move windows on this system.
    #[error("window control unavailable: {0}")]
    Unsupported(DesktopError),
    /// Window is in a state that cannot be pushed.
    #[error(transparent)]
    Desktop(#[from] DesktopError),
    /// Stage did not reach the window in time.
    #[error("stage did not reach the window within {0:?}")]
    ContactTimeout(Duration),
    /// Interpolator failed.
    #[error(transparent)]
    Push(#[from] PushError),
}

/// Executes window interactions; at most one at a time.
#[derive(Debug)]
pub struct ActionRunner {
    desktop: Arc<dyn DesktopAdapter>,
    hub: StageHub,
    config: ActionConfig,
    next_id: AtomicU64,
    busy: AtomicBool,
    screen_bounds: std::sync::Mutex<Option<ScreenRect>>,
}

/// Clears the busy flag on drop.
struct BusyGuard<'a>(&'a AtomicBool);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl ActionRunner {
    /// Creates a runner.
    #[must_use]
    pub fn new(desktop: Arc<dyn DesktopAdapter>, hub: StageHub, config: ActionConfig) -> Self {
        Self {
            desktop,
            hub,
            config,
            next_id: AtomicU64::new(1),
            busy: AtomicBool::new(false),
            screen_bounds: std::sync::Mutex::new(None),
        }
    }

    /// Sets the screen area windows must stay within (from the stage's
    /// overlay rect). `None` — or an empty rect, as reported by a headless
    /// stage — disables clamping.
    pub fn set_screen_bounds(&self, bounds: Option<ScreenRect>) {
        let bounds = bounds.filter(|b| !b.is_empty());
        *self
            .screen_bounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = bounds;
    }

    fn bounds(&self) -> Option<ScreenRect> {
        *self
            .screen_bounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Computes the clamped end position.
    fn target_position(&self, info: &WindowInfo, action: &WindowAction) -> ScreenPoint {
        let start = info.rect.origin();
        let dx = action.direction.sign() * action.distance_px.abs();
        let mut x = start.x.saturating_add(dx);
        if let Some(bounds) = self.bounds() {
            let keep = self.config.min_visible_px.min(info.rect.width);
            let min_x = bounds.x - info.rect.width + keep;
            let max_x = bounds.right() - keep;
            if min_x <= max_x {
                x = x.clamp(min_x, max_x);
            }
        }
        ScreenPoint::new(x, start.y)
    }

    /// Runs a full interaction (approach → dock → strain → release).
    ///
    /// # Errors
    /// See [`ActionError`]. Whenever the stage was notified about the action,
    /// it also receives a matching `release_window`.
    pub async fn execute(&self, action: WindowAction) -> Result<ActionReport, ActionError> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(ActionError::Busy);
        }
        let _busy = BusyGuard(&self.busy);

        let caps = self.desktop.capabilities();
        if !caps.move_windows {
            return Err(ActionError::Unsupported(DesktopError::Unsupported {
                backend: self.desktop.backend(),
                operation: "set_window_position",
                hint: "pantomime mode only",
            }));
        }
        let info = self.desktop.window_info(action.window)?;
        if info.is_maximized {
            return Err(DesktopError::WindowStateRefused {
                window: action.window,
                reason: "maximized",
            }
            .into());
        }

        let action_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let end = self.target_position(&info, &action);
        let distance_px = (end.x - info.rect.x).abs();
        let interaction = WindowInteraction {
            action_id,
            window: action.window,
            window_rect: info.rect,
            direction: action.direction,
            distance_px,
            duration_ms: u32::try_from(action.duration.as_millis()).unwrap_or(u32::MAX),
            effort: action.effort.clamp(0.0, 1.0),
        };

        // Subscribe before announcing so no reply can be missed.
        let mut events = self.hub.subscribe_events();
        self.hub.send(match action.kind {
            InteractionKind::Push => DaemonToStage::PushWindow(interaction),
            InteractionKind::Pull => DaemonToStage::PullWindow(interaction),
        });

        let report = |outcome, final_position, ticks, move_duration| ActionReport {
            action_id,
            outcome,
            start_rect: info.rect,
            final_position,
            ticks,
            move_duration,
        };

        // Phases 1+2: approach & dock (stage-driven).
        if self.hub.connected_stages() > 0 {
            match wait_for_contact(&mut events, action_id, self.config.contact_timeout).await {
                Contact::Reached => {}
                Contact::Interrupted(reason) => {
                    tracing::info!(action_id, ?reason, "stage interrupted before contact");
                    self.release(action_id, ActionOutcome::Interrupted);
                    return Ok(report(
                        ActionOutcome::Interrupted,
                        info.rect.origin(),
                        0,
                        Duration::ZERO,
                    ));
                }
                Contact::TimedOut => {
                    self.release(action_id, ActionOutcome::Failed);
                    return Err(ActionError::ContactTimeout(self.config.contact_timeout));
                }
            }
        } else {
            tracing::info!(action_id, "no stage connected, moving window headless");
        }

        // Phase 3: strain — move the real window, stream positions.
        let cancel = CancellationToken::new();
        let watcher = tokio::spawn(watch_interrupts(events, action_id, cancel.clone()));
        let plan = PushPlan {
            window: action.window,
            start: info.rect.origin(),
            end,
            duration: action.duration,
            easing: Easing::Struggle {
                effort: interaction.effort,
            },
            tick_rate_hz: self.config.tick_rate_hz,
        };
        let hub = self.hub.clone();
        let size = info.rect;
        let mut ticks: u32 = 0;
        let move_started = tokio::time::Instant::now();
        let result = interpolator::run_push(&plan, self.desktop.as_ref(), &cancel, |tick| {
            ticks = ticks.saturating_add(1);
            hub.send(DaemonToStage::WindowMoved {
                action_id,
                window: action.window,
                window_rect: size.with_origin(tick.position),
                progress: tick.progress,
                velocity_px_per_s: tick.velocity_px_per_s,
            });
        })
        .await;
        watcher.abort();
        let moved_for = move_started.elapsed();

        // Phase 4: release.
        match result {
            Ok(PushOutcome::Completed { position }) => {
                self.release(action_id, ActionOutcome::Completed);
                Ok(report(ActionOutcome::Completed, position, ticks, moved_for))
            }
            Ok(PushOutcome::Cancelled { position }) => {
                self.release(action_id, ActionOutcome::Interrupted);
                Ok(report(
                    ActionOutcome::Interrupted,
                    position,
                    ticks,
                    moved_for,
                ))
            }
            Err(err) => {
                self.release(action_id, ActionOutcome::Failed);
                Err(err.into())
            }
        }
    }

    fn release(&self, action_id: ActionId, outcome: ActionOutcome) {
        self.hub
            .send(DaemonToStage::ReleaseWindow { action_id, outcome });
    }
}

enum Contact {
    Reached,
    Interrupted(InterruptReason),
    TimedOut,
}

async fn wait_for_contact(
    events: &mut tokio::sync::broadcast::Receiver<StageEvent>,
    action_id: ActionId,
    timeout: Duration,
) -> Contact {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let event = match tokio::time::timeout_at(deadline, events.recv()).await {
            Err(_) => return Contact::TimedOut,
            Ok(Err(RecvError::Lagged(_))) => continue,
            Ok(Err(RecvError::Closed)) => return Contact::TimedOut,
            Ok(Ok(event)) => event,
        };
        match event.message {
            StageToDaemon::WindowContactReached { action_id: id, .. } if id == action_id => {
                return Contact::Reached;
            }
            StageToDaemon::ActionInterrupted {
                action_id: id,
                reason,
            } if id == action_id => {
                return Contact::Interrupted(reason);
            }
            _ => {}
        }
    }
}

async fn watch_interrupts(
    mut events: tokio::sync::broadcast::Receiver<StageEvent>,
    action_id: ActionId,
    cancel: CancellationToken,
) {
    loop {
        match events.recv().await {
            Ok(StageEvent {
                message:
                    StageToDaemon::ActionInterrupted {
                        action_id: id,
                        reason,
                    },
                ..
            }) if id == action_id => {
                tracing::info!(action_id, ?reason, "stage interrupted window move");
                cancel.cancel();
                return;
            }
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::MockDesktop;

    fn runner(desk: Arc<MockDesktop>) -> ActionRunner {
        ActionRunner::new(desk, StageHub::new(), ActionConfig::default())
    }

    fn window(maximized: bool) -> WindowInfo {
        WindowInfo {
            id: WindowId(5),
            title: "t".into(),
            app_id: "t".into(),
            process_id: 1,
            rect: ScreenRect::new(1000, 100, 600, 400),
            is_maximized: maximized,
            is_foreground: false,
        }
    }

    fn push(distance_px: i32) -> WindowAction {
        WindowAction {
            kind: InteractionKind::Push,
            window: WindowId(5),
            direction: HorizontalDirection::Right,
            distance_px,
            duration: Duration::from_millis(100),
            effort: 0.5,
        }
    }

    #[tokio::test]
    async fn headless_push_moves_window() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let report = runner(Arc::clone(&desk))
            .execute(push(200))
            .await
            .expect("push");
        assert_eq!(report.outcome, ActionOutcome::Completed);
        assert_eq!(report.final_position, ScreenPoint::new(1200, 100));
    }

    #[tokio::test]
    async fn clamps_to_screen_bounds() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let r = runner(Arc::clone(&desk));
        r.set_screen_bounds(Some(ScreenRect::new(0, 0, 1920, 1080)));
        let report = r.execute(push(5000)).await.expect("push");
        assert_eq!(report.final_position.x, 1920 - 120);
    }

    #[tokio::test]
    async fn empty_bounds_disable_clamping() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let r = runner(Arc::clone(&desk));
        r.set_screen_bounds(Some(ScreenRect::new(0, 0, 0, -1)));
        let report = r.execute(push(200)).await.expect("push");
        assert_eq!(report.final_position.x, 1200);
    }

    #[tokio::test]
    async fn refuses_maximized() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(true));
        let err = runner(desk).execute(push(100)).await.expect_err("refuse");
        assert!(matches!(
            err,
            ActionError::Desktop(DesktopError::WindowStateRefused { .. })
        ));
    }
}
