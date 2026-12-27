//! The notepad: the user and the figure write in the same text. What the user
//! types is sent in short pauses; what comes back has the figure's part in it.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::text_edit::TextEditState;
use egui::{Color32, Context, FontId, Id, Key, Stroke, vec2};
use nudgeling_protocol::{OpenSheet, SheetPart, SheetWish, StageToDaemon};

use super::{Menu, Sure, View};
use crate::draw;
use crate::model::{NotepadView, UiEvent, UiInput};
use crate::style::{ACCENT, BAD, CARD, DIM, RADIUS, SMALL_PX, TEXT, TEXT_PX, WAITING};
use crate::text::T;
use crate::widgets::{self, Kind};

/// What is typed goes out after a pause of this length, or after so long at
/// the latest (s).
const PAUSE_S: f64 = 0.4;
const LATEST_S: f64 = 3.0;
/// As much as the daemon keeps.
const MOST_CHARS: usize = 20_000;
const WISH_CHARS: usize = 600;
const TITLE_CHARS: usize = 20;
/// So long it says that the text was copied.
const COPIED_S: f64 = 1.6;
/// The text gets the height that the rows around it leave.
const ROWS: f32 = 176.0;
const LEAST_HEIGHT: f32 = 70.0;

fn text_id() -> Id {
    Id::unique("nudgeling-sheet")
}

#[derive(Debug, Default)]
pub(super) struct Pad {
    text: String,
    /// The sheet that `text` is from, and the revision it is based on.
    sheet: Option<u32>,
    revision: u64,
    /// Number of the last edit, and whether its answer is missing.
    edit: u64,
    waits: bool,
    /// Typed and not sent: since when, and when the last letter came.
    typed: Option<(f64, f64)>,
    seen: Option<Arc<NotepadView>>,
    /// What the figure changed last, in letters.
    fresh: Option<Range<usize>>,
    /// What the user marked, in letters; egui forgets it as soon as something
    /// is written into another field.
    marked: Option<Range<usize>>,
    wish: String,
    is_code: bool,
    /// Until when it says that the text was copied.
    copied: Option<f64>,
    /// The keys went into the text in the last picture. egui takes them away
    /// at Escape before anybody else hears of it.
    pub(super) has_keys: bool,
}

/// Letters from `start` to `end` of `new` are not in `old`.
fn changed(old: &str, new: &str) -> (usize, usize, usize) {
    let start = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let (before, after) = (old.chars().count(), new.chars().count());
    let most = before.min(after) - start;
    let end = (old.chars().rev().zip(new.chars().rev()))
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    (start, before - end, after - end)
}

impl Pad {
    /// Takes over what the daemon has, and sends what is typed.
    pub(super) fn follow(
        &mut self,
        ctx: &Context,
        input: &UiInput,
        now: f64,
        events: &mut Vec<UiEvent>,
    ) {
        if !input.connected {
            if std::mem::take(&mut self.waits) {
                self.typed.get_or_insert((now, now));
            }
            return;
        }
        if let Some(view) = &input.notepad
            && !self
                .seen
                .as_ref()
                .is_some_and(|seen| Arc::ptr_eq(seen, view))
        {
            self.seen = Some(Arc::clone(view));
            if let Some(open) = &view.open {
                self.take(ctx, open, events);
            }
        }
        let Some((since, last)) = self.typed else {
            return;
        };
        let left = (last + PAUSE_S - now).min(since + LATEST_S - now);
        if left <= 0.0 {
            self.send_now(events);
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
    }

    fn take(&mut self, ctx: &Context, open: &OpenSheet, events: &mut Vec<UiEvent>) {
        if self.sheet != Some(open.id) {
            // What was typed on the other one must not be lost.
            self.send_now(events);
            self.sheet = Some(open.id);
            self.waits = false;
            self.fresh = None;
            self.marked = None;
            self.wish.clear();
            self.revision = open.revision;
            self.text.clone_from(&open.text);
            // Its undo steps belong to the other text.
            TextEditState::default().store(ctx, text_id());
            return;
        }
        if self.waits && open.edit == self.edit {
            self.waits = false;
            self.revision = open.edit_revision;
        }
        if self.waits || self.typed.is_some() {
            // Comes again, together with what the user is typing.
            return;
        }
        self.revision = open.revision;
        if self.text == open.text {
            return;
        }
        let (start, old_end, new_end) = changed(&self.text, &open.text);
        self.text.clone_from(&open.text);
        // It may be another text by now.
        self.marked = None;
        self.fresh = (start < new_end).then_some(start..new_end);
        // The cursor stays at the letter where it was.
        if let Some(mut state) = TextEditState::load(ctx, text_id()) {
            if let Some(range) = state.cursor.char_range() {
                let shifted = |at: CCursor| {
                    let at = at.index.0;
                    CCursor::new(if at <= start {
                        at
                    } else if at >= old_end {
                        at - old_end + new_end
                    } else {
                        at.min(new_end)
                    })
                };
                let range = CCursorRange {
                    primary: shifted(range.primary),
                    secondary: shifted(range.secondary),
                    ..range
                };
                state.cursor.set_char_range(Some(range));
            }
            // Its steps would also take back what the figure wrote.
            state.clear_undoer();
            state.store(ctx, text_id());
        }
        ctx.request_repaint();
    }

    /// Sends what is typed, if anything is.
    pub(super) fn send_now(&mut self, events: &mut Vec<UiEvent>) {
        let (Some(_), Some(id)) = (self.typed.take(), self.sheet) else {
            return;
        };
        self.edit += 1;
        self.waits = true;
        events.push(UiEvent::Notepad(StageToDaemon::EditSheet {
            id,
            revision: self.revision,
            edit: self.edit,
            text: self.text.clone(),
        }));
    }

    /// Looks what is marked while the field has the keys.
    fn look_at_mark(&mut self, ctx: &Context) {
        if !ctx.memory(|m| m.has_focus(text_id())) {
            return;
        }
        let range = TextEditState::load(ctx, text_id()).and_then(|state| state.cursor.char_range());
        self.marked = range.and_then(|range| {
            let range = range.as_sorted_char_range();
            let end = range.end.0.min(self.text.chars().count());
            (range.start.0 < end).then_some(range.start.0..end)
        });
    }

    fn part(&self) -> Option<SheetPart> {
        let letters = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        self.marked.as_ref().map(|part| SheetPart {
            from: letters(part.start),
            to: letters(part.end),
        })
    }

    fn wants(&mut self, wish: SheetWish, events: &mut Vec<UiEvent>) {
        self.send_now(events);
        let Some(id) = self.sheet else {
            return;
        };
        let part = self.part();
        events.push(UiEvent::Notepad(StageToDaemon::WorkOnSheet {
            id,
            wish,
            part,
        }));
    }
}

/// The text with a color behind these letters.
fn layout(text: &str, font: &FontId, width: f32, behind: &[(Range<usize>, Color32)]) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let format = |background| TextFormat {
        font_id: font.clone(),
        color: TEXT,
        background,
        ..TextFormat::default()
    };
    let color = |letter: usize| {
        let found = behind.iter().find(|(range, _)| range.contains(&letter));
        found.map_or(Color32::TRANSPARENT, |(_, color)| *color)
    };
    let mut begin = (0, color(0));
    for (letter, (at, _)) in text.char_indices().enumerate() {
        let now = color(letter);
        if now != begin.1 {
            job.append(&text[begin.0..at], 0.0, format(begin.1));
            begin = (at, now);
        }
    }
    // Also an empty text needs a height.
    job.append(&text[begin.0..], 0.0, format(begin.1));
    job
}

impl Menu {
    pub(super) fn notepad(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let Some(notepad) = view.input.notepad.clone() else {
            widgets::text(ui, view.t(T::Reading), DIM, TEXT_PX);
            return;
        };
        self.sheets(ui, view, &notepad, events);
        self.sheet_text(ui, view);
        self.sheet_tools(ui, view, &notepad, events);
        self.sheet_wishes(ui, view, &notepad, events);
    }

    /// One button for each sheet.
    fn sheets(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        notepad: &NotepadView,
        events: &mut Vec<UiEvent>,
    ) {
        let add = vec2(30.0, 30.0);
        ui.horizontal(|ui| {
            let new = widgets::icon_button(ui, view.t(T::NewSheet), Kind::Accent, add, |p, r| {
                let stroke = Stroke::new(2.0, TEXT);
                let c = r.center();
                p.line_segment([c - vec2(6.0, 0.0), c + vec2(6.0, 0.0)], stroke);
                p.line_segment([c - vec2(0.0, 6.0), c + vec2(0.0, 6.0)], stroke);
            });
            if new.clicked() {
                self.pad.send_now(events);
                events.push(UiEvent::Notepad(StageToDaemon::OpenSheet { id: None }));
            }
            egui::ScrollArea::horizontal()
                .id_salt("sheets")
                .show(ui, |ui| {
                    for sheet in &notepad.sheets {
                        let is_open = self.pad.sheet == Some(sheet.id);
                        let mut title: String = sheet.title.chars().take(TITLE_CHARS).collect();
                        if title.is_empty() {
                            view.t(T::EmptySheet).clone_into(&mut title);
                        } else if title.len() < sheet.title.len() {
                            title.push('…');
                        }
                        let button = ui
                            .push_id(sheet.id, |ui| {
                                widgets::Button::new(&title, Kind::Choice)
                                    .selected(is_open)
                                    .text_size(SMALL_PX + 1.0)
                                    .show(ui)
                            })
                            .inner;
                        if button.clicked() && !is_open {
                            self.pad.send_now(events);
                            let id = Some(sheet.id);
                            events.push(UiEvent::Notepad(StageToDaemon::OpenSheet { id }));
                        }
                    }
                });
        });
    }

    fn sheet_text(&mut self, ui: &mut egui::Ui, view: &View<'_>) {
        let room = super::page_height(
            view.input.screen.height() - self.around,
            super::NOTEPAD_HEIGHT,
        );
        let height = (room - ROWS).max(LEAST_HEIGHT);
        let font = if self.pad.is_code {
            FontId::monospace(TEXT_PX - 1.0)
        } else {
            FontId::proportional(TEXT_PX + 1.0)
        };
        let is_writing = ui.memory(|m| m.has_focus(text_id()));
        let mut behind = Vec::new();
        // While it has the keys the field shows itself what is marked.
        if let Some(marked) = self.pad.marked.clone().filter(|_| !is_writing) {
            behind.push((marked, ACCENT.gamma_multiply(0.45)));
        }
        if let Some(fresh) = self.pad.fresh.clone() {
            behind.push((fresh, WAITING.gamma_multiply(0.2)));
        }
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            let job = layout(text.as_str(), &font, width, &behind);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let pad = &mut self.pad;
        let edit = egui::Frame::new()
            .fill(CARD)
            .corner_radius(RADIUS)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("sheet", pad.sheet))
                    .max_height(height)
                    .min_scrolled_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut pad.text)
                                .id(text_id())
                                .frame(egui::Frame::NONE)
                                .char_limit(MOST_CHARS)
                                .lock_focus(true)
                                .desired_width(ui.available_width())
                                .min_size(vec2(0.0, height))
                                .layouter(&mut layouter)
                                .hint_text(egui::RichText::new(view.t(T::WriteHere)).color(DIM)),
                        )
                    })
                    .inner
            })
            .inner;
        self.pad.look_at_mark(ui.ctx());
        self.pad.has_keys = edit.has_focus();
        if edit.changed() {
            let since = self.pad.typed.map_or(view.now, |(since, _)| since);
            self.pad.typed = Some((since, view.now));
            self.pad.fresh = None;
            self.used = Some(view.now);
            ui.ctx().request_repaint();
        }
    }

    /// What can be done with the sheet itself.
    fn sheet_tools(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        notepad: &NotepadView,
        events: &mut Vec<UiEvent>,
    ) {
        let small =
            |words: T| widgets::Button::new(view.t(words), Kind::Normal).text_size(SMALL_PX);
        let Some(id) = self.pad.sheet else {
            return;
        };
        let is_empty = self.pad.text.trim().is_empty();
        ui.horizontal(|ui| {
            let can_undo = notepad.can_undo && !notepad.is_writing;
            if small(T::UndoWriting).enabled(can_undo).show(ui).clicked() {
                self.pad.send_now(events);
                events.push(UiEvent::Notepad(StageToDaemon::UndoSheetWork { id }));
            }
            if notepad.is_reading {
                if small(T::StopReading).selected(true).show(ui).clicked() {
                    events.push(UiEvent::Notepad(StageToDaemon::StopReading));
                }
            } else if small(T::ReadAloud).enabled(!is_empty).show(ui).clicked() {
                self.pad.send_now(events);
                let part = self.pad.part();
                events.push(UiEvent::Notepad(StageToDaemon::ReadSheet { id, part }));
            }
            let is_copied = self.pad.copied.is_some_and(|until| view.now < until);
            let words = if is_copied { T::Copied } else { T::CopyAll };
            if small(words).enabled(!is_empty).show(ui).clicked() {
                ui.ctx().copy_text(self.pad.text.clone());
                self.pad.copied = Some(view.now + COPIED_S);
                (ui.ctx()).request_repaint_after(Duration::from_secs_f64(COPIED_S));
            }
            let code = small(T::CodeFont).selected(self.pad.is_code);
            if code.show(ui).clicked() {
                self.pad.is_code = !self.pad.is_code;
            }
            let asks = self.asks(Sure::ThrowAway(id));
            let (words, color) = if asks {
                (T::ReallyThrowAway, BAD)
            } else {
                (T::ThrowAway, TEXT)
            };
            let can_drop = !is_empty || notepad.sheets.len() > 1;
            let drop = small(words).color(color).enabled(can_drop).show(ui);
            if drop.clicked() && self.confirmed(Sure::ThrowAway(id)) {
                // Nobody needs the last letters any more.
                self.pad.typed = None;
                events.push(UiEvent::Notepad(StageToDaemon::DropSheet { id }));
            }
        });
    }

    /// What the figure is to do.
    fn sheet_wishes(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        notepad: &NotepadView,
        events: &mut Vec<UiEvent>,
    ) {
        if notepad.is_writing {
            ui.horizontal(|ui| {
                let stop = widgets::Button::new(view.t(T::StopWriting), Kind::Accent);
                if stop.show(ui).clicked() {
                    events.push(UiEvent::Notepad(StageToDaemon::StopSheetWork));
                }
                widgets::text(ui, view.t(T::WritingNow), WAITING, SMALL_PX);
            });
            return;
        }
        if !view.input.voice.is_some_and(|voice| voice.thinks) {
            widgets::text(ui, view.t(T::NotepadAlone), DIM, SMALL_PX);
            return;
        }
        let is_empty = self.pad.text.trim().is_empty();
        let mut wish = None;
        if self.pad.marked.is_some() {
            widgets::text(ui, view.t(T::OnlyMarked), DIM, SMALL_PX);
        }
        ui.horizontal(|ui| {
            for (words, what) in [
                (T::GoOnWriting, SheetWish::GoOn),
                (T::ImproveText, SheetWish::Improve),
                (T::ShortenText, SheetWish::Shorten),
            ] {
                let button = widgets::Button::new(view.t(words), Kind::Inner).enabled(!is_empty);
                if button.show(ui).clicked() {
                    wish = Some(what);
                }
            }
        });
        let send = vec2(34.0, 34.0);
        ui.horizontal(|ui| {
            let width = ui.available_width() - send.x - 6.0 - 24.0;
            let line = egui::Frame::new()
                .fill(CARD)
                .corner_radius(RADIUS)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pad.wish)
                            .id(Id::unique("nudgeling-wish"))
                            .frame(egui::Frame::NONE)
                            .char_limit(WISH_CHARS)
                            .desired_width(width)
                            .hint_text(egui::RichText::new(view.t(T::SheetWish)).color(DIM)),
                    )
                })
                .inner;
            if line.changed() {
                self.used = Some(view.now);
            }
            let mut submit = line.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let kind = if self.pad.wish.trim().is_empty() {
                Kind::Normal
            } else {
                Kind::Accent
            };
            submit |= widgets::icon_button(ui, view.t(T::TellWish), kind, send, |p, r| {
                draw::send(p, r.center(), 7.0);
            })
            .clicked();
            if submit && !self.pad.wish.trim().is_empty() {
                let words = std::mem::take(&mut self.pad.wish).trim().to_owned();
                wish = Some(SheetWish::Tell { words });
            }
        });
        if let Some(wish) = wish {
            self.pad.wants(wish, events);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_different() {
        assert_eq!(changed("abc", "abXc"), (2, 2, 3));
        assert_eq!(changed("äöü", "äü"), (1, 2, 1));
        assert_eq!(changed("aa", "aaa"), (2, 2, 3));
        assert_eq!(changed("", "neu"), (0, 0, 3));
        assert_eq!(changed("x", "x"), (1, 1, 1));
    }

    #[test]
    fn colors_lie_behind_the_right_letters() {
        let font = FontId::proportional(14.0);
        let job = layout("äbcd", &font, 100.0, &[(1..3, ACCENT)]);
        let parts: Vec<_> = (job.sections.iter())
            .map(|s| {
                (
                    s.byte_range.start.0..s.byte_range.end.0,
                    s.format.background,
                )
            })
            .collect();
        assert_eq!(
            parts,
            [
                (0..2, Color32::TRANSPARENT),
                (2..4, ACCENT),
                (4..5, Color32::TRANSPARENT)
            ]
        );
    }
}
