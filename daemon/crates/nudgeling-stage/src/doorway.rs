//! How a visitor comes and goes: over the right edge of the desktop.

use glam::{Vec2, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::Locomotion;

use crate::controller::Controller;
use crate::layout::Side;

/// Body heights per second.
const SPEED: f32 = 0.95;
/// A long way is walked faster, so that it takes no longer than this (s).
const LONGEST_WAY_S: f32 = 9.0;
/// Body heights between the edge and where the monitors carry it again.
const DOORSTEP: f32 = 0.3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    /// No visitor at all, or one that is inside.
    #[default]
    Inside,
    /// Not to be seen yet.
    Outside,
    Enters,
    /// Walks to the edge.
    Leaves,
    /// Beyond it.
    Vanishes,
    Gone,
}

#[derive(Debug, Default)]
pub struct Doorway {
    phase: Phase,
    /// Where it wants to go once it is inside.
    goal: Option<(Vec2, f32)>,
}

impl Doorway {
    /// Waits beyond the edge until it is told to go somewhere.
    pub fn wait_outside(&mut self, c: &mut Controller) {
        c.visible = false;
        self.phase = Phase::Outside;
    }

    /// `true`: on its way in, it goes to `goal` afterwards.
    pub fn enter(&mut self, goal: Vec2, speed: f32, c: &mut Controller) -> bool {
        match self.phase {
            Phase::Outside => {
                let (edge, floor) = right_edge(c);
                let height = c.height_px();
                c.visible = true;
                c.teleport(vec2(edge + height * 0.5, floor));
                stride(-1.0, c);
                self.phase = Phase::Enters;
            }
            Phase::Enters => {}
            _ => return false,
        }
        self.goal = Some((goal, speed));
        true
    }

    pub fn leave(&mut self, c: &mut Controller) {
        self.phase = match self.phase {
            Phase::Outside => Phase::Gone,
            Phase::Inside => {
                c.leave_seat();
                Phase::Leaves
            }
            // Turns round on the doorstep.
            Phase::Enters => {
                stride(1.0, c);
                Phase::Vanishes
            }
            other => other,
        };
    }

    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.phase == Phase::Gone
    }

    #[must_use]
    pub fn is_crossing(&self) -> bool {
        matches!(self.phase, Phase::Enters | Phase::Vanishes)
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller) {
        if self.phase == Phase::Inside {
            return;
        }
        let height = c.height_px();
        let step = SPEED * height * delta;
        let (edge, floor) = right_edge(c);
        match self.phase {
            Phase::Enters | Phase::Vanishes if !c.is_free() => {
                // The user caught it on the doorstep.
                self.phase = if self.phase == Phase::Enters {
                    Phase::Inside
                } else {
                    Phase::Leaves
                };
            }
            Phase::Enters => {
                c.teleport(vec2(c.anchor.x - step, floor));
                if c.anchor.x <= edge - height * DOORSTEP {
                    self.phase = Phase::Inside;
                    c.rig_mut().set_body_state(BodyState::Idle);
                    if let Some((goal, speed)) = self.goal.take() {
                        c.move_to(goal, Locomotion::Walk, speed);
                    }
                }
            }
            Phase::Leaves if c.is_free() && !c.is_walking() => {
                let layout = &c.space.layout;
                let door = layout.walkable_x(c.anchor, f32::INFINITY, height * DOORSTEP);
                let way = door - c.anchor.x;
                if way > 2.0 {
                    let speed = (SPEED * height).max(way / LONGEST_WAY_S);
                    c.move_to(vec2(door, floor), Locomotion::Walk, speed);
                } else {
                    stride(1.0, c);
                    self.phase = Phase::Vanishes;
                }
            }
            Phase::Vanishes => {
                c.teleport(vec2(c.anchor.x + step, floor));
                if c.anchor.x > edge + height * 0.5 {
                    c.visible = false;
                    self.phase = Phase::Gone;
                }
            }
            _ => {}
        }
    }
}

/// Walks where no monitor is; the way is up to the caller.
fn stride(facing: f32, c: &mut Controller) {
    let speed = SPEED * c.height_px() / c.space.pixels_per_meter();
    c.rig_mut().set_walk_speed(speed);
    c.rig_mut().set_facing(facing);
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

    #[test]
    fn comes_in_goes_to_its_place_and_leaves() {
        let (mut c, _) = controller_and_rig();
        let mut d = Doorway::default();
        d.wait_outside(&mut c);
        play(&mut d, &mut c, 1.0);
        assert!(!c.visible);
        let (edge, floor) = right_edge(&c);
        let goal = vec2(edge - 700.0, floor);
        assert!(d.enter(goal, 0.0, &mut c));
        assert!(c.visible && c.anchor.x > edge);
        play(&mut d, &mut c, 20.0);
        assert!((c.anchor.x - goal.x).abs() < 3.0, "{:?}", c.anchor);
        assert!(!d.enter(goal, 0.0, &mut c), "it is inside");
        d.leave(&mut c);
        play(&mut d, &mut c, 25.0);
        assert!(d.is_gone() && !c.visible);
    }

    #[test]
    fn leaves_without_ever_coming_in() {
        let (mut c, _) = controller_and_rig();
        let mut d = Doorway::default();
        d.wait_outside(&mut c);
        d.leave(&mut c);
        assert!(d.is_gone());
    }
}
