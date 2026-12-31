//! Expressions and visemes: which shapes of the meshes make a face.

use std::collections::BTreeMap;

use crate::comic::PUFF;
use crate::model::{
    ColorBind, LookAt, LookKind, MaterialState, Model, MorphBind, Override, UvBind, UvShift,
};
use crate::rig::Pose;

/// VRM 1.0 preset names and common names of VRM 0.x and `VRoid`.
const NAMES: [(&str, &[&str]); 28] = [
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
    ("doubt", &["doubt"]),
    ("smirk", &["smirk"]),
    ("squint", &["squint"]),
    ("bleh", &["bleh"]),
    ("grimace", &["grimace"]),
    ("weary", &["weary"]),
    ("laugh", &["laugh"]),
    ("bashful", &["bashful"]),
    ("sparkle", &["sparkle"]),
    ("love", &["love"]),
    ("dizzy", &["dizzy"]),
    ("pout", &["pout"]),
    ("weep", &["weep"]),
    ("gloom", &["gloom"]),
    ("blinkLeft", &["blinkLeft", "Blink_L", "Fcl_EYE_Close_L"]),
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
        "doubt" => &[
            ("browOuterUpLeft", 0.9),
            ("browInnerUp", 0.25),
            ("browDownRight", 0.4),
            ("eyeSquintRight", 0.5),
            ("mouthLeft", 0.25),
        ],
        "smirk" => &[
            ("mouthSmileLeft", 0.8),
            ("cheekSquintLeft", 0.4),
            ("eyeSquintLeft", 0.3),
            ("browOuterUpRight", 0.3),
        ],
        "squint" => &[("eyeSquintL|R", 0.9), ("browDownL|R", 0.35)],
        "bleh" => &[
            ("jawOpen", 0.3),
            ("tongueOut", 1.0),
            ("mouthSmileL|R", 0.3),
            ("noseSneerL|R", 0.4),
        ],
        "grimace" => &[
            ("mouthStretchL|R", 0.9),
            ("mouthUpperUpL|R", 0.7),
            ("mouthLowerDownL|R", 0.8),
            ("noseSneerL|R", 0.8),
            ("eyeWideL|R", 0.8),
        ],
        "weary" => &[
            ("eyeBlinkL|R", 0.25),
            ("browInnerUp", 0.4),
            ("mouthFrownL|R", 0.5),
        ],
        "laugh" => &[
            ("mouthSmileL|R", 0.9),
            ("jawOpen", 0.4),
            ("eyeBlinkL|R", 0.9),
            ("cheekSquintL|R", 0.7),
        ],
        "sparkle" => &[
            ("eyeWideL|R", 0.7),
            ("browInnerUp", 0.6),
            ("mouthSmileL|R", 0.8),
            ("jawOpen", 0.25),
        ],
        "love" => &[
            ("eyeWideL|R", 0.5),
            ("browInnerUp", 0.4),
            ("mouthSmileL|R", 0.9),
            ("jawOpen", 0.2),
        ],
        "dizzy" => &[
            ("eyeWideL|R", 0.4),
            ("browInnerUp", 0.9),
            ("mouthFunnel", 0.5),
            ("jawOpen", 0.2),
        ],
        "pout" => &[
            ("cheekPuff", 1.0),
            ("browDownL|R", 0.7),
            ("mouthPucker", 0.5),
            ("mouthFrownL|R", 0.4),
        ],
        "weep" => &[
            ("eyeBlinkL|R", 1.0),
            ("browInnerUp", 1.0),
            ("mouthFrownL|R", 0.8),
            ("jawOpen", 0.35),
        ],
        "gloom" => &[
            ("browDownL|R", 0.6),
            ("eyeSquintL|R", 0.4),
            ("mouthFrownL|R", 0.5),
        ],
        "bashful" => &[
            ("browInnerUp", 0.8),
            ("mouthPucker", 0.3),
            ("mouthFrownL|R", 0.2),
        ],
        "blinkLeft" => &[("eyeBlinkLeft", 1.0)],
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

/// The finer faces from the shapes that figures made with `VRoid` have.
fn vroid(face: &str) -> Shapes {
    match face {
        "doubt" => &[
            ("Fcl_BRW_Surprised", 0.75),
            ("Fcl_EYE_Close_L", 0.45),
            ("Fcl_MTH_Down", 0.5),
        ],
        "smirk" => &[
            ("Fcl_BRW_Fun", 0.6),
            ("Fcl_EYE_Close_R", 0.22),
            ("Fcl_MTH_Fun", 0.9),
        ],
        "squint" => &[
            ("Fcl_BRW_Angry", 0.5),
            ("Fcl_EYE_Close", 0.4),
            ("Fcl_MTH_Small", 0.4),
        ],
        "bleh" => &[
            ("Fcl_BRW_Fun", 0.6),
            ("Fcl_EYE_Fun", 0.3),
            ("Fcl_MTH_A", 0.45),
            ("Fcl_MTH_Up", 0.4),
        ],
        "grimace" => &[
            ("Fcl_BRW_Angry", 1.0),
            ("Fcl_EYE_Spread", 1.0),
            ("Fcl_MTH_E", 1.0),
            ("Fcl_MTH_Angry", 0.4),
        ],
        "weary" => &[
            ("Fcl_BRW_Sorrow", 0.5),
            ("Fcl_EYE_Close", 0.22),
            ("Fcl_MTH_Down", 0.8),
            ("Fcl_MTH_Angry", 0.4),
        ],
        "laugh" => &[
            ("Fcl_BRW_Joy", 1.0),
            ("Fcl_EYE_Joy", 1.0),
            ("Fcl_MTH_Joy", 0.9),
        ],
        "sparkle" => &[
            ("Fcl_BRW_Joy", 0.8),
            ("Fcl_EYE_Spread", 0.8),
            ("Fcl_MTH_Joy", 0.7),
        ],
        "love" => &[
            ("Fcl_BRW_Joy", 1.0),
            ("Fcl_EYE_Spread", 0.6),
            ("Fcl_EYE_Iris_Hide", 1.0),
            ("Fcl_MTH_Joy", 0.8),
        ],
        "dizzy" => &[
            ("Fcl_BRW_Sorrow", 1.0),
            ("Fcl_EYE_Spread", 0.6),
            ("Fcl_EYE_Iris_Hide", 1.0),
            ("Fcl_MTH_O", 0.5),
            ("Fcl_MTH_Sorrow", 0.4),
        ],
        "pout" => &[
            ("Fcl_BRW_Angry", 0.9),
            ("Fcl_MTH_Small", 0.7),
            ("Fcl_MTH_Down", 0.6),
            (PUFF, 1.0),
        ],
        "weep" => &[
            ("Fcl_BRW_Sorrow", 1.0),
            ("Fcl_EYE_Close", 1.0),
            ("Fcl_MTH_Sorrow", 0.8),
            ("Fcl_MTH_A", 0.4),
        ],
        "gloom" => &[
            ("Fcl_BRW_Angry", 0.6),
            ("Fcl_EYE_Angry", 0.5),
            ("Fcl_MTH_Down", 0.9),
        ],
        "bashful" => &[
            ("Fcl_BRW_Sorrow", 1.0),
            ("Fcl_MTH_Small", 0.3),
            ("Fcl_MTH_Sorrow", 0.5),
        ],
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
        "doubt" => &[("surprised", 0.3), ("angry", 0.2)],
        "smirk" => &[("happy", 0.25), ("relaxed", 0.4)],
        "squint" => &[("angry", 0.2), ("blink", 0.3)],
        "bleh" => &[("aa", 0.45), ("relaxed", 0.3)],
        "grimace" => &[("angry", 0.6), ("ih", 1.0)],
        "weary" => &[("sad", 0.3), ("blink", 0.25)],
        "laugh" => &[("happy", 1.0)],
        "sparkle" | "love" => &[("happy", 0.6)],
        "dizzy" => &[("surprised", 0.4), ("oh", 0.3)],
        "pout" => &[("angry", 0.5)],
        "weep" => &[("sad", 0.8), ("blink", 1.0), ("aa", 0.3)],
        "gloom" => &[("angry", 0.4)],
        "bashful" => &[("sad", 0.5)],
        _ => &[],
    }
}

/// Red cheeks. Only a few figures have them.
const BLUSH: &str = "blush";
const BLUSHES: [&str; 7] = [
    "blush",
    "blushing",
    "cheekBlush",
    "Fcl_ALL_Blush",
    "照れ",
    "赤面",
    "頬染め",
];

const VISEMES: [&str; 5] = ["aa", "ih", "ou", "ee", "oh"];
/// The lips take about this long from one shape to the next (s).
const LIPS_S: f32 = 0.035;
const BLINKS: [&str; 3] = ["blink", "blinkLeft", "blinkRight"];
/// Names of `ARKit`'s shapes begin like this.
const ARKIT: [&str; 7] = ["brow", "cheek", "eye", "jaw", "mouth", "nose", "tongue"];
const LOOKS: [&str; 4] = ["lookLeft", "lookRight", "lookDown", "lookUp"];

/// How much of blinking, of the gaze and of the mouth is left.
#[derive(Debug, Clone, Copy)]
struct Left {
    blink: f32,
    look: f32,
    mouth: f32,
}

impl Left {
    fn of(&self, name: &str) -> f32 {
        if BLINKS.contains(&name) {
            self.blink
        } else if LOOKS.contains(&name) {
            self.look
        } else if VISEMES.contains(&name) {
            self.mouth
        } else {
            1.0
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Face {
    binds: Vec<MorphBind>,
    colors: Vec<ColorBind>,
    uvs: Vec<UvBind>,
    is_binary: bool,
    blink: Override,
    look: Override,
    mouth: Override,
    weight: f32,
}

impl Face {
    fn is_empty(&self) -> bool {
        self.binds.is_empty() && self.colors.is_empty() && self.uvs.is_empty()
    }

    /// How much of it is seen as long as no other face says something about it.
    fn output(&self) -> f32 {
        if self.is_binary {
            f32::from(u8::from(self.weight > 0.5))
        } else {
            self.weight
        }
    }

    /// The same with this share left by the others. All or nothing stays that.
    fn seen(&self, left: f32) -> f32 {
        if self.is_binary && left < 1.0 {
            0.0
        } else {
            self.output() * left
        }
    }

    fn takes(&self, rule: Override) -> f32 {
        let output = self.output();
        match rule {
            Override::None => 0.0,
            Override::Block => f32::from(u8::from(output > 0.0)),
            Override::Blend => output,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Faces {
    faces: BTreeMap<String, Face>,
    /// The materials without any face.
    rest: Vec<MaterialState>,
    /// Where the lips go, in the order of [`VISEMES`].
    mouth: [f32; 5],
    changed: bool,
}

impl Faces {
    /// In this order: the expression of the file, shapes of its name, the face
    /// shapes of `ARKit`, a mixture of others.
    pub(crate) fn new(model: &Model) -> Self {
        let mut faces: BTreeMap<String, Face> = BTreeMap::new();
        for (name, e) in &model.expressions {
            let face = Face {
                binds: e
                    .morphs
                    .iter()
                    .copied()
                    .filter(|b| b.weight > 0.0)
                    .collect(),
                colors: e.colors.clone(),
                uvs: e.uvs.clone(),
                is_binary: e.is_binary,
                blink: e.blink,
                look: e.look,
                mouth: e.mouth,
                weight: 0.0,
            };
            faces.insert(name.clone(), face);
        }
        for (name, candidates) in NAMES {
            let face = faces.entry(name.to_owned()).or_default();
            // One that only changes colors or pictures is a face too.
            if face.is_empty() {
                face.binds = by_name(model, candidates);
            }
            if face.is_empty() {
                face.binds = by_arkit(model, arkit(name));
            }
            if face.is_empty() {
                face.binds = by_shape(model, vroid(name));
            }
        }
        let own = |name: &String| BLUSHES.iter().any(|b| b.eq_ignore_ascii_case(name));
        let blush = match faces.keys().find(|name| own(name)).cloned() {
            Some(name) => faces.remove(&name).unwrap_or_default(),
            None => Face {
                binds: by_name(model, &BLUSHES),
                ..Face::default()
            },
        };
        if !blush.is_empty() {
            faces.insert(BLUSH.to_owned(), blush);
        }
        for (name, _) in NAMES {
            if !faces[name].is_empty() {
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
            faces.entry(name.to_owned()).or_default().binds = mixed;
        }
        Self {
            faces,
            rest: model.materials.iter().map(|m| m.at_rest()).collect(),
            mouth: [0.0; 5],
            changed: true,
        }
    }

    /// The shapes that make a face.
    pub(crate) fn binds(&self, name: &str) -> &[MorphBind] {
        self.faces.get(name).map_or(&[], |face| &face.binds)
    }

    /// The figure can blush by itself.
    pub(crate) fn has_blush(&self) -> bool {
        self.faces.contains_key(BLUSH)
    }

    /// Whether shapes of this mesh make a face that everybody knows.
    pub(crate) fn moves(&self, instance: usize) -> bool {
        let known = self.faces.iter().filter(|(name, _)| Self::is_known(name));
        let mut binds = known.flat_map(|(_, face)| &face.binds);
        binds.any(|b| b.instance == instance)
    }

    /// Whether it is the name of a face, a viseme or a look, or of one of the
    /// shapes they are made of.
    pub(crate) fn is_known(name: &str) -> bool {
        let is = |other: &str| other.eq_ignore_ascii_case(name);
        let name = name.to_ascii_lowercase();
        is("neutral")
            || NAMES.iter().any(|(_, names)| names.iter().any(|n| is(n)))
            || BLINKS.iter().chain(&LOOKS).chain(&BLUSHES).any(|n| is(n))
            || ARKIT.iter().any(|start| name.starts_with(start))
    }

    /// `yaw` (positive = to the figure's left) and `pitch` (positive = down)
    /// in degrees, for figures whose gaze is an expression.
    pub(crate) fn set_look(&mut self, look: &LookAt, yaw: f32, pitch: f32) {
        if look.kind != LookKind::Expression {
            return;
        }
        let (side, height) = (
            look.outer.map(yaw),
            if pitch > 0.0 { look.down } else { look.up },
        );
        let height = height.map(pitch);
        for (name, weight) in LOOKS.into_iter().zip([
            if yaw > 0.0 { side } else { 0.0 },
            if yaw < 0.0 { side } else { 0.0 },
            if pitch > 0.0 { height } else { 0.0 },
            if pitch < 0.0 { height } else { 0.0 },
        ]) {
            self.set(name, weight);
        }
    }

    /// What the faces leave of each other. A rule of a face about its own
    /// kind does not count.
    fn left(&self) -> Left {
        let mut left = Left {
            blink: 1.0,
            look: 1.0,
            mouth: 1.0,
        };
        for (name, face) in &self.faces {
            let name = name.as_str();
            if !BLINKS.contains(&name) {
                left.blink -= face.takes(face.blink);
            }
            if !LOOKS.contains(&name) {
                left.look -= face.takes(face.look);
            }
            if !VISEMES.contains(&name) {
                left.mouth -= face.takes(face.mouth);
            }
        }
        Left {
            blink: left.blink.max(0.0),
            look: left.look.max(0.0),
            mouth: left.mouth.max(0.0),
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

    /// The mouth goes to this viseme, and lets go of the others.
    pub(crate) fn set_viseme(&mut self, name: &str, weight: f32) {
        self.mouth = VISEMES.map(|viseme| if viseme == name { weight } else { 0.0 });
    }

    /// Moves the lips on: they glide from one shape into the next.
    pub(crate) fn move_lips(&mut self, delta: f32) {
        let share = 1.0 - (-delta / LIPS_S).exp();
        for (viseme, wish) in VISEMES.into_iter().zip(self.mouth) {
            let now = self.faces.get(viseme).map_or(0.0, |face| face.weight);
            let next = now + (wish - now) * share;
            self.set(
                viseme,
                if (next - wish).abs() < 0.01 {
                    wish
                } else {
                    next
                },
            );
        }
    }

    /// Adds up all faces per shape, color and place of a picture: happy and
    /// blinking go together.
    pub(crate) fn write(&mut self, morphs: &mut [Vec<f32>], materials: &mut [MaterialState]) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        for bind in self.faces.values().flat_map(|f| &f.binds) {
            morphs[bind.instance][bind.morph] = 0.0;
        }
        for (state, rest) in materials.iter_mut().zip(&self.rest) {
            state.colors = rest.colors;
            state.shift = UvShift::default();
        }
        let left = self.left();
        for (name, face) in &self.faces {
            let weight = face.seen(left.of(name));
            if weight <= 0.0 {
                continue;
            }
            for bind in &face.binds {
                morphs[bind.instance][bind.morph] += weight * bind.weight;
            }
            for bind in &face.colors {
                let slot = bind.slot as usize;
                if let (Some(state), Some(rest)) = (
                    materials.get_mut(bind.material),
                    self.rest.get(bind.material),
                ) {
                    state.colors[slot] += (bind.target - rest.colors[slot]) * weight;
                }
            }
            for bind in &face.uvs {
                if let Some(state) = materials.get_mut(bind.material) {
                    state.shift.share += weight;
                    state.shift.offset += bind.offset * weight;
                    state.shift.scale += bind.scale * weight;
                }
            }
        }
        // Two faces together must not ask for less than black.
        for color in materials.iter_mut().flat_map(|m| &mut m.colors) {
            *color = color.max(glam::Vec4::ZERO);
        }
        for bind in self.faces.values().flat_map(|f| &f.binds) {
            let weight = &mut morphs[bind.instance][bind.morph];
            *weight = weight.clamp(0.0, 1.0);
        }
    }
}

/// Puts these faces on a figure that does not move, for pictures and tests.
pub fn wear(model: &Model, faces: &[(&str, f32)], pose: &mut Pose) {
    let mut all = Faces::new(model);
    for (name, weight) in faces {
        all.set(name, *weight);
    }
    if pose.materials.len() != model.materials.len() {
        pose.materials.clone_from(&all.rest);
    }
    all.write(&mut pose.morphs, &mut pose.materials);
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

/// Shapes with exactly these names.
fn by_shape(model: &Model, shapes: Shapes) -> Vec<MorphBind> {
    let mut out = Vec::new();
    for (shape, weight) in shapes {
        out.extend(by_name(model, &[shape]).into_iter().map(|bind| MorphBind {
            weight: *weight,
            ..bind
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
    use super::{Faces, NAMES, arkit, by_arkit, wear};
    use crate::model::{
        ColorBind, ColorSlot, Expression, Material, MeshInstance, Model, MorphBind, Override,
        UvBind, UvTransform,
    };
    use crate::rig::Pose;
    use glam::{Vec2, Vec4};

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
    fn finer_faces_from_the_shapes_of_vroid() {
        let model = head(&["Fcl_MTH_Fun", "Fcl_EYE_Close_R", "Fcl_ALL_Joy"]);
        let mut pose = Pose {
            morphs: vec![vec![0.0; 3]],
            ..Pose::default()
        };
        wear(&model, &[("smirk", 1.0)], &mut pose);
        assert_eq!(pose.morphs[0], [0.9, 0.22, 0.0]);
        // Without them it is a mixture of the usual faces.
        let model = head(&["Fcl_ALL_Joy"]);
        wear(&model, &[("smirk", 1.0)], &mut pose);
        assert!(pose.morphs[0][0] > 0.2);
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
    fn faces_switch_others_off_as_the_file_says() {
        let mut model = head(&["Joy", "Blink", "A", "lookLeft"]);
        let morph = |morph| Expression {
            morphs: vec![MorphBind {
                instance: 0,
                morph,
                weight: 1.0,
            }],
            ..Expression::default()
        };
        for (name, e) in [
            (
                "happy",
                Expression {
                    blink: Override::Block,
                    mouth: Override::Blend,
                    look: Override::Blend,
                    ..morph(0)
                },
            ),
            // About its own kind: does not count.
            (
                "blink",
                Expression {
                    blink: Override::Block,
                    ..morph(1)
                },
            ),
            ("aa", morph(2)),
            ("lookLeft", morph(3)),
        ] {
            model.expressions.insert(name.into(), e);
        }
        let look = |happy: f32, model: &Model| {
            let mut pose = Pose {
                morphs: vec![vec![0.0; 4]],
                ..Pose::default()
            };
            let faces = [
                ("happy", happy),
                ("blink", 1.0),
                ("aa", 0.8),
                ("lookLeft", 0.5),
            ];
            wear(model, &faces, &mut pose);
            pose.morphs.remove(0)
        };
        assert_eq!(look(0.0, &model), [0.0, 1.0, 0.8, 0.5]);
        assert_eq!(look(0.25, &model), [0.25, 0.0, 0.6, 0.375]);
        assert_eq!(look(1.0, &model), [1.0, 0.0, 0.0, 0.0]);

        // All or nothing: half of the mouth is left, so it is not seen at all.
        model.expressions.get_mut("aa").expect("aa").is_binary = true;
        assert_eq!(look(0.0, &model)[2], 1.0);
        assert_eq!(look(0.25, &model)[2], 0.0);
        model.expressions.get_mut("happy").expect("happy").is_binary = true;
        assert_eq!(look(0.5, &model), [0.0, 1.0, 1.0, 0.5], "not yet seen");
        assert_eq!(look(0.6, &model), [1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn faces_change_colors_and_pictures_and_give_them_back() {
        let mut model = head(&["Joy"]);
        model.materials = vec![Material {
            base_color: Vec4::new(1.0, 0.5, 0.0, 1.0),
            ..Material::default()
        }];
        let face = |target, offset| Expression {
            colors: vec![ColorBind {
                material: 0,
                slot: ColorSlot::Base,
                target,
            }],
            uvs: vec![UvBind {
                material: 0,
                offset,
                scale: Vec2::splat(2.0),
            }],
            ..Expression::default()
        };
        let red = face(Vec4::new(1.0, 0.0, 0.0, 1.0), Vec2::X);
        model.expressions.insert("happy".into(), red);
        let blue = face(Vec4::new(1.0, 0.5, 1.0, 1.0), Vec2::Y);
        model.expressions.insert("angry".into(), blue);

        let mut faces = Faces::new(&model);
        let mut morphs = vec![vec![0.0]];
        let mut states = vec![model.materials[0].at_rest()];
        faces.set("happy", 0.5);
        faces.set("angry", 0.25);
        faces.write(&mut morphs, &mut states);
        assert_eq!(morphs[0], [0.0], "colors are a face too, no shape for it");
        assert_eq!(states[0].colors[0], Vec4::new(1.0, 0.25, 0.25, 1.0));
        let moved = UvTransform::default().shifted(&states[0].shift);
        assert_eq!(moved.offset, Vec2::new(0.5, 0.25));
        assert_eq!(moved.scale, Vec2::splat(1.75));
        faces.set("happy", 0.0);
        faces.set("angry", 0.0);
        faces.write(&mut morphs, &mut states);
        assert_eq!(states[0], model.materials[0].at_rest());
    }

    #[test]
    fn an_empty_expression_falls_back_and_faces_add_up() {
        let mut model = head(&["Joy", "Angry", "Blink", "ih"]);
        model.expressions.insert("happy".into(), Vec::new().into());
        model.expressions.insert(
            "angry".into(),
            vec![MorphBind {
                instance: 0,
                morph: 1,
                weight: 0.5,
            }]
            .into(),
        );
        let mut faces = Faces::new(&model);
        let mut morphs = vec![vec![0.0; 4]];
        faces.set("happy", 1.0);
        faces.set("strain", 1.0);
        faces.set("blink", 0.9);
        faces.write(&mut morphs, &mut []);
        assert_eq!(morphs[0], [1.0, 0.3, 1.0, 0.45]);
        faces.set("strain", 0.0);
        faces.set("nonsense", 1.0);
        faces.set_viseme("ih", 0.5);
        faces.move_lips(0.02);
        faces.write(&mut morphs, &mut []);
        assert!((0.1..0.4).contains(&morphs[0][3]), "on its way");
        faces.move_lips(1.0);
        faces.write(&mut morphs, &mut []);
        assert_eq!(morphs[0], [1.0, 0.0, 0.9, 0.5]);
        faces.set_viseme("sil", 1.0);
        faces.move_lips(1.0);
        faces.write(&mut morphs, &mut []);
        assert_eq!(morphs[0], [1.0, 0.0, 0.9, 0.0]);
    }
}
