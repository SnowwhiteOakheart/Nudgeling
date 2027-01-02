//! Draws the pages of the settings into pictures, in both languages, whole and
//! without a window, for the website:
//! `cargo run -p nudgeling-stage-ui --example pages -- <folder> [photo.png]`.
//! With a photo it draws the album with it instead.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use nudgeling_protocol::{
    Accessory, AudioDevice, Card, CardGame, CardHand, CardPlayer, CardSeat, CardTable, CardWish,
    FigureVoice, FirstItem, FirstPhoto, HandCard, Keepsake, MakesRoom, NookNeed, NookPiece,
    OpenSheet, PackItem, Paint, Rank, SearchProblem, SheetItem, Suit, TalkItem, UiLanguage,
    VoiceState, WebPage,
};
use nudgeling_stage_ui::{
    Album, AudioDevices, DropView, FigureEntry, Hours, InspectTarget, Inspected, Nook, NotepadView,
    PackFile, PackReport, Page, Report, SearchAccess, Settings, Shortcuts, Sources, Ui, UiInput,
    Voice, WeatherPlace,
};

/// Large enough for the longest page.
const SCREEN: egui::Vec2 = vec2(620.0, 2000.0);

/// The settings as they are after the installation.
fn input(language: UiLanguage) -> UiInput {
    let area = Rect::from_min_size(Pos2::ZERO, SCREEN);
    let device = |id: &str, name: &str| AudioDevice {
        id: id.into(),
        name: name.into(),
    };
    UiInput {
        area,
        screen: area,
        // Outside, on the left.
        body: Rect::from_min_size(egui::pos2(-20.0, 0.0), vec2(10.0, 10.0)),
        connected: true,
        settings: Settings {
            lively: true,
            microphone: true,
            remembers_talks: true,
            quiet_hours: Hours {
                from: 22 * 60,
                to: 8 * 60,
            },
            barge_in: true,
            ui_language: language,
            figure_language: language.spoken(),
            reads_titles: true,
            notices_typing: true,
            dances_along: true,
            watches_games: true,
            notices_computer: true,
            notices_flashing: true,
            looks_up: true,
            raw_microphone: Some(false),
            looks_for_updates: true,
            makes_room: MakesRoom::Auto,
            ears: nudgeling_protocol::Ears::Auto,
            starts_with_system: Some(false),
            figure_voice: Some(FigureVoice::Vivian),
            foley: true,
            foley_volume: 50,
            noises: true,
            noises_volume: 80,
            ..Settings::default()
        },
        voice: Some(Voice {
            state: VoiceState::Ready,
            can_listen: true,
            thinks: true,
            problem: None,
        }),
        accessories: vec![Accessory::None, Accessory::Glasses],
        weather: WeatherPlace::default(),
        audio: Some(AudioDevices {
            outputs: vec![
                device(
                    "a",
                    language.pick(
                        "Lautsprecher (Realtek)",
                        "Speakers (Realtek)",
                        "扬声器 (Realtek)",
                    ),
                ),
                device(
                    "b",
                    language.pick(
                        "Kopfhörer (Headset)",
                        "Headphones (Headset)",
                        "耳机 (Headset)",
                    ),
                ),
            ],
            inputs: vec![
                device(
                    "c",
                    language.pick(
                        "Mikrofon (Realtek)",
                        "Microphone (Realtek)",
                        "麦克风 (Realtek)",
                    ),
                ),
                device(
                    "d",
                    language.pick(
                        "Mikrofon (Headset)",
                        "Microphone (Headset)",
                        "麦克风 (Headset)",
                    ),
                ),
            ],
            output: None,
            input: None,
        }),
        shortcuts: Some(Shortcuts {
            layer: Some(
                language
                    .pick("Strg+Alt+U", "Ctrl+Alt+U", "Ctrl+Alt+U")
                    .into(),
            ),
            hide: Some(
                language
                    .pick("Strg+Alt+N", "Ctrl+Alt+N", "Ctrl+Alt+N")
                    .into(),
            ),
            ..Shortcuts::default()
        }),
        figures: vec![FigureEntry {
            file: "a.glb".into(),
            title: "Snowwhite Oakheart".into(),
        }],
        current_figure: "a.glb".into(),
        own_name: "Snowwhite".into(),
        talks: vec![TalkItem {
            id: 1,
            when: language
                .pick(
                    "27.12.2026, 18:04",
                    "2026-12-27, 18:04",
                    "2026年12月27日 18:04",
                )
                .into(),
            user: language
                .pick(
                    "Meine Schwester hat bald Geburtstag.",
                    "My sister's birthday is coming up.",
                    "我姐姐快过生日了。",
                )
                .into(),
            buddy: language
                .pick(
                    "Oh, wie schön! Was schenkst du ihr denn?",
                    "Oh, how nice! What will you give her?",
                    "哇，真好！你要送她什么呀？",
                )
                .into(),
        }],
        version: env!("CARGO_PKG_VERSION").into(),
        ..UiInput::default()
    }
}

/// A draft on the notepad; `is_new` as it is for the first time.
fn input_writing(language: UiLanguage, is_new: bool) -> UiInput {
    let title = |id, title: (&str, &str)| SheetItem {
        id,
        title: language.pick(title.0, title.1, title.1).to_owned(),
    };
    let text = language.pick(
        "Rede zum Sommerfest\n\nLiebe Nachbarn,\n\nschön, dass ihr alle da seid! Seit zehn Jahren \
         feiern wir zusammen, und jedes Mal ist der Kuchen zu schnell weg.\n\n- Danke an alle Helfer\n\
         - Das Programm\n- Um acht spielt die Band",
        "Speech for the summer party\n\nDear neighbours,\n\nhow nice that you are all here! We have \
         been celebrating together for ten years, and every time the cake is gone too soon.\n\n\
         - Thanks to all helpers\n- The programme\n- The band plays at eight", "夏日聚会致辞\n\n亲爱的邻居们：\n\n很高兴大家都来了！我们一起庆祝已经十年了，每次蛋糕都吃得太快。\n\n- 感谢所有帮忙的人\n- 节目安排\n- 乐队八点开始演奏");
    let mut sheets = vec![
        title(1, ("Rede zum Sommerfest", "Speech for the summer party")),
        title(2, ("Einkauf", "Shopping")),
        title(3, ("backup.ps1", "backup.ps1")),
    ];
    if is_new {
        sheets = vec![title(1, ("", ""))];
    }
    UiInput {
        voice: Some(Voice {
            state: VoiceState::Ready,
            can_listen: true,
            thinks: true,
            problem: None,
        }),
        notepad: Some(Arc::new(NotepadView {
            sheets,
            open: Some(OpenSheet {
                id: 1,
                revision: 1,
                text: if is_new { "" } else { text }.to_owned(),
                edit: 0,
                edit_revision: 0,
            }),
            is_writing: false,
            can_undo: !is_new,
            is_reading: false,
        })),
        ..input(language)
    }
}

/// The inspector with a content folder that has a broken file.
fn input_looking(language: UiLanguage, broken: bool) -> UiInput {
    let target = InspectTarget {
        key: if broken { "a.glb" } else { "carnival" }.into(),
        is_pack: !broken,
    };
    let file = |name: &str, problem: Option<&str>| PackFile {
        name: name.into(),
        bytes: 48_200,
        problem: problem.map(Into::into),
    };
    let report = if broken {
        Report::Broken("glTF error: invalid Glb magic".into())
    } else {
        Report::Pack(PackReport {
            title: "Carnival".into(),
            author: "Alex Beispiel".into(),
            license: "CC0-1.0".into(),
            problem: None,
            things: vec![
                file("nose.glb", None),
                file("cap.glb", Some("more than 20,000 triangles")),
            ],
            dances: vec![file("polka.vrma", None)],
            lines: vec![file("de.json", None)],
        })
    };
    UiInput {
        packs: vec!["carnival".into()],
        inspecting: Some(target.clone()),
        inspected: Some(Inspected { target, report }),
        ..input(language)
    }
}

/// With content folders of others.
fn input_gallery(language: UiLanguage) -> UiInput {
    let pack = |title: &str, author: &str, (lines, dances, things)| PackItem {
        name: title.to_lowercase(),
        title: title.into(),
        author: author.into(),
        license: "CC0-1.0".into(),
        lines,
        dances,
        things,
        is_on: things > 0,
        is_broken: false,
    };
    UiInput {
        gallery: vec![
            pack("Carnival", "Ada", (12, 1, 2)),
            pack("Polka", "Jonas", (0, 3, 0)),
            PackItem {
                is_broken: true,
                ..pack("hats", "", (0, 0, 0))
            },
        ],
        ..input(language)
    }
}

/// With something in its own place.
fn input_nook(language: UiLanguage) -> UiInput {
    let piece = |what, names: (&str, &str), is_there, needs: &[(&str, u32, u32)]| NookPiece {
        what,
        name: if language == UiLanguage::De {
            names.0
        } else {
            names.1
        }
        .into(),
        is_there,
        needs: needs
            .iter()
            .map(|&(name, count, has)| NookNeed {
                name: name.into(),
                count,
                has,
            })
            .collect(),
    };
    let nook = Nook {
        pieces: vec![
            piece(
                Keepsake::Plant,
                ("eine Topfpflanze", "a potted plant"),
                true,
                &[],
            ),
            piece(Keepsake::Cushion, ("ein Kissen", "a cushion"), true, &[]),
            piece(
                Keepsake::Chest,
                ("eine Schatztruhe", "a treasure chest"),
                true,
                &[("Münze", 2, 2)],
            ),
            piece(
                Keepsake::Rug,
                ("ein Knopfteppich", "a rug of buttons"),
                false,
                &[("Knopf", 3, 1)],
            ),
            piece(
                Keepsake::Crystal,
                ("eine Kristalllampe", "a crystal lamp"),
                false,
                &[("", 1, 0)],
            ),
        ],
        spots: vec![
            None,
            Some(Keepsake::Plant),
            None,
            Some(Keepsake::Chest),
            None,
        ],
        has_place: true,
        is_settled: true,
    };
    UiInput {
        nook,
        ..input(language)
    }
}

/// With this picture in the album.
fn input_with(language: UiLanguage, photo: Option<&str>) -> UiInput {
    let first = |title: (&str, &str), day: Option<&str>| FirstItem {
        title: language.pick(title.0, title.1, title.1).to_owned(),
        day: day.map(Into::into),
        photo: photo.filter(|_| day.is_some()).map(|path| FirstPhoto {
            id: title.1.to_owned(),
            path: path.to_owned(),
        }),
    };
    let firsts = vec![
        first(
            ("Der erste Handstand", "First handstand"),
            Some("24.12.2026"),
        ),
        first(
            ("Zu deiner Musik getanzt", "Danced to your music"),
            Some("25.12.2026"),
        ),
        first(("Der erste Besuch", "First visitor"), None),
    ];
    UiInput {
        album: Album {
            firsts,
            ..Album::default()
        },
        ..input(language)
    }
}

/// A table with cards, as the user sees it.
fn table(name: &str) -> CardTable {
    let french = |suit, rank| Card::Suited { suit, rank };
    let number = |paint, number| Card::Number { paint, number };
    let seat = |who, name: Option<&str>, cards| CardSeat {
        who,
        name: name.map(Into::into),
        cards,
        open: Vec::new(),
        total: None,
        cookies: None,
        outcome: None,
    };
    let hold = |cards: Vec<(Card, bool)>| CardHand {
        cards: (cards.into_iter())
            .map(|(card, fits)| HandCard { card, fits })
            .collect(),
        may_draw: 1,
        ..CardHand::default()
    };
    let (host, user) = (CardPlayer::Host, CardPlayer::User);
    let mut table = CardTable {
        game: CardGame::MauMau,
        seats: vec![seat(host, None, 4), seat(user, None, 5)],
        turn: Some(user),
        top: Some(french(Suit::Spades, Rank::Jack)),
        wish: Some(CardWish::Suit { suit: Suit::Hearts }),
        stock: 12,
        step: 3,
        last: None,
        round: 1,
        rounds: 1,
        is_over: false,
        winner: None,
        hand: Some(hold(vec![
            (french(Suit::Hearts, Rank::Seven), true),
            (french(Suit::Hearts, Rank::Queen), true),
            (french(Suit::Clubs, Rank::Ten), false),
            (french(Suit::Diamonds, Rank::Ace), false),
            (french(Suit::Spades, Rank::King), false),
        ])),
    };
    if name == "cards_blackjack" {
        table.game = CardGame::Blackjack;
        (table.top, table.wish, table.rounds, table.round) = (None, None, 5, 2);
        let dealt = [
            (vec![french(Suit::Spades, Rank::Nine)], 9, 2),
            (
                vec![
                    french(Suit::Hearts, Rank::King),
                    french(Suit::Clubs, Rank::Four),
                ],
                14,
                2,
            ),
        ];
        for (seat, (open, total, cards)) in table.seats.iter_mut().zip(dealt) {
            (seat.open, seat.total, seat.cards) = (open, Some(total), cards);
            seat.cookies = Some(10);
        }
        let own = table.seats[1].open.iter().map(|&card| (card, false));
        table.hand = Some(CardHand {
            may_draw: 0,
            may_hit: true,
            ..hold(own.collect())
        });
    } else if name != "cards_mau_mau" {
        table.game = CardGame::Colors;
        table.wish = None;
        table.top = Some(number(Paint::Blue, 4));
        table
            .seats
            .insert(1, seat(CardPlayer::Guest, Some("Rin"), 1));
        table.hand = Some(hold(vec![
            (number(Paint::Blue, 7), true),
            (number(Paint::Yellow, 4), true),
            (number(Paint::Green, 9), false),
            (Card::Skip { paint: Paint::Red }, false),
            (Card::Reverse { paint: Paint::Blue }, true),
            (
                Card::DrawTwo {
                    paint: Paint::Green,
                },
                false,
            ),
            (Card::Wild, true),
            (Card::WildFour, true),
        ]));
        if name == "cards_over" {
            (table.is_over, table.turn, table.winner) = (true, None, Some(CardPlayer::Guest));
        }
    }
    table
}

/// What a search found.
fn found(language: UiLanguage) -> Sources {
    let page = |title: &str, url: &str| WebPage {
        title: title.into(),
        url: url.into(),
    };
    Sources {
        queries: vec![
            language
                .pick(
                    "höchster Berg Österreichs",
                    "highest mountain in Austria",
                    "奥地利最高的山",
                )
                .into(),
        ],
        pages: vec![
            page(
                "Großglockner – Wikipedia",
                "https://de.wikipedia.org/wiki/Gro%C3%9Fglockner",
            ),
            page(
                "The highest mountains of Austria and how to climb them",
                "https://www.example.org/mountains",
            ),
            page("Alpen", "https://example.com/alpen"),
        ],
        problem: Some(SearchProblem::UsedUp),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    std::fs::create_dir_all(&folder)?;
    let photo = std::env::args().nth(2);
    let mut pages = vec![
        (Page::Figure, "figure"),
        (Page::Figure, "figure_shaped"),
        (Page::Behaviour, "behaviour"),
        (Page::Daily, "daily"),
        (Page::Voice, "voice"),
        (Page::Privacy, "privacy"),
        (Page::Privacy, "privacy_key"),
        (Page::Talks, "talks"),
        (Page::Microphones, "microphones"),
        (Page::Weather, "weather"),
        (Page::System, "system"),
        (Page::Timer, "timer"),
        (Page::Reminders, "reminders"),
        (Page::Appointments, "appointments"),
        (Page::Notepad, "notepad"),
        (Page::Notepad, "notepad_new"),
        (Page::Notepad, "dropped"),
        (Page::Gallery, "gallery"),
        (Page::Nook, "nook"),
        (Page::Inspector, "inspector_pack"),
        (Page::Inspector, "inspector_broken"),
        (Page::Notepad, "cards_mau_mau"),
        (Page::Notepad, "cards_last_card"),
        (Page::Notepad, "cards_blackjack"),
        (Page::Notepad, "cards_over"),
        (Page::Talks, "sources_bubble"),
        (Page::Talks, "sources_ring"),
    ];
    if photo.is_some() {
        pages = vec![(Page::Album, "album")];
    }
    for (language, short) in [
        (UiLanguage::De, "de"),
        (UiLanguage::En, "en"),
        (UiLanguage::Zh, "zh"),
    ] {
        for &(page, name) in &pages {
            let mut ui = Ui::new();
            ui.show_whole_pages();
            let mut harness = Harness::builder()
                .with_size(SCREEN)
                .with_pixels_per_point(1.5)
                .wgpu()
                .build_ui_state(
                    |ui, (menu, input, styled): &mut (Ui, UiInput, bool)| {
                        let ctx = ui.ctx().clone();
                        if !std::mem::replace(styled, true) {
                            menu.apply_style(&ctx);
                        }
                        menu.show(&ctx, input);
                    },
                    (
                        ui,
                        match name {
                            "figure_shaped" => UiInput {
                                character: vec![match language {
                                    UiLanguage::De => "Ziemlich frech und schlagfertig".into(),
                                    UiLanguage::En => "Quite cheeky and quick-witted".into(),
                                    UiLanguage::Zh => "相当调皮又伶牙俐齿".into(),
                                }],
                                traits: [60, 30, 20, 30, 25, 5].into(),
                                ..input(language)
                            },
                            "privacy_key" => UiInput {
                                search: SearchAccess {
                                    has_key: true,
                                    problem: Some(SearchProblem::NoCredit),
                                },
                                ..input(language)
                            },
                            "gallery" => input_gallery(language),
                            "nook" => input_nook(language),
                            "notepad" => input_writing(language, false),
                            "notepad_new" => input_writing(language, true),
                            "dropped" => UiInput {
                                dropped: Some(DropView {
                                    name: "todo.txt".into(),
                                    can_look: true,
                                    can_read: true,
                                }),
                                ..input(language)
                            },
                            cards if cards.starts_with("cards_") => UiInput {
                                cards: Some(Arc::new(table(cards))),
                                ..input(language)
                            },
                            sources if sources.starts_with("sources_") => UiInput {
                                anchor: egui::pos2(310.0, 1000.0),
                                body: Rect::from_min_size(
                                    egui::pos2(210.0, 1000.0),
                                    vec2(200.0, 400.0),
                                ),
                                sources: Some(Arc::new(found(language))),
                                ..input(language)
                            },
                            "inspector_pack" => input_looking(language, false),
                            "inspector_broken" => input_looking(language, true),
                            _ => input_with(language, photo.as_deref()),
                        },
                        false,
                    ),
                );
            if name == "sources_ring" {
                harness.state_mut().0.open_ring();
            } else if name == "sources_bubble" {
                let answer = language.pick(
                    "Der Großglockner ist 3798 Meter hoch.",
                    "The Grossglockner is 3798 metres high.",
                    "大格洛克纳山高3798米。",
                );
                let time = std::time::Duration::from_secs(30);
                harness.state_mut().0.show_bubble(answer, time);
                harness.state_mut().0.show_sources(time);
            } else if name != "dropped" && !name.starts_with("cards_") {
                harness.state_mut().0.open_menu(page);
            }
            harness.run_steps(6);
            if name == "figure_shaped" {
                let button = match language {
                    UiLanguage::De => "Selbst bestimmen",
                    UiLanguage::En => "Shape it yourself",
                    UiLanguage::Zh => "自己调整",
                };
                harness.get_by_label(button).click();
                harness.run_steps(6);
            }
            // The photos come from a thread.
            std::thread::sleep(std::time::Duration::from_millis(200));
            harness.run_steps(2);
            let rects = harness.state().0.rects();
            // The ring has many, its panel is the last one.
            let around = if name == "sources_ring" {
                rects[rects.len() - 1]
            } else {
                rects[0]
            };
            let picture = harness.render()?;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let px = |points: f32| (points * 1.5).round() as u32;
            let picture = image::imageops::crop_imm(
                &picture,
                px(around.left()),
                px(around.top()),
                px(around.width()),
                px(around.height()),
            )
            .to_image();
            picture.save(folder.join(format!("{name}.{short}.png")))?;
            println!(
                "{name}.{short}.png {}x{}",
                picture.width(),
                picture.height()
            );
        }
    }
    Ok(())
}
