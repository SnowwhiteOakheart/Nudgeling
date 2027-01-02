//! Hide and seek: the figure announces it, vanishes and peeks out at a side of
//! the desktop, or over the edge of a window the daemon has found meanwhile. A click finds it; after a while it comes out by itself. The
//! daemon hears about it (`hide_and_seek`) and finds the words.

use glam::{Vec2, vec2};
use nudgeling_figure::Gesture;
use nudgeling_protocol::{HideState, Locomotion, ScreenRect, StageToDaemon, WindowId};

use crate::controller::Controller;
use crate::geom::Rng;
use crate::layout::{Layout, Side};

/// Sitting somewhere, it first comes down.
const PATIENCE_S: f32 = 6.0;
const COUNT_S: f32 = 3.5;
const VANISH_S: f32 = 1.2;
/// Peeks out for the first time after this long, then this often ...
const FIRST_PEEK_S: f32 = 6.0;
const PEEK_S: f32 = 11.0;
/// ... for so long, and slips out and back this fast.
const PEEKS_FOR_S: f32 = 3.2;
const SLIPS_S: f32 = 0.45;
/// Comes out by itself after this long.
const HIDE_S: f32 = 45.0;
/// Hidden it is outside of the monitor with all of it, wings too, and a little
/// further. While it peeks out, so much of its half width is outside.
const FURTHER: f32 = 1.05;
const PEEKS: f32 = 0.4;
const COME_OUT_PX: f32 = 160.0;
const COME_OUT_SPEED: f32 = 260.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Off,
    Counting,
    Vanished,
    Hidden,
}

/// A window to hide behind, and the point of its edge.
#[derive(Debug, Clone, Copy)]
struct Cover {
    window: WindowId,
    rect: ScreenRect,
    spot: Vec2,
}

/// A side of the desktop: monitor and side.
type Place = (usize, Side);

#[derive(Debug, Default)]
pub struct HideAndSeek {
    phase: Phase,
    time: f32,
    /// Waits this much longer until the figure is free to play.
    patience: f32,
    next_peek: f32,
    /// So far (px) its middle is outside when it is hidden, and when it peeks.
    outside: (f32, f32),
    place: Option<Place>,
    cover: Option<Cover>,
    rng: Rng,
}

impl HideAndSeek {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.phase != Phase::Off
    }

    pub fn start(&mut self, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        if self.is_playing() {
            return;
        }
        if !c.is_free() {
            c.leave_seat();
            self.patience = PATIENCE_S;
            return;
        }
        self.patience = 0.0;
        self.cover = None;
        c.stop_gesture();
        c.stop_moving();
        self.enter(Phase::Counting);
        out.push(StageToDaemon::HideAndSeek {
            state: HideState::Counting,
        });
    }

    /// A window it may hide behind, or that window has moved; `false` if it is
    /// not for this game.
    pub fn covers(
        &mut self,
        window: WindowId,
        rect: ScreenRect,
        spot: Vec2,
        c: &mut Controller,
    ) -> bool {
        match self.phase {
            Phase::Counting | Phase::Vanished => {
                self.cover = Some(Cover { window, rect, spot });
                true
            }
            Phase::Hidden if c.is_hiding() => {
                c.peek_over(window, rect, spot);
                true
            }
            _ => false,
        }
    }

    /// The window is gone, or something is before it.
    pub fn loses_cover(&mut self) {
        self.cover = None;
    }

    /// The user clicked it.
    pub fn find(&mut self, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        if self.phase == Phase::Hidden {
            self.come_out(c);
            out.push(StageToDaemon::HideAndSeek {
                state: HideState::Found,
            });
        }
    }

    /// Something more important came up: back to where it can be seen.
    pub fn cancel(&mut self, c: &mut Controller) {
        if self.phase == Phase::Hidden {
            self.come_out(c);
        }
        if self.is_playing() {
            // Not without a game: a visitor behind its door stays out of sight.
            c.visible = true;
        }
        self.phase = Phase::Off;
        self.patience = 0.0;
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller, out: &mut Vec<StageToDaemon>) {
        if self.patience > 0.0 {
            self.patience -= delta;
            if c.is_free() {
                self.start(c, out);
            }
        }
        self.time += delta;
        match self.phase {
            Phase::Counting if self.time >= COUNT_S => {
                c.visible = false;
                self.enter(Phase::Vanished);
            }
            Phase::Vanished if self.time >= VANISH_S => self.slip_in(c),
            // The window is gone: everybody sees it.
            Phase::Hidden if self.place.is_none() && !c.is_hiding() => {
                self.phase = Phase::Off;
                out.push(StageToDaemon::HideAndSeek {
                    state: HideState::Found,
                });
            }
            Phase::Hidden if self.time >= HIDE_S => {
                self.come_out(c);
                out.push(StageToDaemon::HideAndSeek {
                    state: HideState::NotFound,
                });
            }
            Phase::Hidden if !c.is_hiding() => self.peeks_out(c),
            _ => {}
        }
    }

    fn slip_in(&mut self, c: &mut Controller) {
        c.stop_gesture();
        if let Some(Cover { window, rect, spot }) = self.cover.take() {
            c.hide_at(window, rect, spot);
            if c.is_hiding() {
                self.place = None;
                c.visible = true;
                self.enter(Phase::Hidden);
                return;
            }
        }
        let layout = &c.space.layout;
        let own = c.stays_on_monitor.then(|| layout.index_at(c.anchor));
        let mut free = places(layout, own);
        if free.len() > 1 {
            free.retain(|place| Some(*place) != self.place);
        }
        let place = free[self.rng.pick(free.len())];
        self.slips_to(place, c);
    }

    /// Is at the side of the desktop at once, all of it outside.
    fn slips_to(&mut self, place: Place, c: &mut Controller) {
        self.place = Some(place);
        let bounds = c.screen_bounds();
        // It is not the same to the left and to the right.
        let inwards = match place.1 {
            Side::Left => bounds.right() as f32 - c.anchor.x,
            Side::Right => c.anchor.x - bounds.x as f32,
        };
        self.outside = (inwards * FURTHER, bounds.width as f32 * 0.5 * PEEKS);
        c.teleport(spot(&c.space.layout, place, self.outside.0));
        // Following it slowly, the camera would show its side for a moment.
        c.space.aim(c.anchor, None);
        c.visible = true;
        self.next_peek = FIRST_PEEK_S;
        self.enter(Phase::Hidden);
    }

    /// At the side of the desktop it peeks out now and then and giggles.
    fn peeks_out(&mut self, c: &mut Controller) {
        let Some(place) = self.place else {
            return;
        };
        let since = self.time - self.next_peek;
        if since < 0.0 {
            return;
        }
        if c.gesture().is_none() && since < SLIPS_S {
            c.play(Gesture::Nuzzle);
        }
        let is_back = since >= PEEKS_FOR_S;
        let out = (since / SLIPS_S)
            .min((PEEKS_FOR_S - since) / SLIPS_S)
            .clamp(0.0, 1.0);
        let out = out * out * (3.0 - 2.0 * out);
        let (hidden, peeks) = self.outside;
        let outside = hidden + (peeks - hidden) * out;
        c.teleport(spot(&c.space.layout, place, outside));
        if is_back {
            self.next_peek += PEEK_S;
        }
    }

    fn come_out(&mut self, c: &mut Controller) {
        self.phase = Phase::Off;
        if c.is_hiding() {
            c.stop_hiding();
            return;
        }
        c.stop_gesture();
        let side = self.place.map_or(0.0, |(_, side)| side.sign());
        c.move_to(
            c.anchor - vec2(side * COME_OUT_PX, 0.0),
            Locomotion::Walk,
            COME_OUT_SPEED,
        );
    }
}

/// Sides of the desktop where nothing follows. Never empty: the outermost
/// monitors have one each. Only those of `own`, unless it lies in the middle.
fn places(layout: &Layout, own: Option<usize>) -> Vec<Place> {
    let all = (0..layout.screens().len()).flat_map(|i| Side::BOTH.map(|side| (i, side)));
    let all: Vec<Place> = all
        .filter(|(i, side)| layout.neighbour(*i, *side).is_none())
        .collect();
    let near: Vec<Place> = all
        .iter()
        .copied()
        .filter(|(i, _)| own == Some(*i))
        .collect();
    if near.is_empty() { all } else { near }
}

/// Feet of a figure that stands `outside` pixels beyond `place`.
fn spot(layout: &Layout, (index, side): Place, outside: f32) -> Vec2 {
    let screen = layout.screens()[index];
    let edge = match side {
        Side::Left => screen.rect.x,
        Side::Right => screen.rect.right(),
    };
    vec2(edge as f32 + side.sign() * outside, screen.floor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::test_rig::{controller, run, two_screens};

    fn told(out: &[StageToDaemon]) -> Vec<HideState> {
        out.iter()
            .filter_map(|m| match m {
                StageToDaemon::HideAndSeek { state } => Some(*state),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn hides_only_where_no_monitor_follows() {
        let layout = two_screens();
        assert_eq!(places(&layout, None), [(0, Side::Right), (1, Side::Left)]);
        assert_eq!(places(&layout, Some(1)), [(1, Side::Left)], "stays there");
        assert_eq!(spot(&layout, (0, Side::Right), 20.0), vec2(2580.0, 1540.0));
        assert_eq!(spot(&layout, (1, Side::Left), 20.0), vec2(-2420.0, 1290.0));
    }

    #[test]
    fn hides_behind_a_window() {
        let (mut c, mut game, mut out) = (controller(), HideAndSeek::default(), Vec::new());
        let rect = ScreenRect::new(1000, 900, 900, 700);
        let (window, spot) = (WindowId(7), vec2(1400.0, 900.0));
        let hide = |c: &mut Controller, game: &mut HideAndSeek, out: &mut Vec<_>| {
            game.start(c, out);
            assert!(game.covers(window, rect, spot, c));
            assert!(!c.is_seat_bound(), "counts first");
            game.update(COUNT_S, c, out);
            game.update(VANISH_S, c, out);
            assert!(c.visible && c.is_hiding() && c.holds_on_behind());
        };
        assert!(!game.covers(window, rect, spot, &mut c), "no game");
        hide(&mut c, &mut game, &mut out);
        let above = |c: &Controller| spot.y - (c.anchor.y - c.height_px());
        let mut most = f32::MIN;
        for _ in 0..600 {
            run(&mut c, 1.0 / 60.0);
            game.update(1.0 / 60.0, &mut c, &mut out);
            most = most.max(above(&c));
        }
        assert!(most > 0.05 * c.height_px(), "its eyes look out: {most}");
        assert!(most < 0.16 * c.height_px(), "no more than that: {most}");
        assert!(game.covers(window, rect, spot, &mut c), "the window moved");
        game.find(&mut c, &mut out);
        run(&mut c, 5.0);
        assert!(above(&c) > 0.2 * c.height_px(), "now it comes up");
        assert_eq!(told(&out), [HideState::Counting, HideState::Found]);
        c.stop_peeking();
        run(&mut c, 12.0);
        assert!(c.is_free());

        // The window is closed: no hiding any more.
        out.clear();
        hide(&mut c, &mut game, &mut out);
        c.leave_seat();
        game.update(0.1, &mut c, &mut out);
        assert!(!game.is_playing() && c.visible);
        assert_eq!(told(&out), [HideState::Counting, HideState::Found]);
    }

    #[test]
    fn plays_a_round() {
        let (mut c, mut game, mut out) = (controller(), HideAndSeek::default(), Vec::new());
        let desktop = Rect::from(c.space.layout.bounds());
        game.start(&mut c, &mut out);
        game.find(&mut c, &mut out);
        assert_eq!(
            told(&out),
            [HideState::Counting],
            "cannot be found before it hides"
        );
        game.update(COUNT_S, &mut c, &mut out);
        assert!(!c.visible);
        game.update(VANISH_S, &mut c, &mut out);
        assert!(c.visible && game.phase == Phase::Hidden);
        game.find(&mut c, &mut out);
        run(&mut c, 4.0);
        assert_eq!(told(&out), [HideState::Counting, HideState::Found]);
        assert!(desktop.encloses(&c.screen_bounds().into()), "comes out");

        game.start(&mut c, &mut out);
        game.update(COUNT_S, &mut c, &mut out);
        game.cancel(&mut c);
        assert!(c.visible && !game.is_playing(), "never stays invisible");
        c.busy = true;
        game.start(&mut c, &mut out);
        game.update(0.1, &mut c, &mut out);
        assert!(!game.is_playing(), "finishes first what it does");
        c.busy = false;
        game.update(0.1, &mut c, &mut out);
        assert!(game.is_playing(), "then it plays");
        out.clear();
        for step in [COUNT_S, VANISH_S, HIDE_S] {
            game.update(step, &mut c, &mut out);
        }
        assert_eq!(told(&out), [HideState::NotFound]);
        assert!(!game.is_playing(), "comes out by itself");
    }

    /// How much of its width is to be seen, once the camera is there.
    fn seen(c: &mut Controller) -> f32 {
        run(c, 0.05);
        let bounds = Rect::from(c.screen_bounds());
        let desktop = Rect::from(c.space.layout.bounds());
        bounds.intersection(&desktop).size().x.max(0.0) / bounds.size().x
    }

    #[test]
    fn is_out_of_sight_on_both_sides() {
        let mut c = controller();
        for place in places(&c.space.layout, None) {
            c.teleport(vec2(1200.0, 1540.0));
            run(&mut c, 0.05);
            let mut game = HideAndSeek::default();
            game.slips_to(place, &mut c);
            assert!(seen(&mut c) < 0.05, "nothing gives it away: {place:?}");
            let mut update = |c: &mut Controller, delta| game.update(delta, c, &mut Vec::new());
            update(&mut c, FIRST_PEEK_S);
            update(&mut c, 1.0);
            let peeks = seen(&mut c);
            assert!((0.15..0.45).contains(&peeks), "{place:?}: {peeks}");
            update(&mut c, PEEKS_FOR_S);
            assert!(seen(&mut c) < 0.05, "hides again: {place:?}");
        }
    }
}
