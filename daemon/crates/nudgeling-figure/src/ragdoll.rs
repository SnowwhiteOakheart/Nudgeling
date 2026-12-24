//! The body as points joined by sticks (Verlet integration, solved by
//! relaxation; no physics engine needed). The trunk is rigid, the head nods
//! within limits, hands and feet swing within reach; elbows and knees follow
//! like hinges. One point can be held: then the rest of the body dangles from
//! it. World units (meters) and seconds.

use glam::{Mat3, Vec2, Vec3};

use crate::rng::Rng;

/// Points of the body; index into [`Ragdoll::pos`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Joint {
    Hips,
    Chest,
    Neck,
    HeadTop,
    LShoulder,
    RShoulder,
    LHip,
    RHip,
    LHand,
    RHand,
    LFoot,
    RFoot,
}

impl Joint {
    pub const ALL: [Self; COUNT] = [
        Self::Hips,
        Self::Chest,
        Self::Neck,
        Self::HeadTop,
        Self::LShoulder,
        Self::RShoulder,
        Self::LHip,
        Self::RHip,
        Self::LHand,
        Self::RHand,
        Self::LFoot,
        Self::RFoot,
    ];

    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Number of points.
pub const COUNT: usize = 12;
/// One position per [`Joint`].
pub type Points = [Vec3; COUNT];

const TRUNK: [Joint; 7] = [
    Joint::Hips,
    Joint::Chest,
    Joint::Neck,
    Joint::LShoulder,
    Joint::RShoulder,
    Joint::LHip,
    Joint::RHip,
];
const LIMBS: [Joint; 4] = [Joint::LHand, Joint::RHand, Joint::LFoot, Joint::RFoot];

const GRAVITY: f32 = 9.81;
const STEP: f32 = 1.0 / 120.0;
const ROUNDS: usize = 8;
/// Speed kept per step in the air, and while held (it comes to rest sooner).
const AIR: f32 = 0.998;
const AIR_HELD: f32 = 0.986;
const FLOOR_FRICTION: f32 = 0.82;
const BOUNCE: f32 = 0.12;
/// Distance of the points from the floor (shares of the body height).
const RADIUS: f32 = 0.025;
const HEAD_RADIUS: f32 = 0.07;
const TRUNK_RADIUS: f32 = 0.06;
/// Stays this close to its depth, so it does not turn away from the camera.
const DEPTH: f32 = 0.22;
/// How fast the hand draws the grabbed point to itself (1/s).
const GRIP_FOLLOW: f32 = 14.0;
/// Struggling while held: pause between two kicks (s), strength (m/s).
const KICK_PAUSE: Vec2 = Vec2::new(0.9, 2.6);
const KICK_SPEED: f32 = 1.1;

#[derive(Debug, Clone, Copy)]
struct Stick {
    a: usize,
    b: usize,
    shortest: f32,
    longest: f32,
}

#[derive(Debug, Clone)]
pub struct Ragdoll {
    /// World positions, one per [`Joint`].
    pub pos: Points,
    /// Floor and side walls (world; x = left, y = right).
    pub floor_y: f32,
    pub walls: Vec2,
    /// Point that is held and where the hand is.
    pub held: Option<Joint>,
    pub hand: Vec3,
    height: f32,
    arm: Vec2,
    leg: Vec2,
    prev: Points,
    sticks: Vec<Stick>,
    radius: [f32; COUNT],
    carry: f32,
    kick_in: f32,
    rng: Rng,
}

impl Ragdoll {
    /// `rest`: the points of the standing body, `now`: where they are, both in
    /// world units. `arm`/`leg`: length of the upper and lower part.
    #[must_use]
    pub fn new(
        rest: &Points,
        now: &Points,
        velocity: Vec3,
        height: f32,
        arm: Vec2,
        leg: Vec2,
    ) -> Self {
        let mut radius = [RADIUS * height; COUNT];
        for joint in TRUNK {
            radius[joint.index()] = TRUNK_RADIUS * height;
        }
        radius[Joint::HeadTop.index()] = HEAD_RADIUS * height;
        radius[Joint::Neck.index()] = HEAD_RADIUS * height;

        let mut sticks = Vec::with_capacity(32);
        let mut stick = |a: Joint, b: Joint, shortest: f32, longest: f32| {
            sticks.push(Stick {
                a: a.index(),
                b: b.index(),
                shortest,
                longest,
            });
        };
        let rest_length = |a: Joint, b: Joint| rest[a.index()].distance(rest[b.index()]);
        for (i, a) in TRUNK.into_iter().enumerate() {
            for b in TRUNK.into_iter().skip(i + 1) {
                let d = rest_length(a, b);
                stick(a, b, d, d);
            }
        }
        let head = rest_length(Joint::Neck, Joint::HeadTop);
        stick(Joint::Neck, Joint::HeadTop, head, head);
        let nod = rest_length(Joint::Chest, Joint::HeadTop);
        stick(Joint::Chest, Joint::HeadTop, nod * 0.82, nod * 1.04);
        let (arm_span, leg_span) = (arm.x + arm.y, leg.x + leg.y);
        stick(
            Joint::LShoulder,
            Joint::LHand,
            arm_span * 0.4,
            arm_span * 0.995,
        );
        stick(
            Joint::RShoulder,
            Joint::RHand,
            arm_span * 0.4,
            arm_span * 0.995,
        );
        stick(Joint::LHip, Joint::LFoot, leg_span * 0.5, leg_span * 0.995);
        stick(Joint::RHip, Joint::RFoot, leg_span * 0.5, leg_span * 0.995);
        // Legs and arms do not pass through each other or the body.
        stick(Joint::LFoot, Joint::RFoot, height * 0.09, f32::INFINITY);
        for hand in [Joint::LHand, Joint::RHand] {
            stick(hand, Joint::Hips, height * 0.12, f32::INFINITY);
            stick(hand, Joint::Chest, height * 0.12, f32::INFINITY);
        }
        Self {
            pos: *now,
            floor_y: f32::NEG_INFINITY,
            walls: Vec2::new(f32::NEG_INFINITY, f32::INFINITY),
            held: None,
            hand: Vec3::ZERO,
            height,
            arm,
            leg,
            prev: now.map(|p| p - velocity * STEP),
            sticks,
            radius,
            carry: 0.0,
            kick_in: 1.0,
            rng: Rng::default(),
        }
    }

    #[must_use]
    pub fn at(&self, joint: Joint) -> Vec3 {
        self.pos[joint.index()]
    }

    pub fn grab(&mut self, joint: Joint, at: Vec3) {
        self.held = Some(joint);
        self.hand = at;
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// Moves everything without giving it speed.
    pub fn shift(&mut self, by: Vec3) {
        for p in self.pos.iter_mut().chain(&mut self.prev) {
            *p += by;
        }
    }

    pub fn step(&mut self, delta: f32) {
        self.carry = (self.carry + delta.max(0.0)).min(0.1);
        while self.carry >= STEP {
            self.carry -= STEP;
            self.integrate();
            for _ in 0..ROUNDS {
                self.relax();
            }
            if self.held.is_some() {
                self.struggle();
            }
        }
    }

    fn integrate(&mut self) {
        let keep = if self.held.is_some() { AIR_HELD } else { AIR };
        let fall = Vec3::new(0.0, -GRAVITY * STEP * STEP, 0.0);
        for (pos, prev) in self.pos.iter_mut().zip(&mut self.prev) {
            let p = *pos;
            *pos = p + (p - *prev) * keep + fall;
            *prev = p;
        }
        if let Some(held) = self.held {
            let i = held.index();
            self.pos[i] = self.prev[i].lerp(self.hand, 1.0 - (-GRIP_FOLLOW * STEP).exp());
        }
        // Turns back to the camera: left and right side at the same depth.
        for (a, b) in [
            (Joint::LShoulder, Joint::RShoulder),
            (Joint::LHip, Joint::RHip),
        ] {
            let turn = (self.at(a).z - self.at(b).z) * 0.012;
            self.pos[a.index()].z -= turn;
            self.pos[b.index()].z += turn;
        }
    }

    fn relax(&mut self) {
        let grip = self.held.map(|h| (h.index(), self.at(h)));
        let held = grip.map(|(i, _)| i);
        for stick in &self.sticks {
            let span = self.pos[stick.b] - self.pos[stick.a];
            let d = span.length();
            if d < 1e-6 || (d >= stick.shortest && d <= stick.longest) {
                continue;
            }
            let goal = if d < stick.shortest {
                stick.shortest
            } else {
                stick.longest
            };
            let fix = span * ((d - goal) / d);
            if held == Some(stick.a) {
                self.pos[stick.b] -= fix;
            } else if held == Some(stick.b) {
                self.pos[stick.a] += fix;
            } else {
                self.pos[stick.a] += fix * 0.5;
                self.pos[stick.b] -= fix * 0.5;
            }
        }
        for i in 0..COUNT {
            self.keep_inside(i);
        }
        if let Some((i, at)) = grip {
            self.pos[i] = at;
        }
    }

    fn keep_inside(&mut self, i: usize) {
        let (mut p, mut q) = (self.pos[i], self.prev[i]);
        let lowest = self.floor_y + self.radius[i];
        if p.y < lowest {
            let down = p.y - q.y;
            p.y = lowest;
            q.y = p.y + down * BOUNCE;
            q.x = p.x - (p.x - q.x) * FLOOR_FRICTION;
            q.z = p.z - (p.z - q.z) * FLOOR_FRICTION;
        }
        if p.x < self.walls.x || p.x > self.walls.y {
            // Not `clamp`: that panics if the walls are swapped.
            p.x = p.x.max(self.walls.x).min(self.walls.y);
            q.x = p.x;
        }
        let depth = DEPTH * self.height;
        p.z = p.z.max(-depth).min(depth);
        self.pos[i] = p;
        self.prev[i] = q;
    }

    /// A free arm or leg kicks now and then, so it does not hang there lifeless.
    fn struggle(&mut self) {
        self.kick_in -= STEP;
        if self.kick_in > 0.0 {
            return;
        }
        self.kick_in = self.rng.range(KICK_PAUSE.x, KICK_PAUSE.y);
        let limb = LIMBS[self.rng.pick(LIMBS.len())];
        if Some(limb) != self.held {
            let kick = Vec3::new(
                self.rng.range(-1.0, 1.0),
                self.rng.range(0.0, 0.6),
                self.rng.range(0.0, 0.7),
            );
            self.prev[limb.index()] -= kick * KICK_SPEED * STEP;
        }
    }

    /// Speed of the whole body.
    #[must_use]
    pub fn velocity(&self) -> Vec3 {
        (self.at(Joint::Hips) - self.prev[Joint::Hips.index()]) / STEP
    }

    /// Speed of the fastest point.
    #[must_use]
    pub fn speed(&self) -> f32 {
        self.pos
            .iter()
            .zip(&self.prev)
            .map(|(a, b)| a.distance(*b) / STEP)
            .fold(0.0, f32::max)
    }

    /// x = left, y = up (hips to neck), z = front of the trunk.
    #[must_use]
    pub fn frame(&self) -> Mat3 {
        frame_of(&self.pos)
    }

    #[must_use]
    pub fn knee(&self, is_left: bool) -> Vec3 {
        let (from, to) = if is_left {
            (Joint::LHip, Joint::LFoot)
        } else {
            (Joint::RHip, Joint::RFoot)
        };
        self.above_floor(hinge(
            self.at(from),
            self.at(to),
            self.leg.x,
            self.leg.y,
            self.frame().z_axis,
        ))
    }

    #[must_use]
    pub fn elbow(&self, is_left: bool) -> Vec3 {
        let body = self.frame();
        let (from, to) = if is_left {
            (Joint::LShoulder, Joint::LHand)
        } else {
            (Joint::RShoulder, Joint::RHand)
        };
        let hint = body.x_axis * if is_left { 0.4 } else { -0.4 } - body.z_axis;
        self.above_floor(hinge(
            self.at(from),
            self.at(to),
            self.arm.x,
            self.arm.y,
            hint,
        ))
    }

    fn above_floor(&self, p: Vec3) -> Vec3 {
        p.with_y(p.y.max(self.floor_y + RADIUS * self.height))
    }
}

/// Orientation of the trunk of these points, see [`Ragdoll::frame`].
#[must_use]
pub fn frame_of(points: &Points) -> Mat3 {
    let up = (points[Joint::Neck.index()] - points[Joint::Hips.index()]).normalize_or(Vec3::Y);
    let left = points[Joint::LHip.index()] - points[Joint::RHip.index()];
    let left = (left - up * left.dot(up)).normalize_or(up.any_orthonormal_vector());
    Mat3::from_cols(left, up, left.cross(up).normalize_or(Vec3::Z))
}

/// Middle joint between `from` and `to` of two bones with lengths `a` and `b`,
/// bent towards `hint`.
#[must_use]
pub fn hinge(from: Vec3, to: Vec3, a: f32, b: f32, hint: Vec3) -> Vec3 {
    let span = to - from;
    let d = span
        .length()
        .max((a - b).abs() + 1e-6)
        .min(a + b - 1e-6)
        .max(1e-6);
    let dir = if span.length() > 1e-6 {
        span.normalize()
    } else {
        Vec3::NEG_Y
    };
    let along = (a * a - b * b + d * d) / (2.0 * d);
    let side = hint - dir * hint.dot(dir);
    let side = if side.length() > 1e-6 {
        side.normalize()
    } else {
        Vec3::Z
    };
    from + dir * along + side * (a * a - along * along).max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::{Joint, Points, Ragdoll, hinge};
    use glam::{Vec2, Vec3};

    fn figure() -> Points {
        [
            [0.0, 0.88],
            [0.0, 1.1],
            [0.0, 1.35],
            [0.0, 1.6],
            [0.12, 1.3],
            [-0.12, 1.3],
            [0.08, 0.83],
            [-0.08, 0.83],
            [0.3, 0.85],
            [-0.3, 0.85],
            [0.08, 0.08],
            [-0.08, 0.08],
        ]
        .map(|[x, y]| Vec3::new(x, y, 0.0))
    }

    #[test]
    fn dangles_from_the_hand_and_comes_to_rest_on_the_floor() {
        let body = figure();
        let trunk = body[0].distance(body[2]);
        for joint in [Joint::LFoot, Joint::RHand, Joint::HeadTop, Joint::Neck] {
            let mut doll = Ragdoll::new(
                &body,
                &body,
                Vec3::ZERO,
                1.6,
                Vec2::new(0.24, 0.23),
                Vec2::new(0.37, 0.38),
            );
            doll.floor_y = 0.0;
            let hand = Vec3::new(0.0, 3.0, 0.0);
            doll.grab(joint, hand);
            for _ in 0..600 {
                doll.step(1.0 / 60.0);
            }
            assert!(
                doll.at(joint).distance(hand) < 0.02,
                "stays in the hand at {joint:?}"
            );
            assert!(
                doll.at(Joint::Hips).y < 3.0,
                "hangs below the hand at {joint:?}"
            );
            assert!(
                (doll.at(Joint::Hips).distance(doll.at(Joint::Neck)) - trunk).abs() < 0.03,
                "keeps its shape at {joint:?}"
            );
            assert!(
                doll.frame().determinant() > 0.99,
                "has a proper orientation at {joint:?}"
            );
            let head_down = doll.at(Joint::HeadTop).y < doll.at(Joint::Hips).y;
            assert_eq!(
                head_down,
                joint == Joint::LFoot,
                "head down only by the foot, not at {joint:?}"
            );
            doll.let_go();
            doll.walls = Vec2::new(-1.0, 1.0);
            for _ in 0..300 {
                doll.step(1.0 / 60.0);
            }
            assert!(
                doll.pos
                    .iter()
                    .all(|p| p.is_finite() && p.y >= -0.001 && p.x.abs() <= 1.001),
                "stays inside"
            );
            assert!(doll.speed() < 0.5, "comes to rest ({} m/s)", doll.speed());
            assert!(doll.at(Joint::Hips).y < 0.6, "lies on the floor");
        }
    }

    #[test]
    fn knees_bend_forwards() {
        let knee = hinge(Vec3::Y, Vec3::new(0.0, 0.4, 0.0), 0.4, 0.4, Vec3::Z);
        assert!(knee.z > 0.2 && (knee.distance(Vec3::Y) - 0.4).abs() < 1e-4);
    }
}
