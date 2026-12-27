//! Small movements that go with a talk: strokes of a hand on stressed words,
//! a nod, a tilt of the head, leaning in while it listens. Laid over whatever
//! clip plays; angles in radians, distances in body heights.

use std::f32::consts::{PI, TAU};

use glam::{Vec3, vec3};

use crate::ease::{lerp, smoothstep};
use crate::fingers::{CURVED, Curls, OPEN, SOFT};
use crate::gesture::side;

/// So many strokes run into each other at most.
pub const STROKES: usize = 4;
/// Share of the time after the hit that a stroke rests before it goes back.
const RESTS: f32 = 0.35;
/// How far the hand is raised before it strikes.
const WINDS_UP: f32 = 0.045;
/// The accent of the head is over this long after the hit (s).
const ACCENT_S: f32 = 0.32;

/// What goes with a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Beat {
    /// A short stroke of a hand; the head goes along.
    Stress,
    /// An open palm.
    Open,
    /// Shoulders and palms go up.
    Shrug,
    /// Nods.
    Yes,
    /// Shakes its head.
    No,
    /// A hand to its chest.
    Me,
    /// A hand towards the user.
    You,
    /// Tilts its head.
    Ask,
}

impl Beat {
    pub const ALL: [Self; 8] = [
        Self::Stress,
        Self::Open,
        Self::Shrug,
        Self::Yes,
        Self::No,
        Self::Me,
        Self::You,
        Self::Ask,
    ];

    /// Seconds from the hit until nothing is left of it.
    #[must_use]
    pub const fn lasts(self) -> f32 {
        match self {
            Self::Stress => 0.4,
            Self::Open | Self::Yes => 0.58,
            Self::You => 0.62,
            Self::Shrug | Self::No | Self::Me => 0.66,
            Self::Ask => 0.7,
        }
    }

    /// Nods and shakes are for the head alone.
    #[must_use]
    pub const fn has_hands(self) -> bool {
        !matches!(self, Self::Yes | Self::No)
    }
}

/// One of these movements: it winds up, hits with the word and goes back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub beat: Beat,
    /// The hand, and the side the head tilts to.
    pub is_left: bool,
    /// An arm goes along, if both are free.
    pub has_hand: bool,
    /// So does the other one.
    pub is_both: bool,
    /// How large it is: 1 = as usual.
    pub size: f32,
    /// Seconds since it began, and when it hits.
    pub time: f32,
    pub hits: f32,
    /// How much of it counts, `0.0..=1.0`; less once it is broken off.
    pub weight: f32,
}

/// Where a hand goes, how it is held and how much that counts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HandAt {
    /// From the hips.
    pub(crate) at: Vec3,
    pub(crate) fingers: Vec3,
    pub(crate) palm: Vec3,
    pub(crate) curls: Curls,
    pub(crate) weight: f32,
}

impl Stroke {
    /// Up to the hit, a moment there, and back: `0.0..=1.0`.
    #[must_use]
    pub fn share(&self) -> f32 {
        let lasts = self.beat.lasts();
        let back = self.hits + lasts * RESTS;
        smoothstep(0.0, self.hits, self.time)
            * (1.0 - smoothstep(back, self.hits + lasts, self.time))
            * self.weight
    }

    /// Only around the hit.
    fn accent(&self) -> f32 {
        smoothstep(self.hits * 0.4, self.hits, self.time)
            * (1.0 - smoothstep(self.hits, self.hits + ACCENT_S, self.time))
            * self.weight
    }

    /// Whether the hand has struck, `0.0..=1.0`.
    fn struck(&self) -> f32 {
        smoothstep(self.hits * 0.55, self.hits * 1.1, self.time)
    }

    /// x = down, y = to its left, z = tilted.
    fn head(&self) -> Vec3 {
        let out = side(self.is_left);
        let (share, accent) = (self.share(), self.accent());
        let whole = (self.time / (self.hits + self.beat.lasts())).clamp(0.0, 1.0);
        let turned = match self.beat {
            Beat::Stress => vec3(0.055 * accent, 0.0, 0.0),
            Beat::Open => vec3(0.03 * accent, 0.0, -out * 0.035 * share),
            Beat::Shrug => vec3(-0.03, 0.0, -out * 0.11) * share,
            // A nod, and a smaller one behind it.
            Beat::Yes => {
                let nods = (TAU * whole).sin().powi(2) * (1.0 - 0.7 * whole);
                Vec3::X * 0.17 * nods * self.weight
            }
            Beat::No => {
                let shakes = (3.0 * PI * whole).sin() * (PI * whole).sin();
                Vec3::Y * out * 0.15 * shakes * self.weight
            }
            Beat::Me => vec3(0.05, 0.0, -out * 0.03) * share,
            Beat::You => vec3(0.05, 0.0, 0.0) * share,
            Beat::Ask => vec3(-0.02, 0.0, -out * 0.13) * share,
        };
        turned * self.size.min(1.2)
    }

    fn shoulders(&self) -> f32 {
        match self.beat {
            Beat::Shrug => 0.2 * self.share() * self.size.min(1.2),
            _ => 0.0,
        }
    }

    /// The hand on its own chest: how much, and how close it is, `0.0..=1.0`.
    pub(crate) fn touches(&self, is_left: bool) -> Option<(f32, f32)> {
        let uses = self.beat == Beat::Me && self.has_hand && is_left == self.is_left;
        let share = self.share();
        uses.then_some((share, smoothstep(0.7, 1.0, share)))
    }

    /// Where a hand goes that touches nothing.
    pub(crate) fn hand(&self, is_left: bool) -> Option<HandAt> {
        let is_both = self.is_both || self.beat == Beat::Shrug;
        if !self.has_hand || !(is_both || is_left == self.is_left) {
            return None;
        }
        let out = side(is_left);
        let struck = self.struck();
        // Larger ones go farther out, not only closer to the full way.
        let wide = lerp(0.8, 1.0, self.size.min(1.4));
        let (at, fingers, palm, curls) = match self.beat {
            Beat::Stress => (
                vec3(
                    out * (0.13 + 0.02 * struck),
                    0.175 + WINDS_UP * (1.0 - struck),
                    0.13 + 0.025 * struck,
                ),
                vec3(out * 0.15, 0.35 - 0.3 * struck, 1.0),
                vec3(-out * 0.8, -0.35, 0.1),
                SOFT,
            ),
            Beat::Open | Beat::Ask => (
                vec3(
                    out * (0.13 + 0.055 * struck),
                    0.15 + 0.5 * WINDS_UP * (1.0 - struck),
                    0.14,
                ),
                vec3(out * 0.55, 0.05, 1.0),
                vec3(-out * 0.25, 1.0, 0.3),
                CURVED,
            ),
            Beat::Shrug => (
                vec3(out * 0.21, 0.16, 0.09),
                vec3(out, -0.1, 0.5),
                vec3(0.0, 0.9, 0.5),
                OPEN,
            ),
            Beat::You => (
                vec3(out * 0.12, 0.17 + 0.01 * struck, 0.13 + 0.07 * struck),
                vec3(out * 0.1, 0.1, 1.0),
                vec3(-out * 0.55, 0.8, 0.2),
                CURVED,
            ),
            Beat::Yes | Beat::No | Beat::Me => return None,
        };
        Some(HandAt {
            at: at * vec3(wide, 1.0, wide),
            fingers: fingers.normalize(),
            palm,
            curls,
            weight: self.share() * lerp(0.35, 0.95, self.size.clamp(0.0, 1.0)),
        })
    }
}

/// Everything that a talk adds to the pose right now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Talk {
    /// Bends towards the user; the face stays up.
    pub lean: f32,
    /// Head: x = down, y = to its left, z = tilted.
    pub head: Vec3,
    /// Its arms have nothing else to do. The figure itself keeps them where a
    /// gesture, a prop or its pose needs them.
    pub is_free: bool,
    /// The oldest first.
    pub strokes: [Option<Stroke>; STROKES],
}

impl Talk {
    pub(crate) fn strokes(&self) -> impl Iterator<Item = &Stroke> {
        self.strokes.iter().flatten()
    }

    /// Head with all that goes with the words.
    pub(crate) fn turns_head(&self) -> Vec3 {
        self.strokes().fold(self.head, |all, s| all + s.head())
    }

    pub(crate) fn lifts_shoulders(&self) -> f32 {
        self.strokes().map(Stroke::shoulders).sum::<f32>().min(0.25)
    }
}

#[cfg(test)]
mod tests {
    use super::{Beat, Stroke, Talk};
    use glam::Vec3;

    fn stroke(beat: Beat, time: f32) -> Stroke {
        Stroke {
            beat,
            is_left: true,
            has_hand: true,
            is_both: false,
            size: 1.0,
            time,
            hits: 0.2,
            weight: 1.0,
        }
    }

    #[test]
    fn every_beat_begins_and_ends_at_nothing_without_a_jump() {
        for beat in Beat::ALL {
            let length = 0.2 + beat.lasts();
            assert!((0.5..=0.95).contains(&length), "{beat:?} is short");
            let (mut before, mut most) = (Vec3::ZERO, 0.0_f32);
            for i in 0..=100_u8 {
                let s = stroke(beat, length * f32::from(i) / 100.0);
                let head = s.head();
                assert!(head.distance(before) < 0.03, "{beat:?} jumps");
                (before, most) = (head, most.max(head.length()));
                if i == 0 || i == 100 {
                    assert!(s.share() < 1e-4 && head.length() < 1e-4, "{beat:?}");
                }
            }
            assert!((0.02..0.2).contains(&most), "{beat:?} is small: {most}");
        }
    }

    #[test]
    fn a_nod_stays_a_nod_and_only_a_shrug_lifts_the_shoulders() {
        assert!(stroke(Beat::Yes, 0.2).hand(true).is_none());
        assert!(stroke(Beat::Stress, 0.2).hand(false).is_none(), "one hand");
        assert!(stroke(Beat::Shrug, 0.2).hand(false).is_some(), "both");
        for beat in Beat::ALL {
            let mut talk = Talk::default();
            talk.strokes[0] = Some(stroke(beat, 0.2));
            assert_eq!(talk.lifts_shoulders() > 0.0, beat == Beat::Shrug);
        }
    }

    #[test]
    fn smaller_ones_count_less() {
        let of = |size| {
            let stroke = Stroke {
                size,
                ..stroke(Beat::Open, 0.2)
            };
            stroke.hand(true).map_or(0.0, |hand| hand.weight)
        };
        assert!(of(0.3) < 0.7 * of(1.0));
    }
}
