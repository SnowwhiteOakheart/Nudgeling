//! The panel beside the figure for everything that is more than a click in the
//! ring: album, lists, boards and the settings. The daemon keeps the settings;
//! the menu shows what it reports and sends what the user changed.

mod about;
mod album;
mod bond;
mod book;
mod day;
mod gallery;
mod games;
pub use games::{BoardScene, Pieces};
mod inspector;
mod nook;
mod notepad;
mod pages;
mod photos;
mod settings;
mod shaping;
mod side;
mod timer;
mod weather;

use std::time::Duration;

use egui::{
    Area, Context, CornerRadius, CursorIcon, Id, Key, Modifiers, Order, Pos2, Rect, Sense, Stroke,
    Vec2, pos2, vec2,
};
use nudgeling_protocol::{AudioUse, KeyUse, UiLanguage};

use crate::draw;
use crate::four::Four;
use crate::model::{Settings, SettingsChange, UiEvent, UiInput};
use crate::random::Random;
use crate::style::{self, BACK, EDGE, SIDE, TEXT};
use crate::text::T;
use crate::tictactoe::Board;
use crate::widgets::{self, Help, Kind};

pub(crate) use bond::{LOW, needs};
pub(crate) use day::modes;
use settings::devices;

const GAP: f32 = 14.0;
/// Width of the content.
const WIDTH: f32 = 330.0;
/// The settings have their areas on the left and a little more room.
const SIDE_WIDTH: f32 = 164.0;
const SPLIT: f32 = 26.0;
const SETTINGS_WIDTH: f32 = 344.0;
/// The settings keep their height, so that nothing jumps between the areas: this
/// share of the screen, but never less or more than that.
const SETTINGS_SHARE: f32 = 0.66;
const SETTINGS_HEIGHT: (f32, f32) = (440.0, 700.0);
/// The notepad needs room to write.
const NOTEPAD_WIDTH: f32 = 460.0;
const NOTEPAD_HEIGHT: f32 = 480.0;
const MARGIN: Vec2 = vec2(16.0, 14.0);
/// Most a page takes before it scrolls.
const PAGE_HEIGHT: f32 = 400.0;
/// Closes by itself this long after the pointer left it (s).
const FORGOTTEN_S: f64 = 45.0;
/// The notepad stays longer: writing needs time to think.
const NOTEPAD_FORGOTTEN_S: f64 = 900.0;
/// So does the diary, while the user reads.
const DIARY_FORGOTTEN_S: f64 = 300.0;
/// Hours are sent once the user pauses this long (s).
const PAUSE_S: f64 = 0.35;
/// A button that asks back waits this long for the second click (s).
const SURE_S: f64 = 3.0;

/// What the menu shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[allow(missing_docs)]
pub enum Page {
    #[default]
    Figure,
    Behaviour,
    Daily,
    Voice,
    Privacy,
    Speakers,
    Microphones,
    System,
    Figures,
    MoreFigures,
    /// What figure files and content folders hold.
    Inspector,
    /// Content folders, each to be switched on and off.
    Gallery,
    Wardrobe,
    Languages,
    Memories,
    /// Conversations that were kept.
    Talks,
    Board,
    Timer,
    Four,
    Album,
    Diary,
    /// Its own place and what stands there.
    Nook,
    Reminders,
    Appointments,
    Tasks,
    Notepad,
    Weather,
    About,
}

impl Page {
    /// Every page.
    pub const ALL: [Self; 28] = [
        Self::Figure,
        Self::Behaviour,
        Self::Daily,
        Self::Voice,
        Self::Privacy,
        Self::Speakers,
        Self::Microphones,
        Self::System,
        Self::Figures,
        Self::MoreFigures,
        Self::Inspector,
        Self::Gallery,
        Self::Wardrobe,
        Self::Languages,
        Self::Memories,
        Self::Talks,
        Self::Board,
        Self::Timer,
        Self::Four,
        Self::Album,
        Self::Diary,
        Self::Nook,
        Self::Reminders,
        Self::Appointments,
        Self::Tasks,
        Self::Notepad,
        Self::Weather,
        Self::About,
    ];
    /// The areas of the settings.
    const AREAS: [Self; 6] = [
        Self::Figure,
        Self::Behaviour,
        Self::Daily,
        Self::Voice,
        Self::Privacy,
        Self::System,
    ];

    /// The groups of an area of the settings, from top to bottom.
    const fn groups(self) -> &'static [T] {
        match self {
            Self::Figure => &[T::WhoItIs, T::HowItLooks, T::Extras],
            Self::Behaviour => &[T::OwnLife, T::OnTheDesktop, T::MusicAndGames],
            Self::Daily => &[T::CalmTimes, T::Breaks, T::MorningEvening, T::Hints],
            Self::Voice => &[T::Speaking, T::ListeningGroup, T::Sounds],
            Self::Privacy => &[
                T::WhatItNotices,
                T::WhatItKeeps,
                T::WhatGoesOut,
                T::OthersWatch,
                T::NoSecrets,
            ],
            Self::System => &[T::Program, T::Performance, T::Keys, T::FilesAndVersions],
            _ => &[],
        }
    }

    /// The area of the settings it belongs to; `None`: it is no setting.
    #[must_use]
    pub const fn area(self) -> Option<Self> {
        Some(match self {
            Self::Figure
            | Self::Figures
            | Self::MoreFigures
            | Self::Inspector
            | Self::Gallery
            | Self::Languages
            | Self::Wardrobe => Self::Figure,
            Self::Behaviour => Self::Behaviour,
            Self::Daily | Self::Weather => Self::Daily,
            Self::Voice | Self::Speakers | Self::Microphones => Self::Voice,
            Self::Privacy | Self::Memories | Self::Talks => Self::Privacy,
            Self::System | Self::About => Self::System,
            _ => return None,
        })
    }

    /// Where "back" leads; `None`: to the ring.
    const fn parent(self) -> Option<Self> {
        Some(match self {
            Self::Figures | Self::Languages | Self::Wardrobe | Self::Gallery => Self::Figure,
            Self::MoreFigures | Self::Inspector => Self::Figures,
            Self::Memories | Self::Talks => Self::Privacy,
            Self::Weather => Self::Daily,
            Self::Speakers | Self::Microphones => Self::Voice,
            Self::About => Self::System,
            Self::Diary | Self::Nook => Self::Album,
            _ => return None,
        })
    }

    fn title(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Figure => T::Figure.get(language),
            Self::Behaviour => T::Behaviour.get(language),
            Self::Daily => T::Daily.get(language),
            Self::Voice => T::VoiceTab.get(language),
            Self::Privacy => T::Privacy.get(language),
            Self::System => T::System.get(language),
            Self::Figures => T::ChooseFigure.get(language),
            Self::MoreFigures => T::MoreFigures.get(language),
            Self::Inspector => T::LookInside.get(language),
            Self::Gallery => T::Gallery.get(language),
            Self::Wardrobe => T::Wardrobe.get(language),
            Self::Languages => T::FigureLanguage.get(language),
            Self::Memories => T::Memories.get(language),
            Self::Talks => T::Talks.get(language),
            Self::Board => T::TicTacToe.get(language),
            Self::Timer => T::Timer.get(language),
            Self::Four => T::FourInARow.get(language),
            Self::Album => T::Album.get(language),
            Self::Diary => T::Diary.get(language),
            Self::Nook => T::Nook.get(language),
            Self::Reminders => T::Reminders.get(language),
            Self::Appointments => T::Appointments.get(language),
            Self::Tasks => T::Tasks.get(language),
            Self::Notepad => T::Notepad.get(language),
            Self::Weather => T::Weather.get(language),
            Self::Speakers => T::Speakers.get(language),
            Self::Microphones => T::MicrophoneDevice.get(language),
            Self::About => T::About.get(language),
        }
    }
}

/// What a button asks back for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sure {
    Forget(i64),
    /// A conversation, `None`: all.
    ForgetTalks(Option<i64>),
    /// Conversations are kept for fewer days: older ones go at once.
    KeepTalks(u16),
    /// The page of the diary in this place.
    TearOut(usize),
    /// The picture of the first time in this place.
    RemovePhoto(usize),
    ResetCharacter,
    FullAccess,
    /// A sheet of the notepad.
    ThrowAway(u32),
}

/// Top-left corner beside `body`, on the side with more room, inside `area`.
#[must_use]
pub fn place(size: Vec2, body: Rect, area: Rect) -> Pos2 {
    let mut at = pos2(body.right() + GAP, body.top());
    if area.right() - body.right() < body.left() - area.left() {
        at.x = body.left() - GAP - size.x;
    }
    at.clamp(area.min, (area.max - size).max(area.min))
}

/// Where the menu goes: where the user has put it, otherwise beside the figure.
/// Never beyond the screen, also not behind the taskbar.
fn corner(size: Vec2, input: &UiInput) -> Pos2 {
    let screen = input.screen;
    match input.menu_at {
        Some(at) => at.clamp(screen.min, (screen.max - size).max(screen.min)),
        None => place(size, input.body, screen),
    }
}

/// Width of everything in the panel.
const fn width(page: Page) -> f32 {
    if page.area().is_some() {
        SIDE_WIDTH + SPLIT + SETTINGS_WIDTH
    } else if matches!(page, Page::Notepad) {
        NOTEPAD_WIDTH
    } else {
        WIDTH
    }
}

/// Most height of a page with `room` left on the screen.
#[must_use]
pub fn page_height(room: f32, most: f32) -> f32 {
    most.min(room.max(80.0))
}

/// Height of the settings on a screen this high, in whole points: with a part of
/// one the panel would be moved in every frame.
fn settings_height(screen: f32) -> f32 {
    let (least, most) = SETTINGS_HEIGHT;
    (screen * SETTINGS_SHARE).clamp(least, most).round()
}

/// What one frame of a page works with.
pub(crate) struct View<'a> {
    pub(crate) input: &'a UiInput,
    /// Reported, with what the user changed on top.
    pub(crate) settings: Settings,
    pub(crate) language: UiLanguage,
    now: f64,
}

impl View<'_> {
    pub(crate) fn t(&self, text: T) -> &'static str {
        text.get(self.language)
    }

    /// Up to the line break, and the rest on a click.
    fn brief(&self, text: T) -> Help<'static> {
        match self.t(text).split_once('\n') {
            Some((first, rest)) => Help::Brief {
                first,
                rest,
                more: self.t(T::MoreAbout),
            },
            None => Help::Whole(self.t(text)),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Menu {
    open: bool,
    page: Page,
    fresh_page: bool,
    size: Option<Vec2>,
    /// Height of header and margins around the page.
    around: f32,
    /// Pages are as long as they are instead of scrolling.
    pub(crate) whole_pages: bool,
    rect: Option<Rect>,
    used: Option<f64>,
    sure: Option<(Sure, Option<f64>)>,
    /// Changed but not sent yet.
    pending: SettingsChange,
    pending_since: Option<f64>,
    /// Waits for a pause (hours), else for the slider to be let go.
    pauses: bool,
    /// Sent, and not contradicted by the daemon yet.
    sent: SettingsChange,
    reported: Settings,
    pub(crate) scene: Option<BoardScene>,
    board: games::Table<Board>,
    four: games::Table<Four>,
    new_task: String,
    pad: notepad::Pad,
    day: day::Drafts,
    /// Name of a town, for the weather.
    town: String,
    about: about::About,
    photos: photos::Photos,
    book: book::Book,
    /// What is typed as the name of the figure, and what it was filled with:
    /// file and name.
    figure_name: String,
    name_filled: Option<(String, Option<String>)>,
    shaping: shaping::Shaping,
    /// Part of the name of a figure on the internet.
    searched: String,
    /// Among the settings.
    search: side::Search,
    random: Random,
}

impl Menu {
    pub(crate) fn new() -> Self {
        Self {
            open: false,
            page: Page::Figure,
            fresh_page: false,
            size: None,
            around: 120.0,
            whole_pages: false,
            rect: None,
            used: None,
            sure: None,
            pending: SettingsChange::default(),
            pending_since: None,
            pauses: false,
            sent: SettingsChange::default(),
            reported: Settings::default(),
            scene: None,
            board: games::Table::default(),
            four: games::Table::default(),
            new_task: String::new(),
            pad: notepad::Pad::default(),
            day: day::Drafts::default(),
            town: String::new(),
            about: about::About::default(),
            photos: photos::Photos::default(),
            book: book::Book::default(),
            figure_name: String::new(),
            name_filled: None,
            shaping: shaping::Shaping::default(),
            searched: String::new(),
            search: side::Search::default(),
            random: Random::seeded(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn page(&self) -> Page {
        self.page
    }

    pub(crate) fn rect(&self) -> Option<Rect> {
        self.rect.filter(|_| self.open)
    }

    pub(crate) fn busy(&self) -> bool {
        self.open || self.pending != SettingsChange::default()
    }

    pub(crate) fn language(&self, input: &UiInput) -> UiLanguage {
        self.pending
            .ui_language
            .or(self.sent.ui_language)
            .unwrap_or(input.settings.ui_language)
    }

    /// Opens it on this page, or turns to it.
    pub(crate) fn open(&mut self, page: Page, events: &mut Vec<UiEvent>) {
        if !self.open {
            self.open = true;
            self.page = Page::default();
            self.sent = SettingsChange::default();
        }
        self.used = None;
        self.go(page, events);
    }

    /// One page up, or to the ring.
    fn back(&mut self, events: &mut Vec<UiEvent>) {
        if self.search.is_on() {
            self.search.clear();
            self.fresh_page = true;
        } else if let Some(page) = self.page.parent() {
            self.go(page, events);
        } else {
            self.close(events);
            events.push(UiEvent::RingWanted);
        }
    }

    /// What is reported, with what the user changed on top.
    pub(crate) fn view<'a>(&self, input: &'a UiInput, now: f64) -> View<'a> {
        let mut settings = input.settings.clone();
        self.sent.apply_to(&mut settings);
        self.pending.apply_to(&mut settings);
        View {
            input,
            language: settings.ui_language,
            settings,
            now,
        }
    }

    pub(crate) fn close(&mut self, events: &mut Vec<UiEvent>) {
        if !self.open {
            return;
        }
        self.send_pending(events);
        self.pad.send_now(events);
        self.pad.has_keys = false;
        self.sure = None;
        self.photos.drop_all();
        self.open = false;
        self.rect = None;
        self.searched.clear();
        self.search.clear();
        self.name_filled = None;
        events.push(UiEvent::MenuClosed);
    }

    pub(crate) fn go(&mut self, page: Page, events: &mut Vec<UiEvent>) {
        if page == Page::Memories && self.page != page {
            events.push(UiEvent::MemoriesRequested);
        }
        if page == Page::Talks && self.page != page {
            events.push(UiEvent::TalksRequested);
        }
        if page == Page::MoreFigures && self.page != page {
            events.push(UiEvent::OnlineFiguresRequested);
        }
        if page == Page::Gallery && self.page != page {
            events.push(UiEvent::PacksWanted);
        }
        if page == Page::Inspector && self.page != page {
            events.push(UiEvent::Inspect(None));
        }
        let shows_devices = matches!(page, Page::Voice | Page::Speakers | Page::Microphones);
        if shows_devices && self.page != page {
            events.push(UiEvent::AudioDevicesRequested);
        }
        if page == Page::About {
            self.about.starts();
        }
        if !matches!(page, Page::Album | Page::Diary) {
            self.photos.drop_all();
        }
        if page == Page::Diary && self.page != page {
            self.book.starts();
        }
        self.sure = None;
        self.pad.has_keys = false;
        self.search.clear();
        self.search.leaves_group();
        self.page = page;
        self.fresh_page = true;
    }

    fn send_pending(&mut self, events: &mut Vec<UiEvent>) {
        self.pending_since = None;
        self.pauses = false;
        if self.pending == SettingsChange::default() {
            return;
        }
        let change = std::mem::take(&mut self.pending);
        self.sent.merge(&change);
        events.push(UiEvent::SettingsChanged(change));
    }

    /// A change that goes out at once.
    fn change(&mut self, change: SettingsChange, events: &mut Vec<UiEvent>) {
        self.sent.merge(&change);
        events.push(UiEvent::SettingsChanged(change));
    }

    /// The first click asks, the second one within a moment does it.
    fn confirmed(&mut self, what: Sure) -> bool {
        let again = self.sure.is_some_and(|(asked, _)| asked == what);
        self.sure = (!again).then_some((what, None));
        again
    }

    fn asks(&self, what: Sure) -> bool {
        self.sure.is_some_and(|(asked, _)| asked == what)
    }

    /// Timers and what the daemon reports.
    fn tick(&mut self, ctx: &Context, input: &UiInput, now: f64, events: &mut Vec<UiEvent>) {
        self.pad.follow(ctx, input, now, events);
        if !input.connected {
            self.pending = SettingsChange::default();
            self.sent = SettingsChange::default();
            self.pending_since = None;
            self.close(events);
        }
        if input.settings != self.reported {
            self.reported = input.settings.clone();
            self.sent = SettingsChange::default();
        }
        if self.pauses {
            let left = PAUSE_S - (now - *self.pending_since.get_or_insert(now));
            if left <= 0.0 {
                self.send_pending(events);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
        }
        if let Some((_, since)) = &mut self.sure {
            let left = SURE_S - (now - *since.get_or_insert(now));
            if left <= 0.0 {
                self.sure = None;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, input: &UiInput, events: &mut Vec<UiEvent>) {
        let now = ctx.input(|i| i.time);
        self.scene = None;
        self.tick(ctx, input, now, events);
        if !self.open {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if (input.shortcuts.as_ref()).is_some_and(|s| s.choosing.is_some()) {
                events.push(UiEvent::KeysKept);
            } else if self.page == Page::Notepad && std::mem::take(&mut self.pad.has_keys) {
                // Tab belongs to the text, so this is the way out of it, which
                // egui has gone already.
            } else {
                self.back(events);
            }
            if !self.open {
                return;
            }
        }
        let pointer = ctx.pointer_latest_pos();
        if pointer.is_some_and(|p| self.rect.is_some_and(|r| r.contains(p))) {
            self.used = Some(now);
        }
        let idle = now - *self.used.get_or_insert(now);
        let patience = match self.page {
            Page::Notepad => NOTEPAD_FORGOTTEN_S,
            Page::Diary => DIARY_FORGOTTEN_S,
            _ => FORGOTTEN_S,
        };
        if idle >= patience {
            self.close(events);
            return;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(patience - idle));
        self.think(ctx, now, events);

        let view = self.view(input, now);
        if matches!(self.page, Page::Board | Page::Four) {
            self.play(ctx, &view, events);
            return;
        }
        let size = self
            .size
            .unwrap_or(vec2(width(self.page) + 2.0 * MARGIN.x, 360.0));
        let at = corner(size, input);
        let shown = Area::new(Id::unique("nudgeling-menu"))
            .order(Order::Middle)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                // The area remembers its size; a longer page may grow.
                ui.set_max_height(input.screen.height());
                if self.page == Page::Diary {
                    self.book(ui, &view, events);
                    return;
                }
                egui::Frame::new()
                    .fill(BACK)
                    .stroke(Stroke::new(1.0, EDGE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .shadow(widgets::shadow())
                    .show(ui, |ui| {
                        ui.set_width(width(self.page));
                        ui.spacing_mut().item_spacing.y = 12.0;
                        if self.page.area().is_some() {
                            self.settings(ui, &view, events);
                        } else {
                            self.content(ui, &view, events);
                        }
                    });
            });
        if !self.open {
            return;
        }
        let mut rect = shown.response.rect;
        // Placed with the size of the last frame: move what is already drawn
        // if the panel changed, or it would stick out for one frame.
        let shift = corner(rect.size(), input) - rect.min;
        if shift != Vec2::ZERO {
            let transform = egui::emath::TSTransform::from_translation(shift);
            ctx.transform_layer_shapes(shown.response.layer_id, transform);
            rect = rect.translate(shift);
            ctx.request_repaint();
        }
        if self.size != Some(rect.size()) {
            self.size = Some(rect.size());
            ctx.request_repaint();
        }
        self.rect = Some(rect);
    }

    /// The areas on the left, the open one on the right.
    fn settings(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let behind = ui.painter().add(egui::Shape::Noop);
        let rect = ui
            .horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.vertical(|ui| {
                    ui.set_width(SIDE_WIDTH);
                    self.side(ui, view, events);
                });
                ui.add_space(SPLIT);
                ui.vertical(|ui| {
                    ui.set_width(SETTINGS_WIDTH);
                    ui.spacing_mut().item_spacing = vec2(6.0, 12.0);
                    self.content(ui, view, events);
                });
            })
            .response
            .rect;
        let mut side = rect.expand2(MARGIN);
        side.max.x = rect.left() + SIDE_WIDTH + SPLIT / 2.0;
        let corners = CornerRadius {
            nw: 16,
            sw: 16,
            ..CornerRadius::ZERO
        };
        let shape = egui::epaint::RectShape::filled(side, corners, SIDE);
        ui.painter().set(behind, shape);
    }

    fn content(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let top = ui.cursor().top();
        self.header(ui, view, events);
        modes(ui, view, events);
        let above = ui.cursor().top() - top;
        self.around = above + 2.0 * MARGIN.y + 2.0;
        let page = self.page;
        let choosing = view.input.shortcuts.as_ref().and_then(|s| s.choosing);
        let is_searching = self.search.is_on();
        let is_setting = page.area().is_some();
        let chooses_here = match page {
            _ if is_searching => true,
            Page::Voice => choosing == Some(KeyUse::Talk),
            Page::System => matches!(choosing, Some(KeyUse::Layer | KeyUse::Hide)),
            _ => false,
        };
        if choosing.is_some() && !chooses_here {
            // Turned to another page: what is typed there is no choice.
            events.push(UiEvent::KeysKept);
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt((page, is_searching))
            .max_height(if self.whole_pages {
                f32::INFINITY
            } else {
                let most = match page {
                    _ if is_setting => settings_height(view.input.screen.height()),
                    Page::Notepad => NOTEPAD_HEIGHT,
                    _ => PAGE_HEIGHT,
                };
                page_height(view.input.screen.height() - self.around, most)
            })
            .auto_shrink([false, self.whole_pages || !is_setting]);
        if std::mem::take(&mut self.fresh_page) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        self.search.top = ui.cursor().top();
        self.search.group_above = None;
        scroll.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            match page {
                _ if is_searching => self.results(ui, view, events),
                Page::Figure
                | Page::Behaviour
                | Page::Daily
                | Page::Voice
                | Page::Privacy
                | Page::System => self.area(ui, view, page, events),
                Page::Speakers => devices(ui, view, AudioUse::Output, events),
                Page::Microphones => devices(ui, view, AudioUse::Input, events),
                Page::Figures => self.figures(ui, view, events),
                Page::MoreFigures => self.more_figures(ui, view, events),
                Page::Inspector => self.inspector(ui, view, events),
                Page::Gallery => self.gallery(ui, view, events),
                Page::Wardrobe => Self::wardrobe(ui, view, events),
                Page::Languages => self.languages(ui, view, events),
                Page::Memories => self.memories(ui, view, events),
                Page::Talks => self.talks(ui, view, events),
                Page::Board => {}
                Page::Timer => self.timer(ui, view, events),
                Page::Four => {}
                Page::Album => self.album(ui, view, events),
                // It is a book instead of a panel.
                Page::Diary => {}
                Page::Nook => nook::show(ui, view, events),
                Page::Reminders => self.reminders(ui, view, events),
                Page::Appointments => self.appointments(ui, view, events),
                Page::Tasks => self.tasks(ui, view, events),
                Page::Notepad => self.notepad(ui, view, events),
                Page::Weather => self.weather(ui, view, events),
                Page::About => self.about(ui, view),
            }
        });
    }

    fn header(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let button = vec2(28.0, 34.0);
        let head = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let back = widgets::icon_button(ui, view.t(T::Back), Kind::Flat, button, |p, r| {
                draw::chevron(p, r.center(), 6.0, -1.0, Stroke::new(2.0, TEXT));
            });
            if back.clicked() {
                self.back(events);
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - button.x - 8.0);
                // Level with the buttons beside it.
                ui.add_space(6.0);
                let font = style::title_font(ui.ctx());
                let title = if self.search.is_on() {
                    view.t(T::Found)
                } else {
                    self.page.title(view.language)
                };
                ui.label(egui::RichText::new(title).font(font));
            });
            let shut = widgets::icon_button(ui, view.t(T::Close), Kind::Flat, button, |p, r| {
                draw::cross(p, r.center(), 5.0, Stroke::new(1.8, TEXT));
            });
            if shut.clicked() {
                self.close(events);
            }
        });
        // Between the buttons it can be taken and moved.
        let grip = head.response.rect.shrink2(vec2(button.x + 8.0, 0.0));
        let held = ui.interact(grip, Id::unique("menu-grip"), Sense::drag());
        let color = if held.hovered() || held.dragged() {
            ui.ctx().set_cursor_icon(if held.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
            TEXT
        } else {
            TEXT.gamma_multiply(0.35)
        };
        for i in 0..6_u8 {
            let at = vec2(f32::from(i % 3) * 5.0 - 15.0, f32::from(i / 3) * 5.0 - 2.5);
            ui.painter()
                .circle_filled(grip.right_center() + at, 1.3, color);
        }
        if held.drag_started() {
            events.push(UiEvent::MenuGrabbed);
        }
        if held.drag_stopped() {
            events.push(UiEvent::MenuDropped);
        }
    }

    fn think(&mut self, ctx: &Context, now: f64, events: &mut Vec<UiEvent>) {
        for (left, event) in [
            self.board.think(now, &mut self.random),
            self.four.think(now, &mut self.random),
        ] {
            if left > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
            events.extend(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bubble::place as bubble_place;

    const AREA: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1280.0, 720.0));

    fn corners() -> [Rect; 4] {
        [(0.0, 0.0), (1160.0, 0.0), (0.0, 420.0), (1160.0, 420.0)]
            .map(|(x, y)| Rect::from_min_size(pos2(x, y), vec2(120.0, 300.0)))
    }

    #[test]
    fn menu_and_bubble_stay_inside_from_every_corner() {
        for body in corners() {
            let size = vec2(362.0, 560.0);
            let menu = Rect::from_min_size(place(size, body, AREA), size);
            assert!(AREA.contains_rect(menu), "{menu:?}");
            assert!(!menu.shrink(1.0).intersects(body), "{menu:?} {body:?}");
            let size = vec2(300.0, 90.0);
            let at = bubble_place(size, body.center_top(), body, AREA);
            assert!(AREA.contains_rect(Rect::from_min_size(at, size)));
        }
    }

    #[test]
    fn menu_stays_on_the_screen_wherever_it_is_put() {
        let size = vec2(362.0, 560.0);
        let put = |x, y| {
            let input = UiInput {
                screen: AREA,
                menu_at: Some(pos2(x, y)),
                ..UiInput::default()
            };
            corner(size, &input)
        };
        assert_eq!(put(300.0, 100.0), pos2(300.0, 100.0));
        assert_eq!(put(300.0, 650.0), pos2(300.0, 160.0), "not too low");
        assert_eq!(put(-90.0, -20.0), pos2(0.0, 0.0));
    }

    #[test]
    fn menu_takes_the_side_with_more_room() {
        let size = vec2(362.0, 400.0);
        let left = Rect::from_min_size(pos2(100.0, 300.0), vec2(100.0, 200.0));
        assert_eq!(place(size, left, AREA), pos2(214.0, 300.0));
        let right = Rect::from_min_size(pos2(1000.0, 300.0), vec2(100.0, 200.0));
        assert_eq!(place(size, right, AREA), pos2(624.0, 300.0));
    }

    #[test]
    fn pages_scroll_on_small_screens() {
        assert_eq!(page_height(1000.0, 400.0), 400.0);
        assert_eq!(page_height(250.0, 400.0), 250.0);
        assert_eq!(page_height(-5.0, 400.0), 80.0);
    }
}
