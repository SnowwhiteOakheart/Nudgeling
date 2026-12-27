//! Which clicks belong to the figure: only its silhouette and the open menus
//! take them, everything else goes to the desktop below. The whole window is
//! switched, depending on where the pointer is.

use glam::Vec2;

use crate::click_mask::ClickMask;
use crate::controller::Controller;
use crate::geom::Rect;

/// How often the silhouette is looked at (1/s), and while the figure just
/// stands or sits there.
const UPDATE_HZ: f32 = 20.0;
const CALM_HZ: f32 = 6.0;
/// Panels may move or grow this much between two looks.
const PANEL_SLACK_PX: f32 = 6.0;
/// How often the daemon is told again (s), in case somebody else changed the
/// window.
const REPEAT_S: f32 = 1.0;

#[derive(Debug)]
pub struct ClickSwitch {
    /// What the figure covers, for the pointer.
    reach: Option<ClickMask>,
    since_look: f32,
    takes_clicks: bool,
    since_told: f32,
}

impl Default for ClickSwitch {
    fn default() -> Self {
        Self {
            reach: None,
            since_look: 0.0,
            takes_clicks: true,
            since_told: f32::INFINITY,
        }
    }
}

impl ClickSwitch {
    /// The window takes clicks right now.
    #[must_use]
    pub fn takes_clicks(&self) -> bool {
        self.takes_clicks
    }

    /// The pointer is on the figure itself, not on something beside or before
    /// it, and a click there belongs to it.
    #[must_use]
    pub fn is_on_figure(&self, c: &Controller, panels: &[Rect]) -> bool {
        let at = c.space.to_local(c.pointer);
        self.takes_clicks
            && self.reach.as_ref().is_some_and(|reach| reach.contains(at))
            && !c.is_covered(c.pointer)
            && !panels.iter().any(|p| p.grow(PANEL_SLACK_PX).contains(at))
    }

    /// Tells the state anew, whoever asks next.
    pub fn repeat(&mut self) {
        self.since_told = f32::INFINITY;
    }

    /// `food`: a snack in its hand, `panels`: open menus and bubbles (window
    /// pixels). Returns the state if it has to be told.
    pub fn update(
        &mut self,
        delta: f32,
        c: &Controller,
        food: Option<Rect>,
        panels: &[Rect],
        button_down: bool,
    ) -> Option<bool> {
        self.since_look += delta;
        let hz = if c.is_lively() { UPDATE_HZ } else { CALM_HZ };
        let at = c.space.to_local(c.pointer);
        let size = c.space.window().size();
        let is_beside = !(0.0..=size.x).contains(&at.x) || !(0.0..=size.y).contains(&at.y);
        if !c.visible || is_beside {
            self.reach = None;
        } else if self.reach.is_none() || self.since_look >= 1.0 / hz {
            self.since_look = 0.0;
            self.reach = Some(silhouette(c, food).grown());
        }
        let on_panel = |panel: &Rect| panel.grow(PANEL_SLACK_PX).contains(at);
        let takes_clicks = c.is_in_hand()
            // A slider keeps the pointer until the button is up again.
            || (self.takes_clicks && button_down)
            || (self.reach.as_ref().is_some_and(|reach| reach.contains(at))
                && !c.is_covered(c.pointer))
            || panels.iter().any(on_panel)
            || c.prop_rects().iter().any(on_panel);
        self.since_told += delta;
        if takes_clicks == self.takes_clicks && self.since_told < REPEAT_S {
            return None;
        }
        self.takes_clicks = takes_clicks;
        self.since_told = 0.0;
        Some(takes_clicks)
    }
}

/// What the figure and the things it holds cover right now.
fn silhouette(c: &Controller, food: Option<Rect>) -> ClickMask {
    let mut mask = ClickMask::new(c.space.window().size());
    let mut flat: Vec<Vec2> = Vec::new();
    for piece in c.rig().shape() {
        flat.clear();
        flat.extend(piece.iter().map(|p| c.space.world_to_local(*p)));
        mask.add_hull(&flat);
    }
    if let Some(food) = food {
        mask.add_rect(food);
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller;
    use glam::vec2;

    #[test]
    fn takes_clicks_only_on_the_figure_and_its_menu() {
        let mut c = controller();
        let mut clicks = ClickSwitch::default();
        let menu = [Rect::new(300.0, 40.0, 100.0, 200.0)];
        let mut at =
            |c: &mut Controller, pointer: Vec2, panels: &[Rect], button: bool, delta: f32| {
                c.pointer = pointer;
                clicks.update(delta, c, None, panels, button)
            };
        let on_menu = c.space.to_screen(vec2(350.0, 140.0));
        let beside = c.space.to_screen(vec2(460.0, 140.0));
        let chest = c.anchor - vec2(0.0, 200.0);
        assert_eq!(
            at(&mut c, on_menu, &menu, false, 0.2),
            Some(true),
            "the menu can be clicked"
        );
        assert_eq!(
            at(&mut c, chest, &menu, false, 0.01),
            None,
            "says it only once"
        );
        assert_eq!(
            at(&mut c, chest, &menu, false, REPEAT_S),
            Some(true),
            "repeats it now and then"
        );
        assert_eq!(
            at(&mut c, beside, &menu, true, 0.01),
            None,
            "a slider keeps the pointer"
        );
        assert_eq!(
            at(&mut c, beside, &menu, false, 0.01),
            Some(false),
            "lets clicks pass at once beside it"
        );
        assert_eq!(
            at(&mut c, on_menu, &[], false, 0.2),
            None,
            "the closed menu is no obstacle"
        );
        c.visible = false;
        assert_eq!(
            at(&mut c, chest, &[], false, REPEAT_S),
            Some(false),
            "nobody is there"
        );
        c.visible = true;
        c.pick_up(chest);
        assert_eq!(
            at(&mut c, beside, &[], false, 0.01),
            Some(true),
            "keeps what it carries"
        );
    }
}
