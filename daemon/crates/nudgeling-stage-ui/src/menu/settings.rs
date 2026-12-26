//! The four pages of the settings.

use egui::{Color32, Stroke, vec2};
use nudgeling_protocol::{
    Accessory, AudioUse, BlossomColor, FigureVoice, KeyUse, MakesRoom, VoiceProblem, VoiceState,
};

use super::{Menu, Page, Sure, View, WIDTH};
use crate::draw;
use crate::model::{Hours, SettingsChange, UiEvent};
use crate::style::{BACK, BAD, DIM, RADIUS, SMALL_PX, TEXT};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

/// Longer ones are cut by the daemon anyway.
const NAME_CHARS: usize = 40;

const COLORS: [BlossomColor; 4] = [
    BlossomColor::Pink,
    BlossomColor::White,
    BlossomColor::Yellow,
    BlossomColor::Blue,
];

impl Menu {
    pub(super) fn figure(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let input = view.input;
        let title = input
            .figures
            .iter()
            .find(|f| f.file == input.current_figure)
            .map_or(input.current_figure.as_str(), |f| &f.title);
        if widgets::link(ui, view.t(T::Figure), title).clicked() {
            self.go(Page::Figures, events);
        }
        self.name_of_figure(ui, view, events);
        if !input.wardrobe.is_empty() && widgets::link(ui, view.t(T::Wardrobe), "").clicked() {
            self.go(Page::Wardrobe, events);
        }
        let spoken = text::spoken_name(view.settings.figure_language);
        if widgets::link(ui, view.t(T::Language), spoken).clicked() {
            self.go(Page::Languages, events);
        }
        self.character(ui, view, events);
        self.percent(
            ui,
            events,
            view.t(T::Size),
            view.settings.figure_size,
            (60, 160, 10),
            |change, value| change.figure_size = Some(value),
        );
        if widgets::switch(
            ui,
            view.t(T::RagDoll),
            view.t(T::RagDollHelp),
            view.settings.ragdoll_falls,
            true,
        ) {
            let on = !view.settings.ragdoll_falls;
            self.change(
                SettingsChange {
                    ragdoll_falls: Some(on),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        self.blossom(ui, view, events);
        self.accessory(ui, view, events);
        let mut change = SettingsChange::default();
        let switch = |ui: &mut egui::Ui, name: T, help: T, on: bool| {
            widgets::switch(ui, view.t(name), view.t(help), on, true).then_some(!on)
        };
        let settings = &view.settings;
        change.comic_effects = switch(
            ui,
            T::ComicEffects,
            T::ComicEffectsHelp,
            settings.comic_effects,
        );
        change.keepsakes = switch(ui, T::Keepsakes, T::KeepsakesHelp, settings.keepsakes);
        if change != SettingsChange::default() {
            self.change(change, events);
        }
        if input.offers_dances {
            let (_, load) = widgets::row(
                ui,
                view.t(T::MoreDances),
                view.t(T::MoreDancesHelp),
                80.0,
                |ui| widgets::Button::new(view.t(T::Load), Kind::Inner).sized(ui, vec2(80.0, 30.0)),
            );
            if load.clicked() {
                self.close(events);
                events.push(UiEvent::MoreDancesRequested);
            }
        }
    }

    fn name_of_figure(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let input = view.input;
        if input.current_figure.is_empty() {
            return;
        }
        let told = (input.current_figure.clone(), input.chosen_name.clone());
        if self.name_filled.as_ref() != Some(&told) {
            self.figure_name = input.chosen_name.clone().unwrap_or_default();
            self.name_filled = Some(told);
        }
        let give = vec2(104.0, 32.0);
        let mut submit = false;
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::Name), view.t(T::NameHelp));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let width = ui.available_width() - give.x - 6.0 - 20.0;
                let line = egui::Frame::new()
                    .fill(BACK)
                    .corner_radius(RADIUS)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.figure_name)
                                .id(egui::Id::unique("nudgeling-name"))
                                .frame(egui::Frame::NONE)
                                .char_limit(NAME_CHARS)
                                .desired_width(width)
                                .hint_text(egui::RichText::new(&input.own_name).color(DIM)),
                        )
                    })
                    .inner;
                // The hint is empty if the file has no name.
                ui.ctx()
                    .accesskit_node_builder(line.id, |node| node.set_label(view.t(T::Name)));
                if line.changed() {
                    self.used = Some(view.now);
                }
                submit = line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                submit |= widgets::Button::new(view.t(T::GiveName), Kind::Inner)
                    .sized(ui, give)
                    .clicked();
            });
        });
        let name = self.figure_name.trim();
        if submit && name != input.chosen_name.as_deref().unwrap_or_default() {
            events.push(UiEvent::FigureNamed(name.to_owned()));
        }
    }

    /// What it became. It cannot be chosen, only taken back.
    fn character(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let input = view.input;
        if input.character.is_empty() {
            return;
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::Character), view.t(T::CharacterHelp));
            ui.add_space(5.0);
            for line in &input.character {
                widgets::text(ui, line, TEXT, SMALL_PX + 1.0);
            }
            if input.character_changed {
                ui.add_space(5.0);
                let (words, color) = if self.asks(Sure::ResetCharacter) {
                    (T::CharacterResetSure, BAD)
                } else {
                    (T::CharacterReset, TEXT)
                };
                let size = vec2(ui.available_width(), 28.0);
                let button = widgets::Button::new(view.t(words), Kind::Inner)
                    .color(color)
                    .text_size(13.0)
                    .sized(ui, size);
                if button.clicked() && self.confirmed(Sure::ResetCharacter) {
                    events.push(UiEvent::CharacterReset);
                }
            }
        });
    }

    fn makes_room(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        const GAP: f32 = 4.0;
        let chosen = view.settings.makes_room;
        widgets::card(ui, |ui| {
            let (_, help) = text::makes_room(chosen);
            widgets::name_and_help(ui, view.t(T::MakesRoom), view.t(help));
            ui.add_space(5.0);
            let width = (ui.available_width() - 2.0 * GAP) / 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for choice in MakesRoom::ALL {
                    let (name, _) = text::makes_room(choice);
                    let button = widgets::Button::new(view.t(name), Kind::Choice)
                        .selected(chosen == choice)
                        .text_size(13.0)
                        .sized(ui, vec2(width, 28.0));
                    if button.clicked() {
                        self.change(
                            SettingsChange {
                                makes_room: Some(choice),
                                ..SettingsChange::default()
                            },
                            events,
                        );
                    }
                }
            });
        });
    }

    fn figure_voice(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        const GAP: f32 = 4.0;
        let Some(chosen) = view.settings.figure_voice else {
            return;
        };
        widgets::card(ui, |ui| {
            widgets::name_and_help(
                ui,
                view.t(T::FigureVoice),
                view.t(text::figure_voice(chosen)),
            );
            ui.add_space(5.0);
            ui.spacing_mut().item_spacing.y = GAP;
            let width = (ui.available_width() - 2.0 * GAP) / 3.0;
            for row in FigureVoice::ALL.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for &voice in row {
                        let button = widgets::Button::new(text::name_of_voice(voice), Kind::Choice)
                            .selected(chosen == voice)
                            .text_size(13.0)
                            .sized(ui, vec2(width, 28.0));
                        if button.clicked() {
                            self.change(
                                SettingsChange {
                                    figure_voice: Some(voice),
                                    ..SettingsChange::default()
                                },
                                events,
                            );
                        }
                    }
                });
            }
        });
    }

    /// The programs its models run in. Without models there are none.
    fn updates(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        if view.input.voice.is_none_or(|v| v.state == VoiceState::Off) {
            return;
        }
        let on = view.settings.looks_for_updates;
        if widgets::switch(
            ui,
            view.t(T::LooksForUpdates),
            view.t(T::LooksForUpdatesHelp),
            on,
            true,
        ) {
            self.change(
                SettingsChange {
                    looks_for_updates: Some(!on),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        let (_, look) = widgets::row(ui, view.t(T::LookNow), view.t(T::LookNowHelp), 90.0, |ui| {
            widgets::Button::new(view.t(T::LookNowDo), Kind::Inner).sized(ui, vec2(90.0, 30.0))
        });
        if look.clicked() {
            self.close(events);
            events.push(UiEvent::UpdatesRequested);
        }
    }

    /// Comes with the friendship.
    fn blossom(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let Some(worn) = view.settings.blossom else {
            return;
        };
        if widgets::switch(ui, view.t(T::Blossom), view.t(T::BlossomHelp), worn, true) {
            self.change(
                SettingsChange {
                    blossom: Some(!worn),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        let Some(chosen) = view.settings.blossom_color.filter(|_| worn) else {
            return;
        };
        widgets::row(ui, view.t(T::BlossomColor), "", 4.0 * 28.0, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for color in COLORS {
                let name = view.t(text::blossom(color));
                let dot = widgets::icon_button(ui, name, Kind::Flat, vec2(28.0, 28.0), |p, r| {
                    if color == chosen {
                        p.circle_stroke(r.center(), 11.0, Stroke::new(1.5, TEXT));
                        draw::blossom(p, r.center(), 8.0, color);
                    } else {
                        p.circle_filled(r.center(), 7.0, draw::blossom_colors(color)[0]);
                    }
                });
                if dot.clicked() {
                    self.change(
                        SettingsChange {
                            blossom_color: Some(color),
                            ..SettingsChange::default()
                        },
                        events,
                    );
                }
            }
        });
    }

    /// Comes with the friendship, one after the other.
    fn accessory(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        const GAP: f32 = 4.0;
        // The daemon counts "nothing" as one of them.
        let owned: Vec<Accessory> = view
            .input
            .accessories
            .iter()
            .copied()
            .filter(|a| *a != Accessory::None)
            .collect();
        let things = &view.input.things;
        if owned.is_empty() && things.is_empty() {
            return;
        }
        let worn = view.input.worn_thing.as_ref();
        let choose = |accessory: Accessory| {
            let is_worn = worn.is_none() && view.settings.accessory == accessory;
            (view.t(text::accessory(accessory)), is_worn, Ok(accessory))
        };
        let all: Vec<(&str, bool, Result<Accessory, &str>)> = std::iter::once(Accessory::None)
            .chain(owned.iter().copied())
            .map(choose)
            .chain(things.iter().map(|thing| {
                let is_worn = worn == Some(&thing.name);
                (thing.title.as_str(), is_worn, Err(thing.name.as_str()))
            }))
            .collect();
        widgets::card(ui, |ui| {
            let help = if owned.len() + 1 < Accessory::ALL.len() {
                T::WearsHelp
            } else {
                T::WearsAllHelp
            };
            widgets::name_and_help(ui, view.t(T::Wears), view.t(help));
            ui.add_space(5.0);
            ui.spacing_mut().item_spacing.y = GAP;
            let width = (ui.available_width() - 2.0 * GAP) / 3.0;
            for row in all.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for &(name, is_worn, what) in row {
                        let button = widgets::Button::new(name, Kind::Choice)
                            .selected(is_worn)
                            .text_size(13.0)
                            .sized(ui, vec2(width, 28.0));
                        if !button.clicked() {
                            continue;
                        }
                        match what {
                            Ok(accessory) => {
                                let change = SettingsChange {
                                    accessory: Some(accessory),
                                    ..SettingsChange::default()
                                };
                                self.change(change, events);
                            }
                            Err(thing) => events.push(UiEvent::ThingChosen(thing.to_owned())),
                        }
                    }
                });
            }
        });
    }

    /// A slider that sends once it is let go.
    fn percent(
        &mut self,
        ui: &mut egui::Ui,
        events: &mut Vec<UiEvent>,
        title: &str,
        value: u8,
        (from, to, step): (u8, u8, u8),
        set: impl Fn(&mut SettingsChange, u8),
    ) {
        let slid = widgets::slider(ui, title, value, (from, to), step);
        if let Some(value) = slid.value {
            set(&mut self.pending, value);
        }
        if slid.released {
            self.send_pending(events);
        }
    }

    pub(super) fn behaviour(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let settings = &view.settings;
        if widgets::switch(
            ui,
            view.t(T::NudgeWindows),
            view.t(T::NudgeWindowsHelp),
            settings.nudges_windows,
            true,
        ) {
            self.change(
                SettingsChange {
                    nudges_windows: Some(!settings.nudges_windows),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        if widgets::switch(
            ui,
            view.t(T::Lively),
            view.t(T::LivelyHelp),
            settings.lively,
            true,
        ) {
            self.change(
                SettingsChange {
                    lively: Some(!settings.lively),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        self.quiet_hours(ui, view);
        super::day::switches(ui, view, events);
        if widgets::switch(
            ui,
            view.t(T::RememberTalks),
            view.t(T::RememberTalksHelp),
            settings.remembers_talks,
            true,
        ) {
            self.change(
                SettingsChange {
                    remembers_talks: Some(!settings.remembers_talks),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        if widgets::link(ui, view.t(T::ShowMemories), "").clicked() {
            self.go(Page::Memories, events);
        }
        let weather = &view.input.weather;
        let place = match &weather.name {
            Some(name) => name,
            None if weather.is_located => view.t(T::Located),
            None => view.t(T::Off),
        };
        if widgets::link(ui, view.t(T::Weather), place).clicked() {
            self.go(Page::Weather, events);
        }
        let mut change = SettingsChange::default();
        let switch = |ui: &mut egui::Ui, name: T, help: T, on: bool| {
            widgets::switch(ui, view.t(name), view.t(help), on, true).then_some(!on)
        };
        change.dances_along = switch(ui, T::DanceAlong, T::DanceAlongHelp, settings.dances_along);
        change.watches_games = switch(ui, T::WatchGames, T::WatchGamesHelp, settings.watches_games);
        change.comments_games = switch(
            ui,
            T::CommentGames,
            T::CommentGamesHelp,
            settings.comments_games,
        );
        change.notices_computer = switch(
            ui,
            T::NoticeComputer,
            T::NoticeComputerHelp,
            settings.notices_computer,
        );
        change.has_visitors = switch(ui, T::Visitors, T::VisitorsHelp, settings.has_visitors);
        change.mischief = switch(ui, T::Mischief, T::MischiefHelp, settings.mischief);
        change.reads_titles = switch(ui, T::ReadTitles, T::ReadTitlesHelp, settings.reads_titles);
        change.remembers_titles = widgets::switch(
            ui,
            view.t(T::RememberTitles),
            view.t(T::RememberTitlesHelp),
            settings.remembers_titles && settings.reads_titles,
            settings.reads_titles,
        )
        .then_some(!settings.remembers_titles);
        change.looks_up = switch(ui, T::LooksUp, T::LooksUpHelp, settings.looks_up);
        change.notices_typing = switch(
            ui,
            T::NoticeTyping,
            T::NoticeTypingHelp,
            settings.notices_typing,
        );
        change.strict_needs = switch(
            ui,
            T::StrictNeeds,
            T::StrictNeedsHelp,
            settings.strict_needs,
        );
        if change != SettingsChange::default() {
            self.change(change, events);
        }
    }

    fn quiet_hours(&mut self, ui: &mut egui::Ui, view: &View<'_>) {
        let hours = view.settings.quiet_hours;
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::QuietHours), view.t(T::QuietHoursHelp));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let edges = [
                    (false, hours.from, T::FromEarlier, T::FromLater),
                    (true, hours.to, T::ToEarlier, T::ToLater),
                ];
                for (end, minutes, earlier, later) in edges {
                    if end {
                        ui.label(egui::RichText::new(view.t(T::Until)).color(DIM));
                    }
                    let mut step = 0;
                    if step_button(ui, view.t(earlier), "−") {
                        step = 23;
                    }
                    ui.allocate_ui_with_layout(
                        vec2(52.0, 28.0),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| ui.label(text::clock(view.language, minutes)),
                    );
                    if step_button(ui, view.t(later), "+") {
                        step = 1;
                    }
                    if step != 0 {
                        let moved = (minutes / 60 + step) % 24 * 60;
                        let mut next: Hours = hours;
                        if end {
                            next.to = moved;
                        } else {
                            next.from = moved;
                        }
                        self.pending.quiet_hours = Some(next);
                        self.pending_since = Some(view.now);
                        self.pauses = true;
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
    }

    pub(super) fn voice(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let voice = view.input.voice;
        let listens = voice.is_some_and(|v| v.can_listen);
        let problem = voice.and_then(|v| v.problem);
        let help = match voice.map(|v| v.state) {
            Some(VoiceState::Loading) => Some((T::ModelsLoading, DIM)),
            Some(VoiceState::Resting) => Some((T::RestingHelp, DIM)),
            Some(VoiceState::Failed) if problem == Some(VoiceProblem::NoSpeakers) => {
                Some((T::NoSpeakers, BAD))
            }
            Some(VoiceState::Failed) => Some((T::VoiceFailed, BAD)),
            Some(VoiceState::Ready) if voice.is_some_and(|v| !v.thinks) => {
                Some((T::FixedPhrasesHelp, DIM))
            }
            Some(VoiceState::Ready) => (!listens).then_some((T::NoMicrophone, DIM)),
            Some(VoiceState::Off) | None => Some((T::VoiceDisabled, DIM)),
        };
        if let Some((help, color)) = help {
            let color: Color32 = color;
            widgets::card(ui, |ui| widgets::text(ui, view.t(help), color, SMALL_PX));
        }
        if problem == Some(VoiceProblem::LittleMemory) {
            widgets::card(ui, |ui| {
                widgets::text(ui, view.t(T::LittleMemory), DIM, SMALL_PX)
            });
        }
        let settings = &view.settings;
        self.percent(
            ui,
            events,
            view.t(T::Volume),
            settings.volume,
            (0, 100, 5),
            |change, value| change.volume = Some(value),
        );
        self.device_link(ui, view, AudioUse::Output, events);
        self.figure_voice(ui, view, events);
        if view.input.voice.is_some_and(|v| v.state != VoiceState::Off) {
            self.percent(
                ui,
                events,
                view.t(T::Pace),
                settings.pace,
                (75, 130, 5),
                |change, value| change.pace = Some(value),
            );
        }
        if widgets::switch(
            ui,
            view.t(T::Foley),
            view.t(T::FoleyHelp),
            settings.foley,
            true,
        ) {
            self.change(
                SettingsChange {
                    foley: Some(!settings.foley),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        if settings.foley {
            self.percent(
                ui,
                events,
                view.t(T::FoleyVolume),
                settings.foley_volume,
                (0, 100, 5),
                |change, value| change.foley_volume = Some(value),
            );
        }
        let has_voice = view.input.voice.is_some_and(|v| v.state != VoiceState::Off);
        if widgets::switch(
            ui,
            view.t(T::Noises),
            view.t(T::NoisesHelp),
            settings.noises,
            has_voice,
        ) {
            self.change(
                SettingsChange {
                    noises: Some(!settings.noises),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        if settings.noises && has_voice {
            self.percent(
                ui,
                events,
                view.t(T::NoisesVolume),
                settings.noises_volume,
                (0, 100, 5),
                |change, value| change.noises_volume = Some(value),
            );
        }
        let mut change = SettingsChange::default();
        if widgets::switch(
            ui,
            view.t(T::Microphone),
            view.t(T::MicrophoneHelp),
            settings.microphone,
            listens,
        ) {
            change.microphone = Some(!settings.microphone);
        }
        self.device_link(ui, view, AudioUse::Input, events);
        shortcut(ui, view, KeyUse::Talk, events);
        // Without an open microphone there is nothing to switch.
        let open = listens && settings.microphone;
        if widgets::switch(
            ui,
            view.t(T::NeedsName),
            view.t(T::NeedsNameHelp),
            settings.needs_name,
            open,
        ) {
            change.needs_name = Some(!settings.needs_name);
        }
        if widgets::switch(
            ui,
            view.t(T::BargeIn),
            view.t(T::BargeInHelp),
            settings.barge_in,
            open,
        ) {
            change.barge_in = Some(!settings.barge_in);
        }
        if change != SettingsChange::default() {
            self.change(change, events);
        }
    }

    /// Leads to the speakers or microphones.
    fn device_link(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        what: AudioUse,
        events: &mut Vec<UiEvent>,
    ) {
        let Some(audio) = &view.input.audio else {
            return;
        };
        let (title, page) = match what {
            AudioUse::Output => (T::Speakers, Page::Speakers),
            AudioUse::Input => (T::MicrophoneDevice, Page::Microphones),
        };
        let now = match audio.of(what).1 {
            Some(device) => &device.name,
            None => view.t(T::DeviceOfSystem),
        };
        if widgets::link(ui, view.t(title), now).clicked() {
            self.go(page, events);
        }
    }

    pub(super) fn system(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, view.t(T::MenuLanguage), view.t(T::MenuLanguageHelp));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let width = (WIDTH - 24.0 - 6.0) / 2.0;
                for (language, name) in text::UI_LANGUAGES {
                    let button = widgets::Button::new(name, Kind::Choice)
                        .selected(view.language == language)
                        .sized(ui, vec2(width, 30.0));
                    if button.clicked() {
                        self.change(
                            SettingsChange {
                                ui_language: Some(language),
                                ..SettingsChange::default()
                            },
                            events,
                        );
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
        if let Some(on) = view.settings.starts_with_system
            && widgets::switch(
                ui,
                view.t(T::StartWithSystem),
                view.t(T::StartWithSystemHelp),
                on,
                true,
            )
        {
            self.change(
                SettingsChange {
                    starts_with_system: Some(!on),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        let lean = view.settings.lean_graphics;
        if widgets::switch(
            ui,
            view.t(T::LeanGraphics),
            view.t(T::LeanGraphicsHelp),
            lean,
            true,
        ) {
            self.change(
                SettingsChange {
                    lean_graphics: Some(!lean),
                    ..SettingsChange::default()
                },
                events,
            );
        }
        self.makes_room(ui, view, events);
        self.updates(ui, view, events);
        shortcut(ui, view, KeyUse::Layer, events);
        shortcut(ui, view, KeyUse::Hide, events);
        let (_, open) = widgets::row(
            ui,
            view.t(T::DataFolder),
            view.t(T::DataFolderHelp),
            80.0,
            |ui| widgets::Button::new(view.t(T::Open), Kind::Inner).sized(ui, vec2(80.0, 30.0)),
        );
        if open.clicked() {
            self.close(events);
            events.push(UiEvent::OpenDataFolder);
        }
        if widgets::link(ui, view.t(T::About), &view.input.version).clicked() {
            self.go(Page::About, events);
        }
    }
}

/// Speakers or microphones to choose from.
pub(super) fn devices(
    ui: &mut egui::Ui,
    view: &View<'_>,
    what: AudioUse,
    events: &mut Vec<UiEvent>,
) {
    let Some(audio) = &view.input.audio else {
        return;
    };
    let (all, chosen) = audio.of(what);
    if widgets::choice(ui, view.t(T::DeviceOfSystem), chosen.is_none()).clicked() {
        events.push(UiEvent::AudioDeviceChosen(what, None));
    }
    for device in all {
        let is_chosen = chosen.is_some_and(|c| c.id == device.id);
        if widgets::choice(ui, &device.name, is_chosen).clicked() {
            let id = Some(device.id.clone());
            events.push(UiEvent::AudioDeviceChosen(what, id));
        }
    }
    if let Some(gone) = chosen.filter(|c| all.iter().all(|d| d.id != c.id)) {
        // Chosen already, a click changes nothing.
        let _ = widgets::choice(ui, &gone.name, true);
        widgets::text(ui, view.t(T::DeviceGone), BAD, SMALL_PX);
    }
    let help = match what {
        AudioUse::Output => T::SpeakersHelp,
        AudioUse::Input => T::MicrophoneDeviceHelp,
    };
    widgets::text(ui, view.t(help), DIM, SMALL_PX);
}

/// A key that works everywhere: which one it is, and buttons to choose another
/// one or none.
fn shortcut(ui: &mut egui::Ui, view: &View<'_>, what: KeyUse, events: &mut Vec<UiEvent>) {
    let Some(shortcuts) = &view.input.shortcuts else {
        return;
    };
    let (title, help, key) = match what {
        KeyUse::Talk => (T::TalkKey, T::TalkKeyHelp, &shortcuts.talk),
        KeyUse::Layer => (T::LayerKey, T::LayerKeyHelp, &shortcuts.layer),
        KeyUse::Hide => (T::HideKey, T::HideKeyHelp, &shortcuts.hide),
    };
    let is_choosing = shortcuts.choosing == Some(what);
    let title = view.t(title);
    widgets::card(ui, |ui| {
        widgets::name_and_help(ui, title, view.t(help));
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let drop = vec2(30.0, 30.0);
            let has_drop = key.is_some() && !is_choosing;
            let room = if has_drop { drop.x + 6.0 } else { 0.0 };
            let words = match key {
                _ if is_choosing => view.t(T::PressKey),
                Some(key) => key,
                None => view.t(T::ChooseKey),
            };
            let kind = if is_choosing {
                Kind::Accent
            } else {
                Kind::Inner
            };
            let button =
                widgets::Button::new(words, kind).sized(ui, vec2(WIDTH - 24.0 - room, 30.0));
            if button.clicked() {
                events.push(if is_choosing {
                    UiEvent::KeysKept
                } else {
                    UiEvent::KeyWanted(what)
                });
            }
            if has_drop {
                let name = format!("{}: {title}", view.t(T::DropKey));
                let gone = widgets::icon_button(ui, &name, Kind::Flat, drop, |p, r| {
                    draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                });
                if gone.clicked() {
                    events.push(UiEvent::KeyDropped(what));
                }
            }
        });
        if is_choosing && shortcuts.needs_modifier {
            widgets::text(ui, view.t(T::KeyNeedsModifier), BAD, SMALL_PX);
        }
    });
}

pub(super) fn step_button(ui: &mut egui::Ui, name: &str, sign: &str) -> bool {
    widgets::icon_button(ui, name, Kind::Inner, vec2(28.0, 28.0), |p, r| {
        let stroke = Stroke::new(1.8, TEXT);
        let c = r.center();
        p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], stroke);
        if sign == "+" {
            p.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], stroke);
        }
    })
    .clicked()
}
