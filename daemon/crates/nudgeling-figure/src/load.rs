//! Reads GLB, VRM 0.x and VRM 1.0 into a [`Model`].
//!
//! A plain GLB from Blender says with custom properties (glTF `extras`) what
//! the format has no place for, see `docs/FIGURES.md`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use serde_json::Value;

use crate::bones::HumanBone;
use crate::model::{
    Alpha, Collider, ColorBind, ColorSlot, Constraint, ConstraintKind, Expression, LookAt,
    LookKind, Map, Material, MeshInstance, Model, Morph, MorphBind, Node, OutlineMode, Override,
    Primitive, RangeMap, Skin, SpringChain, SpringJoint, Texture, Toon, Trs, UvAnimation, UvBind,
    UvTransform,
};

/// Larger files are no figures.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

/// The figure is some hundred pixels high: more is only a waste of memory.
const MAX_TEXTURE: u32 = 1024;
/// So many textures are decoded at the same time.
const AT_ONCE: usize = 6;

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("no valid glTF: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("the file is not a figure: {0}")]
    Content(&'static str),
}

/// Several materials for one surface.
const VARIANTS: &str = "KHR_materials_variants";
/// Nobody has more.
const MAX_LOOKS: usize = 32;

/// Clips of the file that are kept start with this.
const WING_CLIPS: &str = "Wings_";

pub fn load_file(path: &Path) -> Result<Model, LoadError> {
    if std::fs::metadata(path)?.len() > MAX_BYTES {
        return Err(LoadError::Content("larger than 512 MB"));
    }
    load_bytes(&std::fs::read(path)?)
}

/// Whoever made the file may have made mistakes. The library checks no numbers
/// that point to something else in it and panics where there is nothing.
pub fn load_bytes(bytes: &[u8]) -> Result<Model, LoadError> {
    std::panic::catch_unwind(|| read(bytes)).unwrap_or(Err(LoadError::Content("it is damaged")))
}

fn read(bytes: &[u8]) -> Result<Model, LoadError> {
    // VRM files name extensions as required that the validation does not know.
    let file = gltf::Gltf::from_slice_without_validation(bytes)?;
    let glb = gltf::Glb::from_slice(bytes)
        .map_err(|_| LoadError::Content("only binary glTF (.glb, .vrm)"))?;
    let json: Value =
        serde_json::from_slice(&glb.json).map_err(|_| LoadError::Content("broken JSON"))?;
    let blob: &[u8] = file.blob.as_deref().unwrap_or_default();
    check_ranges(&file.document, blob)?;

    let mut model = Model::default();
    let map = read_nodes(&file.document, &json, &mut model)?;
    model.textures = read_textures(&file.document, blob);
    model.materials = file
        .document
        .materials()
        .map(|m| read_material(&m, &json))
        .collect();
    // For primitives without a material.
    let plain = model.materials.len();
    model.materials.push(Material::default());
    model.looks = list(&json["extensions"][VARIANTS]["variants"])
        .take(MAX_LOOKS)
        .map(|v| v["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    read_skins(&file.document, blob, &map, &mut model);
    let instances = read_meshes(&file.document, blob, &json, &map, plain, &mut model)?;

    model.motions = crate::clip::node_motions(&json, blob, &map, WING_CLIPS);

    let ext = &json["extensions"];
    if ext["VRMC_vrm"].is_object() {
        read_vrm1(&json, &map, &instances, &mut model);
    } else if ext["VRM"].is_object() {
        read_vrm0(&json, &file.document, &map, &instances, &mut model);
    } else {
        read_plain(&json, &map, &mut model);
    }
    if model.primitives.is_empty() {
        return Err(LoadError::Content("there is nothing to see in it"));
    }
    crate::sleeves::loosen(&mut model);
    crate::hoop::loosen(&mut model);
    Ok(model)
}

/// Every accessor must lie inside the data, as the readers do not check it.
fn check_ranges(doc: &gltf::Document, blob: &[u8]) -> Result<(), LoadError> {
    const BAD: LoadError = LoadError::Content("data outside of the file");
    let view_ok = |v: &gltf::buffer::View<'_>| {
        matches!(v.buffer().source(), gltf::buffer::Source::Bin)
            && v.offset()
                .checked_add(v.length())
                .is_some_and(|e| e <= blob.len())
    };
    if !doc.views().all(|v| view_ok(&v)) {
        return Err(BAD);
    }
    for a in doc.accessors() {
        // Points that are only told where they are not zero need no data for
        // it, but nothing in the file has more points than the file has bytes.
        if a.count() > blob.len() {
            return Err(BAD);
        }
        let Some(view) = a.view() else { continue };
        let stride = view.stride().unwrap_or(a.size());
        let end = a
            .count()
            .saturating_sub(1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(a.offset() + a.size()));
        if a.count() > 0 && end.is_none_or(|e| e > view.length()) {
            return Err(BAD);
        }
    }
    Ok(())
}

/// Nodes in an order with parents first. Returns old index -> new index.
fn read_nodes(
    doc: &gltf::Document,
    json: &Value,
    model: &mut Model,
) -> Result<Vec<usize>, LoadError> {
    let count = doc.nodes().count();
    let mut map = vec![usize::MAX; count];
    let mut has_parent = vec![false; count];
    for n in doc.nodes() {
        for c in n.children() {
            has_parent[c.index()] = true;
        }
    }
    let turned = json["extensions"]["VRM"].is_object();
    let mut queue: std::collections::VecDeque<(gltf::Node<'_>, Option<usize>)> = doc
        .nodes()
        .filter(|n| !has_parent[n.index()])
        .map(|n| (n, None))
        .collect();
    while let Some((node, parent)) = queue.pop_front() {
        if map[node.index()] != usize::MAX {
            return Err(LoadError::Content("a node with two parents"));
        }
        let (t, r, s) = node.transform().decomposed();
        let mut rest = Trs {
            translation: t.into(),
            rotation: turn_of(r),
            scale: s.into(),
        };
        if turned && parent.is_none() {
            let half = Quat::from_rotation_y(std::f32::consts::PI);
            rest.translation = half * rest.translation;
            rest.rotation = half * rest.rotation;
        }
        let id = model.nodes.len();
        map[node.index()] = id;
        model.nodes.push(Node {
            name: node.name().unwrap_or_default().to_owned(),
            parent,
            rest,
        });
        queue.extend(node.children().map(|c| (c, Some(id))));
    }
    if model.nodes.len() != count {
        return Err(LoadError::Content("nodes in a circle"));
    }
    model.turned = turned;
    Ok(map)
}

/// Some files have only zeros there.
fn turn_of(numbers: [f32; 4]) -> Quat {
    let length = Vec4::from(numbers).length();
    if length.is_finite() && length > 1e-6 {
        Quat::from_array(numbers).normalize()
    } else {
        Quat::IDENTITY
    }
}

fn read_textures(doc: &gltf::Document, blob: &[u8]) -> Vec<Texture> {
    let sources: Vec<(Option<&[u8]>, bool)> = doc
        .textures()
        .map(|t| {
            let data = match t.source().source() {
                gltf::image::Source::View { view, .. } => {
                    blob.get(view.offset()..view.offset() + view.length())
                }
                gltf::image::Source::Uri { .. } => None,
            };
            (
                data,
                t.sampler().wrap_s() != gltf::texture::WrappingMode::ClampToEdge,
            )
        })
        .collect();
    // Decoding takes most of the loading time.
    // A few at a time: each needs up to 64 MB until it is made smaller.
    let cores = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let next = AtomicUsize::new(0);
    let done: Vec<OnceLock<Texture>> = sources.iter().map(|_| OnceLock::new()).collect();
    std::thread::scope(|scope| {
        for _ in 0..cores.min(AT_ONCE).min(sources.len()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((data, repeat)) = sources.get(i) else {
                        return;
                    };
                    // One that breaks the decoder does not cost the figure.
                    let texture =
                        std::panic::catch_unwind(|| decode(data.unwrap_or_default(), *repeat));
                    let _ = done[i].set(texture.unwrap_or_else(|_| {
                        tracing::warn!(texture = i, "a texture of the figure breaks the decoder");
                        white()
                    }));
                }
            });
        }
    });
    done.into_iter()
        .map(|texture| texture.into_inner().unwrap_or_else(white))
        .collect()
}

fn decode(data: &[u8], repeat: bool) -> Texture {
    match image::load_from_memory(data) {
        Ok(picture) => {
            let picture = picture.into_rgba8();
            let mut out = Texture {
                width: picture.width(),
                height: picture.height(),
                rgba: picture.into_raw(),
                repeat,
            };
            while out.width.max(out.height) > MAX_TEXTURE && out.width.min(out.height) > 1 {
                make_even(&mut out);
                out = halved(&out);
            }
            out
        }
        Err(error) => {
            tracing::warn!(%error, "a texture of the figure cannot be read");
            white()
        }
    }
}

/// Without the last row or column if their number is odd.
fn make_even(texture: &mut Texture) {
    let row = texture.width as usize * 4;
    if !texture.width.is_multiple_of(2) {
        let lines = texture.rgba.chunks_exact(row);
        texture.rgba = lines.flat_map(|line| &line[..row - 4]).copied().collect();
        texture.width -= 1;
    }
    if !texture.height.is_multiple_of(2) {
        texture.height -= 1;
        let bytes = texture.width as usize * 4 * texture.height as usize;
        texture.rgba.truncate(bytes);
    }
}

/// Half the size. Visible texels count more than invisible ones, whose color
/// would show at the edges.
#[allow(clippy::cast_possible_truncation)]
fn halved(from: &Texture) -> Texture {
    let (width, height) = (from.width / 2, from.height / 2);
    let row = from.width as usize * 4;
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for lines in from.rgba.chunks_exact(row * 2) {
        for x in (0..row).step_by(8) {
            let four = [x, x + 4, row + x, row + x + 4];
            let weights = four.map(|i| u32::from(lines[i + 3]) + 1);
            let sum: u32 = weights.iter().sum();
            for c in 0..3 {
                let color: u32 = (0..4)
                    .map(|i| u32::from(lines[four[i] + c]) * weights[i])
                    .sum();
                rgba.push(((color + sum / 2) / sum) as u8);
            }
            rgba.push(((sum - 4 + 2) / 4) as u8);
        }
    }
    Texture {
        width,
        height,
        rgba,
        repeat: from.repeat,
    }
}

fn white() -> Texture {
    Texture {
        width: 1,
        height: 1,
        rgba: vec![255; 4],
        repeat: true,
    }
}

fn read_material(m: &gltf::Material<'_>, json: &Value) -> Material {
    let raw = m.index().map_or(&Value::Null, |i| &json["materials"][i]);
    let pbr = m.pbr_metallic_roughness();
    let mut out = Material {
        name: m.name().unwrap_or_default().to_owned(),
        base_color: pbr.base_color_factor().into(),
        base_texture: pbr.base_color_texture().map(|t| t.texture().index()),
        alpha: match m.alpha_mode() {
            gltf::material::AlphaMode::Opaque => Alpha::Opaque,
            gltf::material::AlphaMode::Mask => Alpha::Mask,
            gltf::material::AlphaMode::Blend => Alpha::Blend,
        },
        alpha_cutoff: m.alpha_cutoff().unwrap_or(0.5),
        double_sided: m.double_sided(),
        depth_write: !matches!(m.alpha_mode(), gltf::material::AlphaMode::Blend),
        queue_offset: 0,
        emissive: Vec3::from(m.emissive_factor()) * emissive_strength(raw),
        emissive_texture: m.emissive_texture().map(|t| t.texture().index()),
        normal_texture: m.normal_texture().map(|t| t.texture().index()),
        normal_scale: m.normal_texture().map_or(1.0, |t| t.scale()),
        roughness: pbr.roughness_factor(),
        metallic: pbr.metallic_factor(),
        toon: None,
        unlit: raw["extensions"]["KHR_materials_unlit"].is_object(),
        ..Material::default()
    };
    out.uv[Map::Base as usize] = uv_transform(&raw["pbrMetallicRoughness"]["baseColorTexture"]);
    out.uv[Map::Emissive as usize] = uv_transform(&raw["emissiveTexture"]);
    out.uv[Map::Normal as usize] = uv_transform(&raw["normalTexture"]);
    let mtoon = &raw["extensions"]["VRMC_materials_mtoon"];
    if mtoon.is_object() {
        out.unlit = false;
        for (map, name) in [
            (Map::Shade, "shadeMultiplyTexture"),
            (Map::Rim, "rimMultiplyTexture"),
            (Map::Motion, "uvAnimationMaskTexture"),
            (Map::Outline, "outlineWidthMultiplyTexture"),
        ] {
            out.uv[map as usize] = uv_transform(&mtoon[name]);
        }
        out.uv_animation = moving(UvAnimation {
            scroll: Vec2::new(
                num(&mtoon["uvAnimationScrollXSpeedFactor"], 0.0),
                num(&mtoon["uvAnimationScrollYSpeedFactor"], 0.0),
            ),
            rotation: num(&mtoon["uvAnimationRotationSpeedFactor"], 0.0),
            mask: texture(&mtoon["uvAnimationMaskTexture"]),
            mask_in_red: false,
        });
        out.depth_write |= mtoon["transparentWithZWrite"].as_bool().unwrap_or(false);
        #[allow(clippy::cast_possible_truncation)]
        {
            out.queue_offset = mtoon["renderQueueOffsetNumber"].as_i64().unwrap_or(0) as i32;
        }
        out.toon = Some(Toon {
            shade_color: vec3(&mtoon["shadeColorFactor"], Vec3::ZERO),
            shade_texture: texture(&mtoon["shadeMultiplyTexture"]),
            shading_shift: num(&mtoon["shadingShiftFactor"], 0.0),
            shading_toony: num(&mtoon["shadingToonyFactor"], 0.9),
            gi_equalization: num(&mtoon["giEqualizationFactor"], 0.9),
            matcap: vec3(&mtoon["matcapFactor"], Vec3::ONE)
                * f32::from(u8::from(mtoon["matcapTexture"].is_object())),
            matcap_texture: texture(&mtoon["matcapTexture"]),
            rim_color: vec3(&mtoon["parametricRimColorFactor"], Vec3::ZERO),
            rim_texture: texture(&mtoon["rimMultiplyTexture"]),
            rim_power: num(&mtoon["parametricRimFresnelPowerFactor"], 5.0),
            rim_lift: num(&mtoon["parametricRimLiftFactor"], 0.0),
            rim_lighting_mix: num(&mtoon["rimLightingMixFactor"], 1.0),
            outline: match mtoon["outlineWidthMode"].as_str() {
                Some("worldCoordinates") => OutlineMode::World,
                Some("screenCoordinates") => OutlineMode::Screen,
                _ => OutlineMode::None,
            },
            outline_width: num(&mtoon["outlineWidthFactor"], 0.0),
            outline_texture: texture(&mtoon["outlineWidthMultiplyTexture"]),
            outline_color: vec3(&mtoon["outlineColorFactor"], Vec3::ZERO),
            outline_lighting_mix: num(&mtoon["outlineLightingMixFactor"], 1.0),
        });
        return out;
    }
    let extras = &raw["extras"];
    if let Some(shade) = extras.get("toon_shade_color") {
        let width = num(&extras["outline_width"], 0.0);
        out.uv[Map::Shade as usize] = out.uv[Map::Base as usize];
        out.unlit = false;
        out.toon = Some(Toon {
            shade_color: vec3(shade, Vec3::splat(0.7)),
            shade_texture: out.base_texture,
            shading_shift: num(&extras["toon_shift"], -0.05),
            shading_toony: num(&extras["toon_hardness"], 0.95),
            rim_color: vec3(&extras["rim_color"], Vec3::ZERO),
            rim_power: num(&extras["rim_power"], 5.0),
            outline: if width > 0.0 {
                OutlineMode::World
            } else {
                OutlineMode::None
            },
            outline_width: width,
            outline_color: vec3(&extras["outline_color"], Vec3::ZERO),
            ..Toon::default()
        });
        out.depth_write |= extras["depth_write"].as_bool().unwrap_or(false)
            || num(&extras["depth_write"], 0.0) > 0.0;
    }
    out
}

/// Factor on the light a surface gives off.
fn emissive_strength(raw: &Value) -> f32 {
    let ext = &raw["extensions"];
    num(
        &ext["KHR_materials_emissive_strength"]["emissiveStrength"],
        1.0,
    ) * num(
        &ext["VRMC_materials_hdr_emissiveMultiplier"]["emissiveMultiplier"],
        1.0,
    )
}

/// `KHR_texture_transform` of a texture info.
fn uv_transform(info: &Value) -> UvTransform {
    let t = &info["extensions"]["KHR_texture_transform"];
    UvTransform {
        offset: vec2(&t["offset"], Vec2::ZERO),
        rotation: num(&t["rotation"], 0.0),
        scale: vec2(&t["scale"], Vec2::ONE),
    }
}

/// `None` if nothing moves.
fn moving(animation: UvAnimation) -> Option<UvAnimation> {
    (animation.scroll != Vec2::ZERO || animation.rotation != 0.0).then_some(animation)
}

/// Unity counts V from below: the same place seen from above.
fn from_below(scale: Vec2, offset: Vec2) -> UvTransform {
    UvTransform {
        offset: Vec2::new(offset.x, 1.0 - scale.y - offset.y),
        rotation: 0.0,
        scale,
    }
}

fn read_skins(doc: &gltf::Document, blob: &[u8], map: &[usize], model: &mut Model) {
    for skin in doc.skins() {
        let joints: Vec<usize> = skin.joints().map(|j| map[j.index()]).collect();
        let mut inverse_binds: Vec<Mat4> = skin
            .reader(|_| Some(blob))
            .read_inverse_bind_matrices()
            .map(|m| m.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_default();
        inverse_binds.resize(joints.len(), Mat4::IDENTITY);
        model.skins.push(Skin {
            joints,
            inverse_binds,
        });
    }
}

/// The materials of a primitive and the looks each is there in
/// (`KHR_materials_variants`). Mostly there is only one, in all looks.
fn read_looks(
    raw: &Value,
    first: usize,
    materials: usize,
    looks: usize,
) -> Vec<(usize, Vec<usize>)> {
    let mut of_look = vec![first; looks + 1];
    for mapping in list(&raw["extensions"][VARIANTS]["mappings"]) {
        let Some(material) = index(&mapping["material"]).filter(|m| *m < materials) else {
            continue;
        };
        for look in list(&mapping["variants"]).filter_map(index) {
            if let Some(place) = of_look.get_mut(look.saturating_add(1)) {
                *place = material;
            }
        }
    }
    if of_look.iter().all(|m| *m == first) {
        return vec![(first, Vec::new())];
    }
    let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (look, material) in of_look.into_iter().enumerate() {
        out.entry(material).or_default().push(look);
    }
    out.into_iter().collect()
}

/// Where the meshes went: (old node, old mesh) per instance.
type Instances = Vec<(usize, usize)>;

fn read_meshes(
    doc: &gltf::Document,
    blob: &[u8],
    json: &Value,
    map: &[usize],
    plain: usize,
    model: &mut Model,
) -> Result<Instances, LoadError> {
    let mut instances = Instances::new();
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let raw = &json["meshes"][mesh.index()];
        let names = [
            &raw["extras"]["targetNames"],
            &raw["primitives"][0]["extras"]["targetNames"],
        ]
        .into_iter()
        .find_map(Value::as_array);
        let count = mesh
            .primitives()
            .map(|p| p.morph_targets().count())
            .max()
            .unwrap_or(0);
        let mut morph_weights = mesh.weights().map(<[f32]>::to_vec).unwrap_or_default();
        morph_weights.resize(count, 0.0);
        let instance = model.instances.len();
        model.instances.push(MeshInstance {
            node: map[node.index()],
            skin: node.skin().map(|s| s.index()),
            morph_names: (0..count)
                .map(|i| {
                    names
                        .and_then(|n| n.get(i))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                })
                .collect(),
            morph_weights,
        });
        instances.push((node.index(), mesh.index()));
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            if let Some(mut read) = read_primitive(&primitive, blob, count)? {
                read.instance = instance;
                let material = primitive.material().index().unwrap_or(plain);
                if model.instances[instance].skin.is_none() {
                    read.joints.clear();
                    read.weights.clear();
                }
                let raw = &raw["primitives"][primitive.index()];
                for (material, looks) in read_looks(raw, material, plain, model.looks.len()) {
                    // Files can only change materials, so what a look does not
                    // have wears one that nobody sees.
                    if !looks.is_empty() && model.materials[material].is_unseen() {
                        continue;
                    }
                    model.primitives.push(Primitive {
                        material,
                        looks,
                        ..read.clone()
                    });
                }
            }
        }
    }
    Ok(instances)
}

fn read_primitive(
    p: &gltf::Primitive<'_>,
    blob: &[u8],
    morphs: usize,
) -> Result<Option<Primitive>, LoadError> {
    let reader = p.reader(|_| Some(blob));
    let Some(positions) = reader.read_positions() else {
        return Ok(None);
    };
    let positions: Vec<Vec3> = positions.map(Vec3::from).collect();
    let count = positions.len();
    let last = u32::try_from(count).map_err(|_| LoadError::Content("too many points"))?;
    let indices: Vec<u32> = reader
        .read_indices()
        .map_or_else(|| (0..last).collect(), |i| i.into_u32().collect());
    if indices.iter().any(|i| *i >= last) {
        return Err(LoadError::Content("triangles without points"));
    }
    let normals: Vec<Vec3> = match reader.read_normals() {
        Some(n) => n.map(Vec3::from).collect(),
        None => smooth_normals(&positions, &indices),
    };
    let mut out = Primitive {
        uvs: reader
            .read_tex_coords(0)
            .map_or_else(Vec::new, |t| t.into_f32().map(Vec2::from).collect()),
        colors: reader
            .read_colors(0)
            .map_or_else(Vec::new, |c| c.into_rgba_f32().map(Vec4::from).collect()),
        joints: reader
            .read_joints(0)
            .map_or_else(Vec::new, |j| j.into_u16().collect()),
        weights: reader.read_weights(0).map_or_else(Vec::new, |w| {
            w.into_f32().map(|w| normalized(w.into())).collect()
        }),
        positions,
        normals,
        indices,
        ..Primitive::default()
    };
    out.normals.resize(count, Vec3::Y);
    out.uvs.resize(count, Vec2::ZERO);
    if !out.colors.is_empty() {
        out.colors.resize(count, Vec4::ONE);
    }
    if !out.joints.is_empty() {
        out.joints.resize(count, [0; 4]);
        out.weights.resize(count, Vec4::X);
    }
    for (moved, turned, _) in reader.read_morph_targets() {
        let moved: Vec<Vec3> = moved.map_or_else(Vec::new, |m| m.map(Vec3::from).collect());
        let turned: Vec<Vec3> = turned.map_or_else(Vec::new, |m| m.map(Vec3::from).collect());
        let mut morph = Morph::default();
        for (i, vertex) in (0..last).enumerate() {
            let by = moved.get(i).copied().unwrap_or_default();
            let normal = turned.get(i).copied().unwrap_or_default();
            if by.length_squared() > 1e-14 || normal.length_squared() > 1e-10 {
                morph.vertices.push(vertex);
                morph.positions.push(by);
                morph.normals.push(normal);
            }
        }
        out.morphs.push(morph);
    }
    out.morphs.resize_with(morphs, Morph::default);
    compact(&mut out);
    Ok(Some(out))
}

/// Drops points that no triangle uses: some files share all points of a mesh
/// between its surfaces.
fn compact(p: &mut Primitive) {
    let mut to = vec![u32::MAX; p.positions.len()];
    let mut used = Vec::new();
    for i in &mut p.indices {
        let place = &mut to[*i as usize];
        if *place == u32::MAX {
            *place = u32::try_from(used.len()).unwrap_or(u32::MAX);
            used.push(*i as usize);
        }
        *i = *place;
    }
    fn pick<T: Copy>(from: &mut Vec<T>, used: &[usize]) {
        if !from.is_empty() {
            *from = used.iter().map(|i| from[*i]).collect();
        }
    }
    pick(&mut p.positions, &used);
    pick(&mut p.normals, &used);
    pick(&mut p.uvs, &used);
    pick(&mut p.colors, &used);
    pick(&mut p.joints, &used);
    pick(&mut p.weights, &used);
    for morph in &mut p.morphs {
        let kept: Vec<usize> = (0..morph.vertices.len())
            .filter(|i| to[morph.vertices[*i] as usize] != u32::MAX)
            .collect();
        pick(&mut morph.vertices, &kept);
        pick(&mut morph.positions, &kept);
        pick(&mut morph.normals, &kept);
        for vertex in &mut morph.vertices {
            *vertex = to[*vertex as usize];
        }
    }
}

fn normalized(w: Vec4) -> Vec4 {
    let sum = w.element_sum();
    if sum > 1e-6 { w / sum } else { Vec4::X }
}

fn smooth_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; positions.len()];
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        for i in [a, b, c] {
            out[i] += n;
        }
    }
    out.iter().map(|n| n.normalize_or(Vec3::Y)).collect()
}

/// One line without control characters.
fn name_in(value: &Value) -> String {
    let words = value.as_str().unwrap_or_default().split_whitespace();
    let line = words.collect::<Vec<_>>().join(" ");
    line.chars().filter(|c| !c.is_control()).collect()
}

fn read_vrm1(json: &Value, map: &[usize], instances: &Instances, model: &mut Model) {
    let vrm = &json["extensions"]["VRMC_vrm"];
    model.name = name_in(&vrm["meta"]["name"]);
    for (name, bone) in entries(&vrm["humanoid"]["humanBones"]) {
        if let (Some(b), Some(node)) = (HumanBone::from_vrm1(name), node(&bone["node"], map)) {
            model.humanoid.insert(b, node);
        }
    }
    for group in ["preset", "custom"] {
        for (name, face) in entries(&vrm["expressions"][group]) {
            let morphs = list(&face["morphTargetBinds"])
                .filter_map(|b| {
                    let old = index(&b["node"])?;
                    let instance = instances.iter().position(|(n, _)| *n == old)?;
                    bind(model, instance, index(&b["index"])?, num(&b["weight"], 1.0))
                })
                .collect();
            let material = |b: &Value| index(&b["material"]).filter(|m| *m < model.materials.len());
            let colors = list(&face["materialColorBinds"])
                .filter_map(|b| {
                    let material = material(b)?;
                    let slot = match b["type"].as_str()? {
                        "color" => ColorSlot::Base,
                        "emissionColor" => ColorSlot::Emissive,
                        "shadeColor" => ColorSlot::Shade,
                        "matcapColor" => ColorSlot::Matcap,
                        "rimColor" => ColorSlot::Rim,
                        "outlineColor" => ColorSlot::Outline,
                        _ => return None,
                    };
                    let strength = emissive_strength(&json["materials"][material]);
                    let target = vec4(&b["targetValue"], Vec4::ONE);
                    color_bind(model, material, slot, target, strength)
                })
                .collect();
            let uvs = list(&face["textureTransformBinds"])
                .filter_map(|b| {
                    Some(UvBind {
                        material: material(b)?,
                        offset: vec2(&b["offset"], Vec2::ZERO),
                        scale: vec2(&b["scale"], Vec2::ONE),
                    })
                })
                .collect();
            let rule = |name: &str| match face[name].as_str() {
                Some("block") => Override::Block,
                Some("blend") => Override::Blend,
                _ => Override::None,
            };
            let expression = Expression {
                morphs,
                colors,
                uvs,
                is_binary: face["isBinary"].as_bool().unwrap_or(false),
                blink: rule("overrideBlink"),
                look: rule("overrideLookAt"),
                mouth: rule("overrideMouth"),
            };
            model.expressions.insert(name.clone(), expression);
        }
    }
    let look = &vrm["lookAt"];
    if look.is_object() {
        let kind = match look["type"].as_str() {
            Some("expression") => LookKind::Expression,
            _ => LookKind::Bone,
        };
        let range = |name: &str| RangeMap {
            input_max: num(&look[name]["inputMaxValue"], 90.0),
            output: num(&look[name]["outputScale"], usual_output(kind)),
        };
        model.look = Some(LookAt {
            kind,
            offset: vec3(&look["offsetFromHeadBone"], EYES),
            inner: range("rangeMapHorizontalInner"),
            outer: range("rangeMapHorizontalOuter"),
            down: range("rangeMapVerticalDown"),
            up: range("rangeMapVerticalUp"),
        });
    }
    let springs = &json["extensions"]["VRMC_springBone"];
    let colliders: Vec<Option<Collider>> = list(&springs["colliders"])
        .map(|c| {
            let capsule = &c["shape"]["capsule"];
            let shape = if capsule.is_object() {
                capsule
            } else {
                &c["shape"]["sphere"]
            };
            Some(Collider {
                node: node(&c["node"], map)?,
                offset: vec3(&shape["offset"], Vec3::ZERO),
                radius: num(&shape["radius"], 0.0),
                tail: capsule
                    .is_object()
                    .then(|| vec3(&capsule["tail"], Vec3::ZERO)),
            })
        })
        .collect();
    model.collider_groups = list(&springs["colliderGroups"])
        .map(|g| {
            list(&g["colliders"])
                .filter_map(|c| colliders.get(index(c)?).copied().flatten())
                .collect()
        })
        .collect();
    let groups = model.collider_groups.len();
    model.springs = list(&springs["springs"])
        .map(|s| SpringChain {
            name: s["name"].as_str().unwrap_or_default().to_owned(),
            joints: list(&s["joints"])
                .filter_map(|j| {
                    Some(SpringJoint {
                        node: node(&j["node"], map)?,
                        hit_radius: num(&j["hitRadius"], 0.0),
                        stiffness: num(&j["stiffness"], 1.0),
                        gravity_power: num(&j["gravityPower"], 0.0),
                        gravity_dir: vec3(&j["gravityDir"], Vec3::NEG_Y),
                        drag: num(&j["dragForce"], 0.5),
                    })
                })
                .collect(),
            collider_groups: list(&s["colliderGroups"])
                .filter_map(index)
                .filter(|g| *g < groups)
                .collect(),
            open_end: false,
            center: node(&s["center"], map),
        })
        .filter(|s| s.joints.len() > 1)
        .collect();
    for (i, raw) in list(&json["nodes"]).enumerate() {
        for (kind, c) in entries(&raw["extensions"]["VRMC_node_constraint"]["constraint"]) {
            let Some(source) = node(&c["source"], map) else {
                continue;
            };
            let kind = match kind.as_str() {
                "roll" => ConstraintKind::Roll(axis(c["rollAxis"].as_str())),
                "aim" => ConstraintKind::Aim(axis(c["aimAxis"].as_str())),
                _ => ConstraintKind::Rotation,
            };
            model.constraints.push(Constraint {
                node: map[i],
                source,
                weight: num(&c["weight"], 1.0),
                kind,
            });
        }
    }
}

fn read_vrm0(
    json: &Value,
    doc: &gltf::Document,
    map: &[usize],
    instances: &Instances,
    model: &mut Model,
) {
    let vrm = &json["extensions"]["VRM"];
    model.name = name_in(&vrm["meta"]["title"]);
    for bone in list(&vrm["humanoid"]["humanBones"]) {
        let name = bone["bone"].as_str().unwrap_or_default();
        if let (Some(b), Some(node)) = (HumanBone::from_vrm0(name), node(&bone["node"], map)) {
            model.humanoid.insert(b, node);
        }
    }
    // Before the faces, which change them.
    for (i, raw) in list(&vrm["materialProperties"])
        .enumerate()
        .take(doc.materials().count())
    {
        convert_mtoon0(raw, &mut model.materials[i]);
    }
    for face in list(&vrm["blendShapeMaster"]["blendShapeGroups"]) {
        let own = face["name"].as_str().unwrap_or_default();
        let name = match face["presetName"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "joy" => "happy".to_owned(),
            "sorrow" => "sad".to_owned(),
            "fun" => "relaxed".to_owned(),
            "a" => "aa".to_owned(),
            "i" => "ih".to_owned(),
            "u" => "ou".to_owned(),
            "e" => "ee".to_owned(),
            "o" => "oh".to_owned(),
            "blink_l" => "blinkLeft".to_owned(),
            "blink_r" => "blinkRight".to_owned(),
            "lookup" => "lookUp".to_owned(),
            "lookdown" => "lookDown".to_owned(),
            "lookleft" => "lookLeft".to_owned(),
            "lookright" => "lookRight".to_owned(),
            "" | "unknown" if own.eq_ignore_ascii_case("surprised") => "surprised".to_owned(),
            "" | "unknown" => own.to_owned(),
            other => other.to_owned(),
        };
        let mut binds = Vec::new();
        for b in list(&face["binds"]) {
            let (Some(mesh), Some(morph)) = (index(&b["mesh"]), index(&b["index"])) else {
                continue;
            };
            for (i, _) in instances
                .iter()
                .enumerate()
                .filter(|(_, (_, m))| *m == mesh)
            {
                binds.extend(bind(model, i, morph, num(&b["weight"], 100.0) / 100.0));
            }
        }
        let (colors, uvs) = material_values(&face["materialValues"], json, model);
        let expression = Expression {
            morphs: binds,
            colors,
            uvs,
            is_binary: face["isBinary"].as_bool().unwrap_or(false),
            ..Expression::default()
        };
        model.expressions.insert(name, expression);
    }
    let first = &vrm["firstPerson"];
    if first.is_object() {
        let kind = match first["lookAtTypeName"].as_str() {
            Some("BlendShape") => LookKind::Expression,
            _ => LookKind::Bone,
        };
        let range = |name: &str| RangeMap {
            input_max: num(&first[name]["xRange"], 90.0),
            output: num(&first[name]["yRange"], usual_output(kind)),
        };
        model.look = Some(LookAt {
            kind,
            // Unity's left-handed z.
            offset: xyz(&first["firstPersonBoneOffset"], EYES) * Vec3::new(1.0, 1.0, -1.0),
            inner: range("lookAtHorizontalInner"),
            outer: range("lookAtHorizontalOuter"),
            down: range("lookAtVerticalDown"),
            up: range("lookAtVerticalUp"),
        });
    }
    let second = &vrm["secondaryAnimation"];
    model.collider_groups = list(&second["colliderGroups"])
        .map(|g| {
            let Some(node) = node(&g["node"], map) else {
                return Vec::new();
            };
            list(&g["colliders"])
                .map(|c| Collider {
                    node,
                    // Unity's left-handed z.
                    offset: xyz(&c["offset"], Vec3::ZERO) * Vec3::new(1.0, 1.0, -1.0),
                    radius: num(&c["radius"], 0.0),
                    tail: None,
                })
                .collect()
        })
        .collect();
    let groups = model.collider_groups.len();
    let children = children(model);
    for group in list(&second["boneGroups"]) {
        let sample = SpringJoint {
            node: 0,
            hit_radius: num(&group["hitRadius"], 0.02),
            // The name is misspelled in the format.
            stiffness: num(&group["stiffiness"], 1.0),
            gravity_power: num(&group["gravityPower"], 0.0),
            gravity_dir: xyz(&group["gravityDir"], Vec3::NEG_Y) * Vec3::new(-1.0, 1.0, -1.0),
            drag: num(&group["dragForce"], 0.4),
        };
        let chain = SpringChain {
            name: group["comment"].as_str().unwrap_or_default().to_owned(),
            collider_groups: list(&group["colliderGroups"])
                .filter_map(index)
                .filter(|g| *g < groups)
                .collect(),
            open_end: true,
            center: node(&group["center"], map),
            joints: Vec::new(),
        };
        for root in list(&group["bones"]).filter_map(|b| node(b, map)) {
            hang(root, &chain, &|_| sample, &children, &mut model.springs);
        }
    }
}

/// The chain from `root` to the tip; side branches become chains of their own.
fn hang(
    root: usize,
    chain: &SpringChain,
    joint: &dyn Fn(usize) -> SpringJoint,
    children: &[Vec<usize>],
    out: &mut Vec<SpringChain>,
) {
    let mut roots = vec![root];
    while let Some(root) = roots.pop() {
        let mut joints = Vec::new();
        let mut at = Some(root);
        let mut branches = Vec::new();
        while let Some(node) = at {
            joints.push(SpringJoint {
                node,
                ..joint(node)
            });
            at = children[node].first().copied();
            branches.extend(children[node].iter().skip(1).copied());
        }
        out.push(SpringChain {
            joints,
            ..chain.clone()
        });
        roots.extend(branches.into_iter().rev());
    }
}

fn children(model: &Model) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); model.nodes.len()];
    for (i, n) in model.nodes.iter().enumerate() {
        if let Some(p) = n.parent {
            out[p].push(i);
        }
    }
    out
}

/// The point between the eyes if the file does not say it, seen from the head bone.
const EYES: Vec3 = Vec3::new(0.0, 0.06, 0.0);

fn usual_output(kind: LookKind) -> f32 {
    match kind {
        LookKind::Bone => 10.0,
        LookKind::Expression => 1.0,
    }
}

/// `materialValues` of VRM 0.x, which name the property of Unity.
fn material_values(values: &Value, json: &Value, model: &Model) -> (Vec<ColorBind>, Vec<UvBind>) {
    let (mut colors, mut uvs) = (Vec::new(), Vec::new());
    for value in list(values) {
        let (Some(name), Some(property)) = (
            value["materialName"].as_str(),
            value["propertyName"].as_str(),
        ) else {
            continue;
        };
        // Colors are sRGB, as in the materials of these files.
        let to = vec4(&value["targetValue"], Vec4::ONE);
        let color = Vec4::new(linear(to.x), linear(to.y), linear(to.z), to.w);
        let slot = match property {
            "_Color" => Some(ColorSlot::Base),
            "_EmissionColor" => Some(ColorSlot::Emissive),
            "_ShadeColor" => Some(ColorSlot::Shade),
            "_RimColor" => Some(ColorSlot::Rim),
            "_OutlineColor" => Some(ColorSlot::Outline),
            _ => None,
        };
        for (material, m) in model.materials.iter().enumerate() {
            if m.name != name || !json["materials"][material].is_object() {
                continue;
            }
            colors.extend(slot.and_then(|slot| color_bind(model, material, slot, color, 1.0)));
            // Scale first, unlike `_MainTex` of the materials.
            let whole = from_below(Vec2::new(to.x, to.y), Vec2::new(to.z, to.w));
            let rest = m.uv[Map::Base as usize];
            let mix = |x: UvTransform, y: UvTransform| UvBind {
                material,
                offset: Vec2::new(x.offset.x, y.offset.y),
                scale: Vec2::new(x.scale.x, y.scale.y),
            };
            match property {
                "_MainTex_ST" => uvs.push(mix(whole, whole)),
                "_MainTex_ST_S" => uvs.push(mix(whole, rest)),
                "_MainTex_ST_T" => uvs.push(mix(rest, whole)),
                _ => {}
            }
        }
    }
    (colors, uvs)
}

/// `None` if the material does not have this color.
fn color_bind(
    model: &Model,
    material: usize,
    slot: ColorSlot,
    target: Vec4,
    emissive_strength: f32,
) -> Option<ColorBind> {
    let m = model.materials.get(material)?;
    let target = match slot {
        ColorSlot::Base => target,
        ColorSlot::Emissive => (target.truncate() * emissive_strength).extend(1.0),
        ColorSlot::Matcap => {
            // Without a picture there is nothing to color.
            m.toon.as_ref()?.matcap_texture?;
            target
        }
        ColorSlot::Shade | ColorSlot::Rim | ColorSlot::Outline => {
            m.toon.as_ref()?;
            target
        }
    };
    Some(ColorBind {
        material,
        slot,
        target,
    })
}

/// `MToon` of VRM 0.x in the terms of 1.0, as the VRM consortium's migration does it.
fn convert_mtoon0(raw: &Value, out: &mut Material) {
    let shader = raw["shader"].as_str().unwrap_or_default();
    let place = &raw["vectorProperties"]["_MainTex"];
    if shader.starts_with("VRM/") && place.is_array() {
        let place = vec4(place, Vec4::new(0.0, 0.0, 1.0, 1.0));
        // One place for all pictures.
        out.uv = [from_below(Vec2::new(place.z, place.w), Vec2::new(place.x, place.y)); Map::COUNT];
    }
    if shader.starts_with("VRM/Unlit") {
        out.unlit = true;
        return;
    }
    if shader != "VRM/MToon" {
        return;
    }
    let f = |name: &str, or: f32| num(&raw["floatProperties"][name], or);
    let v = |name: &str, or: Vec4| {
        let c = &raw["vectorProperties"][name];
        c.as_array().map_or(or, |_| {
            Vec4::new(
                num(&c[0], or.x),
                num(&c[1], or.y),
                num(&c[2], or.z),
                num(&c[3], or.w),
            )
        })
    };
    let color = |name: &str, or: Vec4| {
        let c = v(name, or);
        Vec3::new(linear(c.x), linear(c.y), linear(c.z)).extend(c.w)
    };
    let t = |name: &str| index(&raw["textureProperties"][name]);
    out.uv_animation = moving(UvAnimation {
        // V counts from below, and the rotation is in turns per second.
        scroll: Vec2::new(f("_UvAnimScrollX", 0.0), -f("_UvAnimScrollY", 0.0)),
        rotation: f("_UvAnimRotation", 0.0) * std::f32::consts::TAU,
        mask: t("_UvAnimMaskTexture"),
        mask_in_red: true,
    });
    let shift = f("_ShadeShift", 0.0);
    let toony = f("_ShadeToony", 0.9);
    let toony = toony + (1.0 - toony) * (0.5 + 0.5 * shift);
    #[allow(clippy::cast_possible_truncation)]
    let mode = f("_BlendMode", 0.0) as i32;
    out.unlit = false;
    out.alpha = [Alpha::Opaque, Alpha::Mask, Alpha::Blend, Alpha::Blend]
        [mode.clamp(0, 3).unsigned_abs() as usize];
    out.depth_write = mode != 2;
    out.alpha_cutoff = f("_Cutoff", 0.5);
    out.double_sided = f("_CullMode", 2.0) == 0.0;
    #[allow(clippy::cast_possible_truncation)]
    {
        let queue = raw["renderQueue"].as_i64().unwrap_or(-1) as i32;
        let usual = [2000, 2450, 3000, 2501][mode.clamp(0, 3).unsigned_abs() as usize];
        out.queue_offset = if queue > 0 && mode >= 2 {
            queue - usual
        } else {
            0
        };
    }
    out.base_color = color("_Color", Vec4::ONE);
    out.base_texture = t("_MainTex").or(out.base_texture);
    out.emissive = color("_EmissionColor", Vec4::ZERO).truncate();
    out.emissive_texture = t("_EmissionMap");
    out.normal_texture = t("_BumpMap");
    out.normal_scale = f("_BumpScale", 1.0);
    out.toon = Some(Toon {
        shade_color: color("_ShadeColor", Vec4::new(0.97, 0.81, 0.86, 1.0)).truncate(),
        shade_texture: t("_ShadeTexture"),
        shading_shift: -shift - (1.0 - toony),
        shading_toony: toony,
        gi_equalization: 1.0 - f("_IndirectLightIntensity", 0.1),
        matcap: if t("_SphereAdd").is_some() {
            Vec3::ONE
        } else {
            Vec3::ZERO
        },
        matcap_texture: t("_SphereAdd"),
        rim_color: color("_RimColor", Vec4::ZERO).truncate(),
        rim_texture: t("_RimTexture"),
        rim_power: f("_RimFresnelPower", 1.0),
        rim_lift: f("_RimLift", 0.0),
        rim_lighting_mix: f("_RimLightingMix", 0.0),
        #[allow(clippy::cast_possible_truncation)]
        outline: match f("_OutlineWidthMode", 0.0) as i32 {
            1 => OutlineMode::World,
            2 => OutlineMode::Screen,
            _ => OutlineMode::None,
        },
        outline_width: f("_OutlineWidth", 0.0)
            * if f("_OutlineWidthMode", 0.0) > 1.5 {
                0.005
            } else {
                0.01
            },
        outline_texture: t("_OutlineWidthTexture"),
        outline_color: color("_OutlineColor", Vec4::W).truncate(),
        outline_lighting_mix: if f("_OutlineColorMode", 0.0) > 0.5 {
            f("_OutlineLightingMix", 1.0)
        } else {
            0.0
        },
    });
}

/// A GLB from Blender: bones by their names, springs by custom properties.
fn read_plain(json: &Value, map: &[usize], model: &mut Model) {
    let joints: std::collections::BTreeSet<usize> = model
        .skins
        .iter()
        .flat_map(|s| s.joints.iter().copied())
        .collect();
    // The deform bone wins over a control bone of the same name.
    for pass in [true, false] {
        for (id, node) in model.nodes.iter().enumerate() {
            if joints.contains(&id) == pass
                && let Some(bone) = HumanBone::from_node_name(&node.name)
            {
                model.humanoid.entry(bone).or_insert(id);
            }
        }
    }
    let extras: BTreeMap<usize, &Value> = list(&json["nodes"])
        .enumerate()
        .filter(|(_, n)| n["extras"].is_object())
        .map(|(i, n)| (map[i], &n["extras"]))
        .collect();
    let colliders: Vec<Collider> = extras
        .iter()
        .filter(|(_, e)| num(&e["collider_radius"], 0.0) > 0.0)
        .map(|(node, e)| Collider {
            node: *node,
            offset: vec3(&e["collider_offset"], Vec3::ZERO),
            radius: num(&e["collider_radius"], 0.0),
            tail: e["collider_tail"]
                .is_array()
                .then(|| vec3(&e["collider_tail"], Vec3::ZERO)),
        })
        .collect();
    let chain = SpringChain {
        collider_groups: if colliders.is_empty() {
            Vec::new()
        } else {
            vec![0]
        },
        open_end: true,
        ..SpringChain::default()
    };
    if !colliders.is_empty() {
        model.collider_groups.push(colliders);
    }
    let children = children(model);
    for (root, e) in extras
        .iter()
        .filter(|(_, e)| e["spring_stiffness"].is_number())
    {
        let parent_swings =
            std::iter::successors(model.nodes[*root].parent, |p| model.nodes[*p].parent).any(|p| {
                extras
                    .get(&p)
                    .is_some_and(|e| e["spring_stiffness"].is_number())
            });
        if parent_swings {
            continue;
        }
        let of = |node: usize| {
            let own = extras.get(&node).copied().unwrap_or(&Value::Null);
            let get = |name: &str, or: f32| num(&own[name], num(&e[name], or));
            SpringJoint {
                node,
                hit_radius: get("spring_radius", 0.02),
                stiffness: get("spring_stiffness", 1.0),
                gravity_power: get("spring_gravity", 0.0),
                gravity_dir: Vec3::NEG_Y,
                drag: get("spring_drag", 0.4),
            }
        };
        let named = SpringChain {
            name: model.nodes[*root].name.clone(),
            ..chain.clone()
        };
        hang(*root, &named, &of, &children, &mut model.springs);
    }
    name_faces(model);
    for (node, e) in &extras {
        let Some(source) = e["follow_bone"]
            .as_str()
            .and_then(|n| model.nodes.iter().position(|o| o.name == n))
        else {
            continue;
        };
        let on = Some(e["follow_axis"].as_str().unwrap_or("Y"));
        let kind = match e["follow_kind"].as_str() {
            Some("roll") => ConstraintKind::Roll(axis(on)),
            Some("aim") => ConstraintKind::Aim(axis(on)),
            _ => ConstraintKind::Rotation,
        };
        model.constraints.push(Constraint {
            node: *node,
            source,
            weight: num(&e["follow_weight"], 1.0),
            kind,
        });
    }
}

/// Shape keys called like the faces of VRM are those faces.
fn name_faces(model: &mut Model) {
    const FACES: [&str; 14] = [
        "happy",
        "angry",
        "sad",
        "relaxed",
        "surprised",
        "blink",
        "blinkLeft",
        "blinkRight",
        "aa",
        "ih",
        "ou",
        "ee",
        "oh",
        "neutral",
    ];
    for (instance, mesh) in model.instances.iter().enumerate() {
        for (morph, name) in mesh.morph_names.iter().enumerate() {
            if let Some(face) = FACES.iter().find(|f| f.eq_ignore_ascii_case(name)) {
                let bind = MorphBind {
                    instance,
                    morph,
                    weight: 1.0,
                };
                model
                    .expressions
                    .entry((*face).to_owned())
                    .or_default()
                    .morphs
                    .push(bind);
            }
        }
    }
    if !model.expressions.contains_key("blink") {
        let both: Vec<MorphBind> = ["blinkLeft", "blinkRight"]
            .iter()
            .filter_map(|f| model.expressions.get(*f))
            .flat_map(|e| &e.morphs)
            .copied()
            .collect();
        if !both.is_empty() {
            model.expressions.insert("blink".to_owned(), both.into());
        }
    }
}

fn bind(model: &Model, instance: usize, morph: usize, weight: f32) -> Option<MorphBind> {
    (morph < model.instances.get(instance)?.morph_weights.len()).then_some(MorphBind {
        instance,
        morph,
        weight,
    })
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn entries(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flatten()
}

fn index(v: &Value) -> Option<usize> {
    usize::try_from(v.as_i64()?).ok()
}

fn node(v: &Value, map: &[usize]) -> Option<usize> {
    map.get(index(v)?).copied()
}

fn texture(v: &Value) -> Option<usize> {
    index(&v["index"])
}

#[allow(clippy::cast_possible_truncation)]
fn num(v: &Value, or: f32) -> f32 {
    v.as_f64().map_or(or, |n| n as f32)
}

fn vec2(v: &Value, or: Vec2) -> Vec2 {
    Vec2::new(num(&v[0], or.x), num(&v[1], or.y))
}

fn vec4(v: &Value, or: Vec4) -> Vec4 {
    vec3(v, or.truncate()).extend(num(&v[3], or.w))
}

fn vec3(v: &Value, or: Vec3) -> Vec3 {
    Vec3::new(num(&v[0], or.x), num(&v[1], or.y), num(&v[2], or.z))
}

fn xyz(v: &Value, or: Vec3) -> Vec3 {
    Vec3::new(num(&v["x"], or.x), num(&v["y"], or.y), num(&v["z"], or.z))
}

fn axis(name: Option<&str>) -> Vec3 {
    match name.unwrap_or_default() {
        "Y" | "PositiveY" => Vec3::Y,
        "Z" | "PositiveZ" => Vec3::Z,
        "NegativeX" => Vec3::NEG_X,
        "NegativeY" => Vec3::NEG_Y,
        "NegativeZ" => Vec3::NEG_Z,
        _ => Vec3::X,
    }
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_points_go_and_the_picture_stays() {
        let mut p = Primitive {
            positions: (0..6)
                .map(|i| Vec3::X * [0.0, 1.0, 2.0, 3.0, 4.0, 5.0][i])
                .collect(),
            indices: vec![5, 1, 3],
            morphs: vec![Morph {
                vertices: vec![0, 3],
                positions: vec![Vec3::X, Vec3::Y],
                normals: vec![Vec3::ZERO; 2],
            }],
            ..Primitive::default()
        };
        compact(&mut p);
        let corners: Vec<f32> = p
            .indices
            .iter()
            .map(|i| p.positions[*i as usize].x)
            .collect();
        assert_eq!(corners, [5.0, 1.0, 3.0]);
        assert_eq!(
            (p.positions.len(), &p.morphs[0].vertices[..]),
            (3, &[2][..])
        );
        assert_eq!(p.morphs[0].positions, [Vec3::Y]);
    }

    #[test]
    fn a_smaller_texture_does_not_take_over_invisible_colors() {
        let small = halved(&Texture {
            width: 2,
            height: 2,
            rgba: [
                [255, 0, 0, 255],
                [0, 255, 0, 0],
                [0, 255, 0, 0],
                [0, 255, 0, 0],
            ]
            .concat(),
            repeat: true,
        });
        assert_eq!((small.width, small.height), (1, 1));
        assert!(small.rgba[0] > 250 && small.rgba[1] < 5);
        assert_eq!(small.rgba[3], 64);
    }

    #[test]
    fn an_odd_size_loses_its_last_row_and_column() {
        let mut texture = Texture {
            width: 3,
            height: 3,
            rgba: (0..9).flat_map(|i| [i; 4]).collect(),
            repeat: false,
        };
        make_even(&mut texture);
        assert_eq!((texture.width, texture.height), (2, 2));
        let left: Vec<u8> = texture.rgba.iter().step_by(4).copied().collect();
        assert_eq!(left, [0, 1, 3, 4]);
    }
}
