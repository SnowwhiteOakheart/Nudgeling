//! A small picture for the album: the figure and what it holds, before a plain
//! wall instead of the desktop.

use glam::Vec3;
use nudgeling_figure::rig::Rig;
use nudgeling_protocol::base64;
use nudgeling_render::Camera;
use nudgeling_render::gpu::Card;
use nudgeling_render::offscreen::{Offscreen, Picture, ShotError};
use wgpu::Texture;

pub const WIDTH: u32 = 360;
pub const HEIGHT: u32 = 480;
const FOV: f32 = 24.0 * std::f32::consts::PI / 180.0;
/// Air around the figure, also for what it holds.
const AIR: f32 = 1.18;
const WALL: [u8; 3] = [236, 222, 203];

/// All of the figure, however it stands.
#[must_use]
pub fn camera(rig: &dyn Rig) -> Camera {
    let body = rig.visible_aabb();
    let size = body.max - body.min;
    #[allow(clippy::cast_precision_loss)]
    let aspect = WIDTH as f32 / HEIGHT as f32;
    let span = (size.y.max(size.x / aspect) * AIR).max(0.1);
    let middle: Vec3 = (body.min + body.max) * 0.5;
    let away = span * 0.5 / (FOV * 0.5).tan();
    Camera::front(middle.with_z(body.max.z + away), FOV, WIDTH, HEIGHT)
}

/// Side of the picture of its face, for the settings.
pub const FACE: u32 = 192;
/// So much of the height of the figure is on it.
const FACE_SHARE: f32 = 0.24;

/// Its face from the front.
#[must_use]
pub fn face_camera(rig: &dyn Rig) -> Camera {
    let eyes = rig.eye_position();
    let span = (rig.height() * FACE_SHARE).max(0.02);
    let away = span * 0.5 / (FOV * 0.5).tan();
    Camera::front(eyes.with_z(eyes.z + away), FOV, FACE, FACE)
}

/// Still on the card. Reading it waits for that, so it is nothing for the
/// thread that draws.
#[derive(Debug)]
pub struct Photo {
    pub card: Card,
    pub texture: Texture,
}

impl Photo {
    /// # Errors
    /// The card does not give it back.
    pub fn picture(&self) -> Result<Picture, ShotError> {
        Ok(Offscreen::read(&self.card, &self.texture)?.over(WALL))
    }

    /// As it goes to the daemon: a PNG in base64.
    ///
    /// # Errors
    /// The card does not give it back.
    pub fn encoded(&self) -> Result<String, ShotError> {
        Ok(base64::encode(&self.picture()?.png()?))
    }
}
