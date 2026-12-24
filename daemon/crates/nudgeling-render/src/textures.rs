//! The figure's textures with their smaller copies (mipmaps).

use std::collections::HashMap;

use nudgeling_figure::model::Texture;
use wgpu::{
    AddressMode, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Device, Extent3d, FilterMode,
    MipmapFilterMode, Origin3d, PipelineCompilationOptions, Queue, RenderPipeline, Sampler,
    SamplerDescriptor, ShaderStages, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
    TextureView, TextureViewDescriptor, TextureViewDimension,
};

/// The figure is a few hundred pixels high; more only costs memory.
const LARGEST: u32 = 2048;

/// What a texture is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Use {
    Color,
    /// Color of a surface with holes, stored multiplied by alpha.
    Cutout,
    /// Numbers, not colors.
    Data,
}

/// Uploads each texture of a model once per use.
#[derive(Debug)]
pub(crate) struct Textures<'a> {
    device: &'a Device,
    queue: &'a Queue,
    sources: &'a [Texture],
    layout: BindGroupLayout,
    color: RenderPipeline,
    premultiply: RenderPipeline,
    data: RenderPipeline,
    done: HashMap<(usize, Use), TextureView>,
    white: TextureView,
    repeat: Sampler,
    clamp: Sampler,
}

impl<'a> Textures<'a> {
    pub fn new(device: &'a Device, queue: &'a Queue, sources: &'a [Texture]) -> Self {
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("mipmap"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/mip.wgsl"));
        let pipeline = |fragment, format: TextureFormat| {
            let options = PipelineCompilationOptions::default();
            crate::pipelines::full_picture(
                device,
                "mipmap",
                &shader,
                fragment,
                &layout,
                format.into(),
                options,
            )
        };
        let sampler = |mode| {
            device.create_sampler(&SamplerDescriptor {
                label: Some("figure"),
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..SamplerDescriptor::default()
            })
        };
        let white = create(device, (1, 1), 1, TextureFormat::Rgba8Unorm);
        write(queue, &white, &[255; 4], (1, 1));
        Self {
            color: pipeline("fs_plain", TextureFormat::Rgba8UnormSrgb),
            premultiply: pipeline("fs_premultiply", TextureFormat::Rgba8UnormSrgb),
            data: pipeline("fs_plain", TextureFormat::Rgba8Unorm),
            repeat: sampler(AddressMode::Repeat),
            clamp: sampler(AddressMode::ClampToEdge),
            white: white.create_view(&TextureViewDescriptor::default()),
            done: HashMap::new(),
            device,
            queue,
            sources,
            layout,
        }
    }

    /// White if there is none.
    pub fn get(&mut self, index: Option<usize>, usage: Use) -> (TextureView, Sampler) {
        let usable = index
            .and_then(|i| Some((i, self.sources.get(i)?)))
            .filter(|(_, t)| complete(t));
        let Some((index, source)) = usable else {
            return (self.white.clone(), self.repeat.clone());
        };
        let sampler = if source.repeat {
            &self.repeat
        } else {
            &self.clamp
        }
        .clone();
        if let Some(view) = self.done.get(&(index, usage)) {
            return (view.clone(), sampler);
        }
        let view = self.upload(source, usage);
        self.done.insert((index, usage), view.clone());
        (view, sampler)
    }

    fn upload(&self, source: &Texture, usage: Use) -> TextureView {
        let (format, pipeline) = match usage {
            Use::Color | Use::Cutout => (TextureFormat::Rgba8UnormSrgb, &self.color),
            Use::Data => (TextureFormat::Rgba8Unorm, &self.data),
        };
        let shrunk = shrink(source, self.device.limits().max_texture_dimension_2d);
        let (size, pixels) = shrunk
            .as_ref()
            .map_or(((source.width, source.height), &source.rgba), |(s, p)| {
                (*s, p)
            });
        let levels = size.0.max(size.1).ilog2() + 1;
        let full = create(self.device, size, levels, format);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if usage == Use::Cutout {
            let raw = create(self.device, size, 1, format);
            write(self.queue, &raw, pixels, size);
            self.convert(
                &mut encoder,
                &level_of(&raw, 0),
                &level_of(&full, 0),
                &self.premultiply,
            );
        } else {
            write(self.queue, &full, pixels, size);
        }
        for level in 1..levels {
            self.convert(
                &mut encoder,
                &level_of(&full, level - 1),
                &level_of(&full, level),
                pipeline,
            );
        }
        let skip = (0..levels)
            .find(|l| (size.0.max(size.1) >> l) <= LARGEST)
            .unwrap_or(0);
        let kept = if skip == 0 {
            full
        } else {
            let at = |level: u32| ((size.0 >> level).max(1), (size.1 >> level).max(1));
            let small = create(self.device, at(skip), levels - skip, format);
            for level in skip..levels {
                let part = |texture, mip_level| TexelCopyTextureInfo {
                    texture,
                    mip_level,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                };
                let (width, height) = at(level);
                encoder.copy_texture_to_texture(
                    part(&full, level),
                    part(&small, level - skip),
                    Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );
            }
            small
        };
        // One by one, so that the staging memory does not add up.
        self.queue.submit([encoder.finish()]);
        kept.create_view(&TextureViewDescriptor::default())
    }

    fn convert(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        from: &TextureView,
        to: &TextureView,
        pipeline: &RenderPipeline,
    ) {
        let group = self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("mipmap"),
            layout: &self.layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(from),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mipmap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: to,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..wgpu::RenderPassDescriptor::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn level_of(texture: &wgpu::Texture, level: u32) -> TextureView {
    texture.create_view(&TextureViewDescriptor {
        base_mip_level: level,
        mip_level_count: Some(1),
        ..TextureViewDescriptor::default()
    })
}

fn complete(t: &Texture) -> bool {
    t.width > 0
        && t.height > 0
        && t.rgba.len() as u64 == u64::from(t.width) * u64::from(t.height) * 4
}

/// Every n-th texel, for pictures larger than the graphics card can take.
fn shrink(t: &Texture, limit: u32) -> Option<((u32, u32), Vec<u8>)> {
    let step = t.width.max(t.height).div_ceil(limit.max(1));
    if step <= 1 {
        return None;
    }
    let size = ((t.width / step).max(1), (t.height / step).max(1));
    let row = t.width as usize * 4;
    let step = step as usize;
    let mut out = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
    for y in 0..size.1 as usize {
        for x in 0..size.0 as usize {
            let at = (y * step * row + x * step * 4).min(t.rgba.len() - 4);
            out.extend_from_slice(&t.rgba[at..at + 4]);
        }
    }
    Some((size, out))
}

fn create(device: &Device, size: (u32, u32), levels: u32, format: TextureFormat) -> wgpu::Texture {
    device.create_texture(&TextureDescriptor {
        label: Some("figure"),
        size: Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING
            | TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::COPY_DST
            | TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn write(queue: &Queue, texture: &wgpu::Texture, pixels: &[u8], size: (u32, u32)) {
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.0 * 4),
            rows_per_image: Some(size.1),
        },
        Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_large_pictures_shrink() {
        let t = Texture {
            width: 5,
            height: 2,
            rgba: (0..40).collect(),
            repeat: false,
        };
        assert!(shrink(&t, 5).is_none());
        let (size, pixels) = shrink(&t, 3).expect("too large");
        assert_eq!(size, (2, 1));
        assert_eq!(pixels, [0, 1, 2, 3, 8, 9, 10, 11]);
        assert!(complete(&t));
        assert!(!complete(&Texture { width: 6, ..t }));
    }
}
