//! What it has in its hands while it stands face to face with the user: a cup,
//! a book, its cards or a mirror. Only head and chest are in the picture, so
//! everything is held as high as it goes without hiding the face.

use nudgeling_protocol::CloseThing;

use super::sofa::in_lap;
use super::{
    Activity, Affine3A, Body, CardPlayer, Controller, FoleySound, Grip, PALM, PI, Pose, Prop,
    PropShape, Quat, SAUCER, TAKE_S, Vec3, around_cup, book, hold, move_toward, part, placed_cup,
    pose, sips, smoothstep, sound, tea, vec3,
};
use super::{BOOK, BRASS, COVER, CUP};

/// Between the chin and what it holds.
const BELOW_CHIN: f32 = 0.02;
/// From the middle of the open book to its upper edge, and of the saucer to the
/// steam above the cup.
const HALF_BOOK: f32 = 0.066;
const CUP_ROOM: f32 = 0.075;
/// The same for the cards; how high they are held on the sofa.
const HALF_CARDS: f32 = 0.05;
const CARDS_AT: f32 = -0.2;
/// It looks up from the book this often, and from its cards (s).
const READS_S: f32 = 11.0;
const PLAYS_S: f32 = 7.0;
/// It looks at itself so long, then at the user, then the mirror is gone.
const LOOKS_S: f32 = 4.6;
const ASKS_S: f32 = 7.5;
/// From the middle of the mirror down to the hand, and its size.
const HANDLE: f32 = 0.085;
const MIRROR: f32 = 0.088;
/// The hand is at its cards when it draws or plays one (s).
const AT_CARDS_S: [f32; 4] = [0.0, 0.3, 0.5, 1.1];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Thing(CloseThing),
    Cards,
}

/// See the module.
#[derive(Debug, Default)]
pub(super) struct Close {
    wanted: Option<CloseThing>,
    held: Option<Held>,
    time: f32,
    out: f32,
    has_hands: bool,
}

impl super::Pastime {
    /// It takes this into its hands, or puts it away.
    pub fn hold_close(&mut self, thing: Option<CloseThing>) {
        self.close.wanted = thing;
    }

    /// It has something in its hands, or is about to.
    #[must_use]
    pub const fn holds_close(&self) -> bool {
        self.close.wanted.is_some() || self.close.held.is_some()
    }

    /// After [`Self::update`]. `is_there`: it stands face to face with the user;
    /// `has_time`: and does nothing else with its hands.
    pub fn update_close(&mut self, delta: f32, is_there: bool, has_time: bool, c: &mut Controller) {
        if !is_there {
            self.close.held = None;
            self.close.out = 0.0;
            self.let_go_close(c);
            return;
        }
        let me = self.card_player();
        self.cards.update(delta);
        let plays = self.cards.holds_any(me);
        let wanted = (self.close.wanted.map(Held::Thing)).or(plays.then_some(Held::Cards));
        let close = &mut self.close;
        if close.held.is_none() && wanted.is_some() {
            close.held = wanted;
            close.time = 0.0;
        }
        // A gesture needs the hands; something else comes when this is gone.
        let holds = has_time && close.held == wanted && !c.is_gesturing();
        close.out = move_toward(close.out, if holds { 1.0 } else { 0.0 }, delta / TAKE_S);
        let Some(held) = close.held else {
            self.let_go_close(c);
            return;
        };
        if close.out <= 0.0 {
            if close.held != wanted {
                close.held = None;
            }
            self.let_go_close(c);
            return;
        }
        close.time += delta;
        let time = close.time;
        if held == Held::Thing(CloseThing::Mirror) && time > ASKS_S {
            close.wanted = None;
        }
        let out = smoothstep(0.0, 1.0, close.out);
        let body = Body::of(c);
        let chin = -0.5 * head_of(c) - BELOW_CHIN;
        let mut looks_at = None;
        match held {
            Held::Thing(CloseThing::Tea) => {
                let saucer = SAUCER.with_y(SAUCER.y.max(chin - CUP_ROOM));
                hold(&with_saucer(saucer, time), &body, out, c);
                self.props
                    .extend(tea(&body, time, out, self.design, saucer, 1.0));
            }
            Held::Thing(CloseThing::Book) => {
                let body = body.lifted((chin - HALF_BOOK - BOOK.y).max(0.0));
                let reads = pose(Activity::Read, time);
                hold(&reads, &body, out, c);
                let is_reading = time % READS_S < READS_S - 2.4;
                looks_at = reads.looks_at.filter(|_| is_reading).map(|at| body.at(at));
                self.props.extend(book(&body, time, out, self.design));
            }
            Held::Thing(CloseThing::Mirror) => {
                let at = mirror_at(time, chin);
                hold(&with_mirror(at), &body, out, c);
                let middle = at.transform_point3(Vec3::ZERO);
                looks_at = (time < LOOKS_S).then(|| body.at(middle));
                self.props.extend(mirror(&body, at, out));
            }
            Held::Cards => {
                let body = body.lifted((chin - HALF_CARDS - CARDS_AT).max(0.0));
                hold(&self.cards.pose_close(time), &body, out, c);
                let looks = time % PLAYS_S < 2.0;
                looks_at = looks.then(|| body.at(super::cards::fan(-1.0)));
                self.props.extend(self.cards.fan(&body, me, 1.0, out));
            }
        }
        self.close.has_hands = true;
        c.watch(looks_at.filter(|_| holds));
    }

    /// What makes a sound within the last `delta` seconds.
    pub(super) fn sound_close(&self, delta: f32) -> Option<FoleySound> {
        let activity = match self.close.held.filter(|_| self.close.out >= 1.0)? {
            Held::Thing(CloseThing::Tea) => Activity::Tea,
            Held::Thing(CloseThing::Book) => Activity::Read,
            Held::Thing(CloseThing::Mirror) => return None,
            Held::Cards => return self.cards.sounds(self.card_player(), delta),
        };
        sound(activity, self.close.time, delta)
    }

    fn let_go_close(&mut self, c: &mut Controller) {
        if std::mem::take(&mut self.close.has_hands) {
            let at = c.rig().position();
            c.rig_mut().set_hand_targets(at, at, 0.0);
            c.rig_mut().set_effort(0.0, 0.0);
            c.watch(None);
        }
    }
}

/// How high its head is, in body heights; as in `closeup.rs`.
fn head_of(c: &Controller) -> f32 {
    let rig = c.rig();
    let eyes = rig.eye_position().y - rig.position().y;
    (2.0 * (1.0 - eyes / rig.height().max(0.01))).clamp(0.1, 0.5)
}

/// There is no table: the left hand carries the saucer from below.
fn with_saucer(saucer: Vec3, time: f32) -> Pose {
    let (right, holds) = around_cup(placed_cup(saucer, time), time);
    let carries = Grip {
        fingers: vec3(-0.45, 0.05, 1.0).normalize(),
        palm: Vec3::Y,
        weight: 1.0,
        curl: 0.2,
    };
    Pose {
        left: saucer + vec3(0.035, -0.024, -0.062),
        right,
        looks_at: None,
        lean: 0.02 + 0.03 * sips(time),
        grips: [Some(holds), Some(carries)],
    }
}

/// Beside its face, its glass towards the eyes. It goes a little around, to see
/// itself from the side as well.
fn mirror_at(time: f32, chin: f32) -> Affine3A {
    let round = (time * 1.35).sin();
    let at = vec3(-0.125 - 0.025 * round, 0.35 * chin + 0.008 * round, 0.2);
    let to_eyes = -at.normalize();
    let turn = Quat::from_rotation_arc(Vec3::NEG_Z, to_eyes);
    Affine3A::from_rotation_translation(turn, at)
}

fn with_mirror(at: Affine3A) -> Pose {
    let handle = at.transform_point3(Vec3::Y * -HANDLE);
    let grip = Grip {
        fingers: vec3(0.35, 0.15, 1.0).normalize(),
        palm: vec3(1.0, 0.0, -0.35).normalize(),
        weight: 1.0,
        curl: 1.0,
    };
    let (left, rests) = in_lap(1.0);
    Pose {
        left,
        right: handle - grip.fingers * PALM.x - grip.palm * PALM.y,
        looks_at: None,
        lean: 0.0,
        grips: [Some(grip), Some(rests)],
    }
}

/// A hand mirror; its glass is on the side of -z.
fn mirror(body: &Body, at: Affine3A, out: f32) -> Vec<Prop> {
    let whole = at * Affine3A::from_scale(Vec3::splat(out));
    let flat = Quat::from_rotation_x(PI * 0.5);
    let disc = |wide: f32, thick: f32, z: f32, color| {
        let at = part(vec3(wide, thick, wide), flat, Vec3::Z * z);
        body.prop(PropShape::Cylinder, whole * at, color)
    };
    let mut props = vec![
        disc(MIRROR, 0.008, 0.0, BRASS),
        disc(MIRROR * 0.9, 0.009, 0.0015, COVER),
        disc(MIRROR * 0.86, 0.002, -0.005, [0.8, 0.9, 0.98, 1.0]),
        body.prop(
            PropShape::Cylinder,
            whole
                * part(
                    vec3(0.012, 0.085, 0.012),
                    Quat::IDENTITY,
                    Vec3::Y * -(HANDLE + 0.002),
                ),
            BRASS,
        ),
        body.prop(
            PropShape::Sphere,
            whole
                * part(
                    Vec3::splat(0.018),
                    Quat::IDENTITY,
                    Vec3::Y * -(HANDLE + 0.045),
                ),
            BRASS,
        ),
    ];
    // A flower on its back.
    for i in 0..5u8 {
        let (sin, cos) = (PI * 0.4 * f32::from(i)).sin_cos();
        let leaf = vec3(sin * 0.015, cos * 0.015, 0.006);
        let size = vec3(0.017, 0.017, 0.004);
        props.push(body.prop(
            PropShape::Sphere,
            whole * part(size, Quat::IDENTITY, leaf),
            CUP,
        ));
    }
    let middle = part(vec3(0.013, 0.013, 0.006), Quat::IDENTITY, Vec3::Z * 0.0065);
    props.push(body.prop(PropShape::Sphere, whole * middle, BRASS));
    props
}

impl Body {
    /// All that is held so much higher.
    fn lifted(self, by: f32) -> Self {
        Self {
            frame: self.frame * Affine3A::from_translation(Vec3::Y * by),
            ..self
        }
    }
}

impl super::cards::Cards {
    fn holds_any(&self, me: CardPlayer) -> bool {
        self.held_by(me) > 0
    }

    /// The right hand has the cards, the left one takes one out now and then.
    fn pose_close(&self, time: f32) -> Pose {
        let (right, holds) = super::cards::holds(-1.0, time);
        let (rest, rests) = in_lap(1.0);
        let [comes, there, leaves, gone] = AT_CARDS_S;
        let since = self.since_own_turn();
        let at_cards = smoothstep(comes, there, since) * (1.0 - smoothstep(leaves, gone, since));
        let takes = Grip {
            fingers: vec3(-0.9, 0.55, 0.3).normalize(),
            palm: vec3(-0.2, -0.1, -1.0).normalize(),
            weight: 1.0,
            curl: 0.35,
        };
        let at = super::cards::fan(-1.0) + vec3(0.1, -0.03, 0.03);
        let (left, grip) = super::blend((rest, rests), (at, takes), at_cards);
        Pose {
            left,
            right,
            looks_at: None,
            lean: 0.0,
            grips: [Some(holds), Some(grip)],
        }
    }
}
