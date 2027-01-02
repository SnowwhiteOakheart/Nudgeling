//! Leans against the side of a window: sits on the floor with its back to it,
//! or stands there casually. Without the window it falls over or stumbles.

use glam::{Vec2, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::{HorizontalDirection, Locomotion, Loss, WindowId};

use super::perch::Perch;
use super::{Controller, Event};
use crate::geom::move_toward;

const SPEED: f32 = 190.0;
/// Seconds until it has settled.
const SETTLES_S: f32 = 0.8;
/// From the window to the feet while it stands, and to the hips while it sits,
/// in body heights.
const STANDS_AT: f32 = 0.21;
const SITS_AT: f32 = nudgeling_figure::lounge::BACK;
/// How far it faces away from the window: standing a little, sitting nearly
/// all the way.
const STANDING_FACING: f32 = 0.14;
const SITTING_FACING: f32 = 0.78;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    #[default]
    Walk,
    /// Gets comfortable.
    Settle,
    Rest,
}

#[derive(Debug, Default)]
pub(super) struct Leaning {
    step: Step,
    /// Where the side of the window meets the floor.
    foot: Vec2,
    /// The window is there: -1 left, 1 right.
    side: f32,
    sits: bool,
    time: f32,
    /// How far the body is tipped over, also after it got up.
    pub tilt: f32,
}

impl Controller {
    /// Goes to the side of a window and leans there; called again when the
    /// window pushes it along.
    pub fn lean_on(&mut self, window: WindowId, foot: Vec2, side: HorizontalDirection, sits: bool) {
        #[allow(clippy::cast_precision_loss)]
        let side = side.sign() as f32;
        if self.perch.state == Perch::Lean
            && self.perch.window == window
            && self.lean.sits == sits
            && self.lean.side == side
        {
            self.lean.foot = foot;
            self.perch.moved_at = self.time;
            if self.walk.is_moving {
                self.walk.target.x = self.lean_spot().x;
            }
            return;
        }
        if self.busy || self.is_carried() || self.perch.state > Perch::Approach {
            return;
        }
        self.stop_gesture();
        self.perch.state = Perch::Lean;
        self.perch.window = window;
        self.lean = Leaning {
            foot,
            side,
            sits,
            tilt: self.lean.tilt,
            ..Leaning::default()
        };
        self.start_moving(self.lean_spot(), Locomotion::Walk, SPEED);
    }

    fn lean_spot(&self) -> Vec2 {
        let away = if self.lean.sits { SITS_AT } else { STANDS_AT };
        vec2(
            self.lean.foot.x - self.lean.side * away * self.height_px(),
            self.anchor.y,
        )
    }

    /// Settled against the side of a window.
    #[must_use]
    pub fn leans(&self) -> bool {
        self.perch.state == Perch::Lean && self.lean.step != Step::Walk
    }

    /// Sits on the floor against a window.
    #[must_use]
    pub fn sits_on_floor(&self) -> bool {
        self.leans() && self.lean.sits
    }

    /// Where its back or shoulder touches the window (desktop pixels), and how
    /// far the touch goes up and down from there.
    #[must_use]
    pub fn leans_at(&self) -> Option<(Vec2, f32)> {
        let (up, half) = if self.lean.sits {
            (0.24, 0.17)
        } else {
            (nudgeling_figure::lounge::SHOULDER.1 - 0.05, 0.08)
        };
        let height = self.height_px();
        (self.perch.state == Perch::Lean && self.lean.step == Step::Rest).then(|| {
            let at = vec2(self.lean.foot.x, self.anchor.y - up * height);
            (at, half * height)
        })
    }

    /// What it leans, lies or sits on was taken away: it loses its balance or
    /// drops. `stumbles`: standing there it finds its feet again.
    pub fn lose_support(&mut self, stumbles: bool) {
        let side = match self.perch.state {
            Perch::Lean if self.lean.step != Step::Walk => {
                if stumbles && !self.lean.sits {
                    self.stumble(self.lean.side);
                    return;
                }
                self.lean.side
            }
            Perch::Seated if self.perch.lies => self.lies_towards(),
            Perch::Ladder if self.ladder.is_on_it() => {
                // It falls as soon as the ladder does.
                self.ladder.loses_window();
                return;
            }
            state => {
                self.leave_seat();
                if matches!(state, Perch::Seated | Perch::Explore) {
                    self.events.push(Event::SupportLost(Loss::Seat));
                }
                return;
            }
        };
        self.rig.set_body_state(BodyState::Idle);
        self.falls_over(side);
        self.events.push(Event::SupportLost(Loss::Fell));
    }

    pub(super) fn update_lean(&mut self, delta: f32) {
        if self.is_stumbling() {
            return;
        }
        if let Some(tilt) = self.ladder.tilt().or_else(|| self.dangling_tilt()) {
            self.lean.tilt = tilt;
            self.rig.set_tilt(tilt);
            return;
        }
        let mut tilt = 0.0;
        if self.perch.state == Perch::Lean {
            self.lean.time += delta;
            match self.lean.step {
                Step::Walk if !self.walk.is_moving => {
                    self.lean.step = Step::Settle;
                    self.lean.time = 0.0;
                    let away = if self.lean.sits {
                        SITTING_FACING
                    } else {
                        STANDING_FACING
                    };
                    self.rig.set_facing(-self.lean.side * away);
                    self.rig
                        .set_body_state(match (self.lean.sits, self.lean.side > 0.0) {
                            (true, _) => BodyState::SitOnFloor,
                            // It faces the user: its left is on the right.
                            (false, true) => BodyState::LeanLeft,
                            (false, false) => BodyState::LeanRight,
                        });
                }
                Step::Settle if self.lean.time >= SETTLES_S => self.lean.step = Step::Rest,
                _ => {}
            }
            if self.lean.step != Step::Walk {
                let to = self.lean_spot();
                if to != self.anchor {
                    self.anchor.x = move_toward(self.anchor.x, to.x, delta * 1500.0);
                    self.sync_position();
                }
                if !self.lean.sits {
                    tilt = self.lean.side * leaning();
                }
            }
        }
        if self.lean.tilt != tilt {
            // From a ladder it has further to go.
            let speed = (leaning() / SETTLES_S * 1.3).max((self.lean.tilt.abs() - 0.15) * 4.0);
            self.lean.tilt = move_toward(self.lean.tilt, tilt, delta * speed);
            self.rig.set_tilt(self.lean.tilt);
        }
    }
}

/// Angle at which the shoulder meets the window.
fn leaning() -> f32 {
    let (beside, up) = nudgeling_figure::lounge::SHOULDER;
    // up * sin + beside * cos = STANDS_AT
    (STANDS_AT / beside.hypot(up)).asin() - beside.atan2(up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shoulder_meets_the_window() {
        let (beside, up) = nudgeling_figure::lounge::SHOULDER;
        let angle = leaning();
        assert!(angle > 0.05 && angle < 0.25, "{angle}");
        let at = up * angle.sin() + beside * angle.cos();
        assert!((at - STANDS_AT).abs() < 1e-4);
    }
}
