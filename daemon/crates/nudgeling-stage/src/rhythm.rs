//! Clicking along to the music: a ring closes in on a dot beside the figure, and
//! the user clicks when they meet. The beat comes from `groove.rs`.

use glam::{Affine3A, Quat, Vec2, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::StageToDaemon;

use crate::controller::Controller;
use crate::geom::{Rect, lerp};

/// So many beats to hit, after a few to get into it.
const BEATS: u8 = 16;
const LEAD_IN: i32 = 3;
/// Faster music has a dot on every other beat (s).
const FAST_S: f32 = 0.75;
/// This far off still counts (s), but never more than this share of the way
/// from one dot to the next.
const TOLERANCE_S: f32 = 0.17;
const TOLERANCE: f32 = 0.35;
/// Ends without music for this long (s).
const SILENCE_S: f32 = 3.0;
/// Waits so long for a beat and for its body before it gives up (s): its own
/// voice drowns the music for a moment.
const WAITS_S: f32 = 8.0;
/// Where the dot is and how large, in body heights.
const BESIDE: f32 = 0.5;
const UP: f32 = 0.72;
const SIZE: f32 = 0.13;
const WIDE: f32 = 3.0;
/// It shows for this long how a click was (s).
const FLASH_S: f32 = 0.25;

const DOT: [f32; 4] = [0.45, 0.62, 1.0, 1.0];
const GOOD: [f32; 4] = [0.36, 0.85, 0.45, 1.0];
const BAD: [f32; 4] = [0.95, 0.4, 0.36, 1.0];

/// A thing at `at` (desktop pixels), `size` pixels wide and `depth` meters in
/// front of the figure.
pub fn marker(
    shape: PropShape,
    at: Vec2,
    size: f32,
    depth: f32,
    color: [f32; 4],
    c: &Controller,
) -> Prop {
    let meters = size / c.space.pixels_per_meter().max(1.0);
    Prop {
        shape,
        transform: Affine3A::from_scale_rotation_translation(
            vec3(meters, meters, meters),
            Quat::IDENTITY,
            c.space.screen_to_world(at, depth),
        ),
        color,
    }
}

#[derive(Debug, Clone, Copy)]
struct Game {
    /// Counts the dots; below zero they do not count yet.
    dot: i32,
    /// Share of the way to the next dot in the last frame.
    way: f32,
    hits: u8,
    /// The last dot that was hit.
    hit: Option<i32>,
    flash: Option<(bool, f32)>,
    silent: f32,
    side: f32,
}

#[derive(Debug, Default)]
pub struct RhythmGame {
    game: Option<Game>,
    /// It will begin as soon as there is a beat; gives up after (s).
    waits: Option<f32>,
}

/// How far the beat is from one dot to the next, and how long that takes.
fn way((beats, period): (f32, f32)) -> (f32, f32) {
    let every = if period < FAST_S { 2.0 } else { 1.0 };
    ((beats / every).fract(), period * every)
}

fn over(hits: u8, beats: u8) -> StageToDaemon {
    StageToDaemon::Rhythm { hits, beats }
}

impl RhythmGame {
    /// It begins with the next beat. Whatever the figure does ends; without
    /// music the game is over after a while.
    pub fn start(&mut self, c: &mut Controller) {
        if self.game.is_none() {
            c.stop_gesture();
            c.stop_moving();
            self.waits = Some(WAITS_S);
        }
    }

    /// `beat`: beats so far and seconds from one to the next.
    fn wait(
        &mut self,
        delta: f32,
        beat: Option<(f32, f32)>,
        c: &Controller,
        out: &mut Vec<StageToDaemon>,
    ) {
        let Some(left) = &mut self.waits else { return };
        *left -= delta;
        let Some(beat) = beat.filter(|_| c.is_free()) else {
            if *left <= 0.0 {
                self.waits = None;
                out.push(over(0, 0));
            }
            return;
        };
        self.waits = None;
        let area = c.space.visible_area(c.anchor);
        let at = c.space.to_local(c.anchor).x;
        let has_room = at + c.height_px() * (BESIDE + SIZE * WIDE) < area.max.x;
        self.game = Some(Game {
            dot: -LEAD_IN,
            way: way(beat).0,
            hits: 0,
            hit: None,
            flash: None,
            silent: 0.0,
            side: if has_room { 1.0 } else { -1.0 },
        });
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.game.is_some()
    }

    fn place(game: &Game, c: &Controller) -> Vec2 {
        c.anchor + vec2(game.side * BESIDE, -UP) * c.height_px()
    }

    /// Where the user can click, window pixels.
    #[must_use]
    pub fn target(&self, c: &Controller) -> Option<Rect> {
        let game = self.game.as_ref()?;
        let at = c.space.to_local(Self::place(game, c));
        let far = Vec2::splat(c.height_px() * SIZE * 1.4);
        Some(Rect {
            min: at - far,
            max: at + far,
        })
    }

    /// The user clicks on the dot or the figure; `false` if nobody plays.
    pub fn click(&mut self, beat: Option<(f32, f32)>) -> bool {
        let Some(game) = &mut self.game else {
            return false;
        };
        let Some((way, length)) = beat.map(way) else {
            return true;
        };
        // The dot it belongs to: the last one or the next.
        let (dot, off) = if way < 0.5 {
            (game.dot, way)
        } else {
            (game.dot + 1, 1.0 - way)
        };
        let is_good = off * length <= TOLERANCE_S.min(TOLERANCE * length) && game.hit != Some(dot);
        if is_good {
            game.hit = Some(dot);
            if (1..=i32::from(BEATS)).contains(&dot) {
                game.hits += 1;
            }
        }
        game.flash = Some((is_good, FLASH_S));
        true
    }

    pub fn stop(&mut self, out: &mut Vec<StageToDaemon>) {
        self.waits = None;
        if let Some(game) = self.game.take() {
            let beats = u8::try_from(game.dot.clamp(0, i32::from(BEATS))).unwrap_or(0);
            // Broken off before it began there is nothing to say.
            if beats > 0 {
                out.push(over(game.hits.min(beats), beats));
            }
        }
    }

    pub fn update(
        &mut self,
        delta: f32,
        beat: Option<(f32, f32)>,
        c: &Controller,
        out: &mut Vec<StageToDaemon>,
    ) {
        self.wait(delta, beat, c, out);
        let Some(game) = &mut self.game else { return };
        game.flash = game
            .flash
            .map(|(good, left)| (good, left - delta))
            .filter(|(_, left)| *left > 0.0);
        let Some((way, length)) = beat.map(way) else {
            game.silent += delta;
            if game.silent > SILENCE_S {
                self.stop(out);
            }
            return;
        };
        game.silent = 0.0;
        // The daemon may shift the beat back a little.
        if way + 0.5 < game.way {
            game.dot += 1;
        }
        game.way = way;
        // The last one may be hit a little late.
        let is_over = game.dot > i32::from(BEATS)
            || (game.dot == i32::from(BEATS) && way * length > TOLERANCE_S);
        if is_over || !c.is_free() || !c.visible {
            self.stop(out);
        }
    }

    /// The dot and what closes in on it.
    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let Some(game) = &self.game else {
            return Vec::new();
        };
        let (at, size) = (Self::place(game, c), SIZE * c.height_px());
        let color = match game.flash {
            Some((true, _)) => GOOD,
            Some((false, _)) => BAD,
            None => DOT,
        };
        // A ring of little balls.
        const BALLS: u8 = 12;
        let radius = size * 0.5 * lerp(WIDE, 1.0, game.way);
        let ring = (0..BALLS).map(|i| {
            let angle = std::f32::consts::TAU * f32::from(i) / f32::from(BALLS);
            let to = at + Vec2::from_angle(angle) * radius;
            marker(PropShape::Sphere, to, size * 0.14, 0.1, color, c)
        });
        let glow = [color[0], color[1], color[2], 0.35];
        [
            marker(PropShape::Soft, at, size * 2.2, 0.05, glow, c),
            marker(PropShape::Sphere, at, size * 0.62, 0.1, color, c),
        ]
        .into_iter()
        .chain(ring)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller};

    const PERIOD: f32 = 0.5;

    /// Plays to the end; `clicks` says whether to click at this share of the
    /// way to the next dot.
    fn play(clicks: impl Fn(f32, f32) -> bool) -> (u8, u8) {
        let (mut c, mut game, mut out) = (controller(), RhythmGame::default(), Vec::new());
        let mut beats = 0.3;
        c.play(nudgeling_figure::Gesture::Dance);
        game.start(&mut c);
        assert!(!c.is_gesturing(), "it stops dancing");
        game.update(0.0, Some((beats, PERIOD)), &c, &mut out);
        assert!(game.target(&c).is_some() && game.props(&c).len() > 2);
        let mut before = 0.0;
        for _ in 0..(60.0 / DT) as usize {
            beats += DT / PERIOD;
            let beat = Some((beats, PERIOD));
            game.update(DT, beat, &c, &mut out);
            let now = way((beats, PERIOD)).0;
            if clicks(before, now) {
                game.click(beat);
            }
            before = now;
            if !game.is_playing() {
                break;
            }
        }
        match out.as_slice() {
            [StageToDaemon::Rhythm { hits, beats }] => (*hits, *beats),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn counts_the_clicks_on_the_beat() {
        assert_eq!(play(|before, now| now < before), (BEATS, BEATS), "on it");
        let early = play(|before, now| before < 0.9 && now >= 0.9);
        assert_eq!(early, (BEATS, BEATS), "a little early");
        assert_eq!(play(|before, now| before < 0.5 && now >= 0.5), (0, BEATS));
        assert_eq!(play(|_, _| false), (0, BEATS));
        let twice = play(|before, now| now < before || (before < 0.1 && now >= 0.1));
        assert_eq!(twice, (BEATS, BEATS), "each counts once");
    }

    #[test]
    fn needs_music() {
        let (mut c, mut game, mut out) = (controller(), RhythmGame::default(), Vec::new());
        game.start(&mut c);
        for _ in 0..(WAITS_S / DT) as usize - 5 {
            game.update(DT, None, &c, &mut out);
        }
        assert!(
            !game.is_playing() && out.is_empty(),
            "there may be some soon"
        );
        for _ in 0..10 {
            game.update(DT, None, &c, &mut out);
        }
        assert_eq!(out, [over(0, 0)]);
        game.start(&mut c);
        game.update(DT, Some((0.0, PERIOD)), &c, &mut out);
        assert!(game.is_playing());
        for _ in 0..(4.0 / DT) as usize {
            game.update(DT, None, &c, &mut out);
        }
        assert!(!game.is_playing(), "the music is over");
        assert_eq!(out.len(), 1, "nothing to tell");
    }
}
