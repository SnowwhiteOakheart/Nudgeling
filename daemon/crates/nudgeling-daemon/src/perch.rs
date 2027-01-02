//! Lets the buddy sit or lie on the title bar of a window, or lean against its
//! side.
//!
//! The daemon picks the seat, keeps an eye on the window and streams the seat
//! while the user moves it. The stage floats there, sits down and reports the
//! window in `avatar_state.seated_on`. The window itself is never touched.
//!
//! Now and then it gets up, walks to a corner of the window, looks down and
//! comes back or gets down there ([`Percher::explore`]); how is not decided
//! here.
//!
//! The buddy gets up when its time is over, when the window is closed,
//! minimized, maximized or covered at the seat, or when there is no room above
//! it. The stage gets up by itself if the user picks the avatar up or another
//! action starts, and simply stops reporting the window.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nudgeling_desktop::{DesktopAdapter, DesktopError, WindowInfo};
use nudgeling_protocol::{
    DaemonToStage, Descent, FloorPose, HorizontalDirection, LadderPlace, PromptLanguage,
    ScreenPoint, ScreenRect, WindowId,
};
use tokio::time::Instant;

use crate::ipc::StageHub;
use crate::life::Stand;
use crate::life::sight::{floor_of, overlap};

/// How often the seat follows the window.
const FOLLOW_TICK: Duration = Duration::from_millis(16);
/// Every this many ticks: is the seat still visible?
const LOOK_EVERY: u32 = 25;
/// Longest way to the seat.
const ARRIVE_WITHIN: Duration = Duration::from_secs(15);
/// The same behind a window: around it, and up to its edge.
const PEEKS_WITHIN: Duration = Duration::from_secs(25);
/// The same with a ladder, which it has to set up first.
const CLIMB_WITHIN: Duration = Duration::from_secs(45);
/// For a ladder a window has to be this high above the floor, in percent of its
/// own height, and there has to be room beside it: in percent of the window's
/// height and of its own, and some pixels.
const LADDER_HEIGHT: i32 = 135;
const LADDER_ROOM: (i32, i32, i32) = (28, 34, 60);
/// At a high window the ladder stands steeper: at most so far away, in percent
/// of its own height.
const LADDER_AWAY: i32 = 80;
/// Without room to stand up there it sits down right beside the ladder: so far
/// from the corner, and with this much room above, in percent of its height.
const BESIDE_LADDER: (i32, i32) = (25, 58);
/// Room for the upper body above a new seat, and the least while sitting.
const HEADROOM_PX: i32 = 210;
const LEAST_HEADROOM_PX: i32 = 110;
/// What it needs above an edge and to both sides to look over it, in percent of
/// its height.
const LOOKOUT: (i32, i32) = (36, 22);
/// It hides behind a window that is this high above the floor, or reaches down
/// to this far above it, in percent of its height: else one would see it squat.
const HIDES_STANDING: i32 = 102;
const HIDES_SQUATTING: i32 = 20;
/// How high a ball between two figures flies, in percent of the way, with some
/// room for the ball itself.
const BALL_FLIES_HIGH: i32 = 48;
/// Its height until somebody knows better.
const USUAL_HEIGHT_PX: i32 = 300;
/// Room for the legs above the lower screen edge, and the least, taskbar
/// included: on a low window it hops up and sits there cross-legged.
const LEGROOM_PX: i32 = 190;
const LEAST_LEGROOM_PX: i32 = 100;
/// Free edge the avatar needs to each side of the seat.
const HALF_WIDTH_PX: i32 = 60;
/// Height of the strip below the edge that must not be covered.
const STRIP_PX: i32 = 24;
/// Room above the edge to stand there.
const STAND_ROOM_PX: i32 = 320;
/// Free air it needs beside the window to get down there.
const SIDE_ROOM_PX: i32 = 150;
/// Up to this height above the monitor's lower edge it jumps.
const JUMP_PX: i32 = 420;
/// It stays at least this long after it started to walk around.
const TRIP: Duration = Duration::from_secs(60);
/// Let go this far below an edge it still gets onto it.
const CATCH_BELOW_PX: i32 = 90;
/// Minimize, maximize and close stay free if the edge is long enough.
const BUTTONS_PX: i32 = 190;

/// Lying it needs this much more of the edge to each side.
const LYING_PX: i32 = 100;
/// Moved away this far, a window holds nobody up any more.
const SLIPS_PX: i32 = 8;
/// Then it looks how fast the window goes: a hard jerk makes it fall.
const JERK_WITHIN: Duration = Duration::from_millis(48);
/// A window that is gone from one moment to the next counts as this fast, px/s.
const SUDDEN_PX: i32 = 1000;
/// On the window it lands on after a fall it stays at least this long.
const CAUGHT_STAY: Duration = Duration::from_secs(60);
/// Beside the window it leans on, in percent of its height: while it sits, legs
/// included, and while it stands.
const SITTING_ROOM: i32 = 65;
const STANDING_ROOM: i32 = 45;
/// How far it jumps from one window to another: to the side, up and down.
const HOP_PX: i32 = 700;
const HOP_UP_PX: i32 = 380;
const HOP_DOWN_PX: i32 = 560;
/// Heights between which the side of the window has to be there, in percent of
/// its height above the floor.
const BACK_REST: (i32, i32) = (18, 46);
const SHOULDER_REST: (i32, i32) = (62, 82);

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
    /// It does not sit on a window.
    #[error("it is not sitting on a window")]
    NotSitting,
    /// It walks around already.
    #[error("it is already walking around")]
    OnItsWay,
    /// Other windows or the monitor's border are in the way.
    #[error("no free corner of the window")]
    NoCorner,
    /// No window comes down far enough beside free floor.
    #[error("no window to lean on")]
    NothingToLeanOn,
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
    screens.iter().any(|s| {
        s.x <= x && x < s.right() && s.y + headroom <= y && y + LEAST_LEGROOM_PX <= s.bottom()
    })
}

/// Free stretches of the upper edge of `windows[index]` (front to back) with
/// `headroom` above them.
fn ledges(
    windows: &[WindowInfo],
    index: usize,
    screens: &[ScreenRect],
    headroom: i32,
) -> Vec<Ledge> {
    ledges_with(windows, index, screens, (headroom, LEAST_LEGROOM_PX))
}

/// The same with room above and below.
fn ledges_with(
    windows: &[WindowInfo],
    index: usize,
    screens: &[ScreenRect],
    (headroom, legroom): (i32, i32),
) -> Vec<Ledge> {
    let window = &windows[index];
    let edge = window.rect;
    if window.is_maximized || edge.is_empty() {
        return Vec::new();
    }
    let mut free = Vec::new();
    for s in screens {
        if s.y + headroom <= edge.y && edge.y + legroom <= s.bottom() {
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
fn find_seat(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    wanted: Option<WindowId>,
    roll: f32,
) -> Option<(usize, i32)> {
    find_seat_with(windows, screens, wanted, roll, LEAST_LEGROOM_PX)
}

/// The same with this much room below.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn find_seat_with(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    wanted: Option<WindowId>,
    roll: f32,
    legroom: i32,
) -> Option<(usize, i32)> {
    let mut best: Option<(usize, Ledge)> = None;
    for (index, window) in windows.iter().enumerate() {
        if wanted.is_some_and(|id| id != window.id) {
            continue;
        }
        let Some(longest) = ledges_with(windows, index, screens, (HEADROOM_PX, legroom))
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

/// The windows as the user thinks of them: the active one, then from front to
/// back. While they talk to the figure none is active, and the front one was.
fn active_first(windows: &[WindowInfo]) -> impl Iterator<Item = WindowId> {
    let is_active = |w: &&WindowInfo| w.is_foreground;
    let active = windows.iter().filter(is_active);
    let others = windows.iter().filter(|w| !w.is_foreground);
    active.chain(others).map(|w| w.id)
}

/// The windows it may climb onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Onto {
    Any,
    /// The active one if there is room, otherwise the next one.
    Active,
    Only(WindowId),
}

/// Somebody who wants to look over a window.
#[derive(Debug, Clone, Copy)]
struct Lookout {
    stand: Option<Stand>,
    /// It is behind all windows: none may be where its head will be.
    needs_air: bool,
}

impl Lookout {
    fn height(self) -> i32 {
        self.stand
            .map_or(USUAL_HEIGHT_PX, |stand| stand.height)
            .max(1)
    }

    /// Where its head and its arms are while it looks over an edge at `seat`.
    fn head(self, seat: ScreenPoint) -> ScreenRect {
        let (up, side) = LOOKOUT;
        let (up, side) = (self.height() * up / 100, self.height() * side / 100);
        ScreenRect::new(seat.x - side, seat.y - up, side * 2, up)
    }

    /// The place on an edge where it can look over it, like
    /// [`find_seat`] preferably not on the active window.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn find(
        self,
        windows: &[WindowInfo],
        screens: &[ScreenRect],
        roll: f32,
    ) -> Option<(usize, i32)> {
        let height = self.height();
        let headroom = (height * LOOKOUT.0 / 100).max(LEAST_HEADROOM_PX);
        let side = height * LOOKOUT.1 / 100;
        let hides = |rect: ScreenRect, x: i32| {
            let screen = (screens.iter())
                .find(|s| s.x <= x && x < s.right() && s.y <= rect.y && rect.y < s.bottom());
            screen.is_some_and(|screen| {
                let floor = floor_of(screens, *screen, self.stand);
                (floor - rect.y) * 100 >= height * HIDES_STANDING
                    || (floor - rect.bottom()) * 100 <= height * HIDES_SQUATTING
            })
        };
        let places = windows.iter().enumerate().filter_map(|(index, window)| {
            let edge = window.rect;
            let mut free = ledges_with(windows, index, screens, (headroom, LEGROOM_PX));
            if self.needs_air {
                let others = windows.iter().filter(|w| w.id != window.id);
                for other in others.map(|w| w.rect) {
                    if other.y >= edge.y || other.bottom() <= edge.y - headroom {
                        continue;
                    }
                    free = free
                        .into_iter()
                        .flat_map(|l| {
                            let (left, right) = (other.x - side, other.right() + side);
                            [
                                Ledge {
                                    from: l.from,
                                    to: l.to.min(left),
                                },
                                Ledge {
                                    from: l.from.max(right),
                                    to: l.to,
                                },
                            ]
                        })
                        .filter(|l| l.from <= l.to)
                        .collect();
                }
            }
            let longest = free.into_iter().max_by_key(|l| l.to - l.from)?;
            hides(edge, longest.from).then_some((index, longest))
        });
        let (index, ledge) = places.min_by_key(|(index, _)| windows[*index].is_foreground)?;
        let along = (ledge.to - ledge.from) as f32 * roll.clamp(0.0, 1.0);
        Some((index, ledge.from + along as i32))
    }
}

/// Two seats `apart` from each other on one edge, the left one first. Like
/// [`find_seat`] preferably not on the active window.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn find_two(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    apart: i32,
    roll: f32,
) -> Option<(usize, i32, i32)> {
    let edges = (0..windows.len()).filter_map(|index| {
        let ledges = ledges_with(windows, index, screens, (HEADROOM_PX, LEGROOM_PX)).into_iter();
        let longest = ledges.max_by_key(|l| l.to - l.from)?;
        (longest.to - longest.from >= apart).then_some((index, longest))
    });
    let (index, ledge) = edges.min_by_key(|(index, _)| windows[*index].is_foreground)?;
    let spare = (ledge.to - ledge.from - apart) as f32 * roll.clamp(0.0, 1.0);
    let left = ledge.from + spare as i32;
    Some((index, left, left + apart))
}

/// Two seats on different windows from which two of this `height` can throw a
/// ball to each other, the left one first, each with its window. Preferably not
/// on the active window.
fn find_across(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    height: i32,
) -> Option<[(usize, i32); 2]> {
    let (least, best, most) = (height * 17 / 10, height * 26 / 10, height * 4);
    let seats: Vec<(usize, Ledge)> = (0..windows.len())
        .flat_map(|index| {
            ledges_with(windows, index, screens, (HEADROOM_PX, LEGROOM_PX))
                .into_iter()
                .map(move |ledge| (index, ledge))
        })
        .collect();
    let pairs = seats.iter().flat_map(|left| {
        seats.iter().filter_map(move |right| {
            let (edge, other) = (windows[left.0].rect.y, windows[right.0].rect.y);
            if left.0 == right.0 || (edge - other).abs() > height {
                return None;
            }
            // As far apart as is best, each on its own edge.
            let (mut from, mut to) = (left.1.to, right.1.from);
            if to - from < best {
                to = (from + best).clamp(right.1.from, right.1.to);
                from = (to - best).clamp(left.1.from, left.1.to);
            }
            let apart = to - from;
            // The ball must not fly out at the top.
            let top = edge.min(other) - height / 2 - apart * BALL_FLIES_HIGH / 100;
            let is_seen = screens
                .iter()
                .any(|s| (s.x..s.right()).contains(&from) && top >= s.y);
            let fits = (least..=most).contains(&apart) && is_seen;
            fits.then_some([(left.0, from), (right.0, to)])
        })
    });
    pairs.min_by_key(|[left, right]| {
        let is_used = windows[left.0].is_foreground || windows[right.0].is_foreground;
        (is_used, (right.1 - left.1 - best).abs())
    })
}

/// The nearest seat to `x` on another window than `current`.
fn find_next(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    current: Option<WindowId>,
    x: i32,
) -> Option<(usize, i32)> {
    (0..windows.len())
        .filter(|&index| Some(windows[index].id) != current)
        .flat_map(|index| {
            ledges(windows, index, screens, HEADROOM_PX)
                .into_iter()
                .map(move |ledge| (index, x.clamp(ledge.from, ledge.to)))
        })
        .min_by_key(|(_, seat)| (seat - x).abs())
}

/// Another window that can be reached with one jump from `seat` on `current`.
fn find_hop(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    current: WindowId,
    seat: ScreenPoint,
) -> Option<(usize, i32)> {
    find_next(windows, screens, Some(current), seat.x).filter(|&(index, x)| {
        let way = ScreenPoint::new(x - seat.x, windows[index].rect.y - seat.y);
        way.x.abs() <= HOP_PX && (-HOP_UP_PX..=HOP_DOWN_PX).contains(&way.y)
    })
}

/// A corner of the window where one can look and get down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Corner {
    at: ScreenPoint,
    /// Too high to jump.
    high: bool,
}

/// Corners that can be reached from `seat` and have free air beside them.
fn corners(
    windows: &[WindowInfo],
    index: usize,
    screens: &[ScreenRect],
    seat: ScreenPoint,
) -> Vec<Corner> {
    let edge = windows[index].rect;
    [(edge.x, -1), (edge.right(), 1)]
        .into_iter()
        .filter_map(|(x, side)| {
            let outside = x + side * SIDE_ROOM_PX;
            let screen = screens.iter().find(|s| {
                s.x <= outside.min(seat.x)
                    && outside.max(seat.x) < s.right()
                    && s.y + STAND_ROOM_PX <= edge.y
                    && edge.y < s.bottom()
            })?;
            let (from, to) = (seat.x.min(x), seat.x.max(x));
            let covered = windows[..index].iter().map(|w| w.rect).any(|w| {
                w.x < to && from < w.right() && w.y < edge.y + STRIP_PX && w.bottom() > edge.y
            });
            (!covered).then_some(Corner {
                at: ScreenPoint::new(x, edge.y),
                high: screen.bottom() - edge.y > JUMP_PX,
            })
        })
        .collect()
}

/// The seat right beside a ladder at the left corner. At the right one its legs
/// would hang over the buttons.
fn seat_by_ladder(
    windows: &[WindowInfo],
    index: usize,
    screens: &[ScreenRect],
    height: i32,
) -> Option<(i32, ScreenPoint)> {
    let (along, room) = BESIDE_LADDER;
    let edge = windows[index].rect;
    let x = edge.x + (height * along / 100).max(HALF_WIDTH_PX);
    let headroom = (height * room / 100).max(LEAST_HEADROOM_PX);
    let free = ledges(windows, index, screens, headroom);
    let is_free = free.iter().any(|l| l.from <= x && x <= l.to);
    is_free.then_some((x, ScreenPoint::new(edge.x, edge.y)))
}

/// A window for a ladder, the seat on it and the corner beside which there is
/// room for a buddy this high.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn find_ladder(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    wanted: Option<WindowId>,
    height: i32,
    rolls: (f32, f32),
) -> Option<(usize, i32, ScreenPoint)> {
    let has_place = |x: i32, corner: ScreenPoint| {
        let side = if corner.x > x { 1 } else { -1 };
        screens.iter().any(|s| {
            let up = s.bottom() - corner.y;
            let (share, own, more) = LADDER_ROOM;
            let away = (up * share).min(height * LADDER_AWAY);
            let outside = corner.x + side * ((away + height * own) / 100 + more);
            s.x <= outside.min(x)
                && outside.max(x) < s.right()
                && s.y <= corner.y
                && up * 100 >= height * LADDER_HEIGHT
        })
    };
    let mut places = Vec::new();
    for (index, window) in windows.iter().enumerate() {
        if wanted.is_some_and(|id| id != window.id) {
            continue;
        }
        let before = places.len();
        for ledge in ledges(windows, index, screens, HEADROOM_PX) {
            let along = (ledge.to - ledge.from) as f32 * rolls.1.clamp(0.0, 1.0);
            let x = ledge.from + along as i32;
            let seat = ScreenPoint::new(x, window.rect.y);
            for corner in corners(windows, index, screens, seat) {
                if has_place(x, corner.at) {
                    places.push((index, x, corner.at));
                }
            }
        }
        if places.len() == before
            && let Some((x, corner)) = seat_by_ladder(windows, index, screens, height)
            && has_place(x, corner)
        {
            places.push((index, x, corner));
        }
    }
    let pick = (rolls.0 * places.len() as f32) as usize;
    places
        .get(pick.min(places.len().saturating_sub(1)))
        .copied()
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

/// How it makes use of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// On its upper edge.
    Sits,
    /// There as well, on its belly.
    Lies,
    /// On the floor, on its belly or in some other pose.
    OnFloor(FloorPose),
    /// Behind it, looking over the edge.
    Peeks,
    /// Against its side.
    Leans {
        /// Where the window is, seen from the buddy.
        side: HorizontalDirection,
        /// On the floor instead of standing.
        sits: bool,
        /// Heights on the screen where the side has to be there.
        rest: (i32, i32),
    },
}

impl How {
    const fn is_on_edge(self) -> bool {
        matches!(self, Self::Sits | Self::Lies)
    }

    /// Without the window it falls over.
    const fn needs_support(self) -> bool {
        matches!(self, Self::Lies | Self::Leans { .. })
    }

    /// What becomes of it when its window goes away `speed` px/s fast; up to
    /// `steady` it keeps its balance.
    const fn loses(self, reason: &'static str, speed: i32, steady: i32) -> Keep {
        match self {
            Self::Leans { sits: false, .. } if speed <= steady => Keep::Stumbles(reason),
            _ => Keep::Falls(reason),
        }
    }
}

/// Which side of `rect` a buddy leans on that has the window on its `side`.
const fn leaned_x(rect: ScreenRect, side: HorizontalDirection) -> i32 {
    match side {
        HorizontalDirection::Right => rect.x,
        HorizontalDirection::Left => rect.right(),
    }
}

/// Is that side of `windows[index]` there and in front at these heights?
pub(crate) fn holds(
    windows: &[WindowInfo],
    index: usize,
    side: HorizontalDirection,
    rest: (i32, i32),
) -> bool {
    let window = &windows[index];
    let x = leaned_x(window.rect, side);
    let is_there = window.rect.y <= rest.0 && window.rect.bottom() >= rest.1;
    let covered = windows[..index].iter().map(|w| w.rect).any(|w| {
        w.x < x + STRIP_PX && w.right() > x - STRIP_PX && w.y < rest.1 && w.bottom() > rest.0
    });
    is_there && !window.is_maximized && !covered
}

/// The nearest side of a window to lean on for a buddy at `stand`: the window,
/// where it is seen from there, and the heights that carry it.
fn find_side(
    windows: &[WindowInfo],
    screens: &[ScreenRect],
    stand: Stand,
    sits: bool,
) -> Option<(usize, HorizontalDirection, (i32, i32))> {
    let screen = screens
        .iter()
        .find(|s| s.x <= stand.at.x && stand.at.x < s.right())?;
    let part = |percent: i32| stand.height * percent / 100;
    let (low, high) = if sits { BACK_REST } else { SHOULDER_REST };
    let rest = (stand.at.y - part(high), stand.at.y - part(low));
    let room = part(if sits { SITTING_ROOM } else { STANDING_ROOM });
    (0..windows.len())
        .flat_map(|index| {
            [HorizontalDirection::Left, HorizontalDirection::Right].map(|side| (index, side))
        })
        .filter(|&(index, side)| {
            let x = leaned_x(windows[index].rect, side);
            let outside = x - side.sign() * room;
            screen.x <= x.min(outside)
                && x.max(outside) <= screen.right()
                && holds(windows, index, side, rest)
        })
        .min_by_key(|&(index, side)| (leaned_x(windows[index].rect, side) - stand.at.x).abs())
        .map(|(index, side)| (index, side, rest))
}

/// The seat on one of `ledges` that is nearest to `x`.
fn nearest(ledges: Vec<Ledge>, x: i32) -> Option<i32> {
    let seats = ledges.into_iter().map(|l| x.clamp(l.from, l.to));
    seats.min_by_key(|seat| (seat - x).abs())
}

/// Those with enough room to lie down.
fn couches(ledges: Vec<Ledge>) -> Vec<Ledge> {
    let inner = ledges.into_iter().map(|l| Ledge {
        from: l.from + LYING_PX,
        to: l.to - LYING_PX,
    });
    inner.filter(|l| l.from <= l.to).collect()
}

/// Like [`find_seat`] with enough room to lie down.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn find_couch(windows: &[WindowInfo], screens: &[ScreenRect], roll: f32) -> Option<(usize, i32)> {
    (0..windows.len())
        .filter_map(|index| {
            couches(ledges(windows, index, screens, HEADROOM_PX))
                .into_iter()
                .max_by_key(|l| l.to - l.from)
                .map(|l| (index, l.from + ((l.to - l.from) as f32 * roll) as i32))
        })
        .min_by_key(|(index, _)| windows[*index].is_foreground)
}

/// Minimized windows are put far away.
const fn is_put_away(rect: ScreenRect) -> bool {
    rect.x <= -30_000 && rect.y <= -30_000
}

/// The current seat.
#[derive(Debug, Clone, Copy)]
struct Sitting {
    how: How,
    /// Visible frame of the window when the stage was last told.
    rect: ScreenRect,
    /// Tells an old follower that its seat was given up.
    turn: u64,
    window: WindowId,
    /// It gets up with a ladder.
    ladder: Option<LadderPlace>,
    /// Seat relative to the left end of the edge.
    offset: i32,
    seat: ScreenPoint,
    until: Instant,
    /// How long it wants to be there.
    stay: Duration,
    arrive_by: Instant,
    arrived: bool,
    /// It wants to get down; somebody should decide how.
    time_over: bool,
    /// Somebody was told so.
    asked: bool,
    /// It walks around until then at the latest.
    trip_until: Option<Instant>,
    /// Width of the window when it started to walk around on it.
    width: Option<i32>,
    /// When the window it leans on began to slip away.
    slips_since: Option<Instant>,
}

impl Sitting {
    /// Sends it there.
    const fn message(&self) -> DaemonToStage {
        let window = self.window;
        match self.how {
            How::Peeks => DaemonToStage::PeekOverWindow {
                window,
                rect: self.rect,
                spot: self.seat,
            },
            How::Leans { side, sits, .. } => DaemonToStage::LeanOnWindow {
                window,
                at: self.seat,
                side,
                sits,
            },
            How::OnFloor(pose) => DaemonToStage::LieOnFloor {
                at: self.seat,
                pose,
            },
            How::Sits | How::Lies => DaemonToStage::SitOnWindow {
                window,
                seat: self.seat,
                lies: matches!(self.how, How::Lies),
                ladder: self.ladder,
            },
        }
    }
}

#[derive(Debug, Default)]
struct State {
    /// All monitors, and those with windows it may sit on.
    all: Vec<ScreenRect>,
    screens: Vec<ScreenRect>,
    sitting: Option<Sitting>,
    /// The window the stage said it is on. It only tells when that changes.
    reported: Option<WindowId>,
    /// Where it stood last.
    stand: Option<Stand>,
    /// All windows are before it.
    is_behind: bool,
    turns: u64,
    /// So fast (px/s) a window may be pulled away without making it fall.
    steady: i32,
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
        state.screens.clone_from(&screens);
        state.all = screens;
    }

    /// How fast (px/s) a window may be pulled away from it without making it
    /// fall.
    pub(crate) fn set_steadiness(&self, px_per_s: i32) {
        self.lock().steady = px_per_s;
    }

    /// Where it stands now, and whether it is behind all windows.
    pub(crate) fn knows(&self, stand: Option<Stand>, is_behind: bool) {
        let mut state = self.lock();
        state.stand = stand;
        state.is_behind = is_behind;
    }

    /// The monitors it may go to.
    pub(crate) fn screens(&self) -> Vec<ScreenRect> {
        self.lock().screens.clone()
    }

    /// All monitors.
    pub(crate) fn all_screens(&self) -> Vec<ScreenRect> {
        self.lock().all.clone()
    }

    /// Only sits on windows of the monitor `home` from now on, or on any.
    pub(crate) fn stays_on(&self, home: Option<ScreenRect>) {
        let mut state = self.lock();
        state.screens = home.map_or_else(|| state.all.clone(), |home| vec![home]);
    }

    /// What the stage says it sits on. Returns the window it has just landed on.
    pub fn stage_seated(&self, seated_on: Option<WindowId>) -> Option<WindowId> {
        let mut state = self.lock();
        state.reported = seated_on;
        let sitting = state.sitting.as_mut()?;
        let mut lands = None;
        if seated_on == Some(sitting.window) {
            if !sitting.arrived && sitting.how == How::Peeks {
                // Getting up there takes a while.
                sitting.until = sitting.until.max(Instant::now() + sitting.stay);
            }
            let is_soft = sitting.how.is_on_edge() && sitting.ladder.is_none();
            lands = (is_soft && !sitting.arrived && sitting.window != WindowId::FLOOR)
                .then_some(sitting.window);
            sitting.arrived = true;
        } else if sitting.arrived {
            // Picked up, pushed a window, went for a walk.
            state.sitting = None;
        }
        lands
    }

    /// Does it sit or is it on its way to a seat?
    #[must_use]
    pub fn is_sitting(&self) -> bool {
        self.lock().sitting.is_some()
    }

    /// On its way to a seat.
    pub(crate) fn is_on_its_way(&self) -> bool {
        self.lock().sitting.is_some_and(|s| !s.arrived)
    }

    /// On an edge, or looks over one.
    pub(crate) fn is_up(&self) -> bool {
        (self.lock().sitting).is_some_and(|s| s.how.is_on_edge() || s.how == How::Peeks)
    }

    /// The window it leans on.
    pub(crate) fn support(&self) -> Option<WindowId> {
        let sitting = self.lock().sitting?;
        matches!(sitting.how, How::Leans { .. }).then_some(sitting.window)
    }

    /// Does it sit upright on the edge of a window or is it on its way there?
    pub(crate) fn sits_upright(&self) -> bool {
        self.lock().sitting.is_some_and(|s| s.how == How::Sits)
    }

    /// Does it lie on its belly on a window or is it about to?
    pub(crate) fn lies(&self) -> bool {
        self.lock().sitting.is_some_and(|s| s.how == How::Lies)
    }

    /// What it does on the floor or is about to do there.
    pub(crate) fn floor_pose(&self) -> Option<FloorPose> {
        match self.lock().sitting?.how {
            How::OnFloor(pose) => Some(pose),
            _ => None,
        }
    }

    /// How it sits, lies or leans, for the model.
    pub(crate) fn posture(&self, prompts: PromptLanguage) -> Option<&'static str> {
        let sitting = self.lock().sitting.filter(|s| s.arrived)?;
        Some(match sitting.how {
            How::Sits => prompts.pick(
                "Du sitzt gerade oben auf der Kante eines Fensters.",
                "You are sitting on the upper edge of a window.",
            ),
            How::Lies => prompts.pick(
                "Du liegst gerade bäuchlings oben auf einem Fenster.",
                "You are lying on your belly on top of a window.",
            ),
            How::OnFloor(FloorPose::Back) => prompts.pick(
                "Du liegst gerade flach auf dem Rücken auf dem Boden.",
                "You are lying flat on your back on the floor.",
            ),
            How::OnFloor(FloorPose::Front) => prompts.pick(
                "Du liegst gerade flach auf dem Bauch auf dem Boden, die Wange auf den Händen, und döst.",
                "You are lying flat on your stomach on the floor, your cheek on your hands, and dozing.",
            ),
            How::OnFloor(FloorPose::Side) => prompts.pick(
                "Du liegst gerade auf der Seite auf dem Boden, dem Nutzer zugewandt.",
                "You are lying on your side on the floor, facing the user.",
            ),
            How::OnFloor(FloorPose::SideAway) => prompts.pick(
                "Du liegst gerade auf der Seite auf dem Boden, mit dem Rücken zum Nutzer.",
                "You are lying on your side on the floor with your back to the user.",
            ),
            How::OnFloor(FloorPose::Meditation) => prompts.pick(
                "Du sitzt gerade im Schneidersitz auf einer Matte und meditierst.",
                "You are sitting cross-legged on a mat and meditating.",
            ),
            How::OnFloor(FloorPose::Yoga) => prompts.pick(
                "Du machst gerade Yoga auf einer Matte.",
                "You are doing yoga on a mat.",
            ),
            How::OnFloor(FloorPose::Belly) => prompts.pick(
                "Du liegst gerade bäuchlings auf dem Boden.",
                "You are lying on your belly on the floor.",
            ),
            How::Peeks => prompts.pick(
                "Du schaust gerade hinter einem Fenster hervor.",
                "You are peeking out from behind a window.",
            ),
            How::Leans { sits: true, .. } => prompts.pick(
                "Du sitzt gerade auf dem Boden und lehnst mit dem Rücken an einem Fenster.",
                "You are sitting on the floor with your back against a window.",
            ),
            How::Leans { .. } => prompts.pick(
                "Du lehnst gerade im Stehen an der Seite eines Fensters.",
                "You are leaning against the side of a window.",
            ),
        })
    }

    /// Does it sit already, not only on its way?
    #[must_use]
    pub fn has_arrived(&self) -> bool {
        self.lock()
            .sitting
            .is_some_and(|s| s.arrived && s.how.is_on_edge())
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
        self.sit_where(stay, How::Sits, |windows, screens| {
            find_seat(windows, screens, wanted, roll)
        })
    }

    /// Where the user means when they ask it to sit on a window: the active one,
    /// or the next one with room for it.
    pub(crate) fn window_to_sit_on(&self) -> Option<WindowId> {
        let windows = self.desktop.get_visible_windows().ok()?;
        let state = self.lock();
        active_first(&windows)
            .find(|id| find_seat(&windows, &state.screens, Some(*id), 0.5).is_some())
    }

    /// The window to climb onto when the user asks for it, the active one first
    /// but not the one it is on, and whether there is room for a ladder.
    pub(crate) fn window_to_climb(&self) -> Option<(WindowId, bool)> {
        let height = self.lookout().height();
        let windows = self.desktop.get_visible_windows().ok()?;
        let state = self.lock();
        let here = state.sitting.map(|s| s.window);
        active_first(&windows)
            .filter(|id| Some(*id) != here)
            .find_map(|id| {
                let ladder = find_ladder(&windows, &state.screens, Some(id), height, (0.0, 0.5));
                if ladder.is_some() {
                    return Some((id, true));
                }
                let seat = find_seat(&windows, &state.screens, Some(id), 0.5);
                seat.map(|_| (id, false))
            })
    }

    /// Like [`Self::sit`] on any window, with its legs hanging down. If it sits
    /// that way already, it stays there.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn sit_with_legroom(&self, roll: f32, stay: Duration) -> Result<(), PerchError> {
        if self.is_sitting() && self.has_legroom() {
            return Ok(());
        }
        self.sit_where(stay, How::Sits, |windows, screens| {
            find_seat_with(windows, screens, None, roll, LEGROOM_PX)
        })
        .map(|_| ())
    }

    /// Is there room for its legs below where it sits?
    pub(crate) fn has_legroom(&self) -> bool {
        let state = self.lock();
        state.sitting.is_some_and(|s| {
            (state.screens.iter()).any(|screen| {
                screen.x <= s.seat.x
                    && s.seat.x < screen.right()
                    && s.seat.y + LEGROOM_PX <= screen.bottom()
            })
        })
    }

    /// Hops onto `window`, as near to `x` as there is room. Less room above it
    /// will do: the user wants it there. Must be called inside the tokio
    /// runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn sit_near(
        &self,
        window: WindowId,
        x: i32,
        stay: Duration,
    ) -> Result<WindowInfo, PerchError> {
        self.sit_where(stay, How::Sits, |windows, screens| {
            let index = windows.iter().position(|w| w.id == window)?;
            let seat = nearest(ledges(windows, index, screens, LEAST_HEADROOM_PX), x)?;
            Some((index, seat))
        })
    }

    /// Where it leans standing against a window, desktop x of its middle.
    pub(crate) fn leans_at(&self) -> Option<i32> {
        let sitting = self.lock().sitting.filter(|s| s.arrived)?;
        match sitting.how {
            How::Leans {
                side, sits: false, ..
            } => Some(sitting.seat.x - side.sign() * HALF_WIDTH_PX),
            _ => None,
        }
    }

    /// Does it sit or lie on `window` or is it on its way there?
    pub(crate) fn is_on(&self, window: WindowId) -> bool {
        let sitting = self.lock().sitting;
        sitting.is_some_and(|s| s.window == window && s.how.is_on_edge())
    }

    /// Sits down beside `other`, `apart` from it, on any window with room for
    /// two; `is_left`: on the left. Must be called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`]; then neither sits down.
    pub(crate) fn sit_beside(
        &self,
        other: &Self,
        is_left: bool,
        apart: i32,
        roll: f32,
        stay: Duration,
    ) -> Result<(), PerchError> {
        let windows = self.desktop.get_visible_windows()?;
        let (index, left, right) =
            find_two(&windows, &self.screens(), apart, roll).ok_or(PerchError::NoSeat)?;
        let window = windows[index].id;
        self.sit_both(other, is_left, [(window, left), (window, right)], stay)
    }

    /// Sits down opposite of `other`, each on a window of its own, so that two
    /// of this `height` can throw a ball to each other; `is_left`: on the left.
    /// Must be called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`]; then neither sits down.
    pub(crate) fn sit_across(
        &self,
        other: &Self,
        is_left: bool,
        height: i32,
        stay: Duration,
    ) -> Result<(), PerchError> {
        let windows = self.desktop.get_visible_windows()?;
        let seats = find_across(&windows, &self.screens(), height).ok_or(PerchError::NoSeat)?;
        let seats = seats.map(|(index, x)| (windows[index].id, x));
        self.sit_both(other, is_left, seats, stay)
    }

    /// The left and the right one of these `seats`.
    fn sit_both(
        &self,
        other: &Self,
        is_left: bool,
        [left, right]: [(WindowId, i32); 2],
        stay: Duration,
    ) -> Result<(), PerchError> {
        let (mine, theirs) = if is_left {
            (left, right)
        } else {
            (right, left)
        };
        let find = |(window, x)| {
            move |windows: &[WindowInfo], _: &[ScreenRect]| {
                let index = windows.iter().position(|w| w.id == window)?;
                Some((index, x))
            }
        };
        self.sit_where(stay, How::Sits, find(mine))?;
        if let Err(err) = other.sit_where(stay, How::Sits, find(theirs)) {
            self.leave();
            return Err(err);
        }
        Ok(())
    }

    /// Sits down on the nearest window but the one it sits on. `x` is where it
    /// stands. Returns the window. Must be called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn sit_on_next(&self, x: Option<i32>, stay: Duration) -> Result<WindowInfo, PerchError> {
        let current = self.lock().sitting.map(|s| s.window);
        self.sit_where(stay, How::Sits, |windows, screens| {
            let x = x.or_else(|| screens.first().map(|s| s.x + s.width / 2));
            find_next(windows, screens, current, x?)
        })
    }

    /// Jumps from the window it sits on straight to another one nearby and stays
    /// there for `stay`. Returns the window. Must be called inside the tokio
    /// runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn hop(&self, stay: Duration) -> Result<WindowInfo, PerchError> {
        let sitting = self.lock().sitting;
        let now = Instant::now();
        let sitting = sitting
            .filter(|s| s.arrived && s.how.is_on_edge())
            .ok_or(PerchError::NotSitting)?;
        if sitting.trip_until.is_some_and(|until| now < until) {
            return Err(PerchError::OnItsWay);
        }
        self.sit_where(stay, How::Sits, |windows, screens| {
            find_hop(windows, screens, sitting.window, sitting.seat)
        })
    }

    /// The user let go of the buddy with its seat at `at`: it stays for `stay`
    /// on the window edge below, if there is one. Returns the window. Must be
    /// called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn catch(&self, at: ScreenPoint, stay: Duration) -> Result<WindowInfo, PerchError> {
        self.sit_where(stay, How::Sits, |windows, screens| {
            find_landing(windows, screens, at)
        })
    }

    /// Lies down on its belly for `stay`, on the window it sits on if there is
    /// room and otherwise on any suitable one. Returns the window. Must be called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn lie_down(&self, roll: f32, stay: Duration) -> Result<WindowInfo, PerchError> {
        let here = self.lock().sitting.filter(|s| s.how.is_on_edge());
        let here = here.map(|s| (s.window, s.seat.x));
        self.sit_where(stay, How::Lies, |windows, screens| {
            here.and_then(|(window, x)| {
                let index = windows.iter().position(|w| w.id == window)?;
                let free = ledges(windows, index, screens, LEAST_HEADROOM_PX);
                Some((index, nearest(couches(free), x)?))
            })
            .or_else(|| find_couch(windows, screens, roll))
        })
    }

    /// Climbs onto a window with a ladder and sits there for `stay`. `rolls`
    /// (0..1) pick the window and the seat. Returns the window. Must be called
    /// inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn climb_ladder(
        &self,
        onto: Onto,
        stand: Stand,
        rolls: (f32, f32),
        stay: Duration,
    ) -> Result<WindowInfo, PerchError> {
        if self.hub.connected_stages() == 0 {
            return Err(PerchError::NoStage);
        }
        if self.is_sitting() {
            return Err(PerchError::OnItsWay);
        }
        let mut windows = self.desktop.get_visible_windows()?;
        let mut state = self.lock();
        let find = |wanted| find_ladder(&windows, &state.screens, wanted, stand.height, rolls);
        let place = match onto {
            Onto::Any => find(None),
            Onto::Active => active_first(&windows).find_map(|id| find(Some(id))),
            Onto::Only(id) => find(Some(id)),
        };
        let (index, x, edge) = place.ok_or(PerchError::NoCorner)?;
        let window = windows.swap_remove(index);
        let ladder = LadderPlace {
            edge,
            height: window.rect.height.unsigned_abs(),
        };
        let seat = ScreenPoint::new(x, window.rect.y);
        let place = (window.id, window.rect);
        self.settle_with(&mut state, place, How::Sits, seat, stay, Some(ladder));
        Ok(window)
    }

    /// The ladder fell over, and it with it: it is on its way nowhere.
    pub(crate) fn fell_from_ladder(&self) {
        let mut state = self.lock();
        if (state.sitting).is_some_and(|s| s.ladder.is_some() && !s.arrived) {
            state.sitting = None;
        }
    }

    /// Lies down on the floor for `stay` near `x` or does yoga there, where
    /// there is room for all of it. Must be called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn lie_on_floor(
        &self,
        x: i32,
        pose: FloorPose,
        stay: Duration,
    ) -> Result<(), PerchError> {
        if self.hub.connected_stages() == 0 {
            return Err(PerchError::NoStage);
        }
        let mut state = self.lock();
        let screen = (state.screens.iter())
            .min_by_key(|s| (x - x.clamp(s.x, s.right())).abs())
            .copied()
            .ok_or(PerchError::NoStage)?;
        let room = HALF_WIDTH_PX + LYING_PX;
        let (from, to) = (screen.x + room, screen.right() - room);
        let x = x.clamp(from.min(to), to.max(from));
        // The stage knows where the floor is.
        let at = ScreenPoint::new(x, screen.bottom() - 1);
        let place = (WindowId::FLOOR, screen);
        self.settle(&mut state, place, How::OnFloor(pose), at, stay);
        Ok(())
    }

    /// Leans against the nearest side of a window from where it stands;
    /// `sits`: on the floor with its back to it. Returns the window. Must be
    /// called inside the tokio runtime.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn lean(
        &self,
        stand: Stand,
        sits: bool,
        stay: Duration,
    ) -> Result<WindowInfo, PerchError> {
        if self.hub.connected_stages() == 0 {
            return Err(PerchError::NoStage);
        }
        if self.is_sitting() {
            return Err(PerchError::OnItsWay);
        }
        let mut windows = self.desktop.get_visible_windows()?;
        let mut state = self.lock();
        let (index, side, rest) =
            find_side(&windows, &state.screens, stand, sits).ok_or(PerchError::NothingToLeanOn)?;
        let window = windows.swap_remove(index);
        let at = ScreenPoint::new(leaned_x(window.rect, side), stand.at.y);
        self.settle(
            &mut state,
            (window.id, window.rect),
            How::Leans { side, sits, rest },
            at,
            stay,
        );
        Ok(window)
    }

    fn sit_where(
        &self,
        stay: Duration,
        how: How,
        find: impl FnOnce(&[WindowInfo], &[ScreenRect]) -> Option<(usize, i32)>,
    ) -> Result<WindowInfo, PerchError> {
        if self.hub.connected_stages() == 0 {
            return Err(PerchError::NoStage);
        }
        let mut windows = self.desktop.get_visible_windows()?;
        let mut state = self.lock();
        let (index, x) = find(&windows, &state.screens).ok_or(PerchError::NoSeat)?;
        let window = windows.swap_remove(index);
        let seat = ScreenPoint::new(x, window.rect.y);
        self.settle(&mut state, (window.id, window.rect), how, seat, stay);
        Ok(window)
    }

    /// Sends it to `seat` and keeps an eye on the window.
    fn settle(
        &self,
        state: &mut State,
        (window, rect): (WindowId, ScreenRect),
        how: How,
        seat: ScreenPoint,
        stay: Duration,
    ) {
        self.settle_with(state, (window, rect), how, seat, stay, None);
    }

    fn settle_with(
        &self,
        state: &mut State,
        (window, rect): (WindowId, ScreenRect),
        how: How,
        seat: ScreenPoint,
        stay: Duration,
        ladder: Option<LadderPlace>,
    ) {
        let now = Instant::now();
        let arrive_by = now
            + match how {
                _ if ladder.is_some() => CLIMB_WITHIN,
                How::Peeks => PEEKS_WITHIN,
                _ => ARRIVE_WITHIN,
            };
        state.turns += 1;
        let sitting = Sitting {
            how,
            rect,
            turn: state.turns,
            window,
            ladder,
            offset: seat.x - rect.x,
            seat,
            until: (now + stay).max(arrive_by),
            stay,
            arrive_by,
            arrived: false,
            time_over: false,
            asked: false,
            trip_until: None,
            // The corner with the ladder would be elsewhere.
            width: ladder.map(|_| rect.width),
            slips_since: None,
        };
        state.sitting = Some(sitting);
        self.hub.send(sitting.message());
        tokio::spawn(self.clone().follow(sitting.turn));
    }

    /// Hides it behind a window; it peeks over the edge for `stay`. `roll`
    /// (0..1) decides where.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn peek(&self, roll: f32, stay: Duration) -> Result<WindowInfo, PerchError> {
        if self.is_sitting() {
            return Err(PerchError::OnItsWay);
        }
        let lookout = self.lookout();
        self.sit_where(stay, How::Peeks, |windows, screens| {
            lookout.find(windows, screens, roll)
        })
    }

    fn lookout(&self) -> Lookout {
        let state = self.lock();
        Lookout {
            stand: state.stand,
            needs_air: state.is_behind,
        }
    }

    /// Whether there is a window it could look over right now.
    pub(crate) fn can_peek(&self) -> bool {
        let lookout = self.lookout();
        let windows = self.desktop.get_visible_windows().unwrap_or_default();
        lookout.find(&windows, &self.screens(), 0.5).is_some()
    }

    /// Whether it looks over the edge of a window right now.
    #[must_use]
    pub fn is_peeking(&self) -> bool {
        self.lock()
            .sitting
            .is_some_and(|s| s.how == How::Peeks && s.arrived)
    }

    /// `true` once after it has sat long enough: somebody has to decide how it
    /// gets down.
    #[must_use]
    pub fn take_time_over(&self) -> bool {
        let mut state = self.lock();
        state
            .sitting
            .as_mut()
            .is_some_and(|s| std::mem::take(&mut s.time_over))
    }

    /// Gets up and walks to a corner to look down; `decide` hears whether it
    /// is too high to jump and says how it gets down (`None` = it stays) and
    /// what it thinks. `rolls` (0..1) pick the corner and the next seat.
    ///
    /// # Errors
    /// See [`PerchError`].
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn explore(
        &self,
        rolls: (f32, f32),
        decide: impl FnOnce(bool) -> (Option<Descent>, String),
    ) -> Result<Option<Descent>, PerchError> {
        let windows = self.desktop.get_visible_windows()?;
        let mut state = self.lock();
        let State {
            screens, sitting, ..
        } = &mut *state;
        let sitting = sitting
            .as_mut()
            .filter(|s| s.arrived && s.how.is_on_edge())
            .ok_or(PerchError::NotSitting)?;
        let now = Instant::now();
        if sitting.trip_until.is_some_and(|until| now < until) {
            return Err(PerchError::OnItsWay);
        }
        let index = windows
            .iter()
            .position(|w| w.id == sitting.window)
            .ok_or(PerchError::NotSitting)?;
        let corners = corners(&windows, index, screens, sitting.seat);
        let pick = (rolls.0 * corners.len() as f32) as usize;
        let corner = corners
            .get(pick.min(corners.len().saturating_sub(1)))
            .ok_or(PerchError::NoCorner)?;
        let (descent, thought) = decide(corner.high);
        let rect = windows[index].rect;
        if descent.is_none() {
            // Back to some place on the stretch it sits on.
            let here = ledges(&windows, index, screens, LEAST_HEADROOM_PX)
                .into_iter()
                .find(|l| l.from <= sitting.seat.x && sitting.seat.x <= l.to);
            if let Some(ledge) = here {
                let along = (ledge.to - ledge.from) as f32 * rolls.1.clamp(0.0, 1.0);
                sitting.seat.x = ledge.from + along as i32;
                sitting.offset = sitting.seat.x - rect.x;
            }
        }
        sitting.width = Some(rect.width);
        sitting.trip_until = Some(now + TRIP);
        sitting.until = sitting.until.max(now + TRIP);
        self.hub.send(DaemonToStage::ExploreWindow {
            window: sitting.window,
            seat: sitting.seat,
            height: rect.height.unsigned_abs(),
            edge: Some(corner.at),
            descent,
            thought: Some(thought),
        });
        Ok(descent)
    }

    /// Gets up; `false` if it was not sitting.
    pub fn leave(&self) -> bool {
        self.gets_up(false, false)
    }

    /// `is_gone`: the window is no longer where it was; `stumbles`: it keeps its
    /// balance then.
    fn gets_up(&self, is_gone: bool, stumbles: bool) -> bool {
        let was = self.lock().sitting.take();
        if let Some(sitting) = was {
            self.hub.send(DaemonToStage::LeaveSeat {
                window: sitting.window,
                window_gone: is_gone
                    || (!matches!(sitting.how, How::OnFloor(_))
                        && self.desktop.window_info(sitting.window).is_err()),
                stumbles,
            });
        }
        was.is_some()
    }

    /// Its window is gone: on the way down it lands on the next one below, if
    /// there is one, and otherwise on the floor.
    fn drops(&self) {
        let was = self.lock().sitting;
        self.gets_up(true, false);
        let now = Instant::now();
        let Some(was) = was.filter(|s| {
            s.arrived && s.how.is_on_edge() && s.trip_until.is_none_or(|until| until <= now)
        }) else {
            return;
        };
        // Not above where it sat.
        let from = ScreenPoint::new(was.seat.x, was.seat.y + CATCH_BELOW_PX);
        let stay = (was.until - now).max(CAUGHT_STAY);
        let landed = self.sit_where(stay, How::Sits, |windows, screens| {
            let others = |w: &&WindowInfo| w.id != was.window;
            let left: Vec<WindowInfo> = windows.iter().filter(others).cloned().collect();
            let (index, x) = find_landing(&left, screens, from)?;
            let window = left[index].id;
            Some((windows.iter().position(|w| w.id == window)?, x))
        });
        if landed.is_ok() {
            tracing::info!("lands on the window below");
        }
    }

    async fn follow(self, turn: u64) {
        let mut interval = tokio::time::interval(FOLLOW_TICK);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut tick = 0u32;
        loop {
            interval.tick().await;
            tick = tick.wrapping_add(1);
            match self.keep_seat(turn, tick.is_multiple_of(LOOK_EVERY)) {
                Keep::Stay => {}
                Keep::Leave(reason) => {
                    tracing::info!(reason, "gets up from the window");
                    self.leave();
                    return;
                }
                Keep::Falls(reason) => {
                    tracing::info!(reason, "loses its support");
                    self.drops();
                    return;
                }
                Keep::Stumbles(reason) => {
                    tracing::info!(reason, "loses its support but not its balance");
                    self.gets_up(true, true);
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
            if !sitting.arrived || sitting.asked || !sitting.how.is_on_edge() {
                return Keep::Leave("sat long enough");
            }
            // Nobody decides how it gets down? Then it hops.
            if let Some(current) = self.lock().sitting.as_mut().filter(|s| s.turn == turn) {
                current.time_over = true;
                current.asked = true;
                current.until = now + TRIP;
            }
            return Keep::Stay;
        }
        if !sitting.arrived && now >= sitting.arrive_by {
            let mut state = self.lock();
            // It was there all the time, so the stage had nothing to tell.
            let is_there = state.reported == Some(sitting.window);
            let current = state.sitting.as_mut().filter(|s| s.turn == turn);
            let Some(current) = current.filter(|_| is_there) else {
                return Keep::Leave("did not get there");
            };
            current.arrived = true;
        }
        if matches!(sitting.how, How::OnFloor(_)) {
            return Keep::Stay;
        }
        let steady = self.lock().steady;
        let Ok(window) = self.desktop.window_info(sitting.window) else {
            return sitting.how.loses("window closed", SUDDEN_PX, steady);
        };
        let is_put_away = is_put_away(window.rect) && sitting.how != How::Peeks;
        if is_put_away || (sitting.how.needs_support() && window.is_maximized) {
            let reason = "window minimized or maximized";
            return sitting.how.loses(reason, SUDDEN_PX, steady);
        }
        if let How::Leans { side, rest, .. } = sitting.how {
            return self.keep_leaning(turn, &window, (side, rest), look_around);
        }
        if sitting.width.is_some_and(|w| w != window.rect.width) {
            return Keep::Leave("window resized");
        }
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
            let lookout = Lookout {
                stand: state.stand,
                needs_air: state.is_behind,
            };
            let has_air = |all: &[WindowInfo]| {
                let head = lookout.head(seat);
                !lookout.needs_air
                    || !(all.iter()).any(|w| w.id != sitting.window && overlap(&w.rect, &head))
            };
            match self.desktop.get_visible_windows() {
                Ok(all) if is_free(&all, sitting.window, seat, &state.screens) && has_air(&all) => {
                }
                _ => return Keep::Leave("window covered or hidden"),
            }
        }
        match &mut state.sitting {
            Some(current) if current.turn == turn => {
                if current.how == How::Peeks {
                    if seat != current.seat || window.rect != current.rect {
                        current.seat = seat;
                        current.rect = window.rect;
                        self.hub.send(current.message());
                    }
                } else if seat != current.seat {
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

    /// It leans on the `side` of `window`: pushed along it goes with it, but if
    /// the window goes away it falls.
    fn keep_leaning(
        &self,
        turn: u64,
        window: &WindowInfo,
        (side, rest): (HorizontalDirection, (i32, i32)),
        look_around: bool,
    ) -> Keep {
        let x = leaned_x(window.rect, side);
        let (how, steady) = {
            let state = self.lock();
            let Some(sitting) = state.sitting.filter(|s| s.turn == turn) else {
                return Keep::Gone;
            };
            (sitting.how, state.steady)
        };
        if window.rect.y > rest.0 || window.rect.bottom() < rest.1 {
            return how.loses("window moved up or down", SUDDEN_PX, steady);
        }
        if look_around {
            let Ok(all) = self.desktop.get_visible_windows() else {
                return Keep::Leave("windows unknown");
            };
            match all.iter().position(|w| w.id == window.id) {
                None => return how.loses("window hidden", SUDDEN_PX, steady),
                Some(index) if !holds(&all, index, side, rest) => {
                    return Keep::Leave("window covered");
                }
                Some(_) => {}
            }
        }
        let mut state = self.lock();
        let screens = state.screens.clone();
        let Some(current) = state.sitting.as_mut().filter(|s| s.turn == turn) else {
            return Keep::Gone;
        };
        // How far the window went away from it; below zero it pushes.
        let away = (x - current.seat.x) * side.sign();
        if away > SLIPS_PX {
            let now = Instant::now();
            let time = now - *current.slips_since.get_or_insert(now);
            if time < JERK_WITHIN && away <= HALF_WIDTH_PX {
                return Keep::Stay;
            }
            let ms = i32::try_from(time.max(FOLLOW_TICK).as_millis()).unwrap_or(i32::MAX);
            let speed = away.saturating_mul(1000) / ms;
            return how.loses("window pulled away", speed, steady);
        }
        current.slips_since = None;
        if away < 0 {
            let body = x - side.sign() * HALF_WIDTH_PX;
            if !screens.iter().any(|s| s.x <= body && body < s.right()) {
                return Keep::Leave("no room");
            }
            current.seat.x = x;
            self.hub.send(current.message());
        }
        Keep::Stay
    }
}

/// What to do after a look at the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    Stay,
    Leave(&'static str),
    /// What it leaned, lay or sat on is gone.
    Falls(&'static str),
    /// It leaned there and finds its feet again.
    Stumbles(&'static str),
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
    fn finds_room_for_two() {
        let mut active = window(1, ScreenRect::new(0, 300, 900, 500));
        active.is_foreground = true;
        let narrow = window(2, ScreenRect::new(1000, 400, 250, 300));
        let two = find_two(&[active.clone(), narrow], &[SCREEN], 170, 0.0);
        assert_eq!(two, Some((0, 60, 230)));
        let other = window(3, ScreenRect::new(1000, 400, 700, 300));
        let two = find_two(&[active, other], &[SCREEN], 170, 1.0);
        assert_eq!(two, Some((1, 1280, 1450)), "not where the user works");
        assert_eq!(find_two(&[], &[SCREEN], 170, 0.5), None);
    }

    #[test]
    fn finds_seats_to_throw_a_ball_from_window_to_window() {
        let at = |id, x, y, width| window(id, ScreenRect::new(x, y, width, 300));
        let (left, right) = (at(1, 100, 600, 500), at(2, 900, 500, 600));
        let pair = [left.clone(), right.clone()];
        let [(a, from), (b, to)] = find_across(&pair, &[SCREEN], 200).expect("two seats");
        assert_eq!((a, b), (0, 1));
        assert!((160..=540).contains(&from) && (960..=1440).contains(&to));
        assert_eq!(to - from, 610, "what is nearest to the best");
        // The order of the windows does not matter, only where they are.
        let turned = [right.clone(), left.clone()];
        assert_eq!(
            find_across(&turned, &[SCREEN], 200).map(|seats| seats.map(|s| s.1)),
            Some([from, to])
        );
        assert_eq!(find_across(&pair[..1], &[SCREEN], 200), None, "only one");
        let high = [at(1, 100, 230, 500), at(2, 900, 230, 600)];
        assert_eq!(find_across(&high, &[SCREEN], 200), None, "out at the top");
        let far = [at(1, 0, 600, 300), at(2, 1500, 600, 400)];
        assert_eq!(find_across(&far, &[SCREEN], 200), None, "too far");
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
    fn the_next_window_is_the_nearest_other_one() {
        let windows = [
            window(1, ScreenRect::new(0, 400, 600, 300)),
            window(2, ScreenRect::new(1300, 400, 600, 300)),
            window(3, ScreenRect::new(700, 500, 500, 300)),
        ];
        let next = |current, x| find_next(&windows, &[SCREEN], current, x);
        assert_eq!(next(None, 200), Some((0, 200)));
        assert_eq!(next(Some(WindowId(1)), 200), Some((2, 760)));
        assert_eq!(next(Some(WindowId(3)), 1100).map(|(i, _)| i), Some(1));
        assert_eq!(
            find_next(&windows[..1], &[SCREEN], Some(WindowId(1)), 0),
            None
        );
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
            how: How::Sits,
            ladder: None,
            rect: ScreenRect::default(),
            turn: 1,
            window: WindowId(1),
            offset: 300,
            seat: ScreenPoint::new(500, 400),
            until: now + Duration::from_secs(60),
            stay: Duration::from_secs(60),
            arrive_by: now + ARRIVE_WITHIN,
            arrived: false,
            time_over: false,
            asked: false,
            trip_until: None,
            width: None,
            slips_since: None,
        });
    }

    #[tokio::test(start_paused = true)]
    async fn peeks_over_a_window_for_a_while() {
        let (percher, desktop) = percher();
        seat(&percher);
        assert!(percher.peek(0.5, Duration::from_secs(9)).is_err(), "sits");
        if let Some(sitting) = &mut percher.lock().sitting {
            sitting.how = How::Peeks;
        }
        assert!(!percher.is_peeking(), "on its way");
        percher.stage_seated(Some(WindowId(1)));
        assert!(percher.is_peeking());
        assert!(
            percher
                .explore((0.0, 0.0), |_| (None, String::new()))
                .is_err()
        );
        let turn = 1;
        let mut rect = desktop.window_info(WindowId(1)).expect("window").rect;
        rect.height += 40;
        desktop.set_window_rect(WindowId(1), rect).expect("resize");
        assert_eq!(percher.keep_seat(turn, true), Keep::Stay);
        assert_eq!(percher.lock().sitting.map(|s| s.rect), Some(rect));
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(matches!(percher.keep_seat(turn, false), Keep::Leave(_)));
        assert!(!percher.take_time_over(), "needs no way down");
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
        assert_eq!(percher.keep_seat(1, false), Keep::Stay);
        assert!(percher.take_time_over(), "wants to get down");
        assert!(!percher.take_time_over(), "says so once");
        assert_eq!(
            percher
                .explore((0.0, 0.0), |_| (Some(Descent::Climb), String::new()))
                .ok(),
            Some(Some(Descent::Climb))
        );
        assert_eq!(percher.keep_seat(1, true), Keep::Stay);
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(matches!(percher.keep_seat(1, false), Keep::Leave(_)));
    }

    #[tokio::test(start_paused = true)]
    async fn walks_around_on_the_window() {
        let (percher, desktop) = percher();
        let look = |rolls| percher.explore(rolls, |_| (None, "Hm".into()));
        assert!(matches!(look((0.0, 0.0)), Err(PerchError::NotSitting)));
        seat(&percher);
        percher.stage_seated(Some(WindowId(1)));
        assert_eq!(look((0.9, 0.0)).ok(), Some(None));
        let at = percher.lock().sitting.map(|s| s.seat);
        assert_eq!(
            at,
            Some(ScreenPoint::new(200 + HALF_WIDTH_PX, 400)),
            "a new seat"
        );
        assert_eq!(percher.keep_seat(1, true), Keep::Stay);
        assert!(matches!(look((0.0, 0.0)), Err(PerchError::OnItsWay)));
        // At the monitor's border and behind another window there is no way down.
        desktop.insert_window(window(1, ScreenRect::new(0, 400, 1920, 500)));
        assert!(matches!(
            percher.keep_seat(1, true),
            Keep::Leave("window resized")
        ));
        tokio::time::advance(TRIP).await;
        assert!(matches!(look((0.0, 0.0)), Err(PerchError::NoCorner)));
    }

    #[test]
    fn knows_corners_and_how_high_they_are() {
        let seat = ScreenPoint::new(600, 400);
        let high = window(2, ScreenRect::new(200, 400, 1000, 500));
        let found = corners(std::slice::from_ref(&high), 0, &[SCREEN], seat);
        let at = |x, y, high| Corner {
            at: ScreenPoint::new(x, y),
            high,
        };
        assert_eq!(found, [at(200, 400, true), at(1200, 400, true)]);
        let top = window(4, ScreenRect::new(200, 200, 1000, 500));
        let below = ScreenPoint::new(600, 200);
        assert_eq!(corners(&[top], 0, &[SCREEN], below), [], "cannot stand");
        let front = window(1, ScreenRect::new(900, 300, 200, 400));
        assert_eq!(
            corners(&[front, high], 1, &[SCREEN], seat),
            [at(200, 400, true)]
        );
        let low = window(3, ScreenRect::new(100, 800, 1000, 200));
        let seat = ScreenPoint::new(600, 800);
        assert_eq!(corners(&[low], 0, &[SCREEN], seat), [at(1100, 800, false)]);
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

    #[test]
    fn finds_a_side_to_lean_on() {
        let stand = Stand {
            at: ScreenPoint::new(400, 1040),
            height: 300,
        };
        let low = window(1, ScreenRect::new(700, 500, 600, 500));
        let side = |windows: &[WindowInfo], sits| {
            find_side(windows, &[SCREEN], stand, sits).map(|(i, side, _)| (i, side))
        };
        let right = Some((0, HorizontalDirection::Right));
        let all = [low.clone()];
        assert_eq!(side(&all, true), right);
        assert_eq!(side(&all, false), right);
        let high = [window(1, ScreenRect::new(700, 300, 600, 600))];
        assert_eq!(side(&high, true), None, "nothing behind its back");
        assert_eq!(side(&high, false), right, "but beside its shoulder");
        let at_the_border = [window(1, ScreenRect::new(100, 500, 600, 500))];
        assert_eq!(
            side(&at_the_border, true),
            Some((0, HorizontalDirection::Left)),
            "no room on its left"
        );
        let front = window(2, ScreenRect::new(650, 700, 200, 380));
        let both = [front, low];
        assert_ne!(side(&both, true).map(|s| s.0), Some(1), "covered there");
        let mut maximized = window(1, ScreenRect::new(700, 500, 600, 500));
        maximized.is_maximized = true;
        assert_eq!(side(&[maximized], false), None);
    }

    #[test]
    fn jumps_only_to_windows_nearby() {
        let here = window(1, ScreenRect::new(100, 500, 400, 400));
        let seat = ScreenPoint::new(300, 500);
        let hop = |other: ScreenRect| {
            let windows = [here.clone(), window(2, other)];
            find_hop(&windows, &[SCREEN], WindowId(1), seat).map(|(index, _)| index)
        };
        assert_eq!(hop(ScreenRect::new(600, 400, 500, 400)), Some(1));
        assert_eq!(hop(ScreenRect::new(1300, 400, 500, 400)), None, "too far");
        let low = ScreenRect::new(600, 850, 500, 200);
        assert_eq!(hop(low), Some(1), "down is easy");
        let near = [
            window(1, ScreenRect::new(100, 950, 400, 100)),
            window(2, ScreenRect::new(600, 400, 500, 400)),
        ];
        let seat = ScreenPoint::new(300, 950);
        assert_eq!(
            find_hop(&near, &[SCREEN], WindowId(1), seat),
            None,
            "too high"
        );
    }

    #[test]
    fn needs_a_longer_edge_to_lie_down() {
        let narrow = window(1, ScreenRect::new(0, 400, 300, 400));
        let wide = window(2, ScreenRect::new(400, 500, 900, 400));
        let found = find_couch(&[narrow, wide], &[SCREEN], 0.0);
        assert_eq!(found, Some((1, 400 + HALF_WIDTH_PX + LYING_PX)));
    }

    #[tokio::test(start_paused = true)]
    async fn falls_when_the_window_is_taken_away() {
        let (percher, desktop) = percher();
        let leans = || {
            desktop.insert_window(window(1, ScreenRect::new(200, 400, 800, 500)));
            seat(&percher);
            if let Some(sitting) = &mut percher.lock().sitting {
                sitting.how = How::Leans {
                    side: HorizontalDirection::Left,
                    sits: true,
                    rest: (700, 850),
                };
                sitting.seat = ScreenPoint::new(1000, 1040);
            }
        };
        let moved = |x, y| {
            let to = ScreenPoint::new(x, y);
            desktop.set_window_position(WindowId(1), to).expect("move");
            percher.keep_seat(1, true)
        };
        leans();
        assert_eq!(percher.keep_seat(1, true), Keep::Stay);
        assert_eq!(moved(260, 400), Keep::Stay, "it is pushed along");
        let at = percher.lock().sitting.map(|s| s.seat.x);
        assert_eq!(at, Some(1060));
        assert!(matches!(moved(255, 400), Keep::Stay), "hardly moved");
        assert_eq!(moved(251, 400), Keep::Stay, "looks how fast it goes");
        tokio::time::advance(Duration::from_millis(50)).await;
        assert!(matches!(moved(251, 400), Keep::Falls(_)), "bit by bit");
        // Standing it finds its feet again, unless somebody jerks.
        let stands = || {
            leans();
            percher.set_steadiness(1500);
            if let Some(sitting) = &mut percher.lock().sitting
                && let How::Leans { sits, .. } = &mut sitting.how
            {
                *sits = false;
            }
            assert_eq!(moved(200, 400), Keep::Stay);
        };
        stands();
        assert_eq!(moved(180, 400), Keep::Stay);
        tokio::time::advance(Duration::from_millis(50)).await;
        assert!(matches!(moved(170, 400), Keep::Stumbles(_)));
        stands();
        assert!(matches!(moved(100, 400), Keep::Falls(_)), "a hard jerk");
        stands();
        assert!(matches!(moved(200, 100), Keep::Stumbles(_)));
        percher.set_steadiness(500);
        assert!(matches!(moved(200, 100), Keep::Falls(_)), "too tired");
        leans();
        assert!(matches!(moved(200, 100), Keep::Falls(_)), "up and away");
        leans();
        assert!(matches!(moved(-32_000, -32_000), Keep::Falls(_)));
        seat(&percher);
        if let Some(sitting) = &mut percher.lock().sitting {
            sitting.how = How::Lies;
        }
        assert!(matches!(percher.keep_seat(1, false), Keep::Falls(_)));
        assert!(percher.gets_up(true, false) && !percher.is_sitting());
    }

    #[tokio::test]
    async fn lands_on_the_window_below_when_its_own_is_closed_or_minimized() {
        let (percher, desktop) = percher();
        percher.hub.has_stage_for_test();
        desktop.insert_window(window(2, ScreenRect::new(300, 700, 900, 300)));
        desktop.insert_window(window(3, ScreenRect::new(300, 330, 90, 60)));
        for is_closed in [false, true] {
            seat(&percher);
            percher.stage_seated(Some(WindowId(1)));
            assert_eq!(percher.keep_seat(1, false), Keep::Stay);
            if is_closed {
                desktop.remove_window(WindowId(1));
            } else {
                let away = ScreenPoint::new(-32_000, -32_000);
                desktop
                    .set_window_position(WindowId(1), away)
                    .expect("move");
            }
            assert!(matches!(percher.keep_seat(1, false), Keep::Falls(_)));
            let back = ScreenPoint::new(200, 400);
            let mut stage = percher.hub.subscribe_commands();
            percher.drops();
            let told = std::iter::from_fn(|| stage.try_recv().ok()).collect::<Vec<_>>();
            assert!(
                matches!(
                    told[..],
                    [
                        DaemonToStage::LeaveSeat {
                            window_gone: true,
                            ..
                        },
                        DaemonToStage::SitOnWindow {
                            window: WindowId(2),
                            seat: ScreenPoint { x: 500, y: 700 },
                            ..
                        }
                    ]
                ),
                "{told:?}"
            );
            percher.leave();
            if !is_closed {
                desktop
                    .set_window_position(WindowId(1), back)
                    .expect("move");
            }
        }
        // Nothing below: it only falls.
        desktop.remove_window(WindowId(2));
        seat(&percher);
        percher.stage_seated(Some(WindowId(1)));
        percher.drops();
        assert!(!percher.is_sitting());
    }

    #[tokio::test]
    async fn lies_down_where_it_sits_and_comes_near_a_click() {
        let (percher, desktop) = percher();
        percher.hub.has_stage_for_test();
        // Hardly any room above it.
        desktop.insert_window(window(7, ScreenRect::new(200, 130, 1200, 500)));
        let far = Duration::from_secs(60);
        assert!(percher.sit(Some(WindowId(7)), 0.5, far).is_err());
        let seat = || percher.lock().sitting.expect("sits").seat;
        percher.sit_near(WindowId(7), 700, far).expect("room");
        assert_eq!(seat(), ScreenPoint::new(700, 130));
        assert!(percher.is_on(WindowId(7)) && !percher.is_on(WindowId(1)));
        percher.lie_down(0.0, far).expect("room");
        assert!(percher.lies() && percher.is_on(WindowId(7)));
        assert_eq!(seat(), ScreenPoint::new(700, 130), "right there");
        percher.sit_near(WindowId(7), 1390, far).expect("room");
        assert_eq!(seat().x, 1400 - BUTTONS_PX - HALF_WIDTH_PX);
    }

    #[tokio::test]
    async fn takes_a_ladder_only_where_there_is_room() {
        let (percher, desktop) = percher();
        percher.hub.has_stage_for_test();
        let mut stage = percher.hub.subscribe_commands();
        let far = Duration::from_secs(60);
        let stand = |height| Stand {
            at: ScreenPoint::new(100, 1040),
            height,
        };
        let climb = |height| percher.climb_ladder(Onto::Any, stand(height), (0.9, 0.5), far);
        assert!(climb(700).is_err(), "it is nearly as high as the window");
        climb(300).expect("room on the right");
        let Ok(DaemonToStage::SitOnWindow {
            ladder: Some(ladder),
            seat,
            ..
        }) = stage.try_recv()
        else {
            panic!("it takes a ladder");
        };
        assert_eq!(ladder.edge, ScreenPoint::new(1000, 400));
        assert_eq!((ladder.height, seat.y), (500, 400));
        assert!(climb(300).is_err(), "it is on its way");
        // Together with the ladder.
        percher.fell_from_ladder();
        assert!(!percher.is_sitting());
        climb(300).expect("again");
        percher.stage_seated(Some(WindowId(1)));
        percher.fell_from_ladder();
        assert!(percher.is_sitting(), "it is up there already");
        percher.leave();
        // No room beside it.
        desktop.insert_window(window(1, ScreenRect::new(40, 400, 1840, 500)));
        assert!(climb(300).is_err());
        // No room to stand up there: it sits down right beside the ladder.
        desktop.insert_window(window(1, ScreenRect::new(500, 190, 1300, 700)));
        climb(300).expect("room on the left");
        let seat = percher.lock().sitting.map(|s| (s.seat, s.ladder));
        let (seat, ladder) = seat.expect("on its way");
        assert_eq!(seat, ScreenPoint::new(575, 190));
        assert_eq!(ladder.map(|l| l.edge), Some(ScreenPoint::new(500, 190)));
        percher.leave();
        desktop.insert_window(window(1, ScreenRect::new(500, 60, 1300, 700)));
        assert!(climb(300).is_err(), "not even for that");
    }

    #[tokio::test]
    async fn climbs_onto_the_active_window_when_asked() {
        let (percher, desktop) = percher();
        percher.hub.has_stage_for_test();
        let far = Duration::from_secs(60);
        let stand = Stand {
            at: ScreenPoint::new(100, 1040),
            height: 300,
        };
        let climbs = |onto| {
            let climbed = percher.climb_ladder(onto, stand, (0.0, 0.5), far);
            percher.leave();
            climbed.ok().map(|window| window.id)
        };
        // The percher's own window is not active.
        let other = desktop.get_visible_windows().expect("windows")[0].id;
        let active = |rect| WindowInfo {
            is_foreground: true,
            ..window(2, rect)
        };
        desktop.insert_window(active(ScreenRect::new(1250, 450, 400, 450)));
        assert_eq!(climbs(Onto::Active), Some(WindowId(2)));
        assert_eq!(percher.window_to_sit_on(), Some(WindowId(2)));
        assert_eq!(climbs(Onto::Only(other)), Some(other));
        assert_eq!(percher.window_to_climb(), Some((WindowId(2), true)));
        // Too low for a ladder: still that one.
        desktop.insert_window(active(ScreenRect::new(1250, 800, 400, 200)));
        assert_eq!(percher.window_to_climb(), Some((WindowId(2), false)));
        percher.sit(Some(WindowId(2)), 0.5, far).expect("free edge");
        assert_eq!(percher.window_to_climb().map(|(id, _)| id), Some(other));
        percher.leave();
        // No room above it.
        desktop.insert_window(active(ScreenRect::new(1250, 10, 400, 450)));
        assert_eq!(climbs(Onto::Active), Some(other));
        assert_eq!(percher.window_to_sit_on(), Some(other));
        assert_eq!(climbs(Onto::Only(WindowId(2))), None);
    }

    #[test]
    fn looks_only_over_windows_that_hide_it() {
        let stand = Stand {
            at: ScreenPoint::new(100, 1040),
            height: 300,
        };
        let find = |windows: &[WindowInfo], needs_air| {
            let lookout = Lookout {
                stand: Some(stand),
                needs_air,
            };
            lookout
                .find(windows, &[SCREEN], 0.5)
                .map(|(index, _)| index)
        };
        let at = |id, y, height| window(id, ScreenRect::new(300, y, 900, height));
        assert_eq!(
            find(&[at(1, 600, 430)], false),
            Some(0),
            "down to the floor"
        );
        assert_eq!(find(&[at(1, 800, 100)], false), None, "one sees it squat");
        assert_eq!(find(&[at(1, 400, 200)], false), Some(0), "high enough");
        assert_eq!(find(&[at(1, 60, 900)], false), None, "no room above");
        // Another window where its head would be.
        let behind = window(2, ScreenRect::new(200, 100, 1200, 450));
        let windows = [at(1, 600, 430), behind];
        assert_eq!(find(&windows, false), Some(0));
        assert_eq!(find(&windows, true), None, "nobody would see it");
        let beside = window(2, ScreenRect::new(200, 100, 500, 450));
        let lookout = Lookout {
            stand: Some(stand),
            needs_air: true,
        };
        let (_, x) = (lookout.find(&[at(1, 600, 430), beside], &[SCREEN], 0.0)).expect("room");
        assert_eq!(x, 700 + 66);
    }

    #[tokio::test(start_paused = true)]
    async fn stays_up_as_long_as_it_wanted_to_once_it_is_there() {
        let (percher, _) = percher();
        percher.hub.has_stage_for_test();
        percher.peek(0.5, Duration::from_secs(20)).expect("room");
        tokio::time::advance(Duration::from_secs(18)).await;
        percher.stage_seated(Some(WindowId(1)));
        let until = percher.lock().sitting.map(|s| s.until - Instant::now());
        assert_eq!(until, Some(Duration::from_secs(20)));
    }

    #[test]
    fn low_windows_are_for_hopping_and_not_for_fishing() {
        let low = window(1, ScreenRect::new(200, SCREEN.bottom() - 140, 900, 300));
        let windows = [low];
        assert!(find_seat(&windows, &[SCREEN], None, 0.5).is_some());
        assert!(find_seat_with(&windows, &[SCREEN], None, 0.5, LEGROOM_PX).is_none());
        let lower = [window(
            1,
            ScreenRect::new(200, SCREEN.bottom() - 80, 900, 300),
        )];
        assert!(find_seat(&lower, &[SCREEN], None, 0.5).is_none());
    }

    #[tokio::test]
    async fn lies_on_the_floor_without_any_window() {
        let (percher, _desktop) = percher();
        percher.hub.has_stage_for_test();
        let mut stage = percher.hub.subscribe_commands();
        let far = Duration::from_secs(60);
        percher
            .lie_on_floor(SCREEN.right(), FloorPose::Yoga, far)
            .expect("room");
        let Ok(DaemonToStage::LieOnFloor { at, .. }) = stage.try_recv() else {
            panic!("it lies down");
        };
        assert!(at.x < SCREEN.right() - LYING_PX, "all of it is visible");
        let turn = percher.lock().turns;
        percher.stage_seated(Some(WindowId::FLOOR));
        assert!(matches!(percher.keep_seat(turn, true), Keep::Stay));
        assert!(
            percher.is_sitting()
                && percher.floor_pose() == Some(FloorPose::Yoga)
                && !percher.has_arrived()
        );
        percher.leave();
        let gone = std::iter::from_fn(|| stage.try_recv().ok()).last();
        assert_eq!(
            gone,
            Some(DaemonToStage::LeaveSeat {
                window: WindowId::FLOOR,
                window_gone: false,
                stumbles: false,
            })
        );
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
