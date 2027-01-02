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
use crate::narrowed::{Note, Notebook};

/// Push (avatar behind the window) or pull (avatar in front, dragging).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionKind {
    /// Shove the window away from the avatar.
    Push,
    /// Drag the window behind the avatar.
    Pull,
    /// Pushes one edge inwards: the window gets narrower for a while.
    Squeeze,
    /// Pulls the window bigger on all sides, for good.
    Grow,
    /// Pushes it smaller on all sides, for good.
    Shrink,
    /// Brings it to this place with this size, for good.
    Place(ScreenRect),
}

impl InteractionKind {
    const fn resizes(self) -> bool {
        matches!(self, Self::Grow | Self::Shrink | Self::Place(_))
    }
}

/// A requested window interaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowAction {
    /// Push or pull.
    pub kind: InteractionKind,
    /// Target window.
    pub window: WindowId,
    /// Movement direction. [`InteractionKind::Grow`] and
    /// [`InteractionKind::Shrink`] take the side with room instead.
    pub direction: HorizontalDirection,
    /// Requested distance (positive pixels); a change of the size has its own.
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
    /// It is as big or as small as it gets.
    #[error("the window cannot get any {0}")]
    NoRoom(&'static str),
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
    screens: std::sync::Mutex<Vec<ScreenRect>>,
    borrowed: std::sync::Mutex<Option<Borrowed>>,
    /// When a window last gave way under it.
    dipped: std::sync::Mutex<Option<tokio::time::Instant>>,
    /// Remembers a squeezed window beyond a crash.
    notes: Option<Notebook>,
}

/// Clears the busy flag on drop.
struct BusyGuard<'a>(&'a AtomicBool);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// How far and how long a window gives way under somebody who lands on it, and
/// how soon again.
const DIP_PX: i32 = 5;
const DIP: Duration = Duration::from_millis(260);
const DIPS_AGAIN: Duration = Duration::from_secs(20);

/// Down at once, back more slowly: how far at this `share` of the time.
fn dip(share: f32) -> i32 {
    let share = share.clamp(0.0, 1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // A few pixels.
    let down = ((share.sqrt() * std::f32::consts::PI).sin() * DIP_PX as f32).round() as i32;
    down
}

/// After this a window is where it was last put.
const SETTLES: Duration = Duration::from_millis(60);
/// While it is squeezed, its size is noted this often.
const NOTES_EVERY: Duration = Duration::from_millis(40);
/// How long a squeezed window stays narrow.
const KEEPS_ROOM: Duration = Duration::from_secs(60);
/// A window is never squeezed below this width.
const LEAST_WIDTH_PX: i32 = 480;

/// A window that is narrower for a while.
#[derive(Debug, Clone, Copy)]
struct Borrowed {
    window: WindowId,
    was: ScreenRect,
    /// How it was left.
    now: ScreenRect,
    until: tokio::time::Instant,
}

/// Bigger and smaller, in percent of each side.
const GROWS_TO: i32 = 135;
const SHRINKS_TO: i32 = 75;
/// It never makes a window smaller than this.
const LEAST_SIZE_PX: (i32, i32) = (480, 320);
/// Stays free at the bottom of the screen, where the taskbar may be.
pub(crate) const TASKBAR_PX: i32 = 56;

/// Closer to the edge of the screen the figure has no place to stand (px).
const PLACE_PX: i32 = 160;

/// The side where it grabs the window to make it bigger or smaller: the right
/// one, as long as there is room.
fn grabs(window: &ScreenRect, grows: bool, screen: Option<ScreenRect>) -> HorizontalDirection {
    let Some(screen) = screen else {
        return HorizontalDirection::Right;
    };
    let (left, right) = (window.x - screen.x, screen.right() - window.right());
    let needed = if grows {
        window.width * (GROWS_TO - 100) / 100
    } else {
        PLACE_PX
    };
    if right >= needed || right >= left {
        HorizontalDirection::Right
    } else {
        HorizontalDirection::Left
    }
}

/// The window bigger or smaller, within `screen`; `None` if it makes no
/// difference. Only the edge on the `side` where it is grabbed and the lower
/// one move, as with the mouse; the others give way when there is no room left.
fn resized(
    from: ScreenRect,
    grows: bool,
    side_grabbed: HorizontalDirection,
    screen: Option<ScreenRect>,
) -> Option<ScreenRect> {
    let side = |now: i32, least: i32, most: Option<i32>| {
        if grows {
            let wanted = now.saturating_mul(GROWS_TO) / 100;
            wanted.min(most.unwrap_or(wanted)).max(now)
        } else {
            (now.saturating_mul(SHRINKS_TO) / 100).max(least.min(now))
        }
    };
    let usable = screen.map(|s| ScreenRect::new(s.x, s.y, s.width, s.height - TASKBAR_PX));
    let width = side(from.width, LEAST_SIZE_PX.0, usable.map(|s| s.width));
    let height = side(from.height, LEAST_SIZE_PX.1, usable.map(|s| s.height));
    let mut x = match side_grabbed {
        HorizontalDirection::Right => from.x,
        HorizontalDirection::Left => from.right() - width,
    };
    let mut y = from.y;
    if let Some(s) = usable.filter(|_| grows) {
        x = x.min(s.right() - width).max(s.x);
        y = y.min(s.bottom() - height).max(s.y);
    }
    let gained = (width - from.width).abs() + (height - from.height).abs();
    (gained >= 16).then(|| ScreenRect::new(x, y, width, height))
}

/// How much of `wanted` a window of this width gives: at most a third.
fn squeeze_room(width: i32, wanted: i32) -> i32 {
    wanted
        .abs()
        .min(width / 3)
        .min(width - LEAST_WIDTH_PX)
        .max(0)
}

/// The same up to rounding by the window itself (terminals: whole letters).
fn is_near(a: &ScreenRect, b: &ScreenRect) -> bool {
    let off = [
        a.x - b.x,
        a.y - b.y,
        a.right() - b.right(),
        a.bottom() - b.bottom(),
    ];
    off.iter().all(|d| d.abs() <= 24)
}

/// Height of the strip at the top of a window that must stay visible, so the
/// user can always grab it.
const TITLE_BAR_PX: i32 = 40;
/// Monitors this close count as touching.
const TOUCH_PX: i32 = 8;

/// The monitor most of `window` is on; `None` if it is on none of them.
fn home_of(screens: &[ScreenRect], window: &ScreenRect) -> Option<ScreenRect> {
    let overlap = |s: &ScreenRect| {
        let w = s.right().min(window.right()) - s.x.max(window.x);
        let h = s.bottom().min(window.bottom()) - s.y.max(window.y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    };
    screens
        .iter()
        .max_by_key(|s| overlap(s))
        .filter(|s| overlap(s) > 0)
        .copied()
}

fn horizontal_range(screens: &[ScreenRect], window: &ScreenRect) -> Option<(i32, i32)> {
    // A window on none of the monitors is left alone.
    let home = home_of(screens, window)?;
    let shows_title = |s: &ScreenRect| s.y <= window.y && window.y + TITLE_BAR_PX <= s.bottom();
    let (mut left, mut right) = (home.x, home.right());
    // Every pass adds at least one monitor or ends the search.
    for _ in screens {
        for s in screens.iter().filter(|s| shows_title(s)) {
            if (s.right() - left).abs() <= TOUCH_PX {
                left = s.x;
            }
            if (s.x - right).abs() <= TOUCH_PX {
                right = s.right();
            }
        }
    }
    Some((left, right))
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
            screens: std::sync::Mutex::new(Vec::new()),
            borrowed: std::sync::Mutex::default(),
            dipped: std::sync::Mutex::default(),
            notes: None,
        }
    }

    /// Notes squeezed windows in `file`, for [`crate::narrowed::recover`].
    #[must_use]
    pub fn with_notes(mut self, file: std::path::PathBuf) -> Self {
        self.notes = Some(Notebook::new(file));
        self
    }

    /// Sets the monitors windows must stay on, as reported by the stage.
    /// Without a list the overlay counts as the only one. Empty rects, as
    /// reported by a headless stage, disable clamping.
    pub fn set_screens(&self, overlay: ScreenRect, mut screens: Vec<ScreenRect>) {
        if screens.is_empty() {
            screens.push(overlay);
        }
        screens.retain(|s| !s.is_empty());
        *self
            .screens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = screens;
    }

    /// Horizontal range `window` may be moved in: its monitor and those next
    /// to it that show its title bar at the same height.
    fn range(&self, window: &ScreenRect) -> Option<(i32, i32)> {
        let screens = self
            .screens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        horizontal_range(&screens, window)
    }

    /// The monitor most of `window` is on.
    pub(crate) fn screen_of(&self, window: &ScreenRect) -> Option<ScreenRect> {
        let screens = self
            .screens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        home_of(&screens, window)
    }

    /// Computes the clamped end position.
    fn target_position(&self, info: &WindowInfo, action: &WindowAction) -> ScreenPoint {
        let start = info.rect.origin();
        let dx = action.direction.sign() * action.distance_px.abs();
        let mut x = start.x.saturating_add(dx);
        if let Some((left, right)) = self.range(&info.rect) {
            let keep = self.config.min_visible_px.min(info.rect.width);
            let min_x = left - info.rect.width + keep;
            let max_x = right - keep;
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

        let squeezes = action.kind == InteractionKind::Squeeze;
        let resizes = action.kind.resizes();
        if (squeezes || resizes) && !caps.resize_windows {
            return Err(ActionError::Unsupported(DesktopError::Unsupported {
                backend: self.desktop.backend(),
                operation: "set_window_rect",
                hint: "windows keep their size here",
            }));
        }

        let grows = action.kind == InteractionKind::Grow;
        let screen = self.screen_of(&info.rect);
        let side = grabs(&info.rect, grows, screen);
        let resize = if resizes {
            let (to, what) = match action.kind {
                InteractionKind::Place(to) => ((to != info.rect).then_some(to), "closer to it"),
                _ => (
                    resized(info.rect, grows, side, screen),
                    if grows { "bigger" } else { "smaller" },
                ),
            };
            let no_room = ActionError::NoRoom(what);
            Some((info.rect, to.ok_or(no_room)?))
        } else {
            None
        };
        let direction = match (resize, side) {
            (None, _) => action.direction,
            (Some((from, to)), _) if matches!(action.kind, InteractionKind::Place(_)) => {
                if to.x + to.width / 2 < from.x + from.width / 2 {
                    HorizontalDirection::Left
                } else {
                    HorizontalDirection::Right
                }
            }
            // It pulls outwards and pushes inwards.
            (Some(_), side) if grows => side,
            (Some(_), HorizontalDirection::Right) => HorizontalDirection::Left,
            (Some(_), HorizontalDirection::Left) => HorizontalDirection::Right,
        };

        let action_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let end = if let Some((_, to)) = resize {
            to.origin()
        } else if squeezes {
            let dx = action.direction.sign() * squeeze_room(info.rect.width, action.distance_px);
            ScreenPoint::new(info.rect.x + dx, info.rect.y)
        } else {
            self.target_position(&info, &action)
        };
        let distance_px = resize.map_or((end.x - info.rect.x).abs(), |(from, to)| {
            (to.x - from.x).abs().max((to.right() - from.right()).abs())
        });
        let interaction = WindowInteraction {
            action_id,
            window: action.window,
            window_rect: info.rect,
            direction,
            distance_px,
            duration_ms: u32::try_from(action.duration.as_millis()).unwrap_or(u32::MAX),
            effort: action.effort.clamp(0.0, 1.0),
        };

        // Subscribe before announcing so no reply can be missed.
        let mut events = self.hub.subscribe_events();
        self.hub.send(match action.kind {
            // Looks the same.
            InteractionKind::Push
            | InteractionKind::Squeeze
            | InteractionKind::Shrink
            | InteractionKind::Place(_) => DaemonToStage::PushWindow(interaction),
            InteractionKind::Pull | InteractionKind::Grow => DaemonToStage::PullWindow(interaction),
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

        let notes = self.notes.as_ref().filter(|_| squeezes);
        let note = match notes {
            Some(notes) => {
                let note = Note::of(self.desktop.as_ref(), &info);
                if let Some(note) = &note {
                    // On the disk before the window is touched.
                    notes.write(note.clone());
                    notes.flush().await;
                }
                note
            }
            None => None,
        };
        let mut noted = tokio::time::Instant::now();

        // Phase 3: strain — move the real window, stream positions.
        let cancel = CancellationToken::new();
        let watcher = tokio::spawn(watch_interrupts(events, action_id, cancel.clone()));
        let plan = PushPlan {
            squeeze: squeezes.then_some(info.rect),
            resize,
            window: action.window,
            start: info.rect.origin(),
            end,
            duration: action.duration,
            // In surges the contents of the window would jump.
            easing: if resizes {
                Easing::SmoothStep
            } else {
                Easing::Struggle {
                    effort: interaction.effort,
                }
            },
            tick_rate_hz: self.config.tick_rate_hz,
        };
        let hub = self.hub.clone();
        let size = info.rect;
        let rect_at = |position, progress| {
            if let Some((from, to)) = resize {
                PushPlan::resized(from, to, progress)
            } else if squeezes {
                plan.squeezed(size, position)
            } else {
                size.with_origin(position)
            }
        };
        let mut last = size;
        let mut ticks: u32 = 0;
        let move_started = tokio::time::Instant::now();
        let mut result = interpolator::run_push(&plan, self.desktop.as_ref(), &cancel, |tick| {
            ticks = ticks.saturating_add(1);
            last = rect_at(tick.position, tick.progress);
            if let (Some(notes), Some(note)) = (notes, &note)
                && noted.elapsed() >= NOTES_EVERY
            {
                noted = tokio::time::Instant::now();
                notes.write(note.moved_to(last));
            }
            hub.send(DaemonToStage::WindowMoved {
                action_id,
                window: action.window,
                window_rect: last,
                progress: tick.progress,
                velocity_px_per_s: tick.velocity_px_per_s,
            });
        })
        .await;
        watcher.abort();
        if squeezes || resizes {
            // Windows follow with a short delay.
            tokio::time::sleep(SETTLES).await;
        }
        if resizes
            && result.is_ok()
            && let Ok(now) = self.desktop.window_info(action.window)
            && now.rect == size
        {
            result = Err(PushError::WindowNotFollowing {
                expected: end,
                actual: now.rect.origin(),
            });
        }
        if squeezes && let Some(rect) = self.stopped_early(action.window, size, last) {
            // It does not get any narrower: that is it, then.
            let gone = action.direction.sign() * (size.width - rect.width);
            let position = ScreenPoint::new(size.x + gone, size.y);
            let was_cancelled = matches!(result, Ok(PushOutcome::Cancelled { .. }));
            result = if was_cancelled {
                Ok(PushOutcome::Cancelled { position })
            } else if rect == size {
                Err(PushError::WindowNotFollowing {
                    expected: end,
                    actual: position,
                })
            } else {
                Ok(PushOutcome::Completed { position })
            };
            last = rect;
        }
        if let Some(notes) = notes {
            // As the window itself says: it may have rounded.
            let now = self.desktop.window_info(action.window);
            let now = now.ok().map(|now| now.rect).filter(|r| is_near(r, &last));
            match (note, now) {
                (Some(note), Some(now)) if last != size => notes.write(note.left_at(now)),
                _ => notes.clear(),
            }
        }
        if squeezes && last != size {
            let stays = matches!(result, Ok(PushOutcome::Completed { .. }));
            *self.lock_borrowed() = Some(Borrowed {
                window: action.window,
                was: size,
                now: last,
                until: tokio::time::Instant::now()
                    + if stays { KEEPS_ROOM } else { Duration::ZERO },
            });
        }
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

    /// The window gives way a little, as if somebody heavy had landed on it, and
    /// springs back. Whoever holds it or moves it meanwhile keeps it.
    ///
    /// # Errors
    /// See [`ActionError`].
    pub async fn dips(&self, window: WindowId) -> Result<(), ActionError> {
        if (self.busy)
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(ActionError::Busy);
        }
        let _busy = BusyGuard(&self.busy);
        {
            let mut last = (self.dipped.lock()).unwrap_or_else(std::sync::PoisonError::into_inner);
            if last.is_some_and(|at| at.elapsed() < DIPS_AGAIN) {
                return Ok(());
            }
            *last = Some(tokio::time::Instant::now());
        }
        let is_held = || self.desktop.primary_button().unwrap_or(false);
        let info = self.desktop.window_info(window)?;
        if !self.desktop.capabilities().move_windows || info.is_maximized || is_held() {
            return Ok(());
        }
        let home = info.rect.origin();
        let started = tokio::time::Instant::now();
        let mut ticks = tokio::time::interval(Duration::from_millis(16));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticks.tick().await;
            let now = self.desktop.window_info(window)?;
            // Windows follow with a short delay.
            let is_ours = now.rect.x == home.x
                && (home.y - 1..=home.y + DIP_PX + 1).contains(&now.rect.y)
                && !now.is_maximized
                && !is_held();
            if !is_ours {
                return Ok(());
            }
            let share = started.elapsed().as_secs_f32() / DIP.as_secs_f32();
            let y = home.y + dip(share);
            (self.desktop).set_window_position(window, ScreenPoint::new(home.x, y))?;
            if share >= 1.0 {
                return Ok(());
            }
        }
    }

    fn lock_borrowed(&self) -> std::sync::MutexGuard<'_, Option<Borrowed>> {
        self.borrowed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A window is narrower than the user left it.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.lock_borrowed().is_some()
    }

    /// Frame of a window that did not become as narrow as `wanted`, with the
    /// edge that was not pushed back in its place; `None` if it did, or if
    /// something else happened to it.
    fn stopped_early(
        &self,
        window: WindowId,
        was: ScreenRect,
        wanted: ScreenRect,
    ) -> Option<ScreenRect> {
        let mut rect = self.desktop.window_info(window).ok()?.rect;
        let is_wider = (wanted.width + 1..=was.width).contains(&rect.width);
        if !is_wider || (rect.y, rect.height) != (was.y, was.height) || rect.x != wanted.x {
            return None;
        }
        if wanted.x != was.x {
            rect.x = was.right() - rect.width;
            self.desktop.set_window_rect(window, rect).ok()?;
        }
        Some(rect)
    }

    /// Gives a squeezed window its size back when its time is over, or right
    /// `now`. If the user changed or maximized it meanwhile, it is left alone.
    pub fn give_back(&self, now: bool) {
        let due = |b: &mut Borrowed| now || tokio::time::Instant::now() >= b.until;
        let Some(borrowed) = self.lock_borrowed().take_if(due) else {
            return;
        };
        self.give_back_window(&borrowed);
        if let Some(notes) = &self.notes {
            notes.clear();
        }
    }

    fn give_back_window(&self, borrowed: &Borrowed) {
        let is_untouched = self
            .desktop
            .window_info(borrowed.window)
            .is_ok_and(|info| !info.is_maximized && is_near(&info.rect, &borrowed.now));
        if !is_untouched {
            tracing::debug!(window = %borrowed.window, "the user changed the window, it stays");
            return;
        }
        match self.desktop.set_window_rect(borrowed.window, borrowed.was) {
            Ok(()) => tracing::info!(window = %borrowed.window, "window has its size back"),
            Err(err) => tracing::warn!(%err, "cannot give the window its size back"),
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

    #[tokio::test(start_paused = true)]
    async fn a_window_gives_way_and_springs_back() {
        assert_eq!((dip(0.0), dip(0.25), dip(1.0)), (0, DIP_PX, 0));
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let runner = Arc::new(runner(Arc::clone(&desk)));
        let rect = || desk.window_info(WindowId(5)).expect("window").rect;
        let dips = || {
            let runner = Arc::clone(&runner);
            tokio::spawn(async move { runner.dips(WindowId(5)).await })
        };
        let run = dips();
        tokio::time::sleep(Duration::from_millis(70)).await;
        assert!(rect().y > 102, "{:?}", rect());
        run.await.expect("ends").expect("dips");
        assert_eq!(rect(), window(false).rect);

        // Not again at once.
        let run = dips();
        tokio::time::sleep(Duration::from_millis(70)).await;
        assert_eq!(rect().y, 100);
        run.await.expect("ends").expect("rests");

        // The user takes it meanwhile: it stays where they put it.
        tokio::time::sleep(DIPS_AGAIN).await;
        let run = dips();
        tokio::time::sleep(Duration::from_millis(70)).await;
        desk.insert_window(WindowInfo {
            rect: ScreenRect::new(300, 250, 600, 400),
            ..window(false)
        });
        run.await.expect("ends").expect("lets go");
        assert_eq!((rect().x, rect().y), (300, 250));

        // One that fills the screen does not move.
        tokio::time::sleep(DIPS_AGAIN).await;
        desk.insert_window(window(true));
        runner.dips(WindowId(5)).await.expect("nothing to do");
        assert_eq!(rect().y, 100);
    }

    #[tokio::test(start_paused = true)]
    async fn a_squeezed_window_gets_its_size_back() {
        let was = window(false).rect;
        let squeeze = |direction| WindowAction {
            kind: InteractionKind::Squeeze,
            direction,
            ..push(200)
        };
        for direction in [HorizontalDirection::Left, HorizontalDirection::Right] {
            let desk = Arc::new(MockDesktop::new());
            let mut info = window(false);
            info.rect.width = 900;
            let was = ScreenRect { width: 900, ..was };
            let id = info.id;
            desk.insert_window(info);
            let r = runner(Arc::clone(&desk));
            r.execute(squeeze(direction)).await.expect("squeeze");
            let now = desk.window_info(id).expect("window").rect;
            assert_eq!(now.width, 700);
            // Only the pushed edge gave way.
            if direction == HorizontalDirection::Left {
                assert_eq!(now.x, was.x);
            } else {
                assert_eq!(now.right(), was.right());
            }
            r.give_back(false);
            assert!(r.has_room(), "not yet");
            tokio::time::advance(KEEPS_ROOM).await;
            r.give_back(false);
            assert_eq!(desk.window_info(id).expect("window").rect, was);
            assert!(!r.has_room());

            // What the user changed meanwhile stays.
            r.execute(squeeze(direction)).await.expect("squeeze");
            let own = ScreenRect::new(50, 60, 800, 500);
            desk.set_window_rect(id, own).expect("resize");
            r.give_back(true);
            assert_eq!(desk.window_info(id).expect("window").rect, own);
        }
    }

    #[tokio::test]
    async fn a_squeezed_window_gets_its_size_back_after_a_crash() {
        let folder = std::env::temp_dir().join(format!("nudgeling-crashed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let file = folder.join(crate::narrowed::FILE);
        let desk = Arc::new(MockDesktop::new());
        desk.set_process_started(1, 77);
        let mut info = window(false);
        info.rect.width = 900;
        let (id, was) = (info.id, info.rect);
        desk.insert_window(info);
        let rect = || desk.window_info(id).expect("window").rect;
        let squeeze = WindowAction {
            kind: InteractionKind::Squeeze,
            direction: HorizontalDirection::Left,
            ..push(200)
        };
        let r = runner(Arc::clone(&desk)).with_notes(file.clone());
        r.execute(squeeze).await.expect("squeeze");
        // Ends without giving it back.
        drop(r);
        assert_eq!(rect().width, 700);
        crate::narrowed::recover(&file, desk.as_ref());
        assert_eq!(rect(), was);

        // Given back in time there is nothing left to do.
        let r = runner(Arc::clone(&desk)).with_notes(file.clone());
        r.execute(squeeze).await.expect("squeeze");
        r.give_back(true);
        assert_eq!(rect(), was);
        drop(r);
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test(start_paused = true)]
    async fn a_window_with_a_least_width_gets_its_size_back_too() {
        // Just missed, stops halfway, cannot get narrower at all.
        for least in [705, 800, 900] {
            for direction in [HorizontalDirection::Left, HorizontalDirection::Right] {
                let desk = Arc::new(MockDesktop::new());
                let mut info = window(false);
                info.rect.width = 900;
                let (id, was) = (info.id, info.rect);
                desk.insert_window(info);
                desk.set_min_width(least);
                let r = runner(Arc::clone(&desk));
                let squeeze = WindowAction {
                    kind: InteractionKind::Squeeze,
                    direction,
                    ..push(200)
                };
                let done = r.execute(squeeze).await;
                assert_eq!(done.is_ok(), least < 900, "{least}: {done:?}");
                let now = desk.window_info(id).expect("window").rect;
                assert_eq!(now.width, least);
                // The other edge stays where it was.
                if direction == HorizontalDirection::Left {
                    assert_eq!(now.x, was.x);
                } else {
                    assert_eq!(now.right(), was.right());
                }
                r.give_back(true);
                assert_eq!(desk.window_info(id).expect("window").rect, was);
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn makes_windows_bigger_and_smaller() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let r = runner(Arc::clone(&desk));
        r.set_screens(ScreenRect::new(0, 0, 1920, 1080), vec![]);
        let as_now = |kind| WindowAction { kind, ..push(0) };
        let rect = || desk.window_info(WindowId(5)).expect("window").rect;
        let was = rect();
        r.execute(as_now(InteractionKind::Grow))
            .await
            .expect("grow");
        let big = rect();
        assert_eq!((big.width, big.height), (810, 540));
        assert_eq!((big.x, big.y), (was.x, was.y), "only right and below");
        for _ in 0..8 {
            let _ = r.execute(as_now(InteractionKind::Grow)).await;
        }
        let whole = rect();
        assert_eq!((whole.x, whole.y, whole.width), (0, 0, 1920));
        assert!(
            whole.bottom() <= 1080 - TASKBAR_PX,
            "the taskbar stays free"
        );
        let more = r.execute(as_now(InteractionKind::Grow)).await;
        assert!(matches!(more, Err(ActionError::NoRoom("bigger"))));
        r.execute(as_now(InteractionKind::Shrink))
            .await
            .expect("shrink");
        assert_eq!(rect().width, 1440);
        for _ in 0..8 {
            let _ = r.execute(as_now(InteractionKind::Shrink)).await;
        }
        assert_eq!((rect().width, rect().height), LEAST_SIZE_PX);
        assert!(rect() != was);
        r.give_back(true);
        assert_eq!(rect().width, LEAST_SIZE_PX.0, "it stays for good");
    }

    #[test]
    fn a_window_grows_where_it_is_pulled() {
        use HorizontalDirection::{Left, Right};
        let screen = Some(ScreenRect::new(0, 0, 1920, 1080));
        let grown = |from: ScreenRect| {
            let side = grabs(&from, true, screen);
            (side, resized(from, true, side, screen).expect("room"))
        };
        let (side, to) = grown(ScreenRect::new(1000, 100, 800, 400));
        assert_eq!((side, to), (Left, ScreenRect::new(720, 100, 1080, 540)));
        // No room below: upwards then.
        let (side, to) = grown(ScreenRect::new(100, 600, 800, 400));
        assert_eq!((side, to), (Right, ScreenRect::new(100, 484, 1080, 540)));
        let at_the_edge = ScreenRect::new(1100, 100, 800, 400);
        let side = grabs(&at_the_edge, false, screen);
        let to = resized(at_the_edge, false, side, screen).expect("smaller");
        assert_eq!((side, to), (Left, ScreenRect::new(1300, 100, 600, 320)));
    }

    #[test]
    fn small_windows_are_not_squeezed() {
        assert_eq!(squeeze_room(1200, 260), 260);
        assert_eq!(squeeze_room(600, 260), 120);
        assert_eq!(squeeze_room(300, 260), 0);
    }

    #[tokio::test]
    async fn clamps_to_screen_bounds() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let r = runner(Arc::clone(&desk));
        r.set_screens(ScreenRect::new(0, 0, 1920, 1080), vec![]);
        let report = r.execute(push(5000)).await.expect("push");
        assert_eq!(report.final_position.x, 1920 - 120);
    }

    #[test]
    fn windows_cross_only_to_monitors_that_show_their_title() {
        let screens = [
            ScreenRect::new(0, 0, 2560, 1600),
            ScreenRect::new(-2400, 0, 2400, 1350),
        ];
        let at = |x, y| horizontal_range(&screens, &ScreenRect::new(x, y, 600, 400));
        assert_eq!(at(300, 200), Some((-2400, 2560)));
        assert_eq!(at(-1000, 200), Some((-2400, 2560)));
        // Too low for the smaller monitor on the left.
        assert_eq!(at(300, 1330), Some((0, 2560)));
        // Straddling: the monitor with the larger part decides.
        assert_eq!(at(-100, 1340), Some((0, 2560)));
        assert_eq!(at(9000, 200), None);
        assert_eq!(horizontal_range(&[], &ScreenRect::new(0, 0, 10, 10)), None);
    }

    #[test]
    fn stacked_monitors_are_no_way_out() {
        let screens = [
            ScreenRect::new(0, 0, 1920, 1080),
            ScreenRect::new(0, 1080, 1920, 1080),
        ];
        let window = ScreenRect::new(100, 100, 600, 400);
        assert_eq!(horizontal_range(&screens, &window), Some((0, 1920)));
    }

    #[tokio::test]
    async fn empty_bounds_disable_clamping() {
        let desk = Arc::new(MockDesktop::new());
        desk.insert_window(window(false));
        let r = runner(Arc::clone(&desk));
        r.set_screens(ScreenRect::new(0, 0, 0, -1), vec![]);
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
