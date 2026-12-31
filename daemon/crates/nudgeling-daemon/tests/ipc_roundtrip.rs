//! End-to-end IPC test without the stage: a Rust WebSocket client plays the
//! stage and walks through all four push phases against a mock desktop.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use nudgeling_brain::companion::needs::Temperament;
use nudgeling_brain::mood::{DefaultMoodEngine, Personality};
use nudgeling_daemon::actions::{ActionConfig, ActionRunner, InteractionKind, WindowAction};
use nudgeling_daemon::body::{self, Answer};
use nudgeling_daemon::confirm::Confirmer;
use nudgeling_daemon::identity::Identity;
use nudgeling_daemon::ipc::{IpcServer, RemoteCommand, StageHub, ask_console};
use nudgeling_daemon::life::{self, Life};
use nudgeling_daemon::reflexes::Reflexes;
use nudgeling_daemon::settings::SharedSettings;
use nudgeling_daemon::stage_process::StageCommand;
use nudgeling_daemon::visit::Visits;
use nudgeling_daemon::weather::Weather;
use nudgeling_desktop::{DesktopAdapter, MockDesktop, WindowInfo};
use nudgeling_protocol::{
    ActionOutcome, Activity, DaemonToStage, HorizontalDirection, InterruptReason, Language,
    MouseButton, PROTOCOL_VERSION, PromptLanguage, ScreenPoint, ScreenRect, StageToDaemon,
    Together, WindowId,
};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use tokio_util::sync::CancellationToken;

type Ws = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct Daemon {
    addr: SocketAddr,
    token: String,
}

const WINDOW: WindowId = WindowId(77);

async fn start() -> (Daemon, StageHub, Arc<MockDesktop>, CancellationToken) {
    let hub = StageHub::new();
    let server = IpcServer::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), hub.clone())
        .await
        .expect("bind");
    let daemon = Daemon {
        addr: server.local_addr().expect("addr"),
        token: server.token().as_str().to_owned(),
    };
    let shutdown = CancellationToken::new();
    tokio::spawn(server.run(shutdown.clone()));

    let desk = Arc::new(MockDesktop::new());
    desk.insert_window(WindowInfo {
        id: WINDOW,
        title: "Editor".into(),
        app_id: "editor".into(),
        process_id: 10,
        rect: ScreenRect::new(300, 200, 640, 480),
        is_maximized: false,
        is_foreground: true,
    });
    (daemon, hub, desk, shutdown)
}

#[tokio::test]
async fn runs_commands_only_for_programs_with_the_token() {
    let hub = StageHub::new();
    let (console, mut commands) = tokio::sync::mpsc::channel::<RemoteCommand>(1);
    let server = IpcServer::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), hub.clone())
        .await
        .expect("bind")
        .with_console(console);
    let addr = server.local_addr().expect("addr");
    let token = server.token().as_str().to_owned();
    let shutdown = CancellationToken::new();
    tokio::spawn(server.run(shutdown.clone()));
    assert!(ask_console(addr, "wrong", "mood").await.is_err());
    assert!(commands.try_recv().is_err(), "nothing came through");
    tokio::spawn(async move {
        while let Some((line, answer)) = commands.recv().await {
            let _ = answer.send(format!("did {line}"));
        }
    });
    let answer = ask_console(addr, &token, "mood").await.expect("answer");
    assert_eq!(answer, "did mood");
    assert_eq!(hub.connected_stages(), 0, "this is no stage");
    shutdown.cancel();
}

async fn recv(ws: &mut Ws) -> DaemonToStage {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("timeout")
            .expect("stream ended")
            .expect("ws error");
        if let Message::Text(text) = msg {
            return serde_json::from_str(text.as_str()).expect("decode");
        }
    }
}

async fn send(ws: &mut Ws, msg: &StageToDaemon) {
    let text = serde_json::to_string(msg).expect("encode");
    ws.send(Message::Text(text.into())).await.expect("send");
}

/// Connects and says hello with `token`.
async fn say_hello(addr: SocketAddr, token: &str) -> Ws {
    let (mut ws, _) = connect_async(format!("ws://{addr}"))
        .await
        .expect("connect");
    match recv(&mut ws).await {
        DaemonToStage::Hello {
            protocol_version, ..
        } => assert_eq!(protocol_version, PROTOCOL_VERSION),
        other => panic!("expected hello, got {other:?}"),
    }
    send(
        &mut ws,
        &StageToDaemon::Hello {
            protocol_version: PROTOCOL_VERSION,
            token: token.to_owned(),
            stage_version: "test".into(),
            process_id: 999,
            overlay_rect: ScreenRect::new(0, 0, 1920, 1080),
            screens: vec![],
            guest: false,
        },
    )
    .await;
    ws
}

async fn connect_stage(daemon: &Daemon, hub: &StageHub) -> Ws {
    let ws = say_hello(daemon.addr, &daemon.token).await;
    for _ in 0..50 {
        if hub.connected_stages() == 1 {
            return ws;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("stage never registered");
}

fn push_action() -> WindowAction {
    WindowAction {
        kind: InteractionKind::Push,
        window: WINDOW,
        direction: HorizontalDirection::Right,
        distance_px: 300,
        duration: Duration::from_millis(400),
        effort: 0.8,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_push_handshake_over_websocket() {
    let (daemon, hub, desk, shutdown) = start().await;
    let mut ws = connect_stage(&daemon, &hub).await;

    let runner = ActionRunner::new(desk.clone(), hub.clone(), ActionConfig::default());
    let action = tokio::spawn(async move { runner.execute(push_action()).await });

    // Phase 1: approach request.
    let interaction = match recv(&mut ws).await {
        DaemonToStage::PushWindow(i) => i,
        other => panic!("expected push_window, got {other:?}"),
    };
    assert_eq!(interaction.window, WINDOW);
    assert_eq!(interaction.window_rect, ScreenRect::new(300, 200, 640, 480));

    // Phase 2: hands docked.
    send(
        &mut ws,
        &StageToDaemon::WindowContactReached {
            action_id: interaction.action_id,
            window: WINDOW,
        },
    )
    .await;

    // Phase 3: streamed window positions, then phase 4: release.
    let mut moved = 0;
    let mut last_x = 300;
    loop {
        match recv(&mut ws).await {
            DaemonToStage::WindowMoved { window_rect, .. } => {
                assert!(window_rect.x >= last_x, "window moved backwards");
                last_x = window_rect.x;
                moved += 1;
            }
            DaemonToStage::ReleaseWindow { action_id, outcome } => {
                assert_eq!(action_id, interaction.action_id);
                assert_eq!(outcome, ActionOutcome::Completed);
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(moved >= 10, "only {moved} window_moved updates");

    let report = action.await.expect("join").expect("action");
    assert_eq!(report.final_position, ScreenPoint::new(600, 200));
    assert_eq!(
        desk.window_info(WINDOW).expect("info").rect.origin(),
        ScreenPoint::new(600, 200)
    );
    shutdown.cancel();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stage_can_interrupt_mid_move() {
    let (daemon, hub, desk, shutdown) = start().await;
    let mut ws = connect_stage(&daemon, &hub).await;

    let runner = ActionRunner::new(desk.clone(), hub.clone(), ActionConfig::default());
    let mut slow = push_action();
    slow.duration = Duration::from_secs(10);
    let action = tokio::spawn(async move { runner.execute(slow).await });

    let DaemonToStage::PushWindow(interaction) = recv(&mut ws).await else {
        panic!("expected push_window");
    };
    send(
        &mut ws,
        &StageToDaemon::WindowContactReached {
            action_id: interaction.action_id,
            window: WINDOW,
        },
    )
    .await;
    // Wait for the first movement, then interrupt.
    while !matches!(recv(&mut ws).await, DaemonToStage::WindowMoved { .. }) {}
    send(
        &mut ws,
        &StageToDaemon::ActionInterrupted {
            action_id: interaction.action_id,
            reason: InterruptReason::UserInteraction,
        },
    )
    .await;

    loop {
        if let DaemonToStage::ReleaseWindow { outcome, .. } = recv(&mut ws).await {
            assert_eq!(outcome, ActionOutcome::Interrupted);
            break;
        }
    }
    let report = action.await.expect("join").expect("action");
    assert_eq!(report.outcome, ActionOutcome::Interrupted);
    assert!(report.final_position.x < 600);
    shutdown.cancel();
}

#[tokio::test]
async fn wrong_token_is_rejected() {
    let (daemon, hub, _desk, shutdown) = start().await;
    let mut events = hub.subscribe_events();
    for token in ["", "0000", &daemon.token[1..]] {
        let mut ws = say_hello(daemon.addr, token).await;
        // Closed without a word.
        let next = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("timeout");
        assert!(!matches!(next, Some(Ok(Message::Text(_)))));
        assert_eq!(hub.connected_stages(), 0);
    }
    assert!(events.try_recv().is_err());

    // The right one is let in, but not passed on.
    let _ws = connect_stage(&daemon, &hub).await;
    let hello = events.recv().await.expect("hello").message;
    assert!(matches!(hello, StageToDaemon::Hello { token, .. } if token.is_empty()));
    shutdown.cancel();
}

#[tokio::test]
async fn browser_origin_is_rejected() {
    let (Daemon { addr, .. }, _hub, _desk, shutdown) = start().await;
    let mut request = format!("ws://{addr}")
        .into_client_request()
        .expect("request");
    request
        .headers_mut()
        .insert("Origin", "https://evil.example".parse().expect("header"));
    assert!(connect_async(request).await.is_err());
    shutdown.cancel();
}

#[tokio::test]
async fn non_loopback_bind_is_refused() {
    let result = IpcServer::bind(
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        StageHub::new(),
    )
    .await;
    assert!(result.is_err());
}

/// "Spring auf das nächste Fenster!" twice, then "Komm runter!".
#[tokio::test]
async fn moves_its_body_when_asked() {
    let (daemon, hub, desk, shutdown) = start().await;
    let editor = desk
        .get_visible_windows()
        .expect("windows")
        .pop()
        .expect("editor");
    let next = WindowInfo {
        id: WindowId(78),
        rect: ScreenRect::new(1100, 400, 640, 480),
        is_foreground: false,
        ..editor
    };
    desk.insert_window(next);
    // Low enough to sit on.
    desk.set_window_position(WINDOW, ScreenPoint::new(300, 400))
        .expect("move");
    let mut ws = connect_stage(&daemon, &hub).await;
    let life = Life::new(
        desk,
        hub.clone(),
        Arc::new(Mutex::new(DefaultMoodEngine::new(
            Personality::default(),
            1,
        ))),
        None,
        Arc::default(),
        life::load_companion(None, Temperament::Playful, 5),
    );
    let screen = ScreenRect::new(0, 0, 1920, 1080);
    life.stage_connected(screen);
    life.percher().stage_connected(screen, vec![]);
    life.avatar_state(ScreenPoint::new(600, 1080), 300, false);
    let body = life.body();
    let ask = |text: &str| {
        let ability = body::hear(text, Language::De).expect("understood");
        // Not in the mood the first time perhaps, but then it gives in.
        for _ in 0..2 {
            match body.asked(ability) {
                Answer::Does => return,
                Answer::Refuses(_) => {}
                answer => panic!("{text}: {answer:?}"),
            }
        }
        panic!("{text}: refused twice");
    };
    let mut seats = Vec::new();
    for _ in 0..2 {
        ask("Spring auf das nächste Fenster!");
        seats.push(next_seat(&mut ws).await);
    }
    assert_eq!(seats, [WINDOW, WindowId(78)], "the nearest, then the other");
    assert!(life.percher().is_sitting());
    ask("Komm runter!");
    assert!(
        !life.percher().is_sitting(),
        "hops down, it had not arrived"
    );
    shutdown.cancel();
}

/// The next window it is sent to; everything else is skipped.
async fn next_seat(ws: &mut Ws) -> WindowId {
    loop {
        if let DaemonToStage::SitOnWindow { window, .. } = recv(ws).await {
            return window;
        }
    }
}

/// Without voice and language model: a timer and a book from the menu.
#[tokio::test]
async fn does_things_together_without_a_model() {
    let (daemon, hub, desk, shutdown) = start().await;
    let mut ws = connect_stage(&daemon, &hub).await;
    let mood = Arc::new(Mutex::new(DefaultMoodEngine::new(
        Personality::default(),
        1,
    )));
    let life = Life::new(
        desk,
        hub.clone(),
        Arc::clone(&mood),
        None,
        Arc::default(),
        life::load_companion(None, Temperament::Playful, 5),
    );
    life.stage_connected(ScreenRect::new(0, 0, 1920, 1080));
    let reflexes = Reflexes::new(
        hub.clone(),
        Arc::clone(life.companion()),
        Some(life.body()),
        SharedSettings::default(),
        mood,
    );
    tokio::spawn(life.clone().run(shutdown.clone()));

    life.do_together(&reflexes, Together::Timer { minutes: 10 });
    let id = loop {
        if let DaemonToStage::Clocks { alarms, .. } = recv(&mut ws).await
            && let [alarm] = &alarms[..]
        {
            assert!(!alarm.text.is_empty());
            break alarm.id;
        }
    };
    life.do_together(&reflexes, Together::CancelAlarm { id });
    let activity = Activity::Read;
    // Not in the mood the first time perhaps, but then it gives in.
    for _ in 0..2 {
        life.do_together(&reflexes, Together::Activity { activity });
    }
    let (mut reads, mut spoke, mut cleared) = (false, false, false);
    while !(reads && spoke && cleared) {
        match recv(&mut ws).await {
            DaemonToStage::StartActivity { activity, .. } => reads = activity == Activity::Read,
            DaemonToStage::ShowBubble { text, .. } => spoke = !text.is_empty(),
            DaemonToStage::Clocks { alarms, .. } => cleared = alarms.is_empty(),
            _ => {}
        }
    }
    shutdown.cancel();
}

/// A friend is invited, comes to the figure and is sent home with a right-click.
#[tokio::test(flavor = "multi_thread")]
async fn a_friend_visits_until_the_user_sends_it_home() {
    let hub = StageHub::new();
    let server = IpcServer::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), hub.clone())
        .await
        .expect("bind");
    let daemon = Daemon {
        addr: server.local_addr().expect("addr"),
        token: server.token().as_str().to_owned(),
    };
    let guests = server.guests();
    let shutdown = CancellationToken::new();
    tokio::spawn(server.run(shutdown.clone()));
    let desk: Arc<dyn DesktopAdapter> = Arc::new(MockDesktop::new());
    let life = Life::new(
        Arc::clone(&desk),
        hub.clone(),
        Arc::new(Mutex::new(DefaultMoodEngine::new(
            Personality::default(),
            1,
        ))),
        None,
        Arc::default(),
        life::load_companion(None, Temperament::default(), 1),
    );
    let mut home = connect_stage(&daemon, &hub).await;
    life.stage_connected(ScreenRect::new(0, 0, 1920, 1080));
    life.avatar_state(ScreenPoint::new(1000, 1040), 300, false);

    let invitation = Arc::new(tokio::sync::Notify::new());
    let identity = Identity::default();
    let visits = Visits {
        life,
        identity: identity.clone(),
        voices: nudgeling_daemon::figure_voices::FigureVoices::default(),
        guests: guests.clone(),
        desktop: desk,
        settings: SharedSettings::default(),
        confirmer: Confirmer::new(hub.clone()),
        door: nudgeling_daemon::visit::door::Door::default(),
        bell: nudgeling_daemon::visit::door::Bell::default(),
        weather: Weather::default(),
        search: nudgeling_daemon::web_search::Search::default(),
        invitation: Arc::clone(&invitation),
    };
    // Any program that lives long enough; the test itself plays the visitor.
    let log = std::env::temp_dir().join(format!("nudgeling-visit-{}", std::process::id()));
    let stage = StageCommand {
        program: if cfg!(windows) { "ping" } else { "sleep" }.into(),
        args: if cfg!(windows) {
            vec!["-n".into(), "30".into(), "127.0.0.1".into()]
        } else {
            vec!["30".into()]
        },
        log: log.join("visitor.log"),
        at_door: Arc::default(),
    };
    let visiting =
        tokio::spawn(visits.run(move || std::future::ready(stage.clone()), shutdown.clone()));
    invitation.notify_one();
    tokio::time::sleep(Duration::from_millis(300)).await;

    let (mut guest, _) = connect_async(format!("ws://{}", daemon.addr))
        .await
        .expect("connect");
    let hello = StageToDaemon::Hello {
        protocol_version: PROTOCOL_VERSION,
        token: daemon.token.clone(),
        stage_version: "test".into(),
        process_id: 1000,
        overlay_rect: ScreenRect::new(0, 0, 1920, 1080),
        screens: vec![],
        guest: true,
    };
    send(&mut guest, &hello).await;
    let shown = StageToDaemon::FigureShown {
        file: "rin.vrm".into(),
        name: Some("Rin".into()),
        stamp: 0,
        height_cm: 0,
    };
    send(&mut guest, &shown).await;
    let goal = loop {
        if let DaemonToStage::MoveAvatar { target, .. } = recv(&mut guest).await {
            break target;
        }
    };
    assert_eq!(goal.x, 1170, "beside the figure");
    assert_eq!((hub.connected_stages(), guests.connected_stages()), (1, 1));
    let there = StageToDaemon::AvatarState {
        anchor: goal,
        bounds: ScreenRect::new(goal.x - 50, 700, 100, 340),
        busy: false,
        in_menu: false,
        close: false,
        at_ease: false,
        seated_on: None,
    };
    send(&mut guest, &there).await;
    // The one who lives here says hello, and hears nothing meant for the guest.
    loop {
        match recv(&mut home).await {
            DaemonToStage::ShowBubble { .. } => break,
            DaemonToStage::MoveAvatar { .. } => panic!("that was for the guest"),
            _ => {}
        }
    }
    let click = StageToDaemon::AvatarClicked {
        button: MouseButton::Right,
        position: goal,
    };
    send(&mut guest, &click).await;
    while recv(&mut guest).await != DaemonToStage::Leave {}
    let note = identity
        .visit_note(PromptLanguage::En)
        .expect("it had a visitor");
    assert!(note.contains("left 0 minutes ago: Rin."), "{note}");
    shutdown.cancel();
    visiting.await.expect("visits end");
    let _ = std::fs::remove_dir_all(&log);
}
