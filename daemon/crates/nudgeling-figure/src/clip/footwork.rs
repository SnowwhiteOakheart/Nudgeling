//! Puts the feet of a dance on the floor. Its clip comes from a body with
//! other legs, that also went about in a room: played as it is, the feet
//! hover, sink in and slide. Here the hips keep a small way over the floor, the
//! lower foot touches the ground, and a foot that stands stays where it is.

use glam::{Quat, Vec3};

use super::{Clip, Keys, Motion, Weights};
use crate::bones::HumanBone as B;
use crate::ease::smoothstep;
use crate::ik::bend_leg;
use crate::model::NodeId;
use crate::skeleton::{Skeleton, arc};

/// Pictures per second of what is worked out here.
const RATE: f32 = 30.0;
/// The slow way through the room is left out: the mean of so long to each side (s).
const ROOM_S: f32 = 1.6;
/// So far it gets from its place at most (body heights).
const FAR: f32 = 0.2;
/// Shorter without a foot on the ground it jumps, longer it hovers (s).
const JUMPS_S: f32 = 0.2;
/// It never gets higher above the ground than this (body heights).
const HOPS: f32 = 0.014;
/// A foot that is this low (body heights) and slow (body heights per second) stands.
const LOW: f32 = 0.022;
const SLOW: f32 = 0.35;
/// It lets go once the body has moved on by this much (body heights).
const DRAGS: f32 = 0.07;
/// Gets from one place to the next within so many pictures at most.
const LETS_GO: usize = 7;
/// The end flows into the beginning (s).
const SEAM_S: f32 = 0.4;

/// A foot in every picture.
struct Track {
    is_left: bool,
    foot: NodeId,
    toes: Option<NodeId>,
    /// Lays the sole flat: feet at rest point elsewhere in other bodies.
    flat: Quat,
    at: Vec<Vec3>,
    /// Of its lowest part above the ground.
    gap: Vec<f32>,
}

impl Clip {
    /// A motion to dance to on the spot.
    pub(crate) fn dance(motion: &Motion, skeleton: &Skeleton) -> Self {
        let weights = Weights {
            hips_way: 1.0,
            ..Weights::FULL
        };
        let mut clip = Self::new(motion, skeleton, &weights);
        clip.plant(&mut skeleton.clone());
        clip
    }

    fn plant(&mut self, skeleton: &mut Skeleton) {
        let count = (self.length * RATE).ceil() as usize + 1;
        let feet = [B::LeftFoot, B::RightFoot];
        let (Some(hips), [Some(left), Some(right)]) =
            (skeleton.bone(B::Hips), feet.map(|foot| skeleton.bone(foot)))
        else {
            return;
        };
        if count < 4 {
            return;
        }
        let height = skeleton.rest_at(hips).y / 0.53;
        let times: Vec<f32> = (0..count)
            .map(|i| (i as f32 / RATE).min(self.length))
            .collect();
        let mut way = Vec::with_capacity(count);
        let mut tracks = [left, right].map(|foot| Track {
            is_left: foot == left,
            foot,
            toes: skeleton.bone(if foot == left {
                B::LeftToes
            } else {
                B::RightToes
            }),
            flat: Quat::IDENTITY,
            at: Vec::with_capacity(count),
            gap: Vec::with_capacity(count),
        });
        self.level(skeleton, &times, &mut tracks);
        for time in &times {
            self.pose(skeleton, *time);
            way.push(skeleton.at(hips));
            for track in &mut tracks {
                track.lay(skeleton);
                let above = |n: NodeId| skeleton.at(n).y - skeleton.rest_at(n).y;
                let ankle = above(track.foot);
                track.at.push(skeleton.at(track.foot));
                track
                    .gap
                    .push(track.toes.map_or(ankle, |t| ankle.min(above(t))));
            }
        }
        let shifts = shifts(&way, &tracks, skeleton.rest_at(hips), height);
        for track in &mut tracks {
            for (i, shift) in shifts.iter().enumerate() {
                track.at[i] += *shift;
                track.gap[i] += shift.y;
            }
            track.stand(height);
        }
        self.rewrite(skeleton, hips, &times, &shifts, &tracks);
    }

    /// Finds out how the soles lie while they are low.
    fn level(&self, skeleton: &mut Skeleton, times: &[f32], tracks: &mut [Track; 2]) {
        let mut seen: [Vec<(f32, Vec3)>; 2] = [const { Vec::new() }; 2];
        for time in times {
            self.pose(skeleton, *time);
            for (track, seen) in tracks.iter().zip(&mut seen) {
                let turn = skeleton.turn(track.foot) * skeleton.rest_turns[track.foot].inverse();
                seen.push((skeleton.at(track.foot).y, turn.inverse() * Vec3::Y));
            }
        }
        for (track, seen) in tracks.iter_mut().zip(&mut seen) {
            seen.sort_by(|a, b| a.0.total_cmp(&b.0));
            let low = &seen[..seen.len().div_ceil(3)];
            let up = low.iter().map(|(_, up)| *up).sum::<Vec3>();
            track.flat = arc(Vec3::Y, up);
        }
    }

    fn pose(&self, skeleton: &mut Skeleton, time: f32) {
        skeleton.reset();
        self.write(skeleton, time);
        skeleton.update();
    }

    /// Everything at even steps, with the hips and feet where they belong.
    fn rewrite(
        &mut self,
        skeleton: &mut Skeleton,
        hips: NodeId,
        times: &[f32],
        shifts: &[Vec3],
        tracks: &[Track; 2],
    ) {
        let legs: Vec<NodeId> = crate::ik::LEGS
            .iter()
            .flatten()
            .chain(&[B::LeftToes, B::RightToes])
            .filter_map(|b| skeleton.bone(*b))
            .collect();
        let mut nodes: Vec<NodeId> = self.turns.iter().map(|(node, _)| *node).collect();
        nodes.extend(
            legs.iter()
                .filter(|leg| !self.turns.iter().any(|(n, _)| n == *leg)),
        );
        let mut turns: Vec<Vec<Quat>> = vec![Vec::with_capacity(times.len()); nodes.len()];
        let mut moves = Vec::with_capacity(times.len());
        for (i, time) in times.iter().enumerate() {
            self.pose(skeleton, *time);
            let at = skeleton.at(hips);
            skeleton.move_to(hips, at + shifts[i]);
            for track in tracks {
                track.lay(skeleton);
                bend_leg(skeleton, track.is_left, track.at[i]);
            }
            for (values, node) in turns.iter_mut().zip(&nodes) {
                values.push(skeleton.locals[*node].rotation);
            }
            moves.push(skeleton.locals[hips].translation);
        }
        // The seam.
        for (i, time) in times.iter().enumerate() {
            let share = smoothstep(self.length - SEAM_S, self.length, *time);
            if share > 0.0 {
                for values in &mut turns {
                    values[i] = values[i].slerp(values[0], share);
                }
                moves[i] = moves[i].lerp(moves[0], share);
            }
        }
        let keys = |values| Keys {
            times: times.to_vec(),
            values,
        };
        self.turns = nodes.into_iter().zip(turns.into_iter().map(keys)).collect();
        self.hips = Some((
            hips,
            Keys {
                times: times.to_vec(),
                values: moves,
            },
        ));
    }
}

/// How far everything is moved in each picture: back to its place, and up or
/// down to the ground.
fn shifts(way: &[Vec3], tracks: &[Track; 2], rest: Vec3, height: f32) -> Vec<Vec3> {
    let low: Vec<f32> = (0..way.len())
        .map(|i| tracks[0].gap[i].min(tracks[1].gap[i]))
        .collect();
    let around = |i: usize, seconds: f32| {
        let by = (seconds * RATE) as usize;
        i.saturating_sub(by)..(i + by + 1).min(way.len())
    };
    let floor: Vec<f32> = (0..way.len())
        .map(|i| {
            low[around(i, JUMPS_S)]
                .iter()
                .copied()
                .fold(f32::MAX, f32::min)
        })
        .collect();
    (0..way.len())
        .map(|i| {
            let mean = |values: &mut dyn Iterator<Item = Vec3>, count: usize| {
                values.sum::<Vec3>() / count as f32
            };
            let room = around(i, ROOM_S);
            let middle = mean(&mut way[room.clone()].iter().copied(), room.len());
            let off = (way[i] - middle).with_y(0.0) / (FAR * height);
            let own = off / (1.0 + off.length_squared()).sqrt() * FAR * height;
            let near = around(i, 0.12);
            let ground = floor[near.clone()].iter().sum::<f32>() / near.len() as f32;
            // Never into the floor, and never far above it.
            let hop = (low[i] - ground).max(0.0);
            let most = HOPS * height;
            let up = hop * most / (hop + most) - low[i];
            (rest + own - way[i]).with_y(up)
        })
        .collect()
}

impl Track {
    /// The foot as its sole lies, with straight toes.
    fn lay(&self, skeleton: &mut Skeleton) {
        let rest = skeleton.rest_turns[self.foot];
        let turn = skeleton.turn(self.foot) * rest.inverse() * self.flat * rest;
        skeleton.set_turn(self.foot, turn);
        if let Some(toes) = self.toes {
            skeleton.set_local_rotation(toes, skeleton.rest[toes].rotation);
        }
    }

    /// Holds the foot in one place while it stands.
    fn stand(&mut self, height: f32) {
        let count = self.at.len();
        let flat = |v: Vec3| v.with_y(0.0);
        let stands: Vec<bool> = (0..count)
            .map(|i| {
                let (a, b) = (i.saturating_sub(1), (i + 1).min(count - 1));
                let way = flat(self.at[b] - self.at[a]).length();
                let speed = way * RATE / (b - a) as f32;
                self.gap[i] < LOW * height && speed < SLOW * height
            })
            .collect();
        // From, to and where.
        let mut places: Vec<(usize, usize, Vec3)> = Vec::new();
        let mut i = 0;
        while i < count {
            let begins = i;
            while i < count
                && stands[i]
                && flat(self.at[i] - self.at[begins]).length() < DRAGS * height
            {
                i += 1;
            }
            if i - begins >= 3 {
                let sum: Vec3 = self.at[begins..i].iter().map(|at| flat(*at)).sum();
                places.push((begins, i - 1, sum / (i - begins) as f32));
            }
            i = i.max(begins + 1);
        }
        let before = self.at.clone();
        for (from, to, place) in &places {
            for at in &mut self.at[*from..=*to] {
                *at = place.with_y(at.y);
            }
        }
        // In between it goes from the one to the other.
        let ends = places.iter().map(|p| Some(p.1)).collect::<Vec<_>>();
        for n in 0..=places.len() {
            let last = n.checked_sub(1).and_then(|n| ends[n]);
            let next = places.get(n).map(|p| p.0);
            let (from, to) = (last.map_or(0, |l| l + 1), next.unwrap_or(count));
            let near = (to.saturating_sub(from) + 1).min(LETS_GO) as f32;
            for i in from..to {
                let share = |at: usize| 1.0 - smoothstep(0.0, near, at.abs_diff(i) as f32);
                for at in [last, next].into_iter().flatten() {
                    let off = flat(self.at[at]) - flat(before[at]);
                    self.at[i] += off * share(at);
                }
            }
        }
        // On its way over the floor it does not go through it.
        for (at, gap) in self.at.iter_mut().zip(&self.gap) {
            at.y -= gap.min(0.0);
        }
    }
}
