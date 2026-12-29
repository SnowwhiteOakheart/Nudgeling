//! What the figure does on the upper edge of a window: gets up, walks to a
//! corner, looks down and comes back, or gets down there. A pure timeline: the
//! controller puts the body where this says.
//!
//! Positions are desktop pixels from the seat (y down, 0 = the edge), so the
//! figure rides along when the window moves. Distances in body heights.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::Descent;

use crate::foley::passes;
use crate::geom::{lerp, move_toward, sign, smoothstep};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    StandUp,
    WalkOut,
    Look,
    WalkBack,
    SitDown,
    WindUp,
    /// Over the corner until it hangs beside the window, then hand over hand.
    Over,
    Climb,
    Hammer,
    Tie,
    Throw,
    Swing,
    Abseil,
    Tug,
    /// Over: sits again, jumps, lets go in the air, stands on the floor.
    Seated,
    Jumped,
    LetGo,
    Down,
}

const STAND_UP_S: f32 = 0.9;
const LOOK_S: f32 = 2.8;
const WIND_UP_S: f32 = 0.35;
const OVER_S: f32 = 1.4;
const BLOW_S: f32 = 0.62;
const BLOWS: f32 = 4.0;
const HAMMER_S: f32 = BLOW_S * BLOWS + 0.3;
const TIE_S: f32 = 1.8;
const THROW_S: f32 = 1.1;
/// In the throw, when the rope leaves the hand.
pub const ROPE_FLIES_S: f32 = 0.45;
const TUG_S: f32 = 2.4;
const ROPE_FALLS_S: f32 = 0.7;
/// Walking (body heights/s), and the longest way takes this long (s).
const WALK_SPEED: f32 = 0.6;
const WALK_S: f32 = 9.0;
/// From the corner to the feet while looking down and while hammering.
const LOOK_DISTANCE: f32 = 0.06;
const WORK_DISTANCE: f32 = 0.27;
pub const PEG_DISTANCE: f32 = 0.035;
/// The peg's height above the edge before and after the blows.
const PEG_OUT: f32 = 0.13;
const PEG_IN: f32 = 0.055;
/// Knees bent this far to reach the edge with the hands.
const DEEP_CROUCH: f32 = 1.55;
/// From the window's side to the middle of the body.
const CLIMB_DISTANCE: f32 = 0.17;
const ROPE_DISTANCE: f32 = 0.3;
/// Height of the corner above the feet when it hangs from it.
const HANG: f32 = 1.1;
const CLIMB_SPEED: f32 = 0.5;
const GRIP_STEP: f32 = 0.3;
const ABSEIL_SPEED: f32 = 0.5;
const KICK_S: f32 = 1.15;
const ABSEIL_LEAN: f32 = 0.33;

#[derive(Debug, Clone)]
pub struct LedgeTrip {
    pub step: Step,
    pub time: f32,
    /// Where the body is and what it does; see `Rig`.
    pub feet: Vec2,
    pub state: BodyState,
    pub facing: f32,
    pub lean: f32,
    pub crouch: f32,
    pub swing: f32,
    /// Left and right hand and ankle; z = depth in body heights.
    pub hands: [Vec3; 2],
    pub hand_weight: f32,
    pub soles: [Vec3; 2],
    pub sole_weight: f32,
    /// Where it looks, `None` = wherever it likes.
    pub look: Option<Vec2>,
    pub walk_speed: f32,
    /// Corner of the window, and on which side the free air is (-1, 1).
    pub edge_x: f32,
    pub side: f32,
    pub height: f32,
    /// How it gets down; `None` = it stays.
    descent: Option<Descent>,
    /// Feet below the edge while sitting.
    sunk: f32,
    /// Length of the window's side.
    depth: f32,
    from: Vec2,
}

/// How it sits with its feet this far below the edge.
fn seated(sunk: f32) -> BodyState {
    if sunk > 0.0 {
        BodyState::Sit
    } else {
        BodyState::SitCrossed
    }
}

impl LedgeTrip {
    /// `start_x`: where it sits now; `sunk`: feet below the edge while sitting;
    /// `depth`: length of the window's side, 0 = down to the floor.
    #[must_use]
    pub fn new(
        start_x: f32,
        sunk: f32,
        height: f32,
        edge_x: f32,
        depth: f32,
        descent: Option<Descent>,
    ) -> Self {
        let feet = vec2(start_x, sunk);
        Self {
            step: Step::StandUp,
            time: 0.0,
            feet,
            state: seated(sunk),
            facing: 0.0,
            lean: 0.0,
            crouch: 0.0,
            swing: 0.0,
            hands: [Vec3::ZERO; 2],
            hand_weight: 0.0,
            soles: [Vec3::ZERO; 2],
            sole_weight: 0.0,
            look: None,
            walk_speed: 0.0,
            edge_x,
            side: if edge_x >= 0.0 { 1.0 } else { -1.0 },
            height,
            descent,
            sunk,
            depth: if depth > 0.0 { depth } else { f32::INFINITY },
            from: feet,
        }
    }

    /// It came up at a corner, stands at `start_x` and goes to its seat.
    #[must_use]
    pub fn arrives(start_x: f32, sunk: f32, height: f32, edge_x: f32) -> Self {
        let feet = vec2(start_x, 0.0);
        Self {
            step: Step::WalkBack,
            feet,
            state: BodyState::Idle,
            from: feet,
            ..Self::new(start_x, sunk, height, edge_x, 0.0, None)
        }
    }

    #[must_use]
    pub fn is_over(&self) -> bool {
        self.step >= Step::Seated
    }

    /// Has it a peg and a rope with it?
    #[must_use]
    pub fn has_kit(&self) -> bool {
        (Step::Hammer..=Step::Tug).contains(&self.step)
    }

    #[must_use]
    pub fn is_walking(&self) -> bool {
        matches!(self.step, Step::WalkOut | Step::WalkBack)
    }

    /// Rope and peg are no longer needed and fall down.
    #[must_use]
    pub fn is_rope_loose(&self) -> bool {
        self.step > Step::Tug || (self.step == Step::Tug && self.time >= ROPE_FALLS_S)
    }

    #[must_use]
    pub fn peg_top(&self) -> Vec2 {
        let mut hit = 1.0;
        if self.step == Step::Hammer {
            // Goes in with every blow.
            let blows = (self.time / BLOW_S).clamp(0.0, BLOWS);
            if blows < BLOWS {
                hit = (blows.floor() + smoothstep(0.62, 0.7, blows.fract())) / BLOWS;
            }
        }
        vec2(
            self.edge_x - self.side * PEG_DISTANCE * self.height,
            -lerp(PEG_OUT, PEG_IN, hit) * self.height,
        )
    }

    /// How far the hammer is raised, 1 = highest.
    #[must_use]
    pub fn hammer_raised(&self) -> f32 {
        if self.time >= BLOW_S * BLOWS {
            return 0.5;
        }
        let beat = (self.time % BLOW_S) / BLOW_S;
        if beat < 0.5 {
            return smoothstep(0.0, 0.5, beat);
        }
        (1.0 - ((beat - 0.5) / 0.16).powi(2)).max(0.0)
    }

    /// The hammer came down within the last `delta` seconds.
    #[must_use]
    pub fn hits(&self, delta: f32) -> bool {
        self.step == Step::Hammer
            && self.time < BLOW_S * BLOWS
            && passes(self.time, delta, BLOW_S, BLOW_S * 0.66)
    }

    /// Where it stands to work on the peg.
    #[must_use]
    pub fn work_x(&self) -> f32 {
        self.edge_x - self.side * WORK_DISTANCE * self.height
    }

    /// Where it hangs from the rope.
    #[must_use]
    pub fn rope_x(&self) -> f32 {
        self.edge_x + self.side * ROPE_DISTANCE * self.height
    }

    /// The hands' place on the rope.
    #[must_use]
    pub fn hold_point(&self) -> Vec2 {
        let y = (self.feet.y - 0.88 * self.height).max(0.06 * self.height);
        vec2(self.edge_x + self.side * 0.14 * self.height, y)
    }

    /// One step; `floor_y` = the floor below the corner, from the seat.
    pub fn update(&mut self, delta: f32, floor_y: f32) {
        self.time += delta;
        self.hand_weight = 0.0;
        self.sole_weight = 0.0;
        self.lean = 0.0;
        self.crouch = 0.0;
        self.swing = 0.0;
        self.look = None;
        match self.step {
            Step::StandUp => {
                self.rise(self.time / STAND_UP_S);
                self.go_after(STAND_UP_S, Step::WalkOut);
            }
            Step::WalkOut => {
                let to = if self.descent == Some(Descent::Rope) {
                    self.work_x()
                } else {
                    self.edge_x - self.side * LOOK_DISTANCE * self.height
                };
                if self.walk(to, delta) {
                    self.go(Step::Look);
                }
            }
            Step::Look => {
                self.look_down();
                let next = match self.descent {
                    Some(Descent::Jump) => Step::WindUp,
                    Some(Descent::Climb) => Step::Over,
                    Some(Descent::Rope) => Step::Hammer,
                    None => Step::WalkBack,
                };
                self.go_after(LOOK_S, next);
            }
            Step::WalkBack => {
                if self.walk(0.0, delta) {
                    self.go(Step::SitDown);
                }
            }
            Step::SitDown => {
                self.rise(1.0 - self.time / STAND_UP_S);
                self.go_after(STAND_UP_S, Step::Seated);
            }
            Step::WindUp => {
                self.facing = self.side;
                self.crouch = smoothstep(0.0, 1.0, self.time / WIND_UP_S);
                self.lean = 0.4 * self.crouch;
                self.go_after(WIND_UP_S, Step::Jumped);
            }
            Step::Over => self.climb_over(floor_y),
            Step::Climb => self.climb(floor_y),
            Step::Hammer => {
                self.hammer();
                self.go_after(HAMMER_S, Step::Tie);
            }
            Step::Tie => {
                self.tie();
                self.go_after(TIE_S, Step::Throw);
            }
            Step::Throw => {
                self.throw();
                self.go_after(THROW_S, Step::Swing);
            }
            Step::Swing => self.swing_over(floor_y),
            Step::Abseil => self.abseil(delta, floor_y),
            Step::Tug => {
                self.tug(floor_y);
                self.go_after(TUG_S, Step::Down);
            }
            Step::Seated | Step::Jumped | Step::LetGo | Step::Down => {}
        }
    }

    fn go(&mut self, next: Step) {
        self.step = next;
        self.time = 0.0;
        self.from = self.feet;
    }

    fn go_after(&mut self, seconds: f32, next: Step) {
        if self.time >= seconds {
            self.go(next);
        }
    }

    /// Between sitting (0) and standing on the edge (1).
    fn rise(&mut self, share: f32) {
        self.feet.y = lerp(self.sunk, 0.0, smoothstep(0.0, 1.0, share));
        self.state = if share > 0.25 {
            BodyState::Idle
        } else {
            seated(self.sunk)
        };
        self.facing = 0.0;
        // Pushes itself up with the hands beside it.
        self.hand_weight = smoothstep(0.0, 0.2, share) * (1.0 - smoothstep(0.35, 0.7, share));
        self.hands = [1.0, -1.0].map(|out| vec3(self.feet.x + out * 0.11 * self.height, 0.0, 0.0));
    }

    /// True when it is there.
    fn walk(&mut self, to: f32, delta: f32) -> bool {
        let way = to - self.feet.x;
        if self.walk_speed <= 0.0 {
            self.walk_speed = (WALK_SPEED * self.height).max(way.abs() / WALK_S);
        }
        if way.abs() > 0.001 {
            self.facing = way.signum();
        }
        self.state = BodyState::Walk;
        self.feet.x = move_toward(self.feet.x, to, self.walk_speed * delta);
        if (self.feet.x - to).abs() > 0.01 {
            return false;
        }
        self.state = BodyState::Idle;
        self.walk_speed = 0.0;
        true
    }

    fn look_down(&mut self) {
        let bent =
            smoothstep(0.2, 0.9, self.time) * (1.0 - smoothstep(LOOK_S - 0.5, LOOK_S, self.time));
        self.facing = self.side * 0.8;
        self.lean = 0.75 * bent;
        self.crouch = 0.3 * bent;
        let sweep = 0.4 + 0.15 * (self.time * 2.2).sin();
        self.look = Some(vec2(
            self.edge_x + self.side * sweep * self.height,
            1.2 * self.height,
        ));
    }

    /// Two hands or feet at `at`, one this far above and one below it. The one
    /// that is nearer to the viewer depends on where it faces.
    fn pair(&self, at: Vec2, apart: f32, depth: f32) -> [Vec3; 2] {
        let near = -sign(self.facing) * depth;
        let up = apart * self.height;
        [vec3(at.x, at.y - up, near), vec3(at.x, at.y + up, -near)]
    }

    fn climb_over(&mut self, floor_y: f32) {
        let share = self.time / OVER_S;
        let h = self.height;
        self.state = BodyState::Climb;
        // Turns its back to the depth.
        self.facing = lerp(self.side * 0.8, -self.side, smoothstep(0.0, 0.35, share));
        let to = vec2(
            self.edge_x + self.side * CLIMB_DISTANCE * h,
            (HANG * h).min(floor_y),
        );
        self.feet.x = lerp(self.from.x, to.x, smoothstep(0.1, 0.65, share));
        self.feet.y = lerp(self.from.y, to.y, smoothstep(0.3, 1.0, share));
        self.crouch = smoothstep(0.0, 0.3, share) * (1.0 - smoothstep(0.35, 0.7, share));
        self.lean = 0.8 * self.crouch;
        self.hand_weight = smoothstep(0.15, 0.4, share);
        self.hands = self.pair(vec2(self.edge_x, 0.02 * h), 0.0, 0.05);
        self.sole_weight = smoothstep(0.75, 1.0, share);
        self.soles = self.climbing_soles(HANG * h, 0.0);
        if share >= 1.0 {
            self.go(if self.feet.y < floor_y - 1.0 {
                Step::Climb
            } else {
                Step::Down
            });
        }
    }

    /// Hand over hand down the side of the window.
    fn climb(&mut self, floor_y: f32) {
        let h = self.height;
        self.state = BodyState::Climb;
        self.facing = -self.side;
        self.feet.y = (self.from.y + self.time * CLIMB_SPEED * h).min(floor_y);
        let way = self.feet.y - self.from.y;
        self.hand_weight = 1.0;
        self.hands = self.pair(vec2(self.edge_x, 0.0), 0.0, 0.05);
        for (i, phase) in [0.0, 0.5].into_iter().enumerate() {
            self.hands[i].y =
                self.grip(way, phase) + 0.02 * h + if way > 0.0 { 0.0 } else { 0.001 };
        }
        let lowest = self.hands[0].y.max(self.hands[1].y);
        self.soles = self.climbing_soles(self.from.y, way);
        // Where the window ends the legs hang free.
        let on_wall = self.soles.iter().all(|sole| sole.y <= self.depth);
        self.sole_weight = if on_wall { 1.0 } else { 0.0 };
        if self.feet.y >= floor_y {
            self.go(Step::Down);
        } else if lowest > self.depth - 0.05 * h {
            self.go(Step::LetGo);
        }
    }

    /// A hand or foot holds on, then quickly goes on by one step.
    fn grip(&self, way: f32, phase: f32) -> f32 {
        let steps = way / (GRIP_STEP * self.height) + phase;
        let moved = steps.floor() + smoothstep(0.55, 1.0, steps - steps.floor());
        (moved - phase).max(0.0) * GRIP_STEP * self.height
    }

    /// `hangs`: feet below the edge when the climb begins.
    fn climbing_soles(&self, hangs: f32, way: f32) -> [Vec3; 2] {
        let mut at = self.pair(
            vec2(self.edge_x + self.side * 0.05 * self.height, 0.0),
            0.0,
            0.05,
        );
        at[0].y = hangs + self.grip(way, 0.5) - 0.1 * self.height;
        at[1].y = hangs + self.grip(way, 0.0) - 0.22 * self.height;
        at
    }

    fn hammer(&mut self) {
        let (h, side) = (self.height, self.side);
        let down = smoothstep(0.0, 0.25, self.time);
        self.state = BodyState::Idle;
        self.facing = side;
        self.crouch = DEEP_CROUCH * down;
        self.lean = down;
        self.hand_weight = down;
        let peg = self.peg_top();
        self.look = Some(peg);
        let hit = peg + vec2(-side * 0.11, -0.12) * h;
        let raised = peg + vec2(-side * 0.1, -0.3) * h;
        let right = hit.lerp(raised, self.hammer_raised());
        // The left hand holds the peg until it stands by itself.
        let holds = 1.0 - smoothstep(BLOW_S * 1.9, BLOW_S * 2.4, self.time);
        let free = vec2(self.feet.x + side * 0.1 * h, -0.24 * h);
        let left = free.lerp(peg + vec2(-side * 0.03, 0.05) * h, holds);
        self.hands = [left.extend(-0.04), right.extend(0.03)];
    }

    /// Winds the rope around the peg.
    fn tie(&mut self) {
        let (h, side) = (self.height, self.side);
        let up = smoothstep(TIE_S - 0.4, TIE_S, self.time);
        self.facing = side;
        self.crouch = lerp(DEEP_CROUCH, 0.5, up);
        self.lean = 1.0 - 0.4 * up;
        self.hand_weight = 1.0;
        let peg = self.peg_top();
        self.look = Some(peg);
        let turn = self.time * TAU * 1.6;
        let ring = vec2(turn.cos() * 0.05, turn.sin() * 0.02 - 0.03) * h;
        self.hands = [
            vec3(peg.x - side * 0.05 * h, peg.y - 0.02 * h, -0.05),
            vec3(
                peg.x + ring.x - side * 0.03 * h,
                peg.y + ring.y,
                0.05 + 0.03 * turn.sin(),
            ),
        ];
    }

    fn throw(&mut self) {
        let (h, side) = (self.height, self.side);
        self.facing = side;
        self.state = BodyState::Idle;
        let out = smoothstep(0.25, ROPE_FLIES_S + 0.1, self.time);
        self.crouch = 0.5 * (1.0 - smoothstep(0.0, 0.4, self.time));
        self.lean = lerp(0.6, 0.25, out);
        self.hand_weight = 1.0 - smoothstep(0.7, THROW_S, self.time);
        // Swings back, then throws.
        let back = vec2(self.feet.x - side * 0.02 * h, -0.4 * h);
        let front = vec2(self.feet.x + side * 0.36 * h, -0.78 * h);
        self.hands = [
            vec3(self.feet.x + side * 0.12 * h, -0.5 * h, -0.08),
            back.lerp(front, out).extend(0.05),
        ];
        self.look = Some(vec2(self.edge_x + side * 0.3 * h, 1.2 * h));
    }

    fn on_rope(&self, at: Vec2) -> [Vec3; 2] {
        let near = sign(self.facing) * 0.02;
        [
            vec3(at.x, at.y - 0.1 * self.height, -near),
            vec3(at.x, at.y + 0.08 * self.height, near),
        ]
    }

    fn swing_over(&mut self, floor_y: f32) {
        let share = self.time / OVER_S;
        self.state = BodyState::Climb;
        self.facing = lerp(self.side, -self.side, smoothstep(0.0, 0.4, share));
        self.feet.x = lerp(self.from.x, self.rope_x(), smoothstep(0.1, 0.7, share));
        self.feet.y = lerp(
            self.from.y,
            (HANG * self.height).min(floor_y),
            smoothstep(0.35, 1.0, share),
        );
        self.crouch = smoothstep(0.0, 0.3, share) * (1.0 - smoothstep(0.35, 0.7, share));
        self.lean = 0.7 * self.crouch;
        self.hand_weight = smoothstep(0.1, 0.4, share);
        self.hands = self.on_rope(self.hold_point());
        self.swing = -self.side * ABSEIL_LEAN * smoothstep(0.6, 1.0, share);
        self.sole_weight = smoothstep(0.8, 1.0, share);
        self.soles = self.wall_soles();
        if share >= 1.0 {
            self.go(Step::Abseil);
        }
    }

    fn wall_soles(&self) -> [Vec3; 2] {
        let h = self.height;
        self.pair(
            vec2(self.edge_x + self.side * 0.06 * h, self.feet.y - 0.2 * h),
            0.05,
            0.05,
        )
    }

    /// Kicks off the window's side and slides down a bit, again and again.
    fn abseil(&mut self, delta: f32, floor_y: f32) {
        let h = self.height;
        self.state = BodyState::Climb;
        self.facing = -self.side;
        let beat = (self.time % KICK_S) / KICK_S;
        let kick = (PI * ((beat - 0.35) / 0.5).clamp(0.0, 1.0)).sin();
        self.feet.y = (self.feet.y + ABSEIL_SPEED * h * (0.45 + 2.2 * kick) * delta).min(floor_y);
        self.hand_weight = 1.0;
        self.hands = self.on_rope(self.hold_point());
        self.swing = -self.side * ABSEIL_LEAN * (1.0 - 0.8 * kick);
        self.soles = self.wall_soles();
        // No wall to stand on below the window.
        self.sole_weight = 1.0 - kick;
        if self.depth.is_finite() {
            self.sole_weight *= 1.0 - smoothstep(-0.1, 0.05, (self.soles[1].y - self.depth) / h);
        }
        self.look = Some(vec2(self.feet.x + self.side * 0.2 * h, self.feet.y));
        if self.feet.y >= floor_y {
            self.go(Step::Tug);
        }
    }

    /// Pulls the rope down from the floor.
    fn tug(&mut self, floor_y: f32) {
        self.state = BodyState::Idle;
        self.facing = -self.side * (1.0 - smoothstep(1.4, 1.9, self.time));
        self.feet.y = floor_y;
        self.swing = -self.side * ABSEIL_LEAN * (1.0 - smoothstep(0.0, 0.3, self.time));
        let pull = smoothstep(0.35, ROPE_FALLS_S, self.time);
        self.crouch = 0.35 * pull * (1.0 - smoothstep(0.9, 1.3, self.time));
        self.hand_weight = 1.0 - smoothstep(0.75, 1.1, self.time);
        self.hands = self.on_rope(self.hold_point() + vec2(0.0, 0.25 * pull * self.height));
        self.look = Some(vec2(self.edge_x, 0.0));
    }
}
