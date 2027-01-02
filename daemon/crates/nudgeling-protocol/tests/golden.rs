//! Golden wire-format tests.
//!
//! These pin the exact JSON produced for every message variant. The GDScript
//! client (`nudgeling-stage`) depends on these shapes; if a test
//! here fails, either fix the regression or bump `PROTOCOL_VERSION` and update
//! the stage in the same change.

// The settings are one long `json!`.
#![recursion_limit = "256"]

use nudgeling_protocol::{
    Accessory, ActionOutcome, Activity, AlarmItem, AppointmentItem, Attention, AudioDevice,
    AudioUse, BallRole, BallState, BallThrow, BeatKind, BlossomColor, BoardMoment, BoardResult,
    Card, CardAct, CardGame, CardHand, CardMove, CardOutcome, CardPick, CardPlayer, CardSeat,
    CardTable, CardWish, CarryState, CatchItem, CharadesPick, ChaseState, CloseThing,
    DaemonToStage, Descent, DiaryPage, DiaryPhoto, Doodle, DropUse, Ears, Expression, FigureVoice,
    Film, Find, FirstItem, FirstPhoto, FloorPose, FoleySound, Food, FriendBoard, FriendSide,
    Gesture, Hand, HandCard, HandstandState, HideState, HorizontalDirection, InterruptReason,
    Keepsake, KeyUse, LadderPlace, Language, Locomotion, LookTarget, Loss, MakesRoom, MemoryItem,
    MenuPage, MoodLabel, MoodSnapshot, MouseButton, MusicBeat, NeedBars, NookNeed, NookPiece,
    NoteLook, OneLeg, OnlineFigure, OpenSheet, PackItem, Paint, Posture, QuietHours, Rank, Ride,
    ScreenPoint, ScreenRect, SearchProblem, Secret, Shake, SheetItem, SheetPart, SheetWish, Show,
    Shown, SkillItem, SpeechBeat, StageGame, StageToDaemon, Suit, TalkItem, TaskItem, Thing,
    Together, TouchKind, TouchZone, UiLanguage, Viseme, VisemeFrame, VoiceProblem, VoiceState,
    WeatherProblem, WebPage, WindowId, WindowInteraction, WornAt,
};
use serde_json::{Value, json};

fn assert_daemon(msg: &DaemonToStage, expected: Value) {
    let actual = serde_json::to_value(msg).expect("serialize");
    assert_eq!(actual, expected, "wire format changed for {msg:?}");
    let back: DaemonToStage = serde_json::from_value(expected).expect("deserialize");
    assert_eq!(&back, msg);
}

fn assert_stage(msg: &StageToDaemon, expected: Value) {
    let actual = serde_json::to_value(msg).expect("serialize");
    assert_eq!(actual, expected, "wire format changed for {msg:?}");
    let back: StageToDaemon = serde_json::from_value(expected).expect("deserialize");
    assert_eq!(&back, msg);
}

#[test]
fn developer_console() {
    assert_stage(
        &StageToDaemon::Console {
            token: "abc".into(),
            line: "nudge squeeze".into(),
        },
        json!({"type": "console", "token": "abc", "line": "nudge squeeze"}),
    );
    assert_daemon(
        &DaemonToStage::ConsoleAnswer {
            text: "there it goes".into(),
        },
        json!({"type": "console_answer", "text": "there it goes"}),
    );
}

fn interaction() -> WindowInteraction {
    WindowInteraction {
        action_id: 7,
        window: WindowId(4242),
        window_rect: ScreenRect::new(100, 200, 800, 600),
        direction: HorizontalDirection::Right,
        distance_px: 300,
        duration_ms: 1500,
        effort: 0.5,
    }
}

const INTERACTION_JSON_FIELDS: [(&str, i64); 3] =
    [("action_id", 7), ("window", 4242), ("distance_px", 300)];

#[test]
fn daemon_hello() {
    assert_daemon(
        &DaemonToStage::Hello {
            protocol_version: 2,
            daemon_version: "0.1.0".into(),
        },
        json!({"type": "hello", "protocol_version": 2, "daemon_version": "0.1.0"}),
    );
}

#[test]
fn move_avatar() {
    assert_daemon(
        &DaemonToStage::MoveAvatar {
            action_id: 3,
            target: ScreenPoint::new(10, 20),
            locomotion: Locomotion::Float,
            speed_px_per_s: 250.0,
        },
        json!({
            "type": "move_avatar", "action_id": 3,
            "target": {"x": 10, "y": 20}, "locomotion": "float", "speed_px_per_s": 250.0
        }),
    );
}

fn interaction_json(kind: &str) -> Value {
    let mut v = json!({
        "type": kind,
        "window_rect": {"x": 100, "y": 200, "width": 800, "height": 600},
        "direction": "right",
        "duration_ms": 1500,
        "effort": 0.5
    });
    for (k, n) in INTERACTION_JSON_FIELDS {
        v[k] = json!(n);
    }
    v
}

#[test]
fn push_window() {
    assert_daemon(
        &DaemonToStage::PushWindow(interaction()),
        interaction_json("push_window"),
    );
}

#[test]
fn pull_window() {
    assert_daemon(
        &DaemonToStage::PullWindow(interaction()),
        interaction_json("pull_window"),
    );
}

#[test]
fn window_moved() {
    assert_daemon(
        &DaemonToStage::WindowMoved {
            action_id: 7,
            window: WindowId(4242),
            window_rect: ScreenRect::new(150, 200, 800, 600),
            progress: 0.25,
            velocity_px_per_s: 180.0,
        },
        json!({
            "type": "window_moved", "action_id": 7, "window": 4242,
            "window_rect": {"x": 150, "y": 200, "width": 800, "height": 600},
            "progress": 0.25, "velocity_px_per_s": 180.0
        }),
    );
}

#[test]
fn release_window() {
    assert_daemon(
        &DaemonToStage::ReleaseWindow {
            action_id: 7,
            outcome: ActionOutcome::Interrupted,
        },
        json!({"type": "release_window", "action_id": 7, "outcome": "interrupted"}),
    );
}

#[test]
fn set_mood() {
    assert_daemon(
        &DaemonToStage::SetMood(MoodSnapshot {
            label: MoodLabel::Playful,
            energy: 0.75,
            valence: 0.5,
            playfulness: 1.0,
        }),
        json!({"type": "set_mood", "label": "playful", "energy": 0.75, "valence": 0.5, "playfulness": 1.0}),
    );
}

#[test]
fn set_expression() {
    assert_daemon(
        &DaemonToStage::SetExpression {
            expression: Expression::Strain,
            weight: 0.5,
            fade_ms: 200,
        },
        json!({"type": "set_expression", "expression": "strain", "weight": 0.5, "fade_ms": 200}),
    );
    assert_daemon(
        &DaemonToStage::SetExpression {
            expression: Expression::Blush,
            weight: 1.0,
            fade_ms: 300,
        },
        json!({"type": "set_expression", "expression": "blush", "weight": 1.0, "fade_ms": 300}),
    );
}

#[test]
fn look_at_variants() {
    assert_daemon(
        &DaemonToStage::LookAt {
            target: LookTarget::Cursor,
        },
        json!({"type": "look_at", "target": {"kind": "cursor"}}),
    );
    assert_daemon(
        &DaemonToStage::LookAt {
            target: LookTarget::Screen {
                point: ScreenPoint::new(5, 6),
            },
        },
        json!({"type": "look_at", "target": {"kind": "screen", "point": {"x": 5, "y": 6}}}),
    );
    assert_daemon(
        &DaemonToStage::LookAt {
            target: LookTarget::Friend {
                point: ScreenPoint::new(-5, 6),
            },
        },
        json!({"type": "look_at", "target": {"kind": "friend", "point": {"x": -5, "y": 6}}}),
    );
}

#[test]
fn speak_viseme() {
    assert_daemon(
        &DaemonToStage::SpeakViseme {
            utterance_id: 9,
            frames: vec![VisemeFrame {
                viseme: Viseme::Aa,
                weight: 1.0,
                start_ms: 0,
                duration_ms: 80,
            }],
        },
        json!({
            "type": "speak_viseme", "utterance_id": 9,
            "frames": [{"viseme": "aa", "weight": 1.0, "start_ms": 0, "duration_ms": 80}]
        }),
    );
}

#[test]
fn stop_speaking() {
    assert_daemon(
        &DaemonToStage::StopSpeaking { utterance_id: 9 },
        json!({"type": "stop_speaking", "utterance_id": 9}),
    );
}

#[test]
fn stage_hello() {
    assert_stage(
        &StageToDaemon::Hello {
            protocol_version: 2,
            token: String::new(),
            stage_version: "0.1.0".into(),
            process_id: 1234,
            overlay_rect: ScreenRect::new(0, 0, 1920, 1080),
            screens: vec![],
            guest: false,
        },
        json!({
            "type": "hello", "protocol_version": 2, "stage_version": "0.1.0", "process_id": 1234,
            "overlay_rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}
        }),
    );
    assert_stage(
        &StageToDaemon::Hello {
            protocol_version: 2,
            token: "5ec2e7".into(),
            stage_version: "0.1.0".into(),
            process_id: 1234,
            overlay_rect: ScreenRect::new(-800, 0, 2720, 1080),
            screens: vec![
                ScreenRect::new(0, 0, 1920, 1080),
                ScreenRect::new(-800, 0, 800, 600),
            ],
            guest: false,
        },
        json!({
            "type": "hello", "protocol_version": 2, "stage_version": "0.1.0", "process_id": 1234,
            "token": "5ec2e7",
            "overlay_rect": {"x": -800, "y": 0, "width": 2720, "height": 1080},
            "screens": [
                {"x": 0, "y": 0, "width": 1920, "height": 1080},
                {"x": -800, "y": 0, "width": 800, "height": 600}
            ]
        }),
    );
}

#[test]
fn window_contact_reached() {
    assert_stage(
        &StageToDaemon::WindowContactReached {
            action_id: 7,
            window: WindowId(4242),
        },
        json!({"type": "window_contact_reached", "action_id": 7, "window": 4242}),
    );
}

#[test]
fn action_interrupted() {
    assert_stage(
        &StageToDaemon::ActionInterrupted {
            action_id: 7,
            reason: InterruptReason::UserInteraction,
        },
        json!({"type": "action_interrupted", "action_id": 7, "reason": "user_interaction"}),
    );
}

#[test]
fn avatar_state() {
    assert_stage(
        &StageToDaemon::AvatarState {
            anchor: ScreenPoint::new(500, 1000),
            bounds: ScreenRect::new(450, 700, 100, 300),
            busy: false,
            in_menu: false,
            close: false,
            at_ease: false,
            seated_on: None,
        },
        json!({
            "type": "avatar_state", "anchor": {"x": 500, "y": 1000},
            "bounds": {"x": 450, "y": 700, "width": 100, "height": 300}, "busy": false
        }),
    );
    assert_stage(
        &StageToDaemon::AvatarState {
            anchor: ScreenPoint::new(500, 1000),
            bounds: ScreenRect::new(450, 700, 100, 300),
            busy: true,
            in_menu: true,
            close: true,
            at_ease: true,
            seated_on: Some(WindowId(4242)),
        },
        json!({
            "type": "avatar_state", "anchor": {"x": 500, "y": 1000},
            "bounds": {"x": 450, "y": 700, "width": 100, "height": 300}, "busy": true,
            "in_menu": true, "close": true, "at_ease": true, "seated_on": 4242
        }),
    );
}

#[test]
fn confirmation() {
    assert_daemon(
        &DaemonToStage::AskConfirmation {
            id: 7,
            text: "Soll ich Musik starten?".into(),
            timeout_ms: 30_000,
            offers_session: false,
            from_corner: false,
        },
        json!({
            "type": "ask_confirmation", "id": 7, "text": "Soll ich Musik starten?",
            "timeout_ms": 30000
        }),
    );
    assert_daemon(
        &DaemonToStage::CloseConfirmation { id: 7 },
        json!({"type": "close_confirmation", "id": 7}),
    );
    assert_daemon(
        &DaemonToStage::AskConfirmation {
            id: 8,
            text: "Soll ich hinsehen?".into(),
            timeout_ms: 30_000,
            offers_session: true,
            from_corner: true,
        },
        json!({
            "type": "ask_confirmation", "id": 8, "text": "Soll ich hinsehen?",
            "timeout_ms": 30000, "offers_session": true, "from_corner": true
        }),
    );
    assert_stage(
        &StageToDaemon::ConfirmationAnswered {
            id: 8,
            accepted: true,
            for_session: true,
        },
        json!({"type": "confirmation_answered", "id": 8, "accepted": true, "for_session": true}),
    );
    assert_stage(
        &StageToDaemon::ConfirmationAnswered {
            id: 7,
            accepted: true,
            for_session: false,
        },
        json!({"type": "confirmation_answered", "id": 7, "accepted": true}),
    );
}

#[test]
fn cursor() {
    assert_daemon(
        &DaemonToStage::Cursor {
            position: ScreenPoint::new(-20, 300),
        },
        json!({"type": "cursor", "position": {"x": -20, "y": 300}}),
    );
}

#[test]
fn click_switch() {
    assert_daemon(
        &DaemonToStage::ClickSwitchReady,
        json!({"type": "click_switch_ready"}),
    );
    assert_stage(
        &StageToDaemon::TakesClicks { on: true },
        json!({"type": "takes_clicks", "on": true}),
    );
}

#[test]
fn stage_settings() {
    assert_daemon(
        &DaemonToStage::StageSettings {
            ragdoll_falls: true,
            nudges_windows: false,
            follows_windows: false,
            shoved_in_front: true,
            lively: true,
            microphone: true,
            remembers_talks: true,
            lean_graphics: true,
            quiet_hours: QuietHours {
                from: 1320,
                to: 480,
            },
            volume: 80,
            pace: 90,
            foley: true,
            foley_volume: 60,
            noises: true,
            noises_volume: 70,
            figure_size: 100,
            barge_in: true,
            needs_name: false,
            blossom: Some(true),
            blossom_color: Some(BlossomColor::White),
            ui_language: UiLanguage::En,
            figure_language: Language::Fr,
            strict_needs: false,
            reads_titles: true,
            notices_typing: true,
            remembers_titles: false,
            remembers_songs: false,
            kept_talk_days: 30,
            dances_along: true,
            comic_effects: true,
            keepsakes: false,
            finds: false,
            daily: true,
            watches_games: true,
            comments_games: true,
            full_access: Some(false),
            notices_computer: true,
            notices_flashing: true,
            starts_with_system: Some(false),
            accessory: Accessory::TopHat,
            accessories: vec![Accessory::Glasses, Accessory::TopHat],
            has_visitors: false,
            mischief: true,
            makes_room: MakesRoom::Auto,
            ears: Ears::Light,
            looks_up: true,
            raw_microphone: Some(false),
            looks_for_updates: true,
            figure_voice: Some(FigureVoice::OnoAnna),
        },
        json!({
            "type": "stage_settings", "ragdoll_falls": true, "nudges_windows": false, "follows_windows": false, "shoved_in_front": true, "lively": true,
            "microphone": true, "remembers_talks": true, "lean_graphics": true, "quiet_hours": {"from": 1320, "to": 480},
            "volume": 80, "pace": 90, "foley": true, "foley_volume": 60, "noises": true, "noises_volume": 70, "figure_size": 100, "barge_in": true, "needs_name": false, "blossom": true,
            "blossom_color": "white", "ui_language": "en", "figure_language": "fr",
            "strict_needs": false, "reads_titles": true, "notices_typing": true,
            "remembers_titles": false, "remembers_songs": false, "kept_talk_days": 30, "dances_along": true, "comic_effects": true, "keepsakes": false, "finds": false, "daily": true, "watches_games": true, "comments_games": true, "full_access": false, "notices_computer": true, "notices_flashing": true,
            "starts_with_system": false, "accessory": "top_hat",
            "accessories": ["glasses", "top_hat"], "has_visitors": false, "mischief": true, "makes_room": "auto", "ears": "light",
            "looks_up": true, "raw_microphone": false,
            "looks_for_updates": true,
            "figure_voice": "ono_anna"
        }),
    );
    assert_stage(
        &StageToDaemon::ChangeSettings {
            ragdoll_falls: None,
            nudges_windows: None,
            follows_windows: Some(true),
            shoved_in_front: Some(false),
            lively: None,
            microphone: Some(false),
            remembers_talks: None,
            lean_graphics: None,
            quiet_hours: Some(QuietHours { from: 0, to: 0 }),
            volume: Some(40),
            pace: Some(110),
            foley: Some(false),
            foley_volume: Some(30),
            noises: Some(false),
            noises_volume: Some(20),
            figure_size: None,
            barge_in: None,
            needs_name: Some(true),
            blossom: None,
            blossom_color: Some(BlossomColor::Blue),
            ui_language: Some(UiLanguage::De),
            figure_language: Some(Language::Ja),
            strict_needs: Some(true),
            reads_titles: None,
            notices_typing: Some(false),
            remembers_titles: Some(true),
            remembers_songs: Some(true),
            kept_talk_days: Some(7),
            dances_along: Some(false),
            comic_effects: Some(false),
            keepsakes: Some(true),
            finds: Some(true),
            daily: Some(false),
            watches_games: Some(false),
            comments_games: Some(true),
            full_access: Some(true),
            notices_computer: None,
            notices_flashing: None,
            starts_with_system: Some(true),
            accessory: Some(Accessory::PartyHat),
            has_visitors: None,
            mischief: Some(true),
            makes_room: Some(MakesRoom::Never),
            ears: Some(Ears::Auto),
            looks_up: Some(false),
            raw_microphone: Some(true),
            looks_for_updates: Some(false),
            figure_voice: Some(FigureVoice::Ryan),
        },
        json!({
            "type": "change_settings", "follows_windows": true, "shoved_in_front": false, "microphone": false, "quiet_hours": {"from": 0, "to": 0},
            "volume": 40, "pace": 110, "foley": false, "foley_volume": 30, "noises": false, "noises_volume": 20, "mischief": true, "needs_name": true, "blossom_color": "blue", "ui_language": "de",
            "figure_language": "ja", "strict_needs": true,
            "notices_typing": false, "remembers_titles": true, "remembers_songs": true, "kept_talk_days": 7, "dances_along": false, "comic_effects": false, "keepsakes": true, "finds": true, "daily": false, "watches_games": false, "comments_games": true, "full_access": true,
            "starts_with_system": true, "accessory": "party_hat", "makes_room": "never", "ears": "auto",
            "looks_up": false, "raw_microphone": true,
            "looks_for_updates": false,
            "figure_voice": "ryan"
        }),
    );
}

#[test]
fn foley() {
    for (sound, name) in FoleySound::ALL.into_iter().zip([
        "step",
        "hammer",
        "page",
        "splash",
        "key",
        "cup",
        "bell",
        "cinema",
        "sparkles",
        "pen_line",
        "pen_circle",
        "disc_falls",
        "disc_lands",
        "card_shuffle",
        "card_slide",
        "knock",
    ]) {
        assert_stage(
            &StageToDaemon::Foley { sound },
            json!({"type": "foley", "sound": name}),
        );
    }
}

#[test]
fn shortcuts() {
    assert_daemon(
        &DaemonToStage::Shortcuts {
            talk: Some("Maustaste 4".into()),
            layer: None,
            hide: Some("Strg+Alt+N".into()),
            choosing: Some(KeyUse::Layer),
            needs_modifier: true,
            is_behind: false,
        },
        json!({
            "type": "shortcuts", "talk": "Maustaste 4", "hide": "Strg+Alt+N", "choosing": "layer",
            "needs_modifier": true, "is_behind": false
        }),
    );
    let what = KeyUse::Talk;
    assert_stage(
        &StageToDaemon::ChooseKey { what },
        json!({"type": "choose_key", "what": "talk"}),
    );
    assert_stage(
        &StageToDaemon::ChooseKey { what: KeyUse::Hide },
        json!({"type": "choose_key", "what": "hide"}),
    );
    assert_stage(
        &StageToDaemon::DropKey { what },
        json!({"type": "drop_key", "what": "talk"}),
    );
    assert_stage(&StageToDaemon::KeepKeys, json!({"type": "keep_keys"}));
}

#[test]
fn audio_devices() {
    let device = |id: &str, name: &str| AudioDevice {
        id: id.into(),
        name: name.into(),
    };
    assert_daemon(
        &DaemonToStage::AudioDevices {
            outputs: vec![device("wasapi:1", "Lautsprecher")],
            inputs: vec![],
            output: None,
            input: Some(device("wasapi:2", "Headset")),
        },
        json!({
            "type": "audio_devices",
            "outputs": [{"id": "wasapi:1", "name": "Lautsprecher"}],
            "inputs": [],
            "input": {"id": "wasapi:2", "name": "Headset"}
        }),
    );
    assert_stage(
        &StageToDaemon::RequestAudioDevices,
        json!({"type": "request_audio_devices"}),
    );
    assert_stage(
        &StageToDaemon::ChooseAudioDevice {
            what: AudioUse::Output,
            id: Some("wasapi:1".into()),
        },
        json!({"type": "choose_audio_device", "what": "output", "id": "wasapi:1"}),
    );
    assert_stage(
        &StageToDaemon::ChooseAudioDevice {
            what: AudioUse::Input,
            id: None,
        },
        json!({"type": "choose_audio_device", "what": "input"}),
    );
}

#[test]
fn watches_a_game() {
    assert_daemon(
        &DaemonToStage::StartActivity {
            activity: Activity::Watch,
            at: Some(ScreenPoint::new(-960, 540)),
            show: None,
        },
        json!({"type": "start_activity", "activity": "watch", "at": {"x": -960, "y": 540}}),
    );
}

#[test]
fn lands_a_catch() {
    use nudgeling_protocol::Catch;
    for (catch, name) in [
        (Catch::SmallFish, "small_fish"),
        (Catch::GoldenFish, "golden_fish"),
        (Catch::Boot, "boot"),
    ] {
        assert_daemon(
            &DaemonToStage::LandCatch { catch },
            json!({"type": "land_catch", "catch": name}),
        );
    }
}

#[test]
fn activities() {
    assert_daemon(
        &DaemonToStage::StartActivity {
            activity: Activity::Tea,
            at: Some(ScreenPoint::new(-480, 732)),
            show: None,
        },
        json!({"type":"start_activity","activity":"tea","at":{"x":-480,"y":732}}),
    );
    for (activity, name) in [
        (Activity::Read, "read"),
        (Activity::Tea, "tea"),
        (Activity::Fish, "fish"),
        (Activity::Sleep, "sleep"),
        (Activity::Work, "work"),
        (Activity::Television, "television"),
        (Activity::Cards, "cards"),
    ] {
        assert_daemon(
            &DaemonToStage::StartActivity {
                activity,
                at: None,
                show: None,
            },
            json!({"type": "start_activity", "activity": name}),
        );
    }
    assert_daemon(
        &DaemonToStage::StopActivity,
        json!({"type": "stop_activity"}),
    );
}

#[test]
fn an_evening_on_the_sofa() {
    for (film, name) in Film::ALL.into_iter().zip([
        "space", "ocean", "western", "castle", "race", "mystery", "anime", "nature", "cartoon",
    ]) {
        assert_daemon(
            &DaemonToStage::StartActivity {
                activity: Activity::Television,
                at: Some(ScreenPoint::new(900, 1040)),
                show: Some(Show {
                    film,
                    side: Some(HorizontalDirection::Right),
                }),
            },
            json!({"type": "start_activity", "activity": "television", "at": {"x": 900, "y": 1040},
                "show": {"film": name, "side": "right"}}),
        );
    }
}

#[test]
fn inner_life_and_clocks() {
    let needs = NeedBars {
        rest: 80,
        food: 50,
        closeness: 40,
        play: 30,
        curiosity: 20,
    };
    assert_daemon(
        &DaemonToStage::InnerLife {
            needs,
            feeling: "zufrieden".into(),
            wish: Some("ein Apfel".into()),
        },
        json!({
            "type": "inner_life",
            "needs": {"rest": 80, "food": 50, "closeness": 40, "play": 30, "curiosity": 20},
            "feeling": "zufrieden", "wish": "ein Apfel"
        }),
    );
    assert_daemon(
        &DaemonToStage::Character {
            lines: vec!["Sehr frech".into()],
            has_changed: true,
            traits: [70, 10, 20, 30, 40, 5].into(),
            story: "Mag Regen.".into(),
        },
        json!({
            "type": "character", "lines": ["Sehr frech"], "has_changed": true,
            "traits": {"cheeky": 70, "cocky": 10, "proud": 20, "moody": 30, "affectionate": 40, "shy": 5},
            "story": "Mag Regen."
        }),
    );
    assert_stage(
        &StageToDaemon::ShapeCharacter {
            traits: Some([0, 0, 0, 0, 100, 0].into()),
            story: None,
        },
        json!({
            "type": "shape_character",
            "traits": {"cheeky": 0, "cocky": 0, "proud": 0, "moody": 0, "affectionate": 100, "shy": 0}
        }),
    );
    assert_stage(
        &StageToDaemon::ShapeCharacter {
            traits: None,
            story: Some(String::new()),
        },
        json!({"type": "shape_character", "story": ""}),
    );
    assert_stage(
        &StageToDaemon::ResetCharacter,
        json!({"type": "reset_character"}),
    );
    assert_daemon(
        &DaemonToStage::Clocks {
            alarms: vec![AlarmItem {
                id: 3,
                text: "heute um 07:30".into(),
            }],
            pomodoro: None,
        },
        json!({"type": "clocks", "alarms": [{"id": 3, "text": "heute um 07:30"}]}),
    );
}

#[test]
fn everyday_life() {
    assert_daemon(
        &DaemonToStage::Everyday {
            appointments: vec![AppointmentItem {
                id: 2,
                text: "morgen um 14:00–15:00, „Zahnarzt“".into(),
            }],
            meeting: Some("15:00".into()),
            morning_summary: true,
            evening_chat: false,
            closes_at: 1020,
            drink_minutes: 60,
            eyes_minutes: 20,
            moves_minutes: 0,
            stays_on_monitor: true,
            in_public: false,
            still_in_public: true,
        },
        json!({
            "type": "everyday",
            "appointments": [{"id": 2, "text": "morgen um 14:00–15:00, „Zahnarzt“"}],
            "meeting": "15:00", "morning_summary": true, "evening_chat": false, "closes_at": 1020,
            "drink_minutes": 60, "eyes_minutes": 20, "moves_minutes": 0, "stays_on_monitor": true, "in_public": false, "still_in_public": true
        }),
    );
    assert_stage(
        &StageToDaemon::ChangeEveryday {
            morning_summary: None,
            evening_chat: Some(true),
            closes_at: Some(1050),
            drink_minutes: Some(0),
            eyes_minutes: None,
            moves_minutes: Some(90),
            stays_on_monitor: None,
            in_public: Some(true),
            still_in_public: None,
        },
        json!({"type": "change_everyday", "evening_chat": true, "closes_at": 1050, "drink_minutes": 0, "moves_minutes": 90, "in_public": true}),
    );
    assert_stage(
        &StageToDaemon::AddReminder {
            text: "trinken".into(),
            at_minute: None,
            days: 0,
            every_minutes: Some(120),
        },
        json!({"type": "add_reminder", "text": "trinken", "days": 0, "every_minutes": 120}),
    );
    assert_stage(
        &StageToDaemon::AddReminder {
            text: String::new(),
            at_minute: Some(450),
            days: 0b1_1111,
            every_minutes: None,
        },
        json!({"type": "add_reminder", "text": "", "at_minute": 450, "days": 31}),
    );
    assert_stage(
        &StageToDaemon::AddAppointment {
            title: "Zahnarzt".into(),
            in_days: 1,
            at_minute: 840,
            minutes: 60,
            is_meeting: false,
        },
        json!({
            "type": "add_appointment", "title": "Zahnarzt", "in_days": 1, "at_minute": 840,
            "minutes": 60, "is_meeting": false
        }),
    );
    assert_stage(
        &StageToDaemon::CancelAppointment { id: 2 },
        json!({"type": "cancel_appointment", "id": 2}),
    );
    assert_stage(&StageToDaemon::EndMeeting, json!({"type": "end_meeting"}));
    assert_stage(
        &StageToDaemon::StartPomodoro {
            goal: "Steuer".into(),
        },
        json!({"type": "start_pomodoro", "goal": "Steuer"}),
    );
}

#[test]
fn music_and_ball() {
    assert_daemon(
        &DaemonToStage::Music {
            beat: Some(MusicBeat {
                period_ms: 500,
                next_ms: 120,
            }),
        },
        json!({"type": "music", "beat": {"period_ms": 500, "next_ms": 120}}),
    );
    assert_daemon(
        &DaemonToStage::Music { beat: None },
        json!({"type": "music"}),
    );
    assert_daemon(&DaemonToStage::LowerLeg, json!({"type": "lower_leg"}));
    for (state, name) in [
        (OneLeg::Stands, "stands"),
        (OneLeg::Wobbles, "wobbles"),
        (OneLeg::Down, "down"),
        (OneLeg::Fell, "fell"),
    ] {
        assert_stage(
            &StageToDaemon::OnOneLeg { state },
            json!({"type": "on_one_leg", "state": name}),
        );
    }
    assert_daemon(
        &DaemonToStage::PlayBall { skill: 0.5 },
        json!({"type": "play_ball", "skill": 0.5}),
    );
    for (state, name) in [
        (BallState::Caught, "caught"),
        (BallState::Missed, "missed"),
        (BallState::Over, "over"),
    ] {
        assert_stage(
            &StageToDaemon::Ball { state },
            json!({"type": "ball", "state": name}),
        );
    }
}

#[test]
fn greetings() {
    for (how, name) in [
        (nudgeling_protocol::Greeting::Hug, "hug"),
        (nudgeling_protocol::Greeting::FistBump, "fist_bump"),
        (nudgeling_protocol::Greeting::HighFive, "high_five"),
    ] {
        let meet = ScreenPoint::new(700, 900);
        assert_daemon(
            &DaemonToStage::GreetFriend { how, meet },
            json!({"type": "greet_friend", "how": name, "meet": {"x": 700, "y": 900}}),
        );
    }
}

#[test]
fn throws_and_hands() {
    assert_daemon(&DaemonToStage::PlayHands, json!({"type": "play_hands"}));
    assert_daemon(
        &DaemonToStage::HandRound {
            user: Hand::Rock,
            buddy: Hand::Paper,
            count: vec!["a".into(), "b".into(), "c".into()],
            wins: [1, 2],
            is_last: true,
        },
        json!({
            "type": "hand_round", "user": "rock", "buddy": "paper",
            "count": ["a", "b", "c"], "wins": [1, 2], "is_last": true
        }),
    );
    assert_daemon(
        &DaemonToStage::TossCoin { heads: true },
        json!({"type": "toss_coin", "heads": true}),
    );
    assert_daemon(
        &DaemonToStage::RollDice {
            numbers: vec![2, 6],
        },
        json!({"type": "roll_dice", "numbers": [2, 6]}),
    );
    for (what, name) in [
        (Shown::Coin, "coin"),
        (Shown::Dice, "dice"),
        (Shown::Hands, "hands"),
        (Shown::HandsOver, "hands_over"),
    ] {
        assert_stage(
            &StageToDaemon::Shown { what },
            json!({"type": "shown", "what": name}),
        );
    }
}

#[test]
fn notepad_and_what_is_dropped() {
    assert_daemon(
        &DaemonToStage::Notepad {
            sheets: vec![SheetItem {
                id: 3,
                title: "Rede".into(),
            }],
            open: Some(OpenSheet {
                id: 3,
                revision: 12,
                text: "Rede\nLiebe Gäste".into(),
                edit: 2,
                edit_revision: 11,
            }),
            is_writing: true,
            can_undo: false,
            is_reading: true,
        },
        json!({
            "type": "notepad",
            "sheets": [{"id": 3, "title": "Rede"}],
            "open": {
                "id": 3, "revision": 12, "text": "Rede\nLiebe Gäste", "edit": 2,
                "edit_revision": 11
            },
            "is_writing": true,
            "can_undo": false,
            "is_reading": true
        }),
    );
    assert_daemon(&DaemonToStage::ShowNotepad, json!({"type": "show_notepad"}));
    assert_daemon(
        &DaemonToStage::ShowMenu {
            page: MenuPage::Diary,
        },
        json!({"type": "show_menu", "page": "diary"}),
    );
    assert_daemon(
        &DaemonToStage::DropOffered {
            name: "todo.txt".into(),
            can_look: true,
            can_read: true,
        },
        json!({"type": "drop_offered", "name": "todo.txt", "can_look": true, "can_read": true}),
    );
    assert_daemon(&DaemonToStage::DropSettled, json!({"type": "drop_settled"}));
    for (how, name) in [
        (DropUse::Look, "look"),
        (DropUse::Read, "read"),
        (DropUse::Note, "note"),
        (DropUse::Task, "task"),
        (DropUse::Nothing, "nothing"),
    ] {
        assert_stage(
            &StageToDaemon::UseDrop { how },
            json!({"type": "use_drop", "how": name}),
        );
    }
    assert_stage(
        &StageToDaemon::EditSheet {
            id: 3,
            revision: 12,
            edit: 4,
            text: "Rede".into(),
        },
        json!({"type": "edit_sheet", "id": 3, "revision": 12, "edit": 4, "text": "Rede"}),
    );
    assert_stage(
        &StageToDaemon::OpenSheet { id: None },
        json!({"type": "open_sheet"}),
    );
    assert_stage(
        &StageToDaemon::OpenSheet { id: Some(3) },
        json!({"type": "open_sheet", "id": 3}),
    );
    assert_stage(
        &StageToDaemon::DropSheet { id: 3 },
        json!({"type": "drop_sheet", "id": 3}),
    );
    for (wish, wire) in [
        (SheetWish::GoOn, json!({"kind": "go_on"})),
        (SheetWish::Improve, json!({"kind": "improve"})),
        (SheetWish::Shorten, json!({"kind": "shorten"})),
        (
            SheetWish::Tell {
                words: "Reime".into(),
            },
            json!({"kind": "tell", "words": "Reime"}),
        ),
    ] {
        assert_stage(
            &StageToDaemon::WorkOnSheet {
                id: 3,
                wish,
                part: Some(SheetPart { from: 0, to: 4 }),
            },
            json!({
                "type": "work_on_sheet", "id": 3, "wish": wire, "part": {"from": 0, "to": 4}
            }),
        );
    }
    assert_stage(
        &StageToDaemon::StopSheetWork,
        json!({"type": "stop_sheet_work"}),
    );
    assert_stage(
        &StageToDaemon::ReadSheet { id: 3, part: None },
        json!({"type": "read_sheet", "id": 3}),
    );
    assert_stage(&StageToDaemon::StopReading, json!({"type": "stop_reading"}));
    assert_stage(
        &StageToDaemon::UndoSheetWork { id: 3 },
        json!({"type": "undo_sheet_work", "id": 3}),
    );
}

#[test]
fn tasks_and_album() {
    assert_daemon(
        &DaemonToStage::Tasks {
            items: vec![TaskItem {
                id: 2,
                text: "Müll".into(),
            }],
        },
        json!({"type": "tasks", "items": [{"id": 2, "text": "Müll"}]}),
    );
    assert_stage(
        &StageToDaemon::AddTask {
            text: "Müll".into(),
        },
        json!({"type": "add_task", "text": "Müll"}),
    );
    assert_stage(
        &StageToDaemon::FinishTask { id: 2 },
        json!({"type": "finish_task", "id": 2}),
    );
    assert_stage(
        &StageToDaemon::DropTask { id: 2 },
        json!({"type": "drop_task", "id": 2}),
    );
    let first = |title: &str, day: Option<&str>| FirstItem {
        title: title.into(),
        day: day.map(Into::into),
        photo: day.map(|_| FirstPhoto {
            id: "danced".into(),
            path: "photos/danced.png".into(),
        }),
    };
    assert_daemon(
        &DaemonToStage::Album {
            skills: vec![SkillItem {
                name: "Angeln".into(),
                level: 2,
                progress: 0.5,
            }],
            catches: vec![CatchItem {
                name: "Stiefel".into(),
                count: 3,
            }],
            finds: vec![CatchItem {
                name: "Knopf".into(),
                count: 1,
            }],
            firsts: vec![first("Tanz", Some("1.2.2026")), first("Ball", None)],
            pages: vec![DiaryPage {
                id: "2026-02-01".into(),
                day: "1.2.2026".into(),
                text: "Schön war es.".into(),
                looks_back: true,
                photos: vec![DiaryPhoto {
                    id: "2026-02-01-ball".into(),
                    path: "photos/2026-02-01-ball.png".into(),
                    caption: "Beim Ballspielen".into(),
                }],
                doodles: vec![Doodle::Ball],
            }],
        },
        json!({
            "type": "album",
            "skills": [{"name": "Angeln", "level": 2, "progress": 0.5}],
            "catches": [{"name": "Stiefel", "count": 3}],
            "finds": [{"name": "Knopf", "count": 1}],
            "firsts": [{"title": "Tanz", "day": "1.2.2026",
                "photo": {"id": "danced", "path": "photos/danced.png"}}, {"title": "Ball"}],
            "pages": [{"id": "2026-02-01", "day": "1.2.2026", "text": "Schön war es.",
                "looks_back": true, "doodles": ["ball"], "photos": [{"id": "2026-02-01-ball",
                "path": "photos/2026-02-01-ball.png", "caption": "Beim Ballspielen"}]}]
        }),
    );
    assert_stage(
        &StageToDaemon::RemoveDiaryPage {
            id: "2026-02-01".into(),
        },
        json!({"type": "remove_diary_page", "id": "2026-02-01"}),
    );
    assert_stage(
        &StageToDaemon::ReadDiary { id: None },
        json!({"type": "read_diary"}),
    );
    assert_stage(
        &StageToDaemon::ReadDiary {
            id: Some("2026-02".into()),
        },
        json!({"type": "read_diary", "id": "2026-02"}),
    );
    assert_stage(
        &StageToDaemon::ReadDiaryAloud {
            id: "2026-02-01".into(),
        },
        json!({"type": "read_diary_aloud", "id": "2026-02-01"}),
    );
}

#[test]
fn in_its_hands_face_to_face() {
    for (thing, name) in [
        (CloseThing::Tea, "tea"),
        (CloseThing::Book, "book"),
        (CloseThing::Mirror, "mirror"),
    ] {
        assert_daemon(
            &DaemonToStage::HoldClose { thing: Some(thing) },
            json!({"type": "hold_close", "thing": name}),
        );
    }
    assert_daemon(
        &DaemonToStage::HoldClose { thing: None },
        json!({"type": "hold_close"}),
    );
}

#[test]
fn content_folders() {
    assert_daemon(
        &DaemonToStage::Packs {
            items: vec![PackItem {
                name: "carnival".into(),
                title: "Karneval".into(),
                author: "Ada".into(),
                license: "CC0".into(),
                lines: 3,
                dances: 1,
                things: 2,
                is_on: true,
                is_broken: false,
            }],
        },
        json!({"type": "packs", "items": [{"name": "carnival", "title": "Karneval", "author": "Ada",
            "license": "CC0", "lines": 3, "dances": 1, "things": 2, "is_on": true, "is_broken": false}]}),
    );
    assert_stage(
        &StageToDaemon::SwitchPack {
            name: "carnival".into(),
            on: false,
        },
        json!({"type": "switch_pack", "name": "carnival", "on": false}),
    );
    assert_stage(&StageToDaemon::ReadPacks, json!({"type": "read_packs"}));
}

#[test]
fn own_place() {
    assert_daemon(
        &DaemonToStage::Nook {
            pieces: vec![NookPiece {
                what: Keepsake::Rug,
                name: "ein Teppich".into(),
                is_there: false,
                needs: vec![NookNeed {
                    name: "ein Knopf".into(),
                    count: 3,
                    has: 1,
                }],
            }],
            is_settled: true,
        },
        json!({"type": "nook", "pieces": [{"what": "rug", "name": "ein Teppich", "is_there": false,
            "needs": [{"name": "ein Knopf", "count": 3, "has": 1}]}], "is_settled": true}),
    );
    assert_stage(
        &StageToDaemon::ArrangeNook {
            spot: 4,
            piece: Some(Keepsake::Rug),
        },
        json!({"type": "arrange_nook", "spot": 4, "piece": "rug"}),
    );
    assert_stage(
        &StageToDaemon::ArrangeNook {
            spot: 0,
            piece: None,
        },
        json!({"type": "arrange_nook", "spot": 0, "piece": null}),
    );
    assert_stage(
        &StageToDaemon::SettleNook { here: true },
        json!({"type": "settle_nook", "here": true}),
    );
    assert_stage(&StageToDaemon::VisitNook, json!({"type": "visit_nook"}));
}

#[test]
fn place_of_the_weather() {
    let place = |name: Option<&str>, problem| DaemonToStage::WeatherPlace {
        name: name.map(Into::into),
        is_located: false,
        can_locate: true,
        problem,
    };
    assert_daemon(
        &place(Some("Bern, Schweiz"), None),
        json!({"type": "weather_place", "name": "Bern, Schweiz", "is_located": false, "can_locate": true}),
    );
    assert_daemon(
        &DaemonToStage::WeatherPlace {
            name: None,
            is_located: true,
            can_locate: true,
            problem: None,
        },
        json!({"type": "weather_place", "is_located": true, "can_locate": true}),
    );
    assert_stage(
        &StageToDaemon::LocateWeather,
        json!({"type": "locate_weather"}),
    );
    for (problem, name) in [
        (WeatherProblem::NotFound, "not_found"),
        (WeatherProblem::Unreachable, "unreachable"),
        (WeatherProblem::NotLocated, "not_located"),
    ] {
        assert_daemon(
            &place(None, Some(problem)),
            json!({"type": "weather_place", "is_located": false, "can_locate": true, "problem": name}),
        );
    }
    assert_stage(
        &StageToDaemon::SetWeatherPlace {
            name: "Bern".into(),
        },
        json!({"type": "set_weather_place", "name": "Bern"}),
    );
}

#[test]
fn putting_the_figure_away() {
    assert_stage(
        &StageToDaemon::PutBehind { behind: true },
        json!({"type": "put_behind", "behind": true}),
    );
    assert_stage(&StageToDaemon::HideAway, json!({"type": "hide_away"}));
}

#[test]
fn playing_charades() {
    assert_daemon(
        &DaemonToStage::Charades {
            choices: vec!["Waving".into(), "Reading".into()],
            wrong: vec![1],
            round: 2,
            rounds: 5,
            score: 1,
        },
        json!({"type": "charades", "choices": ["Waving", "Reading"], "wrong": [1],
               "round": 2, "rounds": 5, "score": 1}),
    );
    assert_daemon(
        &DaemonToStage::CharadesOver,
        json!({"type": "charades_over"}),
    );
    for (pick, json) in [
        (
            CharadesPick::Choice { index: 3 },
            json!({"kind": "choice", "index": 3}),
        ),
        (CharadesPick::Hint, json!({"kind": "hint"})),
        (CharadesPick::Stop, json!({"kind": "stop"})),
    ] {
        assert_stage(
            &StageToDaemon::Charades { pick },
            json!({"type": "charades", "pick": json}),
        );
    }
}

#[test]
fn doing_things_together() {
    for (what, json) in [
        (Together::Ball, json!({"kind": "ball"})),
        (Together::Invite, json!({"kind": "invite"})),
        (
            Together::Cards {
                game: CardGame::MauMau,
            },
            json!({"kind": "cards", "game": "mau_mau"}),
        ),
        (
            Together::Cards {
                game: CardGame::Blackjack,
            },
            json!({"kind": "cards", "game": "blackjack"}),
        ),
        (
            Together::Cards {
                game: CardGame::Colors,
            },
            json!({"kind": "cards", "game": "colors"}),
        ),
        (
            Together::Timer { minutes: 10 },
            json!({"kind": "timer", "minutes": 10}),
        ),
        (
            Together::CancelAlarm { id: 3 },
            json!({"kind": "cancel_alarm", "id": 3}),
        ),
        (
            Together::Pomodoro { on: true },
            json!({"kind": "pomodoro", "on": true}),
        ),
        (
            Together::ShowHand {
                hand: Hand::Scissors,
            },
            json!({"kind": "show_hand", "hand": "scissors"}),
        ),
        (Together::Hands, json!({"kind": "hands"})),
        (Together::Coin, json!({"kind": "coin"})),
        (Together::Dice, json!({"kind": "dice"})),
        (Together::GuessNumber, json!({"kind": "guess_number"})),
        (Together::Charades, json!({"kind": "charades"})),
        (Together::Dance, json!({"kind": "dance"})),
        (
            Together::Activity {
                activity: Activity::Tea,
            },
            json!({"kind": "activity", "activity": "tea"}),
        ),
    ] {
        assert_stage(
            &StageToDaemon::DoTogether { what },
            json!({"type": "do_together", "what": json}),
        );
    }
}

#[test]
fn languages_are_written_as_codes() {
    for language in Language::ALL {
        assert_eq!(
            serde_json::to_value(language).expect("json"),
            json!(language.code())
        );
        assert_eq!(Language::from_code(language.code()), Some(language));
    }
    assert_eq!(Language::from_code("en-US"), Some(Language::En));
    assert_eq!(Language::from_code("nl"), None);
}

#[test]
fn voice_status() {
    for (state, name) in [
        (VoiceState::Off, "off"),
        (VoiceState::Loading, "loading"),
        (VoiceState::Ready, "ready"),
        (VoiceState::Failed, "failed"),
        (VoiceState::Resting, "resting"),
    ] {
        assert_daemon(
            &DaemonToStage::VoiceStatus {
                state,
                can_listen: true,
                thinks: false,
                problem: None,
            },
            json!({"type": "voice_status", "state": name, "can_listen": true, "thinks": false}),
        );
    }
    for (problem, name) in [
        (VoiceProblem::NoSpeakers, "no_speakers"),
        (VoiceProblem::LittleMemory, "little_memory"),
    ] {
        assert_daemon(
            &DaemonToStage::VoiceStatus {
                state: VoiceState::Ready,
                can_listen: true,
                thinks: true,
                problem: Some(problem),
            },
            json!({
                "type": "voice_status", "state": "ready", "can_listen": true, "thinks": true,
                "problem": name
            }),
        );
    }
    let old: DaemonToStage = serde_json::from_value(
        json!({"type": "voice_status", "state": "ready", "can_listen": true}),
    )
    .expect("without the newer field");
    assert!(matches!(
        old,
        DaemonToStage::VoiceStatus { thinks: true, .. }
    ));
}

#[test]
fn talks() {
    assert_daemon(
        &DaemonToStage::Talks {
            items: vec![TalkItem {
                id: 7,
                when: "21.12.2026, 18:04".into(),
                user: "Hallo".into(),
                buddy: "Hallo du!".into(),
            }],
        },
        json!({"type": "talks", "items": [
            {"id": 7, "when": "21.12.2026, 18:04", "user": "Hallo", "buddy": "Hallo du!"}
        ]}),
    );
    assert_stage(
        &StageToDaemon::RequestTalks,
        json!({"type": "request_talks"}),
    );
    assert_stage(
        &StageToDaemon::ForgetTalks { id: Some(7) },
        json!({"type": "forget_talks", "id": 7}),
    );
    assert_stage(
        &StageToDaemon::ForgetTalks { id: None },
        json!({"type": "forget_talks"}),
    );
}

#[test]
fn memories() {
    assert_daemon(
        &DaemonToStage::Memories {
            items: vec![MemoryItem {
                id: 7,
                text: "mag Tee".into(),
            }],
        },
        json!({"type": "memories", "items": [{"id": 7, "text": "mag Tee"}]}),
    );
    assert_stage(
        &StageToDaemon::RequestMemories,
        json!({"type": "request_memories"}),
    );
    assert_stage(
        &StageToDaemon::ForgetMemory { id: 7 },
        json!({"type": "forget_memory", "id": 7}),
    );
}

#[test]
fn sitting_on_windows() {
    let (window, seat) = (WindowId(4242), ScreenPoint::new(640, 300));
    assert_daemon(
        &DaemonToStage::SitOnWindow {
            window,
            seat,
            lies: false,
            ladder: None,
        },
        json!({"type": "sit_on_window", "window": 4242, "seat": {"x": 640, "y": 300}}),
    );
    assert_daemon(
        &DaemonToStage::SeatMoved { window, seat },
        json!({"type": "seat_moved", "window": 4242, "seat": {"x": 640, "y": 300}}),
    );
    assert_daemon(
        &DaemonToStage::LeaveSeat {
            window,
            window_gone: false,
            stumbles: false,
        },
        json!({"type": "leave_seat", "window": 4242}),
    );
    assert_daemon(
        &DaemonToStage::LeaveSeat {
            window,
            window_gone: true,
            stumbles: false,
        },
        json!({"type": "leave_seat", "window": 4242, "window_gone": true}),
    );
    assert_daemon(
        &DaemonToStage::LeaveSeat {
            window,
            window_gone: true,
            stumbles: true,
        },
        json!({"type": "leave_seat", "window": 4242, "window_gone": true, "stumbles": true}),
    );
    assert_daemon(
        &DaemonToStage::SqueezeBetween {
            left: -20,
            right: 130,
        },
        json!({"type": "squeeze_between", "left": -20, "right": 130}),
    );
    assert_daemon(
        &DaemonToStage::ShoveAside {
            edge: 640,
            to: HorizontalDirection::Right,
        },
        json!({"type": "shove_aside", "edge": 640, "to": "right"}),
    );
    assert_daemon(&DaemonToStage::SqueezeEnds, json!({"type": "squeeze_ends"}));
    assert_daemon(
        &DaemonToStage::SitOnWindow {
            window,
            seat,
            lies: true,
            ladder: None,
        },
        json!({"type": "sit_on_window", "window": 4242, "seat": {"x": 640, "y": 300}, "lies": true}),
    );
    let edge = ScreenPoint::new(900, 300);
    assert_daemon(
        &DaemonToStage::SitOnWindow {
            window,
            seat,
            lies: false,
            ladder: Some(LadderPlace { edge, height: 500 }),
        },
        json!({"type": "sit_on_window", "window": 4242, "seat": {"x": 640, "y": 300},
            "ladder": {"edge": {"x": 900, "y": 300}, "height": 500}}),
    );
    assert_daemon(
        &DaemonToStage::LieOnFloor {
            at: ScreenPoint { x: 640, y: 1040 },
            pose: FloorPose::Belly,
        },
        json!({"type": "lie_on_floor", "at": {"x": 640, "y": 1040}}),
    );
    for (pose, name) in [
        (FloorPose::Back, "back"),
        (FloorPose::Front, "front"),
        (FloorPose::Side, "side"),
        (FloorPose::SideAway, "side_away"),
        (FloorPose::Meditation, "meditation"),
        (FloorPose::Yoga, "yoga"),
    ] {
        assert_daemon(
            &DaemonToStage::LieOnFloor { at: seat, pose },
            json!({"type": "lie_on_floor", "at": {"x": 640, "y": 300}, "pose": name}),
        );
    }
    for (sits, wire) in [
        (
            false,
            json!({"type": "lean_on_window", "window": 4242, "at": {"x": 640, "y": 300}, "side": "left"}),
        ),
        (
            true,
            json!({"type": "lean_on_window", "window": 4242, "at": {"x": 640, "y": 300}, "side": "left", "sits": true}),
        ),
    ] {
        assert_daemon(
            &DaemonToStage::LeanOnWindow {
                window,
                at: seat,
                side: HorizontalDirection::Left,
                sits,
            },
            wire,
        );
    }
    assert_daemon(
        &DaemonToStage::SetLight { evening: 0.5 },
        json!({"type": "set_light", "evening": 0.5}),
    );
    assert_daemon(
        &DaemonToStage::PlayWithIcon {
            side: 1,
            pixels: vec![0xFF00_0001],
            at: seat,
            bin: None,
        },
        json!({"type": "play_with_icon", "side": 1, "pixels": [4_278_190_081_u32], "at": {"x": 640, "y": 300}}),
    );
    assert_daemon(
        &DaemonToStage::PeekOverWindow {
            window,
            rect: ScreenRect::new(600, 300, 800, 500),
            spot: seat,
        },
        json!({
            "type": "peek_over_window", "window": 4242, "spot": {"x": 640, "y": 300},
            "rect": {"x": 600, "y": 300, "width": 800, "height": 500}
        }),
    );
}

#[test]
fn avatar_clicked() {
    assert_stage(
        &StageToDaemon::AvatarClicked {
            button: MouseButton::Left,
            position: ScreenPoint::new(1, 2),
        },
        json!({"type": "avatar_clicked", "button": "left", "position": {"x": 1, "y": 2}}),
    );
}

#[test]
fn user_text() {
    assert_stage(
        &StageToDaemon::UserText {
            text: "schieb das Fenster".into(),
        },
        json!({"type": "user_text", "text": "schieb das Fenster"}),
    );
}

#[test]
fn shows_what_it_found() {
    for (find, name) in Find::ALL.into_iter().zip([
        "button", "acorn", "feather", "pebble", "marble", "snail", "clip", "leaf", "clover",
        "coin", "gem", "star",
    ]) {
        assert_daemon(
            &DaemonToStage::ShowFind { find },
            json!({"type": "show_find", "find": name}),
        );
    }
}

#[test]
fn play_gesture_and_bubble() {
    for (gesture, name) in [
        (Gesture::Wave, "wave"),
        (Gesture::Stretch, "stretch"),
        (Gesture::Cheer, "cheer"),
        (Gesture::Flinch, "flinch"),
        (Gesture::Sulk, "sulk"),
        (Gesture::Nuzzle, "nuzzle"),
        (Gesture::Yawn, "yawn"),
        (Gesture::RubEyes, "rub_eyes"),
        (Gesture::Bow, "bow"),
        (Gesture::Heart, "heart"),
        (Gesture::Think, "think"),
        (Gesture::Sigh, "sigh"),
        (Gesture::Dance, "dance"),
        (Gesture::Rock, "rock"),
        (Gesture::Paper, "paper"),
        (Gesture::Scissors, "scissors"),
        (Gesture::RaiseRightArm, "raise_right_arm"),
        (Gesture::RaiseLeftArm, "raise_left_arm"),
        (Gesture::RaiseArms, "raise_arms"),
        (Gesture::PointLeft, "point_left"),
        (Gesture::PointRight, "point_right"),
        (Gesture::Nod, "nod"),
        (Gesture::ShakeHead, "shake_head"),
        (Gesture::Clap, "clap"),
        (Gesture::Shrug, "shrug"),
        (Gesture::Crouch, "crouch"),
        (Gesture::Jump, "jump"),
        (Gesture::TurnAround, "turn_around"),
        (Gesture::PushAway, "push_away"),
        (Gesture::FlingAway, "fling_away"),
        (Gesture::Shiver, "shiver"),
        (Gesture::Fan, "fan"),
        (Gesture::Shelter, "shelter"),
        (Gesture::RaiseRightLeg, "raise_right_leg"),
        (Gesture::RaiseLeftLeg, "raise_left_leg"),
        (Gesture::PushUps, "push_ups"),
        (Gesture::ShowBack, "show_back"),
        (Gesture::FaceUser, "face_user"),
        (Gesture::TurnLeft, "turn_left"),
        (Gesture::TurnRight, "turn_right"),
        (Gesture::TiltHeadLeft, "tilt_head_left"),
        (Gesture::TiltHeadRight, "tilt_head_right"),
        (Gesture::LookUp, "look_up"),
        (Gesture::LookDown, "look_down"),
        (Gesture::LookLeft, "look_left"),
        (Gesture::LookRight, "look_right"),
        (Gesture::CircleHead, "circle_head"),
        (Gesture::SwayHips, "sway_hips"),
        (Gesture::CircleHips, "circle_hips"),
        (Gesture::CircleShoulders, "circle_shoulders"),
        (Gesture::BendSideways, "bend_sideways"),
        (Gesture::TouchToes, "touch_toes"),
        (Gesture::WiggleFingers, "wiggle_fingers"),
        (Gesture::Kick, "kick"),
        (Gesture::PullLeftFoot, "pull_left_foot"),
        (Gesture::PullRightFoot, "pull_right_foot"),
        (Gesture::Pirouette, "pirouette"),
        (Gesture::Backflip, "backflip"),
        (Gesture::Frontflip, "frontflip"),
        (Gesture::Handstand, "handstand"),
        (Gesture::HandstandFront, "handstand_front"),
        (Gesture::HandstandSide, "handstand_side"),
        (Gesture::Cartwheel, "cartwheel"),
        (Gesture::TouchNose, "touch_nose"),
        (Gesture::FingerToLips, "finger_to_lips"),
        (Gesture::TouchCheeks, "touch_cheeks"),
        (Gesture::TouchEars, "touch_ears"),
        (Gesture::CoverEyes, "cover_eyes"),
        (Gesture::TouchHead, "touch_head"),
        (Gesture::TouchBelly, "touch_belly"),
        (Gesture::TouchShoulders, "touch_shoulders"),
        (Gesture::TouchKnees, "touch_knees"),
        (Gesture::TouchArm, "touch_arm"),
        (Gesture::TouchHands, "touch_hands"),
        (Gesture::TouchNeck, "touch_neck"),
        (Gesture::TouchThighs, "touch_thighs"),
        (Gesture::RubBottom, "rub_bottom"),
        (Gesture::HandsOnHips, "hands_on_hips"),
        (Gesture::ThumbsUp, "thumbs_up"),
        (Gesture::Victory, "victory"),
        (Gesture::CheckTime, "check_time"),
        (Gesture::DrinkWater, "drink_water"),
        (Gesture::LookAfar, "look_afar"),
        (Gesture::BrushHair, "brush_hair"),
        (Gesture::RestChin, "rest_chin"),
        (Gesture::KnockGlass, "knock_glass"),
        (Gesture::BreatheGlass, "breathe_glass"),
        (Gesture::StickOutTongue, "stick_out_tongue"),
        (Gesture::PullEyelid, "pull_eyelid"),
        (Gesture::MakeFace, "make_face"),
        (Gesture::RollEyes, "roll_eyes"),
        (Gesture::Facepalm, "facepalm"),
        (Gesture::NobleLaugh, "noble_laugh"),
        (Gesture::PokeFingers, "poke_fingers"),
    ] {
        assert_daemon(
            &DaemonToStage::PlayGesture { gesture },
            json!({"type": "play_gesture", "gesture": name}),
        );
    }
    for (attention, name) in Attention::ALL
        .into_iter()
        .zip(["free", "listens", "pauses", "thinks"])
    {
        assert_daemon(
            &DaemonToStage::SetAttention { attention },
            json!({"type": "set_attention", "attention": name}),
        );
    }
    for (kind, name) in BeatKind::ALL
        .into_iter()
        .zip(["stress", "open", "shrug", "yes", "no", "me", "you", "ask"])
    {
        assert_daemon(
            &DaemonToStage::SpeechBeats {
                utterance_id: 7,
                beats: vec![SpeechBeat {
                    at_ms: 420,
                    kind,
                    strength: 0.5,
                }],
            },
            json!({"type": "speech_beats", "utterance_id": 7,
                "beats": [{"at_ms": 420, "kind": name, "strength": 0.5}]}),
        );
    }
    for (posture, name) in
        Posture::ALL
            .into_iter()
            .zip(["natural", "sulky", "confident", "proud", "tender", "shy"])
    {
        assert_daemon(
            &DaemonToStage::SetPosture { posture },
            json!({"type": "set_posture", "posture": name}),
        );
    }
    for (expression, name) in [
        (Expression::Doubt, "doubt"),
        (Expression::Smirk, "smirk"),
        (Expression::Squint, "squint"),
        (Expression::Sparkle, "sparkle"),
        (Expression::Love, "love"),
        (Expression::Dizzy, "dizzy"),
        (Expression::Pout, "pout"),
        (Expression::Weep, "weep"),
        (Expression::Gloom, "gloom"),
    ] {
        assert_daemon(
            &DaemonToStage::SetExpression {
                expression,
                weight: 0.5,
                fade_ms: 200,
            },
            json!({"type": "set_expression", "expression": name, "weight": 0.5, "fade_ms": 200}),
        );
    }
    assert_daemon(
        &DaemonToStage::ShowBubble {
            text: "Hallo!".into(),
            duration_ms: 4000,
        },
        json!({"type": "show_bubble", "text": "Hallo!", "duration_ms": 4000}),
    );
    assert_daemon(
        &DaemonToStage::Keepsakes {
            items: vec![
                Some(Keepsake::Cushion),
                None,
                Some(Keepsake::Shell),
                Some(Keepsake::Oak),
                Some(Keepsake::Rug),
            ],
            spot: Some(ScreenPoint::new(400, 1080)),
        },
        json!({"type": "keepsakes", "items": ["cushion", null, "shell", "oak", "rug"],
            "spot": {"x": 400, "y": 1080}}),
    );
    for (look, name) in [
        (NoteLook::PaperPlane, "paper_plane"),
        (NoteLook::Sign, "sign"),
    ] {
        assert_daemon(
            &DaemonToStage::ShowNote {
                text: "Tee!".into(),
                duration_ms: 20_000,
                look,
            },
            json!({"type": "show_note", "text": "Tee!", "duration_ms": 20_000, "look": name}),
        );
    }
}

#[test]
fn show_sources() {
    assert_daemon(
        &DaemonToStage::ShowSources {
            queries: vec!["Ada Bern".into()],
            pages: vec![WebPage {
                title: "Ada".into(),
                url: "https://example.org/ada".into(),
            }],
            duration_ms: 15_000,
            problem: None,
        },
        json!({
            "type": "show_sources",
            "queries": ["Ada Bern"],
            "pages": [{"title": "Ada", "url": "https://example.org/ada"}],
            "duration_ms": 15_000
        }),
    );
}

#[test]
fn search_access() {
    for (problem, name) in [
        (SearchProblem::UsedUp, "used_up"),
        (SearchProblem::KeyRejected, "key_rejected"),
        (SearchProblem::NoCredit, "no_credit"),
        (SearchProblem::KeyNotStored, "key_not_stored"),
    ] {
        assert_daemon(
            &DaemonToStage::SearchAccess {
                has_key: true,
                problem: Some(problem),
            },
            json!({"type": "search_access", "has_key": true, "problem": name}),
        );
    }
    assert_daemon(
        &DaemonToStage::SearchAccess {
            has_key: false,
            problem: None,
        },
        json!({"type": "search_access", "has_key": false}),
    );
    let message = StageToDaemon::SetSearchKey {
        key: Secret("not-a-real-key".into()),
    };
    assert_stage(
        &message,
        json!({"type": "set_search_key", "key": "not-a-real-key"}),
    );
    assert!(!format!("{message:?}").contains("real"));
}

#[test]
fn only_ordinary_websites_can_be_opened() {
    let host = |url: &str| {
        let page = WebPage {
            title: String::new(),
            url: url.into(),
        };
        page.host().map(str::to_owned)
    };
    assert_eq!(
        host("https://www.example.org/a?b=c,d#e").as_deref(),
        Some("example.org")
    );
    assert_eq!(
        host("http://xn--bcher-kva.de").as_deref(),
        Some("xn--bcher-kva.de")
    );
    let long = format!("https://example.org/{}", "a".repeat(3000));
    for bad in [
        "",
        "example.org",
        "file:///C:/Windows/System32/calc.exe",
        "javascript:alert(1)",
        "ms-settings:privacy",
        "HTTPS://example.org",
        "https://",
        "https://localhost/a",
        "http://192.168.1.1/reset",
        "http://[::1]/",
        "http://printer.local/",
        "http://router/",
        "https://example.org:8080/",
        "https://bank.example@evil.example/",
        "https://example.org\\@evil.example/",
        "https://exämple.org/",
        "https://example.org/a b",
        "https://example.org/\"&calc",
        "https://example.org/\ncalc",
        &long,
    ] {
        assert_eq!(host(bad), None, "{bad}");
    }
}

#[test]
fn bond() {
    assert_daemon(
        &DaemonToStage::Bond {
            title: "Freunde".into(),
            days: 12,
            progress: 0.5,
        },
        json!({"type": "bond", "title": "Freunde", "days": 12, "progress": 0.5}),
    );
}

#[test]
fn exploring_a_window() {
    let (window, seat) = (WindowId(7), ScreenPoint::new(640, 300));
    assert_daemon(
        &DaemonToStage::ExploreWindow {
            window,
            seat,
            height: 0,
            edge: None,
            descent: None,
            thought: None,
        },
        json!({"type": "explore_window", "window": 7, "seat": {"x": 640, "y": 300}, "height": 0}),
    );
    for (descent, name) in [
        (Descent::Jump, "jump"),
        (Descent::Climb, "climb"),
        (Descent::Rope, "rope"),
    ] {
        assert_daemon(
            &DaemonToStage::ExploreWindow {
                window,
                seat,
                height: 500,
                edge: Some(ScreenPoint::new(900, 300)),
                descent: Some(descent),
                thought: Some("Hm …".into()),
            },
            json!({
                "type": "explore_window", "window": 7, "seat": {"x": 640, "y": 300},
                "edge": {"x": 900, "y": 300}, "height": 500, "descent": name, "thought": "Hm …"
            }),
        );
    }
}

#[test]
fn comes_face_to_face() {
    for on in [true, false] {
        assert_daemon(
            &DaemonToStage::ComeClose { on },
            json!({"type": "come_close", "on": on}),
        );
    }
    assert!(Gesture::Nod.shows_close() && !Gesture::Kick.shows_close());
}

#[test]
fn a_shared_seat_is_dragged() {
    assert_stage(
        &StageToDaemon::SeatDragged { by: -12 },
        json!({"type": "seat_dragged", "by": -12}),
    );
    assert_daemon(
        &DaemonToStage::MoveSeat { by: -12 },
        json!({"type": "move_seat", "by": -12}),
    );
}

#[test]
fn let_go_in_the_air() {
    assert_stage(
        &StageToDaemon::AvatarLetGo {
            seat: ScreenPoint::new(-300, 420),
        },
        json!({"type": "avatar_let_go", "seat": {"x": -300, "y": 420}}),
    );
}

#[test]
fn it_went_out() {
    assert_stage(&StageToDaemon::Left, json!({"type": "left"}));
}

#[test]
fn hide_and_seek() {
    for (state, s) in [
        (HideState::Counting, "counting"),
        (HideState::Found, "found"),
        (HideState::NotFound, "not_found"),
    ] {
        assert_stage(
            &StageToDaemon::HideAndSeek { state },
            json!({"type": "hide_and_seek", "state": s}),
        );
    }
}

#[test]
fn games_and_handstands() {
    for (game, name) in [
        (StageGame::HideAndSeek, "hide_and_seek"),
        (StageGame::TicTacToe, "tic_tac_toe"),
        (StageGame::FourInARow, "four_in_a_row"),
    ] {
        assert_daemon(
            &DaemonToStage::StartGame { game },
            json!({"type": "start_game", "game": name}),
        );
    }
    for (state, name) in [
        (HandstandState::Up, "up"),
        (HandstandState::Failed, "failed"),
        (HandstandState::Fell, "fell"),
        (HandstandState::Down, "down"),
    ] {
        assert_stage(
            &StageToDaemon::OnHandstand { state, held_s: 2.5 },
            json!({"type": "on_handstand", "state": name, "held_s": 2.5}),
        );
    }
    assert_daemon(
        &DaemonToStage::Fitness { skill: 0.5 },
        json!({"type": "fitness", "skill": 0.5}),
    );
    assert_stage(
        &StageToDaemon::OnOutOfBreath,
        json!({"type": "on_out_of_breath"}),
    );
}

#[test]
fn board_and_ball_of_friends() {
    let board = FriendBoard {
        game: StageGame::FourInARow,
        at: ScreenPoint::new(700, 800),
        cell_px: 24,
        moves: vec![3, 3, 4],
        first: FriendSide::Guest,
        is_new: true,
    };
    assert_daemon(
        &DaemonToStage::FriendBoard { board: Some(board) },
        json!({"type": "friend_board", "board": {
            "game": "four_in_a_row", "at": {"x": 700, "y": 800}, "cell_px": 24,
            "moves": [3, 3, 4], "first": "guest", "is_new": true}}),
    );
    assert_daemon(
        &DaemonToStage::FriendBoard { board: None },
        json!({"type": "friend_board", "board": null}),
    );
    for (role, name) in [
        (BallRole::Throws, "throws"),
        (BallRole::Catches, "catches"),
        (BallRole::Misses, "misses"),
    ] {
        let throw = BallThrow {
            role,
            from: ScreenPoint::new(700, 800),
            to: ScreenPoint::new(300, 790),
            floor_y: 1000,
            radius_px: 18,
            is_caught: true,
        };
        assert_daemon(
            &DaemonToStage::FriendBall { throw: Some(throw) },
            json!({"type": "friend_ball", "throw": {
                "role": name, "from": {"x": 700, "y": 800}, "to": {"x": 300, "y": 790},
                "floor_y": 1000, "radius_px": 18, "is_caught": true}}),
        );
    }
}

#[test]
fn board_move() {
    for (moment, name) in [
        (BoardMoment::Plain, "plain"),
        (BoardMoment::Threatens, "threatens"),
        (BoardMoment::Traps, "traps"),
        (BoardMoment::Blocks, "blocks"),
        (BoardMoment::Overlooks, "overlooks"),
    ] {
        assert_stage(
            &StageToDaemon::BoardMove {
                moment,
                by_user: true,
            },
            json!({"type": "board_move", "moment": name, "by_user": true}),
        );
    }
}

#[test]
fn board_game() {
    for (result, r) in [
        (BoardResult::UserWon, "user_won"),
        (BoardResult::AvatarWon, "avatar_won"),
        (BoardResult::Draw, "draw"),
    ] {
        assert_stage(
            &StageToDaemon::BoardGame { result },
            json!({"type": "board_game", "result": r}),
        );
    }
}

#[test]
fn choice_of_the_avatar() {
    assert_stage(
        &StageToDaemon::AvatarChosen {
            file: "mira.vrm".into(),
        },
        json!({"type": "avatar_chosen", "file": "mira.vrm"}),
    );
    assert_daemon(
        &DaemonToStage::Avatar {
            file: "mira.vrm".into(),
        },
        json!({"type": "avatar", "file": "mira.vrm"}),
    );
}

#[test]
fn quit_requested() {
    assert_stage(
        &StageToDaemon::QuitRequested,
        json!({"type": "quit_requested"}),
    );
}

#[test]
fn dances_and_updates() {
    assert_stage(
        &StageToDaemon::LookForUpdates,
        json!({"type": "look_for_updates"}),
    );
    assert_daemon(
        &DaemonToStage::Dances {
            files: vec!["/data/packs/more/dances/polka.vrma".into()],
        },
        json!({"type": "dances", "files": ["/data/packs/more/dances/polka.vrma"]}),
    );
}

#[test]
fn figures_from_the_internet() {
    assert_stage(
        &StageToDaemon::RequestOnlineFigures,
        json!({"type": "request_online_figures"}),
    );
    assert_stage(
        &StageToDaemon::LoadFigure {
            id: "vrm-mia".into(),
        },
        json!({"type": "load_figure", "id": "vrm-mia"}),
    );
    let figure = |is_fan_made| OnlineFigure {
        id: "vrm-mia".into(),
        title: "Mia".into(),
        megabytes: 15,
        is_fan_made,
    };
    assert_daemon(
        &DaemonToStage::OnlineFigures {
            items: vec![figure(false), figure(true)],
            failed: false,
        },
        json!({"type": "online_figures", "items": [
            {"id": "vrm-mia", "title": "Mia", "megabytes": 15},
            {"id": "vrm-mia", "title": "Mia", "megabytes": 15, "is_fan_made": true},
        ]}),
    );
    assert_daemon(
        &DaemonToStage::OnlineFigures {
            items: vec![],
            failed: true,
        },
        json!({"type": "online_figures", "items": [], "failed": true}),
    );
}

#[test]
fn things_from_content_folders() {
    assert_daemon(
        &DaemonToStage::Things {
            items: vec![Thing {
                name: "carnival/nose".into(),
                title: "Clown's nose".into(),
                file: "/data/packs/carnival/things/nose.glb".into(),
                place: WornAt::Eyes,
            }],
            worn: Some("carnival/nose".into()),
        },
        json!({
            "type": "things", "worn": "carnival/nose",
            "items": [{
                "name": "carnival/nose", "title": "Clown's nose",
                "file": "/data/packs/carnival/things/nose.glb", "place": "eyes"
            }]
        }),
    );
    assert_stage(
        &StageToDaemon::WearThing {
            name: "carnival/nose".into(),
        },
        json!({"type": "wear_thing", "name": "carnival/nose"}),
    );
}

#[test]
fn peek_from_corner() {
    assert_daemon(
        &DaemonToStage::PeekFromCorner,
        json!({"type": "peek_from_corner"}),
    );
}

#[test]
fn visitors() {
    assert_daemon(
        &DaemonToStage::StandAtDoor,
        json!({"type": "stand_at_door"}),
    );
    assert_daemon(&DaemonToStage::Leave, json!({"type": "leave"}));
    assert_stage(
        &StageToDaemon::Hello {
            protocol_version: 2,
            token: String::new(),
            stage_version: "0.1.0".into(),
            process_id: 1234,
            overlay_rect: ScreenRect::new(0, 0, 1920, 1080),
            screens: vec![],
            guest: true,
        },
        json!({
            "type": "hello", "protocol_version": 2, "stage_version": "0.1.0", "process_id": 1234,
            "overlay_rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}, "guest": true
        }),
    );
}

#[test]
fn avatar_fed() {
    for (food, name) in [
        (Food::Apple, "apple"),
        (Food::Cake, "cake"),
        (Food::Onigiri, "onigiri"),
        (Food::Tea, "tea"),
    ] {
        assert_stage(
            &StageToDaemon::AvatarFed { food },
            json!({"type": "avatar_fed", "food": name}),
        );
        assert_stage(
            &StageToDaemon::FoodOffered { food },
            json!({"type": "food_offered", "food": name}),
        );
        assert_stage(
            &StageToDaemon::FoodHeld { food },
            json!({"type": "food_held", "food": name}),
        );
        assert_daemon(
            &DaemonToStage::WantsFood { food },
            json!({"type": "wants_food", "food": name}),
        );
        assert_daemon(
            &DaemonToStage::TakeFood { food },
            json!({"type": "take_food", "food": name}),
        );
    }
}

#[test]
fn avatar_touched_and_carried() {
    for (touch, zone, t, z) in [
        (TouchKind::Stroke, TouchZone::Head, "stroke", "head"),
        (TouchKind::Tap, TouchZone::Body, "tap", "body"),
        (TouchKind::Stroke, TouchZone::Private, "stroke", "private"),
    ] {
        assert_stage(
            &StageToDaemon::AvatarTouched {
                touch,
                zone,
                is_left: false,
            },
            json!({"type": "avatar_touched", "touch": t, "zone": z}),
        );
    }
    for (state, drop_px, s) in [
        (CarryState::PickedUp, 0, "picked_up"),
        (CarryState::Landed, 640, "landed"),
    ] {
        assert_stage(
            &StageToDaemon::AvatarCarried { state, drop_px },
            json!({"type": "avatar_carried", "state": s, "drop_px": drop_px}),
        );
    }
}

#[test]
fn unknown_type_is_rejected() {
    let err = serde_json::from_value::<StageToDaemon>(json!({"type": "nope"}));
    assert!(err.is_err());
}

#[test]
fn wardrobe() {
    let parts = || std::collections::BTreeMap::from([("part:wings".to_owned(), false)]);
    assert_daemon(
        &DaemonToStage::Wardrobes {
            figures: [("mira.glb".to_owned(), parts())].into(),
        },
        json!({"type": "wardrobes", "figures": {"mira.glb": {"part:wings": false}}}),
    );
    assert_stage(
        &StageToDaemon::WardrobeChanged {
            figure: "mira.glb".into(),
            parts: parts(),
        },
        json!({"type": "wardrobe_changed", "figure": "mira.glb", "parts": {"part:wings": false}}),
    );
    let at = nudgeling_protocol::ScreenPoint::new(300, 1040);
    assert_daemon(
        &DaemonToStage::ShoePlaces {
            figures: [("mira.glb".to_owned(), at)].into(),
        },
        json!({"type": "shoe_places", "figures": {"mira.glb": {"x": 300, "y": 1040}}}),
    );
    assert_stage(
        &StageToDaemon::ShoesPlaced {
            figure: "mira.glb".into(),
            at: Some(at),
        },
        json!({"type": "shoes_placed", "figure": "mira.glb", "at": {"x": 300, "y": 1040}}),
    );
    assert_stage(
        &StageToDaemon::ShoesPlaced {
            figure: "mira.glb".into(),
            at: None,
        },
        json!({"type": "shoes_placed", "figure": "mira.glb"}),
    );
    assert_daemon(
        &DaemonToStage::SwitchGarment {
            id: "part:wings".into(),
            on: true,
        },
        json!({"type": "switch_garment", "id": "part:wings", "on": true}),
    );
    assert_stage(
        &StageToDaemon::Garments {
            items: vec![nudgeling_protocol::Garment {
                id: "part:wings".into(),
                title: "Wings".into(),
                is_on: true,
                is_needed: false,
                is_look: false,
            }],
        },
        json!({"type": "garments", "items": [{
            "id": "part:wings", "title": "Wings", "is_on": true,
            "is_needed": false, "is_look": false
        }]}),
    );
}

#[test]
fn name_and_looks_of_the_figure() {
    assert_daemon(
        &DaemonToStage::FigureName {
            chosen: Some("Lumi".into()),
        },
        json!({"type": "figure_name", "chosen": "Lumi"}),
    );
    assert_daemon(
        &DaemonToStage::FigureName { chosen: None },
        json!({"type": "figure_name"}),
    );
    assert_daemon(
        &DaemonToStage::RequestPortrait,
        json!({"type": "request_portrait"}),
    );
    assert_daemon(
        &DaemonToStage::TakePhoto {
            id: "handstand".into(),
            after_ms: 500,
        },
        json!({"type": "take_photo", "id": "handstand", "after_ms": 500}),
    );
    assert_stage(
        &StageToDaemon::FigureShown {
            file: "mira.vrm".into(),
            name: Some("Mira Falk".into()),
            stamp: 7,
            height_cm: 164,
        },
        json!({"type": "figure_shown", "file": "mira.vrm", "name": "Mira Falk", "stamp": 7, "height_cm": 164}),
    );
    assert_stage(
        &StageToDaemon::NameFigure {
            name: "Lumi".into(),
        },
        json!({"type": "name_figure", "name": "Lumi"}),
    );
    assert_stage(
        &StageToDaemon::Portrait { png: "Zm9v".into() },
        json!({"type": "portrait", "png": "Zm9v"}),
    );
    assert_stage(
        &StageToDaemon::Photo {
            id: "handstand".into(),
            png: "Zm9v".into(),
        },
        json!({"type": "photo", "id": "handstand", "png": "Zm9v"}),
    );
    assert_stage(
        &StageToDaemon::RemovePhoto {
            id: "handstand".into(),
        },
        json!({"type": "remove_photo", "id": "handstand"}),
    );
}

#[test]
fn playing_without_a_menu() {
    for (how, name) in [
        (Ride::Clings, "clings"),
        (Ride::Balances, "balances"),
        (Ride::Enjoys, "enjoys"),
    ] {
        assert_daemon(
            &DaemonToStage::SetRide { how },
            json!({"type": "set_ride", "how": name}),
        );
    }
    assert_daemon(
        &DaemonToStage::ChasePointer {
            seconds: 9,
            swats: true,
            firefly: false,
        },
        json!({"type": "chase_pointer", "seconds": 9, "swats": true}),
    );
    assert_daemon(
        &DaemonToStage::ChasePointer {
            seconds: 45,
            swats: false,
            firefly: true,
        },
        json!({"type": "chase_pointer", "seconds": 45, "swats": false, "firefly": true}),
    );
    assert_stage(
        &StageToDaemon::Dropped {
            path: "C:\\mia.vrm".into(),
        },
        json!({"type": "dropped", "path": "C:\\mia.vrm"}),
    );
    assert_daemon(&DaemonToStage::PlayRhythm, json!({"type": "play_rhythm"}));
    assert_stage(
        &StageToDaemon::Rhythm { hits: 9, beats: 16 },
        json!({"type": "rhythm", "hits": 9, "beats": 16}),
    );
    for (how, name) in [
        (Shake::Rocks, "rocks"),
        (Shake::Wild, "wild"),
        (Shake::ThrownOff, "thrown_off"),
    ] {
        assert_stage(
            &StageToDaemon::SeatShaken { how },
            json!({"type": "seat_shaken", "how": name}),
        );
    }
    for (how, wire) in [
        (Loss::Fell, json!({"type": "support_lost"})),
        (
            Loss::Stumbled,
            json!({"type": "support_lost", "how": "stumbled"}),
        ),
        (Loss::Seat, json!({"type": "support_lost", "how": "seat"})),
    ] {
        assert_stage(&StageToDaemon::SupportLost { how }, wire);
    }
    assert_stage(
        &StageToDaemon::PointerWaved,
        json!({"type": "pointer_waved"}),
    );
    for (state, name) in [
        (ChaseState::Caught, "caught"),
        (ChaseState::Escaped, "escaped"),
        (ChaseState::TooHigh, "too_high"),
    ] {
        assert_stage(
            &StageToDaemon::Chase { state },
            json!({"type": "chase", "state": name}),
        );
    }
    for (touch, zone, names) in [
        (TouchKind::Tap, TouchZone::Shoulder, ("tap", "shoulder")),
        (TouchKind::Tap, TouchZone::Side, ("tap", "side")),
        (TouchKind::Caress, TouchZone::Head, ("caress", "head")),
        (TouchKind::Pull, TouchZone::Hand, ("pull", "hand")),
    ] {
        assert_stage(
            &StageToDaemon::AvatarTouched {
                touch,
                zone,
                is_left: false,
            },
            json!({"type": "avatar_touched", "touch": names.0, "zone": names.1}),
        );
    }
    for (zone, name) in [
        (TouchZone::Nose, "nose"),
        (TouchZone::Cheek, "cheek"),
        (TouchZone::Ear, "ear"),
        (TouchZone::Neck, "neck"),
        (TouchZone::Arm, "arm"),
        (TouchZone::Hand, "hand"),
        (TouchZone::Belly, "belly"),
        (TouchZone::Back, "back"),
        (TouchZone::Leg, "leg"),
        (TouchZone::Knee, "knee"),
        (TouchZone::Foot, "foot"),
    ] {
        assert_stage(
            &StageToDaemon::AvatarTouched {
                touch: TouchKind::Stroke,
                zone,
                is_left: true,
            },
            json!({"type": "avatar_touched", "touch": "stroke", "zone": name, "is_left": true}),
        );
    }
}

#[test]
fn cards_on_the_table() {
    let seat = |who, cards| CardSeat {
        who,
        name: (who == CardPlayer::Guest).then(|| "Rin".into()),
        cards,
        open: Vec::new(),
        total: None,
        cookies: None,
        outcome: None,
    };
    let seven = Card::Suited {
        suit: Suit::Hearts,
        rank: Rank::Seven,
    };
    let jack = Card::Suited {
        suit: Suit::Clubs,
        rank: Rank::Jack,
    };
    assert_daemon(
        &DaemonToStage::CardTable {
            table: Some(Box::new(CardTable {
                game: CardGame::MauMau,
                seats: vec![
                    seat(CardPlayer::Host, 4),
                    seat(CardPlayer::Guest, 5),
                    seat(CardPlayer::User, 1),
                ],
                turn: Some(CardPlayer::User),
                top: Some(seven),
                wish: Some(CardWish::Suit {
                    suit: Suit::Diamonds,
                }),
                stock: 12,
                step: 9,
                last: Some(CardMove {
                    by: CardPlayer::Host,
                    act: CardAct::Plays {
                        card: seven,
                        skips: Some(CardPlayer::Guest),
                    },
                }),
                round: 1,
                rounds: 1,
                is_over: false,
                winner: None,
                hand: Some(CardHand {
                    cards: vec![HandCard {
                        card: jack,
                        fits: true,
                    }],
                    may_draw: 2,
                    may_pass: false,
                    may_hit: false,
                }),
            })),
        },
        json!({"type": "card_table", "table": {
            "game": "mau_mau",
            "seats": [
                {"who": "host", "cards": 4},
                {"who": "guest", "name": "Rin", "cards": 5},
                {"who": "user", "cards": 1},
            ],
            "turn": "user",
            "top": {"kind": "suited", "suit": "hearts", "rank": "seven"},
            "wish": {"kind": "suit", "suit": "diamonds"},
            "stock": 12,
            "step": 9,
            "last": {"by": "host", "act": {"kind": "plays",
                "card": {"kind": "suited", "suit": "hearts", "rank": "seven"}, "skips": "guest"}},
            "round": 1,
            "rounds": 1,
            "is_over": false,
            "hand": {
                "cards": [{"card": {"kind": "suited", "suit": "clubs", "rank": "jack"}, "fits": true}],
                "may_draw": 2, "may_pass": false, "may_hit": false,
            },
        }}),
    );
    assert_daemon(
        &DaemonToStage::CardTable { table: None },
        json!({"type": "card_table", "table": null}),
    );
}

#[test]
fn a_round_of_blackjack() {
    let ace = Card::Suited {
        suit: Suit::Spades,
        rank: Rank::Ace,
    };
    for (outcome, name) in [
        (CardOutcome::Won, "won"),
        (CardOutcome::Blackjack, "blackjack"),
        (CardOutcome::Even, "even"),
        (CardOutcome::Lost, "lost"),
        (CardOutcome::Bust, "bust"),
    ] {
        assert_daemon(
            &DaemonToStage::CardTable {
                table: Some(Box::new(CardTable {
                    game: CardGame::Blackjack,
                    seats: vec![CardSeat {
                        who: CardPlayer::User,
                        name: None,
                        cards: 1,
                        open: vec![ace],
                        total: Some(11),
                        cookies: Some(12),
                        outcome: Some(outcome),
                    }],
                    turn: None,
                    top: None,
                    wish: None,
                    stock: 40,
                    step: 3,
                    last: None,
                    round: 5,
                    rounds: 5,
                    is_over: true,
                    winner: Some(CardPlayer::User),
                    hand: None,
                })),
            },
            json!({"type": "card_table", "table": {
                "game": "blackjack",
                "seats": [{"who": "user", "cards": 1,
                    "open": [{"kind": "suited", "suit": "spades", "rank": "ace"}],
                    "total": 11, "cookies": 12, "outcome": name}],
                "stock": 40, "step": 3, "round": 5, "rounds": 5,
                "is_over": true, "winner": "user",
            }}),
        );
    }
}

#[test]
fn cards_have_names() {
    let paint = Paint::Red;
    for (card, value) in [
        (
            Card::Number { paint, number: 7 },
            json!({"kind": "number", "paint": "red", "number": 7}),
        ),
        (
            Card::Skip { paint },
            json!({"kind": "skip", "paint": "red"}),
        ),
        (
            Card::Reverse { paint },
            json!({"kind": "reverse", "paint": "red"}),
        ),
        (
            Card::DrawTwo { paint },
            json!({"kind": "draw_two", "paint": "red"}),
        ),
        (Card::Wild, json!({"kind": "wild"})),
        (Card::WildFour, json!({"kind": "wild_four"})),
    ] {
        assert_eq!(serde_json::to_value(card).expect("json"), value);
        assert_eq!(serde_json::from_value::<Card>(value).expect("json"), card);
    }
    assert_eq!(
        serde_json::to_value(Paint::ALL).expect("json"),
        json!(["yellow", "green", "blue", "red"])
    );
    assert_eq!(
        serde_json::to_value(Suit::ALL).expect("json"),
        json!(["clubs", "spades", "hearts", "diamonds"])
    );
    assert_eq!(
        serde_json::to_value(Rank::ALL).expect("json"),
        json!([
            "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "jack",
            "queen", "king", "ace"
        ])
    );
    for (act, value) in [
        (CardAct::Deals, json!({"kind": "deals"})),
        (
            CardAct::Draws { count: 2 },
            json!({"kind": "draws", "count": 2}),
        ),
        (CardAct::Passes, json!({"kind": "passes"})),
        (CardAct::Stands, json!({"kind": "stands"})),
        (CardAct::Reveals, json!({"kind": "reveals"})),
    ] {
        assert_eq!(serde_json::to_value(act).expect("json"), value);
    }
}

#[test]
fn the_user_plays_a_card() {
    for (pick, value) in [
        (
            CardPick::Play {
                index: 2,
                wish: Some(CardWish::Paint { paint: Paint::Blue }),
            },
            json!({"kind": "play", "index": 2, "wish": {"kind": "paint", "paint": "blue"}}),
        ),
        (
            CardPick::Play {
                index: 0,
                wish: None,
            },
            json!({"kind": "play", "index": 0}),
        ),
        (CardPick::Draw, json!({"kind": "draw"})),
        (CardPick::Pass, json!({"kind": "pass"})),
        (CardPick::Again, json!({"kind": "again"})),
        (CardPick::Leave, json!({"kind": "leave"})),
    ] {
        assert_stage(
            &StageToDaemon::CardMove { step: 4, pick },
            json!({"type": "card_move", "step": 4, "pick": value}),
        );
    }
}

#[test]
fn every_language_of_the_menu_has_its_name() {
    for (language, name) in UiLanguage::ALL.into_iter().zip(["de", "en", "zh"]) {
        assert_eq!(serde_json::to_value(language).expect("json"), json!(name));
        let spoken = serde_json::to_value(language.spoken()).expect("json");
        assert_eq!(spoken, json!(name), "and the figure can speak it");
    }
}
