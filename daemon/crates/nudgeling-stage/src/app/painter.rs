//! Draws figure and UI into a picture (window or not).

use super::photo::{self, Photo};
use super::portrait::{self, Portrait};
use crate::Stage;
use egui::{ClippedPrimitive, TexturesDelta};
use egui_wgpu::{RendererOptions, ScreenDescriptor};
use nudgeling_figure::Model;
use nudgeling_figure::rig::Prop;
use nudgeling_render::gpu::Card;
use nudgeling_render::offscreen;
use nudgeling_render::{Camera, Lights, Renderer};
use wgpu::{
    Color, CommandEncoderDescriptor, LoadOp, Operations, RenderPassColorAttachment,
    RenderPassDescriptor, StoreOp, TextureFormat, TextureView, TextureViewDescriptor,
};

/// The view spans the height of the monitor with 30 degrees.
const HALF_FOV: f32 = 15.0 * std::f32::consts::PI / 180.0;

#[allow(missing_debug_implementations)]
pub struct Painter {
    renderer: Renderer,
    ui: egui_wgpu::Renderer,
    format: TextureFormat,
    /// Name, address and sizes of the model on the card.
    uploaded: Option<(String, [usize; 5])>,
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
            format,
            uploaded: None,
        }
    }

    fn upload(&mut self, model: &Model) {
        // The next figure may lie at the address of the last one.
        let key = [
            std::ptr::from_ref(model).addr(),
            model.nodes.len(),
            model.primitives.len(),
            model.materials.len(),
            model.textures.iter().map(|t| t.rgba.len()).sum(),
        ];
        let is_there = |(name, sizes): &(String, _)| *name == model.name && *sizes == key;
        if !self.uploaded.as_ref().is_some_and(is_there) {
            self.renderer.upload(model);
            self.uploaded = Some((model.name.clone(), key));
        }
    }

    /// The figure as in a mirror, with what it wears but without the desktop.
    pub fn portrait(&mut self, card: &Card, stage: &Stage) -> Portrait {
        let rig = stage.rig();
        self.upload(rig.model());
        self.renderer.resize(portrait::WIDTH, portrait::HEIGHT);
        self.renderer.set_opacity(1.0);
        self.renderer.cover_to(None);
        self.renderer.hide_behind(None, None);
        let props = rig.props();
        let textures = portrait::cameras(rig).map(|camera| {
            let texture = offscreen::target(card, portrait::WIDTH, portrait::HEIGHT, self.format);
            let view = texture.create_view(&TextureViewDescriptor::default());
            let mut encoder = card
                .device
                .create_command_encoder(&CommandEncoderDescriptor::default());
            let (pose, lights) = (Some(rig.pose()), Lights::default());
            self.renderer
                .draw(&mut encoder, &view, &camera, pose, &props, &lights);
            card.queue.submit([encoder.finish()]);
            texture
        });
        Portrait {
            card: card.clone(),
            textures,
        }
    }

    /// The figure with everything it holds, but without the desktop.
    pub fn photo(&mut self, card: &Card, stage: &Stage) -> Photo {
        let size = (photo::WIDTH, photo::HEIGHT);
        let camera = photo::camera(stage.rig());
        self.still(card, stage, &camera, size, &stage.props())
    }

    /// Only its face, as it looks right now.
    pub fn face(&mut self, card: &Card, stage: &Stage) -> Photo {
        let size = (photo::FACE, photo::FACE);
        // Without what it holds, like a book before its nose.
        let props = stage.rig().props();
        self.still(card, stage, &photo::face_camera(stage.rig()), size, &props)
    }

    fn still(
        &mut self,
        card: &Card,
        stage: &Stage,
        camera: &Camera,
        (width, height): (u32, u32),
        props: &[Prop],
    ) -> Photo {
        let rig = stage.rig();
        self.upload(rig.model());
        self.renderer.resize(width, height);
        self.renderer.set_opacity(1.0);
        self.renderer.cover_to(None);
        self.renderer.hide_behind(None, None);
        let texture = offscreen::target(card, width, height, self.format);
        let view = texture.create_view(&TextureViewDescriptor::default());
        let mut encoder = card
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        let (pose, lights) = (Some(rig.pose()), Lights::default());
        self.renderer
            .draw(&mut encoder, &view, camera, pose, props, &lights);
        card.queue.submit([encoder.finish()]);
        Photo {
            card: card.clone(),
            texture,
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
        self.upload(rig.model());
        self.renderer.resize(size.0, size.1);
        self.renderer.set_opacity(stage.opacity());
        self.renderer.cover_to(stage.covered_to());
        let at = stage.window();
        let hidden = stage
            .hidden_by()
            .map(|r| [r.x - at.x, r.y - at.y, r.width, r.height]);
        let over = stage.reaches_over().map(|mut over| {
            for hand in over.hands.iter_mut().flatten() {
                hand[0] -= at.x;
                hand[1] -= at.y;
            }
            over
        });
        self.renderer.hide_behind(hidden, over);

        let mut encoder = card
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        let visible = stage.is_visible();
        let props: Vec<Prop> = stage.props();
        let seen = stage.camera();
        #[allow(clippy::cast_precision_loss)]
        let camera = Camera {
            view_proj: seen.view_proj(),
            position: seen.position,
            // Of the whole monitor: outlines keep their width.
            screen_height: size.1 as f32 * 2.0 * seen.near * HALF_FOV.tan() / seen.size.y,
        };
        let pose = visible.then(|| rig.pose());
        let lights = stage.lights();
        self.renderer
            .draw(&mut encoder, target, &camera, pose, &props, &lights);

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
        self.free_textures(&ui.textures);
    }

    /// New letters and pictures of the UI; has to come before [`Self::paint`].
    pub fn take_textures(&mut self, card: &Card, textures: &TexturesDelta) {
        for (id, deltas) in &textures.set {
            for delta in deltas {
                self.ui
                    .update_texture(&card.device, &card.queue, *id, delta);
            }
        }
    }

    /// What the UI needs no more; only after the picture that still shows it.
    pub fn free_textures(&mut self, textures: &TexturesDelta) {
        for id in &textures.free {
            self.ui.free_texture(id);
        }
    }
}
