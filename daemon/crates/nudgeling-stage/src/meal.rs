//! The snack in the figure's hand while it eats: gets smaller with every bite.
//! A cup stays as large as it is and is emptied in sips.
//! How it tasted is decided by the daemon (`avatar_fed`).

use glam::Vec2;
use nudgeling_figure::gesture::{cup_tilt, drink_left, food_left};
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::Food;

use crate::controller::Controller;
use crate::ui_model::FoodInHand;

/// From the wrist to what the fingers hold, in body heights.
const IN_HAND: f32 = 0.045;
const CUP_IN_HAND: f32 = 0.058;
/// How far a cup is tilted for a sip (radians), and at least: that tells on
/// which side the mouth is.
const TILTS: f32 = 0.7;
const UPRIGHT: f32 = 0.001;

#[derive(Debug, Default)]
pub struct Meal {
    food: Option<Food>,
}

impl Meal {
    /// Eats or drinks it now, unless the figure has its hands full. The events of a meal
    /// before must be handled already.
    pub fn serve(&mut self, food: Food, c: &mut Controller) {
        c.play(if food.is_drink() {
            Gesture::Drink
        } else {
            Gesture::Eat
        });
        if c.is_eating() {
            self.food = Some(food);
        }
    }

    /// The figure stopped eating; what it ate if it ate up.
    pub fn over(&mut self, finished: bool) -> Option<Food> {
        self.food.take().filter(|_| finished)
    }

    /// Where the snack is and how much is left of it.
    #[must_use]
    pub fn view(&self, c: &Controller) -> Option<FoodInHand> {
        let figure_height = c.screen_bounds().height as f32;
        let hand = c.space.to_local(c.joint_px(Joint::RHand));
        let time = c.gesture_time();
        // Its rim goes to the mouth.
        let neck = c.space.to_local(c.joint_px(Joint::Neck));
        let side = if neck.x < hand.x { -1.0 } else { 1.0 };
        self.food.map(|food| FoodInHand {
            food,
            center: hand
                - Vec2::Y
                    * figure_height
                    * if food.is_drink() {
                        CUP_IN_HAND
                    } else {
                        IN_HAND
                    },
            figure_height,
            left: if food.is_drink() {
                drink_left(time)
            } else {
                food_left(time)
            },
            tilt: if food.is_drink() {
                side * (TILTS * cup_tilt(time)).max(UPRIGHT)
            } else {
                0.0
            },
        })
    }
}
