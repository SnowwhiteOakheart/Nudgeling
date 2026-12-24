//! The games on a board: tic-tac-toe and four in a row.

use egui::{Rect, Sense, Stroke, pos2, vec2};
use nudgeling_protocol::BoardResult;

use super::{Menu, View, WIDTH};
use crate::draw;
use crate::four::{COLUMNS, Four, ROWS};
use crate::model::UiEvent;
use crate::random::Random;
use crate::style::{ACCENT_HOVER, CARD, CARD_HOVER, HEART, TEXT};
use crate::text::T;
use crate::tictactoe::{Board, Rules, Sign};
use crate::widgets::{self, Kind};

/// The figure thinks this long about its move (s).
const THINK_S: f64 = 0.7;

/// A game and whose turn it is.
#[derive(Debug, Default)]
pub(super) struct Table<R> {
    board: R,
    /// The figure started the last round.
    avatar_starts: bool,
    thinking: bool,
    since: Option<f64>,
}

impl<R: Rules + Default> Table<R> {
    /// The figure moves once it thought long enough. Returns how long that
    /// takes, and the result if the game is over now.
    pub(super) fn think(&mut self, now: f64, random: &mut Random) -> (f64, Option<BoardResult>) {
        if !self.thinking {
            return (0.0, None);
        }
        let left = THINK_S - (now - *self.since.get_or_insert(now));
        if left > 0.0 {
            return (left, None);
        }
        if let Some(field) = self.board.choose(random.unit(), random.unit()) {
            self.board.put(field, Sign::Avatar);
        }
        self.thinking = false;
        (0.0, self.board.result())
    }

    fn user_moves(&mut self, field: usize, now: f64) -> Option<BoardResult> {
        if self.thinking || !self.board.put(field, Sign::User) {
            return None;
        }
        let result = self.board.result();
        self.thinking = result.is_none();
        self.since = Some(now);
        result
    }

    fn status(&self) -> T {
        match self.board.result() {
            Some(BoardResult::UserWon) => T::UserWon,
            Some(BoardResult::AvatarWon) => T::AvatarWon,
            Some(BoardResult::Draw) => T::Draw,
            None if self.thinking => T::Thinking,
            None => T::YourTurn,
        }
    }

    /// Whose turn it is, the board and the button for the next round.
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
        draw: impl FnOnce(&mut egui::Ui, &R) -> Option<usize>,
    ) {
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.vertical_centered(|ui| ui.label(view.t(self.status())));
        if let Some(field) = draw(ui, &self.board) {
            let result = self.user_moves(field, view.now);
            events.extend(result.map(UiEvent::BoardGameOver));
            ui.ctx().request_repaint();
        }
        let again = ui.vertical_centered(|ui| {
            widgets::Button::new(view.t(T::NewRound), Kind::Normal).show(ui)
        });
        if again.inner.clicked() {
            // They take turns in starting.
            let avatar_starts = !self.avatar_starts;
            *self = Self {
                board: R::default(),
                avatar_starts,
                thinking: avatar_starts,
                since: Some(view.now),
            };
            ui.ctx().request_repaint();
        }
    }
}

const fn mark(sign: Sign) -> &'static str {
    match sign {
        Sign::Nobody => "",
        Sign::User => " ×",
        Sign::Avatar => " ○",
    }
}

impl Menu {
    pub(super) fn board(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        self.board
            .show(ui, view, events, |ui, board| nine(ui, view, board));
    }

    pub(super) fn four(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        self.four
            .show(ui, view, events, |ui, board| columns(ui, view, board));
    }
}

fn nine(ui: &mut egui::Ui, view: &View<'_>, board: &Board) -> Option<usize> {
    let (cell, gap) = (76.0, 6.0);
    let mut chosen = None;
    for row in 0..3 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space((WIDTH - 3.0 * cell - 2.0 * gap) / 2.0 - gap);
            for (field, sign) in board.fields.into_iter().enumerate().skip(row * 3).take(3) {
                let name = format!("{} {}{}", view.t(T::Field), field + 1, mark(sign));
                let size = vec2(cell, cell);
                let button =
                    widgets::icon_button(ui, &name, Kind::Normal, size, |p, r| match sign {
                        Sign::User => {
                            draw::cross(p, r.center(), 15.0, Stroke::new(4.0, ACCENT_HOVER));
                        }
                        Sign::Avatar => {
                            p.circle_stroke(r.center(), 17.0, Stroke::new(4.0, HEART));
                        }
                        Sign::Nobody => {}
                    });
                if button.clicked() {
                    chosen = Some(field);
                }
            }
        });
    }
    chosen
}

/// Every column is one button.
fn columns(ui: &mut egui::Ui, view: &View<'_>, board: &Four) -> Option<usize> {
    const CELL: f32 = 40.0;
    const GAP: f32 = 3.0;
    #[allow(clippy::cast_precision_loss)]
    let (wide, high) = (COLUMNS as f32, ROWS as f32);
    let size = vec2(CELL, CELL * high);
    let line = board.line().unwrap_or([(COLUMNS, ROWS); 4]);
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.add_space((WIDTH - wide * CELL - (wide - 1.0) * GAP) / 2.0 - GAP);
        for (number, column) in board.fields.iter().enumerate() {
            let (rect, button) = ui.allocate_exact_size(size, Sense::click());
            let signs: String = column.iter().map(|s| mark(*s)).collect();
            let name = format!("{} {}{signs}", view.t(T::Column), number + 1);
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &name)
            });
            let lit = button.hovered() || button.has_focus();
            let painter = ui.painter();
            painter.rect_filled(rect, 10.0, if lit { CARD_HOVER } else { CARD });
            let mut bottom = rect.bottom();
            for (row, sign) in column.iter().enumerate() {
                let cell = Rect::from_min_max(
                    pos2(rect.left(), bottom - CELL),
                    pos2(rect.right(), bottom),
                );
                bottom -= CELL;
                let (center, radius) = (cell.center(), CELL * 0.38);
                match sign {
                    Sign::Nobody => {
                        let hole = egui::Color32::from_black_alpha(70);
                        painter.circle_filled(center, radius, hole);
                    }
                    Sign::User => {
                        painter.circle_filled(center, radius, ACCENT_HOVER);
                        draw::cross(painter, center, 5.0, Stroke::new(2.5, TEXT));
                    }
                    Sign::Avatar => {
                        painter.circle_filled(center, radius, HEART);
                        painter.circle_stroke(center, 5.5, Stroke::new(2.5, TEXT));
                    }
                }
                if line.contains(&(number, row)) {
                    painter.circle_stroke(center, radius, Stroke::new(2.5, TEXT));
                }
            }
            if button.clicked() {
                chosen = Some(number);
            }
        }
    });
    chosen
}
