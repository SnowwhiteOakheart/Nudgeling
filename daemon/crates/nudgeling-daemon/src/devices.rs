//! The user's own devices, such as the phone: who may come in, what they get to
//! hear, and where the figure is.
//!
//! They come in through a door of their own (`nudgeling-link`), never through that of the
//! stage: there is no console here, no file by its path, no window and no answer
//! to a question for consent. The door is only open while the user pairs a
//! device or has one, and only for the network at home.
//!
//! There is one figure. While it is on a device it counts as hidden here
//! ([`Life::hidden`](crate::life::Life::hidden)): the device moves the body and
//! looks after needs and bond, this computer thinks and speaks for it.

pub mod book;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use nudgeling_brain::companion::travel::{Merge, Traveller};
use nudgeling_link::client::{GONE_AFTER, PING_EVERY};
use nudgeling_link::discovery::{is_at_home, reply_to};
use nudgeling_link::secure::{self, Door, Line, Messages};
use nudgeling_link::{
    Ability, Clip, Figure, Hello, Keys, LINK_VERSION, LinkError, PairingCode, Place, Played,
    PublicKey, Speaker, ToDevice, ToHome, Welcome, bytes_to_samples, samples_to_bytes,
};
use nudgeling_protocol::{DaemonToStage, UiLanguage};
use nudgeling_voice::audio::{Output, PlaybackEvent, Sent};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::{Notify, Semaphore, mpsc, watch};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use book::Book;

/// File beside the memory.
pub const FILE: &str = "devices.json";
/// A code is good for so long and so many wrong attempts.
const PAIRS_FOR: Duration = Duration::from_secs(5 * 60);
const WRONG_CODES: u32 = 5;
/// So many may knock at the same time without having been let in.
const KNOCKING: usize = 8;
/// Whoever is let in has to say who it is.
const HELLO_WITHIN: Duration = Duration::from_secs(5);
/// The door could not be opened, as if another program had the port.
const OPENS_AGAIN: Duration = Duration::from_secs(30);
/// A device hears this often how the figure at home is.
const LIFE_EVERY: Duration = Duration::from_secs(20);
/// Bytes of a figure in one message.
const PART: usize = 256 * 1024;
/// Nobody writes more at once.
const LONGEST_TEXT: usize = 2000;
/// An answer is worth reading so long, if the device was gone meanwhile.
const MISSED_FOR: Duration = Duration::from_secs(10 * 60);
/// Waiting messages of a device that does not take them.
const QUEUE: usize = 256;

/// What the devices need of the rest of the program.
#[async_trait]
pub trait House: Send + Sync {
    /// The figure with everything it takes along.
    fn travels(&self) -> Traveller;
    /// A device tells how the figure is.
    fn hears_from(&self, traveller: Traveller, how: Merge);
    /// The figure goes out through its door; afterwards it is hidden here.
    async fn goes(&self);
    /// It comes home through its door.
    fn comes(&self);
    /// It is on a device from now on, or not any more. `is_there`: that device
    /// is connected and shows what it is told.
    fn is_on_device(&self, is_away: bool, is_there: bool);
    /// Whether it is hidden here.
    fn hidden(&self) -> watch::Receiver<bool>;
    /// Where its voice is heard from now on.
    fn is_heard_from(&self, output: Output);
    /// The device that plays the voice tells how far it is.
    fn has_played(&self, event: PlaybackEvent);
    /// The user wants it to be quiet.
    fn hushes(&self);
    /// The microphone of the device with the figure; `None`: it is closed.
    fn listens(&self, microphone: Option<Microphone>);
    /// That microphone heard this, mono, 16000 samples a second.
    fn hears_sound(&self, samples: Vec<f32>);
    /// Whether anybody understands what a microphone hears.
    fn can_listen(&self) -> watch::Receiver<bool>;
    /// Answers the user; `None`: there was nothing to say, or it tells by
    /// [`Devices::is_answered`].
    async fn answer(&self, text: &str) -> Option<String>;
    /// What the stage is told.
    fn commands(&self) -> broadcast::Receiver<DaemonToStage>;
    /// File and name of the figure that lives here.
    async fn figure(&self) -> Option<(PathBuf, String)>;
    /// Language of the app.
    fn language(&self) -> UiLanguage;
    /// Now, in ms since the epoch.
    fn now_ms(&self) -> i64;
}

/// The open microphone of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Microphone {
    /// It does not hear what the device plays.
    pub cancels_echo: bool,
}

/// A device for the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// Which one.
    pub key: PublicKey,
    /// What it calls itself.
    pub name: String,
    /// It is there right now.
    pub is_connected: bool,
    /// The figure is on it.
    pub has_figure: bool,
}

struct Pairing {
    code: PairingCode,
    until: Instant,
    wrong: u32,
}

/// A device that is connected.
#[derive(Clone)]
struct Guest {
    /// Tells two connections of the same device apart.
    number: u64,
    sender: mpsc::Sender<(ToDevice, Vec<u8>)>,
    /// Ends this connection.
    leaves: CancellationToken,
    abilities: Vec<Ability>,
    /// Takes the voice.
    voice: mpsc::UnboundedSender<Sent>,
    /// Open.
    microphone: Option<Microphone>,
}

/// The figure file of the last time, so that its checksum is only made once.
type Known = (PathBuf, Option<std::time::SystemTime>, Figure);

struct Inner {
    file: PathBuf,
    address: SocketAddr,
    house: Arc<dyn House>,
    book: Mutex<Book>,
    pairing: Mutex<Option<Pairing>>,
    guests: Mutex<HashMap<PublicKey, Guest>>,
    figure: tokio::sync::Mutex<Option<Known>>,
    /// The door may have to be opened or closed.
    changed: Notify,
    /// One move after the other.
    moving: tokio::sync::Mutex<()>,
    knocking: Arc<Semaphore>,
    /// The book is written by one at a time.
    writing: Arc<Mutex<()>>,
    door: watch::Sender<Option<SocketAddr>>,
    /// Answers for the device with the figure while it was not there.
    missed: Mutex<Vec<(Instant, String)>>,
}

/// All devices of the user. Cheap to clone.
#[derive(Clone)]
pub struct Devices(Arc<Inner>);

impl std::fmt::Debug for Devices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Devices").field(&self.shown()).finish()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the body on a device does as well as the one here. Everything else is
/// about windows, menus and pastimes, for which the device has its own ways.
fn is_for_device(message: &DaemonToStage) -> bool {
    use DaemonToStage as M;
    matches!(
        message,
        M::ShowBubble { .. }
            | M::ShowNote { .. }
            | M::SetExpression { .. }
            | M::PlayGesture { .. }
            | M::SetAttention { .. }
            | M::SpeakViseme { .. }
            | M::SpeechBeats { .. }
            | M::StopSpeaking { .. }
            | M::PlayHands
            | M::HandRound { .. }
            | M::TossCoin { .. }
            | M::RollDice { .. }
            | M::SwitchGarment { .. }
    )
}

impl Devices {
    /// Those in `dir`; `address`: where the door is.
    #[must_use]
    pub fn new(dir: &Path, address: SocketAddr, house: Arc<dyn House>) -> Self {
        let file = dir.join(FILE);
        let book = Book::read(&file);
        let is_away = book.away.is_some();
        let devices = Self(Arc::new(Inner {
            file,
            address,
            house,
            book: Mutex::new(book),
            pairing: Mutex::default(),
            guests: Mutex::default(),
            figure: tokio::sync::Mutex::default(),
            changed: Notify::new(),
            moving: tokio::sync::Mutex::default(),
            knocking: Arc::new(Semaphore::new(KNOCKING)),
            writing: Arc::default(),
            door: watch::Sender::new(None),
            missed: Mutex::default(),
        }));
        devices.0.house.is_on_device(is_away, false);
        devices
    }

    /// Where devices can knock right now.
    #[must_use]
    pub fn door(&self) -> watch::Receiver<Option<SocketAddr>> {
        self.0.door.subscribe()
    }

    /// The figure is on one of them.
    #[must_use]
    pub fn is_away(&self) -> bool {
        lock(&self.0.book).away.is_some()
    }

    /// For the menu.
    #[must_use]
    pub fn shown(&self) -> Vec<Shown> {
        let book = lock(&self.0.book);
        let guests = lock(&self.0.guests);
        let shown = |device: &book::Device| Shown {
            key: device.key,
            name: device.name.clone(),
            is_connected: guests.contains_key(&device.key),
            has_figure: book.away == Some(device.key),
        };
        book.devices.iter().map(shown).collect()
    }

    /// Waits for a new device. Returns the code that has to be typed in there.
    ///
    /// # Errors
    /// The system has no randomness to give.
    pub fn opens_pairing(&self) -> anyhow::Result<PairingCode> {
        let mut book = lock(&self.0.book);
        if book.keys.is_none() {
            book.keys = Some(Keys::generate()?);
        }
        drop(book);
        self.save();
        let code = PairingCode::generate()?;
        *lock(&self.0.pairing) = Some(Pairing {
            code: code.clone(),
            until: Instant::now() + PAIRS_FOR,
            wrong: 0,
        });
        self.0.changed.notify_one();
        tracing::info!("waits for a new device");
        Ok(code)
    }

    /// Nobody new comes in any more.
    pub fn closes_pairing(&self) {
        *lock(&self.0.pairing) = None;
        self.0.changed.notify_one();
    }

    /// The code, while a pairing is open.
    #[must_use]
    pub fn pairing(&self) -> Option<PairingCode> {
        let mut pairing = lock(&self.0.pairing);
        pairing.take_if(|p| Instant::now() >= p.until || p.wrong >= WRONG_CODES);
        pairing.as_ref().map(|p| p.code.clone())
    }

    /// Separates a device. If the figure is there, it comes home.
    pub async fn forgets(&self, key: PublicKey) {
        if lock(&self.0.book).away == Some(key) {
            self.come_home(None).await;
        }
        let guest = lock(&self.0.guests).get(&key).cloned();
        if let Some(guest) = guest {
            let _ = guest.sender.try_send((ToDevice::Unpaired, Vec::new()));
            // Enough for the word to get out.
            tokio::time::sleep(Duration::from_millis(300)).await;
            guest.leaves.cancel();
        }
        lock(&self.0.book).devices.retain(|d| d.key != key);
        self.save();
        self.0.changed.notify_one();
        tracing::info!(device = ?key, "separated");
    }

    fn save(&self) {
        let inner = Arc::clone(&self.0);
        let write = move || {
            let _one = lock(&inner.writing);
            let book = lock(&inner.book).clone();
            if let Err(err) = book.write(&inner.file) {
                tracing::warn!("devices not stored: {err:#}");
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(write)),
            Err(_) => write(),
        }
    }

    fn tell(&self, key: &PublicKey, message: ToDevice) {
        let guest = lock(&self.0.guests).get(key).cloned();
        if let Some(guest) = guest
            && guest.sender.try_send((message, Vec::new())).is_err()
        {
            // It takes nothing any more; it comes back by itself.
            guest.leaves.cancel();
        }
    }

    fn tell_all(&self, message: &ToDevice) {
        let all: Vec<PublicKey> = lock(&self.0.guests).keys().copied().collect();
        for key in all {
            self.tell(&key, message.clone());
        }
    }

    // --- Moving -------------------------------------------------------------------

    fn place_for(&self, key: &PublicKey) -> Place {
        match lock(&self.0.book).away {
            None => Place::Home,
            Some(away) if away == *key => Place::Here,
            Some(_) => Place::Elsewhere,
        }
    }

    /// The house hears where the figure is, and who plays its voice and listens
    /// for it.
    fn tell_house(&self) {
        let away = lock(&self.0.book).away;
        let guest = away.and_then(|key| lock(&self.0.guests).get(&key).cloned());
        let output = match &guest {
            _ if away.is_none() => Output::Here,
            Some(guest) if guest.abilities.contains(&Ability::PlaysSound) => {
                Output::There(guest.voice.clone())
            }
            _ => Output::Nowhere,
        };
        let house = &self.0.house;
        house.is_on_device(away.is_some(), guest.is_some());
        house.is_heard_from(output);
        house.listens(guest.and_then(|guest| guest.microphone));
    }

    /// Where the figure is, for everybody.
    fn tell_place(&self) {
        let moved_ms = lock(&self.0.book).moved_ms;
        self.tell_house();
        let all: Vec<PublicKey> = lock(&self.0.guests).keys().copied().collect();
        for key in all {
            let place = self.place_for(&key);
            let life = (place == Place::Here).then(|| self.life_for(&key));
            self.tell(
                &key,
                ToDevice::Moved {
                    place,
                    moved_ms,
                    life,
                },
            );
        }
    }

    /// Everything it takes along to `key`, which counts from there on.
    fn life_for(&self, key: &PublicKey) -> serde_json::Value {
        let traveller = self.0.house.travels();
        if let Some(device) = lock(&self.0.book).device_mut(key) {
            device.counted = Some(traveller.points());
        }
        serde_json::to_value(&traveller).unwrap_or_default()
    }

    /// The figure goes to the device `key`.
    pub(crate) async fn move_to(&self, key: PublicKey) {
        let _one = self.0.moving.lock().await;
        if lock(&self.0.book).away.is_none() {
            self.0.house.goes().await;
        }
        // It may be gone or separated meanwhile.
        let is_there = lock(&self.0.guests).contains_key(&key);
        let is_known = lock(&self.0.book).device(&key).is_some();
        if !is_there || !is_known {
            if lock(&self.0.book).away.is_none() {
                self.0.house.comes();
            }
            return;
        }
        {
            let mut book = lock(&self.0.book);
            book.away = Some(key);
            book.moved_ms = self.0.house.now_ms().max(book.moved_ms + 1);
        }
        tracing::info!(device = ?key, "the figure moved to a device");
        self.tell_place();
        self.save();
    }

    /// The figure comes home; `life`: as the device let it go.
    async fn come_home(&self, life: Option<serde_json::Value>) {
        let _one = self.0.moving.lock().await;
        let Some(key) = lock(&self.0.book).away else {
            return;
        };
        if let Some(life) = life {
            self.hear_life(&key, life);
        }
        {
            let mut book = lock(&self.0.book);
            book.away = None;
            book.moved_ms = self.0.house.now_ms().max(book.moved_ms + 1);
        }
        tracing::info!("the figure comes home");
        self.tell_place();
        self.0.house.comes();
        self.save();
    }

    /// How the figure is on `key`: only what is new there counts.
    fn hear_life(&self, key: &PublicKey, life: serde_json::Value) {
        let Ok(traveller) = serde_json::from_value::<Traveller>(life) else {
            tracing::warn!("a device told something nobody understands");
            return;
        };
        let (base, leads) = {
            let mut book = lock(&self.0.book);
            let leads = book.away == Some(*key);
            let Some(device) = book.device_mut(key) else {
                return;
            };
            let counted = device.counted.replace(traveller.points());
            (counted.unwrap_or_else(|| traveller.points()), leads)
        };
        self.0.house.hears_from(traveller, Merge { base, leads });
        self.save();
    }

    /// Both sides become the same: what the device did alone is added, and
    /// whoever has the figure since the later moment keeps it.
    async fn welcome(&self, key: PublicKey, hello: Hello) -> Welcome {
        let _one = self.0.moving.lock().await;
        let house = &self.0.house;
        let theirs = serde_json::from_value::<Traveller>(hello.life).ok();
        let was_away = lock(&self.0.book).away;
        // It went there without us, on what it knew from the last time. Only
        // the figure that lives here: another one is not here to leave.
        let same = theirs
            .as_ref()
            .is_some_and(|theirs| theirs.file == house.travels().file);
        let is_there = {
            let book = lock(&self.0.book);
            // A clock that is ahead would win forever.
            let moved_ms = hello.moved_ms.min(house.now_ms());
            if moved_ms > book.moved_ms {
                hello.has_figure && same
            } else {
                book.away == Some(key)
            }
        };
        if let Some(theirs) = theirs {
            let (base, leads) = {
                let mut book = lock(&self.0.book);
                let leads = is_there || was_away == Some(key);
                let counted = (book.device_mut(&key))
                    .and_then(|device| device.counted.replace(theirs.points()));
                (counted.unwrap_or(hello.base), leads)
            };
            house.hears_from(theirs, Merge { base, leads });
        }
        let is_new_place = is_there != (was_away == Some(key));
        if is_new_place {
            let mut book = lock(&self.0.book);
            book.away = is_there.then_some(key);
            book.moved_ms = hello
                .moved_ms
                .clamp(book.moved_ms, house.now_ms().max(book.moved_ms));
        }
        match (is_there, was_away == Some(key)) {
            // She is gone here already, so there is no way to be seen.
            (true, false) => house.is_on_device(true, true),
            (false, true) => {
                house.is_on_device(false, false);
                house.comes();
            }
            (there, _) => house.is_on_device(there || was_away.is_some(), there),
        }
        let life = self.life_for(&key);
        let figure = self.figure().await;
        let moved_ms = lock(&self.0.book).moved_ms;
        self.save();
        Welcome {
            version: LINK_VERSION,
            name: name_of_computer(),
            place: self.place_for(&key),
            moved_ms,
            life,
            figure,
            language: house.language(),
        }
    }

    /// The user wants the figure here, or an alarm brought it back.
    async fn follow_hiding(&self) {
        let mut hidden = self.0.house.hidden();
        loop {
            // Not in the middle of a move.
            drop(self.0.moving.lock().await);
            if !*hidden.borrow_and_update() && self.is_away() {
                self.come_home(None).await;
            }
            if hidden.changed().await.is_err() {
                return;
            }
        }
    }

    // --- The figure's file ----------------------------------------------------------

    async fn figure_file(&self) -> Option<(PathBuf, Figure)> {
        let (path, name) = self.0.house.figure().await?;
        let changed = tokio::fs::metadata(&path).await.ok()?.modified().ok();
        let mut known = self.0.figure.lock().await;
        if let Some((of, at, figure)) = known.as_ref()
            && (of, at) == (&path, &changed)
        {
            return Some((path, figure.clone()));
        }
        let file = path.file_name()?.to_str()?.to_owned();
        let of = path.clone();
        let read = tokio::task::spawn_blocking(move || checksum(&of)).await;
        let (sha256, size) = read
            .ok()?
            .inspect_err(|err| tracing::warn!(%err, "the figure's file cannot be read"))
            .ok()?;
        let figure = Figure {
            file,
            name,
            sha256,
            size,
        };
        *known = Some((path.clone(), changed, figure.clone()));
        Some((path, figure))
    }

    async fn figure(&self) -> Option<Figure> {
        self.figure_file().await.map(|(_, figure)| figure)
    }

    async fn open_figure(&self, sha256: String, from: u64) -> Option<Parcel> {
        let (path, figure) = self.figure_file().await?;
        if figure.sha256 != sha256 || from >= figure.size {
            return None;
        }
        let mut file = tokio::fs::File::open(path).await.ok()?;
        file.seek(std::io::SeekFrom::Start(from)).await.ok()?;
        Some(Parcel { file, sha256, from })
    }

    // --- The door -------------------------------------------------------------------

    /// Until `shutdown`.
    pub async fn run(self, shutdown: CancellationToken) {
        tokio::select! {
            () = shutdown.cancelled() => {}
            () = self.follow_hiding() => {}
            () = self.keeps_door() => {}
        }
        for guest in lock(&self.0.guests).values() {
            guest.leaves.cancel();
        }
    }

    fn is_door_wanted(&self) -> bool {
        self.pairing().is_some() || !lock(&self.0.book).devices.is_empty()
    }

    async fn keeps_door(&self) {
        loop {
            if !self.is_door_wanted() {
                self.0.changed.notified().await;
                continue;
            }
            match TcpListener::bind(self.0.address).await {
                Ok(listener) => {
                    self.receives(listener).await;
                    self.0.door.send_replace(None);
                }
                Err(err) => {
                    tracing::warn!(%err, address = %self.0.address, "no door for devices");
                    tokio::select! {
                        () = tokio::time::sleep(OPENS_AGAIN) => {}
                        () = self.0.changed.notified() => {}
                    }
                }
            }
        }
    }

    /// Until nobody is waited for any more.
    async fn receives(&self, listener: TcpListener) {
        let address = listener.local_addr().unwrap_or(self.0.address);
        tracing::info!(%address, "door for devices is open");
        // Without it, the address has to be typed in.
        let calls = UdpSocket::bind(address)
            .await
            .inspect_err(|err| tracing::warn!(%err, "devices cannot find this computer"))
            .ok();
        self.0.door.send_replace(Some(address));
        let mut look = tokio::time::interval(Duration::from_secs(5));
        let mut buffer = [0; 128];
        loop {
            tokio::select! {
                accepted = listener.accept() => match accepted {
                    Ok((stream, from)) => self.lets_knock(stream, from.ip()),
                    Err(err) => {
                        tracing::warn!(%err, "accept failed");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                },
                call = hears_call(calls.as_ref(), &mut buffer) => {
                    if let Some((length, from)) = call
                        && is_at_home(from.ip())
                        && let Some(reply) = self.reply(&buffer[..length], address.port())
                        && let Some(calls) = &calls
                    {
                        let _ = calls.send_to(&reply, from).await;
                    }
                }
                () = self.0.changed.notified() => {}
                // A pairing runs out by itself.
                _ = look.tick() => {}
            }
            if !self.is_door_wanted() {
                tracing::info!("door for devices is closed");
                return;
            }
        }
    }

    fn reply(&self, call: &[u8], port: u16) -> Option<Vec<u8>> {
        let key = lock(&self.0.book).keys.as_ref()?.public();
        reply_to(call, &key, port, self.pairing().is_some())
    }

    fn lets_knock(&self, stream: TcpStream, from: IpAddr) {
        if !is_at_home(from) {
            tracing::warn!("somebody from outside knocked");
            return;
        }
        let Ok(knocks) = Arc::clone(&self.0.knocking).try_acquire_owned() else {
            return;
        };
        let this = self.clone();
        tokio::spawn(async move {
            let Some(keys) = lock(&this.0.book).keys.clone() else {
                return;
            };
            let line = secure::answer(stream, &keys, &this).await;
            let met = match line {
                Ok(line) => this.meets(line).await,
                Err(err) => Err(err),
            };
            drop(knocks);
            match met {
                Ok(visit) => visit.goes_on().await,
                Err(err) => tracing::info!(%err, "a device was not let in"),
            }
        });
    }

    /// It says who it is.
    async fn meets(&self, line: Line) -> Result<Visit, LinkError> {
        let key = line.peer;
        let mut messages = line.reader.into_messages::<ToHome>();
        let first = tokio::time::timeout(HELLO_WITHIN, messages.next()).await;
        let (ToHome::Hello(hello), _) = first.map_err(|_| LinkError::TimedOut)?? else {
            return Err(LinkError::Foreign);
        };
        if line.is_new {
            *lock(&self.0.pairing) = None;
            tracing::info!(device = ?key, "a new device is paired");
        } else if lock(&self.0.book).device(&key).is_none() {
            // Separated a moment ago.
            return Err(LinkError::Stranger);
        }
        lock(&self.0.book).admit(key, &hello.name);
        let (sender, outgoing) = mpsc::channel(QUEUE);
        let (voice, sounds) = mpsc::unbounded_channel();
        let guest = Guest {
            number: rand_number(),
            sender,
            leaves: CancellationToken::new(),
            abilities: hello.abilities.clone(),
            voice,
            microphone: None,
        };
        let mut writer = line.writer;
        let commands = self.0.house.commands();
        let welcome = self.welcome(key, *hello).await;
        writer
            .send(&ToDevice::Welcome(Box::new(welcome)), &[])
            .await?;
        // From now on it hears everything; an older line of it is dead.
        if let Some(old) = lock(&self.0.guests).insert(key, guest.clone()) {
            old.leaves.cancel();
        }
        self.tell_house();
        if self.place_for(&key) == Place::Here {
            let missed = std::mem::take(&mut *lock(&self.0.missed));
            for (_, text) in (missed.into_iter()).filter(|(at, _)| at.elapsed() < MISSED_FOR) {
                let who = Speaker::Figure;
                self.tell(&key, ToDevice::Said { who, text });
            }
        }
        tracing::info!(device = ?key, "connected");
        Ok(Visit {
            devices: self.clone(),
            key,
            guest,
            messages,
            writer,
            outgoing,
            commands,
            sounds,
            can_listen: self.0.house.can_listen(),
            parcel: None,
        })
    }
}

/// Never comes back without a socket.
async fn hears_call(calls: Option<&UdpSocket>, buffer: &mut [u8]) -> Option<(usize, SocketAddr)> {
    match calls {
        // Windows reports here that somebody did not take an answer.
        Some(calls) => calls.recv_from(buffer).await.ok(),
        None => std::future::pending().await,
    }
}

fn rand_number() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// In hex digits, and how long the file is.
fn checksum(file: &Path) -> std::io::Result<(String, u64)> {
    let mut hash = Sha256::new();
    let mut file = std::fs::File::open(file)?;
    let size = std::io::copy(&mut file, &mut HashWriter(&mut hash))?;
    let digest: [u8; 32] = hash.finalize().into();
    Ok((digest.iter().map(|b| format!("{b:02x}")).collect(), size))
}

struct HashWriter<'a>(&'a mut Sha256);

impl std::io::Write for HashWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// For the user to tell several apart.
fn name_of_computer() -> String {
    let set = |key: &str| std::env::var(key).ok();
    let name = set("COMPUTERNAME")
        .or_else(|| set("HOSTNAME"))
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok());
    let name = name.map(|name| name.trim().to_owned());
    name.filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Nudgeling".to_owned())
}

impl Door for Devices {
    fn code(&self) -> Option<PairingCode> {
        self.pairing()
    }

    fn wrong_code(&self) {
        if let Some(pairing) = lock(&self.0.pairing).as_mut() {
            pairing.wrong += 1;
            tracing::warn!(times = pairing.wrong, "wrong pairing code");
        }
    }

    fn knows(&self, device: &PublicKey) -> bool {
        lock(&self.0.book).device(device).is_some()
    }
}

/// A file on its way to a device.
struct Parcel {
    file: tokio::fs::File,
    sha256: String,
    from: u64,
}

impl Parcel {
    /// The next piece; empty at the end.
    async fn next(parcel: Option<&mut Self>) -> std::io::Result<Vec<u8>> {
        let Some(parcel) = parcel else {
            return std::future::pending().await;
        };
        let mut piece = Vec::with_capacity(PART);
        let mut limited = (&mut parcel.file).take(PART as u64);
        limited.read_to_end(&mut piece).await?;
        Ok(piece)
    }
}

/// A device that was let in.
struct Visit {
    devices: Devices,
    key: PublicKey,
    guest: Guest,
    messages: Messages<ToHome>,
    writer: secure::Writer,
    outgoing: mpsc::Receiver<(ToDevice, Vec<u8>)>,
    commands: broadcast::Receiver<DaemonToStage>,
    sounds: mpsc::UnboundedReceiver<Sent>,
    can_listen: watch::Receiver<bool>,
    parcel: Option<Parcel>,
}

impl Visit {
    async fn goes_on(mut self) {
        if let Err(err) = self.talks().await {
            tracing::info!(device = ?self.key, %err, "a device is gone");
        }
        let devices = &self.devices;
        let was_it = {
            let mut guests = lock(&devices.0.guests);
            let is_it = guests
                .get(&self.key)
                .is_some_and(|guest| guest.number == self.guest.number);
            is_it.then(|| guests.remove(&self.key)).is_some()
        };
        if was_it {
            devices.tell_house();
        }
    }

    fn has_figure(&self) -> bool {
        lock(&self.devices.0.book).away == Some(self.key)
    }

    async fn talks(&mut self) -> Result<(), LinkError> {
        let mut ping = tokio::time::interval(PING_EVERY);
        let mut life = tokio::time::interval(LIFE_EVERY);
        life.reset();
        let mut told = serde_json::Value::Null;
        let mut heard = Instant::now();
        let can = *self.can_listen.borrow_and_update();
        self.writer.send(&ToDevice::Listens { can }, &[]).await?;
        loop {
            // In this order: what was said before the figure moved comes first.
            tokio::select! {
                biased;
                () = self.guest.leaves.cancelled() => return Ok(()),
                message = self.outgoing.recv() => {
                    let Some((message, blob)) = message else { return Ok(()) };
                    self.writer.send(&message, &blob).await?;
                }
                Some(sent) = self.sounds.recv() => {
                    let (message, blob) = packed(sent);
                    self.writer.send(&message, &blob).await?;
                }
                message = self.messages.next() => {
                    let (message, blob) = message?;
                    heard = Instant::now();
                    self.hears(message, blob).await?;
                }
                command = self.commands.recv() => match command {
                    Ok(message) => {
                        if self.has_figure() && is_for_device(&message) {
                            self.writer.send(&ToDevice::Stage { message }, &[]).await?;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return Ok(()),
                },
                Ok(()) = self.can_listen.changed() => {
                    let can = *self.can_listen.borrow_and_update();
                    self.writer.send(&ToDevice::Listens { can }, &[]).await?;
                }
                _ = ping.tick() => self.writer.send(&ToDevice::Ping, &[]).await?,
                () = tokio::time::sleep_until(heard + GONE_AFTER) => return Err(LinkError::TimedOut),
                _ = life.tick() => {
                    // What it needs to go on alone, if the user takes it along.
                    if !self.has_figure() {
                        let new = self.devices.life_for(&self.key);
                        if new != told {
                            let message = ToDevice::Life { life: new.clone() };
                            self.writer.send(&message, &[]).await?;
                            told = new;
                        }
                    }
                }
                piece = Parcel::next(self.parcel.as_mut()) => self.sends(piece?).await?,
            }
        }
    }

    async fn sends(&mut self, piece: Vec<u8>) -> Result<(), LinkError> {
        let Some(parcel) = self.parcel.as_mut().filter(|_| !piece.is_empty()) else {
            self.parcel = None;
            return Ok(());
        };
        let message = ToDevice::FigurePart {
            sha256: parcel.sha256.clone(),
            from: parcel.from,
        };
        parcel.from += piece.len() as u64;
        self.writer.send(&message, &piece).await
    }

    async fn hears(&mut self, message: ToHome, blob: Vec<u8>) -> Result<(), LinkError> {
        let devices = self.devices.clone();
        let key = self.key;
        match message {
            ToHome::Come if self.guest.abilities.contains(&Ability::ShowsFigure) => {
                // It walks to its door first.
                tokio::spawn(async move { devices.move_to(key).await });
            }
            ToHome::Goes { life } => {
                if self.has_figure() {
                    devices.come_home(Some(life)).await;
                }
            }
            ToHome::Life { life } => devices.hear_life(&key, life),
            ToHome::Say { text } => {
                let text: String = text.trim().chars().take(LONGEST_TEXT).collect();
                if !text.is_empty() {
                    tokio::spawn(async move { devices.is_told(key, text).await });
                }
            }
            ToHome::WantsFigure { sha256, from } => {
                self.parcel = devices.open_figure(sha256, from).await;
                if self.parcel.is_none()
                    && let Some(figure) = devices.figure().await
                {
                    // It is another one by now.
                    let message = ToDevice::Figure { figure };
                    self.writer.send(&message, &[]).await?;
                }
            }
            ToHome::Played { id, state } if self.has_figure() => {
                devices.0.house.has_played(match state {
                    Played::Started => PlaybackEvent::Started(id),
                    Played::Finished => PlaybackEvent::Finished(id),
                });
            }
            ToHome::Hush => devices.0.house.hushes(),
            ToHome::Microphone {
                is_open,
                cancels_echo,
            } => {
                self.guest.microphone = is_open.then_some(Microphone { cancels_echo });
                if let Some(guest) = lock(&devices.0.guests).get_mut(&key)
                    && guest.number == self.guest.number
                {
                    guest.microphone = self.guest.microphone;
                }
                devices.tell_house();
            }
            ToHome::Sound if self.has_figure() && self.guest.microphone.is_some() => {
                devices.0.house.hears_sound(bytes_to_samples(&blob));
            }
            ToHome::Unpair => {
                tokio::spawn(async move { devices.forgets(key).await });
            }
            _ => {}
        }
        Ok(())
    }
}

impl Devices {
    /// The user wrote on the device `key`.
    async fn is_told(&self, key: PublicKey, text: String) {
        let others: Vec<PublicKey> = lock(&self.0.guests).keys().copied().collect();
        for other in others.into_iter().filter(|other| *other != key) {
            let said = ToDevice::Said {
                who: Speaker::User,
                text: text.clone(),
            };
            self.tell(&other, said);
        }
        self.tell_all(&ToDevice::Thinks { on: true });
        let answer = self.0.house.answer(&text).await;
        match answer {
            Some(text) => self.is_answered(text),
            None => self.tell_all(&ToDevice::Thinks { on: false }),
        }
    }

    /// The figure answered this, wherever the user asked.
    pub(crate) fn is_answered(&self, text: String) {
        self.tell_all(&ToDevice::Thinks { on: false });
        let away = lock(&self.0.book).away;
        if away.is_some_and(|key| !lock(&self.0.guests).contains_key(&key)) {
            let mut missed = lock(&self.0.missed);
            missed.retain(|(at, _)| at.elapsed() < MISSED_FOR);
            missed.push((Instant::now(), text.clone()));
        }
        self.tell_all(&ToDevice::Said {
            who: Speaker::Figure,
            text,
        });
    }

    /// The user said this into the microphone of a device.
    pub(crate) fn is_spoken_to(&self, text: String) {
        self.tell_all(&ToDevice::Said {
            who: Speaker::User,
            text,
        });
    }
}

/// The voice as it goes over the line.
fn packed(sent: Sent) -> (ToDevice, Vec<u8>) {
    let clip = |id, clip| ToDevice::Clip { id, clip };
    match sent {
        Sent::Begin(id, pcm) => {
            let rate = pcm.sample_rate;
            (
                clip(id, Clip::Begin { rate }),
                samples_to_bytes(&pcm.samples),
            )
        }
        Sent::More(id, samples) => (clip(id, Clip::More), samples_to_bytes(&samples)),
        Sent::End(id) => (clip(id, Clip::End), Vec::new()),
        Sent::Soft(on) => (ToDevice::Soft { on }, Vec::new()),
        Sent::Silence => (ToDevice::Silence, Vec::new()),
    }
}

#[cfg(test)]
mod tests;
