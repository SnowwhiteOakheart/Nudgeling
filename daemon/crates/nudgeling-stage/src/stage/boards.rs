//! Board props share the hit grid of the UI. One model unit is one cell.
use crate::controller::Controller;
use glam::{Affine3A, Quat, Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_stage_ui::{BoardScene, Pieces, tictactoe::Sign};
use std::f32::consts::{FRAC_PI_2, TAU};

type Color = [f32; 4];
const INK: Color = [0.12, 0.14, 0.24, 1.];
const IVORY: Color = [0.99, 0.97, 0.92, 1.];
const OAK: Color = [0.68, 0.39, 0.21, 1.];
const EDGE: Color = [0.33, 0.18, 0.19, 1.];
const GOLD: Color = [1., 0.75, 0.24, 1.];
const ROSE: Color = [0.96, 0.19, 0.36, 1.];
const BLUE: Color = [0.21, 0.32, 0.82, 1.];

#[derive(Default, Debug)]
pub(super) struct Stand {
    scene: Option<BoardScene>,
    scale: f32,
    age: f32,
    reaching: bool,
}
impl Stand {
    pub(super) fn set(&mut self, scene: Option<BoardScene>, scale: f32) {
        if scene.is_none()
            || self
                .scene
                .as_ref()
                .zip(scene.as_ref())
                .is_some_and(|(a, b)| {
                    std::mem::discriminant(&a.pieces) != std::mem::discriminant(&b.pieces)
                })
        {
            self.age = 0.;
        }
        self.scene = scene;
        self.scale = scale;
    }
    fn model(&self, c: &Controller) -> Option<Model<'_>> {
        let scene = self.scene.as_ref()?;
        let p = scene.grid.center();
        let center = c.space.to_screen(vec2(p.x, p.y) * self.scale);
        let side = if center.x > c.anchor.x { 1. } else { -1. };
        let width = scene.grid.width() * self.scale / c.space.pixels_per_meter();
        let unit = width
            / if matches!(scene.pieces, Pieces::Ink(_)) {
                3.
            } else {
                7.
            };
        let origin = c.space.screen_to_world(center, 0.)
            - Vec3::X * side * width * 0.4 * (1. - self.age).powi(3);
        Some(Model {
            scene,
            unit,
            origin,
            side,
        })
    }
    pub(super) fn pose(&mut self, c: &mut Controller, delta: f32, allowed: bool) {
        if self.scene.is_some() {
            self.age = (self.age + delta / 0.42).min(1.);
        }
        if allowed && let Some(m) = self.model(c) {
            let target = if self.age < 1. {
                Some((vec3(-m.side * 1.4, 0., 0.), (1. - self.age) * 0.85))
            } else {
                m.tip()
                    .map(|(v, t)| (v, (t * 6.).min(1.).min((1. - t) * 8.)))
            };
            if let Some((point, w)) = target {
                let aim = m.origin + point * m.unit;
                let rest = c.rig().position() + vec3(-m.side * 0.14, 0.46, 0.1) * c.rig().height();
                let (l, r) = if m.side > 0. {
                    (aim, rest)
                } else {
                    (rest, aim)
                };
                c.rig_mut().set_facing(m.side * 0.57 * w);
                c.rig_mut().set_look_target(aim, w);
                c.rig_mut().set_hand_targets(l, r, w);
                self.reaching = true;
                return;
            }
        }
        if self.reaching {
            c.rig_mut().set_facing(0.);
            c.rig_mut().set_look_target(Vec3::ZERO, 0.);
            c.rig_mut().set_hand_targets(Vec3::ZERO, Vec3::ZERO, 0.);
            self.reaching = false;
        }
    }
    pub(super) fn draw(&self, c: &Controller, out: &mut Vec<Prop>) {
        if let Some(m) = self.model(c) {
            m.draw(c, out);
        }
    }
}
struct Model<'a> {
    scene: &'a BoardScene,
    unit: f32,
    origin: Vec3,
    side: f32,
}
fn cell(i: usize) -> Vec3 {
    vec3([-1., 0., 1.][i % 3], [1., 0., -1.][i / 3], 0.05)
}
fn stroke(i: usize, s: Sign, t: f32) -> Vec3 {
    let p = cell(i);
    if s == Sign::Avatar {
        let a = t * TAU;
        p + vec3(a.sin(), a.cos(), 0.) * 0.31
    } else if t < 0.5 {
        p + vec3(1., -1., 0.) * (t * 1.16 - 0.29)
    } else {
        p + vec3(1., 1., 0.) * (t * 1.16 - 0.87)
    }
}
impl Model<'_> {
    fn tip(&self) -> Option<(Vec3, f32)> {
        let (i, t) = self.scene.motion?;
        match &self.scene.pieces {
            Pieces::Ink(fields) => Some((stroke(i, fields[i], t), t)),
            Pieces::Discs(..) if t < 0.25 => Some((vec3(i as f32 - 3., 3.65, 0.), t * 4.)),
            _ => None,
        }
    }
    fn draw(&self, c: &Controller, out: &mut Vec<Prop>) {
        let unit = self.unit;
        let world = |v: Vec3| self.origin + unit * v;
        let mut add = |shape, size: Vec3, turn, at, color| {
            out.push(Prop {
                shape,
                transform: Affine3A::from_scale_rotation_translation(size * unit, turn, world(at)),
                color,
            })
        };
        let flat = Quat::IDENTITY;
        let disk = Quat::from_rotation_x(FRAC_PI_2);
        let cube = PropShape::Cube;
        let cyl = PropShape::Cylinder;
        match &self.scene.pieces {
            Pieces::Ink(fields) => {
                for s in [-1., 1.] {
                    add(
                        cube.clone(),
                        vec3(0.12, 3.9, 0.15),
                        Quat::from_rotation_z(s * 0.13),
                        vec3(s * 1.12, -0.23, -0.22),
                        OAK,
                    );
                    add(
                        cube.clone(),
                        vec3(0.34, 0.09, 0.38),
                        flat,
                        vec3(s * 1.37, -2.16, -0.2),
                        EDGE,
                    );
                }
                add(
                    cube.clone(),
                    vec3(3.42, 3.42, 0.18),
                    flat,
                    vec3(0., 0., -0.13),
                    EDGE,
                );
                add(
                    cube.clone(),
                    vec3(3.36, 3.36, 0.14),
                    flat,
                    vec3(0., 0., -0.08),
                    OAK,
                );
                add(
                    cube.clone(),
                    vec3(3.15, 3.15, 0.05),
                    flat,
                    vec3(0., 0., -0.025),
                    IVORY,
                );
                add(
                    cube.clone(),
                    vec3(3.52, 0.1, 0.42),
                    flat,
                    vec3(0., -1.68, 0.),
                    OAK,
                );
                for s in [-1., 1.] {
                    add(
                        cube.clone(),
                        vec3(0.042, 2.91, 0.012),
                        flat,
                        vec3(s * 0.5, 0., 0.012),
                        INK,
                    );
                    add(
                        cube.clone(),
                        vec3(2.91, 0.042, 0.012),
                        flat,
                        vec3(0., s * 0.5, 0.012),
                        INK,
                    );
                    for y in [-1.62, 1.62] {
                        add(
                            cyl.clone(),
                            vec3(0.072, 0.04, 0.072),
                            disk,
                            vec3(s * 1.62, y, 0.),
                            GOLD,
                        );
                    }
                }
                for (i, &s) in fields.iter().enumerate() {
                    if s == Sign::Nobody {
                        if self.scene.hover == Some(i) {
                            add(
                                cube.clone(),
                                vec3(0.89, 0.89, 0.01),
                                flat,
                                cell(i) - Vec3::Z * 0.04,
                                [0.8, 0.86, 1., 1.],
                            );
                        }
                        continue;
                    }
                    let t = self
                        .scene
                        .motion
                        .filter(|(n, _)| *n == i)
                        .map_or(1., |(_, p)| p);
                    let mut line = |points: Vec<Vec3>, color| {
                        add(
                            PropShape::Tube {
                                points,
                                radius: unit * 0.034,
                            },
                            Vec3::ONE,
                            flat,
                            Vec3::ZERO,
                            color,
                        )
                    };
                    if s == Sign::Avatar {
                        line(
                            (0..=36u8)
                                .map(|n| world(stroke(i, s, t * f32::from(n) / 36.)))
                                .collect(),
                            ROSE,
                        );
                    } else {
                        for a in [0., 0.5] {
                            if t > a {
                                line(
                                    vec![
                                        world(stroke(i, s, a)),
                                        world(stroke(i, s, t.min(a + 0.4999))),
                                    ],
                                    BLUE,
                                );
                            }
                        }
                    }
                }
                if let Some((tip, _)) = self.tip() {
                    let hand: Vec3 = c.rig().hand_frame(self.side > 0.).translation.into();
                    let start = world(tip);
                    let shaft = hand - start;
                    let turn = Quat::from_rotation_arc(Vec3::Y, shaft.normalize_or(Vec3::Y));
                    // Telescoping marker with a fixed nib and grip, even for the far corner.
                    let length = shaft.length().max(0.001);
                    let k = (unit / length).min(1.);
                    let ink = if self
                        .scene
                        .motion
                        .is_some_and(|(i, _)| fields[i] == Sign::Avatar)
                    {
                        ROSE
                    } else {
                        BLUE
                    };
                    for (a, b, d, color) in [
                        (0., 0.09 * k, 0.055, ink),
                        (0.09 * k, 0.32 * k, 0.095, IVORY),
                        (0.32 * k, 0.4 * k, 0.1, ink),
                        (0.4 * k, 1. - 0.23 * k, 0.045, [0.44, 0.48, 0.63, 1.]),
                        (1. - 0.23 * k, 1. + 0.12 * k, 0.09, INK),
                        (1. + 0.12 * k, 1. + 0.17 * k, 0.095, GOLD),
                    ] {
                        add(
                            cyl.clone(),
                            vec3(d, length * (b - a) / unit, d),
                            turn,
                            tip + shaft * (a + b) * 0.5 / unit,
                            color,
                        );
                    }
                }
            }
            Pieces::Discs(fields, line) => {
                for s in [-1., 1.] {
                    add(
                        cube.clone(),
                        vec3(0.38, 1.15, 0.56),
                        flat,
                        vec3(s * 3.12, -3.98, -0.22),
                        EDGE,
                    );
                    add(
                        cube.clone(),
                        vec3(0.36, 6.52, 0.72),
                        flat,
                        vec3(s * 3.64, -0.1, -0.16),
                        INK,
                    );
                    add(
                        cube.clone(),
                        vec3(0.72, 0.18, 1.12),
                        flat,
                        vec3(s * 3.64, -3.28, -0.16),
                        BLUE,
                    );
                }
                add(
                    cube.clone(),
                    vec3(8.22, 0.24, 1.8),
                    flat,
                    vec3(0., -3.5, -0.18),
                    OAK,
                );
                add(
                    cube.clone(),
                    vec3(7.12, 6.16, 0.42),
                    flat,
                    vec3(0., 0., -0.31),
                    BLUE,
                );
                for (i, column) in fields.iter().enumerate() {
                    let x = i as f32 - 3.;
                    let lit = self.scene.hover == Some(i);
                    add(
                        cube.clone(),
                        vec3(0.88, 0.12, 0.44),
                        flat,
                        vec3(x, 3.1, -0.32),
                        if lit { GOLD } else { INK },
                    );
                    for (j, &s) in column.iter().enumerate() {
                        let y = j as f32 - 2.5;
                        for (d, z, color) in [
                            (0.92, -0.085, if lit { IVORY } else { INK }),
                            (0.82, -0.05, [0.055, 0.07, 0.16, 1.]),
                        ] {
                            add(cyl.clone(), vec3(d, 0.05, d), disk, vec3(x, y, z), color);
                        }
                        add(
                            faceplate(),
                            Vec3::ONE,
                            flat,
                            vec3(x, y, 0.17),
                            if lit { [0.35, 0.47, 0.94, 1.] } else { BLUE },
                        );
                        if s == Sign::Nobody {
                            continue;
                        }
                        let mut at = vec3(x, y, 0.025);
                        if let Some((n, t)) = self.scene.motion
                            && n == i
                            && column.get(j + 1).is_none_or(|v| *v == Sign::Nobody)
                        {
                            let p = ((t - 0.25) / 0.65).clamp(0., 1.);
                            at.y += (3.62 - y) * (1. - p * p)
                                + 0.11 * ((t - 0.9).max(0.) * TAU * 5.).sin();
                            at.x += self.side * (t * 4. - 1.).min(0.);
                        }
                        let color = if s == Sign::User { GOLD } else { ROSE };
                        let won = line.is_some_and(|l| l.contains(&(i, j)));
                        for (d, z, tint) in [
                            (0.85, 0., if won { IVORY } else { color }),
                            (0.64, 0.055, if s == Sign::User { OAK } else { EDGE }),
                            (0.56, 0.075, color),
                        ] {
                            add(cyl.clone(), vec3(d, 0.1, d), disk, at + Vec3::Z * z, tint);
                        }
                    }
                }
            }
        }
    }
}

// A square with a circular opening. The front hides the moving coin
// between rows. Share the same triangulation across all 42 apertures.
fn faceplate() -> PropShape {
    use nudgeling_figure::rig::PropMesh;
    use std::sync::{Arc, LazyLock};
    static TILE: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
        let mut mesh = PropMesh::default();
        for n in 0..32u8 {
            let (y, x) = (f32::from(n) * TAU / 32.).sin_cos();
            let radial = vec3(x, y, 0.);
            mesh.positions
                .extend([radial * 0.413, radial * (0.501 / x.abs().max(y.abs()))]);
            mesh.normals.extend([Vec3::Z; 2]);
            let a = u32::from(n) * 2;
            let b = (a + 2) % 64;
            mesh.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
        }
        Arc::new(mesh)
    });
    PropShape::Mesh(Arc::clone(&TILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_completes_each_circle_on_its_own_cell() {
        for i in 0..9 {
            let start = stroke(i, Sign::Avatar, 0.);
            assert!(start.distance(stroke(i, Sign::Avatar, 1.)) < 0.0001);
            for n in 0..=32u8 {
                let p = f32::from(n) / 32.;
                for s in [Sign::Avatar, Sign::User] {
                    assert!(stroke(i, s, p).distance(cell(i)) < 0.45);
                }
            }
        }
    }
    #[test]
    fn coin_fits_behind_the_front_and_the_center_is_open() {
        let PropShape::Mesh(tile) = faceplate() else {
            panic!("missing tile")
        };
        for tri in tile.indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| tile.positions[tri[i] as usize]);
            assert!((b - a).cross(c - a).z > 0.);
            assert!([a, b, c].iter().all(|p| p.length() > 0.41));
        }
    }
}
