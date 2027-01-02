//! The six areas of the settings. Every setting first asks the search whether it
//! is shown, so that the results are the settings themselves.

use egui::{Color32, Stroke, vec2};
use nudgeling_protocol::{
    Accessory, AudioUse, BlossomColor, Ears, FigureVoice, KeyUse, MakesRoom, Secret, VoiceProblem,
    VoiceState, WebPage,
};

use super::day::{self, Changes};
use super::side::Search;
use super::{Menu, Page, Sure, View};
use crate::draw;
use crate::model::{Hours, SettingsChange, UiEvent};
use crate::sources;
use crate::style::{BACK, BAD, DIM, GOOD, RADIUS, SMALL_PX, TEXT, TEXT_PX, WAITING};
use crate::text::{self, T};
use crate::widgets::{self, Help, Kind};

/// Where the user gets a key for the web search.
const KEYS: &str = "https://dashboard.exa.ai/api-keys";
/// No key is longer.
const KEY_CHARS: usize = 200;

/// Longer ones are cut by the daemon anyway.
const NAME_CHARS: usize = 40;

const COLORS: [BlossomColor; 4] = [
    BlossomColor::Pink,
    BlossomColor::White,
    BlossomColor::Yellow,
    BlossomColor::Blue,
];

/// What the user agrees to by switching it on: all of it is always there.
const ALWAYS_WHOLE: [T; 6] = [
    T::FullAccessHelp,
    T::RememberTitlesHelp,
    T::RememberSongsHelp,
    T::CommentGamesHelp,
    T::LooksUpHelp,
    T::MischiefHelp,
];

impl Menu {
    /// What was found in all areas.
    pub(super) fn results(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        self.search.starts();
        for area in Page::AREAS {
            self.area(ui, view, area, events);
        }
        if !self.search.has_found() {
            widgets::text(ui, view.t(T::NothingFound), DIM, TEXT_PX);
        }
    }

    pub(super) fn area(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        area: Page,
        events: &mut Vec<UiEvent>,
    ) {
        match area {
            Page::Behaviour => self.behaviour(ui, view, events),
            Page::Daily => self.daily(ui, view, events),
            Page::Voice => self.voice(ui, view, events),
            Page::Privacy => self.privacy(ui, view, events),
            Page::System => self.system(ui, view, events),
            _ => self.figure(ui, view, events),
        }
    }

    // --- Kinds of settings ------------------------------------------------------------

    fn set(&mut self, events: &mut Vec<UiEvent>, set: impl FnOnce(&mut SettingsChange)) {
        let mut change = SettingsChange::default();
        set(&mut change);
        self.change(change, events);
    }

    /// True when the user switched it.
    fn switch(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        (name, help): (T, T),
        on: bool,
        enabled: bool,
    ) -> bool {
        let title = view.t(name);
        if !self.search.wants(ui, view, &[title, view.t(help)]) {
            return false;
        }
        let help = if ALWAYS_WHOLE.contains(&help) {
            Help::Whole(view.t(help))
        } else {
            view.brief(help)
        };
        widgets::switch(ui, title, help, on, enabled)
    }

    /// A switch that is nothing but one field of the settings.
    fn toggle(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        words: (T, T),
        on: bool,
        field: fn(&mut SettingsChange) -> &mut Option<bool>,
    ) {
        if self.switch(ui, view, words, on, true) {
            self.set(events, |change| *field(change) = Some(!on));
        }
    }

    /// The same for the day, which the daemon keeps apart.
    fn toggle_day(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        words: (T, T),
        on: bool,
        field: fn(&mut Changes) -> &mut Option<bool>,
    ) {
        if self.switch(ui, view, words, on, true) {
            events.push(day::change(|change| *field(change) = Some(!on)));
        }
    }

    /// A slider that sends once it is let go.
    fn percent(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        (name, value): (T, u8),
        (from, to, step): (u8, u8, u8),
        field: fn(&mut SettingsChange) -> &mut Option<u8>,
    ) {
        let title = view.t(name);
        if !self.search.wants(ui, view, &[title]) {
            return;
        }
        let slid = widgets::slider(ui, title, value, (from, to), step);
        if let Some(value) = slid.value {
            *field(&mut self.pending) = Some(value);
        }
        if slid.released {
            self.send_pending(events);
        }
    }

    /// A row that opens another page; `now` is what is chosen there.
    fn leads(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        (name, now): (T, &str),
        page: Page,
    ) {
        let title = view.t(name);
        if self.search.wants(ui, view, &[title, now]) && widgets::link(ui, title, now).clicked() {
            self.go(page, events);
        }
    }

    /// Something to do right now.
    fn deed(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        (name, help): (T, T),
        button: T,
    ) -> bool {
        const SIZE: egui::Vec2 = vec2(88.0, 30.0);
        let title = view.t(name);
        self.search.wants(ui, view, &[title, view.t(help)])
            && widgets::row(ui, title, view.brief(help), SIZE.x, |ui| {
                widgets::Button::new(view.t(button), Kind::Inner).sized(ui, SIZE)
            })
            .clicked()
    }

    // --- Figure -----------------------------------------------------------------------

    fn figure(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let (input, settings) = (view.input, &view.settings);
        self.search.group(Page::Figure, T::WhoItIs);
        let title = input
            .figures
            .iter()
            .find(|f| f.file == input.current_figure)
            .map_or(input.current_figure.as_str(), |f| &f.title);
        self.leads(ui, view, events, (T::Figure, title), Page::Figures);
        self.name_of_figure(ui, view, events);
        let spoken = text::spoken_name(settings.figure_language);
        self.leads(ui, view, events, (T::Language, spoken), Page::Languages);
        self.character(ui, view, events);

        self.search.group(Page::Figure, T::HowItLooks);
        let size = (T::Size, settings.figure_size);
        self.percent(ui, view, events, size, (60, 160, 10), |c| {
            &mut c.figure_size
        });
        if !input.wardrobe.is_empty() {
            self.leads(ui, view, events, (T::Wardrobe, ""), Page::Wardrobe);
        }
        let packs = input.gallery.iter().filter(|pack| pack.is_on).count();
        let now = packs.to_string();
        let now = if packs > 0 { now.as_str() } else { "" };
        self.leads(ui, view, events, (T::Gallery, now), Page::Gallery);
        self.accessory(ui, view, events);
        self.blossom(ui, view, events);

        self.search.group(Page::Figure, T::Extras);
        let effects = (T::ComicEffects, T::ComicEffectsHelp);
        self.toggle(ui, view, events, effects, settings.comic_effects, |c| {
            &mut c.comic_effects
        });
        let keepsakes = (T::Keepsakes, T::KeepsakesHelp);
        self.toggle(ui, view, events, keepsakes, settings.keepsakes, |c| {
            &mut c.keepsakes
        });
        let finds = (T::FindsThings, T::FindsThingsHelp);
        self.toggle(ui, view, events, finds, settings.finds, |c| &mut c.finds);
        let doll = (T::RagDoll, T::RagDollHelp);
        self.toggle(ui, view, events, doll, settings.ragdoll_falls, |c| {
            &mut c.ragdoll_falls
        });
    }

    fn name_of_figure(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let input = view.input;
        let (title, help) = (view.t(T::Name), view.brief(T::NameHelp));
        if input.current_figure.is_empty()
            || !self.search.wants(ui, view, &[title, &input.own_name])
        {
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
            widgets::name_and_help(ui, title, help);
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

    /// What it became, and the way to choose that.
    fn character(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let input = view.input;
        let title = view.t(T::Character);
        let mut words = vec![title, view.t(T::CharacterHelp)];
        words.extend(input.character.iter().map(String::as_str));
        if input.character.is_empty() || !self.search.wants(ui, view, &words) {
            return;
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.brief(T::CharacterHelp));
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
            ui.add_space(5.0);
            let words = if self.shaping.is_open {
                T::ShapeCharacterDone
            } else {
                T::ShapeCharacter
            };
            let size = vec2(ui.available_width(), 28.0);
            if widgets::Button::new(view.t(words), Kind::Inner)
                .text_size(13.0)
                .sized(ui, size)
                .clicked()
            {
                self.shaping.is_open = !self.shaping.is_open;
            }
        });
        if self.shaping.is_open {
            self.shape_character(ui, view, events);
        }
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
        let title = view.t(T::Wears);
        let mut words = vec![title];
        words.extend(owned.iter().map(|a| view.t(text::accessory(*a))));
        words.extend(things.iter().map(|thing| thing.title.as_str()));
        if !self.search.wants(ui, view, &words) {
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
            widgets::name_and_help(ui, title, view.t(help));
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
                                self.set(events, |change| change.accessory = Some(accessory));
                            }
                            Err(thing) => events.push(UiEvent::ThingChosen(thing.to_owned())),
                        }
                    }
                });
            }
        });
    }

    /// Comes with the friendship.
    fn blossom(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let Some(worn) = view.settings.blossom else {
            return;
        };
        let blossom = (T::Blossom, T::BlossomHelp);
        self.toggle(ui, view, events, blossom, worn, |c| &mut c.blossom);
        let Some(chosen) = view.settings.blossom_color.filter(|_| worn) else {
            return;
        };
        let title = view.t(T::BlossomColor);
        let mut words = vec![title];
        words.extend(COLORS.map(|color| view.t(text::blossom(color))));
        if !self.search.wants(ui, view, &words) {
            return;
        }
        widgets::row(ui, title, "", 4.0 * 28.0, |ui| {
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
                    self.set(events, |change| change.blossom_color = Some(color));
                }
            }
        });
    }

    // --- Behavior ---------------------------------------------------------------------

    fn behaviour(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let (settings, day) = (&view.settings, &view.input.everyday);
        self.search.group(Page::Behaviour, T::OwnLife);
        let lively = (T::Lively, T::LivelyHelp);
        self.toggle(ui, view, events, lively, settings.lively, |c| &mut c.lively);
        let stays = (T::StayHere, T::StayHereHelp);
        self.toggle_day(ui, view, events, stays, day.stays_on_monitor, |c| {
            &mut c.stays_on_monitor
        });
        let visitors = (T::Visitors, T::VisitorsHelp);
        self.toggle(ui, view, events, visitors, settings.has_visitors, |c| {
            &mut c.has_visitors
        });
        let needs = (T::StrictNeeds, T::StrictNeedsHelp);
        self.toggle(ui, view, events, needs, settings.strict_needs, |c| {
            &mut c.strict_needs
        });

        self.search.group(Page::Behaviour, T::OnTheDesktop);
        let nudges = (T::NudgeWindows, T::NudgeWindowsHelp);
        self.toggle(ui, view, events, nudges, settings.nudges_windows, |c| {
            &mut c.nudges_windows
        });
        let follows = (T::FollowWindows, T::FollowWindowsHelp);
        self.toggle(ui, view, events, follows, settings.follows_windows, |c| {
            &mut c.follows_windows
        });
        let shoved = (T::ShovedInFront, T::ShovedInFrontHelp);
        let on = settings.shoved_in_front;
        // Only who joins in is pushed.
        if self.switch(ui, view, shoved, on, settings.follows_windows) {
            self.set(events, |c| c.shoved_in_front = Some(!on));
        }
        let mischief = (T::Mischief, T::MischiefHelp);
        self.toggle(ui, view, events, mischief, settings.mischief, |c| {
            &mut c.mischief
        });

        self.search.group(Page::Behaviour, T::MusicAndGames);
        let dances = (T::DanceAlong, T::DanceAlongHelp);
        self.toggle(ui, view, events, dances, settings.dances_along, |c| {
            &mut c.dances_along
        });
        let watches = (T::WatchGames, T::WatchGamesHelp);
        self.toggle(ui, view, events, watches, settings.watches_games, |c| {
            &mut c.watches_games
        });
        let comments = (T::CommentGames, T::CommentGamesHelp);
        let is_full = settings.full_access == Some(true);
        let on = settings.comments_games;
        if self.switch(ui, view, comments, on || is_full, !is_full) {
            self.set(events, |c| c.comments_games = Some(!on));
        }
    }

    // --- Daily life -------------------------------------------------------------------

    fn daily(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let day = &view.input.everyday;
        self.search.group(Page::Daily, T::CalmTimes);
        self.quiet_hours(ui, view);

        self.search.group(Page::Daily, T::Breaks);
        let drink = (T::DrinkReminder, T::DrinkReminderHelp);
        let often = [0, 30, 45, 60, 90];
        self.every(ui, view, events, drink, (day.drink_minutes, often), |c| {
            &mut c.drink_minutes
        });
        let eyes = (T::EyesReminder, T::EyesReminderHelp);
        let often = [0, 20, 30, 40, 60];
        self.every(ui, view, events, eyes, (day.eyes_minutes, often), |c| {
            &mut c.eyes_minutes
        });
        let moves = (T::MovesReminder, T::MovesReminderHelp);
        let often = [0, 45, 60, 90, 120];
        self.every(ui, view, events, moves, (day.moves_minutes, often), |c| {
            &mut c.moves_minutes
        });

        self.search.group(Page::Daily, T::MorningEvening);
        let morning = (T::MorningSummary, T::MorningSummaryHelp);
        self.toggle_day(ui, view, events, morning, day.morning_summary, |c| {
            &mut c.morning_summary
        });
        self.closing(ui, view, events, day.closes_at);
        let daily = (T::DailyNew, T::DailyNewHelp);
        self.toggle(ui, view, events, daily, view.settings.daily, |c| {
            &mut c.daily
        });
        let evening = (T::EveningChat, T::EveningChatHelp);
        self.toggle_day(ui, view, events, evening, day.evening_chat, |c| {
            &mut c.evening_chat
        });

        self.search.group(Page::Daily, T::Hints);
        let weather = &view.input.weather;
        let place = match &weather.name {
            Some(name) => name,
            None if weather.is_located => view.t(T::Located),
            None => view.t(T::Off),
        };
        self.leads(ui, view, events, (T::Weather, place), Page::Weather);
        let notices = (T::NoticeComputer, T::NoticeComputerHelp);
        let on = view.settings.notices_computer;
        self.toggle(ui, view, events, notices, on, |c| &mut c.notices_computer);
        let flashing = (T::NoticeFlashing, T::NoticeFlashingHelp);
        let on = view.settings.notices_flashing;
        self.toggle(ui, view, events, flashing, on, |c| &mut c.notices_flashing);
    }

    /// After how many minutes it reminds the user of something: `now`, and what
    /// there is to choose from (0 = off).
    fn every(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        (title, help): (T, T),
        (now, often): (u16, [u16; 5]),
        field: impl Fn(&mut Changes) -> &mut Option<u16>,
    ) {
        const GAP: f32 = 4.0;
        let title = view.t(title);
        if !self.search.wants(ui, view, &[title, view.t(help)]) {
            return;
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.brief(help));
            ui.add_space(5.0);
            let count = f32::from(u8::try_from(often.len()).unwrap_or(u8::MAX));
            let width = (ui.available_width() - (count - 1.0) * GAP) / count;
            ui.push_id(title, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for minutes in often {
                        let name = match minutes {
                            0 => view.t(T::Off).to_owned(),
                            _ => minutes.to_string(),
                        };
                        let button = widgets::Button::new(&name, Kind::Choice)
                            .selected(now == minutes)
                            .text_size(13.0)
                            .sized(ui, vec2(width, 28.0));
                        if button.clicked() && now != minutes {
                            events.push(day::change(|c| *field(c) = Some(minutes)));
                        }
                    }
                });
            });
        });
    }

    /// When the user's working day ends (minute of the day, 0 = never).
    fn closing(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>, now: u16) {
        const USUAL: u16 = 17 * 60;
        const STEP: u16 = 30;
        const LAST: u16 = 24 * 60 - STEP;
        let mut next = now;
        if self.switch(ui, view, (T::Closing, T::ClosingHelp), now > 0, true) {
            next = if now > 0 { 0 } else { USUAL };
        }
        let title = view.t(T::ClosingTime);
        if now > 0 && self.search.wants(ui, view, &[title]) {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(title);
                    if step_button(ui, view.t(T::ClosingEarlier), "−") {
                        next = now.saturating_sub(STEP).max(STEP);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(52.0, 28.0),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| ui.label(text::time(now)),
                    );
                    if step_button(ui, view.t(T::ClosingLater), "+") {
                        next = (now + STEP).min(LAST);
                    }
                });
            });
        }
        if next != now {
            events.push(day::change(|c| c.closes_at = Some(next)));
        }
    }

    fn quiet_hours(&mut self, ui: &mut egui::Ui, view: &View<'_>) {
        let hours = view.settings.quiet_hours;
        let (title, help) = (view.t(T::QuietHours), T::QuietHoursHelp);
        if !self.search.wants(ui, view, &[title, view.t(help)]) {
            return;
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.brief(help));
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

    // --- Voice and sound --------------------------------------------------------------

    fn voice(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let settings = &view.settings;
        let listens = view.input.voice.is_some_and(|v| v.can_listen);
        let speaks = view.input.voice.is_some_and(|v| v.state != VoiceState::Off);
        if !self.search.is_on() {
            state_of_voice(ui, view);
        }
        self.search.group(Page::Voice, T::Speaking);
        let volume = (T::Volume, settings.volume);
        self.percent(ui, view, events, volume, (0, 100, 5), |c| &mut c.volume);
        self.device_link(ui, view, AudioUse::Output, events);
        self.figure_voice(ui, view, events);
        if speaks {
            let pace = (T::Pace, settings.pace);
            self.percent(ui, view, events, pace, (75, 130, 5), |c| &mut c.pace);
        }

        self.search.group(Page::Voice, T::ListeningGroup);
        let microphone = (T::Microphone, T::MicrophoneHelp);
        if self.switch(ui, view, microphone, settings.microphone, listens) {
            self.set(events, |c| c.microphone = Some(!settings.microphone));
        }
        self.device_link(ui, view, AudioUse::Input, events);
        if let Some(raw) = settings.raw_microphone {
            let words = (T::RawMicrophone, T::RawMicrophoneHelp);
            if self.switch(ui, view, words, raw, listens && settings.microphone) {
                self.set(events, |c| c.raw_microphone = Some(!raw));
            }
        }
        if speaks {
            let of = (T::Ears, settings.ears);
            self.one_of_three(ui, view, events, of, Ears::ALL, text::ears, |c| &mut c.ears);
        }
        shortcut(&mut self.search, ui, view, KeyUse::Talk, events);
        // Without an open microphone there is nothing to switch.
        let open = listens && settings.microphone;
        let name = (T::NeedsName, T::NeedsNameHelp);
        if self.switch(ui, view, name, settings.needs_name, open) {
            self.set(events, |c| c.needs_name = Some(!settings.needs_name));
        }
        let barge_in = (T::BargeIn, T::BargeInHelp);
        if self.switch(ui, view, barge_in, settings.barge_in, open) {
            self.set(events, |c| c.barge_in = Some(!settings.barge_in));
        }

        self.search.group(Page::Voice, T::Sounds);
        let foley = (T::Foley, T::FoleyHelp);
        self.toggle(ui, view, events, foley, settings.foley, |c| &mut c.foley);
        if settings.foley {
            let volume = (T::FoleyVolume, settings.foley_volume);
            self.percent(ui, view, events, volume, (0, 100, 5), |c| {
                &mut c.foley_volume
            });
        }
        let noises = (T::Noises, T::NoisesHelp);
        if self.switch(ui, view, noises, settings.noises, speaks) {
            self.set(events, |c| c.noises = Some(!settings.noises));
        }
        if settings.noises && speaks {
            let volume = (T::NoisesVolume, settings.noises_volume);
            self.percent(ui, view, events, volume, (0, 100, 5), |c| {
                &mut c.noises_volume
            });
        }
    }

    fn figure_voice(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        const GAP: f32 = 4.0;
        let Some(chosen) = view.settings.figure_voice else {
            return;
        };
        let title = view.t(T::FigureVoice);
        let mut words = vec![title];
        words.extend(FigureVoice::ALL.map(text::name_of_voice));
        if !self.search.wants(ui, view, &words) {
            return;
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.t(text::figure_voice(chosen)));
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
                            self.set(events, |change| change.figure_voice = Some(voice));
                        }
                    }
                });
            }
        });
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
        self.leads(ui, view, events, (title, now), page);
    }

    // --- Privacy ----------------------------------------------------------------------

    /// Everything it notices, remembers or sends to the internet by itself.
    fn privacy(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let (settings, day) = (&view.settings, &view.input.everyday);
        self.search.group(Page::Privacy, T::WhatItNotices);
        let reads = settings.reads_titles;
        let titles = (T::ReadTitles, T::ReadTitlesHelp);
        if self.switch(ui, view, titles, reads, true) {
            self.set(events, |c| c.reads_titles = Some(!reads));
        }
        let typing = (T::NoticeTyping, T::NoticeTypingHelp);
        let notices = settings.notices_typing;
        if self.switch(ui, view, typing, notices, true) {
            self.set(events, |c| c.notices_typing = Some(!notices));
        }

        self.search.group(Page::Privacy, T::WhatItKeeps);
        let keeps = settings.remembers_titles;
        let titles = (T::RememberTitles, T::RememberTitlesHelp);
        if self.switch(ui, view, titles, keeps && reads, reads) {
            self.set(events, |c| c.remembers_titles = Some(!keeps));
        }
        let counts = settings.remembers_songs;
        let songs = (T::RememberSongs, T::RememberSongsHelp);
        if self.switch(ui, view, songs, counts && reads, reads) {
            self.set(events, |c| c.remembers_songs = Some(!counts));
        }
        let talks = (T::RememberTalks, T::RememberTalksHelp);
        self.toggle(ui, view, events, talks, settings.remembers_talks, |c| {
            &mut c.remembers_talks
        });
        self.leads(ui, view, events, (T::ShowMemories, ""), Page::Memories);
        self.keeps_talks(ui, view, events);
        self.leads(ui, view, events, (T::ShowTalks, ""), Page::Talks);

        self.search.group(Page::Privacy, T::WhatGoesOut);
        let looks_up = (T::LooksUp, T::LooksUpHelp);
        self.toggle(ui, view, events, looks_up, settings.looks_up, |c| {
            &mut c.looks_up
        });
        self.search_key(ui, view, events);

        self.search.group(Page::Privacy, T::OthersWatch);
        let public = (T::InPublic, T::InPublicHelp);
        self.toggle_day(ui, view, events, public, day.in_public, |c| {
            &mut c.in_public
        });
        let still = (T::StillInPublic, T::StillInPublicHelp);
        self.toggle_day(ui, view, events, still, day.still_in_public, |c| {
            &mut c.still_in_public
        });

        self.search.group(Page::Privacy, T::NoSecrets);
        self.full_access(ui, view, events);
    }

    /// A field for the user's own key of the web search, or that there is one.
    fn search_key(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let (title, help) = (view.t(T::SearchKey), view.t(T::SearchKeyHelp));
        if !self.search.wants(ui, view, &[title, help, "Exa", "API"]) {
            return;
        }
        let access = view.input.search;
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.brief(T::SearchKeyHelp));
            ui.add_space(5.0);
            let size = vec2(92.0, 32.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let width = ui.available_width() - size.x - 6.0;
                if access.has_key {
                    let (place, _) =
                        ui.allocate_exact_size(vec2(width, size.y), egui::Sense::hover());
                    let words = egui::RichText::new(view.t(T::SearchKeyThere)).size(TEXT_PX);
                    let words = egui::Label::new(words.color(GOOD));
                    let layout = egui::Layout::left_to_right(egui::Align::Center);
                    let place = egui::UiBuilder::new().max_rect(place).layout(layout);
                    ui.scope_builder(place, |ui| ui.add(words));
                    let drop = widgets::Button::new(view.t(T::SearchKeyRemove), Kind::Inner)
                        .named(view.t(T::SearchKeyDrop));
                    if drop.sized(ui, size).clicked() {
                        events.push(UiEvent::SearchKeyGiven(Secret::default()));
                    }
                    return;
                }
                let line = egui::Frame::new()
                    .fill(BACK)
                    .corner_radius(RADIUS)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search_key.0)
                                .id(egui::Id::unique("nudgeling-search-key"))
                                .frame(egui::Frame::NONE)
                                .password(true)
                                .char_limit(KEY_CHARS)
                                .desired_width(width - 20.0)
                                .hint_text(
                                    egui::RichText::new(view.t(T::SearchKeyHint)).color(DIM),
                                ),
                        )
                    })
                    .inner;
                if line.changed() {
                    self.used = Some(view.now);
                }
                let mut submit = line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                submit |= widgets::Button::new(view.t(T::SearchKeySave), Kind::Accent)
                    .sized(ui, size)
                    .clicked();
                if submit && !self.search_key.0.trim().is_empty() {
                    let key = std::mem::take(&mut self.search_key);
                    events.push(UiEvent::SearchKeyGiven(key));
                }
            });
            if let Some(problem) = access.problem {
                ui.add_space(4.0);
                widgets::text(
                    ui,
                    view.t(sources::problem_text(problem)),
                    WAITING,
                    SMALL_PX,
                );
            }
            if !access.has_key {
                ui.add_space(4.0);
                let width = ui.available_width();
                let get = widgets::Button::new(view.t(T::SearchKeyGet), Kind::Inner);
                if get.sized(ui, vec2(width, 30.0)).clicked() {
                    events.push(UiEvent::SourceWanted(WebPage {
                        title: String::new(),
                        url: KEYS.into(),
                    }));
                }
            }
        });
    }

    /// For how many days whole conversations are kept. Fewer only with a second
    /// click: what is older is deleted at once.
    fn keeps_talks(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        const GAP: f32 = 4.0;
        const DAYS: [(u16, &str); 5] = [(0, ""), (7, "7"), (30, "30"), (90, "90"), (365, "365")];
        let (title, help) = (view.t(T::KeepTalks), view.t(T::KeepTalksHelp));
        if !self.search.wants(ui, view, &[title, help]) {
            return;
        }
        let now = view.settings.kept_talk_days;
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.brief(T::KeepTalksHelp));
            ui.add_space(5.0);
            let count = f32::from(u8::try_from(DAYS.len()).unwrap_or(u8::MAX));
            let width = (ui.available_width() - (count - 1.0) * GAP) / count;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (days, name) in DAYS {
                    let name = if days == 0 { view.t(T::Off) } else { name };
                    let button = widgets::Button::new(name, Kind::Choice)
                        .selected(now == days)
                        .text_size(13.0)
                        .sized(ui, vec2(width, 28.0));
                    if button.clicked()
                        && now != days
                        && (days > now || self.confirmed(Sure::KeepTalks(days)))
                    {
                        self.set(events, |change| change.kept_talk_days = Some(days));
                    }
                }
            });
            if DAYS
                .iter()
                .any(|(days, _)| self.asks(Sure::KeepTalks(*days)))
            {
                ui.add_space(4.0);
                widgets::text(ui, view.t(T::KeepTalksSure), BAD, SMALL_PX);
            }
        });
    }

    /// Switches everything off that keeps it from seeing. On only with a second
    /// click, off at once.
    fn full_access(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let now = view.settings.full_access;
        let on = now == Some(true);
        let words = (T::FullAccess, T::FullAccessHelp);
        if self.switch(ui, view, words, on, now.is_some()) {
            if on {
                self.set(events, |c| c.full_access = Some(false));
            } else {
                self.confirmed(Sure::FullAccess);
            }
        }
        if now.is_none() {
            if self.search.wants(
                ui,
                view,
                &[view.t(T::FullAccess), view.t(T::FullAccessHelp)],
            ) {
                widgets::text(ui, view.t(T::FullAccessOnlyHere), WAITING, SMALL_PX);
            }
        } else if self.asks(Sure::FullAccess) {
            let size = vec2(ui.available_width(), 32.0);
            let button = widgets::Button::new(view.t(T::FullAccessSure), Kind::Normal)
                .color(BAD)
                .sized(ui, size);
            if button.clicked() && self.confirmed(Sure::FullAccess) {
                self.set(events, |c| c.full_access = Some(true));
            }
        }
    }

    // --- System -----------------------------------------------------------------------

    fn system(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let settings = &view.settings;
        self.search.group(Page::System, T::Program);
        self.menu_language(ui, view, events);
        if let Some(on) = settings.starts_with_system {
            let starts = (T::StartWithSystem, T::StartWithSystemHelp);
            self.toggle(ui, view, events, starts, on, |c| &mut c.starts_with_system);
        }

        self.search.group(Page::System, T::Performance);
        let lean = (T::LeanGraphics, T::LeanGraphicsHelp);
        self.toggle(ui, view, events, lean, settings.lean_graphics, |c| {
            &mut c.lean_graphics
        });
        let room = (T::MakesRoom, settings.makes_room);
        self.one_of_three(
            ui,
            view,
            events,
            room,
            MakesRoom::ALL,
            text::makes_room,
            |c| &mut c.makes_room,
        );

        self.search.group(Page::System, T::Keys);
        shortcut(&mut self.search, ui, view, KeyUse::Layer, events);
        shortcut(&mut self.search, ui, view, KeyUse::Hide, events);

        self.search.group(Page::System, T::FilesAndVersions);
        if view.input.is_from_store {
            if self.deed(ui, view, (T::Report, T::ReportHelp), T::ReportDo) {
                self.close(events);
                events.push(UiEvent::ReportWanted);
            }
        } else {
            let looks = (T::LooksForUpdates, T::LooksForUpdatesHelp);
            self.toggle(ui, view, events, looks, settings.looks_for_updates, |c| {
                &mut c.looks_for_updates
            });
            if self.deed(ui, view, (T::LookNow, T::LookNowHelp), T::LookNowDo) {
                self.close(events);
                events.push(UiEvent::UpdatesRequested);
            }
        }
        if self.deed(ui, view, (T::DataFolder, T::DataFolderHelp), T::Open) {
            self.close(events);
            events.push(UiEvent::OpenDataFolder);
        }
        let version = (T::About, view.input.version.as_str());
        self.leads(ui, view, events, version, Page::About);
    }

    /// A card with three choices; the help is that of the chosen one.
    #[allow(clippy::too_many_arguments)]
    fn one_of_three<C: Copy + PartialEq>(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        (title, chosen): (T, C),
        choices: [C; 3],
        words_of: impl Fn(C) -> (T, T),
        field: fn(&mut SettingsChange) -> &mut Option<C>,
    ) {
        const GAP: f32 = 4.0;
        let title = view.t(title);
        let mut words = vec![title];
        for choice in choices {
            let (name, help) = words_of(choice);
            words.extend([view.t(name), view.t(help)]);
        }
        if !self.search.wants(ui, view, &words) {
            return;
        }
        widgets::card(ui, |ui| {
            let (_, help) = words_of(chosen);
            widgets::name_and_help(ui, title, view.brief(help));
            ui.add_space(5.0);
            let width = (ui.available_width() - 2.0 * GAP) / 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for choice in choices {
                    let (name, _) = words_of(choice);
                    let button = widgets::Button::new(view.t(name), Kind::Choice)
                        .selected(chosen == choice)
                        .text_size(13.0)
                        .sized(ui, vec2(width, 28.0));
                    if button.clicked() {
                        self.set(events, |change| *field(change) = Some(choice));
                    }
                }
            });
        });
    }

    fn menu_language(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let title = view.t(T::MenuLanguage);
        let mut words = vec![title, view.t(T::MenuLanguageHelp)];
        words.extend(text::UI_LANGUAGES.map(|(_, name)| name));
        if !self.search.wants(ui, view, &words) {
            return;
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.t(T::MenuLanguageHelp));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let width = (ui.available_width() - 12.0) / 3.0;
                for (language, name) in text::UI_LANGUAGES {
                    let button = widgets::Button::new(name, Kind::Choice)
                        .selected(view.language == language)
                        .sized(ui, vec2(width, 30.0));
                    if button.clicked() {
                        self.set(events, |change| change.ui_language = Some(language));
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
    }
}

/// What keeps it from speaking or listening, if something does.
fn state_of_voice(ui: &mut egui::Ui, view: &View<'_>) {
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
            widgets::text(ui, view.t(T::LittleMemory), DIM, SMALL_PX);
        });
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
fn shortcut(
    search: &mut Search,
    ui: &mut egui::Ui,
    view: &View<'_>,
    what: KeyUse,
    events: &mut Vec<UiEvent>,
) {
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
    if !search.wants(ui, view, &[title, view.t(help)]) {
        return;
    }
    widgets::card(ui, |ui| {
        widgets::name_and_help(ui, title, view.brief(help));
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
            let size = vec2(ui.available_width() - room, 30.0);
            let button = widgets::Button::new(words, kind).sized(ui, size);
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
