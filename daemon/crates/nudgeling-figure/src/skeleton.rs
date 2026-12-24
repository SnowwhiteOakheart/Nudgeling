//! The bones as posed right now. Every frame starts from the rest pose; clips
//! write local transforms, everything after that turns bones in model space.

use glam::{Affine3A, Quat, Vec3};

use crate::bones::HumanBone;
use crate::model::{Model, NodeId, Trs};

/// Arms this far from horizontal are at rest in an A-pose (radians).
const A_POSE: f32 = 0.35;

#[derive(Debug, Clone)]
pub(crate) struct Skeleton {
    parents: Vec<Option<NodeId>>,
    /// Nodes below each one, parents first.
    below: Vec<Vec<NodeId>>,
    human: Vec<Option<NodeId>>,
    /// Rest pose with the arms stretched to the sides.
    pub(crate) rest: Vec<Trs>,
    pub(crate) rest_globals: Vec<Affine3A>,
    pub(crate) rest_turns: Vec<Quat>,
    pub(crate) locals: Vec<Trs>,
    pub(crate) globals: Vec<Affine3A>,
    /// Rotations of the nodes in model space, without their scale.
    turns: Vec<Quat>,
}

impl Skeleton {
    pub(crate) fn new(model: &Model) -> Self {
        let count = model.nodes.len();
        let parents: Vec<Option<NodeId>> = model.nodes.iter().map(|n| n.parent).collect();
        let mut below = vec![Vec::new(); count];
        for id in 0..count {
            let mut at = parents[id];
            while let Some(p) = at {
                below[p].push(id);
                at = parents[p];
            }
        }
        let rest: Vec<Trs> = model.nodes.iter().map(|n| n.rest).collect();
        let mut out = Self {
            parents,
            below,
            human: HumanBone::ALL.iter().map(|b| model.bone(*b)).collect(),
            rest_globals: Vec::new(),
            rest_turns: Vec::new(),
            locals: rest.clone(),
            globals: vec![Affine3A::IDENTITY; count],
            turns: vec![Quat::IDENTITY; count],
            rest,
        };
        out.update();
        out.stretch_arms();
        out.rest.clone_from(&out.locals);
        out.rest_globals.clone_from(&out.globals);
        out.rest_turns.clone_from(&out.turns);
        out
    }

    /// All poses are made for a T-pose at rest; brings an A-pose there.
    fn stretch_arms(&mut self) {
        use HumanBone as B;
        for (chain, out) in [
            ([B::LeftUpperArm, B::LeftLowerArm, B::LeftHand], Vec3::X),
            (
                [B::RightUpperArm, B::RightLowerArm, B::RightHand],
                Vec3::NEG_X,
            ),
        ] {
            let [Some(upper), Some(lower), Some(hand)] = chain.map(|b| self.bone(b)) else {
                continue;
            };
            if (self.at(hand) - self.at(upper)).angle_between(out) < A_POSE {
                continue;
            }
            for (bone, child) in [(upper, lower), (lower, hand)] {
                let along = (self.at(child) - self.at(bone)).normalize_or(out);
                self.rotate(bone, Quat::from_rotation_arc(along, out));
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.parents.len()
    }

    pub(crate) fn bone(&self, bone: HumanBone) -> Option<NodeId> {
        self.human[bone as usize]
    }

    pub(crate) fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.parents[node]
    }

    pub(crate) fn first_child(&self, node: NodeId) -> Option<NodeId> {
        self.below[node]
            .iter()
            .copied()
            .find(|c| self.parents[*c] == Some(node))
    }

    /// Is `node` this one or below it?
    pub(crate) fn is_within(&self, node: NodeId, top: NodeId) -> bool {
        node == top || self.below[top].contains(&node)
    }

    /// Back to the rest pose; call `update` after changing the locals.
    pub(crate) fn reset(&mut self) {
        self.locals.copy_from_slice(&self.rest);
    }

    /// Computes all globals from the locals.
    pub(crate) fn update(&mut self) {
        for id in 0..self.len() {
            self.update_one(id);
        }
    }

    fn update_one(&mut self, id: NodeId) {
        let local = &self.locals[id];
        (self.globals[id], self.turns[id]) = match self.parents[id] {
            Some(p) => (
                self.globals[p] * local.affine(),
                (self.turns[p] * local.rotation).normalize(),
            ),
            None => (local.affine(), local.rotation),
        };
    }

    fn update_from(&mut self, id: NodeId) {
        self.update_one(id);
        for i in 0..self.below[id].len() {
            self.update_one(self.below[id][i]);
        }
    }

    /// Position in model space.
    pub(crate) fn at(&self, node: NodeId) -> Vec3 {
        self.globals[node].translation.into()
    }

    pub(crate) fn rest_at(&self, node: NodeId) -> Vec3 {
        self.rest_globals[node].translation.into()
    }

    /// Rotation in model space.
    pub(crate) fn turn(&self, node: NodeId) -> Quat {
        self.turns[node]
    }

    pub(crate) fn parent_turn(&self, node: NodeId) -> Quat {
        self.parents[node].map_or(Quat::IDENTITY, |p| self.turns[p])
    }

    pub(crate) fn set_local_rotation(&mut self, node: NodeId, rotation: Quat) {
        self.locals[node].rotation = rotation;
        self.update_from(node);
    }

    /// Sets the rotation in model space; the position stays.
    pub(crate) fn set_turn(&mut self, node: NodeId, turn: Quat) {
        let local = self.parent_turn(node).inverse() * turn;
        self.set_local_rotation(node, local.normalize());
    }

    /// Turns a node by `by` (model space) around itself.
    pub(crate) fn rotate(&mut self, node: NodeId, by: Quat) {
        self.set_turn(node, by * self.turns[node]);
    }

    pub(crate) fn rotate_bone(&mut self, bone: HumanBone, axis: Vec3, angle: f32) {
        if let Some(node) = self.bone(bone)
            && angle != 0.0
        {
            self.rotate(node, Quat::from_axis_angle(axis, angle));
        }
    }

    /// Moves a node to this place in model space; the rotation stays.
    pub(crate) fn move_to(&mut self, node: NodeId, at: Vec3) {
        self.locals[node].translation =
            self.parents[node].map_or(at, |p| self.globals[p].inverse().transform_point3(at));
        self.update_from(node);
    }
}

/// Shortest turn between two directions of any length.
pub(crate) fn arc(from: Vec3, to: Vec3) -> Quat {
    match (from.try_normalize(), to.try_normalize()) {
        (Some(from), Some(to)) => Quat::from_rotation_arc(from, to),
        _ => Quat::IDENTITY,
    }
}

#[cfg(test)]
mod tests {
    use super::Skeleton;
    use crate::bones::HumanBone;
    use crate::model::{Model, Node, Trs};
    use glam::{Quat, Vec3};

    /// A left arm hanging down by `angle`, with bones rolled anyhow.
    fn arm(angle: f32) -> Model {
        let mut model = Model::default();
        let bones = [
            HumanBone::LeftUpperArm,
            HumanBone::LeftLowerArm,
            HumanBone::LeftHand,
        ];
        let along = Vec3::new(angle.cos(), -angle.sin(), 0.0) * 0.25;
        let mut turn = Quat::IDENTITY;
        for (i, bone) in bones.into_iter().enumerate() {
            let step = if i == 0 { Vec3::Y } else { along };
            let roll = Quat::from_rotation_y(0.4 * (i as f32 + 1.0));
            let rest = Trs {
                translation: turn.inverse() * step,
                rotation: roll,
                scale: Vec3::ONE,
            };
            turn *= roll;
            model.nodes.push(Node {
                name: String::new(),
                parent: i.checked_sub(1),
                rest,
            });
            model.humanoid.insert(bone, i);
        }
        model
    }

    #[test]
    fn an_a_pose_is_brought_to_a_t_pose() {
        let skeleton = Skeleton::new(&arm(0.8));
        assert!(
            skeleton.rest_at(2).distance(Vec3::new(0.5, 1.0, 0.0)) < 1e-4,
            "{}",
            skeleton.rest_at(2)
        );
        let model = arm(0.1);
        assert_eq!(
            Skeleton::new(&model).rest[0],
            model.nodes[0].rest,
            "a T-pose stays as it is"
        );
    }

    #[test]
    fn turning_and_moving_in_model_space() {
        let mut skeleton = Skeleton::new(&arm(0.0));
        skeleton.rotate(0, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        assert!(skeleton.at(2).distance(Vec3::new(0.0, 1.5, 0.0)) < 1e-4);
        skeleton.move_to(1, Vec3::new(0.0, 1.0, 1.0));
        assert!(skeleton.at(2).distance(Vec3::new(0.0, 1.25, 1.0)) < 1e-4);
        skeleton.reset();
        skeleton.update();
        assert!(skeleton.at(2).distance(skeleton.rest_at(2)) < 1e-5);
    }
}
