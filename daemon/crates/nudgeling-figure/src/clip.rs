//! Reads VRM Animations (`.vrma`) and retargets them to a figure's skeleton.
//!
//! Per bone the rotation of the clip becomes a turn in model space against the
//! clip's rest pose, applied to the figure's rest pose:
//! `turn = src_parent_rest * q * src_rest^-1`,
//! `local = parent_rest^-1 * turn * rest`,
//! so figures whose bones are oriented differently move the same. Heights of
//! the hips are scaled by the ratio of the hips' heights; the way over the
//! floor is dropped, as the stage moves the figure itself. A dance keeps a
//! little of it, see `clip/footwork.rs`.

mod footwork;

use std::path::Path;

use glam::{Affine3A, Mat4, Quat, Vec3};
use serde_json::Value;

use crate::bones::HumanBone;
use crate::model::NodeId;
use crate::skeleton::Skeleton;

/// Longer or larger files are no dances.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_LENGTH_S: f32 = 1800.0;

#[derive(Debug, thiserror::Error)]
pub enum ClipError {
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("no valid glTF: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("not a VRM animation: {0}")]
    Content(&'static str),
}

/// Values at points in time.
#[derive(Debug, Clone)]
struct Keys<T> {
    times: Vec<f32>,
    values: Vec<T>,
}

impl<T: Copy> Keys<T> {
    /// The keys around `time` and how far it is from the first to the second.
    fn around(&self, time: f32) -> (T, T, f32) {
        let next = self.times.partition_point(|t| *t <= time);
        let last = self.times.len() - 1;
        let (a, b) = (next.saturating_sub(1), next.min(last));
        let span = self.times[b] - self.times[a];
        let share = if span > 1e-6 {
            ((time - self.times[a]) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (self.values[a], self.values[b], share)
    }
}

/// A `.vrma` as it is in the file.
#[derive(Debug, Clone)]
pub struct Motion {
    pub length: f32,
    bones: Vec<SourceBone>,
}

#[derive(Debug, Clone)]
struct SourceBone {
    bone: HumanBone,
    parent: Affine3A,
    parent_turn: Quat,
    rest: Affine3A,
    rest_turn: Quat,
    local_rest: Vec3,
    turns: Option<Keys<Quat>>,
    moves: Option<Keys<Vec3>>,
}

impl Motion {
    pub fn load(path: &Path) -> Result<Self, ClipError> {
        if std::fs::metadata(path)?.len() > MAX_BYTES {
            return Err(ClipError::Content("larger than 64 MB"));
        }
        Self::parse(&std::fs::read(path)?)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, ClipError> {
        let glb = gltf::Glb::from_slice(bytes)?;
        let json: Value =
            serde_json::from_slice(&glb.json).map_err(|_| ClipError::Content("broken JSON"))?;
        let file = File {
            json: &json,
            blob: glb.bin.as_deref().unwrap_or_default(),
        };
        let human = &json["extensions"]["VRMC_vrm_animation"]["humanoid"]["humanBones"];
        let human = human
            .as_object()
            .ok_or(ClipError::Content("it does not name its bones"))?;
        let nodes = file.rests()?;
        let mut bones = Vec::new();
        for (name, entry) in human {
            let (Some(bone), Some(node)) = (HumanBone::from_vrm1(name), index(&entry["node"]))
            else {
                continue;
            };
            let Some(source) = nodes.get(node) else {
                continue;
            };
            bones.push((
                node,
                SourceBone {
                    bone,
                    ..source.clone()
                },
            ));
        }
        let animation = &json["animations"][0];
        let mut length = 0.0f32;
        for channel in animation["channels"].as_array().into_iter().flatten() {
            let target = &channel["target"];
            let node = index(&target["node"]);
            let Some((_, bone)) = bones.iter_mut().find(|(n, _)| Some(*n) == node) else {
                continue;
            };
            let Some(sampler) =
                index(&channel["sampler"]).and_then(|i| animation["samplers"].get(i))
            else {
                continue;
            };
            let end = match target["path"].as_str() {
                Some("rotation") => {
                    bone.turns = file.keys::<4, _>(sampler, |q| Quat::from_array(q).normalize());
                    bone.turns.as_ref().and_then(|k| k.times.last().copied())
                }
                Some("translation") => {
                    bone.moves = file.keys::<3, _>(sampler, Vec3::from_array);
                    bone.moves.as_ref().and_then(|k| k.times.last().copied())
                }
                _ => None,
            };
            length = length.max(end.unwrap_or(0.0));
        }
        if length <= 0.0 || length > MAX_LENGTH_S {
            return Err(ClipError::Content("nothing moves in it"));
        }
        Ok(Self {
            length,
            bones: bones.into_iter().map(|(_, b)| b).collect(),
        })
    }
}

/// A clip inside a figure's own file: rotations of its nodes, as they are.
#[derive(Debug, Clone)]
pub struct NodeMotion {
    pub name: String,
    pub length: f32,
    /// In the order of the nodes.
    tracks: Vec<(NodeId, Keys<Quat>)>,
}

impl NodeMotion {
    pub(crate) fn nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.tracks.iter().map(|(node, _)| *node)
    }

    /// Local rotation of the node of track `track`.
    pub(crate) fn turn(&self, track: usize, time: f32) -> Quat {
        let (a, b, share) = self.tracks[track].1.around(time);
        a.slerp(b, share)
    }
}

/// The clips whose name starts with `prefix`. `map`: from the file's nodes to
/// the model's. What cannot be read is left out.
pub(crate) fn node_motions(
    json: &Value,
    blob: &[u8],
    map: &[NodeId],
    prefix: &str,
) -> Vec<NodeMotion> {
    let file = File { json, blob };
    let read = |clip: &Value| {
        let name = clip["name"].as_str().filter(|n| n.starts_with(prefix))?;
        let mut tracks = Vec::new();
        for channel in clip["channels"].as_array()? {
            if channel["target"]["path"] != "rotation" {
                continue;
            }
            let node = *map.get(index(&channel["target"]["node"])?)?;
            let sampler = clip["samplers"].get(index(&channel["sampler"])?)?;
            let keys = file.keys::<4, _>(sampler, |q| Quat::from_array(q).normalize())?;
            tracks.push((node, keys));
        }
        tracks.sort_by_key(|(node, _)| *node);
        tracks.dedup_by_key(|(node, _)| *node);
        let ends = tracks.iter().filter_map(|(_, k)| k.times.last().copied());
        let length = ends.fold(0.0, f32::max);
        (length > 0.0 && length <= MAX_LENGTH_S).then(|| NodeMotion {
            name: name.to_owned(),
            length,
            tracks,
        })
    };
    let clips = json["animations"].as_array().into_iter().flatten();
    clips.filter_map(read).collect()
}

/// The JSON and the data of a GLB; every access is checked.
struct File<'a> {
    json: &'a Value,
    blob: &'a [u8],
}

impl File<'_> {
    /// Rest transforms of all nodes (their `bone` means nothing yet).
    fn rests(&self) -> Result<Vec<SourceBone>, ClipError> {
        let nodes = self.json["nodes"]
            .as_array()
            .ok_or(ClipError::Content("no bones"))?;
        let mut parents = vec![None; nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            for child in node["children"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(index)
            {
                *parents
                    .get_mut(child)
                    .ok_or(ClipError::Content("a bone that is not there"))? = Some(i);
            }
        }
        let locals: Vec<(Affine3A, Quat)> = nodes.iter().map(local).collect();
        (0..nodes.len())
            .map(|id| {
                let (mut parent, mut parent_turn) = (Affine3A::IDENTITY, Quat::IDENTITY);
                let mut at = parents[id];
                let mut steps = 0;
                while let Some(p) = at {
                    parent = locals[p].0 * parent;
                    parent_turn = locals[p].1 * parent_turn;
                    at = parents[p];
                    steps += 1;
                    if steps > nodes.len() {
                        return Err(ClipError::Content("bones in a circle"));
                    }
                }
                Ok(SourceBone {
                    bone: HumanBone::Hips,
                    parent,
                    parent_turn,
                    rest: parent * locals[id].0,
                    rest_turn: parent_turn * locals[id].1,
                    local_rest: locals[id].0.translation.into(),
                    turns: None,
                    moves: None,
                })
            })
            .collect()
    }

    fn keys<const N: usize, T>(
        &self,
        sampler: &Value,
        make: impl Fn([f32; N]) -> T,
    ) -> Option<Keys<T>> {
        let times: Vec<f32> = self
            .numbers::<1>(&sampler["input"])?
            .into_iter()
            .map(|[t]| t)
            .collect();
        let mut values = self.numbers::<N>(&sampler["output"])?;
        // Tangents before and after every value; the values alone are close enough.
        if sampler["interpolation"] == "CUBICSPLINE" {
            values = values.into_iter().skip(1).step_by(3).collect();
        }
        let fine = !times.is_empty() && times.len() == values.len() && times.is_sorted();
        fine.then(|| Keys {
            times,
            values: values.into_iter().map(make).collect(),
        })
    }

    /// Reads an accessor with `N` numbers per element.
    fn numbers<const N: usize>(&self, accessor: &Value) -> Option<Vec<[f32; N]>> {
        let accessor = self.json["accessors"].get(index(accessor)?)?;
        let view = self.json["bufferViews"].get(index(&accessor["bufferView"])?)?;
        let wanted = ["SCALAR", "VEC2", "VEC3", "VEC4"].get(N.checked_sub(1)?)?;
        if accessor["type"] != *wanted
            || accessor["sparse"].is_object()
            || index(&view["buffer"]) != Some(0)
        {
            return None;
        }
        let (size, read): (usize, fn(&[u8]) -> f32) = match accessor["componentType"].as_i64()? {
            5126 => (4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            5122 => (2, |b| {
                (f32::from(i16::from_le_bytes([b[0], b[1]])) / 32767.0).max(-1.0)
            }),
            5120 => (1, |b| {
                (f32::from(i8::from_le_bytes([b[0]])) / 127.0).max(-1.0)
            }),
            _ => return None,
        };
        let from = index(&view["byteOffset"]).unwrap_or(0);
        let data = self
            .blob
            .get(from..from.checked_add(index(&view["byteLength"])?)?)?;
        let data = data.get(index(&accessor["byteOffset"]).unwrap_or(0)..)?;
        let stride = index(&view["byteStride"]).unwrap_or(size * N).max(1);
        let count = index(&accessor["count"])?;
        if count > data.len() {
            return None;
        }
        (0..count)
            .map(|i| {
                let element = data.get(i * stride..)?.get(..size * N)?;
                let mut out = [0.0; N];
                for (value, bytes) in out.iter_mut().zip(element.chunks_exact(size)) {
                    *value = read(bytes);
                }
                out.iter().all(|v| v.is_finite()).then_some(out)
            })
            .collect()
    }
}

fn local(node: &Value) -> (Affine3A, Quat) {
    let list = |name: &str| -> Option<Vec<f32>> {
        #[allow(clippy::cast_possible_truncation)]
        node[name]
            .as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect()
    };
    if let Some(matrix) = list("matrix").and_then(|m| <[f32; 16]>::try_from(m).ok()) {
        let whole = Affine3A::from_mat4(Mat4::from_cols_array(&matrix));
        return (whole, whole.to_scale_rotation_translation().1);
    }
    let vec3 = |name: &str, or: Vec3| {
        list(name)
            .and_then(|v| <[f32; 3]>::try_from(v).ok())
            .map_or(or, Vec3::from)
    };
    let turn = list("rotation")
        .and_then(|v| <[f32; 4]>::try_from(v).ok())
        .map_or(Quat::IDENTITY, Quat::from_array);
    let turn = if turn.length_squared() > 1e-6 {
        turn.normalize()
    } else {
        Quat::IDENTITY
    };
    let whole = Affine3A::from_scale_rotation_translation(
        vec3("scale", Vec3::ONE),
        turn,
        vec3("translation", Vec3::ZERO),
    );
    (whole, turn)
}

fn index(v: &Value) -> Option<usize> {
    usize::try_from(v.as_i64()?).ok()
}

/// How much of a clip the parts of the body keep (0 = rest pose, 1 = all).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Weights {
    pub(crate) hips_turn: f32,
    pub(crate) hips_move: f32,
    /// The way over the floor.
    pub(crate) hips_way: f32,
    pub(crate) legs: f32,
    pub(crate) fingers: f32,
}

impl Weights {
    pub(crate) const FULL: Self = Self {
        hips_turn: 1.0,
        hips_move: 1.0,
        hips_way: 0.0,
        legs: 1.0,
        fingers: 1.0,
    };

    fn of(&self, bone: HumanBone) -> f32 {
        match bone {
            HumanBone::Hips => self.hips_turn,
            b if b.is_leg() => self.legs,
            b if b.is_finger() => self.fingers,
            _ => 1.0,
        }
    }
}

/// A motion for one skeleton: local rotations, and positions of the hips.
#[derive(Debug, Clone)]
pub(crate) struct Clip {
    pub(crate) length: f32,
    turns: Vec<(NodeId, Keys<Quat>)>,
    hips: Option<(NodeId, Keys<Vec3>)>,
}

impl Clip {
    pub(crate) fn new(motion: &Motion, skeleton: &Skeleton, weights: &Weights) -> Self {
        let mut out = Self {
            length: motion.length,
            turns: Vec::new(),
            hips: None,
        };
        for source in &motion.bones {
            let Some(node) = skeleton.bone(source.bone) else {
                continue;
            };
            let parent = skeleton.parent(node);
            let rest = skeleton.rest[node];
            if let Some(keys) = &source.turns {
                let to_local = parent
                    .map_or(Quat::IDENTITY, |p| skeleton.rest_turns[p])
                    .inverse();
                let from_source = source.rest_turn.inverse() * skeleton.rest_turns[node];
                let weight = weights.of(source.bone);
                let turn = |q: &Quat| {
                    let local = (to_local * (source.parent_turn * *q * from_source)).normalize();
                    if weight < 1.0 {
                        rest.rotation.slerp(local, weight)
                    } else {
                        local
                    }
                };
                let values = keys.values.iter().map(turn).collect();
                out.turns.push((
                    node,
                    Keys {
                        times: keys.times.clone(),
                        values,
                    },
                ));
            }
            if source.bone == HumanBone::Hips
                && let Some(keys) = &source.moves
            {
                let high = source.rest.translation.y;
                let scale = if high > 0.01 {
                    skeleton.rest_at(node).y / high
                } else {
                    1.0
                };
                let to_local =
                    parent.map_or(Affine3A::IDENTITY, |p| skeleton.rest_globals[p].inverse());
                let lift = |at: &Vec3| {
                    let moved = source.parent.transform_vector3(*at - source.local_rest);
                    // Usually only up and down (bobbing, crouching).
                    let up = Vec3::Y * moved.y * weights.hips_move;
                    let way = moved.with_y(0.0) * weights.hips_way;
                    rest.translation + to_local.transform_vector3((up + way) * scale)
                };
                let values = keys.values.iter().map(lift).collect();
                out.hips = Some((
                    node,
                    Keys {
                        times: keys.times.clone(),
                        values,
                    },
                ));
            }
        }
        out
    }

    /// Turns the bones it knows from the pose they are in to that at `time`.
    pub(crate) fn write_over(&self, skeleton: &mut Skeleton, time: f32, weight: f32) {
        for (node, keys) in &self.turns {
            let (a, b, share) = keys.around(time);
            let turn = &mut skeleton.locals[*node].rotation;
            *turn = turn.slerp(a.slerp(b, share), weight);
        }
    }

    /// Writes the pose at `time` over the rest pose in `skeleton.locals`.
    pub(crate) fn write(&self, skeleton: &mut Skeleton, time: f32) {
        for (node, keys) in &self.turns {
            let (a, b, share) = keys.around(time);
            skeleton.locals[*node].rotation = a.slerp(b, share);
        }
        if let Some((node, keys)) = &self.hips {
            let (a, b, share) = keys.around(time);
            skeleton.locals[*node].translation = a.lerp(b, share);
        }
    }

    /// Height of the hips at the start, in model space.
    pub(crate) fn hips_height(&self, skeleton: &Skeleton) -> Option<f32> {
        let (node, keys) = self.hips.as_ref()?;
        let parent = skeleton
            .parent(*node)
            .map_or(Affine3A::IDENTITY, |p| skeleton.rest_globals[p]);
        Some(parent.transform_point3(*keys.values.first()?).y)
    }
}

#[cfg(test)]
mod tests {
    use super::{ClipError, Motion};

    #[test]
    fn broken_files_are_refused() {
        assert!(matches!(
            Motion::parse(b"not a clip"),
            Err(ClipError::Gltf(_))
        ));
        let whole = include_bytes!("../assets/quaternius-ual/ual_dance.vrma");
        // The bone names are there, the data of the keys is not.
        let json = usize::try_from(u32::from_le_bytes([
            whole[12], whole[13], whole[14], whole[15],
        ]))
        .expect("fits");
        let mut cut = whole[..20 + json + 8 + 64].to_vec();
        let total = u32::try_from(cut.len()).expect("fits").to_le_bytes();
        cut[8..12].copy_from_slice(&total);
        cut[20 + json..24 + json].copy_from_slice(&64u32.to_le_bytes());
        assert!(matches!(Motion::parse(&cut), Err(ClipError::Content(_))));
        assert!(Motion::parse(whole).is_ok_and(|m| m.length > 0.5 && m.bones.len() > 15));
    }
}
