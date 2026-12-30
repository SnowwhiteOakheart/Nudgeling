//! Dances to a beat: steps, hips, chest and arms as a function of the beats.
//! Every move is eight beats long and flows into the next one. Works with
//! directions and body sizes only, so it fits every figure.

use std::f32::consts::{PI, TAU};

use glam::{Vec3, vec3};

use crate::ease::{lerp, lerp_angle, smoothstep};
use crate::fingers::{CURVED, Curls, FIST, OPEN, POINTING, SOFT};

/// Beats of one move.
pub const MOVE_BEATS: f32 = 8.0;
/// Beats in which a move flows into the next one.
const FLOWS: f32 = 1.0;
/// Music that is faster is danced at half its speed (beats per second).
const TOO_FAST: f32 = 2.6;

/// The beat to dance to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// Beats since the music began; whole numbers are on the beat.
    pub beats: f32,
    pub per_second: f32,
}

impl Beat {
    /// Without music.
    pub const OWN: f32 = 1.95;

    /// The same, slow enough to be danced.
    #[must_use]
    pub fn danced(self) -> Self {
        if self.per_second > TOO_FAST {
            Self {
                beats: self.beats * 0.5,
                per_second: self.per_second * 0.5,
            }
        } else {
            self
        }
    }
}

/// A foot, from where it rests.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Foot {
    /// Body heights, to its left, up and ahead.
    pub(crate) at: Vec3,
    /// Toes to its left (radians).
    pub(crate) yaw: f32,
    /// The heel is up by this angle, the ball stays.
    pub(crate) heel: f32,
}

/// An arm. x points away from the body, so that both sides look alike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Arm {
    /// The wrist from the shoulder, in arm lengths, as the chest is turned.
    pub(crate) at: Vec3,
    /// 1 = x counts from the middle of the body.
    pub(crate) mid: f32,
    pub(crate) fingers: Vec3,
    pub(crate) palm: Vec3,
    /// Where the elbow points.
    pub(crate) elbow: Vec3,
    pub(crate) curls: Curls,
}

impl Arm {
    const fn new(at: Vec3, fingers: Vec3, palm: Vec3, elbow: Vec3, curls: Curls) -> Self {
        Self {
            at,
            mid: 0.0,
            fingers,
            palm,
            elbow,
            curls,
        }
    }

    const fn centered(mut self) -> Self {
        self.mid = 1.0;
        self
    }

    fn by(mut self, way: Vec3) -> Self {
        self.at += way;
        self
    }

    fn to(self, other: Self, share: f32) -> Self {
        Self {
            at: self.at.lerp(other.at, share),
            mid: lerp(self.mid, other.mid, share),
            fingers: turned(self.fingers, other.fingers, share),
            palm: turned(self.palm, other.palm, share),
            elbow: turned(self.elbow, other.elbow, share),
            curls: std::array::from_fn(|i| lerp(self.curls[i], other.curls[i], share)),
        }
    }
}

/// Never through zero, where it would point nowhere.
fn turned(from: Vec3, to: Vec3, share: f32) -> Vec3 {
    let (from, to) = (from.normalize_or(Vec3::Z), to.normalize_or(Vec3::Z));
    let around = 4.0 * share * (1.0 - share) * 0.2;
    (from.lerp(to, share) + vec3(0.3, 0.2, 1.0) * around).normalize_or(to)
}

const DOWN_BACK: Vec3 = vec3(0.55, -0.45, -0.7);
const OUTWARDS: Vec3 = vec3(1.0, -0.25, -0.3);

/// Elbows bent, hands in front of the waist.
const BENT: Arm = Arm::new(
    vec3(0.2, -0.45, 0.52),
    vec3(-0.35, 0.35, 1.0),
    vec3(-1.0, -0.2, 0.0),
    DOWN_BACK,
    SOFT,
);
/// Swung out low to the side.
const AWAY: Arm = Arm::new(
    vec3(0.66, -0.58, 0.16),
    vec3(0.9, -0.35, 0.3),
    vec3(0.0, -1.0, 0.1),
    DOWN_BACK,
    OPEN,
);
/// Across in front of the belly.
const ACROSS: Arm = Arm::new(
    vec3(-0.18, -0.4, 0.55),
    vec3(-1.0, 0.1, 0.35),
    vec3(0.0, -0.6, -0.8),
    DOWN_BACK,
    SOFT,
);
const ON_HIP: Arm = Arm::new(
    vec3(0.24, -0.7, 0.08),
    vec3(-0.75, -0.5, 0.45),
    vec3(-0.6, 0.2, -0.75),
    vec3(1.0, 0.0, -0.45),
    CURVED,
);
const UP: Arm = Arm::new(
    vec3(0.2, 0.86, 0.12),
    vec3(0.0, 1.0, 0.1),
    vec3(-0.35, 0.0, 1.0),
    OUTWARDS,
    OPEN,
);
const OUT: Arm = Arm::new(
    vec3(0.9, 0.02, 0.16),
    vec3(1.0, 0.12, 0.15),
    vec3(0.0, -1.0, 0.1),
    vec3(0.1, -1.0, -0.5),
    OPEN,
);
/// Diagonally up to the side and to the viewer.
const POINTS: Arm = Arm::new(
    vec3(0.58, 0.55, 0.5),
    vec3(0.55, 0.65, 0.5),
    vec3(0.2, -0.6, 0.75),
    vec3(0.6, -1.0, 0.0),
    POINTING,
);
/// Paws beside the chin.
const PAWS: Arm = Arm::new(
    vec3(0.24, 0.12, 0.42),
    vec3(-0.05, 1.0, 0.35),
    vec3(0.0, -0.35, 1.0),
    vec3(0.6, -1.0, 0.0),
    [0.5, 0.55, 0.6, 0.6, 0.65],
)
.centered();
/// Hands beside the top of the head.
const EARS: Arm = Arm::new(
    vec3(0.44, 0.66, 0.1),
    vec3(-0.1, 1.0, 0.0),
    vec3(0.0, 0.0, 1.0),
    OUTWARDS,
    OPEN,
)
.centered();
const CLAPS: Arm = Arm::new(
    vec3(0.09, -0.12, 0.58),
    vec3(-0.12, 0.75, 0.75),
    vec3(-1.0, 0.0, 0.0),
    vec3(0.8, -0.8, 0.0),
    OPEN,
)
.centered();

/// The whole body at one moment. Angles are pitch (ahead), yaw (to its left)
/// and roll (its left side up), of hips and chest against the upright body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Posed {
    /// Body heights.
    pub(crate) hips: Vec3,
    pub(crate) hips_turn: Vec3,
    pub(crate) chest: Vec3,
    pub(crate) head: Vec3,
    /// Right and left.
    pub(crate) feet: [Foot; 2],
    pub(crate) arms: [Arm; 2],
    /// Of everything around the vertical axis.
    pub(crate) turn: f32,
}

impl Posed {
    const fn new(right: Arm, left: Arm) -> Self {
        Self {
            hips: Vec3::ZERO,
            hips_turn: Vec3::ZERO,
            chest: Vec3::ZERO,
            head: Vec3::ZERO,
            feet: [
                Foot {
                    at: Vec3::ZERO,
                    yaw: 0.0,
                    heel: 0.0,
                },
                Foot {
                    at: Vec3::ZERO,
                    yaw: 0.0,
                    heel: 0.0,
                },
            ],
            arms: [right, left],
            turn: 0.0,
        }
    }

    /// Upright with both feet where they rest; the arms are not meant.
    pub(crate) const fn still() -> Self {
        Self::new(BENT, BENT)
    }

    fn mirrored(self) -> Self {
        let turn = |v: Vec3| vec3(v.x, -v.y, -v.z);
        let foot = |f: Foot| Foot {
            at: vec3(-f.at.x, f.at.y, f.at.z),
            yaw: -f.yaw,
            heel: f.heel,
        };
        Self {
            hips: vec3(-self.hips.x, self.hips.y, self.hips.z),
            hips_turn: turn(self.hips_turn),
            chest: turn(self.chest),
            head: turn(self.head),
            feet: [foot(self.feet[1]), foot(self.feet[0])],
            arms: [self.arms[1], self.arms[0]],
            turn: -self.turn,
        }
    }

    /// Partly the other one, in place.
    pub(crate) fn toward(self, other: Self, share: f32) -> Self {
        Self {
            feet: std::array::from_fn(|i| {
                let (a, b) = (self.feet[i], other.feet[i]);
                Foot {
                    at: a.at.lerp(b.at, share),
                    yaw: lerp(a.yaw, b.yaw, share),
                    heel: lerp(a.heel, b.heel, share),
                }
            }),
            hips: self.hips.lerp(other.hips, share),
            hips_turn: self.hips_turn.lerp(other.hips_turn, share),
            chest: self.chest.lerp(other.chest, share),
            head: self.head.lerp(other.head, share),
            ..self
        }
    }

    /// On the way to another move the feet go there one after the other,
    /// instead of sliding.
    fn to(self, other: Self, share: f32) -> Self {
        let even = smoothstep(0.0, 1.0, share);
        let foot = |i: usize| {
            let (a, b) = (self.feet[i], other.feet[i]);
            let begins = 0.5 * i as f32;
            let own = smoothstep(begins, begins + 0.5, share);
            let way = (b.at - a.at).with_y(0.0).length();
            let lift = (way * 0.6).min(0.03) * (PI * own).sin();
            Foot {
                at: a.at.lerp(b.at, own) + Vec3::Y * lift,
                yaw: lerp(a.yaw, b.yaw, own),
                heel: lerp(a.heel, b.heel, own),
            }
        };
        Self {
            hips: self.hips.lerp(other.hips, even),
            hips_turn: self.hips_turn.lerp(other.hips_turn, even),
            chest: self.chest.lerp(other.chest, even),
            head: self.head.lerp(other.head, even),
            feet: [foot(0), foot(1)],
            arms: std::array::from_fn(|i| self.arms[i].to(other.arms[i], even)),
            turn: lerp_angle(self.turn, other.turn, even),
        }
    }
}

type Move = fn(f32) -> Posed;

const MOVES: [Move; 12] = [
    step_touch,
    points,
    sway_hips,
    paws,
    twist,
    claps,
    spins,
    arms_up,
    rolls_hands,
    kicks,
    wave,
    ears,
];
/// What can be danced on a seat.
const SEATED: [Move; 5] = [paws, claps, arms_up, wave, ears];

/// How it stands `beats` after the music began. `seed`: which moves follow
/// each other.
pub(crate) fn pose(beats: f32, seed: u32, is_seated: bool) -> Posed {
    let beats = beats.max(0.0);
    let number = (beats / MOVE_BEATS).floor();
    let beat = beats - number * MOVE_BEATS;
    let number = number as u32;
    let now = one(number, seed, is_seated, beat);
    let share = (beat - (MOVE_BEATS - FLOWS)) / FLOWS;
    if share <= 0.0 {
        return now;
    }
    // The next one has already begun, a beat before its first.
    let next = one(number + 1, seed, is_seated, beat - MOVE_BEATS);
    now.to(next, share)
}

fn one(number: u32, seed: u32, is_seated: bool, beat: f32) -> Posed {
    let moves: &[Move] = if is_seated { &SEATED } else { &MOVES };
    let count = moves.len() as u32;
    // Walks through all of them in steps that share no divisor with their
    // number: none comes twice before all others had their turn.
    let stride = if is_seated {
        [1, 2, 3, 4]
    } else {
        [1, 5, 7, 11]
    }[(seed / count % 4) as usize];
    let index = (seed % count + number % count * stride) % count;
    let posed = moves[index as usize](beat);
    // The other way round the next time it comes.
    let is_mirrored = (number / count + seed / 7 + index).is_multiple_of(2);
    if is_mirrored { posed.mirrored() } else { posed }
}

/// 1 on every beat, 0 between them.
fn pulse(beat: f32) -> f32 {
    0.5 + 0.5 * (TAU * beat).cos()
}

/// 1 and -1 in turn, a new one every `every` beats. It gets there on the beat,
/// goes a little too far and then holds.
fn turns(beat: f32, every: f32) -> f32 {
    let at = beat / every;
    let side = |n: f32| if n.rem_euclid(2.0) < 1.0 { 1.0 } else { -1.0 };
    let (n, rest) = (at.floor(), at.fract());
    let rest = if rest < 0.0 { rest + 1.0 } else { rest };
    let moves = (0.55 / every).min(0.6);
    let next = smoothstep(1.0 - moves, 1.0, rest);
    let since = rest * every;
    // Swings out just after the beat.
    let more = 1.0 + 0.16 * (PI * (since / 0.45).min(1.0)).sin();
    lerp(side(n) * more, side(n + 1.0), next)
}

/// Where a foot is that lands at these places on these beats (of four):
/// beat, x, z. Until half a beat before the next one it stands.
fn steps(beat: f32, lands: &[(f32, f32, f32)]) -> Vec3 {
    let beat = beat.rem_euclid(4.0);
    let mut last = lands[lands.len() - 1];
    last.0 -= 4.0;
    let mut first = lands[0];
    first.0 += 4.0;
    let mut from = last;
    for to in lands.iter().copied().chain([first]) {
        if beat < to.0 {
            let share = smoothstep(to.0 - 0.6, to.0, beat);
            let way = vec3(to.1 - from.1, 0.0, to.2 - from.2);
            let lift = 0.028 * (PI * share).sin();
            return vec3(from.1, lift, from.2) + way * share;
        }
        from = to;
    }
    vec3(from.1, 0.0, from.2)
}

/// Knees give way on the beat.
fn bounce(beat: f32, depth: f32) -> f32 {
    -0.012 - depth * pulse(beat).powf(1.4)
}

fn step_touch(b: f32) -> Posed {
    let side = turns(b, 2.0);
    let mut p = Posed::new(BENT, BENT);
    p.hips = vec3(0.045 * side, bounce(b, 0.022), 0.0);
    p.hips_turn = vec3(0.02, 0.14 * side, -0.07 * side);
    p.chest = vec3(0.04, -0.2 * side, 0.08 * side);
    p.head = vec3(0.03 * pulse(b), 0.0, -0.1 * side);
    // It lies on one foot while the other one comes after it.
    let touches = |from: f32| {
        let at = (b - from).rem_euclid(4.0);
        smoothstep(0.7, 1.0, at) * (1.0 - smoothstep(1.4, 1.7, at))
    };
    p.feet[1] = Foot {
        at: steps(b, &[(0.0, 0.075, 0.0), (3.0, -0.045, 0.02)]),
        yaw: 0.15,
        heel: 0.55 * touches(2.0),
    };
    p.feet[0] = Foot {
        at: steps(b, &[(1.0, 0.045, 0.02), (2.0, -0.075, 0.0)]),
        yaw: -0.15,
        heel: 0.55 * touches(0.0),
    };
    let left = 0.5 + 0.5 * side;
    let lift = Vec3::Y * 0.06 * pulse(b + 0.5);
    p.arms[1] = ACROSS.to(AWAY, left).by(lift);
    p.arms[0] = AWAY.to(ACROSS, left).by(lift);
    p
}

fn points(b: f32) -> Posed {
    let side = turns(b, 2.0);
    let left = (0.5 + 0.5 * side).clamp(0.0, 1.0);
    let mut p = Posed::new(ON_HIP.to(POINTS, 1.0 - left), ON_HIP.to(POINTS, left));
    p.hips = vec3(-0.04 * side, bounce(b, 0.016), 0.0);
    p.hips_turn = vec3(0.0, -0.1 * side, 0.12 * side);
    p.chest = vec3(-0.05, 0.16 * side, 0.1 * side);
    p.head = vec3(0.02, 0.05 * side, 0.12 * side);
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        foot.at.x = 0.022 * own;
        foot.yaw = 0.2 * own;
        // The free leg is on its toes, the knee goes in.
        let free = (0.5 + 0.5 * side * own).clamp(0.0, 1.0);
        foot.heel = 0.6 * free;
        foot.yaw -= 0.35 * free * own;
        foot.at.z = 0.02 * free;
    }
    let beats = 0.05 * pulse(b);
    p.arms[0].at.y -= beats;
    p.arms[1].at.y -= beats;
    p
}

fn sway_hips(b: f32) -> Posed {
    let side = turns(b, 1.0);
    let raised = smoothstep(3.4, 4.0, b) * (1.0 - smoothstep(7.4, 8.0, b));
    let wave = Vec3::X * 0.12 * (PI * b).sin();
    let up = UP.by(wave);
    let mut p = Posed::new(up.to(ON_HIP, raised), ON_HIP.to(up, raised));
    p.hips = vec3(0.045 * side, -0.02 - 0.006 * pulse(b), 0.0);
    p.hips_turn = vec3(0.0, 0.1 * side, 0.17 * side);
    p.chest = vec3(-0.02, -0.06 * side, -0.1 * side);
    p.head = vec3(0.0, 0.0, 0.08 * side);
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        foot.at.x = 0.03 * own;
        foot.yaw = 0.2 * own;
        foot.heel = 0.4 * (-0.5 * side * own + 0.5).clamp(0.0, 1.0);
    }
    p
}

fn paws(b: f32) -> Posed {
    let side = turns(b, 2.0);
    let flick = pulse(b).powi(2);
    let paw = |own: f32| {
        let mut arm = PAWS.by(vec3(
            0.0,
            0.05 * side * own - 0.05 * flick,
            0.03 * side * own,
        ));
        arm.fingers.z += 0.7 * flick;
        arm
    };
    let mut p = Posed::new(paw(-1.0), paw(1.0));
    p.hips = vec3(0.04 * side, bounce(b, 0.018), 0.0);
    p.hips_turn = vec3(0.03, 0.12 * side, -0.05 * side);
    p.chest = vec3(0.03, 0.08 * side, 0.09 * side);
    p.head = vec3(0.0, 0.0, 0.2 * side);
    // The free foot goes up behind it.
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        let free = (-side * own).clamp(0.0, 1.0);
        foot.at = vec3(0.01 * own, 0.1 * free, -0.12 * free);
        foot.heel = 1.0 * free;
        foot.yaw = -0.05 * own;
    }
    p
}

fn twist(b: f32) -> Posed {
    let way = (PI * b).sin();
    let deep = 0.5 - 0.5 * (TAU * b / 8.0).cos();
    let swing = |own: f32| {
        let mut arm = BENT.by(vec3(-0.12 * way * own, 0.06, 0.2 * way * own));
        arm.curls = FIST;
        arm
    };
    let mut p = Posed::new(swing(-1.0), swing(1.0));
    p.hips = vec3(0.012 * way, -0.022 - 0.05 * deep, -0.02 * deep);
    p.hips_turn = vec3(0.1 * deep, 0.4 * way, 0.04 * way);
    p.chest = vec3(0.05 + 0.12 * deep, -0.32 * way, -0.05 * way);
    p.head = vec3(-0.05 * deep, 0.0, -0.08 * way);
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        foot.at.x = 0.02 * own;
        foot.yaw = 0.12 * own + 0.45 * way;
        foot.heel = 0.18 + 0.2 * way.abs();
    }
    p
}

fn claps(b: f32) -> Posed {
    let mut p = step_touch(b);
    // On the second and the fourth beat, once to each side.
    let near = pulse((b + 1.0) / 2.0).powi(3);
    let side = turns(b, 2.0);
    let clap = |own: f32| {
        CLAPS.by(vec3(
            0.34 * (1.0 - near) + 0.16 * side * own,
            0.2 * near - 0.08,
            0.0,
        ))
    };
    p.arms = [clap(-1.0), clap(1.0)];
    p.chest = vec3(0.03, 0.12 * side, 0.05 * side);
    p.head = vec3(0.05 * near, 0.0, 0.1 * side);
    p
}

fn spins(b: f32) -> Posed {
    let turn = smoothstep(1.6, 3.9, b);
    let is_turning = (PI * turn).sin();
    let mut p = points((b - 4.0).max(0.0));
    let winds = smoothstep(0.0, 1.5, b) * (1.0 - smoothstep(1.5, 2.1, b));
    let before = 1.0 - smoothstep(3.3, 4.0, b);
    let low = OUT.by(vec3(-0.1, -0.22, 0.0));
    let mut way = Posed::new(low.to(ACROSS, winds), low);
    way.hips = vec3(0.0, -0.014 - 0.03 * winds, 0.0);
    way.chest = vec3(0.0, 0.35 * -winds, 0.0);
    way.hips_turn = vec3(0.0, 0.15 * -winds, 0.0);
    // Drawn in it turns faster.
    let close = 0.35 * is_turning;
    way.arms[0] = way.arms[0].to(BENT, close);
    way.arms[1] = way.arms[1].to(BENT, close);
    for (i, foot) in way.feet.iter_mut().enumerate() {
        let own = if i == 1 { 1.0 } else { -1.0 };
        // Small steps on its toes.
        let phase = turn * 3.0 * PI + if i == 1 { PI } else { 0.0 };
        foot.at = vec3(
            -0.018 * own * is_turning,
            0.02 * phase.sin().max(0.0) * is_turning,
            0.0,
        );
        foot.heel = 0.5 * is_turning;
        foot.yaw = 0.12 * own;
    }
    p = if before >= 1.0 {
        way
    } else {
        way.to(p, 1.0 - before)
    };
    p.turn = TAU * turn;
    p
}

fn arms_up(b: f32) -> Posed {
    let sway = (PI * b / 2.0).cos();
    let mut p = step_touch(b);
    let arm = |own: f32| {
        let mut arm = UP.by(vec3(0.3 * sway * own, -0.06 * pulse(b), 0.0));
        arm.fingers = vec3(0.5 * sway * own, 1.0, 0.1);
        arm
    };
    p.arms = [arm(-1.0), arm(1.0)];
    p.chest = vec3(-0.06, 0.05 * sway, -0.13 * sway);
    p.hips_turn = vec3(0.0, 0.05 * sway, 0.09 * sway);
    p.head = vec3(-0.04, 0.0, -0.12 * sway);
    p
}

fn rolls_hands(b: f32) -> Posed {
    let deep = 0.5 - 0.5 * (TAU * b / 8.0).cos();
    let side = turns(b, 1.0);
    let hand = |phase: f32| {
        let at = TAU * b + phase;
        let mut arm = Arm::new(
            vec3(
                0.12,
                -0.14 + 0.13 * at.sin() + 0.12 * (1.0 - deep),
                0.52 + 0.13 * at.cos(),
            ),
            vec3(-1.0, 0.0, 0.1),
            vec3(0.0, 0.0, -1.0),
            vec3(1.0, -0.35, 0.0),
            FIST,
        )
        .centered();
        arm.mid = 1.0;
        arm
    };
    let mut p = Posed::new(hand(0.0), hand(PI));
    p.hips = vec3(0.03 * side, -0.02 - 0.06 * deep - 0.01 * pulse(b), 0.0);
    p.hips_turn = vec3(0.08 * deep, 0.08 * side, 0.09 * side);
    p.chest = vec3(0.04 + 0.12 * deep, -0.06 * side, -0.05 * side);
    p.head = vec3(0.04 * pulse(b), 0.0, 0.09 * side);
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        foot.at.x = 0.032 * own;
        foot.yaw = 0.25 * own;
        foot.heel = 0.3 * (-0.5 * side * own + 0.5).clamp(0.0, 1.0);
    }
    p
}

fn kicks(b: f32) -> Posed {
    let side = turns(b, 2.0);
    let swing = |own: f32| {
        BENT.by(vec3(
            0.08,
            0.12 * -side * own + 0.05,
            0.22 * -side * own - 0.08,
        ))
    };
    let mut p = Posed::new(swing(-1.0), swing(1.0));
    p.hips = vec3(-0.03 * side, bounce(b, 0.02), -0.01);
    p.hips_turn = vec3(-0.04, -0.14 * side, 0.04 * side);
    p.chest = vec3(0.02, 0.2 * side, -0.04 * side);
    p.head = vec3(0.04 * pulse(b), 0.0, -0.08 * side);
    // Out on one beat, back on the next one.
    for (i, foot) in p.feet.iter_mut().enumerate() {
        let own = if i == 1 { 1.0 } else { -1.0 };
        let at = (b + 2.0 * i as f32 + 1.0).rem_euclid(4.0);
        let kick = smoothstep(0.35, 1.0, at) * (1.0 - smoothstep(1.15, 1.9, at));
        foot.at = vec3((0.01 + 0.05 * kick) * own, 0.045 * kick, 0.09 * kick);
        foot.yaw = 0.12 * own;
        foot.heel = 0.35 * kick;
    }
    p
}

fn wave(b: f32) -> Posed {
    let at = PI * b / 2.0;
    let arm = |later: f32| {
        let mut arm = OUT.by(vec3(-0.08, 0.22 * (at - later).sin(), 0.08));
        arm.fingers = vec3(1.0, 0.75 * (at - later - 0.9).sin(), 0.15);
        arm.palm = vec3(0.6 * (at - later - 0.9).sin(), -1.0, 0.1);
        arm
    };
    // From one hand through the body into the other one.
    let mut p = Posed::new(arm(2.4), arm(0.0));
    p.hips = vec3(
        0.035 * (at - 1.5).sin(),
        -0.022 - 0.012 * at.cos(),
        0.015 * at.sin(),
    );
    p.hips_turn = vec3(0.08 * at.sin(), 0.0, 0.08 * (at - 1.5).sin());
    p.chest = vec3(-0.1 * (at - 0.9).sin(), 0.0, -0.13 * (at - 1.0).sin());
    p.head = vec3(-0.06 * (at - 1.8).sin(), 0.0, -0.12 * (at - 1.6).sin());
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        foot.at.x = 0.03 * own;
        foot.yaw = 0.2 * own;
        foot.heel = 0.3 * (-(at - 1.5).sin() * own).max(0.0);
    }
    p
}

fn ears(b: f32) -> Posed {
    let side = turns(b, 1.0);
    let flap = pulse(b * 2.0);
    let ear = |own: f32| {
        let mut arm = EARS.by(vec3(0.05 * side * own, 0.0, 0.05 * flap));
        arm.fingers = vec3(-0.1, 1.0, 0.75 * flap);
        arm.palm = vec3(0.0, -0.75 * flap, 1.0);
        arm
    };
    let mut p = Posed::new(ear(-1.0), ear(1.0));
    p.hips = vec3(0.05 * side, -0.035 - 0.008 * pulse(b), 0.0);
    p.hips_turn = vec3(0.04, 0.0, 0.16 * side);
    p.chest = vec3(0.02, 0.0, -0.08 * side);
    p.head = vec3(0.0, 0.0, 0.1 * side);
    for (foot, own) in p.feet.iter_mut().zip([-1.0, 1.0]) {
        foot.at.x = 0.028 * own;
        foot.yaw = 0.22 * own;
        foot.heel = 0.35 * (-0.5 * side * own + 0.5).clamp(0.0, 1.0);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 1.0 / 32.0;

    fn way(a: &Posed, b: &Posed) -> f32 {
        let feet = (0..2).map(|i| a.feet[i].at.distance(b.feet[i].at));
        let arms = (0..2).map(|i| a.arms[i].at.distance(b.arms[i].at) * 0.3);
        feet.chain(arms)
            .chain([a.hips.distance(b.hips), (a.chest - b.chest).length() * 0.3])
            .fold(0.0, f32::max)
    }

    #[test]
    fn never_jumps() {
        for seed in 0..60 {
            for is_seated in [false, true] {
                let mut last = pose(0.0, seed, is_seated);
                for i in 1..(100.0 / STEP) as usize {
                    let beats = i as f32 * STEP;
                    let now = pose(beats, seed, is_seated);
                    let moved = way(&last, &now);
                    assert!(moved < 0.06, "{seed} at {beats}: {moved}");
                    let turned = crate::ease::wrap_angle(now.turn - last.turn).abs();
                    assert!(turned < 0.3, "{seed} at {beats}: {turned}");
                    last = now;
                }
            }
        }
    }

    #[test]
    fn stands_on_a_foot_and_dances_everything() {
        for seed in 0..60 {
            let count = MOVES.len() as u32;
            let mut seen: Vec<String> = Vec::new();
            for number in 0..count {
                let here = one(number, seed, false, 4.3);
                let kind = format!("{:?}", here.arms.map(|a| (a.at * here.turn.cos()).length()));
                assert!(!seen.contains(&kind), "{seed}: a move twice in a row");
                seen.push(kind);
            }
            for i in 0..(96.0 / STEP) as usize {
                let p = pose(i as f32 * STEP, seed, false);
                let low = p.feet[0].at.y.min(p.feet[1].at.y);
                assert!((-1e-5..0.035).contains(&low), "{seed}: {low}");
            }
        }
    }

    #[test]
    fn a_standing_foot_does_not_slide() {
        for (n, make) in MOVES.iter().enumerate() {
            for i in 0..(7.0 / STEP) as usize {
                let (a, b) = (make(i as f32 * STEP), make((i + 1) as f32 * STEP));
                for (a, b) in a.feet.iter().zip(&b.feet) {
                    let way = (a.at - b.at).with_y(0.0).length();
                    let is_down = a.at.y < 0.001 && b.at.y < 0.001;
                    assert!(!is_down || way < 0.0035, "move {n} at step {i}: {way}");
                }
            }
        }
    }

    #[test]
    fn dances_fast_music_at_half_its_speed() {
        let beat = |per_second| Beat {
            beats: 8.0,
            per_second,
        };
        assert_eq!(beat(3.0).danced().per_second, 1.5);
        assert_eq!(beat(3.0).danced().beats, 4.0);
        assert_eq!(beat(2.0).danced(), beat(2.0));
    }
}
