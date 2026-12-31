//! The window of the assistant: one page after the other, nothing happens
//! before the last one is confirmed.

mod pages;
mod parts;

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align, Color32, Layout, ScrollArea, TextureHandle, Ui, vec2};
use nudgeling_daemon::voice_config::RemoteApi;
use nudgeling_protocol::UiLanguage;
use nudgeling_stage_ui::style::{ACCENT, BACK, BAD, CARD, DIM, SMALL_PX, TITLE_PX};
use nudgeling_stage_ui::widgets::{Button, Kind, text};

use crate::catalog::{Brain, Plan};
use crate::config::{Before, Provider, Wishes, suggested_model};
use crate::hardware::Hardware;
use crate::job::{Installation, Job, Order, Step};

/// The figures that come with the program.
const FIGURES: [(&str, &str, &[u8]); 5] = [
    (
        "snowwhite_oakheart.vrm",
        "Snowwhite Oakheart",
        include_bytes!("../assets/snowwhite_oakheart.png"),
    ),
    (
        "finn_flinkfuss.vrm",
        "Finn Flinkfuß",
        include_bytes!("../assets/finn_flinkfuss.png"),
    ),
    (
        "nia_quill.vrm",
        "Nia Quill",
        include_bytes!("../assets/nia_quill.png"),
    ),
    (
        "lyra_sternenhain.vrm",
        "Lyra Sternenhain",
        include_bytes!("../assets/lyra_sternenhain.png"),
    ),
    (
        "leo_winter.vrm",
        "Leo Winter",
        include_bytes!("../assets/leo_winter.png"),
    ),
];

/// A step of the assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Mind,
    Speech,
    Figure,
    Summary,
    Work,
    Done,
}

/// Those the user goes through.
const STEPS: [Page; 5] = [
    Page::Welcome,
    Page::Mind,
    Page::Speech,
    Page::Figure,
    Page::Summary,
];

/// What the window starts with.
#[derive(Debug)]
pub struct Start {
    pub hardware: Hardware,
    pub data_dir: PathBuf,
    pub before: Before,
    pub language: UiLanguage,
    /// Only as an installer.
    pub installation: Option<Installation>,
    /// Whether Nudgeling is open and holds its files.
    pub is_running: fn() -> bool,
    /// Whether Microsoft's libraries are installed.
    pub has_libraries: fn() -> bool,
    /// The edition of the Microsoft Store, whose rules leave out models without
    /// safety filters.
    pub is_from_store: bool,
}

struct Figure {
    file: String,
    name: String,
    picture: Option<&'static [u8]>,
    texture: Option<TextureHandle>,
}

/// All that the pages show and change.
pub struct Assistant {
    page: Page,
    hardware: Hardware,
    data_dir: PathBuf,
    before: Before,
    installation: Option<Installation>,
    is_running: fn() -> bool,
    has_libraries: fn() -> bool,
    is_from_store: bool,
    plan: Plan,
    provider: Provider,
    wishes: Wishes,
    figure: Option<String>,
    figures: Vec<Figure>,
    /// Microsoft's libraries are missing and needed.
    needs_libraries: bool,
    /// Bytes to load and on the disk, for the summary.
    sizes: (u64, u64),
    free: Option<u64>,
    /// Nudgeling runs and holds its files.
    is_blocked: bool,
    job: Option<Job>,
    wants_start: bool,
}

impl std::fmt::Debug for Assistant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assistant")
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

impl Assistant {
    #[must_use]
    pub fn new(start: Start) -> Self {
        let Start {
            hardware,
            data_dir,
            before,
            language,
            installation,
            is_running,
            has_libraries,
            is_from_store,
        } = start;
        let plan = before.plan(Plan::recommended(hardware.memory(), hardware.backend));
        let mut provider = Provider {
            api: RemoteApi::Anthropic,
            url: "https://api.openai.com/v1".into(),
            model: suggested_model(RemoteApi::Anthropic).into(),
            key: String::new(),
        };
        if let Some(voice) = &before.voice {
            let first = &voice.remote.first;
            if voice.remote.is_allowed() && !first.model.is_empty() {
                provider.api = first.api;
                provider.model.clone_from(&first.model);
                if first.api == RemoteApi::Openai {
                    provider.url.clone_from(&first.url);
                }
            }
        }
        let is_new = before.settings.is_none();
        let mut wishes = Wishes::from_settings(&before.settings.unwrap_or_default());
        if is_new {
            wishes.ui_language = language;
            wishes.figure_language = language.spoken();
        }
        let figures = figures(&data_dir);
        let figure = before
            .figure
            .clone()
            .filter(|file| figures.iter().any(|f| f.file == *file))
            .or_else(|| figures.first().map(|f| f.file.clone()));
        Self {
            page: Page::Welcome,
            hardware,
            data_dir,
            before,
            installation,
            is_running,
            has_libraries,
            is_from_store,
            plan,
            provider,
            wishes,
            figure,
            figures,
            needs_libraries: false,
            sizes: (0, 0),
            free: None,
            is_blocked: false,
            job: None,
            wants_start: true,
        }
    }

    /// The text in the language of the user.
    fn t<'a>(&self, german: &'a str, english: &'a str, chinese: &'a str) -> &'a str {
        self.wishes.ui_language.pick(german, english, chinese)
    }

    #[must_use]
    pub const fn page(&self) -> Page {
        self.page
    }

    /// Goes to a page as if the user had clicked through to it.
    pub fn open(&mut self, page: Page) {
        self.page = page;
        if page == Page::Summary {
            let has_libraries = (self.has_libraries)();
            self.needs_libraries = crate::job::needs_libraries(&self.plan, has_libraries);
            self.sizes = crate::job::sizes(&self.plan, &self.data_dir, &self.before, has_libraries);
            self.free = nudgeling_desktop::free_space(&self.data_dir);
            self.is_blocked = (self.is_running)();
        }
    }

    /// Something is being loaded or written.
    #[must_use]
    pub fn is_working(&self) -> bool {
        self.page == Page::Work
            && self
                .job
                .as_ref()
                .is_some_and(|job| !job.progress().step.is_over())
    }

    /// The program to start at the end, if it is done and the user wants that.
    #[must_use]
    pub fn program_to_start(&self) -> Option<PathBuf> {
        if self.page != Page::Done || !self.wants_start {
            return None;
        }
        let folder = match &self.installation {
            Some(installation) => installation.folder.clone(),
            None => std::env::current_exe().ok()?.parent()?.to_owned(),
        };
        let name = if cfg!(windows) {
            crate::install::PROGRAM
        } else {
            "nudgeling"
        };
        Some(folder.join(name)).filter(|program| program.is_file())
    }

    /// Whether the key for the provider has to be typed in: it has never been,
    /// or it belongs to another one, who must not get it.
    fn lacks_key(&self) -> bool {
        self.provider.key.trim().is_empty() && !self.has_key_already()
    }

    fn has_key_already(&self) -> bool {
        let Some(voice) = &self.before.voice else {
            return false;
        };
        let first = &voice.remote.first;
        let host = nudgeling_daemon::voice_config::RemoteModel {
            api: self.provider.api,
            url: match self.provider.api {
                RemoteApi::Openai => self.provider.url.trim().into(),
                _ => String::new(),
            },
            ..Default::default()
        };
        !first.model.is_empty() && first.host() == host.host()
    }

    /// Why it does not go on from this page.
    fn obstacle(&self) -> Option<&'static str> {
        let provider = self.plan.brain == Brain::Provider;
        match self.page {
            Page::Mind if provider && !self.provider.is_complete() => Some(self.t(
                "Es fehlen noch Modell oder Adresse (https://…).",
                "Model or address (https://…) is missing.", "还缺少模型或地址（https://…）。")),
            Page::Mind if provider && self.lacks_key() => Some(self.t(
                "Der Schlüssel des Anbieters fehlt noch.",
                "The key of the provider is missing.", "还缺少服务商的密钥。")),
            Page::Summary if self.is_blocked => Some(self.t(
                "Nudgeling läuft gerade. Bitte beende es (Rechtsklick auf die Figur, „Platz machen“, „Beenden“).",
                "Nudgeling is running. Please quit it (right-click the figure, “Make room”, “Quit”).", "Nudgeling 正在运行。请先退出（右键点击角色，“让开”，“退出”）。")),
            Page::Summary if self.free.is_some_and(|free| free < self.sizes.1) => Some(self.t(
                "Auf dem Laufwerk ist nicht genug Platz.",
                "There is not enough space on the drive.", "磁盘空间不足。")),
            _ => None,
        }
    }

    fn order(&self) -> Order {
        let mut wishes = self.wishes;
        wishes.microphone &= self.plan.ears;
        wishes.remembers_titles &= wishes.reads_titles;
        Order {
            plan: self.plan,
            provider: (self.plan.brain == Brain::Provider).then(|| self.provider.clone()),
            wishes,
            figure: self.figure.clone(),
            data_dir: self.data_dir.clone(),
            card: self.hardware.card.as_ref().map(|card| card.name.clone()),
            installation: self.installation.clone(),
        }
    }

    fn begin(&mut self, ctx: &egui::Context) {
        self.page = Page::Work;
        let ctx = ctx.clone();
        // The old one ends before the new one touches the same files.
        self.job = None;
        self.job = Some(Job::start(self.order(), move || ctx.request_repaint()));
    }

    /// Draws the page and handles its buttons.
    pub fn show(&mut self, ui: &mut Ui) {
        nudgeling_stage_ui::style::set_language(ui.ctx(), self.wishes.ui_language);
        if self.page == Page::Work
            && self
                .job
                .as_ref()
                .is_some_and(|job| job.progress().step == Step::Done)
        {
            self.page = Page::Done;
            // Nothing needs it any more.
            self.provider.key.clear();
        }
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, BACK.to_opaque());
        egui::Panel::bottom("buttons")
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(28, 16)))
            .show_separator_line(false)
            .show(ui, |ui| self.buttons(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 28,
                right: 28,
                top: 22,
                bottom: 0,
            }))
            .show(ui, |ui| {
                self.head(ui);
                ui.add_space(12.0);
                ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Room for the scroll bar.
                        ui.set_width(ui.available_width() - 10.0);
                        match self.page {
                            Page::Welcome => self.welcome(ui),
                            Page::Mind => self.mind(ui),
                            Page::Speech => self.speech(ui),
                            Page::Figure => self.figure_and_settings(ui),
                            Page::Summary => self.summary(ui),
                            Page::Work => self.work(ui),
                            Page::Done => self.done(ui),
                        }
                    });
            });
    }

    fn head(&self, ui: &mut Ui) {
        let title = match self.page {
            Page::Welcome => self.t(
                "Willkommen bei Nudgeling",
                "Welcome to Nudgeling",
                "欢迎使用 Nudgeling",
            ),
            Page::Mind => self.t(
                "Womit soll es denken?",
                "What should it think with?",
                "用什么来思考？",
            ),
            Page::Speech => self.t("Stimme und Ohren", "Voice and ears", "声音和听力"),
            Page::Figure => self.t("Figur und Verhalten", "Figure and behavior", "角色和行为"),
            Page::Summary => self.t("Alles richtig so?", "All right like this?", "这样可以吗？"),
            Page::Work => self.t("Wird eingerichtet", "Setting up", "正在设置"),
            Page::Done => self.t("Fertig!", "Done!", "完成！"),
        };
        ui.horizontal(|ui| {
            let font = nudgeling_stage_ui::style::title_font(ui.ctx());
            ui.label(
                egui::RichText::new(title).font(egui::FontId::new(TITLE_PX + 5.0, font.family)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let at = STEPS.iter().position(|page| *page == self.page);
                let at = at.unwrap_or(STEPS.len());
                for step in (0..STEPS.len()).rev() {
                    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 9.0), egui::Sense::hover());
                    let color = if step <= at { ACCENT } else { CARD };
                    ui.painter().circle_filled(rect.center(), 4.0, color);
                }
            });
        });
    }

    fn buttons(&mut self, ui: &mut Ui) {
        let size = vec2(130.0, 38.0);
        let obstacle = self.obstacle();
        if let Some(why) = obstacle {
            text(ui, why, BAD, SMALL_PX);
            ui.add_space(4.0);
        }
        let step = STEPS.iter().position(|page| *page == self.page);
        let (is_over, has_failed) = self.job.as_ref().map_or((true, false), |job| {
            let step = job.progress().step;
            (step.is_over(), step.is_over() && step != Step::Done)
        });
        ui.horizontal(|ui| {
            let back = match self.page {
                Page::Work if is_over => Some(Page::Summary),
                _ => step.and_then(|step| step.checked_sub(1)).map(|i| STEPS[i]),
            };
            if self.page == Page::Work && !is_over {
                let label = self.t("Abbrechen", "Cancel", "取消");
                if Button::new(label, Kind::Normal).sized(ui, size).clicked()
                    && let Some(job) = &self.job
                {
                    job.cancel();
                }
            } else if let Some(back) = back
                && Button::new(self.t("Zurück", "Back", "返回"), Kind::Normal)
                    .sized(ui, size)
                    .clicked()
            {
                self.open(back);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match self.page {
                Page::Summary if self.is_blocked => {
                    let label = self.t("Nochmal prüfen", "Check again", "再次检查");
                    if Button::new(label, Kind::Accent).sized(ui, size).clicked() {
                        self.open(Page::Summary);
                    }
                }
                Page::Summary => {
                    let label = if self.sizes.0 > 0 {
                        self.t("Herunterladen", "Download", "下载")
                    } else {
                        self.t("Einrichten", "Set up", "设置")
                    };
                    let button = Button::new(label, Kind::Accent).enabled(obstacle.is_none());
                    if button.sized(ui, size).clicked() {
                        self.begin(&ui.ctx().clone());
                    }
                }
                Page::Work if has_failed => {
                    let label = self.t("Weitermachen", "Go on", "继续");
                    if Button::new(label, Kind::Accent).sized(ui, size).clicked() {
                        self.begin(&ui.ctx().clone());
                    }
                }
                Page::Work => {}
                Page::Done => {
                    let label = self.t("Schließen", "Close", "关闭");
                    if Button::new(label, Kind::Accent).sized(ui, size).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                _ => {
                    let button = Button::new(self.t("Weiter", "Next", "下一步"), Kind::Accent)
                        .enabled(obstacle.is_none());
                    if button.sized(ui, size).clicked()
                        && let Some(next) = step.and_then(|step| STEPS.get(step + 1))
                    {
                        self.open(*next);
                    }
                }
            });
        });
    }
}

/// Those that come along and those of the user in the data directory.
fn figures(data_dir: &Path) -> Vec<Figure> {
    let mut all: Vec<Figure> = FIGURES
        .iter()
        .map(|(file, name, picture)| Figure {
            file: (*file).into(),
            name: (*name).into(),
            picture: Some(picture),
            texture: None,
        })
        .collect();
    let own = std::fs::read_dir(data_dir.join("avatars"))
        .into_iter()
        .flatten()
        .flatten();
    let mut own: Vec<PathBuf> = own.map(|entry| entry.path()).collect();
    own.sort();
    for path in own {
        let is_model = path.extension().is_some_and(|ending| {
            ["vrm", "glb"]
                .iter()
                .any(|e| ending.eq_ignore_ascii_case(e))
        });
        let (Some(file), Some(name)) = (path.file_name(), path.file_stem()) else {
            continue;
        };
        let file = file.to_string_lossy().into_owned();
        if is_model && all.iter().all(|figure| figure.file != file) {
            all.push(Figure {
                file,
                name: name.to_string_lossy().replace('_', " "),
                picture: None,
                texture: None,
            });
        }
    }
    all
}

/// Color of numbers that do not fit.
const fn warn_if(bad: bool) -> Color32 {
    if bad { BAD } else { DIM }
}
