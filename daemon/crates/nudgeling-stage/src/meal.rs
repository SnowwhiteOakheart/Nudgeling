//! What the user gave the figure, in its hand: every bite takes a piece out of a
//! snack ([`crate::snacks`]), a cup is emptied in sips. Where it is comes from the
//! hand ([`nudgeling_figure::held`]). How it tasted is decided by the daemon
//! (`avatar_fed`).

use glam::{Affine3A, Quat, Vec3, vec3};
use nudgeling_figure::gesture::{drink_left, water_left};
use nudgeling_figure::held::{
    CAKE_HIGH, CAKE_ON_PLATE, CORE_FLIES_S, GLASS, STRAW, has_cake_in_hand,
};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::Food;

use crate::controller::Controller;
use crate::geom::smoothstep;
use crate::pastime;
use crate::snacks;
use crate::ui_model::FoodInHand;

/// The core of the apple flies this long, so fast (body heights per second)
/// and is pulled down so much.
const FLIGHT_S: f32 = 1.15;
const THROWN: Vec3 = vec3(-0.42, 0.85, -0.3);
const FALLS: f32 = 2.6;
/// Out of the hand of the user it gets into the grip of the figure so fast (s).
const HANDED_S: f32 = 0.35;

#[derive(Debug, Default)]
pub struct Meal {
    food: Option<Food>,
    /// Where the user let go of it, one unit = one body height.
    from: Option<Affine3A>,
}

impl Meal {
    /// Eats or drinks it now, unless the figure has its hands full. The events of a meal
    /// before must be handled already.
    pub fn serve(&mut self, food: Food, c: &mut Controller) {
        c.play(gesture(food));
        if c.is_eating() {
            self.food = Some(food);
            self.from = None;
        }
    }

    /// The same with something out of the user's hand, which was there (see
    /// [`uneaten`]). `false`: it cannot eat now.
    pub fn take(&mut self, food: Food, from: Affine3A, c: &mut Controller) -> bool {
        self.serve(food, c);
        let eats = c.is_eating();
        self.from = eats.then_some(from);
        eats
    }

    /// The figure stopped eating; what it ate if it ate up.
    pub fn over(&mut self, finished: bool) -> Option<Food> {
        self.food.take().filter(|_| finished)
    }

    /// Where it is and how much is left of it.
    #[must_use]
    pub fn view(&self, c: &Controller) -> Option<FoodInHand> {
        let food = self.food?;
        let left = left(food, c);
        // Not the core that flies away, nor the empty plate.
        if left <= 0.0 && !food.is_drink() {
            return None;
        }
        let at = c.space.world_to_screen(place(food, c)?.translation.into());
        Some(FoodInHand {
            food,
            center: c.space.to_local(at),
            size: c.screen_bounds().height as f32 * if food.is_drink() { 0.09 } else { 0.08 },
            left,
        })
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let Some(food) = self.food else {
            return Vec::new();
        };
        let (gesture, time) = (gesture(food), c.gesture_time());
        // It comes and goes with the arm.
        let mut out = smoothstep(0.35, 0.9, gesture.weight(time));
        if let Some(from) = self.from.filter(|_| time < HANDED_S) {
            let Some(to) = hold(food, c) else {
                return uneaten(food, from, c);
            };
            let share = smoothstep(0.0, HANDED_S, time);
            return uneaten(food, between(&from, &to, share), c);
        }
        if self.from.is_some() && time < gesture.duration() * 0.5 {
            // It was there before the arm.
            out = 1.0;
        }
        let Some(whole) = place(food, c).filter(|_| out > 0.01) else {
            return Vec::new();
        };
        if food.is_drink() {
            return pastime::cup_in_hand(whole, c.rig().height(), out, left(food, c));
        }
        let mut props = Vec::new();
        if food == Food::Cake
            && let Some(plate) = in_hand(gesture, true, c)
        {
            props.extend(plate_below(plate * grown(out)));
        }
        let whole = if food == Food::Apple && time > CORE_FLIES_S {
            let flies = time - CORE_FLIES_S;
            let goes = 1.0 - smoothstep(FLIGHT_S - 0.3, FLIGHT_S, flies);
            if goes <= 0.0 {
                return props;
            }
            whole * Affine3A::from_quat(Quat::from_rotation_x(flies * 11.0)) * grown(goes)
        } else {
            whole * grown(out)
        };
        let bites = gesture.bites_taken(time);
        let Some(mesh) = snacks::mesh(food, bites) else {
            return props;
        };
        props.extend(snack(food, bites, mesh, whole));
        props
    }
}

fn snack(
    food: Food,
    bites: usize,
    mesh: std::sync::Arc<nudgeling_figure::rig::PropMesh>,
    whole: Affine3A,
) -> impl Iterator<Item = Prop> {
    let body = Prop {
        shape: PropShape::Mesh(mesh),
        transform: whole,
        color: [1.0; 4],
    };
    let on_top = on_top(food, bites);
    let on_top = on_top.into_iter().map(move |(shape, part, color)| Prop {
        shape,
        transform: whole * part,
        color,
    });
    std::iter::once(body).chain(on_top)
}

/// All of it in one piece, a cake with its plate. `whole`: its place in the
/// world (of the plate, if it has one), one unit = one body height.
pub(crate) fn uneaten(food: Food, whole: Affine3A, c: &Controller) -> Vec<Prop> {
    if food.is_drink() {
        let size = whole.to_scale_rotation_translation().0.x;
        // The handle is a tube, which has its own size.
        let upright = whole * Affine3A::from_scale(Vec3::splat(1.0 / size.max(0.001)));
        let height = c.rig().height();
        let body = upright * Affine3A::from_scale(Vec3::splat(height));
        return pastime::cup_in_hand(body, height, size / height, 1.0);
    }
    let Some(mesh) = snacks::mesh(food, 0) else {
        return Vec::new();
    };
    if food == Food::Cake {
        let on_plate = whole * Affine3A::from_translation(CAKE_ON_PLATE);
        let mut props: Vec<Prop> = plate_below(whole).collect();
        props.extend(snack(food, 0, mesh, on_plate));
        return props;
    }
    snack(food, 0, mesh, whole).collect()
}

/// The glass of water it drinks with a straw, which comes and goes with the arm.
pub(crate) fn glass(c: &Controller) -> Vec<Prop> {
    const WATER: [f32; 4] = [0.5, 0.78, 0.95, 0.62];
    const SHEEN: [f32; 4] = [0.78, 0.92, 1.0, 0.75];
    const CLEAR: [f32; 4] = [0.88, 0.95, 1.0, 0.24];
    const EDGE: [f32; 4] = [0.93, 0.98, 1.0, 0.7];
    const STRIPED: [f32; 4] = [0.95, 0.36, 0.5, 1.0];
    let motion = Gesture::DrinkWater;
    if c.gesture() != Some(motion) {
        return Vec::new();
    }
    let time = c.gesture_time();
    let out = smoothstep(0.35, 0.9, motion.weight(time));
    let Some(whole) = in_hand(motion, false, c).filter(|_| out > 0.01) else {
        return Vec::new();
    };
    let whole = whole * grown(out);
    let (high, wide) = GLASS;
    let bottom = -high * 0.5 + 0.004;
    let level = (high - 0.013) * water_left(time);
    let round = |wide: f32, high: f32, y: f32, color| {
        let (shape, at, color) = part(
            PropShape::Cylinder,
            vec3(wide, high, wide),
            0.0,
            Vec3::Y * y,
            color,
        );
        Prop {
            shape,
            transform: whole * at,
            color,
        }
    };
    let straw = Prop {
        shape: PropShape::Tube {
            points: STRAW.map(|p| whole.transform_point3(p)).to_vec(),
            radius: 0.0026 * out * c.rig().height(),
        },
        transform: Affine3A::IDENTITY,
        color: STRIPED,
    };
    vec![
        straw,
        round(wide * 0.9, level, bottom + level * 0.5, WATER),
        round(wide * 0.9, 0.001, bottom + level, SHEEN),
        round(wide, 0.004, bottom - 0.002, EDGE),
        round(wide, high, 0.0, CLEAR),
        round(wide * 1.03, 0.0018, high * 0.5, EDGE),
    ]
}

/// The hand it takes this with.
pub(crate) const fn hand_for(food: Food) -> Joint {
    match food {
        // The plate.
        Food::Cake => Joint::LHand,
        _ => Joint::RHand,
    }
}

/// Where its wrist belongs to grip what is `at` (both world space).
pub(crate) fn wrist_for(food: Food, at: Vec3, c: &Controller) -> Vec3 {
    let Some(held) = gesture(food).holds(food == Food::Cake, 0.0) else {
        return at;
    };
    let (_, turn, _) = c.rig().pose().root.to_scale_rotation_translation();
    let from_wrist: Vec3 = held.from_wrist().translation.into();
    at - turn * from_wrist * c.rig().height()
}

/// Where it holds it while it eats: a cake by its plate.
fn hold(food: Food, c: &Controller) -> Option<Affine3A> {
    in_hand(gesture(food), food == Food::Cake, c)
}

fn between(from: &Affine3A, to: &Affine3A, share: f32) -> Affine3A {
    let (size, turn, at) = from.to_scale_rotation_translation();
    let (to_size, to_turn, to_at) = to.to_scale_rotation_translation();
    Affine3A::from_scale_rotation_translation(
        size.lerp(to_size, share),
        turn.slerp(to_turn, share),
        at.lerp(to_at, share),
    )
}

fn grown(size: f32) -> Affine3A {
    Affine3A::from_scale(Vec3::splat(size))
}

const fn gesture(food: Food) -> Gesture {
    match food {
        Food::Apple => Gesture::EatApple,
        Food::Cake => Gesture::EatCake,
        Food::Onigiri => Gesture::Eat,
        Food::Tea => Gesture::Drink,
    }
}

fn left(food: Food, c: &Controller) -> f32 {
    let time = c.gesture_time();
    if food.is_drink() {
        // The last drop is gone when the cup is down.
        drink_left(time).max(0.03)
    } else {
        gesture(food).food_left(time)
    }
}

/// Its place in the world, one unit = one body height.
fn place(food: Food, c: &Controller) -> Option<Affine3A> {
    let (gesture, time) = (gesture(food), c.gesture_time());
    match food {
        Food::Cake if !has_cake_in_hand(time) => {
            // On the plate, whatever the other hand does.
            let held = gesture.holds(false, time)?;
            let plate = gesture.holds(true, time)?;
            let on = Affine3A::from_translation(held.at - plate.at);
            Some(in_hand(gesture, true, c)? * on)
        }
        Food::Apple if time > CORE_FLIES_S => {
            // From where the hand let go of it, though the hand goes on.
            let (now, then) = (
                gesture.holds(false, time)?,
                gesture.holds(false, CORE_FLIES_S)?,
            );
            let flies = time - CORE_FLIES_S;
            let way = then.at - now.at + THROWN * flies - Vec3::Y * FALLS * 0.5 * flies * flies;
            let hand = in_hand(gesture, false, c)?;
            Some(
                Affine3A::from_translation(hand.transform_vector3(now.turn.inverse() * way)) * hand,
            )
        }
        _ => in_hand(gesture, false, c),
    }
}

/// Where the thing in one hand is.
pub(crate) fn in_hand(gesture: Gesture, is_left: bool, c: &Controller) -> Option<Affine3A> {
    let held = gesture.holds(is_left, c.gesture_time())?;
    let wrist = c.joint(if is_left { Joint::LHand } else { Joint::RHand })?;
    let (_, turn, _) = c.rig().pose().root.to_scale_rotation_translation();
    let size = Vec3::splat(c.rig().height());
    let hand = Affine3A::from_scale_rotation_translation(size, turn, wrist);
    Some(hand * held.from_wrist())
}

type Part = (PropShape, Affine3A, [f32; 4]);

fn part(shape: PropShape, size: Vec3, angle: f32, at: Vec3, color: [f32; 4]) -> Part {
    let turn = Quat::from_rotation_z(angle);
    let place = Affine3A::from_scale_rotation_translation(size, turn, at);
    (shape, place, color)
}

fn plate_below(plate: Affine3A) -> impl Iterator<Item = Prop> {
    const CHINA: [f32; 4] = [0.97, 0.96, 0.94, 1.0];
    const RIM: [f32; 4] = [0.36, 0.55, 0.78, 1.0];
    [
        (0.056, 0.005, -0.0025, CHINA),
        (0.112, 0.004, 0.001, CHINA),
        (0.116, 0.003, 0.0025, RIM),
        (0.106, 0.003, 0.0032, CHINA),
        (0.074, 0.0024, 0.0038, [0.92, 0.92, 0.91, 1.0]),
    ]
    .into_iter()
    .map(move |(wide, high, y, color)| {
        let size = vec3(wide, high, wide);
        let (shape, at, color) = part(PropShape::Cylinder, size, 0.0, Vec3::Y * y, color);
        Prop {
            shape,
            transform: plate * at,
            color,
        }
    })
}

/// What sits on the snack until it is bitten off.
fn on_top(food: Food, bites: usize) -> Vec<Part> {
    match food {
        Food::Apple => vec![
            part(
                PropShape::Cylinder,
                vec3(0.0028, 0.018, 0.0028),
                -0.25,
                vec3(0.002, 0.02, 0.0),
                [0.42, 0.27, 0.18, 1.0],
            ),
            part(
                PropShape::Sphere,
                vec3(0.018, 0.0075, 0.004),
                0.5,
                vec3(0.012, 0.0265, 0.0),
                [0.42, 0.75, 0.42, 1.0],
            ),
        ],
        // Puffs of cream along the piece, and a strawberry on the crust.
        Food::Cake => {
            let top = CAKE_HIGH * 0.5;
            let puffs = [(0.02, 1), (0.007, 2)].into_iter().filter(|p| bites < p.1);
            let mut all: Vec<Part> = puffs
                .map(|(x, _)| {
                    part(
                        PropShape::Sphere,
                        vec3(0.01, 0.009, 0.01),
                        0.0,
                        vec3(x, top + 0.002, 0.0),
                        [1.0, 0.97, 0.92, 1.0],
                    )
                })
                .collect();
            if bites < 3 {
                all.push(part(
                    PropShape::Sphere,
                    vec3(0.016, 0.018, 0.016),
                    0.2,
                    vec3(-0.0075, top + 0.007, 0.0),
                    [0.9, 0.2, 0.26, 1.0],
                ));
            }
            all
        }
        Food::Onigiri | Food::Tea => Vec::new(),
    }
}
