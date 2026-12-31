//! Where a panel (the menu, the cards of the user) is on the desktop: beside the
//! figure until the user takes it at its head and puts it somewhere else. There
//! it stays until it is closed, wherever the figure goes. All in desktop pixels,
//! because the window moves and grows meanwhile.

use glam::Vec2;

use crate::geom::Rect;
use crate::layout::Layout;

#[derive(Debug, Default)]
pub struct PanelPlace {
    /// Its corner, once the user has moved it.
    at: Option<Vec2>,
    /// The pointer holds it here, seen from its corner.
    grip: Option<Vec2>,
    /// Where it was drawn last.
    shown: Option<Rect>,
}

impl PanelPlace {
    /// The user takes it.
    pub fn grab(&mut self, pointer: Vec2) {
        self.grip = self.shown.map(|shown| pointer - shown.min);
    }

    /// It goes along with the pointer while it is held.
    pub fn carry(&mut self, pointer: Vec2) {
        if let Some(grip) = self.grip {
            self.at = Some(pointer - grip);
        }
    }

    /// The user lets it go; it stays where it is seen.
    pub fn drop_it(&mut self) {
        if self.grip.take().is_some() {
            self.at = self.shown.map(|shown| shown.min).or(self.at);
        }
    }

    /// It was drawn there; `None`: there is none, so nobody holds it either.
    pub fn shown(&mut self, rect: Option<Rect>) {
        if rect.is_none() {
            self.grip = None;
        }
        self.shown = rect;
    }

    /// Where the user has put it.
    #[must_use]
    pub fn at(&self) -> Option<Vec2> {
        self.at
    }

    /// The monitor it belongs on, down to the taskbar; `figure`: where that is.
    /// `is_bound`: the window cannot grow now, so the panel stays on that monitor.
    #[must_use]
    pub fn screen(&self, layout: &Layout, figure: Vec2, is_bound: bool) -> Rect {
        if is_bound {
            return usable(layout, figure);
        }
        let middle = self.shown.map(|shown| shown.size() * 0.5);
        let on = match (self.at, middle) {
            // Held over another monitor it goes there.
            (Some(at), Some(middle)) => at + self.grip.unwrap_or(middle),
            (Some(at), None) => at,
            (None, _) => figure,
        };
        usable(layout, on)
    }

    /// What the window has to show for it. While it is held that is the whole
    /// monitor: a window that changes with every move would flicker.
    #[must_use]
    pub fn needs(&self, layout: &Layout) -> Option<Rect> {
        let shown = self.shown?;
        Some(match (self.grip, self.at) {
            (Some(grip), Some(at)) => usable(layout, at + grip).union(&shown),
            _ => shown,
        })
    }
}

/// The monitor at `at` without its taskbar. One pixel lower than it is: a window
/// over all of it would count as a game.
fn usable(layout: &Layout, at: Vec2) -> Rect {
    let mut screen = layout.screen_at(at);
    screen.max.y = layout
        .floor_at(at)
        .clamp(screen.min.y + 1.0, screen.max.y - 1.0);
    screen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller;
    use glam::vec2;

    #[test]
    fn goes_with_the_pointer_and_stays_there() {
        let c = controller();
        let layout = &c.space.layout;
        let mut place = PanelPlace::default();
        place.shown(Some(Rect::new(300.0, 200.0, 400.0, 300.0)));
        assert_eq!(place.at(), None, "beside the figure");
        place.grab(vec2(350.0, 210.0));
        place.carry(vec2(250.0, 160.0));
        assert_eq!(place.at(), Some(vec2(200.0, 150.0)));
        let held = place.needs(layout).expect("open");
        assert!(held.size().x >= layout.screen_at(vec2(250.0, 160.0)).size().x);
        // Drawn a little higher, because it did not fit.
        place.shown(Some(Rect::new(200.0, 120.0, 400.0, 300.0)));
        place.drop_it();
        place.carry(vec2(900.0, 900.0));
        assert_eq!(place.at(), Some(vec2(200.0, 120.0)));
        assert_eq!(
            place.needs(layout),
            Some(Rect::new(200.0, 120.0, 400.0, 300.0))
        );
    }

    #[test]
    fn is_let_go_when_it_disappears_but_keeps_its_place() {
        let c = controller();
        let mut place = PanelPlace::default();
        place.shown(Some(Rect::new(300.0, 200.0, 400.0, 300.0)));
        place.grab(vec2(350.0, 210.0));
        place.carry(vec2(250.0, 160.0));
        place.shown(None);
        place.carry(vec2(900.0, 900.0));
        assert_eq!(place.at(), Some(vec2(200.0, 150.0)));
        assert_eq!(place.needs(&c.space.layout), None);
    }

    #[test]
    fn ends_above_the_taskbar() {
        let c = controller();
        let layout = &c.space.layout;
        let screen = PanelPlace::default().screen(layout, c.anchor, false);
        assert!(screen.max.y <= layout.floor_at(c.anchor));
        assert!(screen.max.y < layout.screen_at(c.anchor).max.y);
    }
}
