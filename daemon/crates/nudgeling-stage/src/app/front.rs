//! Between the stage (physical pixels) and the UI (egui points).

use std::sync::Arc;
use std::time::Duration;

use crate::geom::Rect;
use crate::ui_model::{UiCommand, UiEvent};
use crate::{Stage, ui_model};
use egui::{
    Color32, ColorImage, Context, FullOutput, Id, LayerId, Order, Pos2, RawInput, TextureHandle,
    TextureOptions, pos2, vec2,
};
use nudgeling_protocol::{NoteLook, StageToDaemon};
use nudgeling_render::offscreen::Picture;
use nudgeling_stage_ui as ui;

/// A picture that is finer than the pixels of the stage, as on a phone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fine {
    /// So many of its pixels are one of the stage.
    pub per_pixel: f32,
    /// So many are one point of the UI.
    pub per_point: f32,
}

#[allow(missing_debug_implementations)]
pub struct Front {
    /// `None`: the picture has the pixels of the stage.
    pub fine: Option<Fine>,
    pub ctx: Context,
    ui: ui::Ui,
    scale: f32,
    /// Picture of the icon it plays with.
    icon: Option<(Arc<[u32]>, TextureHandle)>,
    /// Beside the settings.
    face: Option<TextureHandle>,
    /// See [`Front::takes_front`].
    has_news: bool,
}

impl Default for Front {
    fn default() -> Self {
        let ctx = Context::default();
        let ui = ui::Ui::new();
        ui.apply_style(&ctx);
        Self {
            fine: None,
            ctx,
            ui,
            scale: 0.0,
            icon: None,
            face: None,
            has_news: false,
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
        if let Some(fine) = self.fine {
            self.ctx.set_pixels_per_point(fine.per_point);
        } else if self.scale != stage.ui().scale {
            self.scale = stage.ui().scale;
            ui::style::set_scale(&self.ctx, self.scale);
        }
        for command in stage.take_ui_commands() {
            self.obey(command);
        }
        let points = self.points();
        let model = stage.ui();
        // On a phone the hand that strokes is the finger of the user.
        let shows_hand = self.fine.is_none() || stage.is_holding_food();
        let hand = model.hand.filter(|_| shows_hand);
        self.ui.set_hand(hand.map(|h| ui::HandView {
            at: to_points(h.at, points),
            figure_height: h.figure_height / points,
            angle: h.angle,
            spread: h.spread,
            is_closed: h.is_closed,
            is_pressed: h.is_pressed,
        }));
        let mut shown = shown(model, points);
        shown.face = self.face.as_ref().map(TextureHandle::id);
        self.show_icon(model.icon.as_ref());
        let icon = self.icon.as_ref().map(|(_, texture)| texture.id());
        let place = model.icon.as_ref().map(|i| {
            let side = vec2(i.size, i.size) / points;
            let rect = egui::Rect::from_center_size(to_points(i.center, points), side);
            (rect, Color32::WHITE.gamma_multiply(i.alpha))
        });
        let mut events = Vec::new();
        let output = self.ctx.clone().run_ui(input, |ui| {
            if let (Some(icon), Some((rect, tint))) = (icon, place) {
                let all = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.ctx()
                    .layer_painter(LayerId::new(Order::Background, Id::unique("icon")))
                    .image(icon, rect, all, tint);
            }
            events.extend(self.ui.show(ui.ctx(), &shown));
        });
        for event in events {
            if let Some(event) = translate(event) {
                stage.on_ui(event);
            }
        }
        let points = self.points();
        stage.board_scene(self.ui.board_scene(), points);
        let rects = self.ui.rects();
        let panels = rects.iter().map(|r| Rect {
            min: glam::vec2(r.min.x, r.min.y) * points,
            max: glam::vec2(r.max.x, r.max.y) * points,
        });
        stage.set_panels(panels.collect());
        stage.set_cards_rect(self.ui.cards_rect().map(|r| Rect {
            min: glam::vec2(r.min.x, r.min.y) * points,
            max: glam::vec2(r.max.x, r.max.y) * points,
        }));
        stage.set_ring_rect(self.ui.ring_rect().map(|r| Rect {
            min: glam::vec2(r.min.x, r.min.y) * points,
            max: glam::vec2(r.max.x, r.max.y) * points,
        }));
        stage.set_menu_rect(self.ui.menu_rect().map(|r| Rect {
            min: glam::vec2(r.min.x, r.min.y) * points,
            max: glam::vec2(r.max.x, r.max.y) * points,
        }));
        output
    }

    /// Pixels of the stage for one point of the UI.
    #[must_use]
    pub fn points(&self) -> f32 {
        self.ctx.pixels_per_point() / self.fine.map_or(1.0, |fine| fine.per_pixel)
    }

    /// Turns the open menu to `page`; for pictures.
    pub fn show_page(&mut self, page: ui::Page) {
        self.ui.show_page(page);
    }

    /// A question waits for its answer.
    pub fn is_asking(&self) -> bool {
        self.ui.is_asking()
    }

    /// Whether something moves that needs every frame.
    pub fn is_lively(&self) -> bool {
        self.ui.wants_repaint_soon()
    }

    /// Whether the UI has something at `at` (window pixels) or holds the mouse.
    pub fn catches(&self, at: glam::Vec2) -> bool {
        let at = to_points(at, self.points());
        self.ctx.egui_is_using_pointer() || self.ui.rects().iter().any(|r| r.contains(at))
    }

    /// Its face, for the side of the settings.
    pub fn set_face(&mut self, picture: &Picture) {
        let size = [picture.width as usize, picture.height as usize];
        let image = ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
        self.face = Some(self.ctx.load_texture("face", image, TextureOptions::LINEAR));
        self.ctx.request_repaint();
    }

    /// Brings the picture of the icon to the card, or forgets it.
    fn show_icon(&mut self, icon: Option<&ui_model::IconInHand>) {
        let Some(icon) = icon else {
            self.icon = None;
            return;
        };
        let copy = &icon.copy;
        if self
            .icon
            .as_ref()
            .is_some_and(|(pixels, _)| Arc::ptr_eq(pixels, &copy.pixels))
        {
            return;
        }
        let pixels = copy.pixels.iter().map(|p| {
            let [a, r, g, b] = p.to_be_bytes();
            Color32::from_rgba_premultiplied(r, g, b, a)
        });
        let image = ColorImage::new([copy.side; 2], pixels.collect());
        let texture = self.ctx.load_texture("icon", image, TextureOptions::LINEAR);
        self.icon = Some((Arc::clone(&copy.pixels), texture));
    }

    /// Something new is to be read: it must not lie below the other figure.
    /// Asked once each time.
    pub fn takes_front(&mut self) -> bool {
        std::mem::take(&mut self.has_news)
    }

    /// A bubble, the ring or a page is on screen.
    pub fn shows_something(&self) -> bool {
        !self.ui.rects().is_empty()
    }

    fn obey(&mut self, command: UiCommand) {
        self.has_news |= matches!(
            command,
            UiCommand::ShowBubble { .. }
                | UiCommand::ShowNote { .. }
                | UiCommand::ShowSources { .. }
                | UiCommand::Ask { .. }
                | UiCommand::OpenMenu(_)
                | UiCommand::OpenRing
        );
        match command {
            UiCommand::ShowBubble { text, duration_ms } => {
                self.ui
                    .show_bubble(&text, Duration::from_millis(duration_ms.into()));
            }
            UiCommand::ShowNote {
                text,
                duration_ms,
                look,
            } => {
                let look = match look {
                    NoteLook::PaperPlane => ui::Look::Letter,
                    NoteLook::Sign => ui::Look::Sign,
                };
                self.ui
                    .show_note(&text, Duration::from_millis(duration_ms.into()), look);
            }
            UiCommand::ShowSources { duration_ms } => {
                self.ui
                    .show_sources(Duration::from_millis(duration_ms.into()));
            }
            UiCommand::Ask {
                id,
                text,
                timeout_ms,
                offers_session,
            } => self.ui.ask(ui::Question {
                id,
                text,
                timeout: Duration::from_millis(timeout_ms.into()),
                offers_session,
            }),
            UiCommand::CloseQuestion(id) => self.ui.close_question(id),
            UiCommand::CloseAnyQuestion => self.ui.close_any_question(),
            UiCommand::Effect {
                what,
                at,
                side,
                head,
            } => {
                let (what, amount) = match what {
                    ui_model::Effect::Heart => (ui::Effect::Heart, 3),
                    ui_model::Effect::Sweat => (ui::Effect::Sweat, 1),
                    ui_model::Effect::Note => (ui::Effect::Note, 1),
                    ui_model::Effect::Question => (ui::Effect::Question, 1),
                    ui_model::Effect::Steam => (ui::Effect::Steam, 1),
                    ui_model::Effect::Vein => (ui::Effect::Vein, 1),
                    ui_model::Effect::Drop => (ui::Effect::Drop, 1),
                    ui_model::Effect::Gloom => (ui::Effect::Gloom, 1),
                    ui_model::Effect::Bubble => (ui::Effect::Bubble, 1),
                    ui_model::Effect::Bulb => (ui::Effect::Bulb, 1),
                    ui_model::Effect::Exclaim => (ui::Effect::Exclaim, 1),
                };
                let scale = self.points();
                let (at, head) = (to_points(at, scale), head / scale);
                self.ui.burst(what, at, side, head, amount);
            }
            UiCommand::OpenMenu(page) => self.ui.open_menu(page),
            UiCommand::CloseMenu => self.ui.close_menu(),
            UiCommand::OpenRing => self.ui.open_ring(),
            UiCommand::CloseRing => self.ui.close_ring(),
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
        screen: rect(model.screen),
        menu_at: model.menu_at.map(|at| to_points(at, points)),
        connected: model.online,
        settings: model
            .settings
            .as_ref()
            .and_then(ui::Settings::from_message)
            .unwrap_or_default(),
        voice: model.voice.map(|v| ui::Voice {
            state: v.state,
            can_listen: v.can_listen,
            thinks: v.thinks,
            problem: v.problem,
        }),
        mood: model.mood,
        bond: model.bond.as_ref().map(|b| ui::Bond {
            title: b.title.clone(),
            days: b.days,
            progress: b.progress,
        }),
        inner: model.inner.as_ref().map(|i| ui::InnerLife {
            needs: i.needs,
            feeling: i.feeling.clone(),
            wish: i.wish.clone(),
        }),
        character: model.character.clone(),
        character_changed: model.character_changed,
        traits: model.traits,
        story: model.story.clone(),
        accessories: model.accessories.clone(),
        things: model.things.clone(),
        worn_thing: model.worn_thing.clone(),
        wardrobe: (model.wardrobe.iter())
            .map(|g| ui::GarmentEntry {
                id: g.id.clone(),
                title: g.title.clone(),
                is_on: g.is_on,
                is_needed: g.is_needed,
                is_look: g.is_look,
            })
            .collect(),
        tasks: model.tasks.clone(),
        search: model.search,
        weather: ui::WeatherPlace {
            name: model.weather.name.clone(),
            is_located: model.weather.is_located,
            can_locate: model.weather.can_locate,
            problem: model.weather.problem,
        },
        audio: model.audio.as_ref().map(|a| ui::AudioDevices {
            outputs: a.outputs.clone(),
            inputs: a.inputs.clone(),
            output: a.output.clone(),
            input: a.input.clone(),
        }),
        shortcuts: model.shortcuts.as_ref().map(|s| ui::Shortcuts {
            talk: s.talk.clone(),
            layer: s.layer.clone(),
            hide: s.hide.clone(),
            choosing: s.choosing,
            needs_modifier: s.needs_modifier,
        }),
        album: ui::Album {
            skills: model.album.skills.clone(),
            catches: model.album.catches.clone(),
            finds: model.album.finds.clone(),
            firsts: model.album.firsts.clone(),
            pages: model.album.pages.clone(),
        },
        nook: model.nook.clone(),
        is_behind: model.is_behind,
        alarms: model.alarms.clone(),
        everyday: ui::Everyday {
            appointments: model.everyday.appointments.clone(),
            meeting: model.everyday.meeting.clone(),
            morning_summary: model.everyday.morning_summary,
            evening_chat: model.everyday.evening_chat,
            closes_at: model.everyday.closes_at,
            drink_minutes: model.everyday.drink_minutes,
            eyes_minutes: model.everyday.eyes_minutes,
            moves_minutes: model.everyday.moves_minutes,
            stays_on_monitor: model.everyday.stays_on_monitor,
            in_public: model.everyday.in_public,
            still_in_public: model.everyday.still_in_public,
        },
        pomodoro: model.pomodoro.clone(),
        memories: model.memories.clone(),
        talks: model.talks.clone(),
        sources: model.sources.clone(),
        figures: model
            .figures
            .iter()
            .map(|f| ui::FigureEntry {
                file: f.file.clone(),
                title: f.title.clone(),
            })
            .collect(),
        current_figure: model.current_figure.clone(),
        face: None,
        own_name: model.own_name.clone(),
        chosen_name: model.chosen_name.clone(),
        online_figures: model.online_figures.clone(),
        is_close: model.is_close,
        packs: model.packs.clone(),
        gallery: model.gallery.clone(),
        inspecting: model.inspecting.clone(),
        inspected: model.inspected.clone(),
        charades: model.charades.clone(),
        cards: model.cards.clone(),
        cards_beside: model.cards_beside.map(rect),
        cards_at: model.cards_at.map(|at| to_points(at, points)),
        cards_screen: rect(model.cards_screen),
        notepad: model.notepad.clone(),
        dropped: model.dropped.clone(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        is_from_store: model.is_from_store,
    }
}

fn translate(event: ui::UiEvent) -> Option<UiEvent> {
    use ui::UiEvent as E;
    Some(match event {
        E::Text(text) => UiEvent::Tell(StageToDaemon::UserText { text }),
        E::SettingsChanged(change) => UiEvent::Tell(change.into_message()),
        E::MemoriesRequested => UiEvent::Tell(StageToDaemon::RequestMemories),
        E::TalksRequested => UiEvent::Tell(StageToDaemon::RequestTalks),
        E::TalksForgotten(id) => UiEvent::Tell(StageToDaemon::ForgetTalks { id }),
        E::PhotoRemoved(id) => UiEvent::Tell(StageToDaemon::RemovePhoto { id }),
        E::DiaryRead(id) => UiEvent::Tell(StageToDaemon::ReadDiary { id }),
        E::DiaryReadAloud(id) => UiEvent::Tell(StageToDaemon::ReadDiaryAloud { id }),
        E::NookArranged { spot, piece } => {
            UiEvent::Tell(StageToDaemon::ArrangeNook { spot, piece })
        }
        E::NookSettled(here) => UiEvent::Tell(StageToDaemon::SettleNook { here }),
        E::PackSwitched { name, on } => UiEvent::Tell(StageToDaemon::SwitchPack { name, on }),
        E::PacksWanted => UiEvent::Tell(StageToDaemon::ReadPacks),
        E::OpenPacksFolder => UiEvent::OpenPacksFolder,
        E::NookVisited => UiEvent::Tell(StageToDaemon::VisitNook),
        E::DiaryPageRemoved(id) => UiEvent::Tell(StageToDaemon::RemoveDiaryPage { id }),
        E::CharacterShaped { traits, story } => {
            UiEvent::Tell(StageToDaemon::ShapeCharacter { traits, story })
        }
        E::CharacterReset => UiEvent::Tell(StageToDaemon::ResetCharacter),
        E::MemoryForgotten(id) => UiEvent::Tell(StageToDaemon::ForgetMemory { id }),
        E::GarmentSwitched { id, on } => UiEvent::GarmentSwitched { id, on },
        E::FigureChosen(file) => UiEvent::FigureChosen(file),
        E::OnlineFiguresRequested => UiEvent::Tell(StageToDaemon::RequestOnlineFigures),
        E::OnlineFigureWanted(id) => UiEvent::Tell(StageToDaemon::LoadFigure { id }),
        E::Together(what) => UiEvent::Tell(StageToDaemon::DoTogether { what }),
        E::CardPicked { step, pick } => UiEvent::Tell(StageToDaemon::CardMove { step, pick }),
        E::Charades(pick) => UiEvent::Tell(StageToDaemon::Charades { pick }),
        E::Everyday(message) | E::Notepad(message) => UiEvent::Tell(message),
        E::DropUsed(how) => UiEvent::Tell(StageToDaemon::UseDrop { how }),
        E::TaskAdded(text) => UiEvent::Tell(StageToDaemon::AddTask { text }),
        E::SearchKeyGiven(key) => UiEvent::Tell(StageToDaemon::SetSearchKey { key }),
        E::WeatherPlaceNamed(name) => UiEvent::Tell(StageToDaemon::SetWeatherPlace { name }),
        E::FigureNamed(name) => UiEvent::Tell(StageToDaemon::NameFigure { name }),
        E::AudioDevicesRequested => UiEvent::Tell(StageToDaemon::RequestAudioDevices),
        E::AudioDeviceChosen(what, id) => {
            UiEvent::Tell(StageToDaemon::ChooseAudioDevice { what, id })
        }
        E::KeyWanted(what) => UiEvent::Tell(StageToDaemon::ChooseKey { what }),
        E::KeyDropped(what) => UiEvent::Tell(StageToDaemon::DropKey { what }),
        E::KeysKept => UiEvent::Tell(StageToDaemon::KeepKeys),
        E::WeatherLocated => UiEvent::Tell(StageToDaemon::LocateWeather),
        E::TaskDone(id) => UiEvent::Tell(StageToDaemon::FinishTask { id }),
        E::TaskDropped(id) => UiEvent::Tell(StageToDaemon::DropTask { id }),
        E::ThingChosen(name) => UiEvent::Tell(StageToDaemon::WearThing { name }),
        E::UpdatesRequested => UiEvent::Tell(StageToDaemon::LookForUpdates),
        E::FoodServed(food) => UiEvent::FoodChosen(food),
        E::HideAndSeek => UiEvent::HideAndSeekWanted,
        E::Inspect(target) => UiEvent::Inspect(target),
        E::MenuWanted(page) => UiEvent::MenuWanted(page),
        E::RingWanted => UiEvent::RingWanted,
        E::RingUsed => UiEvent::RingUsed,
        E::BehindWanted(behind) => UiEvent::Tell(StageToDaemon::PutBehind { behind }),
        E::HideWanted => UiEvent::Tell(StageToDaemon::HideAway),
        E::RingClosed => UiEvent::RingClosed,
        E::BoardMoved { moment, by_user } => {
            UiEvent::Tell(StageToDaemon::BoardMove { moment, by_user })
        }
        E::BoardGameOver(result) => UiEvent::Tell(StageToDaemon::BoardGame { result }),
        E::ConfirmationAnswered {
            id,
            accepted,
            for_session,
        } => UiEvent::Tell(StageToDaemon::ConfirmationAnswered {
            id,
            accepted,
            for_session,
        }),
        E::OpenFiguresFolder => UiEvent::OpenFigureFolder,
        E::OpenDataFolder => UiEvent::OpenDataFolder,
        E::ReportWanted => UiEvent::ReportWanted,
        E::SourceWanted(page) => UiEvent::SourceWanted(page),
        E::QuitRequested => UiEvent::QuitWanted,
        E::MenuClosed => UiEvent::MenuClosed,
        E::MenuGrabbed => UiEvent::MenuGrabbed,
        E::MenuDropped => UiEvent::MenuDropped,
        E::CardsGrabbed => UiEvent::CardsGrabbed,
        E::CardsDropped => UiEvent::CardsDropped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_to_the_front_once_for_every_bubble() {
        let mut front = Front::new();
        assert!(!front.takes_front());
        front.obey(UiCommand::ShowBubble {
            text: "Hallo!".into(),
            duration_ms: 2000,
        });
        assert!(front.takes_front());
        assert!(!front.takes_front(), "only once");
        front.obey(UiCommand::CloseMenu);
        assert!(!front.takes_front());
    }
}
