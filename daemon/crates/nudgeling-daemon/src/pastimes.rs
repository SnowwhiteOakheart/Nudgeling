//! Runs what it does for minutes: reading, tea, fishing, sleeping, watching, television, cards. The brain
//! says what it feels like ([`nudgeling_brain::companion::pastimes`]), the
//! stage shows it, and this keeps the time in between.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nudgeling_brain::companion::pastimes::Pastime;
use nudgeling_brain::companion::progress::First;
use nudgeling_brain::companion::{Now, Reaction};
use nudgeling_protocol::{
    Activity, Catch, CloseThing, DaemonToStage, Film, PromptLanguage, ScreenPoint, Show,
};
use tokio::time::Instant;

use crate::body::Ability;
use crate::doing::{Doing, Occupation};
use crate::ipc::StageHub;
use crate::life::{self, SharedCompanion};
use crate::perch::{PerchError, Percher};
use crate::photos;

/// It gives up on a window it does not reach within this time.
const WAY_TO_THE_SEAT: Duration = Duration::from_secs(40);
/// It stays seated a little after fishing.
const PACK_UP: Duration = Duration::from_secs(20);

/// So long before the end of fishing something bites. It winds that in and then
/// shows it.
const HAUL: Duration = Duration::from_secs(8);
/// It still shows it while it speaks about it.
const SHOWS_CATCH: Duration = Duration::from_secs(5);

/// So long after a push the stages tell where they sit now.
const SLID: Duration = Duration::from_secs(1);

/// Shortly before the end it is still busy with it.
const LAST_MOMENTS: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy)]
struct Current {
    activity: Activity,
    /// What it watches, or the centre of what it shares with a friend.
    at: Option<ScreenPoint>,
    /// The film, for television.
    show: Option<Show>,
    asked: Instant,
    /// Not yet while it is on its way to a window.
    begun: Option<Instant>,
    length: Duration,
    is_photographed: bool,
    /// What is at the hook.
    hooked: Option<Catch>,
    /// Its time is over and it was told; it only shows its catch.
    is_done: bool,
    /// The user pushed the seat it shares with a friend.
    slid: Option<Instant>,
    /// It does it standing face to face with the user, without any seat.
    is_close: bool,
}

/// It can do that while only its head and chest can be seen.
pub(crate) const fn works_close(activity: Activity) -> bool {
    matches!(activity, Activity::Read | Activity::Tea | Activity::Cards)
}

/// What it did before.
#[derive(Debug, Clone, Copy, Default)]
struct Past {
    done: Option<(Occupation, Instant)>,
    asked: Option<(&'static Ability, Instant)>,
}

impl Current {
    fn occupation(&self) -> Occupation {
        Occupation {
            activity: self.activity,
            film: self.show.map(|show| show.film),
            has_begun: self.begun.is_some(),
        }
    }

    const fn message(&self) -> DaemonToStage {
        if self.is_close {
            return DaemonToStage::HoldClose {
                thing: match self.activity {
                    Activity::Read => Some(CloseThing::Book),
                    Activity::Tea => Some(CloseThing::Tea),
                    // It holds its cards as soon as it has some.
                    _ => None,
                },
            };
        }
        DaemonToStage::StartActivity {
            activity: self.activity,
            at: self.at,
            show: self.show,
        }
    }

    /// A friend sits at the same table or on the same sofa.
    const fn is_shared(&self) -> bool {
        self.begun.is_some()
            && self.at.is_some()
            && matches!(
                self.activity,
                Activity::Television | Activity::Cards | Activity::Tea
            )
    }

    /// Somebody else says when it is over.
    const fn is_open_ended(&self) -> bool {
        matches!(
            self.activity,
            Activity::Sleep | Activity::Watch | Activity::Cards
        )
    }
}

/// What it is doing right now. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Pastimes {
    hub: StageHub,
    companion: SharedCompanion,
    percher: Percher,
    current: Arc<Mutex<Option<Current>>>,
    past: Arc<Mutex<Past>>,
    /// It stands face to face with the user.
    close: Arc<AtomicBool>,
}

impl Pastimes {
    /// Nothing is going on yet.
    #[must_use]
    pub fn new(hub: StageHub, companion: SharedCompanion, percher: Percher) -> Self {
        Self {
            hub,
            companion,
            percher,
            current: Arc::default(),
            past: Arc::default(),
            close: Arc::default(),
        }
    }

    /// It stands face to face with the user now, or no longer. Back at its place
    /// it goes on with the cards on the sofa. Must be called inside the tokio
    /// runtime.
    pub(crate) fn is_close(&self, close: bool) {
        /// It has its size again by then.
        const IS_BACK: Duration = Duration::from_millis(700);
        if !self.close.swap(close, Ordering::Relaxed) || close {
            return;
        }
        let Some(current) = self.lock().filter(|c| c.is_close) else {
            return;
        };
        if current.activity != Activity::Cards {
            self.stop();
            return;
        }
        let pastimes = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(IS_BACK).await;
            if pastimes.close.load(Ordering::Relaxed) {
                return;
            }
            let message = pastimes.lock().as_mut().and_then(|current| {
                let was_close = std::mem::take(&mut current.is_close);
                was_close.then(|| current.message())
            });
            if let Some(message) = message {
                pastimes.hub.send(message);
            }
        });
    }

    /// It gets up from the sofa to come to the user, and the game of cards goes
    /// on there. `false`: it does not play, or a friend plays as well.
    pub(crate) fn takes_cards_along(&self) -> bool {
        let mut current = self.lock();
        let Some(current) = current
            .as_mut()
            .filter(|c| c.activity == Activity::Cards && !c.is_shared())
        else {
            return false;
        };
        if !std::mem::replace(&mut current.is_close, true) {
            self.hub.send(DaemonToStage::StopActivity);
        }
        true
    }

    fn lock(&self) -> MutexGuard<'_, Option<Current>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn past(&self) -> MutexGuard<'_, Past> {
        self.past.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The user or the model asked it to do this, and it does.
    pub(crate) fn was_asked_for(&self, ability: &'static Ability) {
        self.past().asked = Some((ability, Instant::now()));
    }

    /// What it does and did, for the model.
    pub(crate) fn note(&self, prompts: PromptLanguage) -> Option<String> {
        let current = *self.lock();
        let past = *self.past();
        let catch = current.and_then(|c| c.hooked);
        let catch = catch.and_then(|catch| life::lock(&self.companion).name_of_catch(catch));
        Doing {
            now: current.map(|c| c.occupation()),
            catch: catch.as_deref(),
            before: past.done.map(|(what, ended)| (what, ended.elapsed())),
            asked: past.asked.map(|(what, at)| (what, at.elapsed())),
            posture: self.percher.posture(prompts),
        }
        .note(prompts)
    }

    /// What it does.
    #[must_use]
    pub fn doing(&self) -> Option<Activity> {
        self.lock().map(|c| c.activity)
    }

    /// It does nothing, or something it can put aside when the user should hear
    /// of something: not while it sleeps, plays with them or watches their game.
    #[must_use]
    pub(crate) fn can_wait(&self) -> bool {
        !matches!(
            self.doing(),
            Some(Activity::Sleep | Activity::Cards | Activity::Watch)
        )
    }

    /// Starts `activity` for `length`; what it did before ends. Must be called
    /// inside the tokio runtime.
    ///
    /// # Errors
    /// It needs a window to sit on and there is none.
    pub fn start(&self, activity: Activity, length: Duration) -> Result<(), PerchError> {
        self.begin(activity, None, None, length)
    }

    /// Watches what goes on around `at`, until it is stopped; after `length`
    /// it has all of its company.
    pub(crate) fn watch(&self, at: ScreenPoint, length: Duration) {
        if let Err(err) = self.begin(Activity::Watch, Some(at), None, length) {
            tracing::debug!(%err, "cannot watch");
        }
    }

    /// Set one table at the same desktop point in both stage windows.
    pub(crate) fn serve_tea(&self, table: ScreenPoint, length: Duration) -> Result<(), PerchError> {
        self.begin(Activity::Tea, Some(table), None, length)
    }

    /// Watches `show` on one half of a sofa. `middle`: the foot of its middle.
    pub(crate) fn share_sofa(
        &self,
        middle: ScreenPoint,
        show: Show,
        length: Duration,
    ) -> Result<(), PerchError> {
        self.begin(Activity::Television, Some(middle), Some(show), length)
    }

    /// Sits down on the sofa to play cards, until it is stopped. `middle`: the
    /// foot of the middle of a sofa that is shared with a friend.
    pub(crate) fn play_cards(
        &self,
        middle: Option<ScreenPoint>,
        length: Duration,
    ) -> Result<(), PerchError> {
        self.begin(Activity::Cards, middle, None, length)
    }

    fn begin(
        &self,
        activity: Activity,
        at: Option<ScreenPoint>,
        show: Option<Show>,
        length: Duration,
    ) -> Result<(), PerchError> {
        let was_busy = self
            .puts_aside()
            .is_some_and(|(before, _)| before.begun.is_some());
        // So that it can tell which one it is.
        let show = show.or_else(|| {
            (activity == Activity::Television).then(|| Show {
                film: any_film(life::lock(&self.companion).roll()),
                side: None,
            })
        });
        let is_close = self.close.load(Ordering::Relaxed) && at.is_none() && works_close(activity);
        if !is_close
            && matches!(
                activity,
                Activity::Television | Activity::Cards | Activity::Tea
            )
        {
            // The sofa and the tea table stand on the floor.
            self.percher.leave();
        }
        let mut begun = Some(Instant::now());
        // The line hangs down from there: a low window will not do.
        let has_seat = self.percher.has_arrived() && self.percher.has_legroom();
        if Pastime::of(activity).needs_window && !has_seat {
            if !self.percher.is_sitting() || !self.percher.has_legroom() {
                let stay = length + WAY_TO_THE_SEAT + PACK_UP;
                let sits = self.percher.sit_with_legroom(0.5, stay);
                if was_busy {
                    self.hub.send(DaemonToStage::StopActivity);
                }
                sits?;
            } else if was_busy {
                self.hub.send(DaemonToStage::StopActivity);
            }
            begun = None;
        }
        // Otherwise the stage goes over from one to the other: whoever sits stays
        // seated.
        let current = Current {
            activity,
            at,
            show,
            asked: Instant::now(),
            begun,
            length,
            is_photographed: false,
            hooked: None,
            is_done: false,
            slid: None,
            is_close,
        };
        *self.lock() = Some(current);
        if begun.is_some() {
            self.hub.send(current.message());
        }
        tracing::info!(?activity, "starts a pastime");
        Ok(())
    }

    /// The user pushes the sofa or the tea table that it shares with a friend to
    /// the side, by so many pixels. Who visits hears it from the hub.
    pub(crate) fn slide_seat(&self, by: i32) {
        let mut current = self.lock();
        let Some(current) = current.as_mut().filter(|c| c.is_shared()) else {
            return;
        };
        if let Some(at) = &mut current.at {
            at.x = at.x.saturating_add(by);
        }
        current.slid = Some(Instant::now());
        self.hub.send(DaemonToStage::MoveSeat { by });
    }

    /// The centre of what it shares with a friend now; `None` as well while it is
    /// being pushed.
    pub(crate) fn shared_at(&self) -> Option<ScreenPoint> {
        let current = self.lock().filter(Current::is_shared)?;
        let rests = current.slid.is_none_or(|slid| slid.elapsed() > SLID);
        current.at.filter(|_| rests)
    }

    /// Stops what it does, if anything.
    pub fn stop(&self) -> Option<Activity> {
        let (activity, _) = self.end()?;
        Some(activity)
    }

    /// It is doing `activity` already: does it for another `length`. `false`: it
    /// has to be started.
    pub(crate) fn goes_on_with(&self, activity: Activity, length: Duration) -> bool {
        let mut current = self.lock();
        let Some(current) = current.as_mut() else {
            return false;
        };
        // It is woken by the question, and a catch is the end of fishing.
        let may = current.activity == activity
            && activity != Activity::Sleep
            && current.hooked.is_none()
            && !current.is_done;
        if may {
            if let Some(begun) = current.begun {
                current.length = begun.elapsed() + length;
            }
            tracing::info!(?activity, "goes on with it");
        }
        may
    }

    fn end(&self) -> Option<(Activity, Option<Reaction>)> {
        let (current, words) = self.puts_aside()?;
        if current.is_close {
            self.hub.send(DaemonToStage::HoldClose { thing: None });
        } else if current.begun.is_some() {
            self.hub.send(DaemonToStage::StopActivity);
        }
        Some((current.activity, words))
    }

    /// The stage does not know yet that it is over.
    fn puts_aside(&self) -> Option<(Current, Option<Reaction>)> {
        let current = self.lock().take()?;
        let mut words = None;
        if let Some(begun) = current.begun {
            self.past().done = Some((current.occupation(), Instant::now()));
            // Asleep it rests all the time, not only at the end.
            if current.activity != Activity::Sleep && !current.is_done {
                words = self.words_about(current, begun);
            }
        }
        Some((current, words))
    }

    fn words_about(&self, current: Current, begun: Instant) -> Option<Reaction> {
        let share = begun.elapsed().as_secs_f32() / current.length.as_secs_f32().max(1.0);
        let now = Now::at(&jiff::ZonedDateTime::now());
        life::lock(&self.companion).pastime_done(now, current.activity, share)
    }

    /// Something bites, once.
    fn hooks(&self) {
        let is_new = self.lock().is_some_and(|current| current.hooked.is_none());
        if is_new {
            let catch = life::lock(&self.companion).hooks();
            if let Some(current) = self.lock().as_mut() {
                current.hooked = Some(catch);
            }
            self.hub.send(DaemonToStage::LandCatch { catch });
        }
    }

    /// A new stage does not know yet what it does.
    pub fn stage_connected(&self) {
        let current = *self.lock();
        if let Some(current) = current.filter(|c| c.begun.is_some()) {
            self.hub.send(current.message());
        }
    }

    /// The first catch is only known once the rod is gone, so its picture is
    /// taken just before. Without a catch it does not get into the album.
    fn photographs(&self, activity: Activity) {
        let is_first = activity == Activity::Fish
            && life::lock(&self.companion)
                .state()
                .album
                .day(First::Caught)
                .is_none();
        let is_new = self
            .lock()
            .as_mut()
            .is_some_and(|current| !std::mem::replace(&mut current.is_photographed, true));
        if !is_new || activity != Activity::Fish {
            return;
        }
        let now = Now::at(&jiff::ZonedDateTime::now());
        let id = if is_first {
            First::Caught.id().to_owned()
        } else if life::lock(&self.companion).deserves_picture(now, First::Caught) {
            photos::id_of_day(now.day, First::Caught)
        } else {
            return;
        };
        self.hub.send(DaemonToStage::TakePhoto { id, after_ms: 0 });
    }

    /// Goes on; call about once a second. Returns what it says when it is done.
    pub fn tick(&self) -> Option<Reaction> {
        let current = (*self.lock())?;
        let pastime = Pastime::of(current.activity);
        let Some(begun) = current.begun else {
            if self.percher.has_arrived() {
                if let Some(current) = self.lock().as_mut() {
                    current.begun = Some(Instant::now());
                }
                self.hub.send(current.message());
            } else if !self.percher.is_sitting() || current.asked.elapsed() > WAY_TO_THE_SEAT {
                self.stop();
            }
            return None;
        };
        // The user may have put it onto a window with its tea.
        let has_wrong_seat =
            current.activity == Activity::Tea && !current.is_close && self.percher.is_sitting();
        if has_wrong_seat || pastime.needs_window && !self.percher.is_sitting() {
            self.stop();
            return None;
        }
        self.goes_on(current, begun)
    }

    /// The part of [`Self::tick`] for something that has begun.
    fn goes_on(&self, current: Current, begun: Instant) -> Option<Reaction> {
        let fishes = current.activity == Activity::Fish;
        if fishes && begun.elapsed() + HAUL >= current.length {
            self.hooks();
        }
        // When it wakes up is up to the companion.
        if current.is_open_ended() || begun.elapsed() < current.length {
            if begun.elapsed() + LAST_MOMENTS >= current.length {
                self.photographs(current.activity);
            }
            return None;
        }
        if fishes && !current.is_done {
            if let Some(current) = self.lock().as_mut() {
                current.is_done = true;
            }
            return self.words_about(current, begun);
        }
        if fishes && begun.elapsed() < current.length + SHOWS_CATCH {
            return None;
        }
        self.end()?.1
    }
}

/// `roll`: `0.0..1.0`.
fn any_film(roll: f32) -> Film {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let index = (roll * Film::ALL.len() as f32) as usize;
    Film::ALL[index.min(Film::ALL.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::companion::needs::Temperament;
    use nudgeling_desktop::MockDesktop;

    fn pastimes() -> Pastimes {
        let hub = StageHub::new();
        let companion = life::load_companion(None, Temperament::Curious, 1);
        let percher = Percher::new(Arc::new(MockDesktop::new()), hub.clone());
        Pastimes::new(hub, companion, percher)
    }

    #[tokio::test(start_paused = true)]
    async fn close_to_the_user_it_needs_no_seat() {
        let pastimes = pastimes();
        let mut stage = pastimes.hub.subscribe_commands();
        let mut next = || stage.try_recv().ok();
        let minute = Duration::from_secs(60);
        pastimes.is_close(true);
        pastimes.start(Activity::Tea, minute).expect("starts");
        let tea = Some(CloseThing::Tea);
        assert_eq!(next(), Some(DaemonToStage::HoldClose { thing: tea }));
        pastimes.is_close(false);
        assert_eq!(next(), Some(DaemonToStage::HoldClose { thing: None }));
        assert_eq!(pastimes.doing(), None);

        // The cards go along with it, there and back.
        pastimes.play_cards(None, minute).expect("starts");
        assert!(matches!(next(), Some(DaemonToStage::StartActivity { .. })));
        assert!(pastimes.takes_cards_along());
        assert_eq!(next(), Some(DaemonToStage::StopActivity));
        pastimes.is_close(false);
        pastimes.is_close(true);
        assert_eq!((next(), pastimes.doing()), (None, Some(Activity::Cards)));
        pastimes.is_close(false);
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(matches!(next(), Some(DaemonToStage::StartActivity { .. })));
        assert!(pastimes.stop().is_some());
        assert_eq!(next(), Some(DaemonToStage::StopActivity));
        assert!(!pastimes.takes_cards_along());
    }

    #[tokio::test(start_paused = true)]
    async fn reads_until_the_time_is_over() {
        let pastimes = pastimes();
        let minute = Duration::from_secs(60);
        pastimes.start(Activity::Read, minute).expect("starts");
        assert_eq!(pastimes.tick(), None);
        assert_eq!(pastimes.doing(), Some(Activity::Read));
        tokio::time::advance(minute).await;
        assert!(pastimes.tick().is_some_and(|r| r.line.is_some()));
        assert_eq!(pastimes.doing(), None);
        // Something else comes up: no words about it.
        pastimes.start(Activity::Tea, minute).expect("starts");
        assert_eq!(pastimes.stop(), Some(Activity::Tea));
        assert_eq!(pastimes.doing(), None);
        // Sleep has no end of its own.
        pastimes.start(Activity::Sleep, minute).expect("starts");
        tokio::time::advance(minute * 9).await;
        assert_eq!(pastimes.tick(), None);
        assert_eq!(pastimes.stop(), Some(Activity::Sleep));
        // Neither has a game.
        pastimes.watch(ScreenPoint::new(0, 0), minute);
        tokio::time::advance(minute * 9).await;
        assert_eq!(pastimes.tick(), None);
        assert_eq!(pastimes.stop(), Some(Activity::Watch));
    }

    #[tokio::test(start_paused = true)]
    async fn goes_over_to_something_else_without_getting_up() {
        let pastimes = pastimes();
        let minute = Duration::from_secs(60);
        let mut stage = pastimes.hub.subscribe_commands();
        pastimes.start(Activity::Cards, minute).expect("starts");
        assert!(pastimes.goes_on_with(Activity::Cards, minute));
        assert!(!pastimes.goes_on_with(Activity::Television, minute));
        pastimes
            .start(Activity::Television, minute)
            .expect("starts");
        let mut begun = Vec::new();
        while let Ok(message) = stage.try_recv() {
            match message {
                DaemonToStage::StartActivity { activity, .. } => begun.push(activity),
                DaemonToStage::StopActivity => panic!("it gets up"),
                _ => {}
            }
        }
        assert_eq!(begun, [Activity::Cards, Activity::Television]);
        // Asked for the same again it does it longer.
        tokio::time::advance(minute / 2).await;
        assert!(pastimes.goes_on_with(Activity::Television, minute));
        tokio::time::advance(minute * 3 / 4).await;
        assert_eq!(pastimes.tick(), None);
        assert_eq!(pastimes.doing(), Some(Activity::Television));
    }

    #[tokio::test(start_paused = true)]
    async fn a_shared_seat_can_be_pushed() {
        let pastimes = pastimes();
        let minute = Duration::from_secs(60);
        let middle = ScreenPoint::new(500, 1040);
        pastimes.play_cards(Some(middle), minute).expect("starts");
        let mut stage = pastimes.hub.subscribe_commands();
        pastimes.slide_seat(-120);
        assert!(matches!(
            stage.try_recv(),
            Ok(DaemonToStage::MoveSeat { by: -120 })
        ));
        assert_eq!(pastimes.shared_at(), None, "still on its way");
        tokio::time::advance(SLID * 2).await;
        assert_eq!(pastimes.shared_at(), Some(ScreenPoint::new(380, 1040)));
        // A new stage finds it there.
        pastimes.stage_connected();
        assert!(matches!(
            stage.try_recv(),
            Ok(DaemonToStage::StartActivity { at: Some(at), .. }) if at.x == 380
        ));
        // Alone, or with something else to look at, nothing is shared.
        pastimes.play_cards(None, minute).expect("starts");
        assert_eq!(pastimes.shared_at(), None);
        pastimes.watch(middle, minute);
        let _ = std::iter::from_fn(|| stage.try_recv().ok()).count();
        pastimes.slide_seat(9);
        assert!(stage.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn tells_the_stage_which_film_the_friends_watch() {
        let pastimes = pastimes();
        let mut stage = pastimes.hub.subscribe_commands();
        let middle = ScreenPoint::new(500, 1040);
        let show = Show {
            film: nudgeling_protocol::Film::Castle,
            side: Some(nudgeling_protocol::HorizontalDirection::Left),
        };
        let length = Duration::from_secs(60);
        pastimes.share_sofa(middle, show, length).expect("starts");
        let message = DaemonToStage::StartActivity {
            activity: Activity::Television,
            at: Some(middle),
            show: Some(show),
        };
        assert_eq!(stage.try_recv().expect("told"), message);
        // A stage that starts anew hears the same.
        pastimes.stage_connected();
        assert_eq!(stage.try_recv().expect("told again"), message);
        tokio::time::advance(length).await;
        assert!(pastimes.tick().is_some_and(|r| r.line.is_some()));
        assert_eq!(pastimes.doing(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn knows_which_film_it_watches_alone() {
        let pastimes = pastimes();
        let mut stage = pastimes.hub.subscribe_commands();
        let minute = Duration::from_secs(60);
        assert_eq!(pastimes.note(PromptLanguage::En), None);
        pastimes
            .start(Activity::Television, minute)
            .expect("starts");
        let Ok(DaemonToStage::StartActivity {
            show: Some(Show { side: None, .. }),
            ..
        }) = stage.try_recv()
        else {
            panic!("the stage is told the film");
        };
        let note = pastimes.note(PromptLanguage::En).expect("a note");
        assert!(
            note.contains("sofa") && note.contains("on television, with"),
            "{note}"
        );
        pastimes.stop();
        tokio::time::advance(minute * 2).await;
        let note = pastimes.note(PromptLanguage::En).expect("a note");
        assert!(note.starts_with("Until 2 min ago"), "{note}");
        assert!(
            (0..9_u8).all(|i| any_film((f32::from(i) + 0.5) / 9.0) == Film::ALL[usize::from(i)])
        );
    }

    #[tokio::test(start_paused = true)]
    async fn shows_what_it_caught_before_it_puts_the_rod_away() {
        let pastimes = pastimes();
        let mut stage = pastimes.hub.subscribe_commands();
        let length = Duration::from_secs(60);
        // As if it sat on a window.
        let begin = || {
            *pastimes.lock() = Some(Current {
                activity: Activity::Fish,
                at: None,
                show: None,
                asked: Instant::now(),
                begun: Some(Instant::now()),
                length,
                is_photographed: true,
                hooked: None,
                is_done: false,
                slid: None,
                is_close: false,
            });
        };
        begin();
        let fish = |c: &Pastimes| {
            let current = (*c.lock()).expect("fishes");
            c.goes_on(current, current.begun.expect("fishes"))
        };
        assert_eq!(fish(&pastimes), None);
        assert!(stage.try_recv().is_err(), "nothing bites yet");
        tokio::time::advance(length - HAUL).await;
        assert_eq!(fish(&pastimes), None);
        assert_eq!(fish(&pastimes), None);
        let Ok(DaemonToStage::LandCatch { catch }) = stage.try_recv() else {
            panic!("nothing bites");
        };
        assert!(stage.try_recv().is_err(), "only once");
        tokio::time::advance(HAUL).await;
        assert!(fish(&pastimes).is_some_and(|r| r.line.is_some()));
        // What was shown is what it keeps.
        let kind = nudgeling_protocol::Catch::ALL
            .iter()
            .position(|c| *c == catch);
        let count = |kind| life::lock(&pastimes.companion).state().catches.count(kind);
        assert_eq!(count(kind.expect("a kind")), 1);
        assert_eq!(fish(&pastimes), None);
        assert_eq!(pastimes.doing(), Some(Activity::Fish), "still shows it");
        tokio::time::advance(SHOWS_CATCH).await;
        assert_eq!(fish(&pastimes), None);
        assert_eq!(pastimes.doing(), None);
        assert_eq!(count(kind.expect("a kind")), 1, "not twice");
    }

    #[tokio::test(start_paused = true)]
    async fn has_its_tea_only_on_the_floor() {
        let desktop = Arc::new(MockDesktop::new());
        let screen = nudgeling_protocol::ScreenRect::new(0, 0, 1920, 1080);
        let window = nudgeling_protocol::WindowId(1);
        desktop.insert_window(nudgeling_desktop::WindowInfo {
            id: window,
            title: "w".into(),
            app_id: "test".into(),
            process_id: 1,
            rect: nudgeling_protocol::ScreenRect::new(300, 500, 1000, 500),
            is_maximized: false,
            is_foreground: true,
        });
        let hub = StageHub::new();
        hub.has_stage_for_test();
        let companion = life::load_companion(None, Temperament::Curious, 1);
        let percher = Percher::new(desktop, hub.clone());
        percher.stage_connected(screen, vec![screen]);
        let pastimes = Pastimes::new(hub, companion, percher.clone());
        let minute = Duration::from_secs(60);
        let sits = || {
            percher.sit(Some(window), 0.5, minute * 9).expect("sits");
            percher.stage_seated(Some(window));
            assert!(percher.has_arrived());
        };
        sits();
        let mut stage = pastimes.hub.subscribe_commands();
        pastimes.start(Activity::Read, minute).expect("starts");
        assert!(percher.has_arrived(), "a book needs no table");
        pastimes.start(Activity::Tea, minute).expect("starts");
        assert!(!percher.is_sitting());
        let sent: Vec<_> = std::iter::from_fn(|| stage.try_recv().ok()).collect();
        let gets_down = sent
            .iter()
            .position(|m| matches!(m, DaemonToStage::LeaveSeat { .. }));
        let drinks = sent.iter().position(|m| {
            matches!(
                m,
                DaemonToStage::StartActivity {
                    activity: Activity::Tea,
                    ..
                }
            )
        });
        assert!(gets_down.is_some() && gets_down < drinks, "{sent:?}");
        assert_eq!(pastimes.tick(), None);
        assert_eq!(pastimes.doing(), Some(Activity::Tea));
        // Put onto the window meanwhile.
        sits();
        assert_eq!(pastimes.tick(), None);
        assert_eq!(pastimes.doing(), None);
    }

    #[tokio::test]
    async fn fishes_only_from_a_window() {
        let pastimes = pastimes();
        let length = Duration::from_secs(60);
        assert!(pastimes.start(Activity::Fish, length).is_err());
        assert_eq!(pastimes.doing(), None);
    }
}
