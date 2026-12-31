//! The encrypted line between two sides, by the Noise protocol.
//!
//! Pairing: `XXpsk3`, in which both show their keys and prove that they know the
//! code. Whoever does not know it gets one guess and nothing to try others on.
//! Later: `IK`, in which the device calls exactly the computer it was paired
//! with, and that one lets in only keys it knows. Nothing is sent before both
//! are certain, so that a recorded beginning is worth nothing.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use snow::{Builder, HandshakeState, StatelessTransportState};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::keys::{KEY, Keys, PublicKey};
use crate::{LinkError, PairingCode};

const PATTERN_NEW: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
pub(crate) const PATTERN_KNOWN: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
/// What a connection begins with, and what both mix into the encryption.
const GREETING: [u8; 5] = *b"NDGL\x01";
const NEW: u8 = 0;
const KNOWN: u8 = 1;
/// Both have to be certain of each other after so long.
const HANDSHAKE: Duration = Duration::from_secs(5);
/// Nobody who is not let in yet sends more than this at once.
const LONGEST_HANDSHAKE: usize = 256;
/// Noise encrypts at most 65535 bytes at once, with 16 of its own.
const PIECE: usize = 60_000;
const TAG: usize = 16;
/// The longest message, with what hangs on it.
pub const LONGEST: usize = 2 << 20;
/// So long a message may take to get out before the line counts as dead.
const SENDS_WITHIN: Duration = Duration::from_secs(20);

/// Whom a device calls.
#[derive(Debug, Clone, Copy)]
pub enum Callee<'a> {
    /// Whoever shows this code.
    New(&'a PairingCode),
    /// The one it was paired with.
    Known(PublicKey),
}

/// Who is let in.
pub trait Door: Send + Sync {
    /// The code, if a pairing is open.
    fn code(&self) -> Option<PairingCode>;
    /// Somebody tried another one.
    fn wrong_code(&self);
    /// Whether this device was paired before.
    fn knows(&self, device: &PublicKey) -> bool;
}

/// A line on which both are certain of each other.
#[derive(Debug)]
pub struct Line {
    /// What comes in.
    pub reader: Reader,
    /// What goes out.
    pub writer: Writer,
    /// Who is there.
    pub peer: PublicKey,
    /// Let in with the code just now.
    pub is_new: bool,
}

/// Calls the other side.
///
/// # Errors
/// Nobody there, or not the one that was meant.
pub async fn call(stream: TcpStream, keys: &Keys, callee: Callee<'_>) -> Result<Line, LinkError> {
    in_time(call_now(stream, keys, callee)).await
}

/// Answers a call.
///
/// # Errors
/// Nobody that `door` lets in.
pub async fn answer(stream: TcpStream, keys: &Keys, door: &dyn Door) -> Result<Line, LinkError> {
    in_time(answer_now(stream, keys, door)).await
}

async fn in_time<T>(act: impl Future<Output = Result<T, LinkError>>) -> Result<T, LinkError> {
    (tokio::time::timeout(HANDSHAKE, act).await).unwrap_or(Err(LinkError::TimedOut))
}

/// `[greeting][mode]`, part of the encryption: nobody can turn one into the other.
fn beginning(mode: u8) -> [u8; 6] {
    let mut all = [mode; 6];
    all[..5].copy_from_slice(&GREETING);
    all
}

async fn call_now(
    mut stream: TcpStream,
    keys: &Keys,
    callee: Callee<'_>,
) -> Result<Line, LinkError> {
    stream.set_nodelay(true)?;
    let (mode, mut noise) = match callee {
        Callee::New(code) => {
            let begin = beginning(NEW);
            let noise = Builder::new(PATTERN_NEW.parse()?)
                .prologue(&begin)?
                .local_private_key(&keys.private)?
                .psk(3, &code.secret())?
                .build_initiator()?;
            (NEW, noise)
        }
        Callee::Known(peer) => {
            let begin = beginning(KNOWN);
            let noise = Builder::new(PATTERN_KNOWN.parse()?)
                .prologue(&begin)?
                .local_private_key(&keys.private)?
                .remote_public_key(&peer.0)?
                .build_initiator()?;
            (KNOWN, noise)
        }
    };
    stream.write_all(&beginning(mode)).await?;
    say(&mut stream, &mut noise).await?;
    hear(&mut stream, &mut noise).await?;
    if mode == NEW {
        say(&mut stream, &mut noise).await?;
    }
    into_line(stream, noise, mode == NEW)
}

async fn answer_now(
    mut stream: TcpStream,
    keys: &Keys,
    door: &dyn Door,
) -> Result<Line, LinkError> {
    stream.set_nodelay(true)?;
    let mut begin = [0; 6];
    stream.read_exact(&mut begin).await?;
    if begin[..5] != GREETING {
        return Err(LinkError::Foreign);
    }
    match begin[5] {
        NEW => {
            let code = door.code().ok_or(LinkError::NotPairing)?;
            let mut noise = Builder::new(PATTERN_NEW.parse()?)
                .prologue(&begin)?
                .local_private_key(&keys.private)?
                .psk(3, &code.secret())?
                .build_responder()?;
            hear(&mut stream, &mut noise).await?;
            say(&mut stream, &mut noise).await?;
            match hear(&mut stream, &mut noise).await {
                Err(LinkError::Noise(_)) => {
                    door.wrong_code();
                    return Err(LinkError::WrongCode);
                }
                other => other?,
            }
            // Two at once, or it has run out meanwhile.
            if door.code().is_none_or(|now| now != code) {
                return Err(LinkError::NotPairing);
            }
            into_line(stream, noise, true)
        }
        KNOWN => {
            let mut noise = Builder::new(PATTERN_KNOWN.parse()?)
                .prologue(&begin)?
                .local_private_key(&keys.private)?
                .build_responder()?;
            hear(&mut stream, &mut noise).await?;
            if !door.knows(&peer_of(&noise)?) {
                return Err(LinkError::Stranger);
            }
            say(&mut stream, &mut noise).await?;
            into_line(stream, noise, false)
        }
        _ => Err(LinkError::Foreign),
    }
}

async fn say(stream: &mut TcpStream, noise: &mut HandshakeState) -> Result<(), LinkError> {
    let mut buffer = [0; LONGEST_HANDSHAKE];
    let length = noise.write_message(&[], &mut buffer)?;
    stream.write_u16(short(length)?).await?;
    stream.write_all(&buffer[..length]).await?;
    Ok(())
}

async fn hear(stream: &mut TcpStream, noise: &mut HandshakeState) -> Result<(), LinkError> {
    let length = usize::from(stream.read_u16().await?);
    if length > LONGEST_HANDSHAKE {
        return Err(LinkError::TooLong);
    }
    let mut buffer = [0; LONGEST_HANDSHAKE];
    stream.read_exact(&mut buffer[..length]).await?;
    let mut nothing = [0; LONGEST_HANDSHAKE];
    noise.read_message(&buffer[..length], &mut nothing)?;
    Ok(())
}

fn short(length: usize) -> Result<u16, LinkError> {
    u16::try_from(length).map_err(|_| LinkError::TooLong)
}

fn peer_of(noise: &HandshakeState) -> Result<PublicKey, LinkError> {
    let key = noise.get_remote_static().ok_or(LinkError::Foreign)?;
    let key: [u8; KEY] = key.try_into().map_err(|_| LinkError::Foreign)?;
    Ok(PublicKey(key))
}

fn into_line(stream: TcpStream, noise: HandshakeState, is_new: bool) -> Result<Line, LinkError> {
    let peer = peer_of(&noise)?;
    let noise = Arc::new(noise.into_stateless_transport_mode()?);
    let (reading, writing) = stream.into_split();
    Ok(Line {
        reader: Reader {
            stream: reading,
            noise: Arc::clone(&noise),
            count: 0,
        },
        writer: Writer {
            stream: writing,
            noise,
            count: 0,
        },
        peer,
        is_new,
    })
}

/// The side of a [`Line`] that hears.
#[derive(Debug)]
pub struct Reader {
    stream: OwnedReadHalf,
    noise: Arc<StatelessTransportState>,
    /// Each piece has its number, so none can be left out, repeated or moved.
    count: u64,
}

/// The side of a [`Line`] that speaks.
#[derive(Debug)]
pub struct Writer {
    stream: OwnedWriteHalf,
    noise: Arc<StatelessTransportState>,
    count: u64,
}

impl Writer {
    /// Sends a message and what hangs on it (sound, a piece of a file).
    ///
    /// # Errors
    /// The line is dead.
    pub async fn send<T: Serialize>(&mut self, message: &T, blob: &[u8]) -> Result<(), LinkError> {
        let json = serde_json::to_vec(message)?;
        let length = u32::try_from(json.len()).map_err(|_| LinkError::TooLong)?;
        let mut whole = Vec::with_capacity(4 + json.len() + blob.len());
        whole.extend_from_slice(&length.to_be_bytes());
        whole.extend_from_slice(&json);
        whole.extend_from_slice(blob);
        if whole.len() > LONGEST {
            return Err(LinkError::TooLong);
        }
        let mut sealed = Vec::with_capacity(whole.len() + whole.len() / PIECE * 32 + 64);
        let mut pieces = whole.chunks(PIECE).peekable();
        while let Some(piece) = pieces.next() {
            let goes_on = u8::from(pieces.peek().is_some());
            let plain = [&[goes_on], piece].concat();
            let mut buffer = vec![0; plain.len() + TAG];
            let length = (self.noise).write_message(self.count, &plain, &mut buffer)?;
            self.count += 1;
            sealed.extend_from_slice(&short(length)?.to_be_bytes());
            sealed.extend_from_slice(&buffer[..length]);
        }
        match tokio::time::timeout(SENDS_WITHIN, self.stream.write_all(&sealed)).await {
            Ok(sent) => Ok(sent?),
            Err(_) => Err(LinkError::TimedOut),
        }
    }
}

impl Reader {
    /// The next message. Not to be given up halfway, see [`Self::into_messages`].
    async fn next<T: DeserializeOwned>(&mut self) -> Result<Option<(T, Vec<u8>)>, LinkError> {
        let mut whole = Vec::new();
        loop {
            let length = usize::from(self.stream.read_u16().await?);
            let mut sealed = vec![0; length];
            self.stream.read_exact(&mut sealed).await?;
            let mut plain = vec![0; length];
            let length = (self.noise).read_message(self.count, &sealed, &mut plain)?;
            self.count += 1;
            let (goes_on, piece) = plain[..length].split_first().ok_or(LinkError::Foreign)?;
            if whole.len() + piece.len() > LONGEST {
                return Err(LinkError::TooLong);
            }
            whole.extend_from_slice(piece);
            if *goes_on == 0 {
                break;
            }
        }
        let (length, rest) = whole.split_first_chunk().ok_or(LinkError::Foreign)?;
        let length = u32::from_be_bytes(*length) as usize;
        let (json, blob) = rest.split_at_checked(length).ok_or(LinkError::Foreign)?;
        match serde_json::from_slice(json) {
            Ok(message) => Ok(Some((message, blob.to_vec()))),
            Err(err) => {
                // From a newer version: no reason to hang up.
                tracing::debug!(%err, "a message nobody here understands");
                Ok(None)
            }
        }
    }

    /// The messages one after the other, read by a task of its own that ends
    /// with the last error or when this is dropped.
    #[must_use]
    pub fn into_messages<T: DeserializeOwned + Send + 'static>(mut self) -> Messages<T> {
        // Whoever is slow lets the other side wait.
        let (sender, messages) = mpsc::channel(32);
        let mut task = JoinSet::new();
        task.spawn(async move {
            loop {
                let next = self.next().await;
                let is_over = next.is_err();
                if let Some(message) = next.transpose() {
                    let is_heard = sender.send(message).await.is_ok();
                    if is_over || !is_heard {
                        return;
                    }
                }
            }
        });
        Messages {
            messages,
            _task: task,
        }
    }
}

/// See [`Reader::into_messages`].
#[derive(Debug)]
pub struct Messages<T> {
    messages: mpsc::Receiver<Result<(T, Vec<u8>), LinkError>>,
    _task: JoinSet<()>,
}

impl<T> Messages<T> {
    /// The next one and what hangs on it; may be given up at any time.
    ///
    /// # Errors
    /// The line is dead, or somebody tampered with it.
    pub async fn next(&mut self) -> Result<(T, Vec<u8>), LinkError> {
        let closed = || LinkError::Io(std::io::ErrorKind::UnexpectedEof.into());
        self.messages.recv().await.unwrap_or_else(|| Err(closed()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::net::TcpListener;

    use super::*;

    #[derive(Default)]
    struct Test {
        code: Mutex<Option<PairingCode>>,
        wrong: AtomicU32,
        known: Vec<PublicKey>,
    }

    impl Door for Test {
        fn code(&self) -> Option<PairingCode> {
            self.code.lock().expect("lock").clone()
        }
        fn wrong_code(&self) {
            self.wrong.fetch_add(1, Ordering::Relaxed);
        }
        fn knows(&self, device: &PublicKey) -> bool {
            self.known.contains(device)
        }
    }

    async fn streams() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let address = listener.local_addr().expect("address");
        let (a, b) = tokio::join!(TcpStream::connect(address), listener.accept());
        (a.expect("connect"), b.expect("accept").0)
    }

    async fn meet(
        device: &Keys,
        computer: &Keys,
        callee: Callee<'_>,
        door: &Test,
    ) -> (Result<Line, LinkError>, Result<Line, LinkError>) {
        let (a, b) = streams().await;
        tokio::join!(call(a, device, callee), answer(b, computer, door))
    }

    #[tokio::test]
    async fn the_code_lets_in_and_later_the_key() {
        let (device, computer) = (Keys::generate().expect("a"), Keys::generate().expect("b"));
        let code = PairingCode::generate().expect("code");
        let mut door = Test {
            code: Mutex::new(Some(code.clone())),
            ..Test::default()
        };
        let (a, b) = meet(&device, &computer, Callee::New(&code), &door).await;
        let (a, b) = (a.expect("device"), b.expect("computer"));
        assert_eq!((a.peer, b.peer), (computer.public(), device.public()));
        assert!(b.is_new);

        // Now without a code.
        door.code = Mutex::default();
        door.known.push(b.peer);
        let (a, b) = meet(&device, &computer, Callee::Known(a.peer), &door).await;
        let (mut a, b) = (a.expect("device"), b.expect("computer"));
        assert!(!b.is_new);
        let blob: Vec<u8> = (0..200_000_u32).map(|i| i.to_le_bytes()[0]).collect();
        let mut messages = b.reader.into_messages::<String>();
        a.writer.send(&7, &[]).await.expect("nobody understands it");
        a.writer.send(&"hello", &blob).await.expect("send");
        a.writer.send(&"again", &[]).await.expect("send");
        assert_eq!(messages.next().await.expect("one"), ("hello".into(), blob));
        assert_eq!(messages.next().await.expect("two").0, "again");
        let too_long = a.writer.send(&"", &vec![0; LONGEST]).await;
        assert!(matches!(too_long, Err(LinkError::TooLong)));
        drop(a);
        assert!(messages.next().await.is_err());
    }

    #[tokio::test]
    async fn nobody_else_gets_in() {
        let (device, computer) = (Keys::generate().expect("a"), Keys::generate().expect("b"));
        let (code, other) = (
            PairingCode::generate().expect("code"),
            PairingCode::generate().expect("code"),
        );
        let door = Test::default();
        let (_, b) = meet(&device, &computer, Callee::New(&code), &door).await;
        assert!(matches!(b, Err(LinkError::NotPairing)));
        let (_, b) = meet(&device, &computer, Callee::Known(computer.public()), &door).await;
        assert!(matches!(b, Err(LinkError::Stranger)));

        *door.code.lock().expect("lock") = Some(code.clone());
        let (_, b) = meet(&device, &computer, Callee::New(&other), &door).await;
        assert!(matches!(b, Err(LinkError::WrongCode)));
        assert_eq!(door.wrong.load(Ordering::Relaxed), 1);

        // Another computer than the one that was meant, even with the right device.
        let door = Test {
            known: vec![device.public()],
            ..Test::default()
        };
        let (a, b) = meet(&device, &computer, Callee::Known(device.public()), &door).await;
        assert!(a.is_err() && b.is_err());

        // Somebody who only shouts.
        let (mut a, b) = streams().await;
        a.write_all(b"GET / HTTP/1.1\r\n\r\n").await.expect("write");
        let foreign = answer(b, &computer, &door).await;
        assert!(matches!(foreign, Err(LinkError::Foreign)));
    }

    #[tokio::test]
    async fn notices_changed_data() {
        let (device, computer) = (Keys::generate().expect("a"), Keys::generate().expect("b"));
        let door = Test {
            known: vec![device.public()],
            ..Test::default()
        };
        let (a, b) = meet(&device, &computer, Callee::Known(computer.public()), &door).await;
        let (mut a, b) = (a.expect("device"), b.expect("computer"));
        let mut messages = b.reader.into_messages::<String>();
        // As if one had been left out on the way.
        a.writer.count += 1;
        a.writer.send(&"second", &[]).await.expect("send");
        assert!(matches!(messages.next().await, Err(LinkError::Noise(_))));
    }
}
