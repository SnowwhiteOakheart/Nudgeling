//! The picture before the last step: linear blending, several samples per pixel.

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindingResource, Device,
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
};

/// sRGB: blending and resolving happen linearly, and 8 bits suffice.
pub(crate) const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;
pub(crate) const DEPTH: TextureFormat = TextureFormat::Depth32Float;

#[derive(Debug)]
pub(crate) struct Targets {
    pub size: (u32, u32),
    /// `None` with one sample per pixel: then it is drawn right into `resolved`.
    pub samples: Option<TextureView>,
    pub depth: TextureView,
    pub resolved: TextureView,
    /// Reads `resolved` for the last step.
    pub group: BindGroup,
}

impl Targets {
    pub fn new(
        device: &Device,
        layout: &BindGroupLayout,
        size: (u32, u32),
        sample_count: u32,
    ) -> Self {
        let texture = |label, format, count, usage| {
            device
                .create_texture(&TextureDescriptor {
                    label: Some(label),
                    size: Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: count,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let none = TextureUsages::empty();
        let resolved = texture("picture", COLOR, 1, TextureUsages::TEXTURE_BINDING);
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("picture"),
            layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&resolved),
            }],
        });
        Self {
            size,
            samples: (sample_count > 1).then(|| texture("samples", COLOR, sample_count, none)),
            depth: texture("depth", DEPTH, sample_count, none),
            resolved,
            group,
        }
    }
}
