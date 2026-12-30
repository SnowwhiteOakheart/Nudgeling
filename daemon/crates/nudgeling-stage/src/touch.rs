//! Turns the mouse on the figure into touches: a tap, petting (wiggling the
//! pointer over it without a button) and carrying it around by dragging. On its
//! furniture it is not carried: that slides along with it.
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
/// Down to here a tap is one on the shoulder, and on its side.
const SHOULDER_SHARE: f32 = 0.36;
const SIDE_SHARE: f32 = 0.58;
/// The pointer is in front of its nose this far beside the top of its head, and
/// above and below it, in body heights. Waving swings wider than petting, which
/// stays on the head.
const WAVES_NEAR: Vec2 = Vec2::new(0.75, 0.32);
const WAVES_SHARE: f32 = 0.22;
/// Sideways faster than this it is waving even if it swings no wider than
/// petting (body heights per second, and per swing).
const WAVES_SPEED: f32 = 0.9;
const QUICK_WAVES_SHARE: f32 = 0.1;
/// That counts before its face, so far below the top of its head (body
/// heights). On its hair it is petted, however fast.
const FACE_BELOW: f32 = 0.06;
/// The speed is taken over about this time (s).
const SPEED_OVER_S: f32 = 0.15;
/// Smallest petting swing, as a share of the body height.
const STROKE_SWING_SHARE: f32 = 0.09;

/// What the mouse does with the figure while the button is down.
#[derive(Debug, Clone, Copy)]
enum Hold {
    /// Nothing yet; it may become a tap.
    Rests,
    /// Carries it; the feet relative to the pointer.
    Carries(Vec2),
    /// Pushes it to the side together with what it sits or lies on; how far it
    /// went already (pixels).
    Slides(f32),
}

#[derive(Debug, Clone, Copy)]
struct Press {
    at: Vec2,
    hold: Hold,
}

#[derive(Debug)]
pub struct Touch {
    stroke: StrokeDetector,
    slow: StrokeDetector,
    /// The pointer goes to and fro beside it.
    waves: StrokeDetector,
    /// Where the pointer was before its nose and when, and how fast it goes
    /// since, sideways and up or down (px/s).
    before: Option<(Vec2, f64)>,
    speed: Vec2,
    /// Around here the pointer moves back and forth.
    middle: Vec2,
    press: Option<Press>,
}

impl Default for Touch {
    fn default() -> Self {
        Self {
            stroke: StrokeDetector::new(36.0),
            slow: StrokeDetector::slow(36.0),
            waves: StrokeDetector::new(90.0),
            before: None,
            speed: Vec2::ZERO,
            middle: Vec2::ZERO,
            press: None,
        }
    }
}

impl Touch {
    /// The clickable region is a bit larger than the figure.
    #[must_use]
    pub fn is_on_figure(c: &Controller, pointer: Vec2) -> bool {
        c.visible
            && Rect::from(c.screen_bounds())
                .grow(EDGE_PX)
                .contains(pointer)
            && !c.is_covered(pointer)
    }

    #[must_use]
    pub fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// Whatever the pointer did up to now was not meant for the figure.
    pub fn forget_strokes(&mut self) {
        self.stroke.reset();
        self.slow.reset();
        self.waves.reset();
        self.before = None;
        self.speed = Vec2::ZERO;
    }

    /// The left button went down.
    pub fn press(&mut self, c: &Controller, pointer: Vec2) {
        if Self::is_on_figure(c, pointer) {
            self.press = Some(Press {
                at: pointer,
                hold: Hold::Rests,
            });
            self.stroke.reset();
            self.slow.reset();
        }
    }

    /// Every frame: whether the pointer is waved to and fro before its nose.
    pub fn is_waved_at(&mut self, c: &Controller, now: f64) -> bool {
        let height = c.hand_scale_px();
        let from_head = c.joint_px(nudgeling_figure::Joint::HeadTop) - c.pointer;
        let is_near = from_head.abs().cmplt(WAVES_NEAR * height).all();
        if !is_near || self.is_pressed() {
            self.waves.reset();
            self.before = None;
            self.speed = Vec2::ZERO;
            return false;
        }
        if let Some((at, then)) = self.before.replace((c.pointer, now)) {
            let passed = (now - then) as f32;
            if passed > 0.0 {
                let speed = (c.pointer - at).abs() / passed;
                self.speed = self
                    .speed
                    .lerp(speed, (passed / SPEED_OVER_S).clamp(0.0, 1.0));
            }
        }
        self.waves.min_swing = height
            * if self.is_quick(c, c.pointer) {
                QUICK_WAVES_SHARE
            } else {
                WAVES_SHARE
            };
        // Up and down is petting.
        let at = Vec2::new(c.pointer.x, 0.0);
        self.waves.moved(at, now)
    }

    /// Before its face, too fast and too straight for petting.
    fn is_quick(&self, c: &Controller, pointer: Vec2) -> bool {
        let (height, swing) = (c.height_px(), c.hand_scale_px());
        let top = c.joint_px(nudgeling_figure::Joint::HeadTop).y;
        pointer.y > top + height * FACE_BELOW
            && self.speed.x > swing * WAVES_SPEED
            && self.speed.x > self.speed.y * 1.5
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
        if self.waves.is_going_on(now) || self.is_quick(c, pointer) {
            self.stroke.reset();
            self.slow.reset();
            return None;
        }
        self.stroke.min_swing = c.hand_scale_px() * STROKE_SWING_SHARE;
        self.slow.min_swing = self.stroke.min_swing;
        self.middle = if self.middle.distance(pointer) > c.hand_scale_px() * 0.25 {
            pointer
        } else {
            self.middle.lerp(pointer, 0.15)
        };
        let at = c.space.to_local(pointer);
        let is_slow = self.slow.moved(at, now);
        let is_quick = self.stroke.moved(at, now);
        if is_quick {
            self.slow.reset();
        } else if !is_slow || zone_of(c, pointer) != TouchZone::Head {
            return None;
        }
        let zone = if is_private(c, self.middle) {
            TouchZone::Private
        } else {
            zone_of(c, pointer)
        };
        out.push(StageToDaemon::AvatarTouched {
            touch: if is_quick {
                TouchKind::Stroke
            } else {
                TouchKind::Caress
            },
            zone,
        });
        Some(zone)
    }

    /// How far the furniture still has to go to be below the pointer again
    /// (pixels, to the right), while the user pushes it.
    #[must_use]
    pub fn slides_by(&self, pointer: Vec2) -> Option<f32> {
        match self.press?.hold {
            Hold::Slides(done) => Some(pointer.x - self.press?.at.x - done),
            _ => None,
        }
    }

    /// The user pushes it to the side with what it sits or lies on.
    #[must_use]
    pub fn is_sliding(&self) -> bool {
        matches!(
            self.press,
            Some(Press {
                hold: Hold::Slides(_),
                ..
            })
        )
    }

    /// The furniture went so far.
    pub fn slid(&mut self, by: f32) {
        if let Some(Press {
            hold: Hold::Slides(done),
            ..
        }) = &mut self.press
        {
            *done += by;
        }
    }

    /// Every frame, and before the button goes up. `has_furniture`: it sits or
    /// lies on something that moves with it, so nobody takes it off there.
    pub fn drag(
        &mut self,
        c: &mut Controller,
        i: &mut Interaction,
        pointer: Vec2,
        has_furniture: bool,
        out: &mut Vec<StageToDaemon>,
    ) {
        let Some(press) = &mut self.press else { return };
        let begins =
            matches!(press.hold, Hold::Rests) && pointer.distance(press.at) >= DRAG_START_PX;
        if begins && has_furniture {
            press.hold = Hold::Slides(0.0);
        } else if begins {
            press.hold = Hold::Carries(c.anchor - press.at);
            i.on_clicked(c, out);
            c.pick_up(press.at);
            out.push(StageToDaemon::AvatarCarried {
                state: CarryState::PickedUp,
                drop_px: 0,
            });
        }
        if let Hold::Carries(grip) = press.hold {
            c.carry_to(pointer + grip, pointer);
        }
    }

    /// The left button went up.
    pub fn release(&mut self, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        let Some(press) = self.press.take() else {
            return;
        };
        match press.hold {
            Hold::Carries(_) => {
                c.let_go();
                out.push(StageToDaemon::AvatarLetGo {
                    seat: to_point(c.seat_px()),
                });
            }
            Hold::Slides(_) => {}
            Hold::Rests => out.push(StageToDaemon::AvatarTouched {
                touch: TouchKind::Tap,
                zone: tapped(c, press.at),
            }),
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

/// Finer than [`zone_of`]: a tap may mean something else on each spot.
fn tapped(c: &Controller, at: Vec2) -> TouchZone {
    let zone = zone_of(c, at);
    if zone == TouchZone::Head || is_private(c, at) {
        return zone;
    }
    let bounds = Rect::from(c.screen_bounds());
    let share = (at.y - bounds.min.y) / bounds.size().y.max(1.0);
    if share < SHOULDER_SHARE {
        TouchZone::Shoulder
    } else if share < SIDE_SHARE {
        TouchZone::Side
    } else {
        zone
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
        let up = |px: f32| start - vec2(0.0, px);
        let (head, belly) = (up(290.0), up(185.0));
        touch.press(&c, start + vec2(300.0, 0.0));
        assert!(!touch.is_pressed(), "beside it");
        for (at, zone) in [
            (head, TouchZone::Head),
            (up(210.0), TouchZone::Shoulder),
            (belly, TouchZone::Side),
            (up(60.0), TouchZone::Body),
        ] {
            touch.press(&c, at);
            touch.drag(&mut c, &mut i, at + vec2(3.0, 0.0), false, &mut out);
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
        let to = belly + vec2(-200.0, -500.0);
        touch.drag(&mut c, &mut i, to, false, &mut out);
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
