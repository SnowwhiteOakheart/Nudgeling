//! The figures the tests move: the built-in one and those lying in
//! `stage/avatars` (not part of the repository).

use std::path::Path;
use std::sync::OnceLock;

use nudgeling_figure::Avatar;

/// Name and figure, each fresh; read only once.
pub fn avatars() -> Vec<(String, Avatar)> {
    static ALL: OnceLock<Vec<(String, Avatar)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out = vec![(
            "placeholder".to_owned(),
            avatar(nudgeling_figure::placeholder::model()),
        )];
        let dir = std::env::var_os("NUDGELING_TEST_AVATARS").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../stage/avatars"),
            Into::into,
        );
        for path in std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
        {
            if path.extension().is_some_and(|e| e == "vrm" || e == "glb") {
                let mut model = nudgeling_figure::load_file(&path).expect("loads");
                model.textures.clear();
                out.push((
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    avatar(model),
                ));
            }
        }
        out
    })
    .clone()
}

fn avatar(model: nudgeling_figure::Model) -> Avatar {
    Avatar::new(model).expect("has a body")
}
