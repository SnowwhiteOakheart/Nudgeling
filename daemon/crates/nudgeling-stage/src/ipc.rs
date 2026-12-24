//! WebSocket link to the daemon on a thread of its own. Connects again by
//! itself; introduces the stage after every connect.
//!
//! The thread waits on one channel for everything: bytes of the socket (read
//! by a second thread), messages to send, the end. So nothing polls and
//! nothing waits for a timeout.

use std::collections::VecDeque;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use nudgeling_protocol::{DEFAULT_IPC_PORT, DaemonToStage, PROTOCOL_VERSION, StageToDaemon};
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, WebSocket};
use tungstenite::{Error, HandshakeError, Message};

const MIN_BACKOFF: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// The last messages get this long to go out.
const GOODBYE: Duration = Duration::from_millis(300);

/// Called when something waits in [`Client::poll`].
pub type Wake = Box<dyn Fn() + Send>;

#[derive(Debug, Clone, PartialEq)]
pub enum IpcEvent {
    /// The daemon said hello and speaks the same protocol.
    Connected,
    Message(DaemonToStage),
    Disconnected,
}

enum Input {
    /// From the reader of connection number `.0`; `None` = it is closed.
    Bytes(u64, Option<Vec<u8>>),
    Send(StageToDaemon),
    Stop,
}

pub struct Client {
    input: Sender<Input>,
    events: Receiver<IpcEvent>,
    /// Closed once the thread is done.
    done: Receiver<()>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ipc::Client")
    }
}

impl Client {
    /// Connects to `url` (`ws://127.0.0.1:47800`). `hello` comes from
    /// `Stage::hello`; version and token are filled in here.
    ///
    /// # Errors
    /// If the system gives no thread.
    pub fn start(url: &str, hello: StageToDaemon, wake: Wake) -> std::io::Result<Self> {
        let token_file = crate::paths::token_file(port_of(url));
        Self::start_with(url, token_file, hello, wake)
    }

    /// # Errors
    /// If the system gives no thread.
    pub fn start_with(
        url: &str,
        token_file: PathBuf,
        hello: StageToDaemon,
        wake: Wake,
    ) -> std::io::Result<Self> {
        let (input, inbox) = channel();
        let (outbox, events) = channel();
        let (done_sender, done) = channel();
        let mut link = Link {
            url: url.to_owned(),
            token_file,
            hello,
            to_self: input.clone(),
            inbox,
            events: outbox,
            wake,
            connection: 0,
            is_connected: false,
        };
        std::thread::Builder::new()
            .name("ipc".into())
            .spawn(move || {
                let _done: Sender<()> = done_sender;
                link.run();
            })?;
        Ok(Self {
            input,
            events,
            done,
        })
    }

    /// What happened since the last call, in order.
    #[must_use]
    pub fn poll(&self) -> Vec<IpcEvent> {
        self.events.try_iter().collect()
    }

    /// Goes out at once; lost without a connection. A `hello` is also used for
    /// the connects to come.
    pub fn send(&self, message: StageToDaemon) {
        // Fails only if the thread is gone.
        let _ = self.input.send(Input::Send(message));
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.input.send(Input::Stop);
        let _ = self.done.recv_timeout(GOODBYE);
    }
}

fn address_of(url: &str) -> &str {
    let address = url.split_once("://").map_or(url, |(_, rest)| rest);
    address.split('/').next().unwrap_or(address)
}

fn port_of(url: &str) -> u16 {
    address_of(url)
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok())
        .unwrap_or(DEFAULT_IPC_PORT)
}

/// The socket for tungstenite: reads directly during the handshake, afterwards
/// only what the reader has brought.
struct Pipe {
    tcp: TcpStream,
    /// `None` during the handshake.
    received: Option<VecDeque<u8>>,
}

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match &mut self.received {
            None => self.tcp.read(buf),
            Some(bytes) if bytes.is_empty() => Err(ErrorKind::WouldBlock.into()),
            Some(bytes) => bytes.read(buf),
        }
    }
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.tcp.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.tcp.flush()
    }
}

/// Why a connection ended.
enum End {
    Lost,
    Stopped,
}

struct Link {
    url: String,
    token_file: PathBuf,
    hello: StageToDaemon,
    to_self: Sender<Input>,
    inbox: Receiver<Input>,
    events: Sender<IpcEvent>,
    wake: Wake,
    connection: u64,
    /// The daemon said hello.
    is_connected: bool,
}

impl Link {
    fn run(&mut self) {
        let mut backoff = MIN_BACKOFF;
        loop {
            match self.connect() {
                Ok(socket) => {
                    let end = self.talk(socket);
                    if std::mem::take(&mut self.is_connected) {
                        backoff = MIN_BACKOFF;
                        self.report(IpcEvent::Disconnected);
                    }
                    if matches!(end, End::Stopped) {
                        return;
                    }
                }
                Err(err) => tracing::debug!(err, url = self.url, "no daemon"),
            }
            if self.is_stopped_within(backoff) {
                return;
            }
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }

    fn report(&self, event: IpcEvent) {
        if self.events.send(event).is_ok() {
            (self.wake)();
        }
    }

    /// Waits; what is to be sent meanwhile is lost.
    fn is_stopped_within(&mut self, wait: Duration) -> bool {
        let until = Instant::now() + wait;
        loop {
            match self
                .inbox
                .recv_timeout(until.saturating_duration_since(Instant::now()))
            {
                Ok(Input::Stop) | Err(RecvTimeoutError::Disconnected) => return true,
                Ok(Input::Send(message)) => self.keep_hello(&message),
                Ok(Input::Bytes(..)) => {}
                Err(RecvTimeoutError::Timeout) => return false,
            }
        }
    }

    fn keep_hello(&mut self, message: &StageToDaemon) {
        if matches!(message, StageToDaemon::Hello { .. }) {
            self.hello = message.clone();
        }
    }

    fn connect(&mut self) -> Result<WebSocket<Pipe>, String> {
        let address: SocketAddr = address_of(&self.url)
            .to_socket_addrs()
            .map_err(|err| err.to_string())?
            .next()
            .ok_or("no such address")?;
        let tcp =
            TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|err| err.to_string())?;
        let set_up = |tcp: &TcpStream| {
            tcp.set_nodelay(true)?;
            tcp.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
            tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))
        };
        set_up(&tcp).map_err(|err| err.to_string())?;
        let pipe = Pipe {
            tcp,
            received: None,
        };
        let (mut socket, _) =
            tungstenite::client(self.url.as_str(), pipe).map_err(|err| match err {
                HandshakeError::Interrupted(_) => "the handshake takes too long".to_owned(),
                HandshakeError::Failure(err) => err.to_string(),
            })?;
        self.connection += 1;
        self.start_reader(&mut socket)
            .map_err(|err| err.to_string())?;
        Ok(socket)
    }

    fn start_reader(&self, socket: &mut WebSocket<Pipe>) -> std::io::Result<()> {
        let pipe = socket.get_mut();
        pipe.tcp.set_read_timeout(None)?;
        pipe.received = Some(VecDeque::new());
        let (mut tcp, number, inbox) =
            (pipe.tcp.try_clone()?, self.connection, self.to_self.clone());
        std::thread::Builder::new()
            .name("ipc-read".into())
            .spawn(move || {
                let mut buf = [0; 16 * 1024];
                loop {
                    let bytes = match tcp.read(&mut buf) {
                        Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                        Ok(0) | Err(_) => None,
                        Ok(count) => Some(buf[..count].to_vec()),
                    };
                    let is_over = bytes.is_none();
                    if inbox.send(Input::Bytes(number, bytes)).is_err() || is_over {
                        return;
                    }
                }
            })?;
        Ok(())
    }

    fn talk(&mut self, mut socket: WebSocket<Pipe>) -> End {
        let end = self.exchange(&mut socket);
        if matches!(end, End::Stopped) {
            let _ = socket.close(Some(CloseFrame {
                code: CloseCode::Normal,
                reason: "stage shutdown".into(),
            }));
            let _ = socket.flush();
        }
        // Also ends the reader.
        let _ = socket.get_ref().tcp.shutdown(std::net::Shutdown::Both);
        end
    }

    fn exchange(&mut self, socket: &mut WebSocket<Pipe>) -> End {
        let hello = self.hello.clone();
        if !self.write(socket, hello) || !self.read_all(socket) {
            return End::Lost;
        }
        while let Ok(input) = self.inbox.recv() {
            let is_alive = match input {
                Input::Stop => return End::Stopped,
                Input::Send(message) => self.write(socket, message),
                // Of an earlier connection.
                Input::Bytes(number, _) if number != self.connection => true,
                Input::Bytes(_, None) => false,
                Input::Bytes(_, Some(bytes)) => {
                    if let Some(received) = &mut socket.get_mut().received {
                        received.extend(bytes);
                    }
                    self.read_all(socket)
                }
            };
            if !is_alive {
                return End::Lost;
            }
        }
        End::Stopped
    }

    fn write(&mut self, socket: &mut WebSocket<Pipe>, mut message: StageToDaemon) -> bool {
        self.keep_hello(&message);
        if let StageToDaemon::Hello {
            protocol_version,
            token,
            ..
        } = &mut message
        {
            *protocol_version = PROTOCOL_VERSION;
            *token = read_token(&self.token_file);
        }
        let text = match serde_json::to_string(&message) {
            Ok(text) => text,
            Err(err) => {
                tracing::error!(%err, "cannot write a message");
                return true;
            }
        };
        socket
            .send(Message::text(text))
            .inspect_err(|err| tracing::debug!(%err, "cannot send"))
            .is_ok()
    }

    /// Reads what has arrived. False if the connection is over.
    fn read_all(&mut self, socket: &mut WebSocket<Pipe>) -> bool {
        loop {
            match socket.read() {
                Ok(Message::Text(text)) => {
                    if !self.handle(socket, &text) {
                        return false;
                    }
                }
                Ok(_) => {}
                Err(Error::Io(err)) if err.kind() == ErrorKind::WouldBlock => {
                    // Answers to pings.
                    return socket.flush().is_ok();
                }
                Err(_) => return false,
            }
        }
    }

    fn handle(&mut self, socket: &mut WebSocket<Pipe>, text: &str) -> bool {
        match serde_json::from_str(text) {
            Ok(DaemonToStage::Hello {
                protocol_version, ..
            }) => {
                if protocol_version != PROTOCOL_VERSION {
                    tracing::error!(
                        daemon = protocol_version,
                        stage = PROTOCOL_VERSION,
                        "the daemon speaks another protocol"
                    );
                    let code = CloseCode::Library(4000);
                    let _ = socket.close(Some(CloseFrame {
                        code,
                        reason: "protocol mismatch".into(),
                    }));
                    let _ = socket.flush();
                    return false;
                }
                self.is_connected = true;
                self.report(IpcEvent::Connected);
            }
            Ok(message) => self.report(IpcEvent::Message(message)),
            // Of a newer daemon, for example.
            Err(err) => tracing::warn!(%err, "message not understood"),
        }
        true
    }
}

/// Secret of the running daemon; proves that this stage belongs to the user.
fn read_token(file: &Path) -> String {
    match std::fs::read_to_string(file) {
        Ok(token) => token.trim().to_owned(),
        Err(err) => {
            tracing::warn!(%err, file = %file.display(), "no session token");
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    type Server = WebSocket<TcpStream>;

    fn hello() -> StageToDaemon {
        StageToDaemon::Hello {
            protocol_version: 0,
            token: String::new(),
            stage_version: "test".into(),
            process_id: 7,
            overlay_rect: nudgeling_protocol::ScreenRect::new(0, 0, 10, 10),
            screens: Vec::new(),
            guest: false,
        }
    }

    fn accept(listener: &TcpListener) -> Server {
        let (tcp, _) = listener.accept().expect("connection");
        tcp.set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        tungstenite::accept(tcp).expect("handshake")
    }

    fn say(server: &mut Server, message: &DaemonToStage) {
        server
            .send(Message::text(serde_json::to_string(message).expect("json")))
            .expect("send");
    }

    fn daemon_hello(protocol_version: u32) -> DaemonToStage {
        DaemonToStage::Hello {
            protocol_version,
            daemon_version: "test".into(),
        }
    }

    fn hear(server: &mut Server) -> StageToDaemon {
        serde_json::from_str(server.read().expect("message").to_text().expect("text"))
            .expect("json")
    }

    /// A client, its server and a channel that ticks with every wake-up.
    fn start(name: &str) -> (Client, TcpListener, Receiver<()>, PathBuf) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("port");
        let token =
            std::env::temp_dir().join(format!("nudgeling-ipc-{name}-{}", std::process::id()));
        std::fs::write(&token, "secret\n").expect("token");
        let (tick, woken) = channel();
        let url = format!("ws://{}", listener.local_addr().expect("address"));
        let wake = Box::new(move || {
            let _ = tick.send(());
        });
        let client = Client::start_with(&url, token.clone(), hello(), wake).expect("client");
        (client, listener, woken, token)
    }

    /// The next `count` events; every one of them wakes the app.
    fn events(client: &Client, woken: &Receiver<()>, count: usize) -> Vec<IpcEvent> {
        for _ in 0..count {
            woken.recv_timeout(Duration::from_secs(5)).expect("wake-up");
        }
        client.poll()
    }

    #[test]
    fn talks_with_the_daemon_and_comes_back() {
        let (client, listener, woken, token_file) = start("talk");
        let mut server = accept(&listener);
        say(&mut server, &daemon_hello(PROTOCOL_VERSION));
        let StageToDaemon::Hello {
            protocol_version,
            token,
            process_id,
            ..
        } = hear(&mut server)
        else {
            panic!("introduces itself first");
        };
        assert_eq!(
            (protocol_version, token.as_str(), process_id),
            (PROTOCOL_VERSION, "secret", 7)
        );
        assert_eq!(events(&client, &woken, 1), [IpcEvent::Connected]);

        // While the client waits for the daemon.
        let sent = Instant::now();
        client.send(StageToDaemon::RequestMemories);
        assert_eq!(hear(&mut server), StageToDaemon::RequestMemories);
        assert!(
            sent.elapsed() < Duration::from_millis(500),
            "goes out at once"
        );

        server
            .send(Message::text(r#"{"type":"from_the_future"}"#))
            .expect("send");
        server.send(Message::Ping(vec![1].into())).expect("ping");
        say(&mut server, &DaemonToStage::ClickSwitchReady);
        assert_eq!(
            events(&client, &woken, 1),
            [IpcEvent::Message(DaemonToStage::ClickSwitchReady)]
        );
        assert!(matches!(server.read(), Ok(Message::Pong(_))));

        let mut moved = hello();
        if let StageToDaemon::Hello { process_id, .. } = &mut moved {
            *process_id = 8;
        }
        client.send(moved);
        assert!(matches!(
            hear(&mut server),
            StageToDaemon::Hello { process_id: 8, .. }
        ));
        drop(server);
        assert_eq!(events(&client, &woken, 1), [IpcEvent::Disconnected]);
        let mut server = accept(&listener);
        assert!(
            matches!(
                hear(&mut server),
                StageToDaemon::Hello { process_id: 8, .. }
            ),
            "remembers the new one"
        );

        client.send(StageToDaemon::QuitRequested);
        drop(client);
        assert_eq!(
            hear(&mut server),
            StageToDaemon::QuitRequested,
            "the last words arrive"
        );
        assert!(
            matches!(server.read(), Ok(Message::Close(_))),
            "says goodbye"
        );
        let _ = std::fs::remove_file(token_file);
    }

    #[test]
    fn refuses_another_protocol() {
        let (client, listener, _woken, token_file) = start("version");
        let mut server = accept(&listener);
        say(&mut server, &daemon_hello(PROTOCOL_VERSION + 1));
        assert!(matches!(hear(&mut server), StageToDaemon::Hello { .. }));
        let Ok(Message::Close(Some(frame))) = server.read() else {
            panic!("closes")
        };
        assert_eq!(u16::from(frame.code), 4000);
        assert!(client.poll().is_empty(), "never was connected");
        let _ = std::fs::remove_file(token_file);
    }

    #[test]
    fn reads_the_address() {
        assert_eq!(port_of("ws://127.0.0.1:4711"), 4711);
        assert_eq!(port_of("ws://127.0.0.1:4711/x"), 4711);
        assert_eq!(port_of("ws://localhost"), DEFAULT_IPC_PORT);
    }
}
