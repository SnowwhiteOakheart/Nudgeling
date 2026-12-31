//! The side of the device: finds the computer, stays connected while the app is
//! open, and tells in between what came in. Works on a thread of its own; whoever
//! draws asks it for news with every frame.

use std::net::SocketAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;

use crate::code::PairingCode;
use crate::discovery::{self, Wanted};
use crate::keys::{Keys, PublicKey};
use crate::messages::{ToDevice, ToHome};
use crate::secure::{self, Callee, Line};
use crate::{LinkError, PORT};

/// A computer that does not answer by then is not there.
const CONNECTS_WITHIN: Duration = Duration::from_secs(3);
const FINDS_WITHIN: Duration = Duration::from_secs(3);
/// Both sides say this often that they are there ...
pub const PING_EVERY: Duration = Duration::from_secs(10);
/// ... and count as gone after so long without a word.
pub const GONE_AFTER: Duration = Duration::from_secs(25);
/// Pauses between two attempts.
const PAUSES: [u64; 5] = [2, 4, 8, 15, 30];

/// The computer a device was paired with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Home {
    /// Its key.
    pub key: PublicKey,
    /// Where it was last.
    pub address: Option<SocketAddr>,
}

/// Whom to connect with.
#[derive(Debug, Clone)]
pub enum Target {
    /// A computer that shows this code. `address`: typed in by the user, for
    /// networks in which nobody can be found.
    New {
        /// The code.
        code: PairingCode,
        /// `192.168.1.5` or with a port.
        address: Option<String>,
    },
    /// The one it was paired with.
    Known(Home),
}

/// Why a pairing came to nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No computer that waits for a device.
    NobodyThere,
    /// Another code.
    WrongCode,
}

/// What the device hears of.
#[derive(Debug)]
pub enum Event {
    /// Now comes [`ToHome::Hello`]. Whether a new pairing worked tells the first
    /// message.
    Connected(Home),
    /// Something came in, and what hangs on it.
    Message(Box<ToDevice>, Vec<u8>),
    /// The computer is gone; it is looked for again by itself.
    Lost,
    /// The pairing came to nothing, and nothing goes on.
    Refused(Refusal),
}

/// The connection of a device. Ends when dropped.
#[derive(Debug)]
pub struct Client {
    orders: UnboundedSender<(ToHome, Vec<u8>)>,
    events: UnboundedReceiver<Event>,
}

impl Client {
    /// Begins to look for `target`.
    ///
    /// # Errors
    /// The system gives no thread.
    pub fn start(keys: Keys, target: Target) -> Result<Self, LinkError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (orders, orders_in) = unbounded_channel();
        let (events_out, events) = unbounded_channel();
        std::thread::Builder::new()
            .name("nudgeling-link".into())
            .spawn(move || runtime.block_on(run(keys, target, orders_in, events_out)))?;
        Ok(Self { orders, events })
    }

    /// Lost if there is no connection right now.
    pub fn send(&self, message: ToHome, blob: Vec<u8>) {
        let _ = self.orders.send((message, blob));
    }

    /// For whoever has something to send from another thread, as a microphone.
    #[must_use]
    pub fn sender(&self) -> UnboundedSender<(ToHome, Vec<u8>)> {
        self.orders.clone()
    }

    /// What happened since the last time, one after the other.
    pub fn poll(&mut self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

type Orders = UnboundedReceiver<(ToHome, Vec<u8>)>;

/// Until the [`Client`] is dropped.
async fn run(keys: Keys, target: Target, mut orders: Orders, events: UnboundedSender<Event>) {
    let mut home = match target {
        Target::Known(home) => home,
        Target::New { code, address } => {
            let paired = tokio::select! {
                () = is_dropped(&mut orders) => return,
                paired = pair(&keys, &code, address.as_deref()) => paired,
            };
            let (home, line) = match paired {
                Ok(paired) => paired,
                Err(err) => {
                    tracing::info!(%err, "not paired");
                    let _ = events.send(Event::Refused(Refusal::NobodyThere));
                    return;
                }
            };
            let Some(answered) = talk(line, &home, &mut orders, &events).await else {
                return;
            };
            if !answered {
                // It hangs up at once if the code was another one.
                let _ = events.send(Event::Refused(Refusal::WrongCode));
                return;
            }
            let _ = events.send(Event::Lost);
            home
        }
    };
    let mut failures = 0;
    loop {
        let reached = tokio::select! {
            () = is_dropped(&mut orders) => return,
            reached = reach(&keys, &mut home) => reached,
        };
        match reached {
            Ok(line) => {
                let Some(answered) = talk(line, &home, &mut orders, &events).await else {
                    return;
                };
                let _ = events.send(Event::Lost);
                if answered {
                    failures = 0;
                }
            }
            Err(err) => tracing::debug!(%err, "the computer is not there"),
        }
        let pause = PAUSES[failures.min(PAUSES.len() - 1)];
        failures += 1;
        tokio::select! {
            () = is_dropped(&mut orders) => return,
            () = tokio::time::sleep(Duration::from_secs(pause)) => {}
        }
    }
}

/// Waits for the end; what should be sent meanwhile is lost.
async fn is_dropped(orders: &mut Orders) {
    while orders.recv().await.is_some() {}
}

async fn connect(address: SocketAddr) -> Result<TcpStream, LinkError> {
    match tokio::time::timeout(CONNECTS_WITHIN, TcpStream::connect(address)).await {
        Ok(stream) => Ok(stream?),
        Err(_) => Err(LinkError::TimedOut),
    }
}

async fn pair(
    keys: &Keys,
    code: &PairingCode,
    typed: Option<&str>,
) -> Result<(Home, Line), LinkError> {
    let address = match typed.map(str::trim).filter(|typed| !typed.is_empty()) {
        Some(typed) => address_of(typed).await?,
        None => discovery::find(Wanted::Pairing, discovery::everybody(), FINDS_WITHIN).await?,
    };
    let line = secure::call(connect(address).await?, keys, Callee::New(code)).await?;
    let home = Home {
        key: line.peer,
        address: Some(address),
    };
    Ok((home, line))
}

/// Only at home, whatever was typed.
async fn address_of(typed: &str) -> Result<SocketAddr, LinkError> {
    let found: Vec<_> = if let Ok(ip) = typed.parse() {
        vec![SocketAddr::new(ip, PORT)]
    } else if typed.contains(':') {
        tokio::net::lookup_host(typed).await?.collect()
    } else {
        tokio::net::lookup_host((typed, PORT)).await?.collect()
    };
    let at_home = found
        .into_iter()
        .find(|address| discovery::is_at_home(address.ip()));
    at_home.ok_or(LinkError::Foreign)
}

/// Where it was last, otherwise wherever it answers.
async fn reach(keys: &Keys, home: &mut Home) -> Result<Line, LinkError> {
    if let Some(address) = home.address {
        let there =
            async { secure::call(connect(address).await?, keys, Callee::Known(home.key)).await };
        if let Ok(line) = there.await {
            return Ok(line);
        }
    }
    let wanted = Wanted::Known(home.key);
    let address = discovery::find(wanted, discovery::everybody(), FINDS_WITHIN).await?;
    let line = secure::call(connect(address).await?, keys, Callee::Known(home.key)).await?;
    home.address = Some(address);
    Ok(line)
}

/// Passes on what goes in and out until the line is dead: `true` if the other
/// side ever said something. `None`: the [`Client`] was dropped.
async fn talk(
    line: Line,
    home: &Home,
    orders: &mut Orders,
    events: &UnboundedSender<Event>,
) -> Option<bool> {
    // What was meant for an earlier connection.
    while orders.try_recv().is_ok() {}
    let _ = events.send(Event::Connected(home.clone()));
    let mut messages = line.reader.into_messages::<ToDevice>();
    let mut writer = line.writer;
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.reset();
    let mut answered = false;
    let mut heard = Instant::now();
    loop {
        let sent = tokio::select! {
            order = orders.recv() => {
                let (message, blob) = order?;
                writer.send(&message, &blob).await
            }
            message = messages.next() => match message {
                Ok((message, blob)) => {
                    answered = true;
                    heard = Instant::now();
                    if message != ToDevice::Ping {
                        let _ = events.send(Event::Message(Box::new(message), blob));
                    }
                    Ok(())
                }
                Err(err) => Err(err),
            },
            _ = ping.tick() => writer.send(&ToHome::Ping, &[]).await,
            () = tokio::time::sleep_until(heard + GONE_AFTER) => Err(LinkError::TimedOut),
        };
        if let Err(err) = sent {
            tracing::info!(%err, "the connection is over");
            return Some(answered);
        }
    }
}
