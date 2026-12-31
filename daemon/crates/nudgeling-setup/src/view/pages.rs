//! What stands on the pages.

use eframe::egui::{self, ComboBox, TextEdit, Ui, vec2};
use nudgeling_daemon::voice_config::RemoteApi;
use nudgeling_protocol::{Language, UiLanguage};
use nudgeling_stage_ui::style::{BAD, DIM, SMALL_PX, TEXT, TEXT_PX, WAITING};
use nudgeling_stage_ui::widgets::{Button, Kind, card, row, switch, text};

use super::parts::{bar, choice, portrait, size, time_left};
use super::{Assistant, warn_if};
use crate::catalog::{Backend, Brain, LIBRARIES, LIBRARIES_TITLE, Plan, Role, Voice};
use crate::config::suggested_model;
use crate::job::Step;

/// Languages of the figure as their speakers call them.
const fn own_name(language: Language) -> &'static str {
    match language {
        Language::De => "Deutsch",
        Language::En => "English",
        Language::Fr => "Français",
        Language::Es => "Español",
        Language::It => "Italiano",
        Language::Pt => "Português",
        Language::Ru => "Русский",
        Language::Zh => "中文",
        Language::Ja => "日本語",
        Language::Ko => "한국어",
    }
}

impl Assistant {
    const fn language(&self) -> UiLanguage {
        self.wishes.ui_language
    }

    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for language in UiLanguage::ALL {
                let is_chosen = self.wishes.ui_language == language;
                let button = Button::new(language.own_name(), Kind::Choice).selected(is_chosen);
                if button.sized(ui, vec2(100.0, 32.0)).clicked() {
                    self.wishes.ui_language = language;
                    if self.before.settings.is_none() {
                        // Somebody new wants to talk in it as well.
                        self.wishes.figure_language = language.spoken();
                    }
                }
            }
        });
        ui.add_space(10.0);
        text(
            ui,
            self.t(
                "Nudgeling ist eine kleine Figur, die auf deinem Desktop lebt: Sie läuft herum, sitzt auf \
                 Fenstern, spielt mit dir und kann mit dir sprechen. Auf den nächsten Seiten suchst du aus, \
                 womit sie denkt und spricht. Heruntergeladen wird erst, wenn du am Ende zustimmst.",
                "Nudgeling is a small figure that lives on your desktop: it walks around, sits on windows, \
                 plays with you and can talk to you. On the next pages you choose what it thinks and speaks \
                 with. Nothing is downloaded before you agree at the end.", "Nudgeling 是生活在你桌面上的小角色：它四处走动，坐在窗口上，陪你玩，还能和你说话。在接下来的几页中，你可以选择它用什么来思考和说话。在你最后同意之前，不会下载任何东西。"),
            TEXT,
            TEXT_PX,
        );
        ui.add_space(10.0);
        self.card_found(ui);
        if self.installation.is_some() {
            ui.add_space(4.0);
            self.where_to(ui);
        }
    }

    /// The graphics card and what it means.
    fn card_found(&self, ui: &mut Ui) {
        let (title, help) = match &self.hardware.card {
            Some(found) => (
                format!("{}, {} GB", found.name, found.memory.div_ceil(1 << 30)),
                match self.hardware.backend {
                    Backend::Cuda => self.t(
                        "Modelle, die du herunterlädst, laufen darauf. Eure Gespräche bleiben dann auf deinem Computer.",
                        "Models you download run on it. Your talks then stay on your computer.", "你下载的模型会在它上面运行，这样你们的对话就留在你的电脑上。"),
                    Backend::Vulkan if self.hardware.is_driver_old => self.t(
                        "Mit einem neueren Treiber (ab 580) wären die Modelle deutlich schneller. Du kannst ihn \
                         vorher aktualisieren und den Assistenten dann noch einmal öffnen.",
                        "With a newer driver (580 or later) the models would be much faster. You can update it \
                         first and open the assistant again.", "使用较新的驱动程序（580 或更高）时，模型会快得多。你可以先更新驱动，然后再次打开本向导。"),
                    Backend::Vulkan => self.t(
                        "Die Modelle laufen darauf über Vulkan. Das ist noch wenig erprobt und langsamer als \
                         auf einer NVIDIA-Karte.",
                        "The models run on it through Vulkan. That is not much tested yet and slower than on an \
                         NVIDIA card.", "模型会通过 Vulkan 在它上面运行。这种方式测试还不多，也比 NVIDIA 显卡慢。"),
                },
            ),
            None => (
                self.t("Keine Grafikkarte erkannt", "No graphics card found", "未检测到显卡").into(),
                self.t(
                    "Ohne sie sind eigene Modelle zu langsam. Nudgeling lebt auch ohne Sprachmodell.",
                    "Without one, models of your own are too slow. Nudgeling lives without a language model too.", "没有显卡，本地模型会太慢。没有语言模型，Nudgeling 也能生活。"),
            ),
        };
        row(ui, &title, help, 0.0, |_| {});
    }

    fn where_to(&mut self, ui: &mut Ui) {
        let title = self.t("Ordner", "Folder", "文件夹");
        let change = self.t("Ändern", "Change", "更改");
        let link = self.t(
            "Verknüpfung auf dem Desktop",
            "Shortcut on the desktop",
            "在桌面上创建快捷方式",
        );
        let Some(it) = &mut self.installation else {
            return;
        };
        let folder = it.folder.display().to_string();
        let wants_other = row(ui, title, folder.as_str(), 90.0, |ui| {
            Button::new(change, Kind::Inner)
                .sized(ui, vec2(90.0, 32.0))
                .clicked()
        });
        if wants_other && let Some(chosen) = rfd::FileDialog::new().pick_folder() {
            // Into a folder of its own, whatever is in the chosen one.
            it.folder = if chosen.ends_with("Nudgeling") {
                chosen
            } else {
                chosen.join("Nudgeling")
            };
        }
        if switch(ui, link, "", it.on_desktop, true) {
            it.on_desktop = !it.on_desktop;
        }
    }

    pub(super) fn mind(&mut self, ui: &mut Ui) {
        let best = Plan::recommended(self.hardware.memory(), self.hardware.backend).brain;
        let language = self.language();
        let options = [
            (
                Brain::Gemma,
                "Gemma 4 12B",
                self.t(
                    "Spricht sehr gut Deutsch, sieht Bilder und bedient alle Werkzeuge. Von Google.",
                    "Speaks well, sees pictures and uses all tools. By Google.", "语言能力很好，能看图片，会使用所有工具。来自 Google。"),
            ),
            (
                Brain::GemmaSmall,
                self.t("Gemma 4 12B, kompakt", "Gemma 4 12B, compact", "Gemma 4 12B，精简版"),
                self.t(
                    "Dasselbe Modell, stärker verkleinert. Fast so gut, für Karten mit 12 GB.",
                    "The same model, compressed more. Almost as good, for cards with 12 GB.", "同一个模型，压缩得更多。效果几乎一样好，适合 12 GB 的显卡。"),
            ),
            (
                Brain::Qwen,
                "Qwen3.5 4B",
                self.t(
                    "Klein und schnell, dafür ungenauer und im Deutschen manchmal holprig. Von Alibaba.",
                    "Small and fast, but less precise. By Alibaba.", "小而快，但没那么准确。来自阿里巴巴。"),
            ),
            (
                Brain::Provider,
                self.t("Anbieter im Internet", "Provider on the internet", "互联网上的服务商"),
                self.t(
                    "Mit deinem eigenen Schlüssel. Eure Gespräche und was es sich über dich merkt gehen dann an \
                     diesen Anbieter; er berechnet dir die Nutzung.",
                    "With your own key. Your talks and what it remembers about you then go to this provider, who \
                     charges you for it.", "使用你自己的密钥。你们的对话以及它记住的关于你的内容会发送给该服务商，并由其向你收费。"),
            ),
            (
                Brain::None,
                self.t("Ohne Sprachmodell", "No language model", "不使用语言模型"),
                self.t(
                    "Es lebt, spielt und versteht feste Sätze (Wecker, Spiele, Fenster), führt aber keine \
                     Gespräche.",
                    "It lives, plays and understands fixed phrases (alarms, games, windows), but does not hold \
                     conversations.", "它会生活、玩耍，也听得懂固定语句（例如游戏和窗口），但不能聊天。"),
            ),
        ];
        let show_option = |ui: &mut Ui, plan: &mut Plan, brain, title, help, badge| {
            // With the voice as it is: that decides whether there is room for eyes.
            let models = Plan { brain, ..*plan }.models();
            let bytes: u64 = (models.iter())
                .filter(|m| matches!(m.role, Role::Mind | Role::Eyes))
                .map(|m| m.file.size)
                .sum();
            let note = if bytes > 0 {
                size(bytes, language)
            } else {
                String::new()
            };
            if choice(ui, title, help, &note, badge, plan.brain == brain) {
                plan.brain = brain;
            }
        };
        let recommended = self.t("Empfohlen", "Recommended", "推荐");
        for (brain, title, help) in options {
            let badge = (brain == best).then_some(recommended);
            show_option(ui, &mut self.plan, brain, title, help, badge);
            if brain == Brain::Provider && self.plan.brain == brain {
                self.provider_fields(ui);
            }
        }
        if self.is_from_store {
            self.memory_needed(ui);
            return;
        }
        ui.add_space(12.0);
        text(
            ui,
            self.t(
                "Unzensierte Modelle (auf eigene Gefahr)",
                "Uncensored models (at your own risk)",
                "未审查模型（风险自负）",
            ),
            WAITING,
            TEXT_PX,
        );
        text(
            ui,
            self.t(
                "Von der Community geänderte Varianten ohne Sicherheitsfilter. Sie können unerwünschte, \
                 unpassende oder falsche Antworten geben; die Nutzung erfolgt auf eigene Gefahr.",
                "Community-modified variants without safety filters. They can produce unwanted, \
                 inappropriate or inaccurate replies; use them at your own risk.",
                "由社区修改、去除了安全过滤器的版本。它们可能生成不希望出现、不恰当或错误的回答；使用风险自负。",
            ),
            WAITING,
            SMALL_PX,
        );
        ui.add_space(4.0);
        let uncensored = [
            (
                Brain::GemmaUncensored,
                self.t(
                    "Gemma 4 12B, unzensiert",
                    "Gemma 4 12B, uncensored",
                    "Gemma 4 12B，未审查",
                ),
                self.t(
                    "Unzensierte QAT-Variante (HauhauCS Balanced), sieht Bilder und nutzt Werkzeuge. \
                     Für Karten ab 16 GB.",
                    "Uncensored QAT variant (HauhauCS Balanced), sees pictures and uses tools. For \
                     cards with 16 GB or more.",
                    "未审查的 QAT 版本（HauhauCS Balanced），能看图片并使用工具。适合 16 GB 及以上显卡。",
                ),
            ),
            (
                Brain::GemmaSmallUncensored,
                self.t(
                    "Gemma 4 12B, kompakt, unzensiert",
                    "Gemma 4 12B, compact, uncensored",
                    "Gemma 4 12B，精简未审查",
                ),
                self.t(
                    "Unzensierte Heretic-Variante (IQ3_XS), stärker verkleinert, für Karten mit 12 GB.",
                    "Uncensored Heretic variant (IQ3_XS), compressed more, for cards with 12 GB.",
                    "未审查的 Heretic 版本（IQ3_XS），压缩得更多，适合 12 GB 显卡。",
                ),
            ),
            (
                Brain::QwenUncensored,
                self.t(
                    "Qwen3.5 4B, unzensiert",
                    "Qwen3.5 4B, uncensored",
                    "Qwen3.5 4B，未审查",
                ),
                self.t(
                    "Kleine, schnelle unzensierte Variante (HauhauCS Aggressive), dafür ungenauer.",
                    "Small, fast uncensored variant (HauhauCS Aggressive), but less precise.",
                    "小而快的未审查版本（HauhauCS Aggressive），但没那么准确。",
                ),
            ),
        ];
        for (brain, title, help) in uncensored {
            show_option(ui, &mut self.plan, brain, title, help, None);
        }
        self.memory_needed(ui);
    }

    fn provider_fields(&mut self, ui: &mut Ui) {
        let model = self.t("Modell", "Model", "模型");
        let address = self.t("Adresse", "Address", "地址");
        let key = self.t("Schlüssel", "Key", "密钥");
        let hint = if self.has_key_already() {
            self.t("schon gespeichert", "stored already", "已保存")
        } else {
            self.t(
                "kommt in den Passwortspeicher von Windows",
                "goes into the password store of Windows",
                "会保存到 Windows 的凭据存储中",
            )
        };
        let provider = &mut self.provider;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                for (api, name) in [
                    (RemoteApi::Anthropic, "Anthropic"),
                    (RemoteApi::Gemini, "Google Gemini"),
                    (RemoteApi::Openai, "OpenAI & Co."),
                ] {
                    let button = Button::new(name, Kind::Choice).selected(provider.api == api);
                    if button.sized(ui, vec2(120.0, 30.0)).clicked() && provider.api != api {
                        provider.api = api;
                        provider.model = suggested_model(api).into();
                        // It belongs to the other one.
                        provider.key.clear();
                    }
                }
            });
            let mut field = |label: &str, value: &mut String, hint: &str, is_secret: bool| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(80.0, 26.0), egui::Sense::hover());
                    ui.painter().text(
                        rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(TEXT_PX),
                        TEXT,
                    );
                    let edit = TextEdit::singleline(value)
                        .hint_text(hint)
                        .password(is_secret)
                        .margin(vec2(8.0, 5.0))
                        .desired_width(f32::INFINITY);
                    let response = ui.add(edit);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, label)
                    });
                });
            };
            if provider.api == RemoteApi::Openai {
                field(address, &mut provider.url, "https://…/v1", false);
            }
            field(model, &mut provider.model, "", false);
            field(key, &mut provider.key, hint, true);
        });
    }

    /// How much graphics memory the choice takes.
    fn memory_needed(&self, ui: &mut Ui) {
        if !self.plan.is_local() {
            return;
        }
        ui.add_space(4.0);
        let language = self.language();
        // Cards are sold by the binary gigabyte.
        let needs = size(
            self.plan.needs() * 1000 / 1024 * 1000 / 1024 * 1000 / 1024,
            language,
        );
        let has = self.plan.memory.div_ceil(1 << 30);
        let fits = self.plan.fits();
        let mut words = match language {
            UiLanguage::De => format!("Grafikspeicher zusammen: etwa {needs} von {has} GB."),
            UiLanguage::En => format!("Graphics memory in all: about {needs} of {has} GB."),
            UiLanguage::Zh => format!("显存合计：约 {needs}，共 {has} GB。"),
        };
        if !fits {
            words.push(' ');
            words.push_str(self.t(
                "Das ist zu viel für deine Karte, es würde sehr langsam oder gar nicht laufen.",
                "That is too much for your card, it would be very slow or not run at all.",
                "这超出了你的显卡能力，会非常慢或根本无法运行。",
            ));
        }
        if fits && self.plan.has_mind() && !self.plan.sees() {
            words.push(' ');
            words.push_str(self.t(
                "Damit es auch Fenster und Bilder ansehen kann, reicht er so nicht; ohne Stimme oder Ohren \
                 vielleicht schon.",
                "It is not enough to look at windows and pictures as well; without voice or ears it may be.", "这样不足以让它再查看窗口和图片；去掉语音或听力也许就够了。"));
        }
        text(ui, &words, warn_if(!fits), SMALL_PX);
    }

    pub(super) fn speech(&mut self, ui: &mut Ui) {
        let best = Plan::recommended(self.hardware.memory(), self.hardware.backend).voice;
        let language = self.language();
        for (voice, title, help) in [
            (
                Voice::Large,
                self.t("Große Stimme", "Large voice", "大语音模型"),
                self.t(
                    "Klingt am lebendigsten. Qwen3-TTS mit 1,7 Milliarden Parametern.",
                    "Sounds most alive. Qwen3-TTS with 1.7 billion parameters.",
                    "听起来最生动。Qwen3-TTS，17 亿参数。",
                ),
            ),
            (
                Voice::Small,
                self.t("Kleine Stimme", "Small voice", "小语音模型"),
                self.t(
                    "Gut verständlich, braucht 1 GB weniger Grafikspeicher.",
                    "Easy to understand, needs 1 GB less graphics memory.",
                    "清晰易懂，少用 1 GB 显存。",
                ),
            ),
            (
                Voice::Off,
                self.t("Stumm", "Silent", "无声"),
                self.t(
                    "Es schreibt in Sprechblasen.",
                    "It writes into speech bubbles.",
                    "它用对话气泡写字。",
                ),
            ),
        ] {
            let plan = Plan {
                brain: Brain::None,
                voice,
                ears: false,
                ..self.plan
            };
            let bytes: u64 = plan.models().iter().map(|m| m.file.size).sum();
            let note = if bytes > 0 {
                size(bytes, language)
            } else {
                String::new()
            };
            let badge = (voice == best).then(|| self.t("Empfohlen", "Recommended", "推荐"));
            if choice(ui, title, help, &note, badge, self.plan.voice == voice) {
                self.plan.voice = voice;
            }
        }
        ui.add_space(6.0);
        let ears = switch(
            ui,
            self.t(
                "Versteht gesprochene Sprache",
                "Understands spoken words",
                "听得懂说话",
            ),
            self.t(
                "Mit Whisper auf deinem Computer (574 MB). Ohne kannst du ihm schreiben.",
                "With Whisper on your computer (574 MB). Without it you can write to it.",
                "在你的电脑上使用 Whisper（574 MB）。没有它，你可以打字交流。",
            ),
            self.plan.ears,
            true,
        );
        if ears {
            self.plan.ears = !self.plan.ears;
        }
        let microphone = switch(
            ui,
            self.t(
                "Mikrofon von Anfang an",
                "Microphone from the start",
                "一开始就打开麦克风",
            ),
            self.t(
                "Du kannst es jederzeit im Menü der Figur ausschalten.",
                "You can switch it off in the menu of the figure at any time.",
                "你随时可以在角色的菜单中关闭它。",
            ),
            self.wishes.microphone && self.plan.ears,
            self.plan.ears,
        );
        if microphone {
            self.wishes.microphone = !self.wishes.microphone;
        }
        let title = self.t("Sprache der Figur", "Language of the figure", "角色的语言");
        let language = &mut self.wishes.figure_language;
        row(ui, title, "", 140.0, |ui| {
            let list = ComboBox::from_id_salt("language")
                .width(130.0)
                .selected_text(own_name(*language))
                .show_ui(ui, |ui| {
                    for other in Language::ALL {
                        ui.selectable_value(language, other, own_name(other));
                    }
                });
            list.response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::ComboBox, true, title)
            });
        });
        self.memory_needed(ui);
    }

    pub(super) fn figure_and_settings(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for index in 0..self.figures.len() {
                let figure = &mut self.figures[index];
                if figure.texture.is_none() {
                    figure.texture = figure
                        .picture
                        .and_then(|png| load_texture(ui.ctx(), &figure.file, png));
                }
                let is_chosen = self.figure.as_ref() == Some(&figure.file);
                if portrait(ui, &figure.name, figure.texture.as_ref(), is_chosen) {
                    self.figure = Some(self.figures[index].file.clone());
                }
            }
        });
        ui.add_space(6.0);
        let t = |german, english, chinese| self.t(german, english, chinese);
        let switches = [
            (
                t("Lebhaft", "Lively", "活跃"),
                t(
                    "Kommt von selbst näher, schaut dir zu und bemerkt neue Fenster.",
                    "Comes closer by itself, watches you and notices new windows.",
                    "会自己靠近，看着你，并注意到新窗口。",
                ),
                self.wishes.lively,
                true,
            ),
            (
                t("Fenster anstupsen", "Nudge windows", "轻推窗口"),
                t(
                    "Schiebt mal ein Fenster, höchstens zweimal pro Stunde.",
                    "Pushes a window now and then, at most twice an hour.",
                    "偶尔推一下窗口，每小时最多两次。",
                ),
                self.wishes.nudges_windows,
                true,
            ),
            (
                t(
                    "Bemerkt, dass du tippst",
                    "Notices that you type",
                    "注意到你在打字",
                ),
                t(
                    "Es zählt nur Tastendrücke. Welche Taste es war, erfährt es nicht.",
                    "It only counts key presses. It never learns which key it was.",
                    "它只统计按键次数，永远不会知道按的是哪个键。",
                ),
                self.wishes.notices_typing,
                true,
            ),
            (
                t(
                    "Fenstertitel ansehen",
                    "Look at window titles",
                    "查看窗口标题",
                ),
                t(
                    "Für passende Bemerkungen. Dafür wird kein Titel gespeichert.",
                    "For fitting remarks. No title is stored for that.",
                    "用来说出合适的话。为此不会保存任何标题。",
                ),
                self.wishes.reads_titles,
                true,
            ),
            (
                t(
                    "Fenstertitel merken",
                    "Remember window titles",
                    "记住窗口标题",
                ),
                t(
                    "Du stimmst zu, dass Titel und Dauer deiner Fenster 30 Tage lang auf diesem Computer \
                     gespeichert und dem Sprachmodell mitgegeben werden, auch einem Anbieter im Internet, falls \
                     du einen gewählt hast. Private Browserfenster und Passwortmanager bleiben außen vor. Beim \
                     Ausschalten wird alles gelöscht.",
                    "You agree that title and duration of your windows are stored on this computer for 30 days \
                     and given to the language model, also to a provider on the internet if you chose one. \
                     Private browser windows and password managers are left out. Switching it off deletes \
                     everything.",
                    "你同意将窗口的标题和使用时长在这台电脑上保存 30 天，并提供给语言模型；如果你选择了互联网上的服务商，也会提供给它。浏览器隐私窗口和密码管理器不包括在内。关闭此项会删除全部记录。",
                ),
                self.wishes.remembers_titles && self.wishes.reads_titles,
                self.wishes.reads_titles,
            ),
        ];
        for (index, (title, help, on, enabled)) in switches.into_iter().enumerate() {
            if switch(ui, title, help, on, enabled) {
                let wishes = &mut self.wishes;
                let changed = match index {
                    0 => &mut wishes.lively,
                    1 => &mut wishes.nudges_windows,
                    2 => &mut wishes.notices_typing,
                    3 => &mut wishes.reads_titles,
                    _ => &mut wishes.remembers_titles,
                };
                *changed = !*changed;
            }
        }
        if !self.wishes.reads_titles {
            // No consent that comes back unasked.
            self.wishes.remembers_titles = false;
        }
        text(
            ui,
            self.t(
                "Alles davon kannst du später im Menü der Figur ändern.",
                "You can change all of this later in the menu of the figure.",
                "这些以后都可以在角色的菜单中更改。",
            ),
            DIM,
            SMALL_PX,
        );
    }

    pub(super) fn summary(&self, ui: &mut Ui) {
        let language = self.language();
        let mut lines: Vec<(String, String)> = Vec::new();
        if self.plan.brain.is_uncensored() {
            text(
                ui,
                self.t(
                    "Hinweis: Du hast ein unzensiertes Community-Modell ohne Sicherheitsfilter gewählt. Es \
                     stammt nicht vom ursprünglichen Hersteller; die Nutzung erfolgt auf eigene Gefahr.",
                    "Note: You chose an uncensored community model without safety filters. It does not come \
                     from the original author; use it at your own risk.",
                    "提示：你选择了由社区修改、没有安全过滤器的未审查模型。它并非来自原作者；使用风险自负。",
                ),
                WAITING,
                SMALL_PX,
            );
        }
        if self.needs_libraries {
            lines.push((
                format!("{LIBRARIES_TITLE} (Microsoft)"),
                size(LIBRARIES.size, language),
            ));
        }
        for runtime in self.plan.runtimes() {
            lines.push((
                format!("{} (MIT, GitHub)", runtime.title),
                size(runtime.size(), language),
            ));
        }
        for model in self.plan.models() {
            lines.push((
                format!("{} ({}, Hugging Face)", model.title, model.licence),
                size(model.file.size, language),
            ));
        }
        if self.plan.brain == Brain::Provider {
            let host = match self.provider.api {
                RemoteApi::Openai => self.provider.url.trim(),
                RemoteApi::Anthropic => "Anthropic",
                RemoteApi::Gemini => "Google",
            };
            lines.push((
                self.t(
                    "Gespräche gehen an diesen Anbieter",
                    "Talks go to this provider",
                    "对话会发送给该服务商",
                )
                .into(),
                format!("{host}, {}", self.provider.model.trim()),
            ));
        }
        if lines.is_empty() {
            lines.push((
                self.t(
                    "Es wird nichts heruntergeladen.",
                    "Nothing is downloaded.",
                    "不会下载任何内容。",
                )
                .into(),
                String::new(),
            ));
        }
        card(ui, |ui| {
            for (name, value) in lines {
                ui.horizontal(|ui| {
                    text(ui, &name, TEXT, TEXT_PX);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        text(ui, &value, DIM, TEXT_PX);
                    });
                });
            }
        });
        let (load, disk) = self.sizes;
        let mut words = match language {
            UiLanguage::De => format!("Noch zu laden: {}.", size(load, language)),
            UiLanguage::En => format!("Left to load: {}.", size(load, language)),
            UiLanguage::Zh => format!("还需下载：{}。", size(load, language)),
        };
        if let Some(free) = self.free {
            let (needs, free) = (size(disk, language), size(free, language));
            words.push_str(&match language {
                UiLanguage::De => format!(" Platzbedarf {needs}, frei sind {free}."),
                UiLanguage::En => format!(" It takes {needs}, {free} are free."),
                UiLanguage::Zh => format!("需要 {needs} 空间，可用 {free}。"),
            });
        }
        text(ui, &words, TEXT, TEXT_PX);
        if self.needs_libraries {
            text(
                ui,
                self.t(
                    "Deinem Windows fehlen Dateien von Microsoft, ohne die Sprachmodell und Stimme nicht \
                     starten. Sie werden mit installiert, zu den Lizenzbedingungen von Microsoft. Windows \
                     fragt dabei einmal um Erlaubnis.",
                    "Your Windows lacks files from Microsoft without which the language model and the voice do \
                     not start. They are installed as well, under Microsoft's licence terms. Windows asks \
                     for permission once.", "你的 Windows 缺少一些 Microsoft 文件，没有它们，语言模型和语音无法启动。它们会一并安装，适用 Microsoft 的许可条款。安装时 Windows 会请求一次许可。"),
                WAITING,
                SMALL_PX,
            );
        }
        let folder = self.data_dir.display();
        let words = match language {
            UiLanguage::De => format!(
                "Modelle, Einstellungen und Erinnerungen liegen in {folder}. Was du dort schon hast, wird \
                 weiterverwendet. Jede Datei wird nach dem Laden auf Echtheit geprüft."
            ),
            UiLanguage::En => format!(
                "Models, settings and memories are kept in {folder}. What you have there already is used. \
                 Every file is checked after it was loaded."
            ),
            UiLanguage::Zh => format!(
                "模型、设置和记忆保存在 {folder}。那里已有的内容会继续使用。每个文件下载后都会校验。"
            ),
        };
        text(ui, &words, DIM, SMALL_PX);
        if let Some(it) = &self.installation {
            let words = format!(
                "{} {}",
                self.t(
                    "Das Programm kommt nach",
                    "The program goes to",
                    "程序将安装到"
                ),
                it.folder.display()
            );
            text(ui, &words, DIM, SMALL_PX);
        }
        if self.plan.is_local() && !self.plan.fits() {
            self.memory_needed(ui);
        }
    }

    pub(super) fn work(&self, ui: &mut Ui) {
        let language = self.language();
        let Some(job) = &self.job else {
            return;
        };
        let now = job.progress();
        let words = match &now.step {
            Step::Starting => self
                .t("Es geht los …", "Here we go …", "开始了……")
                .to_owned(),
            Step::Installing => self
                .t(
                    "Das Programm wird eingerichtet …",
                    "Installing the program …",
                    "正在安装程序……",
                )
                .into(),
            Step::Checking(what) => {
                format!(
                    "{what}: {}",
                    self.t("wird geprüft …", "checking …", "正在校验……")
                )
            }
            Step::Loading(what) => {
                format!(
                    "{what}: {}",
                    self.t("wird geladen …", "loading …", "正在下载……")
                )
            }
            Step::Unpacking(what) => {
                format!(
                    "{what}: {}",
                    self.t("wird ausgepackt …", "unpacking …", "正在解压……")
                )
            }
            Step::Libraries => format!(
                "{LIBRARIES_TITLE}: {}",
                self.t(
                    "wird installiert. Bitte erlaube es, wenn Windows fragt …",
                    "installing. Please allow it when Windows asks …",
                    "正在安装。Windows 询问时请允许……"
                )
            ),
            Step::Writing => self
                .t(
                    "Einstellungen werden geschrieben …",
                    "Writing the settings …",
                    "正在写入设置……",
                )
                .into(),
            Step::Done => String::new(),
            Step::Cancelled => self
                .t(
                    "Angehalten. Was schon geladen ist, bleibt für das nächste Mal.",
                    "Stopped. What was loaded stays for the next time.",
                    "已停止。已下载的内容会保留到下次使用。",
                )
                .into(),
            Step::Failed(_) => self
                .t(
                    "Das hat nicht geklappt.",
                    "That did not work.",
                    "没有成功。",
                )
                .into(),
        };
        text(ui, &words, TEXT, TEXT_PX);
        ui.add_space(6.0);
        #[expect(clippy::cast_precision_loss)]
        let share = if now.total == 0 {
            0.0
        } else {
            now.done as f32 / now.total as f32
        };
        bar(ui, share);
        let mut words = format!(
            "{} / {}",
            size(now.done.min(now.total), language),
            size(now.total, language)
        );
        if matches!(now.step, Step::Loading(_))
            && let Some(left) = time_left(now.total.saturating_sub(now.done), now.speed, language)
        {
            words.push_str("  ·  ");
            words.push_str(&left);
        }
        if now.total > 0 {
            text(ui, &words, DIM, SMALL_PX);
        }
        if let Step::Failed(why) = &now.step {
            ui.add_space(6.0);
            text(ui, why, BAD, SMALL_PX);
            text(
                ui,
                self.t(
                    "„Weitermachen“ setzt dort fort, wo es aufgehört hat.",
                    "“Go on” continues where it stopped.",
                    "“继续”会从中断的地方接着进行。",
                ),
                DIM,
                SMALL_PX,
            );
        }
        if !now.step.is_over() {
            // Speed and time go on even if nothing arrives.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    pub(super) fn done(&mut self, ui: &mut Ui) {
        text(
            ui,
            self.t(
                "Nudgeling ist eingerichtet. Beim ersten Start lädt es seine Modelle, das kann eine Minute \
                 dauern; die Figur ist sofort da.",
                "Nudgeling is set up. On its first start it loads its models, which can take a minute; the \
                 figure is there at once.", "Nudgeling 已设置完成。首次启动时它会加载模型，可能需要一分钟；角色会立刻出现。"),
            TEXT,
            TEXT_PX,
        );
        ui.add_space(8.0);
        let start = switch(
            ui,
            self.t(
                "Nudgeling jetzt starten",
                "Start Nudgeling now",
                "现在启动 Nudgeling",
            ),
            "",
            self.wants_start,
            true,
        );
        if start {
            self.wants_start = !self.wants_start;
        }
        text(
            ui,
            self.t(
                "Rechtsklick auf die Figur öffnet ihr Rad. Diesen Assistenten findest du im Startmenü als \
                 „Nudgeling einrichten“, wenn du später andere Modelle möchtest.",
                "Right-click the figure to open its wheel. You find this assistant in the start menu as “Set up \
                 Nudgeling” if you want other models later.", "右键点击角色可以打开它的轮盘菜单。如果以后想换其他模型，可以在开始菜单中找到本向导：“设置 Nudgeling”。"),
            DIM,
            SMALL_PX,
        );
        if self.plan.backend == Backend::Vulkan && self.plan.is_local() {
            text(
                ui,
                self.t(
                    "Über Vulkan dauert die allererste Antwort besonders lange.",
                    "With Vulkan the very first answer takes especially long.",
                    "使用 Vulkan 时，第一次回答会特别慢。",
                ),
                WAITING,
                SMALL_PX,
            );
        }
    }
}

fn load_texture(ctx: &egui::Context, name: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    let picture = image::load_from_memory(png).ok()?.into_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    let picture = egui::ColorImage::from_rgba_unmultiplied(size, picture.as_raw());
    Some(ctx.load_texture(name, picture, egui::TextureOptions::LINEAR))
}
