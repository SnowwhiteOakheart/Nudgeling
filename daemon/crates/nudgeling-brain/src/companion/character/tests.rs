use super::super::CompanionState;
use super::*;
use crate::dates::moment;
use jiff::ToSpan as _;

const NIA: &str = "C:/figures/Nia_Quill.vrm";

fn at(day: i64) -> Now {
    Now::at(&(moment(3, 1, 15, 0) + day.days()))
}

fn figure(file: &str) -> Companion {
    let mut c = Companion::new(CompanionState::default(), Temperament::default(), 5, at(0));
    c.is_figure(file);
    c
}

fn treated(file: &str, lesson: Lesson, days: i64) -> Companion {
    let mut c = figure(file);
    for day in 0..days {
        for _ in 0..30 {
            c.learns(lesson, at(day));
        }
    }
    c
}

#[test]
fn the_figures_of_the_program_differ() {
    let files = [
        "snowwhite_oakheart.vrm",
        "nia_quill.vrm",
        "lyra_sternenhain.vrm",
        "finn_flinkfuss.vrm",
        "leo_winter.vrm",
    ];
    let strongest: Vec<Trait> = files.map(|f| figure(f).traits().showing()[0]).to_vec();
    assert_eq!(
        strongest,
        [
            Trait::Affectionate,
            Trait::Cheeky,
            Trait::Shy,
            Trait::Cocky,
            Trait::Moody
        ]
    );
}

#[test]
fn a_stranger_has_a_character_that_stays() {
    for n in 0..200 {
        let file = format!("own{n}.glb");
        let traits = figure(&file).traits();
        assert_eq!(traits, figure(&format!("D:\\x\\{file}")).traits());
        assert_eq!(traits.showing().len(), 2, "{traits:?}");
        let both = traits.of(Trait::Cocky) >= SHOWS && traits.of(Trait::Shy) >= SHOWS;
        assert!(!both, "{traits:?}");
    }
}

#[test]
fn how_it_is_treated_shapes_it_slowly() {
    let before = figure(NIA).traits();
    let one_day = treated(NIA, Lesson::Teased, 1).traits();
    let grew = one_day.of(Trait::Cheeky) - before.of(Trait::Cheeky);
    assert!((0.0..=PER_DAY + 1e-4).contains(&grew), "{grew}");

    let teased = treated("lyra_sternenhain.vrm", Lesson::Teased, 14).traits();
    assert!(teased.of(Trait::Cheeky) >= 0.5, "{teased:?}");
    let petted = treated("leo_winter.vrm", Lesson::Petted, 14).traits();
    assert!(petted.of(Trait::Affectionate) > petted.of(Trait::Moody));
}

#[test]
fn stays_within_bounds_whatever_happens() {
    for lesson in [Lesson::Teased, Lesson::PrankMinded, Lesson::LeftAlone] {
        let c = treated(NIA, lesson, 400);
        let nature = c.state.characters.nature().expect("known");
        assert!(nature.shift.iter().all(|s| s.abs() <= FURTHEST));
        assert!(
            Trait::ALL
                .iter()
                .all(|t| (0.0..=1.0).contains(&c.traits().of(*t)))
        );
    }
}

#[test]
fn every_figure_keeps_its_own_and_can_go_back() {
    let mut c = treated(NIA, Lesson::Scolded, 20);
    let shaped = c.traits();
    c.is_figure("finn_flinkfuss.vrm");
    assert_eq!(c.traits(), figure("finn_flinkfuss.vrm").traits());
    c.is_figure(NIA);
    assert_eq!(c.traits(), shaped);
    assert!(c.portrait(UiLanguage::De).has_changed);

    let json = serde_json::to_string(c.state()).expect("json");
    let state = serde_json::from_str(&json).expect("state");
    let again = Companion::new(state, Temperament::default(), 1, at(30));
    assert_eq!(again.traits(), shaped, "after a restart");

    c.forgets_character();
    assert_eq!(c.traits(), figure(NIA).traits());
    assert!(!c.portrait(UiLanguage::En).has_changed);
}

#[test]
fn an_older_choice_of_the_user_lives_on() {
    let mut c = Companion::new(CompanionState::default(), Temperament::Lazy, 5, at(0));
    c.is_figure(NIA);
    assert_eq!(c.temperament(), Temperament::Lazy);
    c.is_figure("finn_flinkfuss.vrm");
    assert_eq!(c.temperament(), Temperament::Playful, "only the first one");
}

#[test]
fn a_trait_that_takes_over_changes_its_pace() {
    assert_eq!(figure("leo_winter.vrm").temperament(), Temperament::Lazy);
    let petted = treated("leo_winter.vrm", Lesson::Petted, 30);
    assert_eq!(petted.temperament(), Temperament::Cuddly);
}

#[test]
fn it_can_learn_to_like_a_food() {
    // Curious ones do not like tea.
    let mut c = figure(NIA);
    assert_eq!(c.tastes(Food::Tea, at(0)), Taste::Disliked);
    for day in 0..12 {
        c.tastes(Food::Tea, at(day));
    }
    assert_eq!(c.tastes(Food::Tea, at(20)), Taste::Fine);
    let mut c = figure(NIA);
    for _ in 0..40 {
        c.tastes(Food::Tea, at(0));
    }
    assert_eq!(c.tastes(Food::Tea, at(0)), Taste::Disliked, "not in a day");
}

#[test]
fn speaks_as_it_is() {
    let words = Words::of(nudgeling_protocol::Language::De).expect("german");
    let mut nia = figure(NIA);
    let said: Vec<String> = (0..40)
        .filter_map(|_| nia.character_words(Moment::Poked, 1.0))
        .collect();
    assert!((10..40).contains(&said.len()), "{}", said.len());
    let cheeky = words.lines(Moment::Poked, Trait::Cheeky);
    assert!(said.iter().all(|line| cheeky.contains(line)));

    let nobody = Companion::new(CompanionState::default(), Temperament::Shy, 5, at(0))
        .character_words(Moment::Poked, 1.0);
    assert_eq!(nobody, None, "no figure is there yet");
}

#[test]
fn some_get_along_and_some_clash() {
    let with = |host: &str, guest: &str| figure(host).chemistry_with(guest);
    assert_eq!(
        with("leo_winter.vrm", "finn_flinkfuss.vrm"),
        Some(Chemistry::Clash)
    );
    assert_eq!(with(NIA, "finn_flinkfuss.vrm"), Some(Chemistry::Banter));
    let mut leo = figure("leo_winter.vrm");
    assert!(leo.chemistry_words("finn_flinkfuss.vrm").is_some());
    assert_eq!(leo.manner_of("finn_flinkfuss.vrm"), Manner::Boastful);
    // A guest that lived here comes as it became.
    let mut c = treated("finn_flinkfuss.vrm", Lesson::Scolded, 40);
    c.is_figure(NIA);
    assert_ne!(c.manner_of("finn_flinkfuss.vrm"), Manner::Boastful);
}

#[test]
fn tells_the_menu_and_the_model() {
    let c = treated("lyra_sternenhain.vrm", Lesson::Played, 20);
    let portrait = c.portrait(UiLanguage::De);
    assert!(
        portrait
            .lines
            .iter()
            .any(|l| l.contains("stärker geworden")),
        "{portrait:?}"
    );
    assert!(
        portrait
            .lines
            .iter()
            .any(|l| l.contains("schwächer geworden: schüchtern"))
    );
    let note = figure(NIA)
        .character_note(PromptLanguage::En)
        .expect("a note");
    assert!(note.contains("very cheeky"), "{note}");
}

#[test]
fn a_nature_from_before_there_was_a_television_is_kept() {
    let mut nature = Nature::default();
    nature.pastimes[1] = 0.25;
    nature.shift[2] = 0.125;
    let mut json = serde_json::to_value(&nature).expect("JSON");
    json["pastimes"].as_array_mut().expect("a list").pop();
    let read: Nature = serde_json::from_value(json).expect("still readable");
    assert_eq!(read, nature);
}

#[test]
fn the_user_decides_what_it_is_like() {
    let mut c = treated(NIA, Lesson::Petted, 20);
    let grown = c.traits();
    let mut levels = grown.levels();
    assert_eq!(levels.all().len(), Trait::ALL.len());
    levels.shy = 90;
    levels.cheeky = 0;
    c.sets_traits(levels);
    assert_eq!(c.traits().levels(), levels);
    assert_eq!(
        c.traits().of(Trait::Affectionate),
        grown.of(Trait::Affectionate),
        "what was not touched stays as it grew"
    );
    assert_eq!(c.temperament(), Temperament::Shy, "it lives like that too");
    assert!(c.portrait(UiLanguage::De).has_changed);
    // It goes on growing from there.
    for day in 30..50 {
        for _ in 0..30 {
            c.learns(Lesson::Praised, at(day));
        }
    }
    assert!(c.traits().of(Trait::Shy) < 0.8);
    c.forgets_character();
    assert_eq!(c.traits(), figure(NIA).traits());
}

#[test]
fn the_user_writes_who_it_is() {
    let mut c = figure(NIA);
    assert_eq!(c.story_prompt(PromptLanguage::De), None);
    c.is_told_who_it_is("  Du warst Seefahrerin.\nDu sagst oft \u{7}Ahoi. ");
    assert_eq!(c.story(), "Du warst Seefahrerin.\nDu sagst oft Ahoi.");
    let prompt = c.story_prompt(PromptLanguage::En).expect("a story");
    assert!(prompt.contains("Seefahrerin") && prompt.contains("rules"));
    // Stored with it, and everybody has their own.
    let stored = serde_json::to_string(c.state()).expect("json");
    let state: CompanionState = serde_json::from_str(&stored).expect("state");
    let mut c = Companion::new(state, Temperament::default(), 5, at(0));
    c.is_figure("leo_winter.vrm");
    assert_eq!(c.story(), "");
    c.is_figure(NIA);
    assert!(c.portrait(UiLanguage::De).story.contains("Ahoi"));
    c.is_told_who_it_is(&"x".repeat(9000));
    assert_eq!(c.story().len(), LONGEST_STORY);
    c.forgets_character();
    assert_eq!(c.story(), "");
}
