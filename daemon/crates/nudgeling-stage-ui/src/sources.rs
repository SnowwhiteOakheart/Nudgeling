//! What the figure searched the internet for, and the pages that were found. A
//! click opens one in the browser.

use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, CursorIcon, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use nudgeling_protocol::{SearchProblem, UiLanguage, WebPage};

use crate::style::{ACCENT_HOVER, AREA, DIM, INK, SMALL_PX, TEXT};
use crate::text::T;
use crate::widgets;

/// Height of a page, and the gap above the first one.
const ROW: f32 = 22.0;
const GAP: f32 = 4.0;

/// A search.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sources {
    /// The words that went out.
    pub queries: Vec<String>,
    /// Only those that may be opened, best first.
    pub pages: Vec<WebPage>,
    /// Why only the Wikipedia was asked in the end.
    pub problem: Option<SearchProblem>,
}

/// On the paper of the bubble or in the dark panel.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Colors {
    words: Color32,
    site: Color32,
    title: Color32,
}

pub(crate) const ON_PAPER: Colors = Colors {
    words: Color32::from_rgb(0x66, 0x61, 0x7c),
    site: AREA,
    title: INK,
};
pub(crate) const IN_PANEL: Colors = Colors {
    words: DIM,
    site: ACCENT_HOVER,
    title: TEXT,
};

/// What to tell the user about it.
pub(crate) const fn problem_text(problem: SearchProblem) -> T {
    match problem {
        SearchProblem::UsedUp => T::SearchesUsedUp,
        SearchProblem::KeyRejected => T::SearchKeyRejected,
        SearchProblem::NoCredit => T::SearchNoCredit,
        SearchProblem::KeyNotStored => T::SearchKeyNotStored,
    }
}

impl Sources {
    fn words(&self, language: UiLanguage) -> String {
        let (open, close) = match language {
            UiLanguage::De => ("„", "“"),
            UiLanguage::En | UiLanguage::Zh => ("“", "”"),
        };
        let all: Vec<String> = (self.queries.iter())
            .map(|query| format!("{open}{query}{close}"))
            .collect();
        let mut words = format!("{} {}", T::SearchedFor.get(language), all.join(" · "));
        if self.pages.is_empty() {
            words.push_str(&format!("\n{}", T::SearchedInVain.get(language)));
        }
        if let Some(problem) = self.problem {
            words.push_str(&format!("\n{}", problem_text(problem).get(language)));
        }
        words
    }

    /// How high [`Self::show`] is with this width.
    pub(crate) fn height(&self, ctx: &egui::Context, language: UiLanguage, width: f32) -> f32 {
        let font = FontId::proportional(SMALL_PX);
        let words = ctx.fonts_mut(|f| f.layout(self.words(language), font, DIM, width));
        let rows = self.pages.len() as f32 * ROW;
        words.size().y.ceil() + if rows > 0.0 { GAP + rows } else { 0.0 }
    }

    /// Draws it into `rect`; the page that was clicked.
    pub(crate) fn show(
        &self,
        ui: &Ui,
        rect: Rect,
        language: UiLanguage,
        colors: Colors,
        can_click: bool,
    ) -> Option<&WebPage> {
        let painter = ui.painter();
        let font = FontId::proportional(SMALL_PX);
        let words = self.words(language);
        let galley = painter.layout(words.clone(), font.clone(), colors.words, rect.width());
        let place = Rect::from_min_size(rect.min, galley.size());
        painter.galley(rect.min, galley, colors.words);
        ui.interact(place, ui.scope_id().with("searched"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, &words));
        let top = place.bottom().ceil() + GAP;
        let mut clicked = None;
        for (i, page) in self.pages.iter().enumerate() {
            let Some(site) = page.host() else { continue };
            let at = pos2(rect.left(), top + i as f32 * ROW);
            let row = Rect::from_min_size(at, vec2(rect.width(), ROW));
            let id = ui.scope_id().with(("source", i));
            // Also takes the clicks that come too early: the bubble would close.
            let response = ui.interact(row, id, Sense::click());
            // The site comes first: a title can say anything.
            let mut job = LayoutJob::default();
            let format = |color| egui::TextFormat::simple(font.clone(), color);
            job.append(site, 0.0, format(colors.site));
            job.append(&page.title, 6.0, format(colors.title));
            job.wrap = TextWrapping::truncate_at_width(row.width());
            let galley = painter.layout_job(job);
            let size = galley.size();
            let corner = pos2(row.left(), row.center().y - size.y / 2.0);
            painter.galley(corner, galley, colors.title);
            if can_click && response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let line = corner.y + size.y;
                let stroke = Stroke::new(1.0, colors.site);
                painter.hline(row.left()..=row.left() + size.x, line, stroke);
            }
            widgets::focus_ring(ui, row, &response);
            response.widget_info(|| {
                let label = format!("{site}: {}", page.title);
                egui::WidgetInfo::labeled(egui::accesskit::Role::Link, can_click, label)
            });
            if can_click && response.clicked() {
                clicked = Some(page);
            }
        }
        clicked
    }
}
