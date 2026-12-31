//! What the examples share: a stage that is played without a window.
#![allow(dead_code)]

use std::time::Duration;

use egui::{Event, PointerButton, RawInput, pos2, vec2};
use glam::Vec2;
use nudgeling_protocol::{DaemonToStage, MouseButton};
use nudgeling_render::gpu::Card;
use nudgeling_render::offscreen::{Offscreen, Picture};
use nudgeling_stage::app::{
    first_rig,
    front::Front,
    painter::{Painter, UiPicture},
};
use nudgeling_stage::{Monitor, Options, PointerEvent, Request, Stage};

const STEP: f32 = 1.0 / 60.0;

/// A stage without a window, with one monitor.
pub struct Scene {
    pub stage: Stage,
    pub front: Front,
    painter: Painter,
    pub card: Card,
    pub pending: Vec<Event>,
    /// Where the mouse is.
    pub pointer: Vec2,
    /// It holds the figure since it was there.
    pub is_holding: bool,
    pub held_from: Vec2,
    pub ui: UiPicture,
}

impl Scene {
    /// With the figure that the options name.
    pub fn new(
        options: &Options,
        monitor: Monitor,
        power: wgpu::PowerPreference,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let rig = first_rig(options.start_model().as_deref())?;
        let card = Card::headless(power)?;
        let painter = Painter::new(
            &card,
            wgpu::TextureFormat::Rgba8Unorm,
            options.lean_graphics,
        );
        let mut scene = Self {
            stage: Stage::new(options.clone(), vec![monitor], rig),
            front: Front::new(),
            painter,
            card,
            pending: Vec::new(),
            pointer: Vec2::new(1200.0, 500.0),
            is_holding: false,
            held_from: Vec2::ZERO,
            ui: UiPicture::default(),
        };
        scene.stage.on_connected();
        scene.play(1.5);
        Ok(scene)
    }

    pub fn tell(&mut self, message: serde_json::Value) -> Result<(), serde_json::Error> {
        self.stage
            .on_message(serde_json::from_value::<DaemonToStage>(message)?);
        Ok(())
    }

    pub fn play(&mut self, seconds: f32) {
        let mut left = seconds;
        while left > 0.001 {
            left -= STEP;
            self.stage.update(STEP, Some(self.pointer));
            let window = self.stage.window();
            let points = self.stage.ui().scale.max(0.1);
            #[allow(clippy::cast_precision_loss)]
            let size = vec2(window.width as f32, window.height as f32) / points;
            let input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
                events: std::mem::take(&mut self.pending),
                predicted_dt: STEP,
                ..RawInput::default()
            };
            let output = self.front.frame(&mut self.stage, input);
            self.ui.shapes = self
                .front
                .ctx
                .tessellate(output.shapes, output.pixels_per_point);
            self.ui.textures.append(output.textures_delta);
            self.ui.pixels_per_point = output.pixels_per_point;
            for request in self.stage.take_requests() {
                match request {
                    Request::LoadModel(path) => {
                        let rig = nudgeling_stage::app::load(&path)
                            .ok()
                            .map(|a| Box::new(a) as _);
                        self.stage.model_loaded(&path, rig);
                    }
                    Request::Inspect(job) => {
                        self.stage.inspected(nudgeling_stage::inspecting::run(&job));
                    }
                    Request::TakeFace => {
                        let format = wgpu::TextureFormat::Rgba8Unorm;
                        let mut painter = Painter::new(&self.card, format, false);
                        if let Ok(face) = painter.face(&self.card, &self.stage).picture() {
                            self.front.set_face(&face);
                        }
                    }
                    _ => {}
                }
            }
            for message in self.stage.take_outgoing() {
                println!(
                    "  -> {}",
                    serde_json::to_string(&message)
                        .unwrap_or_default()
                        .chars()
                        .take(150)
                        .collect::<String>()
                );
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    pub fn click(&mut self, button: MouseButton, at: Vec2) {
        self.stage.on_pointer(PointerEvent::Pressed(button), at);
        self.play(0.05);
        self.stage.on_pointer(PointerEvent::Released(button), at);
    }

    /// Clicks into the UI, in points of the window.
    #[allow(dead_code)]
    pub fn click_ui(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y);
        self.pending.push(Event::PointerMoved(pos));
        for pressed in [true, false] {
            self.pending.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            self.play(0.05);
        }
    }

    pub fn press(&mut self, key: egui::Key) {
        self.pending.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }

    /// What the user would see now, as big as the window.
    pub fn picture(&mut self) -> Result<Picture, Box<dyn std::error::Error>> {
        let window = self.stage.window();
        let size = (window.width.unsigned_abs(), window.height.unsigned_abs());
        let texture = self.card.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.painter.take_textures(&self.card, &self.ui.textures);
        self.painter
            .paint(&self.card, &view, size, &self.stage, &self.ui);
        self.ui.textures.clear();
        Ok(Offscreen::read(&self.card, &texture)?)
    }
}
