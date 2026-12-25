//! Pictures without a window, for tests and tools.

use std::io::Cursor;
use std::path::Path;

use nudgeling_figure::Model;
use nudgeling_figure::rig::{Pose, Prop};
use wgpu::{
    BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Extent3d, MapMode, PollType,
    PowerPreference, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureDescriptor,
    TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};

use crate::gpu::{Card, GpuError};
use crate::{Camera, Lights, Renderer};

#[derive(Debug, thiserror::Error)]
pub enum ShotError {
    #[error(transparent)]
    Gpu(#[from] GpuError),
    #[error("the picture cannot be read back: {0}")]
    Read(String),
    #[error("the picture cannot be saved: {0}")]
    Save(#[from] image::ImageError),
}

/// RGBA as the desktop would get it: sRGB, premultiplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Transparent outside of the picture.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        match self.rgba.get(at..at + 4) {
            Some(p) if x < self.width => [p[0], p[1], p[2], p[3]],
            _ => [0; 4],
        }
    }

    /// Lays the picture over a desktop of one color, as Windows does it.
    #[must_use]
    pub fn over(&self, background: [u8; 3]) -> Self {
        let mut out = self.clone();
        for p in out.rgba.as_chunks_mut::<4>().0 {
            let through = 255 - u32::from(p[3]);
            for (c, b) in p.iter_mut().zip(background) {
                #[allow(clippy::cast_possible_truncation)]
                let sum = (u32::from(*c) + (u32::from(b) * through + 127) / 255).min(255) as u8;
                *c = sum;
            }
            p[3] = 255;
        }
        out
    }

    /// This one and to the right of it `other`, which has to be as high.
    #[must_use]
    pub fn beside(&self, other: &Self) -> Self {
        let row = |p: &Self| (p.width as usize * 4).max(1);
        let rows = self.rgba.chunks_exact(row(self));
        let others = other.rgba.chunks_exact(row(other));
        Self {
            width: self.width + other.width,
            height: self.height.min(other.height),
            rgba: rows
                .zip(others)
                .flat_map(|(a, b)| [a, b].concat())
                .collect(),
        }
    }

    /// Saves a PNG (whose colors are not premultiplied).
    pub fn save(&self, path: &Path) -> Result<(), ShotError> {
        std::fs::write(path, self.png()?).map_err(image::ImageError::IoError)?;
        Ok(())
    }

    /// The bytes of a PNG (whose colors are not premultiplied).
    pub fn png(&self) -> Result<Vec<u8>, ShotError> {
        let mut pixels = self.rgba.clone();
        for p in pixels.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]).max(1);
            for c in &mut p[..3] {
                #[allow(clippy::cast_possible_truncation)]
                let straight = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                *c = straight;
            }
        }
        let mut png = Cursor::new(Vec::new());
        image::write_buffer_with_format(
            &mut png,
            &pixels,
            self.width,
            self.height,
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        )?;
        Ok(png.into_inner())
    }
}

/// A renderer that draws into memory.
#[derive(Debug)]
pub struct Offscreen {
    pub card: Card,
    pub renderer: Renderer,
    format: TextureFormat,
    texture: wgpu::Texture,
}

impl Offscreen {
    pub fn new(width: u32, height: u32) -> Result<Self, ShotError> {
        Self::with(width, height, TextureFormat::Rgba8Unorm, 4)
    }

    /// `format`: `Rgba8Unorm` or `Rgba8UnormSrgb`.
    pub fn with(
        width: u32,
        height: u32,
        format: TextureFormat,
        samples: u32,
    ) -> Result<Self, ShotError> {
        let card = Card::headless(PowerPreference::LowPower)?;
        let mut renderer = Renderer::new(&card.device, &card.queue, format, samples);
        renderer.resize(width, height);
        let texture = target(&card, width, height, format);
        Ok(Self {
            card,
            renderer,
            format,
            texture,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width, height);
        self.texture = target(&self.card, width, height, self.format);
    }

    /// Draws a frame without reading it back.
    pub fn draw(&mut self, camera: &Camera, pose: Option<&Pose>, props: &[Prop], lights: &Lights) {
        let mut encoder = self
            .card
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        let view = self.texture.create_view(&TextureViewDescriptor::default());
        self.renderer
            .draw(&mut encoder, &view, camera, pose, props, lights);
        self.card.queue.submit([encoder.finish()]);
    }

    /// Waits until everything is drawn.
    pub fn wait(&self) -> Result<(), ShotError> {
        self.card
            .device
            .poll(PollType::wait_indefinitely())
            .map(drop)
            .map_err(|e| ShotError::Read(e.to_string()))
    }

    /// Draws a frame and reads it back.
    pub fn shoot(
        &mut self,
        camera: &Camera,
        pose: Option<&Pose>,
        props: &[Prop],
        lights: &Lights,
    ) -> Result<Picture, ShotError> {
        self.draw(camera, pose, props, lights);
        Self::read(&self.card, &self.texture)
    }

    /// Fetches a picture (8 bits RGBA or BGRA, `COPY_SRC`) from the card.
    pub fn read(card: &Card, texture: &wgpu::Texture) -> Result<Picture, ShotError> {
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = card.device.create_buffer(&BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = card
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        card.queue.submit([encoder.finish()]);
        let (send, receive) = std::sync::mpsc::channel();
        buffer.map_async(MapMode::Read, .., move |result| {
            // Nobody listens any more if waiting failed.
            let _ = send.send(result);
        });
        card.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| ShotError::Read(e.to_string()))?;
        let read = |e: &dyn std::fmt::Display| ShotError::Read(e.to_string());
        receive
            .recv()
            .map_err(|e| read(&e))?
            .map_err(|e| read(&e))?;
        let mapped = buffer.get_mapped_range(..).map_err(|e| read(&e))?;
        let mut rgba: Vec<u8> = mapped
            .chunks_exact(row as usize)
            .flat_map(|r| &r[..width as usize * 4])
            .copied()
            .collect();
        if matches!(
            texture.format(),
            TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
        ) {
            for p in rgba.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
        }
        Ok(Picture {
            width,
            height,
            rgba,
        })
    }
}

/// Something to draw into and to [`Offscreen::read`].
#[must_use]
pub fn target(card: &Card, width: u32, height: u32, format: TextureFormat) -> wgpu::Texture {
    card.device.create_texture(&TextureDescriptor {
        label: Some("target"),
        size: Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// The figure as it lies in its file.
#[must_use]
pub fn rest_pose(model: &Model) -> Pose {
    crate::figure::rest_pose(model)
}

/// Draws the model at rest into a PNG with a transparent background.
pub fn render_png(
    model: &Model,
    camera: &Camera,
    width: u32,
    height: u32,
    path: &Path,
) -> Result<(), ShotError> {
    let mut shot = Offscreen::new(width, height)?;
    shot.renderer.upload(model);
    shot.shoot(camera, Some(&rest_pose(model)), &[], &Lights::default())?
        .save(path)
}
