//! Runs after the mouse pointer until it has it or gives up. The pointer itself
//! is left alone; what is said about it comes from the daemon.

use glam::{Vec2, vec2};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::{ChaseState, Locomotion, LookTarget, StageToDaemon};

use crate::controller::Controller;
use crate::geom::{Rect, to_point};
use crate::rhythm::marker;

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
/// Jumps for a pointer above it this often (s), each time with two hops.
const JUMPS_S: f32 = 2.4;
/// For the firefly it has its say after that, and stands and looks up for a
/// while (s), longer every time.
const RESTS_S: f32 = 5.0;
const RESTS_LONGER_S: f32 = 3.0;
/// The firefly lets itself be caught so often ...
const CATCHES: u8 = 3;
/// ... and darts away in between (s).
const FLEES_S: f32 = 1.4;
/// So far from its chest it gets away, in body heights.
const FLEES: Vec2 = vec2(0.9, 0.35);
/// Follows the pointer at this pace, and darts away at that one (1/s).
const FOLLOWS: f32 = 14.0;
const DARTS: f32 = 4.5;

#[derive(Debug, Clone, Copy)]
struct Running {
    left: f32,
    time: f32,
    look_in: f32,
    jump_in: f32,
    /// How often it jumped for the firefly in vain.
    tries: u8,
    /// Says that it is too high (s).
    complains_in: Option<f32>,
    swats: bool,
    firefly: Option<Firefly>,
}

/// A glowing dot the pointer leads around.
#[derive(Debug, Clone, Copy)]
struct Firefly {
    at: Vec2,
    /// Gets away in this direction for so long (s).
    flees: (f32, f32),
    /// How often it was caught already.
    caught: u8,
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
    pub fn start(&mut self, seconds: u8, swats: bool, firefly: bool, c: &mut Controller) {
        if self.running.is_none() && c.is_free() {
            c.stop_gesture();
            self.running = Some(Running {
                left: f32::from(seconds),
                time: 0.0,
                look_in: 0.0,
                jump_in: 0.4,
                tries: 0,
                complains_in: None,
                swats,
                firefly: firefly.then(|| Firefly {
                    at: c.anchor - vec2(0.0, c.height_px() * 1.1),
                    flees: (0.0, 0.0),
                    caught: 0,
                }),
            });
        }
    }

    /// Its hand may touch the pointer although that is beside it.
    #[must_use]
    pub fn reaches(&self, c: &Controller) -> bool {
        let way = c.pointer - c.anchor;
        self.swat > 0.0 && way.x.abs() < c.height_px() * ARM
    }

    /// The firefly, glowing on and off.
    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let Some((run, firefly)) = self.running.and_then(|run| Some((run, run.firefly?))) else {
            return Vec::new();
        };
        let glow = 0.75 + 0.25 * (run.time * 5.0).sin();
        let height = c.height_px();
        vec![
            marker(
                PropShape::Soft,
                firefly.at,
                height * 0.2 * glow,
                0.2,
                [1.0, 0.85, 0.35, 0.7],
                c,
            ),
            marker(
                PropShape::Sphere,
                firefly.at,
                height * 0.022,
                0.21,
                [1.0, 0.97, 0.7, 1.0],
                c,
            ),
        ]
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
        run.jump_in -= delta;
        let height = c.height_px();
        let target = match &mut run.firefly {
            Some(firefly) => {
                firefly.fly(delta, run.time, c);
                firefly.at
            }
            None => c.pointer,
        };
        let way = target - c.anchor;
        let is_beside = way.x.abs() < height * REACH;
        let is_low = way.y > -height * REACH_UP;
        let state = if is_beside && is_low && run.time > LEAST_S {
            if let Some(firefly) = &mut run.firefly {
                firefly.caught += 1;
                if firefly.caught < CATCHES {
                    // Through its fingers.
                    let side = if way.x > 0.0 { -1.0 } else { 1.0 };
                    firefly.flees = (side, FLEES_S);
                    run.time = 0.0;
                    run.tries = 0;
                    run.complains_in = None;
                    c.play(nudgeling_figure::Gesture::Clap);
                    return false;
                }
            }
            ChaseState::Caught
        } else if run.left <= 0.0 {
            ChaseState::Escaped
        } else {
            if let Some(wait) = &mut run.complains_in {
                *wait -= delta;
                if *wait <= 0.0 {
                    run.complains_in = None;
                    if !is_low {
                        out.push(StageToDaemon::Chase {
                            state: ChaseState::TooHigh,
                        });
                    }
                }
            }
            if is_beside && !is_low && run.jump_in <= 0.0 {
                let jump = nudgeling_figure::Gesture::JumpUp;
                c.play(jump);
                run.jump_in = JUMPS_S;
                if run.firefly.is_some() {
                    run.jump_in += RESTS_S + RESTS_LONGER_S * f32::from(run.tries);
                    run.tries = run.tries.saturating_add(1);
                    run.complains_in = Some(jump.duration());
                }
            }
            if run.look_in <= 0.0 {
                run.look_in = LOOKS_S;
                c.set_look_target(LookTarget::Screen {
                    point: to_point(target),
                });
                if !is_beside {
                    c.move_to(target, Locomotion::Walk, height * SPEED);
                }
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

impl Firefly {
    /// To the pointer, wherever that is, or away from the figure for a moment.
    fn fly(&mut self, delta: f32, time: f32, c: &Controller) {
        let height = c.height_px();
        self.flees.1 -= delta;
        let (to, pace) = if self.flees.1 > 0.0 {
            let chest = c.anchor - vec2(0.0, height * 0.75);
            (chest + vec2(self.flees.0, -1.0) * FLEES * height, DARTS)
        } else {
            (c.pointer, FOLLOWS)
        };
        let flutter = vec2((time * 7.0).sin(), (time * 9.3).cos()) * height * 0.03;
        // Where the figure cannot go, it could never be caught.
        let screens = c.space.layout.screens();
        let screen = screens[c.space.layout.index_at(c.anchor)].rect;
        let screen = Rect::from(screen);
        let goal = (to + flutter).clamp(screen.min, screen.max);
        self.at += (goal - self.at) * (pace * delta).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller, run};

    #[test]
    fn the_firefly_is_where_the_pointer_is() {
        let (mut c, mut chase, mut out) = (controller(), Chase::default(), Vec::new());
        chase.start(40, false, true, &mut c);
        // Far above and beside it, there it cannot be caught.
        for way in [vec2(-500.0, -700.0), vec2(450.0, -600.0)] {
            c.pointer = c.anchor + way;
            let pointer = c.pointer;
            for _ in 0..(1.0 / DT) as usize {
                c.pointer = pointer;
                run(&mut c, DT);
                chase.update(DT, &mut c, &mut out);
            }
            let at = chase.running.and_then(|run| run.firefly).map(|f| f.at);
            let off = at.expect("a firefly").distance(pointer);
            assert!(off < c.height_px() * 0.1, "{off} px away");
        }
        assert!(out.is_empty());
    }

    #[test]
    fn complains_after_every_try_for_a_firefly_too_high_up() {
        let too_high = StageToDaemon::Chase {
            state: ChaseState::TooHigh,
        };
        // It rests in between, longer every time, instead of jumping on and on.
        for (firefly, told, most) in [(true, vec![too_high; 3], 0.3), (false, vec![], 1.0)] {
            let (mut c, mut chase, mut out) = (controller(), Chase::default(), Vec::new());
            let high = c.anchor - vec2(0.0, c.height_px() * 1.8);
            chase.start(40, false, firefly, &mut c);
            let (mut jumps, mut frames) = (0.0, 0.0);
            for _ in 0..(28.0 / DT) as usize {
                c.pointer = high;
                run(&mut c, DT);
                chase.update(DT, &mut c, &mut out);
                frames += 1.0;
                if c.gesture() == Some(nudgeling_figure::Gesture::JumpUp) {
                    jumps += 1.0;
                }
            }
            assert!((0.15..most).contains(&(jumps / frames)), "{jumps}/{frames}");
            assert!(chase.is_playing(), "it goes on");
            assert_eq!(out, told);
        }
    }

    #[test]
    fn the_firefly_gets_away_twice() {
        let (mut c, mut chase, mut out) = (controller(), Chase::default(), Vec::new());
        // Beyond the edge of the screen.
        c.pointer = c.anchor + vec2(700.0, -100.0);
        chase.start(40, false, true, &mut c);
        assert_eq!(chase.props(&c).len(), 2);
        let from = c.anchor.x;
        let mut seconds = 0.0;
        while chase.is_playing() && seconds < 60.0 {
            run(&mut c, DT);
            chase.update(DT, &mut c, &mut out);
            seconds += DT;
        }
        assert!(c.anchor.x > from + 200.0, "led to the pointer");
        let caught = StageToDaemon::Chase {
            state: ChaseState::Caught,
        };
        assert_eq!(out, [caught]);
        assert!(seconds > 3.0 * LEAST_S, "{seconds}");
        assert!(chase.props(&c).is_empty());
    }
}
