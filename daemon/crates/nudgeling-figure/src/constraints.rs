//! Bones that follow others (`VRMC_node_constraint`): twisted forearms,
//! the folds of a skirt.

use glam::Quat;

use crate::model::{Constraint, ConstraintKind, Model};
use crate::skeleton::{Skeleton, arc};

#[derive(Debug, Clone)]
struct Follow {
    constraint: Constraint,
    /// Local rotations at rest, as in the file.
    rest: Quat,
    source_rest: Quat,
}

#[derive(Debug, Clone)]
pub(crate) struct Constraints(Vec<Follow>);

impl Constraints {
    pub(crate) fn new(model: &Model, skeleton: &Skeleton) -> Self {
        let mut open: Vec<Constraint> = model.constraints.clone();
        let mut order = Vec::with_capacity(open.len());
        // Those first that others depend on.
        while !open.is_empty() {
            let free = open.iter().position(|c| {
                open.iter()
                    .all(|other| other.node == c.node || !skeleton.is_within(c.source, other.node))
            });
            order.push(open.remove(free.unwrap_or(0)));
        }
        let rest = |node: usize| model.nodes[node].rest.rotation;
        let follow = |c: Constraint| Follow {
            constraint: c,
            rest: rest(c.node),
            source_rest: rest(c.source),
        };
        Self(order.into_iter().map(follow).collect())
    }

    pub(crate) fn apply(&self, skeleton: &mut Skeleton) {
        for Follow {
            constraint: c,
            rest,
            source_rest,
        } in &self.0
        {
            let source = skeleton.locals[c.source].rotation;
            let goal = match c.kind {
                ConstraintKind::Rotation => *rest * (source_rest.inverse() * source),
                ConstraintKind::Roll(axis) => {
                    // The source's turn, seen from the bone.
                    let turn = rest.inverse() * (source * source_rest.inverse()) * *rest;
                    *rest * (arc(axis, turn * axis).inverse() * turn)
                }
                ConstraintKind::Aim(axis) => {
                    let to = skeleton.at(c.source) - skeleton.at(c.node);
                    let parent = skeleton.parent_turn(c.node);
                    let straight = parent * *rest;
                    if to.length_squared() < 1e-10 {
                        *rest
                    } else {
                        parent.inverse() * arc(straight * axis, to) * straight
                    }
                }
            };
            skeleton.set_local_rotation(
                c.node,
                rest.slerp(goal.normalize(), c.weight.clamp(0.0, 1.0)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Constraints;
    use crate::model::{Constraint, ConstraintKind, Model, Node, Trs};
    use crate::skeleton::Skeleton;
    use glam::{Quat, Vec3};

    fn setup(kind: ConstraintKind, weight: f32) -> (Skeleton, Constraints) {
        let mut model = Model::default();
        for x in [0.0, 1.0, 2.0] {
            let rest = Trs {
                translation: Vec3::X * x,
                rotation: Quat::from_rotation_y(x),
                scale: Vec3::ONE,
            };
            model.nodes.push(Node {
                rest,
                ..Node::default()
            });
        }
        model.constraints.push(Constraint {
            node: 1,
            source: 2,
            weight,
            kind,
        });
        let skeleton = Skeleton::new(&model);
        let constraints = Constraints::new(&model, &skeleton);
        (skeleton, constraints)
    }

    #[test]
    fn a_roll_takes_over_the_twist_and_nothing_else() {
        let (mut skeleton, constraints) = setup(ConstraintKind::Roll(Vec3::X), 0.5);
        constraints.apply(&mut skeleton);
        assert!(
            skeleton.locals[1]
                .rotation
                .angle_between(skeleton.rest[1].rotation)
                < 1e-3,
            "rests with its source"
        );
        let axis = skeleton.rest[1].rotation * Vec3::X;
        // Seen from the common parent it twists around the same axis.
        skeleton.locals[2].rotation = Quat::from_axis_angle(axis, 0.8) * skeleton.rest[2].rotation;
        constraints.apply(&mut skeleton);
        let turned = skeleton.locals[1].rotation;
        assert!((turned.angle_between(skeleton.rest[1].rotation) - 0.4).abs() < 1e-3);
        assert!((turned * Vec3::X).distance(axis) < 1e-3, "the axis stays");
    }

    #[test]
    fn aims_at_its_source() {
        let (mut skeleton, constraints) = setup(ConstraintKind::Aim(Vec3::Z), 1.0);
        skeleton.move_to(2, Vec3::new(1.0, 3.0, 4.0));
        constraints.apply(&mut skeleton);
        assert!((skeleton.turn(1) * Vec3::Z).distance(Vec3::new(0.0, 0.6, 0.8)) < 1e-3);
    }

    #[test]
    fn copies_a_rotation() {
        let (mut skeleton, constraints) = setup(ConstraintKind::Rotation, 1.0);
        let by = Quat::from_rotation_z(0.6);
        skeleton.locals[2].rotation = skeleton.rest[2].rotation * by;
        constraints.apply(&mut skeleton);
        assert!(
            skeleton.locals[1]
                .rotation
                .angle_between(skeleton.rest[1].rotation * by)
                < 1e-3
        );
    }
}
