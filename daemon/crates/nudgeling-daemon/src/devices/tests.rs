use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use nudgeling_brain::companion::needs::Temperament;
use nudgeling_brain::companion::{Companion, CompanionState, Now};
use nudgeling_brain::mood::MoodVector;
use nudgeling_link::{Client, Event, Home, Refusal, Target};
use nudgeling_protocol::Food;

use super::*;

const MOOD: MoodVector = MoodVector {
    energy: 0.5,
    valence: 0.2,
    playfulness: 0.5,
};

fn now() -> Now {
    Now::at(&jiff::ZonedDateTime::now())
}

fn companion(points: u32) -> Companion {
    let mut state = CompanionState::default();
    state.bond.points = points;
    let mut c = Companion::new(state, Temperament::default(), 5, now());
    c.moves_in("snow.vrm", None, now(), MOOD, MOOD);
    c
}

struct TestHouse {
    companion: Mutex<Companion>,
    hidden: watch::Sender<bool>,
    commands: broadcast::Sender<DaemonToStage>,
    is_there: AtomicBool,
    left: AtomicU32,
    figure: PathBuf,
    output: watch::Sender<Output>,
    played: Mutex<Vec<PlaybackEvent>>,
    microphone: watch::Sender<Option<Microphone>>,
    sound: Mutex<Vec<f32>>,
    can_listen: watch::Sender<bool>,
}

#[async_trait]
impl House for TestHouse {
    fn travels(&self) -> Traveller {
        lock(&self.companion).travels(MOOD)
    }
    fn hears_from(&self, traveller: Traveller, how: Merge) {
        lock(&self.companion).hears_from(traveller, how);
    }
    async fn goes(&self) {
        self.left.fetch_add(1, Ordering::Relaxed);
        self.hidden.send_replace(true);
    }
    fn comes(&self) {
        self.hidden.send_replace(false);
    }
    fn is_on_device(&self, is_away: bool, is_there: bool) {
        self.is_there.store(is_there, Ordering::Relaxed);
        if is_away {
            self.hidden.send_replace(true);
        }
    }
    fn hidden(&self) -> watch::Receiver<bool> {
        self.hidden.subscribe()
    }
    fn is_heard_from(&self, output: Output) {
        self.output.send_replace(output);
    }
    fn has_played(&self, event: PlaybackEvent) {
        lock(&self.played).push(event);
    }
    fn hushes(&self) {}
    fn listens(&self, microphone: Option<Microphone>) {
        self.microphone.send_replace(microphone);
    }
    fn hears_sound(&self, samples: Vec<f32>) {
        lock(&self.sound).extend(samples);
    }
    fn can_listen(&self) -> watch::Receiver<bool> {
        self.can_listen.subscribe()
    }
    async fn answer(&self, text: &str) -> Option<String> {
        self.commands
            .send(DaemonToStage::PlayHands)
            .expect("somebody listens");
        Some(format!("{text}? Ja!"))
    }
    fn commands(&self) -> broadcast::Receiver<DaemonToStage> {
        self.commands.subscribe()
    }
    async fn figure(&self) -> Option<(PathBuf, String)> {
        Some((self.figure.clone(), "Snow".into()))
    }
    fn language(&self) -> UiLanguage {
        UiLanguage::De
    }
    fn now_ms(&self) -> i64 {
        now().ms
    }
}

struct Scene {
    dir: PathBuf,
    house: Arc<TestHouse>,
    devices: Devices,
    shutdown: CancellationToken,
}

impl Scene {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("nudgeling-devices-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let figure = dir.join("snow.vrm");
        let bytes: Vec<u8> = (0..600_000_u32).map(|i| i.to_le_bytes()[1]).collect();
        std::fs::write(&figure, bytes).expect("figure");
        let house = Arc::new(TestHouse {
            companion: Mutex::new(companion(200)),
            hidden: watch::Sender::new(false),
            commands: broadcast::channel(16).0,
            is_there: AtomicBool::default(),
            left: AtomicU32::default(),
            figure,
            output: watch::Sender::default(),
            played: Mutex::default(),
            microphone: watch::Sender::default(),
            sound: Mutex::default(),
            can_listen: watch::Sender::new(true),
        });
        Self::open(dir, house)
    }

    fn open(dir: PathBuf, house: Arc<TestHouse>) -> Self {
        // Only this computer, so that no firewall asks.
        let address = SocketAddr::from(([127, 0, 0, 1], 0));
        let devices = Devices::new(&dir, address, Arc::clone(&house) as Arc<dyn House>);
        let shutdown = CancellationToken::new();
        tokio::spawn(devices.clone().run(shutdown.clone()));
        Self {
            dir,
            house,
            devices,
            shutdown,
        }
    }

    async fn address(&self) -> SocketAddr {
        let mut door = self.devices.door();
        let open = tokio::time::timeout(Duration::from_secs(5), door.wait_for(Option::is_some));
        let address = open.await.expect("in time").expect("open");
        address.expect("some")
    }

    async fn pairs(&self, keys: &Keys) -> Phone {
        let code = self.devices.opens_pairing().expect("code");
        let address = Some(self.address().await.to_string());
        let client = Client::start(keys.clone(), Target::New { code, address }).expect("client");
        let mut phone = Phone::new(client);
        phone.greets(&companion(30), false, 0).await;
        phone
    }

    async fn returns(&self, keys: &Keys, home: &Home) -> Phone {
        let home = Home {
            address: Some(self.address().await),
            ..home.clone()
        };
        Phone::new(Client::start(keys.clone(), Target::Known(home)).expect("client"))
    }

    fn points(&self) -> u32 {
        lock(&self.house.companion).state().bond.points
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.shutdown.cancel();
    }
}

struct Phone {
    client: Client,
    home: Option<Home>,
}

impl Phone {
    const fn new(client: Client) -> Self {
        Self { client, home: None }
    }

    async fn event(&mut self) -> Event {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(event) = self.client.poll() {
                return event;
            }
            assert!(Instant::now() < end, "nothing happened");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The first message that `finds` something in.
    async fn hears<T>(&mut self, finds: impl Fn(&ToDevice, &[u8]) -> Option<T>) -> T {
        loop {
            if let Event::Message(message, blob) = self.event().await
                && let Some(found) = finds(&message, &blob)
            {
                return found;
            }
        }
    }

    async fn greets(&mut self, life: &Companion, has_figure: bool, moved_ms: i64) {
        let Event::Connected(home) = self.event().await else {
            panic!("not connected");
        };
        self.home = Some(home);
        let hello = Hello {
            version: LINK_VERSION,
            name: "Pixel".into(),
            abilities: vec![
                Ability::ShowsFigure,
                Ability::Writes,
                Ability::PlaysSound,
                Ability::Hears,
            ],
            has_figure,
            moved_ms,
            base: 0,
            life: serde_json::to_value(life.travels(MOOD)).expect("json"),
        };
        (self.client).send(ToHome::Hello(Box::new(hello)), Vec::new());
    }

    async fn welcome(&mut self) -> Welcome {
        self.hears(|message, _| match message {
            ToDevice::Welcome(welcome) => Some((**welcome).clone()),
            _ => None,
        })
        .await
    }

    async fn moved(&mut self) -> (Place, Option<Traveller>) {
        self.hears(|message, _| match message {
            ToDevice::Moved { place, life, .. } => {
                let life = life
                    .clone()
                    .map(|life| serde_json::from_value(life).expect("life"));
                Some((*place, life))
            }
            _ => None,
        })
        .await
    }
}

async fn until(what: &str, is_so: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !is_so() {
        assert!(Instant::now() < end, "{what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn she_goes_to_the_phone_and_comes_back() {
    let scene = Scene::new("moves");
    let keys = Keys::generate().expect("keys");
    let mut phone = scene.pairs(&keys).await;
    let welcome = phone.welcome().await;
    assert_eq!(welcome.place, Place::Home);
    assert_eq!(scene.points(), 230, "what the phone had is added");
    let mut on_phone = companion(0);
    on_phone.becomes(serde_json::from_value(welcome.life).expect("life"), now());
    assert_eq!(on_phone.state().bond.points, 230);
    assert!(scene.devices.pairing().is_none(), "one code, one device");

    // At home she does not do on the phone what she does here.
    scene
        .house
        .commands
        .send(DaemonToStage::PlayHands)
        .expect("send");
    phone.client.send(ToHome::Come, Vec::new());
    let (place, life) = phone.moved().await;
    assert_eq!(place, Place::Here);
    on_phone.becomes(life.expect("she brings it along"), now());
    assert!(*scene.house.hidden.borrow() && scene.house.is_there.load(Ordering::Relaxed));
    assert_eq!(scene.house.left.load(Ordering::Relaxed), 1);

    phone.client.send(
        ToHome::Say {
            text: " Tanzt du ".into(),
        },
        Vec::new(),
    );
    // What she does and what she says come in any order.
    let (mut did, mut said) = (None, None);
    while did.is_none() || said.is_none() {
        let message = phone.hears(|message, _| Some(message.clone())).await;
        match message {
            ToDevice::Stage { message } => did = Some(message),
            ToDevice::Said { who, text } => said = Some((who, text)),
            _ => {}
        }
    }
    assert_eq!(did, Some(DaemonToStage::PlayHands));
    assert_eq!(said, Some((Speaker::Figure, "Tanzt du? Ja!".into())));

    // She eats there, twice told, and that counts once.
    on_phone.fed(now(), Food::Apple);
    let points = on_phone.state().bond.points;
    assert!(points > 230);
    let life = serde_json::to_value(on_phone.travels(MOOD)).expect("json");
    phone
        .client
        .send(ToHome::Life { life: life.clone() }, Vec::new());
    phone.client.send(ToHome::Goes { life }, Vec::new());
    assert_eq!(phone.moved().await.0, Place::Home);
    until("she is back", || !*scene.house.hidden.borrow()).await;
    assert_eq!(scene.points(), points);
    let snacks = lock(&scene.house.companion).state().snacks.clone();
    assert_eq!(snacks, on_phone.state().snacks);

    // The user calls her back from the computer.
    phone.client.send(ToHome::Come, Vec::new());
    assert_eq!(phone.moved().await.0, Place::Here);
    scene.house.hidden.send_replace(false);
    assert_eq!(phone.moved().await.0, Place::Home);
    assert!(!scene.devices.is_away());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn she_may_leave_while_nobody_is_connected() {
    let scene = Scene::new("alone");
    let keys = Keys::generate().expect("keys");
    let mut phone = scene.pairs(&keys).await;
    let mut on_phone = companion(0);
    let welcome = phone.welcome().await;
    on_phone.becomes(serde_json::from_value(welcome.life).expect("life"), now());
    let home = phone.home.clone().expect("home");
    drop(phone);
    until("gone", || !scene.devices.shown()[0].is_connected).await;

    // On the way somewhere, the user called her on the phone and fed her.
    on_phone.fed(now(), Food::Cake);
    let points = on_phone.state().bond.points;
    let mut phone = scene.returns(&keys, &home).await;
    phone.greets(&on_phone, true, now().ms).await;
    assert_eq!(phone.welcome().await.place, Place::Here);
    assert!(*scene.house.hidden.borrow(), "there is only one of her");
    assert_eq!(scene.points(), points);
    drop(phone);
    until("gone", || !scene.house.is_there.load(Ordering::Relaxed)).await;
    assert!(scene.devices.is_away(), "she stays there");

    // The program starts again: she is still there, and what the phone says about
    // earlier does not count.
    scene.shutdown.cancel();
    until("stored", || {
        Book::read(&scene.dir.join(FILE)).away.is_some()
    })
    .await;
    scene.house.hidden.send_replace(false);
    let again = Scene::open(scene.dir.clone(), Arc::clone(&scene.house));
    assert!(*again.house.hidden.borrow());
    again.house.hidden.send_replace(false);
    until("called home", || !again.devices.is_away()).await;
    let mut phone = again.returns(&keys, &home).await;
    phone.greets(&on_phone, true, now().ms - 60_000).await;
    assert_eq!(phone.welcome().await.place, Place::Home);
    assert_eq!(again.points(), points, "nothing counts twice");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_with_the_code_and_only_until_separated() {
    let scene = Scene::new("code");
    let keys = Keys::generate().expect("keys");
    assert!(scene.devices.door().borrow().is_none(), "closed at first");
    let _shown = scene.devices.opens_pairing().expect("code");
    let address = scene.address().await.to_string();
    let other = Target::New {
        code: PairingCode::generate().expect("code"),
        address: Some(address),
    };
    let mut stranger = Phone::new(Client::start(keys.clone(), other).expect("client"));
    stranger.greets(&companion(5000), false, 0).await;
    assert!(matches!(
        stranger.event().await,
        Event::Refused(Refusal::WrongCode)
    ));
    assert_eq!(scene.points(), 200);
    assert!(scene.devices.shown().is_empty());
    for _ in 1..WRONG_CODES {
        assert!(scene.devices.pairing().is_some());
        scene.devices.wrong_code();
    }
    assert!(scene.devices.pairing().is_none(), "no more guessing");

    let mut phone = scene.pairs(&keys).await;
    phone.welcome().await;
    let key = scene.devices.shown()[0].key;
    assert_eq!(key, keys.public());
    phone.client.send(ToHome::Come, Vec::new());
    phone.moved().await;
    scene.devices.forgets(key).await;
    phone
        .hears(|message, _| (*message == ToDevice::Unpaired).then_some(()))
        .await;
    assert!(scene.devices.shown().is_empty());
    assert!(
        !*scene.house.hidden.borrow(),
        "she is not lost with the phone"
    );
    until("closed", || scene.devices.door().borrow().is_none()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sends_her_file_in_pieces() {
    let scene = Scene::new("file");
    let keys = Keys::generate().expect("keys");
    let mut phone = scene.pairs(&keys).await;
    let figure = phone.welcome().await.figure.expect("a figure");
    let whole = std::fs::read(&scene.house.figure).expect("file");
    assert_eq!(figure.size, whole.len() as u64);
    let from = 100_000;
    let wish = |sha256: &str| ToHome::WantsFigure {
        sha256: sha256.to_owned(),
        from,
    };
    phone.client.send(wish(&figure.sha256), Vec::new());
    let mut got = whole[..100_000].to_vec();
    while got.len() < whole.len() {
        let (at, piece) = phone
            .hears(|message, blob| match message {
                ToDevice::FigurePart { from, .. } => Some((*from, blob.to_vec())),
                _ => None,
            })
            .await;
        assert_eq!(at, got.len() as u64);
        got.extend(piece);
    }
    assert_eq!(got, whole);
    // Another one than she has now.
    phone.client.send(wish("0123"), Vec::new());
    let told = phone.hears(|message, _| match message {
        ToDevice::Figure { figure } => Some(figure.clone()),
        _ => None,
    });
    assert_eq!(told.await, figure);
}

#[test]
fn a_device_hears_nothing_of_the_desktop() {
    use DaemonToStage as M;
    assert!(is_for_device(&M::StopSpeaking { utterance_id: 1 }));
    let private = [
        M::RequestPortrait,
        M::StopActivity,
        M::CloseConfirmation { id: 1 },
        M::ConsoleAnswer { text: "x".into() },
        M::Avatar { file: "x".into() },
    ];
    for message in private {
        assert!(!is_for_device(&message), "{message:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn her_voice_and_the_ears_go_along() {
    let scene = Scene::new("voice");
    let keys = Keys::generate().expect("keys");
    let mut phone = scene.pairs(&keys).await;
    phone.welcome().await;
    let listens = |message: &ToDevice, _: &[u8]| match message {
        ToDevice::Listens { can } => Some(*can),
        _ => None,
    };
    assert!(phone.hears(listens).await);
    scene.house.can_listen.send_replace(false);
    assert!(!phone.hears(listens).await);

    // Before she is there, the phone neither plays nor hears anything for her.
    let open = ToHome::Microphone {
        is_open: true,
        cancels_echo: true,
    };
    phone.client.send(open, Vec::new());
    (phone.client).send(ToHome::Sound, samples_to_bytes(&[0.9; 4]));
    phone.client.send(ToHome::Come, Vec::new());
    assert_eq!(phone.moved().await.0, Place::Here);
    let is_open = || scene.house.microphone.borrow().is_some();
    until("the microphone counts now", is_open).await;
    assert!(lock(&scene.house.sound).is_empty());
    let Output::There(voice) = scene.house.output.borrow().clone() else {
        panic!("not heard there");
    };

    let pcm = nudgeling_voice::wav::Pcm {
        sample_rate: 24_000,
        samples: vec![0.5; 100],
    };
    for sent in [
        Sent::Begin(4, pcm),
        Sent::More(4, vec![0.25; 50]),
        Sent::Soft(true),
        Sent::End(4),
        Sent::Silence,
    ] {
        voice.send(sent).expect("connected");
    }
    let mut got = Vec::new();
    while got.last() != Some(&(ToDevice::Silence, 0)) {
        let next = phone.hears(|message, blob| match message {
            ToDevice::Clip { .. } | ToDevice::Soft { .. } | ToDevice::Silence => {
                Some((message.clone(), blob.len()))
            }
            _ => None,
        });
        got.push(next.await);
    }
    let clip = |clip| ToDevice::Clip { id: 4, clip };
    let expected = [
        (clip(Clip::Begin { rate: 24_000 }), 200),
        (clip(Clip::More), 100),
        (ToDevice::Soft { on: true }, 0),
        (clip(Clip::End), 0),
        (ToDevice::Silence, 0),
    ];
    assert_eq!(got, expected);

    for state in [Played::Started, Played::Finished] {
        phone
            .client
            .send(ToHome::Played { id: 4, state }, Vec::new());
    }
    (phone.client).send(ToHome::Sound, samples_to_bytes(&[0.5; 3]));
    until("heard", || lock(&scene.house.sound).len() == 3).await;
    let played = lock(&scene.house.played).clone();
    let expected = [PlaybackEvent::Started(4), PlaybackEvent::Finished(4)];
    assert_eq!(played, expected);

    // Nobody can hear her while the phone is away; back home it is as before.
    let home = phone.home.clone().expect("home");
    drop(phone);
    let is = |what: fn(&Output) -> bool| what(&scene.house.output.borrow());
    until("nowhere", || is(|o| matches!(o, Output::Nowhere))).await;
    assert!(scene.house.microphone.borrow().is_none());
    scene.devices.is_answered("Wo bist du?".into());
    let mut phone = scene.returns(&keys, &home).await;
    phone.greets(&companion(0), true, 0).await;
    let line = phone.hears(|message, _| match message {
        ToDevice::Said { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(line.await, "Wo bist du?", "it can still be read");
    scene.house.hidden.send_replace(false);
    until("here", || is(|o| matches!(o, Output::Here))).await;
}
