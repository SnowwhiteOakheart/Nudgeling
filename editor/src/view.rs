//! Das Fenster.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use eframe::egui::{
    self, Align, Button, CollapsingHeader, Color32, ComboBox, Frame, Grid, Layout, Margin,
    RichText, ScrollArea, Slider, TextEdit, Ui,
};
use nudgeling_brain::companion::bond::Bond;
use nudgeling_brain::companion::progress::{Skill, Skills};
use nudgeling_protocol::{Temperament, UiLanguage};
use nudgeling_stage_ui::style;
use serde_json::Value;

use crate::data::{self, Figure, Form, NEEDS};
use crate::db::{self, Page, Table};

const DE: UiLanguage = UiLanguage::De;
const FOODS: [&str; 4] = ["Apfel", "Kuchen", "Onigiri", "Tee"];
/// Reihenfolge wie `PASTIMES`; Mitarbeiten und Zuschauen gibt es nur mit dem
/// Nutzer zusammen, dafür zählt die Vorliebe nicht.
const PASTIMES: [(usize, &str); 5] = [
    (0, "Lesen"),
    (1, "Tee trinken"),
    (2, "Angeln"),
    (3, "Schlafen"),
    (6, "Fernsehen"),
];
const TRAITS: [(&str, &str); 6] = [
    ("Frech", "schlagfertig, neckt zurück"),
    ("Übermütig", "selbstsicher und voller Energie"),
    ("Stolz", "hält viel auf sich, hat ungern unrecht"),
    ("Launisch", "schnippisch, dickköpfig, schmollt"),
    ("Anhänglich", "sucht deine Nähe"),
    ("Schüchtern", "zurückhaltend und leise"),
];
/// Höchster Wert, ab dem eine Fertigkeit gemeistert ist.
const MASTERED: u32 = 110;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Character,
    Life,
    Speech,
    Database,
}

#[derive(Debug, Clone)]
enum Job {
    Save,
    Restore(PathBuf),
}

#[derive(Debug, Default)]
struct Look {
    tables: Vec<Table>,
    table: String,
    search: String,
    number: i64,
    page: Page,
    chosen: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Start {
    pub dir: PathBuf,
    /// Wo Figuren liegen.
    pub folders: Vec<PathBuf>,
    pub program: PathBuf,
    pub running: Arc<AtomicBool>,
    /// Sieht genau jetzt nach, ob Nudgeling läuft.
    pub is_running: fn() -> bool,
}

#[derive(Debug)]
pub struct Editor {
    start: Start,
    tab: Tab,
    before: Form,
    now: Form,
    figure: usize,
    look: Look,
    /// Wartet darauf, dass Nudgeling endet.
    waiting: Option<Job>,
    message: Option<(bool, String)>,
}

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).color(style::DIM).size(style::SMALL_PX)
}

fn card(ui: &mut Ui, title: &str, note: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(style::SIDE)
        .corner_radius(style::RADIUS)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(style::TITLE_PX));
            if !note.is_empty() {
                ui.label(small(note));
            }
            ui.add_space(6.0);
            add(ui);
        });
    ui.add_space(8.0);
}

fn percent(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    let mut shown = (*value * 100.0).round();
    let range = (range.start() * 100.0).round()..=(range.end() * 100.0).round();
    let slider = Slider::new(&mut shown, range)
        .step_by(1.0)
        .max_decimals(0)
        .suffix(" %");
    if ui.add(slider).changed() {
        *value = shown / 100.0;
    }
}

const fn temperament_name(temperament: Temperament) -> &'static str {
    match temperament {
        Temperament::Curious => "Neugierig",
        Temperament::Lazy => "Gemütlich",
        Temperament::Playful => "Verspielt",
        Temperament::Cuddly => "Verschmust",
        Temperament::Shy => "Ruhig",
    }
}

impl Editor {
    pub fn new(start: Start) -> Result<Self> {
        let form = Form::read(&start.dir, &start.folders)?;
        let mut editor = Self {
            start,
            tab: Tab::Character,
            before: form.clone(),
            now: form,
            figure: 0,
            look: Look::default(),
            waiting: None,
            message: None,
        };
        editor.look_again();
        Ok(editor)
    }

    pub fn open(&mut self, tab: Tab) {
        self.tab = tab;
    }

    pub fn open_table(&mut self, table: &str, row: Option<usize>) {
        self.tab = Tab::Database;
        table.clone_into(&mut self.look.table);
        self.look.number = 0;
        self.look_again();
        self.look.chosen = row;
    }

    fn is_running(&self) -> bool {
        self.start.running.load(Ordering::Relaxed)
    }

    fn fails(&mut self, err: &anyhow::Error) {
        self.message = Some((false, format!("{err:#}")));
    }

    fn reload(&mut self) {
        let key = self.now.figures.get(self.figure).map(|f| f.key.clone());
        match Form::read(&self.start.dir, &self.start.folders) {
            Ok(form) => {
                self.before = form.clone();
                self.now = form;
                self.figure = key
                    .and_then(|key| self.now.figures.iter().position(|f| f.key == key))
                    .unwrap_or(0);
            }
            Err(err) => self.fails(&err),
        }
        self.look_again();
    }

    fn look_again(&mut self) {
        let look = &mut self.look;
        look.chosen = None;
        let read = data::open_to_look(&self.start.dir).and_then(|conn| {
            let tables = db::tables(&conn)?;
            if !tables.iter().any(|t| t.name == look.table) {
                look.table = tables.first().map(|t| t.name.clone()).unwrap_or_default();
            }
            let page = if look.table.is_empty() {
                Page::default()
            } else {
                db::page(&conn, &look.table, &look.search, look.number)?
            };
            Ok((tables, page))
        });
        match read {
            Ok((tables, page)) => {
                self.look.tables = tables;
                self.look.page = page;
            }
            Err(err) => self.fails(&err),
        }
    }

    /// Speichert sofort, oder sobald Nudgeling beendet ist.
    fn ask(&mut self, job: Job) {
        self.message = None;
        if self.is_running() {
            self.waiting = Some(job);
        } else {
            self.does(&job, false);
        }
    }

    fn does(&mut self, job: &Job, starts: bool) {
        // Die Meldung aus dem Hintergrund kann eine Sekunde alt sein.
        if (self.start.is_running)() {
            self.start.running.store(true, Ordering::Relaxed);
            self.waiting = Some(job.clone());
            return;
        }
        let (done, words) = match job {
            Job::Save => (
                data::save(&self.start.dir, &self.before, &self.now),
                "Gespeichert.",
            ),
            Job::Restore(from) => (
                data::restore(&self.start.dir, from),
                "Früherer Stand ist zurück.",
            ),
        };
        match done {
            Ok(()) => {
                self.reload();
                self.message = Some((true, words.to_owned()));
            }
            Err(err) => self.fails(&err),
        }
        if starts {
            self.starts_program();
        }
    }

    fn starts_program(&mut self) {
        let program = &self.start.program;
        if let Err(err) = Command::new(program).spawn() {
            let words = format!("{} startet nicht: {err}", program.display());
            self.message = Some((false, words));
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if !self.is_running()
            && let Some(job) = self.waiting.take()
        {
            self.does(&job, true);
        }
        ui.spacing_mut().slider_width = 180.0;
        let edge = Frame::new().inner_margin(Margin::symmetric(20, 12));
        egui::Panel::top("tabs").frame(edge).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, name) in [
                    (Tab::Character, "Charakter"),
                    (Tab::Life, "Bindung & Werte"),
                    (Tab::Speech, "Sprechweise"),
                    (Tab::Database, "Datenbank"),
                ] {
                    if ui.selectable_label(self.tab == tab, name).clicked() {
                        self.tab = tab;
                    }
                }
                if matches!(self.tab, Tab::Character | Tab::Life) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.chooses_figure(ui);
                    });
                }
            });
        });
        egui::Panel::bottom("buttons")
            .frame(edge)
            .show(ui, |ui| self.buttons(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().inner_margin(Margin::symmetric(20, 4)))
            .show(ui, |ui| {
                if self.tab == Tab::Database {
                    self.database(ui);
                    return;
                }
                ui.add_enabled_ui(self.waiting.is_none(), |ui| {
                    ScrollArea::vertical()
                        .id_salt(self.tab as u8)
                        .auto_shrink(false)
                        .show(ui, |ui| match self.tab {
                            Tab::Character => self.character(ui),
                            Tab::Life => self.life(ui),
                            Tab::Speech => self.speech(ui),
                            Tab::Database => {}
                        });
                });
            });
    }

    fn chooses_figure(&mut self, ui: &mut Ui) {
        let title = |figure: &Figure| {
            let here = if figure.is_here { "  (gerade da)" } else { "" };
            if figure.name.is_empty() {
                format!("{}{here}", figure.file)
            } else {
                format!("{} – {}{here}", figure.name, figure.file)
            }
        };
        let now = self.now.figures.get(self.figure).map(title);
        ComboBox::from_id_salt("figure")
            .width(260.0)
            .selected_text(now.unwrap_or_default())
            .show_ui(ui, |ui| {
                for (i, figure) in self.now.figures.iter().enumerate() {
                    ui.selectable_value(&mut self.figure, i, title(figure));
                }
            });
    }

    fn buttons(&mut self, ui: &mut Ui) {
        if self.waiting.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    style::WAITING,
                    "Beende jetzt Nudgeling: Symbol neben der Uhr, dann „Beenden“. Danach wird \
                     gespeichert und Nudgeling wieder gestartet.",
                );
                if ui.button("Abbrechen").clicked() {
                    self.waiting = None;
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            let changed = self.before != self.now;
            let save = Button::new("Speichern").fill(style::AREA);
            if ui.add_enabled(changed, save).clicked() {
                self.ask(Job::Save);
            }
            if ui.add_enabled(changed, Button::new("Verwerfen")).clicked() {
                self.now = self.before.clone();
                self.message = None;
            }
            if ui.add_enabled(!changed, Button::new("Neu laden")).clicked() {
                self.message = None;
                self.reload();
            }
            let backups = data::all_backups(&self.start.dir);
            let mut chosen = None;
            ui.add_enabled_ui(!changed && !backups.is_empty(), |ui| {
                ui.menu_button("Früherer Stand …", |ui| {
                    ui.label(small("Setzt alles auf den Stand kurz vor dieser Änderung:"));
                    for path in backups.iter().rev() {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        if ui.button(name).clicked() {
                            chosen = Some(path.clone());
                            ui.close();
                        }
                    }
                });
            });
            if let Some(path) = chosen {
                self.ask(Job::Restore(path));
            }
            let (color, words): (Color32, &str) = match &self.message {
                Some((true, words)) => (style::GOOD, words),
                Some((false, words)) => (style::BAD, words),
                None if changed => (style::WAITING, "Noch nicht gespeichert"),
                None if self.is_running() => (style::DIM, "Nudgeling läuft"),
                None => (style::DIM, "Nudgeling ist beendet"),
            };
            ui.add(egui::Label::new(RichText::new(words).color(color)).wrap());
        });
    }

    fn character(&mut self, ui: &mut Ui) {
        let Some(figure) = self.now.figures.get_mut(self.figure) else {
            ui.label("Keine Figur gefunden.");
            return;
        };
        card(
            ui,
            "Name",
            "Leer: wie er in der Datei der Figur steht.",
            |ui| {
                ui.add(TextEdit::singleline(&mut figure.name).char_limit(40));
            },
        );
        card(
            ui,
            "Eigenschaften",
            "Ab 35 % merkt man sie, ab 65 % sind sie stark. Mehr als 60 Punkte weg vom \
             Ursprung lässt Nudgeling nicht zu. Im Alltag verschieben sie sich langsam weiter.",
            |ui| {
                Grid::new("traits")
                    .num_columns(4)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        for (i, (name, note)) in TRAITS.into_iter().enumerate() {
                            ui.label(name);
                            let range = figure.range(i);
                            percent(ui, &mut figure.traits[i], range);
                            let origin = (figure.origin[i] * 100.0).round();
                            if ui.small_button(format!("Ursprung {origin} %")).clicked() {
                                figure.traits[i] = figure.origin[i];
                            }
                            ui.label(small(note));
                            ui.end_row();
                        }
                    });
            },
        );
        card(
            ui,
            "Temperament",
            "Bestimmt das Tempo ihres Tages, was sie gern tut und was ihr schmeckt.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let own = temperament_name(figure.own_temperament);
                    ui.selectable_value(
                        &mut figure.temperament,
                        None,
                        format!("Von Natur ({own})"),
                    );
                    for one in Temperament::ALL {
                        let name = temperament_name(one);
                        ui.selectable_value(&mut figure.temperament, Some(one), name);
                    }
                });
            },
        );
        card(
            ui,
            "Vorlieben",
            "Kommt zu dem dazu, was ihr Temperament vorgibt. Ein ungeliebtes Essen ist ab 50 % \
             in Ordnung, jedes andere bei 100 % ein Lieblingsessen.",
            |ui| {
                ui.columns(2, |ui| {
                    Grid::new("foods").num_columns(2).show(&mut ui[0], |ui| {
                        for (liking, name) in figure.foods.iter_mut().zip(FOODS) {
                            ui.label(name);
                            percent(ui, liking, 0.0..=1.0);
                            ui.end_row();
                        }
                    });
                    Grid::new("pastimes").num_columns(2).show(&mut ui[1], |ui| {
                        for (i, name) in PASTIMES {
                            ui.label(name);
                            percent(ui, &mut figure.pastimes[i], 0.0..=1.0);
                            ui.end_row();
                        }
                    });
                });
            },
        );
        let (lines, temperament) = figure.preview();
        card(ui, "So gibt sie sich damit", "", |ui| {
            for line in lines {
                ui.label(format!("• {line}"));
            }
            let words = temperament_name(temperament);
            ui.label(format!("• Temperament: {words}"));
            let chosen = figure.temperament.unwrap_or(figure.own_temperament);
            if temperament != chosen {
                ui.label(small(
                    "Eine sehr starke, gewachsene Eigenschaft überstimmt hier das gewählte \
                     Temperament.",
                ));
            }
        });
    }

    fn life(&mut self, ui: &mut Ui) {
        if let Some(figure) = self.now.figures.get_mut(self.figure) {
            if let Some(life) = &mut figure.life {
                let bond = Bond {
                    points: life.points,
                    ..Bond::default()
                };
                let next = bond.next_level_at().map_or_else(
                    || "höchste Stufe".to_owned(),
                    |next| format!("nächste Stufe ab {next} Punkten"),
                );
                let note = format!("Stufe: {} ({next})", bond.title(DE));
                card(ui, "Bindung zu dir", &note, |ui| {
                    Grid::new("bond").num_columns(2).show(ui, |ui| {
                        ui.label("Punkte");
                        let most = life.points.max(1500);
                        ui.add(Slider::new(&mut life.points, 0..=most));
                        ui.end_row();
                        ui.label("Gemeinsame Tage");
                        ui.add(egui::DragValue::new(&mut life.days));
                        ui.end_row();
                    });
                });
                card(
                    ui,
                    "Bedürfnisse",
                    "100 % = rundum zufrieden. Sie sinken danach ganz normal weiter.",
                    |ui| {
                        Grid::new("needs").num_columns(2).show(ui, |ui| {
                            for (content, (_, name)) in life.content.iter_mut().zip(NEEDS) {
                                ui.label(name);
                                percent(ui, content, 0.0..=1.0);
                                ui.end_row();
                            }
                        });
                        if ui.button("Alles auf 100 %").clicked() {
                            life.content = [1.0; 5];
                        }
                    },
                );
            } else {
                card(ui, "Bindung zu dir", "", |ui| {
                    ui.label("Diese Figur hat noch nicht bei dir gelebt.");
                });
            }
        }
        let skills = &mut self.now.skills;
        card(
            ui,
            "Fertigkeiten",
            "Gelten für alle Figuren zusammen. Übung in Punkten, ab 110 gemeistert.",
            |ui| {
                Grid::new("skills").num_columns(3).show(ui, |ui| {
                    for (skill, practice) in Skill::ALL.into_iter().zip(skills) {
                        ui.label(skill.name(DE));
                        let most = (*practice).max(MASTERED);
                        ui.add(Slider::new(practice, 0..=most));
                        let one = serde_json::json!({ data::skill_key(skill): *practice });
                        let level = serde_json::from_value::<Skills>(one)
                            .map_or(0, |skills| skills.level(skill));
                        ui.label(small(format!("Stufe {level} von {}", Skills::TOP)));
                        ui.end_row();
                    }
                });
            },
        );
    }

    fn speech(&mut self, ui: &mut Ui) {
        let Some(prompt) = &mut self.now.prompt else {
            ui.label("In voice.toml steht kein Text zur Sprechweise.");
            return;
        };
        card(
            ui,
            "Wer sie ist und wie sie spricht",
            "Diesen Text bekommt das Sprachmodell vor jedem Gespräch. Er gilt für alle Figuren. \
             „Nudgeling“ wird durch den Namen der Figur ersetzt; Eigenschaften, Laune und \
             Erinnerungen kommen von selbst dazu.",
            |ui| {
                ui.add(
                    TextEdit::multiline(prompt)
                        .desired_rows(14)
                        .desired_width(f32::INFINITY),
                );
                let long = prompt.chars().count();
                ui.label(small(format!(
                    "{long} Zeichen. Kurz und klar wirkt am besten."
                )));
            },
        );
    }

    fn database(&mut self, ui: &mut Ui) {
        let mut again = false;
        ui.horizontal(|ui| {
            let title = |table: &Table| format!("{} ({})", table.title(), table.rows);
            let look = &mut self.look;
            let now = look.tables.iter().find(|t| t.name == look.table);
            ComboBox::from_id_salt("table")
                .width(230.0)
                .selected_text(now.map(title).unwrap_or_default())
                .show_ui(ui, |ui| {
                    for table in &look.tables {
                        let is_now = table.name == look.table;
                        if ui.selectable_label(is_now, title(table)).clicked() && !is_now {
                            table.name.clone_into(&mut look.table);
                            look.number = 0;
                            again = true;
                        }
                    }
                });
            let field = TextEdit::singleline(&mut look.search)
                .hint_text("Suchen …")
                .desired_width(200.0);
            if ui.add(field).changed() {
                look.number = 0;
                again = true;
            }
            if ui.button("Aktualisieren").clicked() {
                again = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pages = ((look.page.found + db::PAGE - 1) / db::PAGE).max(1);
                let next = Button::new("▶");
                if ui.add_enabled(look.number + 1 < pages, next).clicked() {
                    look.number += 1;
                    again = true;
                }
                ui.label(format!("Seite {} von {pages}", look.number + 1));
                if ui.add_enabled(look.number > 0, Button::new("◀")).clicked() {
                    look.number -= 1;
                    again = true;
                }
            });
        });
        ui.label(small(
            "Nur zum Ansehen. Ein Klick auf eine Zeile zeigt sie ganz.",
        ));
        if again {
            self.look_again();
        }
        if self.look.chosen.is_some() {
            egui::Panel::bottom("row")
                .resizable(true)
                .default_size(260.0)
                .show(ui, |ui| self.row(ui));
        }
        let look = &mut self.look;
        ScrollArea::both()
            .id_salt((&look.table, look.number))
            .auto_shrink(false)
            .show(ui, |ui| {
                Grid::new(("rows", &look.table))
                    .striped(true)
                    .show(ui, |ui| {
                        for column in &look.page.columns {
                            ui.label(small(column));
                        }
                        ui.end_row();
                        for (i, row) in look.page.rows.iter().enumerate() {
                            for cell in row {
                                let is_chosen = look.chosen == Some(i);
                                if ui.selectable_label(is_chosen, short(cell)).clicked() {
                                    look.chosen = (!is_chosen).then_some(i);
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
    }

    /// Die gewählte Zeile, ganz.
    fn row(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        let page = &self.look.page;
        let Some(row) = self.look.chosen.and_then(|i| page.rows.get(i)) else {
            return;
        };
        ScrollArea::vertical()
            .id_salt((&self.look.table, "row", self.look.chosen))
            .auto_shrink(false)
            .show(ui, |ui| {
                for (column, cell) in page.columns.iter().zip(row) {
                    let json = serde_json::from_str::<Value>(cell)
                        .ok()
                        .filter(|json| json.is_object() || json.is_array());
                    ui.horizontal(|ui| {
                        ui.label(small(column));
                        if ui.small_button("Kopieren").clicked() {
                            ui.ctx().copy_text(cell.clone());
                        }
                    });
                    match json {
                        Some(json) => tree(ui, &json),
                        None => {
                            ui.add(egui::Label::new(cell.as_str()).selectable(true).wrap());
                        }
                    }
                    ui.add_space(4.0);
                }
            });
    }
}

/// Der Anfang, in einer Zeile.
fn short(cell: &str) -> String {
    const MOST: usize = 70;
    let mut line: String = cell
        .chars()
        .take(MOST)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if cell.chars().nth(MOST).is_some() {
        line.push('…');
    }
    line
}

/// Aufklappbar, was in einem JSON steht.
fn tree(ui: &mut Ui, json: &Value) {
    let entries: Vec<(String, &Value)> = match json {
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| (key.clone(), value))
            .collect(),
        Value::Array(list) => list
            .iter()
            .enumerate()
            .map(|(i, value)| (format!("{}", i + 1), value))
            .collect(),
        _ => Vec::new(),
    };
    for (key, value) in entries {
        let inside = match value {
            Value::Object(map) => map.len(),
            Value::Array(list) => list.len(),
            _ => 0,
        };
        if inside > 0 {
            CollapsingHeader::new(format!("{key}  ({inside})"))
                .id_salt(&key)
                .show(ui, |ui| tree(ui, value));
            continue;
        }
        let words = match value {
            Value::String(text) => text.clone(),
            Value::Null => "–".into(),
            Value::Bool(true) => "ja".into(),
            Value::Bool(false) => "nein".into(),
            Value::Number(number) => match number.as_i64() {
                Some(ms) if key.ends_with("_ms") && ms > 1_000_000_000_000 => db::time(ms),
                Some(number) => number.to_string(),
                None => format!("{:.3}", number.as_f64().unwrap_or(0.0)),
            },
            _ => "leer".into(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(small(key));
            ui.add(egui::Label::new(words).selectable(true).wrap());
        });
    }
}
