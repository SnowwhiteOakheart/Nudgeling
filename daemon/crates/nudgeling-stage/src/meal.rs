//! The snack in the figure's hand while it eats: gets smaller with every bite.
//! How it tasted is decided by the daemon (`avatar_fed`).

use glam::vec2;
use nudgeling_figure::gesture::food_left;
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::Food;

use crate::controller::Controller;
use crate::ui_model::FoodInHand;

/// From the wrist to what the fingers hold, in body heights.
const IN_HAND: f32 = 0.045;

#[derive(Debug, Default)]
pub struct Meal {
    food: Option<Food>,
}

impl Meal {
    /// Eats it now, unless the figure has its hands full. The events of a meal
    /// before must be handled already.
    pub fn serve(&mut self, food: Food, c: &mut Controller) {
        c.play(Gesture::Eat);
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
        self.food.map(|food| FoodInHand {
            food,
            center: hand - vec2(0.0, IN_HAND * figure_height),
            figure_height,
            left: food_left(c.gesture_time()),
        })
    }
}
