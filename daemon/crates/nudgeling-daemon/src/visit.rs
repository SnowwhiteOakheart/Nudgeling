//! A friend visits: a second stage with another figure comes in, the two chat
//! and dance for a few minutes, then it goes home. It has no mind of its own;
//! what both say are pairs of fixed lines (`friend_says`, `friend_answers`).
//!
//! Its connection has a [`StageHub`] of its own, so nothing that is meant for
//! the figure reaches the visitor or the other way round.

use std::sync::Arc;
use std::time::Duration;

use nudgeling_brain::companion::bond::Gifts;
use nudgeling_brain::companion::lines::{self, Topic};
use nudgeling_desktop::DesktopAdapter;
use nudgeling_protocol::{
    DaemonToStage, Gesture, Greeting, Locomotion, LookTarget, MouseButton, ScreenPoint, ScreenRect,
    StageToDaemon,
};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::identity::Identity;
use crate::ipc::{StageEvent, StageHub};
use crate::life::{Life, Stand, bubble_ms};
use crate::settings::SharedSettings;
use crate::stage_process::StageCommand;

const MINUTE: Duration = Duration::from_secs(60);
/// Looks this often whether it is time for a visit, and whether the visitor
/// has to go.
const LOOK_EVERY: Duration = Duration::from_secs(20);
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// First visit after the start, then between visits: at least this long, and up
/// to as long again on top.
const FIRST_AFTER: Duration = Duration::from_secs(25 * 60);
const NEXT_AFTER: Duration = Duration::from_secs(150 * 60);
/// The figure file may be large.
const ARRIVES_WITHIN: Duration = Duration::from_secs(40);
const WALKS_WITHIN: Duration = Duration::from_secs(40);
/// Distance between the two at a size of 100 % (pixels), and how far one may
/// be from its place.
const APART: i32 = 170;
const CLOSE_ENOUGH: i32 = 40;
/// The same when they are going to touch.
const EXACTLY: i32 = 6;
const GREETINGS: [Greeting; 3] = [Greeting::Hug, Greeting::FistBump, Greeting::HighFive];
/// Things said per visit, and the pause between them.
const TALKS: usize = 3;
const PAUSE: Duration = Duration::from_secs(22);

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
    /// Notified when the user invites somebody.
    pub invitation: Arc<Notify>,
}

/// Why a visit did not come about.
#[derive(Debug, thiserror::Error)]
enum NoVisit {
    #[error("the visitor cannot be started: {0}")]
    Start(#[from] std::io::Error),
    #[error("nobody came")]
    NobodyCame,
}

impl Visits {
    /// Has visitors until `shutdown`. `stage`: how a visitor starts, asked
    /// each time, as the user may have chosen another figure.
    pub async fn run<F: Future<Output = StageCommand>>(
        self,
        stage: impl Fn() -> F,
        shutdown: CancellationToken,
    ) {
        let mut next = Instant::now() + FIRST_AFTER + part_of(FIRST_AFTER);
        loop {
            let invited = tokio::select! {
                () = shutdown.cancelled() => return,
                () = self.invitation.notified() => true,
                () = sleep(LOOK_EVERY) => false,
            };
            let wanted = self.settings.get().has_visitors && Instant::now() >= next;
            if !invited && !(wanted && self.life.may_receive()) {
                continue;
            }
            let command = stage().await;
            let visit = tokio::select! {
                () = shutdown.cancelled() => return,
                visit = self.visit(&command, invited) => visit,
            };
            if let Err(err) = visit {
                tracing::warn!("no visit: {err}");
            }
            self.life.receives(false);
            next = Instant::now() + NEXT_AFTER + part_of(NEXT_AFTER);
        }
    }

    async fn visit(&self, command: &StageCommand, invited: bool) -> Result<(), NoVisit> {
        let mut events = self.guests.subscribe_events();
        let mut child = command.spawn()?;
        let process = tokio::select! {
            process = timeout(ARRIVES_WITHIN, arrival(&mut events)) => {
                process.ok().flatten().ok_or(NoVisit::NobodyCame)?
            }
            _ = child.wait() => return Err(NoVisit::NobodyCame),
        };
        self.let_in(process);
        tracing::info!(process, invited, "a friend visits");
        self.life.receives(true);
        self.identity.is_visited();
        self.spend(events, process, invited).await;
        self.identity.visitor_left();
        self.guests.send(DaemonToStage::Leave);
        // It ends by itself once it is off the desktop.
        if timeout(WALKS_WITHIN, child.wait()).await.is_err()
            && let Err(err) = child.kill().await
        {
            tracing::warn!(%err, "cannot send the visitor away");
        }
        Ok(())
    }

    /// Its window is treated like that of the figure.
    fn let_in(&self, process: u32) {
        self.desktop.exclude_process(process);
        if let Err(err) = self.desktop.hide_overlay_from_taskbar(process) {
            tracing::debug!(%err, "the visitor stays on the taskbar");
        }
        if self.desktop.set_overlay_takes_clicks(process, true).is_ok() {
            self.guests.send(DaemonToStage::ClickSwitchReady);
        }
        // It wears nothing and knows nothing of the friendship.
        let settings = self.settings.get().for_stage(Gifts::default(), None);
        self.guests.send(settings);
        self.guests.send(DaemonToStage::LookAt {
            target: LookTarget::Cursor,
        });
    }

    /// From the door until it is time to go.
    async fn spend(&self, events: Receiver<StageEvent>, process: u32, invited: bool) {
        let place = watch::Sender::new(None);
        tokio::select! {
            () = self.attend(events, process, &place) => {}
            () = self.must_go(invited) => {}
            () = self.chat(place.subscribe()) => {}
        }
    }

    /// Follows what the visitor's stage tells, until the user sends it away or
    /// it is gone.
    async fn attend(
        &self,
        mut events: Receiver<StageEvent>,
        process: u32,
        place: &watch::Sender<Option<Stand>>,
    ) {
        let mut poked = 0_u8;
        while let Some(message) = next(&mut events).await {
            match message {
                StageToDaemon::AvatarState { anchor, bounds, .. } => {
                    let height = bounds.height;
                    place.send_replace(Some(Stand { at: anchor, height }));
                }
                StageToDaemon::FigureShown { file, name, .. } => {
                    self.identity.visitor_shown(&file, name.as_deref());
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

    async fn chat(&self, mut place: watch::Receiver<Option<Stand>>) {
        self.come_near(&mut place, self.apart(), CLOSE_ENOUGH).await;
        self.life.welcomes();
        self.guest_plays(Gesture::Wave);
        sleep(Duration::from_secs(3)).await;
        self.greet(&mut place).await;
        let language = self.settings.get().figure_language;
        let says = lines::of(language).all_about(Topic::FriendSays);
        let answers = lines::of(language).all_about(Topic::FriendAnswers);
        let pairs = says.len().min(answers.len());
        let first = roll(pairs);
        for turn in 0..TALKS.min(pairs) {
            // Different ones, but not always in the same order.
            let index = (first + turn) % pairs;
            self.come_near(&mut place, self.apart(), CLOSE_ENOUGH).await;
            if self.life.may_chat() {
                self.guest_says(&says[index]).await;
                self.life.answers(&answers[index]);
                self.identity.visitor_talked(&says[index], &answers[index]);
            }
            sleep(PAUSE / 2).await;
            if turn == 1 && self.life.may_chat() {
                self.life.plays(Gesture::Dance);
                self.guest_plays(Gesture::Dance);
            } else {
                self.guest_plays([Gesture::Stretch, Gesture::Nod, Gesture::Clap][turn % 3]);
            }
            sleep(PAUSE).await;
        }
        self.life.sees_off();
        self.guest_plays(Gesture::Wave);
        sleep(Duration::from_secs(4)).await;
    }

    fn guest_plays(&self, gesture: Gesture) {
        self.guests.send(DaemonToStage::PlayGesture { gesture });
    }

    async fn guest_says(&self, text: &str) {
        let duration_ms = bubble_ms(text);
        self.guests.send(DaemonToStage::ShowBubble {
            text: text.to_owned(),
            duration_ms,
        });
        sleep(Duration::from_millis(u64::from(duration_ms.min(5000)))).await;
    }

    /// A hug, a fist bump or a high five. If one of them sits on a window or
    /// has something else to do, waving was enough.
    async fn greet(&self, place: &mut watch::Receiver<Option<Stand>>) {
        let how = GREETINGS[roll(GREETINGS.len())];
        let stands = |guest: Option<Stand>| self.life.stand().zip(guest);
        let Some(pair) = stands(*place.borrow()).filter(on_one_floor) else {
            return;
        };
        self.come_near(place, reach(how, pair), EXACTLY).await;
        // It turns to the front and stands still.
        sleep(Duration::from_millis(600)).await;
        let Some(meet) = stands(*place.borrow()).and_then(|pair| meeting(how, pair)) else {
            return;
        };
        tracing::info!(?how, "the friends greet each other");
        self.life.greets(how, meet);
        self.guests.send(DaemonToStage::GreetFriend { how, meet });
        sleep(Duration::from_secs(5)).await;
    }

    /// Usual distance between the two.
    fn apart(&self) -> i32 {
        APART * i32::from(self.settings.get().figure_size) / 100
    }

    /// Walks beside the figure, `apart` from it, and waits until it is there,
    /// give or take `off`.
    async fn come_near(&self, place: &mut watch::Receiver<Option<Stand>>, apart: i32, off: i32) {
        let Some((desktop, host)) = self.life.place() else {
            return;
        };
        let guest = place.borrow().map(|guest| guest.at.x);
        let goal = beside(desktop, host, guest, apart);
        let is_there = |s: &Option<Stand>| s.is_some_and(|s| (s.at.x - goal).abs() <= off);
        if is_there(&place.borrow()) {
            return;
        }
        self.guests.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(goal, desktop.bottom()),
            locomotion: Locomotion::Walk,
            speed_px_per_s: 0.0,
        });
        // If something is in the way it talks from where it is.
        let _ = timeout(WALKS_WITHIN, place.wait_for(is_there)).await;
    }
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

/// Process of the visitor that said hello.
async fn arrival(events: &mut Receiver<StageEvent>) -> Option<u32> {
    while let Some(message) = next(events).await {
        if let StageToDaemon::Hello { process_id, .. } = message {
            return Some(process_id);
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

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: ScreenRect = ScreenRect::new(0, 0, 1920, 1080);

    #[test]
    fn stands_beside_the_other_one() {
        assert_eq!(beside(DESKTOP, 1000, None, 170), 1170);
        assert_eq!(beside(DESKTOP, 1000, Some(300), 170), 830, "same side");
        assert_eq!(beside(DESKTOP, 1800, None, 170), 1630, "no room there");
        assert_eq!(beside(DESKTOP, 100, Some(0), 170), 270);
    }

    #[test]
    fn meets_between_the_two() {
        let stand = |x, y, height| Stand {
            at: ScreenPoint::new(x, y),
            height,
        };
        for how in GREETINGS {
            let host = stand(1000, 1040, 320);
            let apart = reach(how, (host, stand(0, 1040, 300)));
            let guest = stand(1000 + apart, 1040, 300);
            let meet = meeting(how, (host, guest)).expect("they reach each other");
            assert_eq!(meet.x, 1000 + apart / 2);
            assert!(meet.y > 1040 - 300 && meet.y < 1040 - 200, "{meet:?}");
            assert_eq!(meeting(how, (host, stand(1300, 1040, 300))), None);
            let sits = stand(1000 + apart, 700, 300);
            assert_eq!(meeting(how, (host, sits)), None, "on a window");
        }
    }

    #[test]
    fn rolls_within_bounds() {
        assert_eq!(roll(0), 0);
        assert!(roll(3) < 3);
        assert!(part_of(MINUTE * 10) < MINUTE * 10);
    }
}
