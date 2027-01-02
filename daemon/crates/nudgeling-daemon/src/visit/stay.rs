//! What the two do while the friend is there, from hello to goodbye.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use nudgeling_brain::companion::friends::words::{Fits, Say, Words};
use nudgeling_brain::companion::friends::{Deed, Friend, Manner, Score, Visit, moments};
use nudgeling_brain::companion::lines::{self, fill};
use nudgeling_brain::companion::{Now, Reaction};
use nudgeling_protocol::{
    Activity, CardGame, DaemonToStage, Expression, Film, Gesture, HandstandState,
    HorizontalDirection, Language, Locomotion, LookTarget, MusicBeat, ScreenPoint, Show,
    StageToDaemon, UiLanguage,
};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

use super::small_talk::{self, Scene, Side, Subject, Talk};
use super::{
    APART, CLOSE_ENOUGH, EXACTLY, GREETINGS, Visits, WALKS_WITHIN, beside, games, meeting, next,
    on_one_floor, reach,
};
use crate::confirm::Decision;
use crate::conversation::GuestVoice;
use crate::discretion;
use crate::ipc::StageHub;
use crate::life::{Stand, bubble_ms, lock};
use crate::perch::Percher;
use crate::weather::Sky;

mod cards;
mod pair;

/// The last beat of the music and when it was told.
pub(super) type Heard = watch::Sender<Option<(MusicBeat, Instant)>>;

/// Between two things they do.
const PAUSE: Duration = Duration::from_secs(9);
/// The user talks to the figure: the friend waits so long, then they do
/// something else.
const PATIENCE: Duration = Duration::from_secs(45);
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// A beat that was told longer ago is over; it is told every few seconds.
const BEAT_LASTS: Duration = Duration::from_secs(12);
const TELL_BEAT_EVERY: Duration = Duration::from_secs(4);
const DANCE: Duration = Duration::from_secs(40);
/// One round of a gesture without music, and of a hand.
const DANCE_STEPS: Duration = Duration::from_secs(7);
const SHOW_HAND: Duration = Duration::from_millis(3400);
const TEA: Duration = Duration::from_secs(50);
const FILM: Duration = Duration::from_secs(120);
/// They watch without a word for so long, and begin no talk so shortly before the end.
const WATCHES: Duration = Duration::from_secs(9);
const READING: Duration = Duration::from_secs(50);
const FISHING: Duration = Duration::from_secs(70);
const SITTING: Duration = Duration::from_secs(30);
/// To a window and up onto it.
const SEATED_WITHIN: Duration = Duration::from_secs(20);
/// Time to get down again.
const GETS_DOWN: Duration = Duration::from_secs(4);
const HANDSTANDS_WITHIN: Duration = Duration::from_secs(45);
/// The model writes a talk within this time or not at all.
const WRITES_WITHIN: Duration = Duration::from_secs(20);
const LOOKS_UP_WITHIN: Duration = Duration::from_secs(6);
/// What of the internet goes to the model.
const MOST_FACTS: usize = 3;
const FACT_CHARS: usize = 400;
const SKY_WITHIN: Duration = Duration::from_secs(5);
/// How high the visitor speaks if the speech server knows only one voice, in
/// percent.
const OTHER_PITCH: u8 = 118;
/// So long the figure looks at the visitor after one of them said something.
const LISTENS: Duration = Duration::from_secs(6);
/// They ask the user only if they are at the computer.
const USER_THERE: Duration = Duration::from_secs(60);
/// The pointer is so close that they whisper, in body heights.
const POINTER_NEAR: f32 = 0.9;
/// How often a visitor brings something, and how often the user judges.
const BRINGS: f32 = 0.5;
const JUDGES: f32 = 0.6;
/// How often it tells of another friend.
const GOSSIP: f32 = 0.35;
/// How often the visitor asks for the day first, how often they talk between
/// two things, and how often about something new then.
const ASKS_FOR_DAY: f32 = 0.55;
const TALKS_BETWEEN: f32 = 0.7;
const MAKES_UP: f32 = 0.5;
/// How often they talk about the film again, and not about something else.
const ON_FILM: f32 = 0.55;
/// How often they go on with their talk after a move while the user plays cards
/// with them.
const CHATS_WITH_USER: f32 = 0.1;

/// Follows the music that the figure hears, as the visitor's stage hears
/// nothing of it, and moves the seat of the visitor along with a shared one.
/// Never ends as long as there is a hub.
pub(super) async fn listen(hub: StageHub, heard: &Heard, guests: &StageHub) {
    use tokio::sync::broadcast::error::RecvError;
    let mut commands = hub.subscribe_commands();
    loop {
        match commands.recv().await {
            Ok(DaemonToStage::Music { beat }) => {
                heard.send_replace(beat.map(|beat| (beat, Instant::now())));
            }
            Ok(DaemonToStage::MoveSeat { by }) => guests.send(DaemonToStage::MoveSeat { by }),
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

/// A friend is there.
pub(super) struct Stay<'a> {
    pub(super) visits: &'a Visits,
    pub(super) place: watch::Receiver<Option<Stand>>,
    /// Seats the visitor.
    pub(super) percher: &'a Percher,
    pub(super) heard: watch::Receiver<Option<(MusicBeat, Instant)>>,
    pub(super) file: String,
    pub(super) name: Option<String>,
    /// As they parted the last time.
    pub(super) friend: Friend,
    pub(super) occasion: Option<Fits>,
    pub(super) record: &'a Mutex<Option<Visit>>,
    /// What the language model let them talk about on this visit.
    pub(super) subjects: Mutex<Vec<Subject>>,
}

/// `None`: something came in between, mostly the user.
type Done = Option<()>;

/// What stands between the two while they do something for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shared {
    Nothing,
    /// Its centre.
    Table(ScreenPoint),
    /// The foot of its middle, and what they watch.
    Sofa(ScreenPoint, Show),
    /// The same with a table for cards.
    Cards(ScreenPoint),
}

impl Shared {
    /// The user pushed it there.
    const fn moved_to(self, at: ScreenPoint) -> Self {
        match self {
            Self::Nothing => Self::Nothing,
            Self::Table(_) => Self::Table(at),
            Self::Sofa(_, show) => Self::Sofa(at, show),
            Self::Cards(_) => Self::Cards(at),
        }
    }

    /// The visitor is still where it can reach it.
    fn is_near(self, guest: Stand) -> bool {
        let (center, is_low) = match self {
            Self::Nothing => return true,
            Self::Table(center) => (center, guest.at.y > center.y),
            Self::Sofa(middle, _) | Self::Cards(middle) => {
                (middle, (guest.at.y - middle.y).abs() <= EXACTLY * 2)
            }
        };
        let distance = (guest.at.x - center.x).abs();
        is_low && distance >= guest.height / 8 && distance <= guest.height * 2 / 5
    }
}

/// How far apart they sit on the sofa: the stage's seats are 0.23 body heights
/// from its middle.
fn seats_apart((host, guest): (Stand, Stand)) -> i32 {
    (host.height + guest.height) / 2 * 46 / 100
}

/// The foot of the middle of a sofa for both; `None`: they do not stand right.
fn sofa_middle(pair: (Stand, Stand)) -> Option<ScreenPoint> {
    let (host, guest) = pair;
    let distance = (host.at.x - guest.at.x).abs();
    if !on_one_floor(&pair)
        || host.height + guest.height <= 0
        || (distance - seats_apart(pair)).abs() > EXACTLY * 2
    {
        return None;
    }
    Some(ScreenPoint::new(
        host.at.x.midpoint(guest.at.x),
        host.at.y.midpoint(guest.at.y),
    ))
}

/// A common tabletop in physical desktop pixels, reachable from both chairs.
fn tea_table(pair: (Stand, Stand)) -> Option<ScreenPoint> {
    let (host, guest) = pair;
    let height = (host.height + guest.height) / 2;
    let distance = (host.at.x - guest.at.x).abs();
    if !on_one_floor(&pair) || height <= 0 || (distance - height / 2).abs() > EXACTLY * 2 {
        return None;
    }
    Some(ScreenPoint::new(
        host.at.x.midpoint(guest.at.x),
        host.at.y.midpoint(guest.at.y) - height * 45 / 100,
    ))
}

impl Stay<'_> {
    /// From hello to goodbye.
    pub(super) async fn go(&self) {
        let has_whispered = AtomicBool::new(false);
        self.says_hello().await;
        self.gives_presents().await;
        let sky = self.sky().await;
        // On a day to celebrate they talk about that, else about anything.
        let opens = if self.occasion.is_some() || self.roll() < ASKS_FOR_DAY {
            self.tells_and_talks(sky).await
        } else {
            self.chats(self.any_subject()).await
        };
        if opens.is_some() {
            self.did(Deed::Talk);
        }
        self.goes_on_with_story().await;
        let has_music = self.music().is_some();
        let pranks = self.visits.settings.get().mischief;
        let plan = lock(self.visits.life.companion()).plans_visit(&self.file, has_music, pranks);
        for (turn, deed) in plan.into_iter().enumerate() {
            self.rest(&has_whispered).await;
            self.plays_what_user_wants().await;
            self.come_near(self.apart(), CLOSE_ENOUGH).await;
            if turn > 0 && self.roll() < TALKS_BETWEEN {
                self.talks_between(turn, sky).await;
                self.rest(&has_whispered).await;
                self.plays_what_user_wants().await;
            }
            // Instead of something that was not possible they may have done it.
            if !self.deeds().contains(&deed) {
                self.does(deed).await;
            }
        }
        self.rest(&has_whispered).await;
        self.plays_what_user_wants().await;
        self.says_goodbye().await;
    }

    // --- Tools ----------------------------------------------------------------

    fn note(&self, change: impl FnOnce(&mut Visit)) {
        let mut record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(record) = record.as_mut() {
            change(record);
        }
    }

    /// How the visitor behaves.
    fn manner(&self) -> Manner {
        lock(self.visits.life.companion()).manner_of(&self.file)
    }

    /// A few words that only these two characters would say to each other.
    async fn shows_chemistry(&self) -> Done {
        let words = lock(self.visits.life.companion()).chemistry_words(&self.file);
        let (says, answer) = words?;
        self.says(Side::Guest, &says).await?;
        self.says(Side::Host, &answer).await
    }

    fn did(&self, deed: Deed) {
        self.note(|visit| visit.did.push(deed));
    }

    fn deeds(&self) -> Vec<Deed> {
        let record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        record.as_ref().map_or_else(Vec::new, |r| r.did.clone())
    }

    fn language(&self) -> Language {
        self.visits.settings.get().figure_language
    }

    fn roll(&self) -> f32 {
        lock(self.visits.life.companion()).roll()
    }

    /// Either of the two.
    fn either(&self) -> Side {
        if self.roll() < 0.5 {
            Side::Guest
        } else {
            Side::Host
        }
    }

    fn plays(&self, side: Side, gesture: Gesture) {
        match side {
            Side::Host => self.visits.life.plays(gesture),
            Side::Guest => {
                let message = DaemonToStage::PlayGesture { gesture };
                self.visits.guests.send(message);
            }
        }
    }

    fn both_play(&self, gesture: Gesture) {
        self.plays(Side::Host, gesture);
        self.plays(Side::Guest, gesture);
    }

    /// Waits until the user is done talking to the figure, and the figure
    /// itself with what it says aloud.
    async fn is_free(&self) -> Done {
        let free = async {
            while !self.visits.life.may_chat() {
                sleep(LOOK_EVERY).await;
            }
        };
        timeout(PATIENCE, free).await.ok()
    }

    /// Says it and leaves time to read it.
    async fn says(&self, side: Side, text: &str) -> Done {
        self.is_free().await?;
        self.host_looks_at_guest();
        match side {
            Side::Host => self.visits.life.answers(text),
            Side::Guest => {
                self.guest_face(Expression::Happy);
                self.guest_says(text);
            }
        }
        self.reads(text).await;
        if side == Side::Guest {
            self.guest_face(Expression::Neutral);
        }
        Some(())
    }

    /// While they talk the figure looks at the visitor, who does so anyway.
    fn host_looks_at_guest(&self) {
        if let Some(guest) = *self.place.borrow() {
            let target = LookTarget::Friend {
                point: guest.head(),
            };
            self.visits.life.glance(target, LISTENS);
        }
    }

    async fn reads(&self, text: &str) {
        let ms = u64::from(bubble_ms(text).min(5000));
        sleep(Duration::from_millis(ms)).await;
    }

    /// In a bubble and with its own voice.
    fn guest_says(&self, text: &str) {
        self.guest_bubble(text);
        let settings = self.visits.settings.get();
        let (voice, pace) = self.visits.voices.of_guest(&self.file, &settings);
        let guest = GuestVoice {
            hub: self.visits.guests.clone(),
            voice,
            pace,
            // Nobody could tell the two apart otherwise.
            pitch: if voice.is_some() { 100 } else { OTHER_PITCH },
        };
        self.visits.life.friend_says(text, guest);
    }

    fn guest_bubble(&self, text: &str) {
        self.visits.guests.send(DaemonToStage::ShowBubble {
            text: text.to_owned(),
            duration_ms: bubble_ms(text),
        });
    }

    fn guest_face(&self, expression: Expression) {
        self.visits.guests.send(DaemonToStage::SetExpression {
            expression,
            weight: 1.0,
            fade_ms: 200,
        });
    }

    fn words(&self, what: Say) -> String {
        lock(self.visits.life.companion()).visit_words(what)
    }

    async fn line(&self, side: Side, what: Say) -> Done {
        let line = self.words(what);
        self.says(side, &line).await
    }

    async fn line_with(&self, side: Side, what: Say, parts: &[(&str, &str)]) -> Done {
        let line = fill(&self.words(what), parts);
        self.says(side, &line).await
    }

    /// Nothing happens for a while. If the pointer comes close, they whisper,
    /// once per visit.
    async fn rest(&self, has_whispered: &AtomicBool) {
        let end = Instant::now() + PAUSE;
        while Instant::now() < end {
            sleep(LOOK_EVERY).await;
            if self.visits.life.cards().is_wanted() {
                return;
            }
            if !has_whispered.load(Ordering::Relaxed) && self.is_pointer_near() {
                has_whispered.store(true, Ordering::Relaxed);
                self.plays(Side::Guest, Gesture::FingerToLips);
                self.line(Side::Guest, Say::Whisper).await;
                self.line(Side::Host, Say::Giggle).await;
                return;
            }
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn is_pointer_near(&self) -> bool {
        let (Some(guest), Ok(pointer)) = (
            *self.place.borrow(),
            self.visits.desktop.get_cursor_position(),
        ) else {
            return false;
        };
        let (dx, dy) = (
            pointer.x - guest.at.x,
            pointer.y - (guest.at.y - guest.height / 2),
        );
        (dx as f32).hypot(dy as f32) < guest.height as f32 * POINTER_NEAR
    }

    /// The beat right now, if there is music.
    fn music(&self) -> Option<MusicBeat> {
        let (beat, told) = (*self.heard.borrow())?;
        let ago = told.elapsed();
        (ago < BEAT_LASTS).then(|| games::beat_later(beat, ago))
    }

    async fn sky(&self) -> Option<Fits> {
        if !self.visits.weather.has_place() {
            return None;
        }
        let report = timeout(SKY_WITHIN, self.visits.weather.report()).await;
        match report.ok()?.ok()?.sky {
            // At night the clear sky is no sunshine.
            Sky::Clear if (7..=18).contains(&Now::at(&ZonedDateTime::now()).hour()) => {
                Some(Fits::Sun)
            }
            Sky::Rain => Some(Fits::Rain),
            Sky::Snow => Some(Fits::Snow),
            Sky::Storm => Some(Fits::Storm),
            _ => None,
        }
    }

    /// Usual distance between the two.
    fn apart(&self) -> i32 {
        APART * i32::from(self.visits.settings.get().figure_size) / 100
    }

    /// Walks beside the figure, `apart` from it, and waits until it is there,
    /// give or take `off`.
    async fn come_near(&self, apart: i32, off: i32) {
        let Some((desktop, host)) = self.visits.life.place() else {
            return;
        };
        let mut place = self.place.clone();
        let guest = place.borrow().map(|guest| guest.at.x);
        let goal = beside(desktop, host, guest, apart);
        let is_there = |s: &Option<Stand>| s.is_some_and(|s| (s.at.x - goal).abs() <= off);
        if is_there(&place.borrow()) {
            return;
        }
        self.visits.guests.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(goal, desktop.bottom()),
            locomotion: Locomotion::Walk,
            speed_px_per_s: 0.0,
        });
        // If something is in the way it talks from where it is.
        let _ = timeout(WALKS_WITHIN, place.wait_for(is_there)).await;
    }

    // --- Hello and goodbye ----------------------------------------------------

    async fn says_hello(&self) {
        // How well it stands on its hands is different every time.
        let skill = self.roll();
        self.visits.guests.send(DaemonToStage::Fitness { skill });
        self.host_looks_at_guest();
        self.come_near(self.apart(), CLOSE_ENOUGH).await;
        self.visits.life.welcomes();
        self.plays(Side::Guest, Gesture::Wave);
        sleep(Duration::from_secs(3)).await;
        self.greets().await;
        let friend = &self.friend;
        let today = Now::at(&ZonedDateTime::now()).day;
        let game = |score: Score| Words::of(self.language()).game(score.game).to_owned();
        let name = self.name.as_deref();
        let recalls = self.roll() < 0.7;
        let (what, part) = match (friend.score, name) {
            (_, Some(name)) if friend.visits == 0 => (Say::FirstTime, name.to_owned()),
            _ if friend.was_long_gone(today) => (Say::LongGone, String::new()),
            (Some(score), _) if recalls && score.guest_won => (Say::LastWon, game(score)),
            (Some(score), _) if recalls => (Say::LastLost, game(score)),
            _ if friend.level() >= 2 => (Say::Close, String::new()),
            _ => (Say::Again, String::new()),
        };
        self.line_with(Side::Guest, what, &[("{name}", &part), ("{game}", &part)])
            .await;
    }

    /// A hug, a fist bump or a high five. If one of them sits on a window or
    /// has something else to do, waving was enough.
    async fn greets(&self) {
        // Who is shy does not hug strangers.
        let open = if self.manner() == Manner::Shy && self.friend.level() < 2 {
            &GREETINGS[1..]
        } else {
            &GREETINGS[..]
        };
        let count = u32::try_from(open.len()).unwrap_or(1);
        let how = open[games::part(self.roll(), count) as usize];
        let stands = || self.visits.life.stand().zip(*self.place.borrow());
        let Some(pair) = stands().filter(on_one_floor) else {
            return;
        };
        self.come_near(reach(how, pair), EXACTLY).await;
        // It turns to the front and stands still.
        sleep(Duration::from_millis(600)).await;
        let Some(meet) = stands().and_then(|pair| meeting(how, pair)) else {
            return;
        };
        tracing::info!(?how, "the friends greet each other");
        self.visits.life.greets(how, meet);
        self.visits
            .guests
            .send(DaemonToStage::GreetFriend { how, meet });
        sleep(Duration::from_secs(5)).await;
    }

    /// The figure returns the last present, or the visitor brings one.
    async fn gives_presents(&self) -> Done {
        let (giver, what) = if self.friend.owes_for.is_some() {
            (Side::Host, Say::PresentBack)
        } else if self.roll() < BRINGS {
            (Side::Guest, Say::PresentBring)
        } else {
            return None;
        };
        let mut present = lock(self.visits.life.companion()).picks_present();
        let presents = &Words::of(self.language()).presents;
        if self.friend.owes_for == Some(present) {
            // Not the same thing back.
            present = (present + 1) % u8::try_from(presents.len()).unwrap_or(1).max(1);
        }
        let thing = presents.get(usize::from(present))?;
        self.line_with(giver, what, &[("{what}", thing)]).await?;
        if giver == Side::Guest {
            lock(self.visits.life.companion()).keeps_present(present);
        }
        self.note(|visit| match giver {
            Side::Host => visit.returned = true,
            Side::Guest => visit.brought = Some(present),
        });
        let taker = other(giver);
        self.plays(taker, Gesture::Heart);
        self.line(taker, Say::PresentThanks).await
    }

    async fn says_goodbye(&self) {
        let did = self.deeds();
        let line = lock(self.visits.life.companion()).says_bye(&did);
        self.says(Side::Guest, &line).await;
        self.visits.life.sees_off();
        self.plays(Side::Guest, Gesture::Wave);
        sleep(Duration::from_secs(4)).await;
    }

    // --- Talking --------------------------------------------------------------

    /// The visitor says something and the figure answers: about something
    /// `special`, or whatever fits the hour, the season and the weather.
    async fn talks(&self, special: Option<Fits>, sky: Option<Fits>) -> Done {
        self.is_free().await?;
        let mut usual = moments(Now::at(&ZonedDateTime::now()));
        usual.extend(sky);
        usual.push(Fits::Any);
        let special: Vec<Fits> = special.into_iter().collect();
        let pair = lock(self.visits.life.companion()).small_talk(&special, &usual);
        let (says, answers) = pair?;
        self.says(Side::Guest, &says).await?;
        self.says(Side::Host, &answers).await?;
        self.visits.identity.visitor_talked(&says, &answers);
        Some(())
    }

    /// The visitor asks how the day was, then they talk.
    async fn tells_and_talks(&self, sky: Option<Fits>) -> Done {
        self.line(Side::Guest, Say::HowWasDay).await?;
        let now = Now::at(&ZonedDateTime::now());
        let told = {
            let mut companion = lock(self.visits.life.companion());
            let mut told = companion.tells_of_its_day(now, sky, 2);
            if companion.roll() < GOSSIP {
                told.extend(companion.tells_of_another(now, &self.file));
            }
            told
        };
        for (index, line) in told.iter().enumerate() {
            self.says(Side::Host, line).await?;
            if index == 0 {
                self.plays(Side::Guest, Gesture::Nod);
                self.line(Side::Guest, Say::Interested).await?;
            }
        }
        if let Some(occasion) = self.occasion {
            return self.talks(Some(occasion), sky).await;
        }
        match self.makes_up(Subject::Day, &told).await {
            Some(talk) => self.recites(talk).await,
            None => self.talks(None, sky).await,
        }
    }

    /// Who clashes, or gets along well, shows it once. Otherwise they talk
    /// about anything.
    async fn talks_between(&self, turn: usize, sky: Option<Fits>) -> Done {
        if turn == 1 && self.shows_chemistry().await.is_some() {
            return Some(());
        }
        if self.roll() < MAKES_UP {
            return self.chats(self.any_subject()).await;
        }
        let special = (turn == 1).then(|| self.manner().fits()).or(sky);
        self.talks(special, sky).await
    }

    fn any_subject(&self) -> Subject {
        let had = self.subjects.lock().unwrap_or_else(PoisonError::into_inner);
        // Each one once, before one comes again.
        let all = [
            Subject::Film,
            Subject::Book,
            Subject::Story,
            Subject::WhatIf,
        ];
        let new: Vec<Subject> = all.into_iter().filter(|s| !had.contains(s)).collect();
        drop(had);
        let left = if new.is_empty() { &all[..] } else { &new[..] };
        let count = u32::try_from(left.len()).unwrap_or(1);
        left[games::part(self.roll(), count) as usize]
    }

    /// A talk of their own about `subject`, or else fixed lines.
    async fn chats(&self, subject: Subject) -> Done {
        if let Some(talk) = self.makes_up(subject, &[]).await {
            return self.recites(talk).await;
        }
        let special = match subject {
            Subject::WhatIf => None,
            Subject::Watching(_) => Some(Fits::Tv),
            _ => Some(Fits::Story),
        };
        self.talks(special, None).await
    }

    /// The visitor tells how its story went on since the last visit.
    async fn goes_on_with_story(&self) -> Done {
        let chapter = lock(self.visits.life.companion()).next_chapter(&self.file)?;
        self.is_free().await?;
        self.says(Side::Guest, &chapter.says).await?;
        if let Some(find) = chapter.brings {
            self.visits.life.shows_find(find);
        }
        self.says(Side::Host, &chapter.answers).await?;
        let now = Now::at(&ZonedDateTime::now());
        lock(self.visits.life.companion()).heard_chapter(now, &self.file, &chapter);
        self.visits
            .identity
            .visitor_talked(&chapter.says, &chapter.answers);
        self.note(|visit| {
            if !visit.topics.contains(&chapter.title) {
                visit.topics.push(chapter.title);
            }
        });
        Some(())
    }

    async fn recites(&self, talk: Talk) -> Done {
        // Also if they are interrupted: they began to talk about it.
        if let Some(title) = talk.title {
            self.note(|visit| visit.topics.push(title));
        }
        for (side, line) in &talk.lines {
            self.says(*side, line).await?;
            // The user waits for the cards: they do not finish every sentence.
            if *side == Side::Host && self.visits.life.cards().is_wanted() {
                break;
            }
        }
        let last = |who| talk.lines.iter().rfind(|(side, _)| *side == who);
        if let (Some((_, says)), Some((_, answer))) = (last(Side::Guest), last(Side::Host)) {
            self.visits.identity.visitor_talked(says, answer);
        }
        Some(())
    }

    /// What the internet says about films or books, if the user lets the figure
    /// look things up. Only the words of [`Subject::question`] go out.
    async fn looks_up(&self, subject: Subject) -> Vec<String> {
        let settings = self.visits.settings.get();
        let year = ZonedDateTime::now().year();
        let question = subject.question(self.language().of_prompts(), year, self.roll());
        let Some(question) = question.filter(|_| settings.looks_up) else {
            return Vec::new();
        };
        let search = self.visits.search.look_up(&question, self.language());
        match timeout(LOOKS_UP_WITHIN, search).await {
            Ok(Ok(answer)) => (answer.found)
                .iter()
                .take(MOST_FACTS)
                .map(|found| found.text.chars().take(FACT_CHARS).collect())
                .collect(),
            Ok(Err(err)) => {
                tracing::debug!(%err, "the friends know no news");
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }

    /// A talk of their own, if there is a language model. It hears of nothing
    /// but what is in [`Scene`]. Gives way if the user talks.
    async fn makes_up(&self, subject: Subject, told: &[String]) -> Option<Talk> {
        let conversation = self.visits.life.conversation()?;
        self.is_free().await?;
        let llm = conversation.llm()?;
        let host = self.visits.identity.name();
        let traits = lock(self.visits.life.companion()).traits().showing();
        let prompts = self.language().of_prompts();
        let host_is: Vec<&str> = traits
            .iter()
            .take(2)
            .map(|t| t.name(prompts.shown()))
            .collect();
        if self.visits.life.body().pastimes.doing().is_none() {
            self.plays(Side::Guest, Gesture::Think);
        }
        let facts = self.looks_up(subject).await;
        let mut known = self.friend.topics.clone();
        self.note(|visit| known.extend_from_slice(&visit.topics));
        let scene = Scene {
            host: &host,
            host_is: &host_is.join(", "),
            guest: self.name.as_deref(),
            manner: self.manner(),
            hour: Now::at(&ZonedDateTime::now()).hour().into(),
            told,
            subject,
            known: &known,
            facts: &facts,
            are_friends: self.friend.level() > 0,
        };
        let talks = async {
            while !conversation.is_busy() {
                sleep(LOOK_EVERY / 5).await;
            }
        };
        let talk = tokio::select! {
            biased;
            () = talks => return None,
            talk = timeout(
                WRITES_WITHIN,
                small_talk::make_up(llm.as_ref(), &scene, self.language()),
            ) => talk,
        };
        // It pushed the usual prompt out of the server's cache.
        let again = std::sync::Arc::clone(conversation);
        tokio::spawn(async move { again.warm_up().await });
        match talk {
            Ok(Ok(talk)) => {
                let mut had = self.subjects.lock().unwrap_or_else(PoisonError::into_inner);
                had.push(subject);
                Some(talk)
            }
            Ok(Err(err)) => {
                tracing::debug!("the friends use fixed lines: {err:#}");
                None
            }
            Err(_) => {
                tracing::debug!("the friends use fixed lines: the model is slow");
                None
            }
        }
    }

    // --- Doing something ------------------------------------------------------

    async fn does(&self, deed: Deed) {
        let mut deed = deed;
        let mut done = self.tries(deed).await;
        // No window with room for two, or none beside each other: there is
        // always tea and something to tell.
        for instead in [Deed::Tea, Deed::Story] {
            if done.is_none() && deed != instead && !self.deeds().contains(&instead) {
                deed = instead;
                done = self.tries(deed).await;
            }
        }
        tracing::info!(?deed, done = done.is_some(), "the friends did something");
        if done.is_some() {
            self.did(deed);
        }
    }

    async fn tries(&self, deed: Deed) -> Done {
        self.is_free().await?;
        match deed {
            // They do that anyway.
            Deed::Talk => None,
            Deed::Dance => self.dance().await,
            Deed::Guess => self.guess().await,
            Deed::Hands => self.show_hands().await,
            Deed::Tea => self.drink_tea().await,
            Deed::Fish => self.fish().await,
            Deed::Sit => self.sit_and_look().await,
            Deed::Handstand => self.stand_on_hands().await,
            Deed::Hide => self.hide().await,
            Deed::TicTacToe => self.tic_tac_toe().await,
            Deed::Four => self.four().await,
            Deed::Ball => self.play_ball().await,
            Deed::PushUps => self.push_ups().await,
            Deed::Tricks => self.show_tricks().await,
            Deed::Charades => self.act_out().await,
            Deed::Story => self.tell_stories().await,
            Deed::Read => self.read().await,
            Deed::Prank => self.tease().await,
            Deed::Television => self.watch_television().await,
            Deed::MauMau => self.play_cards(CardGame::MauMau).await,
            Deed::Blackjack => self.play_cards(CardGame::Blackjack).await,
            Deed::Colors => self.play_cards(CardGame::Colors).await,
        }
    }

    /// Somebody won, or nobody.
    async fn ends(&self, game: Deed, guest_won: Option<bool>) -> Done {
        let Some(guest_won) = guest_won else {
            self.both_play(Gesture::Clap);
            return self.line(self.either(), Say::Draw).await;
        };
        self.note(|visit| visit.score = Some(Score { game, guest_won }));
        let winner = if guest_won { Side::Guest } else { Side::Host };
        self.plays(winner, Gesture::Cheer);
        self.line(winner, Say::Winner).await;
        self.sulks(other(winner)).await
    }

    async fn sulks(&self, side: Side) -> Done {
        self.is_free().await?;
        let line = self.words(Say::Loser);
        match side {
            Side::Host => self.visits.life.react(Reaction {
                face: Some((Expression::Sad, 3500)),
                gesture: Some(Gesture::Sulk),
                line: Some(line.clone()),
                ..Reaction::default()
            }),
            Side::Guest => {
                self.guest_face(Expression::Sad);
                self.plays(Side::Guest, Gesture::Sulk);
                self.guest_says(&line);
            }
        }
        self.reads(&line).await;
        if side == Side::Guest {
            self.guest_face(Expression::Neutral);
        }
        Some(())
    }

    async fn dance(&self) -> Done {
        let asks = if self.manner() == Manner::Dancer {
            Side::Guest
        } else {
            self.either()
        };
        let has_music = self.music().is_some();
        let ask = if has_music {
            Say::DanceAsk
        } else {
            Say::DanceAnyway
        };
        self.line(asks, ask).await?;
        self.line(other(asks), Say::Accepts).await?;
        if has_music {
            self.dance_to_music().await;
        } else {
            for _ in 0..2 {
                self.both_play(Gesture::Dance);
                sleep(DANCE_STEPS).await;
            }
        }
        match self.is_judged().await {
            Some(guest_won) => self.ends(Deed::Dance, Some(guest_won)).await,
            None => self.line(self.either(), Say::DanceDone).await,
        }
    }

    /// The figure dances to the beat by itself; the visitor gets the same one.
    async fn dance_to_music(&self) {
        let end = Instant::now() + DANCE;
        let mut heard = self.heard.clone();
        while Instant::now() < end {
            heard.mark_unchanged();
            let Some(beat) = self.music() else { break };
            let beat = Some(beat);
            self.visits.guests.send(DaemonToStage::Music { beat });
            let _ = timeout(TELL_BEAT_EVERY, heard.changed()).await;
        }
        self.visits.guests.send(DaemonToStage::Music { beat: None });
    }

    /// Now and then the user says who danced better: the visitor?
    async fn is_judged(&self) -> Option<bool> {
        let idle = self.visits.desktop.idle_time().unwrap_or_default();
        let name = self.name.as_deref()?;
        if idle > USER_THERE || self.roll() >= JUDGES {
            return None;
        }
        self.is_free().await?;
        let host = self.visits.identity.name();
        let question = match self.visits.settings.get().ui_language {
            UiLanguage::De => format!("Hat {name} schöner getanzt als {host}?"),
            UiLanguage::En => format!("Did {name} dance better than {host}?"),
            UiLanguage::Zh => format!("{name}跳得比{host}好看吗？"),
        };
        match self.visits.confirmer.ask(&question).await {
            Decision::Accepted | Decision::AcceptedForSession => Some(true),
            Decision::Declined => Some(false),
            Decision::TimedOut | Decision::NoStage => None,
        }
    }

    /// One has thought of a number, the other one guesses.
    async fn guess(&self) -> Done {
        let knows = self.either();
        let guesses = other(knows);
        let secret = 1 + games::part(self.roll(), games::HIGHEST);
        self.line_with(
            knows,
            Say::GuessAsk,
            &[
                ("{highest}", &games::HIGHEST.to_string()),
                ("{tries}", &games::TRIES.to_string()),
            ],
        )
        .await?;
        let lines = lines::of(self.language());
        let mut guesser = games::Guesser::new();
        for _ in 0..games::TRIES {
            let guess = guesser.guess(self.roll());
            let number = guess.to_string();
            self.plays(guesses, Gesture::Think);
            self.line_with(guesses, Say::GuessTry, &[("{number}", &number)])
                .await?;
            let (gesture, answer) = match secret.cmp(&guess) {
                std::cmp::Ordering::Equal => (Gesture::Clap, &lines.guess_right),
                std::cmp::Ordering::Greater => (Gesture::LookUp, &lines.guess_higher),
                std::cmp::Ordering::Less => (Gesture::LookDown, &lines.guess_lower),
            };
            self.plays(knows, gesture);
            self.says(knows, &fill(answer, &[("{number}", &number)]))
                .await?;
            if secret == guess {
                return self.ends(Deed::Guess, Some(guesses == Side::Guest)).await;
            }
            guesser.learns(guess, secret > guess);
        }
        let was = fill(&lines.guess_was, &[("{number}", &secret.to_string())]);
        self.says(knows, &was).await?;
        self.ends(Deed::Guess, Some(knows == Side::Guest)).await
    }

    /// Rock-paper-scissors until one has won twice.
    async fn show_hands(&self) -> Done {
        let asks = self.either();
        self.line(asks, Say::HandsAsk).await?;
        self.line(other(asks), Say::Accepts).await?;
        let language = self.language();
        let (mut guest, mut host) = (0, 0);
        for _ in 0..games::MOST_ROUNDS {
            self.is_free().await?;
            let round = games::hands(self.roll(), self.roll());
            let (guest_hand, guest_name) = games::shows(round.user, language);
            let (host_hand, host_name) = games::shows(round.buddy, language);
            self.plays(Side::Guest, guest_hand);
            self.plays(Side::Host, host_hand);
            // They count with the fist first.
            sleep(SHOW_HAND / 2).await;
            self.guest_bubble(&guest_name);
            // Not aloud: the hands are faster than the voice.
            self.visits.life.body().hub.send(DaemonToStage::ShowBubble {
                duration_ms: bubble_ms(&host_name),
                text: host_name,
            });
            sleep(SHOW_HAND).await;
            match round.user_won() {
                Some(true) => guest += 1,
                Some(false) => host += 1,
                None => {}
            }
            if guest.max(host) >= games::WINS {
                break;
            }
        }
        let guest_won = (guest != host).then_some(guest > host);
        self.ends(Deed::Hands, guest_won).await
    }

    async fn drink_tea(&self) -> Done {
        self.line(Side::Host, Say::TeaAsk).await?;
        self.line(Side::Guest, Say::Accepts).await?;
        let apart = |pair: (Stand, Stand)| (pair.0.height + pair.1.height) / 4;
        let table = self.meets_at(apart, tea_table).await?;
        let subject = self.any_subject();
        self.together(Activity::Tea, TEA, Shared::Table(table), Some(subject))
            .await
    }

    /// The visitor comes as close as `apart` says, on the floor. Returns what
    /// `between` finds between the two then.
    async fn meets_at(
        &self,
        apart: impl Fn((Stand, Stand)) -> i32,
        between: impl Fn((Stand, Stand)) -> Option<ScreenPoint>,
    ) -> Option<ScreenPoint> {
        if self.visits.life.percher().is_sitting() || self.percher.is_sitting() {
            self.gets_down().await;
        }
        let stands = || self.visits.life.stand().zip(*self.place.borrow());
        self.come_near(apart(stands()?), EXACTLY).await;
        let found = async {
            loop {
                sleep(LOOK_EVERY).await;
                if let Some(point) = stands().and_then(&between) {
                    break point;
                }
            }
        };
        timeout(Duration::from_secs(3), found).await.ok()
    }

    /// Side by side on one sofa. They talk about the film, or about something
    /// else.
    async fn watch_television(&self) -> Done {
        self.line(Side::Host, Say::TvAsk).await?;
        self.line(Side::Guest, Say::Accepts).await?;
        let middle = self.meets_at(seats_apart, sofa_middle).await?;
        let films = u32::try_from(Film::ALL.len()).unwrap_or(1);
        let film = Film::ALL[games::part(self.roll(), films) as usize];
        // The television stands where there is more room.
        let screens = self.visits.life.percher().all_screens();
        let screen = discretion::monitor_at(&screens, middle)
            .or_else(|| self.visits.life.place().map(|(desktop, _)| desktop))?;
        let side = if middle.x > screen.x + screen.width / 2 {
            HorizontalDirection::Left
        } else {
            HorizontalDirection::Right
        };
        let sofa = Shared::Sofa(
            middle,
            Show {
                film,
                side: Some(side),
            },
        );
        let subject = Subject::Watching(film);
        self.together(Activity::Television, FILM, sofa, Some(subject))
            .await
    }

    /// One talk after the other until shortly before `end`, with quiet moments
    /// in between.
    async fn talks_about_film(&self, film: Subject, end: Instant) {
        let mut subject = film;
        while Instant::now() + WATCHES * 3 < end {
            if self.chats(subject).await.is_none() {
                // The user talks, or it is over.
                return;
            }
            sleep(WATCHES).await;
            subject = if self.roll() < ON_FILM {
                film
            } else {
                self.any_subject()
            };
        }
    }

    /// Side by side, and they tell each other what they read.
    async fn read(&self) -> Done {
        let asks = self.either();
        self.line(asks, Say::ReadAsk).await?;
        self.line(other(asks), Say::Accepts).await?;
        let book = Some(Subject::Book);
        self.together(Activity::Read, READING, Shared::Nothing, book)
            .await
    }

    /// Two talks: a story, a film or a book.
    async fn tell_stories(&self) -> Done {
        self.line(self.either(), Say::StoryAsk).await?;
        self.chats(self.any_subject()).await?;
        sleep(PAUSE / 3).await;
        self.chats(Subject::Story).await
    }

    /// Both do it for `length`; the figure's life ends it on that side. They may
    /// talk meanwhile.
    async fn together(
        &self,
        activity: Activity,
        length: Duration,
        shared: Shared,
        talk_about: Option<Subject>,
    ) -> Done {
        let pastimes = self.visits.life.body().pastimes;
        let (result, at, show) = match shared {
            Shared::Nothing => (pastimes.start(activity, length), None, None),
            Shared::Table(at) => (pastimes.serve_tea(at, length), Some(at), None),
            Shared::Sofa(at, show) => (pastimes.share_sofa(at, show, length), Some(at), Some(show)),
            Shared::Cards(at) => (pastimes.play_cards(Some(at), length), Some(at), None),
        };
        if let Err(err) = result {
            tracing::debug!(%err, ?activity, "not together");
            return None;
        }
        self.visits
            .guests
            .send(DaemonToStage::StartActivity { activity, at, show });
        let end = Instant::now() + length;
        let done = async {
            while pastimes.doing() == Some(activity) {
                if shared != Shared::Nothing && !self.guest_is_near(shared) {
                    break;
                }
                sleep(LOOK_EVERY).await;
            }
        };
        let lasts = async {
            let started = Instant::now();
            let _ = timeout(length + Duration::from_secs(5), done).await;
            if pastimes.doing() == Some(activity) {
                pastimes.stop();
            }
            self.visits.guests.send(DaemonToStage::StopActivity);
            started.elapsed()
        };
        let talks = async {
            if let Some(subject) = talk_about {
                sleep(PAUSE / 2).await;
                if matches!(shared, Shared::Sofa(..)) {
                    self.talks_about_film(subject, end).await;
                } else {
                    self.chats(subject).await;
                }
            }
        };
        let (lasted, ()) = tokio::join!(lasts, talks);
        // Not if the user carried it away at once.
        (lasted >= length / 3).then_some(())
    }

    /// Whether the visitor still sits at what they share, wherever the user
    /// pushed it.
    fn guest_is_near(&self, shared: Shared) -> bool {
        let Some(at) = self.visits.life.body().pastimes.shared_at() else {
            // On its way: nobody knows yet where the visitor is.
            return self.place.borrow().is_some();
        };
        let guest = *self.place.borrow();
        guest.is_some_and(|guest| shared.moved_to(at).is_near(guest))
    }

    /// Both climb onto one window. `None`: there is no room, or one of them
    /// did not get there.
    async fn sit_together(&self, stay: Duration) -> Done {
        let life = &self.visits.life;
        let host = life.percher();
        if host.is_sitting() {
            // It sits alone somewhere; there it may be too narrow.
            host.leave();
            sleep(GETS_DOWN).await;
        }
        let (_, host_x) = life.place()?;
        let is_left = self.place.borrow().is_none_or(|guest| host_x <= guest.at.x);
        let stay = stay + SEATED_WITHIN + GETS_DOWN;
        let roll = self.roll();
        if let Err(err) = host.sit_beside(self.percher, is_left, self.apart(), roll, stay) {
            tracing::debug!(%err, "the friends do not sit down");
            return None;
        }
        self.both_sit().await
    }

    /// Each on a window of its own, opposite of each other.
    async fn sit_across(&self, stay: Duration) -> Done {
        let host = self.visits.life.percher();
        if host.is_sitting() || self.percher.is_sitting() {
            self.gets_down().await;
        }
        let (at, guest) = self.visits.life.stand().zip(*self.place.borrow())?;
        let is_left = at.at.x <= guest.at.x;
        let height = at.height.max(guest.height);
        let stay = stay + SEATED_WITHIN + GETS_DOWN;
        if let Err(err) = host.sit_across(self.percher, is_left, height, stay) {
            tracing::debug!(%err, "no two windows to throw a ball");
            return None;
        }
        self.both_sit().await
    }

    /// Waits until both sit; if one cannot, both get down again.
    async fn both_sit(&self) -> Done {
        let host = self.visits.life.percher();
        let seated = async {
            while !(host.has_arrived() && self.percher.has_arrived()) {
                if !(host.is_sitting() && self.percher.is_sitting()) {
                    return None;
                }
                sleep(LOOK_EVERY).await;
            }
            Some(())
        };
        let seated = timeout(SEATED_WITHIN, seated).await.ok().flatten();
        if seated.is_none() {
            self.gets_down().await;
        }
        seated
    }

    async fn gets_down(&self) {
        self.visits.life.percher().leave();
        self.percher.leave();
        sleep(GETS_DOWN).await;
    }

    async fn fish(&self) -> Done {
        self.line(Side::Host, Say::FishAsk).await?;
        self.line(Side::Guest, Say::Accepts).await?;
        self.sit_together(FISHING).await?;
        let done = self
            .together(
                Activity::Fish,
                FISHING,
                Shared::Nothing,
                Some(self.any_subject()),
            )
            .await;
        self.gets_down().await;
        done
    }

    /// The figure shows its favourite spot.
    async fn sit_and_look(&self) -> Done {
        self.line(Side::Host, Say::SpotShow).await?;
        self.sit_together(SITTING).await?;
        self.line(Side::Guest, Say::SpotLike).await;
        self.talks(None, None).await;
        sleep(SITTING / 2).await;
        self.gets_down().await;
        Some(())
    }

    /// Who stays on its hands for longer?
    async fn stand_on_hands(&self) -> Done {
        self.line(self.either(), Say::HandstandAsk).await?;
        let host = self.visits.life.body().hub;
        let both = async { tokio::join!(held(&host), held(&self.visits.guests)) };
        let ((), held) = tokio::join!(
            async { self.both_play(Gesture::Handstand) },
            timeout(HANDSTANDS_WITHIN, both),
        );
        let (host_s, guest_s) = held.ok()?;
        let guest_won = games::held_longer(guest_s?, host_s?);
        self.ends(Deed::Handstand, guest_won).await
    }

    /// The visitor is suddenly gone, and looks over the edge of a window.
    async fn hide(&self) -> Done {
        let roll = self.roll();
        if let Err(err) = self.percher.peek(roll, PATIENCE) {
            tracing::debug!(%err, "nowhere to hide");
            return None;
        }
        let there = async {
            while self.percher.is_sitting() && !self.percher.is_peeking() {
                sleep(LOOK_EVERY).await;
            }
        };
        let _ = timeout(SEATED_WITHIN, there).await;
        if !self.percher.is_peeking() {
            self.percher.leave();
            return None;
        }
        self.plays(Side::Host, Gesture::LookLeft);
        let done = self.line(Side::Host, Say::WhereAreYou).await;
        self.plays(Side::Host, Gesture::LookRight);
        sleep(Duration::from_secs(4)).await;
        if done.is_some() {
            self.line(Side::Guest, Say::FoundMe).await;
            self.plays(Side::Host, Gesture::Clap);
        }
        self.percher.leave();
        sleep(GETS_DOWN).await;
        done
    }
}

const fn other(side: Side) -> Side {
    match side {
        Side::Host => Side::Guest,
        Side::Guest => Side::Host,
    }
}

/// How long the figure of this stage stands on its hands from now on (s).
/// `None`: the stage is gone.
async fn held(hub: &StageHub) -> Option<f32> {
    let mut events = hub.subscribe_events();
    loop {
        match next(&mut events).await? {
            StageToDaemon::OnHandstand {
                state: HandstandState::Up,
                ..
            } => {}
            StageToDaemon::OnHandstand { held_s, .. } => return Some(held_s),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_fit_on_the_sofa_whatever_their_size() {
        for (h, g) in [(320, 320), (320, 240), (150, 200)] {
            let stand = |x, height| Stand {
                at: ScreenPoint::new(x, 900),
                height,
            };
            let host = stand(-700, h);
            let apart = seats_apart((host, stand(0, g)));
            let guest = stand(-700 - apart, g);
            let middle = sofa_middle((host, guest)).expect("a sofa");
            assert_eq!(middle, ScreenPoint::new((-1400 - apart) / 2, 900));
            let show = Show {
                film: Film::Ocean,
                side: Some(HorizontalDirection::Left),
            };
            let sofa = Shared::Sofa(middle, show);
            assert!(sofa.is_near(guest), "{h} {g}");
            assert!(!sofa.is_near(stand(-700 - 3 * apart, g)));
            let mut above = guest;
            above.at.y -= 300;
            assert!(!sofa.is_near(above) && sofa_middle((host, above)).is_none());
        }
    }

    #[test]
    fn shared_table_needs_two_nearby_seats_on_one_floor() {
        let host = Stand {
            at: ScreenPoint::new(-700, 900),
            height: 320,
        };
        let guest = Stand {
            at: ScreenPoint::new(-560, 900),
            height: 240,
        };
        let center = Some(ScreenPoint::new(-630, 774));
        assert_eq!(tea_table((host, guest)), center);
        assert_eq!(tea_table((guest, host)), center);
        assert_eq!(tea_table((host, host)), None);
        assert_eq!(
            tea_table((
                host,
                Stand {
                    at: ScreenPoint::new(-560, 700),
                    ..guest
                }
            )),
            None
        );
    }
}
