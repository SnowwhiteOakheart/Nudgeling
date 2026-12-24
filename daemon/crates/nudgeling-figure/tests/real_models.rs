//! Loads the models lying in `stage/avatars` (not part of the repository).

use std::path::Path;

use nudgeling_figure::HumanBone;

#[test]
fn models_at_hand_load_completely() {
    let dir = std::env::var_os("NUDGELING_TEST_AVATARS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../stage/avatars"),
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
    }
}
