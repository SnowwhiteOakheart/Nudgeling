//! For games with its hands the figure becomes so large for a while that they
//! can be seen well. It fades out where it stands and is back large, and the
//! other way round. The size itself is changed by the stage.

use glam::Vec2;

use crate::controller::Controller;
use crate::geom::{Rect, smoothstep};

/// Busy with something else, it waits so long.
const PATIENCE_S: f32 = 6.0;
const FADE_S: f32 = 0.25;
/// Height of the large figure, as a share of the screen.
const HEIGHT_SHARE: f32 = 0.55;
/// So much room it needs to both sides, in body heights.
const ROOM: f32 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Off,
    /// Until it stands on the floor and has time.
    Waits,
    FadesOut,
    /// Large; at first it fades in.
    Near,
    Leaves,
    FadesIn,
}

/// What the stage has to do now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Make it `height` pixels tall, standing at `x`.
    Grow { height: f32, x: f32 },
    /// Back to its size at this place.
    Shrink { at: Vec2 },
    /// It has no time.
    GaveUp,
}

#[derive(Debug, Default)]
pub struct Closeup {
    phase: Phase,
    time: f32,
    before: Option<Vec2>,
}

impl Closeup {
    pub fn come(&mut self, c: &mut Controller) {
        match self.phase {
            Phase::Off | Phase::FadesIn => {
                c.leave_seat();
                self.enter(Phase::Waits);
            }
            Phase::Leaves => self.enter(Phase::Near),
            _ => {}
        }
    }

    pub fn go(&mut self) {
        match self.phase {
            Phase::Waits => self.enter(Phase::Off),
            Phase::FadesOut => self.enter(Phase::FadesIn),
            Phase::Near => self.enter(Phase::Leaves),
            _ => {}
        }
    }

    /// Ends at once; where it stood, if it has to shrink.
    pub fn cancel(&mut self) -> Option<Vec2> {
        self.phase = Phase::Off;
        self.before.take()
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.phase != Phase::Off
    }

    /// Its size is not the usual one.
    #[must_use]
    pub fn is_large(&self) -> bool {
        self.before.is_some()
    }

    /// Large and completely there.
    #[must_use]
    pub fn is_near(&self) -> bool {
        self.phase == Phase::Near && self.time >= FADE_S
    }

    #[must_use]
    pub fn opacity(&self) -> f32 {
        let share = smoothstep(0.0, FADE_S, self.time);
        match self.phase {
            Phase::FadesOut | Phase::Leaves => 1.0 - share,
            Phase::Near | Phase::FadesIn => share,
            Phase::Off | Phase::Waits => 1.0,
        }
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller) -> Option<Change> {
        self.time += delta;
        let is_over = self.time >= FADE_S;
        match self.phase {
            Phase::Waits if c.is_free() => {
                c.stop_gesture();
                c.stop_moving();
                c.rig_mut().set_facing(0.0);
                self.enter(Phase::FadesOut);
            }
            Phase::Waits if self.time > PATIENCE_S => {
                self.enter(Phase::Off);
                return Some(Change::GaveUp);
            }
            Phase::FadesOut if is_over => {
                self.before = Some(c.anchor);
                self.enter(Phase::Near);
                let layout = &c.space.layout;
                let index = layout.index_at(c.anchor - Vec2::Y * 2.0);
                let screen = Rect::from(layout.screens()[index].rect);
                let height = (HEIGHT_SHARE * screen.size().y).max(c.height_px());
                let room = (height * ROOM).min(screen.size().x * 0.5);
                let x = c.anchor.x.clamp(screen.min.x + room, screen.max.x - room);
                return Some(Change::Grow { height, x });
            }
            Phase::Leaves if is_over => {
                self.enter(Phase::FadesIn);
                return self.before.take().map(|at| Change::Shrink { at });
            }
            Phase::FadesIn if is_over => self.enter(Phase::Off),
            _ => {}
        }
        None
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }
}
