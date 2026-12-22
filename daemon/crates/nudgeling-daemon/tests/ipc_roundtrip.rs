//! End-to-end IPC test without Godot: a Rust WebSocket client plays the
//! stage and walks through all four push phases against a mock desktop.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use nudgeling_daemon::actions::{ActionConfig, ActionRunner, InteractionKind, WindowAction};
use nudgeling_daemon::ipc::{IpcServer, StageHub};
use nudgeling_desktop::{DesktopAdapter, MockDesktop, WindowInfo};
use nudgeling_protocol::{
    ActionOutcome, DaemonToStage, HorizontalDirection, InterruptReason, PROTOCOL_VERSION,
    ScreenPoint, ScreenRect, StageToDaemon, WindowId,
};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use tokio_util::sync::CancellationToken;

type Ws = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

const WINDOW: WindowId = WindowId(77);

async fn start() -> (SocketAddr, StageHub, Arc<MockDesktop>, CancellationToken) {
    let hub = StageHub::new();
    let server = IpcServer::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), hub.clone())
        .await
        .expect("bind");
    let addr = server.local_addr().expect("addr");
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
    (addr, hub, desk, shutdown)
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

async fn connect_stage(addr: SocketAddr, hub: &StageHub) -> Ws {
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
            stage_version: "test".into(),
            process_id: 999,
            overlay_rect: ScreenRect::new(0, 0, 1920, 1080),
            screens: vec![],
        },
    )
    .await;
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
    let (addr, hub, desk, shutdown) = start().await;
    let mut ws = connect_stage(addr, &hub).await;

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
    let (addr, hub, desk, shutdown) = start().await;
    let mut ws = connect_stage(addr, &hub).await;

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
async fn browser_origin_is_rejected() {
    let (addr, _hub, _desk, shutdown) = start().await;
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
