//! Pictures that move over the surface all the time.

use std::f64::consts::TAU;

use crate::model::{MaterialState, Model};

/// How far a picture scrolls before it starts anew. Whole pictures, so that
/// nothing jumps, and small enough to stay exact after days.
const SCROLL: f64 = 1024.0;
/// The same for turns around the middle.
const TURNS: f64 = 64.0 * TAU;

/// One material whose pictures move.
#[derive(Debug, Clone)]
struct Flow {
    material: usize,
    /// Scroll in U and V, and radians.
    speed: [f64; 3],
    at: [f64; 3],
}

/// Everything of a figure that flows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flows(Vec<Flow>);

impl Flows {
    pub(crate) fn new(model: &Model) -> Self {
        let flow = |(material, m): (usize, &crate::model::Material)| {
            let a = m.uv_animation?;
            Some(Flow {
                material,
                speed: [a.scroll.x, a.scroll.y, a.rotation].map(f64::from),
                at: [0.0; 3],
            })
        };
        Self(
            model
                .materials
                .iter()
                .enumerate()
                .filter_map(flow)
                .collect(),
        )
    }

    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn update(&mut self, delta: f32, materials: &mut [MaterialState]) {
        for flow in &mut self.0 {
            for ((at, speed), round) in flow
                .at
                .iter_mut()
                .zip(flow.speed)
                .zip([SCROLL, SCROLL, TURNS])
            {
                *at = (*at + speed * f64::from(delta)) % round;
            }
            if let Some(state) = materials.get_mut(flow.material) {
                state.scroll = glam::Vec2::new(flow.at[0] as f32, flow.at[1] as f32);
                state.turn = flow.at[2] as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Flows;
    use crate::model::{Material, Model, UvAnimation};
    use glam::Vec2;

    #[test]
    fn flows_evenly_and_stays_exact_for_days() {
        let moving = Material {
            uv_animation: Some(UvAnimation {
                scroll: Vec2::new(0.5, -0.25),
                rotation: 1.0,
                ..UvAnimation::default()
            }),
            ..Material::default()
        };
        let model = Model {
            materials: vec![Material::default(), moving],
            ..Model::default()
        };
        let mut states: Vec<_> = model.materials.iter().map(Material::at_rest).collect();
        let mut flows = Flows::new(&model);
        flows.update(2.0, &mut states);
        assert_eq!(states[0], Material::default().at_rest());
        assert_eq!(states[1].scroll, Vec2::new(1.0, -0.5));
        assert!((states[1].turn - 2.0).abs() < 1e-6);
        // Three days later in one go: still small numbers, and the same place.
        flows.update(259_200.0, &mut states);
        assert!(states[1].scroll.abs().max_element() < 1024.0);
        assert_eq!(states[1].scroll.x.fract(), 0.0);
        assert_eq!(states[1].scroll.y.fract(), -0.5);
    }
}
