//! The bones of a human body, by the names of VRM 1.0.

macro_rules! human_bones {
    ($($name:ident $vrm:literal),* $(,)?) => {
        /// A bone every humanoid figure may have.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum HumanBone { $($name),* }

        impl HumanBone {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// Name in VRM 1.0, e.g. `leftUpperArm`.
            #[must_use]
            pub const fn vrm_name(self) -> &'static str {
                match self { $(Self::$name => $vrm),* }
            }

            /// Name as identifier, e.g. `LeftUpperArm`.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),* }
            }
        }
    };
}

human_bones! {
    Hips "hips", Spine "spine", Chest "chest", UpperChest "upperChest", Neck "neck", Head "head",
    LeftEye "leftEye", RightEye "rightEye", Jaw "jaw",
    LeftShoulder "leftShoulder", LeftUpperArm "leftUpperArm", LeftLowerArm "leftLowerArm", LeftHand "leftHand",
    RightShoulder "rightShoulder", RightUpperArm "rightUpperArm", RightLowerArm "rightLowerArm", RightHand "rightHand",
    LeftUpperLeg "leftUpperLeg", LeftLowerLeg "leftLowerLeg", LeftFoot "leftFoot", LeftToes "leftToes",
    RightUpperLeg "rightUpperLeg", RightLowerLeg "rightLowerLeg", RightFoot "rightFoot", RightToes "rightToes",
    LeftThumbMetacarpal "leftThumbMetacarpal", LeftThumbProximal "leftThumbProximal", LeftThumbDistal "leftThumbDistal",
    LeftIndexProximal "leftIndexProximal", LeftIndexIntermediate "leftIndexIntermediate", LeftIndexDistal "leftIndexDistal",
    LeftMiddleProximal "leftMiddleProximal", LeftMiddleIntermediate "leftMiddleIntermediate", LeftMiddleDistal "leftMiddleDistal",
    LeftRingProximal "leftRingProximal", LeftRingIntermediate "leftRingIntermediate", LeftRingDistal "leftRingDistal",
    LeftLittleProximal "leftLittleProximal", LeftLittleIntermediate "leftLittleIntermediate", LeftLittleDistal "leftLittleDistal",
    RightThumbMetacarpal "rightThumbMetacarpal", RightThumbProximal "rightThumbProximal", RightThumbDistal "rightThumbDistal",
    RightIndexProximal "rightIndexProximal", RightIndexIntermediate "rightIndexIntermediate", RightIndexDistal "rightIndexDistal",
    RightMiddleProximal "rightMiddleProximal", RightMiddleIntermediate "rightMiddleIntermediate", RightMiddleDistal "rightMiddleDistal",
    RightRingProximal "rightRingProximal", RightRingIntermediate "rightRingIntermediate", RightRingDistal "rightRingDistal",
    RightLittleProximal "rightLittleProximal", RightLittleIntermediate "rightLittleIntermediate", RightLittleDistal "rightLittleDistal",
}

impl HumanBone {
    /// VRM 1.0 name.
    #[must_use]
    pub fn from_vrm1(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|b| b.vrm_name() == name)
    }

    /// VRM 0.x name: the same but for the thumb, which counts one joint later.
    #[must_use]
    pub fn from_vrm0(name: &str) -> Option<Self> {
        match name {
            "leftThumbProximal" => Some(Self::LeftThumbMetacarpal),
            "leftThumbIntermediate" => Some(Self::LeftThumbProximal),
            "rightThumbProximal" => Some(Self::RightThumbMetacarpal),
            "rightThumbIntermediate" => Some(Self::RightThumbProximal),
            _ => Self::from_vrm1(name),
        }
    }

    /// Guesses the bone from a node name of a plain GLB: VRM and Godot names,
    /// Mixamo, `VRoid` (`J_Bip_L_UpperArm`) and Blender's Rigify deform bones.
    #[must_use]
    pub fn from_node_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let bare = lower.rsplit(':').next().unwrap_or(&lower);
        let bare = bare.trim_start_matches("def-").trim_start_matches("j_bip_");
        let bare = bare.trim_start_matches("mixamorig");
        let (side, rest) = split_side(bare);
        let flat: String = rest.chars().filter(char::is_ascii_alphanumeric).collect();
        let finger = finger(&flat);
        let part = match finger.as_deref().unwrap_or(&flat) {
            "hips" | "pelvis" | "hip" if side.is_empty() => "hips",
            "spine" | "spine001" => "spine",
            "chest" | "spine1" | "spine002" => "chest",
            "upperchest" | "spine2" | "spine003" => "upperChest",
            "neck" | "spine004" | "spine005" => "neck",
            "head" | "spine006" => "head",
            "jaw" => "jaw",
            "eye" | "faceeye" => "Eye",
            "shoulder" | "clavicle" => "Shoulder",
            "arm" | "upperarm" => "UpperArm",
            "forearm" | "lowerarm" => "LowerArm",
            "hand" => "Hand",
            "upleg" | "upperleg" | "thigh" => "UpperLeg",
            "leg" | "lowerleg" | "shin" | "calf" => "LowerLeg",
            "foot" => "Foot",
            "toe" | "toes" | "toebase" => "Toes",
            other => other,
        };
        let full = format!("{side}{part}");
        Self::ALL
            .iter()
            .copied()
            .find(|b| b.vrm_name().eq_ignore_ascii_case(&full))
    }

    /// The same bone on the other side of the body.
    #[must_use]
    pub fn mirrored(self) -> Self {
        let name = self.vrm_name();
        let other = if let Some(rest) = name.strip_prefix("left") {
            format!("right{rest}")
        } else if let Some(rest) = name.strip_prefix("right") {
            format!("left{rest}")
        } else {
            return self;
        };
        Self::from_vrm1(&other).unwrap_or(self)
    }

    #[must_use]
    pub fn is_finger(self) -> bool {
        ["Thumb", "Index", "Middle", "Ring", "Little"]
            .iter()
            .any(|f| self.name().contains(f))
    }

    #[must_use]
    pub fn is_leg(self) -> bool {
        ["Leg", "Foot", "Toes"]
            .iter()
            .any(|f| self.name().contains(f))
    }
}

/// `upperarm.l` -> (`left`, `upperarm`).
fn split_side(name: &str) -> (&'static str, &str) {
    for (side, words) in [
        ("left", ["left", "l_", "c_l_"]),
        ("right", ["right", "r_", "c_r_"]),
    ] {
        for word in words {
            if let Some(rest) = name.strip_prefix(word) {
                return (side, rest);
            }
        }
    }
    for (side, ends) in [
        ("left", [".l", "_l", "_left"]),
        ("right", [".r", "_r", "_right"]),
    ] {
        for end in ends {
            if let Some(rest) = name.strip_suffix(end) {
                return (side, rest);
            }
        }
    }
    // `J_Bip_C_Hips` names the middle too.
    ("", name.strip_prefix("c_").unwrap_or(name))
}

/// `handindex1`, `index1`, `findex01`, `indexproximal` -> `indexProximal`.
fn finger(flat: &str) -> Option<String> {
    let bare = flat.strip_prefix("hand").unwrap_or(flat);
    let bare = if bare.starts_with("findex")
        || bare.starts_with("fmiddle")
        || bare.starts_with("fring")
        || bare.starts_with("fpinky")
    {
        &bare[1..]
    } else {
        bare
    };
    let (finger, joint) = ["thumb", "index", "middle", "ring", "pinky", "little"]
        .iter()
        .find_map(|f| bare.strip_prefix(f).map(|rest| (*f, rest)))?;
    let finger = if finger == "pinky" { "little" } else { finger };
    let number = joint.trim_start_matches('0');
    let joint = match (finger, number) {
        ("thumb", "1") => "Metacarpal",
        ("thumb", "2") | (_, "1") => "Proximal",
        (_, "3") => "Distal",
        (_, "2") => "Intermediate",
        _ => joint,
    };
    Some(format!("{finger}{joint}"))
}

#[cfg(test)]
mod tests {
    use super::HumanBone;

    #[test]
    fn node_names_of_common_rigs_are_understood() {
        for (name, bone) in [
            ("LeftUpperArm", HumanBone::LeftUpperArm),
            ("mixamorig:LeftArm", HumanBone::LeftUpperArm),
            ("mixamorig:RightForeArm", HumanBone::RightLowerArm),
            ("mixamorig:LeftHandIndex1", HumanBone::LeftIndexProximal),
            ("mixamorig:Spine2", HumanBone::UpperChest),
            ("J_Bip_L_UpperLeg", HumanBone::LeftUpperLeg),
            ("J_Bip_C_Hips", HumanBone::Hips),
            ("J_Bip_R_Little3", HumanBone::RightLittleDistal),
            ("J_Bip_L_ToeBase", HumanBone::LeftToes),
            ("DEF-thigh.L", HumanBone::LeftUpperLeg),
            ("DEF-f_index.01.R", HumanBone::RightIndexProximal),
            ("upperChest", HumanBone::UpperChest),
            ("hand.R", HumanBone::RightHand),
        ] {
            assert_eq!(HumanBone::from_node_name(name), Some(bone), "{name}");
        }
        for name in ["J_Sec_Hair1", "Armature", "Skirt.L", "hairpin"] {
            assert_eq!(HumanBone::from_node_name(name), None, "{name}");
        }
    }

    #[test]
    fn thumbs_of_vrm0_count_one_joint_later() {
        assert_eq!(
            HumanBone::from_vrm0("leftThumbProximal"),
            Some(HumanBone::LeftThumbMetacarpal)
        );
        assert_eq!(
            HumanBone::from_vrm0("leftThumbDistal"),
            Some(HumanBone::LeftThumbDistal)
        );
        assert_eq!(HumanBone::LeftHand.mirrored(), HumanBone::RightHand);
    }
}
