//! The user drags a window: it runs after it and hops on, or it is caught
//! between that window and another one. Only frames of windows are looked at,
//! only while the button is held or it is squeezed, and nothing is kept.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use jiff::ZonedDateTime;
use nudgeling_brain::companion::Now;
use nudgeling_desktop::{Hit, WindowInfo};
use nudgeling_protocol::{
    DaemonToStage, HorizontalDirection, Locomotion, Ride, ScreenPoint, ScreenRect, WindowId,
};
use tokio::time::Instant;

use super::{Life, STROLL_SPEED_PX, Stand, lock, middle};
use crate::noises::Noise;
use crate::perch::holds;

/// While the window rests, and while it moves.
const WAIT_TICK: Duration = Duration::from_millis(66);
const DRAG_TICK: Duration = Duration::from_millis(16);
/// All windows are listed every so many ticks.
const LIST_EVERY: u32 = 4;

/// Heights at which both windows have to be there, in percent of its own.
const WALLS: (i32, i32) = (45, 80);
/// Room between the windows in percent of its height: with less it is squeezed,
/// with more it is free again, and with this little it slips out.
const NARROW: i32 = 62;
const FREE: i32 = 72;
const CLOSED: i32 = 14;
/// So far beside the gap it may stand to be caught, in percent of its height.
const BESIDE: i32 = 20;
/// It gets out after this time at the latest, and once the button is up.
const SQUEEZED_AT_MOST: Duration = Duration::from_secs(20);
const HELD_ON: Duration = Duration::from_secs(6);

/// It takes notice of a window dragged so far and so long.
const NOTICES_PX: i32 = 80;
const NOTICES_AFTER: Duration = Duration::from_millis(400);
/// It hops on when the window rests, and gives up after a while.
const RESTS: Duration = Duration::from_millis(600);
const GIVES_UP: Duration = Duration::from_secs(12);
const STEER_EVERY: Duration = Duration::from_millis(250);
const STEER_PX: i32 = 50;
const RUN_SPEED_PX: f32 = STROLL_SPEED_PX * 2.4;
const STAYS: Duration = Duration::from_secs(120);

/// How the user drags the window.
#[derive(Debug)]
struct Drag {
    rect: ScreenRect,
    /// How far it went with its size unchanged.
    way: i32,
    since: Option<Instant>,
    moved: Instant,
}

impl Drag {
    const fn new(rect: ScreenRect, now: Instant) -> Self {
        Self {
            rect,
            way: 0,
            since: None,
            moved: now,
        }
    }

    fn step(&mut self, rect: ScreenRect, now: Instant) {
        if rect == self.rect {
            return;
        }
        let is_same_size = (rect.width, rect.height) == (self.rect.width, self.rect.height);
        if is_same_size {
            let way = (rect.x - self.rect.x).abs() + (rect.y - self.rect.y).abs();
            self.way = self.way.saturating_add(way);
            self.since.get_or_insert(now);
        }
        self.rect = rect;
        self.moved = now;
    }

    /// Far and long enough to be worth a look.
    fn is_noticed(&self, now: Instant) -> bool {
        self.way >= NOTICES_PX && self.since.is_some_and(|since| now - since >= NOTICES_AFTER)
    }
}

/// The windows on its left and on its right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Walls {
    windows: (WindowId, WindowId),
    /// The free stretch between them.
    gap: (i32, i32),
}

impl Walls {
    const fn width(&self) -> i32 {
        self.gap.1 - self.gap.0
    }
}

const fn percent(height: i32, share: i32) -> i32 {
    height * share / 100
}

/// Heights on the screen where the windows have to be.
const fn wall_heights(stand: Stand) -> (i32, i32) {
    (
        stand.at.y - percent(stand.height, WALLS.1),
        stand.at.y - percent(stand.height, WALLS.0),
    )
}

/// Does it stand between the `dragged` window and another one?
fn walls_around(windows: &[WindowInfo], dragged: WindowId, stand: Stand) -> Option<Walls> {
    let heights = wall_heights(stand);
    let beside = percent(stand.height, BESIDE);
    let wall = |side: HorizontalDirection| {
        (0..windows.len())
            .filter(|&index| holds(windows, index, side, heights))
            .map(|index| {
                let rect = windows[index].rect;
                let edge = match side {
                    HorizontalDirection::Left => rect.right(),
                    HorizontalDirection::Right => rect.x,
                };
                ((edge - stand.at.x) * side.sign(), edge, windows[index].id)
            })
            .filter(|(away, ..)| *away >= -beside)
            .min_by_key(|(away, ..)| *away)
    };
    let (_, left, on_left) = wall(HorizontalDirection::Left)?;
    let (_, right, on_right) = wall(HorizontalDirection::Right)?;
    let is_dragged = on_left != on_right && (on_left == dragged || on_right == dragged);
    (is_dragged && left <= right).then_some(Walls {
        windows: (on_left, on_right),
        gap: (left, right),
    })
}

/// It is caught.
#[derive(Debug)]
struct Squeeze {
    walls: Walls,
    stand: Stand,
    since: Instant,
    let_go: Option<Instant>,
}

impl Squeeze {
    /// Goes on with the frames of both windows as they are now; `None`: it is
    /// free again.
    fn step(
        &mut self,
        frames: (ScreenRect, ScreenRect),
        is_held: bool,
        now: Instant,
    ) -> Option<()> {
        let heights = wall_heights(self.stand);
        let is_there = |r: ScreenRect| r.y <= heights.0 && r.bottom() >= heights.1;
        self.walls.gap = (frames.0.right(), frames.1.x);
        let room = percent(self.stand.height, CLOSED)..=percent(self.stand.height, FREE);
        if is_held {
            self.let_go = None;
        } else {
            self.let_go.get_or_insert(now);
        }
        let is_over =
            now - self.since > SQUEEZED_AT_MOST || self.let_go.is_some_and(|at| now - at > HELD_ON);
        (!is_over && is_there(frames.0) && is_there(frames.1) && room.contains(&self.walls.width()))
            .then_some(())
    }
}

/// It runs after the window.
#[derive(Debug)]
struct Run {
    until: Instant,
    /// When it looks again where the window is, and where it goes.
    next: Instant,
    target: Option<i32>,
}

impl Life {
    /// The user pressed the button at `at`; maybe they drag a window now.
    pub(crate) async fn grabbed(&self, at: ScreenPoint) {
        let is_watched = self.settings().follows_windows
            && self.may_be_lively(Now::at(&ZonedDateTime::now()))
            && self.hub.connected_stages() > 0
            && !self.is_hidden();
        if !is_watched || self.watches_drag.swap(true, Ordering::Relaxed) {
            return;
        }
        let desktop = Arc::clone(&self.desktop);
        let hit = tokio::task::spawn_blocking(move || desktop.hit_at(at)).await;
        if let Ok(Ok(Hit::Window(window))) = hit {
            self.watch_drag(window).await;
        }
        self.watches_drag.store(false, Ordering::Relaxed);
    }

    async fn watch_drag(&self, window: WindowId) {
        let Ok(first) = self.desktop.window_info(window) else {
            return;
        };
        let mut drag = Drag::new(first.rect, Instant::now());
        let mut windows = Vec::new();
        let (mut squeeze, mut run): (Option<Squeeze>, Option<Run>) = (None, None);
        // Not caught again before there was room, and asked once whether it runs.
        let (mut may_catch, mut was_asked) = (true, false);
        let mut tick = 0u32;
        loop {
            let is_moving = drag.moved.elapsed() < RESTS && drag.rect != first.rect;
            tokio::time::sleep(if is_moving || squeeze.is_some() {
                DRAG_TICK
            } else {
                WAIT_TICK
            })
            .await;
            let now = Instant::now();
            let is_held = self.desktop.primary_button().unwrap_or(false);
            let frame = self.desktop.window_info(window).map(|w| w.rect);
            if let Ok(rect) = frame {
                drag.step(rect, now);
            }
            if let Some(caught) = &mut squeeze {
                if self.goes_on(caught, is_held, now) {
                    continue;
                }
                self.hub.send(DaemonToStage::SqueezeEnds);
                (squeeze, may_catch) = (None, false);
            }
            if !is_held || frame.is_err() {
                if run.is_some() && frame.is_ok() {
                    self.hops_on(window, drag.rect);
                }
                return;
            }
            if drag.rect == first.rect {
                continue;
            }
            if tick.is_multiple_of(LIST_EVERY) {
                windows = self.desktop.get_visible_windows().unwrap_or_default();
            }
            tick = tick.wrapping_add(1);
            if let Some(dragged) = windows.iter_mut().find(|w| w.id == window) {
                dragged.rect = drag.rect;
            }
            if let Some(stand) = self.may_be_squeezed() {
                let walls = walls_around(&windows, window, stand);
                let width = walls.map(|w| w.width());
                may_catch |= width.is_none_or(|w| w > percent(stand.height, FREE));
                let caught = percent(stand.height, CLOSED)..=percent(stand.height, NARROW);
                if let Some(walls) = walls.filter(|w| may_catch && caught.contains(&w.width())) {
                    run = None;
                    self.is_caught(walls);
                    squeeze = Some(Squeeze {
                        walls,
                        stand,
                        since: now,
                        let_go: None,
                    });
                    continue;
                }
            }
            if !was_asked && drag.is_noticed(now) {
                was_asked = true;
                run = self.runs_along().then_some(Run {
                    until: now + GIVES_UP,
                    next: now,
                    target: None,
                });
            }
            if let Some(running) = &mut run {
                if now >= running.until || self.lock_stage().busy || self.percher.is_sitting() {
                    run = None;
                } else if now - drag.moved >= RESTS {
                    self.hops_on(window, drag.rect);
                    run = None;
                } else if now >= running.next {
                    running.next = now + STEER_EVERY;
                    self.steers(running, drag.rect);
                }
            }
        }
    }

    /// Where it stands, if windows can catch it there now: on the floor, free or
    /// leaning against one.
    fn may_be_squeezed(&self) -> Option<Stand> {
        let stage = *self.lock_stage();
        let mut stand = stage.stand()?;
        if stage.is_busy() || self.has_visitor.load(Ordering::Relaxed) || self.is_occupied() {
            return None;
        }
        if self.percher.is_sitting() {
            // Pushed along it is quicker than its reports.
            stand.at.x = self.percher.leans_at()?;
        }
        Some(stand)
    }

    fn is_caught(&self, walls: Walls) {
        tracing::info!("two windows squeeze it");
        // It no longer leans there.
        self.percher.leave();
        let (left, right) = walls.gap;
        self.hub.send(DaemonToStage::SqueezeBetween { left, right });
        let now = Now::at(&ZonedDateTime::now());
        self.lock_initiative().attention(now.ms);
        let (ride, reaction) = {
            let mut companion = lock(&self.companion);
            (companion.ride(), companion.wedged_in(now))
        };
        if let Some(reaction) = reaction {
            self.makes(match ride {
                Ride::Enjoys => Noise::Hey,
                Ride::Clings => Noise::Gasp,
                Ride::Balances => Noise::Whoa,
            });
            self.react(reaction);
        }
    }

    /// Tells the stage how much room is left; `false`: it is free again.
    fn goes_on(&self, caught: &mut Squeeze, is_held: bool, now: Instant) -> bool {
        let is_taken = self.lock_carried().is_some_and(|at| at > caught.since);
        if is_taken || self.is_hidden() || self.hub.connected_stages() == 0 {
            return false;
        }
        let (left, right) = caught.walls.windows;
        let frame = |id| self.desktop.window_info(id).map(|w| w.rect);
        let (Ok(left), Ok(right)) = (frame(left), frame(right)) else {
            return false;
        };
        let was = caught.walls.gap;
        if caught.step((left, right), is_held, now).is_none() {
            return false;
        }
        let (left, right) = caught.walls.gap;
        if was != (left, right) {
            self.hub.send(DaemonToStage::SqueezeBetween { left, right });
        }
        true
    }

    /// Does it feel like running after the window?
    fn runs_along(&self) -> bool {
        let stage = *self.lock_stage();
        if stage.busy
            || stage.stand().is_none()
            || self.has_visitor.load(Ordering::Relaxed)
            || self.is_talking()
            || self.is_occupied()
            || self.percher.is_sitting()
            || !self.everyday.discretion().may_wander()
        {
            return false;
        }
        let now = Now::at(&ZonedDateTime::now());
        let Some(reaction) = lock(&self.companion).follows_window(now) else {
            return false;
        };
        tracing::info!("runs after a dragged window");
        self.react(reaction);
        true
    }

    fn steers(&self, run: &mut Run, window: ScreenRect) {
        let Some((ground, x)) = self.lock_stage().place() else {
            return;
        };
        let to = middle(&window).x.clamp(ground.x, ground.right());
        let from = run.target.unwrap_or(x);
        if (to - from).abs() < STEER_PX {
            return;
        }
        run.target = Some(to);
        self.hub.send(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(to, ground.bottom()),
            locomotion: Locomotion::Walk,
            speed_px_per_s: RUN_SPEED_PX,
        });
    }

    fn hops_on(&self, window: WindowId, rect: ScreenRect) {
        if self.lock_stage().busy || self.percher.is_sitting() {
            return;
        }
        if let Err(err) = self.percher.sit_near(window, middle(&rect).x, STAYS) {
            tracing::info!(%err, "cannot get onto the dragged window");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use nudgeling_brain::companion::needs::Temperament;
    use nudgeling_brain::mood::{DefaultMoodEngine, Personality};
    use nudgeling_desktop::{DesktopAdapter, MockDesktop};

    use super::super::StageView;
    use super::*;
    use crate::ipc::StageHub;

    const STAND: Stand = Stand {
        at: ScreenPoint::new(1000, 1040),
        height: 300,
    };

    fn window(id: u64, x: i32, width: i32) -> WindowInfo {
        WindowInfo {
            id: WindowId(id),
            title: String::new(),
            app_id: String::new(),
            process_id: 1,
            rect: ScreenRect::new(x, 300, width, 720),
            is_maximized: false,
            is_foreground: false,
        }
    }

    #[test]
    fn stands_between_two_windows() {
        let (left, right) = (window(1, 200, 700), window(2, 1080, 700));
        let both = [right.clone(), left.clone()];
        let walls = Walls {
            windows: (WindowId(1), WindowId(2)),
            gap: (900, 1080),
        };
        assert_eq!(walls_around(&both, WindowId(2), STAND), Some(walls));
        assert_eq!(walls_around(&both, WindowId(1), STAND), Some(walls));
        assert_eq!(walls_around(&both, WindowId(3), STAND), None, "neither");
        assert_eq!(
            walls_around(std::slice::from_ref(&left), WindowId(1), STAND),
            None
        );
        let mut high = right;
        high.rect.height = 300;
        assert_eq!(
            walls_around(&[high, left], WindowId(2), STAND),
            None,
            "ends above its head"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn is_free_again_when_there_is_room_or_none_at_all() {
        let now = Instant::now();
        let caught = || Squeeze {
            walls: Walls {
                windows: (WindowId(1), WindowId(2)),
                gap: (900, 1080),
            },
            stand: STAND,
            since: now,
            let_go: None,
        };
        let frames = |x| (window(1, 200, 700).rect, window(2, x, 700).rect);
        let mut squeeze = caught();
        assert!(squeeze.step(frames(960), true, now).is_some());
        assert_eq!(squeeze.walls.gap, (900, 960));
        assert!(squeeze.step(frames(1130), true, now).is_none(), "room");
        assert!(caught().step(frames(910), true, now).is_none(), "closed");
        let later = now + Duration::from_secs(10);
        assert!(caught().step(frames(960), true, later).is_some());
        let mut squeeze = caught();
        assert!(squeeze.step(frames(960), false, now).is_some());
        assert!(squeeze.step(frames(960), false, later).is_none(), "let go");
        let late = now + Duration::from_secs(21);
        assert!(caught().step(frames(960), true, late).is_none());
    }

    fn life_with(windows: &[WindowInfo], seed: u64) -> (Life, Arc<MockDesktop>) {
        let desktop = Arc::new(MockDesktop::new());
        for window in windows {
            desktop.insert_window(window.clone());
        }
        let companion = super::super::load_companion(None, Temperament::Playful, seed);
        let life = Life::new(
            Arc::clone(&desktop) as Arc<dyn DesktopAdapter>,
            StageHub::new(),
            Arc::new(Mutex::new(DefaultMoodEngine::new(
                Personality::default(),
                1,
            ))),
            None,
            Arc::default(),
            companion,
        );
        life.hub.has_stage_for_test();
        let screen = ScreenRect::new(0, 0, 1920, 1080);
        life.percher.stage_connected(screen, vec![]);
        *life.lock_stage() = StageView::at(screen, 1000, false);
        (life, desktop)
    }

    #[tokio::test(start_paused = true)]
    async fn is_caught_while_the_user_drags_and_free_afterwards() {
        let (life, desktop) = life_with(&[window(1, 200, 700), window(2, 1200, 700)], 3);
        let mut stage = life.hub.subscribe_commands();
        desktop.hold_primary_button(true);
        let watcher = life.clone();
        let watch = tokio::spawn(async move { watcher.watch_drag(WindowId(2)).await });
        for x in (960..1200).rev().step_by(10) {
            let to = ScreenPoint::new(x, 300);
            desktop.set_window_position(WindowId(2), to).expect("move");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        desktop.hold_primary_button(false);
        watch.await.expect("ends by itself");
        let told: Vec<_> = std::iter::from_fn(|| stage.try_recv().ok()).collect();
        let gaps: Vec<i32> = told
            .iter()
            .filter_map(|m| match m {
                DaemonToStage::SqueezeBetween { left, right } => Some(right - left),
                _ => None,
            })
            .collect();
        assert!(
            gaps.len() > 5 && gaps.is_sorted_by(|a, b| a > b),
            "{gaps:?}"
        );
        assert!(gaps[0] <= 186 && gaps.last().is_some_and(|gap| *gap < 80));
        let ends = |m: &&DaemonToStage| **m == DaemonToStage::SqueezeEnds;
        assert_eq!(told.iter().filter(ends).count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn hops_onto_the_dragged_window_once_it_rests() {
        let mut dragged = window(2, 300, 700);
        dragged.rect.height = 300;
        let mut hops = 0;
        for seed in 1..=40 {
            let (life, desktop) = life_with(&[dragged.clone()], seed);
            let mut stage = life.hub.subscribe_commands();
            desktop.hold_primary_button(true);
            let watcher = life.clone();
            let watch = tokio::spawn(async move { watcher.watch_drag(WindowId(2)).await });
            for x in (300..900).step_by(10) {
                let to = ScreenPoint::new(x, 300);
                desktop.set_window_position(WindowId(2), to).expect("move");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            // The button is still down.
            let sits = life.percher.is_on(WindowId(2));
            watch.abort();
            hops += usize::from(sits);
            let told: Vec<_> = std::iter::from_fn(|| stage.try_recv().ok()).collect();
            let runs = |m: &DaemonToStage| matches!(m, DaemonToStage::MoveAvatar { .. });
            assert_eq!(told.iter().any(runs), sits, "{told:?}");
        }
        assert!((5..40).contains(&hops), "not always: {hops}");
    }

    #[tokio::test(start_paused = true)]
    async fn notices_a_window_that_is_moved_but_not_resized() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut drag = Drag::new(ScreenRect::new(0, 0, 400, 300), start);
        drag.step(ScreenRect::new(0, 0, 700, 300), after(100));
        assert!(!drag.is_noticed(after(900)), "resized");
        drag.step(ScreenRect::new(50, 40, 700, 300), after(1000));
        assert!(!drag.is_noticed(after(1100)), "just now");
        assert!(drag.is_noticed(after(1400)));
    }
}
