//! Lying on its belly with the figures that come with the program.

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
