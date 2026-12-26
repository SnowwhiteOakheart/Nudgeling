//! What the figure does for minutes: reads, drinks tea, fishes, types, watches
//! a game with popcorn or plays along (sleeping is in `bedtime.rs`). The
//! daemon says when it starts and ends. Here it sits down (on a window it
//! sits already, on the floor there is a cushion), holds its things and lets
//! go of them while it has something else to do.

use std::f32::consts::PI;

use glam::{Affine3A, Quat, Vec2, Vec3, vec3};
use nudgeling_figure::rig::{BodyState, Prop, PropShape};
use nudgeling_protocol::{Activity, FoleySound, LookTarget};

use crate::controller::Controller;
use crate::foley::passes;
use crate::geom::{lerp, move_toward, smoothstep, to_point};

/// Takes its things out or puts them away within this time (s).
const TAKE_S: f32 = 0.45;
/// The cushion appears a little faster than it sits down (s).
const CUSHION_S: f32 = 0.3;
/// Turned a little to the side, so that the legs are visible.
const FACING: f32 = 0.22;
/// So far it turns to what it watches at the most.
const TURNS_TO: f32 = 0.42;
/// How far the feet of the sitting figure are below its place (body heights).
const FEET_HANG: f32 = 0.1;

const COVER: [f32; 4] = [0.66, 0.26, 0.24, 1.0];
const PAPER: [f32; 4] = [0.97, 0.94, 0.86, 1.0];
const CUP: [f32; 4] = [0.95, 0.96, 0.98, 1.0];
const TEA: [f32; 4] = [0.62, 0.36, 0.14, 1.0];
const ROD: [f32; 4] = [0.66, 0.45, 0.24, 1.0];
const LINE: [f32; 4] = [0.92, 0.94, 0.97, 0.9];
const FLOAT: [f32; 4] = [0.9, 0.22, 0.2, 1.0];
const CUSHION: [f32; 4] = [0.4, 0.35, 0.52, 1.0];

#[derive(Debug, Default)]
pub struct Pastime {
    doing: Option<Activity>,
    /// What it watches, on the desktop.
    watched: Option<Vec2>,
    /// Since it has its things in its hands (s).
    time: f32,
    /// How far they are out, `0.0..=1.0`.
    out: f32,
    /// How large the cushion is, `0.0..=1.0`, and where it lies.
    cushion: f32,
    place: Vec3,
    /// It put the figure onto the cushion.
    is_sitting: bool,
    has_hands: bool,
    /// The cushion lifts the figure.
    is_raised: bool,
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
}

impl Pastime {
    /// Begins with `activity` as soon as the figure has time. Not for sleeping.
    /// `watched`: what it looks at, on the desktop.
    pub fn start(&mut self, activity: Activity, watched: Option<Vec2>, c: &mut Controller) {
        if self.doing != Some(activity) {
            self.stop(c);
            self.time = 0.0;
        }
        self.doing = Some(activity);
        self.watched = watched;
    }

    pub fn stop(&mut self, c: &mut Controller) {
        if self.doing.take().is_some() {
            self.let_go(c);
            self.stand_up(c);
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

    /// Book, cup, rod, laptop, popcorn and cushion.
    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// What makes a sound within the last `delta` seconds.
    #[must_use]
    pub fn sound(&self, delta: f32) -> Option<FoleySound> {
        // Its things are still on their way otherwise.
        let activity = self.doing.filter(|_| self.out >= 1.0)?;
        sound(activity, self.time, delta)
    }

    /// `is_blocked`: the figure plays something else.
    pub fn update(&mut self, delta: f32, is_blocked: bool, c: &mut Controller) {
        self.props.clear();
        if self.doing.is_some() && !is_blocked {
            // It needs its hands.
            c.sit_up();
            if c.leans() {
                c.leave_seat();
            }
        }
        let on_window = c.seated_on().is_some() && !c.is_walking() && c.is_at_rest();
        let has_time = c.visible && !is_blocked && (on_window || c.is_free() && !c.is_walking());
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
        let cushion = if self.is_sitting { 1.0 } else { 0.0 };
        self.cushion = move_toward(self.cushion, cushion, delta / CUSHION_S);
        let share = smoothstep(0.0, 1.0, self.cushion);
        if self.cushion > 0.0 || self.is_raised {
            self.is_raised = self.cushion > 0.0;
            c.offset(Vec3::Y * share * FEET_HANG * c.rig().height());
            self.props.extend(cushion_at(self.place, share, c));
        }
        // A gesture needs the hands.
        let holds = active.is_some() && !c.is_gesturing();
        self.out = move_toward(self.out, if holds { 1.0 } else { 0.0 }, delta / TAKE_S);
        let Some(activity) = active.filter(|_| self.out > 0.0) else {
            self.let_go(c);
            return;
        };
        self.time += delta;
        let body = Body::of(c);
        let pose = pose(activity, self.time);
        let out = smoothstep(0.0, 1.0, self.out);
        self.has_hands = true;
        c.rig_mut()
            .set_hand_targets(body.at(pose.left), body.at(pose.right), out);
        c.rig_mut().set_effort(pose.lean * out, 0.0);
        let looks_at = pose.looks_at.filter(|_| holds && !c.is_talking());
        let looks_at = looks_at.map(|at| c.space.world_to_screen(body.at(at)));
        c.set_look_target(
            looks_at
                .or(self.watched.filter(|_| !c.is_talking()))
                .map_or(LookTarget::Cursor, |at| LookTarget::Screen {
                    point: to_point(at),
                }),
        );
        match activity {
            Activity::Read => self.props.extend(book(&body, self.time, out)),
            Activity::Tea => self.props.extend(tea(&body, self.time, out)),
            Activity::Fish => {
                let floor = self.is_sitting.then_some(self.place.y);
                self.props.extend(rod(&body, self.time, out, floor));
            }
            Activity::Work => self.props.extend(laptop(&body, self.time, out)),
            Activity::Watch => {
                // One shrinks away before the other grows.
                let pad = pads(self.time) * 2.0 - 1.0;
                if pad < 0.0 {
                    self.props.extend(popcorn(&body, self.time, out * -pad));
                } else if pad > 0.0 {
                    self.props.extend(gamepad(&body, self.time, out * pad));
                }
            }
            Activity::Sleep => {}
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
        Activity::Read => passes(PAGE_S, PAGE_S - TURN_S).then_some(FoleySound::Page),
        // Up from the saucer and back on it.
        Activity::Tea => (passes(SIP_S, 4.5) || passes(SIP_S, 7.4)).then_some(FoleySound::Cup),
        Activity::Fish => passes(BITE_S, BITE_S - PULL_S).then_some(FoleySound::Splash),
        Activity::Work => {
            // Every time a hand comes down; some keys are not heard, or it
            // would sound like a machine.
            let tap = PI / TAPS;
            let is_heard = ((time / tap).floor() * 2.4).sin() > -0.4;
            (time % THINKS_S < 7.0 && passes(tap, 0.0) && is_heard).then_some(FoleySound::Key)
        }
        Activity::Watch | Activity::Sleep => None,
    }
}

fn pose(activity: Activity, time: f32) -> Pose {
    match activity {
        Activity::Read => {
            let book = book_at();
            Pose {
                left: book.transform_point3(vec3(0.07, -0.05, 0.012)),
                right: book.transform_point3(vec3(-0.07, -0.05, 0.012)),
                // The eyes do the rest of the way.
                looks_at: Some(BOOK + Vec3::Y * 0.07),
                lean: 0.1,
            }
        }
        Activity::Tea => {
            let cup = cup_at(time);
            Pose {
                left: SAUCER - Vec3::Y * 0.022,
                right: cup.transform_point3(vec3(-0.034, -0.005, 0.0)),
                // The mouth meets the cup.
                looks_at: (sips(time) > 0.0).then_some(Vec3::Z),
                lean: 0.0,
            }
        }
        Activity::Work => {
            let base = laptop_at();
            // The hands take turns; now and then it stops and thinks.
            let types = 1.0 - smoothstep(7.0, 7.4, time % THINKS_S);
            let tap = |phase: f32| 0.012 * types * ((time * TAPS + phase).sin().max(0.0));
            let slide = |phase: f32| 0.018 * types * (time * 2.3 + phase).sin();
            Pose {
                left: base.transform_point3(vec3(0.05 + slide(0.0), 0.026 + tap(0.0), -0.018)),
                right: base.transform_point3(vec3(-0.05 + slide(1.4), 0.026 + tap(PI), -0.018)),
                looks_at: Some(LAPTOP + vec3(0.0, 0.1, 0.1)),
                lean: 0.12,
            }
        }
        Activity::Watch => Pose {
            left: (BUCKET + vec3(0.045, -0.01, -0.005)).lerp(grip_at(time, 1.0), pads(time)),
            right: snack_at(time).lerp(grip_at(time, -1.0), pads(time)),
            // The mouth meets the hand; else it looks at the game.
            looks_at: (bites(time) > 0.0).then_some(Vec3::Z),
            lean: 0.03 + 0.2 * thrill(time),
        },
        Activity::Fish | Activity::Sleep => Pose {
            left: GRIP,
            right: GRIP - ROD_WAY.normalize() * 0.08,
            looks_at: Some(rod_tip(time) - Vec3::Y * 0.3),
            lean: 0.12,
        },
    }
}

// --- Book ---------------------------------------------------------------------

const BOOK: Vec3 = vec3(0.0, -0.23, 0.23);
/// Turns a page this often, and takes this long (s).
const PAGE_S: f32 = 9.0;
const TURN_S: f32 = 0.9;
/// How far the covers are bent towards the reader.
const BEND: f32 = 0.3;

/// The open book lies in its xy plane, the reader is on the side of -z.
fn book_at() -> Affine3A {
    part(Vec3::ONE, Quat::from_rotation_x(0.75), BOOK)
}

fn book(body: &Body, time: f32, out: f32) -> Vec<Prop> {
    let whole = book_at() * Affine3A::from_scale(Vec3::splat(out));
    let leaf = |angle: f32, size: Vec3, lift: f32, color| {
        let half = part(size, Quat::IDENTITY, vec3(size.x * 0.5, 0.0, 0.0));
        let turned = part(Vec3::ONE, Quat::from_rotation_y(angle), Vec3::Z * -lift);
        body.prop(PropShape::Cube, whole * turned * half, color)
    };
    let mut props = Vec::with_capacity(5);
    for angle in [BEND, PI - BEND] {
        props.push(leaf(angle, vec3(0.088, 0.13, 0.005), 0.0, COVER));
        props.push(leaf(angle, vec3(0.081, 0.12, 0.009), 0.005, PAPER));
    }
    let turning = (time % PAGE_S - (PAGE_S - TURN_S)) / TURN_S;
    if turning > 0.0 {
        let angle = lerp(BEND, PI - BEND, smoothstep(0.0, 1.0, turning));
        props.push(leaf(angle, vec3(0.08, 0.118, 0.001), 0.008, PAPER));
    }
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

fn cup_at(time: f32) -> Affine3A {
    let t = time % SIP_S;
    let up = sips(time);
    let tilt = 0.65 * smoothstep(5.2, 5.8, t) * (1.0 - smoothstep(6.3, 6.8, t));
    part(
        Vec3::ONE,
        Quat::from_rotation_x(-tilt),
        (SAUCER + Vec3::Y * 0.026).lerp(MOUTH, up),
    )
}

fn tea(body: &Body, time: f32, out: f32) -> Vec<Prop> {
    let grown = Affine3A::from_scale(Vec3::splat(out));
    let cup = cup_at(time) * grown;
    let round = |whole: Affine3A, size: Vec3, y: f32, color| {
        let at = part(size, Quat::IDENTITY, Vec3::Y * y);
        body.prop(PropShape::Cylinder, whole * at, color)
    };
    let saucer = part(Vec3::ONE, Quat::IDENTITY, SAUCER) * grown;
    let handle = (0..=8_u8).map(|i| {
        let (sin, cos) = (PI * f32::from(i) / 8.0).sin_cos();
        cup.transform_point3(vec3(-0.024 - 0.014 * sin, 0.012 * cos, 0.0))
    });
    let mut props = vec![
        round(saucer, vec3(0.085, 0.005, 0.085), 0.0, CUP),
        round(cup, vec3(0.05, 0.044, 0.05), 0.0, CUP),
        round(cup, vec3(0.043, 0.002, 0.043), 0.0222, TEA),
        body.tube(handle, 0.003, CUP),
    ];
    // Steam while the cup stands.
    for puff in 0..3_u8 {
        let age = (time * 0.4 + f32::from(puff) / 3.0).fract();
        let at = SAUCER + vec3(0.008 * (age * 9.0).sin(), 0.055 + 0.07 * age, 0.0);
        let size = Vec3::splat(0.012 + 0.016 * age);
        let still = 1.0 - smoothstep(4.2, 4.6, time % SIP_S);
        let alpha = 0.22 * (age * PI).sin() * still * out;
        if alpha > 0.01 {
            let steam = [1.0, 1.0, 1.0, alpha];
            props.push(body.prop(PropShape::Sphere, part(size, Quat::IDENTITY, at), steam));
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
const CASE: [f32; 4] = [0.72, 0.74, 0.79, 1.0];
const KEYS: [f32; 4] = [0.22, 0.23, 0.28, 1.0];
const SCREEN: [f32; 4] = [0.62, 0.84, 1.0, 1.0];
const TEXT: [f32; 4] = [0.2, 0.33, 0.55, 1.0];

/// Its keyboard lies in the xz plane, the reader is on the side of -z.
fn laptop_at() -> Affine3A {
    part(Vec3::ONE, Quat::from_rotation_x(-0.12), LAPTOP)
}

fn laptop(body: &Body, time: f32, out: f32) -> Vec<Prop> {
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
        base(vec3(0.2, 0.008, 0.132), Vec3::ZERO, CASE),
        base(vec3(0.172, 0.003, 0.066), vec3(0.0, 0.004, 0.018), KEYS),
        base(vec3(0.05, 0.002, 0.03), vec3(0.0, 0.0045, -0.042), KEYS),
        cube(lid, vec3(0.2, 0.13, 0.005), vec3(0.0, 0.065, 0.0), CASE),
        cube(
            lid,
            vec3(0.184, 0.112, 0.002),
            vec3(0.0, 0.066, -0.003),
            SCREEN,
        ),
    ];
    // Lines of text grow while it types.
    let written = (time * 0.55) % 5.0;
    for line in 0..5_u8 {
        let done = (written - f32::from(line)).clamp(0.0, 1.0);
        if done > 0.02 {
            let long = 0.13 * done * (0.65 + 0.35 * f32::from(line * 3 % 5) / 4.0);
            let at = vec3(0.075 - long * 0.5, 0.106 - 0.019 * f32::from(line), -0.0045);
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

/// How far the hand is on its way from the bucket to the mouth.
fn bites(time: f32) -> f32 {
    if thrill(time) > 0.0 || pads(time) > 0.0 {
        return 0.0;
    }
    let t = time % THRILL_S % SNACK_S;
    smoothstep(1.6, 2.4, t) * (1.0 - smoothstep(2.8, 3.5, t))
}

fn snack_at(time: f32) -> Vec3 {
    // Rummages a little before it takes some.
    let t = time % THRILL_S % SNACK_S;
    let digs = smoothstep(0.4, 0.7, t) * (1.0 - smoothstep(1.4, 1.6, t)) * (1.0 - thrill(time));
    let rim = BUCKET + vec3(-0.03, BUCKET_HIGH * 0.5 + 0.03, 0.0);
    let dug = rim + vec3(0.012 * (t * 9.0).sin(), -0.014, 0.0) * digs;
    dug.lerp(MOUTH, bites(time))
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
        props.push(corn(at, 0.027 * out));
    }
    // In its fingers until it is in the mouth.
    let t = time % THRILL_S % SNACK_S;
    if thrill(time) <= 0.0 && pads(time) <= 0.0 && (1.5..2.7).contains(&t) {
        props.push(corn(snack_at(time) + vec3(0.012, 0.012, 0.01), 0.022 * out));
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

/// The hand on its left (1) or right (-1) end.
fn grip_at(time: f32, side: f32) -> Vec3 {
    let press = 0.003 * (time * 13.0 + side).sin().max(0.0);
    pad_at(time).transform_point3(vec3(0.062 * side, -0.004 - press, -0.03))
}

fn gamepad(body: &Body, time: f32, out: f32) -> Vec<Prop> {
    let whole = pad_at(time) * Affine3A::from_scale(Vec3::splat(out));
    let solid = |shape: PropShape, size: Vec3, at: Vec3, color| {
        body.prop(shape, whole * part(size, Quat::IDENTITY, at), color)
    };
    let mut props = vec![
        solid(
            PropShape::Cube,
            vec3(0.1, 0.022, 0.05),
            Vec3::ZERO,
            PAD_CASE,
        ),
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
            PAD_CASE,
        ));
        let handle = [
            vec3(0.052, 0.0, -0.01),
            vec3(0.062, -0.008, -0.036),
            vec3(0.066, -0.018, -0.058),
        ]
        .map(|p| whole.transform_point3(p * vec3(side, 1.0, 1.0)));
        props.push(body.tube(handle, 0.0125 * PAD_SIZE * out, PAD_DARK));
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

// --- Rod ----------------------------------------------------------------------

const GRIP: Vec3 = vec3(0.09, -0.33, 0.18);
/// From the grip to the tip.
const ROD_WAY: Vec3 = vec3(0.62, 0.3, 0.1);
/// Something bites this often, and pulls this long (s).
const BITE_S: f32 = 19.0;
const PULL_S: f32 = 2.2;
const LINE_LENGTH: f32 = 0.78;

/// How strongly something pulls right now.
fn bite(time: f32) -> f32 {
    let t = time % BITE_S - (BITE_S - PULL_S);
    if t < 0.0 {
        return 0.0;
    }
    (t / PULL_S * PI).sin() * (0.6 + 0.4 * (t * 17.0).sin())
}

fn rod_tip(time: f32) -> Vec3 {
    GRIP + ROD_WAY - Vec3::Y * (0.04 * bite(time) + 0.004 * (time * 1.3).sin())
}

/// `floor`: the line ends above it (world height).
fn rod(body: &Body, time: f32, out: f32, floor: Option<f32>) -> Vec<Prop> {
    let end = GRIP - ROD_WAY.normalize() * 0.12;
    let tip = end.lerp(rod_tip(time), out);
    // It bends a little under its own weight.
    let bow = |share: f32| end.lerp(tip, share) + Vec3::Y * 0.05 * out * (share * PI).sin();
    let stick = (0..=10_u8).map(|i| bow(f32::from(i) / 10.0));
    let mut length = LINE_LENGTH;
    if let Some(floor) = floor {
        length = length.min((body.at(tip).y - floor) / body.height - 0.03);
    }
    let sway = vec3(0.012 * (time * 0.9).sin(), 0.0, 0.0);
    let drop = length.max(0.05) * out + 0.02 * bite(time);
    let float = tip + sway - Vec3::Y * drop;
    let line = [tip, tip.lerp(float, 0.5) + sway * 0.3, float];
    let ball = |y: f32, color| {
        let at = float + Vec3::Y * y;
        let size = vec3(0.024, 0.02, 0.024) * out;
        body.prop(PropShape::Sphere, part(size, Quat::IDENTITY, at), color)
    };
    vec![
        body.tube(stick, 0.005, ROD),
        body.tube(line, 0.0014, LINE),
        ball(0.0, FLOAT),
        ball(0.007, CUP),
    ]
}

// --- Cushion --------------------------------------------------------------------

/// A pouf on the floor, as high as the figure sits.
fn cushion_at(place: Vec3, share: f32, c: &Controller) -> [Prop; 2] {
    let (height, seat) = (c.rig().height(), c.rig().seat_height());
    let high = (seat + FEET_HANG * height) * 0.84 * share;
    let wide = height * 0.27 * share;
    let place = place - Vec3::Z * height * 0.04;
    let prop = |shape, size: Vec3, y: f32| Prop {
        shape,
        transform: part(size, Quat::IDENTITY, place + Vec3::Y * y),
        color: CUSHION,
    };
    [
        prop(PropShape::Cylinder, vec3(wide, high, wide), high * 0.5),
        prop(
            PropShape::Sphere,
            vec3(wide, height * 0.08 * share, wide),
            high,
        ),
    ]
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
            assert!(p.props().len() > 2, "more than the cushion");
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
        assert!(p.props().len() > 2);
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
    fn a_page_goes_over_and_a_fish_bites() {
        assert!(bite(1.0).abs() < 1e-6);
        assert!(bite(BITE_S - PULL_S * 0.5).abs() > 0.1);
        let cup = |t: f32| cup_at(t).translation.y;
        assert!(cup(6.0) > cup(1.0) + 0.15);
    }
}
