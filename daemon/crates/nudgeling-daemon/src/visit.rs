//! A friend visits: a second stage with another figure rings at the [`door`] and
//! comes in, the
//! two talk, play and dance for a few minutes ([`stay`]), then it goes home. It
//! has no mind of its own: what both say are fixed lines
//! ([`nudgeling_brain::companion::friends`]) or a short talk that a language
//! model makes up for both ([`small_talk`]). What they did stays in the
//! companion's state.
//!
//! Its connection has a [`StageHub`] of its own, so nothing that is meant for
//! the figure reaches the visitor or the other way round.

pub mod door;
mod games;
mod small_talk;
mod stay;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use jiff::civil::Date;
use nudgeling_brain::companion::Now;
use nudgeling_brain::companion::bond::Gifts;
use nudgeling_brain::companion::friends::door::AtDoor;
use nudgeling_brain::companion::friends::words::{Fits, Say};
use nudgeling_brain::companion::friends::{Friend, Visit};
use nudgeling_desktop::DesktopAdapter;
use nudgeling_protocol::{
    Accessory, DaemonToStage, Gesture, Greeting, Locomotion, LookTarget, MouseButton, ScreenPoint,
    ScreenRect, StageToDaemon, UiLanguage,
};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::confirm::{Confirmer, Decision};
use crate::figure_voices::FigureVoices;
use crate::identity::Identity;
use crate::ipc::{StageEvent, StageHub};
use crate::life::{Life, Stand, lock};
use crate::perch::Percher;
use crate::settings::SharedSettings;
use crate::stage_process::StageCommand;
use crate::weather::Weather;
use crate::web_search::Search;
use door::{Asked, Bell, Door};
use stay::{Heard, Stay};

const MINUTE: Duration = Duration::from_secs(60);
/// Looks this often whether it is time for a visit, and whether the visitor
/// has to go.
const LOOK_EVERY: Duration = Duration::from_secs(20);
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// So often the visitor's look follows the figure.
const LOOKS_EVERY: Duration = Duration::from_millis(400);
/// First visit after the start, then between visits: at least this long, and up
/// to as long again on top.
const FIRST_AFTER: Duration = Duration::from_secs(25 * 60);
const NEXT_AFTER: Duration = Duration::from_secs(150 * 60);
/// On a day to celebrate somebody comes sooner.
const OCCASION_AFTER: Duration = Duration::from_secs(10 * 60);
/// The figure file may be large.
const ARRIVES_WITHIN: Duration = Duration::from_secs(40);
/// Its stage tells who it is once the figure is loaded.
const SHOWN_WITHIN: Duration = Duration::from_secs(30);
/// Then it goes home, whatever came in between.
const LONGEST_VISIT: Duration = Duration::from_secs(20 * 60);
/// The door is there, then it rings, then the figure hears it. After what it
/// says about it comes the question, at the latest after this time.
const RINGS_AFTER: Duration = Duration::from_millis(900);
const HEARS_AFTER: Duration = Duration::from_millis(1400);
const TALKS_WITHIN: Duration = Duration::from_secs(20);
/// The user may be on the way to the computer, or say it.
const WAITS_AT_DOOR: Duration = Duration::from_secs(45);
const WALKS_WITHIN: Duration = Duration::from_secs(40);
/// So long the user can still ask in whom the figure turned away.
const CHANGES_MIND: Duration = Duration::from_secs(9);
/// The figure is at the door after this time, however far that is.
const GOES_TO_DOOR: Duration = Duration::from_secs(7);
/// Where it stands there, left of the door, and how far it steps back for the
/// visitor (percent of its height).
const AT_DOOR: i32 = 85;
const STEPS_BACK: i32 = 110;
/// Its hand is out before the door moves.
const REACHES_OUT: Duration = Duration::from_millis(700);
/// Distance between the two at a size of 100 % (pixels), and how far one may
/// be from its place.
const APART: i32 = 170;
const CLOSE_ENOUGH: i32 = 40;
/// The same when they are going to touch.
const EXACTLY: i32 = 6;
const GREETINGS: [Greeting; 3] = [Greeting::Hug, Greeting::FistBump, Greeting::HighFive];

/// What a visit needs.
#[derive(Debug, Clone)]
pub struct Visits {
    /// Of the one who lives here.
    pub life: Life,
    /// Connection of the visitor.
    pub guests: StageHub,
    /// Tells about its window.
    pub desktop: Arc<dyn DesktopAdapter>,
    /// The user's switches.
    pub settings: SharedSettings,
    /// Remembers who visits it.
    pub identity: Identity,
    /// How the visitor speaks.
    pub voices: FigureVoices,
    /// Asks the user whether the visitor may come in, and who danced better.
    pub confirmer: Confirmer,
    /// The user may also answer with words.
    pub door: Door,
    /// At the door.
    pub bell: Bell,
    /// They talk about it.
    pub weather: Weather,
    /// Films and books they talk about.
    pub search: Search,
    /// Notified when the user invites somebody.
    pub invitation: Arc<Notify>,
}

/// The stage of a visitor that said hello.
#[derive(Debug)]
struct Arrived {
    process: u32,
    overlay: ScreenRect,
    screens: Vec<ScreenRect>,
}

/// A figure and its name.
#[derive(Debug, Clone, Default)]
struct Who {
    file: String,
    name: Option<String>,
    /// See [`StageToDaemon::FigureShown`].
    height_cm: u16,
}

/// What the visitor's stage told.
#[derive(Debug, Default)]
struct Seen {
    place: watch::Sender<Option<Stand>>,
    who: watch::Sender<Option<Who>>,
    /// The size it was told last, percent.
    size: AtomicU8,
}

/// Why a visit did not come about.
#[derive(Debug, thiserror::Error)]
enum NoVisit {
    #[error("the visitor cannot be started: {0}")]
    Start(#[from] std::io::Error),
    #[error("nobody came")]
    NobodyCame,
    #[error("the user did not open the door")]
    NobodyOpened,
    #[error("the figure did not open the door")]
    KeptShut,
    #[error("the user wants no visitors today")]
    NotToday,
    #[error("it does not suit any more")]
    BadMoment,
}

impl Visits {
    /// The user invited somebody and would wait for nothing.
    fn nobody_came(&self) {
        let line = self.settings.get().ui_language.pick(
            "Schade, gerade kann niemand zu Besuch kommen.",
            "What a pity, nobody can come to visit right now.",
            "真可惜，现在没有人能来做客。",
        );
        let reaction = nudgeling_brain::companion::Reaction {
            line: Some(line.to_owned()),
            ..nudgeling_brain::companion::Reaction::default()
        };
        self.life.react_with(reaction, false);
    }

    /// Has visitors until `shutdown`. `stage`: how a visitor starts, asked
    /// each time, as the user may have chosen another figure.
    pub async fn run<F: Future<Output = StageCommand>>(
        self,
        stage: impl Fn() -> F,
        shutdown: CancellationToken,
    ) {
        let started = Instant::now();
        let mut next = started + FIRST_AFTER + part_of(FIRST_AFTER);
        // The user wants nobody on this day.
        let mut declined: Option<Date> = None;
        // Somebody came or wanted to come because of it.
        let mut celebrated: Option<Date> = None;
        loop {
            let invited = tokio::select! {
                () = shutdown.cancelled() => return,
                () = self.invitation.notified() => true,
                () = sleep(LOOK_EVERY) => false,
            };
            let now = Now::at(&ZonedDateTime::now());
            let is_party = celebrated != Some(now.day)
                && started.elapsed() >= OCCASION_AFTER
                && self.is_occasion(now);
            let wanted = self.settings.get().has_visitors
                && declined != Some(now.day)
                && (is_party || Instant::now() >= next);
            if !invited && !(wanted && self.life.may_receive()) {
                continue;
            }
            celebrated = Some(now.day);
            let command = stage().await;
            let visit = tokio::select! {
                () = shutdown.cancelled() => return,
                visit = self.visit(&command, invited) => visit,
            };
            match visit {
                Ok(()) => {}
                Err(NoVisit::NotToday) => {
                    tracing::info!("no visitors today");
                    declined = Some(now.day);
                }
                Err(NoVisit::KeptShut) => tracing::info!("the figure let nobody in"),
                Err(err) => {
                    tracing::warn!("no visit: {err}");
                    if invited && matches!(err, NoVisit::Start(_) | NoVisit::NobodyCame) {
                        self.nobody_came();
                    }
                }
            }
            self.life.receives(false);
            next = Instant::now() + NEXT_AFTER + part_of(NEXT_AFTER);
        }
    }

    /// A day to celebrate on which nobody was there yet.
    fn is_occasion(&self, now: Now) -> bool {
        let companion = lock(self.life.companion());
        companion.visiting_occasion(now).is_some() && !companion.had_visit_on(now.day)
    }

    async fn visit(&self, command: &StageCommand, invited: bool) -> Result<(), NoVisit> {
        let mut events = self.guests.subscribe_events();
        let mut child = command.spawn()?;
        let arrived = tokio::select! {
            arrived = timeout(ARRIVES_WITHIN, arrival(&mut events)) => {
                arrived.ok().flatten().ok_or(NoVisit::NobodyCame)?
            }
            _ = child.wait() => return Err(NoVisit::NobodyCame),
        };
        let occasion =
            lock(self.life.companion()).visiting_occasion(Now::at(&ZonedDateTime::now()));
        self.let_in(arrived.process, occasion);
        tracing::info!(
            process = arrived.process,
            invited,
            "a friend is at the door"
        );
        let end = self.spend(events, arrived, invited, occasion).await;
        // Whatever it was doing.
        self.guests.send(DaemonToStage::Music { beat: None });
        self.guests.send(DaemonToStage::StopActivity);
        self.guests.send(DaemonToStage::Leave);
        // It ends by itself once it is off the desktop.
        if timeout(WALKS_WITHIN, child.wait()).await.is_err()
            && let Err(err) = child.kill().await
        {
            tracing::warn!(%err, "cannot send the visitor away");
        }
        end
    }

    /// Its window is treated like that of the figure.
    fn let_in(&self, process: u32, occasion: Option<Fits>) {
        self.desktop.exclude_process(process);
        if let Err(err) = self.desktop.hide_overlay_from_taskbar(process) {
            tracing::debug!(%err, "the visitor stays on the taskbar");
        }
        if self.desktop.set_overlay_takes_clicks(process, true).is_ok() {
            self.guests.send(DaemonToStage::ClickSwitchReady);
        }
        self.dress(self.settings.get().figure_size, occasion);
    }

    /// The visitor looks at the figure, not at the user.
    async fn looks_at_host(&self) {
        let mut before = None;
        loop {
            let head = self.life.head();
            if let Some(point) = head.filter(|_| head != before) {
                let target = LookTarget::Friend { point };
                self.guests.send(DaemonToStage::LookAt { target });
                before = head;
            }
            sleep(LOOKS_EVERY).await;
        }
    }

    /// It knows nothing of the friendship and wears nothing, but a hat if there
    /// is something to celebrate.
    fn dress(&self, size: u8, occasion: Option<Fits>) {
        let mut settings = self.settings.get().for_stage(Gifts::default(), None);
        if let DaemonToStage::StageSettings {
            accessory,
            figure_size,
            ..
        } = &mut settings
        {
            *figure_size = size;
            if matches!(occasion, Some(Fits::Birthday | Fits::NewYear)) {
                *accessory = Accessory::PartyHat;
            }
        }
        self.guests.send(settings);
    }

    /// Gives the visitor the size that suits the figure that lives here.
    fn fit(&self, seen: &Seen, occasion: Option<Fits>) {
        let guest = seen.who.borrow().as_ref().map_or(0, |who| who.height_cm);
        let size = beside_host(
            self.settings.get().figure_size,
            self.identity.height_cm(),
            guest,
        );
        if seen.size.swap(size, Ordering::Relaxed) != size {
            self.dress(size, occasion);
        }
    }

    /// The user may choose another size or figure during the visit.
    async fn keeps_fitting(&self, seen: &Seen, occasion: Option<Fits>) {
        loop {
            sleep(WATCH_EVERY).await;
            self.fit(seen, occasion);
        }
    }

    /// From the door until it is time to go.
    async fn spend(
        &self,
        events: Receiver<StageEvent>,
        arrived: Arrived,
        invited: bool,
        occasion: Option<Fits>,
    ) -> Result<(), NoVisit> {
        let seen = Seen::default();
        let percher = Percher::new(Arc::clone(&self.desktop), self.guests.clone());
        percher.stage_connected(arrived.overlay, arrived.screens);
        // Kept outside: the visit may end at any moment.
        let record: Mutex<Option<Visit>> = Mutex::default();
        let sat = self.life.percher().is_sitting();
        let end = tokio::select! {
            () = self.attend(events, arrived.process, &seen, &percher, occasion) => Ok(()),
            () = self.keeps_fitting(&seen, occasion) => Ok(()),
            () = self.looks_at_host() => Ok(()),
            () = self.must_go(invited) => Err(NoVisit::BadMoment),
            end = self.come_in(&seen, &percher, invited, occasion, &record) => end,
        };
        percher.leave();
        let record = record.into_inner().unwrap_or_else(PoisonError::into_inner);
        let Some(record) = record else {
            return end;
        };
        tracing::info!(did = ?record.did, "the friend goes home");
        self.life.body().pastimes.stop();
        if !sat {
            self.life.percher().leave();
        }
        lock(self.life.companion()).was_visited(Now::at(&ZonedDateTime::now()), &record);
        self.identity.visitor_left();
        // It was there, even if not for long.
        Ok(())
    }

    /// Rings and stays for a while, if it is let in. Who was invited always is.
    async fn come_in(
        &self,
        seen: &Seen,
        percher: &Percher,
        invited: bool,
        occasion: Option<Fits>,
        record: &Mutex<Option<Visit>>,
    ) -> Result<(), NoVisit> {
        let mut who = seen.who.subscribe();
        let who = timeout(SHOWN_WITHIN, who.wait_for(Option::is_some)).await;
        // An older stage does not tell.
        let who = who.ok().and_then(|who| who.ok()?.clone());
        let who = who.unwrap_or_default();
        let name = self.identity.called(&who.file, who.name.as_deref());
        self.rings(seen).await;
        let opens = !invited && self.is_let_in(occasion.is_some()).await?;
        self.life.receives(true);
        if opens {
            self.opens(seen).await?;
        }
        self.identity.is_visited();
        self.identity.visitor_shown(&who.file, name.as_deref());
        *record.lock().unwrap_or_else(PoisonError::into_inner) = Some(Visit {
            file: who.file.clone(),
            name: name.clone(),
            ..Visit::default()
        });
        let friend = if who.file.is_empty() {
            Friend::default()
        } else {
            lock(self.life.companion()).friend(&who.file)
        };
        let heard: Heard = watch::Sender::new(None);
        let stay = Stay {
            visits: self,
            place: seen.place.subscribe(),
            percher,
            heard: heard.subscribe(),
            file: who.file,
            name,
            friend,
            occasion,
            record,
            subjects: Mutex::default(),
        };
        tokio::select! {
            () = stay::listen(self.life.body().hub, &heard, &self.guests) => {}
            _ = timeout(LONGEST_VISIT, stay.go()) => {}
        }
        Ok(())
    }

    /// The door appears, the bell rings, and only then the figure takes notice.
    async fn rings(&self, seen: &Seen) {
        self.guests.send(DaemonToStage::StandAtDoor);
        sleep(RINGS_AFTER).await;
        self.bell.rings(&self.life, self.settings.get().volume);
        sleep(HEARS_AFTER).await;
        let door = *seen.place.borrow();
        if let Some(point) = door.map(Stand::head) {
            let target = LookTarget::Friend { point };
            self.life.glance(target, 3 * HEARS_AFTER);
        }
        self.life.hears_bell();
        sleep(HEARS_AFTER).await;
        let has_spoken = async {
            while self.life.is_talking() {
                sleep(LOOKS_EVERY).await;
            }
        };
        let _ = timeout(TALKS_WITHIN, has_spoken).await;
    }

    /// The figure asks the user, or decides by itself. `true`: it goes to open
    /// the door.
    async fn is_let_in(&self, celebrates: bool) -> Result<bool, NoVisit> {
        let does = self.life.decides_at_door(celebrates);
        tracing::info!(?does, "somebody rang");
        match does {
            AtDoor::Asks => self.asks().await.map(|()| false),
            AtDoor::Opens => Ok(true),
            AtDoor::KeepsShut { cross } => {
                let mut waiting = self.door.waits(Asked::In);
                self.life.keeps_door_shut(cross);
                // The user has the last word.
                match timeout(CHANGES_MIND, waiting.answered()).await {
                    Ok(Some(true)) => Ok(false),
                    _ => Err(NoVisit::KeptShut),
                }
            }
        }
    }

    /// The figure walks to the door and lets in whoever is there, unless the
    /// user says no on the way.
    async fn opens(&self, seen: &Seen) -> Result<(), NoVisit> {
        let line = lock(self.life.companion()).visit_words(Say::OpensDoor);
        self.life.answers(&line);
        let door = *seen.place.borrow();
        let height = self.life.stand().map(|host| host.height);
        let is_near = |(ground, _): &(ScreenRect, i32), door: Stand| {
            (ground.x..=ground.right()).contains(&door.at.x) && !self.life.percher().is_sitting()
        };
        let ways = door.zip(height).filter(|(door, _)| {
            let place = self.life.place();
            place.is_some_and(|place| is_near(&place, *door))
        });
        // From a window or another monitor it only calls.
        let Some((door, height)) = ways else {
            sleep(HEARS_AFTER).await;
            return Ok(());
        };
        let before = door.at.x - height * AT_DOOR / 100;
        let mut waiting = self.door.waits(Asked::In);
        tokio::select! {
            biased;
            Some(false) = waiting.answered() => return Err(NoVisit::NotToday),
            () = self.host_walks(before) => {}
        }
        drop(waiting);
        self.life.plays(Gesture::PointRight);
        sleep(REACHES_OUT).await;
        self.guests.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(before, door.at.y),
            locomotion: Locomotion::Walk,
            speed_px_per_s: 0.0,
        });
        sleep(REACHES_OUT).await;
        // Out of the way of the door and the visitor.
        self.host_walks(before - height * STEPS_BACK / 100).await;
        Ok(())
    }

    /// Returns when the figure is there, or something is in its way.
    async fn host_walks(&self, x: i32) {
        self.life.walks_along(x, GOES_TO_DOOR);
        let is_there = async {
            while self
                .life
                .place()
                .is_some_and(|(_, at)| (at - x).abs() > CLOSE_ENOUGH)
            {
                sleep(LOOKS_EVERY).await;
            }
        };
        let _ = timeout(GOES_TO_DOOR + HEARS_AFTER, is_there).await;
    }

    /// Asks the user whether to open; a click or words count. Nobody knows yet
    /// who it is.
    async fn asks(&self) -> Result<(), NoVisit> {
        let question = at_door(self.settings.get().ui_language);
        let confirmer = self.confirmer.clone().with_patience(WAITS_AT_DOOR);
        let mut waiting = self.door.waits(Asked::In);
        let decision = tokio::select! {
            decision = confirmer.ask(question) => decision,
            Some(comes_in) = waiting.answered() => {
                // The figure answers these words itself.
                return if comes_in { Ok(()) } else { Err(NoVisit::NotToday) };
            }
        };
        match decision {
            Decision::Accepted | Decision::AcceptedForSession => Ok(()),
            Decision::Declined => {
                let line = lock(self.life.companion()).visit_words(Say::NotToday);
                self.life.answers(&line);
                Err(NoVisit::NotToday)
            }
            Decision::TimedOut | Decision::NoStage => Err(NoVisit::NobodyOpened),
        }
    }

    /// Follows what the visitor's stage tells, until the user sends it away or
    /// it is gone.
    async fn attend(
        &self,
        mut events: Receiver<StageEvent>,
        process: u32,
        seen: &Seen,
        percher: &Percher,
        occasion: Option<Fits>,
    ) {
        let mut poked = 0_u8;
        while let Some(message) = next(&mut events).await {
            match message {
                StageToDaemon::AvatarState {
                    anchor,
                    bounds,
                    seated_on,
                    ..
                } => {
                    let height = bounds.height;
                    seen.place.send_replace(Some(Stand { at: anchor, height }));
                    percher.stage_seated(seated_on);
                }
                StageToDaemon::FigureShown {
                    file,
                    name,
                    height_cm,
                    ..
                } => {
                    self.identity.visitor_shown(&file, name.as_deref());
                    seen.who.send_replace(Some(Who {
                        file,
                        name,
                        height_cm,
                    }));
                    // Before it is asked in: nobody sees it grow.
                    self.fit(seen, occasion);
                }
                StageToDaemon::TakesClicks { on } => {
                    if let Err(err) = self.desktop.set_overlay_takes_clicks(process, on) {
                        tracing::warn!(%err, on, "clicks of the visitor not switched");
                    }
                }
                StageToDaemon::AvatarClicked {
                    button: MouseButton::Right,
                    ..
                } => return,
                StageToDaemon::SeatDragged { by } => self.life.body().pastimes.slide_seat(by),
                StageToDaemon::AvatarTouched { .. } => {
                    let gestures = [Gesture::Wave, Gesture::Heart, Gesture::Cheer, Gesture::Bow];
                    let gesture = gestures[usize::from(poked) % gestures.len()];
                    poked = poked.wrapping_add(1);
                    self.guests.send(DaemonToStage::PlayGesture { gesture });
                }
                _ => {}
            }
        }
    }

    /// Returns when it does not suit any more. Who was invited stays although
    /// the switch is off.
    async fn must_go(&self, invited: bool) {
        loop {
            sleep(WATCH_EVERY).await;
            let unwanted = !invited && !self.settings.get().has_visitors;
            if unwanted || self.guests.connected_stages() == 0 || self.life.must_be_alone(invited) {
                return;
            }
        }
    }
}

/// The question at the door. Who rang is a surprise.
fn at_door(language: UiLanguage) -> &'static str {
    language.pick(
        "Es hat geklingelt! Soll ich aufmachen? Du kannst auch „Komm rein“ sagen. (Nein heißt: \
         heute nicht.)",
        "Somebody rang the doorbell! Shall I open? You can also say “come in”. (No means: not \
         today.)",
        "门铃响了！要我开门吗？你也可以说“请进”。（选“否”表示：今天不行。）",
    )
}

/// Size of the visitor in percent, beside a `host` at `size`. Their files
/// differ: some figures are a metre tall, others almost two. Half of that is
/// made up for, so that a small one stays smaller, but not tiny.
fn beside_host(size: u8, host_cm: u16, guest_cm: u16) -> u8 {
    if host_cm == 0 || guest_cm == 0 {
        return size;
    }
    let share = (f32::from(host_cm) / f32::from(guest_cm)).sqrt();
    let percent = (f32::from(size) * share).round();
    // What the stage can show.
    percent.clamp(30.0, 255.0) as u8
}

/// Neither sits on a window, and no step is between them.
fn on_one_floor((host, guest): &(Stand, Stand)) -> bool {
    (host.at.y - guest.at.y).abs() <= EXACTLY
}

/// Distance for a greeting, in pixels: arms are as long as the body is tall.
fn reach(how: Greeting, (host, guest): (Stand, Stand)) -> i32 {
    let percent = match how {
        Greeting::Hug => 22,
        Greeting::FistBump => 43,
        Greeting::HighFive => 40,
    };
    (host.height + guest.height) / 2 * percent / 100
}

/// Where they touch: between them, at a height the smaller one reaches.
/// `None` = too far apart.
fn meeting(how: Greeting, pair: (Stand, Stand)) -> Option<ScreenPoint> {
    let (host, guest) = pair;
    let apart = (host.at.x - guest.at.x).abs();
    if !on_one_floor(&pair) || (apart - reach(how, pair)).abs() > 3 * EXACTLY {
        return None;
    }
    let percent = match how {
        Greeting::Hug => 74,
        Greeting::FistBump => 72,
        Greeting::HighFive => 95,
    };
    let up = host.height.min(guest.height) * percent / 100;
    let x = i32::midpoint(host.at.x, guest.at.x);
    Some(ScreenPoint::new(x, host.at.y - up))
}

/// Place beside `host`: on the side where the visitor is, it comes from the
/// right, unless the desktop ends there.
fn beside(desktop: ScreenRect, host: i32, guest: Option<i32>, apart: i32) -> i32 {
    let (left, right) = (host - apart, host + apart);
    let margin = apart / 2;
    let is_left = guest.is_some_and(|x| x < host);
    if (is_left && left >= desktop.x + margin) || right > desktop.right() - margin {
        left
    } else {
        right
    }
}

async fn next(events: &mut Receiver<StageEvent>) -> Option<StageToDaemon> {
    loop {
        match events.recv().await {
            Ok(event) => return Some(event.message),
            Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return None,
        }
    }
}

/// The visitor that said hello.
async fn arrival(events: &mut Receiver<StageEvent>) -> Option<Arrived> {
    while let Some(message) = next(events).await {
        if let StageToDaemon::Hello {
            process_id,
            overlay_rect,
            screens,
            ..
        } = message
        {
            return Some(Arrived {
                process: process_id,
                overlay: overlay_rect,
                screens,
            });
        }
    }
    None
}

/// A number below `of`, 0 if there is none.
fn roll(of: usize) -> usize {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    // The lowest digits do not change on every system.
    ((nanos / 100) as usize).checked_rem(of).unwrap_or(0)
}

/// Between nothing and `time`, in whole minutes.
fn part_of(time: Duration) -> Duration {
    let minutes = usize::try_from(time.as_secs() / 60).unwrap_or(0);
    MINUTE * u32::try_from(roll(minutes)).unwrap_or(0)
}
