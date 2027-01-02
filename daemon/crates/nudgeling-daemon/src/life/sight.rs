//! Behind the windows it goes where no window is, so that the user sees it:
//! to a free piece of floor, or up to the edge of a window to look over it.
//! Only frames of windows are looked at, and nothing is kept.

use std::time::Duration;

use nudgeling_brain::companion::needs::Lounge;
use nudgeling_protocol::{Activity, DaemonToStage, Locomotion, ScreenPoint, ScreenRect};
use tokio::time::Instant;

use super::{Life, STROLL_SPEED_PX, StageView, Stand, lock};
use crate::discretion::{can_walk, monitor_at};

/// A window has to be before it for so long: others only pass by.
const COVERED_FOR: Duration = Duration::from_secs(3);
/// It arrived by then, and looks around again.
const SETTLES: Duration = Duration::from_secs(4);
/// Found nothing, it tries again after this.
const AGAIN_AFTER: Duration = Duration::from_secs(20);
/// So long it looks over a window if there is no free floor.
const LOOKS_OVER_FOR: Duration = Duration::from_secs(180);
/// What it needs to both sides and upwards, in percent of its height: standing,
/// and lying on the floor.
const STANDING: Room = Room {
    half: 25,
    tall: 100,
};
const LYING: Room = Room { half: 55, tall: 40 };
/// It keeps this far from a window if there is room.
const GAP: i32 = 15;
/// The floor is at most so far above the lower edge of its monitor: a taskbar.
const MOST_BELOW_PX: i32 = 160;
const USUAL_BELOW_PX: i32 = 48;

/// Percent of its height.
#[derive(Debug, Clone, Copy)]
struct Room {
    half: i32,
    tall: i32,
}

/// How much of it can be seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Seen {
    /// Its face is covered.
    Hardly,
    /// From its head to its waist.
    Half,
    Whole,
}

/// When it looked and went last.
#[derive(Debug, Default)]
pub(super) struct Sight {
    covered_since: Option<Instant>,
    next: Option<Instant>,
}

/// The floor of `screen`, as far as one knows from where it stands.
pub(crate) fn floor_of(screens: &[ScreenRect], screen: ScreenRect, stand: Option<Stand>) -> i32 {
    let below = stand
        .and_then(|stand| Some(monitor_at(screens, stand.at)?.bottom() - stand.at.y))
        .filter(|below| (0..=MOST_BELOW_PX).contains(below))
        .unwrap_or(USUAL_BELOW_PX);
    screen.bottom() - below
}

/// Whether the two share more than an edge.
pub(crate) const fn overlap(a: &ScreenRect, b: &ScreenRect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// What can be seen of somebody at `at` behind all these windows.
fn seen(windows: &[ScreenRect], at: ScreenPoint, height: i32, room: Room) -> Seen {
    let (half, tall) = (height * room.half / 100, height * room.tall / 100);
    let covers = |tall: i32, from: i32| {
        let part = ScreenRect::new(at.x - half, at.y - from, half * 2, tall);
        windows.iter().any(|w| overlap(w, &part))
    };
    if !covers(tall, tall) {
        Seen::Whole
    } else if !covers(tall / 2, tall) {
        Seen::Half
    } else {
        Seen::Hardly
    }
}

/// The place nearest to `x` on the floor of `screen` where nothing covers it.
fn free_spot(
    windows: &[ScreenRect],
    screen: ScreenRect,
    floor: i32,
    x: i32,
    height: i32,
    room: Room,
) -> Option<i32> {
    let (half, tall) = (height * room.half / 100, height * room.tall / 100);
    let body = ScreenRect::new(screen.x, floor - tall, screen.width, tall);
    let mut free = vec![(screen.x + half, screen.right() - half)];
    for window in windows.iter().filter(|w| overlap(w, &body)) {
        free = free
            .into_iter()
            .flat_map(|(from, to)| {
                [
                    (from, to.min(window.x - half)),
                    (from.max(window.right() + half), to),
                ]
            })
            .filter(|(from, to)| from <= to)
            .collect();
    }
    free.into_iter()
        .filter(|(from, to)| from <= to)
        .map(|(from, to)| {
            let gap = (height * GAP / 100).min((to - from) / 2);
            x.clamp(from + gap, to - gap)
        })
        .min_by_key(|spot| (spot - x).abs())
}

impl Life {
    /// The frames of all windows but the one it leans on.
    fn frames(&self) -> Option<Vec<ScreenRect>> {
        let support = self.percher.support();
        let windows = self.desktop.get_visible_windows().ok()?;
        let others = windows.iter().filter(|w| Some(w.id) != support);
        Some(others.map(|w| w.rect).collect())
    }

    /// Where it walks if it wants to go to `target`: behind the windows to the
    /// nearest place on that monitor where it is seen, or nowhere.
    pub(super) fn goes_in_sight(
        &self,
        target: ScreenPoint,
        stage: StageView,
    ) -> Option<ScreenPoint> {
        if !self.settings().is_behind {
            return Some(target);
        }
        let stand = stage.stand?;
        let all = self.percher.all_screens();
        let screen = monitor_at(&all, target)?;
        let floor = floor_of(&all, screen, Some(stand));
        let windows = self.frames()?;
        let x = free_spot(&windows, screen, floor, target.x, stand.height, STANDING)?;
        Some(ScreenPoint::new(x, target.y))
    }

    /// Whether it may get comfortable like this here. Behind the windows it
    /// does not where its legs or all of it would be covered.
    pub(super) fn is_seen_there(&self, how: Lounge, stage: StageView) -> bool {
        if !self.settings().is_behind {
            return true;
        }
        let room = match how {
            Lounge::Belly => return false,
            // Right beside a window, which does not cover it.
            Lounge::Floor | Lounge::Beside => return true,
            _ => LYING,
        };
        let (Some(stand), Some(windows)) = (stage.stand, self.frames()) else {
            return false;
        };
        seen(&windows, stand.at, stand.height, room) == Seen::Whole
    }

    /// Behind the windows it does not stay where one covers it. `true` if it
    /// goes somewhere else.
    pub(super) fn comes_into_sight(&self, stage: StageView) -> bool {
        let Some(stand) = stage.stand else {
            return false;
        };
        let has_time = !stage.busy
            && !stage.one_leg
            && !stage.close
            && !self.is_talking()
            && !self.percher.is_on_its_way()
            // Up there the seat is looked after.
            && !self.percher.is_up()
            && !lock(&self.companion).is_asleep()
            && self.pastimes.doing() != Some(Activity::Sleep)
            && !self.desktop.is_fullscreen_active().unwrap_or(true);
        let windows = if has_time { self.frames() } else { None };
        let room = if self.percher.floor_pose().is_some() {
            LYING
        } else {
            STANDING
        };
        let here = windows
            .as_ref()
            .map(|windows| seen(windows, stand.at, stand.height, room));
        let now = Instant::now();
        {
            let mut senses = self.lock_senses();
            let sight = &mut senses.sight;
            if here.is_none_or(|here| here == Seen::Whole) {
                sight.covered_since = None;
                return false;
            }
            let since = *sight.covered_since.get_or_insert(now);
            if now - since < COVERED_FOR || sight.next.is_some_and(|next| now < next) {
                return false;
            }
            sight.next = Some(now + AGAIN_AFTER);
        }
        let (Some(windows), Some(here)) = (windows, here) else {
            return false;
        };
        if let Some(to) = self.way_into_sight(&windows, stand, here) {
            #[allow(clippy::cast_precision_loss)]
            let way = Duration::from_secs_f32((to.x - stand.at.x).abs() as f32 / STROLL_SPEED_PX);
            self.lock_senses().sight.next = Some(now + way + SETTLES);
            tracing::info!("goes where no window covers it");
            self.pastimes.stop();
            self.percher.leave();
            self.hub.send(DaemonToStage::MoveAvatar {
                action_id: 0,
                target: to,
                locomotion: Locomotion::Walk,
                speed_px_per_s: STROLL_SPEED_PX,
            });
            return true;
        }
        // Its face is seen: better than hanging from a window all the time.
        if here > Seen::Hardly {
            return false;
        }
        let roll = lock(&self.companion).roll();
        if !self.percher.can_peek() {
            return false;
        }
        self.pastimes.stop();
        self.percher.leave();
        let looks = self.percher.peek(roll, LOOKS_OVER_FOR);
        if looks.is_ok() {
            tracing::info!("no free floor: looks over a window");
        }
        looks.is_ok()
    }

    /// The nearest free floor: on its monitor, or on another one it can walk to
    /// if nobody sees its face here.
    fn way_into_sight(
        &self,
        windows: &[ScreenRect],
        stand: Stand,
        here: Seen,
    ) -> Option<ScreenPoint> {
        let all = self.percher.all_screens();
        let own = monitor_at(&all, stand.at)?;
        let spot = |screen: ScreenRect| {
            let floor = floor_of(&all, screen, Some(stand));
            let x = free_spot(windows, screen, floor, stand.at.x, stand.height, STANDING)?;
            Some(ScreenPoint::new(x, screen.bottom()))
        };
        spot(own).or_else(|| {
            if here > Seen::Hardly {
                return None;
            }
            let others = self.percher.screens().into_iter();
            others
                .filter(|screen| *screen != own && can_walk(&all, own, *screen))
                .filter_map(spot)
                .min_by_key(|to| (to.x - stand.at.x).abs())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: ScreenRect = ScreenRect::new(0, 0, 1920, 1080);

    #[test]
    fn knows_how_much_of_it_is_seen() {
        let at = ScreenPoint::new(500, 1040);
        let see = |x, y, w, h| seen(&[ScreenRect::new(x, y, w, h)], at, 300, STANDING);
        assert_eq!(see(600, 0, 900, 1040), Seen::Whole, "beside it");
        assert_eq!(see(0, 0, 1900, 740), Seen::Whole, "above it");
        assert_eq!(see(0, 900, 1900, 140), Seen::Half);
        assert_eq!(see(0, 0, 1900, 800), Seen::Hardly);
        assert_eq!(see(480, 100, 900, 900), Seen::Hardly);
        assert_eq!(seen(&[], at, 300, STANDING), Seen::Whole);
    }

    #[test]
    fn finds_the_nearest_free_floor() {
        let spot = |windows: &[ScreenRect], x| free_spot(windows, SCREEN, 1040, x, 300, STANDING);
        assert_eq!(spot(&[], 700), Some(700));
        assert_eq!(spot(&[], 10), Some(120), "not half outside");
        let window = ScreenRect::new(600, 200, 800, 800);
        assert_eq!(spot(&[window], 700), Some(600 - 75 - 45));
        assert_eq!(spot(&[window], 1300), Some(1400 + 75 + 45));
        // High up it is in nobody's way.
        assert_eq!(spot(&[ScreenRect::new(0, 0, 1920, 700)], 700), Some(700));
        // Only a gap between the two, and it fits in.
        let two = [
            ScreenRect::new(0, 0, 800, 1040),
            ScreenRect::new(960, 0, 960, 1040),
        ];
        assert_eq!(spot(&two, 100), Some(880));
        assert_eq!(spot(&[ScreenRect::new(0, 0, 1900, 1040)], 700), None);
    }

    #[test]
    fn the_floor_is_above_the_taskbar() {
        let right = ScreenRect::new(1920, 0, 2560, 1440);
        let screens = [SCREEN, right];
        let stand = |y| {
            Some(Stand {
                at: ScreenPoint::new(500, y),
                height: 300,
            })
        };
        assert_eq!(floor_of(&screens, SCREEN, stand(1040)), 1040);
        assert_eq!(floor_of(&screens, right, stand(1040)), 1400);
        assert_eq!(floor_of(&screens, SCREEN, stand(300)), 1032, "on a window");
        assert_eq!(floor_of(&screens, SCREEN, None), 1032);
    }
}
