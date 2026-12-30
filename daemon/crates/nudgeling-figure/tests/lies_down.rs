//! Lying down and yoga with the figures that come with the program.

use glam::Vec3;
use nudgeling_figure::rig::{BodyState, Rig};
use nudgeling_figure::{Avatar, HumanBone as B};

const FIGURES: [&str; 5] = [
    "finn_flinkfuss",
    "leo_winter",
    "lyra_sternenhain",
    "nia_quill",
    "snowwhite_oakheart",
];

#[test]
fn the_elbows_carry_the_head_and_no_cloth_hangs_down() {
    for name in FIGURES {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../../avatars/{name}.vrm"));
        let model = nudgeling_figure::load_file(&file).expect("bundled figure");
        let mut avatar = Avatar::new(model).expect("rig");
        avatar.set_facing(0.86);
        avatar.set_body_state(BodyState::LieOnBelly);
        for _ in 0..240 {
            avatar.update(1.0 / 60.0);
        }
        let (height, pose, model) = (avatar.height(), avatar.pose(), avatar.model());
        let up = |node: usize| {
            let at = Vec3::from(pose.globals[node].translation);
            pose.root.transform_point3(at).y / height
        };
        let bone = |bone| up(model.bone(bone).expect("bone"));
        for elbow in [B::LeftLowerArm, B::RightLowerArm] {
            let above = bone(elbow);
            // An arm is about 0.02 thick there: more, and it hovers.
            assert!((0.01..0.045).contains(&above), "{name}: elbow at {above}");
        }
        assert!((0.15..0.35).contains(&bone(B::Head)), "{name}");
        for spring in &model.springs {
            for joint in &spring.joints {
                let above = up(joint.node);
                let node = &model.nodes[joint.node].name;
                assert!(above > -0.03, "{name}: {node} hangs down {above}");
            }
        }
    }
}

/// Heights above the floor in body heights, after `seconds` in this pose.
fn heights(name: &str, state: BodyState, facing: f32, seconds: f32, bones: &[B]) -> Vec<f32> {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../../avatars/{name}.vrm"));
    let model = nudgeling_figure::load_file(&file).expect("bundled figure");
    let mut avatar = Avatar::new(model).expect("rig");
    avatar.set_facing(facing);
    avatar.set_body_state(state);
    let mut time = 0.0;
    while time < seconds {
        avatar.update(1.0 / 30.0);
        time += 1.0 / 30.0;
    }
    let (height, pose, model) = (avatar.height(), avatar.pose(), avatar.model());
    let up = |bone: &B| {
        let node = model.bone(*bone).expect("bone");
        let at = Vec3::from(pose.globals[node].translation);
        pose.root.transform_point3(at).y / height
    };
    bones.iter().map(up).collect()
}

#[test]
fn lies_flat_and_sits_cross_legged_on_the_floor() {
    for name in FIGURES {
        let bones = [B::Head, B::Hips, B::LeftFoot, B::RightFoot, B::LeftHand];
        let flat = heights(name, BodyState::LieOnBack, 0.86, 4.0, &bones);
        assert!(
            flat.iter().all(|up| (0.0..0.2).contains(up)),
            "{name}: {flat:?}"
        );
        for state in [BodyState::SitCrossed, BodyState::Meditate] {
            let sits = heights(name, state, 0.0, 4.0, &bones);
            assert!((0.05..0.16).contains(&sits[1]), "{name}: {sits:?}");
            assert!((0.35..0.62).contains(&sits[0]), "{name}: {sits:?}");
            assert!(
                (sits[2..4].iter()).all(|up| (0.01..0.1).contains(up)),
                "{name}: {sits:?}"
            );
        }
    }
}

#[test]
fn lies_on_its_belly_and_on_both_sides() {
    let bones = [
        B::Head,
        B::Hips,
        B::LeftFoot,
        B::RightFoot,
        B::LeftHand,
        B::RightHand,
        B::LeftLowerArm,
        B::RightLowerArm,
    ];
    let side = |away, curls| BodyState::LieOnSide { away, curls };
    for name in FIGURES {
        for facing in [0.86, -0.86] {
            let front = heights(name, BodyState::LieOnFront, facing, 4.0, &bones);
            assert!(
                front.iter().all(|up| (0.0..0.17).contains(up)),
                "{name}: {front:?}"
            );
            for away in [false, true] {
                let up = heights(name, side(away, false), facing, 4.0, &bones);
                assert!((0.17..0.4).contains(&up[0]), "{name}: propped up {up:?}");
                assert!(up.iter().all(|up| *up > 0.0), "{name}: {up:?}");
                let up = heights(name, side(away, true), facing, 4.0, &bones);
                assert!((0.05..0.17).contains(&up[0]), "{name}: curled up {up:?}");
                assert!(up.iter().all(|up| *up > 0.0), "{name}: {up:?}");
            }
        }
    }
}

/// A bell around the hips is no belly.
#[test]
fn a_skirt_lies_on_the_body() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../avatars/snowwhite_oakheart.vrm");
    let model = nudgeling_figure::load_file(&file).expect("bundled figure");
    let mut avatar = Avatar::new(model).expect("rig");
    avatar.set_facing(0.86);
    avatar.set_body_state(BodyState::LieOnBack);
    for _ in 0..240 {
        avatar.update(1.0 / 60.0);
    }
    let (height, pose, model) = (avatar.height(), avatar.pose(), avatar.model());
    for (node, global) in model.nodes.iter().zip(&pose.globals) {
        // Those of the row above move nothing.
        if node.name.contains("_Skirt") && !node.name.contains("0_") {
            let up = pose.root.transform_point3(global.translation.into()).y / height;
            // The front panels hang from the thighs and lie on top of them.
            let highest = if node.name.contains("Front") {
                0.185
            } else {
                0.155
            };
            assert!(up < highest, "{} stands up: {up}", node.name);
        }
    }
}

#[test]
fn every_yoga_pose_has_a_foot_on_the_floor() {
    let bones = [B::LeftFoot, B::RightFoot, B::LeftHand, B::RightHand];
    for name in FIGURES {
        let mut highest = 0.0f32;
        for pose in 0..8u8 {
            let at = heights(
                name,
                BodyState::Yoga,
                0.0,
                f32::from(pose) * 7.0 + 5.0,
                &bones,
            );
            let (left, right) = (at[0], at[1]);
            assert!(left.min(right) < 0.11, "{name} {pose}: {at:?}");
            assert!(at.iter().all(|up| *up > 0.0), "{name} {pose}: {at:?}");
            highest = highest.max(at[2]);
        }
        assert!(highest > 1.0, "{name}: the arms go up, {highest}");
    }
}

#[test]
fn it_sits_up_to_eat_and_stays_on_the_ground() {
    let lying = [
        BodyState::LieOnBelly,
        BodyState::LieOnFront,
        BodyState::LieOnBack,
        BodyState::LieOnSide {
            away: false,
            curls: false,
        },
    ];
    for name in ["lyra_sternenhain", "snowwhite_oakheart"] {
        for state in lying {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../../avatars/{name}.vrm"));
            let model = nudgeling_figure::load_file(&file).expect("bundled figure");
            let mut avatar = Avatar::new(model).expect("rig");
            avatar.set_facing(0.86);
            avatar.set_body_state(state);
            let height = avatar.height();
            let up = |avatar: &Avatar, bone| avatar.bone_position(bone).expect("bone").y / height;
            for _ in 0..240 {
                avatar.update(1.0 / 60.0);
            }
            let lies = up(&avatar, B::Head);
            let mut before = lies;
            for (gesture, seconds) in [("eat_apple", 2.0), ("", 2.0)] {
                let mut time = 0.0;
                while time < seconds {
                    avatar.set_gesture(gesture, time);
                    avatar.update(1.0 / 60.0);
                    time += 1.0 / 60.0;
                    let head = up(&avatar, B::Head);
                    assert!(
                        (head - before).abs() < 0.035,
                        "{name} {state:?}: jumps {time}"
                    );
                    before = head;
                    let touches = [
                        B::Hips,
                        B::LeftLowerLeg,
                        B::RightLowerLeg,
                        B::LeftFoot,
                        B::RightFoot,
                        B::LeftToes,
                        B::RightToes,
                    ];
                    let lowest = touches.map(|bone| up(&avatar, bone));
                    let lowest = lowest.into_iter().fold(f32::MAX, f32::min);
                    assert!(
                        lowest < 0.085,
                        "{name} {state:?}: floats {lowest} at {time}"
                    );
                    for bone in [B::Hips, B::LeftLowerLeg, B::RightLowerLeg] {
                        let above = up(&avatar, bone);
                        // A knee is drawn up while its foot goes over the other shin.
                        let most = if bone == B::Hips { 0.36 } else { 0.42 };
                        assert!(
                            (-0.02..most).contains(&above),
                            "{name} {state:?}: {bone:?} {above}"
                        );
                    }
                }
                if !gesture.is_empty() {
                    assert!(before > 0.35, "{name} {state:?}: sits at {before}");
                }
            }
            assert!(
                (before - lies).abs() < 0.03,
                "{name} {state:?}: lies again at {before}"
            );
        }
    }
}
