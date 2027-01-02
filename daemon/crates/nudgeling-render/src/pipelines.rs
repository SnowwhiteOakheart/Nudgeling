//! All pipelines; they are created once and do not depend on the figure.

use nudgeling_figure::model::{Alpha, Map};
use wgpu::{
    BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, BlendState,
    BufferBindingType, ColorTargetState, ColorWrites, CompareFunction, DepthStencilState, Device,
    Face, FragmentState, MultisampleState, PipelineCompilationOptions, PipelineLayoutDescriptor,
    PrimitiveState, RenderPipeline, RenderPipelineDescriptor, SamplerBindingType, ShaderModule,
    ShaderModuleDescriptor, ShaderSource, ShaderStages, TextureFormat, TextureSampleType,
    TextureViewDimension, VertexBufferLayout, VertexState, VertexStepMode, vertex_attr_array,
};

use crate::targets::{COLOR, DEPTH};

/// Number of textures of a material, each with its sampler: first those that
/// lie on the surface, in the order of [`Map`], then the matcap.
#[allow(clippy::cast_possible_truncation)]
pub(crate) const PICTURES: u32 = Map::COUNT as u32 + 1;

/// Which figure pipeline a surface needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Variant {
    pub outline: bool,
    pub alpha: Alpha,
    pub double_sided: bool,
    pub depth_write: bool,
}

impl Variant {
    /// Position in [`Pipelines::figure`]; what makes no difference is left out.
    pub fn index(self) -> usize {
        let kind = match (self.alpha, self.depth_write) {
            (Alpha::Opaque, _) => 0,
            (Alpha::Mask, _) => 1,
            (Alpha::Blend, true) => 2,
            (Alpha::Blend, false) => 3,
        };
        // An outline always shows its inner side only.
        kind + 4 * if self.outline {
            2
        } else {
            usize::from(self.double_sided)
        }
    }

    fn all() -> impl Iterator<Item = Self> {
        (0..12).map(|i| Self {
            outline: i >= 8,
            alpha: [Alpha::Opaque, Alpha::Mask, Alpha::Blend, Alpha::Blend][i % 4],
            double_sided: (4..8).contains(&i),
            depth_write: i % 4 != 3,
        })
    }
}

#[derive(Debug)]
pub(crate) struct Pipelines {
    pub frame: BindGroupLayout,
    pub material: BindGroupLayout,
    pub joints: BindGroupLayout,
    pub finish_group: BindGroupLayout,
    figure: Vec<RenderPipeline>,
    /// The opaque ones below a blanket, in the same order.
    covered: Vec<RenderPipeline>,
    pub prop: RenderPipeline,
    pub prop_blend: RenderPipeline,
    /// Only depth: what the figure reaches over.
    pub edge: RenderPipeline,
    pub finish: RenderPipeline,
}

impl Pipelines {
    pub fn new(device: &Device, target: TextureFormat, samples: u32) -> Self {
        let buffer = |binding, visibility, ty| BindGroupLayoutEntry {
            binding,
            visibility,
            ty: BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = |label, entries: &[BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let both = ShaderStages::VERTEX_FRAGMENT;
        let frame = layout("frame", &[buffer(0, both, BufferBindingType::Uniform)]);
        let joints = layout(
            "joints",
            &[buffer(
                0,
                ShaderStages::VERTEX,
                BufferBindingType::Storage { read_only: true },
            )],
        );
        let mut entries = vec![buffer(0, both, BufferBindingType::Uniform)];
        for i in 0..PICTURES {
            let visibility = if i == Map::Outline as u32 {
                ShaderStages::VERTEX
            } else {
                ShaderStages::FRAGMENT
            };
            entries.push(BindGroupLayoutEntry {
                binding: 1 + i,
                visibility,
                ty: picture(true),
                count: None,
            });
            entries.push(BindGroupLayoutEntry {
                binding: 1 + PICTURES + i,
                visibility,
                ty: BindingType::Sampler(SamplerBindingType::Filtering),
                count: None,
            });
        }
        let material = layout("material", &entries);
        let finish_group = layout(
            "finish",
            &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: picture(false),
                count: None,
            }],
        );

        let make = Make { device, samples };
        let shader = make.shader(
            "figure",
            concat!(
                include_str!("shaders/common.wgsl"),
                include_str!("shaders/figure.wgsl")
            ),
        );
        let groups = [Some(&frame), Some(&material), Some(&joints)];
        let figure = Variant::all()
            .map(|v| make.figure(&shader, &groups, v, false))
            .collect();
        let covered = Variant::all()
            .filter(|v| v.alpha == Alpha::Opaque)
            .map(|v| make.figure(&shader, &groups, v, true))
            .collect();
        let shader = make.shader(
            "prop",
            concat!(
                include_str!("shaders/common.wgsl"),
                include_str!("shaders/prop.wgsl")
            ),
        );
        Self {
            prop: make.prop(&shader, &frame, false),
            prop_blend: make.prop(&shader, &frame, true),
            edge: make.edge(),
            finish: finish(device, &finish_group, target),
            figure,
            covered,
            frame,
            material,
            joints,
            finish_group,
        }
    }

    /// `is_covered`: a blanket lies on the figure.
    pub fn figure(&self, variant: usize, is_covered: bool) -> &RenderPipeline {
        // Every fourth is opaque, see [`Variant::index`]; the others look
        // below the blanket in any case.
        if is_covered && variant.is_multiple_of(4) {
            &self.covered[variant / 4]
        } else {
            &self.figure[variant]
        }
    }
}

fn picture(filterable: bool) -> BindingType {
    BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    }
}

struct Make<'a> {
    device: &'a Device,
    samples: u32,
}

impl Make<'_> {
    fn shader(&self, label: &str, source: &str) -> ShaderModule {
        self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some(label),
            source: ShaderSource::Wgsl(source.into()),
        })
    }

    fn figure(
        &self,
        shader: &ShaderModule,
        groups: &[Option<&BindGroupLayout>],
        v: Variant,
        is_covered: bool,
    ) -> RenderPipeline {
        let vertex = if v.outline {
            "vs_outline"
        } else {
            "vs_surface"
        };
        let fragment = match (v.outline, v.alpha) {
            (false, Alpha::Opaque) if is_covered => "fs_opaque_covered",
            (true, Alpha::Opaque) if is_covered => "fs_outline_opaque_covered",
            (false, Alpha::Opaque) => "fs_opaque",
            (false, Alpha::Mask) => "fs_mask",
            (false, Alpha::Blend) => "fs_blend",
            (true, Alpha::Opaque) => "fs_outline_opaque",
            (true, Alpha::Mask) => "fs_outline_mask",
            (true, Alpha::Blend) => "fs_outline_blend",
        };
        let moved = vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let fixed =
            vertex_attr_array![2 => Float32x2, 3 => Unorm8x4, 4 => Uint16x4, 5 => Unorm16x4];
        let buffers = [
            Some(VertexBufferLayout {
                array_stride: 24,
                step_mode: VertexStepMode::Vertex,
                attributes: &moved,
            }),
            Some(VertexBufferLayout {
                array_stride: 28,
                step_mode: VertexStepMode::Vertex,
                attributes: &fixed,
            }),
        ];
        let cull = match (v.outline, v.double_sided) {
            (true, _) => Some(Face::Front),
            (false, true) => None,
            (false, false) => Some(Face::Back),
        };
        let blend = v.alpha == Alpha::Blend;
        self.pipeline(
            shader,
            groups,
            (vertex, fragment),
            &buffers,
            cull,
            blend,
            !blend || v.depth_write,
        )
    }

    fn prop(&self, shader: &ShaderModule, frame: &BindGroupLayout, blend: bool) -> RenderPipeline {
        let shape = vertex_attr_array![0 => Float32x3, 1 => Float32x3, 7 => Float32x4];
        let each = vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];
        let buffers = [
            Some(VertexBufferLayout {
                array_stride: 40,
                step_mode: VertexStepMode::Vertex,
                attributes: &shape,
            }),
            Some(VertexBufferLayout {
                array_stride: 80,
                step_mode: VertexStepMode::Instance,
                attributes: &each,
            }),
        ];
        self.pipeline(
            shader,
            &[Some(frame)],
            ("vs_prop", "fs_prop"),
            &buffers,
            Some(Face::Back),
            blend,
            !blend,
        )
    }

    fn edge(&self) -> RenderPipeline {
        let shader = self.shader("edge", include_str!("shaders/edge.wgsl"));
        let layout = self
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("edge"),
                bind_group_layouts: &[],
                immediate_size: 0,
            });
        self.device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("edge"),
                layout: Some(&layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vs_edge"),
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: PrimitiveState::default(),
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::Always),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: MultisampleState {
                    count: self.samples,
                    ..MultisampleState::default()
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some("fs_edge"),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(ColorTargetState {
                        format: COLOR,
                        blend: None,
                        write_mask: ColorWrites::empty(),
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn pipeline(
        &self,
        shader: &ShaderModule,
        groups: &[Option<&BindGroupLayout>],
        (vertex, fragment): (&str, &str),
        buffers: &[Option<VertexBufferLayout<'_>>],
        cull_mode: Option<Face>,
        blend: bool,
        depth_write: bool,
    ) -> RenderPipeline {
        let layout = self
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(fragment),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
        self.device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&layout),
                vertex: VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers,
                },
                primitive: PrimitiveState {
                    cull_mode,
                    ..PrimitiveState::default()
                },
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: MultisampleState {
                    count: self.samples,
                    ..MultisampleState::default()
                },
                fragment: Some(FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(ColorTargetState {
                        format: COLOR,
                        blend: blend.then_some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    }
}

fn finish(device: &Device, group: &BindGroupLayout, target: TextureFormat) -> RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/finish.wgsl"));
    let constants = [("srgb_target", f64::from(u8::from(target.is_srgb())))];
    let options = PipelineCompilationOptions {
        constants: &constants,
        ..PipelineCompilationOptions::default()
    };
    // Nothing is behind the picture; the constant is how much of it shows.
    let share = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::Zero,
        operation: wgpu::BlendOperation::Add,
    };
    let target = ColorTargetState {
        format: target,
        blend: Some(wgpu::BlendState {
            color: share,
            alpha: share,
        }),
        write_mask: ColorWrites::ALL,
    };
    full_picture(
        device,
        "finish",
        &shader,
        "fs_finish",
        group,
        target,
        options,
    )
}

/// A pipeline that calculates every pixel of the target from a texture.
pub(crate) fn full_picture(
    device: &Device,
    label: &str,
    shader: &ShaderModule,
    fragment: &str,
    group: &BindGroupLayout,
    target: ColorTargetState,
    compilation_options: PipelineCompilationOptions<'_>,
) -> RenderPipeline {
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(group)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: VertexState {
            module: shader,
            entry_point: Some("vs_all"),
            compilation_options: PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: PrimitiveState::default(),
        depth_stencil: None,
        multisample: MultisampleState::default(),
        fragment: Some(FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options,
            targets: &[Some(target)],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_finds_its_pipeline() {
        for (i, v) in Variant::all().enumerate() {
            assert_eq!(v.index(), i);
        }
    }
}
