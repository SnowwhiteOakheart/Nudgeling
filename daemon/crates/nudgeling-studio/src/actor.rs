//! A figure on the virtual screen: the real stage with its real menu, played
//! without a window and without a connection.

use std::path::Path;

use anyhow::{Result, anyhow};
use egui::{Event, PointerButton, RawInput, Shape, pos2, vec2};
use glam::Vec2;
use nudgeling_protocol::{DaemonToStage, MouseButton, StageToDaemon};
use nudgeling_render::gpu::Card;
use nudgeling_render::offscreen::Offscreen;
use nudgeling_stage::app::front::Front;
use nudgeling_stage::app::painter::{Painter, UiPicture};
use nudgeling_stage::{Monitor, Options, PointerEvent, Request, Stage};
use serde_json::Value;

use crate::picture::Image;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub struct Actor {
    pub stage: Stage,
    front: Front,
    painter: Painter,
    card: Card,
    events: Vec<Event>,
    ui: UiPicture,
    /// The words of the menu and where they are on the screen.
    words: Vec<(String, Vec2)>,
    /// What it told the daemon since the last look.
    pub told: Vec<StageToDaemon>,
}

impl Actor {
    pub fn new(options: Options, monitor: Monitor, figure: &Path) -> Result<Self> {
        let rig = nudgeling_stage::app::load(figure).map_err(|err| anyhow!("{err}"))?;
        let card = Card::headless(wgpu::PowerPreference::HighPerformance)
            .map_err(|err| anyhow!("no graphics card: {err}"))?;
        let painter = Painter::new(&card, FORMAT, false);
        let mut stage = Stage::new(options, vec![monitor], Box::new(rig));
        stage.on_connected();
        Ok(Self {
            stage,
            front: Front::new(),
            painter,
            card,
            events: Vec::new(),
            ui: UiPicture::default(),
            words: Vec::new(),
            told: Vec::new(),
        })
    }

    pub fn tell(&mut self, message: Value) -> Result<()> {
        let text = message.to_string();
        let message = serde_json::from_value::<DaemonToStage>(message)
            .map_err(|err| anyhow!("{err} in {text}"))?;
        self.stage.on_message(message);
        Ok(())
    }

    fn points(&self) -> f32 {
        self.stage.ui().scale.max(0.1)
    }

    fn corner(&self) -> Vec2 {
        let window = self.stage.window();
        Vec2::new(window.x as f32, window.y as f32)
    }

    /// The middle of its head.
    pub fn head(&self) -> Vec2 {
        let figure = self.stage.ui().figure;
        let height = figure.max.y - figure.min.y;
        let anchor = self.stage.anchor();
        Vec2::new(anchor.x, self.corner().y + figure.min.y + height * 0.12)
    }

    /// Where these words are in its menu.
    pub fn find(&self, words: &str) -> Option<Vec2> {
        let whole = self.words.iter().rfind(|(text, _)| text == words);
        whole
            .or_else(|| self.words.iter().rfind(|(text, _)| text.contains(words)))
            .map(|(_, at)| *at)
    }

    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(|(text, _)| text.as_str())
    }

    pub fn type_text(&mut self, text: &str) {
        self.events.push(Event::Text(text.to_owned()));
    }

    pub fn key(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    pub fn button(&mut self, button: MouseButton, is_down: bool, at: Vec2) {
        if self.front.ctx.is_pointer_over_egui() {
            let pos = (at - self.corner()) / self.points();
            self.events.push(Event::PointerButton {
                pos: pos2(pos.x, pos.y),
                button: match button {
                    MouseButton::Left => PointerButton::Primary,
                    MouseButton::Right => PointerButton::Secondary,
                    MouseButton::Middle => PointerButton::Middle,
                },
                pressed: is_down,
                modifiers: egui::Modifiers::NONE,
            });
            return;
        }
        let event = if is_down {
            PointerEvent::Pressed(button)
        } else {
            PointerEvent::Released(button)
        };
        self.stage.on_pointer(event, at);
    }

    /// One step of time; `pointer` is where the mouse is, `is_seen` whether it
    /// may touch the menu.
    pub fn step(&mut self, seconds: f32, pointer: Vec2, is_seen: bool) {
        self.stage.update(seconds, Some(pointer));
        let window = self.stage.window();
        let points = self.points();
        let size = vec2(window.width as f32, window.height as f32) / points;
        let mut events = std::mem::take(&mut self.events);
        if is_seen {
            let pos = (pointer - self.corner()) / points;
            events.insert(0, Event::PointerMoved(pos2(pos.x, pos.y)));
        }
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
            events,
            predicted_dt: seconds,
            ..RawInput::default()
        };
        let output = self.front.frame(&mut self.stage, input);
        self.words.clear();
        let corner = self.corner();
        for shape in &output.shapes {
            read(&shape.shape, &mut |text, at| {
                let at = corner + Vec2::new(at.x, at.y) * points;
                self.words.push((text.to_owned(), at));
            });
        }
        self.ui.shapes = self
            .front
            .ctx
            .tessellate(output.shapes, output.pixels_per_point);
        self.ui.textures.append(output.textures_delta);
        self.ui.pixels_per_point = output.pixels_per_point;
        for request in self.stage.take_requests() {
            match request {
                Request::LoadModel(path) => {
                    let rig = nudgeling_stage::app::load(&path).ok();
                    self.stage
                        .model_loaded(&path, rig.map(|rig| Box::new(rig) as _));
                }
                Request::Inspect(job) => {
                    self.stage.inspected(nudgeling_stage::inspecting::run(&job));
                }
                Request::TakeFace => {
                    let mut painter = Painter::new(&self.card, FORMAT, false);
                    if let Ok(face) = painter.face(&self.card, &self.stage).picture() {
                        self.front.set_face(&face);
                    }
                }
                _ => {}
            }
        }
        self.told.extend(self.stage.take_outgoing());
    }

    /// How it looks now, and the upper left corner of that on the screen.
    pub fn picture(&mut self) -> Result<(Image, Vec2)> {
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
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.painter.take_textures(&self.card, &self.ui.textures);
        self.painter
            .paint(&self.card, &view, size, &self.stage, &self.ui);
        self.ui.textures.clear();
        let picture = Offscreen::read(&self.card, &texture)?;
        let image = Image {
            width: picture.width as usize,
            height: picture.height as usize,
            rgba: picture.rgba,
        };
        Ok((image, self.corner()))
    }
}

impl Drop for Actor {
    fn drop(&mut self) {
        // egui insists on that.
        self.ui.textures.clear();
    }
}

/// Hears of every text that is drawn, and its middle.
fn read(shape: &Shape, found: &mut impl FnMut(&str, egui::Pos2)) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                read(shape, found);
            }
        }
        Shape::Text(text) => found(
            text.galley.text(),
            text.pos + text.galley.rect.center().to_vec2(),
        ),
        _ => {}
    }
}
