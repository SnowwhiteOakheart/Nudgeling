//! Cooks along with the user: goes through a recipe step by step and offers a
//! timer where something has to wait. It knows a few recipes itself, a language
//! model can hand it others. German and English; the recipes are in `cooking/`.

use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nudgeling_brain::llm::ToolSpec;
use nudgeling_protocol::PromptLanguage;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::guessing::number_word;
use crate::parlour::{agrees, letter};
use crate::reflexes::{any_phrase, has, words};

/// The model hands over a recipe with it.
pub(crate) const TOOL: &str = "cook_along";
/// Whoever says nothing about it for so long has stopped cooking.
const PATIENCE: Duration = Duration::from_secs(3 * 60 * 60);
/// So long it waits for the name of a dish.
const CHOOSES: Duration = Duration::from_secs(3 * 60);
/// Longer sentences are no command.
const MOST_WORDS: usize = 6;
/// Longer sentences ask for no recipe.
const MOST_ASKED: usize = 14;
const MOST_PEOPLE: u32 = 20;
/// Of a recipe the model hands over.
const MOST_STEPS: usize = 30;
const MOST_NEEDS: usize = 40;
const MOST_CHARS: usize = 400;
/// The longest timer of a step, a day.
const MOST_MINUTES: u32 = 24 * 60;
/// As long as a task on the list may be.
const TASK_CHARS: usize = 100;

const COOKS: &[&str] = &[
    "kochen",
    "koche",
    "koch",
    "kocht",
    "backen",
    "backe",
    "back",
    "backt",
    "zubereiten",
    "cook",
    "cooking",
    "bake",
    "baking",
];
const RECIPE: &[&str] = &[
    "rezept",
    "rezepte",
    "kochrezept",
    "kochrezepte",
    "recipe",
    "recipes",
];
const MAKES: &[&str] = &["machen", "mache", "macht", "make", "making", "prepare"];

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Recipe {
    title: String,
    /// What the user may call it, in small letters.
    #[serde(default)]
    names: Vec<String>,
    /// For so many people.
    serves: u32,
    /// How much of what, "one/more than one"; 0 stands for no number.
    needs: Vec<(f32, String)>,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Step {
    text: String,
    /// Something has to wait so long.
    #[serde(default)]
    minutes: Option<u32>,
    /// What it says then.
    #[serde(default)]
    rings: String,
}

fn recipes(language: PromptLanguage) -> &'static [Recipe] {
    // The tests read them, so this never fails.
    static GERMAN: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("cooking/recipes_de.json")).unwrap_or_default()
    });
    static ENGLISH: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("cooking/recipes_en.json")).unwrap_or_default()
    });
    match language {
        PromptLanguage::De => &GERMAN,
        PromptLanguage::En => &ENGLISH,
    }
}

/// A step of the cooking, or a question about it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Turn {
    /// What the figure says.
    pub line: String,
    /// Rings after so many minutes with these words.
    pub timer: Option<(u32, String)>,
    /// Goes on the user's list.
    pub shopping: Vec<String>,
    /// The meal is ready.
    pub is_done: bool,
}

impl Turn {
    fn says(line: impl Into<String>) -> Self {
        Self {
            line: line.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone)]
struct Cooking {
    recipe: Recipe,
    /// For so many people.
    people: u32,
    /// `None`: the ingredients are still being put ready.
    at: Option<usize>,
    /// The timer of this step runs, or the user did not want it.
    timer_is_set: bool,
    language: PromptLanguage,
    since: Instant,
}

#[derive(Debug, Default)]
struct State {
    cooking: Option<Cooking>,
    /// It asked what to cook.
    chooses: Option<Instant>,
}

/// What the user wants to hear of the recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wish {
    Next,
    Back,
    Again,
    Needs,
    Shopping,
    Where,
    Timer,
    Wait,
    Stop,
}

fn wish(words: &[&str], waits_for_timer: bool, is_ready: bool) -> Option<Wish> {
    let has = |any| has(words, any);
    let says = |any| any_phrase(words, any);
    #[rustfmt::skip]
    let shopping = has(&["einkaufsliste", "einkaufszettel", "shopping"])
        || has(&["liste", "list"]) && has(&["zutaten", "ingredients"]);
    if shopping {
        return Some(Wish::Shopping);
    }
    if words.len() > MOST_WORDS {
        return None;
    }
    #[rustfmt::skip]
    let stops = has(&["beenden", "beende", "abbrechen", "aufhören", "schluss", "genug", "quit", "cancel", "enough"])
        || has(&["stopp", "stop", "ende", "end"]) && (has(COOKS) || has(RECIPE));
    if stops {
        return Some(Wish::Stop);
    }
    if has(&[
        "nicht", "not", "moment", "warte", "wait", "kein", "keinen", "no",
    ]) {
        let is_about_it = has(&[
            "fertig", "weiter", "bereit", "ready", "done", "moment", "warte", "wait",
        ]);
        return is_about_it.then_some(Wish::Wait);
    }
    #[rustfmt::skip]
    let needs = has(&["zutaten", "ingredients"])
        || says(&["was brauche ich", "was brauch ich", "was brauchen wir", "what do i need", "what do we need"]);
    if needs {
        return Some(Wish::Needs);
    }
    #[rustfmt::skip]
    let place = says(&[
        "welcher schritt", "welchem schritt", "wie viele schritte", "wie weit sind wir", "which step",
        "what step", "how many steps", "how far are we",
    ]);
    if place {
        return Some(Wish::Where);
    }
    if has(&["zurück", "vorheriger", "vorherigen", "previous", "back"]) {
        return Some(Wish::Back);
    }
    #[rustfmt::skip]
    let again = has(&["nochmal", "nochmals", "wiederhole", "wiederhol", "wiederholen", "repeat", "again"])
        || says(&["noch einmal", "noch mal", "wie bitte"]);
    if again {
        return Some(Wish::Again);
    }
    if has(&["timer", "kurzzeitwecker"]) {
        return waits_for_timer.then_some(Wish::Timer);
    }
    #[rustfmt::skip]
    let next = has(&["weiter", "next", "continue"])
        || says(&["nächster schritt", "nächsten schritt", "nächste schritt"])
        || words.len() <= 4 && has(&["fertig", "erledigt", "bereit", "done", "ready"]);
    if next {
        return Some(Wish::Next);
    }
    if words.len() <= 2 && agrees(words) {
        return match (waits_for_timer, is_ready) {
            (true, _) => Some(Wish::Timer),
            (false, true) => Some(Wish::Next),
            // A yes may answer something else.
            (false, false) => None,
        };
    }
    None
}

/// "Für vier Personen", "for two".
fn people(words: &[&str], alone: bool) -> Option<u32> {
    #[rustfmt::skip]
    const PEOPLE: &[&str] = &[
        "personen", "person", "portionen", "portion", "leute", "people", "persons", "servings", "serving",
    ];
    let count = words.windows(2).find_map(|w| {
        let is_meant = PEOPLE.contains(&w[1]) || alone && matches!(w[0], "für" | "for");
        let number = if PEOPLE.contains(&w[1]) { w[0] } else { w[1] };
        let one = matches!(number, "eine" | "einen" | "one").then_some(1);
        is_meant.then(|| one.or_else(|| number_word(number)))?
    })?;
    (1..=MOST_PEOPLE).contains(&count).then_some(count)
}

/// The dish that is named, the longest name first.
fn dish(words: &[&str], language: PromptLanguage) -> Option<&'static Recipe> {
    let split: Vec<&str> = words
        .iter()
        .map(|w| {
            // "Pfannkuchenrezept".
            let bare = w.strip_suffix("rezept").filter(|dish| !dish.is_empty());
            bare.unwrap_or(w)
        })
        .collect();
    let named = recipes(language).iter().filter_map(|recipe| {
        let names = recipe.names.iter().map(String::as_str);
        let longest = names.filter(|name| any_phrase(&split, &[name]));
        Some((longest.map(str::len).max()?, recipe))
    });
    named
        .max_by_key(|(length, _)| *length)
        .map(|(_, recipe)| recipe)
}

/// What a sentence about cooking asks for.
enum Asked {
    Dish(&'static Recipe),
    /// Something to choose from.
    Ideas,
    /// A dish it does not know.
    Unknown,
}

fn asked(words: &[&str], language: PromptLanguage) -> Option<Asked> {
    if words.len() > MOST_ASKED || has(words, &["nicht", "kein", "keine", "not", "don"]) {
        return None;
    }
    #[rustfmt::skip]
    const ASKS: &[&str] = &[
        "lass uns", "wollen wir", "wir wollen", "können wir", "wie macht man", "wie mache ich", "wie kocht man",
        "wie koche ich", "wie backt man", "wie backe ich", "wie koch ich", "hilf mir", "hilfst du mir",
        "kannst du mir", "kannst du mit mir", "ich will", "ich möchte", "ich würde gern", "koch mit mir",
        "koche mit mir", "back mit mir", "backe mit mir", "was soll ich", "was kann ich", "was können wir",
        "was sollen wir", "was koche ich", "let s", "how do i", "how do you", "how to", "help me", "can you help",
        "i want to", "i d like to", "shall we", "can we", "what should i", "what can i", "what can we",
        "cook with me", "bake with me", "teach me",
    ];
    let is_about_recipes = has(words, RECIPE) || words.iter().any(|w| w.ends_with("rezept"));
    let cooks = has(words, COOKS);
    let starts = words.first().is_some_and(|w| COOKS.contains(w));
    let asks = is_about_recipes || starts || any_phrase(words, ASKS);
    if !asks {
        return None;
    }
    if let Some(recipe) = dish(words, language) {
        let is_meant = cooks || is_about_recipes || has(words, MAKES);
        return is_meant.then_some(Asked::Dish(recipe));
    }
    if !cooks && !is_about_recipes {
        return None;
    }
    // Any other word names a dish.
    #[rustfmt::skip]
    const PLAIN: &[&str] = &[
        "lass", "uns", "wollen", "wir", "können", "sollen", "soll", "kann", "kannst", "was", "wie", "ich", "du",
        "mir", "mich", "mit", "beim", "heute", "jetzt", "mal", "zusammen", "gemeinsam", "etwas", "ein", "eine",
        "einen", "denn", "gerade", "hilf", "hilfst", "helfen", "bitte", "will", "möchte", "würde", "gern",
        "gerne", "welche", "kennst", "hast", "zeig", "zeige", "deine", "ideen", "abend", "abendessen", "mittag",
        "mittagessen", "essen", "zum", "leckeres", "schönes", "für", "das", "der", "die", "nach", "let", "s", "us",
        "we", "should", "can", "could", "what", "which", "do", "i", "you", "know", "have", "me", "with", "some",
        "something", "today", "now", "tonight", "together", "please", "help", "a", "an", "for", "dinner",
        "lunch", "to", "want", "would", "d", "like", "any", "your", "show", "shall", "how",
    ];
    let is_plain = words
        .iter()
        .all(|w| has(&[*w], PLAIN) || has(&[*w], COOKS) || has(&[*w], RECIPE));
    Some(if is_plain {
        Asked::Ideas
    } else {
        Asked::Unknown
    })
}

fn amount(amount: f32, language: PromptLanguage) -> String {
    // Nobody weighs out 133.3 grams.
    let step = if amount >= 20.0 { 5.0 } else { 0.5 };
    let rounded = ((amount / step).round() * step).max(step);
    let text = rounded.to_string();
    match language {
        PromptLanguage::De => text.replace('.', ","),
        PromptLanguage::En => text,
    }
}

impl Cooking {
    fn new(recipe: Recipe, people: Option<u32>, language: PromptLanguage, now: Instant) -> Self {
        Self {
            people: people.unwrap_or(recipe.serves),
            recipe,
            at: None,
            timer_is_set: false,
            language,
            since: now,
        }
    }

    fn step(&self) -> Option<&Step> {
        self.recipe.steps.get(self.at?)
    }

    fn waits_for_timer(&self) -> Option<u32> {
        self.step()?.minutes.filter(|_| !self.timer_is_set)
    }

    /// "200 Gramm Mehl".
    fn needs(&self) -> Vec<String> {
        #[expect(clippy::cast_precision_loss, reason = "a few people")]
        let share = self.people as f32 / self.recipe.serves.max(1) as f32;
        let need = |(base, what): &(f32, String)| {
            let count = base * share;
            let (one, more) = what.split_once('/').unwrap_or((what, what));
            if *base <= 0.0 {
                return one.to_owned();
            }
            let count = amount(count, self.language);
            let name = if count == "1" { one } else { more };
            format!("{count} {name}")
        };
        self.recipe.needs.iter().map(need).collect()
    }

    /// The model's recipes say how much in words.
    fn can_be_scaled(&self) -> bool {
        self.recipe.needs.iter().any(|(amount, _)| *amount > 0.0)
    }

    fn says_needs(&self) -> String {
        let list = self.needs().join(", ");
        let (title, people) = (&self.recipe.title, self.people);
        match (self.language, people) {
            (PromptLanguage::De, 1) => format!("{title}, für eine Person. Du brauchst: {list}."),
            (PromptLanguage::De, _) => {
                format!("{title}, für {people} Personen. Du brauchst: {list}.")
            }
            (PromptLanguage::En, 1) => format!("{title}, for one person. You need: {list}."),
            (PromptLanguage::En, _) => {
                format!("{title}, for {people} people. You need: {list}.")
            }
        }
    }

    fn opens(&self) -> String {
        let ready = self.language.pick(
            "Leg alles bereit und sag „weiter“, dann geht es los.",
            "Put it all ready and say “next”, then we start.",
        );
        format!("{} {ready}", self.says_needs())
    }

    fn says_step(&self) -> String {
        let (Some(at), Some(step)) = (self.at, self.step()) else {
            return self.opens();
        };
        let (number, all) = (at + 1, self.recipe.steps.len());
        let mut line = match self.language {
            PromptLanguage::De => format!("Schritt {number} von {all}: {}", step.text),
            PromptLanguage::En => format!("Step {number} of {all}: {}", step.text),
        };
        if let Some(minutes) = self.waits_for_timer() {
            line.push_str(&match self.language {
                PromptLanguage::De => format!(
                    " Sag „Timer“, sobald es so weit ist, dann melde ich mich nach {minutes} Minuten."
                ),
                PromptLanguage::En => format!(
                    " Say “timer” when it is time, and I'll let you know after {minutes} minutes."
                ),
            });
        } else if at == 0 {
            line.push_str(self.language.pick(
                " Sag „weiter“, wenn du so weit bist.",
                " Say “next” when you are ready.",
            ));
        }
        line
    }

    /// The timer of this step runs from now on.
    fn starts_timer(&mut self) -> Option<Turn> {
        let minutes = self.waits_for_timer()?;
        let is_last = self.at.is_some_and(|at| at + 1 >= self.recipe.steps.len());
        let mut rings = self.step()?.rings.clone();
        if rings.is_empty() {
            let over = self.language.pick("Die Zeit ist um!", "Time is up!");
            rings = format!("{}: {over}", self.recipe.title);
        }
        if !is_last {
            rings.push_str(self.language.pick(
                " Sag „weiter“ für den nächsten Schritt.",
                " Say “next” for the next step.",
            ));
        }
        self.timer_is_set = true;
        let line = match self.language {
            PromptLanguage::De => format!("Der Timer läuft: {minutes} Minuten. Ich sag Bescheid!"),
            PromptLanguage::En => {
                format!("The timer is running: {minutes} minutes. I'll tell you!")
            }
        };
        Some(Turn {
            timer: Some((minutes, rings)),
            ..Turn::says(line)
        })
    }

    /// How much of something is needed, if `words` ask for that.
    fn says_how_much(&self, words: &[&str]) -> Option<String> {
        let asks = any_phrase(words, &["wie viel", "wie viele", "how much", "how many"])
            || has(words, &["wieviel", "wieviele"]);
        if !asks {
            return None;
        }
        let needs = self.needs();
        let found = self.recipe.needs.iter().zip(needs).find(|((_, what), _)| {
            let lower = what.to_lowercase();
            let mut names = lower.split(|c: char| !c.is_alphanumeric());
            names.any(|name| name.chars().count() >= 2 && is_a_thing(name) && words.contains(&name))
        });
        found.map(|(_, need)| format!("{need}."))
    }

    /// The needs as tasks, each as long as one may be.
    fn shopping(&self) -> Vec<String> {
        let mut tasks: Vec<String> = Vec::new();
        for need in self.needs() {
            match tasks.last_mut() {
                Some(last) if last.chars().count() + need.chars().count() + 2 <= TASK_CHARS => {
                    last.push_str(", ");
                    last.push_str(&need);
                }
                _ => tasks.push(format!("{}: {need}", self.recipe.title)),
            }
        }
        tasks
    }
}

/// Not a unit or a little word.
fn is_a_thing(name: &str) -> bool {
    #[rustfmt::skip]
    const NONE: &[&str] = &[
        "gramm", "milliliter", "esslöffel", "teelöffel", "prise", "prisen", "dose", "dosen", "stange", "stangen",
        "zum", "und", "etwas", "grams", "milliliters", "tablespoon", "tablespoons", "teaspoon", "teaspoons",
        "pinch", "pinches", "can", "cans", "clove", "cloves", "head", "heads", "of", "for", "and", "little",
    ];
    !NONE.contains(&name)
}

/// Where the two cook. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub(crate) struct Kitchen(Arc<Mutex<State>>);

impl Kitchen {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Goes on with the recipe, or chooses one if it asked for that.
    pub(crate) fn goes_on(&self, text: &str, now: Instant) -> Option<Turn> {
        let lower = text.to_lowercase();
        let words = words(&lower);
        let mut state = self.lock();
        let cooking = state
            .cooking
            .as_mut()
            .filter(|cooking| now.duration_since(cooking.since) < PATIENCE)?;
        let language = cooking.language;
        let waits = cooking.waits_for_timer().is_some();
        let turn = if let Some(line) = cooking.says_how_much(&words) {
            Turn::says(line)
        } else if let Some(count) = people(&words, cooking.at.is_none())
            .filter(|_| words.len() <= MOST_WORDS && cooking.can_be_scaled())
        {
            cooking.people = count;
            Turn::says(cooking.says_needs())
        } else {
            match wish(&words, waits, cooking.at.is_none())? {
                Wish::Next => {
                    let next = cooking.at.map_or(0, |at| at + 1);
                    if next >= cooking.recipe.steps.len() {
                        state.cooking = None;
                        return Some(Turn {
                            is_done: true,
                            ..Turn::says(language.pick(
                                "Geschafft! Guten Appetit, lass es dir schmecken!",
                                "We did it! Enjoy your meal!",
                            ))
                        });
                    }
                    cooking.at = Some(next);
                    cooking.timer_is_set = false;
                    Turn::says(cooking.says_step())
                }
                Wish::Back => {
                    cooking.at = cooking.at.and_then(|at| at.checked_sub(1));
                    // It may still run from the first time.
                    cooking.timer_is_set = false;
                    Turn::says(cooking.says_step())
                }
                Wish::Again => Turn::says(cooking.says_step()),
                Wish::Needs => Turn::says(cooking.says_needs()),
                Wish::Where => {
                    let (at, all) = (
                        cooking.at.map_or(0, |at| at + 1),
                        cooking.recipe.steps.len(),
                    );
                    Turn::says(match language {
                        PromptLanguage::De => format!("Wir sind bei Schritt {at} von {all}."),
                        PromptLanguage::En => format!("We are at step {at} of {all}."),
                    })
                }
                Wish::Shopping => Turn {
                    shopping: cooking.shopping(),
                    ..Turn::says(language.pick(
                        "Die Zutaten stehen jetzt auf deiner Liste.",
                        "The ingredients are on your list now.",
                    ))
                },
                Wish::Timer => cooking.starts_timer()?,
                Wish::Wait => Turn::says(language.pick(
                    "Lass dir Zeit. Sag „weiter“, wenn du so weit bist.",
                    "Take your time. Say “next” when you are ready.",
                )),
                Wish::Stop => {
                    state.cooking = None;
                    return Some(Turn::says(language.pick(
                        "Okay, dann hören wir hier auf. Denk an den Herd!",
                        "Okay, let's stop here. Mind the stove!",
                    )));
                }
            }
        };
        if let Some(cooking) = &mut state.cooking {
            cooking.since = now;
        }
        Some(turn)
    }

    /// Whether a timer of the recipe waits to be started.
    pub(crate) fn waits_for_timer(&self, now: Instant) -> bool {
        let state = self.lock();
        let cooking = state.cooking.as_ref();
        cooking.is_some_and(|c| {
            now.duration_since(c.since) < PATIENCE && c.waits_for_timer().is_some()
        })
    }

    /// Begins to cook if `text` asks for that. `None` as well for a dish it
    /// does not know, see [`Self::knows_not`].
    pub(crate) fn begins(
        &self,
        text: &str,
        language: PromptLanguage,
        now: Instant,
    ) -> Option<Turn> {
        let lower = text.to_lowercase();
        let words = words(&lower);
        let mut state = self.lock();
        let chooses = state.chooses.take();
        let is_choosing = chooses.is_some_and(|since| now.duration_since(since) < CHOOSES);
        let all = recipes(language);
        let recipe = match asked(&words, language) {
            Some(Asked::Dish(recipe)) => recipe,
            Some(Asked::Ideas) => {
                state.chooses = Some(now);
                let names = names(language);
                return Some(Turn::says(match language {
                    PromptLanguage::De => {
                        format!("Zusammen kochen, gern! Ich kenne: {names}. Worauf hast du Lust?")
                    }
                    PromptLanguage::En => {
                        format!("Cooking together, gladly! I know: {names}. What do you fancy?")
                    }
                }));
            }
            _ if is_choosing && words.len() <= MOST_WORDS => {
                dish(&words, language).or_else(|| all.get(letter(&words, all.len())?))?
            }
            _ => return None,
        };
        let people = people(&words, true);
        let cooking = Cooking::new(recipe.clone(), people, language, now);
        let line = cooking.opens();
        state.cooking = Some(cooking);
        Some(Turn::says(line))
    }

    /// Whether `text` asks for a dish it does not know.
    pub(crate) fn is_missing(text: &str, language: PromptLanguage) -> bool {
        let lower = text.to_lowercase();
        matches!(asked(&words(&lower), language), Some(Asked::Unknown))
    }

    /// What it says without a language model to a dish it does not know.
    pub(crate) fn knows_not(
        &self,
        text: &str,
        language: PromptLanguage,
        now: Instant,
    ) -> Option<String> {
        if !Self::is_missing(text, language) {
            return None;
        }
        self.lock().chooses = Some(now);
        let names = names(language);
        Some(match language {
            PromptLanguage::De => {
                format!("Das Rezept kenne ich leider nicht. Ich kann: {names}. Eins davon?")
            }
            PromptLanguage::En => {
                format!("I don't know that recipe, sorry. I can do: {names}. One of those?")
            }
        })
    }

    /// What they cook and where they are, for the model.
    pub(crate) fn note(&self, prompts: PromptLanguage, now: Instant) -> Option<String> {
        let state = self.lock();
        let cooking = state
            .cooking
            .as_ref()
            .filter(|c| now.duration_since(c.since) < PATIENCE)?;
        let (title, needs) = (&cooking.recipe.title, cooking.needs().join(", "));
        let step = cooking.step().map_or("", |step| &step.text);
        Some(match prompts {
            PromptLanguage::De => format!(
                "Du kochst gerade mit dem Nutzer: {title}. Zutaten: {needs}. Aktueller Schritt: \
                 {step} Das Programm führt durch die Schritte, wenn der Nutzer „weiter“ sagt; \
                 beantworte nur Fragen dazu."
            ),
            PromptLanguage::En => format!(
                "You are cooking with the user: {title}. Ingredients: {needs}. Current step: \
                 {step} The program goes through the steps when the user says “next”; only answer \
                 questions about it."
            ),
        })
    }

    /// The tool with which the model hands over a recipe.
    pub(crate) fn spec() -> ToolSpec {
        ToolSpec {
            name: TOOL.into(),
            description:
                "Cook or bake with the user: hand over a complete recipe, and the program \
                guides them through it step by step and offers the timers. Use it when the user \
                wants to cook a dish together or be guided through a recipe."
                    .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "title": {"type": "string", "description": "Name of the dish"},
                    "people": {"type": "integer", "minimum": 1, "maximum": MOST_PEOPLE},
                    "ingredients": {"type": "array", "items": {"type": "string"}, "description": "Each with its amount, like '200 Gramm Mehl'"},
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": {"type": "string", "description": "One step, one or two short spoken sentences"},
                                "minutes": {"type": "integer", "minimum": 1, "maximum": MOST_MINUTES, "description": "Only if something has to wait, cook or bake so long"}
                            },
                            "required": ["text"]
                        }
                    }
                },
                "required": ["title", "people", "ingredients", "steps"]
            }),
        }
    }

    /// The model hands over a recipe.
    pub(crate) fn takes(&self, args: &Value, language: PromptLanguage, now: Instant) -> String {
        match recipe(args) {
            Ok(recipe) => {
                let cooking = Cooking::new(recipe, None, language, now);
                let needs = cooking.needs().join(", ");
                self.lock().cooking = Some(cooking);
                format!(
                    "ready to cook. Tell the user what they need ({needs}) and that they say \
                     '{}' when everything is ready. Do not tell them any step yet: the program \
                     does that.",
                    language.pick("weiter", "next")
                )
            }
            Err(what) => format!("error: {what}"),
        }
    }
}

fn names(language: PromptLanguage) -> String {
    let titles: Vec<&str> = recipes(language).iter().map(|r| r.title.as_str()).collect();
    titles.join(", ")
}

fn recipe(args: &Value) -> Result<Recipe, &'static str> {
    let clean = |value: &Value| -> Option<String> {
        let words: Vec<&str> = value.as_str()?.split_whitespace().collect();
        let text: String = words.join(" ").chars().take(MOST_CHARS).collect();
        (!text.is_empty()).then_some(text)
    };
    let list = |name: &str| args.get(name).and_then(Value::as_array);
    let title = args
        .get("title")
        .and_then(clean)
        .ok_or("'title' is missing")?;
    let needs = list("ingredients").ok_or("'ingredients' are missing")?;
    let steps: Vec<Step> = list("steps")
        .ok_or("'steps' are missing")?
        .iter()
        .filter_map(|step| {
            let text = step.get("text").unwrap_or(step);
            let minutes = step.get("minutes").and_then(Value::as_u64);
            Some(Step {
                text: clean(text)?,
                minutes: minutes
                    .and_then(|m| u32::try_from(m).ok())
                    .filter(|m| (1..=MOST_MINUTES).contains(m)),
                rings: String::new(),
            })
        })
        .take(MOST_STEPS)
        .collect();
    if steps.is_empty() {
        return Err("'steps' are empty");
    }
    let people = args.get("people").and_then(Value::as_u64);
    Ok(Recipe {
        title: title.chars().take(40).collect(),
        names: Vec::new(),
        serves: people
            .and_then(|p| u32::try_from(p).ok())
            .map_or(2, |p| p.clamp(1, MOST_PEOPLE)),
        needs: needs
            .iter()
            .filter_map(|need| Some((0.0, clean(need)?)))
            .take(MOST_NEEDS)
            .collect(),
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::companion::alarms::TEXT_MAX;

    const DE: PromptLanguage = PromptLanguage::De;
    const EN: PromptLanguage = PromptLanguage::En;

    fn cooks(text: &str, language: PromptLanguage) -> (Kitchen, Instant, String) {
        let (kitchen, now) = (Kitchen::default(), Instant::now());
        let line = kitchen.begins(text, language, now).expect(text).line;
        (kitchen, now, line)
    }

    #[test]
    fn every_recipe_can_be_cooked_to_its_end() {
        assert_eq!(recipes(DE).len(), recipes(EN).len());
        for language in [DE, EN] {
            for recipe in recipes(language) {
                let ask = match language {
                    DE => format!("Lass uns {} kochen", recipe.names[0]),
                    EN => format!("Let's cook {}", recipe.names[0]),
                };
                let (kitchen, now, line) = cooks(&ask, language);
                assert!(line.starts_with(&recipe.title), "{ask}: {line}");
                for step in &recipe.steps {
                    let next = language.pick("weiter", "next");
                    let turn = kitchen.goes_on(next, now).expect("a step");
                    assert!(turn.line.contains(&step.text), "{}", turn.line);
                    assert_eq!(kitchen.waits_for_timer(now), step.minutes.is_some());
                    if let Some(minutes) = step.minutes {
                        let turn = kitchen.goes_on("Timer", now).expect("a timer");
                        let (after, rings) = turn.timer.expect("rings");
                        assert_eq!(after, minutes);
                        assert!(rings.starts_with(&step.rings) && !step.rings.is_empty());
                        assert!(rings.chars().count() <= TEXT_MAX, "{rings}");
                        assert!(!kitchen.waits_for_timer(now), "only once");
                    }
                }
                let turn = kitchen.goes_on(language.pick("fertig", "done"), now);
                assert!(turn.is_some_and(|turn| turn.is_done));
                assert!(kitchen.goes_on("weiter", now).is_none(), "it is over");
            }
        }
    }

    #[test]
    fn hears_who_wants_to_cook() {
        for (text, language, title) in [
            ("Wie macht man Pfannkuchen?", DE, "Pfannkuchen"),
            ("Hast du ein Pfannkuchenrezept?", DE, "Pfannkuchen"),
            (
                "Koch mit mir Spaghetti mit Tomatensoße für vier Personen",
                DE,
                "Spaghetti",
            ),
            ("Hilf mir beim Eier kochen", DE, "Gekochte Eier"),
            ("Ich möchte Milchreis kochen", DE, "Milchreis"),
            ("Rezept für Rührei", DE, "Rührei"),
            ("How do I make pancakes?", EN, "Pancakes"),
            ("Let's bake banana bread", EN, "Banana bread"),
            ("Was soll ich heute kochen?", DE, "Zusammen kochen"),
            ("Welche Rezepte kennst du?", DE, "Zusammen kochen"),
            ("What can we cook tonight?", EN, "Cooking together"),
        ] {
            let (.., line) = cooks(text, language);
            assert!(line.starts_with(title), "{text}: {line}");
        }
        let kitchen = Kitchen::default();
        for text in [
            "Ich mag Pfannkuchen",
            "Ich koche gerade",
            "Gestern gab es Reis",
            "Ich will nicht kochen",
            "Lass uns spielen",
            "Rezept für Lasagne",
            "Wie koche ich Gulasch?",
        ] {
            assert_eq!(kitchen.begins(text, DE, Instant::now()), None, "{text}");
        }
        let now = Instant::now();
        assert!(kitchen.knows_not("Rezept für Lasagne", DE, now).is_some());
        assert!(kitchen.knows_not("Ich koche gerade", DE, now).is_none());
        // It named what it knows, so a name is enough.
        assert!(kitchen.begins("Dann Milchreis", DE, now).is_some());
    }

    #[test]
    fn reckons_for_more_people() {
        let (kitchen, now, line) = cooks("Rezept für Pfannkuchen für vier Personen", DE);
        assert!(
            line.contains("400 Gramm Mehl") && line.contains("4 Eier"),
            "{line}"
        );
        let line = kitchen
            .goes_on("Für eine Person bitte", now)
            .expect("less")
            .line;
        assert!(
            line.contains("100 Gramm Mehl") && line.contains("1 Ei,"),
            "{line}"
        );
        assert!(line.contains("0,5 Prisen"), "{line}");
        let line = kitchen.goes_on("Wie viel Milch?", now).expect("milk").line;
        assert_eq!(line, "200 Milliliter Milch.");
        let line = kitchen
            .goes_on("Wie viele Eier brauche ich?", now)
            .expect("eggs")
            .line;
        assert_eq!(line, "1 Ei.");
    }

    #[test]
    fn goes_back_repeats_and_stops() {
        let (kitchen, now, _) = cooks("Lass uns Pfannkuchen machen", DE);
        let says = |text: &str| kitchen.goes_on(text, now).map(|turn| turn.line);
        let first = says("ja").expect("the first step");
        assert!(first.starts_with("Schritt 1"), "{first}");
        assert_eq!(says("Nochmal bitte").as_ref(), Some(&first));
        assert_eq!(says("ja"), None, "may be about something else");
        assert!(says("Ich bin noch nicht fertig").is_some_and(|l| l.contains("Zeit")));
        assert!(says("Nächster Schritt").is_some_and(|l| l.starts_with("Schritt 2")));
        assert!(says("Bei welchem Schritt sind wir?").is_some_and(|l| l.contains("2 von 5")));
        assert_eq!(says("Einen Schritt zurück"), Some(first));
        assert!(says("Was brauche ich?").is_some_and(|l| l.contains("Mehl")));
        assert_eq!(says("Erzähl mir einen Witz"), None);
        let turn = kitchen.goes_on("Setz die Zutaten auf die Einkaufsliste", now);
        let tasks = turn.expect("a list").shopping;
        assert!(
            tasks.iter().all(|t| t.chars().count() <= TASK_CHARS),
            "{tasks:?}"
        );
        assert!(tasks.concat().contains("Mehl") && tasks.concat().contains("Öl"));
        assert!(
            kitchen
                .note(DE, now)
                .is_some_and(|note| note.contains("Pfannkuchen"))
        );
        assert!(kitchen.goes_on("weiter", now + PATIENCE).is_none());
        assert!(says("Hör auf zu kochen, Schluss").is_some());
        assert_eq!(says("weiter"), None);
    }

    #[test]
    fn takes_a_recipe_of_the_model() {
        let (kitchen, now) = (Kitchen::default(), Instant::now());
        let args = json!({
            "title": "Lasagne", "people": 4, "ingredients": ["500 Gramm Hackfleisch", " "],
            "steps": [{"text": "Brat das Hackfleisch an."}, {"text": "Back alles.", "minutes": 40}]
        });
        let told = kitchen.takes(&args, DE, now);
        assert!(
            told.starts_with("ready") && told.contains("Hackfleisch"),
            "{told}"
        );
        assert!(
            kitchen
                .goes_on("weiter", now)
                .is_some_and(|t| t.line.contains("Brat"))
        );
        assert!(
            kitchen
                .goes_on("weiter", now)
                .is_some_and(|t| t.line.contains("40 Minuten"))
        );
        let timer = kitchen.goes_on("Timer an", now).and_then(|turn| turn.timer);
        assert_eq!(timer, Some((40, "Lasagne: Die Zeit ist um!".to_owned())));
        for args in [
            json!({}),
            json!({"title": "x", "ingredients": [], "steps": []}),
        ] {
            assert!(kitchen.takes(&args, DE, now).starts_with("error"));
        }
    }
}
