//! How much it holds back right now: in a meeting it is silent and out of the
//! way, with others watching it keeps private things to itself. Whoever lets it
//! talk, move or tell something asks here and nowhere else.

use nudgeling_protocol::{ScreenPoint, ScreenRect};

use crate::settings::Settings;

/// What it has to respect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Discretion {
    /// The user is in a meeting.
    pub meeting: bool,
    /// Others see or hear it, as in a stream or a presentation.
    pub public: bool,
    /// It keeps to its spot while others watch.
    still: bool,
    /// The user wants it on this monitor.
    stays: bool,
}

impl Discretion {
    /// As the user wants it, `meeting`: one is going on.
    #[must_use]
    pub const fn of(settings: &Settings, meeting: bool) -> Self {
        Self {
            meeting,
            public: settings.in_public,
            still: settings.still_in_public,
            stays: settings.stays_on_monitor,
        }
    }

    /// It can be heard. Else it only writes.
    #[must_use]
    pub const fn may_speak(self) -> bool {
        !self.meeting
    }

    /// It talks, plays or wants something without being asked.
    #[must_use]
    pub const fn may_begin(self) -> bool {
        !self.meeting
    }

    /// It mentions memories, titles of windows, songs and appointments, and the
    /// language model hears of them.
    #[must_use]
    pub const fn may_tell_private(self) -> bool {
        !self.public
    }

    /// It goes somewhere by itself.
    #[must_use]
    pub const fn may_wander(self) -> bool {
        !self.meeting && !(self.public && self.still)
    }

    /// It goes to another monitor by itself.
    #[must_use]
    pub const fn may_change_monitor(self) -> bool {
        !self.stays && self.may_wander()
    }
}

/// The monitor of `screens` where somebody at `at` stands: the one below its
/// feet, or the nearest.
#[must_use]
pub fn monitor_at(screens: &[ScreenRect], at: ScreenPoint) -> Option<ScreenRect> {
    // Its feet are on the lower edge, which belongs to the monitor here.
    let beside = |s: &ScreenRect| {
        let x = (s.x - at.x).max(at.x - s.right() + 1).max(0);
        let y = (s.y + 1 - at.y).max(at.y - s.bottom()).max(0);
        (x.saturating_add(y), x)
    };
    screens.iter().copied().min_by_key(beside)
}

/// Whether one can walk from the monitor `from` to `to`, as the stage sees it:
/// over monitors that touch side by side.
pub(crate) fn can_walk(screens: &[ScreenRect], from: ScreenRect, to: ScreenRect) -> bool {
    const TOUCH_PX: i32 = 8;
    let overlap = |a: &ScreenRect, b: &ScreenRect| a.bottom().min(b.bottom()) - a.y.max(b.y);
    [false, true].into_iter().any(|to_right| {
        let mut at = from;
        for _ in 0..screens.len() {
            if at == to {
                return true;
            }
            let gap = |s: &ScreenRect| {
                if to_right {
                    s.x - at.right()
                } else {
                    at.x - s.right()
                }
            };
            let next = (screens.iter())
                .filter(|s| **s != at && gap(s).abs() <= TOUCH_PX && overlap(&at, s) > 0)
                .max_by_key(|s| overlap(&at, s));
            match next {
                Some(next) => at = *next,
                None => return false,
            }
        }
        at == to
    })
}

/// The monitor it stays on: `chosen` if that is still there, else the one where
/// it stands.
#[must_use]
pub fn home(
    chosen: Option<ScreenRect>,
    screens: &[ScreenRect],
    at: Option<ScreenPoint>,
) -> Option<ScreenRect> {
    chosen
        .filter(|chosen| screens.contains(chosen))
        .or_else(|| monitor_at(screens, at?))
}

/// Whether a meeting that begins or ended moves the figure: `true` puts it
/// behind the windows, `false` brings it back. Only what a meeting put there
/// comes back.
pub(crate) const fn layer_for(settings: &Settings, meeting: bool) -> Option<bool> {
    match (meeting, settings.is_behind, settings.behind_for_meeting) {
        (true, false, _) => Some(true),
        (false, true, true) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_only_where_monitors_touch() {
        let left = ScreenRect::new(-1920, 0, 1920, 1080);
        let middle = ScreenRect::new(0, 0, 2560, 1440);
        let right = ScreenRect::new(2560, 200, 1920, 1080);
        let above = ScreenRect::new(0, -1080, 1920, 1080);
        let all = [middle, above, right, left];
        assert!(can_walk(&all, left, right) && can_walk(&all, right, left));
        assert!(!can_walk(&all, middle, above) && !can_walk(&all, above, left));
    }

    #[test]
    fn a_meeting_only_undoes_what_it_did() {
        let settings = |is_behind, behind_for_meeting| Settings {
            is_behind,
            behind_for_meeting,
            ..Settings::default()
        };
        assert_eq!(layer_for(&settings(false, false), true), Some(true));
        assert_eq!(layer_for(&settings(true, true), false), Some(false));
        // The user had put it there.
        assert_eq!(layer_for(&settings(true, false), true), None);
        assert_eq!(layer_for(&settings(true, false), false), None);
    }

    fn with(change: impl FnOnce(&mut Settings), meeting: bool) -> Discretion {
        let mut settings = Settings::default();
        change(&mut settings);
        Discretion::of(&settings, meeting)
    }

    #[test]
    fn usually_nothing_holds_it_back() {
        let it = with(|_| {}, false);
        assert!(it.may_speak() && it.may_begin() && it.may_tell_private());
        assert!(it.may_wander() && it.may_change_monitor());
        // Only while somebody watches.
        assert!(with(|s| s.still_in_public = true, false).may_wander());
    }

    #[test]
    fn in_a_meeting_it_is_silent_and_stays_where_it_is() {
        let it = with(|_| {}, true);
        assert!(!it.may_speak() && !it.may_begin());
        assert!(!it.may_wander() && !it.may_change_monitor());
        assert!(it.may_tell_private(), "nobody else sees it");
    }

    #[test]
    fn in_public_it_talks_but_tells_nothing_private() {
        let it = with(|s| s.in_public = true, false);
        assert!(it.may_speak() && it.may_begin() && it.may_wander());
        assert!(!it.may_tell_private());
        let still = |s: &mut Settings| (s.in_public, s.still_in_public) = (true, true);
        let it = with(still, false);
        assert!(it.may_begin() && !it.may_wander() && !it.may_change_monitor());
        assert!(!with(still, true).may_tell_private(), "both at once");
    }

    #[test]
    fn stays_on_one_monitor_but_walks_there() {
        let it = with(|s| s.stays_on_monitor = true, false);
        assert!(it.may_wander() && !it.may_change_monitor());
    }

    #[test]
    fn knows_its_monitor() {
        let left = ScreenRect::new(-1920, 0, 1920, 1080);
        let right = ScreenRect::new(0, 0, 2560, 1440);
        let below = ScreenRect::new(0, 1440, 2560, 1440);
        let screens = [right, left, below];
        let at = |x, y| monitor_at(&screens, ScreenPoint::new(x, y));
        assert_eq!(at(-1, 1080), Some(left));
        assert_eq!(at(0, 1440), Some(right), "on its lower edge");
        assert_eq!(at(100, 2800), Some(below));
        assert_eq!(at(-9000, 1080), Some(left), "the nearest");
        assert_eq!(monitor_at(&[], ScreenPoint::new(0, 0)), None);

        let here = Some(ScreenPoint::new(-500, 1080));
        assert_eq!(home(Some(right), &screens, here), Some(right));
        assert_eq!(home(None, &screens, here), Some(left));
        let gone = ScreenRect::new(9000, 0, 800, 600);
        assert_eq!(home(Some(gone), &screens, here), Some(left));
        assert_eq!(home(None, &screens, None), None);
    }
}
