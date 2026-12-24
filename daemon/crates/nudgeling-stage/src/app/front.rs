//! Between the stage (physical pixels) and the UI (egui points).

use std::time::Duration;

use crate::geom::Rect;
use crate::ui_model::{UiCommand, UiEvent};
use crate::{Stage, ui_model};
use egui::{Context, FullOutput, Pos2, RawInput, pos2};
use nudgeling_protocol::StageToDaemon;
use nudgeling_stage_ui as ui;

/// Hearts per stroke.
const HEARTS: usize = 3;

#[derive(Debug)]
pub struct Front {
    pub ctx: Context,
    ui: ui::Ui,
    scale: f32,
}

impl Default for Front {
    fn default() -> Self {
        let ctx = Context::default();
        let ui = ui::Ui::new();
        ui.apply_style(&ctx);
        Self {
            ctx,
            ui,
            scale: 0.0,
        }
    }
}

impl Front {
    pub fn new() -> Self {
        Self::default()
    }

    /// Carries out what the stage wants, draws the UI and tells the stage what
    /// the user did there.
    pub fn frame(&mut self, stage: &mut Stage, input: RawInput) -> FullOutput {
        #[allow(clippy::float_cmp)]
        if self.scale != stage.ui().scale {
            self.scale = stage.ui().scale;
            ui::style::set_scale(&self.ctx, self.scale);
        }
        for command in stage.take_ui_commands() {
            self.obey(command);
        }
        let points = self.ctx.pixels_per_point();
        let model = stage.ui();
        self.ui.set_food(model.food.map(|f| ui::FoodView {
            food: f.food,
            center: to_points(f.center, points),
            figure_height: f.figure_height / points,
            left: f.left,
        }));
        let shown = shown(model, points);
        let mut events = Vec::new();
        let output = self
            .ctx
            .clone()
            .run_ui(input, |ui| events.extend(self.ui.show(ui.ctx(), &shown)));
        for event in events {
            if let Some(event) = translate(event) {
                stage.on_ui(event);
            }
        }
        let points = output.pixels_per_point;
        let rects = self.ui.rects();
        let panels = rects.iter().map(|r| Rect {
            min: glam::vec2(r.min.x, r.min.y) * points,
            max: glam::vec2(r.max.x, r.max.y) * points,
        });
        stage.set_panels(panels.collect());
        output
    }

    /// Whether something moves that needs every frame.
    pub fn is_lively(&self) -> bool {
        self.ui.wants_repaint_soon()
    }

    /// Whether the UI has something at `at` (window pixels) or holds the mouse.
    pub fn catches(&self, at: glam::Vec2) -> bool {
        let at = to_points(at, self.ctx.pixels_per_point());
        self.ctx.egui_is_using_pointer() || self.ui.rects().iter().any(|r| r.contains(at))
    }

    fn obey(&mut self, command: UiCommand) {
        match command {
            UiCommand::ShowBubble { text, duration_ms } => {
                self.ui
                    .show_bubble(&text, Duration::from_millis(duration_ms.into()));
            }
            UiCommand::Ask {
                id,
                text,
                timeout_ms,
            } => self.ui.ask(ui::Question {
                id,
                text,
                timeout: Duration::from_millis(timeout_ms.into()),
            }),
            UiCommand::CloseQuestion(id) => self.ui.close_question(id),
            UiCommand::CloseAnyQuestion => self.ui.close_any_question(),
            UiCommand::Hearts(at) => {
                let at = to_points(at, self.ctx.pixels_per_point());
                self.ui.burst_hearts(at, HEARTS);
            }
            UiCommand::OpenMenu => self.ui.open_menu(),
            UiCommand::CloseMenu => self.ui.close_menu(),
        }
    }
}

fn to_points(at: glam::Vec2, pixels_per_point: f32) -> Pos2 {
    pos2(at.x / pixels_per_point, at.y / pixels_per_point)
}

fn shown(model: &ui_model::UiModel, points: f32) -> ui::UiInput {
    let rect = |r: Rect| egui::Rect {
        min: to_points(r.min, points),
        max: to_points(r.max, points),
    };
    let body = rect(model.figure);
    ui::UiInput {
        anchor: body.center_top(),
        body,
        area: rect(model.area),
        connected: model.online,
        settings: model
            .settings
            .as_ref()
            .and_then(ui::Settings::from_message)
            .unwrap_or_default(),
        voice: model.voice.map(|v| ui::Voice {
            state: v.state,
            can_listen: v.can_listen,
        }),
        mood: model.mood,
        bond: model.bond.as_ref().map(|b| ui::Bond {
            title: b.title.clone(),
            days: b.days,
            progress: b.progress,
        }),
        memories: model.memories.clone(),
        figures: model
            .figures
            .iter()
            .map(|f| ui::FigureEntry {
                file: f.file.clone(),
                title: f.title.clone(),
            })
            .collect(),
        current_figure: model.current_figure.clone(),
        offers_dances: model.offers_dances,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

fn translate(event: ui::UiEvent) -> Option<UiEvent> {
    use ui::UiEvent as E;
    Some(match event {
        E::Text(text) => UiEvent::Tell(StageToDaemon::UserText { text }),
        E::SettingsChanged(change) => UiEvent::Tell(change.into_message()),
        E::MemoriesRequested => UiEvent::Tell(StageToDaemon::RequestMemories),
        E::MemoryForgotten(id) => UiEvent::Tell(StageToDaemon::ForgetMemory { id }),
        E::FigureChosen(file) => UiEvent::FigureChosen(file),
        E::DanceRequested => UiEvent::DanceWanted,
        E::MoreDancesRequested => UiEvent::Tell(StageToDaemon::RequestDances),
        E::FoodServed(food) => UiEvent::FoodChosen(food),
        E::HideAndSeek => UiEvent::HideAndSeekWanted,
        E::BoardGameOver(result) => UiEvent::Tell(StageToDaemon::BoardGame { result }),
        E::ConfirmationAnswered { id, accepted } => {
            UiEvent::Tell(StageToDaemon::ConfirmationAnswered { id, accepted })
        }
        E::OpenFiguresFolder => UiEvent::OpenFigureFolder,
        E::OpenDataFolder => UiEvent::OpenDataFolder,
        E::QuitRequested => UiEvent::QuitWanted,
        E::MenuClosed => UiEvent::MenuClosed,
    })
}
