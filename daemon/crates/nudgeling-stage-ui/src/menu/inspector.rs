//! What figure files and content folders hold and what is missing.

use egui::vec2;

use super::{Menu, View};
use crate::model::{FigureReport, InspectTarget, PackFile, PackReport, Report, UiEvent, WingClips};
use crate::style::{BAD, DIM, SMALL_PX, TEXT, TEXT_PX};
use crate::text::{self, T};
use crate::widgets::{self, Kind};

/// So many names are shown of a long list.
const MOST_NAMES: usize = 40;

impl Menu {
    pub(super) fn inspector(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let input = view.input;
        let wanted = input.inspecting.as_ref();
        let found = input
            .inspected
            .as_ref()
            .filter(|f| Some(&f.target) == wanted);
        if let Some(target) = wanted {
            widgets::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let title = match found.map(|f| &f.report) {
                    Some(Report::Pack(pack)) => pack.title.clone(),
                    _ => target_title(view, target),
                };
                widgets::text(ui, &title, TEXT, TEXT_PX);
                match found.map(|f| &f.report) {
                    None => widgets::text(ui, view.t(T::Reading), DIM, SMALL_PX),
                    Some(Report::Figure(figure)) => figure_rows(ui, view, figure),
                    Some(Report::Pack(pack)) => pack_rows(ui, view, pack),
                    Some(Report::Broken(why)) => {
                        let sentence = if target.is_pack {
                            T::BrokenPack
                        } else {
                            T::BrokenFigure
                        };
                        widgets::text(ui, view.t(sentence), BAD, TEXT_PX);
                        widgets::text(ui, why, DIM, SMALL_PX);
                    }
                }
            });
        }
        let before = events.len();
        widgets::text(ui, view.t(T::Figure), DIM, SMALL_PX);
        for figure in &input.figures {
            let target = InspectTarget {
                key: figure.file.clone(),
                is_pack: false,
            };
            choose(ui, &figure.title, target, wanted, events);
        }
        widgets::text(ui, view.t(T::ContentFolders), DIM, SMALL_PX);
        for folder in &input.packs {
            let target = InspectTarget {
                key: folder.clone(),
                is_pack: true,
            };
            choose(ui, folder, target, wanted, events);
        }
        if events.len() > before {
            // What it says stands at the top.
            self.fresh_page = true;
        }
        if input.packs.is_empty() {
            widgets::text(ui, view.t(T::NoContentFolders), DIM, SMALL_PX);
        }
    }
}

fn choose(
    ui: &mut egui::Ui,
    name: &str,
    target: InspectTarget,
    wanted: Option<&InspectTarget>,
    events: &mut Vec<UiEvent>,
) {
    let width = ui.available_width();
    let button = widgets::Button::new(name, Kind::Choice)
        .selected(Some(&target) == wanted)
        .sized(ui, vec2(width, 30.0));
    if button.clicked() {
        events.push(UiEvent::Inspect(Some(target)));
    }
}

fn target_title(view: &View<'_>, target: &InspectTarget) -> String {
    let figures = &view.input.figures;
    match figures
        .iter()
        .find(|f| !target.is_pack && f.file == target.key)
    {
        Some(figure) => figure.title.clone(),
        None => target.key.clone(),
    }
}

/// A heading with what belongs to it below.
fn row(ui: &mut egui::Ui, what: &str, value: &str) {
    ui.add_space(3.0);
    widgets::text(ui, what, DIM, SMALL_PX);
    widgets::text(ui, value, TEXT, SMALL_PX + 1.0);
}

/// "a, b, c", or that there is none.
fn names(view: &View<'_>, all: &[String]) -> String {
    if all.is_empty() {
        return view.t(T::NothingOfIt).to_owned();
    }
    let mut shown = all
        .iter()
        .take(MOST_NAMES)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if all.len() > MOST_NAMES {
        shown.push_str(" …");
    }
    shown
}

fn figure_rows(ui: &mut egui::Ui, view: &View<'_>, figure: &FigureReport) {
    if let Some(why) = &figure.unusable {
        widgets::text(ui, view.t(T::NotAFigure), BAD, TEXT_PX);
        widgets::text(ui, why, DIM, SMALL_PX);
    }
    row(
        ui,
        view.t(T::FileSize),
        &text::bytes(view.language, figure.bytes),
    );
    row(ui, view.t(T::Triangles), &figure.triangles.to_string());
    let wings = match figure.wings {
        WingClips::None => T::WingsNone,
        WingClips::Complete => T::WingsComplete,
        WingClips::Incomplete => T::WingsIncomplete,
    };
    row(ui, view.t(T::Wings), view.t(wings));
    let counted = |what: T, all: &[String]| format!("{} ({})", view.t(what), all.len());
    row(
        ui,
        &counted(T::Expressions, &figure.expressions),
        &names(view, &figure.expressions),
    );
    row(
        ui,
        &counted(T::Garments, &figure.garments),
        &names(view, &figure.garments),
    );
    row(
        ui,
        &counted(T::MissingBones, &figure.missing_bones),
        &names(view, &figure.missing_bones),
    );
}

fn pack_rows(ui: &mut egui::Ui, view: &View<'_>, pack: &PackReport) {
    if let Some(why) = &pack.problem {
        widgets::text(ui, view.t(T::BrokenPack), BAD, TEXT_PX);
        widgets::text(ui, why, DIM, SMALL_PX);
        return;
    }
    let by = [&pack.author, &pack.license]
        .into_iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    if !by.is_empty() {
        widgets::text(ui, &by, DIM, SMALL_PX);
    }
    for (what, files) in [
        (T::Wardrobe, &pack.things),
        (T::PackDances, &pack.dances),
        (T::PackLines, &pack.lines),
    ] {
        pack_files(ui, view, what, files);
    }
}

fn pack_files(ui: &mut egui::Ui, view: &View<'_>, what: T, files: &[PackFile]) {
    let listed: Vec<String> = (files.iter())
        .filter(|f| f.problem.is_none())
        .map(|f| format!("{} ({})", f.name, text::bytes(view.language, f.bytes)))
        .collect();
    let head = format!("{} ({})", view.t(what), listed.len());
    row(ui, &head, &names(view, &listed));
    for file in files {
        if let Some(why) = &file.problem {
            widgets::text(ui, &format!("{}: {why}", file.name), BAD, SMALL_PX);
        }
    }
}
