//! For games with its hands the figure becomes so large for a while that they
//! can be seen well. It fades out where it stands and is back large, and the
//! other way round. The size itself is changed by the stage.
//!
//! To talk it comes closer still, face to face with the user: only head and
//! chest are in the picture then, the feet are far below the screen, and it
//! stays until it is sent back. The games work there as well.

use glam::{Vec2, vec2};
use nudgeling_protocol::LookTarget;

use crate::controller::Controller;
use crate::geom::{Rect, smoothstep};

/// Busy with something else, it waits so long.
const PATIENCE_S: f32 = 6.0;
/// The same to talk: it may have to get out of bed first.
const LONG_PATIENCE_S: f32 = 20.0;
const FADE_S: f32 = 0.25;
/// Face to face: height of the head, and where its middle is from the top of the
/// screen, both as a share of the room above the taskbar.
const HEAD_SHARE: f32 = 0.36;
const HEAD_AT: f32 = 0.38;
/// It comes at most so far from the middle of the screen, as a share of its width.
const ASIDE: f32 = 0.2;
/// The user can push it so close to the edge, in head heights.
const HEAD_ROOM: f32 = 0.6;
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
    /// Show it like this, face to face.
    Face(Place),
    /// Back to its size at this place.
    Shrink { at: Vec2 },
    /// It has no time.
    GaveUp,
}

/// Where it is face to face, desktop pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Middle of the head.
    pub head: Vec2,
    /// Height of the head.
    size: f32,
    /// From the middle of the head down to the feet.
    neck: f32,
    pub pixels_per_meter: f32,
    /// What the window shows.
    pub window: Rect,
}

impl Place {
    /// Where its feet are.
    #[must_use]
    pub fn feet(&self) -> Vec2 {
        self.head + Vec2::Y * self.neck
    }

    /// For a figure `height` tall with its eyes at `eyes` (meters) that stood at
    /// `x`, above `floor`.
    fn on(screen: Rect, floor: f32, x: f32, height: f32, eyes: f32) -> Self {
        // Never the whole screen: Windows would take it for a game.
        let window = Rect {
            min: screen.min + 1.0,
            max: vec2(screen.max.x, floor.min(screen.max.y - 1.0)),
        };
        let room = window.size();
        // The eyes are in the middle of the head. Models differ, so within limits.
        let head_m = (2.0 * (height - eyes)).clamp(height * 0.1, height * 0.5);
        let size = HEAD_SHARE * room.min_element();
        let pixels_per_meter = size / head_m.max(0.01);
        let (middle, aside) = (window.center().x, ASIDE * room.x);
        Self {
            head: vec2(
                x.clamp(middle - aside, middle + aside),
                window.min.y + HEAD_AT * room.y,
            ),
            size,
            neck: (height - head_m * 0.5) * pixels_per_meter,
            pixels_per_meter,
            window,
        }
    }
}

#[derive(Debug, Default)]
pub struct Closeup {
    phase: Phase,
    time: f32,
    before: Option<Vec2>,
    /// It comes to talk and stays until [`Self::step_back`].
    talks: bool,
    place: Option<Place>,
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

    /// Comes face to face with the user.
    pub fn come_to_talk(&mut self, c: &mut Controller) {
        self.talks = true;
        self.come(c);
    }

    /// They talked enough.
    pub fn step_back(&mut self) {
        if std::mem::take(&mut self.talks) {
            self.go();
        }
    }

    /// It is on its way to talk or there.
    #[must_use]
    pub const fn is_to_talk(&self) -> bool {
        self.talks
    }

    /// It stands face to face with the user.
    #[must_use]
    pub fn is_face_to_face(&self) -> bool {
        self.talks && self.phase == Phase::Near
    }

    /// What the UI takes for the figure then: the head, desktop pixels.
    #[must_use]
    pub fn head(&self) -> Option<Rect> {
        self.place
            .map(|p| Rect::at(p.head, Vec2::ZERO).grow(p.size * 0.5))
    }

    /// The user pushes it so many pixels to the right; how far it went.
    pub fn slide(&mut self, by: f32) -> f32 {
        let Some(place) = &mut self.place else {
            return 0.0;
        };
        let room = HEAD_ROOM * place.size;
        let to = (place.head.x + by).clamp(place.window.min.x + room, place.window.max.x - room);
        let went = to - place.head.x;
        place.head.x = to;
        went
    }

    /// The game is over. To talk it stays.
    pub fn go(&mut self) {
        if self.talks {
            return;
        }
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
        self.talks = false;
        self.place = None;
        self.before.take()
    }

    /// It has its size again and only appears.
    pub fn fade_in(&mut self) {
        self.enter(Phase::FadesIn);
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

    /// `has_time`: it is not still getting up from somewhere.
    pub fn update(&mut self, delta: f32, has_time: bool, c: &mut Controller) -> Option<Change> {
        self.time += delta;
        let is_over = self.time >= FADE_S;
        match self.phase {
            Phase::Waits if c.is_free() && has_time => {
                c.stop_gesture();
                c.stop_moving();
                c.turn_to(0.0);
                self.enter(Phase::FadesOut);
            }
            Phase::Waits if self.time > self.patience() => {
                self.talks = false;
                self.enter(Phase::Off);
                return Some(Change::GaveUp);
            }
            Phase::FadesOut if is_over => {
                self.before = Some(c.anchor);
                self.enter(Phase::Near);
                let layout = &c.space.layout;
                let index = layout.index_at(c.anchor - Vec2::Y * 2.0);
                let (screen, floor) = (layout.screens()[index].rect, layout.screens()[index].floor);
                let screen = Rect::from(screen);
                if self.talks {
                    let (rig, x) = (c.rig(), c.anchor.x);
                    let eyes = rig.eye_position().y - rig.position().y;
                    let place = Place::on(screen, floor, x, rig.height(), eyes);
                    self.place = Some(place);
                    return Some(Change::Face(place));
                }
                let height = (HEIGHT_SHARE * screen.size().y).max(c.height_px());
                let room = (height * ROOM).min(screen.size().x * 0.5);
                let x = c.anchor.x.clamp(screen.min.x + room, screen.max.x - room);
                return Some(Change::Grow { height, x });
            }
            Phase::Near | Phase::Leaves if !is_over || self.phase == Phase::Near => {
                if let Some(place) = self.place {
                    // Its feet stand on nothing there.
                    c.teleport(place.feet());
                    c.set_look_target(LookTarget::User);
                }
            }
            Phase::Leaves => {
                self.place = None;
                self.enter(Phase::FadesIn);
                return self.before.take().map(|at| Change::Shrink { at });
            }
            Phase::FadesIn if is_over => self.enter(Phase::Off),
            _ => {}
        }
        None
    }

    fn patience(&self) -> f32 {
        if self.talks {
            LONG_PATIENCE_S
        } else {
            PATIENCE_S
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }
}
