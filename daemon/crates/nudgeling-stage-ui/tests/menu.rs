//! The menu and the bubble, clicked without a GPU.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Key, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use nudgeling_protocol::{
    Accessory, Activity, AlarmItem, AppointmentItem, AudioDevice, AudioUse, BlossomColor,
    BoardResult, Card, CardAct, CardGame, CardHand, CardMove, CardPick, CardPlayer, CardSeat,
    CardTable, CardWish, CatchItem, DiaryPage, DropUse, FigureVoice, FirstItem, FirstPhoto, Food,
    HandCard, Keepsake, KeyUse, Language, MemoryItem, MoodLabel, NeedBars, NookNeed, NookPiece,
    OnlineFigure, OpenSheet, PackItem, Paint, SearchProblem, Secret, SheetItem, SheetPart,
    SheetWish, SkillItem, StageToDaemon, TalkItem, TaskItem, Together, UiLanguage, VoiceProblem,
    VoiceState, WeatherProblem, WebPage,
};
use nudgeling_stage_ui::{
    Album, AudioDevices, Bond, DropView, Effect, Everyday, FigureEntry, GarmentEntry, Hours,
    InnerLife, Look, Nook, NotepadView, Page, Question, SearchAccess, Settings, SettingsChange,
    Shortcuts, Sources, Ui, UiEvent, UiInput, Voice,
};

struct State {
    ui: Ui,
    input: UiInput,
    events: Vec<UiEvent>,
    styled: bool,
}

fn input() -> UiInput {
    UiInput {
        connected: true,
        settings: Settings {
            microphone: true,
            volume: 80,
            figure_size: 100,
            quiet_hours: Hours {
                from: 1320,
                to: 480,
            },
            blossom: Some(true),
            blossom_color: Some(BlossomColor::Pink),
            figure_voice: Some(FigureVoice::Vivian),
            starts_with_system: Some(false),
            ..Settings::default()
        },
        voice: Some(Voice {
            state: VoiceState::Ready,
            can_listen: true,
            thinks: true,
            problem: None,
        }),
        audio: Some(AudioDevices {
            outputs: vec![AudioDevice {
                id: "speakers".into(),
                name: "Lautsprecher (Realtek)".into(),
            }],
            inputs: vec![AudioDevice {
                id: "array".into(),
                name: "Mikrofonarray (Realtek)".into(),
            }],
            output: None,
            input: Some(AudioDevice {
                id: "headset".into(),
                name: "Headset (USB)".into(),
            }),
        }),
        mood: Some(MoodLabel::Cheerful),
        bond: Some(Bond {
            title: "gute Freunde".into(),
            days: 12,
            progress: 0.6,
        }),
        inner: Some(InnerLife {
            needs: NeedBars {
                rest: 80,
                food: 12,
                closeness: 55,
                play: 40,
                curiosity: 100,
            },
            feeling: "Hat Hunger und denkt an Kuchen.".into(),
            wish: Some("ein Stück Kuchen".into()),
        }),
        character: vec![
            "Sehr frech und schlagfertig".into(),
            "Ein bisschen stolz".into(),
        ],
        character_changed: true,
        alarms: vec![AlarmItem {
            id: 4,
            text: "10:30 Pizza aus dem Ofen holen".into(),
        }],
        everyday: Everyday {
            appointments: vec![AppointmentItem {
                id: 9,
                text: "morgen, 14:00–15:00: Zahnarzt".into(),
            }],
            ..Everyday::default()
        },
        notepad: Some(sheet("Rede\nLiebe Gäste", 10, 0, 0)),
        tasks: vec![TaskItem {
            id: 7,
            text: "Milch kaufen".into(),
        }],
        accessories: vec![Accessory::None, Accessory::Glasses, Accessory::Headphones],
        things: vec![nudgeling_protocol::Thing {
            name: "karneval/nase".into(),
            title: "Clownsnase".into(),
            file: String::new(),
            place: nudgeling_protocol::WornAt::Eyes,
        }],
        album: Album {
            pages: vec![DiaryPage {
                id: "2026-02-01".into(),
                day: "1.2.2026".into(),
                text: "Es gab Kuchen.".into(),
                looks_back: false,
                photos: Vec::new(),
                doodles: Vec::new(),
            }],
            skills: vec![SkillItem {
                name: "Angeln".into(),
                level: 2,
                progress: 0.4,
            }],
            finds: Vec::new(),
            catches: vec![
                CatchItem {
                    name: "Alter Stiefel".into(),
                    count: 3,
                },
                CatchItem {
                    name: String::new(),
                    count: 0,
                },
            ],
            firsts: vec![
                FirstItem {
                    title: "Zum ersten Mal zusammen getanzt".into(),
                    day: Some("24.12.2026".into()),
                    photo: Some(FirstPhoto {
                        id: "danced".into(),
                        path: "no/such/picture.png".into(),
                    }),
                },
                FirstItem {
                    title: "Zum ersten Mal zusammen Ball gespielt".into(),
                    day: None,
                    photo: None,
                },
            ],
        },
        nook: Nook {
            pieces: vec![
                piece(Keepsake::Plant, "eine Topfpflanze", true, &[]),
                piece(
                    Keepsake::Chest,
                    "eine Schatztruhe",
                    true,
                    &[("eine Münze", 1, 1)],
                ),
                piece(
                    Keepsake::Rug,
                    "ein Knopfteppich",
                    false,
                    &[("ein Knopf", 3, 1)],
                ),
                piece(
                    Keepsake::Crystal,
                    "eine Kristalllampe",
                    false,
                    &[("", 1, 0)],
                ),
            ],
            spots: vec![None, Some(Keepsake::Plant), None, None, None],
            has_place: true,
            is_settled: true,
        },
        memories: vec![
            MemoryItem {
                id: 1,
                text: "Trinkt am liebsten Tee.".into(),
            },
            MemoryItem {
                id: 2,
                text: "Hat eine Monstera, die viel Licht braucht, und einen Bruder namens Max."
                    .into(),
            },
        ],
        talks: vec![TalkItem {
            id: 5,
            when: "21.12.2026, 18:04".into(),
            user: "Meine Schwester hat bald Geburtstag.".into(),
            buddy: "Was schenkst du ihr?".into(),
        }],
        figures: vec![
            FigureEntry {
                file: "a.glb".into(),
                title: "Mia".into(),
            },
            FigureEntry {
                file: "b.glb".into(),
                title: "Kai".into(),
            },
        ],
        current_figure: "a.glb".into(),
        online_figures: Some(vec![
            online("vrm-ada", "Ada Kern", false),
            online("vrm-kai", "KAI", false),
            online("vrm-rem", "Rem", true),
        ]),
        version: "0.1.0".into(),
        ..UiInput::default()
    }
}

fn piece(what: Keepsake, name: &str, is_there: bool, needs: &[(&str, u32, u32)]) -> NookPiece {
    NookPiece {
        what,
        name: name.into(),
        is_there,
        needs: needs
            .iter()
            .map(|(name, count, has)| NookNeed {
                name: (*name).into(),
                count: *count,
                has: *has,
            })
            .collect(),
    }
}

/// The notepad with this text on top.
fn sheet(text: &str, revision: u64, edit: u64, edit_revision: u64) -> Arc<NotepadView> {
    let title = |id, title: &str| SheetItem {
        id,
        title: title.into(),
    };
    Arc::new(NotepadView {
        sheets: vec![title(3, "Rede"), title(2, "Einkauf")],
        open: Some(OpenSheet {
            id: 3,
            revision,
            text: text.into(),
            edit,
            edit_revision,
        }),
        is_writing: false,
        can_undo: false,
        is_reading: false,
    })
}

fn online(id: &str, title: &str, is_fan_made: bool) -> OnlineFigure {
    OnlineFigure {
        id: id.into(),
        title: title.into(),
        megabytes: 15,
        is_fan_made,
    }
}

fn harness(input: UiInput) -> Harness<'static, State> {
    let asian = [
        "C:/Windows/Fonts/YuGothM.ttc",
        "C:/Windows/Fonts/msyh.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    ];
    let mut builder = Harness::builder().with_size(vec2(1280.0, 720.0));
    if !asian.iter().any(|path| Path::new(path).exists()) {
        builder = builder.allow_missing_glyphs();
    }
    let state = State {
        ui: Ui::new(),
        input,
        events: Vec::new(),
        styled: false,
    };
    builder.build_ui_state(
        |ui, state: &mut State| {
            let ctx = ui.ctx().clone();
            if !std::mem::replace(&mut state.styled, true) {
                state.ui.apply_style(&ctx);
            }
            let events = state.ui.show(&ctx, &state.input);
            state.events.extend(events);
        },
        state,
    )
}

fn open(input: UiInput, page: Page) -> Harness<'static, State> {
    let mut h = harness(input);
    h.state_mut().ui.open_menu(page);
    h.run_steps(5);
    h.state_mut().events.clear();
    h
}

/// With the ring open instead, and these buttons of it pressed.
fn ring(input: UiInput, buttons: &[&str]) -> Harness<'static, State> {
    let mut h = harness(input);
    h.state_mut().ui.open_ring();
    h.run_steps(4);
    for button in buttons {
        press(&mut h, button);
    }
    h
}

/// Presses a button of the ring, which nothing scrolls.
fn press(h: &mut Harness<'static, State>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_ok();
    h.run_steps(2);
}

/// The panel below the wheel.
fn talk_rect(h: &Harness<'static, State>) -> Rect {
    *h.state().ui.rects().last().expect("the ring is open")
}

fn click(h: &mut Harness<'static, State>, label: &str) {
    // Long pages scroll.
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    h.run_ok();
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_ok();
    h.run_steps(2);
}

fn switch(h: &mut Harness<'static, State>, label: &str) {
    // Long pages scroll.
    h.get_by_role_and_label(Role::CheckBox, label)
        .scroll_to_me();
    h.run_ok();
    h.get_by_role_and_label(Role::CheckBox, label).click();
    h.run_ok();
    h.run_steps(2);
}

fn events(h: &mut Harness<'static, State>) -> Vec<UiEvent> {
    std::mem::take(&mut h.state_mut().events)
}

/// The book tells all the time which page is open.
fn without_reading(h: &mut Harness<'static, State>) -> Vec<UiEvent> {
    let mut all = events(h);
    all.retain(|event| !matches!(event, UiEvent::DiaryRead(_)));
    all
}

fn changed(change: SettingsChange) -> UiEvent {
    UiEvent::SettingsChanged(change)
}

fn menu_rect(h: &Harness<'static, State>) -> Rect {
    let rects = h.state().ui.rects();
    assert_eq!(rects.len(), 1, "{rects:?}");
    rects[0]
}

#[test]
fn every_page_in_every_language_stays_on_the_screen() {
    let bodies = [(0.0, 0.0), (1160.0, 0.0), (0.0, 420.0), (1160.0, 420.0)];
    for language in UiLanguage::ALL {
        for (x, y) in bodies {
            let mut input = input();
            input.settings.ui_language = language;
            input.body = Rect::from_min_size(pos2(x, y), vec2(120.0, 300.0));
            input.anchor = input.body.center_top();
            let area = input.area;
            let mut h = open(input, Page::Figure);
            for page in Page::ALL {
                h.state_mut().ui.show_page(page);
                h.run_steps(4);
                let rect = menu_rect(&h);
                assert!(
                    area.expand(0.5).contains_rect(rect),
                    "{language:?} {page:?} {rect:?}"
                );
                assert!(rect.width() > 340.0 && rect.height() > 80.0, "{page:?}");
            }
        }
    }
}

#[test]
fn every_voice_state_has_its_words() {
    for state in [
        VoiceState::Off,
        VoiceState::Loading,
        VoiceState::Ready,
        VoiceState::Failed,
        VoiceState::Resting,
    ] {
        for listens in [true, false] {
            let mut input = input();
            input.voice = Some(Voice {
                state,
                can_listen: listens,
                thinks: listens,
                problem: None,
            });
            let h = open(input, Page::Voice);
            assert!(menu_rect(&h).height() > 200.0);
        }
    }
}

#[test]
fn tells_what_is_wrong_with_the_voice() {
    let with = |state, problem| {
        let mut input = input();
        input.voice = input.voice.map(|v| Voice {
            state,
            problem: Some(problem),
            ..v
        });
        open(input, Page::Voice)
    };
    let h = with(VoiceState::Failed, VoiceProblem::NoSpeakers);
    h.get_by_label_contains("gerade kein Wiedergabegerät");
    assert!(h.query_by_label_contains("voice.toml").is_none());
    let h = with(VoiceState::Ready, VoiceProblem::LittleMemory);
    h.get_by_label_contains("Der Grafikspeicher war beim Laden zu voll");
}

#[test]
fn long_lists_scroll() {
    let mut input = input();
    input.memories = (0..40)
        .map(|id| MemoryItem {
            id,
            text: format!("Erinnerung Nummer {id} mit etwas mehr Text dahinter."),
        })
        .collect();
    let area = input.area;
    let mut h = open(input, Page::Tasks);
    let short = menu_rect(&h).height();
    h.state_mut().ui.show_page(Page::Memories);
    h.run_steps(6);
    let rect = menu_rect(&h);
    assert!(area.contains_rect(rect), "{rect:?}");
    // A longer page grows the panel again after a short one, up to its limit.
    assert!(
        rect.height() > 430.0 && rect.height() < 560.0,
        "{rect:?} {short}"
    );
}

#[test]
fn everything_in_the_ring_does_what_it_says() {
    let activity = |activity| UiEvent::Together(Together::Activity { activity });
    let together = UiEvent::Together;
    let all: Vec<(&[&str], UiEvent)> = vec![
        (&["Füttern", "Apfel"], UiEvent::FoodServed(Food::Apple)),
        (&["Füttern", "Kuchen"], UiEvent::FoodServed(Food::Cake)),
        (&["Füttern", "Onigiri"], UiEvent::FoodServed(Food::Onigiri)),
        (&["Füttern", "Tee"], UiEvent::FoodServed(Food::Tea)),
        (&["Spielen", "Verstecken"], UiEvent::HideAndSeek),
        (
            &["Spielen", "Tic-Tac-Toe"],
            UiEvent::MenuWanted(Page::Board),
        ),
        (
            &["Spielen", "Vier gewinnt"],
            UiEvent::MenuWanted(Page::Four),
        ),
        (&["Spielen", "Ball spielen"], together(Together::Ball)),
        (&["Spielen", "Scharade"], together(Together::Charades)),
        (&["Spielen", "Schere, Stein …"], together(Together::Hands)),
        (
            &["Spielen", "Mehr Spiele", "Münze"],
            together(Together::Coin),
        ),
        (
            &["Spielen", "Mehr Spiele", "Würfel"],
            together(Together::Dice),
        ),
        (
            &["Spielen", "Mehr Spiele", "Zahl raten"],
            together(Together::GuessNumber),
        ),
        (
            &["Spielen", "Mehr Spiele", "Glühwürmchen"],
            together(Together::Firefly),
        ),
        (
            &["Spielen", "Mehr Spiele", "Im Takt"],
            together(Together::Rhythm),
        ),
        (
            &["Spielen", "Mehr Spiele", "Karten", "Mau-Mau"],
            together(Together::Cards {
                game: CardGame::MauMau,
            }),
        ),
        (
            &["Spielen", "Mehr Spiele", "Karten", "Last Card"],
            together(Together::Cards {
                game: CardGame::Colors,
            }),
        ),
        (
            &["Spielen", "Mehr Spiele", "Karten", "Blackjack"],
            together(Together::Cards {
                game: CardGame::Blackjack,
            }),
        ),
        (
            &["Spielen", "Mehr Spiele", "Einladen"],
            together(Together::Invite),
        ),
        (&["Beschäftigen", "Tanzen"], together(Together::Dance)),
        (&["Beschäftigen", "Lesen"], activity(Activity::Read)),
        (&["Beschäftigen", "Tee trinken"], activity(Activity::Tea)),
        (&["Beschäftigen", "Angeln"], activity(Activity::Fish)),
        (&["Beschäftigen", "Mitarbeiten"], activity(Activity::Work)),
        (&["Beschäftigen", "Schlafen"], activity(Activity::Sleep)),
        (&["Alltag", "Aufgaben"], UiEvent::MenuWanted(Page::Tasks)),
        (
            &["Alltag", "Notizblock"],
            UiEvent::MenuWanted(Page::Notepad),
        ),
        (
            &["Alltag", "Erinnerungen"],
            UiEvent::MenuWanted(Page::Reminders),
        ),
        (
            &["Alltag", "Termine"],
            UiEvent::MenuWanted(Page::Appointments),
        ),
        (&["Alltag", "Timer"], UiEvent::MenuWanted(Page::Timer)),
        (&["Album"], UiEvent::MenuWanted(Page::Album)),
        (&["Einstellungen"], UiEvent::MenuWanted(Page::Figure)),
        (
            &["Platz machen", "Nach hinten"],
            UiEvent::BehindWanted(true),
        ),
        (&["Platz machen", "Ausblenden"], UiEvent::HideWanted),
        (&["Platz machen", "Beenden"], UiEvent::QuitRequested),
    ];
    for (buttons, event) in all {
        let input = UiInput {
            shortcuts: Some(Shortcuts::default()),
            ..input()
        };
        let mut h = ring(input, buttons);
        let mut seen = events(&mut h);
        seen.retain(|e| *e != UiEvent::RingUsed);
        assert_eq!(seen, [UiEvent::RingClosed, event], "{buttons:?}");
        assert!(h.state().ui.rects().is_empty());
    }
}

#[test]
fn timers_and_the_pomodoro() {
    let mut h = open(input(), Page::Timer);
    click(&mut h, "10 min");
    click(&mut h, "Wecker löschen: 10:30 Pizza aus dem Ofen holen");
    switch(&mut h, "Pomodoro");
    let expected = [
        Together::Timer { minutes: 10 },
        Together::CancelAlarm { id: 4 },
        Together::Pomodoro { on: true },
    ];
    assert_eq!(events(&mut h), expected.map(UiEvent::Together));
    assert!(h.state().ui.is_menu_open());
}

#[test]
fn needs_are_named_for_screen_readers() {
    // Right below the wheel as well, without another click.
    for h in [open(input(), Page::Album), ring(input(), &[])] {
        for bar in ["Energie: 80 %", "Hunger: 12 %", "Neues: 100 %"] {
            h.get_by_label(bar);
        }
        h.get_by_label("Wunsch: ein Stück Kuchen");
    }
}

#[test]
fn the_character_can_be_shaped() {
    let shaped = |traits, story: Option<&str>| UiEvent::CharacterShaped {
        traits,
        story: story.map(str::to_owned),
    };
    let told = UiInput {
        traits: [70, 10, 20, 30, 40, 5].into(),
        story: "Mag Regen.".into(),
        ..input()
    };
    let mut h = open(told, Page::Figure);
    assert!(h.query_by_label("Schüchtern").is_none(), "folded at first");
    click(&mut h, "Selbst bestimmen");
    h.get_by_role_and_label(egui::accesskit::Role::Slider, "Schüchtern")
        .focus();
    h.run();
    h.key_press(egui::Key::ArrowRight);
    h.run();
    let wanted = [70, 10, 20, 30, 40, 10].into();
    assert_eq!(events(&mut h), [shaped(Some(wanted), None)]);
    let text = h.get_by_role_and_label(egui::accesskit::Role::MultilineTextInput, "Persönlichkeit");
    assert_eq!(text.value().as_deref(), Some("Mag Regen."));
    text.focus();
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::MultilineTextInput, "Persönlichkeit")
        .type_text(" Immer.");
    h.run();
    click(&mut h, "Speichern");
    let sent = events(&mut h);
    assert!(
        matches!(&sent[..], [UiEvent::CharacterShaped { traits: None, story: Some(story) }]
            if story.contains("Immer.") && story.contains("Mag Regen.")),
        "{sent:?}"
    );
}

#[test]
fn character_and_what_it_may_notice() {
    let mut h = open(input(), Page::Figure);
    h.get_by_label("Sehr frech und schlagfertig");
    click(&mut h, "Auf Ursprung zurücksetzen");
    assert_eq!(events(&mut h), []);
    click(
        &mut h,
        "Wirklich? Gelerntes und Geschriebenes geht verloren",
    );
    assert_eq!(events(&mut h), [UiEvent::CharacterReset]);
    let unchanged = UiInput {
        character_changed: false,
        ..input()
    };
    let h = open(unchanged, Page::Figure);
    assert!(h.query_by_label("Auf Ursprung zurücksetzen").is_none());
    let mut h = open(input(), Page::Privacy);
    switch(&mut h, "Fenstertitel ansehen");
    switch(&mut h, "Tippen bemerken");
    click(&mut h, "Verhalten");
    switch(&mut h, "Strenge Bedürfnisse");
    let mut all = SettingsChange::default();
    for event in events(&mut h) {
        let UiEvent::SettingsChanged(change) = event else {
            panic!("{event:?}");
        };
        all.merge(&change);
    }
    let expected = SettingsChange {
        reads_titles: Some(true),
        notices_typing: Some(true),
        strict_needs: Some(true),
        ..SettingsChange::default()
    };
    assert_eq!(all, expected);
}

#[test]
fn full_access_warns_and_needs_a_second_click_to_go_on() {
    let with = |full_access| {
        let mut input = input();
        input.settings.full_access = full_access;
        input
    };
    let change = |on| {
        changed(SettingsChange {
            full_access: Some(on),
            ..SettingsChange::default()
        })
    };
    let mut h = open(with(Some(false)), Page::Privacy);
    assert!(h.query_by_label_contains("Achtung").is_some());
    switch(&mut h, "Voller Zugriff ohne Nachfragen");
    assert_eq!(events(&mut h), []);
    click(&mut h, "Verstanden, alles erlauben");
    pause(&mut h);
    assert_eq!(events(&mut h), [change(true)]);
    // Off at once; single things can be switched off meanwhile.
    let mut input = with(Some(true));
    input.settings.reads_titles = true;
    input.settings.remembers_songs = true;
    let mut h = open(input, Page::Privacy);
    switch(&mut h, "Lieder merken");
    pause(&mut h);
    let no_songs = SettingsChange {
        remembers_songs: Some(false),
        ..SettingsChange::default()
    };
    assert_eq!(events(&mut h), [changed(no_songs)]);
    switch(&mut h, "Voller Zugriff ohne Nachfragen");
    pause(&mut h);
    assert_eq!(events(&mut h), [change(false)]);
    // A model on the internet might hear of it.
    let mut h = open(with(None), Page::Privacy);
    assert!(h.query_by_label_contains("ausschließlich").is_some());
    switch(&mut h, "Voller Zugriff ohne Nachfragen");
    assert!(h.query_by_label("Verstanden, alles erlauben").is_none());
}

#[test]
fn chat_is_sent_with_enter_and_with_the_arrow() {
    for enter in [true, false] {
        // The field has the keyboard at once.
        let mut h = ring(input(), &[]);
        h.event(egui::Event::Text("Hallo 2 du".into()));
        h.run_ok();
        assert_eq!(events(&mut h), [UiEvent::RingUsed]);
        // The arrows and Enter belong to the text now.
        h.key_press(Key::ArrowLeft);
        h.run_ok();
        if enter {
            h.key_press(Key::Enter);
            h.run_ok();
        } else {
            press(&mut h, "Senden");
        }
        assert_eq!(
            events(&mut h),
            [UiEvent::RingClosed, UiEvent::Text("Hallo 2 du".into())]
        );
        // The next time it is empty.
        h.state_mut().ui.open_ring();
        h.run_steps(4);
        let field = h.get_by_role(Role::MultilineTextInput).value();
        assert_eq!(field.unwrap_or_default(), "");
    }
}

#[test]
fn what_is_written_stays_until_it_is_sent() {
    let mut h = ring(input(), &[]);
    h.event(egui::Event::Text("Hallo".into()));
    h.run_ok();
    h.state_mut().ui.close_ring();
    h.run_steps(2);
    h.state_mut().ui.open_ring();
    h.run_steps(4);
    let field = h.get_by_role(Role::MultilineTextInput).value();
    assert_eq!(field.as_deref(), Some("Hallo"));
}

#[test]
fn the_keyboard_chooses_while_nothing_is_written() {
    let mut h = ring(input(), &[]);
    for key in [Key::ArrowRight, Key::Enter, Key::ArrowLeft, Key::Enter] {
        h.key_press(key);
        h.run_ok();
    }
    // Into the food, and with the last button back.
    assert_eq!(events(&mut h), vec![UiEvent::RingUsed; 4], "it stays open");
    h.get_by_role_and_label(Role::Button, "Füttern");
    for key in [Key::ArrowRight, Key::ArrowRight, Key::Enter] {
        h.key_press(key);
        h.run_ok();
    }
    h.get_by_role_and_label(Role::Button, "Scharade");
    for closes in [false, true] {
        h.key_press(Key::Escape);
        h.run_ok();
        assert_eq!(h.state().ui.is_ring_open(), !closes);
    }
    assert_eq!(events(&mut h).last(), Some(&UiEvent::RingClosed));
}

#[test]
fn the_pointer_and_the_arrows_do_not_fight() {
    let mut h = ring(input(), &[]);
    h.get_by_role_and_label(Role::Button, "Album").hover();
    h.run_ok();
    // The pointer rests while the arrows choose.
    h.key_press(Key::ArrowRight);
    h.run_ok();
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_ok();
    assert!(!events(&mut h).contains(&UiEvent::MenuWanted(Page::Album)));

    // Beside the wheel nothing is chosen any more.
    let mut h = ring(input(), &[]);
    h.get_by_role_and_label(Role::Button, "Album").hover();
    h.run_ok();
    h.hover_at(pos2(3.0, 3.0));
    h.run_ok();
    h.key_press(Key::Enter);
    h.run_ok();
    assert!(h.state().ui.is_ring_open());
}

#[test]
fn the_ring_and_its_panel_stay_on_the_screen() {
    for (x, y) in [(0.0, 0.0), (1160.0, 0.0), (0.0, 420.0), (1160.0, 420.0)] {
        let mut input = input();
        input.body = Rect::from_min_size(pos2(x, y), vec2(120.0, 300.0));
        input.everyday.meeting = Some("15:00".into());
        let area = input.area;
        let mut h = ring(input, &[]);
        for words in ["Hallo", &" noch viel mehr Text".repeat(60)] {
            h.event(egui::Event::Text(words.into()));
            h.run_ok();
            for rect in h.state().ui.rects() {
                assert!(area.contains_rect(rect), "{rect:?}");
            }
        }
    }
}

#[test]
fn the_text_field_grows_with_its_lines() {
    let mut h = ring(input(), &[]);
    let one = talk_rect(&h).height();
    h.get_by_role(Role::MultilineTextInput).type_text("Eins");
    h.run_ok();
    assert_eq!(talk_rect(&h).height(), one);
    h.key_press_modifiers(egui::Modifiers::SHIFT, Key::Enter);
    h.run_ok();
    h.get_by_role(Role::MultilineTextInput).type_text("zwei");
    h.run_ok();
    let two = talk_rect(&h).height();
    assert!(two > one + 10.0, "{one} {two}");
    assert!(h.state().ui.is_ring_open(), "a new line sends nothing");
    events(&mut h);
    let long = " und noch etwas mehr Text".repeat(60);
    h.get_by_role(Role::MultilineTextInput).type_text(&long);
    h.run_ok();
    let most = talk_rect(&h).height();
    assert!(most > two + 50.0 && most < one + 180.0, "{most}");
    h.key_press(Key::Enter);
    h.run_ok();
    let sent = UiEvent::Text(format!("Eins\nzwei{long}"));
    assert_eq!(
        events(&mut h),
        [UiEvent::RingUsed, UiEvent::RingClosed, sent]
    );
}

#[test]
fn escape_goes_back_and_then_to_the_ring() {
    let mut h = open(input(), Page::Weather);
    h.key_press(Key::Escape);
    h.run_ok();
    assert_eq!(h.state().ui.page(), Page::Daily);
    h.key_press(Key::Escape);
    h.run_ok();
    let back = [UiEvent::MenuClosed, UiEvent::RingWanted];
    assert_eq!(events(&mut h), back);
    let mut h = open(input(), Page::Album);
    click(&mut h, "Zurück");
    assert_eq!(events(&mut h), back);
}

#[test]
fn close_button_and_timeout_report_closing() {
    let mut h = open(input(), Page::Figure);
    click(&mut h, "Schließen");
    assert_eq!(events(&mut h), [UiEvent::MenuClosed]);

    let mut h = open(input(), Page::Figure);
    // A step is a quarter of a second.
    h.run_steps(190);
    assert_eq!(events(&mut h), [UiEvent::MenuClosed]);
}

#[test]
fn settings_pages_are_reached_and_left() {
    let mut h = open(input(), Page::Figure);
    for (tab, page) in [
        ("Verhalten", Page::Behaviour),
        ("Tagesablauf", Page::Daily),
        ("Stimme und Ton", Page::Voice),
        ("Privatsphäre", Page::Privacy),
        ("System", Page::System),
        ("Figur", Page::Figure),
    ] {
        click(&mut h, tab);
        assert_eq!(h.state().ui.page(), page);
    }
    click(&mut h, "Figur: Mia");
    assert_eq!(h.state().ui.page(), Page::Figures);
    click(&mut h, "Zurück");
    click(&mut h, "Sprache: Deutsch");
    assert_eq!(h.state().ui.page(), Page::Languages);
    click(&mut h, "Zurück");
    click(&mut h, "Privatsphäre");
    events(&mut h);
    click(&mut h, "Erinnerungen ansehen");
    assert_eq!(events(&mut h), [UiEvent::MemoriesRequested]);
}

fn search(h: &mut Harness<'static, State>, words: &str) {
    h.get_by_role(Role::SearchInput).focus();
    h.run_ok();
    h.event(egui::Event::Text(words.into()));
    h.run_ok();
    h.run_steps(2);
}

#[test]
fn the_search_finds_settings_of_every_area() {
    let mut h = open(input(), Page::Figure);
    search(&mut h, "fenster");
    h.get_by_label("Gefunden");
    h.get_by_label("Verhalten · Auf dem Desktop");
    h.get_by_label("Privatsphäre · Was es bemerkt");
    let doll = |h: &Harness<'static, State>| {
        h.query_by_role_and_label(Role::CheckBox, "Stoffpuppe")
            .is_some()
    };
    assert!(!doll(&h));
    assert_eq!(events(&mut h), [UiEvent::AudioDevicesRequested]);
    // They are the settings themselves.
    switch(&mut h, "Fenster anstupsen");
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            nudges_windows: Some(true),
            ..SettingsChange::default()
        })]
    );
    search(&mut h, " quark");
    h.get_by_label("Dazu gibt es keine Einstellung.");
    h.key_press(Key::Escape);
    h.run_ok();
    assert!(doll(&h));
    assert!(events(&mut h).is_empty());
    // An area ends the search as well.
    search(&mut h, "wetter");
    click(&mut h, "Verhalten");
    h.get_by_role_and_label(Role::CheckBox, "Lebhaft");
}

#[test]
fn long_explanations_unfold_but_consents_are_always_whole() {
    let mut h = open(input(), Page::Behaviour);
    let rest = "Es bemerkt auch neue Fenster.";
    assert!(h.query_by_label(rest).is_none());
    click(&mut h, "Mehr dazu: Lebhaft");
    h.get_by_label(rest);
    assert!(events(&mut h).is_empty(), "that is no switch");
    click(&mut h, "Mehr dazu: Lebhaft");
    assert!(h.query_by_label(rest).is_none());
    h.get_by_label_contains("ohne zu fragen");
    h.get_by_label_contains("Dateien und Programme rührt sie nie an");
    click(&mut h, "Privatsphäre");
    for consent in ["Dauer deiner Fenster", "welche Lieder du wie oft hörst"] {
        h.get_by_label_contains(consent);
    }
    h.get_by_label_contains("gehen nur die Suchwörter");
}

#[test]
fn the_settings_keep_their_size() {
    let mut h = open(input(), Page::Figure);
    let rect = menu_rect(&h);
    for page in [Page::Daily, Page::Privacy, Page::Languages, Page::System] {
        h.state_mut().ui.show_page(page);
        h.run_steps(4);
        assert_eq!(menu_rect(&h), rect, "{page:?}");
    }
}

#[test]
fn the_side_shows_the_groups_of_the_open_area() {
    use egui_kittest::kittest::NodeT as _;
    let mut h = open(input(), Page::Behaviour);
    let chosen = |h: &Harness<'static, State>, label: &str| {
        let entry = h.get_by_role_and_label(Role::Button, label);
        entry.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
            || entry.accesskit_node().is_selected() == Some(true)
    };
    let top = |h: &Harness<'static, State>, label: &str| {
        let all = h.get_all_by_role_and_label(Role::Label, label);
        all.map(|node| node.rect().top()).fold(f32::MAX, f32::min)
    };
    assert!(chosen(&h, "Eigenleben"), "the first one is at the top");
    let before = top(&h, "Musik und Spiele");
    h.get_by_role_and_label(Role::Button, "Musik und Spiele")
        .click();
    h.run_ok();
    h.run_steps(2);
    let after = top(&h, "Musik und Spiele");
    assert!(after < before - 100.0, "{before} {after}");
    assert!(chosen(&h, "Musik und Spiele") && !chosen(&h, "Eigenleben"));
    // Another area shows its own.
    click(&mut h, "System");
    assert!(
        h.query_by_role_and_label(Role::Button, "Musik und Spiele")
            .is_none()
    );
    // A low screen has no room for them.
    let mut low = input();
    low.screen.max.y = 560.0;
    low.area.max.y = 560.0;
    let h = open(low, Page::Behaviour);
    assert!(
        h.query_by_role_and_label(Role::Button, "Musik und Spiele")
            .is_none()
    );
}

#[test]
fn windows_push_it_only_if_it_joins_in() {
    let mut h = open(input(), Page::Behaviour);
    let _ = events(&mut h);
    let name = "Lässt sich von Fenstern schieben";
    use egui_kittest::kittest::NodeT as _;
    let is_off = |h: &Harness<'static, State>| {
        let node = h.get_by_role_and_label(Role::CheckBox, name);
        node.accesskit_node().is_disabled()
    };
    assert!(is_off(&h), "it does not join in");
    // A click in the middle would only unfold the help.
    let toggle = |h: &mut Harness<'static, State>, label: &str| {
        h.get_by_role_and_label(Role::CheckBox, label).focus();
        h.run_ok();
        h.key_press(egui::Key::Space);
        h.run_ok();
        h.run_steps(2);
    };
    toggle(&mut h, "Bei gezogenen Fenstern mitmachen");
    assert!(!is_off(&h));
    toggle(&mut h, name);
    let changes = [
        SettingsChange {
            follows_windows: Some(true),
            ..SettingsChange::default()
        },
        SettingsChange {
            shoved_in_front: Some(true),
            ..SettingsChange::default()
        },
    ];
    assert_eq!(events(&mut h), changes.map(changed));
}

#[test]
fn a_switch_stays_and_sends_only_itself() {
    let mut h = open(input(), Page::Behaviour);
    switch(&mut h, "Fenster anstupsen");
    switch(&mut h, "Fenster anstupsen");
    let on = |value| {
        changed(SettingsChange {
            nudges_windows: Some(value),
            ..SettingsChange::default()
        })
    };
    // The daemon has not answered, the switch still moved.
    assert_eq!(events(&mut h), [on(true), on(false)]);
    click(&mut h, "Privatsphäre");
    switch(&mut h, "Gespräche merken");
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            remembers_talks: Some(true),
            ..SettingsChange::default()
        })]
    );
}

#[test]
fn voice_switches_and_their_dependence_on_the_microphone() {
    let mut h = open(input(), Page::Voice);
    switch(&mut h, "Nur auf Namen hören");
    switch(&mut h, "Unterbrechen erlauben");
    switch(&mut h, "Mikrofon");
    assert_eq!(events(&mut h).len(), 3);
    // The microphone is off now.
    switch(&mut h, "Unterbrechen erlauben");
    assert_eq!(events(&mut h), []);
}

#[test]
fn looks_for_updates_also_without_models() {
    let mut h = open(input(), Page::System);
    switch(&mut h, "Nach neuen Versionen sehen");
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            looks_for_updates: Some(false),
            ..SettingsChange::default()
        })]
    );
    click(&mut h, "Nachsehen");
    assert_eq!(
        events(&mut h),
        [UiEvent::MenuClosed, UiEvent::UpdatesRequested]
    );
    let mut input = input();
    input.voice = None;
    let h = open(input, Page::System);
    assert!(h.query_by_label("Nachsehen").is_some());
}

#[test]
fn the_voice_can_be_chosen_where_there_is_a_choice() {
    let mut h = open(input(), Page::Voice);
    h.get_by_label("Ono Anna").click();
    h.run_steps(3);
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            figure_voice: Some(FigureVoice::OnoAnna),
            ..SettingsChange::default()
        })]
    );
    let mut input = input();
    input.settings.figure_voice = None;
    let h = open(input, Page::Voice);
    assert!(h.query_by_label("Ono Anna").is_none());
}

#[test]
fn the_user_chooses_who_understands() {
    let mut h = open(input(), Page::Voice);
    h.get_by_label("Leicht").scroll_to_me();
    h.run_ok();
    h.get_by_label("Leicht").click();
    h.run_steps(3);
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            ears: Some(nudgeling_protocol::Ears::Light),
            ..SettingsChange::default()
        })]
    );
}

#[test]
fn quiet_sounds_have_a_switch_and_a_volume() {
    let has_slider = |h: &Harness<'static, State>, label: &str| {
        h.query_by_role_and_label(Role::Slider, label).is_some()
    };
    let mut h = open(input(), Page::Voice);
    assert!(!has_slider(&h, "Lautstärke der Geräusche"));
    switch(&mut h, "Leise Geräusche");
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            foley: Some(true),
            ..SettingsChange::default()
        })]
    );
    let mut on = input();
    on.settings.foley = true;
    let h = open(on, Page::Voice);
    assert!(has_slider(&h, "Lautstärke der Geräusche"));
    assert!(has_slider(&h, "Sprechtempo"));
    let mut mute = input();
    mute.voice = None;
    let h = open(mute, Page::Voice);
    assert!(!has_slider(&h, "Sprechtempo"));
}

#[test]
fn speakers_and_microphone_are_chosen_apart() {
    let mut h = open(input(), Page::Voice);
    click(&mut h, "Wiedergabegerät: Wie im System");
    assert_eq!(h.state().ui.page(), Page::Speakers);
    assert_eq!(events(&mut h), [UiEvent::AudioDevicesRequested]);
    click(&mut h, "Lautsprecher (Realtek)");
    let chosen = |what, id: Option<&str>| UiEvent::AudioDeviceChosen(what, id.map(str::to_owned));
    assert_eq!(events(&mut h), [chosen(AudioUse::Output, Some("speakers"))]);
    click(&mut h, "Zurück");
    assert_eq!(h.state().ui.page(), Page::Voice);
    events(&mut h);

    // The chosen microphone is unplugged: it is still named.
    click(&mut h, "Aufnahmegerät: Headset (USB)");
    assert_eq!(h.state().ui.page(), Page::Microphones);
    assert!(h.query_by_label_contains("gerade nicht da").is_some());
    events(&mut h);
    click(&mut h, "Wie im System");
    assert_eq!(events(&mut h), [chosen(AudioUse::Input, None)]);

    // Without sound there is nothing to choose.
    let mut input = input();
    input.audio = None;
    let h = open(input, Page::Voice);
    assert!(h.query_by_label_contains("Wiedergabegerät").is_none());
}

#[test]
fn a_slider_sends_once_it_is_let_go() {
    let mut h = open(input(), Page::Voice);
    let rect = h.get_by_role_and_label(Role::Slider, "Lautstärke").rect();
    let at = |share: f32| {
        pos2(
            rect.left() + 8.0 + share * (rect.width() - 16.0),
            rect.center().y,
        )
    };
    h.hover_at(at(0.8));
    h.drag_at(at(0.8));
    h.run_steps(2);
    h.hover_at(at(0.25));
    h.run_steps(2);
    assert_eq!(events(&mut h), []);
    h.drop_at(at(0.25));
    h.run_steps(3);
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            volume: Some(25),
            ..SettingsChange::default()
        })]
    );
}

#[test]
fn quiet_hours_are_sent_after_a_pause() {
    let mut h = open(input(), Page::Daily);
    h.get_by_label("Beginn später").click();
    h.run_steps(3);
    h.run_steps(4);
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            quiet_hours: Some(Hours {
                from: 1380,
                to: 480
            }),
            ..SettingsChange::default()
        })]
    );
    h.get_by_label("Ende früher").click_accesskit();
    h.step();
    // Closing sends what waits.
    h.state_mut().ui.close_menu();
    h.run_steps(2);
    let ends = changed(SettingsChange {
        quiet_hours: Some(Hours {
            from: 1380,
            to: 420,
        }),
        ..SettingsChange::default()
    });
    assert_eq!(events(&mut h), [ends, UiEvent::MenuClosed]);
}

#[test]
fn figure_blossom_and_dances() {
    let mut h = open(input(), Page::Figure);
    switch(&mut h, "Stoffpuppe");
    click(&mut h, "Blau");
    switch(&mut h, "Blüte im Haar");
    assert_eq!(
        events(&mut h),
        [
            changed(SettingsChange {
                ragdoll_falls: Some(true),
                ..SettingsChange::default()
            }),
            changed(SettingsChange {
                blossom_color: Some(BlossomColor::Blue),
                ..SettingsChange::default()
            }),
            changed(SettingsChange {
                blossom: Some(false),
                ..SettingsChange::default()
            }),
        ]
    );
    assert!(h.query_by_label("Blau").is_none());
}

#[test]
fn no_blossom_before_the_bond_allows_it() {
    let mut input = input();
    input.settings.blossom = None;
    let h = open(input, Page::Figure);
    assert!(h.query_by_label("Blüte im Haar").is_none());
    assert!(h.query_by_label("Laden …").is_none());
}

#[test]
fn choosing_a_figure_and_a_language() {
    let mut h = open(input(), Page::Figures);
    click(&mut h, "Kai");
    assert_eq!(
        events(&mut h),
        [UiEvent::MenuClosed, UiEvent::FigureChosen("b.glb".into())]
    );
    let mut h = open(input(), Page::Figures);
    click(&mut h, "Eigene Figuren hinzufügen …");
    assert_eq!(
        events(&mut h),
        [UiEvent::MenuClosed, UiEvent::OpenFiguresFolder]
    );
    let mut h = open(input(), Page::Languages);
    click(&mut h, "日本語");
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            figure_language: Some(Language::Ja),
            ..SettingsChange::default()
        })]
    );
}

#[test]
fn figures_from_the_internet() {
    let mut h = open(input(), Page::Figures);
    h.get_by_label_contains("Weitere Figuren").click();
    h.run_steps(4);
    assert_eq!(h.state().ui.page(), Page::MoreFigures);
    assert_eq!(events(&mut h), [UiEvent::OnlineFiguresRequested]);
    assert!(h.query_by_label_contains("Fan-Figur").is_some());
    click(&mut h, "Laden …: Ada Kern");
    assert_eq!(
        events(&mut h),
        [
            UiEvent::MenuClosed,
            UiEvent::OnlineFigureWanted("vrm-ada".into())
        ]
    );
    // One that is there already is not loaded again.
    let mut h = open(input(), Page::MoreFigures);
    events(&mut h);
    click(&mut h, "Nehmen: KAI");
    assert_eq!(
        events(&mut h),
        [UiEvent::MenuClosed, UiEvent::FigureChosen("b.glb".into())]
    );
    for (figures, words) in [
        (None, "Ich sehe nach"),
        (Some(vec![]), "Die Liste lässt sich"),
    ] {
        let mut input = input();
        input.online_figures = figures;
        let h = open(input, Page::MoreFigures);
        assert!(h.query_by_label_contains(words).is_some(), "{words}");
    }
}

#[test]
fn a_picture_leaves_the_album_only_if_one_means_it() {
    let mut h = open(input(), Page::Album);
    click(&mut h, "Bild entfernen: Zum ersten Mal zusammen getanzt");
    assert_eq!(events(&mut h), []);
    click(&mut h, "Entfernen?");
    assert_eq!(events(&mut h), [UiEvent::PhotoRemoved("danced".into())]);
}

#[test]
fn the_menu_language_changes_at_once() {
    let mut h = open(input(), Page::System);
    click(&mut h, "English");
    assert_eq!(
        events(&mut h),
        [changed(SettingsChange {
            ui_language: Some(UiLanguage::En),
            ..SettingsChange::default()
        })]
    );
    switch(&mut h, "Lean graphics");
    click(&mut h, "Never");
    click(&mut h, "Open");
    assert_eq!(events(&mut h).len(), 4);
}

#[test]
fn the_diary_is_in_the_album_and_pages_can_go() {
    let mut h = open(input(), Page::Album);
    h.get_by_label_contains("Tagebuch aufschlagen").click();
    h.run_ok();
    assert_eq!(without_reading(&mut h), []);
    press(&mut h, "Seite entfernen: 1.2.2026");
    assert_eq!(without_reading(&mut h), []);
    press(&mut h, "Vergessen?");
    assert_eq!(
        without_reading(&mut h),
        [UiEvent::DiaryPageRemoved("2026-02-01".into())]
    );
}

#[test]
fn content_folders_are_switched_in_the_gallery() {
    let mut input = input();
    let pack = |name: &str, is_broken| PackItem {
        name: name.to_lowercase(),
        title: name.into(),
        author: "Ada Kern".into(),
        license: "CC0".into(),
        lines: 12,
        dances: 1,
        things: 0,
        is_on: true,
        is_broken,
    };
    input.gallery = vec![pack("Karneval", false), pack("Kaputt", true)];
    let mut h = open(input, Page::Figure);
    h.get_by_label_contains("Mehr Inhalte").scroll_to_me();
    h.run_ok();
    h.get_by_label_contains("Mehr Inhalte").click();
    h.run_ok();
    assert_eq!(events(&mut h), [UiEvent::PacksWanted]);
    h.get_by_label_contains("12 Sprüche, 1 Tanz");
    switch(&mut h, "Karneval");
    let off = UiEvent::PackSwitched {
        name: "karneval".into(),
        on: false,
    };
    assert_eq!(events(&mut h), [off]);
    switch(&mut h, "Kaputt");
    assert_eq!(events(&mut h), [], "there is nothing to switch");
    click(&mut h, "Ordner öffnen");
    assert_eq!(events(&mut h), [UiEvent::OpenPacksFolder]);
}

#[test]
fn the_place_is_furnished_piece_by_piece() {
    let mut h = open(input(), Page::Album);
    h.get_by_label_contains("Eigener Platz").click();
    h.run_ok();
    let mut arrange = |name: &str| {
        click(&mut h, name);
        events(&mut h)
    };
    let put = |spot, piece| [UiEvent::NookArranged { spot, piece }];
    // The plant stands elsewhere already, so only the chest is left.
    let chest = Some(Keepsake::Chest);
    assert_eq!(arrange("Ganz rechts: Nächstes Stück"), put(3, chest));
    assert_eq!(arrange("Links: Nächstes Stück"), put(1, chest));
    assert_eq!(arrange("Links: Vorheriges Stück"), put(1, None));
    assert_eq!(arrange("Hier einrichten"), [UiEvent::NookSettled(true)]);
    assert_eq!(arrange("Dorthin gehen"), [UiEvent::NookVisited]);
    assert_eq!(
        arrange("Selbst aussuchen lassen"),
        [UiEvent::NookSettled(false)]
    );
    h.get_by_label("ein Knopfteppich: ein Knopf 1/3");
    h.get_by_label("eine Kristalllampe: noch nicht gefunden");
    assert!(h.query_by_label("Auf dem Boden: Nächstes Stück").is_none());
}

#[test]
fn the_diary_is_a_book_to_leaf_through() {
    let mut input = input();
    input.voice = Some(Voice {
        state: VoiceState::Ready,
        ..input.voice.unwrap_or_else(|| panic!("a voice"))
    });
    let page = |id: &str, text: &str, looks_back| DiaryPage {
        id: id.into(),
        day: id.into(),
        text: text.into(),
        looks_back,
        photos: Vec::new(),
        doodles: nudgeling_protocol::Doodle::ALL.to_vec(),
    };
    input.album.pages = vec![
        page("2026-02", "Ein schöner Monat.", true),
        page("2026-02-02", "Viel zu erzählen. ".repeat(90).trim(), false),
        page("2026-02-01", "Es gab Kuchen.", false),
    ];
    let mut h = open(input, Page::Diary);
    h.run_ok();
    h.get_by_label("2026-02: Ein schöner Monat.");
    assert!(h.query_by_label_contains("Seite entfernen").is_none());
    h.key_press(egui::Key::ArrowLeft);
    h.run_ok();
    h.get_by_label_contains("2026-02-02: Viel zu erzählen.");
    click(&mut h, "Zurückblättern");
    h.get_by_label("2026-02-01: Es gab Kuchen.");
    h.run_ok();
    click(&mut h, "Zurückblättern");
    h.get_by_label("2026-02-01: Es gab Kuchen.");
    let read: Vec<UiEvent> = events(&mut h);
    let opened = |page: &str| UiEvent::DiaryRead(Some(page.into()));
    assert!(read.contains(&opened("2026-02-01")), "{read:?}");
    click(&mut h, "Vorlesen");
    assert_eq!(
        without_reading(&mut h),
        [UiEvent::DiaryReadAloud("2026-02-01".into())]
    );
    h.key_press(egui::Key::ArrowRight);
    h.run_ok();
    h.get_by_label_contains("2026-02-02: Viel zu erzählen.");
}

#[test]
fn conversations_are_deleted_with_a_second_click() {
    let mut h = open(input(), Page::Talks);
    click(&mut h, "Vergessen: 21.12.2026, 18:04");
    assert_eq!(events(&mut h), []);
    click(&mut h, "Vergessen?");
    assert_eq!(events(&mut h), [UiEvent::TalksForgotten(Some(5))]);
    click(&mut h, "Alle Gespräche löschen");
    assert_eq!(events(&mut h), []);
    click(&mut h, "Wirklich alle löschen?");
    assert_eq!(events(&mut h), [UiEvent::TalksForgotten(None)]);
}

#[test]
fn keeping_conversations_for_fewer_days_asks_back() {
    let keep = |days| {
        changed(SettingsChange {
            kept_talk_days: Some(days),
            ..SettingsChange::default()
        })
    };
    let mut input = input();
    input.settings.kept_talk_days = 30;
    let mut h = open(input, Page::Privacy);
    click(&mut h, "90");
    assert_eq!(events(&mut h), [keep(90)]);
    click(&mut h, "7");
    assert_eq!(events(&mut h), []);
    click(&mut h, "7");
    assert_eq!(events(&mut h), [keep(7)]);
}

#[test]
fn forgetting_asks_back() {
    let mut h = open(input(), Page::Memories);
    click(&mut h, "Vergessen: Trinkt am liebsten Tee.");
    assert_eq!(events(&mut h), []);
    click(&mut h, "Vergessen?");
    assert_eq!(events(&mut h), [UiEvent::MemoryForgotten(1)]);
}

#[test]
fn without_a_daemon_only_quitting_is_left() {
    let mut h = open(input(), Page::Voice);
    h.state_mut().input.connected = false;
    h.run_steps(3);
    assert!(events(&mut h).contains(&UiEvent::MenuClosed));
    let mut h = ring(input(), &["Füttern"]);
    h.state_mut().input.connected = false;
    h.run_steps(3);
    assert!(h.query_by_label("Apfel").is_none());
    assert!(h.query_by_label("Einstellungen").is_none());
    assert!(h.query_by_role(Role::MultilineTextInput).is_none());
    assert!(h.query_by_label("Keine Verbindung").is_some());
    events(&mut h);
    press(&mut h, "Beenden");
    assert_eq!(
        events(&mut h),
        [UiEvent::RingClosed, UiEvent::QuitRequested]
    );
}

#[test]
fn both_game_controls_clear_the_stand() {
    for (page, cols, feet) in [(Page::Board, 3., 2.21), (Page::Four, 7., 4.56)] {
        let h = open(input(), page);
        let grid = h.state().ui.board_scene().expect("board").grid;
        let bottom = grid.center().y + feet * grid.width() / cols;
        for label in ["Zurück", "Neue Runde"] {
            assert!(h.get_by_role_and_label(Role::Button, label).rect().top() > bottom);
        }
    }
}

fn is_over(h: &Harness<'static, State>) -> bool {
    let is_over = |e: &UiEvent| matches!(e, UiEvent::BoardGameOver(_));
    h.state().events.iter().any(is_over)
}

/// What came after the moves, which take turns and begin with the user.
fn after_moves(h: &mut Harness<'static, State>) -> Vec<UiEvent> {
    let mut all = events(h);
    let is_move = |e: &UiEvent| matches!(e, UiEvent::BoardMoved { .. });
    let moves = all.iter().take_while(|e| is_move(e)).count();
    assert!(moves >= 4, "{all:?}");
    for (i, event) in all.drain(..moves).enumerate() {
        let is_users = i % 2 == 0;
        assert!(matches!(event, UiEvent::BoardMoved { by_user, .. } if by_user == is_users));
    }
    all
}

#[test]
fn tic_tac_toe_is_played_to_its_end() {
    let mut h = open(input(), Page::Board);
    for _ in 0..9 {
        let free = (1..=9)
            .map(|n| format!("Feld {n}"))
            .find(|name| h.query_by_label(name).is_some());
        let Some(free) = free else { break };
        click(&mut h, &free);
        h.run_steps(4);
        if is_over(&h) {
            break;
        }
    }
    let over = after_moves(&mut h);
    assert!(
        matches!(
            over[..],
            [UiEvent::BoardGameOver(
                BoardResult::UserWon | BoardResult::AvatarWon | BoardResult::Draw
            )]
        ),
        "{over:?}"
    );
    // In the next round the figure starts.
    click(&mut h, "Neue Runde");
    h.run_steps(4);
    let taken = (1..=9)
        .filter(|n| h.query_by_label(&format!("Feld {n} ○")).is_some())
        .count();
    assert_eq!(taken, 1);
}

#[test]
fn a_question_is_answered_only_after_the_guard() {
    let mut h = harness(input());
    h.state_mut().ui.ask(Question {
        id: 7,
        text: "Darf ich das Fenster schieben?".into(),
        timeout: Duration::from_secs(60),
        offers_session: true,
    });
    // One frame each, a quarter of a second apart.
    h.step();
    h.step();
    h.get_by_label("Ja").click_accesskit();
    h.step();
    assert!(h.state().events.is_empty());
    h.run_steps(2);
    h.state_mut()
        .ui
        .show_bubble("ignored", Duration::from_secs(5));
    h.state_mut().ui.close_question(8);
    h.run_steps(1);
    assert!(h.state().ui.is_asking());
    assert_eq!(h.state().ui.rects().len(), 1);
    click(&mut h, "Ja, für diese Sitzung");
    assert_eq!(
        events(&mut h),
        [UiEvent::ConfirmationAnswered {
            id: 7,
            accepted: true,
            for_session: true
        }]
    );
    assert!(h.state().ui.rects().is_empty());
}

#[test]
fn escape_answers_the_question_and_not_the_menu_behind_it() {
    let mut h = open(input(), Page::Weather);
    h.state_mut().ui.ask(Question {
        id: 9,
        text: "Darf ich?".into(),
        timeout: Duration::from_secs(60),
        offers_session: false,
    });
    h.run_steps(8);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(
        events(&mut h),
        [UiEvent::ConfirmationAnswered {
            id: 9,
            accepted: false,
            for_session: false
        }]
    );
    assert_eq!(h.state().ui.page(), Page::Weather);
}

#[test]
fn bubbles_end_by_time_or_click_and_stay_inside() {
    let mut h = harness(input());
    let area = h.state().input.area;
    h.state_mut().ui.show_bubble(
        &"Ein sehr langer Satz. ".repeat(200),
        Duration::from_secs(3),
    );
    h.run_steps(2);
    let rects = h.state().ui.rects();
    assert!(area.contains_rect(rects[0]), "{rects:?}");
    h.run_steps(14);
    assert!(h.state().ui.rects().is_empty());

    h.state_mut()
        .ui
        .show_bubble("Hallo!", Duration::from_secs(30));
    h.run_steps(2);
    let middle: Pos2 = h.state().ui.rects()[0].center();
    h.hover_at(middle);
    h.drag_at(middle);
    h.drop_at(middle);
    h.run_steps(2);
    assert!(h.state().ui.rects().is_empty());
}

#[test]
fn the_key_of_the_search_goes_out_once_and_is_not_shown() {
    let mut h = open(input(), Page::Privacy);
    h.run_steps(4);
    click(&mut h, "Schlüssel bei Exa holen");
    h.run_steps(2);
    let page = match events(&mut h).as_slice() {
        [UiEvent::SourceWanted(page)] => page.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(page.host(), Some("dashboard.exa.ai"));
    click(&mut h, "Speichern");
    h.run_steps(2);
    assert_eq!(events(&mut h), [], "nothing typed yet");
    h.get_by_role(Role::PasswordInput).focus();
    h.run_steps(2);
    h.get_by_role(Role::PasswordInput)
        .type_text("not-a-real-key");
    h.run_steps(2);
    click(&mut h, "Speichern");
    h.run_steps(2);
    let given = |key: &str| UiEvent::SearchKeyGiven(Secret(key.into()));
    assert_eq!(events(&mut h), [given("not-a-real-key")]);
    click(&mut h, "Speichern");
    h.run_steps(2);
    assert_eq!(events(&mut h), [], "the field is empty again");

    h.state_mut().input.search = SearchAccess {
        has_key: true,
        problem: Some(SearchProblem::NoCredit),
    };
    h.run_steps(2);
    h.get_by_label("Das Guthaben deines Schlüssels bei Exa ist aufgebraucht.");
    click(&mut h, "Schlüssel löschen");
    h.run_steps(2);
    assert_eq!(events(&mut h), [given("")]);
}

fn searched(pages: usize) -> Option<Arc<Sources>> {
    let page = |i| WebPage {
        title: format!("Seite {i} {}", "mit einem sehr langen Titel ".repeat(5)),
        url: format!("https://www.example{i}.org/seite,{i}"),
    };
    Some(Arc::new(Sources {
        queries: vec!["Ada Bern".into(), "Ada wohnt".into()],
        pages: (1..=pages).map(page).collect(),
        problem: None,
    }))
}

/// Where the link is that begins with this.
fn source_at(h: &Harness<'static, State>, site: &str) -> Pos2 {
    let label = |n: &egui_kittest::Node<'_>| n.accesskit_node().label().unwrap_or_default();
    h.get_all_by_role(Role::Link)
        .find(|n| label(n).starts_with(site))
        .expect("the page is there")
        .rect()
        .center()
}

fn press_at(h: &mut Harness<'static, State>, at: Pos2) {
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    h.run_steps(2);
}

#[test]
fn the_pages_of_a_search_stand_below_the_bubble_and_open_with_a_click() {
    for text in ["", "Ada wohnt in Bern."] {
        let mut h = harness(UiInput {
            sources: searched(3),
            ..input()
        });
        h.run_steps(2);
        assert!(h.state().ui.rects().is_empty(), "only when it is told to");
        let ui = &mut h.state_mut().ui;
        ui.show_bubble(text, Duration::from_secs(1));
        ui.show_sources(Duration::from_secs(4));
        h.run_steps(6);
        let at = source_at(&h, "example2.org");
        // Just there again: that click was meant for the window below.
        h.state_mut().ui.show_bubble(text, Duration::from_secs(1));
        h.state_mut().ui.show_sources(Duration::from_secs(4));
        press_at(&mut h, at);
        assert_eq!(events(&mut h), []);
        assert_eq!(h.state().ui.rects().len(), 1, "still there");
        h.run_steps(4);
        press_at(&mut h, at);
        let wanted = searched(3).expect("pages").pages[1].clone();
        assert_eq!(events(&mut h), [UiEvent::SourceWanted(wanted)]);
        assert_eq!(h.state().ui.rects().len(), 1, "stays for the next page");
        h.hover_at(pos2(1.0, 1.0));
        h.run_steps(20);
        assert!(h.state().ui.rects().is_empty());
    }
}

#[test]
fn what_it_searched_for_goes_when_it_is_forgotten_or_asks_something() {
    let mut h = harness(UiInput {
        sources: searched(0),
        ..input()
    });
    h.state_mut().ui.show_sources(Duration::from_secs(30));
    h.run_steps(2);
    assert_eq!(h.state().ui.rects().len(), 1, "says that nothing was found");
    h.state_mut().input.sources = None;
    h.run_steps(2);
    assert!(h.state().ui.rects().is_empty());

    h.state_mut().input.sources = searched(2);
    h.state_mut().ui.ask(Question {
        id: 9,
        text: "Darf ich?".into(),
        timeout: Duration::from_secs(30),
        offers_session: false,
    });
    h.state_mut().ui.show_sources(Duration::from_secs(30));
    h.run_steps(2);
    assert!(h.state().ui.is_asking());
    assert!(h.query_all_by_role(Role::Link).next().is_none());
}

#[test]
fn the_last_search_is_in_the_panel_to_write_in() {
    let mut h = ring(
        UiInput {
            sources: searched(4),
            ..input()
        },
        &[],
    );
    h.run_steps(4);
    events(&mut h);
    let at = source_at(&h, "example4.org");
    press_at(&mut h, at);
    let wanted = searched(4).expect("pages").pages[3].clone();
    assert!(events(&mut h).contains(&UiEvent::SourceWanted(wanted)));
}

#[test]
fn letters_and_signs_can_be_read_as_long_as_a_bubble() {
    for (look, arrives) in [(Look::Letter, 8), (Look::Sign, 2)] {
        let mut h = harness(input());
        let long = Duration::from_secs(3);
        h.state_mut()
            .ui
            .show_note("Dein Tee ist fertig!", long, look);
        h.run_steps(1);
        assert!(h.state().ui.wants_repaint_soon(), "{look:?} arrives");
        h.run_steps(arrives);
        // A quarter of a second each.
        for _ in 0..11 {
            assert!(h.query_by_label("Dein Tee ist fertig!").is_some());
            assert_eq!(h.state().ui.rects().len(), 1);
            h.run_steps(1);
        }
        h.run_steps(4);
        assert!(h.state().ui.rects().is_empty(), "{look:?} goes");
    }
}

#[test]
fn signs_are_never_clickable() {
    let mut h = harness(input());
    for what in [Effect::Heart, Effect::Sweat, Effect::Note] {
        h.state_mut()
            .ui
            .burst(what, pos2(600.0, 400.0), 1.0, 120.0, 7);
    }
    assert_eq!(h.state().ui.effects(), 12);
    assert!(h.state().ui.wants_repaint_soon());
    h.run_steps(12);
    assert_eq!(h.state().ui.effects(), 0);
    assert!(h.state().ui.rects().is_empty());
    assert!(!h.state().ui.wants_repaint_soon());
}

#[test]
fn a_longer_page_is_inside_from_its_first_frame() {
    let mut input = input();
    input.body = Rect::from_min_size(pos2(0.0, 420.0), vec2(120.0, 300.0));
    let area = input.area;
    let mut h = open(input, Page::Tasks);
    h.state_mut().ui.show_page(Page::Figure);
    h.step();
    let rect = menu_rect(&h);
    assert!(area.expand(0.5).contains_rect(rect), "{rect:?}");
}

#[test]
fn a_question_goes_when_the_daemon_does_not_while_there_is_none() {
    let question = Question {
        id: 1,
        text: "?".into(),
        timeout: Duration::from_secs(60),
        offers_session: true,
    };
    let mut input = input();
    input.connected = false;
    let mut h = harness(input);
    h.state_mut().ui.ask(question);
    h.run_steps(3);
    assert!(h.state().ui.is_asking());
    h.state_mut().input.connected = true;
    h.run_steps(1);
    h.state_mut().input.connected = false;
    h.run_steps(1);
    assert!(!h.state().ui.is_asking());
}

#[test]
fn tasks_are_added_ticked_off_and_dropped() {
    let mut h = open(input(), Page::Tasks);
    h.get_by_role(Role::TextInput).focus();
    h.run_ok();
    h.get_by_role(Role::TextInput).type_text(" Blumen gießen ");
    h.run_ok();
    click(&mut h, "Aufgabe hinzufügen");
    click(&mut h, "Erledigt: Milch kaufen");
    click(&mut h, "Streichen: Milch kaufen");
    assert_eq!(
        events(&mut h),
        [
            UiEvent::TaskAdded("Blumen gießen".into()),
            UiEvent::TaskDone(7),
            UiEvent::TaskDropped(7),
        ]
    );
    // Nothing is no task.
    click(&mut h, "Aufgabe hinzufügen");
    assert_eq!(events(&mut h), []);
}

/// Writes into the only field of the page.
fn write(h: &mut Harness<'static, State>, words: &str) {
    h.get_by_role(Role::TextInput).focus();
    h.run_ok();
    h.get_by_role(Role::TextInput).type_text(words);
    h.run_ok();
}

#[test]
fn reminders_come_at_a_time_on_some_days_or_again_and_again() {
    let mut h = open(input(), Page::Reminders);
    write(&mut h, " Müll ");
    for button in [
        "Eine Stunde früher",
        "Fünf Minuten früher",
        "Montag",
        "Dienstag",
        "Donnerstag",
        "Dienstag",
        "Erinnerung stellen",
    ] {
        click(&mut h, button);
    }
    write(&mut h, "Trinken");
    click(&mut h, "Immer wieder");
    click(&mut h, "Öfter");
    click(&mut h, "Erinnerung stellen");
    let reminder = |text: &str, at_minute, days, every_minutes| {
        UiEvent::Everyday(StageToDaemon::AddReminder {
            text: text.into(),
            at_minute,
            days,
            every_minutes,
        })
    };
    assert_eq!(
        events(&mut h),
        [
            reminder("Müll", Some(7 * 60 + 55), 0b1001, None),
            reminder("Trinken", None, 0, Some(90)),
        ]
    );
}

#[test]
fn appointments_are_noted_and_deleted() {
    let mut h = open(input(), Page::Appointments);
    click(&mut h, "Termin löschen: morgen, 14:00–15:00: Zahnarzt");
    write(&mut h, "Planung");
    for button in ["Einen Tag später", "Eine Stunde später", "Kürzer"] {
        click(&mut h, button);
    }
    switch(&mut h, "Besprechung");
    click(&mut h, "Termin eintragen");
    assert_eq!(
        events(&mut h),
        [
            UiEvent::Everyday(StageToDaemon::CancelAppointment { id: 9 }),
            UiEvent::Everyday(StageToDaemon::AddAppointment {
                title: "Planung".into(),
                in_days: 2,
                at_minute: 15 * 60,
                minutes: 45,
                is_meeting: true,
            }),
        ]
    );
}

#[test]
fn a_pomodoro_may_have_a_goal() {
    let mut h = open(input(), Page::Timer);
    write(&mut h, "Steuer");
    switch(&mut h, "Pomodoro");
    let goal = "Steuer".into();
    assert_eq!(
        events(&mut h),
        [UiEvent::Everyday(StageToDaemon::StartPomodoro { goal })]
    );
}

#[test]
fn silent_and_discreet_are_seen_on_every_page_and_end_there() {
    let quiet = || {
        let mut input = input();
        input.everyday.meeting = Some("15:00".into());
        input.everyday.in_public = true;
        input.shortcuts = Some(Shortcuts::default());
        input
    };
    for page in Page::ALL {
        let h = open(quiet(), page);
        h.get_by_label("Besprechung bis 15:00");
        h.get_by_label("Privates behält es für sich.");
    }
    let mut h = ring(quiet(), &["Beenden", "Ausschalten"]);
    let told = events(&mut h);
    let [
        UiEvent::Everyday(StageToDaemon::EndMeeting),
        UiEvent::Everyday(StageToDaemon::ChangeEveryday {
            in_public: Some(false),
            still_in_public: None,
            stays_on_monitor: None,
            morning_summary: None,
            evening_chat: None,
            closes_at: None,
            drink_minutes: None,
            eyes_minutes: None,
            moves_minutes: None,
        }),
    ] = told.as_slice()
    else {
        panic!("{told:?}");
    };
}

#[test]
fn a_switch_of_the_day_sends_only_itself() {
    let mut h = open(input(), Page::Behaviour);
    switch(&mut h, "Auf diesem Monitor bleiben");
    let told = events(&mut h);
    let [
        UiEvent::Everyday(StageToDaemon::ChangeEveryday {
            stays_on_monitor: Some(true),
            in_public: None,
            still_in_public: None,
            morning_summary: None,
            evening_chat: None,
            closes_at: None,
            drink_minutes: None,
            eyes_minutes: None,
            moves_minutes: None,
        }),
    ] = told.as_slice()
    else {
        panic!("{told:?}");
    };
}

#[test]
fn chooses_how_often_it_takes_a_break_with_the_user() {
    let mut h = open(input(), Page::Daily);
    h.get_by_label("Ans Trinken erinnern");
    // The first row of three.
    let first = |h: &Harness<'static, State>| {
        let mut all = h.get_all_by_role_and_label(Role::Button, "90");
        all.next().expect("three rows").click();
    };
    first(&h);
    h.run_ok();
    h.run_steps(2);
    click(&mut h, "20");
    click(&mut h, "120");
    let told = events(&mut h);
    let [
        UiEvent::Everyday(StageToDaemon::ChangeEveryday {
            drink_minutes: Some(90),
            eyes_minutes: None,
            evening_chat: None,
            ..
        }),
        UiEvent::Everyday(StageToDaemon::ChangeEveryday {
            drink_minutes: None,
            eyes_minutes: Some(20),
            moves_minutes: None,
            ..
        }),
        UiEvent::Everyday(StageToDaemon::ChangeEveryday {
            eyes_minutes: None,
            moves_minutes: Some(120),
            ..
        }),
    ] = told.as_slice()
    else {
        panic!("{told:?}");
    };
}

#[test]
fn the_album_keeps_secret_what_is_not_found_yet() {
    let mut input = input();
    let find = |name: &str, count| CatchItem {
        name: name.into(),
        count,
    };
    input.album.finds = vec![find("ein roter Knopf", 2), find("", 0)];
    let h = open(input, Page::Album);
    h.get_by_label("Fundstücke (1/2)");
    h.get_by_label("ein roter Knopf ×2");
}

#[test]
fn chooses_when_the_working_day_ends() {
    let closes = |now: u16, press: fn(&mut Harness<'static, State>)| {
        let mut input = input();
        input.everyday.closes_at = now;
        let mut h = open(input, Page::Daily);
        press(&mut h);
        let told = events(&mut h);
        let [
            UiEvent::Everyday(StageToDaemon::ChangeEveryday {
                closes_at: Some(next),
                evening_chat: None,
                ..
            }),
        ] = told.as_slice()
        else {
            panic!("{told:?}");
        };
        *next
    };
    assert_eq!(closes(0, |h| switch(h, "Feierabend")), 1020);
    assert_eq!(closes(1020, |h| switch(h, "Feierabend")), 0);
    assert_eq!(closes(1020, |h| click(h, "Feierabend später")), 1050);
    assert_eq!(closes(1020, |h| click(h, "Feierabend früher")), 990);
}

#[test]
fn the_place_of_the_weather_is_named_and_deleted() {
    let mut h = open(input(), Page::Daily);
    h.get_by_label("Wetter: Aus").scroll_to_me();
    h.run_ok();
    click(&mut h, "Wetter: Aus");
    assert_eq!(h.state().ui.page(), Page::Weather);
    // Nothing is no place.
    click(&mut h, "Suchen");
    h.get_by_role(Role::TextInput).focus();
    h.run_ok();
    h.get_by_role(Role::TextInput).type_text(" Bern ");
    h.run_ok();
    click(&mut h, "Suchen");
    let named = |name: &str| UiEvent::WeatherPlaceNamed(name.into());
    assert_eq!(events(&mut h), [named("Bern")]);
    // To correct it.
    h.state_mut().input.weather.problem = Some(WeatherProblem::NotFound);
    h.run_ok();
    h.get_by_label("Diesen Ort finde ich nicht.");
    assert_eq!(
        h.get_by_role(Role::TextInput).value().as_deref(),
        Some(" Bern ")
    );
    assert!(h.query_by_label("Standort automatisch bestimmen").is_none());
    h.state_mut().input.weather.can_locate = true;
    h.run_ok();
    click(&mut h, "Standort automatisch bestimmen");
    assert_eq!(events(&mut h), [UiEvent::WeatherLocated]);
    h.state_mut().input.weather.problem = None;
    h.state_mut().input.weather.is_located = true;
    h.run_ok();
    h.get_by_label("Ort löschen: Automatischer Standort");
    h.state_mut().input.weather.is_located = false;
    h.state_mut().input.weather.name = Some("Bern, Schweiz".into());
    h.run_ok();
    assert!(h.query_by_role(Role::TextInput).is_none());
    click(&mut h, "Ort löschen: Bern, Schweiz");
    assert_eq!(events(&mut h), [named("")]);
}

#[test]
fn a_key_is_chosen_and_removed() {
    let mut input = input();
    assert!(input.shortcuts.is_none());
    input.shortcuts = Some(Shortcuts {
        layer: Some("Strg+Alt+U".into()),
        ..Shortcuts::default()
    });
    let mut h = open(input, Page::Voice);
    click(&mut h, "Taste wählen");
    assert_eq!(events(&mut h), [UiEvent::KeyWanted(KeyUse::Talk)]);
    let choose = |h: &mut Harness<'static, State>, what, needs_modifier| {
        let shortcuts = h.state_mut().input.shortcuts.as_mut().expect("shortcuts");
        (shortcuts.choosing, shortcuts.needs_modifier) = (what, needs_modifier);
        h.run_ok();
    };
    choose(&mut h, Some(KeyUse::Talk), true);
    h.get_by_label_contains("Diese Taste brauchst du zum Schreiben");
    h.key_press(Key::Escape);
    h.run_ok();
    assert_eq!(events(&mut h), [UiEvent::KeysKept]);
    assert_eq!(h.state().ui.page(), Page::Voice, "only the choice ends");
    click(&mut h, "Drück jetzt deine Taste … (Esc: abbrechen)");
    assert_eq!(events(&mut h), [UiEvent::KeysKept]);
    // Turning the page gives up as well.
    h.state_mut().ui.show_page(Page::Figure);
    h.run_ok();
    assert!(events(&mut h).contains(&UiEvent::KeysKept));
    choose(&mut h, None, false);
    h.state_mut().ui.show_page(Page::System);
    h.run_ok();
    events(&mut h);
    h.get_by_label("Strg+Alt+U").scroll_to_me();
    h.run_ok();
    click(&mut h, "Taste entfernen: Hinter die Fenster und zurück");
    assert_eq!(events(&mut h), [UiEvent::KeyDropped(KeyUse::Layer)]);
    // The one that hides the figure is on the same page.
    choose(&mut h, Some(KeyUse::Hide), false);
    assert_eq!(events(&mut h), [], "goes on choosing");
    choose(&mut h, None, false);
    h.get_by_label("Taste wählen").scroll_to_me();
    h.run_ok();
    click(&mut h, "Taste wählen");
    assert_eq!(events(&mut h), [UiEvent::KeyWanted(KeyUse::Hide)]);
}

#[test]
fn from_the_store_it_leaves_updates_to_the_store() {
    let mut input = input();
    input.is_from_store = true;
    let mut h = open(input, Page::System);
    assert!(h.query_by_label("Nach neuen Versionen sehen").is_none());
    assert!(h.query_by_label("Nachsehen").is_none());
    click(&mut h, "Melden");
    assert_eq!(events(&mut h), [UiEvent::MenuClosed, UiEvent::ReportWanted]);
    let h = open(self::input(), Page::System);
    assert!(h.query_by_label("Melden").is_none());
}

#[test]
fn about_tells_the_version_and_what_is_new() {
    let mut input = input();
    input.version = "0.5.0".into();
    let mut h = open(input, Page::System);
    click(&mut h, "Über Nudgeling: 0.5.0");
    assert_eq!(h.state().ui.page(), Page::About);
    h.get_by_label("Version 0.5.0");
    let weather = "Deine Figur kennt das Wetter";
    let older = "0.5.0 25.12.2026";
    if h.query_by_label_contains(weather).is_none() {
        click(&mut h, older);
    }
    h.get_by_label_contains(weather);
    click(&mut h, older);
    assert!(h.query_by_label_contains(weather).is_none(), "folded up");
    assert!(events(&mut h).is_empty());
}

#[test]
fn the_album_keeps_secrets() {
    let h = open(input(), Page::Album);
    assert!(h.query_by_label("Alter Stiefel ×3").is_some());
    assert!(h.query_by_label("?").is_some());
    assert!(h.query_by_label("Angeln: 2").is_some());
}

#[test]
fn four_in_a_row_is_played_to_its_end() {
    let mut h = open(input(), Page::Four);
    for turn in 0..42 {
        let column = turn % 7 + 1;
        let name = format!("Spalte {column}");
        h.get_by_label_contains(&name).click();
        h.run_ok();
        for _ in 0..60 {
            h.step();
        }
        if is_over(&h) {
            break;
        }
    }
    let over = after_moves(&mut h);
    assert!(
        matches!(over.as_slice(), [UiEvent::BoardGameOver(_)]),
        "{over:?}"
    );
    click(&mut h, "Neue Runde");
}

#[test]
fn accessories_and_the_new_switches() {
    let mut h = open(input(), Page::Figure);
    let nothing = h.query_all_by_role_and_label(Role::Button, "Nichts");
    assert_eq!(nothing.count(), 1, "the daemon lists it as well");
    click(&mut h, "Kopfhörer");
    click(&mut h, "Clownsnase");
    assert!(h.query_by_role_and_label(Role::Button, "Krone").is_none());
    let mut all = events(&mut h);
    h.state_mut().ui.show_page(Page::Behaviour);
    h.run_steps(4);
    switch(&mut h, "Zu Musik tanzen");
    switch(&mut h, "Beim Spielen zuschauen");
    switch(&mut h, "Dabei das Spiel kommentieren");
    click(&mut h, "Tagesablauf");
    switch(&mut h, "Akku und Auslastung bemerken");
    switch(&mut h, "Auf blinkende Programme zeigen");
    click(&mut h, "Verhalten");
    switch(&mut h, "Bekommt Besuch");
    h.state_mut().ui.show_page(Page::System);
    h.run_steps(4);
    switch(&mut h, "Mit Windows starten");
    all.extend(events(&mut h));
    let none = SettingsChange::default;
    assert_eq!(
        all,
        [
            changed(SettingsChange {
                accessory: Some(Accessory::Headphones),
                ..none()
            }),
            UiEvent::ThingChosen("karneval/nase".into()),
            changed(SettingsChange {
                dances_along: Some(true),
                ..none()
            }),
            changed(SettingsChange {
                watches_games: Some(true),
                ..none()
            }),
            changed(SettingsChange {
                comments_games: Some(true),
                ..none()
            }),
            changed(SettingsChange {
                notices_computer: Some(true),
                ..none()
            }),
            changed(SettingsChange {
                notices_flashing: Some(true),
                ..none()
            }),
            changed(SettingsChange {
                has_visitors: Some(true),
                ..none()
            }),
            changed(SettingsChange {
                starts_with_system: Some(true),
                ..none()
            }),
        ]
    );
}

#[test]
fn the_wardrobe_offers_what_the_file_has() {
    let garment = |id: &str, title: &str, is_on, is_needed, is_look| GarmentEntry {
        id: id.into(),
        title: title.into(),
        is_on,
        is_needed,
        is_look,
    };
    let mut input = input();
    let h = open(input.clone(), Page::Figure);
    assert!(h.query_by_label_contains("Garderobe").is_none());
    input.wardrobe = vec![
        garment("look:", "", true, false, true),
        garment("look:night", "Night", false, false, true),
        garment("part:wings", "Wings", true, false, false),
        garment("part:dress", "Dress", true, true, false),
    ];
    let mut h = open(input, Page::Wardrobe);
    click(&mut h, "Night");
    switch(&mut h, "Wings");
    switch(&mut h, "Dress");
    let switched = |id: &str, on| UiEvent::GarmentSwitched { id: id.into(), on };
    assert_eq!(
        events(&mut h),
        [switched("look:night", true), switched("part:wings", false)]
    );
}

#[test]
fn changes_its_clothes_in_the_ring_if_there_are_several() {
    let look = |id: &str, title: &str, is_on| GarmentEntry {
        id: id.into(),
        title: title.into(),
        is_on,
        is_needed: false,
        is_look: true,
    };
    let mut input = input();
    input.wardrobe = vec![look("look:dress", "Dress", true)];
    assert!(
        ring(input.clone(), &[])
            .query_by_label("Umziehen")
            .is_none()
    );
    input.wardrobe.push(look("look:bikini", "Bikini", false));
    let switched = UiEvent::GarmentSwitched {
        id: "look:bikini".into(),
        on: true,
    };
    let mut h = ring(input.clone(), &["Umziehen", "Bikini"]);
    let seen = events(&mut h);
    assert_eq!(seen, [UiEvent::RingUsed, UiEvent::RingClosed, switched]);
    // What it wears it keeps.
    let mut h = ring(input.clone(), &["Umziehen", "Kleid"]);
    assert_eq!(events(&mut h), [UiEvent::RingUsed, UiEvent::RingClosed]);
    // Too many for the wheel.
    for i in 0..8 {
        input.wardrobe.push(look(&format!("look:{i}"), "x", false));
    }
    let mut h = ring(input, &["Umziehen"]);
    let page = UiEvent::MenuWanted(Page::Wardrobe);
    assert_eq!(events(&mut h), [UiEvent::RingClosed, page]);
}

#[test]
fn the_user_gives_the_figure_a_name() {
    let mut input = input();
    input.own_name = "Mia Morgenrot".into();
    let mut h = open(input, Page::Figure);
    // It has no other name yet, so there is nothing to change.
    click(&mut h, "Übernehmen");
    h.get_by_role(Role::TextInput).focus();
    h.run_ok();
    h.get_by_role(Role::TextInput).type_text(" Lumi ");
    h.run_ok();
    click(&mut h, "Übernehmen");
    let named = |name: &str| UiEvent::FigureNamed(name.into());
    assert_eq!(events(&mut h), [named("Lumi")]);
    h.state_mut().input.chosen_name = Some("Lumi".into());
    h.run_ok();
    let shown = |h: &Harness<'_, State>| h.get_by_role(Role::TextInput).value();
    assert_eq!(shown(&h).as_deref(), Some("Lumi"));
    // Another figure has its own name.
    h.state_mut().input.current_figure = "b.glb".into();
    h.state_mut().input.chosen_name = None;
    h.run_ok();
    assert_eq!(shown(&h).unwrap_or_default(), "");
}

/// The text on the sheet, not what the figure is to do.
fn sheet_text(h: &Harness<'static, State>) -> String {
    let field = h.get_by_role(Role::MultilineTextInput);
    field.value().unwrap_or_default()
}

fn type_on_sheet(h: &mut Harness<'static, State>, words: &str) {
    h.get_by_role(Role::MultilineTextInput).focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::End);
    h.run_steps(2);
    h.event(egui::Event::Text(words.into()));
    h.run_steps(2);
}

/// Until the pause after the last letter is over.
fn pause(h: &mut Harness<'static, State>) {
    h.run_steps(60);
}

fn edited(revision: u64, edit: u64, text: &str) -> UiEvent {
    UiEvent::Notepad(StageToDaemon::EditSheet {
        id: 3,
        revision,
        edit,
        text: text.into(),
    })
}

#[test]
fn typing_goes_out_and_the_figures_part_comes_in() {
    let mut h = open(input(), Page::Notepad);
    assert_eq!(sheet_text(&h), "Rede\nLiebe Gäste");
    type_on_sheet(&mut h, "!");
    assert_eq!(events(&mut h), [], "not every letter by itself");
    pause(&mut h);
    assert_eq!(events(&mut h), [edited(10, 1, "Rede\nLiebe Gäste!")]);

    // Typed on before the answer: it is based on what was sent.
    type_on_sheet(&mut h, "!");
    h.state_mut().input.notepad = Some(sheet("REDE\nLiebe Gäste!", 12, 1, 11));
    h.run_steps(1);
    assert_eq!(sheet_text(&h), "Rede\nLiebe Gäste!!");
    pause(&mut h);
    assert_eq!(events(&mut h), [edited(11, 2, "Rede\nLiebe Gäste!!")]);

    // Now both parts are there, and the cursor is still at the end.
    h.state_mut().input.notepad = Some(sheet("Die REDE\nLiebe Gäste!!", 14, 2, 13));
    h.run_steps(2);
    assert_eq!(sheet_text(&h), "Die REDE\nLiebe Gäste!!");
    h.event(egui::Event::Text("?".into()));
    pause(&mut h);
    assert_eq!(events(&mut h), [edited(14, 3, "Die REDE\nLiebe Gäste!!?")]);
}

#[test]
fn nothing_typed_is_lost_on_the_way() {
    let mut h = open(input(), Page::Notepad);
    // Closed at once.
    type_on_sheet(&mut h, "!");
    h.state_mut().ui.close_menu();
    h.run_steps(3);
    let sent = events(&mut h);
    assert!(
        sent.contains(&edited(10, 1, "Rede\nLiebe Gäste!")),
        "{sent:?}"
    );
    // The daemon ends before it answers, and knows nothing of it.
    h.state_mut().input.connected = false;
    h.run_steps(2);
    h.state_mut().input.connected = true;
    h.state_mut().input.notepad = Some(sheet("Rede\nLiebe Gäste", 90, 0, 0));
    pause(&mut h);
    let sent = events(&mut h);
    assert!(
        matches!(sent.as_slice(), [UiEvent::Notepad(StageToDaemon::EditSheet { edit: 2, text, .. })]
            if text == "Rede\nLiebe Gäste!"),
        "{sent:?}"
    );
}

#[test]
fn the_figure_is_told_what_to_do_with_the_marked_part() {
    let work = |wish, part| UiEvent::Notepad(StageToDaemon::WorkOnSheet { id: 3, wish, part });
    let mut h = open(input(), Page::Notepad);
    click(&mut h, "Weiterschreiben");
    assert_eq!(events(&mut h), [work(SheetWish::GoOn, None)]);
    h.get_by_role(Role::MultilineTextInput).focus();
    h.run_steps(2);
    let ctrl = egui::Modifiers::COMMAND | egui::Modifiers::CTRL;
    h.key_press_modifiers(ctrl, Key::Home);
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::SHIFT, Key::End);
    h.run_steps(2);
    h.get_by_label("Es geht nur um den markierten Teil.");
    // Still marked while the wish is typed.
    write(&mut h, " kürzer ");
    click(&mut h, "Auftrag geben");
    let part = Some(SheetPart { from: 0, to: 4 });
    let words = "kürzer".into();
    assert_eq!(events(&mut h), [work(SheetWish::Tell { words }, part)]);
}

#[test]
fn what_is_typed_goes_out_before_the_wish() {
    let mut h = open(input(), Page::Notepad);
    type_on_sheet(&mut h, "!");
    h.get_by_role_and_label(Role::Button, "Verbessern").click();
    h.run_steps(3);
    let told = events(&mut h);
    let [
        UiEvent::Notepad(StageToDaemon::EditSheet { .. }),
        UiEvent::Notepad(StageToDaemon::WorkOnSheet { .. }),
    ] = told.as_slice()
    else {
        panic!("{told:?}");
    };
}

#[test]
fn sheets_are_turned_and_thrown_away_only_on_the_second_click() {
    let tell = |message| [UiEvent::Notepad(message)];
    let mut h = open(input(), Page::Notepad);
    click(&mut h, "Einkauf");
    assert_eq!(
        events(&mut h),
        tell(StageToDaemon::OpenSheet { id: Some(2) })
    );
    click(&mut h, "Neues Blatt");
    assert_eq!(events(&mut h), tell(StageToDaemon::OpenSheet { id: None }));
    click(&mut h, "Wegwerfen");
    assert_eq!(events(&mut h), []);
    click(&mut h, "Wirklich weg?");
    assert_eq!(events(&mut h), tell(StageToDaemon::DropSheet { id: 3 }));
}

#[test]
fn the_figure_can_be_stopped_and_what_it_wrote_taken_back() {
    let mut input = input();
    let with = |is_writing, can_undo| {
        let view = NotepadView::clone(&sheet("Rede", 10, 0, 0));
        Some(Arc::new(NotepadView {
            is_writing,
            can_undo,
            ..view
        }))
    };
    input.notepad = with(true, false);
    let mut h = open(input, Page::Notepad);
    assert!(h.query_by_label("Verbessern").is_none());
    click(&mut h, "Stopp");
    h.state_mut().input.notepad = with(false, true);
    h.run_steps(2);
    click(&mut h, "Zurücknehmen");
    assert_eq!(
        events(&mut h),
        [
            UiEvent::Notepad(StageToDaemon::StopSheetWork),
            UiEvent::Notepad(StageToDaemon::UndoSheetWork { id: 3 }),
        ]
    );
}

#[test]
fn the_figure_reads_the_sheet_aloud_until_it_is_to_stop() {
    let mut h = open(input(), Page::Notepad);
    click(&mut h, "Vorlesen");
    let view = NotepadView::clone(&sheet("Rede", 10, 0, 0));
    h.state_mut().input.notepad = Some(Arc::new(NotepadView {
        is_reading: true,
        ..view
    }));
    h.run_steps(2);
    click(&mut h, "Aufhören");
    assert_eq!(
        events(&mut h),
        [
            UiEvent::Notepad(StageToDaemon::ReadSheet { id: 3, part: None }),
            UiEvent::Notepad(StageToDaemon::StopReading),
        ]
    );
}

#[test]
fn without_a_model_the_notepad_is_only_for_the_user() {
    let mut input = input();
    if let Some(voice) = &mut input.voice {
        voice.thinks = false;
    }
    let mut h = open(input, Page::Notepad);
    assert!(h.query_by_label("Verbessern").is_none());
    type_on_sheet(&mut h, "!");
    pause(&mut h);
    assert_eq!(events(&mut h).len(), 1);
}

#[test]
fn asks_what_to_do_with_something_dropped() {
    let mut input = input();
    input.dropped = Some(DropView {
        name: "liste.txt".into(),
        can_look: false,
        can_read: false,
    });
    let mut h = harness(input);
    h.run_steps(3);
    h.get_by_label("liste.txt");
    assert_eq!(h.state().ui.rects().len(), 1, "it can be clicked");
    assert!(h.query_by_label("Nur ansehen").is_none());
    assert!(h.query_by_label("Vorlesen").is_none());
    if let Some(dropped) = &mut h.state_mut().input.dropped {
        dropped.can_read = true;
    }
    h.run_steps(3);
    press(&mut h, "Vorlesen");
    assert_eq!(events(&mut h), [UiEvent::DropUsed(DropUse::Read)]);
    for button in ["Auf den Notizblock", "Als Aufgabe merken", "Doch nichts"] {
        press(&mut h, button);
    }
    assert_eq!(
        events(&mut h),
        [DropUse::Note, DropUse::Task, DropUse::Nothing].map(UiEvent::DropUsed)
    );
    h.key_press(Key::Escape);
    h.run_ok();
    assert_eq!(events(&mut h), [UiEvent::DropUsed(DropUse::Nothing)]);
    h.state_mut().input.dropped = None;
    h.run_steps(2);
    assert!(h.state().ui.rects().is_empty());
}

#[test]
fn a_slider_follows_the_arrows() {
    let mut h = open(input(), Page::Voice);
    h.get_by_role_and_label(Role::Slider, "Lautstärke").focus();
    h.run_steps(2);
    h.key_press(Key::ArrowLeft);
    h.run_steps(3);
    let sent = events(&mut h);
    let Some(UiEvent::SettingsChanged(change)) = sent.first() else {
        panic!("{sent:?}");
    };
    assert!(
        change.volume.is_some_and(|v| (70..80).contains(&v)),
        "{change:?}"
    );
}

#[test]
fn the_search_knows_areas_and_what_can_be_chosen() {
    let mut h = open(input(), Page::Figure);
    search(&mut h, "brille");
    h.get_by_role_and_label(Role::Button, "Brille");
    click(&mut h, "Suche leeren");
    let field = h.get_by_role(Role::SearchInput).value();
    assert_eq!(field.unwrap_or_default(), "");
    search(&mut h, "privatsphäre fenster");
    h.get_by_label("Privatsphäre · Was es bemerkt");
}

#[test]
fn enter_notes_an_appointment_but_never_without_a_title() {
    let mut h = open(input(), Page::Appointments);
    click(&mut h, "Termin eintragen");
    assert_eq!(events(&mut h), []);
    write(&mut h, "Planung");
    h.key_press(Key::Enter);
    h.run_ok();
    let sent = events(&mut h);
    assert!(
        matches!(
            &sent[..],
            [UiEvent::Everyday(StageToDaemon::AddAppointment { title, .. })] if title == "Planung"
        ),
        "{sent:?}"
    );
}

#[test]
fn escape_leaves_the_sheet_first_and_then_the_page() {
    let mut h = open(input(), Page::Notepad);
    type_on_sheet(&mut h, "x");
    h.key_press(Key::Escape);
    h.run_ok();
    assert_eq!(h.state().ui.page(), Page::Notepad);
    assert!(!events(&mut h).contains(&UiEvent::RingWanted));
    h.key_press(Key::Escape);
    h.run_ok();
    assert!(events(&mut h).contains(&UiEvent::RingWanted));
}

#[test]
fn the_menu_is_taken_at_its_head_and_goes_where_it_is_put() {
    let mut h = open(input(), Page::Figure);
    let rect = h.state().ui.menu_rect().expect("open");
    // In the head, between the title and the button that closes it.
    let head = pos2(rect.right() - 90.0, rect.top() + 32.0);
    h.hover_at(head);
    h.drag_at(head);
    h.run_steps(2);
    h.hover_at(head + vec2(-60.0, 40.0));
    h.run_steps(2);
    assert_eq!(events(&mut h), [UiEvent::MenuGrabbed]);
    h.drop_at(head + vec2(-60.0, 40.0));
    h.run_steps(2);
    assert_eq!(events(&mut h), [UiEvent::MenuDropped]);

    h.state_mut().input.menu_at = Some(pos2(20.0, 30.0));
    h.run_steps(3);
    assert_eq!(
        h.state().ui.menu_rect().expect("open").min,
        pos2(20.0, 30.0)
    );
    // Too low: it moves up until all of it can be seen.
    h.state_mut().input.menu_at = Some(pos2(20.0, 5000.0));
    h.run_steps(3);
    let rect = h.state().ui.menu_rect().expect("open");
    let screen = h.state().input.screen;
    assert!(screen.contains_rect(rect) && rect.bottom() > screen.bottom() - 1.0);
}

fn seat(who: CardPlayer, name: Option<&str>, cards: u8) -> CardSeat {
    CardSeat {
        who,
        name: name.map(Into::into),
        cards,
        open: Vec::new(),
        total: None,
        cookies: None,
        outcome: None,
    }
}

/// A game of Last Card in which the user has a five and a card with a wish.
fn table() -> CardTable {
    let blue = |number| Card::Number {
        paint: Paint::Blue,
        number,
    };
    CardTable {
        game: CardGame::Colors,
        seats: vec![
            seat(CardPlayer::Host, None, 4),
            seat(CardPlayer::Guest, Some("Rin"), 3),
            seat(CardPlayer::User, None, 3),
        ],
        turn: Some(CardPlayer::User),
        top: Some(blue(2)),
        wish: None,
        stock: 40,
        step: 7,
        last: None,
        round: 1,
        rounds: 1,
        is_over: false,
        winner: None,
        hand: Some(CardHand {
            cards: [
                (blue(5), true),
                (Card::Skip { paint: Paint::Red }, false),
                (Card::Wild, true),
            ]
            .map(|(card, fits)| HandCard { card, fits })
            .to_vec(),
            may_draw: 2,
            may_pass: false,
            may_hit: false,
        }),
    }
}

fn picked(h: &Harness<'static, State>) -> Vec<(u32, CardPick)> {
    (h.state().events.iter())
        .filter_map(|event| match event {
            UiEvent::CardPicked { step, pick } => Some((*step, *pick)),
            _ => None,
        })
        .collect()
}

#[test]
fn plays_and_draws_cards() {
    let show = |table: CardTable| {
        let mut h = harness(UiInput {
            own_name: "Snowwhite".into(),
            cards: Some(Arc::new(table)),
            ..input()
        });
        h.run_steps(4);
        h
    };
    let mut h = show(table());
    assert!(h.state().ui.cards_rect().is_some());
    h.get_by_label("Snowwhite: 4 Karten");
    h.get_by_label("Rin: 3 Karten");
    h.get_by_label("Du bist dran");
    click(&mut h, "Rot Aussetzen");
    assert!(picked(&h).is_empty(), "it does not fit");
    click(&mut h, "Blau 5");
    let five = CardPick::Play {
        index: 0,
        wish: None,
    };
    assert_eq!(picked(&h), [(7, five)]);
    click(&mut h, "2 ziehen");
    assert_eq!(picked(&h).len(), 1, "one thing at a time");

    let mut h = show(table());
    click(&mut h, "Farbwahl");
    assert!(picked(&h).is_empty(), "it asks for the color first");
    click(&mut h, "Grün");
    let wild = CardPick::Play {
        index: 2,
        wish: Some(CardWish::Paint {
            paint: Paint::Green,
        }),
    };
    assert_eq!(picked(&h), [(7, wild)]);

    let mut h = show(table());
    click(&mut h, "2 ziehen");
    assert_eq!(picked(&h), [(7, CardPick::Draw)]);

    // The same with a click on the stock, but only if it is allowed.
    let mut h = show(table());
    click(&mut h, "Kartenstapel");
    click(&mut h, "Kartenstapel");
    assert_eq!(picked(&h), [(7, CardPick::Draw)]);
    let mut others = table();
    others.turn = Some(CardPlayer::Host);
    let mut h = show(others);
    click(&mut h, "Kartenstapel");
    assert!(picked(&h).is_empty());
}

#[test]
fn the_cards_are_taken_at_their_head_and_go_where_they_are_put() {
    let mut rounds = table();
    rounds.rounds = 5;
    let mut h = harness(UiInput {
        cards: Some(Arc::new(rounds)),
        ..input()
    });
    h.run_steps(4);
    let rect = h.state().ui.cards_rect().expect("shown");
    let head = pos2(rect.center().x, rect.top() + 20.0);
    let to = head + vec2(-60.0, 40.0);
    let _ = events(&mut h);
    h.hover_at(head);
    h.drag_at(head);
    h.run_steps(2);
    h.hover_at(to);
    h.run_steps(2);
    assert_eq!(events(&mut h), [UiEvent::CardsGrabbed]);
    h.drop_at(to);
    h.run_steps(2);
    assert_eq!(events(&mut h), [UiEvent::CardsDropped]);

    h.state_mut().input.cards_at = Some(pos2(20.0, 30.0));
    h.run_steps(3);
    let put = h.state().ui.cards_rect().expect("shown");
    assert_eq!(put.min, pos2(20.0, 30.0));
    click(&mut h, "Blau 5");
    assert_eq!(picked(&h).len(), 1, "they can be played there");
    // Too low: they move up until all of them can be seen.
    h.state_mut().input.cards_at = Some(pos2(20.0, 5000.0));
    h.run_steps(3);
    let low = h.state().ui.cards_rect().expect("shown");
    assert!(h.state().input.cards_screen.contains_rect(low));
}

#[test]
fn cards_come_one_after_the_other() {
    let mut dealt = table();
    dealt.last = Some(CardMove {
        by: CardPlayer::Host,
        act: CardAct::Deals,
    });
    let lasts = Duration::from_millis(dealt.settles_ms().into());
    let mut h = harness(UiInput {
        cards: Some(Arc::new(dealt)),
        ..input()
    });
    h.run_steps(4);
    h.get_by_label("Es wird gemischt und ausgeteilt");
    h.get_by_label("Rin: 0 Karten");
    assert!(h.query_by_label("Blau 5").is_none(), "not dealt yet");
    click(&mut h, "Kartenstapel");
    assert!(picked(&h).is_empty(), "nobody draws now");
    let frames = |time: Duration| (time.as_secs_f32() * 4.0).ceil() as usize + 2;
    h.run_steps(frames(lasts));
    h.get_by_label("Du bist dran");
    h.get_by_label("Rin: 3 Karten");
    click(&mut h, "Blau 5");
    assert_eq!(picked(&h).len(), 1);
    // The next card is on its way for a moment.
    let mut drawn = table();
    drawn.step = 8;
    drawn.last = Some(CardMove {
        by: CardPlayer::User,
        act: CardAct::Draws { count: 1 },
    });
    let lasts = Duration::from_millis(drawn.settles_ms().into());
    h.state_mut().input.cards = Some(Arc::new(drawn));
    h.run_steps(1);
    h.get_by_label("Blau 5");
    assert!(h.query_by_label("Farbwahl").is_none());
    h.run_steps(frames(lasts));
    h.get_by_label("Farbwahl");
}

#[test]
fn cards_are_only_for_those_who_play() {
    // As the stage of the visitor gets it.
    let mut watched = table();
    watched.hand = None;
    watched.turn = Some(CardPlayer::Host);
    let mut h = harness(UiInput {
        cards: Some(Arc::new(watched)),
        ..input()
    });
    h.run_steps(4);
    assert!(h.state().ui.cards_rect().is_none());
    // Another round only without a visitor.
    let mut over = table();
    over.is_over = true;
    over.turn = None;
    over.winner = Some(CardPlayer::User);
    h.state_mut().input.cards = Some(Arc::new(over.clone()));
    h.run_steps(4);
    h.get_by_label("Du hast gewonnen!");
    assert!(h.query_by_label("Nochmal").is_none());
    over.seats.remove(1);
    h.state_mut().input.cards = Some(Arc::new(over));
    h.run_steps(4);
    click(&mut h, "Nochmal");
    assert_eq!(picked(&h), [(7, CardPick::Again)]);
}

#[test]
fn all_cards_stay_within_the_panel() {
    for count in [1, 9, 10, 25] {
        let mut full = table();
        let card = HandCard {
            card: Card::Wild,
            fits: false,
        };
        full.hand = Some(CardHand {
            cards: vec![card; count],
            ..CardHand::default()
        });
        let mut h = harness(UiInput {
            cards: Some(Arc::new(full)),
            ..input()
        });
        h.run_steps(5);
        let rect = h.state().ui.cards_rect().expect("shown");
        assert!(rect.width() < 370.0 && rect.height() < 720.0, "{rect:?}");
        let mut seen = 0;
        for card in h.query_all_by_label("Farbwahl") {
            assert!(rect.contains_rect(card.rect()), "{count}");
            seen += 1;
        }
        assert_eq!(seen, count);
    }
}
