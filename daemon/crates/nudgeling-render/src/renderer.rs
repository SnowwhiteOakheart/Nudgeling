//! Puts a frame together.

use nudgeling_figure::Model;
use nudgeling_figure::rig::{Pose, Prop};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BufferUsages, Color, CommandEncoder, Device,
    LoadOp, Operations, Queue, RenderPassColorAttachment, RenderPassDepthStencilAttachment,
    RenderPassDescriptor, StoreOp, TextureFormat, TextureView,
};

use crate::buffer::Cached;
use crate::figure::Figure;
use crate::pipelines::Pipelines;
use crate::props::Props;
use crate::scene::{Camera, Cover, Frame, Lights, Over, depth_at};
use crate::targets::Targets;

/// Draws one figure and its props. Does not own the window.
#[derive(Debug)]
pub struct Renderer {
    device: Device,
    queue: Queue,
    samples: u32,
    pipelines: Pipelines,
    targets: Option<Targets>,
    frame: Cached,
    frame_group: BindGroup,
    figure: Option<Figure>,
    props: Props,
    hidden_by: Option<[i32; 4]>,
    reaches_over: Option<Over>,
    opacity: f64,
    covered_to: Option<Cover>,
}

impl Renderer {
    /// `target_format` is that of the view given to [`Self::draw`]; use a
    /// format without sRGB (`*Unorm`) if egui draws onto it afterwards.
    /// `sample_count` (1 or 4) is only used inside, the target has one sample.
    #[must_use]
    pub fn new(
        device: &Device,
        queue: &Queue,
        target_format: TextureFormat,
        sample_count: u32,
    ) -> Self {
        let samples = if sample_count > 1 { 4 } else { 1 };
        let pipelines = Pipelines::new(device, target_format, samples);
        let frame = Cached::new(device, "frame", BufferUsages::UNIFORM, size_of::<Frame>());
        let frame_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("frame"),
            layout: &pipelines.frame,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: frame.buffer.as_entire_binding(),
            }],
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            samples,
            pipelines,
            targets: None,
            frame,
            frame_group,
            figure: None,
            props: Props::new(device),
            hidden_by: None,
            reaches_over: None,
            opacity: 1.0,
            covered_to: None,
        }
    }

    /// Puts a figure in the place of the former one.
    pub fn upload(&mut self, model: &Model) {
        // First gives the memory of the old one back.
        self.figure = None;
        self.figure = Figure::new(&self.device, &self.queue, &self.pipelines, model);
    }

    /// Leaves out this part of the picture (`x, y, width, height` in pixels), as
    /// if something stood in front of the figure there. `over`: what of the
    /// figure is before that can be seen at its upper edge.
    pub fn hide_behind(&mut self, rect: Option<[i32; 4]>, over: Option<Over>) {
        self.hidden_by = rect;
        self.reaches_over = over.filter(|_| rect.is_some());
    }

    /// Leaves out the figure (not the props) where a blanket lies on it.
    pub fn cover_to(&mut self, cover: Option<Cover>) {
        self.covered_to = cover;
    }

    /// How much of the whole picture shows, `0.0..=1.0`.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = f64::from(opacity.clamp(0.0, 1.0));
    }

    /// Size of the target in pixels. Has to be called before the first [`Self::draw`].
    pub fn resize(&mut self, width: u32, height: u32) {
        let limit = self.device.limits().max_texture_dimension_2d;
        let size = (width.clamp(1, limit), height.clamp(1, limit));
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            self.targets = None;
            self.targets = Some(Targets::new(
                &self.device,
                &self.pipelines.finish_group,
                size,
                self.samples,
            ));
        }
    }

    /// Fills the whole target, transparent where there is nothing.
    ///
    /// Without a `pose` (or with one of another model) only the props are
    /// drawn. A pose without morph weights uses those of the file. Submit the
    /// encoder before drawing again: the buffers hold one frame only.
    pub fn draw(
        &mut self,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        camera: &Camera,
        pose: Option<&Pose>,
        props: &[Prop],
        lights: &Lights,
    ) {
        let Some(targets) = &self.targets else {
            tracing::warn!("the renderer has no size yet");
            return;
        };
        let scale = pose.map_or(1.0, |p| p.root.matrix3.determinant().abs().cbrt());
        let frame = Frame::new(
            camera,
            lights,
            targets.size,
            self.samples,
            scale,
            self.covered_to,
        );
        self.frame
            .write(&self.device, &self.queue, bytemuck::bytes_of(&frame));
        self.props
            .set(&self.device, &self.queue, props, camera.position);
        let figure = match (&mut self.figure, pose) {
            (Some(figure), Some(pose)) => figure
                .set(&self.device, &self.queue, pose)
                .then_some(&*figure),
            _ => None,
        };

        let anything = figure.is_some() || !self.props.is_empty();
        if anything {
            let mut pass = begin(encoder, targets);
            if let (Some(hole), Some(over)) = (self.hidden_by, self.reaches_over)
                && let Some([x, y, w, h]) = inside(hole, targets.size)
            {
                let depth = depth_at(camera, over.z);
                #[allow(clippy::cast_precision_loss)]
                let size = (targets.size.0 as f32, targets.size.1 as f32);
                pass.set_viewport(0.0, 0.0, size.0, size.1, depth, depth);
                pass.set_scissor_rect(x, y, w, h);
                pass.set_pipeline(&self.pipelines.edge);
                pass.draw(0..3, 0..1);
                pass.set_viewport(0.0, 0.0, size.0, size.1, 0.0, 1.0);
                pass.set_scissor_rect(0, 0, targets.size.0, targets.size.1);
            }
            pass.set_bind_group(0, &self.frame_group, &[]);
            if let Some(figure) = figure {
                figure.draw_solid(&mut pass, &self.pipelines, self.covered_to.is_some());
            }
            self.props.draw(&mut pass, &self.pipelines.prop, false);
            if let Some(figure) = figure {
                figure.draw_blended(&mut pass, &self.pipelines, self.covered_to.is_some());
            }
            self.props.draw(&mut pass, &self.pipelines.prop_blend, true);
        }

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("finish"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..RenderPassDescriptor::default()
        });
        if anything {
            pass.set_pipeline(&self.pipelines.finish);
            let share = self.opacity;
            pass.set_blend_constant(Color {
                r: share,
                g: share,
                b: share,
                a: share,
            });
            pass.set_bind_group(0, &targets.group, &[]);
            for [x, y, w, h] in around(self.hidden_by, targets.size)
                .into_iter()
                .chain(fingers(self.hidden_by, self.reaches_over, targets.size))
            {
                pass.set_scissor_rect(x, y, w, h);
                pass.draw(0..3, 0..1);
            }
        }
    }
}

/// The parts of `hole` where fingers before it are seen.
fn fingers(
    hole: Option<[i32; 4]>,
    over: Option<Over>,
    size: (u32, u32),
) -> impl Iterator<Item = [u32; 4]> {
    let hands = over.map_or([None; 2], |over| over.hands);
    hands.into_iter().flatten().filter_map(move |hand| {
        let [x, y, w, h] = hole?;
        let (left, top) = (hand[0].max(x), hand[1].max(y));
        let right = hand[0].saturating_add(hand[2]).min(x.saturating_add(w));
        let bottom = hand[1].saturating_add(hand[3]).min(y.saturating_add(h));
        inside([left, top, right - left, bottom - top], size)
    })
}

/// The part of `hole` within a picture.
fn inside([x, y, w, h]: [i32; 4], (width, height): (u32, u32)) -> Option<[u32; 4]> {
    let within = |at: i32, most: u32| at.max(0).unsigned_abs().min(most);
    let (left, right) = (within(x, width), within(x.saturating_add(w), width));
    let (top, bottom) = (within(y, height), within(y.saturating_add(h), height));
    (left < right && top < bottom).then(|| [left, top, right - left, bottom - top])
}

/// The parts of a picture (`x, y, width, height`) outside of `hole`.
fn around(hole: Option<[i32; 4]>, (width, height): (u32, u32)) -> Vec<[u32; 4]> {
    let Some([x, y, w, h]) = hole else {
        return vec![[0, 0, width, height]];
    };
    let within = |at: i32, most: u32| at.max(0).unsigned_abs().min(most);
    let (left, right) = (within(x, width), within(x.saturating_add(w), width));
    let (top, bottom) = (within(y, height), within(y.saturating_add(h), height));
    let mut parts = vec![
        [0, 0, width, top],
        [0, bottom, width, height - bottom],
        [0, top, left, bottom.saturating_sub(top)],
        [right, top, width - right, bottom.saturating_sub(top)],
    ];
    parts.retain(|[_, _, w, h]| *w > 0 && *h > 0);
    parts
}

fn begin<'e>(encoder: &'e mut CommandEncoder, targets: &Targets) -> wgpu::RenderPass<'e> {
    let (view, resolve_target, store) = match &targets.samples {
        Some(samples) => (samples, Some(&targets.resolved), StoreOp::Discard),
        None => (&targets.resolved, None, StoreOp::Store),
    };
    encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("figure"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
            ops: Operations {
                load: LoadOp::Clear(Color::TRANSPARENT),
                store,
            },
        })],
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: &targets.depth,
            depth_ops: Some(Operations {
                // The farthest, see `scene::from_far_to_near`.
                load: LoadOp::Clear(0.0),
                store: StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..RenderPassDescriptor::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_behind_a_window_is_left_out() {
        let size = (100, 80);
        assert_eq!(around(None, size), [[0, 0, 100, 80]]);
        let parts = around(Some([20, 30, 40, 500]), size);
        assert_eq!(parts, [[0, 0, 100, 30], [0, 30, 20, 50], [60, 30, 40, 50]]);
        // Beside the picture: nothing is hidden, nothing drawn twice.
        let drawn = |hole| -> u32 { around(Some(hole), size).iter().map(|p| p[2] * p[3]).sum() };
        assert_eq!(drawn([-50, 0, 40, 80]), 8000);
        assert_eq!(drawn([-50, -50, 500, 500]), 0);
    }

    #[test]
    fn fingers_over_an_edge_are_seen() {
        let size = (100, 80);
        let over = |hand| {
            Some(Over {
                z: 0.2,
                hands: [None, Some(hand)],
            })
        };
        let seen = |hole, over| fingers(hole, over, size).collect::<Vec<_>>();
        let hole = Some([20, 30, 40, 500]);
        assert!(seen(None, over([25, 25, 10, 10])).is_empty());
        assert!(seen(hole, None).is_empty());
        assert_eq!(seen(hole, over([25, 25, 10, 10])), [[25, 30, 10, 5]]);
        assert_eq!(seen(hole, over([10, 75, 20, 10])), [[20, 75, 10, 5]]);
        assert!(seen(hole, over([70, 30, 10, 10])).is_empty());
        assert_eq!(inside([-5, 30, 40, 500], size), Some([0, 30, 35, 50]));
        assert_eq!(inside([100, 30, 40, 500], size), None);
    }
}
