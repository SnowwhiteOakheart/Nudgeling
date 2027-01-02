//! Which program flashes in the taskbar because it wants the user, and when the
//! figure goes there to point at it. Only the number of the window is known
//! here: neither its title nor why it flashes.

use std::collections::HashMap;
use std::time::Duration;

use nudgeling_protocol::WindowId;
use tokio::time::Instant;

/// The user may look by themself.
const WAITS: Duration = Duration::from_secs(8);
/// After that it is old news.
const TOO_LATE: Duration = Duration::from_secs(10 * 60);
/// Not again so soon, whichever window it is.
const BETWEEN: Duration = Duration::from_secs(3 * 60);
/// The same window only after this, if the user did not look at it meanwhile.
const SAME_AGAIN: Duration = Duration::from_secs(30 * 60);

/// See the module.
#[derive(Debug, Default)]
pub(crate) struct Flashing {
    /// Whether anybody listens; `None` until it was asked for.
    pub(crate) listens: Option<bool>,
    waiting: Option<(WindowId, Instant)>,
    told: HashMap<WindowId, Instant>,
    last: Option<Instant>,
}

impl Flashing {
    /// Nothing of it matters any more.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            listens: self.listens,
            last: self.last,
            ..Self::default()
        };
    }

    /// These windows flashed just now.
    pub(crate) fn heard(&mut self, now: Instant, windows: Vec<WindowId>) {
        self.told
            .retain(|_, told| now.saturating_duration_since(*told) < SAME_AGAIN);
        for window in windows {
            let is_waiting = self.waiting.is_some_and(|(waits, _)| waits == window);
            if !is_waiting && !self.told.contains_key(&window) {
                self.waiting = Some((window, now));
            }
        }
    }

    /// The user looks at this window: that is settled.
    pub(crate) fn looked_at(&mut self, window: WindowId) {
        self.told.remove(&window);
        if self.waiting.is_some_and(|(waits, _)| waits == window) {
            self.waiting = None;
        }
    }

    /// The window the user should hear of now.
    pub(crate) fn due(&mut self, now: Instant) -> Option<WindowId> {
        let (window, since) = self.waiting?;
        let waited = now.saturating_duration_since(since);
        if waited >= TOO_LATE {
            self.waiting = None;
            return None;
        }
        let is_soon = self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < BETWEEN);
        (waited >= WAITS && !is_soon).then_some(window)
    }

    /// It went there, or there is no way to.
    pub(crate) fn told(&mut self, now: Instant, window: WindowId, did_go: bool) {
        self.waiting = None;
        self.told.insert(window, now);
        if did_go {
            self.last = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: WindowId = WindowId(1);
    const MAIL: WindowId = WindowId(2);

    #[test]
    fn tells_once_and_only_if_the_user_does_not_look() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut flashing = Flashing::default();
        flashing.heard(at(0), vec![CHAT]);
        flashing.heard(at(5), vec![CHAT]);
        assert_eq!(flashing.due(at(5)), None, "they may look by themself");
        assert_eq!(flashing.due(at(8)), Some(CHAT));
        flashing.looked_at(CHAT);
        assert_eq!(flashing.due(at(9)), None);

        flashing.heard(at(20), vec![CHAT]);
        assert_eq!(flashing.due(at(30)), Some(CHAT));
        flashing.told(at(30), CHAT, true);
        flashing.heard(at(40), vec![CHAT]);
        assert_eq!(flashing.due(at(400)), None, "it goes on flashing");
        flashing.heard(at(41), vec![MAIL]);
        assert_eq!(flashing.due(at(100)), None, "too soon after the last");
        assert_eq!(flashing.due(at(211)), Some(MAIL));
        assert_eq!(flashing.due(at(641)), None, "old news");

        // After a look a new message counts again.
        flashing.looked_at(CHAT);
        flashing.heard(at(700), vec![CHAT]);
        assert_eq!(flashing.due(at(710)), Some(CHAT));
        flashing.forget();
        assert_eq!(flashing.due(at(710)), None);
    }
}
