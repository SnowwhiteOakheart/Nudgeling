//! Bones that swing: hair, skirt, ears (`VRMC_springBone`). Simulated in world
//! space, so that walking and being carried move them too.
//!
//! Most figures name their root as the `center` of all springs, which would
//! take the movement of the whole figure out again. Here a center only takes
//! out what the clips do to it.

use glam::{Affine3A, Vec3};

use crate::bones::HumanBone;
use crate::model::{Model, NodeId};
use crate::skeleton::{Skeleton, arc};

mod skirt;
use skirt::Skirt;

/// Length of the end beyond the last joint of an open chain (m).
const OPEN_END: f32 = 0.07;
/// Longer frames count as this long (s) ...
const MAX_DELTA: f32 = 0.05;
/// ... and after a pause like this the springs start at rest.
const PAUSE: f32 = 0.5;
/// The figure was put somewhere else if it moves this far in one frame (m).
const TELEPORT: f32 = 0.5;

#[derive(Debug, Clone)]
struct Joint {
    node: NodeId,
    /// Direction to the next joint in its own space, and how far that is.
    axis: Vec3,
    length: f32,
    hit_radius: f32,
    stiffness: f32,
    gravity: Vec3,
    drag: f32,
    /// End of the bone now and a frame ago, in the world.
    tail: Vec3,
    before: Vec3,
}

#[derive(Debug, Clone)]
struct Chain {
    joints: Vec<Joint>,
    /// Indices into [`Springs::colliders`].
    colliders: Vec<usize>,
    /// Hair and loose sleeves always hang to the ground, other clothes do not,
    /// see [`Springs::update`].
    is_free: bool,
    /// Clothes that sink down on a figure that lies. Those on the shins stay in
    /// shape, the shins are in the air.
    is_limp: bool,
    /// Loose sleeves: they lie on the floor around the hands.
    is_sleeve: bool,
    center: Option<NodeId>,
    /// Where the center was a frame ago, model space.
    center_before: Affine3A,
}

/// What clothes feel of a body that turns over. They are moved as if it stood
/// upright and get this on top. As it is a share of what holds them in shape,
/// they swing and flare but never fall over.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Whirl {
    /// The body turns around this place, in the world of the upright body.
    pub(crate) center: Vec3,
    /// How fast, around which axis (radians/s).
    pub(crate) speed: Vec3,
    /// 0 = upright, 1 = upside down.
    pub(crate) over: f32,
    /// How limp clothes are on a figure that lies: they sink down.
    pub(crate) lies: f32,
    /// How far it lies, and the height of what it lies on: clothes spread out
    /// there.
    pub(crate) rests: f32,
    /// So far outside of its bones is the cloth of a skirt. Limp it sinks onto
    /// the legs, although the bones are in them then.
    pub(crate) slack: f32,
    pub(crate) floor: f32,
    /// Hair lies this low.
    pub(crate) ground: f32,
}

impl Whirl {
    /// Force on cloth at `at`, for a stiffness of 1.
    fn force(&self, at: Vec3) -> Vec3 {
        /// Wind of the turn per m/s, and the most of it.
        const DRAG: f32 = 0.07;
        const MOST: f32 = 0.22;
        /// Upside down it weighs the other way.
        const SAGS: f32 = 0.18;
        /// Lying they are limp.
        const SINKS: f32 = 1.1;
        let wind = -self.speed.cross(at - self.center) * DRAG;
        let weight = SAGS * self.over - SINKS * self.lies;
        wind.clamp_length_max(MOST) + Vec3::Y * weight
    }
}

#[derive(Debug, Clone, Copy)]
struct Collider {
    node: NodeId,
    offset: Vec3,
    tail: Option<Vec3>,
    radius: f32,
    /// This frame, in the world: of the body as it is, and upright.
    at: [(Vec3, Vec3); 2],
}

/// Shorter frames (s) are put together with the next one.
const SHORTEST: f32 = 0.002;
/// So many times longer than the last frame another one counts at most.
const MOST_PACE: f32 = 4.0;

#[derive(Debug, Clone)]
pub(crate) struct Springs {
    skirt: Skirt,
    chains: Vec<Chain>,
    colliders: Vec<Collider>,
    root: Vec3,
    fresh: bool,
    /// Length of the last frame.
    last: f32,
    /// Of frames too short to count, made up for by the next one.
    owed: f32,
}

impl Springs {
    pub(crate) fn new(model: &Model, skeleton: &Skeleton) -> Self {
        let mut colliders = Vec::new();
        let groups: Vec<std::ops::Range<usize>> = model
            .collider_groups
            .iter()
            .map(|group| {
                let from = colliders.len();
                colliders.extend(group.iter().map(|c| Collider {
                    node: c.node,
                    offset: c.offset,
                    tail: c.tail,
                    radius: c.radius,
                    at: [(Vec3::ZERO, Vec3::ZERO); 2],
                }));
                from..colliders.len()
            })
            .collect();
        let chains = model
            .springs
            .iter()
            .map(|spring| {
                let swinging = spring
                    .joints
                    .len()
                    .saturating_sub(usize::from(!spring.open_end));
                let joints = (0..swinging).filter_map(|i| {
                    let s = &spring.joints[i];
                    let next = spring.joints.get(i + 1).map(|n| skeleton.rest_at(n.node));
                    let at = skeleton.rest_at(s.node);
                    // The end goes on in the direction the bone comes from.
                    let to = next.unwrap_or_else(|| {
                        let from = skeleton
                            .parent(s.node)
                            .map_or(at - Vec3::NEG_Y, |p| skeleton.rest_at(p));
                        at + (at - from).normalize_or(Vec3::NEG_Y) * OPEN_END
                    });
                    let axis =
                        (skeleton.rest_turns[s.node].inverse() * (to - at)).try_normalize()?;
                    Some(Joint {
                        node: s.node,
                        axis,
                        length: to.distance(at),
                        hit_radius: s.hit_radius,
                        stiffness: s.stiffness,
                        gravity: s.gravity_dir * s.gravity_power,
                        drag: s.drag.clamp(0.0, 1.0),
                        tail: Vec3::ZERO,
                        before: Vec3::ZERO,
                    })
                });
                let mut own: Vec<usize> = spring
                    .collider_groups
                    .iter()
                    .filter_map(|g| groups.get(*g))
                    .cloned()
                    .flatten()
                    .collect();
                own.sort_unstable();
                own.dedup();
                let head = skeleton.bone(HumanBone::Head);
                let first = spring.joints.first().map(|j| j.node);
                let is_hair = head
                    .zip(first)
                    .is_none_or(|(head, first)| skeleton.is_within(first, head));
                let is_sleeve = spring.name == crate::sleeves::SLEEVE;
                let on_shin = [HumanBone::LeftLowerLeg, HumanBone::RightLowerLeg]
                    .into_iter()
                    .filter_map(|bone| skeleton.bone(bone))
                    .any(|shin| first.is_some_and(|first| skeleton.is_within(first, shin)));
                Chain {
                    is_limp: !is_hair && !is_sleeve && !on_shin,
                    is_free: is_hair || is_sleeve,
                    is_sleeve,
                    joints: joints.collect(),
                    colliders: own,
                    center: spring.center,
                    center_before: Affine3A::IDENTITY,
                }
            })
            .collect();
        Self {
            skirt: Skirt::new(model, skeleton),
            chains,
            colliders,
            root: Vec3::ZERO,
            fresh: true,
            last: 0.0,
            owed: 0.0,
        }
    }

    /// Starts at rest in the next frame.
    pub(crate) fn reset(&mut self) {
        self.fresh = true;
    }

    /// `root`: from model space to the world. The springs' bones must be in
    /// their rest pose, everything else as it is this frame.
    ///
    /// `upright`: the same as `root` without a flip or handstand. Clothes use
    /// that frame and the `whirl`, with an extra bend towards world gravity
    /// for skirt folds.
    pub(crate) fn update(
        &mut self,
        skeleton: &mut Skeleton,
        root: &Affine3A,
        upright: &Affine3A,
        whirl: Whirl,
        delta: f32,
    ) {
        let at = Vec3::from(upright.translation);
        let fresh = self.fresh || delta > PAUSE || self.root.distance(at) > TELEPORT;
        self.root = at;
        self.fresh = false;
        if fresh {
            (self.last, self.owed) = (0.0, 0.0);
        }
        // Input draws at once, maybe only a moment after the last frame. A way
        // that short tells nothing about the speed.
        let delta = delta.max(0.0) + self.owed;
        let (delta, owed) = if delta < SHORTEST && !fresh {
            (0.0, delta)
        } else {
            (delta.min(MAX_DELTA), 0.0)
        };
        self.owed = owed;
        let frames = delta * 60.0;
        // The last way was made in another time.
        let pace = if self.last > 0.0 {
            (delta / self.last).min(MOST_PACE)
        } else {
            1.0
        };
        if delta > 0.0 {
            self.last = delta;
        }
        let roots = [root, upright];
        for c in &mut self.colliders {
            c.at = roots.map(|root| {
                let to_world = *root * skeleton.globals[c.node];
                let at = to_world.transform_point3(c.offset);
                (at, c.tail.map_or(at, |t| to_world.transform_point3(t)))
            });
        }
        self.skirt.update(skeleton, root, whirl.over, delta, fresh);
        let torso = self.skirt.torso(skeleton, upright);
        for (index, chain) in self.chains.iter_mut().enumerate() {
            let which = usize::from(!chain.is_free);
            let root = roots[which];
            let from_world = root.inverse();
            let root_turn = root.to_scale_rotation_translation().1;
            let center = chain
                .center
                .map_or(Affine3A::IDENTITY, |c| skeleton.globals[c]);
            let carried = *root * center * chain.center_before.inverse() * from_world;
            chain.center_before = center;
            let bend = self.skirt.bend(index);
            for (row, joint) in chain.joints.iter_mut().enumerate() {
                let from = root.transform_point3(skeleton.at(joint.node));
                let rest_turn = root_turn * skeleton.turn(joint.node);
                let straight = rest_turn * joint.axis;
                if fresh {
                    joint.tail = from + straight * joint.length;
                    joint.before = joint.tail;
                }
                let (mut tail, mut before) = (joint.tail, joint.before);
                if chain.center.is_some() && !fresh {
                    tail = carried.transform_point3(tail);
                    before = carried.transform_point3(before);
                }
                // Bend the spring target before resolving leg contacts. Each
                // row already inherits the rotation of the one above it.
                let target = if let Some((axis, angle)) = bend {
                    let share = match row {
                        0 => 0.76,
                        1 => 0.24,
                        _ => 0.0,
                    };
                    glam::Quat::from_axis_angle(root_turn * axis, angle * share) * straight
                } else {
                    straight
                };
                let mut force = target * joint.stiffness + joint.gravity;
                if !chain.is_free {
                    let whirl = Whirl {
                        lies: if chain.is_limp { whirl.lies } else { 0.0 },
                        ..whirl
                    };
                    let wind = bend.map_or(1.0, |(_, angle)| (1.0 - angle * 2.0).max(0.0));
                    force += whirl.force(from) * joint.stiffness * wind;
                }
                let drag = bend.map_or(joint.drag, |(_, angle)| {
                    joint.drag.max((angle * 2.0).min(0.35))
                });
                // As at 60 frames a second, whatever the monitor does.
                let inertia = if delta > 0.0 {
                    (1.0 - drag).max(0.0).powf(frames) * pace
                } else {
                    0.0
                };
                let next = tail + (tail - before) * inertia + force * delta * frames;
                let mut next = from + (next - from).normalize_or(straight) * joint.length;
                let slack = if chain.is_limp {
                    whirl.slack * whirl.lies
                } else {
                    0.0
                };
                for c in &chain.colliders {
                    next = self.colliders[*c].push(
                        which,
                        next,
                        joint.hit_radius - slack,
                        from,
                        joint.length,
                        straight,
                    );
                }
                if bend.is_some()
                    && let Some(body) = &torso
                {
                    next = body.push(which, next, joint.hit_radius, from, joint.length, straight);
                }
                if chain.is_limp && whirl.rests > 0.0 {
                    next = spread_out(next, from, whirl, joint.length);
                }
                if chain.is_free && !chain.is_sleeve && whirl.rests > 0.0 {
                    let floor = whirl.ground.min(from.y);
                    next = spread_out(next, from, Whirl { floor, ..whirl }, joint.length);
                }
                if chain.is_sleeve {
                    next = crate::sleeves::above_floor(next, from, at.y, joint.length, straight);
                }
                if !next.is_finite() {
                    next = from + straight * joint.length;
                }
                if delta > 0.0 {
                    before = tail;
                    tail = next;
                }
                (joint.tail, joint.before) = (tail, before);
                let swung = arc(straight, next - from) * rest_turn;
                skeleton.set_turn(joint.node, (root_turn.inverse() * swung).normalize());
            }
        }
    }
}

/// Cloth on a figure that lies does not hang below what it lies on, even if it
/// begins there.
fn spread_out(end: Vec3, from: Vec3, whirl: Whirl, length: f32) -> Vec3 {
    let up = whirl.floor - end.y;
    if up <= 0.0 {
        return end;
    }
    let rise = (end.y - from.y + up * whirl.rests).clamp(-length, length * 0.7);
    let wide = (length * length - rise * rise).max(0.0).sqrt();
    let out = (end - from).with_y(0.0).try_normalize().unwrap_or(Vec3::X);
    from + out * wide + Vec3::Y * rise
}

impl Collider {
    /// Moves the end of a bone out of the sphere or capsule.
    fn push(
        &self,
        which: usize,
        tail: Vec3,
        hit_radius: f32,
        from: Vec3,
        length: f32,
        straight: Vec3,
    ) -> Vec3 {
        let (at, to) = self.at[which];
        let radius = self.radius + hit_radius;
        let span = to - at;
        let share = if span.length_squared() > 1e-10 {
            ((tail - at).dot(span) / span.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let middle = at + span * share;
        let away = tail - middle;
        if radius <= 0.0 || away.length_squared() > radius * radius {
            return tail;
        }
        let out = middle + away.normalize_or(straight) * radius;
        from + (out - from).normalize_or(straight) * length
    }
}

/// End of the last bone of a chain.
#[cfg(test)]
pub(crate) fn tail_of(springs: &Springs, chain: usize) -> Option<Vec3> {
    springs.chains.get(chain)?.joints.last().map(|j| j.tail)
}

#[cfg(test)]
mod tests {
    use super::{Springs, Whirl, tail_of};
    use crate::model::{Collider, Model, Node, SpringChain, SpringJoint, Trs};
    use crate::skeleton::Skeleton;
    use glam::{Affine3A, Quat, Vec3};

    /// Three joints hanging sideways from a head, so that gravity pulls them down.
    fn strand(gravity: f32, stiffness: f32) -> Model {
        let mut model = Model::default();
        for i in 0..4usize {
            let step = if i == 0 {
                Vec3::new(0.0, 1.5, 0.0)
            } else {
                Vec3::X * 0.1
            };
            let rest = Trs {
                translation: step,
                ..Trs::default()
            };
            model.nodes.push(Node {
                name: String::new(),
                parent: i.checked_sub(1),
                rest,
            });
        }
        let joint = |node| SpringJoint {
            node,
            hit_radius: 0.01,
            stiffness,
            gravity_power: gravity,
            gravity_dir: Vec3::NEG_Y,
            drag: 0.4,
        };
        model.springs.push(SpringChain {
            joints: (1..4).map(joint).collect(),
            open_end: true,
            ..SpringChain::default()
        });
        model
    }

    #[test]
    fn snowwhite_hem_drops_in_a_handstand_and_recovers() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../avatars/snowwhite_oakheart.vrm");
        let model = crate::load_file(&file).expect("bundled Snowwhite");
        let mut skeleton = Skeleton::new(&model);
        let mut springs = Springs::new(&model, &skeleton);
        let hems: Vec<_> = model
            .springs
            .iter()
            .filter(|s| s.name == "Skirt")
            .map(|s| s.joints[2].node)
            .collect();
        assert!(!hems.is_empty());
        let upright = Affine3A::IDENTITY;
        let inverted = Affine3A::from_rotation_x(std::f32::consts::PI);
        for fps in [30_u16, 60, 120] {
            springs.reset();
            let mut pose = |root, over, frames| {
                for _ in 0..frames {
                    skeleton.reset();
                    skeleton.update();
                    springs.update(
                        &mut skeleton,
                        &root,
                        &upright,
                        Whirl {
                            over,
                            ..Whirl::default()
                        },
                        1.0 / f32::from(fps),
                    );
                }
                // Inverted, positive model Y points towards the floor.
                hems.iter().map(|&id| skeleton.at(id).y).sum::<f32>()
                    / f32::from(u16::try_from(hems.len()).expect("hem count"))
            };
            let start = pose(upright, 0.0, fps);
            let first = pose(inverted, 1.0, 1);
            let held = pose(inverted, 1.0, fps * 2);
            let end = pose(upright, 0.0, fps * 2);
            assert!(
                first < held && held > start + 0.20,
                "{fps}: {start} {first} {held}"
            );
            assert!((end - start).abs() < 0.005, "{fps}: {start} {end}");
        }
    }

    /// How far the springs carry the front of the chest while she hops in the rhythm
    /// of a walk: all of it in this look, and the brooch and the cloth around it.
    fn chest_swing(model: &Model, look: usize) -> (f32, Vec3, Vec3) {
        let mut skeleton = Skeleton::new(model);
        let mut springs = Springs::new(model, &skeleton);
        let mut most = (0.0_f32, Vec3::ZERO, Vec3::ZERO);
        for frame in 0..240_u16 {
            let time = f32::from(frame) / 60.0;
            let up = (time * 2.0 * std::f32::consts::TAU).sin() * 0.02;
            let root = Affine3A::from_translation(Vec3::Y * up);
            skeleton.reset();
            skeleton.update();
            let still = skeleton.globals.clone();
            springs.update(&mut skeleton, &root, &root, Whirl::default(), 1.0 / 60.0);
            skeleton.update();
            let (mut brooch, mut cloth) = (Vec::new(), Vec::new());
            for primitive in model.primitives.iter().filter(|p| p.is_in(look)) {
                let mesh = &model.instances[primitive.instance];
                let Some(skin) = mesh.skin.map(|skin| &model.skins[skin]) else {
                    continue;
                };
                let is_brooch = model.nodes[mesh.node].name.contains("Chest_Gem");
                for ((at, joints), weights) in primitive
                    .positions
                    .iter()
                    .zip(&primitive.joints)
                    .zip(&primitive.weights)
                {
                    if !(1.19..1.29).contains(&at.y) || at.z < 0.05 || at.x.abs() > 0.1 {
                        continue;
                    }
                    let way: Vec3 = joints
                        .iter()
                        .zip(weights.to_array())
                        .map(|(joint, weight)| {
                            let node = skin.joints[usize::from(*joint)];
                            let bind = Affine3A::from_mat4(skin.inverse_binds[usize::from(*joint)]);
                            let to =
                                |globals: &[Affine3A]| (globals[node] * bind).transform_point3(*at);
                            (to(&skeleton.globals) - to(&still)) * weight
                        })
                        .sum();
                    if is_brooch {
                        brooch.push(way);
                    } else if model.nodes[mesh.node].name.starts_with("Body") {
                        most.0 = most.0.max(way.length());
                        if at.x.abs() < 0.03 && at.z > 0.12 {
                            cloth.push(way);
                        }
                    }
                }
            }
            let mean = |ways: &[Vec3]| {
                let count = u16::try_from(ways.len()).expect("few points").max(1);
                ways.iter().sum::<Vec3>() / f32::from(count)
            };
            let (brooch, cloth) = (mean(&brooch), mean(&cloth));
            if cloth.length() > most.2.length() {
                (most.1, most.2) = (brooch, cloth);
            }
        }
        most
    }

    #[test]
    fn the_chest_swings_in_every_look_and_the_brooch_with_it() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../avatars/snowwhite_oakheart.vrm");
        let model = crate::load_file(&file).expect("bundled Snowwhite");
        let (dress, brooch, cloth) = chest_swing(&model, 0);
        println!("dress {dress} brooch {brooch} on {cloth}");
        assert!(dress > 0.003, "{dress}");
        assert!(
            brooch.distance(cloth) < cloth.length() * 0.35,
            "{brooch} on {cloth}"
        );
        for (before, name) in model.looks.iter().enumerate() {
            let (swing, ..) = chest_swing(&model, before + 1);
            println!("{name} {swing}");
            assert!(
                (0.45..1.3).contains(&(swing / dress)),
                "{name}: {swing}, dress: {dress}"
            );
        }
    }

    #[test]
    fn clothes_swing_along_but_never_fall_over() {
        let whirl = |speed: f32, over| Whirl {
            center: Vec3::ZERO,
            speed: Vec3::X * speed,
            over,
            ..Whirl::default()
        };
        let hem = Vec3::new(0.1, -0.3, 0.1);
        assert_eq!(whirl(0.0, 0.0).force(hem), Vec3::ZERO);
        let (one, other) = (whirl(5.0, 0.0).force(hem), whirl(-5.0, 0.0).force(hem));
        assert!(one.z * other.z < 0.0, "against the turn");
        for speed in [0.0, 3.0, 15.0, 500.0] {
            assert!(whirl(speed, 1.0).force(hem).length() < 0.41);
        }
    }

    fn run(springs: &mut Springs, skeleton: &mut Skeleton, root: Affine3A, frames: usize) {
        for _ in 0..frames {
            skeleton.reset();
            skeleton.update();
            springs.update(skeleton, &root, &root, Whirl::default(), 1.0 / 60.0);
        }
    }

    #[test]
    fn a_strand_falls_settles_and_keeps_its_length() {
        let model = strand(1.0, 0.05);
        let mut skeleton = Skeleton::new(&model);
        let mut springs = Springs::new(&model, &skeleton);
        run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 400);
        let settled = tail_of(&springs, 0).expect("a tail");
        assert!(settled.y < 1.3, "hangs down: {settled}");
        assert!((skeleton.at(3).distance(skeleton.at(2)) - 0.1).abs() < 1e-4);
        run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 1);
        assert!(
            tail_of(&springs, 0).expect("a tail").distance(settled) < 1e-3,
            "comes to rest"
        );
    }

    #[test]
    fn moving_the_figure_drags_the_strand_behind() {
        let model = strand(0.0, 1.0);
        let mut skeleton = Skeleton::new(&model);
        let mut springs = Springs::new(&model, &skeleton);
        run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 10);
        let tip = skeleton.at(3);
        for i in 1..=10u8 {
            run(
                &mut springs,
                &mut skeleton,
                Affine3A::from_translation(Vec3::Z * 0.03 * f32::from(i)),
                1,
            );
        }
        assert!(
            skeleton.at(3).z < tip.z - 0.01,
            "stays behind: {}",
            skeleton.at(3)
        );
        // Far away in one frame: at rest there, no wild swing.
        run(
            &mut springs,
            &mut skeleton,
            Affine3A::from_translation(Vec3::X * 50.0),
            1,
        );
        assert!(
            skeleton.at(3).distance(tip) < 1e-3,
            "{} {tip}",
            skeleton.at(3)
        );
    }

    /// Every key pressed in the menu draws a frame of its own.
    #[test]
    fn frames_in_between_do_not_fling_the_strand_away() {
        let model = strand(1.0, 0.2);
        let far = |extra: &[f32]| {
            let mut skeleton = Skeleton::new(&model);
            let mut springs = Springs::new(&model, &skeleton);
            run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 10);
            let mut most: f32 = 0.0;
            for i in 1..=40u8 {
                let root = Affine3A::from_translation(Vec3::Z * 0.01 * f32::from(i));
                for &delta in extra.iter().chain(&[1.0 / 60.0]) {
                    skeleton.reset();
                    skeleton.update();
                    springs.update(&mut skeleton, &root, &root, Whirl::default(), delta);
                    let rest = root.transform_point3(Vec3::ZERO);
                    let tail = tail_of(&springs, 0).expect("a tail") - rest;
                    most = most.max(tail.z.abs());
                }
            }
            most
        };
        let calm = far(&[]);
        for extra in [&[1e-5][..], &[1e-4, 3e-5], &[0.0], &[0.0015]] {
            let most = far(extra);
            assert!(most < calm * 1.3, "{extra:?}: {most} instead of {calm}");
        }
    }

    /// The center takes out what a clip does to it, not where the figure goes.
    #[test]
    fn a_center_only_counts_inside_of_the_figure() {
        let mut model = strand(0.0, 1.0);
        model.springs[0].center = Some(0);
        let mut skeleton = Skeleton::new(&model);
        let mut springs = Springs::new(&model, &skeleton);
        run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 10);
        for i in 1..=10u8 {
            let by = Vec3::Z * 0.03 * f32::from(i);
            skeleton.reset();
            skeleton.locals[0].translation += by;
            skeleton.update();
            springs.update(
                &mut skeleton,
                &Affine3A::IDENTITY,
                &Affine3A::IDENTITY,
                Whirl::default(),
                1.0 / 60.0,
            );
            assert!(
                (skeleton.at(3).z - by.z).abs() < 1e-4,
                "moves along with its center"
            );
        }
        let mut springs = Springs::new(&model, &skeleton);
        run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 1);
        run(
            &mut springs,
            &mut skeleton,
            Affine3A::from_translation(Vec3::Z * 0.03),
            1,
        );
        assert!(skeleton.at(3).z < -0.005, "stays behind the figure");
    }

    #[test]
    fn a_turned_figure_swings_the_same() {
        let model = strand(1.0, 0.2);
        let root = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(2.0),
            Vec3::new(3.0, 0.0, 1.0),
        );
        let ends: Vec<Vec3> = [Affine3A::IDENTITY, root]
            .into_iter()
            .map(|root| {
                let mut skeleton = Skeleton::new(&model);
                let mut springs = Springs::new(&model, &skeleton);
                run(&mut springs, &mut skeleton, root, 60);
                skeleton.at(3)
            })
            .collect();
        assert!(ends[0].distance(ends[1]) < 1e-3, "{ends:?}");
    }

    #[test]
    fn stays_outside_of_spheres_and_capsules() {
        for tail in [None, Some(Vec3::new(0.3, -0.12, 0.0))] {
            let mut model = strand(2.0, 0.0);
            let below = Vec3::new(0.05, -0.12, 0.0);
            model.collider_groups.push(vec![Collider {
                node: 0,
                offset: below,
                radius: 0.08,
                tail,
            }]);
            model.springs[0].collider_groups.push(0);
            let mut skeleton = Skeleton::new(&model);
            let mut springs = Springs::new(&model, &skeleton);
            run(&mut springs, &mut skeleton, Affine3A::IDENTITY, 300);
            let middle = Vec3::Y * 1.5 + below;
            for node in [2, 3] {
                let at = skeleton.at(node);
                let nearest = tail.map_or(middle, |t| {
                    Vec3::new(at.x.clamp(below.x, t.x), middle.y, 0.0)
                });
                assert!(at.distance(nearest) > 0.08, "{node} is inside: {at}");
            }
        }
    }
}
