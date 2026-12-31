//! A few small things at the figure's favourite place. They are only there
//! while it is there as well, as its window goes with it.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, LazyLock};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropMesh, PropShape};
use nudgeling_protocol::{Keepsake, ScreenPoint};

use crate::controller::Controller;
use crate::furniture;
use crate::geom::{from_point, move_toward, smoothstep};
use crate::pastime::COVER;
use crate::weather_props::{mesh_at, quad, tube};

/// Where they stand beside the middle of the place, in body heights; the last
/// one lies on the floor below the figure.
const PLACES: [f32; 5] = [-0.6, -0.37, 0.36, 0.58, 0.0];
/// Behind the figure, so that it can walk past them.
const BEHIND: f32 = -0.14;
/// Half as wide and as high as the largest of them.
const ROOM: Vec2 = vec2(0.14, 0.34);
/// The figure is there within this distance.
const NEAR: f32 = 0.7;
/// They come and go within this time (s).
const COMES_S: f32 = 0.45;

const FABRIC: [f32; 4] = [0.55, 0.43, 0.72, 1.0];
const SEAM: [f32; 4] = [0.93, 0.8, 0.5, 1.0];
const PAPER: [f32; 4] = [0.97, 0.94, 0.86, 1.0];
const CLAY: [f32; 4] = [0.08, 0.4, 0.42, 1.0];
const SOIL: [f32; 4] = [0.27, 0.19, 0.14, 1.0];
const LEAF: [f32; 4] = [0.33, 0.62, 0.35, 1.0];
const YOUNG: [f32; 4] = [0.5, 0.75, 0.4, 1.0];
const WOOD: [f32; 4] = [0.66, 0.46, 0.28, 1.0];
const PEARL: [f32; 4] = [0.98, 0.72, 0.68, 1.0];
const METAL: [f32; 4] = [0.22, 0.24, 0.3, 1.0];
const GLOW: [f32; 4] = [1.0, 0.83, 0.42, 1.0];

#[derive(Debug, Default)]
pub struct Keepsakes {
    flame_time: f32,
    is_on: bool,
    /// One for each of [`PLACES`].
    items: [Option<Keepsake>; PLACES.len()],
    /// Desktop pixels; the height is that of the floor there.
    spot: Option<Vec2>,
    /// How much of each there is, `0.0..=1.0`.
    shown: [f32; PLACES.len()],
    is_moving: bool,
}

impl Keepsakes {
    pub const fn switch(&mut self, on: bool) {
        self.is_on = on;
    }

    pub fn set(&mut self, items: &[Option<Keepsake>], spot: Option<ScreenPoint>) {
        self.items = std::array::from_fn(|i| items.get(i).copied().flatten());
        self.spot = spot.map(from_point);
    }

    /// Something grows or shrinks.
    #[must_use]
    pub const fn is_moving(&self) -> bool {
        self.is_moving
    }

    /// `has_room`: the figure does nothing that needs the space around it.
    pub fn update(&mut self, delta: f32, has_room: bool, c: &Controller) {
        // The flickering repeats after that, and the time stays exact for weeks.
        self.flame_time = (self.flame_time + delta) % TAU;
        let height = c.height_px();
        let window = c.space.window();
        let mut is_there = self.is_on && has_room && c.visible && !c.is_carried();
        if let Some(spot) = &mut self.spot {
            // The monitors may have changed.
            let layout = &c.space.layout;
            let index = layout.index_at(vec2(spot.x, c.anchor.y));
            spot.y = layout.walk_height(index, spot.x);
            is_there &= (c.anchor.x - spot.x).abs() < NEAR * height
                && (c.anchor.y - spot.y).abs() < 0.05 * height;
        }
        self.is_moving = false;
        for (i, shown) in self.shown.iter_mut().enumerate() {
            let fits = self.spot.is_some_and(|spot| {
                let x = spot.x + PLACES[i] * height;
                x - ROOM.x * height > window.min.x && x + ROOM.x * height < window.max.x
            });
            let wanted = is_there && fits && self.items[i].is_some();
            let wanted = if wanted { 1.0 } else { 0.0 };
            let before = *shown;
            *shown = move_toward(before, wanted, delta / COMES_S);
            self.is_moving |= (*shown - before).abs() > 0.0;
        }
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let Some(spot) = self.spot else {
            return Vec::new();
        };
        let height = c.rig().height();
        let mut all = Vec::new();
        for ((item, shown), x) in self.items.iter().zip(self.shown).zip(PLACES) {
            let Some(item) = item.filter(|_| shown > 0.0) else {
                continue;
            };
            let floor = c.space.screen_to_world(spot, 0.0);
            let at = floor + vec3(x, 0.0, BEHIND) * height;
            let size = Vec3::splat(height * smoothstep(0.0, 1.0, shown).max(0.01));
            let place = Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, at);
            let mut thing = Parts {
                place,
                size: size.x,
                all: &mut all,
            };
            match item {
                Keepsake::Cushion => cushion(&mut thing),
                Keepsake::Plant => plant(&mut thing),
                Keepsake::Cup => cup(&mut thing),
                Keepsake::Shell => shell(&mut thing),
                Keepsake::Lantern => lantern(&mut thing, self.flame_time),
                made => furniture::draw(made, &mut thing, self.flame_time),
            }
        }
        all
    }
}

/// The lantern, to read by: `shown` of it, at a place in the world.
pub(crate) fn lantern_at(at: Vec3, height: f32, shown: f32, time: f32) -> Vec<Prop> {
    let size = height * shown.max(0.01);
    let mut all = Vec::new();
    lantern(
        &mut Parts {
            place: Affine3A::from_scale_rotation_translation(Vec3::splat(size), Quat::IDENTITY, at),
            size,
            all: &mut all,
        },
        time,
    );
    all
}

/// Puts a thing together, in body heights from its place on the floor.
pub(crate) struct Parts<'a> {
    pub place: Affine3A,
    pub size: f32,
    pub all: &'a mut Vec<Prop>,
}

impl Parts<'_> {
    pub fn turned(&mut self, shape: PropShape, size: Vec3, turn: Quat, at: Vec3, color: [f32; 4]) {
        self.all.push(Prop {
            shape,
            transform: self.place * Affine3A::from_scale_rotation_translation(size, turn, at),
            color,
        });
    }

    /// Something round: `wide` and `high`, its middle at `y`.
    pub fn round(&mut self, shape: PropShape, wide: f32, high: f32, y: f32, color: [f32; 4]) {
        let size = vec3(wide, high, wide);
        self.turned(shape, size, Quat::IDENTITY, Vec3::Y * y, color);
    }

    pub fn tube(&mut self, points: impl IntoIterator<Item = Vec3>, radius: f32, color: [f32; 4]) {
        let points = points.into_iter().map(|p| self.place.transform_point3(p));
        self.all.push(tube(points, radius * self.size, color));
    }

    pub fn mesh(&mut self, mesh: &Arc<PropMesh>, part: Affine3A, color: [f32; 4]) {
        self.all.push(mesh_at(mesh, self.place * part, color));
    }
}

pub(crate) fn ring(radius: f32, y: f32) -> impl Iterator<Item = Vec3> {
    (0..=24_u8).map(move |i| {
        let (sin, cos) = (TAU * f32::from(i) / 24.0).sin_cos();
        vec3(sin * radius, y, cos * radius)
    })
}

/// To sit on and read, with the book it reads.
fn cushion(p: &mut Parts<'_>) {
    p.round(PropShape::Sphere, 0.23, 0.085, 0.042, FABRIC);
    p.tube(ring(0.114, 0.042), 0.0035, SEAM);
    for i in 0..8u8 {
        let (x, z) = (TAU * f32::from(i) / 8.).sin_cos();
        let knot = vec3(x * 0.111, 0.043, z * 0.111);
        p.turned(
            PropShape::Sphere,
            Vec3::splat(0.014),
            Quat::IDENTITY,
            knot,
            SEAM,
        );
        for dx in [-0.006, 0.006] {
            p.tube([knot, knot + vec3(dx, -0.032, 0.)], 0.0035, SEAM);
        }
    }
    let turn = Quat::from_rotation_y(0.5) * Quat::from_rotation_z(-0.05);
    let up = turn * Vec3::Y;
    let at = vec3(0.01, 0.09, 0.02);
    p.turned(
        PropShape::Cylinder,
        vec3(0.024, 0.076, 0.024),
        turn * Quat::from_rotation_x(PI * 0.5),
        at + turn * vec3(-0.047, 0.009, 0.),
        COVER,
    );
    p.turned(
        PropShape::Cube,
        vec3(0.012, 0.003, 0.04),
        turn,
        at + turn * vec3(0.02, 0.009, 0.045),
        [0.97, 0.17, 0.31, 1.],
    );
    p.turned(
        PropShape::Cube,
        vec3(0.029, 0.002, 0.029),
        turn * Quat::from_rotation_y(PI * 0.25),
        at + up * 0.021,
        SEAM,
    );
    for s in [-1., 1.] {
        p.turned(
            PropShape::Cube,
            vec3(0.088, 0.002, 0.004),
            turn,
            at + turn * vec3(0., 0.021, 0.031 * s),
            SEAM,
        );
    }
    for (size, lift, color) in [
        (vec3(0.1, 0.005, 0.075), 0.0, COVER),
        (vec3(0.094, 0.014, 0.07), 0.009, PAPER),
        (vec3(0.1, 0.005, 0.075), 0.018, COVER),
    ] {
        p.turned(PropShape::Cube, size, turn, at + up * lift, color);
    }
}

fn plant(p: &mut Parts<'_>) {
    p.round(PropShape::Cylinder, 0.092, 0.012, 0.006, SEAM);
    p.tube(ring(0.055, 0.087), 0.004, SEAM);
    p.tube(ring(0.046, 0.05), 0.003, PAPER);
    // The pot is wider at its top.
    for i in 0..6_u8 {
        let share = f32::from(i) / 5.0;
        let wide = 0.07 + 0.028 * share;
        p.round(
            PropShape::Cylinder,
            wide,
            0.0135,
            0.007 + 0.013 * f32::from(i),
            CLAY,
        );
    }
    p.round(PropShape::Cylinder, 0.11, 0.018, 0.086, CLAY);
    p.round(PropShape::Cylinder, 0.096, 0.002, 0.0955, SOIL);
    for i in 0..11_u8 {
        let share = f32::from(i) / 11.0;
        // The inner ones are younger and stand up.
        let is_young = i >= 7;
        let (lean, long) = if is_young { (0.22, 0.2) } else { (0.75, 0.17) };
        let uneven = 0.02 * f32::from(i * 7 % 3);
        let turn = Quat::from_rotation_y(share * TAU * 2.6) * Quat::from_rotation_x(lean);
        let size = vec3(0.034, long + uneven, 0.05);
        let part = Affine3A::from_scale_rotation_translation(size, turn, Vec3::Y * 0.09);
        p.tube(
            (1..=6u8).map(|n| {
                let t = f32::from(n) / 7.;
                part.transform_point3(vec3(0., t - 0.12 * t * t, 0.91 * t * t))
            }),
            0.0017,
            [0.72, 0.85, 0.39, 1.],
        );
        p.mesh(&BLADE, part, if is_young { YOUNG } else { LEAF });
    }
}

/// A walnut table with turned legs and a brass rim.
fn cup(p: &mut Parts<'_>) {
    for s in [-1., 1.] {
        for z in [-1., 1.] {
            let foot = vec3(s * 0.045, 0., z * 0.042);
            p.tube([foot, foot + Vec3::Y * 0.127], 0.008, WOOD);
            for y in [0.011, 0.104] {
                p.turned(
                    PropShape::Sphere,
                    Vec3::splat(0.022),
                    Quat::IDENTITY,
                    foot + Vec3::Y * y,
                    SEAM,
                );
            }
        }
    }
    p.round(PropShape::Cylinder, 0.139, 0.009, 0.046, WOOD);
    p.round(PropShape::Cylinder, 0.169, 0.02, 0.13, WOOD);
    p.tube(ring(0.084, 0.134), 0.004, SEAM);
    p.all.extend(crate::pastime::table_cup(
        p.place * Affine3A::from_translation(Vec3::Y * 0.143),
        p.size,
    ));
}

/// Leans against a stone.
fn shell(p: &mut Parts<'_>) {
    let stone = vec3(0.09, 0.05, 0.06);
    let grey = [0.6, 0.6, 0.63, 1.0];
    let at = vec3(0.01, 0.02, -0.02);
    p.turned(PropShape::Sphere, stone, Quat::IDENTITY, at, grey);
    let turn = Quat::from_rotation_z(0.2) * Quat::from_rotation_x(-0.3);
    let foot = vec3(0.0, 0.006, 0.03);
    let part = Affine3A::from_scale_rotation_translation(Vec3::splat(0.09), turn, foot);
    p.mesh(&SCALLOP, part, PEARL);
    let pearl = foot + vec3(0., 0.025, 0.032);
    p.turned(
        PropShape::Sphere,
        Vec3::splat(0.041),
        turn,
        pearl,
        [0.89, 0.84, 1., 1.],
    );
    p.turned(
        PropShape::Sphere,
        Vec3::splat(0.013),
        turn,
        pearl + vec3(-0.007, 0.008, 0.016),
        PAPER,
    );
    p.turned(
        PropShape::Sphere,
        vec3(0.093, 0.016, 0.062),
        turn,
        foot + Vec3::Z * 0.024,
        PEARL,
    );
    // Where the ribs meet.
    let hinge = vec3(0.036, 0.014, 0.016);
    p.turned(PropShape::Cube, hinge, turn, foot, PEARL);
}

fn lantern(p: &mut Parts<'_>, time: f32) {
    let flame = 0.048 + 0.007 * (time * 8.).sin() + 0.004 * (time * 17.).sin();
    p.round(
        PropShape::Cylinder,
        0.073,
        0.086,
        0.061,
        [0.96, 0.81, 0.52, 0.17],
    );
    p.round(PropShape::Sphere, 0.031, flame, 0.049, GLOW);
    p.round(
        PropShape::Soft,
        0.21,
        0.21,
        0.061,
        [1., 0.58, 0.16, flame * 6.],
    );
    for (y, r) in [(0.019, 0.045), (0.099, 0.045), (0.129, 0.029)] {
        p.tube(ring(r, y), 0.005, SEAM);
    }
    p.round(PropShape::Cylinder, 0.09, 0.014, 0.007, METAL);
    for i in 0..4_u8 {
        let angle = TAU * (f32::from(i) + 0.5) / 4.0;
        let way = vec3(angle.sin(), 0.0, angle.cos()) * 0.038;
        p.tube([way + Vec3::Y * 0.01, way + Vec3::Y * 0.105], 0.004, SEAM);
    }
    p.round(PropShape::Cylinder, 0.094, 0.01, 0.108, METAL);
    p.round(PropShape::Cylinder, 0.06, 0.014, 0.12, METAL);
    let handle = (0..=12_u8).map(|i| {
        let (sin, cos) = (PI * f32::from(i) / 12.0).sin_cos();
        vec3(0.028 * cos, 0.126 + 0.034 * sin, 0.0)
    });
    p.tube(handle, 0.0028, METAL);
}

/// A leaf, 1 long along y and 1 wide, bent towards +z.
static BLADE: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    const STEPS: u8 = 6;
    let mut mesh = PropMesh::default();
    let point = |step: u8, side: f32| {
        let y = f32::from(step) / f32::from(STEPS);
        let wide = 0.5 * (PI * y.powf(0.75)).sin();
        // Folded along the middle.
        vec3(
            side * wide,
            y - 0.12 * y * y,
            0.9 * y * y + 0.25 * wide * side.abs(),
        )
    };
    for step in 0..STEPS {
        for (from, to) in [(-1.0, 0.0), (0.0, 1.0)] {
            let corners = [
                point(step, from),
                point(step + 1, from),
                point(step + 1, to),
                point(step, to),
            ];
            quad(&mut mesh, corners);
        }
    }
    Arc::new(mesh)
});

/// A scallop shell, 1 long along y, its hinge at 0 and bulging towards +z.
static SCALLOP: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    const RIBS: u8 = 18;
    const STEPS: u8 = 6;
    let mut mesh = PropMesh::default();
    let point = |rib: u8, step: u8| {
        let angle = (f32::from(rib) / f32::from(RIBS) - 0.5) * 2.5;
        let share = f32::from(step) / f32::from(STEPS);
        let ridge = if rib.is_multiple_of(2) { 0.0 } else { share };
        // Round, and shorter at its sides.
        let long = share * (0.72 + 0.28 * angle.cos()) * (1.0 + 0.06 * ridge);
        vec3(
            angle.sin() * long * 0.78,
            angle.cos() * long,
            0.34 * (share * PI * 0.8).sin() * (0.4 + 0.6 * angle.cos()) + 0.05 * ridge,
        )
    };
    for rib in 0..RIBS {
        for step in 0..STEPS {
            let corners = [
                point(rib, step),
                point(rib, step + 1),
                point(rib + 1, step + 1),
                point(rib + 1, step),
            ];
            quad(&mut mesh, corners);
        }
    }
    Arc::new(mesh)
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::to_point;
    use crate::test_rig::{DT, controller, run};

    fn play(k: &mut Keepsakes, c: &mut Controller, has_room: bool) {
        for _ in 0..60 {
            run(c, DT);
            k.update(DT, has_room, c);
        }
    }

    #[test]
    fn stand_where_it_likes_to_be() {
        let mut c = controller();
        let mut k = Keepsakes::default();
        let all = [Keepsake::Cushion, Keepsake::Shell, Keepsake::Lantern].map(Some);
        k.set(&all, Some(to_point(c.anchor)));
        play(&mut k, &mut c, true);
        assert!(k.props(&c).is_empty(), "switched off");
        k.switch(true);
        play(&mut k, &mut c, true);
        assert!(!k.is_moving());
        let props = k.props(&c);
        assert!(props.len() > 10);
        assert!(props.iter().all(|p| p.transform.is_finite()));
        play(&mut k, &mut c, false);
        assert!(k.props(&c).is_empty(), "no room");

        play(&mut k, &mut c, true);
        let far = c.anchor + vec2(c.height_px(), 0.0);
        k.set(&all, Some(to_point(far)));
        play(&mut k, &mut c, true);
        assert!(k.props(&c).is_empty(), "it is somewhere else");
        k.set(&all, None);
        assert!(k.props(&c).is_empty());
    }

    #[test]
    fn every_piece_has_a_shape_and_every_spot_is_seen() {
        let mut c = controller();
        let spot = Some(to_point(c.anchor));
        for piece in Keepsake::ALL {
            for i in 0..PLACES.len() {
                let mut k = Keepsakes::default();
                k.switch(true);
                let mut items = [None; PLACES.len()];
                items[i] = Some(piece);
                k.set(&items, spot);
                play(&mut k, &mut c, true);
                let props = k.props(&c);
                assert!(props.len() > 4, "{piece:?} at {i}: {}", props.len());
                assert!(props.iter().all(|p| p.transform.is_finite()), "{piece:?}");
            }
        }
    }
}
