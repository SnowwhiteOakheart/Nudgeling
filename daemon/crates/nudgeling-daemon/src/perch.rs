//! Lets the buddy sit on the title bar of a window.
//!
//! The daemon picks the seat, keeps an eye on the window and streams the seat
//! while the user moves it. The stage floats there, sits down and reports the
//! window in `avatar_state.seated_on`. The window itself is never touched.
//!
//! The buddy gets up when its time is over, when the window is closed,
//! minimized, maximized or covered at the seat, or when there is no room above
//! it. The stage gets up by itself if the user picks the avatar up or another
//! action starts, and simply stops reporting the window.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nudgeling_desktop::{DesktopAdapter, DesktopError, WindowInfo};
use nudgeling_protocol::{DaemonToStage, ScreenPoint, ScreenRect, WindowId};
use tokio::time::Instant;

use crate::ipc::StageHub;

/// How often the seat follows the window.
const FOLLOW_TICK: Duration = Duration::from_millis(16);
/// Every this many ticks: is the seat still visible?
const LOOK_EVERY: u32 = 25;
/// Longest way to the seat.
const ARRIVE_WITHIN: Duration = Duration::from_secs(15);
/// Room for the upper body above a new seat, and the least while sitting.
const HEADROOM_PX: i32 = 210;
const LEAST_HEADROOM_PX: i32 = 110;
/// Room for the legs above the lower screen edge.
const LEGROOM_PX: i32 = 190;
/// Free edge the avatar needs to each side of the seat.
const HALF_WIDTH_PX: i32 = 60;
/// Height of the strip below the edge that must not be covered.
const STRIP_PX: i32 = 24;
/// Let go this far below an edge it still gets onto it.
const CATCH_BELOW_PX: i32 = 90;
/// Minimize, maximize and close stay free if the edge is long enough.
const BUTTONS_PX: i32 = 190;

/// Why the buddy cannot sit down.
#[derive(Debug, thiserror::Error)]
pub enum PerchError {
    /// Nobody would see it.
    #[error("no stage connected")]
    NoStage,
    /// Windows cannot be listed.
    #[error(transparent)]
    Desktop(#[from] DesktopError),
    /// No window with a free edge.
    #[error("no window with a free upper edge and enough room above it")]
    NoSeat,
}

/// A free stretch of a window's upper edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ledge {
    /// Leftmost seat.
    from: i32,
    /// Rightmost seat.
    to: i32,
}

/// Is there room above and below an edge at `y` on the monitor showing `x`?
fn has_room(screens: &[ScreenRect], x: i32, y: i32, headroom: i32) -> bool {
    screens
        .iter()
        .any(|s| s.x <= x && x < s.right() && s.y + headroom <= y && y + LEGROOM_PX <= s.bottom())
}

/// Free stretches of the upper edge of `windows[index]` (front to back).
fn ledges(
    windows: &[WindowInfo],
    index: usize,
    screens: &[ScreenRect],
    headroom: i32,
) -> Vec<Ledge> {
    let window = &windows[index];
    let edge = window.rect;
    if window.is_maximized || edge.is_empty() {
        return Vec::new();
    }
    let mut free = Vec::new();
    for s in screens {
        if s.y + headroom <= edge.y && edge.y + LEGROOM_PX <= s.bottom() {
            let (from, to) = (edge.x.max(s.x), edge.right().min(s.right()));
            if from < to {
                free.push((from, to));
            }
        }
    }
    for above in windows[..index].iter().map(|w| w.rect) {
        if above.y >= edge.y + STRIP_PX || above.bottom() <= edge.y {
            continue;
        }
        free = free
            .into_iter()
            .flat_map(|(from, to)| [(from, to.min(above.x)), (from.max(above.right()), to)])
            .filter(|(from, to)| from < to)
            .collect();
    }
    free.into_iter()
        .filter_map(|(from, to)| {
            let (from, mut to) = (from + HALF_WIDTH_PX, to - HALF_WIDTH_PX);
            let before_buttons = edge.right() - BUTTONS_PX - HALF_WIDTH_PX;
            if from <= before_buttons {
                to = to.min(before_buttons);
            }
            (from <= to).then_some(Ledge { from, to })
        })
        .collect()
}

/// Can one still sit at `seat` on `window`?
fn is_free(
    windows: &[WindowInfo],
    window: WindowId,
    seat: ScreenPoint,
    screens: &[ScreenRect],
) -> bool {
    let Some(index) = windows.iter().position(|w| w.id == window) else {
        return false;
    };
    let covered = windows[..index].iter().any(|w| {
        w.rect.x <= seat.x && seat.x < w.rect.right() && {
            w.rect.y < seat.y + STRIP_PX && w.rect.bottom() > seat.y
        }
    });
    !windows[index].is_maximized && !covered && has_room(screens, seat.x, seat.y, LEAST_HEADROOM_PX)
}

/// Picks a seat: on `wanted`, otherwise preferably not on the active window,
/// whose title the legs would cover. `roll` (0..1) decides where on the edge.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn find_seat(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    wanted: Option<WindowId>,
    roll: f32,
) -> Option<(usize, i32)> {
    let mut best: Option<(usize, Ledge)> = None;
    for (index, window) in windows.iter().enumerate() {
        if wanted.is_some_and(|id| id != window.id) {
            continue;
        }
        let Some(longest) = ledges(windows, index, screens, HEADROOM_PX)
            .into_iter()
            .max_by_key(|l| l.to - l.from)
        else {
            continue;
        };
        if !window.is_foreground {
            best = Some((index, longest));
            break;
        }
        best.get_or_insert((index, longest));
    }
    let (index, ledge) = best?;
    let along = (ledge.to - ledge.from) as f32 * roll.clamp(0.0, 1.0);
    Some((index, ledge.from + along as i32))
}

/// The first edge below `at`, where the user let go of the buddy, and the seat
/// on it. Here less headroom will do: they put it there.
fn find_landing(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    at: ScreenPoint,
) -> Option<(usize, i32)> {
    windows
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            w.rect.x <= at.x && at.x < w.rect.right() && w.rect.y + CATCH_BELOW_PX >= at.y
        })
        .filter_map(|(index, w)| {
            let x = ledges(windows, index, screens, LEAST_HEADROOM_PX)
                .into_iter()
                .map(|ledge| at.x.clamp(ledge.from, ledge.to))
                .min_by_key(|x| (x - at.x).abs())
                .filter(|x| (x - at.x).abs() <= BUTTONS_PX + HALF_WIDTH_PX)?;
            Some((w.rect.y, index, x))
        })
        .min()
        .map(|(_, index, x)| (index, x))
}

/// The current seat.
#[derive(Debug, Clone, Copy)]
struct Sitting {
    /// Tells an old follower that its seat was given up.
    turn: u64,
    window: WindowId,
    /// Seat relative to the left end of the edge.
    offset: i32,
    seat: ScreenPoint,
    until: Instant,
    arrive_by: Instant,
    arrived: bool,
}

#[derive(Debug, Default)]
struct State {
    screens: Vec<ScreenRect>,
    sitting: Option<Sitting>,
    turns: u64,
}

/// Seats the buddy on windows. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Percher {
    desktop: Arc<dyn DesktopAdapter>,
    hub: StageHub,
    state: Arc<Mutex<State>>,
}

impl Percher {
    /// Creates it; nobody sits yet.
    #[must_use]
    pub fn new(desktop: Arc<dyn DesktopAdapter>, hub: StageHub) -> Self {
        Self {
            desktop,
            hub,
            state: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A stage connected and reported its monitors.
    pub fn stage_connected(&self, overlay: ScreenRect, mut screens: Vec<ScreenRect>) {
        if screens.is_empty() {
            screens.push(overlay);
        }
        let mut state = self.lock();
        if state.screens != screens {
            state.screens = screens;
        }
    }

    /// What the stage says it sits on.
    pub fn stage_seated(&self, seated_on: Option<WindowId>) {
        let mut state = self.lock();
        let Some(sitting) = &mut state.sitting else {
            return;
        };
        if seated_on == Some(sitting.window) {
            sitting.arrived = true;
        } else if sitting.arrived {
            // Picked up, pushed a window, went for a walk.
            state.sitting = None;
        }
    }

    /// Does it sit or is it on its way to a seat?
    #[must_use]
    pub fn is_sitting(&self) -> bool {
        self.lock().sitting.is_some()
    }

    /// Sits down on `wanted` or any suitable window for `stay`. Returns the
    /// window. Must be called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn sit(
        &self,
        wanted: Option<WindowId>,
        roll: f32,
        stay: Duration,
    ) -> Result<WindowInfo, PerchError> {
        self.sit_where(stay, |windows, screens| {
            find_seat(windows, screens, wanted, roll)
        })
    }

    /// The user let go of the buddy with its seat at `at`: it stays for `stay`
    /// on the window edge below, if there is one. Returns the window. Must be
    /// called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn catch(&self, at: ScreenPoint, stay: Duration) -> Result<WindowInfo, PerchError> {
        self.sit_where(stay, |windows, screens| find_landing(windows, screens, at))
    }

    fn sit_where(
        &self,
        stay: Duration,
        find: impl FnOnce(&[WindowInfo], &[ScreenRect]) -> Option<(usize, i32)>,
    ) -> Result<WindowInfo, PerchError> {
        if self.hub.connected_stages() == 0 {
            return Err(PerchError::NoStage);
        }
        let mut windows = self.desktop.get_visible_windows()?;
        let mut state = self.lock();
        let (index, x) = find(&windows, &state.screens).ok_or(PerchError::NoSeat)?;
        let window = windows.swap_remove(index);
        let now = Instant::now();
        state.turns += 1;
        let sitting = Sitting {
            turn: state.turns,
            window: window.id,
            offset: x - window.rect.x,
            seat: ScreenPoint::new(x, window.rect.y),
            until: now + stay,
            arrive_by: now + ARRIVE_WITHIN,
            arrived: false,
        };
        state.sitting = Some(sitting);
        self.hub.send(DaemonToStage::SitOnWindow {
            window: window.id,
            seat: sitting.seat,
        });
        drop(state);
        tokio::spawn(self.clone().follow(sitting.turn));
        Ok(window)
    }

    /// Gets up; `false` if it was not sitting.
    pub fn leave(&self) -> bool {
        let was = self.lock().sitting.take();
        if let Some(sitting) = was {
            self.hub.send(DaemonToStage::LeaveSeat {
                window: sitting.window,
            });
        }
        was.is_some()
    }

    async fn follow(self, turn: u64) {
        let mut interval = tokio::time::interval(FOLLOW_TICK);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut tick = 0u32;
        loop {
            interval.tick().await;
            tick = tick.wrapping_add(1);
            match self.keep_seat(turn, tick % LOOK_EVERY == 0) {
                Keep::Stay => {}
                Keep::Leave(reason) => {
                    tracing::info!(reason, "gets up from the window");
                    self.leave();
                    return;
                }
                Keep::Gone => return,
            }
        }
    }

    /// One look at the window: follows it or tells why to get up.
    fn keep_seat(&self, turn: u64, look_around: bool) -> Keep {
        let Some(sitting) = self.lock().sitting.filter(|s| s.turn == turn) else {
            return Keep::Gone;
        };
        let now = Instant::now();
        if now >= sitting.until {
            return Keep::Leave("sat long enough");
        }
        if !sitting.arrived && now >= sitting.arrive_by {
            return Keep::Leave("did not get there");
        }
        let Ok(window) = self.desktop.window_info(sitting.window) else {
            return Keep::Leave("window closed");
        };
        let most = (window.rect.width - HALF_WIDTH_PX).max(HALF_WIDTH_PX);
        let seat = ScreenPoint::new(
            window.rect.x + sitting.offset.clamp(HALF_WIDTH_PX, most),
            window.rect.y,
        );
        let mut state = self.lock();
        if (look_around || seat != sitting.seat)
            && !has_room(&state.screens, seat.x, seat.y, LEAST_HEADROOM_PX)
        {
            return Keep::Leave("no room");
        }
        if look_around {
            match self.desktop.get_visible_windows() {
                Ok(all) if is_free(&all, sitting.window, seat, &state.screens) => {}
                _ => return Keep::Leave("window covered or hidden"),
            }
        }
        match &mut state.sitting {
            Some(current) if current.turn == turn => {
                if seat != current.seat {
                    current.seat = seat;
                    self.hub.send(DaemonToStage::SeatMoved {
                        window: current.window,
                        seat,
                    });
                }
                Keep::Stay
            }
            _ => Keep::Gone,
        }
    }
}

/// What to do after a look at the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    Stay,
    Leave(&'static str),
    /// Somebody else already ended it.
    Gone,
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::MockDesktop;

    const SCREEN: ScreenRect = ScreenRect::new(0, 0, 1920, 1080);

    fn window(id: u64, rect: ScreenRect) -> WindowInfo {
        WindowInfo {
            id: WindowId(id),
            title: format!("w{id}"),
            app_id: "test".into(),
            process_id: 1,
            rect,
            is_maximized: false,
            is_foreground: false,
        }
    }

    #[test]
    fn finds_the_free_part_of_an_edge() {
        let windows = [
            window(1, ScreenRect::new(300, 300, 400, 500)),
            window(2, ScreenRect::new(200, 400, 1000, 500)),
        ];
        // Left of the covering window only 100 px are free, too few to sit.
        let free = ledges(&windows, 1, &[SCREEN], HEADROOM_PX);
        assert_eq!(
            free,
            [Ledge {
                from: 700 + HALF_WIDTH_PX,
                to: 1200 - BUTTONS_PX - HALF_WIDTH_PX
            }]
        );
        assert_eq!(
            find_seat(&windows, &[SCREEN], Some(WindowId(2)), 0.0),
            Some((1, 760))
        );
        assert_eq!(find_seat(&windows, &[SCREEN], None, 0.0), Some((0, 360)));
    }

    #[test]
    fn needs_room_and_a_window_that_is_not_maximized() {
        let high = window(1, ScreenRect::new(0, 40, 800, 600));
        let low = window(1, ScreenRect::new(0, 1000, 800, 600));
        let mut maximized = window(1, ScreenRect::new(0, 400, 800, 600));
        maximized.is_maximized = true;
        for w in [high, low, maximized] {
            assert_eq!(find_seat(&[w], &[SCREEN], None, 0.5), None);
        }
    }

    #[test]
    fn prefers_a_window_the_user_is_not_working_in() {
        let mut active = window(1, ScreenRect::new(0, 400, 600, 300));
        active.is_foreground = true;
        let other = window(2, ScreenRect::new(800, 500, 600, 300));
        let picked = find_seat(&[active.clone(), other], &[SCREEN], None, 0.5);
        assert_eq!(picked.map(|(i, _)| i), Some(1));
        assert!(find_seat(&[active], &[SCREEN], None, 0.5).is_some());
    }

    #[test]
    fn lands_on_the_first_edge_below() {
        let windows = [
            window(1, ScreenRect::new(300, 700, 900, 300)),
            window(2, ScreenRect::new(200, 400, 1000, 500)),
            window(3, ScreenRect::new(0, 130, 1300, 600)),
        ];
        let land = |x, y| find_landing(&windows, &[SCREEN], ScreenPoint::new(x, y));
        assert_eq!(land(600, 50), Some((2, 600)), "little headroom is enough");
        assert_eq!(land(600, 300), Some((1, 600)));
        assert_eq!(land(600, 480), Some((1, 600)), "a bit below the edge");
        assert_eq!(land(600, 500), Some((0, 600)));
        assert_eq!(land(600, 800), None, "below all edges");
        assert_eq!(land(1500, 100), None, "beside them");
        // Not onto the buttons and not over the end.
        assert_eq!(
            land(1190, 300),
            Some((1, 1200 - BUTTONS_PX - HALF_WIDTH_PX))
        );
        assert_eq!(land(205, 300), Some((1, 200 + HALF_WIDTH_PX)));
    }

    fn percher() -> (Percher, Arc<MockDesktop>) {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(window(1, ScreenRect::new(200, 400, 800, 500)));
        let percher = Percher::new(
            Arc::clone(&desktop) as Arc<dyn DesktopAdapter>,
            StageHub::new(),
        );
        percher.stage_connected(SCREEN, vec![]);
        (percher, desktop)
    }

    /// Seats it without a connected stage.
    fn seat(percher: &Percher) {
        let now = Instant::now();
        percher.lock().sitting = Some(Sitting {
            turn: 1,
            window: WindowId(1),
            offset: 300,
            seat: ScreenPoint::new(500, 400),
            until: now + Duration::from_secs(60),
            arrive_by: now + ARRIVE_WITHIN,
            arrived: false,
        });
    }

    #[tokio::test(start_paused = true)]
    async fn follows_the_window_and_gets_up_in_time() {
        let (percher, desktop) = percher();
        assert!(matches!(
            percher.sit(None, 0.5, Duration::from_secs(9)),
            Err(PerchError::NoStage)
        ));
        seat(&percher);
        percher.stage_seated(None);
        assert!(percher.is_sitting(), "still on its way");
        percher.stage_seated(Some(WindowId(1)));
        desktop
            .set_window_position(WindowId(1), ScreenPoint::new(300, 450))
            .expect("move");
        assert_eq!(percher.keep_seat(1, true), Keep::Stay);
        let at = percher.lock().sitting.map(|s| s.seat);
        assert_eq!(at, Some(ScreenPoint::new(600, 450)));
        assert_eq!(percher.keep_seat(2, true), Keep::Gone);
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(matches!(percher.keep_seat(1, false), Keep::Leave(_)));
    }

    #[tokio::test(start_paused = true)]
    async fn gets_up_when_covered_or_pushed_against_the_top() {
        let (percher, desktop) = percher();
        seat(&percher);
        desktop
            .set_window_position(WindowId(1), ScreenPoint::new(200, 50))
            .expect("move");
        assert_eq!(percher.keep_seat(1, false), Keep::Leave("no room"));

        let (front, back) = (
            window(2, ScreenRect::new(400, 300, 400, 400)),
            window(1, ScreenRect::new(200, 400, 800, 500)),
        );
        let on = ScreenPoint::new(500, 400);
        assert!(!is_free(
            &[front.clone(), back.clone()],
            WindowId(1),
            on,
            &[SCREEN]
        ));
        assert!(is_free(&[back, front], WindowId(1), on, &[SCREEN]));
    }

    #[tokio::test]
    async fn the_stage_can_end_it() {
        let (percher, _desktop) = percher();
        seat(&percher);
        percher.stage_seated(Some(WindowId(1)));
        percher.stage_seated(None);
        assert!(!percher.is_sitting());
        assert!(!percher.leave());
    }
}
