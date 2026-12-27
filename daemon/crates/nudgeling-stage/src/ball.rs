//! Playing ball: the figure throws, the user clicks the ball to send it back,
//! and the figure catches it or not. Only the game itself; what is said about
//! it comes from the daemon.

use glam::{Affine3A, Quat, Vec2, Vec3, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::{BallState, LookTarget, StageToDaemon};

use crate::controller::Controller;
use crate::geom::{Rect, Rng, smoothstep, to_point};
use crate::pastime::Body;

/// Slower than on earth: easier to hit (m/s²).
const GRAVITY: f32 = 4.0;
/// Radius in body heights.
const RADIUS: f32 = 0.055;
/// The user hits the ball this far around it.
const EASY: f32 = 1.9;
/// Holds the ball before it throws (s).
const HOLD_S: f32 = 1.1;
/// From its hands to the floor beside it (s).
const THROW_S: f32 = 2.0;
/// Back to its hands (s).
const RETURN_S: f32 = 0.95;
/// Lies about before the next one comes (s).
const LIES_S: f32 = 1.6;
/// They stop after this many catches or balls the user let drop.
const ROUNDS: u32 = 12;
const DROPS: u32 = 3;
/// Chance to catch without any practice, and with all of it.
const CATCHES: (f32, f32) = (0.5, 0.95);
/// Where it holds the ball, in body heights from between the eyes.
const HOLDS: Vec3 = vec3(0.0, -0.24, 0.21);
const BOUNCE: f32 = 0.55;

const RED: [f32; 4] = [0.93, 0.3, 0.27, 1.0];
const CREAM: [f32; 4] = [1.0, 0.95, 0.84, 1.0];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// In its hands.
    Holds,
    /// Up in the air, for the user to hit.
    ToUser,
    /// On its way back; whether it is caught is decided.
    ToFigure { catches: bool },
    /// Nobody got it.
    Lies,
}

#[derive(Debug)]
struct Game {
    phase: Phase,
    /// Seconds in this phase.
    time: f32,
    at: Vec3,
    velocity: Vec3,
    turn: f32,
    skill: f32,
    caught: u32,
    dropped: u32,
}

#[derive(Debug, Default)]
pub struct BallGame {
    game: Option<Game>,
    design: usize,
    rng: Rng,
    props: Vec<Prop>,
    /// The hands belong to the game.
    has_hands: bool,
}

/// The velocity that leads from `from` to `to` within `time`.
fn throw(from: Vec3, to: Vec3, time: f32) -> Vec3 {
    (to - from) / time + Vec3::Y * GRAVITY * time * 0.5
}

impl BallGame {
    /// `skill`: how much it practised, `0.0..=1.0`.
    pub fn start(&mut self, skill: f32, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        if self.game.is_some() || !c.is_free() {
            if self.game.is_none() {
                out.push(StageToDaemon::Ball {
                    state: BallState::Over,
                });
            }
            return;
        }
        self.design = self.rng.pick(4);
        c.stop_gesture();
        c.stop_moving();
        c.turn_to(0.0);
        self.game = Some(Game {
            phase: Phase::Holds,
            time: 0.0,
            at: Body::of(c).at(HOLDS),
            velocity: Vec3::ZERO,
            turn: 0.0,
            skill: skill.clamp(0.0, 1.0),
            caught: 0,
            dropped: 0,
        });
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.game.is_some()
    }

    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    pub fn stop(&mut self, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        self.props.clear();
        if self.game.take().is_some() {
            out.push(StageToDaemon::Ball {
                state: BallState::Over,
            });
        }
        if std::mem::take(&mut self.has_hands) {
            let at = c.rig().position();
            c.rig_mut().set_hand_targets(at, at, 0.0);
            c.set_look_target(LookTarget::Cursor);
        }
    }

    /// Where the user can hit the ball, window pixels.
    #[must_use]
    pub fn target(&self, c: &Controller) -> Option<Rect> {
        let game = self.game.as_ref()?;
        matches!(game.phase, Phase::ToUser | Phase::Lies).then(|| {
            let at = c.space.world_to_local(game.at);
            let far = Vec2::splat(c.height_px() * RADIUS * EASY);
            Rect {
                min: at - far,
                max: at + far,
            }
        })
    }

    /// The user clicks at `at` (desktop pixels); `true` if the ball is there.
    pub fn hit(&mut self, at: Vec2, c: &Controller) -> bool {
        let is_hit = self
            .target(c)
            .is_some_and(|target| target.contains(c.space.to_local(at)));
        let Some(game) = self.game.as_mut().filter(|_| is_hit) else {
            return false;
        };
        let chance = CATCHES.0 + (CATCHES.1 - CATCHES.0) * game.skill;
        let catches = self.rng.share() < chance;
        let body = Body::of(c);
        let to = if catches {
            HOLDS
        } else {
            // Just past its hands.
            let side = if game.at.x > c.ground().x { -1.0 } else { 1.0 };
            vec3(side * self.rng.range(0.24, 0.34), 0.02, 0.1)
        };
        game.velocity = throw(game.at, body.at(to), RETURN_S);
        game.phase = Phase::ToFigure { catches };
        game.time = 0.0;
        true
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        if self.game.is_none() {
            return;
        }
        if !c.is_free() || c.is_walking() || !c.visible {
            self.stop(c, out);
            return;
        }
        let body = Body::of(c);
        let (height, floor) = (c.rig().height(), c.ground().y);
        let radius = RADIUS * height;
        let holds = body.at(HOLDS);
        let Some(game) = &mut self.game else { return };
        game.time += delta;
        let mut reach = 0.0;
        match game.phase {
            Phase::Holds => {
                // Swings back a little before the throw.
                let swing = smoothstep(HOLD_S - 0.35, HOLD_S, game.time);
                game.at = holds - Vec3::Y * 0.06 * height * swing;
                game.velocity = Vec3::ZERO;
                reach = smoothstep(0.0, 0.3, game.time);
                if game.time >= HOLD_S {
                    let way = way(&mut self.rng, c);
                    let to = vec3(c.ground().x + way, floor + radius, holds.z);
                    game.velocity = throw(game.at, to, THROW_S);
                    game.phase = Phase::ToUser;
                    game.time = 0.0;
                }
            }
            Phase::ToUser => {
                reach = 1.0 - smoothstep(0.1, 0.5, game.time);
                if fly(game, delta, floor + radius) {
                    game.phase = Phase::Lies;
                    game.time = 0.0;
                }
            }
            Phase::ToFigure { catches } => {
                reach = smoothstep(RETURN_S - 0.5, RETURN_S - 0.1, game.time);
                fly(game, delta, floor + radius);
                if game.time >= RETURN_S {
                    game.time = 0.0;
                    let state = if catches {
                        game.caught += 1;
                        game.phase = Phase::Holds;
                        BallState::Caught
                    } else {
                        // Not the user's fault, but it lies there as well.
                        game.phase = Phase::Lies;
                        BallState::Missed
                    };
                    out.push(StageToDaemon::Ball { state });
                }
            }
            Phase::Lies => {
                fly(game, delta, floor + radius);
                if game.time >= LIES_S {
                    game.dropped += 1;
                    game.phase = Phase::Holds;
                    game.time = 0.0;
                }
            }
        }
        if game.caught >= ROUNDS || game.dropped >= DROPS {
            self.stop(c, out);
            return;
        }
        game.turn += (game.velocity.length() * 0.8 + 0.2) * delta * 4.0;
        // A new ball grows in its hands.
        let grown = if game.phase == Phase::Holds && game.velocity == Vec3::ZERO {
            smoothstep(
                0.0,
                0.25,
                game.time + if game.caught > 0 { 1.0 } else { 0.0 },
            )
        } else {
            1.0
        };
        self.props = ball(game.at, radius * grown, game.turn, self.design);
        // While it holds the ball the hands follow it.
        let middle = if game.phase == Phase::Holds {
            game.at
        } else {
            holds
        };
        let side = body.at(HOLDS + Vec3::X * RADIUS) - holds;
        let look = c.space.world_to_screen(game.at);
        self.has_hands = true;
        c.rig_mut()
            .set_hand_targets(middle + side, middle - side, reach);
        c.set_look_target(LookTarget::Screen {
            point: to_point(look),
        });
    }
}

/// How far beside the figure the ball comes down (m), where there is room.
fn way(rng: &mut Rng, c: &Controller) -> f32 {
    let area = c.space.visible_area(c.anchor);
    let at = c.space.to_local(c.anchor).x;
    let scale = c.space.pixels_per_meter().max(1.0);
    let margin = c.height_px() * RADIUS * 2.0;
    let room = [at - area.min.x, area.max.x - at].map(|r| (r - margin).max(0.0) / scale);
    let height = c.rig().height();
    let wanted = height * rng.range(0.4, 0.9);
    // Screen-left is -x.
    let goes_left = if (room[0] - room[1]).abs() < height * 0.3 {
        rng.share() < 0.5
    } else {
        room[0] > room[1]
    };
    if goes_left {
        -wanted.min(room[0])
    } else {
        wanted.min(room[1])
    }
}

/// Moves the ball; `true` if it touched the floor.
fn fly(game: &mut Game, delta: f32, floor: f32) -> bool {
    game.velocity.y -= GRAVITY * delta;
    game.at += game.velocity * delta;
    if game.at.y > floor || game.velocity.y > 0.0 {
        return false;
    }
    game.at.y = floor;
    game.velocity.y *= -BOUNCE;
    game.velocity.x *= 0.7;
    true
}

pub(crate) fn ball(at: Vec3, radius: f32, turn: f32, design: usize) -> Vec<Prop> {
    let whole = Affine3A::from_scale_rotation_translation(
        Vec3::splat(radius * 2.0),
        Quat::from_rotation_z(-turn) * Quat::from_rotation_x(0.5),
        at,
    );
    static MODELS: std::sync::LazyLock<[Vec<Prop>; 4]> =
        std::sync::LazyLock::new(|| std::array::from_fn(ball_model));
    MODELS[design]
        .iter()
        .cloned()
        .map(|mut prop| {
            if let PropShape::Tube { points, radius: r } = &mut prop.shape {
                for p in points {
                    *p = whole.transform_point3(*p);
                }
                *r *= radius * 2.;
            } else {
                prop.transform = whole * prop.transform;
            }
            prop
        })
        .collect()
}

fn ball_model(design: usize) -> Vec<Prop> {
    let whole = Affine3A::IDENTITY;
    use crate::weather_props::{quad, tube};
    use std::f32::consts::{PI, TAU};
    let ink = [0.08, 0.09, 0.16, 1.];
    let mut all = vec![Prop {
        shape: PropShape::Sphere,
        transform: whole,
        color: if design == 1 {
            [0.97, 0.37, 0.08, 1.]
        } else {
            CREAM
        },
    }];
    match design {
        0 => {
            // Twelve pentagons centred on the vertices of an icosahedron.
            let phi = (1. + 5_f32.sqrt()) * 0.5;
            for a in [-1., 1.] {
                for b in [-phi, phi] {
                    for v in [vec3(0., a, b), vec3(a, b, 0.), vec3(b, 0., a)] {
                        let q = Quat::from_rotation_arc(Vec3::Z, v.normalize());
                        let mut patch = nudgeling_figure::rig::PropMesh::default();
                        let point = |i: u8, r: f32| {
                            let (s, c) = (TAU * f32::from(i) / 5.).sin_cos();
                            q * vec3(s * r, c * r, 1.).normalize() * 0.511
                        };
                        for i in 0..5 {
                            for j in 0..3u8 {
                                let r = f32::from(j) * 0.11;
                                quad(
                                    &mut patch,
                                    [
                                        point(i, r),
                                        point(i, r + 0.11),
                                        point(i + 1, r + 0.11),
                                        point(i + 1, r),
                                    ],
                                );
                            }
                        }
                        all.push(Prop {
                            shape: PropShape::Mesh(std::sync::Arc::new(patch)),
                            transform: whole,
                            color: ink,
                        });
                    }
                }
            }
        }
        1 => {
            for i in 0..4 {
                let seam = (0..=40u8).map(|j| {
                    let a = TAU * f32::from(j) / 40.;
                    let (s, c) = a.sin_cos();
                    let p = match i {
                        0 => vec3(s, c, 0.),
                        1 => vec3(s, 0., c),
                        _ => vec3(if i == 2 { 1. } else { -1. } * (0.4 + 0.45 * c * c), c, s),
                    };
                    whole.transform_point3(p.normalize() * 0.5)
                });
                all.push(tube(seam, 0.023, ink));
            }
        }
        _ => {
            let palette = if design == 2 {
                [[0.06, 0.29, 0.8, 1.], [1., 0.76, 0.1, 1.], CREAM]
            } else {
                [RED, [0.04, 0.72, 0.83, 1.], [1., 0.82, 0.12, 1.]]
            };
            for i in 0..6u8 {
                let mut panel = nudgeling_figure::rig::PropMesh::default();
                let point = |row: u8, col: u8| {
                    let a = (f32::from(row) / 16. - 0.5) * PI;
                    let twist = if design == 2 { a.sin() * 0.9 } else { 0. };
                    let b = (f32::from(i) + f32::from(col) * 0.15) * TAU / 6. + twist;
                    vec3(a.cos() * b.sin(), a.sin(), a.cos() * b.cos()) * 0.512
                };
                for y in 0..16 {
                    for x in 0..6 {
                        quad(
                            &mut panel,
                            [
                                point(y, x),
                                point(y + 1, x),
                                point(y + 1, x + 1),
                                point(y, x + 1),
                            ],
                        );
                    }
                }
                all.push(Prop {
                    shape: PropShape::Mesh(std::sync::Arc::new(panel)),
                    transform: whole,
                    color: palette[usize::from(i % 3)],
                });
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller_and_rig, run};

    fn play(ball: &mut BallGame, c: &mut Controller, out: &mut Vec<StageToDaemon>, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            run(c, DT);
            ball.update(DT, c, out);
        }
    }

    fn states(out: &mut Vec<StageToDaemon>) -> Vec<BallState> {
        out.drain(..)
            .filter_map(|m| match m {
                StageToDaemon::Ball { state } => Some(state),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn flies_to_and_fro() {
        let (mut c, seen) = controller_and_rig();
        let (mut ball, mut out) = (BallGame::default(), Vec::new());
        ball.start(1.0, &mut c, &mut out);
        play(&mut ball, &mut c, &mut out, 0.6);
        assert!(seen.borrow().hands.2 > 0.9 && !ball.props().is_empty());
        assert!(ball.target(&c).is_none(), "still in its hands");
        let mut results = Vec::new();
        for _ in 0..40 {
            play(&mut ball, &mut c, &mut out, 0.4);
            if let Some(target) = ball.target(&c) {
                let at = c.space.to_screen(target.center());
                assert!(!ball.hit(at + Vec2::splat(300.0), &c), "beside it");
                assert!(ball.hit(at, &c));
            }
            results.extend(states(&mut out));
        }
        let caught = results.iter().filter(|s| **s == BallState::Caught).count();
        assert!(caught >= 5, "{results:?}");
    }

    #[test]
    fn stops_when_nobody_plays_or_it_is_carried_away() {
        let (mut c, seen) = controller_and_rig();
        let (mut ball, mut out) = (BallGame::default(), Vec::new());
        ball.start(0.0, &mut c, &mut out);
        play(&mut ball, &mut c, &mut out, 20.0);
        assert_eq!(states(&mut out), [BallState::Over]);
        assert!(!ball.is_playing() && ball.props().is_empty());
        ball.start(0.0, &mut c, &mut out);
        play(&mut ball, &mut c, &mut out, 1.0);
        c.pick_up(c.anchor);
        play(&mut ball, &mut c, &mut out, 0.1);
        assert_eq!(states(&mut out), [BallState::Over]);
        assert_eq!(seen.borrow().hands.2, 0.0);
        // It cannot begin like that; the daemon must not wait for it.
        ball.start(0.0, &mut c, &mut out);
        assert_eq!(states(&mut out), [BallState::Over]);
    }

    #[test]
    fn every_ball_fits_the_same_hit_area() {
        for design in 0..4 {
            let center = vec3(0.7, -0.2, 1.);
            let parts = ball(center, 0.12, 1.4, design);
            assert!(parts.len() > 1);
            for part in parts {
                match part.shape {
                    PropShape::Mesh(m) => assert!(
                        m.positions.iter().all(|v| part
                            .transform
                            .transform_point3(*v)
                            .distance(center)
                            < 0.125)
                    ),
                    PropShape::Tube { points, .. } => {
                        assert!(points.iter().all(|p| p.distance(center) < 0.125))
                    }
                    _ => assert!(part.transform.is_finite()),
                }
            }
        }
    }

    #[test]
    fn a_throw_arrives() {
        let (from, to) = (vec3(0.0, 1.0, 0.2), vec3(1.0, 0.1, 0.0));
        let mut game = Game {
            phase: Phase::ToUser,
            time: 0.0,
            at: from,
            velocity: throw(from, to, 1.0),
            turn: 0.0,
            skill: 0.0,
            caught: 0,
            dropped: 0,
        };
        for _ in 0..1000 {
            fly(&mut game, 0.001, -9.0);
        }
        assert!(game.at.distance(to) < 0.02, "{}", game.at);
    }
}
