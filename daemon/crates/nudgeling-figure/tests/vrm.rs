//! What VRM files say about gaze, faces and pictures, from small made-up files.

use glam::{Quat, Vec2, Vec3, Vec4};
use nudgeling_figure::model::{ColorSlot, LookKind, Map, Override};
use nudgeling_figure::rig::Rig;
use nudgeling_figure::{Avatar, HumanBone as B, Model, load_bytes};
use serde_json::{Value, json};

/// Hips, head and two eyes, one triangle with one shape.
fn file(extensions: &Value, materials: &Value) -> Vec<u8> {
    let mut data = Vec::new();
    for number in [0.0_f32, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 2.0, 0.0] {
        data.extend(number.to_le_bytes());
    }
    let place = json!({ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
        "min": [0, 1, 0], "max": [1, 2, 0] });
    let mut json = json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            { "name": "hips", "translation": [0, 0.8, 0], "children": [1], "mesh": 0 },
            { "name": "head", "translation": [0, 0.6, 0], "children": [2, 3] },
            { "name": "eye_l", "translation": [0.03, 0.06, 0.05] },
            { "name": "eye_r", "translation": [-0.03, 0.06, 0.05] },
        ],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0,
            "targets": [{ "POSITION": 0 }] }] }],
        "accessors": [place],
        "bufferViews": [{ "buffer": 0, "byteLength": data.len() }],
        "buffers": [{ "byteLength": data.len() }],
        "materials": materials,
        // No picture at all, so it becomes white.
        "images": [{ "bufferView": 0, "mimeType": "image/png" }],
        "textures": [{ "source": 0 }],
        "extensions": extensions,
    })
    .to_string()
    .into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    let size = |n: usize| u32::try_from(n).expect("small").to_le_bytes();
    let mut out = b"glTF".to_vec();
    out.extend(size(2));
    out.extend(size(12 + 8 + json.len() + 8 + data.len()));
    out.extend(size(json.len()));
    out.extend(b"JSON");
    out.extend(json);
    out.extend(size(data.len()));
    out.extend(b"BIN\0");
    out.extend(data);
    out
}

#[test]
fn broken_files_are_refused() {
    let whole = file(&json!({}), &json!([{}]));
    assert!(load_bytes(&whole).is_ok());
    // Same length, so that the file stays one: things that are not there.
    for (right, wrong) in [
        (r#""children":[2,3]"#, r#""children":[2,9]"#),
        (r#""POSITION":0"#, r#""POSITION":7"#),
        (r#""bufferView":0"#, r#""bufferView":6"#),
        (r#""material":0"#, r#""material":5"#),
        (r#""count":3"#, r#""count":9"#),
        (r#""mesh":0"#, r#""mesh":4"#),
    ] {
        let mut broken = whole.clone();
        let mut hits = 0;
        for at in 0..broken.len() - right.len() {
            if broken[at..].starts_with(right.as_bytes()) {
                broken[at..at + right.len()].copy_from_slice(wrong.as_bytes());
                hits += 1;
            }
        }
        assert!(hits > 0, "{right}");
        assert!(load_bytes(&broken).is_err(), "{wrong}");
    }
}

#[test]
fn a_turn_of_zeros_is_none() {
    let mut turned = file(&json!({}), &json!([{}]));
    let (right, wrong) = (
        r#""name":"eye_l","translation":[0.03,0.06,0.05]"#,
        r#""name":"eye_l","rotation":[0,0,0,0.0]        "#,
    );
    let at = (0..turned.len())
        .find(|at| turned[*at..].starts_with(right.as_bytes()))
        .expect("the eye");
    turned[at..at + right.len()].copy_from_slice(wrong.as_bytes());
    let model = load_bytes(&turned).expect("loads");
    assert!(model.nodes.iter().all(|n| n.rest.rotation.is_normalized()));
}

/// VRM 1.0 with this `lookAt` and these expressions.
fn vrm1(look: &Value, expressions: &Value, materials: &Value) -> Model {
    let bones = json!({ "hips": { "node": 0 }, "head": { "node": 1 },
        "leftEye": { "node": 2 }, "rightEye": { "node": 3 } });
    let vrm = json!({ "VRMC_vrm": { "specVersion": "1.0", "humanoid": { "humanBones": bones },
        "lookAt": look, "expressions": { "preset": expressions } } });
    load_bytes(&file(&vrm, materials)).expect("loads")
}

fn vrm0(first_person: &Value, groups: &Value, properties: &Value) -> Model {
    let bones = json!([{ "bone": "hips", "node": 0 }, { "bone": "head", "node": 1 },
        { "bone": "leftEye", "node": 2 }, { "bone": "rightEye", "node": 3 }]);
    let vrm = json!({ "VRM": { "humanoid": { "humanBones": bones }, "firstPerson": first_person,
        "blendShapeMaster": { "blendShapeGroups": groups }, "materialProperties": properties } });
    load_bytes(&file(&vrm, &json!([{ "name": "face" }]))).expect("loads")
}

fn ranges(kind: &str) -> Value {
    let range = |output: f32| json!({ "inputMaxValue": 90, "outputScale": output });
    let one = kind == "expression";
    let of = |degrees: f32| range(if one { 1.0 } else { degrees });
    json!({ "type": kind, "offsetFromHeadBone": [0, 0.06, 0],
        "rangeMapHorizontalInner": of(4.0), "rangeMapHorizontalOuter": of(12.0),
        "rangeMapVerticalDown": of(10.0), "rangeMapVerticalUp": of(6.0) })
}

/// Turn of an eye against the head in degrees: to the figure's left and down.
fn eye(avatar: &Avatar, bone: B) -> (f32, f32) {
    let turn = |bone| {
        let node = avatar.model().bone(bone).expect("bone");
        avatar.pose().globals[node]
            .to_scale_rotation_translation()
            .1
    };
    let ahead: Vec3 = (turn(B::Head).inverse() * turn(bone)) * Vec3::Z;
    (
        ahead.x.atan2(ahead.z).to_degrees(),
        (-ahead.y).asin().to_degrees(),
    )
}

/// Looks this many degrees to its left and down.
fn look(avatar: &mut Avatar, yaw: f32, pitch: f32) {
    avatar.set_look_target(Vec3::ZERO, 0.0);
    avatar.update(0.0);
    let eyes = avatar.bone_position(B::Head).expect("head") + Vec3::Y * 0.06;
    let turn = Quat::from_rotation_y(yaw.to_radians()) * Quat::from_rotation_x(pitch.to_radians());
    avatar.set_look_target(eyes + turn * Vec3::Z * 100.0, 1.0);
    avatar.update(0.0);
}

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3
}

#[test]
fn eyes_turn_as_far_as_the_file_says() {
    let model = vrm1(&ranges("bone"), &json!({}), &json!([{}]));
    let mut avatar = Avatar::new(model).expect("moves");
    for (to, left, right) in [
        // The eye on the side of the target turns outwards, the other one inwards.
        ((45.0, 0.0), (6.0, 0.0), (2.0, 0.0)),
        ((-45.0, 0.0), (-2.0, 0.0), (-6.0, 0.0)),
        ((0.0, 45.0), (0.0, 5.0), (0.0, 5.0)),
        ((0.0, -45.0), (0.0, -3.0), (0.0, -3.0)),
        ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0)),
    ] {
        look(&mut avatar, to.0, to.1);
        let eyes = (eye(&avatar, B::LeftEye), eye(&avatar, B::RightEye));
        assert!(
            near(eyes.0, left) && near(eyes.1, right),
            "{to:?}: {eyes:?}"
        );
    }
}

#[test]
fn eyes_never_go_past_the_target() {
    // Eyes that follow one to one: the head already did most of it.
    let one = json!({ "inputMaxValue": 30, "outputScale": 30 });
    let look_at = json!({ "type": "bone", "rangeMapHorizontalInner": one,
        "rangeMapHorizontalOuter": one, "rangeMapVerticalDown": one, "rangeMapVerticalUp": one });
    let mut avatar = Avatar::new(vrm1(&look_at, &json!({}), &json!([{}]))).expect("moves");
    look(&mut avatar, 20.0, 0.0);
    assert!(near(eye(&avatar, B::LeftEye), (4.0, 0.0)));
}

#[test]
fn eyes_stay_on_the_target_while_the_head_follows_or_nods() {
    let one = json!({ "inputMaxValue": 30, "outputScale": 30 });
    let look_at = json!({ "type": "bone", "rangeMapHorizontalInner": one,
        "rangeMapHorizontalOuter": one, "rangeMapVerticalDown": one, "rangeMapVerticalUp": one });
    let mut avatar = Avatar::new(vrm1(&look_at, &json!({}), &json!([{}]))).expect("moves");
    look(&mut avatar, 20.0, 0.0);
    let eyes = avatar.bone_position(B::Head).expect("head") + Vec3::Y * 0.06;
    let to = |yaw: f32| eyes + Quat::from_rotation_y(yaw.to_radians()) * Vec3::Z * 100.0;
    for (head, left) in [(0.0, 20.0), (10.0, 12.0), (20.0, 4.0), (30.0, -4.0)] {
        avatar.set_head_target(Some(to(head)));
        avatar.update(0.0);
        let eye = eye(&avatar, B::LeftEye);
        // The head itself is tilted a little by its posture.
        let is_there = (eye.0 - left).abs() < 0.5 && eye.1.abs() < 1.2;
        assert!(is_there, "head at {head}: {eye:?}");
    }
    avatar.set_look_target(to(0.0), 1.0);
    avatar.set_head_target(None);
    avatar.set_talk(&nudgeling_figure::talking::Talk {
        head: Vec3::X * 0.1,
        ..Default::default()
    });
    avatar.update(0.0);
    let eye = eye(&avatar, B::LeftEye);
    assert!(near(eye, (0.0, -5.73)), "up as the head goes down: {eye:?}");
}

#[test]
fn a_gaze_made_of_expressions_moves_pictures_and_not_the_eyes() {
    let to = |x: f32| json!({ "textureTransformBinds": [{ "material": 0, "offset": [x, 0], "scale": [1, 1] }] });
    let faces = json!({ "lookLeft": to(0.2), "lookRight": to(-0.2),
        "happy": { "overrideLookAt": "block",
            "morphTargetBinds": [{ "node": 0, "index": 0, "weight": 1 }] } });
    let model = vrm1(&ranges("expression"), &faces, &json!([{}]));
    assert_eq!(model.look.expect("look").kind, LookKind::Expression);
    let mut avatar = Avatar::new(model).expect("moves");
    look(&mut avatar, 45.0, 0.0);
    let shift = |avatar: &Avatar| avatar.pose().materials[0].shift.offset.x;
    assert!((shift(&avatar) - 0.1).abs() < 0.01, "half of the way");
    assert!(near(eye(&avatar, B::LeftEye), (0.0, 0.0)));
    look(&mut avatar, -90.0, 0.0);
    assert!((shift(&avatar) + 0.2).abs() < 0.01);
    avatar.set_expression("happy", 0.3);
    avatar.update(0.0);
    assert_eq!(shift(&avatar), 0.0, "happy blocks the gaze");
}

#[test]
fn reads_expressions_and_pictures_of_vrm_1() {
    let place = json!({ "KHR_texture_transform": { "offset": [0.5, 0.25], "rotation": 1.0,
        "scale": [2, 3] } });
    let materials = json!([
        { "emissiveFactor": [0.1, 0.1, 0.1],
          "pbrMetallicRoughness": { "baseColorTexture": { "index": 0, "extensions": place } },
          "extensions": {
            "KHR_materials_emissive_strength": { "emissiveStrength": 2 },
            "VRMC_materials_mtoon": { "shadeColorFactor": [1, 1, 1],
                "uvAnimationScrollXSpeedFactor": 0.5, "uvAnimationScrollYSpeedFactor": -1,
                "uvAnimationRotationSpeedFactor": 2 } } },
        {},
    ]);
    let color = |material: usize, kind: &str| json!({ "material": material, "type": kind, "targetValue": [1, 0.5, 0.25, 0.5] });
    let faces = json!({ "angry": { "isBinary": true, "overrideBlink": "block",
        "overrideMouth": "blend",
        "materialColorBinds": [color(0, "color"), color(0, "emissionColor"),
            color(0, "shadeColor"),
            // No matcap, no toon material, no such material, no such color.
            color(0, "matcapColor"), color(1, "rimColor"), color(9, "color"), color(0, "x")],
        "textureTransformBinds": [{ "material": 1, "offset": [0.5, 0] },
            { "material": 9, "offset": [1, 1] }] } });
    let model = vrm1(&json!(null), &faces, &materials);
    assert!(model.look.is_none());
    let m = &model.materials[0];
    let base = m.uv[Map::Base as usize];
    assert_eq!((base.offset, base.rotation), (Vec2::new(0.5, 0.25), 1.0));
    assert_eq!(base.scale, Vec2::new(2.0, 3.0));
    assert_eq!(m.uv[Map::Shade as usize].scale, Vec2::ONE);
    let moves = m.uv_animation.expect("moves");
    assert_eq!((moves.scroll, moves.rotation), (Vec2::new(0.5, -1.0), 2.0));
    assert!(model.materials[1].uv_animation.is_none());

    let angry = &model.expressions["angry"];
    assert!(angry.is_binary && !angry.is_empty());
    assert_eq!(
        (angry.blink, angry.look, angry.mouth),
        (Override::Block, Override::None, Override::Blend)
    );
    let colors: Vec<_> = angry.colors.iter().map(|c| (c.slot, c.target)).collect();
    let target = Vec4::new(1.0, 0.5, 0.25, 0.5);
    assert_eq!(
        colors,
        [
            (ColorSlot::Base, target),
            (ColorSlot::Emissive, Vec4::new(2.0, 1.0, 0.5, 1.0)),
            (ColorSlot::Shade, target),
        ]
    );
    assert_eq!(angry.uvs.len(), 1);
    assert_eq!((angry.uvs[0].material, angry.uvs[0].scale), (1, Vec2::ONE));
    assert!(model.holes_change(0) && model.holes_change(1));
}

#[test]
fn reads_the_same_from_vrm_0() {
    let range = |y: f32| json!({ "curve": [0, 0, 0, 1, 1, 1, 1, 0], "xRange": 45, "yRange": y });
    let first = json!({ "firstPersonBoneOffset": { "x": 0, "y": 0.1, "z": 0.02 },
        "lookAtTypeName": "BlendShape", "lookAtHorizontalOuter": range(0.5),
        "lookAtVerticalUp": range(0.7) });
    let value = |property: &str, target: [f32; 4]| json!({ "materialName": "face", "propertyName": property, "targetValue": target });
    let groups = json!([
        { "name": "LookLeft", "presetName": "lookleft",
          "materialValues": [value("_MainTex_ST", [0.5, 0.25, 0.1, 0.2])] },
        { "name": "LookUp", "presetName": "lookup",
          "materialValues": [value("_MainTex_ST_T", [9.0, 0.25, 9.0, 0.2])] },
        { "name": "Joy", "presetName": "joy", "isBinary": true,
          "materialValues": [value("_Color", [0.5, 1.0, 0.0, 0.5]), value("_Unknown", [1.0; 4])],
          "binds": [{ "mesh": 0, "index": 0, "weight": 100 }] },
    ]);
    let properties = json!([{ "name": "face", "shader": "VRM/MToon",
        "floatProperties": { "_UvAnimScrollX": 1, "_UvAnimScrollY": 2, "_UvAnimRotation": 0.5 },
        "vectorProperties": { "_MainTex": [0.1, 0.2, 0.5, 0.25] },
        "textureProperties": { "_UvAnimMaskTexture": 3 } }]);
    let model = vrm0(&first, &groups, &properties);

    let look = model.look.expect("look");
    assert_eq!(look.kind, LookKind::Expression);
    assert_eq!(look.offset, Vec3::new(0.0, 0.1, -0.02));
    assert_eq!((look.outer.input_max, look.outer.output), (45.0, 0.5));
    assert_eq!((look.up.output, look.down.output), (0.7, 1.0));

    // The lower quarter in Unity: V counts from below there.
    let place = model.materials[0].uv[Map::Rim as usize];
    let near = |a: Vec2, x: f32, y: f32| a.abs_diff_eq(Vec2::new(x, y), 1e-6);
    assert!(near(place.offset, 0.1, 0.55) && near(place.scale, 0.5, 0.25));
    let moves = model.materials[0].uv_animation.expect("moves");
    assert_eq!(moves.scroll, Vec2::new(1.0, -2.0));
    assert!((moves.rotation - std::f32::consts::PI).abs() < 1e-6);
    assert!(moves.mask == Some(3) && moves.mask_in_red);

    let left = &model.expressions["lookLeft"].uvs[0];
    assert!(near(left.offset, 0.1, 0.55) && near(left.scale, 0.5, 0.25));
    let up = &model.expressions["lookUp"].uvs[0];
    assert!(near(up.offset, 0.1, 0.55) && near(up.scale, 0.5, 0.25));
    let happy = &model.expressions["happy"];
    assert!(happy.is_binary && happy.morphs.len() == 1 && happy.colors.len() == 1);
    let color = happy.colors[0].target;
    assert!((color.x - 0.214).abs() < 0.001 && color.y > 0.999 && color.w == 0.5);
}

#[test]
fn reads_variants_of_materials() {
    let mut json: Value = json!({ "KHR_materials_variants": { "variants": [
        { "name": "Day" }, { "name": "Night" }] } });
    json["VRMC_vrm"] = json!({ "specVersion": "1.0", "humanoid": { "humanBones": {
        "hips": { "node": 0 }, "head": { "node": 1 } } } });
    let bytes = file(&json, &json!([{ "name": "red" }, { "name": "blue" }]));
    let plain = load_bytes(&bytes).expect("loads");
    assert_eq!(plain.looks, ["Day", "Night"]);
    assert_eq!(plain.primitives.len(), 1, "all look the same");

    let mapping = r#"{"extensions":{"KHR_materials_variants":{"mappings":[{"material":1,"variants":[1,9]},{"material":7,"variants":[0]}]}},"attributes""#;
    let model = load_bytes(&with_primitive(&bytes, mapping)).expect("loads");
    let looks: Vec<_> = model
        .primitives
        .iter()
        .map(|p| (p.material, p.looks.clone()))
        .collect();
    assert_eq!(looks, [(0, vec![0, 1]), (1, vec![2])]);
}

/// The same file, its primitive beginning like this.
fn with_primitive(bytes: &[u8], start: &str) -> Vec<u8> {
    let length = |at: usize| {
        let bytes = bytes[at..at + 4].try_into().expect("four");
        usize::try_from(u32::from_le_bytes(bytes)).expect("small")
    };
    let end = 20 + length(12);
    let json = std::str::from_utf8(&bytes[20..end]).expect("text");
    let mut json = json
        .replacen(r#"{"attributes""#, start, 1)
        .trim_end()
        .to_owned();
    while !json.len().is_multiple_of(4) {
        json.push(' ');
    }
    let size = |n: usize| u32::try_from(n).expect("small").to_le_bytes();
    let mut out = bytes[..8].to_vec();
    out.extend(size(20 + json.len() + bytes.len() - end));
    out.extend(size(json.len()));
    out.extend(b"JSON");
    out.extend(json.as_bytes());
    out.extend(&bytes[end..]);
    out
}

#[test]
fn reads_the_name_of_both_versions() {
    let one = json!({ "VRMC_vrm": { "specVersion": "1.0", "meta": { "name": " Mira\n Falk " },
        "humanoid": { "humanBones": { "hips": { "node": 0 }, "head": { "node": 1 } } } } });
    let old = json!({ "VRM": { "meta": { "title": "Mira" }, "humanoid": { "humanBones":
        [{ "bone": "hips", "node": 0 }, { "bone": "head", "node": 1 }] } } });
    let materials = json!([{ "name": "face" }]);
    let name = |vrm: &Value| load_bytes(&file(vrm, &materials)).expect("loads").name;
    assert_eq!(name(&one), "Mira Falk");
    assert_eq!(name(&old), "Mira");
    assert_eq!(vrm1(&json!({}), &json!({}), &materials).name, "");
}
