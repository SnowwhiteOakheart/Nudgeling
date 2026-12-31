//! Controls of the panels, painted here so that they look calm and alike.

use egui::accesskit::Role;
use egui::epaint::Shadow;
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Rect, Response, Sense, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::style::{
    ACCENT, ACCENT_HOVER, AREA, AREA_HOVER, CARD, CARD_HOVER, CARD_PRESSED, DIM, INNER_HOVER,
    RADIUS, SMALL_PX, TEXT, TEXT_PX,
};

/// Shadow below panels.
pub fn shadow() -> Shadow {
    Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(80),
    }
}

/// The part of a panel where it is taken and moved, with dots at its end.
pub fn grip(ui: &Ui, rect: Rect, id: Id) -> Response {
    let held = ui.interact(rect, id, Sense::drag());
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
            .circle_filled(rect.right_center() + at, 1.3, color);
    }
    held
}

/// Looks of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Accent,
    /// On a card.
    Inner,
    /// No background until the pointer is on it.
    Flat,
    /// One of several; the chosen one stays colored.
    Choice,
}

impl Kind {
    fn fill(self, response: &Response, selected: bool) -> Color32 {
        let [normal, hover, pressed] = match self {
            Self::Normal => [CARD, CARD_HOVER, CARD_PRESSED],
            Self::Accent => [AREA, AREA_HOVER, AREA],
            Self::Inner => [CARD_PRESSED, INNER_HOVER, CARD_HOVER],
            Self::Flat | Self::Choice => [Color32::TRANSPARENT, CARD_HOVER, CARD_PRESSED],
        };
        if selected {
            AREA
        } else if response.is_pointer_button_down_on() {
            pressed
        } else if response.hovered() {
            hover
        } else {
            normal
        }
    }
}

/// A button with a centered caption; `draw` can replace the caption.
#[derive(Debug)]
#[must_use]
pub struct Button<'a> {
    label: &'a str,
    /// For screen readers, if the caption is only a short form.
    name: Option<&'a str>,
    kind: Kind,
    enabled: bool,
    selected: Option<bool>,
    size: f32,
    color: Option<Color32>,
}

impl<'a> Button<'a> {
    /// `label` is shown and is the name for screen readers.
    pub fn new(label: &'a str, kind: Kind) -> Self {
        Self {
            label,
            name: None,
            kind,
            enabled: true,
            selected: None,
            size: TEXT_PX,
            color: None,
        }
    }

    pub fn named(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    pub fn text_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// Size that fits the caption.
    fn natural(&self, ui: &Ui) -> Vec2 {
        let galley = ui.painter().layout_no_wrap(
            self.label.to_owned(),
            FontId::proportional(self.size),
            TEXT,
        );
        galley.size() + vec2(20.0, 12.0)
    }

    /// As large as the caption.
    pub fn show(self, ui: &mut Ui) -> Response {
        let size = self.natural(ui);
        self.sized(ui, size)
    }

    pub fn sized(self, ui: &mut Ui, size: Vec2) -> Response {
        let (rect, response) = ui.allocate_exact_size(size, self.sense());
        self.paint(ui, rect, response)
    }

    /// At a fixed place, outside the layout.
    pub fn at(self, ui: &mut Ui, rect: Rect) -> Response {
        let id = ui.scope_id().with(("button", self.label));
        let response = ui.interact(rect, id, self.sense());
        self.paint(ui, rect, response)
    }

    fn sense(&self) -> Sense {
        if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        }
    }

    fn paint(self, ui: &Ui, rect: Rect, response: Response) -> Response {
        let selected = self.selected == Some(true);
        let fade = if self.enabled { 1.0 } else { 0.4 };
        ui.painter().rect_filled(
            rect,
            RADIUS,
            self.kind.fill(&response, selected).gamma_multiply(fade),
        );
        let quiet = self.kind == Kind::Choice && !selected && !response.hovered();
        let color = self.color.unwrap_or(if quiet { DIM } else { TEXT });
        ui.painter().with_clip_rect(rect).text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.label,
            FontId::proportional(self.size),
            color.gamma_multiply(fade),
        );
        focus_ring(ui, rect, &response);
        let name = self.name.unwrap_or(self.label);
        info(&response, self.enabled, self.selected, name);
        response
    }
}

/// Shows where the keyboard is.
pub fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        let pen = egui::Stroke::new(1.5, ACCENT_HOVER);
        ui.painter()
            .rect_stroke(rect, RADIUS, pen, egui::StrokeKind::Inside);
    }
}

fn info(response: &Response, enabled: bool, selected: Option<bool>, label: &str) {
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(Role::Button, enabled, selected, label),
        None => WidgetInfo::labeled(Role::Button, enabled, label),
    });
}

/// A button whose face `paint` draws; `label` only names it.
pub fn icon_button(
    ui: &mut Ui,
    label: &str,
    kind: Kind,
    size: Vec2,
    paint: impl FnOnce(&egui::Painter, Rect),
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter()
        .rect_filled(rect, RADIUS, kind.fill(&response, false));
    paint(ui.painter(), rect);
    focus_ring(ui, rect, &response);
    info(&response, true, None, label);
    response
}

/// A block on a card, full width.
pub fn card<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> (Rect, R) {
    let width = ui.available_width();
    let frame = egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 9));
    let shown = frame.show(ui, |ui| {
        ui.set_width(width - 24.0);
        content(ui)
    });
    (shown.response.rect, shown.inner)
}

/// A wrapped line of text.
pub fn text(ui: &mut Ui, words: &str, color: Color32, size: f32) {
    ui.add(
        egui::Label::new(egui::RichText::new(words).size(size).color(color))
            .wrap_mode(egui::TextWrapMode::Wrap),
    );
}

/// What stands below the name of a setting.
#[derive(Debug, Clone, Copy)]
pub enum Help<'a> {
    Whole(&'a str),
    /// The rest shows up after a click.
    Brief {
        first: &'a str,
        rest: &'a str,
        /// Name of that button for screen readers.
        more: &'a str,
    },
}

impl<'a> From<&'a str> for Help<'a> {
    fn from(words: &'a str) -> Self {
        Self::Whole(words)
    }
}

/// The place that unfolds the rest of a [`Help::Brief`].
#[must_use]
struct Fold {
    /// The first line, with the arrow at its end.
    first: Rect,
    /// All of the words: whoever reads the rest does not mean the switch.
    rect: Rect,
    id: Id,
    is_open: bool,
    name: String,
}

impl Fold {
    /// Has to come after everything it lies on.
    fn show(self, ui: &Ui) {
        let response = ui.interact(self.rect, self.id, Sense::click());
        focus_ring(ui, self.rect, &response);
        let color = if response.hovered() || response.has_focus() {
            TEXT
        } else {
            DIM
        };
        let at = pos2(self.first.right() - 7.0, self.first.bottom() - 9.0);
        let dir = if self.is_open { -1.0 } else { 1.0 };
        crate::draw::fold(ui.painter(), at, 3.5, dir, egui::Stroke::new(1.5, color));
        info(&response, true, Some(self.is_open), &self.name);
        if response.clicked() {
            ui.data_mut(|data| data.insert_temp(self.id, !self.is_open));
            ui.ctx().request_repaint();
        }
    }
}

fn explain(ui: &mut Ui, title: &str, help: Help<'_>) -> Option<Fold> {
    ui.spacing_mut().item_spacing.y = 1.0;
    text(ui, title, TEXT, TEXT_PX);
    let (first, rest, more) = match help {
        Help::Whole("") => return None,
        Help::Whole(words) => {
            text(ui, words, DIM, SMALL_PX);
            return None;
        }
        Help::Brief { first, rest, more } => (first, rest, more),
    };
    let id = ui.scope_id().with(("more", title));
    let is_open = ui.data(|data| data.get_temp(id).unwrap_or(false));
    let said = ui
        .scope(|ui| {
            // Room for the arrow.
            ui.set_max_width(ui.available_width() - 16.0);
            let words = egui::RichText::new(first).size(SMALL_PX).color(DIM);
            ui.add(egui::Label::new(words).wrap_mode(egui::TextWrapMode::Wrap))
                .rect
        })
        .inner;
    let first = Rect::from_min_max(said.min, said.max + vec2(16.0, 1.0));
    let mut rect = first;
    if is_open {
        text(ui, rest, DIM, SMALL_PX);
        rect = rect.union(ui.min_rect().with_min_y(first.top()));
    }
    Some(Fold {
        first,
        rect,
        id,
        is_open,
        name: format!("{more}: {title}"),
    })
}

/// Name and explanation, one below the other.
pub fn name_and_help<'a>(ui: &mut Ui, title: &str, help: impl Into<Help<'a>>) {
    if let Some(fold) = explain(ui, title, help.into()) {
        fold.show(ui);
    }
}

fn parts<R>(
    ui: &mut Ui,
    title: &str,
    help: Help<'_>,
    room: f32,
    control: impl FnOnce(&mut Ui) -> R,
) -> (Rect, (Option<Fold>, R)) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let words = ui.available_width() - room - 12.0;
            let fold = ui
                .vertical(|ui| {
                    ui.set_width(words);
                    explain(ui, title, help)
                })
                .inner;
            ui.add_space(12.0 - ui.spacing().item_spacing.x);
            (fold, control(ui))
        })
        .inner
    })
}

/// Name and explanation with a control of width `room` at the right.
pub fn row<'a, R>(
    ui: &mut Ui,
    title: &str,
    help: impl Into<Help<'a>>,
    room: f32,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let (_, (fold, shown)) = parts(ui, title, help.into(), room, control);
    if let Some(fold) = fold {
        fold.show(ui);
    }
    shown
}

/// A setting that is on or off; the whole row can be clicked. True when
/// the user switched it.
pub fn switch<'a>(
    ui: &mut Ui,
    title: &str,
    help: impl Into<Help<'a>>,
    on: bool,
    enabled: bool,
) -> bool {
    let size = vec2(38.0, 22.0);
    let (rect, (fold, place)) = parts(ui, title, help.into(), size.x, |ui| {
        ui.allocate_exact_size(size, Sense::hover()).0
    });
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("switch", title)), sense);
    let knob = ui
        .ctx()
        .animate_bool_with_time(response.id.with("knob"), on, 0.12);
    let hover = enabled && response.hovered();
    let off = if hover { INNER_HOVER } else { CARD_PRESSED };
    let lit = if hover { ACCENT_HOVER } else { ACCENT };
    let fade = if enabled { 1.0 } else { 0.4 };
    let color = off.lerp_to_gamma(lit, knob).gamma_multiply(fade);
    let painter = ui.painter();
    painter.rect_filled(place, CornerRadius::same(11), color);
    let radius = size.y * 0.5 - 3.0;
    let travel = size.x - 2.0 * radius - 6.0;
    let center = pos2(
        place.left() + 3.0 + radius + travel * knob,
        place.center().y,
    );
    painter.circle_filled(center, radius, TEXT.gamma_multiply(fade));
    focus_ring(ui, rect, &response);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, title));
    if let Some(fold) = fold {
        fold.show(ui);
    }
    response.clicked()
}

/// What happened to a slider this frame.
#[derive(Debug, Default)]
pub struct Slid {
    /// The value under the pointer while it is held or clicked.
    pub value: Option<u8>,
    /// The user let go.
    pub released: bool,
}

/// A setting in percent, on a card.
pub fn slider(ui: &mut Ui, title: &str, value: u8, range: (u8, u8), step: u8) -> Slid {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            text(ui, title, TEXT, TEXT_PX);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{value} %")).color(DIM));
            });
        });
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
        let (from, to) = (f32::from(range.0), f32::from(range.1));
        let knob = 8.0;
        let (left, right) = (rect.left() + knob, rect.right() - knob);
        let mut slid = Slid {
            value: None,
            released: response.drag_stopped() || response.clicked(),
        };
        if (response.is_pointer_button_down_on() || response.clicked())
            && let Some(at) = response.interact_pointer_pos()
        {
            let share = ((at.x - left) / (right - left)).clamp(0.0, 1.0);
            let step = f32::from(step);
            let exact = from + share * (to - from);
            slid.value = Some(((exact / step).round() * step).clamp(from, to) as u8);
        }
        if response.has_focus() {
            // Otherwise the arrows lead to the next field.
            let filter = egui::EventFilter {
                horizontal_arrows: true,
                ..egui::EventFilter::default()
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
            let (less, more) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                )
            });
            if less != more {
                let to = if more {
                    value.saturating_add(step)
                } else {
                    value.saturating_sub(step)
                };
                let to = to.clamp(range.0, range.1);
                // At the end nothing changes any more.
                if to != value {
                    slid.value = Some(to);
                    slid.released = true;
                }
            }
        }
        let shown = f32::from(slid.value.unwrap_or(value));
        let share = ((shown - from) / (to - from)).clamp(0.0, 1.0);
        let at = left + share * (right - left);
        let y = rect.center().y;
        let groove = Rect::from_min_max(pos2(rect.left(), y - 2.0), pos2(rect.right(), y + 2.0));
        let painter = ui.painter();
        painter.rect_filled(groove, CornerRadius::same(2), Color32::from_white_alpha(36));
        let filled = Rect::from_min_max(groove.min, pos2(at, groove.max.y));
        painter.rect_filled(filled, CornerRadius::same(2), ACCENT);
        let color = if response.hovered() {
            Color32::WHITE
        } else {
            TEXT
        };
        painter.circle_filled(pos2(at, y), knob, color);
        focus_ring(ui, rect.expand2(vec2(4.0, 2.0)), &response);
        response.widget_info(|| WidgetInfo::slider(true, f64::from(shown), title));
        slid
    })
    .1
}

/// One of several to choose from, with a name that may be long.
pub fn choice(ui: &mut Ui, name: &str, selected: bool) -> Response {
    let room = ui.available_width();
    let galley = ui.painter().layout(
        name.to_owned(),
        FontId::proportional(TEXT_PX),
        TEXT,
        room - 24.0,
    );
    let size = vec2(room, galley.size().y + 16.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = Kind::Choice.fill(&response, selected);
    ui.painter().rect_filled(rect, RADIUS, fill);
    let at = pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, TEXT);
    focus_ring(ui, rect, &response);
    info(&response, true, Some(selected), name);
    response
}

/// One of the areas at the side: `paint` draws its sign.
pub fn entry(
    ui: &mut Ui,
    name: &str,
    selected: bool,
    paint: impl FnOnce(&egui::Painter, egui::Pos2),
) -> Response {
    let size = vec2(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if selected {
        AREA
    } else {
        Kind::Choice.fill(&response, false)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, fill);
    paint(painter, pos2(rect.left() + 18.0, rect.center().y));
    let quiet = !selected && !response.hovered();
    painter.with_clip_rect(rect).text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(TEXT_PX - 0.5),
        if quiet { DIM } else { TEXT },
    );
    focus_ring(ui, rect, &response);
    info(&response, true, Some(selected), name);
    response
}

/// A group within the open area at the side.
pub fn sub_entry(ui: &mut Ui, name: &str, selected: bool) -> Response {
    let size = vec2(ui.available_width(), 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, Kind::Choice.fill(&response, false));
    let color = if selected { TEXT } else { DIM };
    if selected {
        let mark =
            Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(3.0, 14.0));
        painter.rect_filled(mark, 1.5, ACCENT_HOVER);
    }
    let mut words = LayoutJob::simple_singleline(
        name.to_owned(),
        FontId::proportional(SMALL_PX + 0.5),
        if response.hovered() { TEXT } else { color },
    );
    words.wrap = TextWrapping::truncate_at_width(rect.width() - 38.0);
    let words = painter.layout_job(words);
    let at = pos2(rect.left() + 34.0, rect.center().y - words.size().y / 2.0);
    painter.galley(at, words, TEXT);
    focus_ring(ui, rect, &response);
    info(&response, true, Some(selected), name);
    response
}

/// A row that leads to another page; `now` shows what is chosen there.
pub fn link(ui: &mut Ui, title: &str, now: &str) -> Response {
    let size = vec2(ui.available_width(), 42.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, Kind::Normal.fill(&response, false));
    let font = FontId::proportional(TEXT_PX);
    let at = pos2(rect.left() + 12.0, rect.center().y);
    let name = painter.text(at, Align2::LEFT_CENTER, title, font.clone(), TEXT);
    let end = pos2(rect.right() - 16.0, rect.center().y);
    let clip = Rect::from_min_max(
        pos2(name.right() + 8.0, rect.top()),
        pos2(end.x - 10.0, rect.bottom()),
    );
    let mut words = LayoutJob::simple_singleline(now.to_owned(), font, DIM);
    words.wrap = TextWrapping::truncate_at_width(clip.width().max(0.0));
    let words = painter.layout_job(words);
    let size = words.size();
    painter.galley(
        pos2(clip.right() - size.x, end.y - size.y / 2.0),
        words,
        DIM,
    );
    crate::draw::chevron(painter, end, 5.0, 1.0, egui::Stroke::new(1.6, DIM));
    focus_ring(ui, rect, &response);
    let label = if now.is_empty() {
        title.to_owned()
    } else {
        format!("{title}: {now}")
    };
    info(&response, true, None, &label);
    response
}
