//! Camera and light.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// From where the picture is seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// World -> clip space, right-handed, depth 0..1 (`glam`'s `perspective_rh`).
    pub view_proj: Mat4,
    pub position: Vec3,
    /// Height in pixels that outlines with [`OutlineMode::Screen`] refer to.
    /// Usually the monitor's, as the window is only a part of it.
    ///
    /// [`OutlineMode::Screen`]: nudgeling_figure::model::OutlineMode::Screen
    pub screen_height: f32,
}

impl Camera {
    /// Looks along -Z; `fov` (radians) spans the height of the picture.
    #[must_use]
    pub fn front(position: Vec3, fov: f32, width: u32, height: u32) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (width.max(1) as f32, height.max(1) as f32);
        let far = position.z.abs() * 4.0 + 1.0;
        let view = Mat4::from_translation(-position);
        // Written out, as the names in `glam` change.
        let y = 1.0 / (fov * 0.5).tan();
        let near = 0.05;
        let depth = far / (near - far);
        let projection = Mat4::from_cols_array(&[
            y * h / w,
            0.0,
            0.0,
            0.0, //
            0.0,
            y,
            0.0,
            0.0, //
            0.0,
            0.0,
            depth,
            -1.0, //
            0.0,
            0.0,
            near * depth,
            0.0,
        ]);
        Self {
            view_proj: projection * view,
            position,
            screen_height: h,
        }
    }
}

/// A blanket: from its hem at `x` in the world on, the figure is not drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cover {
    pub x: f32,
    /// What is covered lies to the right of `x`, otherwise to the left.
    pub is_right: bool,
}

/// Hands that reach over the edge of something flat before the figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Over {
    /// How far in front of the figure that stands, world space.
    pub z: f32,
    /// Where fingers before it can be seen (`x, y, width, height` in pixels).
    /// They must not overlap.
    pub hands: [Option<[i32; 4]>; 2],
}

/// A light from far away.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Points from the figure to the light.
    pub direction: Vec3,
    /// Linear; 1 shows a white surface facing the light as white.
    pub color: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lights {
    pub key: Light,
    pub fill: Light,
    /// Light from all around, above and below (linear).
    pub sky: Vec3,
    pub ground: Vec3,
}

impl Default for Lights {
    /// Two lights in front of the figure, 30 degrees up and to both sides.
    fn default() -> Self {
        Self {
            key: Light {
                direction: Vec3::new(0.433, 0.5, 0.75),
                color: Vec3::splat(0.75),
            },
            fill: Light {
                direction: Vec3::new(-0.433, 0.5, 0.75),
                color: Vec3::splat(0.25),
            },
            sky: Vec3::splat(0.3),
            ground: Vec3::splat(0.16),
        }
    }
}

/// What is far away gets depth 0 and what is near 1. Numbers close to 0 are much
/// finer than those close to 1, and most of the depth is used up right before
/// the camera: the other way round, thin layers like the picture of a
/// television flicker, as now one and now the other is in front.
fn from_far_to_near(view_proj: Mat4) -> Mat4 {
    let mut rows = view_proj.transpose();
    rows.z_axis = rows.w_axis - rows.z_axis;
    rows.transpose()
}

/// Depth of a plane that faces the camera at `z`.
pub(crate) fn depth_at(camera: &Camera, z: f32) -> f32 {
    let at = camera.position.with_z(z);
    (from_far_to_near(camera.view_proj).project_point3(at).z).clamp(0.0, 1.0)
}

/// `Frame` in `common.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Frame {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    screen: [f32; 4],
    key_dir: [f32; 4],
    key: [f32; 4],
    fill_dir: [f32; 4],
    fill: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
}

impl Frame {
    #[allow(clippy::cast_precision_loss)]
    pub fn new(
        camera: &Camera,
        lights: &Lights,
        size: (u32, u32),
        samples: u32,
        figure_scale: f32,
        covered_to: Option<Cover>,
    ) -> Self {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let dir = |l: &Light| l.direction.normalize_or(Vec3::Z).extend(0.0).to_array();
        let color = |c: Vec3| c.extend(0.0).to_array();
        Self {
            view_proj: from_far_to_near(camera.view_proj).to_cols_array_2d(),
            eye: camera.position.extend(figure_scale).to_array(),
            screen: [
                camera.screen_height / h,
                w / h,
                samples as f32,
                covered_to.map_or(0.0, |cover| cover.x),
            ],
            key_dir: {
                let [x, y, z, _] = dir(&lights.key);
                let side = covered_to.map_or(0.0, |c| if c.is_right { -1.0 } else { 1.0 });
                [x, y, z, side]
            },
            key: color(lights.key.color),
            fill_dir: dir(&lights.fill),
            fill: color(lights.fill.color),
            sky: color(lights.sky),
            ground: color(lights.ground),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_camera_sees_what_lies_before_it() {
        let camera = Camera::front(Vec3::new(0.0, 1.0, 4.0), 30_f32.to_radians(), 200, 100);
        let centre = camera.view_proj.project_point3(Vec3::Y);
        assert!(centre.x.abs() < 1e-5 && centre.y.abs() < 1e-5);
        assert!(centre.z > 0.0 && centre.z < 1.0, "depth 0..1");
        let top = Vec3::new(0.0, 1.0 + 4.0 * 15_f32.to_radians().tan(), 0.0);
        assert!(
            (camera.view_proj.project_point3(top).y - 1.0).abs() < 1e-4,
            "fov is the height"
        );
        assert!(camera.view_proj.project_point3(Vec3::new(0.5, 1.0, 0.0)).x > 0.0);
    }

    #[test]
    fn thin_layers_lie_apart_far_from_the_camera() {
        let camera = Camera::front(Vec3::new(0.0, 1.0, 6.0), 30_f32.to_radians(), 200, 100);
        let turned = from_far_to_near(camera.view_proj);
        let depth = |z: f32| turned.project_point3(Vec3::new(0.7, 1.2, z)).z;
        // The layers of the television, in metres.
        for i in -500_i16..500 {
            let z = f32::from(i) * 0.000_07;
            assert!(depth(z + 0.000_07) > depth(z), "nearer is more, at {z}");
        }
        assert!(depth(5.9) < 1.0 && depth(-15.0) > 0.0, "depth 0..1");
    }
}
