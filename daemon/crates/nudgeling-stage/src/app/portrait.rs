//! The figure as in a mirror: all of it and beside that its face, without the
//! desktop, so that it can learn what it looks like.

use glam::Vec3;
use nudgeling_figure::rig::Rig;
use nudgeling_protocol::base64;
use nudgeling_render::Camera;
use nudgeling_render::gpu::Card;
use nudgeling_render::offscreen::{Offscreen, Picture, ShotError};
use wgpu::Texture;

/// Each of the two pictures.
pub const WIDTH: u32 = 512;
pub const HEIGHT: u32 = 768;
/// Flat, so that nothing looks larger than it is.
const FOV: f32 = 20.0 * std::f32::consts::PI / 180.0;
/// So much of the height of the figure is on the picture of its face.
const FACE_SHARE: f32 = 0.3;
/// Light and dark hair stand out from it.
const BACKGROUND: [u8; 3] = [150, 155, 165];

/// From where to look at all of the figure and at its face.
#[must_use]
pub fn cameras(rig: &dyn Rig) -> [Camera; 2] {
    let body = rig.visible_aabb();
    let middle = (body.min + body.max) * 0.5;
    let size = body.max - body.min;
    #[allow(clippy::cast_precision_loss)]
    let aspect = WIDTH as f32 / HEIGHT as f32;
    let all = size.y.max(size.x / aspect) * 1.06;
    let face = rig.height() * FACE_SHARE;
    let look = |at: Vec3, span: f32, front: f32| {
        let away = span * 0.5 / (FOV * 0.5).tan();
        Camera::front(at.with_z(front + away), FOV, WIDTH, HEIGHT)
    };
    [
        look(middle, all.max(0.1), body.max.z),
        look(rig.eye_position(), face.max(0.02), rig.eye_position().z),
    ]
}

/// Two pictures still on the card. Reading them waits for it, so that is
/// nothing for the thread that draws.
#[derive(Debug)]
pub struct Portrait {
    pub card: Card,
    pub textures: [Texture; 2],
}

impl Portrait {
    /// Both pictures side by side.
    ///
    /// # Errors
    /// The card does not give them back.
    pub fn picture(&self) -> Result<Picture, ShotError> {
        let [body, face] = &self.textures;
        let body = Offscreen::read(&self.card, body)?;
        let face = Offscreen::read(&self.card, face)?;
        Ok(body.beside(&face).over(BACKGROUND))
    }

    /// As it goes to the daemon: a PNG in base64.
    ///
    /// # Errors
    /// The card does not give it back.
    pub fn encoded(&self) -> Result<String, ShotError> {
        Ok(base64::encode(&self.picture()?.png()?))
    }
}
