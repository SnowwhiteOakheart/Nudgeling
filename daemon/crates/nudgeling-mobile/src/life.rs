//! Its small life of its own, without the daemon: care, needs, sleep, pastimes
//! and fixed lines.
//!
//! Between the stage and the companion it does what `life.rs` and `pastimes.rs`
//! of the daemon do on the desktop, by the same rules, as far as that needs
//! neither windows nor a language model nor a voice. Nothing here looks at the
//! clock or the system by itself.

use std::time::Duration;

use nudgeling_brain::companion::hello::News;
use nudgeling_brain::companion::lines::Topic;
use nudgeling_brain::companion::needs::{IdleAction, Lounge, Temperament};
use nudgeling_brain::companion::pastimes::Pastime;
use nudgeling_brain::companion::travel::Traveller;
use nudgeling_brain::companion::{Companion, CompanionState, Now, Reaction, Slumber, parts};
use nudgeling_brain::initiative::is_quiet;
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine as _, Personality, Stimulus};
use nudgeling_protocol::{
    Activity, CarryState, DaemonToStage, Expression, Film, FloorPose, Food, Gesture, Locomotion,
    MoodLabel, Posture, ScreenPoint, Show, StageToDaemon, TouchKind, TouchZone, UiLanguage,
    WindowId,
};
use serde_json::{Value, json};

/// Minutes of the day. The same as on the desktop before anybody changes it.
const QUIET_HOURS: (u16, u16) = (22 * 60, 8 * 60);
const TICK: Duration = Duration::from_secs(1);
const MOOD_EVERY: Duration = Duration::from_secs(15);
/// After something was said in a talk it waits so long for more.
const TALKS_ON_MS: i64 = 30_000;
const STROLL_SPEED_PX: f32 = 160.0;
/// It does not announce everything it does.
const TELLS: f32 = 0.35;
const BLUSH: DaemonToStage = DaemonToStage::SetExpression {
    expression: Expression::Blush,
    weight: 1.0,
    fade_ms: 300,
};

/// What the user does for it with a button; the rest they do with the finger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Care {
    /// Sends it to bed.
    Bed,
    /// Wakes it up.
    Wake,
    /// Dances with it.
    Dance,
}

/// Where it may walk by itself (pixels of the stage): as far as the picture
/// shows it in full.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    pub from: f32,
    pub to: f32,
    pub floor: f32,
}

impl Ground {
    /// `share`: 0 left .. 1 right.
    #[allow(clippy::cast_possible_truncation)]
    fn point(&self, share: f32) -> ScreenPoint {
        let x = self.from + (self.to - self.from) * share.clamp(0.0, 1.0);
        ScreenPoint::new(x as i32, self.floor as i32)
    }

    fn share(&self, x: f32) -> f32 {
        ((x - self.from) / (self.to - self.from).max(1.0)).clamp(0.0, 1.0)
    }
}

/// Something it does for a while.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Doing {
    /// See [`Pastime`].
    Pastime(Activity),
    /// Lies or sits on the floor.
    Lounges,
}

#[derive(Debug, Clone, Copy)]
struct Current {
    what: Doing,
    since_ms: i64,
    /// Planned; sleep has no end of its own.
    length_ms: i64,
}

/// Companion and mood of the figure on the phone.
#[derive(Debug)]
pub struct Life {
    companion: Companion,
    mood: DefaultMoodEngine,
    language: UiLanguage,
    ground: Ground,
    /// For the stage.
    messages: Vec<DaemonToStage>,
    doing: Option<Current>,
    /// Where it stands and whether it is busy, as last told by the stage.
    x: f32,
    is_busy: bool,
    is_in_hand: bool,
    posture: Option<Posture>,
    touched_ms: i64,
    /// The face of the last reaction goes after so long.
    face_left: Option<Duration>,
    until_tick: Duration,
    until_mood: Duration,
    last_line: String,
    has_lost_state: bool,
    /// It talks with the user; until then it begins nothing by itself.
    talks_until_ms: i64,
}

impl Life {
    /// `saved`: from [`Self::take_saved`]; if nobody can read it, everything
    /// starts afresh. `figure`: name of its file, as each figure has a character
    /// of its own.
    #[must_use]
    pub fn new(
        saved: Option<&str>,
        figure: &str,
        language: UiLanguage,
        ground: Ground,
        seed: u64,
        now: Now,
    ) -> Self {
        let state = saved.and_then(|saved| {
            serde_json::from_str::<CompanionState>(saved)
                .inspect_err(|err| tracing::warn!(%err, "unreadable state, starting afresh"))
                .ok()
        });
        let has_lost_state = saved.is_some() && state.is_none();
        // The time of day decides when it sleeps.
        let (hour, minute) = (now.minute / 60, now.minute % 60);
        tracing::info!(%hour, %minute, is_new = state.is_none(), "it wakes to life");
        let mut companion =
            Companion::new(state.unwrap_or_default(), Temperament::default(), seed, now);
        companion.set_language(language.spoken());
        companion.set_on_phone(true);
        // Nobody would understand the answer to a question.
        companion.set_discreet(true);
        companion.set_asks_back(false);
        let mut mood = DefaultMoodEngine::new(Personality::default(), seed);
        let (feels, rests) = (mood.vector(), mood.baseline());
        if let Some(its_own) = companion.moves_in(figure, None, now, feels, rests) {
            mood.set(its_own);
        }
        let mut life = Self {
            companion,
            mood,
            language,
            ground,
            messages: Vec::new(),
            doing: None,
            x: f32::midpoint(ground.from, ground.to),
            is_busy: false,
            is_in_hand: false,
            posture: None,
            touched_ms: now.ms,
            face_left: None,
            until_tick: TICK,
            until_mood: MOOD_EVERY,
            last_line: String::new(),
            has_lost_state,
            talks_until_ms: 0,
        };
        life.messages
            .push(DaemonToStage::SetMood(life.mood.snapshot()));
        life.opened(now);
        life
    }

    /// The user looks at it (again).
    pub fn opened(&mut self, now: Now) {
        self.touched_ms = now.ms;
        self.companion.user_active(now);
    }

    // --- Between the phone and the computer --------------------------------------------

    /// Everything it takes along, as JSON.
    pub(crate) fn travels(&self) -> Value {
        let traveller = self.companion.travels(self.mood.vector());
        serde_json::to_value(&traveller).unwrap_or_default()
    }

    /// From now on it is like that; its points, or `None` if nobody can read it.
    pub(crate) fn becomes(&mut self, traveller: Value, now: Now) -> Option<u32> {
        let traveller = serde_json::from_value::<Traveller>(traveller)
            .inspect_err(|err| tracing::warn!(%err, "unreadable figure"))
            .ok()?;
        let points = traveller.points();
        if let Some(mood) = self.companion.becomes(traveller, now) {
            let mood = self.mood.set(mood);
            self.messages.push(DaemonToStage::SetMood(mood));
        }
        Some(points)
    }

    /// It goes to its door, so nothing else goes on.
    pub(crate) fn departs(&mut self, now: Now) {
        self.companion.rouse(now);
        self.stops();
        self.is_in_hand = false;
        // It does not come back with the face of a goodbye.
        self.face_left = None;
    }

    /// The user wrote to it.
    pub(crate) fn talked(&mut self, now: Now) {
        self.touched_ms = now.ms;
        self.talks_until_ms = now.ms + TALKS_ON_MS;
        self.companion.talked(now);
        self.wakes_up();
    }

    /// The computer made it say this.
    pub(crate) fn said(&mut self, line: String, now: Now) {
        self.talks_until_ms = now.ms + TALKS_ON_MS;
        self.last_line = line;
    }

    /// It is still being heard.
    pub(crate) fn talks_on(&mut self, now: Now) {
        self.talks_until_ms = now.ms + TALKS_ON_MS;
    }

    /// The screen was turned.
    pub fn set_ground(&mut self, ground: Ground) {
        self.ground = ground;
    }

    /// What the stage has to do.
    pub fn take_messages(&mut self) -> Vec<DaemonToStage> {
        std::mem::take(&mut self.messages)
    }

    /// The state to be kept, if it changed.
    pub fn take_saved(&mut self) -> Option<String> {
        let state = self.companion.take_unsaved()?;
        match serde_json::to_string(&state) {
            Ok(json) => Some(json),
            Err(err) => {
                tracing::warn!(%err, "cannot write the state");
                None
            }
        }
    }

    /// The saved state could not be read. The app should put it aside before it
    /// writes the new one.
    #[must_use]
    pub const fn has_lost_state(&self) -> bool {
        self.has_lost_state
    }

    #[must_use]
    pub fn is_asleep(&self) -> bool {
        self.companion.is_asleep()
    }

    /// What the app shows about it: how well its needs are met
    /// (0..=100), how it feels, what it wishes, the bond, whether it sleeps and
    /// what it said last (for those who cannot read the bubble).
    #[must_use]
    pub fn news(&self, now: Now) -> Value {
        let doing = self.pastime();
        let feeling = (self.companion).feeling(now, self.mood.snapshot().label, doing);
        let bond = &self.companion.state().bond;
        json!({
            "needs": self.companion.need_bars(),
            "feeling": feeling.text(self.language),
            "wish": self.companion.wish(now).map(|wish| wish.name(self.language)),
            "bond": {
                "title": bond.title(self.language),
                "days": bond.days.max(1),
                "progress": bond.progress(),
            },
            "is_asleep": self.is_asleep(),
            "line": self.last_line,
        })
    }

    fn pastime(&self) -> Option<Activity> {
        match self.doing?.what {
            Doing::Pastime(activity) => Some(activity),
            Doing::Lounges => None,
        }
    }

    // --- What happens to it -----------------------------------------------------

    /// The stage tells what happened.
    pub fn hears(&mut self, message: &StageToDaemon, now: Now) {
        match *message {
            StageToDaemon::AvatarState { anchor, busy, .. } => {
                #[allow(clippy::cast_precision_loss)]
                let x = anchor.x as f32;
                (self.x, self.is_busy) = (x, busy);
            }
            StageToDaemon::AvatarTouched {
                touch,
                zone,
                is_left,
            } => self.touched(touch, zone, is_left, now),
            StageToDaemon::AvatarCarried { state, drop_px } => self.carried(state, drop_px, now),
            StageToDaemon::FoodHeld { food } => {
                self.touched_ms = now.ms;
                if let Some(reaction) = self.companion.sees_food(now, food) {
                    self.messages.push(DaemonToStage::WantsFood { food });
                    self.reacts(reaction);
                }
            }
            StageToDaemon::FoodOffered { food } => self.offered(food, now),
            StageToDaemon::AvatarFed { food } => {
                let reaction = self.companion.fed(now, food);
                let reaction = self.companion.take_granted().unwrap_or(reaction);
                self.reacts(reaction);
            }
            _ => {}
        }
    }

    fn touched(&mut self, touch: TouchKind, zone: TouchZone, is_left: bool, now: Now) {
        self.touched_ms = now.ms;
        let mood = self.mood.snapshot().label;
        let c = &mut self.companion;
        let sleepy = mood == MoodLabel::Sleepy || c.is_asleep();
        if zone == TouchZone::Private {
            let reaction = c.touched_private(now, mood == MoodLabel::Grumpy, sleepy);
            let is_shy = reaction.stimulus == Some(Stimulus::Startled);
            self.reacts(reaction);
            if is_shy {
                self.messages.push(BLUSH);
            }
            return;
        }
        let petted = parts::is_kind(touch, zone);
        let asks_there = matches!(zone, TouchZone::Shoulder | TouchZone::Arm);
        let answer = (asks_there && !petted && !sleepy).then(|| c.tapped(now));
        let reaction = answer.flatten().unwrap_or_else(|| {
            let spot = Some(self.ground.share(self.x));
            let usual = c.touched(now, petted, sleepy, spot);
            if touch == TouchKind::Caress {
                c.caressed(usual)
            } else {
                c.touched_at(now, (touch, zone, is_left), usual)
            }
        });
        let is_petted = reaction.stimulus == Some(Stimulus::Petted);
        let reaction = c.take_granted().unwrap_or(reaction);
        self.reacts(reaction);
        if is_petted {
            self.messages.push(BLUSH);
        }
    }

    fn carried(&mut self, state: CarryState, drop_px: u32, now: Now) {
        self.touched_ms = now.ms;
        let reaction = match state {
            CarryState::PickedUp => {
                self.is_in_hand = true;
                self.stops();
                self.companion.picked_up(now)
            }
            CarryState::Landed => {
                self.is_in_hand = false;
                let spot = Some(self.ground.share(self.x));
                self.companion.landed(now, drop_px, spot)
            }
        };
        self.reacts(reaction);
    }

    fn offered(&mut self, food: Food, now: Now) {
        self.touched_ms = now.ms;
        match self.companion.offered(now, food) {
            Some(declines) => self.reacts(declines),
            None => self.messages.push(DaemonToStage::TakeFood { food }),
        }
    }

    /// The user pressed a button.
    pub fn cares(&mut self, care: Care, now: Now) {
        self.touched_ms = now.ms;
        match care {
            Care::Bed if !self.is_asleep() => {
                self.companion.lie_down(now);
                self.starts(Activity::Sleep, 0, now);
                let goes = self.companion.remarks(Topic::Doze);
                self.reacts(goes);
            }
            Care::Wake => {
                self.companion.rouse(now);
                self.wakes_up();
            }
            Care::Dance if !self.is_asleep() && !self.is_in_hand => {
                self.stops();
                self.companion.played(now);
                self.plays(Gesture::Dance);
                if let Some(joy) = self.companion.take_granted() {
                    // It is dancing already.
                    self.reacts(Reaction {
                        gesture: None,
                        ..joy
                    });
                }
            }
            Care::Bed | Care::Dance => {}
        }
    }

    // --- What it does by itself --------------------------------------------------

    /// Lets time pass. `true`: call [`Self::tick`] now.
    pub fn pass(&mut self, delta: Duration) -> bool {
        self.face_left = match self.face_left {
            Some(left) if left <= delta => {
                self.messages.push(DaemonToStage::SetExpression {
                    expression: Expression::Neutral,
                    weight: 1.0,
                    fade_ms: 400,
                });
                None
            }
            left => left.map(|left| left - delta),
        };
        self.until_mood = self.until_mood.saturating_sub(delta);
        if self.until_mood.is_zero() {
            self.until_mood = MOOD_EVERY;
            let minutes = MOOD_EVERY.as_secs_f32() / 60.0;
            self.feels(self.companion.pull(minutes));
            if let Some(mood) = self.mood.tick(MOOD_EVERY) {
                self.messages.push(DaemonToStage::SetMood(mood));
            }
        }
        self.until_tick = self.until_tick.saturating_sub(delta);
        let is_due = self.until_tick.is_zero();
        if is_due {
            self.until_tick = TICK;
        }
        is_due
    }

    /// About once a second.
    pub fn tick(&mut self, now: Now) {
        self.companion.drift(now);
        let mood = self.mood.snapshot().label;
        let posture = self.companion.posture(now, mood);
        if self.posture != Some(posture) {
            self.posture = Some(posture);
            self.messages.push(DaemonToStage::SetPosture { posture });
        }
        self.wakes_up();
        let quiet = is_quiet(now.minute, QUIET_HOURS);
        if let Some(words) = self.ends_in_time(now) {
            if !quiet {
                self.reacts(words);
            }
            return;
        }
        if self.is_in_hand {
            return;
        }
        if !self.is_busy {
            let idle_ms = now.ms - self.touched_ms;
            match self.companion.take_slumber(now, quiet, idle_ms) {
                Some(Slumber::Begins(words)) => {
                    self.starts(Activity::Sleep, 0, now);
                    if let Some(words) = words {
                        self.reacts(words);
                    }
                    return;
                }
                Some(Slumber::Ends(reaction)) => {
                    self.reacts(reaction);
                    return;
                }
                None => {}
            }
        }
        if self.is_busy || self.companion.is_asleep() {
            return;
        }
        if self.walks_back() || !self.companion.user_present(now) {
            return;
        }
        self.companion.set_mood(mood);
        if quiet {
            // It answers and greets, but starts nothing.
            let c = &mut self.companion;
            let greeting = (c.take_granted())
                .or_else(|| c.take_greeting(now, &News::default()))
                .or_else(|| c.take_late(now));
            if let Some(greeting) = greeting {
                self.reacts(greeting);
            }
            return;
        }
        if now.ms < self.talks_until_ms {
            return;
        }
        if let Some(reaction) = self.has_to_say(now) {
            self.reacts(reaction);
            return;
        }
        let drive = self.mood.initiative_drive();
        if self.doing.is_none()
            && let Some(idea) = self.companion.take_idle(now, drive)
            && self.acts(idea.action, now)
        {
            self.companion.did(idea);
        }
    }

    /// In the order of the daemon.
    fn has_to_say(&mut self, now: Now) -> Option<Reaction> {
        let is_free = self.doing.is_none();
        let c = &mut self.companion;
        let tells = (c.take_granted())
            .or_else(|| c.take_greeting(now, &News::default()))
            .or_else(|| c.take_level_up())
            .or_else(|| c.take_skill_up())
            .or_else(|| c.take_occasion(now))
            .or_else(|| c.take_late(now));
        if tells.is_some() {
            return tells;
        }
        let wants = c.take_need(now).or_else(|| c.take_wish(now));
        if wants.is_some() {
            c.wants_something(now);
            return wants;
        }
        if is_free && let Some((find, says)) = c.take_find(now) {
            self.messages.push(DaemonToStage::ShowFind { find });
            return Some(says);
        }
        c.take_thought(now)
    }

    /// `false`: it did nothing that would be good for its needs.
    fn acts(&mut self, action: IdleAction, now: Now) -> bool {
        match action {
            IdleAction::Gesture(gesture) => {
                self.plays(gesture);
                true
            }
            // The user is right there.
            IdleAction::ComeCloser => {
                self.plays(Gesture::Wave);
                true
            }
            IdleAction::Stroll { share } => {
                self.walks_to(self.ground.point(share));
                true
            }
            IdleAction::Pastime { activity, seconds } => self.passes_time(activity, seconds, now),
            IdleAction::Lounge { how, seconds } => self.lounges(how, seconds, now),
            // Without a window to sit on.
            IdleAction::Sit { .. } => {
                self.plays(Gesture::Stretch);
                false
            }
            IdleAction::Icon => {
                self.plays(Gesture::Clap);
                false
            }
            IdleAction::Watch | IdleAction::PeekFromCorner | IdleAction::Prank(_) => false,
        }
    }

    fn passes_time(&mut self, activity: Activity, seconds: u16, now: Now) -> bool {
        // The other things need a window, a program or a second player.
        let can = matches!(
            activity,
            Activity::Read | Activity::Tea | Activity::Television | Activity::Sleep
        );
        if !can {
            return false;
        }
        if activity == Activity::Sleep {
            self.companion.lie_down(now);
        }
        self.starts(activity, seconds, now);
        if self.companion.roll() < TELLS {
            let words = self.companion.remarks(Pastime::of(activity).begins);
            self.reacts(words);
        }
        true
    }

    fn lounges(&mut self, how: Lounge, seconds: u16, now: Now) -> bool {
        let pose = match how {
            Lounge::Belly | Lounge::Ground => FloorPose::Belly,
            Lounge::Flat => FloorPose::Back,
            Lounge::Front => FloorPose::Front,
            Lounge::Side => FloorPose::Side,
            Lounge::SideAway => FloorPose::SideAway,
            Lounge::Meditation => FloorPose::Meditation,
            Lounge::Yoga => FloorPose::Yoga,
            // They lean on a window.
            Lounge::Beside | Lounge::Floor => {
                self.plays(Gesture::Stretch);
                return false;
            }
        };
        self.stops();
        let at = self.ground.point(self.ground.share(self.x));
        self.messages.push(DaemonToStage::LieOnFloor { at, pose });
        self.doing = Some(Current {
            what: Doing::Lounges,
            since_ms: now.ms,
            length_ms: i64::from(seconds) * 1000,
        });
        true
    }

    fn starts(&mut self, activity: Activity, seconds: u16, now: Now) {
        self.stops();
        let show = (activity == Activity::Television).then(|| Show {
            film: any_film(self.companion.roll()),
            side: None,
        });
        self.messages.push(DaemonToStage::StartActivity {
            activity,
            at: None,
            show,
        });
        self.doing = Some(Current {
            what: Doing::Pastime(activity),
            since_ms: now.ms,
            length_ms: i64::from(seconds) * 1000,
        });
    }

    /// Whatever it does ends without a word.
    fn stops(&mut self) -> Option<Current> {
        let current = self.doing.take()?;
        self.messages.push(match current.what {
            Doing::Pastime(_) => DaemonToStage::StopActivity,
            Doing::Lounges => DaemonToStage::LeaveSeat {
                window: WindowId::FLOOR,
                window_gone: false,
                stumbles: false,
            },
        });
        Some(current)
    }

    /// It has done this for long enough; what it says to that.
    fn ends_in_time(&mut self, now: Now) -> Option<Reaction> {
        let current = self.doing?;
        let is_over = now.ms - current.since_ms >= current.length_ms;
        // When it wakes up is up to the companion.
        if !is_over || current.what == Doing::Pastime(Activity::Sleep) {
            return None;
        }
        self.stops();
        match current.what {
            Doing::Pastime(activity) => self.companion.pastime_done(now, activity, 1.0),
            Doing::Lounges => None,
        }
    }

    /// It gets up if it is awake and still in its bed.
    fn wakes_up(&mut self) {
        if self.pastime() == Some(Activity::Sleep) && !self.companion.is_asleep() {
            self.stops();
        }
    }

    /// The user put it down where the picture cuts it off.
    fn walks_back(&mut self) -> bool {
        let is_outside = self.x < self.ground.from - 1.0 || self.x > self.ground.to + 1.0;
        if !is_outside || self.doing.is_some() {
            return false;
        }
        // Not only just inside.
        let share = if self.x < self.ground.from { 0.2 } else { 0.8 };
        self.walks_to(self.ground.point(share));
        // Until the stage says otherwise.
        self.is_busy = true;
        true
    }

    fn walks_to(&mut self, target: ScreenPoint) {
        self.messages.push(DaemonToStage::MoveAvatar {
            action_id: 0,
            target,
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX,
        });
    }

    // --- How it shows ---------------------------------------------------------------

    fn plays(&mut self, gesture: Gesture) {
        self.messages.push(DaemonToStage::PlayGesture { gesture });
    }

    fn feels(&mut self, stimulus: Stimulus) {
        if let Some(mood) = self.mood.apply(stimulus) {
            self.messages.push(DaemonToStage::SetMood(mood));
        }
    }

    fn reacts(&mut self, reaction: Reaction) {
        self.wakes_up();
        if let Some(stimulus) = reaction.stimulus {
            self.feels(stimulus);
        }
        if let Some((expression, hold_ms)) = reaction.face {
            self.messages.push(DaemonToStage::SetExpression {
                expression,
                weight: 1.0,
                fade_ms: 150,
            });
            self.face_left = Some(Duration::from_millis(hold_ms.into()));
        }
        if let Some(gesture) = reaction.gesture {
            self.plays(gesture);
        }
        if let Some(text) = reaction.line.filter(|line| !line.is_empty()) {
            self.last_line.clone_from(&text);
            let duration_ms = bubble_ms(&text);
            self.messages
                .push(DaemonToStage::ShowBubble { text, duration_ms });
        }
    }
}

/// Long enough to read it.
fn bubble_ms(text: &str) -> u32 {
    let chars = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    chars.saturating_mul(70).clamp(2500, 12_000)
}

/// `roll`: `0.0..1.0`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn any_film(roll: f32) -> Film {
    let index = (roll * Film::ALL.len() as f32) as usize;
    Film::ALL[index.min(Film::ALL.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::{ToSpan as _, ZonedDateTime};

    const GROUND: Ground = Ground {
        from: 400.0,
        to: 500.0,
        floor: 840.0,
    };

    fn noon() -> ZonedDateTime {
        "2026-06-10T12:00[Europe/Berlin]".parse().expect("a time")
    }

    fn life(saved: Option<&str>, start: &ZonedDateTime) -> Life {
        let mut life = Life::new(
            saved,
            "figure.vrm",
            UiLanguage::De,
            GROUND,
            5,
            Now::at(start),
        );
        life.take_messages();
        life
    }

    fn stands(life: &mut Life, x: i32, now: Now) {
        let state = json!({
            "type": "avatar_state", "anchor": {"x": x, "y": 840},
            "bounds": {"x": x - 50, "y": 500, "width": 100, "height": 340}, "busy": false,
        });
        life.hears(&serde_json::from_value(state).expect("a message"), now);
    }

    fn tap(zone: TouchZone, touch: TouchKind) -> StageToDaemon {
        StageToDaemon::AvatarTouched {
            touch,
            zone,
            is_left: true,
        }
    }

    fn words(messages: &[DaemonToStage]) -> Vec<&str> {
        (messages.iter())
            .filter_map(|m| match m {
                DaemonToStage::ShowBubble { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn lives_through_a_day_without_a_pc() {
        let start = noon();
        let mut life = life(None, &start);
        let (mut said, mut did, mut slept) = (0, 0, false);
        for second in 0..8 * 3600_i64 {
            let now = Now::at(&(&start + second.seconds()));
            stands(&mut life, 450, now);
            // The user strokes it now and then until the evening.
            if second % 120 == 0 && second < 5 * 3600 {
                life.hears(&tap(TouchZone::Head, TouchKind::Stroke), now);
            }
            if life.pass(TICK) {
                life.tick(now);
            }
            let messages = life.take_messages();
            for line in words(&messages) {
                said += 1;
                for no in ["Maus", "Taskleiste", "Menü", "{"] {
                    assert!(!line.contains(no), "{line}");
                }
            }
            for message in &messages {
                did += u32::from(matches!(
                    message,
                    DaemonToStage::StartActivity { .. }
                        | DaemonToStage::MoveAvatar { .. }
                        | DaemonToStage::LieOnFloor { .. }
                ));
                if let DaemonToStage::MoveAvatar { target, .. } = message {
                    assert!((400..=500).contains(&target.x), "{target:?}");
                }
            }
            slept |= life.is_asleep();
        }
        assert!(said > 20, "{said}");
        assert!(did > 10, "{did}");
        assert!(slept, "alone it goes to bed");
        let news: serde_json::Value = life.news(Now::at(&start));
        assert!(news["needs"]["food"].is_u64() && news["is_asleep"] == true);
    }

    #[test]
    fn eats_what_it_likes_and_remembers_it() {
        let start = noon();
        let mut before = life(None, &start);
        let now = Now::at(&(&start + 1.minute()));
        let food = Food::Cake;
        before.hears(&StageToDaemon::FoodOffered { food }, now);
        let took = before.take_messages();
        assert!(
            took.iter()
                .any(|m| matches!(m, DaemonToStage::TakeFood { food: Food::Cake })),
            "{took:?}"
        );
        before.hears(&StageToDaemon::AvatarFed { food }, now);
        assert!(!words(&before.take_messages()).is_empty(), "it says thanks");
        let saved = before.take_saved().expect("something changed");
        assert!(before.take_saved().is_none());

        let mut after = life(Some(&saved), &(&start + 1.hour()));
        assert_eq!(after.companion.state().snacks.len(), 1);
        assert!(after.take_saved().is_none_or(|new| new.contains("cake")));
        assert!(!after.has_lost_state());
        let afresh = life(Some("no state"), &start);
        assert!(afresh.has_lost_state());
        assert!(afresh.companion.state().snacks.is_empty());
    }

    #[test]
    fn goes_to_bed_and_is_woken_by_a_touch() {
        let start = noon();
        let mut life = life(None, &start);
        let now = Now::at(&(&start + 1.minute()));
        life.cares(Care::Bed, now);
        assert!(life.is_asleep());
        let sleeps = |m: &DaemonToStage| {
            matches!(
                m,
                DaemonToStage::StartActivity {
                    activity: Activity::Sleep,
                    ..
                }
            )
        };
        assert!(life.take_messages().iter().any(sleeps));
        // It does not dance in its sleep.
        life.cares(Care::Dance, now);
        assert!(life.is_asleep() && life.take_messages().is_empty());
        life.cares(Care::Wake, now);
        assert!(!life.is_asleep());
        let gets_up = |m: &DaemonToStage| matches!(m, DaemonToStage::StopActivity);
        assert!(life.take_messages().iter().any(gets_up));
    }

    #[test]
    fn walks_back_into_the_picture() {
        let start = noon();
        let mut life = life(None, &start);
        let now = Now::at(&(&start + 1.second()));
        stands(&mut life, 530, now);
        life.tick(now);
        let target = life.take_messages().into_iter().find_map(|m| match m {
            DaemonToStage::MoveAvatar { target, .. } => Some(target.x),
            _ => None,
        });
        assert_eq!(target, Some(480));
    }
}
