//! Tossing a coin and rolling dice. What comes out is decided already, it only
//! has to look as if it were just happening.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, Mat3, Quat, Vec3, vec3};
use nudgeling_figure::Gesture;
use nudgeling_figure::gesture::{COIN_CAUGHT_S, COIN_LAID_S, COIN_SHOWN_S, COIN_UP_S};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::{LookTarget, Shown, StageToDaemon};

use crate::closeup::Closeup;
use crate::controller::Controller;
use crate::geom::{Rect, Rng, lerp, smoothstep, to_point};

const GOLD: [f32; 4] = [0.98, 0.76, 0.26, 1.0];
const DARK_GOLD: [f32; 4] = [0.62, 0.4, 0.08, 1.0];
const IVORY: [f32; 4] = [0.97, 0.95, 0.88, 1.0];
const PIP: [f32; 4] = [0.14, 0.13, 0.2, 1.0];

/// In body heights.
const COIN: f32 = 0.05;
const COIN_THICK: f32 = 0.007;
/// So high above the hand it flies.
const COIN_HIGH: f32 = 0.42;
const COIN_TURNS: f32 = 6.0;

/// A die flies in and rolls this long (s), can be seen this long and goes.
const ROLLS_S: f32 = 2.0;
const DICE_STAY_S: f32 = 5.5;
const DICE_MOST_S: f32 = 12.0;
const DICE_GO_S: f32 = 0.3;
/// Edge and height above the eyes in body heights.
const DIE: f32 = 0.17;
const DIE_UP: f32 = 0.33;
/// It has come to rest almost straight: so one sees that it is a cube.
const DIE_TILT: (f32, f32) = (0.16, -0.2);

/// The coin it tosses.
#[derive(Debug, Default)]
pub struct CoinToss {
    /// `true`: heads.
    side: Option<bool>,
    /// Since the hand moves (s).
    time: Option<f32>,
    has_told: bool,
}

impl CoinToss {
    pub fn start(&mut self, heads: bool, closeup: &mut Closeup, c: &mut Controller) {
        *self = Self {
            side: Some(heads),
            ..Self::default()
        };
        closeup.come(c);
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.side.is_some()
    }

    /// Ends it. The daemon always hears of it once: only then the figure says
    /// what came out.
    pub fn stop(
        &mut self,
        closeup: &mut Closeup,
        c: &mut Controller,
        out: &mut Vec<StageToDaemon>,
    ) {
        if self.side.take().is_some() {
            self.tell(out);
            closeup.go();
            c.set_look_target(LookTarget::Cursor);
        }
        self.time = None;
    }

    fn tell(&mut self, out: &mut Vec<StageToDaemon>) {
        if !std::mem::replace(&mut self.has_told, true) {
            out.push(StageToDaemon::Shown { what: Shown::Coin });
        }
    }

    pub fn update(
        &mut self,
        delta: f32,
        closeup: &mut Closeup,
        c: &mut Controller,
        out: &mut Vec<StageToDaemon>,
    ) {
        if !self.is_playing() {
            return;
        }
        let Some(time) = &mut self.time else {
            if closeup.is_near() {
                c.play(Gesture::TossCoin);
                self.time = Some(0.0);
            }
            return;
        };
        *time += delta;
        let time = *time;
        if !c.is_free() || c.is_walking() || !c.visible || !c.is_gesturing() {
            self.stop(closeup, c, out);
            return;
        }
        if time >= COIN_SHOWN_S {
            self.tell(out);
        }
        let flies = time < COIN_CAUGHT_S;
        let look = coin_at(time, c).filter(|_| flies && time > COIN_UP_S);
        c.set_look_target(look.map_or(LookTarget::User, |at| LookTarget::Screen {
            point: to_point(c.space.world_to_screen(at.translation.into())),
        }));
    }

    /// The coin where the hands are in this picture.
    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let (Some(heads), Some(time)) = (self.side, self.time) else {
            return Vec::new();
        };
        coin_at(time, c).map_or_else(Vec::new, |at| coin(at, heads, c.rig().height()))
    }
}

/// Where the coin is: +y is the side that counts, -z the upper edge of its
/// picture. `None` = in the closed hand.
fn coin_at(time: f32, c: &Controller) -> Option<Affine3A> {
    let height = c.rig().height();
    // On the thumb.
    let throws = c.rig().hand_frame(false);
    let thumb = Vec3::from(throws.translation) + Vec3::Y * 0.045 * height;
    if time < COIN_CAUGHT_S {
        let share = ((time - COIN_UP_S) / (COIN_CAUGHT_S - COIN_UP_S)).clamp(0.0, 1.0);
        let up = Vec3::Y * 4.0 * share * (1.0 - share) * COIN_HIGH * height;
        let turn = Quat::from_rotation_x(share * COIN_TURNS * TAU + 0.35);
        return Some(Affine3A::from_rotation_translation(turn, thumb + up));
    }
    if time < COIN_LAID_S {
        return None;
    }
    let lies = c.rig().hand_frame(true);
    let back = Vec3::from(lies.matrix3.y_axis).normalize_or(Vec3::Y);
    let at = Vec3::from(lies.translation) + back * 0.02 * height;
    // The picture stands upright for the user.
    let upper = (Vec3::Y - back * back.y).normalize_or(Vec3::NEG_Z);
    let turn = Mat3::from_cols(back.cross(-upper), back, -upper);
    Some(Affine3A::from_mat3_translation(turn, at))
}

fn coin(at: Affine3A, heads: bool, height: f32) -> Vec<Prop> {
    let whole = at * Affine3A::from_scale(Vec3::splat(height));
    let part = |shape, size: Vec3, turn: Quat, at: Vec3, color| Prop {
        shape,
        transform: whole * Affine3A::from_scale_rotation_translation(size, turn, at),
        color,
    };
    let flat = Quat::IDENTITY;
    let rim = vec3(COIN, COIN_THICK, COIN);
    let inner = vec3(COIN * 0.84, COIN_THICK + 0.0012, COIN * 0.84);
    let mut props = vec![
        part(PropShape::Cylinder, rim, flat, Vec3::ZERO, DARK_GOLD),
        part(PropShape::Cylinder, inner, flat, Vec3::ZERO, GOLD),
    ];
    for (is_head, up) in [(heads, 1.0), (!heads, -1.0)] {
        // On the lower side it is turned over the edge.
        let on = |x: f32, z: f32| vec3(x, up * COIN_THICK * 0.62, z * up) * vec3(COIN, 1.0, COIN);
        let thin = COIN_THICK * 0.6;
        if is_head {
            let head = vec3(COIN * 0.3, thin, COIN * 0.34);
            let chest = vec3(COIN * 0.54, thin, COIN * 0.26);
            props.push(part(
                PropShape::Sphere,
                head,
                flat,
                on(0.0, -0.13),
                DARK_GOLD,
            ));
            props.push(part(
                PropShape::Sphere,
                chest,
                flat,
                on(0.0, 0.19),
                DARK_GOLD,
            ));
        } else {
            // A one.
            props.push(Prop {
                shape: PropShape::Tube {
                    points: [(-0.14, -0.1), (0.03, -0.24), (0.03, 0.24)]
                        .into_iter()
                        .map(|(x, z)| whole.transform_point3(on(x, z)))
                        .collect(),
                    radius: COIN * 0.055 * height,
                },
                transform: Affine3A::IDENTITY,
                color: DARK_GOLD,
            });
        }
    }
    props
}

#[derive(Debug, Clone, Copy)]
struct Die {
    number: u8,
    axis: Vec3,
    turns: f32,
}

/// Dice above its head.
#[derive(Debug, Default)]
pub struct DiceRoll {
    dice: Vec<Die>,
    time: f32,
    has_told: bool,
    rng: Rng,
}

impl DiceRoll {
    pub fn start(&mut self, numbers: &[u8]) {
        self.dice = numbers
            .iter()
            .filter(|n| (1..=6).contains(*n))
            .take(6)
            .map(|number| {
                let mut any = || self.rng.range(-1.0, 1.0);
                let axis = vec3(any() + 0.3, any(), any() * 0.6).normalize_or(Vec3::X);
                Die {
                    number: *number,
                    axis,
                    turns: self.rng.range(3.0, 4.5),
                }
            })
            .collect();
        self.time = 0.0;
        self.has_told = false;
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        !self.dice.is_empty()
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        if !self.is_playing() {
            return;
        }
        self.time += delta;
        if (self.time >= ROLLS_S + 0.15 || !c.visible) && !self.has_told {
            self.has_told = true;
            out.push(StageToDaemon::Shown { what: Shown::Dice });
        }
        let stays = self.time < DICE_STAY_S || (c.is_talking() && self.time < DICE_MOST_S);
        if stays {
            let above = c.rig().eye_position() + Vec3::Y * DIE_UP * c.rig().height();
            let look = LookTarget::Screen {
                point: to_point(c.space.world_to_screen(above)),
            };
            let rolls = self.time < ROLLS_S + 0.3;
            c.set_look_target(if rolls { look } else { LookTarget::User });
        } else if self.time < DICE_MOST_S {
            // From here on it only shrinks.
            self.time = DICE_MOST_S;
        }
        if self.time >= DICE_MOST_S + DICE_GO_S {
            self.dice.clear();
            c.set_look_target(LookTarget::Cursor);
        }
    }

    /// Desktop pixels the dice need: the bubble has to stay above them.
    #[must_use]
    pub fn area(&self, c: &Controller) -> Option<Rect> {
        self.is_playing().then(|| {
            let height = c.rig().height();
            let half = vec3(0.1, DIE, 0.0) * height;
            let middle = c.rig().eye_position() + Vec3::Y * DIE_UP * height;
            Rect::around([middle - half, middle + half].map(|p| c.space.world_to_screen(p)))
        })
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let height = c.rig().height();
        let count = self.dice.len();
        let columns = count.min(3);
        // Several of them are smaller.
        let edge = height * DIE * if count > 1 { 0.75 } else { 1.0 };
        let grown = smoothstep(0.0, 0.25, self.time)
            * (1.0 - smoothstep(DICE_MOST_S, DICE_MOST_S + DICE_GO_S, self.time));
        if grown < 0.01 {
            return Vec::new();
        }
        let middle = c.rig().eye_position() + vec3(0.0, DIE_UP, 0.05) * height;
        let mut props = Vec::with_capacity(count * 22);
        for (i, die) in self.dice.iter().enumerate() {
            let (column, row) = (i % columns, i / columns);
            let in_row = (count - row * columns).min(columns);
            let x = column as f32 - (in_row as f32 - 1.0) * 0.5;
            let share = (self.time / ROLLS_S).clamp(0.0, 1.0);
            // Slower and slower, with a hop at the end.
            let left = (1.0 - share).powi(3);
            let hop = 0.25 * (share * PI * 3.0).sin().abs() * (1.0 - share);
            let at = middle + vec3(x * 1.35, row as f32 * 1.35 + hop, 0.0) * edge;
            let turn = Quat::from_axis_angle(die.axis, left * die.turns * TAU)
                * Quat::from_rotation_x(DIE_TILT.0)
                * Quat::from_rotation_y(DIE_TILT.1)
                * shows(die.number);
            let size = edge * lerp(0.2, 1.0, grown);
            props.extend(cube(Affine3A::from_scale_rotation_translation(
                Vec3::splat(size),
                turn,
                at,
            )));
        }
        props
    }
}

/// Outwards from the side with this number; opposite ones add up to seven.
fn side_of(number: u8) -> Vec3 {
    match number {
        1 => Vec3::Z,
        2 => Vec3::Y,
        3 => Vec3::X,
        4 => Vec3::NEG_X,
        5 => Vec3::NEG_Y,
        _ => Vec3::NEG_Z,
    }
}

/// Turns the side with this number to the user.
fn shows(number: u8) -> Quat {
    match number {
        1 => Quat::IDENTITY,
        6 => Quat::from_rotation_y(PI),
        n => Quat::from_rotation_arc(side_of(n), Vec3::Z),
    }
}

/// A die with the edge 1.
fn cube(whole: Affine3A) -> Vec<Prop> {
    const FAR: f32 = 0.26;
    let mut props = vec![Prop {
        shape: PropShape::Cube,
        transform: whole,
        color: IVORY,
    }];
    for number in 1..=6_u8 {
        let on = shows(number).inverse();
        let mut pip = |x: f32, y: f32| {
            let at = on * vec3(x * FAR, y * FAR, 0.5);
            let size = Vec3::new(0.19, 0.19, 0.03);
            props.push(Prop {
                shape: PropShape::Sphere,
                transform: whole * Affine3A::from_scale_rotation_translation(size, on, at),
                color: PIP,
            });
        };
        if number % 2 == 1 {
            pip(0.0, 0.0);
        }
        if number > 1 {
            pip(-1.0, 1.0);
            pip(1.0, -1.0);
        }
        if number > 3 {
            pip(1.0, 1.0);
            pip(-1.0, -1.0);
        }
        if number == 6 {
            pip(-1.0, 0.0);
            pip(1.0, 0.0);
        }
    }
    props
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_die_shows_its_number_to_the_user() {
        for number in 1..=6 {
            let front = shows(number) * side_of(number);
            assert!(front.distance(Vec3::Z) < 1e-5, "{number}: {front}");
            assert!((side_of(number) + side_of(7 - number)).length() < 1e-6);
            // As many pips in front as it says.
            let turned = Affine3A::from_quat(shows(number));
            let pips = cube(turned)
                .iter()
                .filter(|p| p.transform.translation.z > 0.4)
                .count();
            assert_eq!(pips, usize::from(number));
        }
    }
}
