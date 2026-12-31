//! What is behind the figure where no desktop shines through: on a phone, and
//! in the Holo-Pod, whose reflector turns the picture over.

use bytemuck::{Pod, Zeroable};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBindingType,
    BufferDescriptor, BufferUsages, Color, ColorTargetState, ColorWrites, CommandEncoder, LoadOp,
    Operations, PipelineCompilationOptions, RenderPassColorAttachment, RenderPassDescriptor,
    RenderPipeline, ShaderStages, StoreOp, Texture, TextureFormat, TextureSampleType,
    TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
};

use crate::gpu::Card;

/// How the picture is shown. Colors as they are stored (sRGB), `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub top: [f32; 3],
    pub bottom: [f32; 3],
    /// Left and right change places.
    pub flips_x: bool,
    /// Top and bottom change places.
    pub flips_y: bool,
}

/// `Look` in `backdrop.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Uniform {
    top: [f32; 4],
    bottom: [f32; 4],
    flip: [f32; 2],
    size: [f32; 2],
}

/// Holds the picture that [`crate::Renderer`] draws, and lays it on a background.
#[derive(Debug)]
pub struct Backdrop {
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
    look: Buffer,
    format: TextureFormat,
    picture: Option<(TextureView, BindGroup, (u32, u32))>,
}

impl Backdrop {
    #[must_use]
    pub fn new(card: &Card, format: TextureFormat) -> Self {
        let device = &card.device;
        let entry = |binding, ty| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("backdrop"),
            entries: &[
                entry(
                    0,
                    BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/backdrop.wgsl"));
        let target = ColorTargetState {
            format,
            blend: None,
            write_mask: ColorWrites::ALL,
        };
        let pipeline = crate::pipelines::full_picture(
            device,
            "backdrop",
            &shader,
            "fs_backdrop",
            &layout,
            target,
            PipelineCompilationOptions::default(),
        );
        let look = device.create_buffer(&BufferDescriptor {
            label: Some("backdrop"),
            size: size_of::<Uniform>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            look,
            format,
            picture: None,
        }
    }

    /// What the figure is to be drawn into, for a screen of this size.
    pub fn picture(&mut self, card: &Card, size: (u32, u32)) -> TextureView {
        if let Some((view, _, _)) = self.picture.as_ref().filter(|(.., of)| *of == size) {
            return view.clone();
        }
        let view = texture(card, size, self.format).create_view(&TextureViewDescriptor::default());
        let group = card.device.create_bind_group(&BindGroupDescriptor {
            label: Some("backdrop"),
            layout: &self.layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: self.look.as_entire_binding(),
                },
            ],
        });
        self.picture = Some((view.clone(), group, size));
        view
    }

    /// Fills the whole target, which has the size given to [`Self::picture`].
    pub fn draw(
        &self,
        card: &Card,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        look: &Look,
    ) {
        let Some((_, group, size)) = &self.picture else {
            return;
        };
        let opaque = |[r, g, b]: [f32; 3]| [r, g, b, 1.0];
        let flag = |on| f32::from(u8::from(on));
        #[allow(clippy::cast_precision_loss)]
        let uniform = Uniform {
            top: opaque(look.top),
            bottom: opaque(look.bottom),
            flip: [flag(look.flips_x), flag(look.flips_y)],
            size: [size.0 as f32, size.1 as f32],
        };
        card.queue
            .write_buffer(&self.look, 0, bytemuck::bytes_of(&uniform));
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("backdrop"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn texture(card: &Card, (width, height): (u32, u32), format: TextureFormat) -> Texture {
    card.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("picture"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offscreen::{self, Offscreen};

    /// Without a graphics card (some build machines) there is nothing to test.
    #[test]
    fn turns_the_picture_over_and_fills_what_is_empty() {
        let Ok(card) = Card::headless(wgpu::PowerPreference::LowPower) else {
            return;
        };
        let (format, size) = (TextureFormat::Rgba8Unorm, (4, 4));
        let mut backdrop = Backdrop::new(&card, format);
        let picture = backdrop.picture(&card, size);
        let screen = offscreen::target(&card, size.0, size.1, format);
        let view = screen.create_view(&TextureViewDescriptor::default());
        let shoot = |flips_y| {
            let look = Look {
                top: [1.0, 0.0, 0.0],
                bottom: [0.0, 0.0, 1.0],
                flips_x: false,
                flips_y,
            };
            let mut encoder = card.device.create_command_encoder(&Default::default());
            // An empty picture.
            drop(encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &picture,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                ..RenderPassDescriptor::default()
            }));
            backdrop.draw(&card, &mut encoder, &view, &look);
            card.queue.submit([encoder.finish()]);
            Offscreen::read(&card, &screen).expect("a picture")
        };
        let upright = shoot(false);
        let [red, _, blue, alpha] = upright.pixel(1, 0);
        assert!(red > 200 && blue < 50 && alpha == 255, "{red} {blue}");
        assert_eq!(shoot(true).pixel(1, 3), upright.pixel(1, 0));
    }
}
