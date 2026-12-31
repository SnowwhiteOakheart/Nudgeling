//! Things to wear from files that anybody can make, for example in Blender.
//! Drawn like the built-in ones: every material in one color, a texture counts
//! with its average.

use std::path::Path;
use std::sync::Arc;

use glam::{Affine3A, Vec3};

use crate::load::{LoadError, load_bytes};
use crate::model::{Model, Primitive};
use crate::rig::PropMesh;

const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// It is handed to the card again in every frame.
const MAX_TRIANGLES: usize = 20_000;

/// Where its origin sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// On top of the head.
    Head,
    /// Between the eyes, just in front of the face.
    Eyes,
}

/// Something to wear. In the file one unit is one meter for a figure of 1.6 m;
/// up is up and the front is the front (+Z, in Blender -Y).
#[derive(Debug, Clone)]
pub struct Thing {
    pub(crate) place: Place,
    /// With their sRGB colors.
    pub(crate) parts: Vec<(Arc<PropMesh>, [f32; 4])>,
}

impl Thing {
    /// Reads a GLB file.
    ///
    /// # Errors
    /// [`LoadError`], also for files that are too large to wear.
    pub fn load(path: &Path, place: Place) -> Result<Self, LoadError> {
        if std::fs::metadata(path)?.len() > MAX_BYTES {
            return Err(LoadError::Content("larger than 16 MB"));
        }
        Self::from_model(&load_bytes(&std::fs::read(path)?)?, place)
    }

    fn from_model(model: &Model, place: Place) -> Result<Self, LoadError> {
        let triangles: usize = model.primitives.iter().map(|p| p.indices.len() / 3).sum();
        if triangles > MAX_TRIANGLES {
            return Err(LoadError::Content("more than 20,000 triangles"));
        }
        let mut globals: Vec<Affine3A> = Vec::with_capacity(model.nodes.len());
        for node in &model.nodes {
            let rest = Affine3A::from_scale_rotation_translation(
                node.rest.scale,
                node.rest.rotation,
                node.rest.translation,
            );
            // Parents come first.
            let parent = node.parent.and_then(|p| globals.get(p)).copied();
            globals.push(parent.unwrap_or(Affine3A::IDENTITY) * rest);
        }
        let parts = model
            .primitives
            .iter()
            .map(|p| {
                let node = model.instances.get(p.instance).map_or(0, |i| i.node);
                let global = globals.get(node).copied().unwrap_or_default();
                (Arc::new(mesh(p, &global)), color(model, p))
            })
            .collect();
        Ok(Self { place, parts })
    }
}

fn mesh(p: &Primitive, global: &Affine3A) -> PropMesh {
    let turn = global.matrix3.inverse().transpose();
    let positions: Vec<Vec3> = p
        .positions
        .iter()
        .map(|v| global.transform_point3(*v))
        .collect();
    let normals = (0..positions.len())
        .map(|i| {
            let normal = p.normals.get(i).copied().unwrap_or(Vec3::Y);
            (turn * normal).normalize_or(Vec3::Y)
        })
        .collect();
    let mut indices = p.indices.clone();
    if global.matrix3.determinant() < 0.0 {
        // Mirrored: the other side is outside now.
        for t in indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }
    PropMesh {
        positions,
        normals,
        colors: Vec::new(),
        alphas: Vec::new(),
        indices,
    }
}

fn color(model: &Model, p: &Primitive) -> [f32; 4] {
    let Some(material) = model.materials.get(p.material) else {
        return [1.0; 4];
    };
    let texture = material.base_texture.and_then(|t| model.textures.get(t));
    let average = texture.map_or([1.0; 3], |t| {
        let mut sum = [0.0_f64; 3];
        let mut count = 0.0_f64;
        for pixel in t.rgba.as_chunks::<4>().0 {
            for (sum, c) in sum.iter_mut().zip(pixel) {
                *sum += f64::from(*c) / 255.0;
            }
            count += 1.0;
        }
        #[allow(clippy::cast_possible_truncation)]
        sum.map(|c| (c / count.max(1.0)) as f32)
    });
    let base = material.base_color;
    [
        srgb(base.x) * average[0],
        srgb(base.y) * average[1],
        srgb(base.z) * average[2],
        base.w,
    ]
}

fn srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c.max(0.0) * 12.92
    } else {
        1.055 * c.min(1.0).powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Material, MeshInstance, Node, Trs};
    use glam::{Vec4, vec3};

    fn model(scale: Vec3) -> Model {
        let node = |parent, rest| Node {
            name: String::new(),
            parent,
            rest,
        };
        let up = Trs {
            translation: Vec3::Y,
            ..Trs::default()
        };
        let scaled = Trs {
            scale,
            ..Trs::default()
        };
        Model {
            nodes: vec![node(None, up), node(Some(0), scaled)],
            instances: vec![MeshInstance {
                node: 1,
                ..MeshInstance::default()
            }],
            primitives: vec![Primitive {
                positions: vec![Vec3::ZERO, Vec3::X, Vec3::Z],
                normals: vec![Vec3::NEG_Y; 3],
                indices: vec![0, 1, 2],
                ..Primitive::default()
            }],
            materials: vec![Material {
                base_color: Vec4::new(1.0, 0.0, 0.214, 0.5),
                ..Material::default()
            }],
            ..Model::default()
        }
    }

    #[test]
    fn stands_where_its_nodes_put_it() {
        let thing = Thing::from_model(&model(Vec3::splat(2.0)), Place::Head).expect("thing");
        let (mesh, color) = &thing.parts[0];
        assert_eq!(mesh.positions[1], vec3(2.0, 1.0, 0.0));
        assert!((color[2] - 0.5).abs() < 0.01 && color[3] < 0.6, "{color:?}");
        let mirrored = Thing::from_model(&model(vec3(-1.0, 1.0, 1.0)), Place::Eyes).expect("thing");
        assert_eq!(mirrored.parts[0].0.indices, [0, 2, 1]);
    }

    #[test]
    fn has_to_be_light() {
        let mut heavy = model(Vec3::ONE);
        heavy.primitives[0].indices = vec![0; (MAX_TRIANGLES + 1) * 3];
        assert!(Thing::from_model(&heavy, Place::Head).is_err());
        assert!(Thing::load(Path::new("no-such.glb"), Place::Head).is_err());
    }
}
