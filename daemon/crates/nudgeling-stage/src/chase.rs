//! Runs after the mouse pointer until it has it or gives up. The pointer itself
//! is left alone; what is said about it comes from the daemon.

use nudgeling_protocol::{ChaseState, Locomotion, LookTarget, StageToDaemon};

use crate::controller::Controller;
use crate::geom::to_point;

/// Faster than it ever walks (px/s at a height of 300 px).
const SPEED: f32 = 1.7;
/// It can reach the pointer this far beside and above its feet, in body heights.
const REACH: f32 = 0.28;
const REACH_UP: f32 = 1.12;
/// Before that it cannot have it: a chase should last a moment (s).
const LEAST_S: f32 = 1.4;
/// Looks again where the pointer is this often (s).
const LOOKS_S: f32 = 0.2;
/// So close to it the hand may push the pointer, in body heights, and so long
/// after it arrived (s).
const ARM: f32 = 0.6;
const SWATS_S: f32 = 0.9;
/// Hops for a pointer above it this often (s).
const HOPS_S: f32 = 1.5;

#[derive(Debug, Clone, Copy)]
struct Running {
    left: f32,
    time: f32,
    look_in: f32,
    hop_in: f32,
    swats: bool,
}

#[derive(Debug, Default)]
pub struct Chase {
    running: Option<Running>,
    /// Its hand goes at the pointer for (s).
    swat: f32,
}

impl Chase {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.running.is_some()
    }

    /// Off it goes, unless it is busy.
    pub fn start(&mut self, seconds: u8, swats: bool, c: &mut Controller) {
        if self.running.is_none() && c.is_free() {
            c.stop_gesture();
            self.running = Some(Running {
                left: f32::from(seconds),
                time: 0.0,
                look_in: 0.0,
                hop_in: 0.4,
                swats,
            });
        }
    }

    /// Its hand may touch the pointer although that is beside it.
    #[must_use]
    pub fn reaches(&self, c: &Controller) -> bool {
        let way = c.pointer - c.anchor;
        self.swat > 0.0 && way.x.abs() < c.height_px() * ARM
    }

    /// Something else is going on.
    pub fn stop(&mut self) {
        self.running = None;
    }

    /// `true` when it hits at the pointer.
    pub fn update(&mut self, delta: f32, c: &mut Controller, out: &mut Vec<StageToDaemon>) -> bool {
        self.swat = (self.swat - delta).max(0.0);
        let Some(run) = &mut self.running else {
            return false;
        };
        if !c.is_free() {
            self.running = None;
            return false;
        }
        run.time += delta;
        run.left -= delta;
        run.look_in -= delta;
        run.hop_in -= delta;
        let height = c.height_px();
        let way = c.pointer - c.anchor;
        let is_beside = way.x.abs() < height * REACH;
        let is_low = way.y > -height * REACH_UP;
        let state = if is_beside && is_low && run.time > LEAST_S {
            ChaseState::Caught
        } else if run.left <= 0.0 {
            ChaseState::Escaped
        } else {
            if is_beside {
                if !is_low && run.hop_in <= 0.0 {
                    run.hop_in = HOPS_S;
                    c.play(nudgeling_figure::Gesture::Jump);
                }
            } else if run.look_in <= 0.0 {
                run.look_in = LOOKS_S;
                c.set_look_target(LookTarget::Screen {
                    point: to_point(c.pointer),
                });
                c.move_to(c.pointer, Locomotion::Walk, height * SPEED);
            }
            return false;
        };
        let swats = run.swats && state == ChaseState::Caught;
        self.running = None;
        c.stop_moving();
        c.set_look_target(LookTarget::Cursor);
        out.push(StageToDaemon::Chase { state });
        if swats {
            self.swat = SWATS_S;
        }
        swats
    }
}
