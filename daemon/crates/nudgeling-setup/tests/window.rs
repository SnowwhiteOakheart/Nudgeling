//! Clicks through the assistant, without a window and without the internet.

use std::path::{Path, PathBuf};

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use nudgeling_daemon::voice_config::{RemoteApi, VoiceConfig};
use nudgeling_protocol::UiLanguage;
use nudgeling_setup::catalog::Backend;
use nudgeling_setup::config::Before;
use nudgeling_setup::hardware::Hardware;
use nudgeling_setup::view::{Assistant, Page, Start};

fn window(
    data_dir: &Path,
    before: Before,
    is_running: fn() -> bool,
) -> Harness<'static, Assistant> {
    let assistant = Assistant::new(Start {
        hardware: Hardware {
            card: None,
            backend: Backend::Vulkan,
            is_driver_old: false,
        },
        data_dir: data_dir.to_owned(),
        before,
        language: UiLanguage::En,
        installation: None,
        is_running,
        has_libraries: || false,
        is_from_store: false,
    });
    let mut harness = Harness::builder()
        .with_size(vec2(720.0, 1000.0))
        .build_ui_state(
            |ui, assistant: &mut Assistant| {
                nudgeling_stage_ui::style::apply(ui.ctx());
                assistant.show(ui);
            },
            assistant,
        );
    harness.run();
    harness
}

fn click(window: &mut Harness<'static, Assistant>, role: Role, label: &str) {
    window.get_by_role_and_label(role, label).click();
    window.run();
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn without_a_card_nothing_is_loaded_and_the_choice_is_written() {
    let folder = folder("window");
    let mut window = window(&folder, Before::default(), || false);
    click(&mut window, Role::Button, "Next");
    assert_eq!(window.state().page(), Page::Mind);
    click(&mut window, Role::Button, "Next");
    click(&mut window, Role::Button, "Next");
    let snow = window.get_by_role_and_label(Role::RadioButton, "Snowwhite Oakheart");
    assert_eq!(snow.accesskit_node().toggled(), Some(Toggled::True));
    click(&mut window, Role::RadioButton, "Nia Quill");
    click(&mut window, Role::CheckBox, "Remember window titles");
    click(&mut window, Role::Button, "Next");
    assert_eq!(window.state().page(), Page::Summary);
    assert!(!folder.exists(), "nothing before the user agrees");
    click(&mut window, Role::Button, "Set up");
    for _ in 0..200 {
        window.step();
        if window.state().page() == Page::Done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(window.state().page(), Page::Done);
    let after = Before::read(&folder);
    let settings = after.settings.expect("settings");
    assert!(settings.remembers_titles && !settings.microphone);
    assert_eq!(settings.ui_language, UiLanguage::En);
    assert_eq!(after.figure.as_deref(), Some("nia_quill.vrm"));
    drop(window);
    std::fs::remove_dir_all(folder).expect("cleaned");
}

#[test]
fn consent_does_not_come_back_unasked() {
    let folder = folder("consent");
    let mut window = window(&folder, Before::default(), || false);
    window.state_mut().open(Page::Figure);
    window.run();
    for label in [
        "Remember window titles",
        "Look at window titles",
        "Look at window titles",
    ] {
        click(&mut window, Role::CheckBox, label);
    }
    let consent = window.get_by_role_and_label(Role::CheckBox, "Remember window titles");
    let toggled = consent.accesskit_node().toggled();
    assert_eq!(toggled, Some(Toggled::False));
}

#[test]
fn a_provider_needs_a_key_of_its_own() {
    let folder = folder("provider");
    // The stored key belongs to Anthropic.
    let mut voice = VoiceConfig::default();
    voice.remote.first.api = RemoteApi::Anthropic;
    voice.remote.first.model = "claude-haiku-5-5".into();
    let before = Before {
        voice: Some(voice),
        ..Before::default()
    };
    let mut window = window(&folder, before, || false);
    click(&mut window, Role::Button, "Next");
    click(&mut window, Role::RadioButton, "Provider on the internet");
    click(&mut window, Role::Button, "Google Gemini");
    let missing = "Model or address (https://…) is missing.";
    assert!(window.query_by_label(missing).is_some());
    window
        .get_by_role_and_label(Role::TextInput, "Model")
        .focus();
    window.run();
    window
        .get_by_role_and_label(Role::TextInput, "Model")
        .type_text("some-model");
    window.run();
    let missing = "The key of the provider is missing.";
    assert!(window.query_by_label(missing).is_some());
    click(&mut window, Role::Button, "Next");
    assert_eq!(window.state().page(), Page::Mind);
    click(&mut window, Role::Button, "Anthropic");
    assert!(window.query_by_label(missing).is_none());
    click(&mut window, Role::Button, "Next");
    assert_eq!(window.state().page(), Page::Speech);
}

#[test]
fn waits_until_nudgeling_is_closed() {
    let folder = folder("running");
    let mut window = window(&folder, Before::default(), || true);
    window.state_mut().open(Page::Summary);
    window.run();
    assert!(window.query_by_label("Set up").is_none());
    click(&mut window, Role::Button, "Check again");
    assert_eq!(window.state().page(), Page::Summary);
    assert!(!folder.exists());
}

#[test]
fn says_what_a_fresh_windows_lacks() {
    let folder = folder("libraries");
    let mut window = window(&folder, Before::default(), || false);
    let label = "Microsoft Visual C++ Redistributable (Microsoft)";
    window.state_mut().open(Page::Summary);
    window.run();
    assert!(
        window.query_by_label(label).is_none(),
        "nothing runs here that needs it"
    );
    window.state_mut().open(Page::Speech);
    window.run();
    click(&mut window, Role::CheckBox, "Understands spoken words");
    window.state_mut().open(Page::Summary);
    window.run();
    assert!(window.query_by_label(label).is_some());
    assert!(!folder.exists(), "nothing before the user agrees");
}

#[test]
fn uncensored_model_warns_in_summary() {
    let folder = folder("uncensored");
    let assistant = Assistant::new(Start {
        hardware: Hardware {
            card: None,
            backend: Backend::Vulkan,
            is_driver_old: false,
        },
        data_dir: folder.clone(),
        before: Before::default(),
        language: UiLanguage::En,
        installation: None,
        is_running: || false,
        has_libraries: || true,
        is_from_store: false,
    });
    let mut window = Harness::builder()
        .with_size(vec2(720.0, 1200.0))
        .build_ui_state(
            |ui, assistant: &mut Assistant| {
                nudgeling_stage_ui::style::apply(ui.ctx());
                assistant.show(ui);
            },
            assistant,
        );
    window.run();
    window.state_mut().open(Page::Mind);
    window.run();
    assert!(
        window
            .query_by_label("Uncensored models (at your own risk)")
            .is_some()
    );
    click(&mut window, Role::RadioButton, "Gemma 4 12B, uncensored");
    window.state_mut().open(Page::Summary);
    window.run();
    assert!(
        window
            .query_by_label("Gemma 4 12B (uncensored) (Gemma, Hugging Face)")
            .is_some()
    );
    assert!(
        window
            .query_by_label(
                "Note: You chose an uncensored community model without safety filters. It does not come from the original author; use it at your own risk."
            )
            .is_some()
    );
    assert!(!folder.exists(), "nothing before the user agrees");
}

#[test]
fn the_store_edition_has_no_uncensored_models() {
    let assistant = Assistant::new(Start {
        hardware: Hardware {
            card: None,
            backend: Backend::Vulkan,
            is_driver_old: false,
        },
        data_dir: folder("store"),
        before: Before::default(),
        language: UiLanguage::En,
        installation: None,
        is_running: || false,
        has_libraries: || true,
        is_from_store: true,
    });
    let mut window = Harness::builder()
        .with_size(vec2(720.0, 1200.0))
        .build_ui_state(
            |ui, assistant: &mut Assistant| {
                nudgeling_stage_ui::style::apply(ui.ctx());
                assistant.show(ui);
            },
            assistant,
        );
    window.run();
    window.state_mut().open(Page::Mind);
    window.run();
    assert!(window.query_all_by_label("Qwen3.5 4B").count() > 0);
    assert!(window.query_all_by_label_contains("ncensored").count() == 0);
}
