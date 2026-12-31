//! The user's computer, seen from the phone: pairing, where the figure is, the
//! talk with it, and the file of the figure that lives there.
//!
//! There is one figure. Without a paired computer the one on the phone is its
//! own. After pairing it is wherever [`Kept::place`] says; what the two sides
//! think of that is settled whenever they meet again (`devices.rs` of the
//! daemon).

use std::collections::VecDeque;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use anyhow::Context as _;
use nudgeling_figure::avatar::Avatar;
use nudgeling_link::{
    Ability, Client, Clip, Event, Figure, Hello, Home as Computer, Keys, LINK_VERSION, PairingCode,
    Place, Played, Refusal, Speaker, Target, ToDevice, ToHome, Welcome, bytes_to_samples,
};
use nudgeling_protocol::DaemonToStage;
use nudgeling_voice::playback::PlaybackEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::sound::Sound;

const FILE: &str = "link.json";
const FIGURES: &str = "figures";
/// So much of the talk stays to be read.
const LINES: usize = 60;
/// Letters in a bubble.
const BUBBLE: usize = 160;
/// The computer hears this often how the figure is.
const TELLS_EVERY: Duration = Duration::from_secs(10);
/// It did not come: somebody else may have held it back.
const COMES_WITHIN: Duration = Duration::from_secs(30);

/// What outlives the app.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Made with the first pairing.
    keys: Option<Keys>,
    /// The paired one.
    computer: Option<Computer>,
    /// What it is called.
    name: String,
    /// Where the figure is, once there is a computer.
    place: Place,
    /// Since when (ms since the epoch).
    moved_ms: i64,
    /// Points of the bond when both sides were last the same.
    base: u32,
    /// Who lives on the computer.
    figure: Option<Figure>,
}

/// Something the room has to do.
#[derive(Debug)]
pub(crate) enum Order {
    /// Say how the figure is: [`Home::greets`].
    Greets,
    /// From now on the figure is like this.
    Becomes(Value),
    /// The body does something.
    Does(DaemonToStage),
    /// It says this.
    Says(String),
    /// It looks like this now.
    Looks(PathBuf, Box<Avatar>),
}

/// A file that was checked and read on a thread of its own.
type Read = (Figure, PathBuf, Option<Box<Avatar>>);

/// The computer of the user.
pub(crate) struct Home {
    dir: PathBuf,
    /// Name of the phone, for the menu of the computer.
    device: String,
    kept: Kept,
    client: Option<Client>,
    /// Met for the first time; kept once it answers.
    new: Option<Computer>,
    is_connected: bool,
    problem: Option<&'static str>,
    /// Asked for the figure, so long ago.
    asked: Option<Duration>,
    /// The user sent it home; it is on its way out.
    goes: bool,
    thinks: bool,
    lines: VecDeque<(Speaker, String)>,
    /// Checksum of the figure that is shown.
    shown: String,
    /// Bytes of the wanted file that are here, while it comes.
    arrived: Option<u64>,
    reads: (mpsc::Sender<Read>, mpsc::Receiver<Read>),
    is_reading: bool,
    until_told: Duration,
    sound: Arc<Sound>,
    /// The computer understands what a microphone hears.
    can_listen: bool,
    is_listening: bool,
}

impl Home {
    /// `dir`: private folder of the app.
    pub fn open(dir: &Path, device: &str) -> Self {
        let file = dir.join(FILE);
        let kept = match fs::read(&file) {
            Ok(json) => serde_json::from_slice(&json).unwrap_or_else(|err| {
                tracing::warn!(%err, "the computer has to be paired again");
                Kept::default()
            }),
            Err(_) => Kept::default(),
        };
        Self {
            dir: dir.to_owned(),
            device: device.to_owned(),
            kept,
            client: None,
            new: None,
            is_connected: false,
            problem: None,
            asked: None,
            goes: false,
            thinks: false,
            lines: VecDeque::new(),
            shown: String::new(),
            arrived: None,
            reads: mpsc::channel(),
            is_reading: false,
            until_told: TELLS_EVERY,
            sound: Arc::default(),
            can_listen: false,
            is_listening: false,
        }
    }

    /// Its voice and its ears.
    pub fn sound(&self) -> Arc<Sound> {
        Arc::clone(&self.sound)
    }

    /// The figure of the computer, if its file came over completely.
    pub fn figure_file(&self) -> Option<PathBuf> {
        let figure = self.kept.figure.as_ref()?;
        self.kept.computer.as_ref()?;
        let path = self.path_of(figure)?;
        path.is_file().then_some(path)
    }

    /// The room shows the figure with these bytes.
    pub fn shows(&mut self, bytes: &[u8]) {
        self.shown = hex(&Sha256::digest(bytes));
    }

    // --- Connection ----------------------------------------------------------------

    /// The app is in front: looks for the computer.
    pub fn connect(&mut self) {
        if self.client.is_some() {
            return;
        }
        if let (Some(keys), Some(computer)) = (&self.kept.keys, &self.kept.computer) {
            self.client = start(keys.clone(), Target::Known(computer.clone()));
        }
    }

    /// The app is not in front any more.
    pub fn disconnect(&mut self) {
        self.client = None;
        self.new = None;
        self.is_gone();
    }

    fn is_gone(&mut self) {
        self.is_connected = false;
        self.thinks = false;
        self.asked = None;
        self.arrived = None;
        self.can_listen = false;
        self.falls_silent();
    }

    /// The figure is not here, or nobody makes its voice: neither is needed.
    fn falls_silent(&mut self) {
        self.sound.silence();
        self.listens(false, false);
    }

    /// `code`: as the computer shows it; `address`: empty, or where it is.
    pub fn pair(&mut self, code: &str, address: &str) -> bool {
        self.problem = None;
        let Ok(code) = code.parse::<PairingCode>() else {
            self.problem = Some("wrong_code");
            return false;
        };
        if self.kept.keys.is_none() {
            match Keys::generate() {
                Ok(keys) => self.kept.keys = Some(keys),
                Err(err) => {
                    tracing::error!(%err, "no keys");
                    return false;
                }
            }
            self.keep();
        }
        let Some(keys) = self.kept.keys.clone() else {
            return false;
        };
        self.disconnect();
        let address = Some(address.trim().to_owned()).filter(|a| !a.is_empty());
        self.client = start(keys, Target::New { code, address });
        self.client.is_some()
    }

    /// The figure on the phone is its own again.
    pub fn unpair(&mut self) {
        self.send(ToHome::Unpair);
        self.separates();
    }

    fn separates(&mut self) {
        // The word has to get out before the line ends.
        if let Some(client) = self.client.take() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                drop(client);
            });
        }
        self.is_gone();
        self.goes = false;
        self.lines.clear();
        self.kept = Kept {
            keys: self.kept.keys.take(),
            ..Kept::default()
        };
        self.keep();
    }

    fn send(&self, message: ToHome) {
        self.send_with(message, Vec::new());
    }

    fn send_with(&self, message: ToHome, blob: Vec<u8>) {
        if let Some(client) = &self.client
            && self.is_connected
        {
            client.send(message, blob);
        }
    }

    // --- Where it is ----------------------------------------------------------------

    /// Whether the figure belongs into the room.
    pub fn is_here(&self) -> bool {
        self.kept.computer.is_none() || (self.kept.place == Place::Here && !self.goes)
    }

    /// The figure that lives on the computer is the one that can be shown.
    pub fn has_figure(&self) -> bool {
        (self.kept.figure.as_ref()).is_none_or(|figure| figure.sha256 == self.shown)
    }

    fn can_come(&self) -> bool {
        self.kept.computer.is_some()
            && self.kept.place != Place::Here
            && self.asked.is_none()
            && self.has_figure()
    }

    /// The user calls it. Without the computer it comes as it was last.
    pub fn calls(&mut self, now_ms: i64) -> bool {
        if !self.can_come() {
            return false;
        }
        if self.is_connected {
            self.send(ToHome::Come);
            self.asked = Some(Duration::ZERO);
        } else {
            self.moves(Place::Here, now_ms);
        }
        true
    }

    /// The user sends it home; it goes to its door first.
    pub fn sends_home(&mut self) -> bool {
        self.goes = self.kept.computer.is_some() && self.is_here();
        if self.goes {
            self.hushes();
            self.listens(false, false);
        }
        self.goes
    }

    /// It is out of the room; `life` goes along. `false`: nobody sent it away.
    pub fn went(&mut self, life: Value, now_ms: i64) -> bool {
        if !std::mem::take(&mut self.goes) {
            return false;
        }
        self.send(ToHome::Goes { life });
        self.moves(Place::Home, now_ms);
        true
    }

    fn moves(&mut self, place: Place, now_ms: i64) {
        self.kept.place = place;
        self.kept.moved_ms = now_ms.max(self.kept.moved_ms + 1);
        self.keep();
    }

    // --- Talking --------------------------------------------------------------------

    /// The user writes. `false`: nobody is there to answer.
    pub fn says(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || !self.is_connected {
            return false;
        }
        self.send(ToHome::Say { text: text.into() });
        self.line(Speaker::User, text.into());
        true
    }

    /// The user opens or closes the microphone. `false`: nobody would hear them.
    pub fn listens(&mut self, is_open: bool, cancels_echo: bool) -> bool {
        let can = self.is_connected && self.can_listen && self.is_here();
        if is_open && !can {
            return false;
        }
        if self.is_listening != is_open {
            self.is_listening = is_open;
            self.send(ToHome::Microphone {
                is_open,
                cancels_echo,
            });
            let computer = self.client.as_ref().filter(|_| is_open);
            self.sound.opens(computer.map(Client::sender));
        }
        true
    }

    /// The user wants it to be quiet.
    pub fn hushes(&mut self) -> bool {
        self.send(ToHome::Hush);
        self.sound.silence();
        self.is_connected
    }

    fn line(&mut self, who: Speaker, text: String) {
        self.lines.push_back((who, text));
        while self.lines.len() > LINES {
            self.lines.pop_front();
        }
    }

    // --- What comes in ----------------------------------------------------------------

    /// Lets time pass; what the room has to do.
    pub fn poll(&mut self, delta: Duration) -> Vec<Order> {
        self.until_told = self.until_told.saturating_sub(delta);
        if let Some(since) = &mut self.asked {
            *since += delta;
            if *since > COMES_WITHIN {
                self.asked = None;
            }
        }
        for event in self.sound.news() {
            let (id, state) = match event {
                PlaybackEvent::Started(id) => (id, Played::Started),
                PlaybackEvent::Finished(id) => (id, Played::Finished),
            };
            self.send(ToHome::Played { id, state });
        }
        let mut orders = Vec::new();
        while let Some(event) = self.client.as_mut().and_then(Client::poll) {
            self.happens(event, &mut orders);
        }
        while let Ok(read) = self.reads.1.try_recv() {
            self.is_reading = false;
            self.read(read, &mut orders);
        }
        orders
    }

    fn happens(&mut self, event: Event, orders: &mut Vec<Order>) {
        match event {
            Event::Connected(computer) => {
                self.new = Some(computer);
                orders.push(Order::Greets);
            }
            Event::Lost => self.is_gone(),
            Event::Refused(why) => {
                self.client = None;
                self.is_gone();
                self.problem = Some(match why {
                    Refusal::NobodyThere => "nobody_there",
                    Refusal::WrongCode => "wrong_code",
                });
            }
            Event::Message(message, blob) => self.hears(*message, &blob, orders),
        }
    }

    /// Answers [`Order::Greets`].
    pub fn greets(&self, life: Value) {
        let is_paired = self.kept.computer.is_some();
        let hello = Hello {
            version: LINK_VERSION,
            name: self.device.clone(),
            abilities: vec![
                Ability::ShowsFigure,
                Ability::Writes,
                Ability::PlaysSound,
                Ability::Hears,
            ],
            has_figure: is_paired && self.is_here(),
            moved_ms: self.kept.moved_ms,
            base: self.kept.base,
            life,
        };
        if let Some(client) = &self.client {
            client.send(ToHome::Hello(Box::new(hello)), Vec::new());
        }
    }

    fn hears(&mut self, message: ToDevice, blob: &[u8], orders: &mut Vec<Order>) {
        match message {
            ToDevice::Welcome(welcome) => self.is_welcome(*welcome, orders),
            ToDevice::Moved {
                place,
                moved_ms,
                life,
            } => {
                self.asked = None;
                if place != Place::Here {
                    self.goes = false;
                    self.falls_silent();
                }
                (self.kept.place, self.kept.moved_ms) = (place, moved_ms);
                self.keep();
                orders.extend(life.map(Order::Becomes));
            }
            ToDevice::Life { life } if !self.is_here() => orders.push(Order::Becomes(life)),
            ToDevice::Figure { figure } => {
                self.arrived = None;
                self.wants(Some(figure));
            }
            ToDevice::FigurePart { sha256, from } => self.gets(&sha256, from, blob),
            ToDevice::Stage { message } if self.is_here() => {
                orders.push(Order::Does(shortened(message)));
            }
            ToDevice::Said { who, text } => {
                if who == Speaker::Figure {
                    orders.push(Order::Says(text.clone()));
                }
                self.line(who, text);
            }
            ToDevice::Thinks { on } => self.thinks = on,
            ToDevice::Clip { id, clip } if self.is_here() => match clip {
                Clip::Begin { rate } => self.sound.begins(id, rate, bytes_to_samples(blob)),
                Clip::More => self.sound.goes_on(id, bytes_to_samples(blob)),
                Clip::End => self.sound.ends(id),
            },
            ToDevice::Soft { on } => self.sound.softens(on),
            ToDevice::Silence => self.sound.silence(),
            ToDevice::Listens { can } => {
                self.can_listen = can;
                if !can {
                    self.listens(false, false);
                }
            }
            ToDevice::Unpaired => self.separates(),
            _ => {}
        }
    }

    fn is_welcome(&mut self, welcome: Welcome, orders: &mut Vec<Order>) {
        self.is_connected = true;
        self.problem = None;
        if let Some(computer) = self.new.take() {
            self.kept.computer = Some(computer);
        }
        self.kept.name = welcome.name;
        self.kept.place = welcome.place;
        self.kept.moved_ms = welcome.moved_ms;
        if welcome.place != Place::Here {
            self.goes = false;
        }
        orders.push(Order::Becomes(welcome.life));
        self.wants(welcome.figure);
        self.keep();
    }

    /// Both sides are the same, with so many points of the bond.
    pub fn is_even(&mut self, points: u32) {
        if self.kept.base != points {
            self.kept.base = points;
            self.keep();
        }
    }

    /// The figure is in the room: whether the computer should hear how it is.
    pub fn is_curious(&mut self) -> bool {
        let is_due = self.is_connected && self.until_told.is_zero();
        if is_due {
            self.until_told = TELLS_EVERY;
        }
        is_due
    }

    /// How the figure is, for [`Self::is_curious`].
    pub fn tells(&self, life: Value) {
        self.send(ToHome::Life { life });
    }

    // --- The figure's file --------------------------------------------------------------

    /// `None` if its name is no checksum, as it becomes the name of a file.
    fn path_of(&self, figure: &Figure) -> Option<PathBuf> {
        let is_sum =
            figure.sha256.len() == 64 && figure.sha256.bytes().all(|b| b.is_ascii_hexdigit());
        let name = format!("{}.vrm", figure.sha256);
        is_sum.then(|| self.dir.join(FIGURES).join(name))
    }

    fn wants(&mut self, figure: Option<Figure>) {
        let Some(figure) = figure else { return };
        if self.kept.figure.as_ref() != Some(&figure) {
            self.kept.figure = Some(figure.clone());
            self.keep();
        }
        if self.has_figure() || self.is_reading {
            return;
        }
        let Some(path) = self.path_of(&figure) else {
            return;
        };
        if path.is_file() {
            self.reads_file(figure, path);
            return;
        }
        let from = fs::metadata(part_of(&path)).map_or(0, |part| part.len());
        if from >= figure.size {
            // All of it was there, but the app ended before it was checked.
            self.reads_file(figure, path);
            return;
        }
        self.arrived = Some(from);
        self.send(ToHome::WantsFigure {
            sha256: figure.sha256,
            from,
        });
    }

    fn gets(&mut self, sha256: &str, from: u64, piece: &[u8]) {
        let Some(figure) = (self.kept.figure.clone()).filter(|f| f.sha256 == sha256) else {
            return;
        };
        let Some(path) = self.path_of(&figure).filter(|_| self.arrived == Some(from)) else {
            return;
        };
        let end = from + piece.len() as u64;
        let written = (|| {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut options = fs::OpenOptions::new();
            options.create(true).append(true);
            options.open(part_of(&path))?.write_all(piece)
        })();
        if let Err(err) = written {
            tracing::error!(%err, "no room for the figure");
            self.arrived = None;
            self.problem = Some("no_space");
            let _ = fs::remove_file(part_of(&path));
            return;
        }
        self.arrived = Some(end);
        if end >= figure.size {
            self.arrived = None;
            self.reads_file(figure, path);
        }
    }

    /// Checking and reading take a moment; the picture goes on meanwhile.
    fn reads_file(&mut self, figure: Figure, path: PathBuf) {
        let to = self.reads.0.clone();
        self.is_reading = true;
        std::thread::spawn(move || {
            let avatar = checked(&figure, &path)
                .inspect_err(|err| tracing::error!("the figure cannot be read: {err:#}"))
                .ok();
            let _ = to.send((figure, path, avatar));
        });
    }

    fn read(&mut self, (figure, path, avatar): Read, orders: &mut Vec<Order>) {
        let Some(avatar) = avatar else {
            self.problem = Some("no_figure");
            return;
        };
        if self.kept.figure.as_ref() != Some(&figure) {
            // Another one was chosen meanwhile.
            self.wants(self.kept.figure.clone());
            return;
        }
        // The one before is not needed any more.
        if let Some(files) = path.parent().and_then(|dir| fs::read_dir(dir).ok()) {
            for file in files.flatten().filter(|file| file.path() != path) {
                let _ = fs::remove_file(file.path());
            }
        }
        self.shown = figure.sha256;
        orders.push(Order::Looks(path, avatar));
    }

    // --- For the app ---------------------------------------------------------------------

    /// See [`Room::news`](crate::Room::news).
    pub fn news(&self) -> Value {
        let is_paired = self.kept.computer.is_some();
        let is_pairing = !is_paired && self.client.is_some();
        #[allow(clippy::cast_precision_loss)]
        let progress = (self.kept.figure.as_ref())
            .zip(self.arrived)
            .map(|(figure, arrived)| arrived as f32 / figure.size.max(1) as f32);
        let lines = self
            .lines
            .iter()
            .map(|(who, text)| json!({ "is_user": *who == Speaker::User, "text": text }));
        json!({
            "is_paired": is_paired,
            "is_pairing": is_pairing,
            "is_connected": self.is_connected,
            "computer": self.kept.name,
            "place": if is_paired { self.kept.place } else { Place::Here },
            "can_come": self.can_come(),
            "is_coming": self.asked.is_some(),
            "progress": progress,
            "thinks": self.thinks,
            "speaks": self.sound.is_playing(),
            "can_listen": self.can_listen && self.is_here(),
            "is_listening": self.is_listening,
            "problem": self.problem,
            "lines": lines.collect::<Vec<_>>(),
        })
    }

    fn keep(&self) {
        let write = || -> anyhow::Result<()> {
            let file = self.dir.join(FILE);
            let part = part_of(&file);
            let mut out = fs::File::create(&part)?;
            out.write_all(&serde_json::to_vec(&self.kept)?)?;
            out.sync_all()?;
            Ok(fs::rename(part, file)?)
        };
        if let Err(err) = write() {
            tracing::error!("the computer is not kept: {err:#}");
        }
    }
}

/// The whole text is in the talk; a long bubble would hide the figure.
fn shortened(message: DaemonToStage) -> DaemonToStage {
    match message {
        DaemonToStage::ShowBubble { text, duration_ms } if text.chars().count() > BUBBLE => {
            let cut: String = text.chars().take(BUBBLE).collect();
            let whole_words = cut
                .rsplit_once(' ')
                .map_or(cut.as_str(), |(words, _)| words);
            DaemonToStage::ShowBubble {
                text: format!("{whole_words} …"),
                duration_ms,
            }
        }
        message => message,
    }
}

fn start(keys: Keys, target: Target) -> Option<Client> {
    Client::start(keys, target)
        .inspect_err(|err| tracing::error!(%err, "no connection"))
        .ok()
}

fn part_of(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", path.display()))
}

fn hex(sum: &[u8]) -> String {
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

fn checked(figure: &Figure, path: &Path) -> anyhow::Result<Box<Avatar>> {
    let part = part_of(path);
    let is_new = !path.is_file();
    let bytes = fs::read(if is_new { &part } else { path })?;
    if hex(&Sha256::digest(&bytes)) != figure.sha256 {
        let _ = fs::remove_file(if is_new { &part } else { path });
        anyhow::bail!("it is damaged");
    }
    let model = nudgeling_figure::load_bytes(&bytes).context("no figure")?;
    let avatar = Box::new(Avatar::new(model)?);
    if is_new {
        fs::rename(part, path)?;
    }
    Ok(avatar)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nudgeling-home-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        dir
    }

    pub(crate) fn paired(dir: &Path, bytes: &[u8]) -> Home {
        let keys = Keys::generate().expect("keys");
        let kept = Kept {
            computer: Some(Computer {
                key: Keys::generate().expect("keys").public(),
                address: None,
            }),
            keys: Some(keys),
            figure: Some(Figure {
                file: "snow.vrm".into(),
                name: "Snow".into(),
                sha256: hex(&Sha256::digest(bytes)),
                size: bytes.len() as u64,
            }),
            ..Kept::default()
        };
        fs::write(dir.join(FILE), serde_json::to_vec(&kept).expect("json")).expect("write");
        Home::open(dir, "Pixel")
    }

    #[test]
    fn a_long_answer_does_not_hide_the_figure() {
        let bubble = |text: &str| {
            let message = DaemonToStage::ShowBubble {
                text: text.into(),
                duration_ms: 9,
            };
            match shortened(message) {
                DaemonToStage::ShowBubble { text, .. } => text,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(bubble("Kurz."), "Kurz.");
        let long = bubble(&"Größe ".repeat(60));
        assert!(long.chars().count() <= BUBBLE + 2 && long.ends_with("Größe …"));
    }

    #[test]
    fn it_comes_and_goes_without_the_computer() {
        let dir = folder("alone");
        let mut home = Home::open(&dir, "Pixel");
        assert!(home.is_here(), "its own as long as nothing is paired");
        assert!(!home.calls(5) && !home.sends_home() && !home.says("Hi"));

        let mut home = paired(&dir, b"figure");
        assert!(!home.is_here());
        assert!(!home.calls(5), "its file is not here yet");
        home.shows(b"figure");
        assert!(home.calls(5) && home.is_here());
        let mut home = Home::open(&dir, "Pixel");
        assert!(home.is_here(), "it stays there");
        assert_eq!(home.kept.moved_ms, 5);
        assert!(!home.went(Value::Null, 6), "nobody sent it");
        assert!(home.sends_home() && !home.is_here());
        // Even if the clock was put back.
        assert!(home.went(Value::Null, 1));
        assert_eq!((home.kept.moved_ms, home.kept.place), (6, Place::Home));
        home.separates();
        assert!(home.is_here() && Home::open(&dir, "x").kept.keys.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_wrong_code_and_a_broken_file_do_no_harm() {
        let dir = folder("broken");
        fs::write(dir.join(FILE), "{").expect("write");
        let mut home = Home::open(&dir, "Pixel");
        assert!(!home.pair("12", "") && home.client.is_none());
        assert_eq!(home.news()["problem"], "wrong_code");

        let mut home = paired(&dir, b"no figure at all");
        let figure = home.kept.figure.clone().expect("figure");
        home.wants(Some(figure.clone()));
        assert_eq!(home.arrived, Some(0));
        home.gets(&figure.sha256, 3, b"out of order");
        home.gets("another", 0, b"another");
        assert_eq!(home.arrived, Some(0));
        home.gets(&figure.sha256, 0, b"no figure");
        assert_eq!(home.arrived, Some(9));
        home.gets(&figure.sha256, 9, b" at all");
        for _ in 0..500 {
            assert!(home.poll(Duration::ZERO).is_empty());
            if home.problem.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(home.problem, Some("no_figure"));
        assert!(home.figure_file().is_none());

        let evil = Figure {
            sha256: "../../companion".into(),
            ..figure
        };
        assert!(home.path_of(&evil).is_none());
        let _ = fs::remove_dir_all(dir);
    }
}
