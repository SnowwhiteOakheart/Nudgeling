//! The gate in front of the tools, with a WebSocket client that plays the
//! stage and presses the buttons. Nothing real is started.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use nudgeling_brain::llm::{LlmChunk, Locality, ProviderDescriptor, ScriptedProvider};
use nudgeling_brain::memory::{MemoryKind, MemoryQuery, MemoryStore, NewMemory, SqliteMemoryStore};
use nudgeling_daemon::actions::{ActionConfig, ActionRunner};
use nudgeling_daemon::apps::{App, AppList, Launcher};
use nudgeling_daemon::confirm::Confirmer;
use nudgeling_daemon::eyes::Eyes;
use nudgeling_daemon::files::Files;
use nudgeling_daemon::ipc::{IpcServer, StageHub};
use nudgeling_daemon::settings::SharedSettings;
use nudgeling_daemon::tools::{ToolRegistry, VoiceTools};
use nudgeling_daemon::voice_tools::DesktopTools;
use nudgeling_desktop::{
    Camera, CameraError, MockDesktop, Picture, StartMenuEntry, WindowId, WindowInfo,
};
use nudgeling_protocol::{DaemonToStage, PROTOCOL_VERSION, ScreenRect, StageToDaemon};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use tokio_util::sync::CancellationToken;

type Ws = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

#[derive(Debug, Default)]
struct FakeLauncher(Mutex<Vec<App>>);

impl Launcher for FakeLauncher {
    fn launch(&self, app: &App) -> std::io::Result<()> {
        self.0.lock().expect("lock").push(app.clone());
        Ok(())
    }

    fn start_menu(&self) -> Vec<StartMenuEntry> {
        vec![StartMenuEntry {
            name: "Rechner".into(),
            id: "Some.Calculator!App".into(),
        }]
    }

    fn launch_entry(&self, entry: &StartMenuEntry) -> anyhow::Result<()> {
        let path = entry.id.clone().into();
        self.launch(&App { path, args: vec![] })?;
        Ok(())
    }
}

/// Counts the pictures it took.
#[derive(Debug, Default)]
struct FakeCamera(AtomicUsize);

impl Camera for FakeCamera {
    fn is_there(&self) -> bool {
        true
    }

    fn take_picture(&self) -> Result<Picture, CameraError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Picture {
            width: 4,
            height: 4,
            rgb: vec![90; 48],
        })
    }
}

struct Setup {
    registry: Arc<ToolRegistry>,
    launcher: Arc<FakeLauncher>,
    camera: Arc<FakeCamera>,
    desktop: Arc<MockDesktop>,
    memory: Arc<SqliteMemoryStore>,
    addr: SocketAddr,
    token: String,
    hub: StageHub,
    settings: SharedSettings,
}

impl Setup {
    async fn new(patience: Duration) -> Self {
        let hub = StageHub::new();
        let server = IpcServer::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), hub.clone())
            .await
            .expect("bind");
        let (addr, token) = (
            server.local_addr().expect("addr"),
            server.token().as_str().to_owned(),
        );
        tokio::spawn(server.run(CancellationToken::new()));
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(WindowInfo {
            id: WindowId(5),
            title: "Rezept".into(),
            app_id: "test".into(),
            process_id: 1,
            rect: ScreenRect::new(0, 0, 400, 300),
            is_maximized: false,
            is_foreground: true,
        });
        let eyes = Eyes::default();
        eyes.open(Arc::new(ScriptedProvider::new(
            ProviderDescriptor {
                id: "test".into(),
                locality: Locality::Local,
                vision: true,
                tools: false,
            },
            vec![
                LlmChunk::TextDelta {
                    text: "Ein Kuchenrezept.".into(),
                },
                LlmChunk::Done {
                    prompt_tokens: None,
                    completion_tokens: None,
                    is_cut: false,
                },
            ],
        )));
        let memory = Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let store: Arc<dyn MemoryStore> = memory.clone();
        let runner = Arc::new(ActionRunner::new(
            desktop.clone(),
            hub.clone(),
            ActionConfig::default(),
        ));
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let apps: AppList = serde_json::from_value(json!({
            "apps": {"Musik": {"path": format!("{root}music"), "args": ["--quiet"]}}
        }))
        .expect("apps");
        let launcher = Arc::new(FakeLauncher::default());
        let camera = Arc::new(FakeCamera::default());
        let settings = SharedSettings::default();
        let toolbox = DesktopTools::new(desktop.clone(), runner, Some(Arc::clone(&store)))
            .with_apps(apps, launcher.clone())
            .with_eyes(Some((eyes.clone(), hub.clone())))
            .with_camera(camera.clone(), Some((eyes.clone(), hub.clone())))
            .with_files(Files::default(), eyes.clone(), eyes, hub.clone())
            .with_settings(settings.clone());
        Self {
            registry: Arc::new(
                ToolRegistry::new(
                    Arc::new(toolbox),
                    Confirmer::new(hub.clone()).with_patience(patience),
                    Some(store),
                )
                .with_settings(settings.clone()),
            ),
            launcher,
            camera,
            desktop,
            memory,
            addr,
            token,
            hub,
            settings,
        }
    }

    async fn stage(&self) -> Ws {
        let (mut ws, _) = connect_async(format!("ws://{}", self.addr))
            .await
            .expect("connect");
        send(
            &mut ws,
            &StageToDaemon::Hello {
                protocol_version: PROTOCOL_VERSION,
                token: self.token.clone(),
                stage_version: "test".into(),
                process_id: 1,
                overlay_rect: ScreenRect::new(0, 0, 800, 600),
                screens: vec![],
                guest: false,
            },
        )
        .await;
        while self.hub.connected_stages() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        ws
    }

    fn call(&self, name: &'static str, args: serde_json::Value) -> tokio::task::JoinHandle<String> {
        let registry = Arc::clone(&self.registry);
        tokio::spawn(async move { registry.call(name, &args).await })
    }

    fn launched(&self) -> usize {
        self.launcher.0.lock().expect("lock").len()
    }

    /// Waits for `count` rows; newest first as (tool, decision).
    async fn audit(&self, count: usize) -> Vec<(String, String)> {
        for _ in 0..200 {
            let rows = self.memory.tool_calls(50).expect("audit");
            if rows.len() >= count {
                return rows.into_iter().map(|r| (r.tool, r.decision)).collect();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("audit row missing");
    }
}

async fn send(ws: &mut Ws, message: &StageToDaemon) {
    let text = serde_json::to_string(message).expect("encode");
    ws.send(Message::Text(text.into())).await.expect("send");
}

async fn next(ws: &mut Ws) -> DaemonToStage {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("timeout")
            .expect("open")
            .expect("message");
        if let Message::Text(text) = message {
            return serde_json::from_str(text.as_str()).expect("decode");
        }
    }
}

async fn question(ws: &mut Ws) -> (u64, String) {
    loop {
        if let DaemonToStage::AskConfirmation { id, text, .. } = next(ws).await {
            return (id, text);
        }
    }
}

async fn answer(ws: &mut Ws, id: u64, accepted: bool) {
    let for_session = false;
    let answer = StageToDaemon::ConfirmationAnswered {
        id,
        accepted,
        for_session,
    };
    send(ws, &answer).await;
}

#[tokio::test]
async fn starts_exactly_the_listed_program() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    assert!(!setup.registry.asks_first("launch_app"));
    let call = setup.call("launch_app", json!({"app": "musik", "args": ["--evil"]}));
    assert_eq!(call.await.expect("call"), "started Musik");
    assert_eq!(
        setup.launcher.0.lock().expect("lock")[0].args,
        ["--quiet"],
        "only the fixed arguments"
    );
    assert_eq!(
        setup.audit(1).await,
        [("launch_app".to_owned(), "allowed".to_owned())]
    );
}

#[tokio::test]
async fn starts_what_is_in_the_start_menu() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    for unknown in ["calc.exe /c format", "cmd.exe"] {
        let call = setup.call("launch_app", json!({"app": unknown}));
        let answer = call.await.expect("call");
        assert!(answer.starts_with("error: no program"), "{answer}");
    }
    let start = || setup.call("launch_app", json!({"app": "Taschenrechner"}));
    for _ in 0..4 {
        assert_eq!(start().await.expect("call"), "started Rechner");
    }
    // A model that goes round in circles.
    assert!(start().await.expect("call").starts_with("not done"));
    assert_eq!(setup.launched(), 4);
}

#[tokio::test]
async fn looks_at_a_window_only_after_a_yes() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    assert!(setup.registry.is_outside("look_at_window"));
    assert!(!setup.registry.is_outside("launch_app"));
    let mut ws = setup.stage().await;
    let args = json!({"target": "focused", "question": "Was steht da?"});
    let call = setup.call("look_at_window", args.clone());
    let (id, text) = question(&mut ws).await;
    assert!(text.contains("„Rezept“"), "{text}");
    answer(&mut ws, id, false).await;
    assert!(call.await.expect("call").starts_with("not done"));

    let call = setup.call("look_at_window", args);
    let (id, _) = question(&mut ws).await;
    answer(&mut ws, id, true).await;
    assert_eq!(call.await.expect("call"), "you see: Ein Kuchenrezept.");
    setup.audit(2).await;
    for row in setup.memory.tool_calls(5).expect("audit") {
        assert_eq!(
            (row.args.as_str(), row.result.as_str()),
            ("(private)", "(private)")
        );
    }
}

#[tokio::test]
async fn looks_again_without_asking_if_the_user_said_so() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    let mut ws = setup.stage().await;
    let look = |target: &str| {
        let args = json!({"target": target, "question": "Was ist da?"});
        setup.call("look_at_window", args)
    };
    let call = look("screen");
    let (id, text) = question(&mut ws).await;
    assert!(text.contains("ganzen Bildschirm"), "{text}");
    assert!(setup.registry.asks_first("look_at_window"));
    let answer = StageToDaemon::ConfirmationAnswered {
        id,
        accepted: true,
        for_session: true,
    };
    send(&mut ws, &answer).await;
    assert!(call.await.expect("call").starts_with("you see: "));
    assert!(!setup.registry.asks_first("look_at_window"));
    for target in ["focused", "Desktop"] {
        let seen = look(target).await.expect("call");
        assert!(seen.starts_with("you see: "), "{seen}");
    }
    assert_eq!(setup.audit(3).await[0].1, "granted_before");
    setup.settings.change(|s| s.in_public = true);
    assert!(setup.registry.asks_first("look_at_window"), "others watch");
    setup.settings.change(|s| s.in_public = false);
    // Only for the screen.
    assert!(setup.registry.asks_first("look_through_camera"));
    assert!(setup.registry.asks_first("forget"));
}

/// The user switched full access on, and only a model here answers.
#[tokio::test]
async fn with_full_access_it_looks_without_a_question_but_changes_nothing() {
    const LOOKS: [&str; 3] = ["look_at_window", "look_through_camera", "read_file"];
    let setup = Setup::new(Duration::from_secs(10)).await;
    let _ws = setup.stage().await;
    setup.settings.change(|s| s.full_access = true);
    for tool in LOOKS {
        assert!(setup.registry.asks_first(tool), "{tool}: it could get out");
    }
    setup.settings.change(|s| s.thinks_here = true);
    let file = std::env::temp_dir().join("nudgeling-gate-rezept.txt");
    std::fs::write(&file, "Mehl, Eier").expect("write");
    let question = "Was ist das?";
    for (tool, args) in LOOKS.into_iter().zip([
        json!({"target": "screen", "question": question}),
        json!({"question": question}),
        json!({"file": file.display().to_string(), "question": question}),
    ]) {
        assert!(!setup.registry.asks_first(tool), "{tool}");
        assert!(setup.registry.is_outside(tool), "{tool}");
        let answer = setup.call(tool, args).await.expect("call");
        assert!(answer.contains("Ein Kuchenrezept."), "{tool}: {answer}");
    }
    let _ = std::fs::remove_file(&file);
    let rows = setup.audit(3).await;
    assert!(rows.iter().all(|(_, how)| how == "full_access"), "{rows:?}");
    assert!(
        setup.registry.asks_first("forget"),
        "that deletes something"
    );
    setup.settings.change(|s| s.in_public = true);
    assert!(setup.registry.asks_first("look_at_window"), "others watch");
}

/// As on Wayland: whatever the model names, the user is asked for the screen.
#[tokio::test]
async fn asks_for_the_screen_where_no_window_can_be_pictured() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    setup.desktop.set_screen_pictures_only();
    let mut ws = setup.stage().await;
    let args = json!({"target": "Rezept", "question": "Was steht da?"});
    let call = setup.call("look_at_window", args);
    let (id, text) = question(&mut ws).await;
    assert!(text.contains("ganzen Bildschirm"), "{text}");
    answer(&mut ws, id, true).await;
    assert!(call.await.expect("call").starts_with("you see: "));
}

#[tokio::test]
async fn opens_the_camera_only_after_a_yes() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    assert!(setup.registry.is_outside("look_through_camera"));
    let taken = || setup.camera.0.load(Ordering::SeqCst);
    let mut ws = setup.stage().await;
    let args = json!({"question": "Was halte ich hoch?"});
    let call = setup.call("look_through_camera", args.clone());
    let (id, text) = question(&mut ws).await;
    assert!(text.contains("Webcam"), "{text}");
    answer(&mut ws, id, false).await;
    assert!(call.await.expect("call").starts_with("not done"));
    assert_eq!(taken(), 0);

    let call = setup.call("look_through_camera", args);
    let (id, _) = question(&mut ws).await;
    assert_eq!(taken(), 0);
    answer(&mut ws, id, true).await;
    assert!(call.await.expect("call").starts_with("you see: "));
    assert_eq!(taken(), 1);
}

#[tokio::test]
async fn everything_else_means_no() {
    let setup = Setup::new(Duration::from_millis(700)).await;
    let forget = json!({"about": "Kaffee"});
    setup
        .memory
        .remember(&NewMemory {
            kind: MemoryKind::Fact,
            content: "Der Nutzer mag Kaffee.".into(),
            importance: 0.5,
            tags: vec![],
        })
        .expect("remember");
    // Nobody to ask.
    let result = setup.call("forget", forget.clone()).await.expect("call");
    assert!(result.starts_with("not done"), "{result}");

    let mut ws = setup.stage().await;
    let call = setup.call("forget", forget.clone());
    let (first, _) = question(&mut ws).await;
    // Text and answers to other questions change nothing.
    send(&mut ws, &StageToDaemon::UserText { text: "ja".into() }).await;
    answer(&mut ws, first + 1, true).await;
    answer(&mut ws, first, false).await;
    assert!(call.await.expect("call").starts_with("not done"));

    // No answer; a late or repeated click does not count for the next one.
    let call = setup.call("forget", forget.clone());
    let (second, _) = question(&mut ws).await;
    assert_ne!(first, second);
    answer(&mut ws, first, true).await;
    assert!(call.await.expect("call").starts_with("not done"));
    answer(&mut ws, second, true).await;

    // The user talks over it: the waiting is given up.
    let call = setup.call("forget", forget.clone());
    let (third, _) = question(&mut ws).await;
    call.abort();
    let _ = call.await;
    loop {
        if matches!(next(&mut ws).await, DaemonToStage::CloseConfirmation { id } if id == third) {
            break;
        }
    }

    // Not on the list, unknown tool.
    let result = setup.call("launch_app", json!({"app": "cmd.exe"})).await;
    assert!(result.expect("call").starts_with("error"));
    let result = setup.call("run_shell", json!({"command": "x"})).await;
    assert!(result.expect("call").starts_with("error: unknown tool"));

    // The stage goes away.
    let call = setup.call("forget", forget);
    question(&mut ws).await;
    drop(ws);
    assert!(call.await.expect("call").starts_with("not done"));

    assert_eq!(setup.launched(), 0);
    let left = setup.memory.recall(&MemoryQuery::default());
    assert_eq!(left.expect("recall").len(), 1, "nothing is forgotten");
    let decisions: Vec<String> = setup.audit(7).await.into_iter().map(|(_, d)| d).collect();
    for wanted in ["no_stage", "declined", "timed_out", "cancelled", "refused"] {
        assert!(
            decisions.iter().any(|d| d == wanted),
            "{wanted}: {decisions:?}"
        );
    }
}

#[tokio::test]
async fn forget_shows_and_deletes_one_memory() {
    let setup = Setup::new(Duration::from_secs(10)).await;
    for content in ["Der Nutzer mag Kaffee.", "Der Nutzer hat eine Katze."] {
        setup
            .memory
            .remember(&NewMemory {
                kind: MemoryKind::Fact,
                content: content.into(),
                importance: 0.5,
                tags: vec![],
            })
            .expect("remember");
    }
    setup.memory.set_fact("settings", "{}").expect("fact");
    let mut ws = setup.stage().await;
    let call = setup.call("forget", json!({"about": "Katze"}));
    let (id, text) = question(&mut ws).await;
    assert!(text.contains("Der Nutzer hat eine Katze."), "{text}");
    answer(&mut ws, id, true).await;
    assert!(call.await.expect("call").starts_with("forgotten"));
    let left = setup
        .memory
        .recall(&MemoryQuery::default())
        .expect("recall");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].content, "Der Nutzer mag Kaffee.");
    assert!(setup.memory.get_fact("settings").expect("fact").is_some());

    // What was forgotten does not live on in the audit log.
    setup.audit(1).await;
    let row = &setup.memory.tool_calls(1).expect("audit")[0];
    assert!(!format!("{row:?}").contains("Katze"), "{row:?}");

    let result = setup.call("forget", json!({"about": "Weltraum"})).await;
    assert!(result.expect("call").starts_with("error"));
}
