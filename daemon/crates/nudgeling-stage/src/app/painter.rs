//! Draws figure and UI into a picture (window or not).

use crate::Stage;
use egui::{ClippedPrimitive, TexturesDelta};
use egui_wgpu::{RendererOptions, ScreenDescriptor};
use nudgeling_figure::rig::Prop;
use nudgeling_render::gpu::Card;
use nudgeling_render::{Camera, Lights, Renderer};
use wgpu::{
    Color, CommandEncoderDescriptor, LoadOp, Operations, RenderPassColorAttachment,
    RenderPassDescriptor, StoreOp, TextureFormat, TextureView,
};

/// The view spans the height of the monitor with 30 degrees.
const HALF_FOV: f32 = 15.0 * std::f32::consts::PI / 180.0;

#[allow(missing_debug_implementations)]
pub struct Painter {
    renderer: Renderer,
    ui: egui_wgpu::Renderer,
    /// Address and size of the model on the card.
    uploaded: Option<(usize, usize, usize)>,
}

/// What egui wants to be drawn.
#[derive(Debug, Default)]
pub struct UiPicture {
    pub shapes: Vec<ClippedPrimitive>,
    pub textures: TexturesDelta,
    pub pixels_per_point: f32,
}

impl Painter {
    pub fn new(card: &Card, format: TextureFormat, is_lean: bool) -> Self {
        let samples = if is_lean { 1 } else { 4 };
        Self {
            renderer: Renderer::new(&card.device, &card.queue, format, samples),
            ui: egui_wgpu::Renderer::new(&card.device, format, RendererOptions::default()),
            uploaded: None,
        }
    }

    pub fn paint(
        &mut self,
        card: &Card,
        target: &TextureView,
        size: (u32, u32),
        stage: &Stage,
        ui: &UiPicture,
    ) {
        let rig = stage.rig();
        let model = rig.model();
        let key = (
            std::ptr::from_ref(model).addr(),
            model.nodes.len(),
            model.primitives.len(),
        );
        if self.uploaded != Some(key) {
            self.renderer.upload(model);
            self.uploaded = Some(key);
        }
        self.renderer.resize(size.0, size.1);
        self.renderer.set_opacity(stage.opacity());
        self.renderer.cover_to(stage.covered_to());
        self.renderer.hide_behind(stage.hidden_by().map(|r| {
            let at = stage.window();
            [r.x - at.x, r.y - at.y, r.width, r.height]
        }));

        let mut encoder = card
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        let visible = stage.is_visible();
        let props: Vec<Prop> = if visible { stage.props() } else { Vec::new() };
        let seen = stage.camera();
        #[allow(clippy::cast_precision_loss)]
        let camera = Camera {
            view_proj: seen.view_proj(),
            position: seen.position,
            // Of the whole monitor: outlines keep their width.
            screen_height: size.1 as f32 * 2.0 * seen.near * HALF_FOV.tan() / seen.size.y,
        };
        let pose = visible.then(|| rig.pose());
        let lights = Lights::default();
        self.renderer
            .draw(&mut encoder, target, &camera, pose, &props, &lights);

        for (id, deltas) in &ui.textures.set {
            for delta in deltas {
                self.ui
                    .update_texture(&card.device, &card.queue, *id, delta);
            }
        }
        let screen = ScreenDescriptor {
            size_in_pixels: [size.0, size.1],
            pixels_per_point: ui.pixels_per_point,
        };
        let mut commands = Vec::new();
        if !ui.shapes.is_empty() {
            commands = self.ui.update_buffers(
                &card.device,
                &card.queue,
                &mut encoder,
                &ui.shapes,
                &screen,
            );
            let pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::<Color>::Load,
                        store: StoreOp::Store,
                    },
                })],
                ..RenderPassDescriptor::default()
            });
            self.ui
                .render(&mut pass.forget_lifetime(), &ui.shapes, &screen);
        }
        commands.push(encoder.finish());
        card.queue.submit(commands);
        for id in &ui.textures.free {
            self.ui.free_texture(id);
        }
    }
}
