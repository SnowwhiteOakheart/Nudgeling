//! Expressions and visemes: which shapes of the meshes make a face.

use std::collections::BTreeMap;

use crate::model::{Model, MorphBind};

/// VRM 1.0 preset names and common names of VRM 0.x and `VRoid`.
const NAMES: [(&str, &[&str]); 13] = [
    ("happy", &["happy", "Joy", "Fcl_ALL_Joy"]),
    ("angry", &["angry", "Angry", "Fcl_ALL_Angry"]),
    ("sad", &["sad", "Sorrow", "Fcl_ALL_Sorrow"]),
    ("relaxed", &["relaxed", "Fun", "Fcl_ALL_Fun"]),
    (
        "surprised",
        &["surprised", "Surprised", "Fcl_ALL_Surprised"],
    ),
    ("blink", &["blink", "Blink", "Fcl_EYE_Close"]),
    ("strain", &["strain"]),
    ("focused", &["focused"]),
    ("aa", &["aa", "A", "Fcl_MTH_A"]),
    ("ih", &["ih", "I", "Fcl_MTH_I"]),
    ("ou", &["ou", "U", "Fcl_MTH_U"]),
    ("ee", &["ee", "E", "Fcl_MTH_E"]),
    ("oh", &["oh", "O", "Fcl_MTH_O"]),
];

/// Shapes and weights; a name ending in `L|R` stands for both sides.
type Shapes = &'static [(&'static str, f32)];

/// The same from the 52 face shapes of `ARKit`, which realistic figures have.
fn arkit(face: &str) -> Shapes {
    match face {
        "happy" => &[
            ("mouthSmileL|R", 0.8),
            ("cheekSquintL|R", 0.5),
            ("eyeSquintL|R", 0.3),
        ],
        "angry" => &[
            ("browDownL|R", 0.9),
            ("noseSneerL|R", 0.5),
            ("eyeSquintL|R", 0.3),
            ("mouthFrownL|R", 0.4),
        ],
        "sad" => &[
            ("browInnerUp", 0.9),
            ("mouthFrownL|R", 0.7),
            ("mouthShrugLower", 0.3),
        ],
        "relaxed" => &[("mouthSmileL|R", 0.35), ("eyeBlinkL|R", 0.25)],
        "surprised" => &[
            ("browInnerUp", 0.7),
            ("browOuterUpL|R", 0.8),
            ("eyeWideL|R", 0.7),
            ("jawOpen", 0.3),
        ],
        "blink" => &[("eyeBlinkL|R", 1.0)],
        "strain" => &[
            ("browDownL|R", 0.8),
            ("eyeSquintL|R", 0.9),
            ("noseSneerL|R", 0.5),
            ("mouthStretchL|R", 0.6),
        ],
        "focused" => &[("browDownL|R", 0.45), ("eyeSquintL|R", 0.4)],
        "aa" => &[("jawOpen", 0.6)],
        "ih" => &[
            ("jawOpen", 0.2),
            ("mouthStretchL|R", 0.4),
            ("mouthSmileL|R", 0.2),
        ],
        "ou" => &[("mouthPucker", 0.8), ("jawOpen", 0.15)],
        "ee" => &[("jawOpen", 0.25), ("mouthSmileL|R", 0.45)],
        "oh" => &[("mouthFunnel", 0.7), ("jawOpen", 0.35)],
        _ => &[],
    }
}

/// Faces most figures lack, built from the usual ones.
fn composite(face: &str) -> Shapes {
    match face {
        // Gritted teeth, squinted eyes, frown.
        "strain" => &[("angry", 0.6), ("blink", 0.4), ("ih", 0.45)],
        // Concentrated look: slight frown and narrowed eyes.
        "focused" => &[("angry", 0.3), ("blink", 0.2)],
        _ => &[],
    }
}

const VISEMES: [&str; 5] = ["aa", "ih", "ou", "ee", "oh"];

#[derive(Debug, Clone, Default)]
struct Face {
    binds: Vec<MorphBind>,
    weight: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct Faces {
    faces: BTreeMap<String, Face>,
    changed: bool,
}

impl Faces {
    /// In this order: the expression of the file, shapes of its name, the face
    /// shapes of `ARKit`, a mixture of others.
    pub(crate) fn new(model: &Model) -> Self {
        let mut faces: BTreeMap<String, Face> = BTreeMap::new();
        for (name, binds) in &model.expressions {
            let binds = binds.iter().copied().filter(|b| b.weight > 0.0).collect();
            faces.insert(name.clone(), Face { binds, weight: 0.0 });
        }
        for (name, candidates) in NAMES {
            let face = faces.entry(name.to_owned()).or_default();
            if face.binds.is_empty() {
                face.binds = by_name(model, candidates);
            }
            if face.binds.is_empty() {
                face.binds = by_arkit(model, arkit(name));
            }
        }
        for (name, _) in NAMES {
            if !faces[name].binds.is_empty() {
                continue;
            }
            let mixed = composite(name)
                .iter()
                .flat_map(|(part, share)| {
                    faces[*part].binds.iter().map(move |b| MorphBind {
                        weight: b.weight * share,
                        ..*b
                    })
                })
                .collect();
            faces.insert(
                name.to_owned(),
                Face {
                    binds: mixed,
                    weight: 0.0,
                },
            );
        }
        Self {
            faces,
            changed: true,
        }
    }

    pub(crate) fn set(&mut self, name: &str, weight: f32) {
        let weight = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(face) = self.faces.get_mut(name)
            && (face.weight - weight).abs() > 1e-5
        {
            face.weight = weight;
            self.changed = true;
        }
    }

    /// Sets this viseme and resets the others.
    pub(crate) fn set_viseme(&mut self, name: &str, weight: f32) {
        for viseme in VISEMES {
            self.set(viseme, if viseme == name { weight } else { 0.0 });
        }
    }

    /// Adds up all faces per shape: happy and blinking go together.
    pub(crate) fn write(&mut self, morphs: &mut [Vec<f32>]) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        for bind in self.faces.values().flat_map(|f| &f.binds) {
            morphs[bind.instance][bind.morph] = 0.0;
        }
        for face in self.faces.values().filter(|f| f.weight > 0.0) {
            for bind in &face.binds {
                morphs[bind.instance][bind.morph] += face.weight * bind.weight;
            }
        }
        for bind in self.faces.values().flat_map(|f| &f.binds) {
            let weight = &mut morphs[bind.instance][bind.morph];
            *weight = weight.clamp(0.0, 1.0);
        }
    }
}

fn by_name(model: &Model, candidates: &[&str]) -> Vec<MorphBind> {
    let mut out = Vec::new();
    for (instance, mesh) in model.instances.iter().enumerate() {
        let found = candidates
            .iter()
            .find_map(|c| mesh.morph_names.iter().position(|n| n == c));
        out.extend(found.map(|morph| MorphBind {
            instance,
            morph,
            weight: 1.0,
        }));
    }
    out
}

/// Shapes are called `mouthSmileLeft`, `mouthSmile_L` or `MouthSmileLeft`,
/// depending on where the figure comes from.
fn by_arkit(model: &Model, shapes: Shapes) -> Vec<MorphBind> {
    let mut out = Vec::new();
    if shapes.is_empty() {
        return out;
    }
    for (instance, mesh) in model.instances.iter().enumerate() {
        for (morph, name) in mesh.morph_names.iter().enumerate() {
            let name = match (name.strip_suffix("_L"), name.strip_suffix("_R")) {
                (Some(bare), _) => format!("{bare}left"),
                (_, Some(bare)) => format!("{bare}right"),
                _ => name.clone(),
            }
            .to_ascii_lowercase();
            let wanted = shapes
                .iter()
                .find(|(shape, _)| match shape.strip_suffix("L|R") {
                    Some(both) => name
                        .strip_prefix(&both.to_ascii_lowercase())
                        .is_some_and(|side| side == "left" || side == "right"),
                    None => name == shape.to_ascii_lowercase(),
                });
            out.extend(wanted.map(|(_, weight)| MorphBind {
                instance,
                morph,
                weight: *weight,
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Faces, NAMES, arkit, by_arkit};
    use crate::model::{MeshInstance, Model, MorphBind};

    fn head(names: &[&str]) -> Model {
        let mesh = MeshInstance {
            morph_names: names.iter().map(|n| (*n).to_owned()).collect(),
            morph_weights: vec![0.0; names.len()],
            ..MeshInstance::default()
        };
        Model {
            instances: vec![mesh],
            ..Model::default()
        }
    }

    #[test]
    fn faces_from_the_shapes_of_arkit() {
        let model = head(&[
            "jawOpen",
            "mouthSmileLeft",
            "MouthSmileRight",
            "eyeBlink_L",
            "eyeBlink_R",
            "tongueOut",
        ]);
        let found = |face| {
            by_arkit(&model, arkit(face))
                .iter()
                .map(|b| (b.morph, b.weight))
                .collect::<Vec<_>>()
        };
        assert_eq!(found("blink"), [(3, 1.0), (4, 1.0)]);
        assert_eq!(found("happy"), [(1, 0.8), (2, 0.8)]);
        assert_eq!(found("aa"), [(0, 0.6)]);
        assert!(
            NAMES.iter().all(|(name, _)| !arkit(name).is_empty()),
            "has every face"
        );
    }

    #[test]
    fn an_empty_expression_falls_back_and_faces_add_up() {
        let mut model = head(&["Joy", "Angry", "Blink", "ih"]);
        model.expressions.insert("happy".into(), Vec::new());
        model.expressions.insert(
            "angry".into(),
            vec![MorphBind {
                instance: 0,
                morph: 1,
                weight: 0.5,
            }],
        );
        let mut faces = Faces::new(&model);
        let mut morphs = vec![vec![0.0; 4]];
        faces.set("happy", 1.0);
        faces.set("strain", 1.0);
        faces.set("blink", 0.9);
        faces.write(&mut morphs);
        assert_eq!(morphs[0], [1.0, 0.3, 1.0, 0.45]);
        faces.set("strain", 0.0);
        faces.set("nonsense", 1.0);
        faces.set_viseme("ih", 0.5);
        faces.write(&mut morphs);
        assert_eq!(morphs[0], [1.0, 0.0, 0.9, 0.5]);
        faces.set_viseme("sil", 1.0);
        faces.write(&mut morphs);
        assert_eq!(morphs[0], [1.0, 0.0, 0.9, 0.0]);
    }
}
