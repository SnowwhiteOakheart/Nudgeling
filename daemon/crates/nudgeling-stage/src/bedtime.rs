//! How it goes to sleep: walks off the desktop, comes back pushing a bed into
//! the lower right corner, hops in, pulls the blanket up and snores (z Z z)
//! while the picture slowly fades. The pointer on the bed brings the picture
//! back; the daemon says when it wakes up.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Prop, PropShape};
use nudgeling_protocol::{Expression, Locomotion, LookTarget};

use crate::controller::Controller;
use crate::geom::{Rect, lerp, move_toward, smoothstep};
use crate::layout::Side;

/// Off the desktop it needs this long to find the bed (s).
const AWAY_S: f32 = 0.9;
const HOP_S: f32 = 0.95;
const COVER_S: f32 = 1.5;
const UNCOVER_S: f32 = 0.6;
/// The empty bed is gone after this time (s).
const BED_GOES_S: f32 = 0.7;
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

// The bed in body heights: x along it (the head is at +x), y up, z to the user.
const LENGTH: f32 = 1.24;
const DEPTH: f32 = 0.46;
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
/// Lying it turns a little to the user.
const FACING: f32 = -0.6;

const WOOD: [f32; 4] = [0.55, 0.36, 0.22, 1.0];
const WOOD_LIGHT: [f32; 4] = [0.68, 0.47, 0.3, 1.0];
const SHEET: [f32; 4] = [0.95, 0.95, 0.98, 1.0];
const PILLOW: [f32; 4] = [0.99, 0.98, 1.0, 1.0];
const COVER: [f32; 4] = [0.42, 0.4, 0.72, 1.0];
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
    HopsIn,
    CoversUp,
    Sleeps,
    Uncovers,
    HopsOut,
    /// Up again; only the bed is left.
    BedGoes,
}

#[derive(Debug, Default)]
pub struct Bedtime {
    phase: Phase,
    /// In this phase (s).
    time: f32,
    /// Somebody wants it to sleep.
    is_wanted: bool,
    /// Middle of the bed on the floor, desktop pixels.
    bed: Vec2,
    /// Right edge of the desktop there.
    edge: f32,
    /// How far the blanket is up, `0.0..=1.0`.
    cover: f32,
    /// How much of the picture has faded, `0.0..=1.0`.
    faded: f32,
    /// Not fading for this long (s).
    stays: f32,
    props: Vec<Prop>,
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
            Phase::HopsIn | Phase::CoversUp | Phase::Sleeps => {
                self.enter(Phase::Uncovers);
                show_asleep(false, c);
            }
            Phase::Leaves => {
                self.enter(Phase::Off);
                if c.is_free() {
                    c.stop_moving();
                }
            }
            Phase::Vanishes | Phase::Away => self.let_go(Phase::Off, c),
            Phase::Pushes => self.let_go(Phase::BedGoes, c),
            _ => {}
        }
    }

    /// Something else has to wait.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_wanted || !matches!(self.phase, Phase::Off | Phase::BedGoes)
    }

    /// Every frame counts.
    #[must_use]
    pub fn is_lively(&self) -> bool {
        !matches!(self.phase, Phase::Off | Phase::Sleeps) || self.stays > 0.0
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
                if c.anchor.x > self.edge + height * 0.5 {
                    c.visible = false;
                    self.enter(Phase::Away);
                }
            }
            Phase::Away if self.time >= AWAY_S => {
                c.visible = true;
                c.teleport(vec2(self.edge + height * (LENGTH + REACH), self.bed.y));
                self.enter(Phase::Pushes);
            }
            Phase::Pushes => self.push(height * delta, c),
            Phase::HopsIn => {
                self.lie(smoothstep(0.0, 1.0, self.time / HOP_S), c);
                if self.time >= HOP_S {
                    self.enter(Phase::CoversUp);
                }
            }
            Phase::CoversUp => {
                self.cover = smoothstep(0.0, 1.0, self.time / COVER_S);
                self.lie(1.0, c);
                self.hold_blanket(1.0, c);
                if self.time >= COVER_S {
                    show_asleep(true, c);
                    self.enter(Phase::Sleeps);
                }
            }
            Phase::Sleeps => {
                self.lie(1.0, c);
                self.hold_blanket(1.0 - smoothstep(0.0, 1.2, self.time), c);
            }
            Phase::Uncovers => {
                self.lie(1.0, c);
                self.cover = move_toward(self.cover, 0.0, delta / UNCOVER_S);
                if self.cover <= 0.0 {
                    self.enter(Phase::HopsOut);
                }
            }
            Phase::HopsOut => {
                self.lie(1.0 - smoothstep(0.0, 1.0, self.time / HOP_S), c);
                if self.time >= HOP_S {
                    self.let_go(Phase::BedGoes, c);
                }
            }
            Phase::BedGoes if self.time >= BED_GOES_S => self.enter(Phase::Off),
            _ => {}
        }
        self.fade(delta, c);
        self.furnish(c);
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }

    /// The figure is as it was before, wherever it is now.
    fn let_go(&mut self, next: Phase, c: &mut Controller) {
        if self.phase == Phase::Pushes {
            // The bed stays where it got to.
            self.bed.x = c.anchor.x - c.height_px() * (REACH + LENGTH * 0.5);
        }
        show_asleep(false, c);
        c.visible = true;
        c.offset(Vec3::ZERO);
        c.rig_mut().set_tilt(0.0);
        let at = c.rig().position();
        c.rig_mut().set_hand_targets(at, at, 0.0);
        c.rig_mut().set_effort(0.0, 0.0);
        c.set_expression(Expression::Strain, 0.0, 300);
        c.set_look_target(LookTarget::Cursor);
        if c.is_free() && !c.is_walking() {
            c.rig_mut().set_facing(0.0);
            c.rig_mut().set_body_state(BodyState::Idle);
            if c.anchor.x > self.edge {
                // Back to where it can be seen.
                let inside = self.edge - c.height_px() * (REACH + ROOM);
                c.teleport(vec2(self.edge, self.bed.y));
                c.move_to(vec2(inside, self.bed.y), Locomotion::Walk, 0.0);
            }
        }
        self.enter(next);
    }

    fn walk_to_the_edge(&mut self, c: &mut Controller) {
        if !c.is_free() || c.is_walking() {
            return;
        }
        let height = c.height_px();
        let screen = c.space.layout.screens()[right_end(c)];
        self.edge = screen.rect.right() as f32;
        // Where the figure stands when the bed is in its place.
        let stand = self.edge - height * ROOM;
        self.bed = vec2(stand - height * (REACH + LENGTH * 0.5), screen.floor);
        let door = c
            .space
            .layout
            .walkable_x(c.anchor, self.edge - 3.0, height * 0.2);
        if door - c.anchor.x > 2.0 {
            let speed = (LEAVE_SPEED * height).max((door - c.anchor.x) / LONGEST_WAY_S);
            c.move_to(vec2(door, screen.floor), Locomotion::Walk, speed);
            return;
        }
        let speed = LEAVE_SPEED * height / c.space.pixels_per_meter();
        c.rig_mut().set_walk_speed(speed);
        c.rig_mut().set_facing(1.0);
        c.rig_mut().set_body_state(BodyState::Walk);
        self.enter(Phase::Vanishes);
    }

    /// Walks where no monitor is.
    fn step(&self, way: f32, pixels: f32, c: &mut Controller) {
        c.teleport(vec2(c.anchor.x + way * pixels, self.bed.y));
    }

    fn push(&mut self, height_step: f32, c: &mut Controller) {
        let height = c.height_px();
        let goal = self.edge - height * ROOM;
        // Gives a jolt with every step.
        let jolt = 1.0 + 0.45 * (self.time * TAU * 1.1).sin();
        let left = c.anchor.x - goal;
        let step = (PUSH_SPEED * jolt * height_step).min(left.max(0.0));
        self.step(-1.0, step, c);
        c.rig_mut().set_facing(-1.0);
        c.set_effort(0.7, 0.8);
        c.set_expression(Expression::Strain, 0.5, 200);
        let at = |z: f32| self.at(c, vec3(LENGTH * 0.5 + 0.02, MATTRESS + 0.2, z));
        // It faces to the left: its left hand is nearer to the user.
        let (left_hand, right_hand) = (at(0.09), at(-0.09));
        c.rig_mut().set_hand_targets(left_hand, right_hand, 1.0);
        if left <= step + 0.5 {
            let rest = c.rig().position();
            c.rig_mut().set_hand_targets(rest, rest, 0.0);
            c.set_effort(0.0, 0.0);
            c.set_expression(Expression::Strain, 0.0, 300);
            c.rig_mut().set_body_state(BodyState::Lie);
            self.enter(Phase::HopsIn);
        }
    }

    /// `share`: 0 = stands beside the bed, 1 = lies in it.
    fn lie(&self, share: f32, c: &mut Controller) {
        let height = c.height_px();
        let stand = self.edge - height * ROOM;
        c.teleport(vec2(lerp(stand, self.bed.x, share), self.bed.y));
        // Feet first over the end of the bed.
        let hop = (share * PI).sin() * 0.42;
        let up = (MATTRESS + LIES) * share + hop;
        let meters = c.rig().height();
        c.offset(vec3(FEET * share, up, 0.0) * meters);
        c.rig_mut()
            .set_tilt(FRAC_PI_2 * smoothstep(0.1, 0.95, share));
        c.rig_mut().set_facing(FACING * share);
        c.set_look_target(LookTarget::User);
    }

    /// Both hands at the upper end of the blanket.
    fn hold_blanket(&self, weight: f32, c: &mut Controller) {
        let x = self.blanket_end() + 0.01;
        let at = |z: f32| self.at(c, vec3(x, MATTRESS + LIES + 0.07, z));
        let (left, right) = (at(0.1), at(-0.02));
        c.rig_mut().set_hand_targets(left, right, weight);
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
            middle = c.ground() - Vec3::X * (REACH + LENGTH * 0.5) * height;
        }
        middle + p * height
    }

    /// Below the blanket nothing of the figure is drawn, else wide clothes
    /// stick out of it: up to this x in the world, the middle of the hem.
    #[must_use]
    pub fn covered_to(&self, c: &Controller) -> Option<f32> {
        let is_covered = matches!(
            self.phase,
            Phase::CoversUp | Phase::Sleeps | Phase::Uncovers
        );
        is_covered.then(|| self.at(c, Vec3::X * (self.blanket_end() - HEM)).x)
    }

    fn blanket_end(&self) -> f32 {
        lerp(BLANKET.0 + 0.12, BLANKET.1, self.cover)
    }

    fn furnish(&mut self, c: &Controller) {
        let shows = match self.phase {
            Phase::Off | Phase::Leaves | Phase::Vanishes | Phase::Away => return,
            Phase::BedGoes => 1.0 - self.time / BED_GOES_S,
            _ => 1.0,
        };
        let height = c.rig().height();
        let whole = Affine3A::from_translation(self.at(c, Vec3::ZERO))
            * Affine3A::from_scale(Vec3::splat(height));
        let mut props = Vec::with_capacity(24);
        let mut add = |shape, size: Vec3, turn: Quat, at: Vec3, color: [f32; 4]| {
            props.push(Prop {
                shape,
                transform: whole * Affine3A::from_scale_rotation_translation(size, turn, at),
                color: [color[0], color[1], color[2], color[3] * shows],
            });
        };
        let flat = Quat::IDENTITY;
        let end = LENGTH * 0.5;
        for (x, high) in [(end, 0.52), (-end, 0.36)] {
            let board = vec3(0.035, high - 0.05, DEPTH);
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
                let knob = Vec3::splat(0.06);
                add(
                    PropShape::Sphere,
                    knob,
                    flat,
                    vec3(x, high + 0.015, z),
                    WOOD_LIGHT,
                );
            }
        }
        let frame = vec3(LENGTH, 0.07, DEPTH);
        add(PropShape::Cube, frame, flat, Vec3::Y * 0.13, WOOD);
        let mattress = vec3(LENGTH - 0.05, 0.11, DEPTH - 0.02);
        add(
            PropShape::Cube,
            mattress,
            flat,
            Vec3::Y * (MATTRESS - 0.055),
            SHEET,
        );
        let pillow = vec3(0.24, 0.12, DEPTH * 0.8);
        let tipped = Quat::from_rotation_z(0.25);
        add(
            PropShape::Sphere,
            pillow,
            tipped,
            vec3(end - 0.14, MATTRESS + 0.03, 0.0),
            PILLOW,
        );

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
        // The feet stick up below it.
        let toes = vec3(0.2, hill.x + 0.05, hill.z * 0.75);
        add(
            PropShape::Sphere,
            toes,
            flat,
            vec3(FEET + 0.02, y, 0.0),
            COVER,
        );
        let foot = vec3(0.09, hill.x, hill.z);
        add(PropShape::Sphere, foot, flat, vec3(from, y, 0.0), COVER);
        let hem = vec3(hill.x + 0.012, 0.055, hill.z + 0.012);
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
            let at = vec3(0.36 - 0.16 * age + sway, MATTRESS + 0.27 + 0.52 * age, 0.2);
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

fn show_asleep(asleep: bool, c: &mut Controller) {
    c.set_expression(Expression::Blink, if asleep { 1.0 } else { 0.0 }, EYES_MS);
}

/// The last monitor to the right that it can walk to; the one it is on, if it
/// stays there.
fn right_end(c: &Controller) -> usize {
    let layout = &c.space.layout;
    let mut index = layout.index_at(c.anchor);
    if c.stays_on_monitor {
        return index;
    }
    while let Some(next) = layout.neighbour(index, Side::Right) {
        index = next;
    }
    index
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
    fn sleeps_on_its_own_monitor_if_it_stays_there() {
        for (stays, right) in [(true, 0.0), (false, 2560.0)] {
            let (mut c, _seen) = controller_and_rig();
            c.teleport(vec2(-600.0, 1290.0));
            c.stays_on_monitor = stays;
            let mut b = Bedtime::default();
            b.start();
            play(&mut b, &mut c, 40.0);
            assert_eq!(b.phase, Phase::Sleeps);
            assert_eq!(b.edge, right);
            assert!(b.bed.x < right && b.bed.x > right - 1000.0, "{}", b.bed.x);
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
        assert!(b.bed.x > 2560.0 * 0.8 && b.bed.x < 2560.0);
        let hem = b.covered_to(&c).expect("a blanket");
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
        assert!(!b.is_playing() && b.props().is_empty());
        assert_eq!(b.covered_to(&c), None);
        assert_eq!(seen.borrow().state, BodyState::Idle);
        assert!(seen.borrow().tilt.abs() < 1e-6);
        assert!(c.anchor.x < 2560.0, "stands beside the bed");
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
