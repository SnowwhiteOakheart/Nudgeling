//! Menu beside the figure. It opens as a field to write in and nothing else;
//! below it unfolds what one can do together: feed, play. The settings are one click further, on four short pages. The daemon
//! keeps them; the menu shows what it reports and sends what the user changed.

mod about;
mod album;
mod day;
mod games;
mod home;
mod inspector;
mod pages;
mod photos;
mod settings;
mod together;
mod weather;

use std::time::Duration;

use egui::{
    Align2, Area, Context, CornerRadius, FontId, Id, Key, Modifiers, Order, Pos2, Rect, Sense,
    Stroke, Vec2, pos2, vec2,
};
use nudgeling_protocol::{AudioUse, KeyUse, UiLanguage, VoiceState};

use crate::draw;
use crate::four::Four;
use crate::model::{Settings, SettingsChange, UiEvent, UiInput, Voice};
use crate::random::Random;
use crate::style::{self, BACK, BAD, DIM, EDGE, GOOD, SMALL_PX, TEXT, WAITING};
use crate::text::{self, T};
use crate::tictactoe::Board;
use crate::widgets::{self, Kind};

use settings::devices;

const GAP: f32 = 14.0;
/// Width of the content.
const WIDTH: f32 = 330.0;
const MARGIN: Vec2 = vec2(16.0, 14.0);
/// Most a page takes before it scrolls.
const PAGE_HEIGHT: f32 = 400.0;
/// Closes by itself this long after the pointer left it (s).
const FORGOTTEN_S: f64 = 45.0;
/// Hours are sent once the user pauses this long (s).
const PAUSE_S: f64 = 0.35;
/// A button that asks back waits this long for the second click (s).
const SURE_S: f64 = 3.0;

/// What the menu shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[allow(missing_docs)]
pub enum Page {
    /// Only the text field.
    #[default]
    Talk,
    /// The text field and everything below it.
    Home,
    Figure,
    Behaviour,
    Voice,
    Speakers,
    Microphones,
    System,
    Figures,
    MoreFigures,
    /// What figure files and content folders hold.
    Inspector,
    Wardrobe,
    Languages,
    Memories,
    Board,
    Together,
    Four,
    Album,
    Diary,
    Reminders,
    Appointments,
    Tasks,
    Weather,
    About,
}

impl Page {
    /// Every page.
    pub const ALL: [Self; 24] = [
        Self::Talk,
        Self::Home,
        Self::Figure,
        Self::Behaviour,
        Self::Voice,
        Self::Speakers,
        Self::Microphones,
        Self::System,
        Self::Figures,
        Self::MoreFigures,
        Self::Inspector,
        Self::Wardrobe,
        Self::Languages,
        Self::Memories,
        Self::Board,
        Self::Together,
        Self::Four,
        Self::Album,
        Self::Diary,
        Self::Reminders,
        Self::Appointments,
        Self::Tasks,
        Self::Weather,
        Self::About,
    ];
    /// Pages of the settings with their names.
    const TABS: [(Self, T); 4] = [
        (Self::Figure, T::Figure),
        (Self::Behaviour, T::Behaviour),
        (Self::Voice, T::VoiceTab),
        (Self::System, T::System),
    ];

    fn parent(self) -> Self {
        match self {
            Self::Figures | Self::Languages | Self::Wardrobe => Self::Figure,
            Self::MoreFigures | Self::Inspector => Self::Figures,
            Self::Memories | Self::Weather => Self::Behaviour,
            Self::Speakers | Self::Microphones => Self::Voice,
            Self::About => Self::System,
            Self::Diary => Self::Album,
            Self::Four | Self::Tasks | Self::Reminders | Self::Appointments => Self::Together,
            Self::Talk | Self::Home => Self::Talk,
            _ => Self::Home,
        }
    }

    fn title(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Talk | Self::Home => "Nudgeling",
            Self::Figure | Self::Behaviour | Self::Voice | Self::System => {
                T::Settings.get(language)
            }
            Self::Figures => T::ChooseFigure.get(language),
            Self::MoreFigures => T::MoreFigures.get(language),
            Self::Inspector => T::LookInside.get(language),
            Self::Wardrobe => T::Wardrobe.get(language),
            Self::Languages => T::FigureLanguage.get(language),
            Self::Memories => T::Memories.get(language),
            Self::Board => T::TicTacToe.get(language),
            Self::Together => T::Together.get(language),
            Self::Four => T::FourInARow.get(language),
            Self::Album => T::Album.get(language),
            Self::Diary => T::Diary.get(language),
            Self::Reminders => T::Reminders.get(language),
            Self::Appointments => T::Appointments.get(language),
            Self::Tasks => T::Tasks.get(language),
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
    /// The page of the diary in this place.
    TearOut(usize),
    /// The picture of the first time in this place.
    RemovePhoto(usize),
    ResetCharacter,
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

/// Most height of a page with `room` left on the screen.
#[must_use]
pub fn page_height(room: f32) -> f32 {
    PAGE_HEIGHT.min(room.max(80.0))
}

/// What one frame of a page works with.
struct View<'a> {
    input: &'a UiInput,
    /// Reported, with what the user changed on top.
    settings: Settings,
    language: UiLanguage,
    now: f64,
}

impl View<'_> {
    fn t(&self, text: T) -> &'static str {
        text.get(self.language)
    }
}

#[derive(Debug)]
pub(crate) struct Menu {
    open: bool,
    page: Page,
    just_opened: bool,
    fresh_page: bool,
    size: Option<Vec2>,
    /// Height of header and margins around the page.
    around: f32,
    /// Pages are as long as they are instead of scrolling.
    pub(crate) whole_pages: bool,
    rect: Option<Rect>,
    typed: String,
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
    board: games::Table<Board>,
    four: games::Table<Four>,
    new_task: String,
    day: day::Drafts,
    /// Name of a town, for the weather.
    town: String,
    about: about::About,
    photos: photos::Photos,
    /// What is typed as the name of the figure, and what it was filled with:
    /// file and name.
    figure_name: String,
    name_filled: Option<(String, Option<String>)>,
    /// Part of the name of a figure on the internet.
    searched: String,
    random: Random,
}

impl Menu {
    pub(crate) fn new() -> Self {
        Self {
            open: false,
            page: Page::Talk,
            just_opened: false,
            fresh_page: false,
            size: None,
            around: 120.0,
            whole_pages: false,
            rect: None,
            typed: String::new(),
            used: None,
            sure: None,
            pending: SettingsChange::default(),
            pending_since: None,
            pauses: false,
            sent: SettingsChange::default(),
            reported: Settings::default(),
            board: games::Table::default(),
            four: games::Table::default(),
            new_task: String::new(),
            day: day::Drafts::default(),
            town: String::new(),
            about: about::About::default(),
            photos: photos::Photos::default(),
            figure_name: String::new(),
            name_filled: None,
            searched: String::new(),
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

    pub(crate) fn open(&mut self) {
        self.open = true;
        self.page = Page::Talk;
        self.fresh_page = true;
        self.just_opened = true;
        self.used = None;
        self.sure = None;
        self.sent = SettingsChange::default();
    }

    pub(crate) fn close(&mut self, events: &mut Vec<UiEvent>) {
        if !self.open {
            return;
        }
        self.send_pending(events);
        self.sure = None;
        self.photos.drop_all();
        self.open = false;
        self.rect = None;
        self.typed.clear();
        self.searched.clear();
        self.name_filled = None;
        events.push(UiEvent::MenuClosed);
    }

    pub(crate) fn go(&mut self, page: Page, events: &mut Vec<UiEvent>) {
        if page == Page::Memories && self.page != page {
            events.push(UiEvent::MemoriesRequested);
        }
        if page == Page::MoreFigures && self.page != page {
            events.push(UiEvent::OnlineFiguresRequested);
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
        if page != Page::Album {
            self.photos.drop_all();
        }
        self.sure = None;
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
        if !input.connected {
            self.pending = SettingsChange::default();
            self.sent = SettingsChange::default();
            self.pending_since = None;
            if self.page != Page::Home {
                self.go(Page::Home, events);
            }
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
        self.tick(ctx, input, now, events);
        if !self.open {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.page == Page::Talk || !input.connected {
                self.close(events);
                return;
            }
            self.go(self.page.parent(), events);
        }
        let pointer = ctx.pointer_latest_pos();
        if pointer.is_some_and(|p| self.rect.is_some_and(|r| r.contains(p))) {
            self.used = Some(now);
        }
        let idle = now - *self.used.get_or_insert(now);
        if idle >= FORGOTTEN_S {
            self.close(events);
            return;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(FORGOTTEN_S - idle));
        self.think(ctx, now, events);

        let mut settings = input.settings.clone();
        self.sent.apply_to(&mut settings);
        self.pending.apply_to(&mut settings);
        let view = View {
            input,
            language: settings.ui_language,
            settings,
            now,
        };
        let size = self.size.unwrap_or(vec2(WIDTH + 2.0 * MARGIN.x, 360.0));
        let at = place(size, input.body, input.area);
        let shown = Area::new(Id::unique("nudgeling-menu"))
            .order(Order::Middle)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                // The area remembers its size; a longer page may grow.
                ui.set_max_height(input.area.height());
                egui::Frame::new()
                    .fill(BACK)
                    .stroke(Stroke::new(1.0, EDGE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .shadow(widgets::shadow())
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        ui.spacing_mut().item_spacing.y = 12.0;
                        self.content(ui, &view, events);
                    });
            });
        if !self.open {
            return;
        }
        let mut rect = shown.response.rect;
        // Placed with the size of the last frame: move what is already drawn
        // if the panel changed, or it would stick out for one frame.
        let shift = place(rect.size(), input.body, input.area) - rect.min;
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

    fn content(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let top = ui.cursor().top();
        if matches!(self.page, Page::Talk | Page::Home) {
            if view.input.connected {
                self.talk(ui, view, events);
            }
            self.unfold(ui, view, events);
        } else {
            self.header(ui, view, events);
        }
        if view.input.connected {
            day::modes(ui, view, events);
        }
        if self.page == Page::Talk {
            return;
        }
        if Page::TABS.iter().any(|(page, _)| *page == self.page) {
            self.tabs(ui, view, events);
        }
        let above = ui.cursor().top() - top;
        self.around = above + 2.0 * MARGIN.y + 2.0;
        let page = self.page;
        let choosing = view.input.shortcuts.as_ref().and_then(|s| s.choosing);
        let chooses_here = match page {
            Page::Voice => choosing == Some(KeyUse::Talk),
            Page::System => matches!(choosing, Some(KeyUse::Layer | KeyUse::Hide)),
            _ => false,
        };
        if choosing.is_some() && !chooses_here {
            // Turned to another page: what is typed there is no choice.
            events.push(UiEvent::KeysKept);
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(page)
            .max_height(if self.whole_pages {
                f32::INFINITY
            } else {
                page_height(view.input.area.height() - self.around)
            })
            .auto_shrink([false, true]);
        if std::mem::take(&mut self.fresh_page) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            match page {
                Page::Talk => {}
                Page::Home => self.home(ui, view, events),
                Page::Figure => self.figure(ui, view, events),
                Page::Behaviour => self.behaviour(ui, view, events),
                Page::Voice => self.voice(ui, view, events),
                Page::Speakers => devices(ui, view, AudioUse::Output, events),
                Page::Microphones => devices(ui, view, AudioUse::Input, events),
                Page::System => self.system(ui, view, events),
                Page::Figures => self.figures(ui, view, events),
                Page::MoreFigures => self.more_figures(ui, view, events),
                Page::Inspector => Self::inspector(ui, view, events),
                Page::Wardrobe => Self::wardrobe(ui, view, events),
                Page::Languages => self.languages(ui, view, events),
                Page::Memories => self.memories(ui, view, events),
                Page::Board => self.board(ui, view, events),
                Page::Together => self.together(ui, view, events),
                Page::Four => self.four(ui, view, events),
                Page::Album => self.album(ui, view, events),
                Page::Diary => self.diary(ui, view, events),
                Page::Reminders => self.reminders(ui, view, events),
                Page::Appointments => self.appointments(ui, view, events),
                Page::Tasks => self.tasks(ui, view, events),
                Page::Weather => self.weather(ui, view, events),
                Page::About => self.about(ui, view),
            }
        });
    }

    fn header(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let button = vec2(28.0, 34.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let back = widgets::icon_button(ui, view.t(T::Back), Kind::Flat, button, |p, r| {
                draw::chevron(p, r.center(), 6.0, -1.0, Stroke::new(2.0, TEXT));
            });
            if back.clicked() {
                self.go(self.page.parent(), events);
            }
            ui.vertical(|ui| {
                ui.set_width(WIDTH - 2.0 * (button.x + 8.0));
                // Level with the buttons beside it.
                ui.add_space(6.0);
                let font = style::title_font(ui.ctx());
                ui.label(egui::RichText::new(self.page.title(view.language)).font(font));
            });
            let shut = widgets::icon_button(ui, view.t(T::Close), Kind::Flat, button, |p, r| {
                draw::cross(p, r.center(), 5.0, Stroke::new(1.8, TEXT));
            });
            if shut.clicked() {
                self.close(events);
            }
        });
    }

    /// Below the text field: how it is, and the button for all the rest.
    fn unfold(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let is_open = self.page == Page::Home;
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            status_line(ui, view);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let shut = vec2(26.0, 26.0);
                let shut = widgets::icon_button(ui, view.t(T::Close), Kind::Flat, shut, |p, r| {
                    draw::cross(p, r.center(), 4.0, Stroke::new(1.6, DIM));
                });
                if shut.clicked() {
                    self.close(events);
                    return;
                }
                if !view.input.connected {
                    return;
                }
                let name = view.t(if is_open { T::Less } else { T::More });
                let font = FontId::proportional(13.0);
                let words = ui
                    .painter()
                    .layout_no_wrap(name.to_owned(), font.clone(), TEXT);
                let size = vec2(words.size().x + 36.0, 26.0);
                let more = widgets::icon_button(ui, name, Kind::Flat, size, |p, r| {
                    let at = pos2(r.left() + 10.0, r.center().y);
                    p.text(at, Align2::LEFT_CENTER, name, font, TEXT);
                    let at = pos2(r.right() - 13.0, r.center().y);
                    let down = if is_open { -1.0 } else { 1.0 };
                    draw::fold(p, at, 4.0, down, Stroke::new(1.6, TEXT));
                });
                if more.clicked() {
                    self.go(if is_open { Page::Talk } else { Page::Home }, events);
                    // The user may still be writing.
                    self.just_opened = true;
                }
            });
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (page, name) in Page::TABS {
                let tab = widgets::Button::new(view.t(name), Kind::Choice)
                    .selected(self.page == page)
                    .text_size(13.0)
                    .sized(ui, vec2((WIDTH - 6.0) / 4.0, 30.0));
                if tab.clicked() {
                    self.go(page, events);
                }
            }
        });
    }

    fn think(&mut self, ctx: &Context, now: f64, events: &mut Vec<UiEvent>) {
        for (left, result) in [
            self.board.think(now, &mut self.random),
            self.four.think(now, &mut self.random),
        ] {
            if left > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
            events.extend(result.map(UiEvent::BoardGameOver));
        }
    }
}

/// Short text and color of the state of the voice.
fn describe_voice(
    connected: bool,
    voice: Option<Voice>,
    settings: &Settings,
) -> (T, egui::Color32) {
    if !connected {
        return (T::NoConnection, BAD);
    }
    match voice.map(|v| (v.state, v.can_listen)) {
        Some((VoiceState::Loading, _)) => (T::WakingUp, WAITING),
        Some((VoiceState::Resting, _)) => (T::Resting, DIM),
        Some((VoiceState::Failed, _)) => (T::VoiceMissing, BAD),
        Some((VoiceState::Ready, listens)) => {
            let text = if voice.is_some_and(|v| !v.thinks) {
                T::FixedPhrases
            } else if !listens || !settings.microphone {
                T::Ready
            } else if settings.needs_name {
                T::ListensForName
            } else {
                T::Listening
            };
            (text, GOOD)
        }
        Some((VoiceState::Off, _)) | None => (T::VoiceOff, DIM),
    }
}

fn status_line(ui: &mut egui::Ui, view: &View<'_>) {
    let (state, color) = describe_voice(view.input.connected, view.input.voice, &view.settings);
    let mut words = view.t(state).to_owned();
    if view.input.connected
        && let Some(mood) = view.input.mood
    {
        words = format!("{words} · {}", view.t(text::mood(mood)));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        ui.label(egui::RichText::new(words).size(SMALL_PX).color(DIM));
    });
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
    fn menu_takes_the_side_with_more_room() {
        let size = vec2(362.0, 400.0);
        let left = Rect::from_min_size(pos2(100.0, 300.0), vec2(100.0, 200.0));
        assert_eq!(place(size, left, AREA), pos2(214.0, 300.0));
        let right = Rect::from_min_size(pos2(1000.0, 300.0), vec2(100.0, 200.0));
        assert_eq!(place(size, right, AREA), pos2(624.0, 300.0));
    }

    #[test]
    fn pages_scroll_on_small_screens() {
        assert_eq!(page_height(1000.0), 400.0);
        assert_eq!(page_height(250.0), 250.0);
        assert_eq!(page_height(-5.0), 80.0);
    }

    #[test]
    fn voice_states() {
        let settings = Settings {
            microphone: true,
            needs_name: true,
            ..Settings::default()
        };
        let ready = Some(Voice {
            state: VoiceState::Ready,
            can_listen: true,
            thinks: true,
            problem: None,
        });
        assert_eq!(describe_voice(true, ready, &settings).0, T::ListensForName);
        let without = ready.map(|v| Voice { thinks: false, ..v });
        assert_eq!(describe_voice(true, without, &settings).0, T::FixedPhrases);
        assert_eq!(describe_voice(false, ready, &settings).0, T::NoConnection);
        assert_eq!(describe_voice(true, None, &settings).0, T::VoiceOff);
    }
}
