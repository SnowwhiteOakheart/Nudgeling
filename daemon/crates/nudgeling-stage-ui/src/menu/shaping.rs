//! What the user makes of the character: a slider for each trait, and who the
//! figure is in the user's own words.

use egui::{Id, vec2};
use nudgeling_protocol::TraitLevels;

use super::{Menu, View};
use crate::model::UiEvent;
use crate::style::{BACK, DIM, RADIUS};
use crate::text::T;
use crate::widgets::{self, Kind};

/// As much as the daemon keeps.
const STORY_CHARS: usize = 1500;
const STORY_HEIGHT: f32 = 120.0;
const STEP: u8 = 5;

const NAMES: [T; 6] = [
    T::TraitCheeky,
    T::TraitCocky,
    T::TraitProud,
    T::TraitMoody,
    T::TraitAffectionate,
    T::TraitShy,
];

#[derive(Debug, Default)]
pub(super) struct Shaping {
    pub(super) is_open: bool,
    /// Under the pointer or sent, and what the daemon told until then.
    wanted: Option<(TraitLevels, TraitLevels)>,
    story: String,
    /// Figure and text that `story` was filled with.
    filled: Option<(String, String)>,
}

impl Menu {
    pub(super) fn shape_character(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        events: &mut Vec<UiEvent>,
    ) {
        let told = view.input.traits;
        let shaping = &mut self.shaping;
        // The answer counts, whatever was wished.
        shaping.wanted = shaping.wanted.filter(|(_, before)| *before == told);
        let mut levels = shaping.wanted.map_or(told, |(wanted, _)| wanted).all();
        for (i, name) in NAMES.into_iter().enumerate() {
            let title = view.t(name);
            if !self.search.wants(ui, view, &[title]) {
                continue;
            }
            let slid = widgets::slider(ui, title, levels[i], (0, 100), STEP);
            if let Some(value) = slid.value {
                levels[i] = value;
                self.used = Some(view.now);
            }
            if slid.released {
                events.push(UiEvent::CharacterShaped {
                    traits: Some(levels.into()),
                    story: None,
                });
            }
        }
        if levels != told.all() {
            self.shaping.wanted = Some((levels.into(), told));
        }
        self.story(ui, view, events);
    }

    fn story(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let input = view.input;
        let title = view.t(T::Story);
        if !self.search.wants(ui, view, &[title, view.t(T::StoryHelp)]) {
            return;
        }
        let told = (input.current_figure.clone(), input.story.clone());
        let shaping = &mut self.shaping;
        if shaping.filled.as_ref() != Some(&told) {
            shaping.story.clone_from(&input.story);
            shaping.filled = Some(told);
        }
        widgets::card(ui, |ui| {
            widgets::name_and_help(ui, title, view.brief(T::StoryHelp));
            ui.add_space(5.0);
            let edit = egui::Frame::new()
                .fill(BACK)
                .corner_radius(RADIUS)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("nudgeling-story")
                        .max_height(STORY_HEIGHT)
                        .min_scrolled_height(STORY_HEIGHT)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let hint = egui::RichText::new(view.t(T::StoryHint)).color(DIM);
                            ui.add(
                                egui::TextEdit::multiline(&mut self.shaping.story)
                                    .id(Id::unique("nudgeling-story-text"))
                                    .frame(egui::Frame::NONE)
                                    .char_limit(STORY_CHARS)
                                    .desired_rows(5)
                                    .desired_width(ui.available_width())
                                    .hint_text(hint),
                            )
                        })
                        .inner
                })
                .inner;
            ui.ctx()
                .accesskit_node_builder(edit.id, |node| node.set_label(title));
            if edit.changed() {
                self.used = Some(view.now);
            }
            ui.add_space(5.0);
            let is_new = self.shaping.story.trim() != input.story;
            let save = widgets::Button::new(view.t(T::StorySave), Kind::Inner)
                .enabled(is_new)
                .text_size(13.0)
                .sized(ui, vec2(ui.available_width(), 28.0));
            if save.clicked() {
                events.push(UiEvent::CharacterShaped {
                    traits: None,
                    story: Some(self.shaping.story.trim().to_owned()),
                });
            }
        });
    }
}
