use super::*;
use crate::figures::Figures;
use crate::test_rig::{DT, TestRig, near};
use nudgeling_figure::rig::PropShape;
use nudgeling_protocol::DaemonToStage;
use nudgeling_protocol::{
    ChaseState, Food, Hand, HorizontalDirection, InterruptReason, KeyUse, Language, Locomotion,
    QuietHours, Shake, Shown, Together, TouchKind, UiLanguage, WindowInteraction,
};

const PRIMARY: Monitor = Monitor {
    rect: ScreenRect::new(0, 0, 2560, 1600),
    floor: 1540.0,
    scale: 1.5,
    is_primary: true,
};
const LEFT: Monitor = Monitor {
    rect: ScreenRect::new(-1920, 0, 1920, 1080),
    floor: 1040.0,
    scale: 1.0,
    is_primary: false,
};

fn stage_with(options: Options) -> Stage {
    let mut stage = Stage::new(options, vec![LEFT, PRIMARY], Box::new(TestRig::tall(1.6)));
    stage.on_connected();
    stage
}

fn stage() -> Stage {
    stage_with(Options {
        figures: Figures::new("missing".into()),
        ..Options::default()
    })
}

fn run(stage: &mut Stage, seconds: f32) {
    for _ in 0..(seconds / DT).round() as usize {
        stage.update(DT, None);
    }
}

#[test]
fn passes_on_what_is_dropped_onto_the_figure() {
    let mut stage = stage();
    told(&mut stage);
    stage.on_drop(Path::new("C:/mia.vrm"));
    let dropped = StageToDaemon::Dropped {
        path: "C:/mia.vrm".into(),
    };
    assert_eq!(told(&mut stage), [dropped]);
    stage.on_disconnected();
    told(&mut stage);
    stage.on_drop(Path::new("C:/mia.vrm"));
    assert_eq!(told(&mut stage), [], "nobody there to take it");
}

/// Everything but the regular reports.
fn told(stage: &mut Stage) -> Vec<StageToDaemon> {
    let mut all = stage.take_outgoing();
    all.retain(|m| {
        !matches!(
            m,
            StageToDaemon::AvatarState { .. }
                | StageToDaemon::Garments { .. }
                | StageToDaemon::FigureShown { .. }
                | StageToDaemon::TakesClicks { .. }
        )
    });
    all
}

fn settings(figure_size: u8, blossom: Option<bool>) -> DaemonToStage {
    DaemonToStage::StageSettings {
        ragdoll_falls: false,
        nudges_windows: true,
        follows_windows: true,
        shoved_in_front: false,
        lively: true,
        microphone: false,
        remembers_talks: false,
        lean_graphics: false,
        quiet_hours: QuietHours { from: 0, to: 0 },
        volume: 80,
        pace: 100,
        foley: false,
        foley_volume: 50,
        noises: true,
        noises_volume: 80,
        figure_size,
        barge_in: false,
        needs_name: false,
        blossom,
        blossom_color: None,
        ui_language: UiLanguage::De,
        figure_language: Language::De,
        strict_needs: false,
        reads_titles: true,
        notices_typing: true,
        remembers_titles: false,
        remembers_songs: false,
        kept_talk_days: 0,
        dances_along: true,
        comic_effects: true,
        keepsakes: true,
        finds: true,
        daily: true,
        watches_games: true,
        comments_games: false,
        full_access: None,
        notices_computer: true,
        notices_flashing: false,
        starts_with_system: None,
        accessory: nudgeling_protocol::Accessory::None,
        accessories: Vec::new(),
        has_visitors: false,
        mischief: false,
        makes_room: nudgeling_protocol::MakesRoom::Auto,
        ears: nudgeling_protocol::Ears::Whisper,
        looks_up: true,
        raw_microphone: None,
        looks_for_updates: true,
        figure_voice: None,
    }
}

fn push(action_id: u64) -> DaemonToStage {
    DaemonToStage::PushWindow(WindowInteraction {
        action_id,
        window: WindowId(9),
        window_rect: ScreenRect::new(1000, 1200, 600, 300),
        direction: HorizontalDirection::Right,
        distance_px: 300,
        duration_ms: 1500,
        effort: 0.5,
    })
}

#[test]
fn small_sounds_are_only_told_if_somebody_wants_them() {
    let mut stage = stage();
    let read = DaemonToStage::StartActivity {
        activity: nudgeling_protocol::Activity::Read,
        at: None,
        show: None,
    };
    stage.on_message(read);
    let pages = |stage: &mut Stage| {
        run(stage, 20.0);
        let page = StageToDaemon::Foley {
            sound: nudgeling_protocol::FoleySound::Page,
        };
        told(stage).iter().filter(|m| **m == page).count()
    };
    assert_eq!(pages(&mut stage), 0);
    let mut wanted = settings(100, None);
    if let DaemonToStage::StageSettings { foley, .. } = &mut wanted {
        *foley = true;
    }
    stage.on_message(wanted);
    assert_eq!(pages(&mut stage), 2);
}

#[test]
fn does_not_start_in_front_of_a_game() {
    let home = |avoid: &[ScreenRect], screen| {
        let stage = stage_with(Options {
            avoid: avoid.to_vec(),
            screen,
            ..Options::default()
        });
        let home = stage.controller.space.layout.home().rect;
        let at = stage.controller.screen_bounds();
        assert!(at.x >= home.x && at.right() <= home.right(), "stands there");
        home
    };
    assert_eq!(home(&[], None), PRIMARY.rect);
    assert_eq!(home(&[PRIMARY.rect], None), LEFT.rect);
    assert_eq!(home(&[LEFT.rect], None), PRIMARY.rect);
    assert_eq!(home(&[LEFT.rect, PRIMARY.rect], None), PRIMARY.rect);
    assert_eq!(home(&[PRIMARY.rect], Some(1)), PRIMARY.rect, "told to");
}

#[test]
fn covers_the_figure_and_introduces_itself() {
    let stage = stage();
    let StageToDaemon::Hello {
        overlay_rect,
        screens,
        ..
    } = stage.hello()
    else {
        panic!("hello")
    };
    assert_eq!(screens, [PRIMARY.rect, LEFT.rect], "its home first");
    assert_eq!(overlay_rect, ScreenRect::new(-1920, 0, 4480, 1599));
    let window = Rect::from(stage.window());
    assert!(window.encloses(&stage.controller.screen_bounds().into()));
    assert!(window.size().x < 2100.0 && stage.ui().scale == 1.5);
    let one = stage_with(Options {
        screen: Some(0),
        ..Options::default()
    });
    assert_eq!(one.controller.space.layout.home().rect, LEFT.rect);
    let fixed = stage_with(Options {
        moves_window: false,
        ..Options::default()
    });
    assert_eq!(
        fixed.window(),
        ScreenRect::new(0, 0, 2560, 1599),
        "covers its home on Wayland"
    );
    let none = Stage::new(Options::default(), Vec::new(), Box::new(TestRig::tall(1.6)));
    assert_eq!(none.controller.space.layout.home().rect, NO_SCREEN);
}

#[test]
fn pushes_a_window_for_the_daemon() {
    let mut stage = stage();
    stage.on_message(push(4));
    run(&mut stage, 6.0);
    assert_eq!(
        told(&mut stage),
        [StageToDaemon::WindowContactReached {
            action_id: 4,
            window: WindowId(9)
        }]
    );
    // The user clicks on it.
    let at = stage.controller.anchor - vec2(0.0, 100.0);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
    let told = told(&mut stage);
    let reason = InterruptReason::UserInteraction;
    assert_eq!(
        told[0],
        StageToDaemon::ActionInterrupted {
            action_id: 4,
            reason
        }
    );
    assert!(matches!(
        told[1],
        StageToDaemon::AvatarClicked {
            button: MouseButton::Left,
            ..
        }
    ));
    assert!(
        matches!(
            told[2],
            StageToDaemon::AvatarTouched {
                touch: TouchKind::Tap,
                ..
            }
        ) && told.len() == 3
    );
}

#[test]
fn is_carried_by_the_mouse() {
    let mut stage = stage();
    let start = stage.controller.anchor;
    let at = start - vec2(0.0, 150.0);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    for i in 0..30 {
        stage.update(DT, Some(at - vec2(0.0, i as f32 * 15.0)));
    }
    assert!(stage.controller.is_in_hand() && stage.takes_clicks());
    assert!(near(stage.controller.anchor, start - vec2(0.0, 435.0)));
    stage.on_pointer(
        PointerEvent::Released(MouseButton::Left),
        at - vec2(0.0, 435.0),
    );
    run(&mut stage, 3.0);
    let carried: Vec<_> = told(&mut stage)
        .into_iter()
        .filter_map(|m| match m {
            StageToDaemon::AvatarCarried { state, drop_px } => Some((state, drop_px)),
            _ => None,
        })
        .collect();
    assert_eq!(carried[0], (CarryState::PickedUp, 0));
    assert!(carried.len() == 2 && carried[1].0 == CarryState::Landed && carried[1].1 > 400);
}

/// Presses the button on the figure and drags the pointer there, in steps.
fn drags(stage: &mut Stage, way: Vec2) {
    let at = Rect::from(stage.controller.screen_bounds()).center();
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    for i in 1..=30 {
        stage.update(DT, Some(at + way * (i as f32 / 30.0)));
    }
}

#[test]
fn slides_sideways_with_its_furniture_and_goes_on() {
    use nudgeling_protocol::Activity;
    for activity in [
        Activity::Sleep,
        Activity::Television,
        Activity::Cards,
        Activity::Tea,
        Activity::Read,
    ] {
        let mut stage = stage();
        stage.on_message(DaemonToStage::StartActivity {
            activity,
            at: None,
            show: None,
        });
        run(&mut stage, 40.0);
        let sleeps = activity == Activity::Sleep;
        let goes_on = |stage: &Stage| {
            if sleeps {
                stage.bedtime.can_slide()
            } else {
                stage.pastime.doing() == Some(activity) && stage.pastime.can_slide()
            }
        };
        assert!(goes_on(&stage), "{activity:?}");
        let extent = |stage: &Stage| {
            if sleeps {
                stage.bedtime.extent(&stage.controller)
            } else {
                stage.pastime.extent(&stage.controller)
            }
        };
        told(&mut stage);
        let (start, before) = (stage.controller.anchor, extent(&stage));
        // Not quite level, as hands are.
        drags(&mut stage, vec2(-300.0, -80.0));
        let off = stage.controller.anchor - start;
        assert!(near(off, vec2(-300.0, 0.0)), "{activity:?}: {off}");
        assert!((extent(&stage).min.x - before.min.x + 300.0).abs() < 1.0);
        assert!(!stage.controller.is_in_hand() && stage.takes_clicks());
        let up = stage.controller.pointer;
        stage.on_pointer(PointerEvent::Released(MouseButton::Left), up);
        run(&mut stage, 3.0);
        assert!(goes_on(&stage), "{activity:?}");
        assert!((stage.controller.anchor.x - start.x + 300.0).abs() < 1.0);
        let reacts = told(&mut stage).into_iter().any(|m| {
            matches!(
                m,
                StageToDaemon::AvatarCarried { .. }
                    | StageToDaemon::AvatarLetGo { .. }
                    | StageToDaemon::AvatarTouched { .. }
                    | StageToDaemon::SeatDragged { .. }
            )
        });
        assert!(!reacts, "{activity:?}");

        // The floor of the other monitor is lower, so it ends at the edge.
        for (way, edge) in [(-9000.0, 0.0), (9000.0, 2560.0)] {
            drags(&mut stage, vec2(way, 0.0));
            let all = extent(&stage);
            let end = if way < 0.0 { all.min.x } else { all.max.x };
            assert!((end - edge).abs() < 1.0, "{activity:?}: {all:?}");
            let up = stage.controller.pointer;
            stage.on_pointer(PointerEvent::Released(MouseButton::Left), up);
            run(&mut stage, 1.0);
            assert!(goes_on(&stage), "{activity:?}");
        }
        drags(&mut stage, vec2(-9000.0, 0.0));
        stage.on_pointer(PointerEvent::Released(MouseButton::Left), Vec2::ZERO);
        stage.on_message(DaemonToStage::StopActivity);
        run(&mut stage, 15.0);
        let x = stage.controller.anchor.x;
        assert!((0.0..=2560.0).contains(&x), "{activity:?} gets up at {x}");
        assert!(!stage.bedtime.is_playing() && stage.pastime.doing().is_none());
    }
}

#[test]
fn a_clear_pull_upwards_takes_it_off_its_furniture() {
    use nudgeling_protocol::Activity;
    for activity in [
        Activity::Sleep,
        Activity::Television,
        Activity::Cards,
        Activity::Tea,
        Activity::Read,
    ] {
        let mut stage = stage();
        stage.on_message(DaemonToStage::StartActivity {
            activity,
            at: None,
            show: None,
        });
        run(&mut stage, 40.0);
        let start = stage.controller.anchor;
        told(&mut stage);
        drags(&mut stage, vec2(-200.0, -400.0));
        assert!(stage.controller.is_in_hand(), "{activity:?}");
        let up = stage.controller.pointer;
        for _ in 0..60 {
            stage.update(DT, Some(up));
        }
        let off = stage.controller.anchor - start;
        assert!(
            off.y < -300.0 && (off.x + 200.0).abs() < 60.0,
            "{activity:?}: {off}"
        );
        let lifted = told(&mut stage)
            .iter()
            .filter(|m| matches!(m, StageToDaemon::AvatarCarried { .. }))
            .count();
        assert_eq!(lifted, 1, "{activity:?}");
        stage.on_pointer(PointerEvent::Released(MouseButton::Left), up);
        // As the daemon does when it hears of it.
        stage.on_message(DaemonToStage::StopActivity);
        run(&mut stage, 5.0);
        assert!(!stage.controller.is_in_hand(), "{activity:?}");
        assert!(
            (stage.controller.anchor.y - start.y).abs() < 2.0,
            "{activity:?} lands"
        );
        assert!(!stage.bedtime.is_playing() && stage.pastime.doing().is_none());
    }
}

/// What the daemon heard last about it: busy, face to face.
fn is_close(stage: &mut Stage) -> Option<(bool, bool)> {
    let last = |m| match m {
        StageToDaemon::AvatarState { busy, close, .. } => Some((busy, close)),
        _ => None,
    };
    stage.take_outgoing().into_iter().rev().find_map(last)
}

#[test]
fn stands_face_to_face_until_it_is_sent_back() {
    let mut stage = stage();
    run(&mut stage, 0.5);
    let (start, window) = (stage.controller.anchor, stage.window());
    let scale = stage.controller.space.pixels_per_meter();
    stage.on_message(DaemonToStage::ComeClose { on: true });
    run(&mut stage, 2.0);
    assert_eq!(is_close(&mut stage), Some((true, true)));
    assert!(stage.controller.space.pixels_per_meter() > 3.0 * scale);
    let head = stage.closeup.head().expect("a head");
    assert!(Rect::from(PRIMARY.rect).encloses(&head));
    // Its feet are far below, the taskbar stays free.
    assert!(stage.controller.anchor.y > 2000.0);
    assert_eq!(stage.window().bottom(), PRIMARY.floor as i32);

    // It can be petted, tapped and pushed aside.
    let at = head.center();
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
    let tapped = |m: &StageToDaemon| matches!(m, StageToDaemon::AvatarTouched { .. });
    assert!(stage.take_outgoing().iter().any(tapped));
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    for i in 1..=20 {
        stage.update(DT, Some(at + vec2(-10.0, -4.0) * i as f32));
    }
    let to = at + vec2(-200.0, -80.0);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), to);
    run(&mut stage, 0.5);
    let moved = stage.closeup.head().expect("a head").center() - at;
    assert!(near(moved, vec2(-200.0, 0.0)), "{moved}");
    let carried = |m: &StageToDaemon| matches!(m, StageToDaemon::AvatarCarried { .. });
    assert!(!stage.take_outgoing().iter().any(carried));

    // Nothing that needs its legs.
    stage.on_message(DaemonToStage::PlayGesture {
        gesture: nudgeling_protocol::Gesture::Backflip,
    });
    assert!(stage.controller.is_free());
    // It eats there, and plays without going away afterwards.
    stage.on_message(DaemonToStage::TakeFood { food: Food::Apple });
    run(&mut stage, 0.5);
    assert!(stage.controller.is_eating());
    run(&mut stage, 12.0);
    let ate = |m: &StageToDaemon| matches!(m, StageToDaemon::AvatarFed { .. });
    assert!(stage.take_outgoing().iter().any(ate));
    stage.on_message(DaemonToStage::PlayHands);
    run(&mut stage, 1.0);
    let hands = stage.hands.targets(&stage.controller);
    let size = stage.controller.space.window().size();
    assert_eq!(hands.len(), 3);
    for hand in &hands {
        let all = Rect {
            min: Vec2::ZERO,
            max: size,
        };
        assert!(all.encloses(hand), "{hand:?} in {size}");
    }
    stage.on_message(round([2, 0], true));
    run(&mut stage, 15.0);
    assert!(!stage.hands.is_playing() && stage.closeup.is_face_to_face());

    stage.on_message(DaemonToStage::ComeClose { on: false });
    run(&mut stage, 1.5);
    assert_eq!(is_close(&mut stage), Some((false, false)));
    assert_eq!(stage.controller.space.pixels_per_meter(), scale);
    assert!(near(stage.controller.anchor, start));
    assert_eq!(stage.window(), window);
}

#[test]
fn a_clear_pull_upwards_picks_it_up_from_close() {
    let mut stage = stage();
    run(&mut stage, 0.5);
    let scale = stage.controller.space.pixels_per_meter();
    stage.on_message(DaemonToStage::ComeClose { on: true });
    run(&mut stage, 2.0);
    let at = stage.closeup.head().expect("a head").center();
    told(&mut stage);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    let to = at + vec2(60.0, -300.0);
    for i in 1..=30 {
        stage.update(DT, Some(at.lerp(to, i as f32 / 30.0)));
    }
    for _ in 0..60 {
        stage.update(DT, Some(to));
    }
    assert!(stage.controller.is_in_hand() && !stage.closeup.is_playing());
    assert_eq!(stage.controller.space.pixels_per_meter(), scale);
    // Held by the head, as it was grabbed.
    let bounds = Rect::from(stage.controller.screen_bounds());
    let height = stage.controller.height_px();
    assert!(
        (to.y - bounds.min.y).abs() < height * 0.3,
        "{to} in {bounds:?}"
    );
    assert!((to.x - bounds.center().x).abs() < height * 0.3);
    let carried = |m: &StageToDaemon| matches!(m, StageToDaemon::AvatarCarried { .. });
    assert_eq!(told(&mut stage).iter().filter(|m| carried(m)).count(), 1);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), to);
    run(&mut stage, 4.0);
    assert!(!stage.controller.is_in_hand());
    assert_eq!(stage.controller.anchor.y, PRIMARY.floor);
}

#[test]
fn holds_things_only_while_it_is_close() {
    use nudgeling_protocol::CloseThing;
    let hold = |thing| DaemonToStage::HoldClose { thing };
    let mut stage = stage();
    stage.on_message(hold(Some(CloseThing::Tea)));
    run(&mut stage, 1.0);
    assert!(stage.pastime.props().is_empty(), "it stands at its place");
    stage.on_message(DaemonToStage::ComeClose { on: true });
    run(&mut stage, 3.0);
    for thing in [CloseThing::Tea, CloseThing::Book, CloseThing::Mirror] {
        stage.on_message(hold(Some(thing)));
        run(&mut stage, 2.0);
        assert!(!stage.pastime.props().is_empty(), "{thing:?}");
        assert!(stage.closeup.is_face_to_face());
        assert!(!stage.is_at_ease(), "{thing:?}: no gesture instead of it");
    }
    // It asks how it looks and puts the mirror away.
    run(&mut stage, 9.0);
    assert!(stage.pastime.props().is_empty() && stage.is_at_ease());
    stage.on_message(hold(Some(CloseThing::Book)));
    run(&mut stage, 1.0);
    stage.on_message(DaemonToStage::ComeClose { on: false });
    run(&mut stage, 3.0);
    assert!(stage.pastime.props().is_empty() && !stage.pastime.holds_close());
}

#[test]
fn comes_close_from_wherever_it_is_and_is_back_at_once_if_needed() {
    use nudgeling_protocol::Activity;
    for activity in [Activity::Sleep, Activity::Television, Activity::Read] {
        let mut stage = stage();
        let start = |activity| DaemonToStage::StartActivity {
            activity,
            at: None,
            show: None,
        };
        let scale = stage.controller.space.pixels_per_meter();
        stage.on_message(start(activity));
        run(&mut stage, 30.0);
        stage.on_message(DaemonToStage::StopActivity);
        stage.on_message(DaemonToStage::ComeClose { on: true });
        run(&mut stage, 20.0);
        assert!(stage.closeup.is_face_to_face(), "{activity:?}");
        assert!(!stage.bedtime.is_playing() && stage.pastime.doing().is_none());
        // The daemon does not do that, but if so it is no giant on a sofa.
        stage.on_message(start(activity));
        assert!(!stage.closeup.is_playing());
        assert_eq!(stage.controller.space.pixels_per_meter(), scale);
        assert_eq!(stage.controller.anchor.y, PRIMARY.floor);
    }
    let mut stage = stage();
    stage.on_message(DaemonToStage::ComeClose { on: true });
    run(&mut stage, 2.0);
    stage.on_disconnected();
    assert!(!stage.closeup.is_playing(), "nobody would send it back");
}

#[test]
fn a_shared_seat_waits_for_the_daemon() {
    use nudgeling_protocol::{Activity, ScreenPoint};
    for activity in [Activity::Television, Activity::Cards, Activity::Tea] {
        let mut stage = stage();
        let start = stage.controller.anchor;
        let up = if activity == Activity::Tea { 140 } else { 0 };
        let middle = ScreenPoint::new(start.x as i32 - 70, start.y as i32 - up);
        stage.on_message(DaemonToStage::StartActivity {
            activity,
            at: Some(middle),
            show: None,
        });
        run(&mut stage, 8.0);
        told(&mut stage);
        let start = stage.controller.anchor;
        drags(&mut stage, vec2(-200.0, 0.0));
        assert_eq!(stage.controller.anchor, start, "{activity:?}");
        let asked: Vec<_> = (told(&mut stage).into_iter())
            .filter_map(|m| match m {
                StageToDaemon::SeatDragged { by } => Some(by),
                _ => None,
            })
            .collect();
        assert_eq!(asked.len(), 1, "one after the other");
        // It may also be the other one that is dragged.
        stage.on_message(DaemonToStage::MoveSeat { by: asked[0] });
        run(&mut stage, DT);
        let off = stage.controller.anchor.x - start.x;
        assert!((off - asked[0] as f32).abs() < 1.0, "{activity:?}: {off}");
        let rest = told(&mut stage).into_iter().find_map(|m| match m {
            StageToDaemon::SeatDragged { by } => Some(by),
            _ => None,
        });
        assert_eq!(asked[0] + rest.expect("the rest"), -200);
        run(&mut stage, 2.0);
        assert_eq!(stage.pastime.doing(), Some(activity));
    }
}

#[test]
fn stays_behind_the_windows_unless_it_is_needed() {
    let mut stage = stage();
    let shortcuts = |choosing| DaemonToStage::Shortcuts {
        talk: None,
        layer: None,
        hide: None,
        choosing,
        needs_modifier: false,
        is_behind: true,
    };
    assert!(!stage.is_behind());
    stage.on_message(shortcuts(Some(KeyUse::Talk)));
    assert!(stage.is_behind());
    let at = stage.controller.anchor - vec2(0.0, 100.0);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Right), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Right), at);
    assert!(!stage.is_behind(), "the ring can be read");
    stage.on_ui(UiEvent::MenuWanted(Page::System));
    assert!(!stage.is_behind(), "the menu can be read");
    told(&mut stage);
    stage.on_ui(UiEvent::MenuClosed);
    assert!(stage.is_behind());
    assert_eq!(told(&mut stage), [StageToDaemon::KeepKeys]);

    // Its hands are before the window it pulls itself up at.
    let x = stage.controller.anchor.x as i32;
    let y = stage.controller.anchor.y as i32 - 400;
    stage.on_message(DaemonToStage::PeekOverWindow {
        window: WindowId(7),
        rect: ScreenRect::new(x - 300, y, 600, 700),
        spot: ScreenPoint::new(x, y),
    });
    assert!(stage.is_behind(), "still walks around it");
    for _ in 0..1800 {
        stage.update(DT, None);
        assert_eq!(stage.is_behind(), !stage.controller.holds_on_behind());
        if stage.controller.seated_on().is_some() {
            return;
        }
    }
    panic!("it does not get up there");
}

#[test]
fn charades_shows_its_answers_until_it_is_over() {
    let mut stage = stage();
    let answers = DaemonToStage::Charades {
        choices: vec!["Waving".into()],
        wrong: Vec::new(),
        round: 1,
        rounds: 5,
        score: 0,
    };
    stage.on_message(answers.clone());
    assert!(stage.ui.charades.is_some());
    stage.on_message(DaemonToStage::CharadesOver);
    assert!(stage.ui.charades.is_none());
    stage.on_message(answers);
    stage.on_disconnected();
    assert!(stage.ui.charades.is_none(), "nobody would end it");
}

#[test]
fn stays_seated_from_one_thing_to_the_next() {
    use nudgeling_protocol::Activity;
    for (one, other) in [
        (Activity::Read, Activity::Tea),
        (Activity::Tea, Activity::Work),
        (Activity::Television, Activity::Cards),
        (Activity::Cards, Activity::Television),
    ] {
        let mut stage = stage_with(Options::default());
        let begins = |stage: &mut Stage, activity| {
            stage.on_message(DaemonToStage::StartActivity {
                activity,
                at: None,
                show: None,
            });
        };
        begins(&mut stage, one);
        run(&mut stage, 8.0);
        let mut eyes = stage.controller.rig().eye_position();
        let from = eyes;
        let height = stage.controller.rig().height();
        begins(&mut stage, other);
        for _ in 0..90 {
            run(&mut stage, 1.0 / 30.0);
            let now = stage.controller.rig().eye_position();
            assert!(
                now.distance(eyes) < 0.05 * height,
                "{one:?} {other:?}: {now} {eyes}"
            );
            eyes = now;
        }
        // Whoever stands up is far above that.
        assert!(eyes.y < from.y + 0.1 * height, "{one:?} {other:?}");
        assert_eq!(stage.pastime.doing(), Some(other));
    }
}

#[test]
fn plays_cards_on_the_sofa_until_the_daemon_is_gone() {
    use nudgeling_protocol::{CardGame, CardHand, CardPlayer, CardSeat, CardTable};
    let mut stage = stage_with(Options::default());
    stage.on_message(DaemonToStage::StartActivity {
        activity: nudgeling_protocol::Activity::Cards,
        at: None,
        show: None,
    });
    run(&mut stage, 8.0);
    let empty = stage.pastime.props().len();
    let seat = |who| CardSeat {
        who,
        name: None,
        cards: 5,
        open: Vec::new(),
        total: None,
        cookies: None,
        outcome: None,
    };
    stage.on_message(DaemonToStage::CardTable {
        table: Some(Box::new(CardTable {
            game: CardGame::MauMau,
            seats: vec![seat(CardPlayer::Host), seat(CardPlayer::User)],
            turn: Some(CardPlayer::User),
            top: None,
            wish: None,
            stock: 20,
            step: 1,
            last: None,
            round: 1,
            rounds: 1,
            is_over: false,
            winner: None,
            hand: Some(CardHand::default()),
        })),
    });
    run(&mut stage, 1.0);
    assert!(stage.pastime.props().len() > empty, "cards on the table");
    assert!(stage.ui.cards.is_some() && stage.ui.cards_beside.is_some());
    assert!(stage.pastime.stock().is_none(), "nothing to draw");

    // A click on the stock takes a card, the pointer finds it.
    let Some(mut table) = stage.ui.cards.as_deref().cloned() else {
        panic!("a table");
    };
    table.step = 2;
    table.hand = Some(CardHand {
        may_draw: 1,
        ..CardHand::default()
    });
    stage.on_message(DaemonToStage::CardTable {
        table: Some(Box::new(table)),
    });
    run(&mut stage, 1.0);
    let stock = stage.pastime.stock().expect("a stock to click on");
    let body = stage.height_px();
    let size = stock.size();
    assert!(size.x > 0.03 * body && size.y < 0.2 * body, "{stock:?}");
    let drawn = |stage: &mut Stage| {
        let is = |m: &StageToDaemon| {
            let pick = nudgeling_protocol::CardPick::Draw;
            *m == StageToDaemon::CardMove { step: 2, pick }
        };
        stage.take_outgoing().iter().any(is)
    };
    let _ = stage.take_outgoing();
    for (at, takes) in [(stock.center(), true), (stock.max + size, false)] {
        stage.on_pointer(PointerEvent::Moved, at);
        run(&mut stage, 0.3);
        assert!(!takes || stage.takes_clicks());
        stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
        stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
        assert_eq!(drawn(&mut stage), takes);
    }
    // The visit and the talk go on meanwhile.
    let busy = |m: &StageToDaemon| matches!(m, StageToDaemon::AvatarState { busy: true, .. });
    let _ = stage.take_outgoing();
    run(&mut stage, 2.0);
    assert!(!stage.take_outgoing().iter().any(busy));
    // The user puts the cards elsewhere; face to face they stay there too.
    let window = stage.controller.space.window();
    let panel = Rect::at(vec2(40.0, 60.0), vec2(364.0, 400.0));
    stage.set_cards_rect(Some(panel));
    stage.controller.pointer = window.min + vec2(100.0, 70.0);
    stage.on_ui(UiEvent::CardsGrabbed);
    stage.update(DT, Some(vec2(600.0, 300.0)));
    let now = |stage: &Stage| {
        let at = stage.ui().cards_at.expect("moved");
        at + stage.controller.space.window().min
    };
    let at = vec2(540.0, 290.0);
    assert!((now(&stage) - at).length() < 0.01);
    let local = at - stage.controller.space.window().min;
    stage.set_cards_rect(Some(Rect::at(local, panel.size())));
    stage.on_ui(UiEvent::CardsDropped);
    stage.on_message(DaemonToStage::ComeClose { on: true });
    run(&mut stage, 12.0);
    assert!(stage.ui().is_close && stage.controller.space.is_pinned());
    assert!((now(&stage) - at).length() < 0.01, "stays where it was put");
    assert!(stage.ui().menu_at.is_none(), "the menu has its own place");
    stage.on_disconnected();
    assert!(stage.ui.cards.is_none(), "nobody would end it");
    run(&mut stage, 3.0);
    assert!(stage.ui().cards_at.is_none(), "the next game beside it");
    assert!(stage.pastime.props().is_empty());
}

#[test]
fn asks_about_something_dropped_until_it_is_settled() {
    let mut stage = stage();
    let offer = DaemonToStage::DropOffered {
        name: "liste.txt".into(),
        can_look: true,
        can_read: true,
    };
    stage.on_message(offer.clone());
    assert!(stage.ui.dropped.is_some());
    stage.on_message(DaemonToStage::DropSettled);
    assert!(stage.ui.dropped.is_none());
    stage.on_message(offer);
    stage.on_disconnected();
    assert!(stage.ui.dropped.is_none(), "nobody would settle it");
}

#[test]
fn the_daemon_opens_the_notepad() {
    let mut stage = stage();
    stage.on_message(DaemonToStage::Notepad {
        sheets: Vec::new(),
        open: None,
        is_writing: true,
        can_undo: false,
        is_reading: false,
    });
    assert!(stage.ui.notepad.as_ref().is_some_and(|pad| pad.is_writing));
    stage.on_message(DaemonToStage::ShowNotepad);
    assert_eq!(
        stage.take_ui_commands(),
        [UiCommand::OpenMenu(Page::Notepad)]
    );
}

#[test]
fn right_and_middle_clicks_open_the_ring_and_close_it() {
    let mut stage = stage();
    let at = stage.controller.anchor - vec2(0.0, 100.0);
    let beside = at + vec2(900.0, 0.0);
    let click = |stage: &mut Stage, button, at| {
        stage.on_pointer(PointerEvent::Pressed(button), at);
        stage.on_pointer(PointerEvent::Released(button), at);
        stage.take_ui_commands()
    };
    for (first, second) in [
        (MouseButton::Right, MouseButton::Right),
        (MouseButton::Middle, MouseButton::Right),
        (MouseButton::Right, MouseButton::Left),
    ] {
        assert_eq!(click(&mut stage, first, at), [UiCommand::OpenRing]);
        assert!(stage.is_ring_open());
        assert_eq!(click(&mut stage, second, at), [UiCommand::CloseRing]);
    }
    assert!(click(&mut stage, MouseButton::Right, beside).is_empty());

    // Smooth while it is open; saves energy when it only stands there.
    click(&mut stage, MouseButton::Right, at);
    run(&mut stage, 2.0);
    assert!(stage.frame_time() < 0.01);
    stage.on_ui(UiEvent::RingClosed);
    run(&mut stage, 1.0);
    assert!(stage.frame_time() > 0.03);

    // A click elsewhere on the desktop.
    click(&mut stage, MouseButton::Middle, at);
    stage.pressed_anywhere(at);
    assert!(stage.is_ring_open(), "on the figure");
    stage.pressed_anywhere(beside);
    assert_eq!(stage.take_ui_commands(), [UiCommand::CloseRing]);

    // Left alone for a while, but longer if something was written.
    for (writes, stays) in [
        (false, crate::ring::PATIENCE_S),
        (true, crate::ring::WRITING_S),
    ] {
        click(&mut stage, MouseButton::Right, at);
        stage.update(DT, Some(beside));
        if writes {
            stage.on_ui(UiEvent::RingUsed);
        }
        for _ in 0..(stays / DT) as usize - 30 {
            stage.update(DT, Some(beside));
        }
        assert!(stage.is_ring_open());
        for _ in 0..60 {
            stage.update(DT, Some(beside));
        }
        assert!(!stage.is_ring_open());
        assert!(stage.take_ui_commands().contains(&UiCommand::CloseRing));
    }
}

#[test]
fn the_pointer_does_not_touch_it_through_the_open_ring() {
    let mut stage = stage();
    stage.on_connected();
    let at = stage.controller.anchor - vec2(0.0, stage.controller.height_px() * 0.7);
    // To and fro over it; how often it felt that.
    let strokes = |stage: &mut Stage| {
        let _ = stage.take_outgoing();
        for n in 0..60 {
            let x = [-25.0, 0.0, 25.0, 0.0][n % 4];
            stage.on_pointer(PointerEvent::Moved, at + vec2(x, 0.0));
            stage.update(0.04, Some(at + vec2(x, 0.0)));
        }
        let told = stage.take_outgoing();
        let felt = |m: &&StageToDaemon| {
            matches!(
                m,
                StageToDaemon::AvatarTouched { .. } | StageToDaemon::PointerWaved
            )
        };
        told.iter().filter(felt).count()
    };
    assert!(strokes(&mut stage) > 0);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Middle), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Middle), at);
    assert!(stage.is_ring_open());
    assert_eq!(strokes(&mut stage), 0);

    // A click into the middle closes the ring and is no tap.
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
    assert!(!stage.is_ring_open());
    let told = stage.take_outgoing();
    assert!(!told.iter().any(|m| matches!(
        m,
        StageToDaemon::AvatarTouched { .. } | StageToDaemon::AvatarClicked { .. }
    )));
    assert!(strokes(&mut stage) > 0, "afterwards as always");
}

#[test]
fn ring_and_menu_take_turns() {
    let mut stage = stage();
    let at = stage.controller.anchor - vec2(0.0, 100.0);
    let click = |stage: &mut Stage| {
        stage.on_pointer(PointerEvent::Pressed(MouseButton::Right), at);
        stage.on_pointer(PointerEvent::Released(MouseButton::Right), at);
        stage.take_ui_commands()
    };
    click(&mut stage);
    stage.on_ui(UiEvent::MenuWanted(Page::Album));
    assert_eq!(
        stage.take_ui_commands(),
        [UiCommand::CloseRing, UiCommand::OpenMenu(Page::Album)]
    );
    assert!(!stage.is_ring_open());
    assert_eq!(click(&mut stage), [UiCommand::CloseMenu]);
    // Back from a page.
    stage.on_ui(UiEvent::MenuWanted(Page::Tasks));
    let _ = stage.take_ui_commands();
    stage.on_ui(UiEvent::MenuClosed);
    stage.on_ui(UiEvent::RingWanted);
    assert_eq!(stage.take_ui_commands(), [UiCommand::OpenRing]);
}

#[test]
fn eats_what_the_user_gives() {
    let mut stage = stage();
    stage.on_message(DaemonToStage::TakeFood { food: Food::Apple });
    run(&mut stage, 0.5);
    let food = stage.ui().food.expect("holds it");
    assert!(food.left == 1.0 && stage.ui().figure.contains(food.center));
    run(&mut stage, 1.0);
    let bitten = stage.ui().food.expect("still there");
    assert!(bitten.rect().size().x < food.rect().size().x);
    // Tea instead: only that counts. The cup stays whole, what is in it goes.
    stage.on_message(DaemonToStage::TakeFood { food: Food::Tea });
    run(&mut stage, 0.2);
    let full = stage.ui().food.expect("a cup");
    run(&mut stage, 1.2);
    let holds = stage.meal.props(&stage.controller);
    assert!(holds.len() > 5, "a cup to look at");
    run(&mut stage, 1.2);
    let half = stage.ui().food.expect("still drinks");
    assert!(half.food == Food::Tea && half.left < 0.6 && full.left == 1.0);
    assert_eq!(half.rect().size(), full.rect().size());
    run(&mut stage, 3.0);
    assert!(stage.ui().food.is_none());
    assert_eq!(
        told(&mut stage),
        [StageToDaemon::AvatarFed { food: Food::Tea }]
    );
}

#[test]
fn throws_the_core_away_and_puts_the_cake_back_on_its_plate() {
    let height = |stage: &Stage| {
        let props = stage.meal.props(&stage.controller);
        let snack = |p: &&Prop| matches!(p.shape, PropShape::Mesh(_));
        let snack = props.iter().find(snack);
        snack.map(|p| p.transform.translation.y / stage.rig().height())
    };
    let mut stage = stage();
    stage.on_message(DaemonToStage::TakeFood { food: Food::Apple });
    run(&mut stage, 9.5);
    assert!(stage.ui().food.is_none(), "the core is no food");
    let core = height(&stage).expect("still in its hand");
    run(&mut stage, 0.95);
    assert!(height(&stage).expect("flies") > core + 0.05);
    run(&mut stage, 0.7);
    assert!(height(&stage).expect("falls") < core);
    run(&mut stage, 0.3);
    assert!(height(&stage).is_none(), "gone");
    run(&mut stage, 1.0);
    let food = Food::Apple;
    assert_eq!(told(&mut stage), [StageToDaemon::AvatarFed { food }]);

    stage.on_message(DaemonToStage::TakeFood { food: Food::Cake });
    run(&mut stage, 1.0);
    let plate = height(&stage).expect("on the plate");
    let with_plate = stage.meal.props(&stage.controller).len();
    run(&mut stage, 11.0);
    assert!(height(&stage).is_none(), "eaten up");
    let empty = stage.meal.props(&stage.controller).len();
    assert!(empty > 3 && empty < with_plate, "the plate is still there");
    run(&mut stage, 3.0);
    stage.on_message(DaemonToStage::TakeFood { food: Food::Cake });
    run(&mut stage, 3.2);
    let back = height(&stage).expect("back on it");
    assert!((back - plate).abs() < 0.03, "{back} {plate}");
}

#[test]
fn asks_the_daemon_whether_it_wants_to_eat() {
    let food = Food::Cake;
    let mut stage = stage();
    stage.on_connected();
    let _ = told(&mut stage);
    let hold = |stage: &mut Stage, at: Vec2, seconds: f32| {
        let at = stage.anchor() + at * stage.height_px();
        for _ in 0..(seconds / DT) as usize {
            stage.update(DT, Some(at));
        }
    };
    hold(&mut stage, vec2(1.0, -0.6), 0.1);
    stage.on_ui(UiEvent::RingWanted);
    stage.on_ui(UiEvent::FoodChosen(food));
    assert!(!stage.is_ring_open());
    hold(&mut stage, vec2(1.0, -0.6), 1.0);
    assert!(stage.ui().food.is_none() && stage.treat.is_held());
    assert!(stage.takes_clicks() && stage.ui().hand.is_some_and(|h| h.is_closed));
    assert_eq!(told(&mut stage), [StageToDaemon::FoodHeld { food }]);
    // Held to it, it says whether it wants it. That is no petting.
    hold(&mut stage, vec2(0.0, -0.6), 1.0);
    assert!(stage.ui().food.is_none(), "not without a yes");
    assert_eq!(told(&mut stage), [StageToDaemon::FoodOffered { food }]);
    stage.on_message(DaemonToStage::TakeFood { food });
    hold(&mut stage, vec2(0.0, -0.6), 1.2);
    assert!(stage.ui().food.is_some() && !stage.treat.is_held());
    assert!(stage.controller.is_eating(), "it takes it");
    // The next one waits until it has eaten up, and it comes for that.
    let food = Food::Apple;
    stage.on_ui(UiEvent::FoodChosen(food));
    stage.on_message(DaemonToStage::WantsFood { food });
    hold(&mut stage, vec2(0.6, -0.7), 3.0);
    assert!(stage.treat.is_held() && stage.controller.is_eating());
    let before = stage.anchor();
    for _ in 0..1800 {
        stage.update(DT, Some(before + vec2(0.9, -0.7) * stage.height_px()));
    }
    assert!(stage.anchor().x > before.x + 50.0 && !stage.treat.is_held());
    assert!(told(&mut stage).contains(&StageToDaemon::AvatarFed { food: Food::Cake }));
}

#[test]
fn a_click_beside_it_puts_the_food_away() {
    let mut stage = stage();
    let at = stage.anchor() + vec2(400.0, -300.0);
    stage.update(DT, Some(at));
    stage.on_ui(UiEvent::FoodChosen(Food::Tea));
    stage.update(DT, Some(at));
    let _ = told(&mut stage);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
    for _ in 0..30 {
        stage.update(DT, Some(at));
    }
    assert!(!stage.treat.is_playing() && stage.ui().hand.is_none());
    assert_eq!(told(&mut stage), [], "and nothing else");
}

#[test]
fn grows_and_moves_with_the_monitors() {
    let mut stage = stage();
    let before = stage.window().width;
    stage.on_message(settings(200, Some(true)));
    run(&mut stage, 0.1);
    assert!(stage.window().width > before && (stage.controller.height_px() - 608.0).abs() < 0.1);
    assert!(stage.ui().settings.is_some() && stage.blossom == "pink");
    let _ = stage.take_outgoing();

    stage.on_message(DaemonToStage::MoveAvatar {
        action_id: 0,
        target: ScreenPoint { x: -900, y: 0 },
        locomotion: Locomotion::Teleport,
        speed_px_per_s: 0.0,
    });
    stage.set_monitors(vec![LEFT, PRIMARY]);
    assert!(stage.take_outgoing().is_empty(), "nothing changed");
    stage.set_monitors(Vec::new());
    stage.set_monitors(vec![PRIMARY]);
    assert!(
        matches!(&stage.take_outgoing()[..], [StageToDaemon::Hello { screens, .. }] if screens.len() == 1)
    );
    run(&mut stage, 3.0);
    assert!(
        stage.controller.anchor.x > 0.0 && stage.controller.anchor.y == 1540.0,
        "back where it can be seen"
    );
}

#[test]
fn repeats_the_hosts_position_after_another_client_joins() {
    let mut stage = stage();
    for _ in 0..2 {
        stage.on_message(settings(100, None));
        run(&mut stage, 1.0);
        let states = stage
            .take_outgoing()
            .into_iter()
            .filter(|m| matches!(m, StageToDaemon::AvatarState { .. }))
            .count();
        assert_eq!(states, 1);
    }
}

#[test]
fn tells_its_state_only_when_it_changes() {
    let mut stage = stage();
    run(&mut stage, 1.0);
    let states = |stage: &mut Stage| {
        let all = stage.take_outgoing();
        all.iter()
            .filter(|m| matches!(m, StageToDaemon::AvatarState { .. }))
            .count()
    };
    assert_eq!(states(&mut stage), 1);
    stage.on_message(DaemonToStage::ClickSwitchReady);
    run(&mut stage, 0.1);
    let clicks = stage.take_outgoing();
    assert!(
        matches!(clicks[..], [StageToDaemon::TakesClicks { .. }]),
        "now the daemon wants to know"
    );
    stage.on_message(DaemonToStage::MoveAvatar {
        action_id: 0,
        target: ScreenPoint { x: 1500, y: 1540 },
        locomotion: Locomotion::Walk,
        speed_px_per_s: 200.0,
    });
    run(&mut stage, 1.0);
    assert!(
        (8..=10).contains(&states(&mut stage)),
        "ten times a second at most"
    );
}

fn answer_quit(stage: &mut Stage, accepted: bool) {
    stage.on_ui(UiEvent::Tell(StageToDaemon::ConfirmationAnswered {
        id: QUIT_QUESTION,
        accepted,
        for_session: false,
    }));
}

#[test]
fn begs_to_stay_before_it_quits() {
    let mut stage = stage();
    let asks = |stage: &mut Stage| {
        stage.take_ui_commands().iter().any(|c| {
            matches!(c, UiCommand::Ask { id: QUIT_QUESTION, text, .. } if text.contains("wirklich"))
        })
    };
    for answers in [true, false] {
        stage.on_ui(UiEvent::QuitWanted);
        assert!(!asks(&mut stage), "goes to its corner first");
        run(&mut stage, 2.0);
        assert!(asks(&mut stage));
        let head = stage.ui().figure;
        assert!(head.size().y > 500.0, "its sad face is large: {head:?}");
        assert!(!asks(&mut stage), "only once");
        run(&mut stage, 10.0);
        // A click does not send it away now.
        let at = stage.controller.space.to_screen(head.center());
        stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
        stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
        run(&mut stage, 1.0);
        assert!(stage.ui().figure.size().y > 500.0);
        assert!(stage.controller.is_begging(), "sad all the while");
        if answers {
            answer_quit(&mut stage, false);
        } else {
            run(&mut stage, 20.0);
        }
        assert!(!stage.controller.is_begging());
        run(&mut stage, 5.0);
        assert!(stage.controller.is_free() && stage.ui().figure.size().y < 400.0);
        assert!(stage.take_requests().is_empty(), "it stays");
        assert!(told(&mut stage).is_empty(), "the daemon hears nothing");
    }
    stage.on_ui(UiEvent::QuitWanted);
    answer_quit(&mut stage, true);
    assert_eq!(told(&mut stage), [StageToDaemon::QuitRequested]);
}

#[test]
fn asks_where_it_is_if_it_cannot_go_to_a_corner() {
    let mut stage = stage();
    stage
        .controller
        .sit_on(nudgeling_protocol::WindowId(7), vec2(1500.0, 700.0), false);
    run(&mut stage, 8.0);
    let _ = stage.take_ui_commands();
    stage.on_ui(UiEvent::QuitWanted);
    run(&mut stage, 0.1);
    let asks = |c: &UiCommand| matches!(c, UiCommand::Ask { .. });
    assert!(stage.take_ui_commands().iter().any(asks));
    assert!(stage.controller.is_begging());
}

#[test]
fn looks_in_from_a_corner_for_the_daemon() {
    let mut stage = stage();
    stage.on_connected();
    run(&mut stage, 1.0);
    let _ = stage.take_outgoing();
    let (window, anchor) = (stage.window(), stage.controller.anchor);
    stage.on_message(DaemonToStage::PeekFromCorner);
    run(&mut stage, 5.0);
    assert!(stage.is_visible() && stage.ui().figure.size().y > 500.0);
    let states: Vec<_> = stage
        .take_outgoing()
        .into_iter()
        .filter_map(|m| match m {
            StageToDaemon::AvatarState { anchor, busy, .. } => Some((anchor, busy)),
            _ => None,
        })
        .collect();
    assert_eq!(states, [(to_point(anchor), true)], "busy, but not gone");
    // Something more important.
    stage.on_message(push(9));
    assert_eq!(stage.window(), window);
    run(&mut stage, 6.0);
    assert!(stage.controller.busy);
}

#[test]
fn asks_from_a_corner_for_the_daemon() {
    let ask = |id| DaemonToStage::AskConfirmation {
        id,
        text: "Neue Version?".into(),
        timeout_ms: 120_000,
        offers_session: false,
        from_corner: true,
    };
    let asks = |stage: &mut Stage, wanted| {
        let commands = stage.take_ui_commands();
        let mut asked = commands.iter();
        asked.any(|c| matches!(c, UiCommand::Ask { id, .. } if *id == wanted))
    };
    let mut stage = stage();
    for is_answered in [true, false] {
        let id = 5 + u64::from(is_answered);
        stage.on_message(ask(id));
        run(&mut stage, 0.2);
        assert!(!asks(&mut stage, id), "goes to its corner first");
        run(&mut stage, 2.0);
        assert!(asks(&mut stage, id));
        run(&mut stage, 60.0);
        assert!(!stage.controller.is_begging());
        assert!(stage.ui().figure.size().y > 500.0, "waits for the answer");
        if is_answered {
            stage.on_ui(UiEvent::Tell(StageToDaemon::ConfirmationAnswered {
                id,
                accepted: true,
                for_session: false,
            }));
        } else {
            stage.on_message(DaemonToStage::CloseConfirmation { id });
        }
        run(&mut stage, 5.0);
        assert!(stage.controller.is_free() && stage.ui().figure.size().y < 400.0);
    }
    // The other question is more important and keeps its corner.
    stage.on_message(ask(9));
    run(&mut stage, 3.0);
    stage.on_ui(UiEvent::QuitWanted);
    run(&mut stage, 3.0);
    stage.on_message(DaemonToStage::CloseConfirmation { id: 9 });
    run(&mut stage, 3.0);
    assert!(stage.controller.is_begging() && stage.ui().figure.size().y > 500.0);
}

#[test]
fn copes_without_the_daemon() {
    let mut stage = stage();
    stage.on_message(push(4));
    stage.on_message(DaemonToStage::AskConfirmation {
        id: 1,
        text: "Darf ich?".into(),
        timeout_ms: 9000,
        offers_session: true,
        from_corner: false,
    });
    run(&mut stage, 0.5);
    stage.on_disconnected();
    assert_eq!(
        stage.take_ui_commands().last(),
        Some(&UiCommand::CloseAnyQuestion)
    );
    run(&mut stage, 2.0);
    assert!(!stage.controller.busy && !stage.ui().online && stage.take_outgoing().is_empty());
    stage.on_ui(UiEvent::QuitWanted);
    answer_quit(&mut stage, true);
    assert_eq!(stage.take_requests(), [Request::Quit]);

    stage.on_connected();
    stage.on_ui(UiEvent::QuitWanted);
    answer_quit(&mut stage, true);
    stage.update(DT, None);
    assert_eq!(told(&mut stage), [StageToDaemon::QuitRequested]);
    assert!(stage.take_requests().is_empty(), "the daemon ends first");
    run(&mut stage, QUIT_PATIENCE);
    assert_eq!(stage.take_requests(), [Request::Quit], "but not forever");
}

#[test]
fn turns_into_the_chosen_figure() {
    let dir = std::env::temp_dir().join(format!("nudgeling-stage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join("mira.glb");
    std::fs::write(&path, "not a model").expect("file");
    let figures = Figures::new(dir.clone());
    let mut stage = stage_with(Options {
        figures,
        model: Some("fixed.vrm".into()),
        ..Options::default()
    });
    let chosen = || DaemonToStage::Avatar {
        file: "mira.glb".into(),
    };
    stage.on_message(chosen());
    assert!(
        stage.take_requests().is_empty(),
        "the command line named another one"
    );
    stage.on_ui(UiEvent::FigureChosen("mira.glb".into()));
    stage.on_message(settings(100, Some(true)));
    stage.on_message(chosen());
    assert_eq!(stage.take_requests(), [Request::LoadModel(path.clone())]);
    let rig = TestRig::tall(1.2);
    let seen = rig.seen();
    stage.model_loaded(&path, Some(Box::new(rig)));
    let before = stage.window().height;
    run(&mut stage, 0.1);
    assert_eq!(stage.ui().current_figure, "mira.glb");
    assert_eq!(seen.borrow().blossom, "pink", "keeps its blossom");
    assert!(
        stage.window().height < before,
        "the window fits the smaller figure"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn moves_a_real_figure() {
    let rig =
        nudgeling_figure::Avatar::new(nudgeling_figure::placeholder::model()).expect("figure");
    let mut stage = Stage::new(
        Options {
            ragdoll_falls: true,
            ..Options::default()
        },
        vec![PRIMARY],
        Box::new(rig),
    );
    stage.on_connected();
    let sane = |stage: &Stage| {
        let bounds = Rect::from(stage.controller.screen_bounds());
        let is_finite = stage.rig().pose().globals.iter().all(|m| m.is_finite());
        is_finite
            && bounds.contains(stage.controller.anchor - vec2(0.0, 5.0))
            && stage.camera().view_proj().is_finite()
    };
    stage.on_message(DaemonToStage::TakeFood { food: Food::Cake });
    run(&mut stage, 1.0);
    let food = stage.ui().food.expect("eats");
    let figure = stage.ui().figure;
    assert!(
        sane(&stage) && figure.grow(20.0).contains(food.center),
        "the snack is in its hand"
    );
    assert!(food.center.y < figure.center().y, "near its mouth");
    run(&mut stage, 3.0);
    stage.on_message(push(1));
    run(&mut stage, 6.0);
    assert!(sane(&stage));
    assert!(
        told(&mut stage)
            .iter()
            .any(|m| matches!(m, StageToDaemon::WindowContactReached { .. }))
    );
    let at = stage.controller.anchor - vec2(0.0, 200.0);
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    for i in 0..90 {
        stage.update(DT, Some(at - vec2(0.0, (i as f32 * 10.0).min(500.0))));
        assert!(stage.rig().pose().globals.iter().all(|m| m.is_finite()));
    }
    assert!(stage.controller.is_in_hand());
    stage.on_pointer(
        PointerEvent::Released(MouseButton::Left),
        at - vec2(0.0, 500.0),
    );
    run(&mut stage, 6.0);
    assert!(
        sane(&stage) && stage.controller.is_free(),
        "stands again after the fall"
    );
}

#[test]
fn messages_that_arrive_together_do_not_mix() {
    let mut stage = stage();
    stage.on_message(DaemonToStage::MoveAvatar {
        action_id: 0,
        target: ScreenPoint { x: 2300, y: 1540 },
        locomotion: Locomotion::Teleport,
        speed_px_per_s: 0.0,
    });
    stage.on_message(push(4));
    run(&mut stage, 0.5);
    assert!(
        told(&mut stage).is_empty() && stage.controller.anchor.x > 1500.0,
        "still on its way"
    );
    run(&mut stage, 6.0);
    assert_eq!(told(&mut stage).len(), 1);
}

#[test]
fn is_petted_by_a_fast_mouse() {
    // Several events between two frames, at 30 frames per second.
    for per_frame in [1, 4, 33] {
        let mut stage = stage();
        let head = stage.controller.anchor - vec2(0.0, 290.0);
        for frame in 0..60 {
            for i in 0..per_frame {
                let t = (frame as f32 + i as f32 / per_frame as f32) / 30.0;
                let x = (t * std::f32::consts::TAU * 3.0).sin() * 30.0;
                stage.on_pointer(PointerEvent::Moved, head + vec2(x, 0.0));
            }
            stage.update(2.0 * DT, None);
        }
        let strokes = told(&mut stage);
        assert!(
            (1..=3).contains(&strokes.len()),
            "{} strokes with {per_frame} events",
            strokes.len()
        );
        assert_eq!(
            stage.take_ui_commands().len(),
            strokes.len(),
            "hearts for each"
        );
    }
}

#[test]
fn pushes_the_pointer_off_a_private_place() {
    let mut stage = stage_with(Options::default());
    run(&mut stage, 0.2);
    let height = stage.controller.height_px();
    let lap = stage.controller.anchor + vec2(5.0, -height * 0.5);
    let mut n = 0_u8;
    let mut wiggle = |stage: &mut Stage| {
        for _ in 0..40 {
            n = (n + 1) % 4;
            let x = [-25.0, 0.0, 25.0, 0.0][usize::from(n)];
            stage.on_pointer(PointerEvent::Moved, lap + vec2(x, 0.0));
            stage.update(0.04, Some(lap + vec2(x, 0.0)));
        }
    };
    let _ = stage.take_outgoing();
    let _ = stage.take_ui_commands();
    wiggle(&mut stage);
    let stroke = StageToDaemon::AvatarTouched {
        touch: TouchKind::Stroke,
        zone: TouchZone::Private,
        is_left: false,
    };
    assert!(stage.take_outgoing().contains(&stroke));
    assert!(
        !stage
            .take_ui_commands()
            .iter()
            .any(|c| matches!(c, UiCommand::Effect { .. })),
        "no hearts for that"
    );
    let push = || DaemonToStage::PlayGesture {
        gesture: nudgeling_protocol::Gesture::PushAway,
    };
    // The pointer goes where the stage wants it, like the real one.
    let follow = |stage: &mut Stage| {
        let mut at = lap;
        for _ in 0..60 {
            stage.update(1.0 / 60.0, Some(at));
            for request in stage.take_requests() {
                if let Request::MovePointer(to) = request {
                    at = vec2(to.x as f32, to.y as f32);
                }
            }
        }
        at - lap
    };
    // Right of the middle, so it goes to the right.
    stage.update(DT, Some(lap));
    stage.on_message(push());
    let moved = follow(&mut stage);
    assert!((moved.x - height * 0.34).abs() < 3.0, "{moved}");
    // Not while the user holds a button.
    stage.hold_pointer(MouseButton::Left, true);
    stage.on_message(push());
    assert_eq!(follow(&mut stage), Vec2::ZERO);
}

#[test]
fn flings_the_pointer_to_the_edge_of_the_screen() {
    let mut stage = stage_with(Options::default());
    run(&mut stage, 0.2);
    let height = stage.controller.height_px();
    let go = |stage: &mut Stage, x: f32| {
        stage
            .controller
            .move_to(vec2(x, PRIMARY.floor), Locomotion::Teleport, 0.0);
        run(stage, 2.0);
        assert!((stage.controller.anchor.x - x).abs() < 1.0);
    };
    let fling = |stage: &mut Stage, side: f32, drift: f32| {
        let mut at = stage.controller.anchor + vec2(side * 5.0, -height * 0.5);
        stage.update(DT, Some(at));
        stage.on_message(DaemonToStage::PlayGesture {
            gesture: nudgeling_protocol::Gesture::FlingAway,
        });
        for i in 0..90 {
            // The user goes on moving the mouse, also while it flies.
            if i < 45 {
                at.x += drift;
            }
            stage.update(1.0 / 60.0, Some(at));
            for request in stage.take_requests() {
                if let Request::MovePointer(to) = request {
                    at = vec2(to.x as f32, to.y as f32);
                }
            }
        }
        at.x
    };
    let margin = height * 0.05;
    let screen = PRIMARY.rect;
    let (left, right) = (screen.x as f32, (screen.x + screen.width) as f32);
    go(&mut stage, 1200.0);
    let x = fling(&mut stage, -1.0, 0.0);
    assert!(x > left && x < left + margin, "to its side: {x}");
    let x = fling(&mut stage, 1.0, 0.0);
    assert!(x < right && x > right - margin, "{x}");
    // Never over to the other monitor, which is on the left.
    let x = fling(&mut stage, -1.0, -2.0);
    assert!(x > left && x < left + margin, "with a moving mouse: {x}");
    // Hardly any room on the right: all the way across, but not to the other monitor.
    go(&mut stage, right - height * 0.5);
    let x = fling(&mut stage, 1.0, 0.0);
    assert!(x > left && x < left + margin, "{x}");
}

fn about(a: f32, b: f32, off: f32) -> bool {
    (a - b).abs() <= off
}

fn round(wins: [u8; 2], is_last: bool) -> DaemonToStage {
    DaemonToStage::HandRound {
        user: Hand::Paper,
        buddy: Hand::Rock,
        count: ["a", "b", "c"].map(String::from).to_vec(),
        wins,
        is_last,
    }
}

#[test]
fn plays_rock_paper_scissors_large_and_shrinks_again() {
    let mut stage = stage();
    run(&mut stage, 1.0);
    let height = stage.controller.height_px();
    let anchor = stage.controller.anchor;
    stage.on_message(DaemonToStage::PlayHands);
    run(&mut stage, 1.5);
    let large = stage.controller.height_px();
    assert!(large > PRIMARY.rect.height as f32 * 0.5, "{large}");
    // Another size meanwhile counts afterwards.
    stage.on_message(settings(50, None));
    assert!(about(stage.controller.height_px(), large, 0.1));
    let _ = told(&mut stage);

    // The user clicks the third hand.
    let targets = stage.hands.targets(&stage.controller);
    assert_eq!(targets.len(), 3);
    let at = stage.controller.space.to_screen(targets[2].center());
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), at);
    let hand = Hand::Paper;
    let what = Together::ShowHand { hand };
    let chosen = StageToDaemon::DoTogether { what };
    assert!(told(&mut stage).contains(&chosen));
    let _ = stage.take_ui_commands();
    stage.on_message(round([1, 0], false));
    run(&mut stage, 1.2);
    assert!(told(&mut stage).is_empty(), "still counting");
    let words = stage.take_ui_commands();
    let bubbles = words
        .iter()
        .filter(|c| matches!(c, UiCommand::ShowBubble { .. }));
    assert_eq!(bubbles.count(), 3);
    run(&mut stage, 0.8);
    let shown = |what| StageToDaemon::Shown { what };
    assert_eq!(told(&mut stage), [shown(Shown::Hands)]);
    run(&mut stage, 3.0);
    assert_eq!(stage.hands.targets(&stage.controller).len(), 3, "again");

    stage.on_message(round([2, 0], true));
    run(&mut stage, 8.0);
    assert_eq!(
        told(&mut stage),
        [shown(Shown::Hands), shown(Shown::HandsOver)]
    );
    assert!(about(stage.controller.height_px(), height * 0.5, 1.0));
    assert!(about(stage.controller.anchor.x, anchor.x, 1.0));
    assert!(stage.hands.props().is_empty() && about(stage.opacity(), 1.0, 0.01));
}

#[test]
fn something_more_important_ends_the_large_figure() {
    for start in [
        DaemonToStage::PlayHands,
        DaemonToStage::TossCoin { heads: true },
    ] {
        let mut stage = stage();
        run(&mut stage, 1.0);
        let height = stage.controller.height_px();
        stage.on_message(start);
        run(&mut stage, 1.5);
        assert!(stage.controller.height_px() > height * 1.5);
        let _ = told(&mut stage);
        stage.on_message(push(3));
        assert!(about(stage.controller.height_px(), height, 0.1));
        let ends = |m: &StageToDaemon| matches!(m, StageToDaemon::Shown { .. });
        assert_eq!(told(&mut stage).iter().filter(|m| ends(m)).count(), 1);
    }
}

#[test]
fn throws_are_told_once_they_can_be_seen() {
    let mut stage = stage();
    run(&mut stage, 1.0);
    let height = stage.controller.height_px();
    let _ = told(&mut stage);
    stage.on_message(DaemonToStage::RollDice { numbers: vec![3] });
    run(&mut stage, 1.5);
    assert!(told(&mut stage).is_empty(), "it still rolls");
    assert!(stage.dice.area(&stage.controller).is_some());
    run(&mut stage, 1.0);
    let shown = |what| StageToDaemon::Shown { what };
    assert_eq!(told(&mut stage), [shown(Shown::Dice)]);
    run(&mut stage, 6.0);
    assert!(!stage.dice.is_playing());

    stage.on_message(DaemonToStage::TossCoin { heads: false });
    run(&mut stage, 3.0);
    assert!(told(&mut stage).is_empty(), "it covers the coin");
    run(&mut stage, 2.0);
    assert_eq!(told(&mut stage), [shown(Shown::Coin)]);
    run(&mut stage, 5.0);
    assert!(told(&mut stage).is_empty(), "only once");
    assert!(about(stage.controller.height_px(), height, 0.1));
}

#[test]
fn turns_to_a_friend_and_back() {
    let rig = TestRig::tall(1.6);
    let seen = rig.seen();
    let mut stage = Stage::new(Options::default(), vec![PRIMARY], Box::new(rig));
    stage.on_connected();
    run(&mut stage, 1.0);
    let anchor = to_point(stage.controller.anchor);
    for side in [-1, 1] {
        stage.on_message(DaemonToStage::GreetFriend {
            how: nudgeling_protocol::Greeting::Hug,
            meet: ScreenPoint::new(anchor.x + 40 * side, anchor.y - 200),
        });
        run(&mut stage, 1.0);
        assert_eq!(seen.borrow().gesture, "hug");
        assert!(seen.borrow().facing * side as f32 > 0.5);
        run(&mut stage, 4.0);
        assert_eq!(seen.borrow().gesture, "");
        assert!(about(seen.borrow().facing, 0.0, 0.01));
    }
}

#[test]
fn plays_on_a_board_with_a_friend() {
    use nudgeling_protocol::{FriendBoard, FriendSide, StageGame};
    for (guest, game) in [
        (false, StageGame::TicTacToe),
        (true, StageGame::TicTacToe),
        (false, StageGame::FourInARow),
        (true, StageGame::FourInARow),
    ] {
        let rig = TestRig::tall(1.6);
        let seen = rig.seen();
        let options = Options {
            guest,
            ..Options::default()
        };
        let mut stage = Stage::new(options, vec![PRIMARY], Box::new(rig));
        stage.on_connected();
        run(&mut stage, 0.5);
        if guest {
            // Nobody sees a visitor before it comes in.
            let target = to_point(stage.controller.anchor - vec2(400.0, 0.0));
            stage.on_message(DaemonToStage::MoveAvatar {
                action_id: 0,
                target,
                locomotion: nudgeling_protocol::Locomotion::Walk,
                speed_px_per_s: 900.0,
            });
            run(&mut stage, 4.0);
        }
        run(&mut stage, 1.0);
        let anchor = to_point(stage.controller.anchor);
        let shows = |stage: &mut Stage, moves: &[u8], is_new| {
            let board = FriendBoard {
                game,
                at: ScreenPoint::new(anchor.x - 170, anchor.y - 120),
                cell_px: 30,
                moves: moves.to_vec(),
                first: FriendSide::Host,
                is_new,
            };
            stage.on_message(DaemonToStage::FriendBoard { board: Some(board) });
        };
        shows(&mut stage, &[], false);
        run(&mut stage, 1.0);
        assert!(!stage.board.is_moving() && seen.borrow().hands.2 == 0.0);
        // The figure that lives here moves first, then the visitor.
        for (moves, by_guest) in [(&[2][..], false), (&[2, 1][..], true)] {
            shows(&mut stage, moves, true);
            run(&mut stage, 0.3);
            assert!(stage.board.is_moving());
            assert_eq!(seen.borrow().hands.2 > 0.5, by_guest == guest, "{game:?}");
            // Only one of the two draws the board.
            assert_eq!(!stage.props().is_empty(), by_guest == guest, "{game:?}");
            run(&mut stage, 1.0);
            assert!(!stage.board.is_moving());
            assert_eq!(seen.borrow().hands.2, 0.0);
        }
        stage.on_message(DaemonToStage::FriendBoard { board: None });
        run(&mut stage, 1.0);
        assert!(stage.board.area().is_none());
    }
}

#[test]
fn the_pointer_is_a_hand_only_on_the_figure() {
    let mut stage = stage();
    run(&mut stage, 0.5);
    let head = Rect::from(stage.controller.screen_bounds()).center() - vec2(0.0, 100.0);
    let hand_at = |stage: &mut Stage, at: Vec2| {
        for _ in 0..30 {
            stage.update(DT, Some(at));
        }
        stage.ui().hand
    };
    let hand = hand_at(&mut stage, head).expect("a hand");
    assert!(near(hand.at, stage.controller.space.to_local(head)) && !hand.is_pressed);
    assert_eq!(hand_at(&mut stage, head + vec2(400.0, 0.0)), None, "beside");
    let menu = Rect::from(stage.window()).moved(-stage.controller.space.window().min);
    stage.set_panels(vec![menu]);
    assert_eq!(hand_at(&mut stage, head), None, "the menu lies above it");
    stage.set_panels(Vec::new());
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), head);
    assert!(hand_at(&mut stage, head).is_some_and(|h| h.is_pressed && !h.is_closed));
    let carried = hand_at(&mut stage, head - vec2(60.0, 200.0));
    assert!(carried.is_some_and(|h| h.is_closed), "holds on");
}

#[test]
fn dresses_as_the_user_likes() {
    let rig = TestRig::tall(1.6);
    let seen = rig.seen();
    let mut stage = Stage::new(
        Options {
            model: Some("mira.glb".into()),
            ..Options::default()
        },
        vec![PRIMARY],
        Box::new(rig),
    );
    stage.on_connected();
    let wishes = |all: &[(&str, bool)]| {
        let all = all.iter().map(|(id, on)| ((*id).to_owned(), *on));
        all.collect::<std::collections::BTreeMap<_, _>>()
    };
    stage.on_message(DaemonToStage::Wardrobes {
        figures: [("mira.glb".to_owned(), wishes(&[("day", true)]))].into(),
    });
    assert_eq!(seen.borrow().wishes, wishes(&[("day", true)]));
    assert_eq!(stage.ui().wardrobe.len(), 4);
    let switch = |id: &str, on| UiEvent::GarmentSwitched { id: id.into(), on };
    stage.on_ui(switch("hat", false));
    stage.on_ui(switch("night", true));
    let now = wishes(&[("hat", false), ("night", true)]);
    assert_eq!(seen.borrow().wishes, now, "one look only");
    let told = told(&mut stage);
    let last = told
        .iter()
        .rfind(|m| matches!(m, StageToDaemon::WardrobeChanged { .. }));
    assert_eq!(
        last,
        Some(&StageToDaemon::WardrobeChanged {
            figure: "mira.glb".into(),
            parts: now,
        })
    );
    stage.on_message(DaemonToStage::SwitchGarment {
        id: "hat".into(),
        on: true,
    });
    stage.on_message(DaemonToStage::SwitchGarment {
        id: "unknown".into(),
        on: true,
    });
    let now = wishes(&[("hat", true), ("night", true)]);
    assert_eq!(seen.borrow().wishes, now, "the figure changed itself");
    let is_hat_on = |message: &StageToDaemon| match message {
        StageToDaemon::Garments { items } => {
            Some(items.iter().any(|item| item.id == "hat" && item.is_on))
        }
        _ => None,
    };
    let known = stage.take_outgoing().iter().rev().find_map(is_hat_on);
    assert_eq!(known, Some(true), "and knows it");
}

#[test]
fn bends_down_for_its_shoes() {
    let rig = TestRig::tall(1.6);
    let seen = rig.seen();
    let mut stage = Stage::new(Options::default(), vec![PRIMARY], Box::new(rig));
    stage.on_connected();
    run(&mut stage, 0.5);
    let is_on = || seen.borrow().wishes.get("shoes").copied().unwrap_or(true);
    let switch = |on| DaemonToStage::SwitchGarment {
        id: "shoes".into(),
        on,
    };
    stage.on_message(switch(false));
    assert!(
        is_on() && stage.controller.is_gesturing(),
        "bends down first"
    );
    run(&mut stage, 2.0);
    assert!(!is_on(), "off they are");
    run(&mut stage, 2.0);
    assert!(!stage.controller.is_gesturing());
    stage.on_message(switch(false));
    assert!(!stage.controller.is_gesturing(), "they are off already");
    stage.on_message(switch(true));
    stage.update(DT, None);
    assert!(!is_on() && stage.controller.is_gesturing());
    stage.controller.stop_gesture();
    stage.update(DT, None);
    assert!(is_on(), "broken off, but not forgotten");
}

#[test]
fn goes_back_to_its_shoes() {
    let rig = TestRig::tall(1.6);
    let seen = rig.seen();
    let mut stage = Stage::new(Options::default(), vec![PRIMARY], Box::new(rig));
    stage.on_connected();
    run(&mut stage, 0.5);
    let is_on = || seen.borrow().wishes.get("shoes").copied().unwrap_or(true);
    let switch = |on| DaemonToStage::SwitchGarment {
        id: "shoes".into(),
        on,
    };
    assert!(seen.borrow().shoes.is_none());
    stage.on_message(switch(false));
    run(&mut stage, 4.0);
    let left = seen.borrow().shoes.expect("beside it");
    let feet = stage.controller.anchor;
    let spot = stage.shoes.spot().expect("beside it");
    assert!((0.2..0.4).contains(&((spot.x - feet.x).abs() / stage.controller.height_px())));
    let far = feet - vec2(700.0, 0.0);
    let c = &mut stage.controller;
    c.move_to(far, nudgeling_protocol::Locomotion::Walk, 0.0);
    run(&mut stage, 12.0);
    assert!((stage.controller.anchor.x - far.x).abs() < 2.0);
    let stays = seen.borrow().shoes.expect("still there");
    assert!(stays.distance(left) < 0.02, "they do not move along");
    assert!(
        stage.controller.space.window().max.x > spot.x,
        "in the picture"
    );

    stage.on_message(switch(true));
    run(&mut stage, 1.0);
    assert!(
        !is_on() && stage.controller.is_walking(),
        "goes there first"
    );
    run(&mut stage, 14.0);
    assert!(is_on() && seen.borrow().shoes.is_none());
    assert!((stage.controller.anchor.x - spot.x).abs() < stage.controller.height_px() * 0.5);

    // Changed its mind on the way.
    stage.on_message(switch(false));
    run(&mut stage, 4.0);
    stage
        .controller
        .move_to(far, nudgeling_protocol::Locomotion::Walk, 0.0);
    run(&mut stage, 12.0);
    stage.on_message(switch(true));
    run(&mut stage, 0.5);
    stage.on_message(switch(false));
    run(&mut stage, 14.0);
    assert!(!is_on() && seen.borrow().shoes.is_some());
}

#[test]
fn shoes_can_be_moved_and_put_away() {
    let start = || {
        let rig = TestRig::tall(1.6);
        let seen = rig.seen();
        let options = Options {
            model: Some("mira.glb".into()),
            ..Options::default()
        };
        let mut stage = Stage::new(options, vec![PRIMARY], Box::new(rig));
        stage.on_connected();
        run(&mut stage, 0.5);
        (stage, seen)
    };
    let switch = |id: &str, on| DaemonToStage::SwitchGarment { id: id.into(), on };
    let placed = |stage: &mut Stage| {
        let all = stage.take_outgoing().into_iter();
        let mut places = all.filter_map(|message| match message {
            StageToDaemon::ShoesPlaced { at, .. } => Some(at),
            _ => None,
        });
        places.next_back()
    };
    let (mut stage, seen) = start();
    let _ = placed(&mut stage);
    stage.on_message(switch("shoes", false));
    run(&mut stage, 4.0);
    let first = placed(&mut stage).flatten().expect("remembers the place");
    let spot = stage.shoes.spot().expect("beside it");
    let height = stage.controller.height_px();

    // Taken with the mouse, carried and dropped.
    let on_them = spot - vec2(0.0, 0.05 * height);
    stage.on_pointer(PointerEvent::Moved, on_them);
    stage.update(DT, None);
    assert!(stage.takes_clicks(), "not only the figure");
    stage.on_pointer(PointerEvent::Pressed(MouseButton::Left), on_them);
    let far = on_them - vec2(500.0, 300.0);
    stage.on_pointer(PointerEvent::Moved, far);
    run(&mut stage, 0.2);
    assert!(!stage.controller.is_carried());
    assert!(stage.shoes.is_moving() && placed(&mut stage).is_none());
    let held = seen.borrow().shoes.expect("in the picture");
    stage.on_pointer(PointerEvent::Released(MouseButton::Left), far);
    run(&mut stage, 1.5);
    assert!(!stage.shoes.is_moving());
    let landed = stage.shoes.spot().expect("still there");
    assert!((landed - (spot - vec2(500.0, 0.0))).length() < 2.0);
    let second = placed(&mut stage).flatten().expect("remembers it");
    assert!((second.x - first.x + 500).abs() <= 2 && second.y == first.y);
    let lies = seen.borrow().shoes.expect("in the picture");
    assert!(
        held.y - lies.y > 0.2 * 1.6,
        "was in the air: {held}, {lies}"
    );

    // Out of sight and back.
    stage.on_message(switch("shoes:out", false));
    run(&mut stage, 0.2);
    assert!(seen.borrow().shoes.is_none() && stage.shoes.grip(&stage.controller).is_none());
    stage.on_message(switch("shoes:out", true));
    run(&mut stage, 0.2);
    assert!(seen.borrow().shoes.is_some());

    // The next time they stand there again.
    let (mut stage, seen) = start();
    let figure = "mira.glb".to_owned();
    stage.on_message(DaemonToStage::ShoePlaces {
        figures: [(figure.clone(), second)].into(),
    });
    let parts = [("shoes".to_owned(), false)].into();
    stage.on_message(DaemonToStage::Wardrobes {
        figures: [(figure, parts)].into(),
    });
    run(&mut stage, 1.0);
    assert!((stage.shoes.spot().expect("there") - landed).length() < 2.0);
    assert!(seen.borrow().shoes.is_some());

    // Hidden ones are put on where it stands.
    stage.on_message(switch("shoes:out", false));
    run(&mut stage, 0.2);
    let _ = placed(&mut stage);
    stage.on_message(switch("shoes", true));
    run(&mut stage, 4.0);
    assert!(seen.borrow().wishes["shoes"], "on");
    assert_eq!(placed(&mut stage), Some(None), "and forgets the place");
}

#[test]
fn changes_its_look_behind_a_cloud() {
    let rig = TestRig::tall(1.6);
    let seen = rig.seen();
    let options = Options {
        model: Some("mira.glb".into()),
        ..Options::default()
    };
    let mut stage = Stage::new(options, vec![PRIMARY], Box::new(rig));
    stage.on_connected();
    stage.on_message(DaemonToStage::Wardrobes {
        figures: [(
            "mira.glb".to_owned(),
            [("day".to_owned(), true), ("night".to_owned(), false)].into(),
        )]
        .into(),
    });
    run(&mut stage, 3.0);
    let before = stage.props().len();
    let is_night = || seen.borrow().wishes.get("night") == Some(&true);
    stage.on_message(DaemonToStage::SwitchGarment {
        id: "night".into(),
        on: true,
    });
    run(&mut stage, 0.4);
    assert!(!is_night() && stage.props().len() > before + 20, "a cloud");
    run(&mut stage, 0.3);
    assert!(is_night(), "behind it");
    run(&mut stage, 0.6);
    assert_eq!(stage.props().len(), before, "gone again");
}

#[test]
fn starts_games_when_told_to() {
    use nudgeling_protocol::StageGame;
    let mut stage = stage_with(Options::default());
    let _ = stage.take_ui_commands();
    stage.on_message(DaemonToStage::StartGame {
        game: StageGame::FourInARow,
    });
    let commands = stage.take_ui_commands();
    assert_eq!(commands, [UiCommand::OpenMenu(Page::Four)]);
    stage.on_message(DaemonToStage::StartGame {
        game: StageGame::HideAndSeek,
    });
    assert_eq!(stage.take_ui_commands(), [UiCommand::CloseMenu]);
    let hides = |m: &StageToDaemon| matches!(m, StageToDaemon::HideAndSeek { .. });
    assert!(stage.take_outgoing().iter().any(hides));
}

#[test]
fn hides_although_it_watches_a_game() {
    use nudgeling_protocol::StageGame;
    let mut stage = stage_with(Options::default());
    let watch = DaemonToStage::StartActivity {
        activity: nudgeling_protocol::Activity::Watch,
        at: Some(ScreenPoint::new(2600, 500)),
        show: None,
    };
    stage.on_message(watch.clone());
    run(&mut stage, 3.0);
    assert!(!stage.pastime.props().is_empty());
    let before = stage.controller.anchor;
    stage.on_message(DaemonToStage::StartGame {
        game: StageGame::HideAndSeek,
    });
    let hides = |m: &StageToDaemon| matches!(m, StageToDaemon::HideAndSeek { .. });
    assert!(stage.take_outgoing().iter().any(hides));
    // Even if it is told to go on watching.
    stage.on_message(watch);
    run(&mut stage, 6.0);
    assert!(stage.game.is_playing() && stage.pastime.props().is_empty());
    assert!(stage.controller.visible);
    assert!(stage.controller.anchor.distance(before) > 100.0);
}

#[test]
fn takes_a_photo_in_the_middle_of_it() {
    let mut stage = stage_with(Options::default());
    run(&mut stage, 1.0);
    stage.on_message(DaemonToStage::TakePhoto {
        id: "danced".into(),
        after_ms: 500,
    });
    let photo = Request::TakePhoto("danced".into());
    run(&mut stage, 0.3);
    assert!(!stage.take_requests().contains(&photo));
    run(&mut stage, 0.5);
    assert!(stage.take_requests().contains(&photo));
}

#[test]
fn takes_a_portrait_once_it_stands_there() {
    let mut stage = stage_with(Options {
        model: Some("missing/mira_falk.vrm".into()),
        ..Options::default()
    });
    let shown = StageToDaemon::FigureShown {
        file: "mira_falk.vrm".into(),
        name: Some("Mira Falk".into()),
        stamp: 0,
        height_cm: (stage.controller.rig().height() * 100.0).round() as u16,
    };
    assert!(stage.take_outgoing().contains(&shown));
    let takes = |stage: &mut Stage| stage.take_requests().contains(&Request::TakePortrait);
    run(&mut stage, 1.0);
    assert!(!takes(&mut stage), "only if asked");
    stage.on_message(DaemonToStage::RequestPortrait);
    run(&mut stage, 1.5);
    assert!(takes(&mut stage));
    run(&mut stage, 1.0);
    assert!(!takes(&mut stage), "once");
    // Nobody can see it: it gives up.
    stage.controller.visible = false;
    stage.on_message(DaemonToStage::RequestPortrait);
    run(&mut stage, PORTRAIT_PATIENCE_S + 1.0);
    stage.controller.visible = true;
    run(&mut stage, 1.0);
    assert!(!takes(&mut stage));
}

#[test]
fn shaken_on_its_window_it_holds_on_and_falls_off() {
    let mut stage = stage();
    run(&mut stage, 0.5);
    let seat = |x: i32| ScreenPoint::new(900 + x, 700);
    let window = WindowId(3);
    stage.on_message(DaemonToStage::SitOnWindow {
        window,
        seat: seat(0),
        lies: false,
        ladder: None,
    });
    run(&mut stage, 12.0);
    assert_eq!(stage.controller.seated_on(), Some(window));
    let _ = told(&mut stage);
    // Moving it somewhere is no shaking.
    for i in 0..60 {
        stage.on_message(DaemonToStage::SeatMoved {
            window,
            seat: seat(i * 8),
        });
        run(&mut stage, DT);
    }
    assert!(told(&mut stage).is_empty());
    run(&mut stage, 2.0);
    let shake = |stage: &mut Stage, seconds: f32, width: f32| {
        for i in 0..(seconds / DT) as i32 {
            let x = (i as f32 * DT * 14.0).sin() * width;
            stage.on_message(DaemonToStage::SeatMoved {
                window,
                seat: seat(480 + x as i32),
            });
            run(stage, DT);
        }
    };
    let shaken = |how| StageToDaemon::SeatShaken { how };
    shake(&mut stage, 1.5, 40.0);
    assert_eq!(told(&mut stage), [shaken(Shake::Rocks)]);
    assert_eq!(stage.controller.seated_on(), Some(window), "it holds on");
    shake(&mut stage, 3.0, 220.0);
    let all = told(&mut stage);
    assert!(
        all.starts_with(&[shaken(Shake::Wild), shaken(Shake::ThrownOff)]),
        "{all:?}"
    );
    assert_eq!(stage.controller.seated_on(), None);
}

#[test]
fn lies_down_where_it_sits() {
    let mut stage = stage();
    stage.on_connected();
    run(&mut stage, 0.5);
    let (window, seat) = (WindowId(3), ScreenPoint::new(900, 700));
    let sit = |lies| DaemonToStage::SitOnWindow {
        window,
        seat,
        lies,
        ladder: None,
    };
    stage.on_message(sit(false));
    run(&mut stage, 12.0);
    assert!(!stage.controller.lies_on_window());
    stage.on_message(sit(true));
    assert!(stage.controller.lies_on_window(), "without a jump");
    run(&mut stage, 0.5);
    assert_eq!(to_point(stage.controller.anchor), seat);
    stage.on_message(DaemonToStage::LieOnFloor {
        at: ScreenPoint::new(900, 1000),
        pose: nudgeling_protocol::FloorPose::Belly,
    });
    run(&mut stage, 6.0);
    assert_eq!(stage.controller.seated_on(), Some(WindowId::FLOOR));
    assert!(stage.controller.lies_on_window());
}

#[test]
fn tells_that_it_is_only_busy_with_its_menu() {
    let mut stage = stage();
    stage.on_connected();
    run(&mut stage, 1.0);
    let last = |stage: &mut Stage| {
        let all = stage.take_outgoing().into_iter();
        all.filter_map(|m| match m {
            StageToDaemon::AvatarState { busy, in_menu, .. } => Some((busy, in_menu)),
            _ => None,
        })
        .next_back()
    };
    assert_eq!(last(&mut stage), Some((false, false)));
    stage.on_ui(UiEvent::MenuWanted(Page::Figure));
    run(&mut stage, 0.5);
    assert_eq!(last(&mut stage), Some((true, true)));
    stage.on_message(push(5));
    run(&mut stage, 0.5);
    assert_eq!(last(&mut stage), Some((true, false)), "it really is");
}

#[test]
fn runs_after_the_pointer_and_shoves_it() {
    let mut stage = stage();
    run(&mut stage, 0.5);
    let feet = stage.controller.anchor;
    let far = feet + vec2(500.0, -60.0);
    stage.update(DT, Some(far));
    let _ = told(&mut stage);
    stage.on_message(DaemonToStage::ChasePointer {
        seconds: 9,
        swats: true,
        firefly: false,
    });
    let mut shoved = false;
    for _ in 0..(6.0 / DT) as i32 {
        stage.update(DT, Some(far));
        shoved |= stage
            .take_requests()
            .iter()
            .any(|r| matches!(r, Request::MovePointer(_)));
    }
    let caught = StageToDaemon::Chase {
        state: ChaseState::Caught,
    };
    assert_eq!(told(&mut stage), [caught]);
    assert!(shoved, "with its hand");
    // It gives up if it cannot reach it.
    stage.on_message(DaemonToStage::ChasePointer {
        seconds: 3,
        swats: false,
        firefly: false,
    });
    let high = feet + vec2(-300.0, -900.0);
    for _ in 0..(4.0 / DT) as i32 {
        stage.update(DT, Some(high));
    }
    let escaped = StageToDaemon::Chase {
        state: ChaseState::Escaped,
    };
    assert_eq!(told(&mut stage), [escaped]);
}

#[test]
fn sees_a_pointer_waved_before_its_nose() {
    let mut stage = stage();
    run(&mut stage, 0.5);
    let bounds = Rect::from(stage.controller.screen_bounds());
    let nose = bounds.center() - vec2(0.0, bounds.size().y * 0.4);
    // Waved and petted so often.
    let wave_at = |stage: &mut Stage, at: Vec2, share: f32, pace: f32| {
        for i in 0..100 {
            let x = (i as f32 * DT * pace).sin() * bounds.size().y * share;
            stage.on_pointer(PointerEvent::Moved, at + vec2(x, 0.0));
            stage.update(DT, Some(at + vec2(x, 0.0)));
        }
        let told = told(stage);
        let waved = told.iter().filter(|m| **m == StageToDaemon::PointerWaved);
        let petted = told
            .iter()
            .filter(|m| matches!(m, StageToDaemon::AvatarTouched { .. }));
        (waved.count(), petted.count())
    };
    let wave = |stage: &mut Stage, at: Vec2, share: f32| wave_at(stage, at, share, 12.0);
    assert_eq!(wave(&mut stage, nose, 0.35), (1, 0));
    run(&mut stage, 3.0);
    let quick = wave_at(&mut stage, nose, 0.08, 24.0);
    assert_eq!(quick, (1, 0), "narrow, but too fast for petting");
    run(&mut stage, 3.0);
    assert_eq!(wave(&mut stage, nose, 0.15), (1, 0), "right before it");
    run(&mut stage, 3.0);
    let (waved, petted) = wave(&mut stage, nose, 0.07);
    assert!(waved == 0 && petted > 0, "gently it is petting");
    run(&mut stage, 3.0);
    let belly = nose + vec2(0.0, bounds.size().y * 0.35);
    assert_eq!(wave(&mut stage, belly, 0.15).0, 0, "not its belly");
    let elsewhere = nose - vec2(900.0, 300.0);
    assert_eq!(wave(&mut stage, elsewhere, 0.35), (0, 0));
}

#[test]
fn the_window_grows_for_a_menu_that_is_moved() {
    let mut stage = stage();
    run(&mut stage, 1.0);
    stage.on_ui(UiEvent::MenuWanted(Page::System));
    let window = stage.controller.space.window();
    let menu = Rect::at(vec2(40.0, 60.0), vec2(500.0, 400.0));
    stage.set_menu_rect(Some(menu));
    stage.controller.pointer = window.min + vec2(100.0, 70.0);
    stage.on_ui(UiEvent::MenuGrabbed);
    let to = vec2(600.0, 300.0);
    for _ in 0..3 {
        stage.update(DT, Some(to));
    }
    let grown = stage.controller.space.window();
    let screen = stage.controller.space.layout.screen_at(to);
    assert!(grown.min.x <= screen.min.x && grown.max.x >= screen.max.x);
    let at = stage.ui().menu_at.expect("moved") + grown.min;
    assert!((at - (to - vec2(60.0, 10.0))).length() < 0.01, "{at}");
    assert!(stage.ui().screen.max.y + grown.min.y <= PRIMARY.floor);

    stage.set_menu_rect(Some(Rect::at(at - grown.min, menu.size())));
    stage.on_ui(UiEvent::MenuDropped);
    stage.update(DT, Some(vec2(2000.0, 900.0)));
    let kept = stage.controller.space.window();
    assert!(kept.encloses(&Rect::at(at, menu.size())), "{kept:?}");
    let now = stage.ui().menu_at.expect("stays") + kept.min;
    assert!((now - at).length() < 0.01, "stays where it was put");

    stage.on_ui(UiEvent::MenuClosed);
    stage.set_menu_rect(None);
    run(&mut stage, 0.1);
    assert!(stage.ui().menu_at.is_none(), "next time beside the figure");
    assert!(stage.controller.space.window().size().x < grown.size().x);
}

#[test]
fn it_goes_to_another_device_through_its_door_and_comes_back() {
    let mut stage = stage_with(Options::default());
    stage.on_connected();
    run(&mut stage, 1.0);
    drop(stage.take_outgoing());
    stage.on_message(DaemonToStage::Leave);
    run(&mut stage, 0.5);
    assert!(stage.is_leaving() && !stage.is_outside());
    run(&mut stage, 20.0);
    assert!(stage.is_outside() && !stage.controller.visible);
    let left = |all: Vec<StageToDaemon>| all.contains(&StageToDaemon::Left);
    assert!(left(stage.take_outgoing()), "it says so");
    assert!(!stage.take_requests().contains(&Request::Quit));
    run(&mut stage, 3.0);
    assert!(!left(stage.take_outgoing()), "once");

    let goal = stage.controller.anchor - vec2(600.0, 0.0);
    stage.comes_in(goal);
    run(&mut stage, 15.0);
    assert!(stage.controller.visible && !stage.is_outside());
    assert!((stage.controller.anchor.x - goal.x).abs() < 3.0);
}

#[test]
fn it_comes_in_if_it_was_somewhere_else() {
    let mut stage = stage_with(Options {
        at_door: true,
        ..Options::default()
    });
    run(&mut stage, 1.0);
    assert!(!stage.controller.visible, "it waits for the daemon");
    stage.on_connected();
    run(&mut stage, 20.0);
    assert!(stage.controller.visible);
    assert!(!stage.is_outside() && !stage.controller.is_walking());
    assert!(!stage.take_outgoing().contains(&StageToDaemon::Left));
}

#[test]
fn opens_only_websites_that_a_search_found() {
    let mut stage = stage();
    let page = |url: &str| WebPage {
        title: "Ada".into(),
        url: url.into(),
    };
    let search = |duration_ms| DaemonToStage::ShowSources {
        queries: vec!["Ada".into()],
        pages: vec![page("file:///C:/calc.exe"), page("https://example.org/a,b")],
        duration_ms,
        problem: None,
    };
    let shows = |stage: &mut Stage| {
        let commands = stage.take_ui_commands();
        (commands.iter()).any(|c| matches!(c, UiCommand::ShowSources { .. }))
    };
    stage.on_message(search(0));
    assert!(!shows(&mut stage), "the user talked over it");
    stage.on_message(search(15_000));
    assert!(shows(&mut stage));
    let pages = &stage.ui().sources.as_ref().expect("sources").pages;
    assert_eq!(*pages, [page("https://example.org/a,b")]);

    let _ = stage.take_requests();
    stage.act_on(UiEvent::SourceWanted(page("file:///C:/calc.exe")));
    assert_eq!(stage.take_requests(), []);
    stage.act_on(UiEvent::SourceWanted(page("https://example.org/a,b")));
    let opens = Request::OpenPage("https://example.org/a,b".into());
    assert_eq!(stage.take_requests(), [opens]);

    stage.update(601.0, None);
    assert_eq!(stage.ui().sources, None, "old");
    stage.on_message(search(0));
    stage.on_message(DaemonToStage::ShowSources {
        queries: vec![],
        pages: vec![],
        duration_ms: 0,
        problem: None,
    });
    assert_eq!(stage.ui().sources, None, "forgotten");
}
