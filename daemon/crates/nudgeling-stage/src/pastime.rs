//! What the figure does for minutes: reads, drinks tea, fishes, types, watches
//! a game with popcorn or plays along, watches television on a sofa (sleeping
//! is in `bedtime.rs`). The
//! daemon says when it starts and ends. Here it sits down (on a window it
//! sits already, on the floor there is an armchair), holds its things and lets
//! go of them while it has something else to do.

mod angling;
mod cards;
mod close;
mod films;
mod service;
mod sofa;

use std::f32::consts::PI;

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Grip, Prop, PropShape};
use nudgeling_protocol::{
    Activity, CardPlayer, CardTable, Catch, FoleySound, Locomotion, LookTarget, Show, UiLanguage,
};

use service::around_cup;

use crate::controller::Controller;
use crate::foley::passes;
use crate::geom::{Rect, lerp, move_toward, smoothstep, to_point};

/// Takes its things out or puts them away within this time (s).
const TAKE_S: f32 = 0.45;
/// The armchair appears a little faster than it sits down (s).
const CHAIR_S: f32 = 0.3;
/// Turned a little to the side, so that the legs are visible.
const FACING: f32 = 0.22;
/// So far it turns to what it watches at the most.
const TURNS_TO: f32 = 0.42;
/// Half the width of the armchair and what is around it (body heights).
const ARMCHAIR_HALF: f32 = 0.36;
/// How far the feet of the sitting figure are below its place (body heights).
const FEET_HANG: f32 = 0.1;

const BRASS: [f32; 4] = [1., 0.74, 0.32, 1.];
pub(crate) const COVER: [f32; 4] = [0.12, 0.22, 0.36, 1.0];
const PAPER: [f32; 4] = [0.97, 0.94, 0.86, 1.0];
const CUP: [f32; 4] = [0.95, 0.96, 0.98, 1.0];
const TEA: [f32; 4] = [0.62, 0.36, 0.14, 1.0];
const ROD: [f32; 4] = [0.66, 0.45, 0.24, 1.0];
const LINE: [f32; 4] = [0.92, 0.94, 0.97, 0.9];
const FLOAT: [f32; 4] = [0.9, 0.22, 0.2, 1.0];
const CUSHION: [f32; 4] = [0.39, 0.25, 0.56, 1.0];

/// A seat that it gets up from before it takes the other kind.
#[derive(Debug)]
enum OldSeat {
    Armchair,
    Sofa(sofa::Sofa),
}

#[derive(Debug, Default)]
pub struct Pastime {
    doing: Option<Activity>,
    /// A visiting stage draws its place setting and its half of a shared table,
    /// but never the pot.
    pub(crate) is_guest: bool,
    /// One design per activity, including when a gesture interrupts it.
    design: usize,
    laptop_badge: badge::Badge,
    rng: crate::geom::Rng,
    /// What it watches, or the shared tea table, on the desktop.
    watched: Option<Vec2>,
    /// Since it has its things in its hands (s).
    time: f32,
    /// What it winds in with the rod.
    haul: Option<angling::Haul>,
    /// How far they are out, `0.0..=1.0`.
    out: f32,
    /// How large the armchair is, `0.0..=1.0`, and where it lies.
    chair: f32,
    place: Vec3,
    /// It put the figure onto the armchair.
    is_sitting: bool,
    has_hands: bool,
    /// The armchair or the sofa lifts the figure.
    is_raised: bool,
    /// The sofa instead of the armchair, until it is gone.
    sofa: Option<sofa::Sofa>,
    /// Still there; what it does next begins when it is gone.
    old_seat: Option<OldSeat>,
    /// What is played on the sofa.
    cards: cards::Cards,
    /// The stock on the table while the user may take a card (desktop pixels).
    stock: Option<Rect>,
    /// It went where there is room for the sofa.
    made_room: bool,
    reaction: Option<nudgeling_protocol::Expression>,
    /// What it holds face to face with the user.
    close: close::Close,
    props: Vec<Prop>,
}

/// Where the hands go and what it looks at, in body heights, seen from between
/// the eyes: x to its left, z forward.
struct Pose {
    left: Vec3,
    right: Vec3,
    /// `None`: whatever catches its eye.
    looks_at: Option<Vec3>,
    lean: f32,
    /// What the right and the left hand hold; in body space.
    grips: [Option<Grip>; 2],
}

impl Pastime {
    /// Begins with `activity` as soon as the figure has time. Not for sleeping.
    /// `watched`: what it looks at, on the desktop.
    pub fn start(&mut self, activity: Activity, watched: Option<Vec2>, c: &mut Controller) {
        if self.doing != Some(activity) {
            let on_sofa = matches!(activity, Activity::Television | Activity::Cards);
            let changes_seat = self.sofa.is_some() != on_sofa;
            self.goes_over(on_sofa, c);
            // A seat that comes after an old one is not there yet.
            if changes_seat && self.chair > 0.0 && self.old_seat.is_none() {
                let old = self.sofa.take().map(OldSeat::Sofa);
                self.old_seat = Some(old.unwrap_or(OldSeat::Armchair));
            }
            self.design = self.rng.pick(3);
            if activity == Activity::Work {
                self.laptop_badge = badge::ALL[self.rng.pick(badge::ALL.len())];
            }
            self.time = 0.0;
            self.haul = None;
            self.sofa = None;
        }
        self.doing = Some(activity);
        self.watched = watched;
    }

    /// Watches `show` on a sofa. `middle`: the foot of its middle on the desktop if
    /// a friend sits on the other half.
    pub fn watch_television(
        &mut self,
        show: Option<Show>,
        middle: Option<Vec2>,
        c: &mut Controller,
    ) {
        let before = self.sofa_alone(middle);
        if self
            .sofa
            .as_ref()
            .is_some_and(|sofa| !sofa.matches(show, middle))
        {
            self.goes_over(true, c);
        }
        let is_new = self.doing != Some(Activity::Television);
        self.start(Activity::Television, middle, c);
        if is_new {
            let any = sofa::Posture::ALL[self.rng.pick(sofa::Posture::ALL.len())];
            // As it sits there already, so the sofa stays where it is.
            let posture = before.map_or(any, |sofa| sofa.posture);
            let mut show = sofa::settled(show, &mut self.rng, c);
            if let Some(before) = before {
                show.side = Some(before.faces);
            }
            self.made_room = before.is_some();
            self.sofa = Some(sofa::Sofa::new(show, middle, posture, c));
        }
    }

    /// Sits down on the sofa to play cards; `middle` as for the television.
    pub fn play_cards(&mut self, middle: Option<Vec2>, c: &mut Controller) {
        let before = self.sofa_alone(middle);
        if self
            .sofa
            .as_ref()
            .is_some_and(|sofa| !sofa.matches(None, middle))
        {
            self.goes_over(true, c);
        }
        let is_new = self.doing != Some(Activity::Cards);
        self.start(Activity::Cards, middle, c);
        if is_new {
            self.made_room = before.is_some();
            let side = before.map(|sofa| sofa.faces);
            let mut sofa = sofa::Sofa::for_cards(middle, side, c);
            if let Some(before) = before {
                sofa.glides_from(before);
            }
            self.sofa = Some(sofa);
        }
    }

    /// How it is on the sofa, if it goes on alone on it: from one thing to
    /// another the sofa stays where it is.
    fn sofa_alone(&self, middle: Option<Vec2>) -> Option<sofa::Place> {
        let sofa = self.sofa.as_ref()?;
        (self.is_sitting && middle.is_none() && !sofa.seat().1).then(|| sofa.place())
    }

    /// Something bites while it fishes: it winds it in and shows it.
    pub fn lands(&mut self, catch: Catch) {
        if self.doing == Some(Activity::Fish) {
            self.haul = Some(angling::Haul { catch, time: 0.0 });
        }
    }

    /// What lies on the table; `None`: nothing is played.
    pub fn set_cards(&mut self, table: Option<std::sync::Arc<CardTable>>, language: UiLanguage) {
        self.cards.set(table, language);
    }

    /// The stock on the table, if the user may take a card from it now
    /// (desktop pixels).
    #[must_use]
    pub const fn stock(&self) -> Option<Rect> {
        self.stock
    }

    /// The user takes a card from the stock at `at`; at which step.
    #[must_use]
    pub fn draws_at(&self, at: Vec2) -> Option<u32> {
        self.stock.filter(|stock| stock.contains(at))?;
        self.cards.waits_for_draw()
    }

    /// Sofa and television on the desktop: the window has to show them as well.
    #[must_use]
    pub fn area(&self, c: &Controller) -> Option<Rect> {
        self.sofa_there().map(|sofa| sofa.area(c))
    }

    /// It sits or lies on something of its own, and the user can push both.
    #[must_use]
    pub const fn can_slide(&self) -> bool {
        self.is_sitting && self.doing.is_some() && self.old_seat.is_none()
    }

    /// It does something, mostly with its hands.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.doing.is_some()
    }

    /// A friend sits at the same table or on the same sofa.
    #[must_use]
    pub const fn is_shared(&self) -> bool {
        self.watched.is_some()
            && matches!(
                self.doing,
                Some(Activity::Television | Activity::Cards | Activity::Tea)
            )
    }

    /// Its furniture on the desktop, that of a friend as well.
    #[must_use]
    pub fn extent(&self, c: &Controller) -> Rect {
        if let Some(sofa) = &self.sofa {
            return sofa.extent(c);
        }
        let half = ARMCHAIR_HALF * c.height_px();
        let middle = self.watched.filter(|_| self.is_shared());
        let friend = middle.map_or(c.anchor.x, |middle| 2.0 * middle.x - c.anchor.x);
        Rect {
            min: vec2(c.anchor.x.min(friend) - half, c.anchor.y - c.height_px()),
            max: vec2(c.anchor.x.max(friend) + half, c.anchor.y),
        }
    }

    /// The user pushes it and its furniture so many pixels to the right, and it
    /// goes on with what it does.
    pub fn slide(&mut self, by: f32, c: &mut Controller) {
        self.place.x += by / c.space.pixels_per_meter();
        if self.is_shared() {
            if let Some(middle) = &mut self.watched {
                middle.x += by;
            }
            if let Some(sofa) = &mut self.sofa {
                sofa.slide(by);
            }
        }
        c.teleport(c.anchor + Vec2::X * by);
    }

    /// The sofa that can be seen now.
    fn sofa_there(&self) -> Option<&sofa::Sofa> {
        let sofa = match &self.old_seat {
            Some(OldSeat::Sofa(sofa)) => Some(sofa),
            Some(OldSeat::Armchair) => None,
            None => self.sofa.as_ref(),
        };
        sofa.filter(|_| self.chair > 0.0)
    }

    /// It gets up and has nothing else to do; the seat is not gone yet.
    #[must_use]
    pub fn is_getting_up(&self) -> bool {
        self.doing.is_none() && self.chair > 0.0
    }

    /// Side and color of the light from the television.
    #[must_use]
    pub fn screen_light(&self) -> Option<(f32, Vec3)> {
        let sofa = self.sofa_there()?;
        Some((sofa.side(), sofa.light(self.time) * self.chair))
    }

    pub fn stop(&mut self, c: &mut Controller) {
        if self.doing.take().is_some() {
            self.react(None, c);
            self.let_go(c);
            self.stand_up(c);
        }
    }

    /// Puts away what it has for something else: on the same seat it stays seated.
    fn goes_over(&mut self, to_sofa: bool, c: &mut Controller) {
        if self.is_sitting && self.sofa.is_some() == to_sofa && self.doing.is_some() {
            self.doing = None;
            self.react(None, c);
            self.let_go(c);
            // Takes its place anew at once.
            self.is_sitting = false;
        } else {
            self.stop(c);
        }
    }

    #[must_use]
    pub const fn doing(&self) -> Option<Activity> {
        self.doing
    }

    /// It has a book in its hands.
    #[must_use]
    pub fn is_reading(&self) -> bool {
        self.doing == Some(Activity::Read) && self.out > 0.0
    }

    /// Book, cup, rod, laptop, popcorn and armchair.
    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// What makes a sound within the last `delta` seconds.
    #[must_use]
    pub fn sound(&self, delta: f32) -> Option<FoleySound> {
        if let Some(sound) = self.sound_close(delta) {
            return Some(sound);
        }
        // Its things are still on their way otherwise.
        let activity = self.doing.filter(|_| self.out >= 1.0)?;
        if activity == Activity::Cards {
            return self.cards.sounds(self.card_player(), delta);
        }
        if let Some(sofa) = &self.sofa {
            return sofa.sound(self.time, delta);
        }
        if activity == Activity::Fish {
            return angling::sound(self.time, self.haul, delta);
        }
        let delay = if activity == Activity::Tea && self.watched.is_some() {
            service::SECOND_POUR
        } else {
            0.
        };
        sound(activity, (self.time - delay).max(0.), delta)
    }

    /// `is_blocked`: the figure plays something else.
    pub fn update(&mut self, delta: f32, is_blocked: bool, c: &mut Controller) {
        self.props.clear();
        if let Some(old) = self.old_seat.take() {
            self.chair = move_toward(self.chair, 0.0, delta / CHAIR_S);
            let share = smoothstep(0.0, 1.0, self.chair);
            c.offset(Vec3::Y * share * Self::lifts(&old, c));
            self.is_raised = self.chair > 0.0;
            if self.is_raised {
                match &old {
                    OldSeat::Armchair => self.props.extend(armchair(self.place, share, c)),
                    OldSeat::Sofa(sofa) => sofa.draw(self.place, share, 0.0, c, &mut self.props),
                }
                self.old_seat = Some(old);
            }
            return;
        }
        if self.sofa.is_some() {
            self.update_sofa(delta, is_blocked, c);
            return;
        }
        if self.doing.is_some() && !is_blocked {
            // It needs its hands.
            c.sit_up();
            if c.leans() {
                c.leave_seat();
            }
        }
        let on_window = c.seated_on().is_some() && !c.is_walking() && c.is_at_rest();
        // There is no floor for the table up there.
        let has_place = if on_window {
            self.doing != Some(Activity::Tea)
        } else {
            c.is_free() && !c.is_walking()
        };
        let has_time = c.visible && !is_blocked && has_place;
        let active = self.doing.filter(|_| has_time);
        if active.is_some() && !on_window {
            if !self.is_sitting {
                self.is_sitting = true;
                self.place = c.ground();
            }
            let facing = self.watched.map_or(FACING, |at| {
                let side = (at.x - c.anchor.x) / c.height_px();
                side.clamp(-1.0, 1.0) * TURNS_TO
            });
            c.turn_to(facing);
            c.rig_mut().set_body_state(BodyState::Sit);
        } else {
            self.stand_up(c);
        }
        let chair = if self.is_sitting { 1.0 } else { 0.0 };
        self.chair = move_toward(self.chair, chair, delta / CHAIR_S);
        let share = smoothstep(0.0, 1.0, self.chair);
        if self.chair > 0.0 || self.is_raised {
            self.is_raised = self.chair > 0.0;
            c.offset(Vec3::Y * share * FEET_HANG * c.rig().height());
            self.props.extend(armchair(self.place, share, c));
        }
        if active == Some(Activity::Tea) {
            service::Seat::new(c, self.watched, self.is_guest).table(share, &mut self.props);
        }
        // A gesture needs the hands.
        let holds = active.is_some() && !c.is_gesturing();
        self.out = move_toward(self.out, if holds { 1.0 } else { 0.0 }, delta / TAKE_S);
        let Some(activity) = active.filter(|_| self.out > 0.0) else {
            self.let_go(c);
            return;
        };
        self.time += delta;
        if let Some(haul) = &mut self.haul {
            haul.time += delta;
        }
        let body = Body::of(c);
        let out = smoothstep(0.0, 1.0, self.out);
        let pose = if activity == Activity::Tea {
            let seat = service::Seat::new(c, self.watched, self.is_guest);
            seat.serve(&body, self.time, out, self.design, &mut self.props)
        } else if activity == Activity::Fish {
            angling::pose(self.time, self.haul)
        } else {
            pose(activity, self.time)
        };
        self.has_hands = true;
        hold(&pose, &body, out, c);
        let looks_at = pose.looks_at.filter(|_| holds && !c.is_in_talk());
        let looks_at = looks_at.map(|at| c.space.world_to_screen(body.at(at)));
        c.set_look_target(
            looks_at
                .or(self.watched.filter(|_| !c.is_in_talk()))
                .map_or(LookTarget::Cursor, |at| LookTarget::Screen {
                    point: to_point(at),
                }),
        );
        match activity {
            Activity::Read => self.props.extend(book(&body, self.time, out, self.design)),
            Activity::Tea => {} // The service also placed the hands above.
            Activity::Fish => {
                let floor = self.is_sitting.then_some(self.place.y);
                self.props
                    .extend(angling::rod(&body, self.time, self.haul, out, floor));
            }
            Activity::Work => self
                .props
                .extend(laptop(&body, self.time, out, self.laptop_badge)),
            Activity::Watch => {
                // One shrinks away before the other grows.
                let pad = pads(self.time) * 2.0 - 1.0;
                if pad < 0.0 {
                    self.props.extend(popcorn(&body, self.time, out * -pad));
                } else if pad > 0.0 {
                    self.props
                        .extend(gamepad(&body, self.time, out * pad, self.design));
                }
            }
            // The sofa has its own way, see above.
            Activity::Sleep | Activity::Television | Activity::Cards => {}
        }
    }

    /// How far a seat lifts it (m).
    fn lifts(seat: &OldSeat, c: &Controller) -> f32 {
        match seat {
            OldSeat::Armchair => FEET_HANG * c.rig().height(),
            OldSeat::Sofa(sofa) => sofa.lifts(c),
        }
    }

    fn react(&mut self, wanted: Option<nudgeling_protocol::Expression>, c: &mut Controller) {
        if self.reaction == wanted {
            return;
        }
        if let Some(old) = self.reaction.take() {
            c.set_expression(old, 0., 320);
        }
        if let Some(face) = wanted {
            c.set_expression(face, 1., 190);
        }
        self.reaction = wanted;
    }

    const fn card_player(&self) -> CardPlayer {
        if self.is_guest {
            CardPlayer::Guest
        } else {
            CardPlayer::Host
        }
    }

    /// On the sofa: sits or lies there, alone or beside a friend.
    fn update_sofa(&mut self, delta: f32, is_blocked: bool, c: &mut Controller) {
        self.stock = None;
        let Some(mut sofa) = self.sofa.take() else {
            return;
        };
        let is_on = matches!(self.doing, Some(Activity::Television | Activity::Cards));
        let me = self.card_player();
        self.cards.update(delta);
        if is_on && !is_blocked {
            // The sofa stands on the floor.
            c.sit_up();
            if c.leans() || c.seated_on().is_some() {
                c.leave_seat();
            }
        }
        let mut active = is_on && c.visible && !is_blocked && c.is_free() && !c.is_walking();
        if active && !self.is_sitting && !self.made_room {
            self.made_room = true;
            if let Some(x) = sofa.steps_to(c) {
                c.move_to(vec2(x, c.anchor.y), Locomotion::Walk, 0.0);
                active = false;
            }
        }
        if active {
            if !self.is_sitting {
                self.is_sitting = true;
                self.place = c.ground();
                sofa.settle(c);
            }
            c.turn_to(sofa.facing());
            c.rig_mut().set_body_state(sofa.state());
        } else {
            self.stand_up(c);
        }
        let chair = if self.is_sitting { 1.0 } else { 0.0 };
        self.chair = move_toward(self.chair, chair, delta / CHAIR_S);
        let share = smoothstep(0.0, 1.0, self.chair);
        if self.chair > 0.0 || self.is_raised {
            self.is_raised = self.chair > 0.0;
            sofa.glides(delta);
            c.offset(Vec3::Y * share * sofa.lifts(c));
            sofa.draw(self.place, share, self.time, c, &mut self.props);
            if let Some(frame) = sofa.table(self.place, share, c) {
                let (inner, is_shared) = sofa.seat();
                let seat = cards::Seat::new(me, inner, &Body::of(c), frame);
                self.cards.draw(frame, &seat, is_shared, &mut self.props);
                if share >= 1.0 && self.cards.waits_for_draw().is_some() {
                    self.stock = cards::stock_corners()
                        .map(|at| c.space.world_to_screen(frame.transform_point3(at)))
                        .map(|at| Rect { min: at, max: at })
                        .into_iter()
                        .reduce(|a, b| Rect {
                            min: a.min.min(b.min),
                            max: a.max.max(b.max),
                        });
                }
            }
        }
        let holds = active && !c.is_gesturing();
        self.out = move_toward(self.out, if holds { 1.0 } else { 0.0 }, delta / TAKE_S);
        if active || (is_on && self.watched.is_some()) {
            self.time += delta;
        }
        self.react(
            if holds && !c.is_talking() {
                sofa.reaction(self.time)
            } else {
                None
            },
            c,
        );
        if active && self.out > 0.0 {
            let out = smoothstep(0.0, 1.0, self.out);
            let look = if sofa.is_for_cards() {
                let looks = self.cards.looks(me, self.time);
                sofa.looks_at_cards(looks, self.place, c)
            } else {
                sofa.looks_at(self.place, self.time, c)
            };
            if sofa.has_hands() {
                self.has_hands = true;
                let body = Body::of(c);
                let table = sofa.table(self.place, 1.0, c);
                let pose = if let Some(frame) = table {
                    let (inner, _) = sofa.seat();
                    self.props.extend(self.cards.fan(&body, me, inner, out));
                    let seat = cards::Seat::new(me, inner, &body, frame);
                    self.cards.pose(&seat, self.time)
                } else {
                    sofa.things(&body, self.time, out, &mut self.props);
                    sofa.pose(self.time)
                };
                hold(&pose, &body, out, c);
                let eats = pose.looks_at.map(|at| c.space.world_to_screen(body.at(at)));
                let eats = eats.map(|at| LookTarget::Screen {
                    point: to_point(at),
                });
                c.set_look_target(eats.unwrap_or(look));
            } else {
                c.set_look_target(look);
                self.has_hands = true;
            }
        } else {
            self.let_go(c);
        }
        if is_on || self.chair > 0.0 {
            self.sofa = Some(sofa);
        }
    }

    /// Free hands.
    fn let_go(&mut self, c: &mut Controller) {
        if std::mem::take(&mut self.has_hands) {
            let at = c.rig().position();
            c.rig_mut().set_hand_targets(at, at, 0.0);
            c.rig_mut().set_effort(0.0, 0.0);
            c.set_look_target(LookTarget::Cursor);
        }
        self.out = 0.0;
    }

    fn stand_up(&mut self, c: &mut Controller) {
        // Whoever took the figure away has posed it already.
        if std::mem::take(&mut self.is_sitting) && c.is_free() && !c.is_walking() {
            c.turn_to(0.0);
            c.rig_mut().set_body_state(BodyState::Idle);
        }
    }
}

/// Brings the hands to where `pose` wants them.
fn hold(pose: &Pose, body: &Body, out: f32, c: &mut Controller) {
    c.rig_mut()
        .set_hand_targets(body.at(pose.left), body.at(pose.right), out);
    for (is_left, grip) in [false, true].into_iter().zip(pose.grips) {
        let Some(grip) = grip else { continue };
        let grip = Grip {
            fingers: body.frame.transform_vector3(grip.fingers),
            palm: body.frame.transform_vector3(grip.palm),
            ..grip
        };
        c.rig_mut().set_grip(is_left, grip);
    }
    c.rig_mut().set_effort(pose.lean * out, 0.0);
}

/// The figure as a frame of reference: body heights from between its eyes.
pub(crate) struct Body {
    frame: Affine3A,
    height: f32,
}

impl Body {
    pub(crate) fn of(c: &Controller) -> Self {
        let rig = c.rig();
        let height = rig.height();
        let (_, turn, _) = rig.pose().root.to_scale_rotation_translation();
        let scale = Vec3::splat(height);
        Self {
            frame: Affine3A::from_scale_rotation_translation(scale, turn, rig.eye_position()),
            height,
        }
    }

    /// `p` in the world.
    pub(crate) fn at(&self, p: Vec3) -> Vec3 {
        self.frame.transform_point3(p)
    }

    pub(crate) fn prop(&self, shape: PropShape, part: Affine3A, color: [f32; 4]) -> Prop {
        Prop {
            shape,
            transform: self.frame * part,
            color,
        }
    }

    pub(crate) fn tube(
        &self,
        points: impl IntoIterator<Item = Vec3>,
        radius: f32,
        color: [f32; 4],
    ) -> Prop {
        Prop {
            shape: PropShape::Tube {
                points: points.into_iter().map(|p| self.at(p)).collect(),
                radius: radius * self.height,
            },
            transform: Affine3A::IDENTITY,
            color,
        }
    }
}

fn part(size: Vec3, turn: Quat, at: Vec3) -> Affine3A {
    Affine3A::from_scale_rotation_translation(size, turn, at)
}

fn sound(activity: Activity, time: f32, delta: f32) -> Option<FoleySound> {
    let passes = |period, at| passes(time, delta, period, at);
    match activity {
        Activity::Read => passes(PAGE_S, TURNS_S).then_some(FoleySound::Page),
        // Up from the saucer and back on it.
        Activity::Tea => (passes(SIP_S, 4.5) || passes(SIP_S, 7.4)).then_some(FoleySound::Cup),
        Activity::Fish => angling::sound(time, None, delta),
        Activity::Work => {
            // Every time a hand comes down; some keys are not heard, or it
            // would sound like a machine.
            let tap = PI / TAPS;
            let is_heard = ((time / tap).floor() * 2.4).sin() > -0.4;
            (time % THINKS_S < 7.0 && passes(tap, 0.0) && is_heard).then_some(FoleySound::Key)
        }
        Activity::Watch | Activity::Television | Activity::Cards | Activity::Sleep => None,
    }
}

fn pose(activity: Activity, time: f32) -> Pose {
    match activity {
        Activity::Read => {
            let (left, holds_left) = under_cover(1.0);
            let (right, holds_right) = right_hand(time);
            Pose {
                left,
                right,
                // The eyes do the rest of the way.
                looks_at: Some(BOOK + Vec3::Y * 0.07),
                lean: 0.1,
                grips: [Some(holds_right), Some(holds_left)],
            }
        }
        Activity::Tea => service::drinking_pose(SAUCER, cup_at(time), time),
        Activity::Work => {
            let base = laptop_at();
            // The hands take turns; now and then it stops and thinks.
            let types = 1.0 - smoothstep(7.0, 7.4, time % THINKS_S);
            let tap = |phase: f32| 0.012 * types * ((time * TAPS + phase).sin().max(0.0));
            let slide = |phase: f32| 0.018 * types * (time * 2.3 + phase).sin();
            // Bent fingers on the keys, the wrists in front of them.
            let grip = |side: f32| Grip {
                fingers: base.transform_vector3(vec3(-0.15 * side, 0.1, 1.0)),
                palm: base.transform_vector3(Vec3::NEG_Y),
                weight: 1.0,
                curl: 0.3,
            };
            Pose {
                left: base.transform_point3(vec3(0.06 + slide(0.0), 0.016 + tap(0.0), -0.06)),
                right: base.transform_point3(vec3(-0.06 + slide(1.4), 0.016 + tap(PI), -0.06)),
                looks_at: Some(LAPTOP + vec3(0.0, 0.1, 0.1)),
                lean: 0.12,
                grips: [Some(grip(-1.0)), Some(grip(1.0))],
            }
        }
        Activity::Watch => {
            let plays = pads(time);
            let (left, holds_left) = blend(around_bucket(), pad_hand(time, 1.0), plays);
            let (right, holds_right) = blend(snack_hand(time), pad_hand(time, -1.0), plays);
            Pose {
                left,
                right,
                // The mouth meets the hand; else it looks at the game.
                looks_at: (bites(time) > 0.0).then_some(AHEAD),
                lean: 0.03 + 0.2 * thrill(time),
                grips: [Some(holds_right), Some(holds_left)],
            }
        }
        Activity::Fish | Activity::Television | Activity::Cards | Activity::Sleep => {
            angling::pose(time, None)
        }
    }
}

/// From the wrist to what a closed hand holds: along it and in front of the palm.
const PALM: Vec2 = Vec2::new(0.05, 0.016);

/// From one way to hold something to another one.
fn blend(from: (Vec3, Grip), to: (Vec3, Grip), share: f32) -> (Vec3, Grip) {
    let (a, b) = (from.1, to.1);
    let grip = Grip {
        fingers: a.fingers.lerp(b.fingers, share),
        palm: a.palm.lerp(b.palm, share),
        weight: lerp(a.weight, b.weight, share),
        curl: lerp(a.curl, b.curl, share),
    };
    (from.0.lerp(to.0, share), grip)
}

// --- Book ---------------------------------------------------------------------

/// Close enough that both arms reach below it.
const BOOK: Vec3 = vec3(0.0, -0.235, 0.18);
/// Turns a page this often (s).
const PAGE_S: f32 = 9.0;
/// Before the next one the right hand lets go of the cover, has the page, lifts
/// it, leaves it to fall and holds the book again.
const REACHES_S: f32 = 5.8;
const HAS_PAGE_S: f32 = 6.8;
const TURNS_S: f32 = 7.0;
const LETS_FALL_S: f32 = 7.75;
const TURNED_S: f32 = 8.1;
const HOLDS_AGAIN_S: f32 = 8.85;
/// From the wrist to the tips of the fingers.
const HAND: f32 = 0.085;
/// How far the covers are bent towards the reader.
const BEND: f32 = 0.3;

/// The open book lies in its xy plane, the reader is on the side of -z.
fn book_at() -> Affine3A {
    part(Vec3::ONE, Quat::from_rotation_x(0.61), BOOK)
}

/// The hand on this side (1 = left) carries the cover from below: the wrist is
/// under the lower edge and the fingers lie on the outside.
fn under_cover(side: f32) -> (Vec3, Grip) {
    let cover = book_at() * Affine3A::from_rotation_y(BEND * side);
    let wrist = cover.transform_point3(vec3(0.064 * side, -0.106, 0.031));
    let grip = Grip {
        fingers: cover.transform_vector3(vec3(-0.12 * side, 1.0, 0.0)),
        palm: cover.transform_vector3(Vec3::NEG_Z),
        weight: 1.0,
        curl: 0.05,
    };
    (wrist, grip)
}

/// How far the page that is being turned is around the spine: from the reader's
/// right to the left.
fn page_angle(time: f32) -> f32 {
    lerp(
        PI - BEND,
        BEND,
        smoothstep(TURNS_S, TURNED_S, time % PAGE_S),
    )
}

/// Carries the cover, too, but now and then it goes round the edge of the book,
/// takes the page by its edge and leads it over.
fn right_hand(time: f32) -> (Vec3, Grip) {
    let (under, holds) = under_cover(-1.0);
    let t = time % PAGE_S;
    let away =
        smoothstep(REACHES_S, HAS_PAGE_S, t) * (1.0 - smoothstep(LETS_FALL_S, HOLDS_AGAIN_S, t));
    if away <= 0.0 {
        return (under, holds);
    }
    let book = book_at();
    let angle = page_angle(time);
    // Near the upper corner, where one sees it over the book.
    let edge = vec3(angle.cos() * 0.08, 0.078, -angle.sin() * 0.08 - 0.022);
    let fingers = vec3(0.1, 0.8, 0.5).normalize();
    let at_page = book.transform_point3(edge - fingers * HAND);
    let beside = book.transform_point3(vec3(-0.15, -0.1, -0.015));
    // A curve through `beside` halfway.
    let bow = beside * 2.0 - (under + at_page) * 0.5;
    // Back over the pages it keeps clear of them.
    let clear = book.transform_vector3(Vec3::NEG_Z) * 0.3 * away * away * (1.0 - away);
    let wrist = under.lerp(bow, away).lerp(bow.lerp(at_page, away), away) + clear;
    let turned = |from: Vec3, to: Vec3| from.lerp(book.transform_vector3(to), away);
    let grip = Grip {
        fingers: turned(holds.fingers, fingers),
        palm: turned(holds.palm, vec3(0.8, 0.0, 0.6)),
        curl: lerp(holds.curl, 0.25, away),
        ..holds
    };
    (wrist, grip)
}

fn book(body: &Body, time: f32, out: f32, design: usize) -> Vec<Prop> {
    let cover_color = [COVER, [0.88, 0.18, 0.38, 1.], [0.22, 0.09, 0.41, 1.]][design];
    let whole = book_at() * Affine3A::from_scale(Vec3::splat(out));
    let leaf = |angle: f32, size: Vec3, lift: f32, color| {
        let half = part(size, Quat::IDENTITY, vec3(size.x * 0.5, 0.0, 0.0));
        let turned = part(Vec3::ONE, Quat::from_rotation_y(angle), Vec3::Z * -lift);
        body.prop(PropShape::Cube, whole * turned * half, color)
    };
    let mut props = Vec::with_capacity(40);
    for (angle, front) in [(BEND, 1.), (PI - BEND, -1.)] {
        props.push(leaf(angle, vec3(0.098, 0.144, 0.006), 0., cover_color));
        props.push(leaf(angle, vec3(0.092, 0.136, 0.012), 0.009, PAPER));
        let cover = whole * Affine3A::from_rotation_y(angle);
        let mut detail = |x, y, z: f32, w, h, rotation, color| {
            props.push(body.prop(
                PropShape::Cube,
                cover
                    * part(
                        vec3(w, h, 0.0015),
                        Quat::from_rotation_z(rotation),
                        vec3(x, y, z * front),
                    ),
                color,
            ));
        };
        for side in [-1., 1.] {
            detail(0.05, side * 0.062, 0.004, 0.078, 0.0035, 0., BRASS);
            detail(0.05 + side * 0.039, 0., 0.004, 0.003, 0.125, 0., BRASS);
        }
        match design {
            1 => {
                // A manga jacket with a title strip and a little cat.
                detail(0.05, 0.041, 0.005, 0.066, 0.022, 0., PAPER);
                for i in -2i8..=2 {
                    detail(
                        0.05 + f32::from(i) * 0.012,
                        0.041,
                        0.007,
                        0.006,
                        0.015,
                        0.18,
                        COVER,
                    );
                }
                for s in [-1., 1.] {
                    detail(0.05 + s * 0.017, 0.005, 0.005, 0.017, 0.019, 0.7, PAPER);
                    detail(0.05 + s * 0.011, -0.009, 0.009, 0.005, 0.011, 0., COVER);
                }
                detail(0.05, -0.012, 0.007, 0.05, 0.035, 0., PAPER);
            }
            2 => {
                let pulse = 0.75 + 0.22 * (time * 2.8).sin();
                for i in 0..6u8 {
                    let a = f32::from(i) * PI / 3.;
                    detail(
                        0.05 + a.sin() * 0.025,
                        a.cos() * 0.025,
                        0.006,
                        0.023,
                        0.005,
                        -a,
                        [0.3, pulse, 1., 1.],
                    );
                }
                detail(
                    0.05,
                    0.,
                    0.007,
                    0.017,
                    0.017,
                    PI * 0.25,
                    [pulse, 1., 1., 1.],
                );
            }
            _ => {
                detail(0.05, 0., 0.004, 0.037, 0.037, PI * 0.25, BRASS);
                detail(0.05, 0., 0.006, 0.028, 0.028, PI * 0.25, COVER);
                detail(0.05, 0., 0.008, 0.009, 0.029, 0., PAPER);
                detail(0.05, 0., 0.008, 0.022, 0.007, 0., PAPER);
            }
        }
        for n in 0..5u8 {
            detail(
                0.048,
                0.04 - f32::from(n) * 0.019,
                -0.017,
                if n == 4 { 0.041 } else { 0.065 },
                0.003,
                0.,
                [0.38, 0.26, 0.22, 1.],
            );
        }
    }
    for (y, h, r, color) in [
        (0., 0.146, 0.016, COVER),
        (-0.054, 0.008, 0.018, BRASS),
        (0.054, 0.008, 0.018, BRASS),
    ] {
        props.push(body.prop(
            PropShape::Cylinder,
            whole * part(vec3(r, h, r), Quat::IDENTITY, Vec3::Y * y),
            color,
        ));
    }
    props.push(body.prop(
        PropShape::Cube,
        whole
            * part(
                vec3(0.014, 0.045, 0.003),
                Quat::from_rotation_z(-0.13),
                vec3(0.025, -0.079, -0.016),
            ),
        [0.95, 0.19, 0.29, 1.],
    ));
    if (TURNS_S..TURNED_S).contains(&(time % PAGE_S)) {
        props.push(leaf(
            page_angle(time),
            vec3(0.091, 0.135, 0.001),
            0.017,
            PAPER,
        ));
    }
    props
}

/// At rest, with the same handle and saucer as when drinking.
pub(crate) fn table_cup(frame: Affine3A, height: f32) -> Vec<Prop> {
    let body = Body {
        frame: frame * Affine3A::from_translation(-SAUCER),
        height,
    };
    let mut props = tea(&body, 0., 1., 0, SAUCER, 1.);
    props.retain(|p| p.color[3] >= 1.);
    props
}

// --- Tea ----------------------------------------------------------------------

const SAUCER: Vec3 = vec3(0.03, -0.315, 0.19);
const MOUTH: Vec3 = vec3(-0.01, -0.07, 0.115);
const SIP_S: f32 = 8.0;

/// How far the cup is on its way from the saucer to the mouth.
fn sips(time: f32) -> f32 {
    let t = time % SIP_S;
    smoothstep(4.5, 5.4, t) * (1.0 - smoothstep(6.6, 7.5, t))
}

fn placed_cup(saucer: Vec3, time: f32) -> Affine3A {
    Affine3A::from_translation((saucer - SAUCER) * (1. - sips(time))) * cup_at(time)
}

fn cup_at(time: f32) -> Affine3A {
    let t = time % SIP_S;
    let up = sips(time);
    let tilt = 0.65 * smoothstep(5.2, 5.8, t) * (1.0 - smoothstep(6.3, 6.8, t));
    part(
        Vec3::ONE,
        Quat::from_rotation_x(-tilt),
        (SAUCER + Vec3::Y * 0.032).lerp(MOUTH, up),
    )
}

const fn cup_color(design: usize) -> [f32; 4] {
    [
        [0.22, 0.16, 0.42, 1.],
        [0.06, 0.5, 0.47, 1.],
        [0.83, 0.24, 0.4, 1.],
    ][design]
}

/// The cup without its saucer; `out`: how large it is.
fn teacup(body: &Body, cup: Affine3A, out: f32, design: usize, fill: f32) -> Vec<Prop> {
    let indigo = cup_color(design);
    let round = |whole: Affine3A, size: Vec3, y: f32, color| {
        let at = part(size, Quat::IDENTITY, Vec3::Y * y);
        body.prop(PropShape::Cylinder, whole * at, color)
    };
    let handle = (0..=16u8).map(|i| {
        let (sin, cos) = (PI * f32::from(i) / 16.).sin_cos();
        cup.transform_point3(vec3(-0.026 - 0.019 * sin, 0.017 * cos, 0.))
    });
    let mut props = vec![
        round(cup, vec3(0.045, 0.008, 0.045), -0.023, BRASS),
        body.prop(
            PropShape::Sphere,
            cup * part(vec3(0.063, 0.048, 0.063), Quat::IDENTITY, Vec3::Y * -0.002),
            indigo,
        ),
        round(cup, vec3(0.063, 0.025, 0.063), 0.011, indigo),
        round(cup, vec3(0.066, 0.005, 0.066), 0.024, BRASS),
        round(cup, vec3(0.060, 0.002, 0.060), 0.026, CUP),
        round(
            cup,
            vec3(0.052, 0.001, 0.052),
            0.027,
            [
                lerp(0.27, TEA[0], fill),
                lerp(0.21, TEA[1], fill),
                lerp(0.26, TEA[2], fill),
                1.,
            ],
        ),
        body.tube(handle, 0.0045 * out, BRASS),
    ];
    for angle in [0., PI * 0.5] {
        props.push(body.prop(
            PropShape::Sphere,
            cup * part(
                vec3(0.009, 0.032, 0.005),
                Quat::from_rotation_z(angle),
                vec3(0., 0.002, 0.031),
            ),
            BRASS,
        ));
    }
    if design != 0 {
        for side in [-1., 1.] {
            props.push(body.prop(
                PropShape::Sphere,
                cup * part(
                    vec3(0.008, 0.008, 0.008),
                    Quat::IDENTITY,
                    vec3(side * 0.019, 0.01, 0.025),
                ),
                CUP,
            ));
        }
    }
    props
}

/// A cup in the hand: `whole` is its place in the world, one unit = `height`.
pub(crate) fn cup_in_hand(whole: Affine3A, height: f32, out: f32, fill: f32) -> Vec<Prop> {
    let body = Body {
        frame: whole,
        height,
    };
    teacup(&body, Affine3A::from_scale(Vec3::splat(out)), out, 0, fill)
}

fn tea(body: &Body, time: f32, out: f32, design: usize, saucer_at: Vec3, fill: f32) -> Vec<Prop> {
    let grown = Affine3A::from_scale(Vec3::splat(out));
    let cup = placed_cup(saucer_at, time) * grown;
    let round = |whole: Affine3A, size: Vec3, y: f32, color| {
        let at = part(size, Quat::IDENTITY, Vec3::Y * y);
        body.prop(PropShape::Cylinder, whole * at, color)
    };
    let saucer = part(Vec3::ONE, Quat::IDENTITY, saucer_at) * grown;
    let mut props = vec![
        round(saucer, vec3(0.105, 0.006, 0.105), 0., cup_color(design)),
        round(saucer, vec3(0.106, 0.003, 0.106), 0.003, BRASS),
        round(saucer, vec3(0.095, 0.003, 0.095), 0.004, CUP),
    ];
    props.extend(teacup(body, cup, out, design, fill));
    // Steam rises from the moving cup and dissipates before it reaches the face.
    let origin = cup.transform_point3(Vec3::Y * 0.028);
    for i in 0..2u8 {
        let phase = time * 2.5 + PI * f32::from(i);
        let alpha = fill * (1. - sips(time)) * out * (0.29 + 0.09 * phase.cos());
        if alpha > 0.01 {
            let trail = (0..=12u8).map(|n| {
                let t = f32::from(n) / 12.;
                origin
                    + vec3(
                        0.019 * (f32::from(i) - 0.5) + 0.006 * (phase - 7. * t).sin(),
                        0.067 * t,
                        0.,
                    ) * out
            });
            props.push(body.tube(trail, 0.0028 * out, [1., 0.97, 0.92, alpha]));
        }
    }
    props
}

// --- Laptop -------------------------------------------------------------------

const LAPTOP: Vec3 = vec3(0.0, -0.315, 0.235);
/// Stops typing for a moment this often (s).
const THINKS_S: f32 = 8.6;
/// How fast the hands tap (rad/s).
const TAPS: f32 = 11.0;
mod badge;
const CASE: [f32; 4] = [0.20, 0.21, 0.31, 1.0];
const RIM: [f32; 4] = [0.68, 0.71, 0.82, 1.];
const KEYS: [f32; 4] = [0.22, 0.23, 0.28, 1.0];
const SCREEN: [f32; 4] = [0.62, 0.84, 1.0, 1.0];
const TEXT: [f32; 4] = [0.2, 0.33, 0.55, 1.0];

/// Its keyboard lies in the xz plane, the reader is on the side of -z.
fn laptop_at() -> Affine3A {
    part(Vec3::ONE, Quat::from_rotation_x(-0.12), LAPTOP)
}

fn laptop(body: &Body, time: f32, out: f32, badge: badge::Badge) -> Vec<Prop> {
    let whole = laptop_at() * Affine3A::from_scale(Vec3::splat(out));
    let cube = |of: Affine3A, size: Vec3, at: Vec3, color| {
        body.prop(PropShape::Cube, of * part(size, Quat::IDENTITY, at), color)
    };
    let base = |size, at, color| cube(whole, size, at, color);
    // The lid opens around the far edge.
    let lid = whole
        * part(
            Vec3::ONE,
            Quat::from_rotation_x(0.38),
            vec3(0.0, 0.004, 0.066),
        );
    let mut props = vec![
        base(vec3(0.224, 0.009, 0.142), Vec3::ZERO, RIM),
        base(vec3(0.172, 0.003, 0.066), vec3(0.0, 0.004, 0.018), KEYS),
        base(vec3(0.05, 0.002, 0.03), vec3(0.0, 0.0045, -0.042), KEYS),
        cube(lid, vec3(0.224, 0.142, 0.006), vec3(0.0, 0.071, 0.0), RIM),
        cube(
            lid,
            vec3(0.21, 0.126, 0.002),
            vec3(0.0, 0.071, -0.0035),
            SCREEN,
        ),
    ];
    props.push(cube(
        lid,
        vec3(0.216, 0.134, 0.003),
        vec3(0., 0.071, 0.004),
        CASE,
    ));
    props.push(base(vec3(0.216, 0.004, 0.136), vec3(0., -0.006, 0.), KEYS));
    for side in [-1., 1.] {
        props.push(body.prop(
            PropShape::Cylinder,
            whole
                * part(
                    vec3(0.014, 0.044, 0.014),
                    Quat::from_rotation_z(PI * 0.5),
                    vec3(side * 0.076, 0.003, 0.067),
                ),
            KEYS,
        ));
        for n in 0..3u8 {
            props.push(base(
                vec3(0.002, 0.003, 0.012),
                vec3(side * 0.112, 0., 0.044 - f32::from(n) * 0.018),
                KEYS,
            ));
        }
    }
    for col in 0..11u8 {
        props.push(base(
            vec3(0.0025, 0.002, 0.066),
            vec3(f32::from(col) * 0.014 - 0.07, 0.005, 0.018),
            RIM,
        ));
    }
    for row in 0..4u8 {
        props.push(base(
            vec3(0.172, 0.002, 0.0025),
            vec3(0., 0.005, -0.002 + f32::from(row) * 0.013),
            RIM,
        ));
    }
    props.push(cube(
        lid,
        vec3(0.016, 0.004, 0.001),
        vec3(0.086, 0.014, 0.006),
        [0.36, 1., 0.85, 1.],
    ));
    badge::attach(body, lid, badge, &mut props);
    // Lines of text grow while it types.
    let written = (time * 0.55) % 5.0;
    for line in 0..5_u8 {
        let done = (written - f32::from(line)).clamp(0.0, 1.0);
        if done > 0.02 {
            let long = 0.13 * done * (0.65 + 0.35 * f32::from(line * 3 % 5) / 4.0);
            let at = vec3(0.075 - long * 0.5, 0.106 - 0.019 * f32::from(line), -0.005);
            props.push(cube(lid, vec3(long, 0.007, 0.001), at, TEXT));
        }
    }
    props
}

// --- Popcorn ------------------------------------------------------------------

const BUCKET: Vec3 = vec3(0.045, -0.3, 0.185);
const BUCKET_WIDE: f32 = 0.088;
const BUCKET_HIGH: f32 = 0.1;
/// Reaches into the bucket this often (s).
const SNACK_S: f32 = 5.5;
/// The hand is back by then.
const EATEN_S: f32 = 3.5;
/// From the wrist to what bent fingers hold: along the hand, and off its palm.
const PINCH: Vec2 = Vec2::new(0.068, 0.022);
/// Straight ahead, about as far away as [`LookTarget::Screen`] is taken to be:
/// farther out it would look aside wherever it is not in the middle.
const AHEAD: Vec3 = vec3(0.0, 0.0, 0.35);
const LIPS: Vec3 = vec3(0.0, -0.066, 0.064);
/// Something exciting happens this often, and holds it this long (s).
const THRILL_S: f32 = 43.0;
const THRILLED_S: f32 = 7.0;
const PAPER_RED: [f32; 4] = [0.85, 0.16, 0.18, 1.0];
const POPCORN: [f32; 4] = [1.0, 0.93, 0.72, 1.0];

/// How spellbound it is: it leans forward and forgets to eat.
fn thrill(time: f32) -> f32 {
    let t = time % THRILL_S - (THRILL_S - THRILLED_S);
    smoothstep(0.0, 0.7, t) * (1.0 - smoothstep(THRILLED_S - 0.9, THRILLED_S, t))
}

/// So long ago it reached for more; it does not begin what it could not eat
/// before the next exciting moment.
fn snacks(time: f32) -> Option<f32> {
    let now = time % THRILL_S;
    let t = now % SNACK_S;
    (pads(time) <= 0.0 && now - t + EATEN_S <= THRILL_S - THRILLED_S).then_some(t)
}

/// How far the hand is on its way from the bucket to the mouth.
fn bites(time: f32) -> f32 {
    let Some(t) = snacks(time) else { return 0.0 };
    smoothstep(1.6, 2.4, t) * (1.0 - smoothstep(2.8, EATEN_S, t))
}

/// What the bent fingers of a hand hold.
fn between_fingers((wrist, grip): (Vec3, Grip)) -> Vec3 {
    wrist + grip.fingers.normalize() * PINCH.x + grip.palm.normalize() * PINCH.y
}

/// The left hand lies around the bucket from outside.
fn around_bucket() -> (Vec3, Grip) {
    let grip = Grip {
        fingers: vec3(-0.15, 0.0, 1.0),
        palm: Vec3::NEG_X,
        weight: 1.0,
        curl: 0.3,
    };
    (
        BUCKET + vec3(BUCKET_WIDE * 0.5 + 0.018, -0.01, -0.045),
        grip,
    )
}

/// The right hand reaches into the bucket from above and brings what it has
/// between its fingers to the mouth.
fn snack_hand(time: f32) -> (Vec3, Grip) {
    // Rummages a little before it takes some.
    let t = snacks(time).unwrap_or_default();
    let digs = smoothstep(0.4, 0.7, t) * (1.0 - smoothstep(1.4, 1.6, t));
    let takes = smoothstep(1.1, 1.5, t) * (1.0 - smoothstep(2.8, EATEN_S, t));
    let hand = |holds: Vec3, fingers: Vec3, palm: Vec3| {
        let grip = Grip {
            fingers: fingers.normalize(),
            palm: palm.normalize(),
            weight: 1.0,
            curl: lerp(0.35, 0.5, takes),
        };
        (holds - between_fingers((Vec3::ZERO, grip)), grip)
    };
    let heap = BUCKET + vec3(-0.012, BUCKET_HIGH * 0.5 + 0.03, 0.0);
    let dug = heap + vec3(0.01 * (t * 9.0).sin(), -0.02, 0.0) * digs;
    let above = hand(dug, vec3(0.75, -0.6, 0.25), vec3(-0.6, -0.75, 0.0));
    let at_mouth = hand(LIPS, vec3(0.35, 0.65, -0.65), vec3(0.0, -0.7, -0.7));
    blend(above, at_mouth, bites(time))
}

fn popcorn(body: &Body, time: f32, out: f32) -> Vec<Prop> {
    const STRIPES: u8 = 8;
    let whole = part(Vec3::ONE, Quat::IDENTITY, BUCKET) * Affine3A::from_scale(Vec3::splat(out));
    let round = |size: Vec3, at: Vec3, color| {
        let shape = PropShape::Cylinder;
        body.prop(shape, whole * part(size, Quat::IDENTITY, at), color)
    };
    let corn = |at: Vec3, size: f32| {
        let at = part(Vec3::splat(size), Quat::IDENTITY, at);
        body.prop(PropShape::Sphere, at, POPCORN)
    };
    let mut props = vec![round(
        vec3(BUCKET_WIDE, BUCKET_HIGH, BUCKET_WIDE),
        Vec3::ZERO,
        PAPER,
    )];
    for stripe in 0..STRIPES {
        let (sin, cos) = (PI * 2.0 * f32::from(stripe) / f32::from(STRIPES)).sin_cos();
        let at = vec3(sin, 0.0, cos) * BUCKET_WIDE * 0.42;
        props.push(round(vec3(0.018, BUCKET_HIGH * 1.01, 0.018), at, PAPER_RED));
    }
    for y in [-0.048, 0.049] {
        props.push(round(vec3(0.098, 0.006, 0.098), Vec3::Y * y, BRASS));
    }
    for angle in [0., PI / 3., -PI / 3.] {
        props.push(body.prop(
            PropShape::Cube,
            whole
                * part(
                    vec3(0.009, 0.042, 0.005),
                    Quat::from_rotation_z(angle),
                    Vec3::Z * 0.046,
                ),
            BRASS,
        ));
    }
    // A fresh helping after the controller is put away.
    let eaten = ((time % (EATS_S + PLAYS_S)) / EATS_S).min(1.);
    props.push(round(
        vec3(0.085, 0.003, 0.085),
        Vec3::Y * 0.051,
        [0.36, 0.14, 0.07, 1.],
    ));
    // A heap: one in the middle, two rings around it.
    for piece in 0..14_u8 {
        let (ring, turn) = match piece {
            0 => (0.0, 0.0),
            1..=5 => (0.5, f32::from(piece) / 5.0),
            _ => (0.95, f32::from(piece) / 8.0),
        };
        let (sin, cos) = (PI * 2.0 * turn).sin_cos();
        let wide = BUCKET_WIDE * 0.42 * ring;
        let uneven = 0.004 * f32::from(piece * 5 % 3);
        let high = BUCKET_HIGH * 0.5 + 0.022 * (1.0 - ring) + uneven;
        let at = whole.transform_point3(vec3(sin * wide, high, cos * wide));
        if eaten < 0.6 + f32::from(piece) * 0.03 {
            let center = at - Vec3::Y * 0.025 * eaten * out;
            props.push(corn(center, 0.023 * out));
            props.push(corn(center + vec3(0.008, 0.008, 0.) * out, 0.015 * out));
        }
    }
    // In its fingers until it is in the mouth.
    if snacks(time).is_some_and(|t| (1.5..2.7).contains(&t)) {
        props.push(corn(between_fingers(snack_hand(time)), 0.022 * out));
    }
    props
}

// --- Gamepad ------------------------------------------------------------------

/// So long it eats popcorn before it plays along, and so long it does (s).
/// Both end when nothing is exciting.
const EATS_S: f32 = 3.0 * THRILL_S;
const PLAYS_S: f32 = 2.0 * THRILL_S;
/// Puts one away and takes the other (s).
const SWAP_S: f32 = 1.0;
const PAD: Vec3 = vec3(0.0, -0.245, 0.205);
/// Larger than real, else the hands hide it.
const PAD_SIZE: f32 = 1.35;
const PAD_CASE: [f32; 4] = [0.93, 0.93, 0.96, 1.0];
const PAD_DARK: [f32; 4] = [0.16, 0.16, 0.2, 1.0];
const PAD_LIGHT: [f32; 4] = [0.25, 0.65, 1.0, 1.0];
const PAD_BUTTONS: [[f32; 4]; 4] = [
    [0.95, 0.75, 0.2, 1.0],
    [0.9, 0.25, 0.25, 1.0],
    [0.3, 0.75, 0.35, 1.0],
    [0.3, 0.5, 0.95, 1.0],
];

/// Whether it holds the gamepad (1) or the popcorn (0).
fn pads(time: f32) -> f32 {
    let t = time % (EATS_S + PLAYS_S) - EATS_S;
    smoothstep(0.0, SWAP_S, t) * (1.0 - smoothstep(PLAYS_S - SWAP_S, PLAYS_S, t))
}

/// The gamepad: its buttons on the side of +y, the player on that of -z. It
/// steers with all of its body, most of all when it is exciting.
fn pad_at(time: f32) -> Affine3A {
    let wild = 0.35 + 0.65 * thrill(time);
    let steer = ((time * 1.3).sin() + 0.6 * (time * 3.1).sin()) * 0.28 * wild;
    let turn = Quat::from_rotation_z(steer) * Quat::from_rotation_x(-0.45);
    let at = PAD + vec3(steer * -0.06, 0.03 * wild, 0.0);
    part(Vec3::splat(PAD_SIZE), turn, at)
}

/// The wrist beside its left (1) or right (-1) handle.
fn grip_at(time: f32, side: f32) -> Vec3 {
    let press = 0.003 * (time * 13.0 + side).sin().max(0.0);
    pad_at(time).transform_point3(vec3(0.082 * side, -0.025 - press, -0.055))
}

/// The palm lies on the handle on this side from outside, the fingers go round
/// it from below and the thumb over it.
fn pad_hand(time: f32, side: f32) -> (Vec3, Grip) {
    let pad = pad_at(time);
    let grip = Grip {
        fingers: pad
            .transform_vector3(vec3(-0.2 * side, 0.12, 1.0))
            .normalize(),
        palm: pad.transform_vector3(vec3(-side, 0.1, 0.0)).normalize(),
        weight: 1.0,
        curl: 0.65,
    };
    (grip_at(time, side), grip)
}

fn gamepad(body: &Body, time: f32, out: f32, design: usize) -> Vec<Prop> {
    let shell = [PAD_CASE, [0.32, 0.15, 0.59, 1.], [0.03, 0.42, 0.49, 1.]][design];
    let whole = pad_at(time) * Affine3A::from_scale(Vec3::splat(out));
    let solid = |shape: PropShape, size: Vec3, at: Vec3, color| {
        body.prop(shape, whole * part(size, Quat::IDENTITY, at), color)
    };
    let mut props = vec![
        solid(PropShape::Cube, vec3(0.1, 0.022, 0.05), Vec3::ZERO, shell),
        // The light on the side of the screen.
        solid(
            PropShape::Cube,
            vec3(0.036, 0.006, 0.003),
            vec3(0.0, 0.003, 0.026),
            PAD_LIGHT,
        ),
    ];
    for side in [-1.0, 1.0] {
        let round = vec3(0.05 * side, 0.0, 0.0);
        props.push(solid(
            PropShape::Sphere,
            vec3(0.052, 0.028, 0.056),
            round,
            shell,
        ));
        let handle = [
            vec3(0.052, 0.0, -0.01),
            vec3(0.062, -0.008, -0.036),
            vec3(0.066, -0.018, -0.058),
        ]
        .map(|p| whole.transform_point3(p * vec3(side, 1.0, 1.0)));
        props.push(body.tube(handle, 0.0125 * PAD_SIZE * out, PAD_DARK));
        props.push(solid(
            PropShape::Sphere,
            vec3(0.04, 0.032, 0.056),
            vec3(side * 0.062, -0.009, -0.033),
            shell,
        ));
        let trigger = vec3(0.045 * side, 0.004, 0.026);
        props.push(solid(
            PropShape::Cube,
            vec3(0.03, 0.012, 0.01),
            trigger,
            PAD_DARK,
        ));
        // The sticks follow what it steers.
        let tilt = vec3((time * 2.1 + side).sin(), 0.0, (time * 2.9).cos()) * 0.003;
        let stick = vec3(0.02 * side, 0.015, -0.012);
        props.push(solid(
            PropShape::Cylinder,
            vec3(0.006, 0.01, 0.006),
            stick,
            PAD_DARK,
        ));
        let cap = stick + Vec3::Y * 0.006 + tilt;
        props.push(solid(
            PropShape::Cylinder,
            vec3(0.015, 0.004, 0.015),
            cap,
            PAD_DARK,
        ));
    }
    for i in -3i8..=3 {
        let phase = time * 3. + f32::from(i) * 0.6;
        let rgb = [0., 2.1, 4.2].map(|shift| 0.59 + 0.4 * (phase + shift).sin());
        props.push(solid(
            PropShape::Cube,
            vec3(0.008, 0.006, 0.004),
            vec3(f32::from(i) * 0.008, -0.004, 0.027),
            [rgb[0], rgb[1], rgb[2], 1.],
        ));
    }
    let buttons = [Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z, Vec3::X];
    for (way, color) in buttons.into_iter().zip(PAD_BUTTONS) {
        let at = vec3(-0.05, 0.0145, 0.006) + way * 0.0105;
        props.push(solid(
            PropShape::Sphere,
            vec3(0.009, 0.006, 0.009),
            at,
            color,
        ));
    }
    for size in [vec3(0.026, 0.004, 0.008), vec3(0.008, 0.004, 0.026)] {
        props.push(solid(
            PropShape::Cube,
            size,
            vec3(0.05, 0.0145, 0.006),
            PAD_DARK,
        ));
    }
    props
}

// --- Armchair -------------------------------------------------------------------

/// The seat follows the rig's seated height. Its legs stay on the ground
/// throughout the transition, even for figures with very short legs.
fn armchair(place: Vec3, share: f32, c: &Controller) -> Vec<Prop> {
    let rig = c.rig();
    let h = rig.height();
    let top = (rig.seat_height() / h + FEET_HANG) * 0.84;
    let (_, turn, _) = rig.pose().root.to_scale_rotation_translation();
    let frame = part(Vec3::splat(h * share), turn, place - Vec3::Z * h * 0.04);
    let walnut = [0.32, 0.15, 0.14, 1.];
    let piping = [0.92, 0.67, 0.47, 1.];
    let velvet = [0.54, 0.37, 0.72, 1.];
    let mut props = Vec::with_capacity(48);
    let mut add = |shape, size, rotation, pos, color| {
        props.push(Prop {
            shape,
            transform: frame * part(size, rotation, pos),
            color,
        })
    };
    let flat = Quat::IDENTITY;
    let leg = (top - 0.148).max(0.01);
    for side in [-1., 1.] {
        for end in [-1., 1.] {
            let foot = vec3(side * 0.136, 0., end * 0.105);
            add(
                PropShape::Cylinder,
                vec3(0.042, leg, 0.042),
                flat,
                foot + Vec3::Y * (leg * 0.5),
                walnut,
            );
            for y in [0.012, leg - 0.024] {
                add(
                    PropShape::Cylinder,
                    vec3(0.047, 0.016, 0.047),
                    flat,
                    foot + Vec3::Y * y,
                    BRASS,
                );
            }
        }
    }
    // The brass overlaps both, so it stands out a little: faces in one plane flicker.
    for (y, height, width, deep, tint) in [
        (-0.151, 0.035, 0.358, 0.277, walnut),
        (-0.133, 0.007, 0.36, 0.281, BRASS),
        (-0.074, 0.112, 0.35, 0.277, CUSHION),
    ] {
        add(
            PropShape::Cube,
            vec3(width, height, deep),
            flat,
            vec3(0., top + y, 0.),
            tint,
        );
    }
    add(
        PropShape::Sphere,
        vec3(0.37, 0.087, 0.326),
        flat,
        vec3(0., top - 0.004, 0.),
        velvet,
    );
    for i in -3i8..=3 {
        add(
            PropShape::Sphere,
            Vec3::splat(0.011),
            flat,
            vec3(f32::from(i) * 0.044, top - 0.1, 0.139),
            BRASS,
        );
    }
    // Fan-shaped back with a double roll on either side.
    let tilt = Quat::from_rotation_x(-0.13);
    add(
        PropShape::Sphere,
        vec3(0.425, 0.49, 0.106),
        tilt,
        vec3(0., top + 0.128, -0.13),
        CUSHION,
    );
    for i in -2i8..=2 {
        let x = f32::from(i);
        add(
            PropShape::Sphere,
            vec3(0.113, 0.39 - 0.032 * x.abs(), 0.101),
            tilt * Quat::from_rotation_z(-0.09 * x),
            vec3(x * 0.071, top + 0.158, -0.106),
            velvet,
        );
    }
    let forward = Quat::from_rotation_x(PI * 0.5);
    for s in [-1., 1.] {
        let x = s * 0.165;
        add(
            PropShape::Sphere,
            vec3(0.06, 0.302, 0.104),
            tilt,
            vec3(x, top + 0.133, -0.095),
            CUSHION,
        );
        add(
            PropShape::Cube,
            vec3(0.054, 0.15, 0.241),
            flat,
            vec3(x, top + 0.003, 0.003),
            CUSHION,
        );
        let roll = vec3(x, top + 0.085, 0.);
        add(
            PropShape::Cylinder,
            vec3(0.084, 0.28, 0.084),
            forward,
            roll,
            velvet,
        );
        for (z, d, tint) in [
            (0.14, 0.085, piping),
            (0.146, 0.073, CUSHION),
            (0.152, 0.026, BRASS),
        ] {
            add(
                PropShape::Cylinder,
                vec3(d, 0.008, d),
                forward,
                roll + Vec3::Z * z,
                tint,
            );
        }
        for y in [-0.048, -0.012, 0.024] {
            add(
                PropShape::Sphere,
                Vec3::splat(0.011),
                flat,
                vec3(x, top + y, 0.125),
                BRASS,
            );
        }
    }
    props
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller_and_rig, run};

    fn play(p: &mut Pastime, c: &mut Controller, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            run(c, DT);
            p.update(DT, false, c);
        }
    }

    #[test]
    fn sits_down_with_its_things_and_puts_them_away() {
        for activity in [
            Activity::Read,
            Activity::Tea,
            Activity::Fish,
            Activity::Work,
            Activity::Watch,
        ] {
            let (mut c, seen) = controller_and_rig();
            let mut p = Pastime::default();
            p.start(activity, None, &mut c);
            play(&mut p, &mut c, 30.0);
            assert_eq!(seen.borrow().state, BodyState::Sit, "{activity:?}");
            assert!((seen.borrow().hands.2 - 1.0).abs() < 1e-3);
            assert!(
                p.props().len() > armchair(Vec3::ZERO, 1., &c).len(),
                "more than the armchair"
            );
            for prop in p.props() {
                assert!(prop.transform.is_finite());
            }
            p.stop(&mut c);
            assert_eq!(p.doing(), None);
            play(&mut p, &mut c, 1.0);
            assert_eq!(seen.borrow().state, BodyState::Idle);
            assert!(seen.borrow().hands.2.abs() < 1e-3);
            assert!(p.props().is_empty());
        }
    }

    #[test]
    fn gets_up_before_it_takes_another_kind_of_seat() {
        let steps = [Activity::Television, Activity::Read, Activity::Cards];
        let (mut c, seen) = controller_and_rig();
        let mut p = Pastime::default();
        for activity in steps {
            match activity {
                Activity::Television => p.watch_television(None, None, &mut c),
                Activity::Cards => p.play_cards(None, &mut c),
                _ => p.start(activity, None, &mut c),
            }
            let mut before = c.rig().position().y;
            let mut lowest = f32::MAX;
            for _ in 0..(8.0 / DT) as usize {
                play(&mut p, &mut c, DT * 1.5);
                let now = c.rig().position().y;
                let step = (now - before).abs() / c.rig().height();
                // Climbing onto the sofa takes 0.02, changing seats at once 0.09.
                assert!(step < 0.04, "{activity:?}: jumps by {step}");
                before = now;
                lowest = lowest.min(p.chair);
            }
            assert!(lowest < 0.2, "{activity:?}: the old seat goes first");
            assert_eq!(p.chair, 1.0, "{activity:?}");
            assert_ne!(seen.borrow().state, BodyState::Idle, "{activity:?}");
        }
    }

    #[test]
    fn turns_to_the_game() {
        for side in [-1.0, 1.0] {
            let (mut c, seen) = controller_and_rig();
            let mut p = Pastime::default();
            let game = c.anchor + Vec2::new(side * 2000.0, -500.0);
            p.start(Activity::Watch, Some(game), &mut c);
            play(&mut p, &mut c, 1.0);
            assert!(seen.borrow().facing * side > 0.4);
        }
        assert!(thrill(THRILL_S - 3.0) > 0.9 && bites(THRILL_S - 3.0) <= 0.0);
        assert!(bites(2.6) > 0.9);
        // Eats first, then plays along, then eats again.
        assert!(pads(1.0) <= 0.0 && pads(EATS_S + 20.0) >= 1.0);
        assert!(bites(EATS_S + 2.6) <= 0.0);
        assert!(pads(EATS_S + PLAYS_S + 1.0) <= 0.0);
    }

    #[test]
    fn goes_on_after_it_was_carried() {
        let (mut c, seen) = controller_and_rig();
        let mut p = Pastime::default();
        p.start(Activity::Read, None, &mut c);
        play(&mut p, &mut c, 2.0);
        c.pick_up(c.anchor);
        play(&mut p, &mut c, 1.0);
        assert_eq!(seen.borrow().state, BodyState::Held);
        assert!(p.props().is_empty(), "the book is put away");
        c.let_go();
        play(&mut p, &mut c, 6.0);
        assert_eq!(seen.borrow().state, BodyState::Sit);
        assert!(p.props().len() > armchair(Vec3::ZERO, 1., &c).len());
    }

    #[test]
    fn sets_no_table_on_a_window() {
        let (mut c, _) = controller_and_rig();
        let mut p = Pastime::default();
        c.sit_on(
            nudgeling_protocol::WindowId(7),
            c.anchor - Vec2::Y * 300.0,
            false,
        );
        run(&mut c, 12.0);
        assert!(c.is_at_rest());
        p.start(Activity::Read, None, &mut c);
        play(&mut p, &mut c, 2.0);
        assert!(!p.props().is_empty(), "a book is fine");
        p.start(Activity::Tea, None, &mut c);
        play(&mut p, &mut c, 3.0);
        assert!(c.is_at_rest() && p.props().is_empty());
        // Down on the floor it goes on.
        c.leave_seat();
        play(&mut p, &mut c, 8.0);
        assert!(p.props().len() > armchair(Vec3::ZERO, 1., &c).len());
    }

    #[test]
    fn each_friend_draws_its_half_of_the_table() {
        for is_guest in [false, true] {
            for side in [-1.0, 1.0] {
                let (mut c, _) = controller_and_rig();
                let mut p = Pastime {
                    is_guest,
                    ..Pastime::default()
                };
                let h = c.height_px();
                let middle = c.anchor + vec2(side * h * 0.25, -h * 0.45);
                p.start(Activity::Tea, Some(middle), &mut c);
                play(&mut p, &mut c, 2.0);
                let middle = c.space.screen_to_world(middle, 0.0).x;
                let boards = |p: &Pastime| {
                    let all = p
                        .props()
                        .iter()
                        .filter(|p| matches!(p.shape, PropShape::Cube));
                    // Wide and flat.
                    all.filter(|p| {
                        let size = p.transform.matrix3.col(0).length();
                        size > 5.0 * p.transform.matrix3.col(1).length()
                    })
                    .map(|p| (p.transform.translation.x - middle) * side)
                    .collect::<Vec<_>>()
                };
                let table = boards(&p);
                assert!(table.len() >= 4, "{table:?}");
                assert!(table.iter().all(|x| *x < 0.0), "on its side: {table:?}");
                c.play(nudgeling_figure::Gesture::Wave);
                play(&mut p, &mut c, 0.8);
                assert_eq!(boards(&p).len(), table.len(), "stays during a gesture");
            }
        }
    }

    #[test]
    fn free_hands_for_a_gesture() {
        let (mut c, seen) = controller_and_rig();
        let mut p = Pastime::default();
        p.start(Activity::Tea, None, &mut c);
        play(&mut p, &mut c, 2.0);
        c.play(nudgeling_figure::Gesture::Wave);
        play(&mut p, &mut c, 0.6);
        assert!(seen.borrow().hands.2.abs() < 1e-3);
        play(&mut p, &mut c, 8.0);
        assert!(seen.borrow().hands.2 > 0.9);
    }

    #[test]
    fn its_things_make_few_sounds() {
        let count = |activity, seconds: f32| {
            let (mut c, _) = controller_and_rig();
            let mut p = Pastime::default();
            p.start(activity, None, &mut c);
            let mut all = Vec::new();
            for _ in 0..(seconds / DT) as usize {
                p.update(DT, false, &mut c);
                all.extend(p.sound(DT));
            }
            let first = all.first().copied();
            assert!(all.iter().all(|s| Some(*s) == first));
            (all.len(), first)
        };
        assert_eq!(count(Activity::Read, 20.0), (2, Some(FoleySound::Page)));
        assert_eq!(count(Activity::Tea, 17.0), (4, Some(FoleySound::Cup)));
        assert_eq!(count(Activity::Fish, 21.0), (1, Some(FoleySound::Splash)));
        let (keys, sound) = count(Activity::Work, 10.0);
        assert_eq!(sound, Some(FoleySound::Key));
        assert!((10..=25).contains(&keys), "{keys}");
        assert_eq!(count(Activity::Watch, 20.0), (0, None));
    }

    #[test]
    fn variants_keep_their_design_and_the_popcorn_runs_low() {
        let (mut c, _) = controller_and_rig();
        let mut p = Pastime {
            rng: crate::geom::Rng::new(53),
            ..Pastime::default()
        };
        for activity in [Activity::Read, Activity::Tea, Activity::Watch] {
            let mut seen = [false; 3];
            for _ in 0..30 {
                p.start(activity, None, &mut c);
                let pick = p.design;
                seen[pick] = true;
                p.start(activity, None, &mut c);
                assert_eq!(pick, p.design);
                p.stop(&mut c);
            }
            assert!(seen.into_iter().all(|b| b));
        }
        let body = Body::of(&c);
        assert!(popcorn(&body, 0., 1.).len() > popcorn(&body, EATS_S - 1., 1.).len());
    }

    #[test]
    fn one_laptop_per_session() {
        let (mut c, _) = controller_and_rig();
        let mut p = Pastime {
            rng: crate::geom::Rng::new(42),
            ..Pastime::default()
        };
        let mut seen = Vec::new();
        for _ in 0..24 {
            p.start(Activity::Work, None, &mut c);
            let picked = p.laptop_badge;
            play(&mut p, &mut c, 0.6);
            p.start(Activity::Work, None, &mut c);
            assert_eq!(picked, p.laptop_badge);
            seen.push(picked);
            p.stop(&mut c);
        }
        assert!(badge::ALL.iter().all(|b| seen.contains(b)));
    }

    #[test]
    fn badges_fit_the_lid_even_while_opening() {
        let body = Body {
            frame: Affine3A::IDENTITY,
            height: 1.,
        };
        for badge in badge::ALL {
            for scale in [0.2, 1.] {
                let mut props = Vec::new();
                let lid = Affine3A::from_scale(Vec3::splat(scale));
                badge::attach(&body, lid, badge, &mut props);
                assert!(!props.is_empty());
                let inside = |p: Vec3| {
                    let p = p / scale;
                    p.x.abs() < 0.108 && (0.004..0.138).contains(&p.y) && p.z > 0.005
                };
                for prop in props {
                    if let PropShape::Tube { points, radius } = prop.shape {
                        assert!(radius > 0. && points.into_iter().all(inside));
                    } else {
                        for sign in [-1., 1.] {
                            assert!(inside(
                                prop.transform.transform_point3(Vec3::splat(sign * 0.5))
                            ));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_hands_hold_the_popcorn_and_the_gamepad() {
        let mut last = snack_hand(0.0).0;
        for step in 0..=30_000u16 {
            let time = f32::from(step) * 0.01;
            let hand = snack_hand(time);
            assert!(hand.0.distance(last) < 0.012, "jumps at {time}");
            last = hand.0;
            assert!(hand.1.curl > 0.3 && hand.1.fingers.length() > 0.3);
        }
        // The fingers meet the mouth and the popcorn, not the wrist.
        let bite = snack_hand(2.6);
        assert!(between_fingers(bite).distance(LIPS) < 1e-3);
        assert!(bite.0.y < LIPS.y - 0.02 && bite.0.z > LIPS.z + 0.03);
        let dug = between_fingers(snack_hand(1.0)) - BUCKET;
        assert!(dug.with_y(0.0).length() < BUCKET_WIDE * 0.5 && dug.y < 0.07);
        for time in [1.0, 2.6, EATS_S + 20.0] {
            for grip in pose(Activity::Watch, time).grips {
                assert!(grip.is_some_and(|g| g.weight > 0.99 && g.curl > 0.2));
            }
        }
    }

    #[test]
    fn the_hands_hold_the_cup_the_rod_and_the_keys() {
        let mut last = pose(Activity::Tea, 0.0).right;
        for step in 0..=1600u16 {
            let time = f32::from(step) * 0.01;
            let now = pose(Activity::Tea, time);
            assert!(now.right.distance(last) < 0.012, "jumps at {time}");
            last = now.right;
            // What the fist closes around is the handle, wherever the cup is.
            let [Some(grip), Some(_)] = now.grips else {
                panic!("an open hand at {time}");
            };
            let held = now.right + grip.fingers * PALM.x + grip.palm * PALM.y;
            let handle = cup_at(time).transform_point3(vec3(-0.043, 0.0, 0.0));
            assert!(held.distance(handle) < 1e-3 && grip.curl > 0.9);
            // And the hand is beside its face while it drinks.
            assert!(sips(time) < 0.9 || now.right.x < MOUTH.x - 0.05, "{time}");
        }
        for activity in [Activity::Tea, Activity::Work, Activity::Fish] {
            for grip in pose(activity, 3.0).grips {
                assert!(grip.is_some_and(|g| g.weight > 0.99 && g.curl > 0.1));
            }
        }
        // Next to each other on the handle, not in one place.
        let rod = pose(Activity::Fish, 3.0);
        assert!(rod.left.distance(rod.right) > 0.07);
    }

    #[test]
    fn the_hand_goes_round_the_book_to_turn_a_page() {
        let (under, _) = right_hand(1.0);
        assert_eq!(under, under_cover(-1.0).0);
        let into_book = book_at().inverse();
        let mut last = under;
        for step in 0..=900u16 {
            let time = f32::from(step) * 0.01;
            let (wrist, grip) = right_hand(time);
            assert!(wrist.distance(last) < 0.01, "jumps at {time}");
            last = wrist;
            // No part of the hand is ever in the right cover.
            let cover = Affine3A::from_rotation_y(-BEND).inverse() * into_book;
            let fingers = grip.fingers.normalize();
            for part in 0..=10u8 {
                let p = wrist + fingers * HAND * f32::from(part) * 0.1;
                let p = cover.transform_point3(p);
                let is_beside = p.x < -0.098 || p.x > 0.0 || p.y.abs() > 0.072;
                assert!(is_beside || p.z > 0.006 || p.z < -0.015, "{time}: {p}");
            }
        }
        assert!(last.distance(under) < 1e-4);
        // The tips are at the edge of the page while it goes over.
        for time in [HAS_PAGE_S, 7.3, 7.6] {
            let (wrist, grip) = right_hand(time);
            let tips = into_book.transform_point3(wrist + grip.fingers.normalize() * HAND);
            let angle = page_angle(time);
            let edge = vec3(angle.cos() * 0.08, 0.068, -angle.sin() * 0.08);
            assert!(tips.distance(edge) < 0.03, "{time}: {tips} {edge}");
        }
        assert!(page_angle(7.0) > 2.0 && page_angle(8.5) < 1.0, "forwards");
    }

    #[test]
    fn the_cup_goes_to_the_mouth() {
        let cup = |t: f32| cup_at(t).translation.y;
        assert!(cup(6.0) > cup(1.0) + 0.15);
    }
}
