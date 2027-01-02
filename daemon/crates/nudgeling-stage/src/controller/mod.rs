//! Behaviour of the figure, the same for every model: walking in desktop
//! pixels, faces, natural gaze, blinking, breathing, gestures, sitting on
//! windows, being carried and dropped, lip-sync. Talks only to the [`Rig`].

mod carry;
mod face;
mod gesture;
mod ladder;
mod lean;
mod locomotion;
mod peek;
mod perch;
mod pull;
mod ride;
mod slip;
mod squeeze;
mod stumble;
mod talk;
#[cfg(test)]
mod tests;
mod trip;

pub use gesture::{Fate, gesture_of};
pub use talk::Engaged;
pub use trip::Exploration;

use std::fmt;
use std::path::{Path, PathBuf};

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::Joint;
use nudgeling_figure::rig::{Prop, Rig};
use nudgeling_protocol::{HandstandState, OneLeg, ScreenRect};

use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::Rect;
use crate::layout::Layout;
use crate::space::Space;

/// Higher above the ground it has nothing below its feet.
const AIRBORNE_PX: f32 = 4.0;
/// Counts as moving this long after the window below it moved (s).
const SEAT_RIDE_S: f64 = 0.5;

/// What happened since [`Controller::take_events`] was last called.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Arrived,
    /// Its window is shaken.
    Shaken(nudgeling_protocol::Shake),
    /// What it leaned, lay or sat on is gone.
    SupportLost(nudgeling_protocol::Loss),
    /// Back on the floor after the user carried it; height of the fall in pixels.
    Landed(f32),
    /// Turned into another model.
    ModelChanged,
    /// Stopped eating; `finished` = to the last bite.
    MealOver {
        finished: bool,
    },
    /// How it gets on standing on one leg.
    OneLeg(OneLeg),
    /// How its handstand goes, and how long it was up (s).
    Handstand(HandstandState, f32),
    /// It rests its hands on its knees and pants.
    OutOfBreath,
    /// Its hands are at its shoes: now they come off or go on.
    HandsAtShoes,
    /// Something it says to itself.
    Thought(String),
}

pub struct Controller {
    pub space: Space,
    /// Current anchor (feet) in desktop pixels.
    pub anchor: Vec2,
    /// Occupied by a window.
    pub busy: bool,
    /// False while it plays hide and seek and is nowhere.
    pub visible: bool,
    /// Hangs and falls as a ragdoll instead of dangling and landing on its feet.
    pub ragdoll_falls: bool,
    /// Sleeps and hides on the monitor it stands on, if there is a choice.
    pub stays_on_monitor: bool,
    /// Where the mouse is, desktop pixels.
    pub pointer: Vec2,
    rig: Box<dyn Rig>,
    model: PathBuf,
    /// Asked for, but not there yet.
    wanted_model: Option<PathBuf>,
    /// Waits until the figure stands still.
    next_rig: Option<Box<dyn Rig>>,
    /// The next figure waits until it is let in (`relay.rs`).
    pub holds_model: bool,
    events: Vec<Event>,
    /// See [`Self::offset`].
    offset: Vec3,
    /// Seconds since the start; f64, because it runs all day.
    time: f64,
    walk: locomotion::Walk,
    face: face::Face,
    talking: talk::Talking,
    gesture: gesture::Playing,
    carry: carry::Carrying,
    perch: perch::Perching,
    trip: trip::Exploring,
    ladder: ladder::Laddering,
    riding: ride::Riding,
    slip: slip::Slipping,
    lean: lean::Leaning,
    peek: peek::Peeking,
    stumbling: Option<stumble::Stumbling>,
    squeezed: squeeze::Squeezed,
    pulled: pull::Pulled,
}

impl fmt::Debug for Controller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Controller")
            .field("anchor", &self.anchor)
            .field("busy", &self.busy)
            .field("model", &self.model)
            .field("carry", &self.carry.state)
            .field("perch", &self.perch.state)
            .finish_non_exhaustive()
    }
}

impl Controller {
    /// Stands on the floor of its home monitor, on the right. `model`: the
    /// file `rig` comes from.
    #[must_use]
    pub fn new(space: Space, rig: Box<dyn Rig>, model: PathBuf) -> Self {
        let home = space.layout.home();
        let anchor = vec2(
            home.rect.x as f32 + home.rect.width as f32 * 0.8,
            home.floor,
        );
        let mut controller = Self {
            space,
            anchor,
            busy: false,
            visible: true,
            ragdoll_falls: false,
            stays_on_monitor: false,
            pointer: anchor,
            rig,
            model,
            wanted_model: None,
            next_rig: None,
            holds_model: false,
            events: Vec::new(),
            offset: Vec3::ZERO,
            time: 0.0,
            walk: locomotion::Walk::default(),
            face: face::Face::default(),
            talking: talk::Talking::default(),
            gesture: gesture::Playing::default(),
            carry: carry::Carrying::default(),
            perch: perch::Perching::default(),
            trip: trip::Exploring::default(),
            ladder: ladder::Laddering::default(),
            riding: ride::Riding::default(),
            slip: slip::Slipping::default(),
            lean: lean::Leaning::default(),
            peek: peek::Peeking::default(),
            stumbling: None,
            squeezed: squeeze::Squeezed::default(),
            pulled: pull::Pulled::default(),
        };
        controller.space.aim(anchor, None);
        controller.sync_position();
        controller
    }

    #[must_use]
    pub fn rig(&self) -> &dyn Rig {
        &*self.rig
    }

    pub fn rig_mut(&mut self) -> &mut dyn Rig {
        &mut *self.rig
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    // --- Model --------------------------------------------------------------

    /// File of the present model.
    #[must_use]
    pub fn model(&self) -> &Path {
        &self.model
    }

    /// Wants to turn into the model at `path`. True if it has to be loaded now;
    /// the answer goes to [`Self::model_loaded`].
    pub fn change_model(&mut self, path: PathBuf) -> bool {
        if path == self.model {
            self.wanted_model = None;
            self.next_rig = None;
            return false;
        }
        if self.wanted_model.as_ref() == Some(&path) {
            return false;
        }
        self.wanted_model = Some(path);
        self.next_rig = None;
        self.leave_seat();
        true
    }

    /// Turns into it as soon as the figure stands still on the floor. `None`:
    /// it cannot be used, the figure stays as it is.
    pub fn model_loaded(&mut self, path: &Path, rig: Option<Box<dyn Rig>>) {
        if self.wanted_model.as_deref() != Some(path) {
            return;
        }
        if rig.is_none() {
            tracing::warn!(path = %path.display(), "cannot use this model, staying as it is");
            self.wanted_model = None;
        }
        self.next_rig = rig;
    }

    pub(crate) fn update_model(&mut self) {
        if self.holds_model || self.next_rig.is_none() || !self.is_free() {
            return;
        }
        let (Some(rig), Some(path)) = (self.next_rig.take(), self.wanted_model.take()) else {
            return;
        };
        self.stop_gesture();
        self.stop_moving();
        self.model = path;
        self.rig = rig;
        self.sync_position();
        self.wear_mood();
        self.events.push(Event::ModelChanged);
    }

    // --- State --------------------------------------------------------------

    /// Stands (or walks) on the floor with nothing important to do.
    #[must_use]
    pub fn is_free(&self) -> bool {
        !self.busy
            && !self.is_carried()
            && self.carry.doll.is_none()
            && !self.is_seat_bound()
            && !self.is_stumbling()
            && !self.is_squeezed()
            && self.is_pulled().is_none()
    }

    /// Does it move so much that every frame counts?
    #[must_use]
    pub fn is_lively(&self) -> bool {
        self.walk.is_moving
            || self.busy
            || self.is_carried()
            || self.is_gesturing()
            || self.is_stumbling()
            || self.is_squeezed()
            || self.time - self.perch.moved_at < SEAT_RIDE_S
            || (self.perch.state.is_acrobatic() && !self.is_up_behind())
            || self.held_limb().is_some()
            || self.is_talking()
            || self.moves_in_talk()
            || self.is_panting()
    }

    /// The figure's box on the desktop, whole pixels.
    #[must_use]
    pub fn screen_bounds(&self) -> ScreenRect {
        let mut aabb = self.rig.world_aabb();
        aabb.min.y -= self.gesture.hop;
        aabb.max.y -= self.gesture.hop;
        Rect::around(aabb.corners().map(|p| self.space.world_to_screen(p))).to_screen()
    }

    /// Desktop pixel of a hand, foot or the head; the feet if the model has no
    /// such joints.
    #[must_use]
    pub fn joint_px(&self, joint: Joint) -> Vec2 {
        self.joint(joint)
            .map_or(self.anchor, |at| self.space.world_to_screen(at))
    }

    /// The same in the world; `None` if the figure has none.
    #[must_use]
    pub fn joint(&self, joint: Joint) -> Option<glam::Vec3> {
        match &self.carry.doll {
            Some(doll) => Some(doll.at(joint)),
            None => self.rig.joint(joint),
        }
    }

    /// Peg, hammer and rope.
    #[must_use]
    pub fn props(&self) -> &[Prop] {
        self.trip.kit.props()
    }

    /// The figure's height in desktop pixels.
    #[must_use]
    pub fn height_px(&self) -> f32 {
        self.rig.height() * self.space.pixels_per_meter()
    }

    /// A body height for what the hand of the user does: at most as high as the
    /// screen, though it may be so close that only its head fits there.
    #[must_use]
    pub fn hand_scale_px(&self) -> f32 {
        let layout = &self.space.layout;
        let screen = layout.screens()[layout.index_at(self.pointer)].rect;
        self.height_px().min(screen.height as f32)
    }

    /// The monitors changed: back onto a visible place if necessary.
    pub fn set_layout(&mut self, layout: Layout) {
        self.space.set_layout(layout);
        self.find_ground();
    }

    /// After a change of the monitors or of its size.
    pub fn find_ground(&mut self) {
        let layout = &self.space.layout;
        let screen = layout.screen_at(self.anchor);
        let (left, right) = (screen.min.x + SIDE_MARGIN, screen.max.x - SIDE_MARGIN);
        let mut at = vec2(
            self.anchor.x.min(right).max(left),
            self.anchor.y.min(screen.max.y).max(screen.min.y),
        );
        at.y = at.y.min(layout.floor_at(at));
        self.walk.is_moving = false;
        self.perch.state = perch::Perch::None;
        self.space.aim(at, None);
        self.teleport(at);
        if !self.busy && !self.is_carried() {
            self.rig
                .set_body_state(nudgeling_figure::rig::BodyState::Idle);
            self.fall_to_floor();
        }
    }

    /// One frame. The rig is updated by the caller, once everybody who moves
    /// it is done.
    pub fn update(&mut self, delta: f32) {
        self.time += f64::from(delta);
        self.update_model();
        self.update_locomotion(delta);
        self.update_perch(delta);
        self.update_lean(delta);
        self.update_stumble(delta);
        self.update_squeeze(delta);
        self.update_pull(delta);
        self.update_ride(delta);
        self.update_carry(delta);
        self.space.aim(self.anchor, Some(delta));
        self.update_gesture(delta);
        self.keep_stance();
        self.turn_to_friend();
        self.update_offsets(delta);
        self.update_expressions(delta);
        self.update_breath(delta);
        self.rest_a_little(delta);
        self.update_look(delta);
        self.update_visemes();
        self.update_talk(delta);
        let layout = &self.space.layout;
        let ground = layout.walk_height(layout.index_at(self.anchor), self.anchor.x);
        self.rig
            .set_airborne(!self.is_seat_bound() && self.anchor.y < ground - AIRBORNE_PX);
    }
}
