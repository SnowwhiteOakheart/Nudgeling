//! Something to eat or drink in the hand of the user, where the mouse pointer is.
//! What the figure likes, or anything when it is hungry, it comes for and takes
//! by itself; the rest has to be brought to it. Whether it wants it knows the
//! daemon, eating is up to [`crate::meal`].

use glam::{Affine3A, Quat, Vec2, Vec3, vec2};
use nudgeling_figure::pulled::Pull;
use nudgeling_figure::rig::Prop;
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::{ChaseState, Food, LookTarget, StageToDaemon};

use crate::controller::Controller;
use crate::geom::{Rect, smoothstep, to_point};
use crate::meal;
use crate::ui_model::HandOnFigure;

/// Width of a snack in body heights, how wide it is at least in the hand of the
/// user (pixels), and how much larger than it is it may be for that.
const WIDE: f32 = 0.062;
const WIDE_PX: f32 = 36.0;
const LARGEST: f32 = 2.0;
/// So far in front of the figure it is, in body heights.
const DEPTH: f32 = 0.2;
/// Seen a little from above.
const TILT: f32 = 0.3;
/// It comes and goes this fast (s).
const COMES_S: f32 = 0.15;
/// The hand of the user lies there unmoved for so long: they forgot it (s).
const FORGOTTEN_S: f32 = 60.0;
/// It goes to what it wants this fast (body heights per second), and looks
/// where that is this often (s).
const SPEED: f32 = 1.15;
const LOOKS_S: f32 = 0.2;
/// The shoulder is this far beside the feet and above them, an arm reaches so
/// far from there with the body leaning after it, and this much lower when it
/// bends its knees (body heights).
const SHOULDER: Vec2 = vec2(0.1, 0.8);
const ARM: f32 = 0.4;
const BENDS: f32 = 0.42;
/// What it goes for it would like to have so far beside its feet, give or take
/// so much.
const BESIDE: (f32, f32) = (0.13, 0.09);
/// It has to stay there for a moment before it reaches out (s).
const CALM_S: f32 = 0.35;
/// Meanwhile it turns away from the user only this far towards it.
const FACES: f32 = 0.3;
/// And so long on the figure before that says whether it wants it.
const OFFERED_S: f32 = 0.35;
/// The hand is there after (s), and goes on to the mouth within.
const REACHES_S: f32 = 0.5;
const LETS_GO_S: f32 = 0.45;
/// Pulled away so much further it gives up reaching.
const TEASED: f32 = 0.12;
/// Jumps for what is too high, and rests longer each time (s).
const RESTS_S: f32 = 6.0;
const RESTS_LONGER_S: f32 = 3.0;

/// What it can do right now.
#[derive(Debug, Clone, Copy)]
pub struct Can {
    /// It stands there with nothing else to do.
    pub walk: bool,
    pub reach: bool,
    /// Its mouth is empty.
    pub eat: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Waits,
    /// Its hand is on the way, for so long already (s).
    Reaches(f32),
}

#[derive(Debug, Clone, Copy)]
struct InHand {
    food: Food,
    phase: Phase,
    /// The figure wants it.
    is_wanted: bool,
    /// It was offered since it was brought here.
    is_offered: bool,
    age: f32,
    pointer: Vec2,
    /// The pointer did not move for so long (s).
    still: f32,
    /// It is where the figure could have it for so long (s).
    near: f32,
    look_in: f32,
    jump_in: f32,
    tries: u8,
    /// Says that it is too high (s).
    complains_in: Option<f32>,
}

/// The arm of the figure, on its way back to what the body does.
#[derive(Debug, Clone, Copy)]
struct Arm {
    limb: Joint,
    at: Vec3,
    weight: f32,
    crouch: f32,
}

#[derive(Debug, Default)]
pub struct Treat {
    held: Option<InHand>,
    /// Put away, where, for so long already (s).
    goes: Option<(Food, Vec2, f32)>,
    arm: Option<Arm>,
}

impl Treat {
    /// The user has something in the hand.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// Something moves.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.held.is_some() || self.goes.is_some() || self.arm.is_some()
    }

    /// The user takes this in the hand. `is_wanted`: the figure comes for it.
    pub fn hold(&mut self, food: Food, is_wanted: bool, c: &Controller) {
        self.held = Some(InHand {
            food,
            phase: Phase::Waits,
            is_wanted,
            is_offered: false,
            age: 0.0,
            pointer: c.pointer,
            still: 0.0,
            near: 0.0,
            look_in: 0.0,
            jump_in: 0.4,
            tries: 0,
            complains_in: None,
        });
        self.goes = None;
    }

    /// The figure would like to have this.
    pub fn is_wanted(&mut self, food: Food) {
        if let Some(held) = self.held.as_mut().filter(|held| held.food == food) {
            held.is_wanted = true;
        }
    }

    /// The figure takes it. `false`: the user does not hold that.
    pub fn is_taken(&mut self, food: Food) -> bool {
        let Some(held) = self.held.as_mut().filter(|held| held.food == food) else {
            return false;
        };
        held.is_wanted = true;
        held.near = CALM_S;
        true
    }

    /// The user clicks with it in the hand: on the figure they offer it once
    /// more, elsewhere they put it away.
    pub fn click(&mut self, is_left: bool, c: &mut Controller) {
        let Some(held) = &mut self.held else { return };
        if is_left && (is_brought(held.food, c) || reaches(held.food, c, 0.0)) {
            held.is_offered = false;
            held.near = held.near.max(OFFERED_S);
        } else {
            self.put_away(c);
        }
    }

    pub fn put_away(&mut self, c: &mut Controller) {
        let Some(held) = self.held.take() else { return };
        self.goes = Some((held.food, place(held.food, c), 0.0));
        if held.is_wanted {
            if c.is_walking() && c.is_free() {
                c.stop_moving();
            }
            c.set_look_target(LookTarget::Cursor);
        }
    }

    /// Where it takes clicks, desktop pixels; the window has to reach there.
    #[must_use]
    pub fn area(&self, c: &Controller) -> Option<Rect> {
        self.held?;
        let around = Vec2::splat(c.hand_scale_px() * 0.15 + 24.0);
        Some(Rect {
            min: c.pointer - around,
            max: c.pointer + around,
        })
    }

    /// The hand of the user, in place of the pointer.
    #[must_use]
    pub fn hand(&self, c: &Controller) -> Option<HandOnFigure> {
        self.held.map(|_| HandOnFigure {
            at: c.space.to_local(c.pointer),
            figure_height: c.hand_scale_px().max(1.0),
            angle: 78.0_f32.to_radians(),
            spread: 0.0,
            is_closed: true,
            is_pressed: false,
        })
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        if let Some(held) = self.held {
            let grown = smoothstep(0.0, COMES_S, held.age);
            return meal::uneaten(held.food, whole(place(held.food, c), grown, c), c);
        }
        let Some((food, at, time)) = self.goes else {
            return Vec::new();
        };
        let grown = 1.0 - smoothstep(0.0, COMES_S, time);
        meal::uneaten(food, whole(at, grown, c), c)
    }

    /// One frame. Returns what the figure has in its hand now and where that is:
    /// tell [`Self::is_given`] whether it eats it.
    pub fn update(
        &mut self,
        delta: f32,
        can: Can,
        c: &mut Controller,
        out: &mut Vec<StageToDaemon>,
    ) -> Option<(Food, Affine3A)> {
        self.goes = (self.goes)
            .and_then(|(food, at, time)| (time < COMES_S).then_some((food, at, time + delta)));
        let Some(mut held) = self.held else {
            self.takes_back(delta, can, c);
            return None;
        };
        held.age += delta;
        held.still += delta;
        if held.pointer.distance(c.pointer) > 2.0 {
            held.pointer = c.pointer;
            held.still = 0.0;
        }
        if held.still > FORGOTTEN_S {
            self.put_away(c);
            return None;
        }
        if !can.eat {
            held.phase = Phase::Waits;
        }
        let taken = match held.phase {
            Phase::Reaches(time) => self.reach(&mut held, time + delta, can, c),
            Phase::Waits => {
                self.takes_back(delta, can, c);
                if can.eat {
                    if held.is_wanted {
                        come(&mut held, delta, can, c, out);
                    } else {
                        is_offered(&mut held, delta, c, out);
                    }
                }
                false
            }
        };
        self.held = Some(held);
        taken.then(|| (held.food, whole(place(held.food, c), 1.0, c)))
    }

    /// Whether the figure eats what it was given; else the user still has it.
    pub fn is_given(&mut self, eats: bool, c: &mut Controller) {
        if eats {
            self.held = None;
            c.set_look_target(LookTarget::Cursor);
            if c.is_free() {
                // It eats with the user, not with its side to them.
                c.turn_to(0.0);
            }
        } else if let Some(held) = &mut self.held {
            held.phase = Phase::Waits;
            held.near = 0.0;
        }
    }

    /// Its hand goes there; `true` once it has it.
    fn reach(&mut self, held: &mut InHand, time: f32, can: Can, c: &mut Controller) -> bool {
        if !can.reach {
            // Sitting or lying it is given into its hand.
            return true;
        }
        if !reaches(held.food, c, TEASED) {
            held.phase = Phase::Waits;
            held.near = 0.0;
            return false;
        }
        held.phase = Phase::Reaches(time);
        let weight = smoothstep(0.0, REACHES_S, time);
        let at = c.space.screen_to_world(place(held.food, c), depth(c));
        let low = SHOULDER.y - ARM - up(held.food, c);
        let arm = Arm {
            limb: meal::hand_for(held.food),
            at: meal::wrist_for(held.food, at, c),
            weight,
            crouch: 1.5 * smoothstep(0.0, BENDS, low) * weight,
        };
        self.arm = Some(arm);
        arm.pose(c);
        time >= REACHES_S
    }

    /// The arm is its own again.
    fn takes_back(&mut self, delta: f32, can: Can, c: &mut Controller) {
        let Some(arm) = &mut self.arm else { return };
        let less = delta / LETS_GO_S;
        arm.crouch = (arm.crouch - 1.5 * less).max(0.0);
        arm.weight -= less;
        if arm.weight > 0.0 && (can.reach || !can.eat) && !c.is_carried() {
            Arm {
                weight: smoothstep(0.0, 1.0, arm.weight),
                ..*arm
            }
            .pose(c);
        } else {
            c.rig_mut().set_pull(None);
            c.rig_mut().set_crouch(0.0);
            self.arm = None;
        }
    }
}

impl Arm {
    fn pose(self, c: &mut Controller) {
        c.rig_mut().set_pull(Some(Pull {
            limb: self.limb,
            at: self.at,
            to_eye: Vec3::Z,
            weight: self.weight,
            is_seated: false,
        }));
        c.rig_mut().set_crouch(self.crouch);
    }
}

/// It wants it: it goes there, jumps for it, and reaches out once it can.
fn come(held: &mut InHand, delta: f32, can: Can, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
    let at = place(held.food, c);
    held.look_in -= delta;
    held.jump_in -= delta;
    let looks = held.look_in <= 0.0;
    if looks {
        held.look_in = LOOKS_S;
        c.set_look_target(LookTarget::Screen {
            point: to_point(at),
        });
    }
    let has_it = if can.walk {
        let is_there = (beside(held.food, c) - BESIDE.0).abs() < BESIDE.1;
        reaches(held.food, c, 0.0) && (is_there || !c.is_walking())
    } else {
        // It cannot come, so it has to be brought.
        is_brought(held.food, c)
    };
    if has_it {
        held.tries = 0;
        held.complains_in = None;
        held.near += delta;
        if can.walk {
            if c.is_walking() {
                c.stop_moving();
            }
            c.turn_to(side(held.food) * FACES);
        }
        if held.near >= CALM_S {
            c.stop_gesture();
            held.phase = Phase::Reaches(0.0);
        }
        return;
    }
    held.near = 0.0;
    if !can.walk {
        return;
    }
    let height = c.height_px();
    let is_beside = (beside(held.food, c) - BESIDE.0).abs() < BESIDE.1 * 1.6;
    if is_beside {
        if let Some(wait) = &mut held.complains_in {
            *wait -= delta;
            if *wait <= 0.0 {
                held.complains_in = None;
                out.push(StageToDaemon::Chase {
                    state: ChaseState::TooHigh,
                });
            }
        }
        if c.is_walking() {
            c.stop_moving();
        } else if held.jump_in <= 0.0 {
            c.play(Gesture::JumpUp);
            let jumps = Gesture::JumpUp.duration();
            held.jump_in = jumps + RESTS_S + RESTS_LONGER_S * f32::from(held.tries);
            held.tries = held.tries.saturating_add(1);
            held.complains_in = Some(jumps);
        }
    } else if looks && c.gesture() != Some(Gesture::JumpUp) {
        let x = at.x - side(held.food) * BESIDE.0 * height;
        c.hurry_to(vec2(x, at.y), height * SPEED);
    }
}

/// It does not care for it: held out to it, it says whether it takes it.
fn is_offered(held: &mut InHand, delta: f32, c: &Controller, out: &mut Vec<StageToDaemon>) {
    if !is_brought(held.food, c) {
        held.near = 0.0;
        held.is_offered = false;
        return;
    }
    held.near += delta;
    if held.near >= OFFERED_S && !held.is_offered {
        held.is_offered = true;
        out.push(StageToDaemon::FoodOffered { food: held.food });
    }
}

/// Side of the hand it takes it with, on the screen.
fn side(food: Food) -> f32 {
    // It faces the user.
    if meal::hand_for(food) == Joint::LHand {
        1.0
    } else {
        -1.0
    }
}

/// How much larger than it is.
fn size(c: &Controller) -> f32 {
    (WIDE_PX / (WIDE * c.height_px()).max(1.0)).clamp(1.0, LARGEST)
}

fn depth(c: &Controller) -> f32 {
    DEPTH * c.rig().height()
}

/// Its middle, desktop pixels: it looks out of the hand of the user.
fn place(food: Food, c: &Controller) -> Vec2 {
    let hand = c.hand_scale_px();
    let half = if food == Food::Cake { 0.014 } else { 0.027 };
    c.pointer - vec2(0.0, 0.026 * hand + half * size(c) * c.height_px())
}

fn whole(at: Vec2, grown: f32, c: &Controller) -> Affine3A {
    let scale = c.rig().height() * size(c) * grown.max(0.01);
    Affine3A::from_scale_rotation_translation(
        Vec3::splat(scale),
        Quat::from_rotation_x(TILT),
        c.space.screen_to_world(at, depth(c)),
    )
}

/// How far beside its feet it is, towards the side of that hand, in body heights.
fn beside(food: Food, c: &Controller) -> f32 {
    (place(food, c).x - c.anchor.x) / c.height_px() * side(food)
}

/// How far above its feet.
fn up(food: Food, c: &Controller) -> f32 {
    (c.anchor.y - place(food, c).y) / c.height_px()
}

/// It can take it where it stands, with an arm longer by `more`.
fn reaches(food: Food, c: &Controller, more: f32) -> bool {
    let way = vec2(beside(food, c), up(food, c)) - SHOULDER;
    let bent = vec2(way.x, way.y.max((way.y + BENDS).min(0.0)));
    bent.length() < ARM + more
}

/// The user holds it to the figure itself.
fn is_brought(food: Food, c: &Controller) -> bool {
    let bounds = Rect::from(c.screen_bounds());
    c.visible && (bounds.contains(place(food, c)) || bounds.contains(c.pointer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller, run, snowwhite};
    use nudgeling_figure::rig::BodyState;

    const FREE: Can = Can {
        walk: true,
        reach: true,
        eat: true,
    };

    /// Holds it at this place, seen from its feet in body heights, until it has it.
    fn holds(c: &mut Controller, treat: &mut Treat, at: Vec2, most: f32) -> (Option<f32>, usize) {
        let mut out = Vec::new();
        let pointer = c.anchor + at * c.height_px();
        for step in 0..(most / DT) as usize {
            c.pointer = pointer;
            run(c, DT);
            if treat.update(DT, FREE, c, &mut out).is_some() {
                return (Some(step as f32 * DT), out.len());
            }
        }
        (None, out.len())
    }

    #[test]
    fn comes_for_what_it_wants_from_both_sides_and_down_to_the_floor() {
        for food in [Food::Apple, Food::Cake, Food::Tea] {
            for at in [vec2(1.2, -0.7), vec2(-2.0, -0.9), vec2(-1.5, -0.05)] {
                let (mut c, mut treat) = (controller(), Treat::default());
                let before = c.anchor;
                treat.hold(food, true, &c);
                let (took, _) = holds(&mut c, &mut treat, at, 12.0);
                let took = took.unwrap_or_else(|| panic!("{food:?} at {at}"));
                assert!(took > 0.9, "it has to walk: {took}");
                let way = (c.anchor.x - before.x) / c.height_px();
                assert!((way - at.x).abs() < 0.35, "{food:?} at {at}: {way}");
                assert!(!c.is_walking());
                treat.is_given(true, &mut c);
                assert!(!treat.is_held() && treat.is_playing(), "its arm goes on");
                run(&mut c, 1.0);
                for _ in 0..60 {
                    treat.update(DT, FREE, &mut c, &mut Vec::new());
                }
                assert!(!treat.is_playing());
            }
        }
    }

    #[test]
    fn jumps_and_complains_when_it_is_too_high() {
        let (mut c, mut treat) = (controller(), Treat::default());
        treat.hold(Food::Apple, true, &c);
        let (took, told) = holds(&mut c, &mut treat, vec2(0.6, -1.9), 20.0);
        assert_eq!(took, None);
        assert!((1..=3).contains(&told), "{told}");
        // Lower it gets it.
        let (took, _) = holds(&mut c, &mut treat, vec2(0.0, -1.0), 4.0);
        assert!(took.is_some());
    }

    #[test]
    fn what_it_does_not_want_has_to_be_brought() {
        let (mut c, mut treat) = (controller(), Treat::default());
        let before = c.anchor;
        treat.hold(Food::Onigiri, false, &c);
        assert_eq!(holds(&mut c, &mut treat, vec2(1.0, -0.6), 3.0), (None, 0));
        assert_eq!(c.anchor, before);
        // Asked once, not in every frame, and again after a click.
        assert_eq!(holds(&mut c, &mut treat, vec2(0.0, -0.6), 3.0), (None, 1));
        treat.click(true, &mut c);
        assert_eq!(holds(&mut c, &mut treat, vec2(0.0, -0.6), 3.0), (None, 1));
        assert!(!treat.is_taken(Food::Tea), "something else");
        assert!(treat.is_taken(Food::Onigiri));
        assert!(holds(&mut c, &mut treat, vec2(0.0, -0.6), 2.0).0.is_some());
        // It cannot eat after all: then the user still has it.
        treat.is_given(false, &mut c);
        assert!(treat.is_held());
    }

    #[test]
    fn is_put_away_by_a_click_beside_it_or_forgotten() {
        let (mut c, mut treat) = (controller(), Treat::default());
        treat.hold(Food::Cake, true, &c);
        c.pointer = c.anchor + vec2(3.0, -1.0) * c.height_px();
        assert!(treat.area(&c).is_some_and(|area| area.contains(c.pointer)));
        assert!(treat.props(&c).len() > 5, "with its plate");
        treat.click(true, &mut c);
        assert!(!treat.is_held() && treat.area(&c).is_none());
        treat.hold(Food::Tea, false, &c);
        holds(&mut c, &mut treat, vec2(2.0, -0.5), FORGOTTEN_S + 1.0);
        assert!(!treat.is_held() && treat.props(&c).is_empty());
    }

    #[test]
    fn the_hand_is_where_the_food_is() {
        let mut c = snowwhite(BodyState::Idle);
        for food in [Food::Apple, Food::Cake] {
            for at in [vec2(-0.2, -0.75), vec2(0.15, -1.0), vec2(-0.1, -0.55)] {
                let mut treat = Treat::default();
                treat.hold(food, true, &c);
                c.pointer = c.anchor + at * c.height_px();
                let mut out = Vec::new();
                let mut took = None;
                for _ in 0..300 {
                    c.update(DT);
                    took = took.or(treat.update(DT, FREE, &mut c, &mut out));
                    c.rig_mut().update(DT);
                    if took.is_some() {
                        break;
                    }
                }
                let (_, whole) = took.unwrap_or_else(|| panic!("{food:?} at {at}"));
                let wrist = meal::wrist_for(food, whole.translation.into(), &c);
                let hand = c.joint(meal::hand_for(food)).expect("a hand");
                let off = hand.distance(wrist) / c.rig().height();
                // It breathes and sways, each time in another way.
                assert!(off < 0.11, "{food:?} at {at}: {off} beside it");
                c.rig_mut().set_pull(None);
                c.rig_mut().set_crouch(0.0);
            }
        }
    }
}
