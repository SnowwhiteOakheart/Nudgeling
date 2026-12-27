//! Board props share the hit grid of the UI. One model unit is one cell.
use crate::controller::Controller;
use crate::geom::{Rect, from_point, smoothstep};
use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_games::{Rules, Sign, four::Four, tictactoe::Board};
use nudgeling_protocol::{FoleySound, FriendBoard, FriendSide, StageGame};
use nudgeling_stage_ui::{BoardScene, Pieces};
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
    shared: Option<Shared>,
    /// The move that was seen last, and how far it was.
    heard: Option<(usize, f32)>,
}

/// The board between the figure and a friend.
#[derive(Debug)]
struct Shared {
    scene: BoardScene,
    /// Middle of the grid and side of a field, desktop pixels.
    at: Vec2,
    cell: f32,
    /// Who makes the last move.
    mover: FriendSide,
    /// Since that began (s), and how much of the board is there.
    time: f32,
    grown: f32,
    is_leaving: bool,
    /// Its friend's stage draws the board.
    is_guest: bool,
}

const MOVE_S: f32 = FriendBoard::MOVE_MS as f32 / 1000.;
const GROWS_S: f32 = 0.45;
const TAKES_OVER_S: f32 = 0.12;
/// Part of a move in which the hand holds the disc, before it drops.
const HOLDS_DISC: f32 = 0.6;
/// Parts of the motion: the hand lets go of the disc, and it is down.
const LETS_GO: f32 = 0.25;
const LANDS: f32 = 0.9;

impl Shared {
    fn new(board: &FriendBoard, is_guest: bool) -> Self {
        fn play<R: Rules + Default>(board: &FriendBoard) -> R {
            let mut game = R::default();
            let mut who = sign(board.first);
            for field in &board.moves {
                game.put(usize::from(*field), who);
                who = who.other();
            }
            game
        }
        let pieces = if board.game == StageGame::FourInARow {
            let game: Four = play(board);
            Pieces::Discs(game.fields, game.line())
        } else {
            Pieces::Ink(play::<Board>(board).fields)
        };
        let is_first = board.moves.len() % 2 == 1;
        let last = board.moves.last().filter(|_| board.is_new);
        Self {
            scene: BoardScene {
                grid: egui::Rect::NOTHING,
                pieces,
                motion: last.map(|field| (usize::from(*field), 0.)),
                hover: None,
            },
            at: from_point(board.at),
            cell: board.cell_px as f32,
            mover: match (board.first, is_first) {
                (first, true) => first,
                (FriendSide::Host, false) => FriendSide::Guest,
                (FriendSide::Guest, false) => FriendSide::Host,
            },
            time: 0.,
            grown: 0.,
            is_leaving: false,
            is_guest,
        }
    }

    /// Its own hand moves, not that of the friend.
    fn is_mine(&self) -> bool {
        self.is_guest == (self.mover == FriendSide::Guest)
    }
}

const fn sign(side: FriendSide) -> Sign {
    match side {
        FriendSide::Host => Sign::Avatar,
        FriendSide::Guest => Sign::User,
    }
}

impl Stand {
    /// The board between it and a friend; `None` puts it away.
    pub(super) fn between(&mut self, board: Option<FriendBoard>, is_guest: bool) {
        match board {
            Some(board) => {
                let mut new = Shared::new(&board, is_guest);
                new.grown = self.shared.as_ref().map_or(0., |old| old.grown);
                self.shared = Some(new);
            }
            None => {
                if let Some(shared) = &mut self.shared {
                    shared.is_leaving = true;
                    shared.scene.motion = None;
                }
            }
        }
    }

    /// Something moves on the board it shares, or the board comes or goes.
    pub(super) fn is_moving(&self) -> bool {
        let moves = |s: &Shared| s.is_leaving || s.grown < 1. || s.scene.motion.is_some();
        self.shared.as_ref().is_some_and(moves)
    }

    /// What the pen or the disc makes heard since the last frame.
    pub(super) fn sound(&mut self) -> Option<FoleySound> {
        let is_shared = self.scene.is_none();
        let scene = self.scene.as_ref();
        let scene = scene.or_else(|| self.shared.as_ref().map(|s| &s.scene));
        let before = self.heard.take();
        let scene = scene?;
        self.heard = scene.motion;
        // The last frame of a motion is mostly not seen: it is over then.
        let (field, share) = scene.motion.or(before.map(|(field, _)| (field, 1.)))?;
        let from = before
            .filter(|(old, at)| *old == field && *at <= share)
            .map_or(-1., |(_, at)| at);
        let moments: &[(f32, FoleySound)] = match &scene.pieces {
            Pieces::Ink(fields) => match fields[field] {
                // A new round began.
                Sign::Nobody => &[],
                Sign::User => &[(0., FoleySound::PenLine), (0.5, FoleySound::PenLine)],
                // Between two figures it takes longer than the sound.
                Sign::Avatar if is_shared => {
                    &[(0., FoleySound::PenCircle), (0.6, FoleySound::PenLine)]
                }
                Sign::Avatar => &[(0., FoleySound::PenCircle)],
            },
            Pieces::Discs(columns, _) if columns[field][0] == Sign::Nobody => &[],
            Pieces::Discs(..) => &[
                (LETS_GO, FoleySound::DiscFalls),
                (LANDS, FoleySound::DiscLands),
            ],
        };
        let passed = |(at, _): &&(f32, FoleySound)| *at > from && *at <= share;
        moments.iter().rev().find(passed).map(|(_, sound)| *sound)
    }

    /// What the window has to show, desktop pixels.
    pub(super) fn area(&self) -> Option<Rect> {
        self.shared.as_ref().map(|s| Rect {
            min: s.at - vec2(5.2, 5.2) * s.cell,
            max: s.at + vec2(5.2, 5.0) * s.cell,
        })
    }

    fn advance(&mut self, delta: f32) {
        let Some(s) = &mut self.shared else { return };
        let way = if s.is_leaving { -delta } else { delta };
        s.grown = (s.grown + way / GROWS_S).clamp(0., 1.);
        s.time += delta;
        let mut share = s.time / MOVE_S;
        if matches!(s.scene.pieces, Pieces::Discs(..)) {
            // The motion lets go after a quarter; between two figures there is time.
            share = if share < HOLDS_DISC {
                share / HOLDS_DISC * LETS_GO
            } else {
                LETS_GO + (share - HOLDS_DISC) / (1. - HOLDS_DISC) * (1. - LETS_GO)
            };
        }
        s.scene.motion = s.scene.motion.filter(|_| share < 1.).map(|m| (m.0, share));
        if s.is_leaving && s.grown <= 0. {
            self.shared = None;
        }
    }

    fn shared_model(&self, c: &Controller) -> Option<Model<'_>> {
        let s = self.shared.as_ref()?;
        let scale = smoothstep(0., 1., s.grown);
        let unit = s.cell / c.space.pixels_per_meter() * scale;
        // It grows out of the floor.
        let floor = vec2(s.at.x, c.anchor.y);
        Some(Model {
            scene: &s.scene,
            unit,
            origin: c.space.screen_to_world(floor.lerp(s.at, scale), 0.),
            side: if s.at.x > c.anchor.x { 1. } else { -1. },
            // Whoever moves draws it, so that the hand is in front of the board in
            // whichever window lies above. For a moment both do: no flicker.
            has_board: s.grown > 0. && (s.is_mine() || s.time < TAKES_OVER_S),
            is_mine: s.is_mine(),
        })
    }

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
        let Some(scene) = self.scene.as_ref() else {
            return self.shared_model(c);
        };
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
            has_board: true,
            is_mine: true,
        })
    }
    pub(super) fn pose(&mut self, c: &mut Controller, delta: f32, allowed: bool) {
        self.advance(delta);
        if self.scene.is_some() {
            self.age = (self.age + delta / 0.42).min(1.);
        }
        if allowed && let Some(m) = self.model(c) {
            let target = if self.scene.is_some() && self.age < 1. {
                Some((vec3(-m.side * 1.4, 0., 0.), (1. - self.age) * 0.85))
            } else {
                m.tip()
                    .filter(|_| m.is_mine)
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
            if m.has_board {
                m.draw(out);
            }
            if m.is_mine {
                m.pen(c, out);
            }
        }
    }
}
struct Model<'a> {
    scene: &'a BoardScene,
    unit: f32,
    origin: Vec3,
    side: f32,
    has_board: bool,
    /// The hand of this figure makes the move.
    is_mine: bool,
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
            Pieces::Discs(..) if t < LETS_GO => Some((vec3(i as f32 - 3., 3.65, 0.), t / LETS_GO)),
            _ => None,
        }
    }
    /// What it writes with.
    fn pen(&self, c: &Controller, out: &mut Vec<Prop>) {
        let unit = self.unit;
        let Pieces::Ink(fields) = &self.scene.pieces else {
            return;
        };
        let (Some((field, _)), Some((tip, _))) = (self.scene.motion, self.tip()) else {
            return;
        };
        let hand: Vec3 = c.rig().hand_frame(self.side > 0.).translation.into();
        let start = self.origin + unit * tip;
        let shaft = hand - start;
        let turn = Quat::from_rotation_arc(Vec3::Y, shaft.normalize_or(Vec3::Y));
        // Telescoping marker with a fixed nib and grip, even for the far corner.
        let length = shaft.length().max(0.001);
        let k = (unit / length).min(1.);
        let ink = if fields[field] == Sign::Avatar {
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
            out.push(Prop {
                shape: PropShape::Cylinder,
                transform: Affine3A::from_scale_rotation_translation(
                    vec3(d * unit, length * (b - a), d * unit),
                    turn,
                    start + shaft * (a + b) * 0.5,
                ),
                color,
            });
        }
    }
    fn draw(&self, out: &mut Vec<Prop>) {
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
                            let p = ((t - LETS_GO) / (LANDS - LETS_GO)).clamp(0., 1.);
                            at.y += (3.62 - y) * (1. - p * p)
                                + 0.11 * ((t - LANDS).max(0.) * TAU * 5.).sin();
                            at.x += self.side * (t / LETS_GO - 1.).min(0.);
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
    /// What is heard in `frames` of a motion, and then without one.
    fn heard(pieces: &Pieces, field: usize, frames: u8) -> Vec<FoleySound> {
        let mut stand = Stand::default();
        let mut all = Vec::new();
        let shares = (0..frames).map(|n| Some((field, f32::from(n) / f32::from(frames))));
        for motion in shares.chain([None, None]) {
            let scene = BoardScene {
                grid: egui::Rect::NOTHING,
                pieces: pieces.clone(),
                motion,
                hover: None,
            };
            stand.set(Some(scene), 1.);
            all.extend(stand.sound());
        }
        all
    }
    #[test]
    fn one_hears_the_pen_and_the_disc() {
        use FoleySound::{DiscFalls, DiscLands, PenCircle, PenLine};
        let mut ink = [Sign::Nobody; 9];
        ink[4] = Sign::User;
        ink[2] = Sign::Avatar;
        let ink = Pieces::Ink(ink);
        let mut discs = Four::default();
        discs.put(3, Sign::User);
        let discs = Pieces::Discs(discs.fields, None);
        for frames in [6, 38, 92] {
            assert_eq!(heard(&ink, 4, frames), [PenLine, PenLine], "{frames}");
            assert_eq!(heard(&ink, 2, frames), [PenCircle], "{frames}");
            assert_eq!(heard(&discs, 3, frames), [DiscFalls, DiscLands], "{frames}");
            // Somebody began a new round meanwhile.
            assert_eq!(heard(&discs, 0, frames), [], "{frames}");
        }
        assert_eq!(Stand::default().sound(), None);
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
