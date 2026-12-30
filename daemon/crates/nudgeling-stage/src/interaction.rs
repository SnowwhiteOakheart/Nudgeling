//! Plays the four phases of `push_window` / `pull_window`:
//!
//! * approach: walks or floats to the contact edge (stage only)
//! * dock: puts the hands on the edge, then reports `window_contact_reached`
//! * strain: follows `window_moved` at 60 Hz, step by step, leaning, with a
//!   strained face
//! * release: on `release_window` it lets go, relaxes, back to idle
//!
//! The daemon owns the real window; nothing here moves windows. A click on the
//! figure during an action sends `action_interrupted`.

use glam::{Vec2, vec2};
use nudgeling_protocol::{
    ActionId, ActionOutcome, Expression, InterruptReason, Locomotion, ScreenRect, StageToDaemon,
    WindowId, WindowInteraction,
};

use crate::controller::Controller;

const APPROACH_TIMEOUT: f32 = 8.0;
/// Hurries on long ways so that it arrives within this time.
const APPROACH_TIME: f32 = 5.0;
const DOCK_TIME: f32 = 0.3;
const RELEASE_TIME: f32 = 0.35;
/// Vertical spacing of the two hands on the window edge (px at 180 px/m).
const HAND_SPREAD_PX: f32 = 46.0;
/// Keep hands this far inside the window's vertical range.
const EDGE_MARGIN_PX: f32 = 24.0;
/// Facing while docked: 1.0 = pure profile; 0.67 turns the body about 30°
/// towards the camera so lean and strained face stay readable.
const PUSH_FACING: f32 = 0.67;
/// Turned further while it walks with the window, so that its steps go its way.
const STEP_FACING: f32 = 0.85;
/// It is happy this long about a window it moved (s).
const HAPPY_S: f32 = 1.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Approach,
    Dock,
    Strain,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Push,
    Pull,
}

/// The window that is being moved.
#[derive(Debug, Clone, Copy)]
struct Task {
    id: ActionId,
    window: WindowId,
    is_pull: bool,
    /// -1 left, 1 right.
    direction: f32,
    effort: f32,
    rect: ScreenRect,
}

#[derive(Debug, Default)]
pub struct Interaction {
    phase: Phase,
    task: Option<Task>,
    contact_y: f32,
    ik_weight: f32,
    phase_time: f32,
    velocity: f32,
    contact_sent: bool,
    happy_left: f32,
}

type Out = Vec<StageToDaemon>;

impl Interaction {
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn begin(&mut self, kind: Kind, msg: WindowInteraction, c: &mut Controller, out: &mut Out) {
        // A new action supersedes the old one.
        self.interrupt_if_running(InterruptReason::AnimationFailed, c, out);
        if c.is_carried() {
            let reason = InterruptReason::UserInteraction;
            out.push(StageToDaemon::ActionInterrupted {
                action_id: msg.action_id,
                reason,
            });
            return;
        }
        c.stop_gesture();
        let task = Task {
            id: msg.action_id,
            window: msg.window,
            is_pull: kind == Kind::Pull,
            direction: msg.direction.sign() as f32,
            effort: msg.effort.clamp(0.0, 1.0),
            rect: msg.window_rect,
        };
        self.task = Some(task);
        self.velocity = 0.0;
        self.ik_weight = 0.0;
        self.contact_sent = false;

        let (anchor, contact_y) = task.anchor(c);
        self.contact_y = contact_y;
        let on_floor = anchor.y >= ground_at(c, task.rect, anchor.x) - 1.0;
        let walks = on_floor && c.space.layout.can_walk(c.anchor, anchor);
        let speed =
            (260.0 + 200.0 * (1.0 - task.effort)).max(c.anchor.distance(anchor) / APPROACH_TIME);
        c.busy = true;
        self.enter(Phase::Approach, c);
        c.move_to(
            anchor,
            if walks {
                Locomotion::Walk
            } else {
                Locomotion::Float
            },
            speed,
        );
    }

    /// Streamed window position while it moves.
    pub fn window_moved(
        &mut self,
        id: ActionId,
        rect: ScreenRect,
        velocity: f32,
        c: &mut Controller,
    ) {
        let Some(task) = self.running(id) else { return };
        task.rect = rect;
        let (anchor, contact_y) = task.anchor(c);
        self.velocity = velocity;
        self.contact_y = contact_y;
        if self.phase == Phase::Dock {
            self.enter(Phase::Strain, c);
        }
        // Body glued to the edge: the window position is the source of truth.
        c.teleport(anchor);
    }

    pub fn release(&mut self, id: ActionId, outcome: ActionOutcome, c: &mut Controller) {
        if self.running(id).is_some() {
            self.finish(outcome == ActionOutcome::Completed, c);
        }
    }

    /// The user clicked or grabbed the figure.
    pub fn on_clicked(&mut self, c: &mut Controller, out: &mut Out) {
        if self.phase != Phase::Release {
            self.interrupt_if_running(InterruptReason::UserInteraction, c, out);
        }
    }

    pub fn on_disconnected(&mut self, c: &mut Controller) {
        if self.phase != Phase::Idle {
            self.finish(false, c);
        }
    }

    pub fn on_arrived(&mut self, c: &mut Controller) {
        if self.phase == Phase::Approach {
            self.enter(Phase::Dock, c);
        }
    }

    fn running(&mut self, id: ActionId) -> Option<&mut Task> {
        self.task
            .as_mut()
            .filter(|task| task.id == id && self.phase != Phase::Idle)
    }

    fn enter(&mut self, next: Phase, c: &mut Controller) {
        self.phase = next;
        self.phase_time = 0.0;
        let (side, effort) = self
            .task
            .map_or((0.0, 0.0), |task| (task.side(), task.effort));
        match next {
            Phase::Approach => c.set_expression(Expression::Focused, 0.5, 300),
            // Push: faces the way it goes; pull: faces the window.
            Phase::Dock => c.turn_to(-side * PUSH_FACING),
            Phase::Strain => {
                c.set_expression(Expression::Strain, 0.4 + 0.6 * effort, 250);
                c.turn_to(-side * STEP_FACING);
            }
            Phase::Release => {
                c.set_expression(Expression::Strain, 0.0, 300);
                c.set_expression(Expression::Focused, 0.0, 300);
                c.set_effort(0.0, 0.0);
            }
            Phase::Idle => {
                c.busy = false;
                // Turn back towards the user.
                c.turn_to(0.0);
                c.fall_to_floor();
            }
        }
    }

    fn interrupt_if_running(&mut self, reason: InterruptReason, c: &mut Controller, out: &mut Out) {
        let Some(task) = self.task.filter(|_| self.phase != Phase::Idle) else {
            return;
        };
        out.push(StageToDaemon::ActionInterrupted {
            action_id: task.id,
            reason,
        });
        self.finish(false, c);
    }

    fn finish(&mut self, success: bool, c: &mut Controller) {
        c.stop_moving();
        self.enter(Phase::Release, c);
        if success {
            c.set_expression(Expression::Happy, 0.9, 200);
            self.happy_left = HAPPY_S;
        }
    }

    fn update_hands(&self, c: &mut Controller) {
        let Some(task) = self.task else { return };
        let spread = vec2(
            0.0,
            HAND_SPREAD_PX * c.space.pixels_per_meter() / 180.0 * 0.5,
        );
        let at = vec2(task.edge_x(), self.contact_y);
        c.set_hands_px(at - spread, at + spread, self.ik_weight);
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller, out: &mut Out) {
        self.phase_time += delta;
        if self.happy_left > 0.0 {
            self.happy_left -= delta;
            if self.happy_left <= 0.0 {
                c.set_expression(Expression::Happy, 0.0, 500);
            }
        }
        let Some(task) = self.task else { return };
        match self.phase {
            Phase::Idle => {}
            Phase::Approach => {
                if self.phase_time > APPROACH_TIMEOUT {
                    self.interrupt_if_running(InterruptReason::Unreachable, c, out);
                }
            }
            Phase::Dock => {
                self.ik_weight = (self.ik_weight + delta / DOCK_TIME).min(1.0);
                self.update_hands(c);
                if self.ik_weight >= 1.0 && !self.contact_sent {
                    // Stays docked until the first `window_moved` arrives.
                    self.contact_sent = true;
                    out.push(StageToDaemon::WindowContactReached {
                        action_id: task.id,
                        window: task.window,
                    });
                }
            }
            Phase::Strain => {
                self.ik_weight = 1.0;
                self.update_hands(c);
                let speed = (self.velocity.abs() / 300.0).clamp(0.0, 1.0);
                let strain = task.effort * (0.4 + 0.6 * speed);
                // Push: lean into the window; pull: lean back away from it.
                let lean = (0.4 + 0.6 * strain) * if task.is_pull { -1.0 } else { 1.0 };
                c.set_effort(lean, strain);
                // Pulling it goes backwards.
                c.step_along(-task.side(), delta);
            }
            Phase::Release => {
                self.ik_weight = (self.ik_weight - delta / RELEASE_TIME).max(0.0);
                self.update_hands(c);
                if self.ik_weight <= 0.0 {
                    self.enter(Phase::Idle, c);
                }
            }
        }
    }
}

impl Task {
    /// X of the window edge the hands touch.
    fn edge_x(&self) -> f32 {
        let is_right = self.is_pull == (self.direction > 0.0);
        (if is_right {
            self.rect.right()
        } else {
            self.rect.x
        }) as f32
    }

    /// Which side of the edge the figure stands on (-1 left of it, 1 right).
    fn side(&self) -> f32 {
        if self.is_pull {
            self.direction
        } else {
            -self.direction
        }
    }

    /// Feet position beside the window, and the height of the hands.
    fn anchor(&self, c: &Controller) -> (Vec2, f32) {
        let ppm = c.space.pixels_per_meter();
        let hands = c.rig().hand_height() * ppm;
        let top = self.rect.y as f32 + EDGE_MARGIN_PX;
        let bottom = (self.rect.bottom() as f32 - EDGE_MARGIN_PX).max(top);
        let contact = (self.rect.y as f32 + self.rect.height as f32 * 0.55).clamp(top, bottom);
        // Stand on the floor if possible, float otherwise.
        let x = self.edge_x() + self.side() * c.rig().reach() * ppm;
        let feet_y = ground_at(c, self.rect, x).min(contact + hands);
        (vec2(x, feet_y), (feet_y - hands).clamp(top, bottom))
    }
}

/// Floor below the figure at `x`. Next to a window at the border that is the
/// floor of the neighbouring monitor.
fn ground_at(c: &Controller, rect: ScreenRect, x: f32) -> f32 {
    let layout = &c.space.layout;
    let middle = rect.y as f32 + rect.height as f32 * 0.5;
    layout.walk_height(layout.index_at(vec2(x, middle)), x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Event;
    use crate::test_rig::{DT, controller, controller_and_rig};
    use nudgeling_figure::rig::BodyState;
    use nudgeling_protocol::HorizontalDirection;

    struct Scene {
        c: Controller,
        i: Interaction,
        out: Out,
    }

    impl Scene {
        fn new() -> Self {
            Self {
                c: controller(),
                i: Interaction::default(),
                out: Vec::new(),
            }
        }

        fn begin(&mut self, kind: Kind, id: ActionId, rect: ScreenRect) {
            let msg = WindowInteraction {
                action_id: id,
                window: WindowId(9),
                window_rect: rect,
                direction: HorizontalDirection::Right,
                distance_px: 300,
                duration_ms: 1500,
                effort: 0.5,
            };
            self.i.begin(kind, msg, &mut self.c, &mut self.out);
        }

        fn run(&mut self, seconds: f32) {
            for _ in 0..(seconds / DT) as usize {
                self.c.update(DT);
                if self.c.take_events().contains(&Event::Arrived) {
                    self.i.on_arrived(&mut self.c);
                }
                self.i.update(DT, &mut self.c, &mut self.out);
            }
        }
    }

    const LOW: ScreenRect = ScreenRect::new(1000, 1200, 600, 300);

    #[test]
    fn pushes_a_window_through_all_phases() {
        let mut s = Scene::new();
        s.begin(Kind::Push, 1, LOW);
        assert_eq!(s.i.phase(), Phase::Approach);
        assert!(s.c.busy);
        s.run(6.0);
        assert_eq!(s.i.phase(), Phase::Dock);
        assert_eq!(
            s.out,
            [StageToDaemon::WindowContactReached {
                action_id: 1,
                window: WindowId(9)
            }],
            "once"
        );
        assert!(
            s.c.anchor.x < 1000.0 && s.c.anchor.y == 1540.0,
            "stands on the floor to the left"
        );
        let before = s.c.anchor;
        s.i.window_moved(2, LOW, 0.0, &mut s.c);
        assert_eq!(s.i.phase(), Phase::Dock, "not its window");
        s.i.window_moved(1, ScreenRect { x: 1100, ..LOW }, 200.0, &mut s.c);
        assert_eq!(
            (s.i.phase(), s.c.anchor),
            (Phase::Strain, before + vec2(100.0, 0.0)),
            "glued to the edge"
        );
        s.run(0.2);
        s.i.release(1, ActionOutcome::Completed, &mut s.c);
        assert_eq!(s.i.phase(), Phase::Release);
        s.run(1.0);
        assert!(s.i.phase() == Phase::Idle && !s.c.busy && s.out.len() == 1);
    }

    #[test]
    fn walks_with_the_window_backwards_when_it_pulls() {
        for (kind, sign) in [(Kind::Push, 1.0), (Kind::Pull, -1.0)] {
            let (c, seen) = controller_and_rig();
            let mut s = Scene { c, ..Scene::new() };
            s.begin(kind, 1, LOW);
            s.run(6.0);
            assert_eq!(seen.borrow().state, BodyState::Idle);
            let before = seen.borrow().states;
            for i in 1..=60 {
                let rect = ScreenRect {
                    x: LOW.x + i * 3,
                    ..LOW
                };
                s.i.window_moved(1, rect, 180.0, &mut s.c);
                s.run(DT * 1.5);
            }
            let (state, speed) = (seen.borrow().state, seen.borrow().walk_speed);
            assert!(
                state == BodyState::Walk && speed * sign > 0.1,
                "{kind:?}: {state:?} {speed}"
            );
            // Every change begins the step anew.
            assert!(seen.borrow().states - before <= 2, "goes on evenly");
            s.i.release(1, ActionOutcome::Completed, &mut s.c);
            assert_eq!(seen.borrow().state, BodyState::Idle);
            s.run(2.0);
        }
    }

    #[test]
    fn pulls_from_the_other_side_and_floats_to_high_windows() {
        let mut s = Scene::new();
        s.begin(Kind::Pull, 1, ScreenRect::new(1000, 100, 600, 300));
        s.run(6.0);
        assert_eq!(s.i.phase(), Phase::Dock);
        assert!(
            s.c.anchor.x > 1600.0 && s.c.anchor.y < 700.0,
            "floats at {}",
            s.c.anchor
        );
        s.i.release(1, ActionOutcome::Failed, &mut s.c);
        s.run(3.0);
        assert_eq!(s.c.anchor.y, 1540.0, "drops to the floor afterwards");
    }

    #[test]
    fn is_interrupted() {
        let interrupted =
            |action_id, reason| StageToDaemon::ActionInterrupted { action_id, reason };
        let mut s = Scene::new();
        s.begin(Kind::Push, 1, LOW);
        s.run(0.5);
        s.begin(Kind::Push, 2, LOW);
        assert_eq!(
            std::mem::take(&mut s.out),
            [interrupted(1, InterruptReason::AnimationFailed)]
        );
        s.i.on_clicked(&mut s.c, &mut s.out);
        s.i.on_clicked(&mut s.c, &mut s.out);
        assert_eq!(
            std::mem::take(&mut s.out),
            [interrupted(2, InterruptReason::UserInteraction)],
            "once"
        );
        s.run(1.0);
        assert!(s.i.phase() == Phase::Idle && !s.c.busy);

        s.c.pick_up(s.c.anchor);
        s.begin(Kind::Push, 3, LOW);
        assert_eq!(
            std::mem::take(&mut s.out),
            [interrupted(3, InterruptReason::UserInteraction)]
        );
        assert_eq!(s.i.phase(), Phase::Idle, "not while it is carried");
        s.c.let_go();
        s.run(2.0);

        // Something keeps it from getting there.
        s.begin(Kind::Push, 4, LOW);
        s.c.stop_moving();
        s.run(APPROACH_TIMEOUT + 0.1);
        assert_eq!(
            std::mem::take(&mut s.out),
            [interrupted(4, InterruptReason::Unreachable)]
        );
        s.begin(Kind::Push, 5, LOW);
        s.i.on_disconnected(&mut s.c);
        s.run(1.0);
        assert!(s.out.is_empty() && s.i.phase() == Phase::Idle);
    }

    #[test]
    fn stands_on_the_monitor_beside_a_low_window() {
        let c = controller();
        let mut last: Option<f32> = None;
        for x in 10..500 {
            let rect = ScreenRect::new(x, 1000, 624, 392);
            let task = Task {
                id: 1,
                window: WindowId(1),
                is_pull: false,
                direction: 1.0,
                effort: 0.5,
                rect,
            };
            let (feet, _) = task.anchor(&c);
            assert!(
                feet.x >= 0.0 || feet.y <= 1290.0,
                "stays visible beside a window at {x}"
            );
            assert!(
                last.is_none_or(|y| (feet.y - y).abs() < 6.0),
                "no jump beside a window at {x}"
            );
            last = Some(feet.y);
        }
    }
}
