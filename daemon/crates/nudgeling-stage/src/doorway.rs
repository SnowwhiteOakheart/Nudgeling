//! How a visitor comes and goes, and the figure itself on its way to another
//! device and back: through a [`Door`] at the right edge of the
//! desktop. It opens the door itself, and the door is gone when nobody needs it.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::rig::{BodyState, Prop};
use nudgeling_protocol::Locomotion;

use crate::controller::Controller;
use crate::door::Door;
use crate::geom::{Rect, smoothstep};
use crate::layout::Side;

/// Body heights per second.
const SPEED: f32 = 0.95;
/// A long way is walked faster, so that it takes no longer than this (s).
const LONGEST_WAY_S: f32 = 9.0;
/// Where it stands behind the closed door, before it (body heights).
const BEHIND: f32 = -0.2;
/// Where it stands to open the door from outside, left of its middle.
const AT_KNOB: f32 = 0.56;
/// The door pops up when a visitor who leaves is this near (body heights), and
/// closes when one who came is so far away, or after this time (s).
const NEAR: f32 = 2.2;
const FAR: f32 = 0.8;
const STAYS_OPEN_S: f32 = 6.0;
/// The hand is at the knob; then the leaf goes on by itself.
const REACHES_S: f32 = 0.45;
const LETS_GO: f32 = 0.45;
/// Less open than this the leaf hides whoever is behind it; wings and tails
/// would still show beside the frame.
const HIDES: f32 = 0.35;
/// The leaf is out of the way.
const PASSABLE: f32 = 0.85;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    /// No visitor at all, or one that is inside.
    #[default]
    Inside,
    /// Not to be seen yet; the door may be there already.
    Outside,
    /// Stands behind the door and opens it.
    Opens,
    Enters,
    /// Walks to the door.
    Leaves,
    /// Stands before the door and opens it.
    OpensAgain,
    /// Goes round the leaf, then through the door.
    Turns,
    Vanishes,
    /// The door closes behind it.
    Closes,
    Gone,
}

#[derive(Debug, Default)]
pub struct Doorway {
    phase: Phase,
    /// In this phase (s).
    time: f32,
    /// Where it wants to go once it is inside.
    goal: Option<(Vec2, f32)>,
    door: Door,
    /// Where it is in front of the door: to the side, and before it.
    place: Vec2,
    /// Has to go before it is inside.
    turns_back: bool,
    /// The hands are at the knob.
    holds: bool,
}

impl Doorway {
    /// Waits out of sight until it is told to go somewhere.
    pub fn wait_outside(&mut self, c: &mut Controller) {
        c.visible = false;
        self.phase = Phase::Outside;
    }

    /// Its closed door pops up, the visitor stands behind it.
    pub fn stand_at_door(&mut self, c: &mut Controller) {
        if !self.is_outside() || self.door.is_there() {
            return;
        }
        let (edge, floor) = right_edge(c);
        self.door.appear(edge, floor, c.height_px());
        // Window and camera go there.
        c.space.aim(self.door.at(), None);
        c.teleport(self.door.at());
    }

    /// `true`: on its way in, it goes to `goal` afterwards.
    pub fn enter(&mut self, goal: Vec2, speed: f32, c: &mut Controller) -> bool {
        match self.phase {
            Phase::Outside | Phase::Gone => {
                self.stand_at_door(c);
                self.goes_on(Phase::Opens);
            }
            Phase::Opens | Phase::Enters => {}
            _ => return false,
        }
        self.goal = Some((goal, speed));
        true
    }

    pub fn leave(&mut self, c: &mut Controller) {
        match self.phase {
            Phase::Outside => {
                self.door.vanish();
                self.goes_on(Phase::Closes);
            }
            Phase::Inside => {
                c.leave_seat();
                self.goes_on(Phase::Leaves);
            }
            // Comes in first: it is quicker than turning round there.
            Phase::Opens | Phase::Enters => self.turns_back = true,
            _ => {}
        }
    }

    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.phase == Phase::Gone
    }

    /// Nobody is here: it is not to be seen and does nothing.
    #[must_use]
    pub fn is_outside(&self) -> bool {
        matches!(self.phase, Phase::Outside | Phase::Gone)
    }

    /// It is on its way out.
    #[must_use]
    pub fn is_leaving(&self) -> bool {
        self.turns_back
            || matches!(
                self.phase,
                Phase::Leaves | Phase::OpensAgain | Phase::Turns | Phase::Vanishes | Phase::Closes
            )
    }

    /// It is in the door, or the door is still to be seen.
    #[must_use]
    pub fn is_crossing(&self) -> bool {
        !matches!(
            self.phase,
            Phase::Inside | Phase::Outside | Phase::Leaves | Phase::Gone
        )
    }

    /// Every frame counts.
    #[must_use]
    pub fn is_lively(&self) -> bool {
        self.is_crossing() || self.door.is_moving()
    }

    #[must_use]
    pub fn has_door(&self) -> bool {
        self.door.is_there()
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        self.door.props(c)
    }

    /// What the window has to show, desktop pixels.
    #[must_use]
    pub fn area(&self, c: &Controller) -> Option<Rect> {
        self.door.area(c.height_px())
    }

    fn goes_on(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller) {
        self.door.update(delta);
        self.time += delta;
        let is_caught = !c.is_free() && self.is_crossing() && c.visible;
        if is_caught && self.phase != Phase::Closes {
            // The user took it out of the door.
            self.lets_go(c);
            c.offset(Vec3::ZERO);
            self.goal = None;
            let leaves = std::mem::take(&mut self.turns_back)
                || !matches!(self.phase, Phase::Opens | Phase::Enters);
            self.goes_on(if leaves { Phase::Leaves } else { Phase::Inside });
            return;
        }
        match self.phase {
            Phase::Inside => self.closes_behind(c),
            Phase::Opens => self.opens(true, c),
            Phase::Enters => {
                if self.walks_to(vec2(0.0, Door::doorstep()), delta, c) {
                    self.is_inside(c);
                }
            }
            Phase::Leaves if c.is_free() && !c.is_walking() => self.goes_to_door(c),
            Phase::Leaves => self.shows_way_out(c),
            Phase::OpensAgain => self.opens(false, c),
            Phase::Turns => {
                // In an arc before the opening.
                let to = vec2(0.0, Door::doorstep() * 0.85);
                if self.walks_to(to, delta, c) {
                    self.goes_on(Phase::Vanishes);
                }
            }
            Phase::Vanishes => {
                if self.walks_to(vec2(0.0, BEHIND), delta, c) {
                    c.rig_mut().set_body_state(BodyState::Idle);
                    self.door.vanish();
                    self.goes_on(Phase::Closes);
                }
            }
            Phase::Closes => {
                c.turn_to(2.0 + Door::faces());
                if self.door.open() < HIDES {
                    c.visible = false;
                }
                if !self.door.is_there() {
                    self.goes_on(Phase::Gone);
                }
            }
            // Whatever it was told meanwhile: only the door is to be seen.
            Phase::Outside | Phase::Gone => c.visible = false,
        }
    }

    /// Puts the figure where `place` says.
    fn stands(&self, c: &mut Controller) {
        let (pixel, depth) = self.door.place(self.place.x, self.place.y, c);
        c.teleport(pixel);
        let there = c.space.screen_to_world(pixel, depth);
        c.offset(there - c.ground());
    }

    /// Along the floor around the door. `true`: it is there.
    fn walks_to(&mut self, to: Vec2, delta: f32, c: &mut Controller) -> bool {
        let way = to - self.place;
        let step = SPEED * delta;
        let is_there = way.length() <= step;
        self.place = if is_there {
            to
        } else {
            self.place + way.normalize() * step
        };
        self.stands(c);
        if !is_there {
            let turned = Door::outwards(way);
            stride(turned.x.atan2(turned.y) / FRAC_PI_2, c);
        }
        is_there
    }

    /// With one hand at the knob, `from_behind` or from the side of the viewer.
    fn opens(&mut self, from_behind: bool, c: &mut Controller) {
        if from_behind {
            self.place = vec2(0.0, BEHIND);
            self.stands(c);
        }
        if !self.door.is_up() {
            self.time = 0.0;
            return;
        }
        c.visible = !from_behind || self.door.open() >= HIDES;
        let facing = if from_behind { Door::faces() } else { 0.75 };
        c.turn_to(facing);
        self.door.swing(self.time >= REACHES_S);
        let gone = smoothstep(LETS_GO * 0.5, LETS_GO, self.door.open());
        let weight = smoothstep(0.0, REACHES_S, self.time) * (1.0 - gone);
        let knob = self.door.knob(from_behind, c);
        // The other arm hangs down.
        let body = c.rig().position();
        let height = c.rig().height();
        let turn = glam::Quat::from_rotation_y(facing * FRAC_PI_2);
        let hangs = body + turn * glam::vec3(0.17, 0.44, 0.04) * height;
        c.rig_mut().set_hand_targets(hangs, knob, weight);
        self.holds = true;
        if self.door.open() >= PASSABLE {
            self.lets_go(c);
            self.goes_on(if from_behind {
                Phase::Enters
            } else {
                Phase::Turns
            });
        }
    }

    fn lets_go(&mut self, c: &mut Controller) {
        if std::mem::take(&mut self.holds) {
            let at = c.rig().position();
            c.rig_mut().set_hand_targets(at, at, 0.0);
        }
    }

    fn is_inside(&mut self, c: &mut Controller) {
        c.offset(Vec3::ZERO);
        c.rig_mut().set_body_state(BodyState::Idle);
        c.turn_to(0.0);
        let goal = self.goal.take();
        if std::mem::take(&mut self.turns_back) {
            self.goes_on(Phase::Leaves);
        } else {
            self.goes_on(Phase::Inside);
            if let Some((goal, speed)) = goal {
                c.move_to(goal, Locomotion::Walk, speed);
            }
        }
    }

    /// The door closes and goes once the leaf hits nobody.
    fn closes_behind(&mut self, c: &Controller) {
        let away = (c.anchor.x - self.door.at().x).abs();
        if self.door.is_there() && (away > FAR * c.height_px() || self.time > STAYS_OPEN_S) {
            self.door.vanish();
        }
    }

    /// Where it stands to open the door from inside, desktop pixels.
    fn way_out(c: &Controller) -> (f32, f32) {
        let (edge, floor) = right_edge(c);
        let mut door = Door::default();
        door.appear(edge, floor, c.height_px());
        (door.at().x - AT_KNOB * c.height_px(), floor)
    }

    fn shows_way_out(&mut self, c: &Controller) {
        let (x, _) = Self::way_out(c);
        if c.is_free() && (x - c.anchor.x).abs() < NEAR * c.height_px() {
            let (edge, floor) = right_edge(c);
            self.door.appear(edge, floor, c.height_px());
        }
    }

    fn goes_to_door(&mut self, c: &mut Controller) {
        self.shows_way_out(c);
        let (x, floor) = Self::way_out(c);
        let way = x - c.anchor.x;
        if way.abs() > 2.0 {
            let speed = (SPEED * c.height_px()).max(way.abs() / LONGEST_WAY_S);
            let before = c.anchor;
            c.move_to(vec2(x, floor), Locomotion::Walk, speed);
            if c.is_walking() || c.anchor != before {
                return;
            }
            // It gets no nearer: from here, then.
        }
        self.place = Door::beside(-AT_KNOB);
        self.goes_on(Phase::OpensAgain);
    }
}

/// Walks where no floor line helps; the way is up to the caller.
fn stride(facing: f32, c: &mut Controller) {
    let speed = SPEED * c.height_px() / c.space.pixels_per_meter();
    c.rig_mut().set_walk_speed(speed);
    c.turn_to(facing);
    c.rig_mut().set_body_state(BodyState::Walk);
}

/// Right end of the monitors it can walk between, and the floor there.
fn right_edge(c: &Controller) -> (f32, f32) {
    let layout = &c.space.layout;
    let mut index = layout.index_at(c.anchor);
    while let Some(next) = layout.neighbour(index, Side::Right) {
        index = next;
    }
    let screen = layout.screens()[index];
    (screen.rect.right() as f32, screen.floor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller_and_rig, run};

    fn play(d: &mut Doorway, c: &mut Controller, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            run(c, DT);
            d.update(DT, c);
        }
    }

    fn waiting() -> (Doorway, Controller) {
        let (mut c, _) = controller_and_rig();
        let mut d = Doorway::default();
        d.wait_outside(&mut c);
        (d, c)
    }

    #[test]
    fn comes_through_the_door_and_leaves_through_it() {
        let (mut d, mut c) = waiting();
        play(&mut d, &mut c, 1.0);
        assert!(!c.visible && !d.has_door() && d.props(&c).is_empty());
        d.stand_at_door(&mut c);
        play(&mut d, &mut c, 1.0);
        assert!(!c.visible && d.door.is_up() && d.door.is_closed());
        assert!(!d.is_lively(), "it only stands there");
        let (edge, floor) = right_edge(&c);
        let area = d.area(&c).expect("a door");
        assert!(area.max.x <= edge && area.contains(c.anchor));

        let goal = vec2(edge - 900.0, floor);
        assert!(d.enter(goal, 0.0, &mut c));
        play(&mut d, &mut c, 1.0);
        assert!(c.visible && !d.door.is_closed(), "it opens the door");
        assert!(c.rig().position().z < -0.1, "and stands behind it");
        play(&mut d, &mut c, 20.0);
        assert!((c.anchor.x - goal.x).abs() < 3.0, "{:?}", c.anchor);
        assert!(c.rig().position().z.abs() < 0.001, "in front as ever");
        assert!(!d.has_door(), "nobody needs it now");
        assert!(!d.enter(goal, 0.0, &mut c), "it is inside");

        d.leave(&mut c);
        play(&mut d, &mut c, 3.0);
        assert!(c.visible && !d.is_gone());
        play(&mut d, &mut c, 25.0);
        assert!(d.is_gone() && !c.visible && !d.has_door());
    }

    /// The door would tremble in a window that follows each step.
    #[test]
    fn the_window_stands_still_while_somebody_leaves() {
        let (mut c, _) = controller_and_rig();
        let mut d = Doorway::default();
        d.leave(&mut c);
        let (mut windows, mut frames) = (Vec::new(), 0);
        for _ in 0..(30.0 / DT) as usize {
            run(&mut c, DT);
            d.update(DT, &mut c);
            c.space.show_also(d.area(&c));
            c.space.aim(c.anchor, Some(DT));
            if d.has_door() {
                frames += 1;
                windows.push(c.space.window_px());
            }
        }
        windows.dedup();
        assert!(d.is_gone() && frames > 100);
        assert!(windows.len() <= 2, "{windows:?}");
    }

    /// Its size changes while it waits, and that ends games.
    #[test]
    fn nothing_shows_it_before_the_door_opens() {
        let (mut d, mut c) = waiting();
        d.stand_at_door(&mut c);
        for _ in 0..5 {
            crate::hide_and_seek::HideAndSeek::default().cancel(&mut c);
            assert!(!c.visible);
            c.visible = true;
            play(&mut d, &mut c, 0.1);
            assert!(!c.visible);
        }
    }

    #[test]
    fn leaves_without_ever_coming_in() {
        for has_door in [false, true] {
            let (mut d, mut c) = waiting();
            if has_door {
                d.stand_at_door(&mut c);
                play(&mut d, &mut c, 1.0);
            }
            d.leave(&mut c);
            play(&mut d, &mut c, 1.0);
            assert!(d.is_gone() && !d.has_door() && !c.visible);
        }
    }

    #[test]
    fn sent_away_in_the_door_it_still_goes() {
        let (mut d, mut c) = waiting();
        let (edge, floor) = right_edge(&c);
        d.enter(vec2(edge - 900.0, floor), 0.0, &mut c);
        play(&mut d, &mut c, 1.2);
        d.leave(&mut c);
        play(&mut d, &mut c, 25.0);
        assert!(d.is_gone() && !d.has_door());
    }

    /// Nobody sees it through the closed door, and nothing sticks out.
    #[test]
    fn walks_only_through_an_open_door() {
        let (mut d, mut c) = waiting();
        let (edge, floor) = right_edge(&c);
        d.enter(vec2(edge - 900.0, floor), 0.0, &mut c);
        for _ in 0..(6.0 / DT) as usize {
            run(&mut c, DT);
            let before = c.rig().position();
            d.update(DT, &mut c);
            let after = c.rig().position();
            if c.visible && d.is_crossing() {
                assert!(before.distance(after) < 0.1, "no jumps: {before} {after}");
                if after.z > before.z + 0.001 {
                    assert!(d.door.open() >= PASSABLE);
                }
            }
        }
        assert_eq!(d.phase, Phase::Inside);
    }
}
