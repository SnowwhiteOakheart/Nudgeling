//! What belongs to the user's day: reminders, appointments, a goal for the
//! pomodoro, and when the figure is silent or discreet.

use egui::{CornerRadius, Id, Response, vec2};
use nudgeling_protocol::{StageToDaemon, Together};

use super::settings::step_button;
use super::timer::{alarms, deletable};
use super::{Menu, View};
use crate::model::{Everyday, UiEvent};
use crate::style::{CARD_PRESSED, DIM, SMALL_PX, TEXT, TEXT_PX, WAITING};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

/// Longer ones are cut by the daemon anyway.
const MOST_CHARS: usize = 120;
/// Ways to be reminded again and again (minutes).
const EVERY: [u32; 8] = [15, 30, 45, 60, 90, 120, 180, 240];
/// Lengths of an appointment (minutes).
const LENGTHS: [u32; 9] = [15, 30, 45, 60, 90, 120, 180, 240, 480];
/// Farthest day the menu offers.
const MOST_DAYS: u16 = 365;
const DAY_MIN: u16 = 24 * 60;
const GAP: f32 = 6.0;

/// What is typed and chosen, but not set yet.
#[derive(Debug)]
pub(super) struct Drafts {
    reminder: String,
    at: u16,
    /// Bit 0 = Monday.
    days: u8,
    /// Again and again instead of at a time: which one of [`EVERY`].
    every: Option<usize>,
    title: String,
    in_days: u16,
    starts: u16,
    /// Which one of [`LENGTHS`].
    length: usize,
    is_meeting: bool,
    goal: String,
}

impl Default for Drafts {
    fn default() -> Self {
        Self {
            reminder: String::new(),
            at: 9 * 60,
            days: 0,
            every: None,
            title: String::new(),
            in_days: 1,
            starts: 14 * 60,
            length: 3,
            is_meeting: false,
            goal: String::new(),
        }
    }
}

impl Menu {
    pub(super) fn reminders(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        if !view.input.alarms.is_empty() {
            widgets::card(ui, |ui| alarms(ui, view, events));
        }
        let draft = &mut self.day;
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let line = field(ui, "reminder", view.t(T::RemindOf), &mut draft.reminder);
            if line.changed() {
                self.used = Some(view.now);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                let size = vec2((ui.available_width() - GAP) / 2.0, 30.0);
                for (name, again) in [(T::AtATime, false), (T::AgainAndAgain, true)] {
                    let button = widgets::Button::new(view.t(name), Kind::Inner)
                        .selected(draft.every.is_some() == again)
                        .text_size(SMALL_PX + 1.0);
                    if button.sized(ui, size).clicked() {
                        draft.every = again.then_some(5);
                    }
                }
            });
            if let Some(every) = &mut draft.every {
                let names = (T::MoreOften, T::LessOften);
                let step = stepper(ui, view, T::HowOften, names, &text::length(EVERY[*every]));
                *every = every.saturating_add_signed(step).min(EVERY.len() - 1);
                widgets::text(ui, view.t(T::EveryHelp), DIM, SMALL_PX);
            } else {
                clock(ui, view, &mut draft.at);
                weekdays(ui, view, &mut draft.days);
                widgets::text(ui, view.t(T::EveryDaysHelp), DIM, SMALL_PX);
            }
            if add_button(ui, view.t(T::SetReminder)) {
                let is_timed = draft.every.is_none();
                events.push(UiEvent::Everyday(StageToDaemon::AddReminder {
                    text: std::mem::take(&mut draft.reminder).trim().to_owned(),
                    at_minute: is_timed.then_some(draft.at),
                    days: if is_timed { draft.days } else { 0 },
                    every_minutes: draft.every.map(|i| EVERY[i]),
                }));
            }
        });
        widgets::text(ui, view.t(T::RemindersHelp), DIM, SMALL_PX);
    }

    pub(super) fn appointments(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let ahead = &view.input.everyday.appointments;
        if ahead.is_empty() {
            widgets::text(ui, view.t(T::NoAppointments), DIM, TEXT_PX);
        } else {
            widgets::card(ui, |ui| {
                for one in ahead {
                    if deletable(ui, view.t(T::DropAppointment), &one.text) {
                        let what = StageToDaemon::CancelAppointment { id: one.id };
                        events.push(UiEvent::Everyday(what));
                    }
                }
            });
        }
        let draft = &mut self.day;
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let hint = view.t(T::NewAppointment);
            if field(ui, "appointment", hint, &mut draft.title).changed() {
                self.used = Some(view.now);
            }
            let names = (T::DayEarlier, T::DayLater);
            let day = text::day(view.language, draft.in_days);
            let step = stepper(ui, view, T::When, names, &day);
            draft.in_days = match step {
                1 => (draft.in_days + 1).min(MOST_DAYS),
                -1 => draft.in_days.saturating_sub(1),
                _ => draft.in_days,
            };
            clock(ui, view, &mut draft.starts);
            let names = (T::Shorter, T::Longer);
            let length = text::length(LENGTHS[draft.length]);
            let step = stepper(ui, view, T::HowLong, names, &length);
            draft.length = draft
                .length
                .saturating_add_signed(step)
                .min(LENGTHS.len() - 1);
        });
        let (name, help) = (view.t(T::IsMeeting), view.t(T::IsMeetingHelp));
        if widgets::switch(ui, name, help, draft.is_meeting, true) {
            draft.is_meeting = !draft.is_meeting;
        }
        if add_button(ui, view.t(T::AddAppointment)) {
            events.push(UiEvent::Everyday(StageToDaemon::AddAppointment {
                title: std::mem::take(&mut draft.title).trim().to_owned(),
                in_days: draft.in_days,
                at_minute: draft.starts,
                minutes: LENGTHS[draft.length],
                is_meeting: std::mem::take(&mut draft.is_meeting),
            }));
        }
        widgets::text(ui, view.t(T::AppointmentsHelp), DIM, SMALL_PX);
    }

    /// On and off, with a goal for the start.
    pub(super) fn pomodoro(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let running = view.input.pomodoro.as_deref();
        let help = running.unwrap_or(view.t(T::PomodoroHelp));
        let on = running.is_some();
        let switched = widgets::switch(ui, view.t(T::Pomodoro), help, on, true);
        let mut starts = switched && !on;
        if !on {
            let hint = view.t(T::PomodoroGoal);
            let line = widgets::card(ui, |ui| field(ui, "goal", hint, &mut self.day.goal)).1;
            if line.changed() {
                self.used = Some(view.now);
            }
            starts |= line.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !self.day.goal.trim().is_empty();
        }
        if starts {
            let goal = std::mem::take(&mut self.day.goal).trim().to_owned();
            events.push(if goal.is_empty() {
                UiEvent::Together(Together::Pomodoro { on: true })
            } else {
                UiEvent::Everyday(StageToDaemon::StartPomodoro { goal })
            });
        } else if switched {
            events.push(UiEvent::Together(Together::Pomodoro { on: false }));
        }
    }
}

/// On every page and below the ring: that the figure is silent or discreet, and the way out.
pub(crate) fn modes(ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
    let day = &view.input.everyday;
    if let Some(until) = &day.meeting {
        let title = format!("{} {until}", view.t(T::MeetingUntil));
        if mode(ui, &title, view.t(T::MeetingNow), view.t(T::EndMeeting)) {
            events.push(UiEvent::Everyday(StageToDaemon::EndMeeting));
        }
    }
    if day.in_public {
        let (title, help) = (view.t(T::InPublic), view.t(T::InPublicNow));
        if mode(ui, title, help, view.t(T::EndPublic)) {
            events.push(change(|day| day.in_public = Some(false)));
        }
    }
}

fn mode(ui: &mut egui::Ui, title: &str, help: &str, end: &str) -> bool {
    let button = vec2(100.0, 30.0);
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            let words = ui.available_width() - button.x - 12.0;
            ui.vertical(|ui| {
                ui.set_width(words);
                ui.spacing_mut().item_spacing.y = 1.0;
                widgets::text(ui, title, WAITING, TEXT_PX);
                widgets::text(ui, help, DIM, SMALL_PX);
            });
            widgets::Button::new(end, Kind::Inner)
                .text_size(SMALL_PX + 1.0)
                .sized(ui, button)
                .clicked()
        })
        .inner
    })
    .1
}

/// The switches of [`Everyday`] among the settings of its behavior.
pub(super) fn switches(ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
    let day: &Everyday = &view.input.everyday;
    let mut switch = |name: T, help: T, on: bool, enabled: bool| {
        widgets::switch(ui, view.t(name), view.t(help), on, enabled).then_some(!on)
    };
    let new = Changes {
        in_public: switch(T::InPublic, T::InPublicHelp, day.in_public, true),
        still_in_public: switch(
            T::StillInPublic,
            T::StillInPublicHelp,
            day.still_in_public,
            true,
        ),
        stays_on_monitor: switch(T::StayHere, T::StayHereHelp, day.stays_on_monitor, true),
        morning_summary: switch(
            T::MorningSummary,
            T::MorningSummaryHelp,
            day.morning_summary,
            true,
        ),
        evening_chat: switch(T::EveningChat, T::EveningChatHelp, day.evening_chat, true),
    };
    if new != Changes::default() {
        events.push(new.into_event());
    }
}

/// The fields of `change_everyday`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Changes {
    morning_summary: Option<bool>,
    evening_chat: Option<bool>,
    stays_on_monitor: Option<bool>,
    in_public: Option<bool>,
    still_in_public: Option<bool>,
}

impl Changes {
    fn into_event(self) -> UiEvent {
        UiEvent::Everyday(StageToDaemon::ChangeEveryday {
            morning_summary: self.morning_summary,
            evening_chat: self.evening_chat,
            stays_on_monitor: self.stays_on_monitor,
            in_public: self.in_public,
            still_in_public: self.still_in_public,
        })
    }
}

fn change(set: impl FnOnce(&mut Changes)) -> UiEvent {
    let mut changes = Changes::default();
    set(&mut changes);
    changes.into_event()
}

/// A line to write in, on a card.
fn field(ui: &mut egui::Ui, id: &str, hint: &str, words: &mut String) -> Response {
    let width = ui.available_width() - 20.0;
    egui::Frame::new()
        .fill(CARD_PRESSED)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(words)
                    .id(Id::unique(("nudgeling-day", id)))
                    .frame(egui::Frame::NONE)
                    .char_limit(MOST_CHARS)
                    .desired_width(width)
                    .hint_text(egui::RichText::new(hint).color(DIM)),
            )
        })
        .inner
}

fn add_button(ui: &mut egui::Ui, name: &str) -> bool {
    let size = vec2(ui.available_width(), 34.0);
    widgets::Button::new(name, Kind::Accent)
        .sized(ui, size)
        .clicked()
}

/// A value between two buttons, with its name on the left: -1, 0 or 1.
fn stepper(
    ui: &mut egui::Ui,
    view: &View<'_>,
    name: T,
    (less, more): (T, T),
    value: &str,
) -> isize {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        label(ui, view.t(name));
        between(ui, view, (less, more), value, 110.0)
    })
    .inner
}

fn label(ui: &mut egui::Ui, name: &str) {
    ui.allocate_ui_with_layout(
        vec2(86.0, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(86.0);
            ui.label(egui::RichText::new(name).color(DIM));
        },
    );
}

fn between(
    ui: &mut egui::Ui,
    view: &View<'_>,
    (less, more): (T, T),
    value: &str,
    width: f32,
) -> isize {
    let down = step_button(ui, view.t(less), "−");
    ui.allocate_ui_with_layout(
        vec2(width, 28.0),
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| ui.label(egui::RichText::new(value).color(TEXT)),
    );
    let up = step_button(ui, view.t(more), "+");
    isize::from(up) - isize::from(down)
}

/// A time of day, hours and minutes apart.
fn clock(ui: &mut egui::Ui, view: &View<'_>, minutes: &mut u16) {
    const STEP: u16 = 5;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        label(ui, view.t(T::AtOclock));
        let (hour, minute) = (*minutes / 60, *minutes % 60);
        let names = (T::HourEarlier, T::HourLater);
        let hours = between(ui, view, names, &format!("{hour:02}"), 28.0);
        ui.label(egui::RichText::new(":").color(DIM));
        let names = (T::MinutesEarlier, T::MinutesLater);
        let steps = between(ui, view, names, &format!("{minute:02}"), 28.0);
        for (step, by) in [(hours, 60), (steps, STEP)] {
            *minutes = match step {
                1 => (*minutes + by) % DAY_MIN,
                -1 => (*minutes + DAY_MIN - by) % DAY_MIN,
                _ => *minutes,
            };
        }
    });
}

/// Any of the seven days; none = only once.
fn weekdays(ui: &mut egui::Ui, view: &View<'_>, days: &mut u8) {
    ui.horizontal(|ui| {
        let gap = 4.0;
        ui.spacing_mut().item_spacing.x = gap;
        let size = vec2((ui.available_width() - 6.0 * gap) / 7.0, 28.0);
        for (i, (short, name)) in text::weekdays(view.language).into_iter().enumerate() {
            let bit = 1 << i;
            let on = *days & bit != 0;
            let day = widgets::Button::new(short, Kind::Inner)
                .selected(on)
                .named(name)
                .text_size(SMALL_PX);
            if day.sized(ui, size).clicked() {
                *days ^= bit;
            }
        }
    });
}
