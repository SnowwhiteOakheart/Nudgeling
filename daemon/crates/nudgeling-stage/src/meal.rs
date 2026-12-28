//! What the user gave the figure, in its hand: a snack gets smaller with every
//! bite, a cup is emptied in sips. Where it is comes from the hand
//! ([`nudgeling_figure::held`]). How it tasted is decided by the daemon
//! (`avatar_fed`).

use glam::{Affine3A, Quat, Vec2, Vec3, vec3};
use nudgeling_figure::gesture::{drink_left, food_left};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::Food;

use crate::controller::Controller;
use crate::geom::{lerp, smoothstep};
use crate::pastime;
use crate::ui_model::FoodInHand;

/// So much smaller is the last bite.
const LAST_BITE: f32 = 0.5;
/// Half as thick as a whole snack.
const HALF: f32 = 0.026;

#[derive(Debug, Default)]
pub struct Meal {
    food: Option<Food>,
}

impl Meal {
    /// Eats or drinks it now, unless the figure has its hands full. The events of a meal
    /// before must be handled already.
    pub fn serve(&mut self, food: Food, c: &mut Controller) {
        c.play(gesture(food));
        if c.is_eating() {
            self.food = Some(food);
        }
    }

    /// The figure stopped eating; what it ate if it ate up.
    pub fn over(&mut self, finished: bool) -> Option<Food> {
        self.food.take().filter(|_| finished)
    }

    /// Where it is and how much is left of it.
    #[must_use]
    pub fn view(&self, c: &Controller) -> Option<FoodInHand> {
        let food = self.food?;
        let (whole, _) = place(food, c)?;
        let at = c.space.world_to_screen(whole.translation.into());
        Some(FoodInHand {
            food,
            center: c.space.to_local(at),
            size: c.screen_bounds().height as f32 * if food.is_drink() { 0.09 } else { 0.08 },
            left: left(food, c),
        })
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let Some(food) = self.food else {
            return Vec::new();
        };
        let Some((whole, to_palm)) = place(food, c) else {
            return Vec::new();
        };
        // It comes and goes with the arm.
        let out = smoothstep(0.35, 0.9, gesture(food).weight(c.gesture_time()));
        let left = left(food, c);
        if out <= 0.01 || left <= 0.02 {
            return Vec::new();
        }
        if food.is_drink() {
            return pastime::cup_in_hand(whole, c.rig().height(), out, left);
        }
        let size = lerp(LAST_BITE, 1.0, left);
        // What is left stays in the hand.
        let whole = whole
            * Affine3A::from_translation(to_palm * HALF * (1.0 - size))
            * Affine3A::from_scale(Vec3::splat(size * out));
        looks(food, 1.0 - left)
            .into_iter()
            .map(|(shape, part, color)| Prop {
                shape,
                transform: whole * part,
                color,
            })
            .collect()
    }
}

const fn gesture(food: Food) -> Gesture {
    if food.is_drink() {
        Gesture::Drink
    } else {
        Gesture::Eat
    }
}

fn left(food: Food, c: &Controller) -> f32 {
    let time = c.gesture_time();
    if food.is_drink() {
        // The last drop is gone when the cup is down.
        drink_left(time).max(0.03)
    } else {
        food_left(time)
    }
}

/// Its place in the world, one unit = one body height, and where the palm is
/// from there.
fn place(food: Food, c: &Controller) -> Option<(Affine3A, Vec3)> {
    let held = gesture(food).holds(c.gesture_time())?;
    let wrist = c.joint(Joint::RHand)?;
    let (_, turn, _) = c.rig().pose().root.to_scale_rotation_translation();
    let size = Vec3::splat(c.rig().height());
    let hand = Affine3A::from_scale_rotation_translation(size, turn, wrist);
    Some((hand * held.from_wrist(), held.to_palm()))
}

type Part = (PropShape, Affine3A, [f32; 4]);

/// A snack around zero, in body heights; `eaten` of it is gone.
fn looks(food: Food, eaten: f32) -> Vec<Part> {
    let part = |shape, size: Vec3, angle: f32, at: Vec3, color| -> Part {
        let turn = Quat::from_rotation_z(angle);
        let place = Affine3A::from_scale_rotation_translation(size, turn, at);
        (shape, place, color)
    };
    let ball = |size: Vec3, at: Vec3, color| part(PropShape::Sphere, size, 0.0, at, color);
    // Where it was bitten: at the top, towards the mouth.
    let bite = |color| {
        let size = 0.034 * smoothstep(0.0, 0.4, eaten);
        ball(Vec3::splat(size), vec3(0.008, 0.014, -0.004), color)
    };
    let mut all = match food {
        Food::Apple => {
            let red = [0.86, 0.2, 0.2, 1.0];
            vec![
                ball(vec3(0.036, 0.046, 0.046), vec3(-0.008, 0.0, 0.0), red),
                ball(vec3(0.036, 0.046, 0.046), vec3(0.008, 0.0, 0.0), red),
                ball(
                    vec3(0.008, 0.012, 0.004),
                    vec3(0.013, 0.009, 0.022),
                    [1.0, 0.72, 0.68, 1.0],
                ),
                part(
                    PropShape::Cylinder,
                    vec3(0.004, 0.016, 0.004),
                    -0.25,
                    vec3(0.002, 0.026, 0.0),
                    [0.42, 0.27, 0.18, 1.0],
                ),
                part(
                    PropShape::Sphere,
                    vec3(0.02, 0.009, 0.005),
                    0.5,
                    vec3(0.012, 0.03, 0.0),
                    [0.42, 0.75, 0.42, 1.0],
                ),
            ]
        }
        Food::Onigiri => {
            let rice = [0.98, 0.98, 0.95, 1.0];
            let corners = [
                Vec2::new(0.0, 0.019),
                Vec2::new(-0.02, -0.014),
                Vec2::new(0.02, -0.014),
            ];
            let mut all = vec![ball(vec3(0.042, 0.04, 0.026), vec3(0.0, -0.003, 0.0), rice)];
            for i in 0..3 {
                for step in 0..5u8 {
                    let at = corners[i].lerp(corners[(i + 1) % 3], f32::from(step) * 0.2);
                    all.push(ball(vec3(0.019, 0.019, 0.023), at.extend(0.0), rice));
                }
            }
            all.push(part(
                PropShape::Cushion,
                vec3(0.024, 0.022, 0.028),
                0.0,
                vec3(0.0, -0.014, 0.0),
                [0.12, 0.17, 0.15, 1.0],
            ));
            all
        }
        Food::Cake => {
            let sponge = [0.96, 0.8, 0.55, 1.0];
            let cream = [1.0, 0.97, 0.92, 1.0];
            let berry = [0.9, 0.24, 0.3, 1.0];
            let mut all: Vec<Part> = [
                (-0.015, 0.011, 0.040, sponge),
                (-0.0075, 0.005, 0.0405, berry),
                (0.001, 0.012, 0.040, sponge),
                (0.011, 0.009, 0.043, cream),
            ]
            .map(|(y, high, wide, color)| {
                part(
                    PropShape::Cube,
                    vec3(wide, high, wide * 0.8),
                    0.0,
                    Vec3::Y * y,
                    color,
                )
            })
            .into();
            for x in [-0.014, 0.0, 0.014] {
                all.push(ball(Vec3::splat(0.012), vec3(x, 0.013, 0.012), cream));
            }
            all.push(ball(
                vec3(0.016, 0.018, 0.016),
                vec3(0.0, 0.022, 0.0),
                berry,
            ));
            all
        }
        Food::Tea => Vec::new(),
    };
    if eaten > 0.0 {
        all.push(bite(match food {
            Food::Apple => [0.98, 0.93, 0.74, 1.0],
            Food::Onigiri => [0.93, 0.55, 0.45, 1.0],
            Food::Cake | Food::Tea => [1.0, 0.88, 0.66, 1.0],
        }));
    }
    all
}
