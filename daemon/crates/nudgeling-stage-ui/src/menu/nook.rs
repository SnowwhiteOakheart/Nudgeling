//! The own place of the figure: what stands where, and what can still become
//! of finds.

use egui::{Align, Layout, Stroke, vec2};
use nudgeling_protocol::{Keepsake, NookPiece};

use super::View;
use crate::draw;
use crate::model::UiEvent;
use crate::style::{ACCENT_HOVER, DIM, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Button, Kind};

const SPOTS: [T; 5] = [
    T::NookLeftmost,
    T::NookLeft,
    T::NookRight,
    T::NookRightmost,
    T::NookFloor,
];
/// The spot on the floor.
const FLOOR: usize = 4;
const STEP: f32 = 28.0;

pub(super) fn show(ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
    let nook = &view.input.nook;
    widgets::card(ui, |ui| {
        widgets::name_and_help(ui, view.t(T::Nook), view.t(T::NookHelp));
        ui.add_space(4.0);
        for (spot, name) in SPOTS.into_iter().enumerate() {
            spot_row(ui, view, events, spot, view.t(name));
        }
    });
    widgets::card(ui, |ui| {
        let help = if nook.has_place {
            T::NookWhereHelp
        } else {
            T::NookNowhere
        };
        widgets::name_and_help(ui, view.t(T::NookWhere), view.t(help));
        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if button(ui, view.t(T::NookHere)) {
                events.push(UiEvent::NookSettled(true));
            }
            if nook.has_place && button(ui, view.t(T::NookVisit)) {
                events.push(UiEvent::NookVisited);
            }
            if nook.is_settled && button(ui, view.t(T::NookItself)) {
                events.push(UiEvent::NookSettled(false));
            }
        });
    });
    let there = nook.pieces.iter().filter(|p| p.is_there).count();
    widgets::card(ui, |ui| {
        let title = format!("{} ({there}/{})", view.t(T::NookPieces), nook.pieces.len());
        widgets::name_and_help(ui, &title, view.t(T::NookPiecesHelp));
        ui.add_space(5.0);
        let (has, open): (Vec<_>, Vec<_>) = nook.pieces.iter().partition(|p| p.is_there);
        for piece in has {
            widgets::text(ui, &piece.name, TEXT, SMALL_PX + 1.0);
        }
        for piece in open {
            let words = format!("{}: {}", piece.name, missing(view, piece));
            widgets::text(ui, &words, DIM, SMALL_PX + 1.0);
        }
    });
}

fn button(ui: &mut egui::Ui, name: &str) -> bool {
    Button::new(name, Kind::Inner)
        .text_size(SMALL_PX + 1.0)
        .show(ui)
        .clicked()
}

/// What a piece still takes: "ein Knopf 1/3".
fn missing(view: &View<'_>, piece: &NookPiece) -> String {
    if piece.needs.is_empty() {
        return view.t(T::NookGift).to_owned();
    }
    let needs = piece.needs.iter().map(|need| {
        if need.name.is_empty() {
            view.t(T::NookUnknown).to_owned()
        } else {
            format!("{} {}/{}", need.name, need.has, need.count)
        }
    });
    let mut all: Vec<String> = needs.collect();
    all.dedup();
    all.join(", ")
}

/// What can stand in `spot` beside nothing: what fits and stands nowhere else.
fn choices(view: &View<'_>, spot: usize) -> Vec<Option<Keepsake>> {
    let nook = &view.input.nook;
    let elsewhere = |what: Keepsake| {
        (nook.spots.iter().enumerate()).any(|(i, there)| i != spot && *there == Some(what))
    };
    let fits = |what: Keepsake| (what == Keepsake::Rug) == (spot == FLOOR);
    let pieces = (nook.pieces.iter())
        .filter(|piece| piece.is_there && fits(piece.what) && !elsewhere(piece.what))
        .map(|piece| Some(piece.what));
    std::iter::once(None).chain(pieces).collect()
}

/// The name of a spot, and what stands there between two arrows.
fn spot_row(
    ui: &mut egui::Ui,
    view: &View<'_>,
    events: &mut Vec<UiEvent>,
    spot: usize,
    title: &str,
) {
    let nook = &view.input.nook;
    let there = nook.spots.get(spot).copied().flatten();
    let all = choices(view, spot);
    let name = (nook.pieces.iter())
        .find(|piece| Some(piece.what) == there)
        .map_or_else(|| view.t(T::NookFree), |piece| piece.name.as_str());
    widgets::text(ui, title, DIM, SMALL_PX);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let mut step = 0;
        if all.len() > 1 && arrow(ui, &format!("{title}: {}", view.t(T::NookBefore)), -1.0) {
            step = all.len() - 1;
        }
        let room = ui.available_width() - if all.len() > 1 { STEP + 6.0 } else { 0.0 };
        ui.allocate_ui_with_layout(
            vec2(room, STEP),
            Layout::centered_and_justified(egui::Direction::LeftToRight)
                .with_cross_align(Align::Center),
            |ui| {
                let color = if there.is_some() { ACCENT_HOVER } else { DIM };
                let words = egui::RichText::new(name).size(TEXT_PX).color(color);
                ui.add(egui::Label::new(words).truncate());
            },
        );
        if all.len() > 1 && arrow(ui, &format!("{title}: {}", view.t(T::NookNext)), 1.0) {
            step = 1;
        }
        if step > 0 {
            let now = all.iter().position(|what| *what == there).unwrap_or(0);
            let piece = all.get((now + step) % all.len()).copied().flatten();
            if let Ok(spot) = u8::try_from(spot) {
                events.push(UiEvent::NookArranged { spot, piece });
            }
        }
    });
}

fn arrow(ui: &mut egui::Ui, name: &str, way: f32) -> bool {
    widgets::icon_button(ui, name, Kind::Inner, vec2(STEP, STEP), |p, r| {
        draw::chevron(p, r.center(), 5.0, way, Stroke::new(1.8, TEXT));
    })
    .clicked()
}
