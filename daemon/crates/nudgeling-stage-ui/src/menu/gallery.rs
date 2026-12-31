//! The content folders: more to say, dances and things to wear that others
//! made. Each one can be switched off.

use egui::vec2;
use nudgeling_protocol::PackItem;

use super::{Menu, Page, View};
use crate::model::UiEvent;
use crate::style::{DIM, SMALL_PX, TEXT, TEXT_PX};
use crate::text::T;
use crate::widgets::{self, Button, Kind};

impl Menu {
    pub(super) fn gallery(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        widgets::text(ui, view.t(T::GalleryHelp), DIM, SMALL_PX);
        for pack in &view.input.gallery {
            let help = about(view, pack);
            if widgets::switch(ui, &pack.title, help.as_str(), pack.is_on, !pack.is_broken) {
                events.push(UiEvent::PackSwitched {
                    name: pack.name.clone(),
                    on: !pack.is_on,
                });
            }
        }
        if view.input.gallery.is_empty() {
            widgets::text(ui, view.t(T::GalleryEmpty), TEXT, TEXT_PX);
        } else if widgets::link(ui, view.t(T::LookInside), "").clicked() {
            self.go(Page::Inspector, events);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let size = vec2((ui.available_width() - 8.0) / 2.0, 34.0);
            let mut button = |text: T| {
                Button::new(view.t(text), Kind::Normal)
                    .sized(ui, size)
                    .clicked()
            };
            if button(T::GalleryFolder) {
                events.push(UiEvent::OpenPacksFolder);
            }
            if button(T::GalleryAgain) {
                events.push(UiEvent::PacksWanted);
            }
        });
    }
}

/// "von Ada · CC0", and what is in it.
fn about(view: &View<'_>, pack: &PackItem) -> String {
    if pack.is_broken {
        return view.t(T::GalleryBroken).to_owned();
    }
    let by = (!pack.author.is_empty()).then(|| format!("{} {}", view.t(T::GalleryBy), pack.author));
    let license = Some(pack.license.clone()).filter(|license| !license.is_empty());
    let made: Vec<String> = by.into_iter().chain(license).collect();
    let holds: Vec<String> = [
        (pack.lines, T::GalleryLine, T::GalleryLines),
        (pack.dances, T::GalleryDance, T::GalleryDances),
        (pack.things, T::GalleryThing, T::GalleryThings),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| format!("{count} {}", view.t(if count == 1 { one } else { many })))
    .collect();
    let parts = [made.join(" · "), holds.join(", ")];
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
