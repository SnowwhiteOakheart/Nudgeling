//! Plays with the copy of a desktop icon: fetches it, looks at it, throws it
//! towards the recycle bin or puts it back. The icon itself is never touched.

use std::sync::Arc;

use glam::{Vec2, vec2};
use nudgeling_protocol::{LookTarget, ScreenPoint};

use crate::controller::Controller;
use crate::geom::{from_point, lerp, smoothstep, to_point};
use crate::ui_model::IconInHand;

const FETCH_S: f32 = 0.8;
const LOOK_S: f32 = 4.5;
const AWAY_S: f32 = 0.9;
/// Where it holds the copy, and how large it is there, in body heights.
const HOLD_HEIGHT: f32 = 0.66;
const SIZE: f32 = 0.15;
/// Size of an icon on the desktop.
const DESKTOP_PX: f32 = 56.0;

/// The picture of an icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub side: usize,
    /// `0xAARRGGBB`, multiplied by alpha.
    pub pixels: Arc<[u32]>,
}

#[derive(Debug)]
struct Playing {
    copy: Copy,
    from: Vec2,
    bin: Option<Vec2>,
    time: f32,
}

#[derive(Debug, Default)]
pub struct IconPlay {
    playing: Option<Playing>,
}

impl IconPlay {
    /// Starts unless the figure is busy. `bin`: throws the copy there.
    pub fn start(&mut self, copy: Copy, from: Vec2, bin: Option<Vec2>, c: &mut Controller) {
        let is_whole = copy.side > 0 && copy.pixels.len() == copy.side * copy.side;
        if self.playing.is_some() || !c.is_free() || !is_whole {
            return;
        }
        c.stop_gesture();
        c.stop_moving();
        c.rig_mut().set_facing(0.0);
        self.playing = Some(Playing {
            copy,
            from,
            bin,
            time: 0.0,
        });
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        playing.time += delta;
        let time = playing.time;
        if time >= FETCH_S + LOOK_S + AWAY_S || !c.is_free() || c.is_walking() {
            self.playing = None;
            c.set_hands_px(c.anchor, c.anchor, 0.0);
            c.set_look_target(LookTarget::Cursor);
            return;
        }
        let holds = smoothstep(0.0, FETCH_S, time)
            * (1.0 - smoothstep(FETCH_S + LOOK_S, FETCH_S + LOOK_S + AWAY_S * 0.6, time));
        let at = hold(c);
        let grip = vec2(c.height_px() * SIZE * 0.5, 0.0);
        // It faces the viewer: its left hand is on the right.
        c.hold_in_front(at + grip, at - grip, holds);
        let is_looking = (FETCH_S..FETCH_S + LOOK_S * 0.75).contains(&time);
        c.set_look_target(if is_looking {
            LookTarget::Screen {
                point: to_point(at),
            }
        } else if time < FETCH_S {
            LookTarget::Screen {
                point: to_point(playing.from),
            }
        } else {
            playing
                .bin
                .map_or(LookTarget::User, |bin| LookTarget::Screen {
                    point: to_point(bin),
                })
        });
    }

    /// Where the copy is, window pixels.
    #[must_use]
    pub fn view(&self, c: &Controller) -> Option<IconInHand> {
        let playing = self.playing.as_ref()?;
        let at = hold(c);
        let large = c.height_px() * SIZE;
        let arrives = smoothstep(0.0, 1.0, playing.time / FETCH_S);
        let leaves = ((playing.time - FETCH_S - LOOK_S) / AWAY_S).clamp(0.0, 1.0);
        let (center, size, alpha) = if leaves > 0.0 {
            let to = playing.bin.unwrap_or(playing.from);
            // Thrown it flies in an arc, put back it glides.
            let arc = if playing.bin.is_some() { 160.0 } else { 0.0 };
            let up = vec2(0.0, arc * (leaves * std::f32::consts::PI).sin());
            let center = at.lerp(to, smoothstep(0.0, 1.0, leaves)) - up;
            let alpha = 1.0 - smoothstep(0.75, 1.0, leaves);
            (center, lerp(large, DESKTOP_PX, leaves), alpha)
        } else {
            let center = playing.from.lerp(at, arrives);
            (center, lerp(DESKTOP_PX, large, arrives), 1.0)
        };
        Some(IconInHand {
            copy: playing.copy.clone(),
            center: c.space.to_local(center),
            size,
            alpha,
        })
    }
}

fn hold(c: &Controller) -> Vec2 {
    c.anchor - vec2(0.0, c.height_px() * HOLD_HEIGHT)
}

/// For the message.
#[must_use]
pub fn places(at: ScreenPoint, bin: Option<ScreenPoint>) -> (Vec2, Option<Vec2>) {
    (from_point(at), bin.map(from_point))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{controller, run};

    fn copy() -> Copy {
        Copy {
            side: 2,
            pixels: [u32::MAX; 4].into(),
        }
    }

    #[test]
    fn fetches_a_copy_and_throws_it_away() {
        let mut c = controller();
        let mut play = IconPlay::default();
        let (icon, bin) = (vec2(1900.0, 200.0), vec2(1000.0, 100.0));
        play.start(copy(), icon, Some(bin), &mut c);
        let at = |play: &IconPlay, c: &Controller| play.view(c).map(|v| v.center);
        assert_eq!(at(&play, &c), Some(c.space.to_local(icon)));
        let mut step = |seconds: f32, c: &mut Controller| {
            for _ in 0..(seconds * 60.0) as u32 {
                play.update(1.0 / 60.0, c);
                run(c, 1.0 / 60.0);
            }
            play.view(c)
        };
        let held = step(2.0, &mut c).expect("in its hands");
        assert_eq!(held.center, c.space.to_local(hold(&c)));
        let thrown = step(4.1, &mut c).expect("in the air");
        assert!((thrown.center - c.space.to_local(bin)).length() < 60.0);
        assert!(thrown.alpha < 0.5);
        assert!(step(0.3, &mut c).is_none());
    }

    #[test]
    fn drops_it_when_picked_up_and_refuses_nonsense() {
        let mut c = controller();
        let mut play = IconPlay::default();
        let broken = Copy { side: 9, ..copy() };
        play.start(broken, Vec2::ZERO, None, &mut c);
        assert!(!play.is_playing());
        play.start(copy(), Vec2::ZERO, None, &mut c);
        assert!(play.is_playing());
        c.pick_up(c.anchor);
        play.update(0.1, &mut c);
        assert!(!play.is_playing());
    }
}
