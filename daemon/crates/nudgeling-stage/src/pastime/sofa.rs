//! An evening on the sofa: a two-seater, a television beside it, a remote
//! control and popcorn. Alone the figure sits or lies there. With a friend each
//! stage draws the half its own figure sits on, so that nobody is behind the
//! furniture in the other one's window; the one who is nearer draws the set.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Grip, Prop, PropShape};
use nudgeling_protocol::{Film, HorizontalDirection, LookTarget, Show};

use super::cards::{self, Looks};
use super::films;
use super::{
    AHEAD, BRASS, Body, EATS_S, Pose, around_bucket, bites, blend, part, popcorn, snack_hand,
};
use crate::controller::Controller;
use crate::geom::{Rect, Rng, lerp, smoothstep, to_point};

/// From the middle of the sofa to the middle of a seat, in body heights as all
/// that follows.
const SEAT: f32 = 0.23;
/// Half of it without and with its arms.
const INSIDE: f32 = 0.46;
const OUTSIDE: f32 = 0.545;
/// The cushion of a shared one above the floor.
const SEAT_TOP: f32 = 0.235;
/// Alone, the feet of the figure are just above the floor.
const FEET: f32 = 0.012;
/// Thighs sink in so far, as in the armchair.
const SINKS: f32 = 0.84;
/// Middle of the television from the middle of the sofa, and how far it is
/// turned away from the viewer.
const SET_AT: Vec2 = Vec2::new(0.994, 0.1);
const SET_TURNS: f32 = 0.62;
const SET_WIDE: f32 = 0.65;
const SET_HIGH: f32 = 0.435;

/// The remote control is out so long (s); the picture comes in between.
const REMOTE_S: f32 = 3.2;
const ON_S: f32 = 1.9;
/// After the popcorn the hands lie in the lap for a while.
const RESTS_S: f32 = 50.0;
/// Looks at the friend beside it this often, and so long (s).
const GLANCES_S: f32 = 19.0;
const GLANCED_S: f32 = 2.4;

const WALNUT: [f32; 4] = [0.32, 0.15, 0.14, 1.];
const FRAME: [f32; 4] = [0.10, 0.30, 0.36, 1.];
const VELVET: [f32; 4] = [0.16, 0.45, 0.50, 1.];
const LIGHT: [f32; 4] = [0.22, 0.54, 0.58, 1.];
const CORAL: [f32; 4] = [0.93, 0.47, 0.38, 1.];
const CREAM: [f32; 4] = [0.97, 0.90, 0.78, 1.];
const BLACK: [f32; 4] = [0.07, 0.08, 0.11, 1.];

/// How it makes itself comfortable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Posture {
    Sits,
    /// On its back against the arm of the sofa.
    Reclines,
    /// The chin in its hands.
    Belly,
}

impl Posture {
    pub(super) const ALL: [Self; 3] = [Self::Sits, Self::Reclines, Self::Belly];
}

/// What is not said yet: any film, on the side where there is room for it.
pub(super) fn settled(show: Option<Show>, rng: &mut Rng, c: &Controller) -> Show {
    let side = if c.roomier_side() < 0.0 {
        HorizontalDirection::Left
    } else {
        HorizontalDirection::Right
    };
    Show {
        film: show.map_or_else(|| Film::ALL[rng.pick(Film::ALL.len())], |show| show.film),
        side: Some(show.and_then(|show| show.side).unwrap_or(side)),
    }
}

/// How somebody is on a sofa.
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    pub(super) faces: HorizontalDirection,
    pub(super) posture: Posture,
    to_middle: f32,
}

/// It goes over from lying to sitting about so fast (1/s).
const GLIDES: f32 = 5.0;

#[derive(Debug)]
pub(super) struct Sofa {
    show: Show,
    /// A table with cards in front of it instead of the television.
    is_for_cards: bool,
    posture: Posture,
    /// Foot of its middle on the desktop if it is shared.
    shared: Option<Vec2>,
    /// From the figure to the middle, in units of the sofa: -1 or 1 times [`SEAT`].
    to_middle: f32,
    /// How far that and the height of the figure still are from where they
    /// belong, after it did something else on the same sofa.
    off: Vec2,
    /// One of its body heights in the world.
    unit: f32,
}

impl Sofa {
    pub(super) fn new(show: Show, shared: Option<Vec2>, posture: Posture, c: &Controller) -> Self {
        let mut sofa = Self {
            show,
            is_for_cards: false,
            posture: if shared.is_some() {
                Posture::Sits
            } else {
                posture
            },
            shared,
            to_middle: 0.0,
            off: Vec2::ZERO,
            unit: c.rig().height(),
        };
        sofa.settle(c);
        sofa
    }

    /// With a table for cards. Alone it leaves the other seat free; `side`: as
    /// it sits there already.
    pub(super) fn for_cards(
        shared: Option<Vec2>,
        side: Option<HorizontalDirection>,
        c: &Controller,
    ) -> Self {
        let roomier = if shared.is_none() && c.roomier_side() < 0.0 {
            HorizontalDirection::Right
        } else {
            HorizontalDirection::Left
        };
        let show = Show {
            film: Film::Space,
            side: Some(side.unwrap_or(roomier)),
        };
        let mut sofa = Self::new(show, shared, Posture::Sits, c);
        sofa.is_for_cards = true;
        sofa
    }

    pub(super) fn place(&self) -> Place {
        Place {
            faces: self.show.side.unwrap_or(HorizontalDirection::Right),
            posture: self.posture,
            to_middle: self.to_middle + self.off.x,
        }
    }

    /// It was on the sofa like this before.
    pub(super) fn glides_from(&mut self, before: Place) {
        self.off.x = before.to_middle - self.to_middle;
        if before.posture != Posture::Sits && self.posture == Posture::Sits {
            self.off.y = 1.0;
        }
    }

    pub(super) fn glides(&mut self, delta: f32) {
        self.off *= (-GLIDES * delta).exp();
    }

    pub(super) const fn is_for_cards(&self) -> bool {
        self.is_for_cards
    }

    /// Side of the middle seen from the figure, and whether a friend sits there.
    pub(super) const fn seat(&self) -> (f32, bool) {
        (self.to_middle.signum(), self.shared.is_some())
    }

    /// Where the table with the cards stands, `share` large.
    pub(super) fn table(&self, place: Vec3, share: f32, c: &Controller) -> Option<Affine3A> {
        self.is_for_cards
            .then(|| self.frame(place, c) * Affine3A::from_scale(Vec3::splat(share)))
    }

    /// Where it looks while it plays cards.
    pub(super) fn looks_at_cards(&self, looks: Looks, place: Vec3, c: &Controller) -> LookTarget {
        let friend = self.friend(c);
        if c.is_in_talk() || looks == Looks::User {
            return LookTarget::Cursor;
        }
        if let Some(friend) = friend.filter(|_| looks == Looks::Friend || c.is_talking()) {
            return friend;
        }
        let at = if looks == Looks::Hand {
            // The eyes do the rest of the way, else the hair hides its face.
            Body::of(c).at(cards::fan(-self.to_middle.signum()) + Vec3::Y * 0.1)
        } else {
            self.frame(place, c)
                .transform_point3(cards::middle() + Vec3::Y * 0.24)
        };
        LookTarget::Screen {
            point: to_point(c.space.world_to_screen(at)),
        }
    }

    /// The one on the other half.
    fn friend(&self, c: &Controller) -> Option<LookTarget> {
        let middle = self.shared?;
        let at = vec2(
            2.0 * middle.x - c.anchor.x,
            c.space.world_to_screen(c.rig().eye_position()).y,
        );
        Some(LookTarget::Friend {
            point: to_point(at),
        })
    }

    /// The figure is where it will sit.
    pub(super) fn settle(&mut self, c: &Controller) {
        let height = c.rig().height();
        self.unit = height;
        self.to_middle = match (self.shared, self.posture) {
            (Some(middle), _) => {
                // Both are equally far from the middle and so get the same size.
                let way = middle.x - c.anchor.x;
                let unit = way.abs() / SEAT / c.space.pixels_per_meter();
                self.unit = unit.clamp(height * 0.65, height * 1.45);
                SEAT.copysign(way)
            }
            // On the half that is farther away from the television.
            (None, Posture::Sits) => SEAT * self.side(),
            (None, Posture::Reclines) => 0.03 * self.side(),
            (None, Posture::Belly) => 0.06 * self.side(),
        };
    }

    /// Where it goes first, alone and too close to the edge of its screen.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn steps_to(&self, c: &Controller) -> Option<f32> {
        if self.shared.is_some() {
            return None;
        }
        let layout = &c.space.layout;
        let screen = layout.screens()[layout.index_at(c.anchor)].rect;
        let (left, right) = (screen.x as f32, (screen.x + screen.width) as f32);
        let area = self.area(c);
        let (before, after) = (c.anchor.x - area.min.x, area.max.x - c.anchor.x);
        if before + after > right - left {
            return None;
        }
        let x = c.anchor.x.clamp(left + before, right - after);
        ((x - c.anchor.x).abs() > c.height_px() * 0.05).then_some(x)
    }

    /// Side of the television: -1 left, 1 right.
    #[allow(clippy::cast_precision_loss)]
    pub(super) const fn side(&self) -> f32 {
        match self.show.side {
            Some(side) => side.sign() as f32,
            None => 1.0,
        }
    }

    /// It is the one beside the television, or alone.
    fn has_set(&self) -> bool {
        !self.is_for_cards && (self.shared.is_none() || self.to_middle * self.side() < 0.0)
    }

    pub(super) const fn state(&self) -> BodyState {
        match self.posture {
            Posture::Sits => BodyState::Sit,
            Posture::Reclines => BodyState::Recline,
            Posture::Belly => BodyState::LieOnBelly,
        }
    }

    /// Its hands have something to do; lying they are where they are.
    pub(super) const fn has_hands(&self) -> bool {
        matches!(self.posture, Posture::Sits)
    }

    pub(super) fn facing(&self) -> f32 {
        if self.is_for_cards {
            return self.to_middle.signum() * 0.16;
        }
        self.side()
            * match self.posture {
                Posture::Sits => 0.3,
                Posture::Reclines => 0.86,
                Posture::Belly => 0.88,
            }
    }

    /// Top of the cushion above the floor, in its units.
    fn top(&self, c: &Controller) -> f32 {
        if self.shared.is_some() {
            SEAT_TOP
        } else {
            (c.rig().seat_height() / c.rig().height() + FEET) * SINKS
        }
    }

    /// How far the figure is above the floor (m).
    pub(super) fn lifts(&self, c: &Controller) -> f32 {
        let top = self.top(c) * self.unit;
        match self.posture {
            Posture::Sits => {
                let sits = (top / SINKS - c.rig().seat_height()).max(0.0);
                // It lay there until now.
                sits + (top - sits) * self.off.y
            }
            Posture::Reclines | Posture::Belly => top,
        }
    }

    pub(super) fn matches(&self, show: Option<Show>, middle: Option<Vec2>) -> bool {
        self.shared == middle
            && show.is_none_or(|show| {
                show.film == self.show.film && (show.side.is_none() || show.side == self.show.side)
            })
    }

    /// The set in units of the sofa from its middle.
    fn set_at(&self) -> Affine3A {
        part(
            Vec3::ONE,
            Quat::from_rotation_y(-self.side() * SET_TURNS),
            vec3(self.side() * SET_AT.x, 0.0, SET_AT.y),
        )
    }

    fn frame(&self, place: Vec3, c: &Controller) -> Affine3A {
        let mut frame = part(
            Vec3::splat(self.unit),
            Quat::IDENTITY,
            place + vec3(self.to_middle + self.off.x, 0.0, -0.04) * self.unit,
        );
        if let Some(middle) = self.shared {
            // Each camera stands in front of its own actor. Project the entire
            // centre seam onto the same desktop x, even deep behind the feet.
            let eye = c.space.camera().position;
            let origin = c.space.screen_to_world(middle, -0.04 * self.unit);
            frame.translation = origin.into();
            frame.matrix3.z_axis.x = self.unit * (eye.x - origin.x) / (eye.z - origin.z);
        }
        frame
    }

    /// What this stage draws of it.
    pub(super) fn area(&self, c: &Controller) -> Rect {
        self.around(self.has_set(), c)
    }

    /// All of it, the television and the half of a friend as well.
    pub(super) fn extent(&self, c: &Controller) -> Rect {
        self.around(!self.is_for_cards, c)
    }

    /// The user pushes a shared one so many pixels to the right.
    pub(super) fn slide(&mut self, by: f32) {
        if let Some(middle) = &mut self.shared {
            middle.x += by;
        }
    }

    fn around(&self, has_set: bool, c: &Controller) -> Rect {
        let unit = self.unit * c.space.pixels_per_meter();
        let middle = c.anchor.x + self.to_middle * unit;
        let (near, far) = (OUTSIDE + 0.08, SET_AT.x + SET_WIDE * 0.5 + 0.055);
        let far = if has_set { far } else { near };
        let (left, right) = if self.side() < 0.0 {
            (far, near)
        } else {
            (near, far)
        };
        Rect {
            min: vec2(middle - left * unit, c.anchor.y - 0.8 * unit),
            max: vec2(middle + right * unit, c.anchor.y + 0.14 * unit),
        }
    }

    /// Only the host stage sends foley, regardless of who draws the set.
    pub(super) fn sound(&self, time: f32, delta: f32) -> Option<nudgeling_protocol::FoleySound> {
        use nudgeling_protocol::FoleySound;
        let cue = ON_S + 1.27;
        (time >= cue && time - delta < cue).then_some(if films::dream(self.show.film) {
            FoleySound::Sparkles
        } else {
            FoleySound::Cinema
        })
    }

    /// Color of the light that comes from the screen.
    pub(super) fn light(&self, time: f32) -> Vec3 {
        if self.is_for_cards {
            return Vec3::ZERO;
        }
        films::light(self.show.film, time - ON_S) * smoothstep(ON_S, ON_S + 0.4, time)
    }

    fn story(&self, time: f32) -> f32 {
        films::story(time - ON_S)
    }

    pub(super) fn reaction(&self, time: f32) -> Option<nudgeling_protocol::Expression> {
        use nudgeling_protocol::Expression;
        if self.is_for_cards {
            return None;
        }
        let t = self.story(time);
        if self.dozes(time) {
            return Some(Expression::Blink);
        }
        if films::moment(t) < 0.32 {
            return None;
        }
        Some(match self.show.film {
            Film::Mystery => Expression::Squint,
            Film::Cartoon | Film::Anime => Expression::Happy,
            Film::Race | Film::Western => Expression::Focused,
            Film::Nature => Expression::Relaxed,
            _ => Expression::Surprised,
        })
    }

    fn dozes(&self, time: f32) -> bool {
        let t = self.story(time);
        (42.5..47.6).contains(&t) && (self.shared.is_none() || !self.has_set())
    }

    fn exchange(&self, time: f32) -> f32 {
        if self.shared.is_none() {
            return 0.;
        }
        let t = self.story(time);
        smoothstep(16., 17., t) * (1. - smoothstep(19., 20., t))
    }

    fn offer(&self, time: f32) -> Vec3 {
        let (has, _) = self.snacks(time);
        vec3(self.to_middle.signum() * 0.134, 0.064, -0.035) * self.exchange(time) * has
    }

    /// The film; now and then the friend, and whoever it talks to.
    pub(super) fn looks_at(&self, place: Vec3, time: f32, c: &Controller) -> LookTarget {
        // Not both at the same time.
        let phase = if self.to_middle < 0.0 { 0.0 } else { 7.0 };
        let t = self.story(time);
        let glances = self.exchange(time) > 0.1
            || (self.has_set() && t > 43.)
            || (12.3..13.9).contains(&(t % 14.))
            || (time + phase) % GLANCES_S > GLANCES_S - GLANCED_S;
        if let Some(friend) = self.friend(c).filter(|_| glances || c.is_talking()) {
            return friend;
        }
        if c.is_in_talk() {
            return LookTarget::Cursor;
        }
        let screen = self.frame(place, c) * self.set_at();
        let at = screen.transform_point3(Vec3::Y * SET_HIGH);
        LookTarget::Screen {
            point: to_point(c.space.world_to_screen(at)),
        }
    }

    /// Whether it has the popcorn: `0.0..=1.0`, and since when.
    fn snacks(&self, time: f32) -> (f32, f32) {
        // A friend who sits away from the set begins without.
        let t = if self.shared.is_some() {
            self.story(time)
        } else {
            (time - REMOTE_S).rem_euclid(EATS_S + RESTS_S)
        };
        let begins = smoothstep(REMOTE_S, REMOTE_S + 0.8, time);
        let has = smoothstep(0.0, 0.8, t) * (1.0 - smoothstep(EATS_S - 0.8, EATS_S, t));
        let scene = self.story(time);
        let rest = smoothstep(39., 41., scene);
        let share = if self.shared.is_some() {
            // One bucket at a time, swapping roles after the credits.
            let first = ((time - ON_S - films::INTRO).max(0.) / films::LOOP) as u32 % 2 == 0;
            if self.has_set() == first {
                smoothstep(0., 0.85, scene)
            } else {
                0.
            }
        } else {
            has * smoothstep(0., 0.85, scene)
        };
        (begins * share * (1. - rest), t.min(EATS_S - 0.01))
    }

    fn remote(&self, time: f32) -> f32 {
        if self.has_set() {
            smoothstep(0.3, 0.9, time) * (1.0 - smoothstep(REMOTE_S - 0.7, REMOTE_S, time))
        } else {
            0.0
        }
    }

    /// Where its hands are while it sits.
    pub(super) fn pose(&self, time: f32) -> Pose {
        let (snacks, t) = self.snacks(time);
        let (mut left, holds_left) = blend(in_lap(1.0), around_bucket(), snacks);
        let mut right = blend(in_lap(-1.0), snack_hand(t), snacks);
        let scene = self.story(time);
        let peak = films::moment(scene);
        let mut lean = lerp(-0.065, 0.14, peak);
        let mut raised = in_lap(-1.);
        raised.0 = vec3(-0.066, -0.034, 0.103);
        raised.1.fingers = Vec3::Y;
        raised.1.palm = Vec3::NEG_Z;
        match self.show.film {
            Film::Mystery => {
                right = blend(right, raised, peak);
                lean = -0.07 - 0.12 * peak;
            }
            Film::Cartoon => lean = peak * (0.07 + 0.073 * (time * 17.).sin()),
            Film::Race => lean = 0.04 + 0.095 * (scene * 0.5).sin().abs(),
            Film::Anime if scene > 28. => {
                raised.0 = vec3(-0.04, -0.044, 0.072);
                right = blend(right, raised, peak);
            }
            _ => {}
        }
        let offer = self.offer(time);
        left += offer;
        right.0 += offer;
        let reach = self.exchange(time) * (1. - snacks);
        let hand = vec3(self.to_middle.signum() * 0.164, -0.24, 0.15);
        if self.to_middle < 0. {
            right.0 = right.0.lerp(hand, reach);
        } else {
            left = left.lerp(hand, reach);
        }
        right = blend(right, with_remote(), self.remote(time));
        Pose {
            left,
            right: right.0,
            // The mouth meets the hand.
            looks_at: (snacks > 0.9 && bites(t) > 0.0).then_some(AHEAD),
            // Leans back, unless it is exciting.
            lean,
            grips: [Some(right.1), Some(holds_left)],
        }
    }

    /// Popcorn and remote control.
    pub(super) fn things(&self, body: &Body, time: f32, out: f32, props: &mut Vec<Prop>) {
        let (snacks, t) = self.snacks(time);
        if snacks > 0.01 {
            let shifted = Body {
                frame: body.frame * Affine3A::from_translation(self.offer(time)),
                height: body.height,
            };
            props.extend(popcorn(&shifted, t, out * snacks));
            let drop = self.story(time) % 14. - 10.5;
            if (0.0..0.63).contains(&drop) {
                props.push(shifted.prop(
                    PropShape::Sphere,
                    part(
                        Vec3::splat(0.017 * out * snacks),
                        Quat::IDENTITY,
                        super::BUCKET
                            + vec3(
                                0.05 + 0.18 * drop,
                                0.06 + drop * (0.46 - 1.94 * drop),
                                0.055 + 0.2 * drop,
                            ),
                    ),
                    CREAM,
                ));
            }
        }
        let remote = self.remote(time);
        if remote > 0.01 {
            let (wrist, grip) = with_remote();
            let held = wrist + grip.fingers * 0.062 + grip.palm * 0.014;
            let whole = part(
                Vec3::splat(out * remote),
                Quat::from_rotation_x(-0.15),
                held,
            );
            let mut add = |shape, size, at, color| {
                props.push(body.prop(shape, whole * part(size, Quat::IDENTITY, at), color));
            };
            add(
                PropShape::Cube,
                vec3(0.026, 0.012, 0.095),
                Vec3::Z * 0.022,
                BLACK,
            );
            for (row, color) in [CORAL, BRASS, LIGHT, CREAM].into_iter().enumerate() {
                let z = 0.056 - 0.017 * row as f32;
                add(
                    PropShape::Sphere,
                    vec3(0.009, 0.006, 0.009),
                    vec3(0., 0.006, z),
                    color,
                );
            }
        }
    }

    /// Sofa and television. `place`: where the figure stood.
    pub(super) fn draw(
        &self,
        place: Vec3,
        share: f32,
        time: f32,
        c: &Controller,
        props: &mut Vec<Prop>,
    ) {
        let whole = self.frame(place, c);
        let grown = whole * Affine3A::from_scale(Vec3::splat(share));
        let top = self.top(c);
        let mut shadow = |x: f32, z: f32, wide: f32| {
            props.push(Prop {
                shape: PropShape::Soft,
                transform: whole * part(vec3(wide, 0.075, 1.0), Quat::IDENTITY, vec3(x, 0.006, z)),
                color: [0.0, 0.0, 0.0, 0.42 * share],
            });
        };
        if self.shared.is_none() {
            shadow(0.0, -0.16, 1.35);
        } else {
            shadow(-0.5 * OUTSIDE.copysign(self.to_middle), -0.16, 0.72);
        }
        if self.has_set() {
            shadow(self.side() * SET_AT.x, SET_AT.y - 0.22, 0.6);
        }
        for half in [-1.0, 1.0] {
            // The other half belongs to the friend.
            if self.shared.is_none() || half * self.to_middle < 0.0 {
                let occupied = self.shared.is_some()
                    || half * self.side() < 0.
                    || self.posture != Posture::Sits;
                let seat = if self.has_hands() {
                    grown * Affine3A::from_translation(Vec3::NEG_Z * 0.094)
                } else {
                    grown
                };
                half_sofa(seat, half, top, occupied, props);
                let t = self.story(time);
                let cover = smoothstep(40., 42., t) * (1. - smoothstep(45.8, 47.6, t));
                if cover > 0. && !self.is_for_cards && self.has_hands() && occupied {
                    blanket(grown, half, top, cover, props);
                }
            }
        }
        if self.shared.is_none() || self.to_middle * self.side() > 0.0 {
            self.pillow(grown, top, props);
        }
        if self.has_set() {
            let at = whole * self.set_at() * Affine3A::from_scale(Vec3::splat(share));
            let light = self.light(time);
            props.push(Prop {
                shape: PropShape::Soft,
                transform: grown
                    * part(
                        vec3(1.02, 0.75, 1.),
                        Quat::IDENTITY,
                        vec3(self.side() * SET_AT.x, SET_HIGH, -0.28),
                    ),
                color: [light.x, light.y, light.z, 0.36 * light.max_element()],
            });
            television(at, self.show.film, time, props);
        }
    }

    /// In the corner away from the set. Whoever lies on its back leans on two.
    fn pillow(&self, sofa: Affine3A, top: f32, props: &mut Vec<Prop>) {
        let away = -self.side();
        let mut put = |at: Vec3, turn: Quat, thick: f32, wide: f32, colors: [[f32; 4]; 2]| {
            let frame = sofa * part(Vec3::ONE, turn, at);
            for (size, color) in [
                (vec3(thick, wide, wide), colors[0]),
                (vec3(thick * 1.09, wide * 0.34, wide * 0.39), colors[1]),
            ] {
                props.push(Prop {
                    shape: PropShape::Cushion,
                    transform: frame * part(size, Quat::IDENTITY, Vec3::ZERO),
                    color,
                });
            }
            for k in [-1.5_f32, -0.5, 0.5, 1.5] {
                props.push(Prop {
                    shape: PropShape::Sphere,
                    transform: frame
                        * part(
                            vec3(thick * 1.07, wide * 0.136, wide * 0.115),
                            Quat::IDENTITY,
                            vec3(0., wide * (0.29 - 0.055 * k.abs()), wide * k * 0.145),
                        ),
                    color: colors[1],
                });
            }
        };
        if self.posture == Posture::Reclines {
            let leans = |by: f32| Quat::from_rotation_z(away * -by);
            put(
                vec3(away * 0.385, top + 0.12, 0.0),
                leans(0.45),
                0.15,
                0.25,
                [CREAM, CORAL],
            );
            put(
                vec3(away * 0.275, top + 0.14, 0.01),
                leans(0.75),
                0.14,
                0.27,
                [CORAL, CREAM],
            );
        } else {
            let turn = Quat::from_rotation_y(-away * 0.55)
                * Quat::from_rotation_x(-0.3)
                * Quat::from_rotation_y(FRAC_PI_2);
            put(
                vec3(away * 0.375, top + 0.1, -0.085),
                turn,
                0.075,
                0.2,
                [CORAL, CREAM],
            );
        }
    }
}

/// A hand on its thigh.
pub(super) fn in_lap(side: f32) -> (Vec3, Grip) {
    let grip = Grip {
        fingers: vec3(-0.35 * side, -0.05, 1.0).normalize(),
        palm: Vec3::NEG_Y,
        weight: 1.0,
        curl: 0.2,
    };
    (vec3(0.085 * side, -0.335, 0.1), grip)
}

/// The right hand points at the television.
fn with_remote() -> (Vec3, Grip) {
    let grip = Grip {
        fingers: vec3(0.1, 0.12, 1.0).normalize(),
        palm: vec3(0.95, 0.3, 0.0).normalize(),
        weight: 1.0,
        curl: 0.8,
    };
    (vec3(-0.075, -0.22, 0.17), grip)
}

/// A quilt over the knees during the credits. Edges touch at the shared seam.
fn blanket(frame: Affine3A, side: f32, top: f32, amount: f32, props: &mut Vec<Prop>) {
    use nudgeling_figure::rig::PropMesh;
    use std::sync::{Arc, LazyLock};

    // Continuous cloth, with a hollow between laps and a rounded turn over
    // the knees. Reuse the same vertices throughout the unfolding animation.
    fn strip(side: f32, from: f32, to: f32) -> Arc<PropMesh> {
        let mut mesh = PropMesh::default();
        let position = |x: f32, v: f32| {
            let knee = (PI * x).sin().powi(2);
            let fold = (x * PI * 8.).cos();
            let bend = v.min(0.5) * PI;
            let height = 0.105 + 0.058 * knee - 0.075 * x.powi(8) + 0.008 * fold;
            let z = 0.155 + 0.19 * bend.sin() + 0.017 * fold + 0.024 * knee;
            vec3(
                x * 0.43 * side,
                height + 0.045 * bend.cos() - 0.323 * (v - 0.5).max(0.),
                z,
            )
        };
        for i in 0..=40_u8 {
            let x = f32::from(i) / 40.;
            for j in 0..=10_u8 {
                let v = lerp(from, to, f32::from(j) / 10.);
                mesh.positions.push(position(x, v));
                let dx = position(x + 0.001, v) - position(x - 0.001, v);
                let dv = position(x, v + 0.001) - position(x, v - 0.001);
                mesh.normals.push(dv.cross(dx).normalize_or_zero() * side);
                if i > 0 && j > 0 {
                    let a = u32::from(i - 1) * 11 + u32::from(j - 1);
                    let mut triangles = [a, a + 1, a + 11, a + 11, a + 1, a + 12];
                    if side < 0. {
                        triangles.reverse();
                    }
                    mesh.indices.extend(triangles);
                }
            }
        }
        Arc::new(mesh)
    }
    static QUILTS: LazyLock<[[Arc<PropMesh>; 5]; 2]> = LazyLock::new(|| {
        [-1., 1.].map(|side| {
            [
                (0., 0.5),
                (0.5, 0.77),
                (0.77, 0.813),
                (0.813, 0.94),
                (0.94, 1.),
            ]
            .map(|(from, to)| strip(side, from, to))
        })
    });
    let transform = frame * part(vec3(1., amount, 1.), Quat::IDENTITY, Vec3::Y * top);
    for (mesh, color) in QUILTS[usize::from(side > 0.)]
        .iter()
        .zip([CORAL, CORAL, CREAM, CORAL, CREAM])
    {
        props.push(Prop {
            shape: PropShape::Mesh(mesh.clone()),
            transform,
            color,
        });
    }
}

/// One seat with its back and its arm. `side`: -1 left, 1 right.
fn half_sofa(sofa: Affine3A, side: f32, top: f32, occupied: bool, props: &mut Vec<Prop>) {
    let mut add = |shape, size, turn, at: Vec3, color| {
        props.push(Prop {
            shape,
            transform: sofa * part(size, turn, at * vec3(side, 1.0, 1.0)),
            color,
        });
    };
    let flat = Quat::IDENTITY;
    let (cube, round, ball) = (PropShape::Cube, PropShape::Cylinder, PropShape::Sphere);
    let along = Quat::from_rotation_z(FRAC_PI_2);
    let forward = Quat::from_rotation_x(FRAC_PI_2);
    // Behind both feet in depth, with the seam exactly at the common origin.
    let rotate = if side < 0. {
        Quat::from_rotation_z(PI)
    } else {
        flat
    };
    for (z, w, h, color) in [
        (-0.31, 1.24, 0.189, [0.43, 0.21, 0.23, 1.]),
        (-0.307, 1.19, 0.174, CREAM),
        (-0.304, 1.14, 0.157, [0.72, 0.36, 0.3, 1.]),
    ] {
        add(
            PropShape::HalfDisc,
            vec3(w, h, 1.),
            rotate,
            vec3(0., -0.091, z),
            color,
        );
    }
    let leg = (top - 0.155).max(0.012);
    for z in [-0.12, 0.13] {
        let foot = vec3(OUTSIDE - 0.05, leg * 0.5, z);
        add(round.clone(), vec3(0.036, leg, 0.036), flat, foot, WALNUT);
        add(
            round.clone(),
            vec3(0.041, 0.012, 0.041),
            flat,
            foot.with_y(0.008),
            BRASS,
        );
    }
    // Plinth, body and the front edge.
    let middle = OUTSIDE * 0.5;
    let wide = |less: f32| OUTSIDE - less;
    add(
        cube.clone(),
        vec3(wide(0.0), 0.022, 0.3),
        flat,
        vec3(middle, top - 0.148, 0.),
        WALNUT,
    );
    add(
        cube.clone(),
        vec3(wide(0.0), 0.006, 0.303),
        flat,
        vec3(middle, top - 0.134, 0.),
        BRASS,
    );
    add(
        cube.clone(),
        vec3(wide(0.0), 0.075, 0.296),
        flat,
        vec3(middle, top - 0.097, 0.),
        FRAME,
    );
    // The seat cushion: a box with rounded edges and piping, a hair away from
    // the other one.
    let (length, center) = (INSIDE - 0.006, INSIDE * 0.5 + 0.002);
    add(
        cube.clone(),
        vec3(length, 0.062, 0.25),
        flat,
        vec3(center, top - 0.031, 0.012),
        VELVET,
    );
    add(
        round.clone(),
        vec3(0.062, length, 0.062),
        along,
        vec3(center, top - 0.031, 0.137),
        VELVET,
    );
    add(
        ball.clone(),
        vec3(length * 0.98, if occupied { 0.018 } else { 0.05 }, 0.25),
        flat,
        vec3(center, top, 0.01),
        LIGHT,
    );
    for y in [-0.004, -0.058] {
        add(
            round.clone(),
            vec3(0.007, length, 0.007),
            along,
            vec3(center, top + y, 0.153),
            LIGHT,
        );
    }
    // Back: the frame with a roll on top, and a loose cushion before it.
    let tilt = Quat::from_rotation_x(-0.16);
    add(
        cube.clone(),
        vec3(wide(0.03), 0.31, 0.06),
        tilt,
        vec3(middle - 0.015, top + 0.115, -0.15),
        FRAME,
    );
    add(
        round.clone(),
        vec3(0.075, wide(0.03), 0.075),
        along,
        vec3(middle - 0.015, top + 0.275, -0.172),
        FRAME,
    );
    let back = part(Vec3::ONE, tilt, vec3(center, top + 0.125, -0.107));
    add(
        PropShape::Cushion,
        vec3(length, 0.305, 0.082),
        tilt,
        back.transform_point3(Vec3::ZERO),
        VELVET,
    );
    add(
        PropShape::Cushion,
        vec3(length - 0.021, 0.28, 0.1),
        tilt,
        back.transform_point3(Vec3::Z * 0.008),
        LIGHT,
    );
    for x in [-0.11, 0.0, 0.11] {
        let button = back.transform_point3(vec3(x, 0.02, 0.058 - 0.1 * x * x));
        add(ball.clone(), vec3(0.036, 0.031, 0.01), flat, button, VELVET);
        add(ball.clone(), Vec3::splat(0.017), flat, button, BRASS);
    }
    // The arm with its roll.
    let x = (INSIDE + OUTSIDE) * 0.5;
    let thick = OUTSIDE - INSIDE;
    add(
        cube,
        vec3(thick - 0.012, 0.19, 0.29),
        flat,
        vec3(x, top + 0.02, 0.002),
        FRAME,
    );
    let roll = vec3(x, top + 0.115, 0.0);
    add(
        round.clone(),
        vec3(0.094, 0.3, 0.094),
        forward,
        roll,
        VELVET,
    );
    for (z, wide, color) in [
        (0.151, 0.095, LIGHT),
        (0.157, 0.08, FRAME),
        (0.163, 0.024, BRASS),
    ] {
        add(
            round.clone(),
            vec3(wide, 0.008, wide),
            forward,
            roll + Vec3::Z * z,
            color,
        );
    }
    // A striped throw folded over the armrest.
    for i in 0..9_u8 {
        let z = -0.08 + 0.021 * f32::from(i);
        let color = if matches!(i, 1 | 3 | 7) { CREAM } else { CORAL };
        add(
            PropShape::Cushion,
            vec3(0.125, 0.038, 0.026),
            flat,
            vec3(x, top + 0.158, z),
            color,
        );
        add(
            PropShape::Cushion,
            vec3(0.026, 0.21, 0.026),
            flat,
            vec3(x + 0.054, top + 0.062, z),
            color,
        );
        add(
            ball.clone(),
            vec3(0.012, 0.042, 0.012),
            flat,
            vec3(x + 0.054, top - 0.047, z),
            CREAM,
        );
    }
    for y in [-0.05, -0.01, 0.03] {
        add(
            ball.clone(),
            Vec3::splat(0.011),
            flat,
            vec3(x, top + y, 0.148),
            BRASS,
        );
    }
}

/// A flat set on a low walnut board. Its picture looks along +z.
fn television(at: Affine3A, film: Film, time: f32, props: &mut Vec<Prop>) {
    const HIGH: f32 = SET_WIDE * films::HIGH;
    let mut add = |shape, size, turn, pos, color| {
        props.push(Prop {
            shape,
            transform: at * part(size, turn, pos),
            color,
        });
    };
    let flat = Quat::IDENTITY;
    let cube = || PropShape::Cube;
    for x in [-0.23, 0.23] {
        for z in [-0.055, 0.055] {
            add(
                PropShape::Cylinder,
                vec3(0.02, 0.055, 0.02),
                flat,
                vec3(x, 0.027, z),
                BRASS,
            );
        }
    }
    add(
        cube(),
        vec3(0.68, 0.115, 0.17),
        flat,
        vec3(0., 0.112, 0.),
        WALNUT,
    );
    add(
        cube(),
        vec3(0.7, 0.014, 0.185),
        flat,
        vec3(0., 0.176, 0.),
        [0.44, 0.23, 0.18, 1.],
    );
    for x in [-0.235, 0.235] {
        add(
            cube(),
            vec3(0.198, 0.095, 0.006),
            flat,
            vec3(x, 0.112, 0.085),
            [0.39, 0.19, 0.16, 1.],
        );
        add(
            PropShape::Sphere,
            Vec3::splat(0.014),
            flat,
            vec3(x * 0.68, 0.115, 0.091),
            BRASS,
        );
    }
    for x in [-0.235, 0.235] {
        for i in 0..8_u8 {
            add(
                cube(),
                vec3(0.009, 0.086, 0.005),
                flat,
                vec3(x + (f32::from(i) - 3.5) * 0.023, 0.112, 0.089),
                WALNUT,
            );
        }
    }
    add(
        cube(),
        vec3(0.258, 0.092, 0.006),
        flat,
        vec3(0., 0.112, 0.085),
        BLACK,
    );
    for (i, color) in [CREAM, CORAL, VELVET, BRASS, FRAME].into_iter().enumerate() {
        let h = 0.06 + 0.008 * (i % 3) as f32;
        add(
            cube(),
            vec3(0.021, h, 0.012),
            flat,
            vec3(-0.111 + i as f32 * 0.025, 0.068 + h / 2., 0.093),
            color,
        );
    }
    for (i, color) in [VELVET, CREAM, CORAL].into_iter().enumerate() {
        add(
            cube(),
            vec3(0.09, 0.014, 0.012),
            flat,
            vec3(0.067, 0.075 + i as f32 * 0.017, 0.093),
            color,
        );
    }
    add(
        PropShape::Cushion,
        vec3(0.39, 0.038, 0.04),
        flat,
        vec3(0., 0.203, 0.069),
        BLACK,
    );
    for x in [-0.164, 0.164] {
        add(
            PropShape::Sphere,
            vec3(0.023, 0.023, 0.006),
            flat,
            vec3(x, 0.203, 0.089),
            [0.28, 0.29, 0.31, 1.],
        );
    }
    // A small plant beside the foot of the set.
    let pot = vec3(-0.302, 0.203, 0.05);
    add(
        PropShape::Cylinder,
        vec3(0.045, 0.042, 0.045),
        flat,
        pot,
        CORAL,
    );
    for leaf in 0..6_u8 {
        let turn = Quat::from_rotation_y(PI / 3.0 * f32::from(leaf)) * Quat::from_rotation_z(0.55);
        let tip = pot + Vec3::Y * 0.02 + turn * (Vec3::Y * 0.03);
        add(
            PropShape::Sphere,
            vec3(0.014, 0.062, 0.02),
            turn,
            tip,
            [0.27, 0.6, 0.33, 1.],
        );
    }
    add(
        cube(),
        vec3(0.18, 0.01, 0.09),
        flat,
        vec3(0., 0.188, 0.),
        BLACK,
    );
    add(
        cube(),
        vec3(0.05, 0.08, 0.02),
        flat,
        vec3(0., 0.224, -0.005),
        BLACK,
    );
    let middle = Vec3::Y * SET_HIGH;
    add(
        cube(),
        vec3(SET_WIDE + 0.022, HIGH + 0.022, 0.024),
        flat,
        middle,
        BLACK,
    );
    // The rim stands out a little, so that nobody looks behind the picture.
    for side in [-1.0, 1.0] {
        let x = side * (SET_WIDE * 0.5 + 0.005);
        let y = side * (HIGH * 0.5 + 0.005);
        let (tall, wide) = (HIGH + 0.022, SET_WIDE + 0.022);
        add(
            cube(),
            vec3(0.012, tall, 0.02),
            flat,
            middle + vec3(x, 0.0, 0.016),
            BLACK,
        );
        add(
            cube(),
            vec3(wide, 0.012, 0.02),
            flat,
            middle + vec3(0.0, y, 0.016),
            BLACK,
        );
    }
    let is_on = time > ON_S;
    let lamp = if is_on {
        [0.4, 1., 0.5, 1.]
    } else {
        [1., 0.3, 0.25, 1.]
    };
    add(
        PropShape::Sphere,
        Vec3::splat(0.006),
        flat,
        vec3(0.235, SET_HIGH - HIGH * 0.5 - 0.005, 0.026),
        lamp,
    );
    let screen = at * part(Vec3::splat(SET_WIDE), flat, middle + Vec3::Z * 0.0125);
    if is_on {
        films::draw(screen, film, time - ON_S, props);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pastime::Pastime;
    use crate::test_rig::{DT, controller_and_rig, run};
    use nudgeling_protocol::Activity;

    const SHOW: Show = Show {
        film: Film::Space,
        side: Some(HorizontalDirection::Right),
    };

    fn play(p: &mut Pastime, c: &mut Controller, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            run(c, DT);
            p.update(DT, false, c);
        }
    }

    #[test]
    fn sits_or_lies_there_and_gets_up_again() {
        let mut states = Vec::new();
        for _ in 0..40 {
            let (mut c, seen) = controller_and_rig();
            let mut p = Pastime::default();
            p.watch_television(Some(SHOW), None, &mut c);
            play(&mut p, &mut c, 6.0);
            let state = seen.borrow().state;
            assert!(seen.borrow().facing > 0.2, "to the set");
            // Only who sits there has its hands full.
            assert_eq!(seen.borrow().hands.2 > 0.9, state == BodyState::Sit);
            assert!(p.props().iter().all(|prop| prop.transform.is_finite()));
            assert!(
                p.props().iter().any(|prop| prop.color[3] > 1.0),
                "a picture"
            );
            assert!(
                p.area(&c)
                    .is_some_and(|area| area.max.x > c.anchor.x + c.height_px())
            );
            p.stop(&mut c);
            play(&mut p, &mut c, 1.0);
            assert_eq!(seen.borrow().state, BodyState::Idle);
            assert!(p.props().is_empty() && p.area(&c).is_none());
            assert!(p.screen_light().is_none() && p.doing().is_none());
            if !states.contains(&state) {
                states.push(state);
            }
        }
        assert_eq!(states.len(), 3, "{states:?}");
    }

    #[test]
    fn goes_where_the_sofa_has_room() {
        let (mut c, _) = controller_and_rig();
        for (x, side) in [
            (2500.0, HorizontalDirection::Right),
            (60.0, HorizontalDirection::Left),
        ] {
            c.anchor.x = x;
            let mut p = Pastime::default();
            p.watch_television(
                Some(Show {
                    side: Some(side),
                    ..SHOW
                }),
                None,
                &mut c,
            );
            play(&mut p, &mut c, 20.0);
            let area = p.area(&c).expect("a sofa");
            assert!(area.min.x > -2.0 && area.max.x < 2562.0, "{area:?}");
            p.stop(&mut c);
            play(&mut p, &mut c, 1.0);
        }
    }

    #[test]
    fn a_friend_has_the_other_half() {
        let (mut c, seen) = controller_and_rig();
        let shared = |x: f32| vec2(c.anchor.x + x * c.height_px(), c.anchor.y);
        // The set is on the right: it belongs to whoever has the sofa on the left.
        let halves = [shared(SEAT), shared(-SEAT)].map(|middle| {
            let mut p = Pastime::default();
            p.watch_television(Some(SHOW), Some(middle), &mut c);
            play(&mut p, &mut c, 5.0);
            assert_eq!(seen.borrow().state, BodyState::Sit);
            let has_set = p.props().iter().any(|prop| prop.color[3] > 1.0);
            p.stop(&mut c);
            play(&mut p, &mut c, 1.0);
            has_set
        });
        assert_eq!(halves, [false, true]);
    }

    #[test]
    fn gets_off_the_sofa_when_it_is_carried() {
        let (mut c, seen) = controller_and_rig();
        let mut p = Pastime::default();
        p.watch_television(Some(SHOW), None, &mut c);
        play(&mut p, &mut c, 2.0);
        c.pick_up(c.anchor);
        play(&mut p, &mut c, 1.0);
        assert_eq!(seen.borrow().state, BodyState::Held);
        assert!(p.props().is_empty());
        c.let_go();
        play(&mut p, &mut c, 6.0);
        assert_eq!(p.doing(), Some(Activity::Television));
        assert!(!p.props().is_empty());
    }

    #[test]
    fn seam_and_story_agree_from_both_seats() {
        let (c, _) = controller_and_rig();
        let seats = [-SEAT, SEAT].map(|offset| {
            let middle = c.anchor + Vec2::X * offset * c.height_px();
            let sofa = Sofa::new(SHOW, Some(middle), Posture::Belly, &c);
            for z in [-0.45, -0.1, 0.0, 0.35] {
                let point = sofa.frame(c.ground(), &c).transform_point3(Vec3::Z * z);
                assert!((c.space.world_to_screen(point).x - middle.x).abs() < 0.01);
            }
            sofa
        });
        for cycle in [0., films::LOOP] {
            let time = ON_S + films::INTRO + cycle + 18.;
            let [a, b] = &seats;
            assert_eq!(a.light(time), b.light(time));
            assert_eq!(a.reaction(time - 7.), b.reaction(time - 7.));
            assert_eq!(a.snacks(time).0 + b.snacks(time).0, 1.);
            assert_eq!(a.snacks(time).0 > 0., cycle == 0.);
            assert_ne!(a.dozes(time + 26.), b.dozes(time + 26.));
        }
    }

    #[test]
    fn one_intro_per_show_and_no_lingering_face() {
        use nudgeling_protocol::{Expression, FoleySound};
        let (mut c, _) = controller_and_rig();
        let mut p = Pastime::default();
        for (film, sound, face) in [
            (Film::Mystery, FoleySound::Cinema, Expression::Squint),
            (Film::Cartoon, FoleySound::Sparkles, Expression::Happy),
        ] {
            p.watch_television(Some(Show { film, ..SHOW }), None, &mut c);
            let sofa = p.sofa.as_ref().expect("started");
            let sounds: Vec<_> = (1..6000_u16)
                .filter_map(|step| sofa.sound(f32::from(step) * 0.02, 0.02))
                .collect();
            assert_eq!(sounds, [sound]);
            p.time = ON_S + films::INTRO + 11.;
            play(&mut p, &mut c, 0.1);
            assert_eq!(p.reaction, Some(face));
        }
        p.stop(&mut c);
        assert!(p.reaction.is_none());
    }

    #[test]
    fn its_hands_do_not_jump() {
        for to_middle in [-SEAT, SEAT] {
            let sofa = Sofa {
                is_for_cards: false,
                show: SHOW,
                posture: Posture::Sits,
                shared: Some(Vec2::ZERO),
                to_middle,
                off: Vec2::ZERO,
                unit: 1.0,
            };
            let mut last = sofa.pose(0.0);
            for step in 1..=40_000_u16 {
                let time = f32::from(step) * 0.01;
                let now = sofa.pose(time);
                let far = now
                    .left
                    .distance(last.left)
                    .max(now.right.distance(last.right));
                assert!(far < 0.015, "jumps at {time}: {far}");
                last = now;
            }
        }
    }
}
