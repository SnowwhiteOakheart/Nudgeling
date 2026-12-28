//! Loopback WebSocket IPC server.
//!
//! * Binds to loopback only; non-loopback addresses are rejected.
//! * Rejects handshakes carrying an `Origin` header, so web pages in a
//!   browser cannot talk to the daemon (the stage does not send `Origin`).
//! * Every connection must start with [`StageToDaemon::Hello`] carrying the
//!   matching [`PROTOCOL_VERSION`] and the [`SessionToken`] of this run.
//! * Outbound messages are broadcast to all connected stages; inbound
//!   messages are re-published as [`StageEvent`]s on the [`StageHub`].

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, bail, ensure};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use nudgeling_protocol::codec::{Codec, Frame, JsonCodec};
use nudgeling_protocol::{CardPick, DaemonToStage, PROTOCOL_VERSION, StageToDaemon};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio_tungstenite::accept_hdr_async;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_util::sync::CancellationToken;

use crate::session_token::{SessionToken, token_file};

/// Identifies one stage connection.
pub type ClientId = u64;

/// How long a fresh connection may take to send its `hello`.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Pause after a connection could not be accepted.
const ACCEPT_AGAIN: Duration = Duration::from_millis(200);
/// Broadcast channel capacity (≈4 s of 60 Hz window updates).
const CHANNEL_CAPACITY: usize = 256;

/// A message received from a stage.
#[derive(Debug, Clone)]
pub struct StageEvent {
    /// Sending connection.
    pub client: ClientId,
    /// Decoded message.
    pub message: StageToDaemon,
}

/// A command from another program of the user, and where its answer goes.
pub type RemoteCommand = (String, tokio::sync::oneshot::Sender<String>);
/// Takes such commands.
pub type RemoteConsole = tokio::sync::mpsc::Sender<RemoteCommand>;

/// Runs `line` in the daemon that listens on `port`.
///
/// # Errors
/// No daemon there, or it does not answer.
pub async fn send_command(port: u16, line: &str) -> anyhow::Result<String> {
    let token = tokio::fs::read_to_string(token_file(port))
        .await
        .context("Nudgeling is not running")?;
    ask_console(SocketAddr::from(([127, 0, 0, 1], port)), token.trim(), line).await
}

/// Like [`send_command`] for a known address and token.
///
/// # Errors
/// As there.
pub async fn ask_console(addr: SocketAddr, token: &str, line: &str) -> anyhow::Result<String> {
    let codec = JsonCodec;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}"))
        .await
        .context("Nudgeling is not running")?;
    let command = StageToDaemon::Console {
        token: token.to_owned(),
        line: line.to_owned(),
    };
    if let Frame::Text(text) = codec.encode(&command)? {
        ws.send(Message::Text(text.into())).await?;
    }
    while let Some(frame) = ws.next().await {
        let Message::Text(text) = frame? else {
            continue;
        };
        let answer = codec.decode::<DaemonToStage>(&Frame::Text(text.as_str().to_owned()));
        if let Ok(DaemonToStage::ConsoleAnswer { text }) = answer {
            return Ok(text);
        }
    }
    bail!("Nudgeling hung up without an answer")
}

/// Fan-out hub between daemon subsystems and connected stages.
#[derive(Debug, Clone)]
pub struct StageHub {
    outbound: broadcast::Sender<DaemonToStage>,
    inbound: broadcast::Sender<StageEvent>,
    connected: Arc<AtomicUsize>,
}

impl Default for StageHub {
    fn default() -> Self {
        Self::new()
    }
}

impl StageHub {
    /// Creates an empty hub.
    #[must_use]
    pub fn new() -> Self {
        let (outbound, _) = broadcast::channel(CHANNEL_CAPACITY);
        let (inbound, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            outbound,
            inbound,
            connected: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Sends a message to all connected stages (dropped if none).
    pub fn send(&self, message: DaemonToStage) {
        // `Err` only means "no stage connected", which is fine.
        let _ = self.outbound.send(message);
    }

    /// What the stages get.
    pub(crate) fn subscribe_commands(&self) -> broadcast::Receiver<DaemonToStage> {
        self.outbound.subscribe()
    }

    /// As if a stage had connected.
    #[cfg(test)]
    pub(crate) fn pretend_stage(&self) {
        self.connected.fetch_add(1, Ordering::AcqRel);
    }

    /// The user said what could have been clicked on the stage as well.
    pub(crate) fn picks_card(&self, step: u32, pick: CardPick) {
        let message = StageToDaemon::CardMove { step, pick };
        self.publish_event(StageEvent { client: 0, message });
    }

    /// As if a stage had sent this.
    #[cfg(test)]
    pub(crate) fn pretend_event(&self, message: StageToDaemon) {
        self.publish_event(StageEvent { client: 1, message });
    }

    /// Subscribes to messages coming from stages.
    #[must_use]
    pub fn subscribe_events(&self) -> broadcast::Receiver<StageEvent> {
        self.inbound.subscribe()
    }

    /// Number of stages that completed the hello handshake.
    #[must_use]
    pub fn connected_stages(&self) -> usize {
        self.connected.load(Ordering::Acquire)
    }

    /// As if a stage had connected.
    #[cfg(test)]
    pub(crate) fn has_stage_for_test(&self) {
        self.connected.fetch_add(1, Ordering::AcqRel);
    }

    fn publish_event(&self, mut event: StageEvent) {
        // The stage repeats its hello when the monitors change; the token is
        // nobody's business behind this point.
        if let StageToDaemon::Hello { token, .. } = &mut event.message {
            token.clear();
        }
        let _ = self.inbound.send(event);
    }
}

/// Decrements the connected-stage counter when a session ends.
struct ConnectedGuard(Arc<AtomicUsize>);

impl Drop for ConnectedGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The bound IPC server.
#[derive(Debug)]
pub struct IpcServer {
    listener: TcpListener,
    hub: StageHub,
    /// For stages that show a visitor.
    guests: StageHub,
    token: Arc<SessionToken>,
    console: Option<RemoteConsole>,
    next_client: AtomicU64,
}

impl IpcServer {
    /// Binds the server. Only loopback addresses are accepted.
    ///
    /// # Errors
    /// Non-loopback address or bind failure.
    pub async fn bind(addr: SocketAddr, hub: StageHub) -> anyhow::Result<Self> {
        if !addr.ip().is_loopback() {
            bail!("refusing to bind IPC server to non-loopback address {addr}");
        }
        let listener = TcpListener::bind(addr)
            .await
            .with_context(|| format!("failed to bind IPC server on {addr}"))?;
        Ok(Self {
            listener,
            hub,
            guests: StageHub::new(),
            token: Arc::new(SessionToken::generate()?),
            console: None,
            next_client: AtomicU64::new(1),
        })
    }

    /// Commands of other programs of this user go to `console`.
    #[must_use]
    pub fn with_console(mut self, console: RemoteConsole) -> Self {
        self.console = Some(console);
        self
    }

    /// Where stages connect that show a visitor (`guest` in their hello).
    #[must_use]
    pub fn guests(&self) -> StageHub {
        self.guests.clone()
    }

    /// Binds like [`Self::bind`] and leaves the token where the stage of this
    /// user looks for it.
    ///
    /// # Errors
    /// As [`Self::bind`], or if the token file cannot be written.
    pub async fn bind_for_user(addr: SocketAddr, hub: StageHub) -> anyhow::Result<Self> {
        let server = Self::bind(addr, hub).await?;
        let path = token_file(server.local_addr()?.port());
        let token = Arc::clone(&server.token);
        tokio::task::spawn_blocking(move || token.write_to(&path)).await??;
        Ok(server)
    }

    /// The token a stage must present.
    #[must_use]
    pub fn token(&self) -> &SessionToken {
        &self.token
    }

    /// Actual bound address (useful with port 0).
    ///
    /// # Errors
    /// Socket query failure.
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Accepts connections until `shutdown` is cancelled.
    pub async fn run(self, shutdown: CancellationToken) {
        tracing::info!(addr = ?self.listener.local_addr().ok(), "IPC server listening");
        loop {
            let accepted = tokio::select! {
                () = shutdown.cancelled() => break,
                accepted = self.listener.accept() => accepted,
            };
            match accepted {
                Ok((stream, peer)) => {
                    let client = self.next_client.fetch_add(1, Ordering::Relaxed);
                    let hubs = [self.hub.clone(), self.guests.clone()];
                    let token = Arc::clone(&self.token);
                    let console = self.console.clone();
                    let shutdown = shutdown.clone();
                    tokio::spawn(async move {
                        if let Err(err) =
                            handle_connection(stream, client, hubs, &token, console, shutdown).await
                        {
                            tracing::warn!(client, %peer, "stage connection ended: {err:#}");
                        } else {
                            tracing::info!(client, %peer, "stage disconnected");
                        }
                    });
                }
                Err(err) => {
                    tracing::warn!(%err, "accept failed");
                    // Mostly it fails again at once, e.g. without free handles.
                    tokio::select! {
                        () = shutdown.cancelled() => break,
                        () = tokio::time::sleep(ACCEPT_AGAIN) => {}
                    }
                }
            }
        }
    }
}

#[allow(clippy::result_large_err)] // signature dictated by tungstenite
fn reject_browser_origins(
    request: &Request,
    response: Response,
) -> Result<Response, ErrorResponse> {
    if request.headers().contains_key("origin") {
        let mut error = ErrorResponse::new(Some("browser origins are not allowed".into()));
        *error.status_mut() = StatusCode::FORBIDDEN;
        return Err(error);
    }
    Ok(response)
}

async fn send_message<S>(
    sink: &mut S,
    codec: &JsonCodec,
    message: &DaemonToStage,
) -> anyhow::Result<()>
where
    S: Sink<Message, Error = tungstenite::Error> + Unpin,
{
    let ws_message = match codec.encode(message)? {
        Frame::Text(text) => Message::Text(text.into()),
        Frame::Binary(bytes) => Message::Binary(bytes.into()),
    };
    sink.send(ws_message).await.context("websocket send failed")
}

/// Reads the next decodable stage message; `None` on close. Malformed
/// messages are logged and skipped (one bad message must not kill the link).
async fn next_message<S>(source: &mut S, codec: &JsonCodec) -> anyhow::Result<Option<StageToDaemon>>
where
    S: Stream<Item = Result<Message, tungstenite::Error>> + Unpin,
{
    while let Some(frame) = source.next().await {
        let frame = match frame.context("websocket receive failed")? {
            Message::Text(text) => Frame::Text(text.as_str().to_owned()),
            Message::Binary(bytes) => Frame::Binary(bytes.to_vec()),
            Message::Close(_) => return Ok(None),
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
        };
        match codec.decode::<StageToDaemon>(&frame) {
            Ok(message) => return Ok(Some(message)),
            Err(err) => tracing::warn!(%err, "ignoring malformed stage message"),
        }
    }
    Ok(None)
}

async fn handle_connection(
    stream: TcpStream,
    client: ClientId,
    [home, guests]: [StageHub; 2],
    token: &SessionToken,
    console: Option<RemoteConsole>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    stream.set_nodelay(true)?;
    let handshake = accept_hdr_async(stream, reject_browser_origins);
    let ws = tokio::time::timeout(HELLO_TIMEOUT, handshake)
        .await
        .context("no websocket handshake in time")?
        .context("websocket handshake failed")?;
    let (mut sink, mut source) = ws.split();
    let codec = JsonCodec;

    // Subscribe before the handshake so nothing sent afterwards is missed.
    let mut outbound = home.outbound.subscribe();
    let mut hub = home;
    send_message(
        &mut sink,
        &codec,
        &DaemonToStage::Hello {
            protocol_version: PROTOCOL_VERSION,
            daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
        },
    )
    .await?;

    let mut hello = tokio::time::timeout(HELLO_TIMEOUT, next_message(&mut source, &codec))
        .await
        .context("stage did not send hello in time")??
        .context("stage closed before hello")?;
    match &mut hello {
        StageToDaemon::Hello {
            protocol_version,
            token: presented,
            guest,
            ..
        } => {
            ensure!(
                *protocol_version == PROTOCOL_VERSION,
                "protocol mismatch: stage {protocol_version}, daemon {PROTOCOL_VERSION}"
            );
            // Taken out: nobody behind this point needs it, logs least of all.
            let presented = std::mem::take(presented);
            ensure!(token.matches(&presented), "wrong or missing session token");
            if *guest {
                outbound = guests.outbound.subscribe();
                hub = guests;
            }
        }
        StageToDaemon::Console {
            token: presented,
            line,
        } => {
            ensure!(token.matches(presented), "wrong or missing session token");
            let console = console.context("this daemon takes no commands")?;
            let (answer, answered) = tokio::sync::oneshot::channel();
            console.send((std::mem::take(line), answer)).await?;
            let text = tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                text = answered => text.unwrap_or_default(),
            };
            send_message(&mut sink, &codec, &DaemonToStage::ConsoleAnswer { text }).await?;
            let _ = sink.send(Message::Close(None)).await;
            return Ok(());
        }
        _ => bail!("expected hello as the first message"),
    }
    hub.connected.fetch_add(1, Ordering::AcqRel);
    let _guard = ConnectedGuard(Arc::clone(&hub.connected));
    tracing::info!(client, ?hello, "stage connected");
    hub.publish_event(StageEvent {
        client,
        message: hello,
    });

    loop {
        tokio::select! {
            () = shutdown.cancelled() => {
                let _ = sink.send(Message::Close(None)).await;
                return Ok(());
            }
            out = outbound.recv() => match out {
                Ok(message) => send_message(&mut sink, &codec, &message).await?,
                Err(RecvError::Lagged(skipped)) => {
                    tracing::warn!(client, skipped, "stage too slow, dropped messages");
                }
                Err(RecvError::Closed) => return Ok(()),
            },
            incoming = next_message(&mut source, &codec) => match incoming? {
                Some(message) => hub.publish_event(StageEvent { client, message }),
                None => return Ok(()),
            },
        }
    }
}
