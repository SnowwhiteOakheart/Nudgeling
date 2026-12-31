//! How it goes to sleep: walks off the desktop over the nearer edge, comes back
//! in its pajamas, pushing a bed with a teddy bear into the lower corner there, walks around it, sits down on its edge, swings the
//! legs in, pulls the blanket up as it lies down and snores (z Z z) while the picture slowly fades. The pointer on the bed brings the picture
//! back; the daemon says when it wakes up.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Prop, PropShape};
use nudgeling_protocol::{Expression, Locomotion, LookTarget};
use nudgeling_render::Cover;

use crate::controller::Controller;
use crate::geom::{Rect, lerp, move_toward, smoothstep};
use crate::layout::{Screen, Side};

/// Off the desktop it needs this long to find the bed (s).
const AWAY_S: f32 = 0.9;
/// From the end of the bed around its corner (s).
const AROUND_S: f32 = 1.7;
/// The way from standing before the bed to lying in it, see [`Bedtime::lie`].
/// Getting up is the same way back, a little faster.
const WAY_S: f32 = 6.2;
const UP_SPEED: f32 = 1.25;
/// The empty bed is gone after this time (s).
const BED_GOES_S: f32 = 0.7;
/// Then the figure takes this long to step to where it usually stands.
const STEPS_BACK_S: f32 = 0.5;
/// A little cloud hides how it changes its clothes in the morning.
pub(crate) const CLOUD_S: f32 = 1.1;
/// Speeds in body heights per second.
const LEAVE_SPEED: f32 = 0.95;
const PUSH_SPEED: f32 = 0.5;
/// A long way is walked faster, so that it takes no longer than this (s).
const LONGEST_WAY_S: f32 = 9.0;
/// Asleep for this long the picture begins to fade ...
const FADES_AFTER_S: f32 = 20.0;
/// ... and has taken this long when only a hint of it is left.
const FADE_S: f32 = 60.0;
const FAINTEST: f32 = 0.1;
/// Below the pointer it is back this quickly, and stays a while.
const RETURN_S: f32 = 0.5;
const STAYS_S: f32 = 5.0;
const EYES_MS: u32 = 700;

// The bed in body heights: x along it (the head is at +x, where the edge of the
// desktop is; on the left all of it is mirrored), y up, z to the user.
const LENGTH: f32 = 1.24;
const DEPTH: f32 = 0.46;
/// The posts stick out at both ends.
const POST: f32 = 0.04;
/// Upper side of the mattress.
const MATTRESS: f32 = 0.27;
/// Where the feet of the lying figure are, and how high its middle lies.
const FEET: f32 = -0.52;
const LIES: f32 = 0.07;
/// The blanket ends here (feet, chest).
const BLANKET: (f32, f32) = (-0.58, 0.24);
/// The middle of its hem lies so far before the end.
const HEM: f32 = 0.02;
/// From the end of the bed to the figure that pushes it, and from there to the
/// edge of the desktop.
const REACH: f32 = 0.3;
const ROOM: f32 = 0.2;
/// Where it stands before the bed and sits on its edge.
const STANDS: Vec2 = vec2(0.1, 0.4);
const SITS: Vec3 = vec3(0.1, MATTRESS + 0.065, 0.15);
/// How far an ankle is above what the foot stands or lies on, and from the middle.
const ANKLE: f32 = 0.05;
const APART: f32 = 0.045;
/// The teddy bear sits at the pillow, and later lies in its arm: its middle and
/// how far it is tipped over (radians).
const BEAR_SITS: (Vec3, f32) = (vec3(0.43, MATTRESS + 0.06, 0.17), -0.12);
const BEAR_LIES: (Vec3, f32) = (vec3(0.18, MATTRESS + 0.1, 0.25), -0.95);
/// Lying it turns a little to the user.
const FACING: f32 = -0.6;

const WOOD: [f32; 4] = [0.38, 0.19, 0.18, 1.0];
const WOOD_LIGHT: [f32; 4] = [0.69, 0.39, 0.23, 1.0];
const SHEET: [f32; 4] = [0.95, 0.95, 0.98, 1.0];
const PILLOW: [f32; 4] = [0.99, 0.98, 1.0, 1.0];
const COVER: [f32; 4] = [0.32, 0.23, 0.57, 1.0];
const STRIPE: [f32; 4] = [0.82, 0.8, 0.96, 1.0];
const LETTER: [f32; 4] = [0.93, 0.93, 1.0, 1.0];
const LETTER_EDGE: [f32; 4] = [0.24, 0.22, 0.42, 1.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Off,
    /// Waits until the figure is free, then walks to the edge.
    Leaves,
    /// Beyond the edge.
    Vanishes,
    Away,
    Pushes,
    /// Around the bed to its front.
    WalksAround,
    LiesDown,
    Sleeps,
    GetsUp,
    /// Up again; only the bed is left.
    BedGoes,
}

#[derive(Debug)]
pub struct Bedtime {
    phase: Phase,
    /// In this phase (s).
    time: f32,
    /// Somebody wants it to sleep.
    is_wanted: bool,
    /// Middle of the bed on the floor, desktop pixels.
    bed: Vec2,
    /// Edge of the desktop there, and which one it is.
    edge: f32,
    side: Side,
    /// How far it is on its way into the bed (s), `0.0..=WAY_S`.
    way: f32,
    /// It got up and still stands nearer to the user than usual.
    is_before_bed: bool,
    /// The cloud goes on for this long already (s); below 0 it is still to come.
    cloud: Option<f32>,
    /// How far the blanket is up, `0.0..=1.0`.
    cover: f32,
    /// How much of the picture has faded, `0.0..=1.0`.
    faded: f32,
    /// Not fading for this long (s).
    stays: f32,
    props: Vec<Prop>,
}

impl Default for Bedtime {
    fn default() -> Self {
        Self {
            phase: Phase::Off,
            time: 0.0,
            is_wanted: false,
            bed: Vec2::ZERO,
            edge: 0.0,
            side: Side::Right,
            way: 0.0,
            is_before_bed: false,
            cloud: None,
            cover: 0.0,
            faded: 0.0,
            stays: 0.0,
            props: Vec::new(),
        }
    }
}

impl Bedtime {
    /// It is tired.
    pub fn start(&mut self) {
        self.is_wanted = true;
    }

    /// It is awake: gets up, if it is in bed already.
    pub fn stop(&mut self, c: &mut Controller) {
        self.is_wanted = false;
        match self.phase {
            Phase::LiesDown | Phase::Sleeps => {
                self.enter(Phase::GetsUp);
                show_asleep(false, c);
            }
            Phase::Leaves => {
                self.enter(Phase::Off);
                if c.is_free() {
                    c.stop_moving();
                }
            }
            Phase::Vanishes | Phase::Away => self.let_go(Phase::Off, c),
            Phase::Pushes | Phase::WalksAround => self.let_go(Phase::BedGoes, c),
            _ => {}
        }
    }

    /// Something else has to wait.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_wanted || !matches!(self.phase, Phase::Off | Phase::BedGoes)
    }

    #[must_use]
    pub fn is_asleep(&self) -> bool {
        self.phase == Phase::Sleeps
    }

    /// It is in its bed or on the way in or out, and the user can push both.
    #[must_use]
    pub fn can_slide(&self) -> bool {
        matches!(self.phase, Phase::LiesDown | Phase::Sleeps | Phase::GetsUp)
    }

    /// The bed on the desktop.
    #[must_use]
    pub fn extent(&self, c: &Controller) -> Rect {
        let half = c.height_px() * (LENGTH * 0.5 + POST);
        Rect {
            min: self.bed - vec2(half, c.height_px() * 0.55),
            max: self.bed + vec2(half, 0.0),
        }
    }

    /// What has to be in sight for it: the bed, and the edge as long as it
    /// brings the bed from there.
    #[must_use]
    pub fn scene(&self, c: &Controller) -> Option<Rect> {
        let mut scene = self.extent(c);
        match self.phase {
            Phase::Off | Phase::Leaves => return None,
            Phase::Vanishes | Phase::Away | Phase::Pushes | Phase::WalksAround => {
                scene.min.x = scene.min.x.min(self.edge);
                scene.max.x = scene.max.x.max(self.edge);
            }
            Phase::LiesDown | Phase::Sleeps | Phase::GetsUp | Phase::BedGoes => {}
        }
        Some(scene)
    }

    /// The user pushes the bed so many pixels to the right, and it sleeps on.
    pub fn slide(&mut self, by: f32, c: &mut Controller) {
        self.bed.x += by;
        // It may be on the next monitor now.
        let layout = &c.space.layout;
        let screen = layout.screens()[layout.index_at(self.bed)];
        self.edge = edge_of(&screen, self.side);
        c.teleport(c.anchor + Vec2::X * by);
    }

    /// Every frame counts.
    #[must_use]
    pub fn is_lively(&self) -> bool {
        !matches!(self.phase, Phase::Off | Phase::Sleeps)
            || (self.stays > 0.0 && self.faded > 0.0)
            || self.cloud.is_some()
    }

    /// How much of the picture is left.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        lerp(1.0, FAINTEST, smoothstep(0.0, 1.0, self.faded))
    }

    /// Bed and letters.
    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// `is_blocked`: the figure plays something else.
    pub fn update(&mut self, delta: f32, is_blocked: bool, c: &mut Controller) {
        self.time += delta;
        self.props.clear();
        let in_bed = !matches!(self.phase, Phase::Off | Phase::Leaves | Phase::BedGoes);
        if in_bed && (!c.is_free() || c.is_walking() || is_blocked) {
            // Taken away by the user, or something more important came up.
            self.let_go(Phase::BedGoes, c);
        }
        let height = c.height_px();
        match self.phase {
            Phase::Off if self.is_wanted && !is_blocked => {
                c.leave_seat();
                self.enter(Phase::Leaves);
            }
            Phase::Leaves if is_blocked => self.enter(Phase::Off),
            Phase::Leaves => self.walk_to_the_edge(c),
            Phase::Vanishes => {
                self.step(1.0, LEAVE_SPEED * height * delta, c);
                if self.beyond(c) > height * 0.5 {
                    c.visible = false;
                    self.enter(Phase::Away);
                }
            }
            Phase::Away if self.time >= AWAY_S => {
                c.visible = true;
                c.teleport(vec2(self.out(height * (LENGTH + REACH)), self.bed.y));
                self.enter(Phase::Pushes);
            }
            Phase::Pushes => self.push(height * delta, c),
            Phase::WalksAround => self.walk_around(c),
            Phase::LiesDown => {
                self.way = (self.way + delta).min(WAY_S);
                self.lie(c);
                if self.way >= WAY_S {
                    show_asleep(true, c);
                    self.enter(Phase::Sleeps);
                }
            }
            Phase::Sleeps => self.lie(c),
            Phase::GetsUp => {
                self.way = (self.way - delta * UP_SPEED).max(0.0);
                self.lie(c);
                if self.way <= 0.0 {
                    self.stand_up(c);
                }
            }
            Phase::BedGoes if self.time >= BED_GOES_S + STEPS_BACK_S => {
                self.is_before_bed = false;
                self.enter(Phase::Off);
            }
            Phase::BedGoes if self.is_before_bed => {
                let share = 1.0 - smoothstep(0.0, STEPS_BACK_S, self.time - BED_GOES_S);
                if c.is_free() && !c.is_walking() {
                    c.offset(Vec3::Z * STANDS.y * share * c.rig().height());
                } else {
                    self.is_before_bed = false;
                    c.offset(Vec3::ZERO);
                }
            }
            _ => {}
        }
        self.fade(delta, c);
        self.furnish(c);
        self.change(delta, c);
    }

    /// Puts on its pajamas where nobody sees it, and its clothes in a cloud.
    fn change(&mut self, delta: f32, c: &mut Controller) {
        match self.phase {
            Phase::Away
            | Phase::Pushes
            | Phase::WalksAround
            | Phase::LiesDown
            | Phase::Sleeps
            | Phase::GetsUp => {
                self.cloud = None;
                c.rig_mut().set_pajamas(true);
            }
            _ => {}
        }
        let Some(time) = &mut self.cloud else {
            return;
        };
        *time += delta;
        let share = *time / CLOUD_S;
        if share > 0.5 {
            c.rig_mut().set_pajamas(false);
        }
        if share >= 1.0 {
            self.cloud = None;
        } else if share > 0.0 {
            puff(share, c, &mut self.props);
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }

    /// The figure is as it was before, wherever it is now.
    fn let_go(&mut self, next: Phase, c: &mut Controller) {
        if self.phase == Phase::Pushes {
            // The bed stays where it got to.
            let way = c.height_px() * (REACH + LENGTH * 0.5);
            self.bed.x = c.anchor.x - self.side.sign() * way;
        }
        // Away nobody sees it.
        self.cloud = Some(match self.phase {
            Phase::Vanishes | Phase::Away => CLOUD_S,
            Phase::GetsUp if self.way <= 0.0 => -BED_GOES_S - STEPS_BACK_S,
            _ => 0.0,
        });
        show_asleep(false, c);
        c.visible = true;
        c.offset(Vec3::ZERO);
        c.rig_mut().set_tilt(0.0);
        let at = c.rig().position();
        c.rig_mut().set_hand_targets(at, at, 0.0);
        c.rig_mut().set_sole_targets(at, at, 0.0);
        c.rig_mut().set_folded(0.0, 0.0);
        c.rig_mut().set_effort(0.0, 0.0);
        c.set_expression(Expression::Strain, 0.0, 300);
        c.set_look_target(LookTarget::Cursor);
        if c.is_free() && !c.is_walking() {
            c.turn_to(0.0);
            c.rig_mut().set_body_state(BodyState::Idle);
            if self.beyond(c) > 0.0 {
                // Back to where it can be seen.
                let inside = self.out(-c.height_px() * (REACH + ROOM));
                c.teleport(vec2(self.edge, self.bed.y));
                c.move_to(vec2(inside, self.bed.y), Locomotion::Walk, 0.0);
            }
        }
        self.enter(next);
    }

    /// So many pixels beyond the edge.
    fn out(&self, pixels: f32) -> f32 {
        self.edge + self.side.sign() * pixels
    }

    /// How far the figure is beyond the edge (pixels).
    fn beyond(&self, c: &Controller) -> f32 {
        (c.anchor.x - self.edge) * self.side.sign()
    }

    fn walk_to_the_edge(&mut self, c: &mut Controller) {
        if !c.is_free() || c.is_walking() {
            return;
        }
        let height = c.height_px();
        let (index, side) = nearest_end(c);
        let screen = c.space.layout.screens()[index];
        self.side = side;
        self.edge = edge_of(&screen, side);
        // Where the figure stands when the bed is in its place.
        let bed = self.out(-height * (ROOM + REACH + LENGTH * 0.5));
        self.bed = vec2(bed, screen.floor);
        let door = c
            .space
            .layout
            .walkable_x(c.anchor, self.out(-3.0), height * 0.2);
        let way = (door - c.anchor.x) * side.sign();
        if way > 2.0 {
            let speed = (LEAVE_SPEED * height).max(way / LONGEST_WAY_S);
            c.move_to(vec2(door, screen.floor), Locomotion::Walk, speed);
            return;
        }
        let speed = LEAVE_SPEED * height / c.space.pixels_per_meter();
        c.rig_mut().set_walk_speed(speed);
        c.turn_to(side.sign());
        c.rig_mut().set_body_state(BodyState::Walk);
        self.enter(Phase::Vanishes);
    }

    /// Walks where no monitor is, outwards or back (`way` = -1).
    fn step(&self, way: f32, pixels: f32, c: &mut Controller) {
        let x = c.anchor.x + way * self.side.sign() * pixels;
        c.teleport(vec2(x, self.bed.y));
    }

    fn push(&mut self, height_step: f32, c: &mut Controller) {
        let height = c.height_px();
        // Gives a jolt with every step.
        let jolt = 1.0 + 0.45 * (self.time * TAU * 1.1).sin();
        let left = self.beyond(c) + height * ROOM;
        let step = (PUSH_SPEED * jolt * height_step).min(left.max(0.0));
        self.step(-1.0, step, c);
        c.turn_to(-self.side.sign());
        c.set_effort(0.7, 0.8);
        c.set_expression(Expression::Strain, 0.5, 200);
        let at = |z: f32| self.at(c, vec3(LENGTH * 0.5 + 0.02, MATTRESS + 0.2, z));
        // Facing to the left its left hand is nearer to the user.
        let (left_hand, right_hand) = self.mirrored(at(0.09), at(-0.09));
        c.rig_mut().set_hand_targets(left_hand, right_hand, 1.0);
        if left <= step + 0.5 {
            let rest = c.rig().position();
            c.rig_mut().set_hand_targets(rest, rest, 0.0);
            c.set_effort(0.0, 0.0);
            c.set_expression(Expression::Strain, 0.0, 300);
            let speed = 0.75 * height / c.space.pixels_per_meter();
            c.rig_mut().set_walk_speed(speed);
            c.rig_mut().set_body_state(BodyState::Walk);
            self.enter(Phase::WalksAround);
        }
    }

    /// The figure stands on the floor there, seen from the middle of the bed.
    fn stand(&self, at: Vec2, c: &mut Controller) {
        let sign = self.side.sign();
        c.teleport(vec2(self.bed.x + sign * at.x * c.height_px(), self.bed.y));
        let meters = c.rig().height();
        c.offset(Vec3::Z * at.y * meters);
    }

    /// In a curve from the end of the bed to the middle of its long side.
    fn walk_around(&mut self, c: &mut Controller) {
        let share = (self.time / AROUND_S).min(1.0);
        let from = vec2(LENGTH * 0.5 + REACH, 0.0);
        let corner = vec2(LENGTH * 0.5 + REACH * 0.9, STANDS.y * 1.35);
        let (a, b) = (from.lerp(corner, share), corner.lerp(STANDS, share));
        self.stand(a.lerp(b, share), c);
        let ahead = b - a;
        // 0 = to the user, 1 = along the bed.
        let along = (-ahead.x).atan2(ahead.y.max(0.0)) / FRAC_PI_2;
        let turns = 1.0 - smoothstep(0.78, 0.95, share);
        c.turn_to(-self.side.sign() * along * turns);
        if share >= 1.0 {
            self.way = 0.0;
            c.rig_mut().set_body_state(BodyState::Lie);
            self.enter(Phase::LiesDown);
        }
    }

    /// Stands on its feet again, before the bed.
    fn stand_up(&mut self, c: &mut Controller) {
        self.let_go(Phase::BedGoes, c);
        self.stand(STANDS, c);
        self.is_before_bed = true;
    }

    /// Where it is on its way into the bed: sits down on the edge, swings the
    /// legs in with the trunk leaning to the pillow, sits up to reach for the
    /// blanket and pulls it along as it lies back.
    fn lie(&mut self, c: &mut Controller) {
        let t = self.way;
        let sits = smoothstep(0.0, 1.2, t);
        let lifts = smoothstep(1.7, 2.6, t);
        let turns = smoothstep(1.9, 3.1, t);
        let reaches = smoothstep(2.8, 3.5, t);
        let back = smoothstep(3.7, 5.9, t);
        self.cover = 0.55 * smoothstep(3.5, 4.5, t) + 0.45 * smoothstep(4.3, 6.0, t);

        let meters = c.rig().height();
        let sign = self.side.sign();
        let hips_up = c.rig().hips_height() / meters;
        // The trunk: to the pillow while the legs come up, then all the way back.
        let aside = 0.38 * smoothstep(1.7, 2.4, t) * (1.0 - smoothstep(2.6, 3.4, t));
        let tilt = lerp(aside, FRAC_PI_2, back);
        let facing = lerp(-turns, FACING, back);
        // Bends forward to sit down, and for the blanket.
        let bend = 0.85 * (sits * (1.0 - smoothstep(0.7, 1.6, t)) * 2.0).min(1.0)
            + 0.9 * reaches * (1.0 - smoothstep(0.0, 0.5, back));

        let stands = vec3(STANDS.x, hips_up, STANDS.y);
        let lies = vec3(FEET + hips_up, MATTRESS + LIES, 0.0);
        let hips = stands.lerp(SITS, sits).lerp(lies, turns);
        // The figure turns around its feet, so they are where the hips want them.
        let feet = hips - vec3(tilt.sin(), tilt.cos(), 0.0) * hips_up;
        c.teleport(vec2(self.bed.x + sign * hips.x * c.height_px(), self.bed.y));
        c.offset(vec3(sign * (feet.x - hips.x), feet.y, feet.z) * meters);
        c.turn_to(sign * facing);

        // The feet stay on the floor until the legs swing in around the hips.
        let reach = lerp(lerp(STANDS.y - SITS.z, 0.4, turns), 0.53, back);
        let yaw = facing * FRAC_PI_2;
        let (ahead, left) = (vec2(yaw.sin(), yaw.cos()), vec2(yaw.cos(), -yaw.sin()));
        let over = 0.07 * (lifts * PI).sin();
        let ankle = |out: f32| {
            let swung = vec2(hips.x, hips.z) + ahead * reach + left * out * sign;
            let stood = STANDS + vec2(out * sign, 0.0);
            let at = stood.lerp(swung, smoothstep(1.6, 1.9, t));
            self.at(
                c,
                vec3(at.x, lerp(ANKLE, MATTRESS + ANKLE, lifts) + over, at.y),
            )
        };
        let (left_sole, right_sole) = (ankle(APART), ankle(-APART));

        // First on the edge beside it, then the hand at the pillow carries it.
        let edge = |side: f32| vec3(SITS.x + side * 0.14, MATTRESS + 0.02, 0.17);
        let props = vec3(lies.x + 0.24, MATTRESS + 0.02, 0.1);
        let thigh = vec3(
            hips.x + ahead.x * 0.17,
            hips.y + 0.06,
            hips.z + ahead.y * 0.17,
        );
        let hem = |z: f32| vec3(self.blanket_end() + 0.01, MATTRESS + LIES + 0.07, z);
        // In the end one arm is around the bear.
        let hugs = smoothstep(4.4, 4.9, t);
        let bear = self.bear().0 + vec3(-0.01, 0.0, 0.05);
        let near = edge(1.0).lerp(props, lifts).lerp(hem(0.1), reaches);
        let near = near.lerp(bear, hugs);
        let far = edge(-1.0).lerp(thigh, lifts).lerp(hem(-0.02), reaches);
        let (left_hand, right_hand) = self.mirrored(self.at(c, near), self.at(c, far));

        let rig = c.rig_mut();
        rig.set_tilt(sign * tilt);
        rig.set_effort(bend * 2.0, 0.0);
        rig.set_hand_targets(left_hand, right_hand, smoothstep(0.5, 1.2, t));
        let placed = smoothstep(0.0, 0.15, t) * (1.0 - smoothstep(5.2, 6.0, t));
        rig.set_sole_targets(left_sole, right_sole, placed);
        let toes = turns * (FRAC_PI_2 - tilt) * 0.8;
        rig.set_folded(sits * (1.0 - back), toes);
        c.set_look_target(LookTarget::User);
    }

    /// Where the bear is, and how far it is tipped to the pillow.
    fn bear(&self) -> (Vec3, f32) {
        let share = smoothstep(4.9, 6.0, self.way);
        let lifted = Vec3::Y * 0.05 * (share * PI).sin();
        (
            BEAR_SITS.0.lerp(BEAR_LIES.0, share) + lifted,
            lerp(BEAR_SITS.1, BEAR_LIES.1, share),
        )
    }

    /// Left and right hand; on the left side of the desktop they change roles.
    fn mirrored<T>(&self, left: T, right: T) -> (T, T) {
        match self.side {
            Side::Right => (left, right),
            Side::Left => (right, left),
        }
    }

    fn fade(&mut self, delta: f32, c: &Controller) {
        let half = c.height_px() * vec2(LENGTH * 0.5, 0.35);
        let around = Rect {
            min: self.bed - half * vec2(1.0, 2.0),
            max: self.bed + half * Vec2::X,
        };
        if self.phase != Phase::Sleeps || around.contains(c.pointer) {
            self.stays = STAYS_S;
        }
        self.stays = (self.stays - delta).max(0.0);
        if self.stays > 0.0 {
            self.faded = move_toward(self.faded, 0.0, delta / RETURN_S);
            if self.phase == Phase::Off {
                self.stays = 0.0;
            }
        } else if self.phase == Phase::Sleeps && self.time > FADES_AFTER_S {
            self.faded = move_toward(self.faded, 1.0, delta / FADE_S);
        }
    }

    // --- Bed --------------------------------------------------------------------

    /// A point of the bed in the world.
    fn at(&self, c: &Controller, p: Vec3) -> Vec3 {
        let height = c.rig().height();
        let mut middle = c.space.screen_to_world(self.bed, 0.0);
        if self.phase == Phase::Pushes {
            let way = self.side.sign() * (REACH + LENGTH * 0.5);
            middle = c.ground() - Vec3::X * way * height;
        }
        middle + vec3(p.x * self.side.sign(), p.y, p.z) * height
    }

    /// Below the blanket nothing of the figure is drawn, else wide clothes
    /// stick out of it: up to this x in the world, the middle of the hem, seen
    /// from its feet.
    #[must_use]
    pub fn covered_to(&self, c: &Controller) -> Option<Cover> {
        let is_covered = matches!(self.phase, Phase::LiesDown | Phase::Sleeps | Phase::GetsUp)
            && self.cover > 0.0;
        is_covered.then(|| Cover {
            x: self.at(c, Vec3::X * (self.blanket_end() - HEM)).x,
            is_right: self.side == Side::Left,
        })
    }

    fn blanket_end(&self) -> f32 {
        lerp(BLANKET.0 + 0.12, BLANKET.1, self.cover)
    }

    fn furnish(&mut self, c: &Controller) {
        let shows = match self.phase {
            Phase::Off | Phase::Leaves | Phase::Vanishes | Phase::Away => return,
            Phase::BedGoes if self.time >= BED_GOES_S => return,
            Phase::BedGoes => 1.0 - self.time / BED_GOES_S,
            _ => 1.0,
        };
        let height = c.rig().height();
        let whole = Affine3A::from_translation(self.at(c, Vec3::ZERO))
            * Affine3A::from_scale(Vec3::splat(height));
        let sign = self.side.sign();
        let mut props = Vec::with_capacity(104);
        // The shapes are symmetric: it is enough to mirror where and how they are.
        let mut add = |shape, size: Vec3, turn: Quat, at: Vec3, color: [f32; 4]| {
            let at = vec3(at.x * sign, at.y, at.z);
            props.push(Prop {
                shape,
                transform: whole * Affine3A::from_scale_rotation_translation(size, turn, at),
                color: [color[0], color[1], color[2], color[3] * shows],
            });
        };
        let flat = Quat::IDENTITY;
        let end = LENGTH * 0.5;
        let brass = [0.99, 0.73, 0.34, 1.];
        let velvet = [0.53, 0.4, 0.79, 1.];
        let blush = [0.98, 0.67, 0.75, 1.];
        add(
            PropShape::Soft,
            vec3(1.58, 0.12, 1.),
            flat,
            vec3(0., 0.035, -0.25),
            [0.09, 0.05, 0.18, 0.45],
        );
        for (x, high) in [(end, 0.52), (-end, 0.36)] {
            let board = vec3(0.035, high - 0.05, DEPTH);
            add(
                PropShape::Cube,
                vec3(0.057, 0.033, DEPTH),
                flat,
                vec3(x, high, 0.),
                WOOD_LIGHT,
            );
            add(
                PropShape::Sphere,
                vec3(0.06, 0.18, DEPTH * 0.94),
                flat,
                vec3(x, high - 0.025, 0.),
                WOOD,
            );
            add(
                PropShape::Sphere,
                vec3(0.076, 0.18, DEPTH * 0.84),
                flat,
                vec3(x, high - 0.048, 0.),
                velvet,
            );
            for z in [-0.095, 0., 0.095] {
                add(
                    PropShape::Sphere,
                    vec3(0.086, 0.022, 0.022),
                    flat,
                    vec3(x, high - 0.042, z),
                    brass,
                );
            }
            add(
                PropShape::Cube,
                board,
                flat,
                vec3(x, high * 0.5 + 0.02, 0.0),
                WOOD,
            );
            for z in [-DEPTH * 0.5, DEPTH * 0.5] {
                let post = vec3(0.045, high, 0.045);
                add(
                    PropShape::Cylinder,
                    post,
                    flat,
                    vec3(x, high * 0.5, z),
                    WOOD_LIGHT,
                );
                for level in [0.035, high - 0.055, high] {
                    add(
                        PropShape::Cylinder,
                        vec3(0.062, 0.018, 0.062),
                        flat,
                        vec3(x, level, z),
                        brass,
                    );
                }
                let knob = Vec3::splat(0.072);
                add(
                    PropShape::Sphere,
                    knob,
                    flat,
                    vec3(x, high + 0.035, z),
                    WOOD_LIGHT,
                );
            }
        }
        let frame = vec3(LENGTH, 0.07, DEPTH);
        add(PropShape::Cube, frame, flat, Vec3::Y * 0.13, WOOD);
        for z in [-0.235, 0.235] {
            for level in [0.1, 0.176] {
                add(
                    PropShape::Cube,
                    vec3(LENGTH, 0.019, 0.026),
                    flat,
                    vec3(0., level, z),
                    WOOD_LIGHT,
                );
            }
            for x in [-0.55, -0.48, 0.48, 0.55] {
                add(
                    PropShape::Sphere,
                    Vec3::splat(0.025),
                    flat,
                    vec3(x, 0.136, z),
                    brass,
                );
            }
        }
        let mattress = vec3(LENGTH - 0.05, 0.11, DEPTH - 0.02);
        add(
            PropShape::Cube,
            mattress,
            flat,
            Vec3::Y * (MATTRESS - 0.055),
            SHEET,
        );
        let pillow = vec3(0.29, 0.125, DEPTH * 0.92);
        let tipped = Quat::from_rotation_z(0.25 * sign);
        add(
            PropShape::Sphere,
            pillow,
            tipped,
            vec3(end - 0.14, MATTRESS + 0.03, 0.0),
            PILLOW,
        );

        add(
            PropShape::Sphere,
            vec3(0.31, 0.083, 0.44),
            tipped,
            vec3(end - 0.145, MATTRESS + 0.007, 0.),
            blush,
        );
        let (middle, tipped) = self.bear();
        let over = Quat::from_rotation_z(tipped);
        for (size, at, color) in BEAR {
            add(
                PropShape::Sphere,
                size,
                Quat::from_rotation_z(tipped * sign),
                middle + over * at,
                color,
            );
        }
        // The blanket: a long round hill, a little higher with every breath.
        let breath = 1.0 + 0.035 * (self.time * TAU / 4.6).sin();
        let (from, to) = (BLANKET.0, self.blanket_end());
        let along = Quat::from_rotation_z(FRAC_PI_2);
        let hill = vec3(0.35 * breath, to - from, DEPTH + 0.03);
        let y = MATTRESS + 0.003;
        add(
            PropShape::Cylinder,
            hill,
            along,
            vec3((from + to) * 0.5, y, 0.0),
            COVER,
        );
        // Padded channels follow the changing length and the sleeping figure's breath.
        let span = (to - from - 0.063) / 6.;
        for i in 0..6u8 {
            let x = from + span * (0.5 + f32::from(i));
            let tint = if i % 2 == 0 {
                velvet
            } else {
                [0.47, 0.35, 0.72, 1.]
            };
            add(
                PropShape::Cylinder,
                vec3(hill.x + 0.018, span * 0.96, hill.z + 0.018),
                along,
                vec3(x, y, 0.),
                tint,
            );
            for z in [-1., 1.] {
                let drop = 0.142 + 0.012 * (f32::from(i) * 2.4).sin();
                add(
                    PropShape::Sphere,
                    vec3(span * 1.36, drop * 1.6, 0.078),
                    flat,
                    vec3(x, y - 0.022, z * 0.225),
                    tint,
                );
                let star = vec3(x, y + 0.016, z * 0.265);
                for a in [0., FRAC_PI_2] {
                    add(
                        PropShape::Sphere,
                        vec3(span * 0.095, span * 0.43, 0.009),
                        Quat::from_rotation_z(a),
                        star,
                        if i % 2 == 0 { brass } else { STRIPE },
                    );
                }
            }
        }
        // The feet stick up below it.
        let toes = vec3(0.2, hill.x + 0.012, hill.z * 0.75);
        add(
            PropShape::Sphere,
            toes,
            flat,
            vec3(FEET + 0.02, y, 0.0),
            COVER,
        );
        let foot = vec3(0.09, hill.x, hill.z);
        add(PropShape::Sphere, foot, flat, vec3(from, y, 0.0), COVER);
        add(
            PropShape::Cylinder,
            vec3(hill.x + 0.034, 0.014, hill.z + 0.034),
            along,
            vec3(to - 0.061, y, 0.),
            blush,
        );
        let hem = vec3(hill.x + 0.039, 0.055, hill.z + 0.039);
        add(
            PropShape::Cylinder,
            hem,
            along,
            vec3(to - HEM, y, 0.0),
            STRIPE,
        );

        if self.phase == Phase::Sleeps {
            self.snore(&mut props, whole, height);
        }
        self.props = props;
    }

    /// z Z z: rise from the head, grow, sway and dissolve.
    fn snore(&self, props: &mut Vec<Prop>, whole: Affine3A, height: f32) {
        const EVERY_S: f32 = 1.3;
        const LIVES_S: f32 = 3.9;
        let newest = (self.time / EVERY_S).floor();
        for i in 0..3_u8 {
            let number = newest - f32::from(i);
            let age = (self.time - number * EVERY_S) / LIVES_S;
            if number < 0.0 || age >= 1.0 {
                continue;
            }
            // Every second one is a large Z.
            let large = if number % 2.0 == 0.0 { 0.75 } else { 1.15 };
            let size = 0.11 * large * (0.45 + 0.75 * age);
            let sway = 0.035 * (age * TAU * 1.2 + number).sin();
            let x = (0.36 - 0.16 * age + sway) * self.side.sign();
            let at = vec3(x, MATTRESS + 0.27 + 0.52 * age, 0.2);
            let turn = Quat::from_rotation_z(0.25 * (age * TAU + number).sin());
            let alpha = smoothstep(0.0, 0.12, age) * (1.0 - smoothstep(0.65, 1.0, age));
            let points: Vec<Vec3> = [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
                .into_iter()
                .map(|(x, y)| {
                    let corner = turn * vec3(x * 0.42, y * 0.5, 0.0) * size;
                    whole.transform_point3(at + corner)
                })
                .collect();
            let behind: Vec<Vec3> = points
                .iter()
                .map(|p| *p - Vec3::Z * 0.03 * height)
                .collect();
            let mut write = |points, thick: f32, color: [f32; 4]| {
                props.push(Prop {
                    shape: PropShape::Tube {
                        points,
                        radius: size * thick * height,
                    },
                    transform: Affine3A::IDENTITY,
                    color: [color[0], color[1], color[2], alpha],
                });
            };
            write(behind, 0.17, LETTER_EDGE);
            write(points, 0.1, LETTER);
        }
    }
}

/// Size, place and color of everything the bear is made of, seen from its middle.
const BEAR: [(Vec3, Vec3, [f32; 4]); 20] = {
    const FUR: [f32; 4] = [0.72, 0.5, 0.33, 1.0];
    const LIGHT: [f32; 4] = [0.93, 0.79, 0.62, 1.0];
    const DARK: [f32; 4] = [0.16, 0.1, 0.1, 1.0];
    const BOW: [f32; 4] = [0.88, 0.32, 0.45, 1.0];
    [
        (vec3(0.088, 0.1, 0.075), Vec3::ZERO, FUR),
        (vec3(0.056, 0.068, 0.02), vec3(0.0, -0.004, 0.032), LIGHT),
        (vec3(0.088, 0.08, 0.074), vec3(0.0, 0.078, 0.0), FUR),
        (vec3(0.034, 0.034, 0.02), vec3(-0.035, 0.112, 0.0), FUR),
        (vec3(0.034, 0.034, 0.02), vec3(0.035, 0.112, 0.0), FUR),
        (vec3(0.02, 0.02, 0.008), vec3(-0.035, 0.112, 0.009), LIGHT),
        (vec3(0.02, 0.02, 0.008), vec3(0.035, 0.112, 0.009), LIGHT),
        (vec3(0.04, 0.03, 0.026), vec3(0.0, 0.066, 0.032), LIGHT),
        (vec3(0.014, 0.01, 0.01), vec3(0.0, 0.073, 0.045), DARK),
        (vec3(0.01, 0.012, 0.007), vec3(-0.019, 0.089, 0.0325), DARK),
        (vec3(0.01, 0.012, 0.007), vec3(0.019, 0.089, 0.0325), DARK),
        (vec3(0.034, 0.055, 0.034), vec3(-0.046, 0.008, 0.018), FUR),
        (vec3(0.034, 0.055, 0.034), vec3(0.046, 0.008, 0.018), FUR),
        (vec3(0.04, 0.04, 0.066), vec3(-0.03, -0.04, 0.034), FUR),
        (vec3(0.04, 0.04, 0.066), vec3(0.03, -0.04, 0.034), FUR),
        (vec3(0.026, 0.026, 0.01), vec3(-0.03, -0.04, 0.066), LIGHT),
        (vec3(0.026, 0.026, 0.01), vec3(0.03, -0.04, 0.066), LIGHT),
        (vec3(0.026, 0.02, 0.012), vec3(-0.014, 0.039, 0.036), BOW),
        (vec3(0.026, 0.02, 0.012), vec3(0.014, 0.039, 0.036), BOW),
        (vec3(0.011, 0.011, 0.013), vec3(0.0, 0.039, 0.04), BOW),
    ]
};

/// Little clouds in front of the whole figure, that grow and dissolve.
pub(crate) fn puff(share: f32, c: &Controller, props: &mut Vec<Prop>) {
    let height = c.rig().height();
    let feet = c.rig().position();
    let alpha = smoothstep(0.0, 0.35, share) * (1.0 - smoothstep(0.62, 1.0, share));
    for i in 0..26_u8 {
        let i = f32::from(i);
        // Evenly spread, but in no order the eye would see.
        let (x, y) = ((i * 0.618).fract() - 0.5, (i + 0.5) / 26.0);
        let grows = 0.65 + 0.5 * share + 0.12 * (i * 2.4).sin();
        let at = vec3(x * 0.44 * (0.8 + 0.5 * share), y * 1.04, 0.24);
        let tint = 0.94 + 0.05 * (i * 1.7).sin();
        props.push(Prop {
            shape: PropShape::Soft,
            transform: Affine3A::from_scale_rotation_translation(
                Vec3::splat(0.42 * grows * height),
                Quat::IDENTITY,
                feet + at * height,
            ),
            color: [tint, tint, 1.0, alpha],
        });
    }
}

fn show_asleep(asleep: bool, c: &mut Controller) {
    c.set_expression(Expression::Blink, if asleep { 1.0 } else { 0.0 }, EYES_MS);
}

fn edge_of(screen: &Screen, side: Side) -> f32 {
    match side {
        Side::Left => screen.rect.x as f32,
        Side::Right => screen.rect.right() as f32,
    }
}

/// The nearer end of the monitors it can walk between, and the monitor there.
/// If it stays on its monitor, the ends of that one, if possible one where no
/// other monitor begins.
fn nearest_end(c: &Controller) -> (usize, Side) {
    let layout = &c.space.layout;
    let own = layout.index_at(c.anchor);
    let way =
        |(index, side): (usize, Side)| (edge_of(&layout.screens()[index], side) - c.anchor.x).abs();
    let (left, right) = if c.stays_on_monitor {
        let is_outer = |side| layout.neighbour(own, side).is_none();
        match Side::BOTH.map(is_outer) {
            [true, false] => return (own, Side::Left),
            [false, true] => return (own, Side::Right),
            _ => (own, own),
        }
    } else {
        let chain = layout.walkway(own);
        (chain[0], chain[chain.len() - 1])
    };
    let ends = ((left, Side::Left), (right, Side::Right));
    if way(ends.0) < way(ends.1) {
        ends.0
    } else {
        ends.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller_and_rig, run};

    fn play(b: &mut Bedtime, c: &mut Controller, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            run(c, DT);
            b.update(DT, false, c);
        }
    }

    fn until(b: &mut Bedtime, c: &mut Controller, phase: Phase) {
        for _ in 0..(40.0 / DT) as usize {
            if b.phase == phase {
                return;
            }
            play(b, c, DT * 1.5);
        }
        panic!("never {phase:?}, but {:?}", b.phase);
    }

    #[test]
    fn sleeps_at_the_nearer_edge() {
        for (stays, x, edge) in [
            // Not in the middle of the desktop, although that is nearer.
            (true, -600.0, -2400.0),
            (false, -600.0, -2400.0),
            (true, 300.0, 2560.0),
            (false, 300.0, 2560.0),
            (false, 1500.0, 2560.0),
        ] {
            let (mut c, _seen) = controller_and_rig();
            let floor = c.space.layout.floor_at(vec2(x, 1000.0));
            c.teleport(vec2(x, floor));
            c.stays_on_monitor = stays;
            let mut b = Bedtime::default();
            b.start();
            play(&mut b, &mut c, 40.0);
            assert_eq!(b.phase, Phase::Sleeps);
            assert_eq!(b.edge, edge);
            let inside = (edge - b.bed.x) * b.side.sign();
            assert!((0.0..1000.0).contains(&inside), "{}", b.bed.x);
        }
    }

    #[test]
    fn fetches_its_bed_sleeps_and_fades() {
        let (mut c, seen) = controller_and_rig();
        c.pointer = vec2(0.0, 0.0);
        let mut b = Bedtime::default();
        b.start();
        until(&mut b, &mut c, Phase::Away);
        assert!(!c.visible && c.anchor.x > 2560.0, "it left the desktop");
        until(&mut b, &mut c, Phase::Pushes);
        play(&mut b, &mut c, 0.5);
        assert_eq!(seen.borrow().state, BodyState::Strain);
        assert!(c.visible && b.props().len() > 10);
        until(&mut b, &mut c, Phase::Sleeps);
        assert!((seen.borrow().tilt - FRAC_PI_2).abs() < 1e-3);
        assert!(seen.borrow().pajamas);
        assert!(b.bed.x > 2560.0 * 0.8 && b.bed.x < 2560.0);
        let hem = b.covered_to(&c).expect("a blanket");
        assert!(!hem.is_right);
        let hem = hem.x;
        let (feet, head) = (b.at(&c, Vec3::X * FEET).x, b.at(&c, Vec3::X * 0.36).x);
        assert!(
            feet < hem && hem < head,
            "feet {feet}, hem {hem}, head {head}"
        );
        let bare = b.props().len();
        play(&mut b, &mut c, 4.0);
        assert!(b.props().len() >= bare + 4, "z Z z");
        assert!((b.opacity() - 1.0).abs() < 1e-6);
        play(&mut b, &mut c, FADES_AFTER_S + FADE_S);
        assert!((b.opacity() - FAINTEST).abs() < 1e-3);
        c.pointer = b.bed - Vec2::Y * 50.0;
        play(&mut b, &mut c, 1.0);
        assert!((b.opacity() - 1.0).abs() < 1e-6, "the pointer shows it");
        for p in b.props() {
            assert!(p.transform.is_finite());
        }

        b.stop(&mut c);
        until(&mut b, &mut c, Phase::Off);
        assert!(!b.is_playing() && b.cloud.is_some());
        play(&mut b, &mut c, CLOUD_S);
        assert!(b.props().is_empty() && !seen.borrow().pajamas);
        assert!(
            seen.borrow().position.z.abs() < 1e-6,
            "where it usually stands"
        );
        assert_eq!(b.covered_to(&c), None);
        assert_eq!(seen.borrow().state, BodyState::Idle);
        assert!(seen.borrow().tilt.abs() < 1e-6);
        assert!(c.anchor.x < 2560.0, "stands beside the bed");
    }

    /// No jump, neither on the way into the bed nor out of it, nor if it is
    /// woken halfway.
    #[test]
    fn sits_down_and_gets_up_without_a_jump() {
        for woken_after in [0.6, 2.4, 4.5, WAY_S] {
            let (mut c, seen) = controller_and_rig();
            let mut b = Bedtime::default();
            b.start();
            until(&mut b, &mut c, Phase::WalksAround);
            let mut before = None;
            let mut lay = 0.0;
            while b.phase != Phase::Off {
                play(&mut b, &mut c, DT * 1.5);
                if matches!(b.phase, Phase::LiesDown | Phase::Sleeps) {
                    lay += DT;
                    if lay >= woken_after {
                        b.stop(&mut c);
                    }
                }
                let seen = seen.borrow();
                // Its hips: the feet are not where it moves around.
                let up = vec3(seen.tilt.sin(), seen.tilt.cos(), 0.0) * 0.85;
                let hips = seen.position + up;
                if let Some((at, tilt)) = before.replace((hips, seen.tilt)) {
                    assert!(
                        hips.distance(at) < 0.05,
                        "{:?} at {}: {at} {hips}",
                        b.phase,
                        b.way
                    );
                    assert!((seen.tilt - tilt).abs() < 0.05, "{:?}", b.phase);
                }
            }
            assert!(!b.is_playing());
        }
    }

    /// The whole scene, mirrored.
    #[test]
    fn fetches_its_bed_from_the_left() {
        let (mut c, seen) = controller_and_rig();
        c.pointer = vec2(0.0, 0.0);
        c.teleport(vec2(-2000.0, 1290.0));
        let mut b = Bedtime::default();
        b.start();
        until(&mut b, &mut c, Phase::Away);
        assert!(!c.visible && c.anchor.x < -2400.0, "it left the desktop");
        until(&mut b, &mut c, Phase::Pushes);
        play(&mut b, &mut c, 0.5);
        assert_eq!(seen.borrow().facing, 1.0);
        let (left, right, _) = seen.borrow().hands;
        assert!(right.z > left.z, "the right hand is nearer to the user");
        assert!(b.at(&c, Vec3::ZERO).x > seen.borrow().position.x);
        until(&mut b, &mut c, Phase::Sleeps);
        assert!((seen.borrow().tilt + FRAC_PI_2).abs() < 1e-3);
        assert!(b.bed.x > -2400.0 && b.bed.x < -1900.0);
        let hem = b.covered_to(&c).expect("a blanket");
        let (feet, head) = (b.at(&c, Vec3::X * FEET).x, b.at(&c, Vec3::X * 0.36).x);
        assert!(hem.is_right && head < hem.x && hem.x < feet);
        b.stop(&mut c);
        until(&mut b, &mut c, Phase::Off);
        assert!(c.anchor.x > -2400.0, "stands beside the bed");
        // Woken while it is away it comes back over the same edge.
        b.start();
        until(&mut b, &mut c, Phase::Away);
        b.stop(&mut c);
        play(&mut b, &mut c, 5.0);
        assert!(c.visible && c.anchor.x > -2400.0);
    }

    #[test]
    fn whoever_is_carried_leaves_the_bed() {
        let (mut c, seen) = controller_and_rig();
        let mut b = Bedtime::default();
        b.start();
        until(&mut b, &mut c, Phase::Sleeps);
        c.pick_up(c.anchor);
        play(&mut b, &mut c, 1.0);
        assert!(seen.borrow().tilt.abs() < 1e-6);
        b.stop(&mut c);
        c.let_go();
        play(&mut b, &mut c, 6.0);
        assert!(!b.is_playing() && b.props().is_empty() && c.visible);
        assert!(!seen.borrow().pajamas);
    }

    #[test]
    fn woken_on_the_way_it_comes_back() {
        for phase in [Phase::Leaves, Phase::Vanishes, Phase::Away, Phase::Pushes] {
            let (mut c, seen) = controller_and_rig();
            let mut b = Bedtime::default();
            b.start();
            until(&mut b, &mut c, phase);
            b.stop(&mut c);
            play(&mut b, &mut c, 5.0);
            assert!(c.visible && !b.is_playing(), "{phase:?}");
            assert!(c.anchor.x < 2560.0, "{phase:?}");
            assert_eq!(seen.borrow().state, BodyState::Idle, "{phase:?}");
        }
    }
}
