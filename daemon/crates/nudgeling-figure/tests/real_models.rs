//! Loads the models lying in `avatars`.

use std::path::Path;

use nudgeling_figure::rig::{PropShape, Rig as _};
use nudgeling_figure::{Avatar, HumanBone, Model};

#[test]
fn models_at_hand_load_completely() {
    let dir = std::env::var_os("NUDGELING_TEST_AVATARS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../avatars"),
        Into::into,
    );
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    for path in files.flatten().map(|f| f.path()) {
        if !path.extension().is_some_and(|e| e == "vrm" || e == "glb") {
            continue;
        }
        let model = nudgeling_figure::load_file(&path).expect("loads");
        let globals = model.rest_globals();
        let at = |b| globals[model.bone(b).expect("bone")].translation;
        println!(
            "{:?}: nodes {} prims {} mats {} tex {} bones {} faces {:?} springs {} colliders {} constraints {}",
            path.file_name(),
            model.nodes.len(),
            model.primitives.len(),
            model.materials.len(),
            model.textures.len(),
            model.humanoid.len(),
            model.expressions.keys().collect::<Vec<_>>(),
            model.springs.len(),
            model.collider_groups.iter().map(Vec::len).sum::<usize>(),
            model.constraints.len(),
        );
        assert!(at(HumanBone::Head).y > 0.7, "stands upright");
        assert!(
            at(HumanBone::LeftHand).x > 0.2,
            "faces +Z, so its left hand is at +X"
        );
        assert!(
            at(HumanBone::LeftToes).z > at(HumanBone::LeftFoot).z,
            "toes to the front"
        );
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let zones = Avatar::new(model.clone())
            .expect("avatar")
            .private_zones()
            .len();
        match name.as_str() {
            "finn_flinkfuss" | "leo_winter" => assert_eq!(zones, 1, "{name}"),
            "snowwhite_oakheart" | "nia_quill" | "lyra_sternenhain" => {
                assert_eq!(zones, 3, "{name}");
            }
            _ => {}
        }
        if model.expressions.contains_key("blink") && model.bone(HumanBone::LeftEye).is_some() {
            glasses_sit_on_the_eyes(model);
        }
    }
}

fn glasses_sit_on_the_eyes(model: Model) {
    let mut avatar = Avatar::new(model).expect("avatar");
    avatar.set_accessory("glasses");
    let props = avatar.props();
    let lenses: Vec<_> = props
        .iter()
        .filter(|p| matches!(p.shape, PropShape::Cylinder))
        .map(|p| p.transform.translation)
        .collect();
    // Large heads have large eyes.
    let at = |bone| avatar.bone_position(bone).expect("bone");
    let size = at(HumanBone::LeftEye).y - at(HumanBone::Head).y;
    assert_eq!(lenses.len(), 2);
    for (bone, lens) in [HumanBone::LeftEye, HumanBone::RightEye]
        .into_iter()
        .zip(lenses)
    {
        let eye = at(bone);
        let off = glam::Vec3::from(lens) - eye;
        assert!(off.x.abs() < size, "{bone:?} beside: {off}");
        assert!(off.y.abs() < size, "{bone:?} above: {off}");
        assert!(
            (0.0..size * 2.0).contains(&off.z),
            "{bone:?} in front, but close: {off}"
        );
    }
}
