//! Turns the mouse on the figure into touches: a tap, petting (wiggling the
//! pointer over it without a button) and carrying it around by dragging. On its
//! furniture it slides sideways along with it, and only a clear pull upwards
//! takes it off there.
//!
//! Only recognises what the user did and moves the body; how the buddy feels
//! about it is decided by the daemon (`avatar_touched`, `avatar_carried`).

use glam::Vec2;
use nudgeling_figure::Joint;
use nudgeling_figure::parts::Part;
use nudgeling_protocol::{CarryState, StageToDaemon, TouchKind, TouchZone};

use crate::body::stroke::StrokeDetector;
use crate::controller::Controller;
use crate::geom::{Rect, to_point};
use crate::interaction::Interaction;

/// The pointer must travel this far with the button down to pick the figure up.
const DRAG_START_PX: f32 = 8.0;
/// Pulled up so far (body heights) it comes off its furniture. Less is only a
/// hand that is not quite steady while it pushes to the side.
const OFF_SEAT_SHARE: f32 = 0.35;
/// So far beside the figure a click still counts.
const EDGE_PX: f32 = 6.0;
/// Held by a hand or foot for so long (s) it says something about it.
const PULLED_S: f32 = 0.6;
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

/// On a foot or a hand there is less room for it.
const SMALL_SWING: f32 = 0.55;
/// So far beside every part (body heights) it is still the nearest one: hair,
/// a sleeve or a skirt.
const NEAR_SHARE: f32 = 0.09;

/// What the mouse does with the figure while the button is down.
#[derive(Debug, Clone, Copy)]
enum Hold {
    /// Nothing yet; it may become a tap.
    Rests,
    /// Holds its hand or foot while it stays there; whether it was told.
    Pulls(TouchZone, bool, bool),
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

/// What holds the figure where it is when somebody drags it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seat {
    /// Nothing, it can be picked up.
    Free,
    /// Nothing either, but it has something in its hands while it sits.
    HandsFull,
    /// It sits or lies on something that moves with it to the side.
    Furniture,
    /// It stands face to face with the user: the stage lifts it, as it changes
    /// its size then.
    FaceToFace,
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
        let from_head = c.joint_px(Joint::HeadTop) - c.pointer;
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
        let top = c.joint_px(Joint::HeadTop).y;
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
        let is_small = matches!(
            place_of(c, self.middle).0,
            TouchZone::Foot | TouchZone::Hand
        );
        self.stroke.min_swing =
            c.hand_scale_px() * STROKE_SWING_SHARE * if is_small { SMALL_SWING } else { 1.0 };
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
        } else if !is_slow || !is_on_head(place_of(c, self.middle).0) {
            return None;
        }
        let (zone, is_left) = if is_private(c, self.middle) {
            (TouchZone::Private, false)
        } else {
            place_of(c, self.middle)
        };
        out.push(StageToDaemon::AvatarTouched {
            touch: if is_quick {
                TouchKind::Stroke
            } else {
                TouchKind::Caress
            },
            zone,
            is_left,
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

    /// How far the pointer pulls it up (pixels) while it is pushed to the side.
    #[must_use]
    pub fn pulls_up(&self, pointer: Vec2) -> f32 {
        match self.press {
            Some(press) if self.is_sliding() => press.at.y - pointer.y,
            _ => 0.0,
        }
    }

    /// Where the point is now that the user took hold of, as it went along.
    #[must_use]
    pub fn grabbed(&self) -> Option<Vec2> {
        let press = self.press?;
        Some(match press.hold {
            Hold::Slides(done) => press.at + Vec2::new(done, 0.0),
            _ => press.at,
        })
    }

    /// From now on it is carried by what is at `at`, not pushed any more.
    pub fn lifts_off(
        &mut self,
        c: &mut Controller,
        i: &mut Interaction,
        at: Vec2,
        out: &mut Vec<StageToDaemon>,
    ) {
        if let Some(press) = &mut self.press {
            press.hold = lift(c, i, at, out);
        }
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

    /// Every frame, and before the button goes up.
    pub fn drag(
        &mut self,
        c: &mut Controller,
        i: &mut Interaction,
        pointer: Vec2,
        seat: Seat,
        out: &mut Vec<StageToDaemon>,
    ) {
        let Some(press) = &mut self.press else { return };
        let begins =
            matches!(press.hold, Hold::Rests) && pointer.distance(press.at) >= DRAG_START_PX;
        let limb = (begins && seat == Seat::Free)
            .then(|| limb_at(c, press.at))
            .flatten();
        if begins && matches!(seat, Seat::Furniture | Seat::FaceToFace) {
            press.hold = Hold::Slides(0.0);
        } else if let Some((limb, zone, is_left)) = limb {
            press.hold = Hold::Pulls(zone, is_left, false);
            i.on_clicked(c, out);
            c.take_by(limb, press.at);
        } else if begins {
            press.hold = lift(c, i, press.at, out);
        }
        if let Hold::Slides(done) = press.hold
            && seat == Seat::Furniture
            && press.at.y - pointer.y > OFF_SEAT_SHARE * c.height_px()
        {
            // By what was grabbed, which went along to the side.
            press.hold = lift(c, i, press.at + Vec2::new(done, 0.0), out);
        }
        if let Hold::Pulls(zone, is_left, was_told) = &mut press.hold {
            c.pull_to(pointer);
            if c.is_lifted_by_it() {
                c.free_limb();
                press.hold = lift(c, i, pointer, out);
            } else if !*was_told && c.is_pulled().is_some_and(|time| time > PULLED_S) {
                *was_told = true;
                out.push(StageToDaemon::AvatarTouched {
                    touch: TouchKind::Pull,
                    zone: *zone,
                    is_left: *is_left,
                });
            }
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
            Hold::Pulls(..) => c.free_limb(),
            Hold::Slides(_) => {}
            Hold::Rests => {
                let (zone, is_left) = tapped(c, press.at);
                out.push(StageToDaemon::AvatarTouched {
                    touch: TouchKind::Tap,
                    zone,
                    is_left,
                });
            }
        }
    }
}

/// From here on the user carries it by what is at `pointer`.
fn lift(
    c: &mut Controller,
    i: &mut Interaction,
    pointer: Vec2,
    out: &mut Vec<StageToDaemon>,
) -> Hold {
    i.on_clicked(c, out);
    let grip = c.anchor - pointer;
    c.pick_up(pointer);
    out.push(StageToDaemon::AvatarCarried {
        state: CarryState::PickedUp,
        drop_px: 0,
    });
    Hold::Carries(grip)
}

/// The hand or foot that can be pulled there, while it stands or sits on an edge.
fn limb_at(c: &Controller, at: Vec2) -> Option<(Joint, TouchZone, bool)> {
    if c.rig().places().is_empty() || is_private(c, at) {
        return None;
    }
    let (zone, is_left) = place_of(c, at);
    let limb = match (zone, is_left) {
        (TouchZone::Hand, true) => Joint::LHand,
        (TouchZone::Hand, false) => Joint::RHand,
        (TouchZone::Foot, true) => Joint::LFoot,
        (TouchZone::Foot, false) => Joint::RFoot,
        _ => return None,
    };
    c.can_be_pulled(limb).then_some((limb, zone, is_left))
}

fn zone_of(c: &Controller, at: Vec2) -> TouchZone {
    let bounds = c.screen_bounds();
    if at.y < bounds.y as f32 + bounds.height as f32 * HEAD_SHARE {
        TouchZone::Head
    } else {
        TouchZone::Body
    }
}

const fn is_on_head(zone: TouchZone) -> bool {
    matches!(
        zone,
        TouchZone::Head | TouchZone::Nose | TouchZone::Cheek | TouchZone::Ear
    )
}

const fn zone_for(part: Part) -> TouchZone {
    match part {
        Part::Head => TouchZone::Head,
        Part::Nose => TouchZone::Nose,
        Part::Cheek => TouchZone::Cheek,
        Part::Ear => TouchZone::Ear,
        Part::Neck => TouchZone::Neck,
        Part::Shoulder => TouchZone::Shoulder,
        Part::Arm => TouchZone::Arm,
        Part::Hand => TouchZone::Hand,
        Part::Chest => TouchZone::Body,
        Part::Side => TouchZone::Side,
        Part::Belly => TouchZone::Belly,
        Part::Back => TouchZone::Back,
        Part::Leg => TouchZone::Leg,
        Part::Knee => TouchZone::Knee,
        Part::Foot => TouchZone::Foot,
    }
}

/// The part of the body that is seen there, and whether it is a left one. If the
/// figure does not know its parts, head or body.
fn place_of(c: &Controller, at: Vec2) -> (TouchZone, bool) {
    let scale = c.space.pixels_per_meter();
    // The one nearest to the viewer, else the one nearest to the pointer.
    let mut seen: Option<(f32, Part, bool)> = None;
    let mut beside: Option<(f32, Part, bool)> = None;
    for place in c.rig().places() {
        let [from, to] = [place.from, place.to].map(|p| c.space.world_to_screen(p));
        let along = to - from;
        let share = ((at - from).dot(along) / along.length_squared().max(1.0)).clamp(0.0, 1.0);
        let away = (from + along * share).distance(at) / scale;
        let found = |value| Some((value, place.part, place.is_left));
        let room = place.radius.powi(2) - away.powi(2);
        if room >= 0.0 {
            let front = place.from.z + (place.to.z - place.from.z) * share;
            let near = front + room.sqrt() + place.ahead;
            if seen.is_none_or(|(best, ..)| near > best) {
                seen = found(near);
            }
        } else if !matches!(
            place.part,
            Part::Nose | Part::Cheek | Part::Ear | Part::Neck
        ) && beside.is_none_or(|(best, ..)| away - place.radius < best)
        {
            beside = found(away - place.radius);
        }
    }
    let beside = beside.filter(|(away, ..)| *away < NEAR_SHARE * c.height_px() / scale);
    seen.or(beside)
        .map_or((zone_of(c, at), false), |(_, part, is_left)| {
            (zone_for(part), is_left)
        })
}

/// What a tap means there. In a private place it may be meant for anything.
fn tapped(c: &Controller, at: Vec2) -> (TouchZone, bool) {
    if is_private(c, at) {
        return (zone_of(c, at), false);
    }
    if c.rig().places().is_empty() {
        (roughly(c, at), false)
    } else {
        place_of(c, at)
    }
}

/// By the height on the picture only.
fn roughly(c: &Controller, at: Vec2) -> TouchZone {
    let zone = zone_of(c, at);
    if zone == TouchZone::Head {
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
    use crate::test_rig::{controller, run, snowwhite};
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
            touch.drag(&mut c, &mut i, at + vec2(3.0, 0.0), Seat::Free, &mut out);
            touch.release(&mut c, &mut out);
            assert_eq!(
                out.pop(),
                Some(StageToDaemon::AvatarTouched {
                    touch: TouchKind::Tap,
                    zone,
                    is_left: false,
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
                zone: TouchZone::Head,
                is_left: false,
            }]
        );
        out.clear();

        touch.press(&c, belly);
        let to = belly + vec2(-200.0, -500.0);
        touch.drag(&mut c, &mut i, to, Seat::Free, &mut out);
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

    #[test]
    fn knows_every_part_of_its_body() {
        use nudgeling_figure::rig::BodyState;
        for state in [BodyState::Idle, BodyState::Sit] {
            let c = snowwhite(state);
            let mut seen = 0;
            for place in c.rig().places() {
                let at = c.space.world_to_screen((place.from + place.to) * 0.5);
                let (zone, is_left) = place_of(&c, at);
                if matches!(place.part, Part::Head | Part::Leg | Part::Arm | Part::Chest) {
                    // Something may be in front of those.
                    continue;
                }
                assert_eq!(zone, zone_for(place.part), "{state:?} {place:?}");
                assert_eq!(is_left, place.is_left, "{state:?} {place:?}");
                seen += 1;
            }
            assert!(seen >= 16, "{state:?} {seen}");
            let head = c.joint_px(Joint::HeadTop);
            let hair = head + vec2(c.height_px() * 0.12, 0.0);
            assert_eq!(place_of(&c, hair).0, TouchZone::Head);
            let foot = c.joint_px(Joint::LFoot);
            assert_eq!(tapped(&c, foot), (TouchZone::Foot, true));
        }
    }
}
