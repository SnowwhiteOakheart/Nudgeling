//! Turns the mouse on the figure into touches: a tap, petting (wiggling the
//! pointer over it without a button) and carrying it around by dragging.
//!
//! Only recognises what the user did and moves the body; how the buddy feels
//! about it is decided by the daemon (`avatar_touched`, `avatar_carried`).

use glam::Vec2;
use nudgeling_protocol::{CarryState, StageToDaemon, TouchKind, TouchZone};

use crate::body::stroke::StrokeDetector;
use crate::controller::Controller;
use crate::geom::{Rect, to_point};
use crate::interaction::Interaction;

/// The pointer must travel this far with the button down to pick the figure up.
const DRAG_START_PX: f32 = 8.0;
/// So far beside the figure a click still counts.
const EDGE_PX: f32 = 6.0;
/// Upper share of the body that counts as the head.
const HEAD_SHARE: f32 = 0.24;
/// Smallest petting swing, as a share of the body height.
const STROKE_SWING_SHARE: f32 = 0.09;

#[derive(Debug, Clone, Copy)]
struct Press {
    at: Vec2,
    /// Feet relative to the pointer while carried.
    grip: Option<Vec2>,
}

#[derive(Debug)]
pub struct Touch {
    stroke: StrokeDetector,
    /// Around here the pointer moves back and forth.
    middle: Vec2,
    press: Option<Press>,
}

impl Default for Touch {
    fn default() -> Self {
        Self {
            stroke: StrokeDetector::new(36.0),
            middle: Vec2::ZERO,
            press: None,
        }
    }
}

impl Touch {
    /// The clickable region is a bit larger than the figure.
    #[must_use]
    pub fn is_on_figure(c: &Controller, pointer: Vec2) -> bool {
        Rect::from(c.screen_bounds())
            .grow(EDGE_PX)
            .contains(pointer)
            && !c.is_covered(pointer)
    }

    #[must_use]
    pub fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// The left button went down.
    pub fn press(&mut self, c: &Controller, pointer: Vec2) {
        if Self::is_on_figure(c, pointer) {
            self.press = Some(Press {
                at: pointer,
                grip: None,
            });
            self.stroke.reset();
        }
    }

    /// The pointer moved without a button; where it petted the figure, if it did.
    pub fn hover(
        &mut self,
        c: &Controller,
        pointer: Vec2,
        now: f64,
        out: &mut Vec<StageToDaemon>,
    ) -> Option<TouchZone> {
        if self.is_pressed() || !Self::is_on_figure(c, pointer) {
            return None;
        }
        self.stroke.min_swing = c.height_px() * STROKE_SWING_SHARE;
        self.middle = if self.middle.distance(pointer) > c.height_px() * 0.25 {
            pointer
        } else {
            self.middle.lerp(pointer, 0.15)
        };
        if !self.stroke.moved(c.space.to_local(pointer), now) {
            return None;
        }
        let zone = if is_private(c, self.middle) {
            TouchZone::Private
        } else {
            zone_of(c, pointer)
        };
        out.push(StageToDaemon::AvatarTouched {
            touch: TouchKind::Stroke,
            zone,
        });
        Some(zone)
    }

    /// Every frame, and before the button goes up.
    pub fn drag(
        &mut self,
        c: &mut Controller,
        i: &mut Interaction,
        pointer: Vec2,
        out: &mut Vec<StageToDaemon>,
    ) {
        let Some(press) = &mut self.press else { return };
        if press.grip.is_none() && pointer.distance(press.at) >= DRAG_START_PX {
            press.grip = Some(c.anchor - press.at);
            i.on_clicked(c, out);
            c.pick_up(press.at);
            out.push(StageToDaemon::AvatarCarried {
                state: CarryState::PickedUp,
                drop_px: 0,
            });
        }
        if let Some(grip) = press.grip {
            c.carry_to(pointer + grip, pointer);
        }
    }

    /// The left button went up.
    pub fn release(&mut self, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        let Some(press) = self.press.take() else {
            return;
        };
        if press.grip.is_some() {
            c.let_go();
            out.push(StageToDaemon::AvatarLetGo {
                seat: to_point(c.seat_px()),
            });
        } else {
            out.push(StageToDaemon::AvatarTouched {
                touch: TouchKind::Tap,
                zone: zone_of(c, press.at),
            });
        }
    }
}

fn zone_of(c: &Controller, at: Vec2) -> TouchZone {
    let bounds = c.screen_bounds();
    if at.y < bounds.y as f32 + bounds.height as f32 * HEAD_SHARE {
        TouchZone::Head
    } else {
        TouchZone::Body
    }
}

fn is_private(c: &Controller, at: Vec2) -> bool {
    let zones = c.rig().private_zones();
    zones.into_iter().any(|(middle, radius)| {
        let radius = radius * c.space.pixels_per_meter();
        c.space.world_to_screen(middle).distance(at) <= radius
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{controller, run};
    use glam::vec2;

    #[test]
    fn strokes_know_where_it_is_private() {
        let c = controller();
        let height = c.height_px();
        for (up, zone) in [
            (0.95, TouchZone::Head),
            (0.7, TouchZone::Body),
            (0.5, TouchZone::Private),
            (0.2, TouchZone::Body),
        ] {
            let (mut touch, mut out) = (Touch::default(), Vec::new());
            let at = c.anchor - vec2(0.0, height * up);
            let found = (0..60).find_map(|n| {
                let x = [-25.0, 0.0, 25.0, 0.0][n % 4];
                touch.hover(&c, at + vec2(x, 0.0), n as f64 * 0.04, &mut out)
            });
            assert_eq!(found, Some(zone), "at {up}");
            assert_eq!(out.len(), 1);
        }
        // A click there may be meant for anything.
        assert_eq!(
            zone_of(&c, c.anchor - vec2(0.0, height * 0.5)),
            TouchZone::Body
        );
    }

    #[test]
    fn taps_strokes_and_drags() {
        let (mut c, mut i, mut touch, mut out) = (
            controller(),
            Interaction::default(),
            Touch::default(),
            Vec::new(),
        );
        let start = c.anchor;
        let (head, belly) = (start - vec2(0.0, 290.0), start - vec2(0.0, 150.0));
        touch.press(&c, start + vec2(300.0, 0.0));
        assert!(!touch.is_pressed(), "beside it");
        for (at, zone) in [(head, TouchZone::Head), (belly, TouchZone::Body)] {
            touch.press(&c, at);
            touch.drag(&mut c, &mut i, at + vec2(3.0, 0.0), &mut out);
            touch.release(&mut c, &mut out);
            assert_eq!(
                out.pop(),
                Some(StageToDaemon::AvatarTouched {
                    touch: TouchKind::Tap,
                    zone
                })
            );
        }
        let strokes = (0..24)
            .filter(|n| {
                let x = [-25.0, 0.0, 25.0, 0.0][n % 4];
                let at = head + vec2(x, 0.0);
                touch.hover(&c, at, *n as f64 * 0.04, &mut out).is_some()
            })
            .count();
        assert_eq!(strokes, 1);
        assert_eq!(
            out,
            [StageToDaemon::AvatarTouched {
                touch: TouchKind::Stroke,
                zone: TouchZone::Head
            }]
        );
        out.clear();

        touch.press(&c, belly);
        touch.drag(&mut c, &mut i, belly + vec2(-200.0, -500.0), &mut out);
        assert_eq!(
            out,
            [StageToDaemon::AvatarCarried {
                state: CarryState::PickedUp,
                drop_px: 0
            }]
        );
        run(&mut c, 0.5);
        assert_eq!(
            c.anchor,
            start + vec2(-200.0, -500.0),
            "hangs where it was grabbed"
        );
        assert!(c.is_in_hand());
        touch.release(&mut c, &mut out);
        assert_eq!(out.len(), 2);
        assert!(
            matches!(out[1], StageToDaemon::AvatarLetGo { seat } if seat.y < start.y as i32 - 500)
        );
        run(&mut c, 3.0);
        assert_eq!(c.anchor.y, start.y);
    }
}
