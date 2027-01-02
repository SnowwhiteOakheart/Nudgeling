//! Playing without a menu, and pranks: it comes when the user knocks on the
//! desktop, runs after the pointer, steps in front of a window and swaps icons.
//! Whatever it moves is noted first and can always be put back; no file and no
//! program is ever touched.

use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use nudgeling_brain::companion::Now;
use nudgeling_brain::companion::play::{Prank, Tease};
use nudgeling_desktop::{DesktopAdapter, DesktopIcon, Hit, WindowInfo};
use nudgeling_protocol::{
    ChaseState, DaemonToStage, Gesture, Locomotion, LookTarget, Loss, ScreenPoint, ScreenRect,
    Shake, WindowId,
};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::{ICON_SIDE, Life, STROLL_SPEED_PX, lock, middle, pick_icon};
use crate::noises::Noise;

/// Where the icons it moved were. Kept until they are back.
const KEY: &str = "moved_icons";
/// Then it tidies up by itself.
const TIDIES_AFTER: Duration = Duration::from_secs(20 * 60);
/// A click is that short, and the pointer rests meanwhile.
const KNOCK_WITHIN: Duration = Duration::from_millis(400);
const KNOCK_STILL_PX: i32 = 6;
/// The title bar of a window, below its upper edge, and the buttons at its end.
const TITLE_PX: i32 = 40;
const BUTTONS_PX: i32 = 150;
/// Below an icon there is its name.
const NAME_PX: i32 = 44;
const CHASES_S: u8 = 9;
/// So long it waits for a gap in the talk to say that the firefly is too high.
const COMPLAINS_WITHIN: Duration = Duration::from_secs(6);
/// It reaches a pointer up to this share of its height.
const REACHES: f32 = 1.1;

/// An icon it moved.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Moved {
    id: String,
    from: ScreenPoint,
    to: ScreenPoint,
}

impl std::fmt::Debug for Moved {
    /// Never the key, it can contain a path.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} -> {:?}", self.from, self.to)
    }
}

/// What it moved, and when.
#[derive(Debug, Default)]
pub(super) struct Untidy {
    icons: Vec<Moved>,
    since: Option<Instant>,
}

/// Tells a short click from everything else one does with the button.
#[derive(Debug, Default)]
pub(crate) struct Knock {
    down: Option<(Instant, ScreenPoint)>,
}

impl Knock {
    /// Where the user clicked, once the button is up again.
    pub(crate) fn hears(
        &mut self,
        now: Instant,
        is_down: bool,
        at: ScreenPoint,
    ) -> Option<ScreenPoint> {
        if is_down {
            self.down.get_or_insert((now, at));
            return None;
        }
        let (since, first) = self.down.take()?;
        let is_still = (at.x - first.x).abs().max((at.y - first.y).abs()) <= KNOCK_STILL_PX;
        (is_still && now - since <= KNOCK_WITHIN).then_some(first)
    }
}

/// Where the user knocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    /// On the free desktop.
    Desktop,
    /// On the title bar of a window.
    Title(WindowId),
}

fn is_in(rect: &ScreenRect, at: ScreenPoint) -> bool {
    (rect.x..rect.right()).contains(&at.x) && (rect.y..rect.bottom()).contains(&at.y)
}

/// `at` is on the title bar of the window `id`, and not on its buttons.
fn is_title(windows: &[WindowInfo], id: WindowId, at: ScreenPoint) -> bool {
    windows.iter().any(|w| {
        w.id == id
            && !w.is_maximized
            && (0..TITLE_PX).contains(&(at.y - w.rect.y))
            && at.x < w.rect.right() - BUTTONS_PX
    })
}

/// Where the user clicked, if that is meant for it. People click title bars all
/// day, to move or enlarge a window: there it only counts if it `calls`.
fn spot_at(desktop: &dyn DesktopAdapter, at: ScreenPoint, calls: bool) -> Option<Spot> {
    let hit = desktop.hit_at(at).ok()?;
    if hit == Hit::Desktop {
        let icons = desktop.desktop_icons().unwrap_or_default();
        let is_icon = icons.iter().any(|icon| {
            let r = icon.rect;
            let grown = ScreenRect::new(
                r.x - NAME_PX / 2,
                r.y,
                r.width + NAME_PX,
                r.height + NAME_PX,
            );
            is_in(&grown, at)
        });
        return (!is_icon).then_some(Spot::Desktop);
    }
    if !calls {
        return None;
    }
    let windows = desktop.get_visible_windows().ok()?;
    match hit {
        Hit::Window(id) if is_title(&windows, id, at) => Some(Spot::Title(id)),
        _ => None,
    }
}

/// Two icons in sight that change places; `None` if there are no two.
fn swap(icons: &[DesktopIcon], windows: &[WindowInfo], rolls: (f32, f32)) -> Option<[Moved; 2]> {
    let first = pick_icon(icons, windows, rolls.0)?;
    let others: Vec<DesktopIcon> = icons
        .iter()
        .filter(|icon| icon.id != first.id)
        .cloned()
        .collect();
    let second = pick_icon(&others, windows, rolls.1)?;
    let moved = |icon: &DesktopIcon, to: &DesktopIcon| Moved {
        id: icon.id.clone(),
        from: icon.rect.origin(),
        to: to.rect.origin(),
    };
    Some([moved(first, second), moved(second, first)])
}

/// What is somewhere else than before, wherever the desktop put it.
fn differences(before: &[DesktopIcon], after: &[DesktopIcon]) -> Vec<Moved> {
    before
        .iter()
        .filter_map(|old| {
            let new = after.iter().find(|icon| icon.id == old.id)?;
            let (from, to) = (old.rect.origin(), new.rect.origin());
            (from != to).then(|| Moved {
                id: old.id.clone(),
                from,
                to,
            })
        })
        .collect()
}

/// Which of the `moved` icons go back to where they were: those the user has
/// not moved since.
fn going_back(moved: &[Moved], icons: &[DesktopIcon]) -> Vec<(String, ScreenPoint)> {
    moved
        .iter()
        .filter(|m| {
            icons.iter().any(|icon| {
                let near = icon.rect.width.max(16);
                let at = icon.rect.origin();
                icon.id == m.id && (at.x - m.to.x).abs().max((at.y - m.to.y).abs()) < near
            })
        })
        .map(|m| (m.id.clone(), m.from))
        .collect()
}

impl Life {
    /// The user shakes the window it sits on.
    pub(crate) fn shaken(&self, how: Shake) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        self.makes(if how == Shake::ThrownOff {
            Noise::Oof
        } else {
            Noise::Whoa
        });
        let reaction = lock(&self.companion).shaken(now, how);
        self.react(reaction);
    }

    /// Its window was taken away from it.
    pub(crate) fn support_lost(&self, how: Loss) {
        self.percher.fell_from_ladder();
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        self.makes(if how == Loss::Fell {
            Noise::Oof
        } else {
            Noise::Whoa
        });
        let reaction = lock(&self.companion).support_lost(now, how);
        self.react(reaction);
    }

    pub(super) fn is_occupied(&self) -> bool {
        self.pastimes.doing().is_some() || self.acts_charades()
    }

    /// The pointer is waved in front of its nose.
    pub(crate) fn waved_at(&self) {
        let now = Now::at(&ZonedDateTime::now());
        if self.lock_stage().busy || self.is_talking() || self.is_occupied() {
            return;
        }
        if !self.settings().lively || !self.everyday.discretion().may_wander() {
            return;
        }
        let tease = {
            let mut companion = lock(&self.companion);
            let tired = companion.need_bars().rest > 85 || self.percher.is_sitting();
            companion.waved_at(now, tired)
        };
        let Some((tease, reaction)) = tease else {
            return;
        };
        self.lock_initiative().attention(now.ms);
        self.react(reaction);
        self.hub.send(match tease {
            Tease::Chases => DaemonToStage::ChasePointer {
                seconds: CHASES_S,
                swats: false,
                firefly: false,
            },
            Tease::Swats => DaemonToStage::PlayGesture {
                gesture: Gesture::PushAway,
            },
        });
    }

    /// How a chase after the pointer goes or ended.
    pub(crate) fn chased(&self, state: ChaseState) {
        let now = Now::at(&ZonedDateTime::now());
        if state == ChaseState::TooHigh {
            self.lock_initiative().attention(now.ms);
            self.complains_too_high();
            return;
        }
        self.reaches.store(false, Ordering::Relaxed);
        let was_prank =
            std::mem::take(&mut *self.swats.lock().unwrap_or_else(PoisonError::into_inner));
        let caught = state == ChaseState::Caught;
        if was_prank {
            if caught {
                self.did_prank(Prank::Pointer);
            }
            return;
        }
        self.lock_initiative().attention(now.ms);
        let reaction = lock(&self.companion).chased(now, caught);
        self.react(reaction);
    }

    /// The firefly is too high. It may still be talking, for example about the
    /// game that just began: then it says so afterwards, unless the chase is over.
    fn complains_too_high(&self) {
        if self.reaches.swap(true, Ordering::Relaxed) {
            return;
        }
        let life = self.clone();
        tokio::spawn(async move {
            let since = Instant::now();
            while life.is_talking() && since.elapsed() < COMPLAINS_WITHIN {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if life.reaches.swap(false, Ordering::Relaxed) {
                let now = Now::at(&ZonedDateTime::now());
                let reaction = lock(&life.companion).reaches_in_vain(now);
                life.react(reaction);
            }
        });
    }

    /// They clicked along to the music, or it heard none (`beats` = 0).
    pub(crate) fn rhythm_over(&self, hits: u8, beats: u8) {
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let hears = self.settings().dances_along;
        let reaction = lock(&self.companion).rhythm_over(now, hits, beats, hears);
        self.react(reaction);
    }

    /// The user clicked somewhere beside it. On a free spot of the desktop it
    /// comes to look, on the title bar of a window only if the click `calls`
    /// it: with Ctrl held.
    pub(crate) async fn knocked(&self, at: ScreenPoint, calls: bool) {
        let now = Now::at(&ZonedDateTime::now());
        let stage = *self.lock_stage();
        if self.hub.connected_stages() == 0
            || stage.busy
            || self.is_hidden()
            || self.is_talking()
            || self.is_occupied()
            || !self.may_be_lively(now)
            || !self.everyday.discretion().may_wander()
        {
            return;
        }
        let Some((ground, x)) = stage.place() else {
            return;
        };
        if !is_in(&ground, at) {
            return;
        }
        let desktop = Arc::clone(&self.desktop);
        let spot = tokio::task::spawn_blocking(move || spot_at(desktop.as_ref(), at, calls));
        let Some(spot) = spot.await.ok().flatten() else {
            return;
        };
        if matches!(spot, Spot::Title(window) if self.percher.is_on(window)) {
            // The user works with the window it sits on.
            return;
        }
        let Some(reaction) = lock(&self.companion).beckoned(now) else {
            return;
        };
        tracing::info!(?spot, "somebody knocked, it comes to look");
        self.lock_initiative().attention(now.ms);
        self.glance(LookTarget::Screen { point: at }, Duration::from_secs(4));
        self.react(reaction);
        if let Spot::Title(window) = spot {
            let stay = Duration::from_secs(120);
            match self.percher.sit_near(window, at.x, stay) {
                Ok(_) => return,
                Err(err) => tracing::info!(%err, "cannot get onto that window"),
            }
        }
        if self.percher.is_sitting() {
            self.percher.leave();
        }
        if (at.x - x).abs() > 60 {
            self.walks_to(at);
        }
    }

    fn walks_to(&self, target: ScreenPoint) {
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target,
            locomotion: Locomotion::Walk,
            speed_px_per_s: STROLL_SPEED_PX * 1.5,
        });
    }

    // --- Pranks -----------------------------------------------------------------

    /// Why it must not play a prank right now.
    pub(crate) fn may_prank(&self) -> Result<(), &'static str> {
        let held = self.everyday.discretion();
        if !self.settings().mischief {
            Err("the user has not allowed pranks in the settings")
        } else if !self.may_be_lively(Now::at(&ZonedDateTime::now()))
            || !held.may_wander()
            || !held.may_speak()
            || held.public
            || self.desktop.is_fullscreen_active().unwrap_or(true)
        {
            Err("this is no time for pranks")
        } else if self.lock_stage().busy || self.acts_charades() || self.hub.connected_stages() == 0
        {
            Err("busy with something else")
        } else {
            Ok(())
        }
    }

    /// Plays a prank.
    ///
    /// # Errors
    /// Why it does not.
    pub(crate) async fn prank(&self, prank: Prank) -> Result<(), &'static str> {
        self.may_prank()?;
        match prank {
            Prank::Pointer => self.goes_for_pointer(),
            Prank::Front => self.steps_in_front(),
            Prank::Icons => self.swaps_icons().await,
        }
    }

    fn goes_for_pointer(&self) -> Result<(), &'static str> {
        let stage = *self.lock_stage();
        let (ground, _) = stage.place().ok_or("no stage")?;
        let stand = stage.stand.ok_or("no stage")?;
        let at = self.desktop.get_cursor_position();
        let at = at.map_err(|_| "you cannot see the mouse pointer")?;
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let reach = (stand.height as f32 * REACHES) as i32;
        if !is_in(&ground, at) || at.y < stand.at.y - reach || self.percher.is_sitting() {
            return Err("the mouse pointer is out of your reach");
        }
        if self.desktop.primary_button().unwrap_or(false) {
            return Err("the user is using the mouse");
        }
        *self.swats.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.hub.send(DaemonToStage::ChasePointer {
            seconds: CHASES_S,
            swats: true,
            firefly: false,
        });
        Ok(())
    }

    fn steps_in_front(&self) -> Result<(), &'static str> {
        let stage = *self.lock_stage();
        let (ground, x) = stage.place().ok_or("no stage")?;
        let windows = self.desktop.get_visible_windows().unwrap_or_default();
        let window = windows
            .iter()
            .find(|w| w.is_foreground)
            .ok_or("there is no window in use")?;
        let at = middle(&window.rect);
        if !(ground.x..ground.right()).contains(&at.x) {
            return Err("that window is on another monitor");
        }
        if self.percher.is_sitting() {
            self.percher.leave();
        }
        self.walks_to(at);
        #[allow(clippy::cast_precision_loss)]
        let way = Duration::from_secs_f32((at.x - x).abs() as f32 / (STROLL_SPEED_PX * 1.5));
        let life = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(way.min(Duration::from_secs(20)) + Duration::from_millis(500)).await;
            if life.lock_stage().busy || life.is_talking() {
                return;
            }
            life.glance(LookTarget::User, Duration::from_secs(6));
            life.did_prank(Prank::Front);
            life.hub.send(DaemonToStage::PlayGesture {
                gesture: Gesture::Jump,
            });
        });
        Ok(())
    }

    /// It did it, and shows how proud it is of that.
    fn did_prank(&self, prank: Prank) {
        tracing::info!(?prank, "played a prank");
        self.makes(Noise::Giggle);
        let reaction = lock(&self.companion).pranked(Now::at(&ZonedDateTime::now()), prank);
        self.react(reaction);
    }

    async fn swaps_icons(&self) -> Result<(), &'static str> {
        const NONE: &str = "there are no two icons in sight that can be moved";
        if !self.lock_untidy().icons.is_empty() {
            return Err("you moved some already");
        }
        let stage = *self.lock_stage();
        let (ground, x) = stage.place().ok_or("no stage")?;
        if self.percher.is_sitting() {
            return Err("busy with something else");
        }
        let rolls = lock(&self.companion).rolls();
        let desktop = Arc::clone(&self.desktop);
        let found = tokio::task::spawn_blocking(move || {
            let windows = desktop.get_visible_windows().ok()?;
            let mut icons = desktop.desktop_icons().ok()?;
            let all = icons.clone();
            icons.retain(|i| (ground.x..ground.right()).contains(&middle(&i.rect).x));
            let pair = swap(&icons, &windows, rolls)?;
            let first = icons.iter().find(|icon| icon.id == pair[0].id)?;
            let picture = desktop.icon_picture(first, ICON_SIDE).ok().flatten();
            Some((pair, middle(&first.rect), picture, all))
        });
        let (pair, at, picture, before) = found.await.ok().flatten().ok_or(NONE)?;
        // Noted before anything moves: whatever happens, it knows the way back.
        self.notes_moved(pair.to_vec()).await?;
        self.walks_to(at);
        #[allow(clippy::cast_precision_loss)]
        let way = Duration::from_secs_f32((at.x - x).abs() as f32 / (STROLL_SPEED_PX * 1.5));
        let life = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(way.min(Duration::from_secs(20)) + Duration::from_millis(400)).await;
            let gives_up = life.lock_stage().busy || life.may_prank().is_err();
            if !gives_up {
                if let Some(picture) = picture {
                    life.hub.send(DaemonToStage::PlayWithIcon {
                        side: picture.side,
                        pixels: picture.pixels,
                        at,
                        bin: None,
                    });
                }
                tokio::time::sleep(Duration::from_millis(2500)).await;
            }
            let places = pair.iter().map(|m| (m.id.clone(), m.to)).collect();
            if gives_up || !life.places(places).await {
                let _ = life.notes_moved(Vec::new()).await;
                return;
            }
            // A grid may have put them, or their neighbours, a little beside.
            tokio::time::sleep(Duration::from_millis(400)).await;
            if let Some(icons) = life.icons().await {
                let _ = life.notes_moved(differences(&before, &icons)).await;
            }
            life.did_prank(Prank::Icons);
        });
        Ok(())
    }

    fn lock_untidy(&self) -> MutexGuard<'_, Untidy> {
        self.untidy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn icons(&self) -> Option<Vec<DesktopIcon>> {
        let desktop = Arc::clone(&self.desktop);
        let icons = tokio::task::spawn_blocking(move || desktop.desktop_icons()).await;
        icons.ok()?.ok().filter(|icons| !icons.is_empty())
    }

    /// Moves icons on the desktop; `false` if that does not work here.
    async fn places(&self, places: Vec<(String, ScreenPoint)>) -> bool {
        let desktop = Arc::clone(&self.desktop);
        let moved = tokio::task::spawn_blocking(move || desktop.place_icons(&places)).await;
        match moved {
            Ok(Ok(())) => true,
            Ok(Err(err)) => {
                tracing::info!(%err, "icons stay where they are");
                false
            }
            Err(_) => false,
        }
    }

    async fn notes_moved(&self, icons: Vec<Moved>) -> Result<(), &'static str> {
        const FAILED: &str = "you could not remember where they were";
        let json = serde_json::to_string(&icons).map_err(|_| FAILED)?;
        if let Some(memory) = self.memory.clone() {
            tokio::task::spawn_blocking(move || memory.set_fact(KEY, &json))
                .await
                .map_err(|_| FAILED)?
                .map_err(|_| FAILED)?;
        }
        *self.lock_untidy() = Untidy {
            since: (!icons.is_empty()).then(Instant::now),
            icons,
        };
        Ok(())
    }

    /// Finds out what it left behind when the program ended the last time, and
    /// tidies up.
    pub(super) async fn tidies_up_at_start(&self) {
        let Some(memory) = self.memory.clone() else {
            return;
        };
        let stored = tokio::task::spawn_blocking(move || memory.get_fact(KEY)).await;
        let Ok(Ok(Some(json))) = stored else { return };
        let icons: Vec<Moved> = serde_json::from_str(&json).unwrap_or_default();
        if !icons.is_empty() {
            // Without a desktop yet it tries again after a while.
            *self.lock_untidy() = Untidy {
                icons,
                since: Some(Instant::now()),
            };
            self.puts_icons_back().await;
        }
    }

    /// Puts the icons back that it moved, except those the user moved since.
    /// `false` if there were none.
    pub(crate) async fn puts_icons_back(&self) -> bool {
        let moved = self.lock_untidy().icons.clone();
        if moved.is_empty() {
            return false;
        }
        let Some(icons) = self.icons().await else {
            // Without an Explorer, for example. It tries again later.
            return false;
        };
        let places = going_back(&moved, &icons);
        if !places.is_empty() && !self.places(places).await {
            return false;
        }
        tracing::info!("the icons are back in their places");
        self.notes_moved(Vec::new()).await.is_ok()
    }

    /// Now and then: tidies up if it wants to, or if it is time.
    pub(super) async fn tidies(&self) {
        let wants = lock(&self.companion).take_puts_back();
        let is_due = self
            .lock_untidy()
            .since
            .is_some_and(|since| since.elapsed() >= TIDIES_AFTER);
        if wants || is_due || (!self.settings().mischief && !self.lock_untidy().icons.is_empty()) {
            self.puts_icons_back().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(id: &str, x: i32) -> DesktopIcon {
        DesktopIcon {
            id: id.into(),
            name: id.into(),
            rect: ScreenRect::new(x, 10, 48, 48),
            is_recycle_bin: id == "bin",
        }
    }

    #[test]
    fn a_knock_is_a_short_click_in_one_place() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let at = ScreenPoint::new(5, 5);
        let mut knock = Knock::default();
        assert_eq!(knock.hears(after(0), false, at), None);
        assert_eq!(knock.hears(after(60), true, at), None);
        assert_eq!(knock.hears(after(120), false, at), Some(at));
        assert_eq!(knock.hears(after(180), false, at), None, "once");
        knock.hears(after(200), true, at);
        assert_eq!(knock.hears(after(900), false, at), None, "held");
        knock.hears(after(1000), true, at);
        let far = ScreenPoint::new(60, 5);
        assert_eq!(knock.hears(after(1060), false, far), None, "dragged");
    }

    #[test]
    fn knows_the_title_bar_of_a_window() {
        let window = WindowInfo {
            id: WindowId(1),
            title: String::new(),
            app_id: String::new(),
            process_id: 1,
            rect: ScreenRect::new(0, 100, 400, 300),
            is_maximized: false,
            is_foreground: false,
        };
        let is = |x, y| {
            is_title(
                std::slice::from_ref(&window),
                WindowId(1),
                ScreenPoint::new(x, y),
            )
        };
        assert!(is(9, 100) && is(9, 130) && !is(9, 99) && !is(9, 150));
        assert!(is(240, 110) && !is(380, 110), "its buttons");
        let filling = WindowInfo {
            is_maximized: true,
            ..window.clone()
        };
        assert!(!is_title(&[filling], WindowId(1), ScreenPoint::new(9, 101)));
        assert!(!is_title(&[window], WindowId(2), ScreenPoint::new(9, 101)));
    }

    #[test]
    fn comes_onto_a_window_only_when_called() {
        let desktop = nudgeling_desktop::MockDesktop::new();
        desktop.insert_window(WindowInfo {
            id: WindowId(1),
            title: String::new(),
            app_id: String::new(),
            process_id: 1,
            rect: ScreenRect::new(0, 100, 400, 300),
            is_maximized: false,
            is_foreground: true,
        });
        let title = ScreenPoint::new(9, 110);
        assert_eq!(spot_at(&desktop, title, false), None, "the user works");
        let called = spot_at(&desktop, title, true);
        assert_eq!(called, Some(Spot::Title(WindowId(1))));
        let inside = ScreenPoint::new(9, 300);
        assert_eq!(spot_at(&desktop, inside, true), None);
        let free = ScreenPoint::new(900, 900);
        assert_eq!(spot_at(&desktop, free, false), Some(Spot::Desktop));
    }

    #[test]
    fn swaps_two_and_finds_the_way_back() {
        let icons = [icon("a", 0), icon("bin", 100), icon("b", 200)];
        let pair = swap(&icons, &[], (0.0, 0.0)).expect("two icons");
        assert_eq!(pair[0].to, ScreenPoint::new(200, 10));
        assert_eq!(pair[1].to, ScreenPoint::new(0, 10));
        assert!(
            swap(&icons[..2], &[], (0.0, 0.0)).is_none(),
            "never the bin"
        );

        let now = [icon("a", 210), icon("bin", 100), icon("b", 0)];
        let really = differences(&icons, &now);
        assert_eq!(really.len(), 2);
        assert_eq!(really[0].to.x, 210);
        let now = [icon("a", 200), icon("bin", 100), icon("b", 0)];
        let back = going_back(&pair, &now);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], ("a".to_owned(), ScreenPoint::new(0, 10)));
        // The user put one somewhere else meanwhile: that one stays.
        let now = [icon("a", 700), icon("b", 0)];
        assert_eq!(
            going_back(&pair, &now),
            [("b".to_owned(), ScreenPoint::new(200, 10))]
        );
    }
}
