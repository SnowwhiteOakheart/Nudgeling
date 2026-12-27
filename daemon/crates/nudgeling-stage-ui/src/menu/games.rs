//! The games on a board: tic-tac-toe and four in a row.

use egui::{Rect, Sense, pos2, vec2};
use nudgeling_protocol::BoardResult;

use super::{Menu, View};

use crate::four::{COLUMNS, ROWS};
use crate::model::UiEvent;
use crate::random::Random;
use crate::style::{BACK, EDGE};
use crate::text::T;
use crate::widgets::{self, Kind};
use nudgeling_games::{Rules, Sign, moment};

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
    last: Option<(usize, f64)>,
}

impl<R: Rules + Default> Table<R> {
    /// The figure moves once it thought long enough. Returns how long that
    /// takes, and what there is to tell about it.
    pub(super) fn think(&mut self, now: f64, random: &mut Random) -> (f64, Option<UiEvent>) {
        if !self.thinking {
            return (0.0, None);
        }
        let left = THINK_S - (now - *self.since.get_or_insert(now));
        if left > 0.0 {
            return (left, None);
        }
        let before = self.board.clone();
        if let Some(field) = self.board.choose(random.unit(), random.unit()) {
            self.board.put(field, Sign::Avatar);
            self.last = Some((field, now));
        }
        self.thinking = false;
        (0.0, self.tells(&before, Sign::Avatar))
    }

    /// The game is over, or how the move was that `who` just made.
    fn tells(&self, before: &R, who: Sign) -> Option<UiEvent> {
        let over = self.board.result().map(UiEvent::BoardGameOver);
        over.or_else(|| {
            let moment = moment(before, &self.board, who)?;
            let by_user = who == Sign::User;
            Some(UiEvent::BoardMoved { moment, by_user })
        })
    }

    fn user_moves(&mut self, field: usize, now: f64) -> Option<UiEvent> {
        let before = self.board.clone();
        if self.last.is_some_and(|(_, t)| now - t < PLAY)
            || self.thinking
            || !self.board.put(field, Sign::User)
        {
            return None;
        }
        self.last = Some((field, now));
        self.thinking = self.board.result().is_none();
        self.since = Some(now);
        self.tells(&before, Sign::User)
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

    fn motion(&self, now: f64) -> Option<(usize, f32)> {
        #[allow(clippy::cast_possible_truncation)]
        self.last
            .map(|(i, t)| (i, ((now - t) / PLAY) as f32))
            .filter(|(_, p)| *p < 1.)
    }
    fn again(&mut self, now: f64) {
        let avatar_starts = !self.avatar_starts;
        *self = Self {
            avatar_starts,
            thinking: avatar_starts,
            since: Some(now),
            ..Self::default()
        };
    }
}
const PLAY: f64 = 0.64;

/// The physical board, with the same bounds as its accessible buttons.
#[derive(Debug, Clone)]
pub struct BoardScene {
    /// Grid in overlay points, excluding the stand.
    pub grid: Rect,
    /// Contents of the current game.
    pub pieces: Pieces,
    /// Field or column and fraction of the current stroke or drop.
    pub motion: Option<(usize, f32)>,
    /// Field or column under the pointer.
    pub hover: Option<usize>,
}
/// The two board layouts.
#[derive(Debug, Clone)]
pub enum Pieces {
    /// Row major, starting at the top.
    Ink([Sign; 9]),
    /// Columns from the bottom up, and the winning line.
    Discs([[Sign; ROWS]; COLUMNS], Option<[(usize, usize); 4]>),
}
const fn mark(sign: Sign) -> &'static str {
    match sign {
        Sign::Nobody => "",
        Sign::User => " ×",
        Sign::Avatar => " ○",
    }
}

impl Menu {
    pub(super) fn play(&mut self, ctx: &egui::Context, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let four = self.page == super::Page::Four;
        let area = view.input.area;
        let body = view.input.body;
        const WIDTH: f32 = 356.;
        let day = &view.input.everyday;
        let extra = 60. * (f32::from(day.meeting.is_some()) + f32::from(day.in_public));
        // Reserve both control rows below the feet, and include the
        // incoming disc above the rack on small screens.
        let controls = 108. + extra;
        let (above, below, max_cell) = if four {
            (4.1, 4.65, 40.0_f32)
        } else {
            (1.8, 2.24, 80.0_f32)
        };
        let cell = max_cell.min((area.height() - controls - 10.).max(1.) / (above + below));
        let stand = (above + below) * cell + 10.;
        let size = vec2(WIDTH, stand + controls);
        let mut at = super::place(size, body, area);
        at.y = (body.bottom() - size.y).clamp(area.top(), (area.bottom() - size.y).max(area.top()));
        let panel = Rect::from_min_size(at, size);
        self.rect = Some(panel);
        let (cols, rows): (u8, u8) = if four { (7, 6) } else { (3, 3) };
        let grid = Rect::from_center_size(
            pos2(panel.center().x, panel.top() + above * cell),
            vec2(f32::from(cols) * cell, f32::from(rows) * cell),
        );
        let now = view.now;
        let (status, motion, pieces) = if four {
            (
                self.four.status(),
                self.four.motion(now),
                Pieces::Discs(self.four.board.fields, self.four.board.line()),
            )
        } else {
            (
                self.board.status(),
                self.board.motion(now),
                Pieces::Ink(self.board.board.fields),
            )
        };
        let status = if motion.is_some() && matches!(status, T::YourTurn) {
            T::Thinking
        } else {
            status
        };
        let mut hover = None;
        egui::Area::new(egui::Id::unique("board-controls"))
            .fixed_pos(at)
            .fade_in(false)
            .movable(false)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                ui.add_space(stand);
                egui::Frame::new()
                    .fill(BACK)
                    .stroke(egui::Stroke::new(1.0, EDGE))
                    .shadow(widgets::shadow())
                    .corner_radius(14)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - 16.);
                        self.header(ui, view, events);
                        super::modes(ui, view, events);
                    });
                for i in 0..if four { 7_u16 } else { 9 } {
                    let n = usize::from(i);
                    let (x, y, height, name) = if four {
                        let signs: String =
                            self.four.board.fields[n].iter().map(|s| mark(*s)).collect();
                        (
                            i,
                            0,
                            grid.height(),
                            format!("{} {}{signs}", view.t(T::Column), n + 1),
                        )
                    } else {
                        (
                            i % 3,
                            i / 3,
                            cell,
                            format!(
                                "{} {}{}",
                                view.t(T::Field),
                                n + 1,
                                mark(self.board.board.fields[n])
                            ),
                        )
                    };
                    let rect = Rect::from_min_size(
                        grid.min + vec2(f32::from(x), f32::from(y)) * cell,
                        vec2(cell, height),
                    );
                    let b = ui.interact(rect, ui.make_persistent_id((four, i)), Sense::click());
                    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    let is_free = if four {
                        self.four.board.fields[n].contains(&Sign::Nobody)
                    } else {
                        self.board.board.fields[n] == Sign::Nobody
                    };
                    let can_move = is_free && matches!(status, T::YourTurn);
                    if can_move && (b.hovered() || b.has_focus()) {
                        hover = Some(n);
                    }
                    if b.clicked() {
                        let event = if four {
                            self.four.user_moves(n, now)
                        } else {
                            self.board.user_moves(n, now)
                        };
                        events.extend(event);
                        ctx.request_repaint();
                    }
                }

                egui::Frame::new()
                    .fill(BACK)
                    .stroke(egui::Stroke::new(1.0, EDGE))
                    .shadow(widgets::shadow())
                    .corner_radius(14)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - 16.);
                        ui.horizontal(|ui| {
                            ui.label(view.t(if four && matches!(status, T::YourTurn) {
                                T::YourDisc
                            } else {
                                status
                            }));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let is_over = !matches!(status, T::YourTurn | T::Thinking);
                                    let kind = if is_over { Kind::Accent } else { Kind::Normal };
                                    if widgets::Button::new(view.t(T::NewRound), kind)
                                        .show(ui)
                                        .clicked()
                                    {
                                        if four {
                                            self.four.again(now);
                                        } else {
                                            self.board.again(now);
                                        }
                                        ctx.request_repaint();
                                    }
                                },
                            );
                        });
                    });
            });
        self.scene = Some(BoardScene {
            grid,
            pieces,
            motion,
            hover,
        });
    }
}
