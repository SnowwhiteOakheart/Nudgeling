//! What a figure can take off, put on or change by itself: meshes, shapes and
//! variants of its materials (`KHR_materials_variants`) that its file brings.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;

use crate::blossom::rest_corners;
use crate::bones::HumanBone as B;
use crate::faces::Faces;
use crate::model::{Model, NodeId, Primitive};
use crate::skeleton::Skeleton;

/// More would be no wardrobe any more but a file with many small meshes.
const MOST: usize = 40;
/// Half the height of the ring around chest and hips that clothes have to
/// close, and how far from the middle they may be (shares of the height).
const RING: f32 = 0.025;
const RING_RADIUS: f32 = 0.25;
/// The ring in parts, and how many of them make it closed.
const SECTORS: usize = 8;
const CLOSED: u32 = 7;

/// Parts of the body, not something to wear.
const BODY: [&str; 31] = [
    "arms",
    "bangs",
    "body",
    "brow",
    "brows",
    "curl",
    "curls",
    "ears",
    "eye",
    "eyebrow",
    "eyebrows",
    "eyelash",
    "eyelashes",
    "eyes",
    "face",
    "feet",
    "fingers",
    "hair",
    "hairs",
    "hands",
    "lash",
    "lashes",
    "legs",
    "mouth",
    "nail",
    "skin",
    "teeth",
    "toes",
    "tongue",
    "tooth",
    "torso",
];
/// Whatever these are about, it is not offered, and it does not count as clothes.
const PRIVATE: [&str; 27] = [
    "boob",
    "boobs",
    "bottomless",
    "bra",
    "breast",
    "breasts",
    "bust",
    "genital",
    "genitals",
    "lingerie",
    "naked",
    "nipple",
    "nipples",
    "nsfw",
    "nude",
    "off",
    "panties",
    "pantsu",
    "panty",
    "penis",
    "remove",
    "strip",
    "thong",
    "topless",
    "underwear",
    "undress",
    "vagina",
];
/// A mesh as high as this (share of the height) is the body.
const WHOLE: f32 = 0.85;
/// Materials of what is worn on the feet, and the one garment they are.
pub(crate) const FOOTWEAR: [&str; 7] = [
    "boot", "boots", "sandals", "shoe", "shoes", "slippers", "sneakers",
];
pub const SHOES: &str = "shoes";
/// Feet are there if the skin goes this far down, and is so long there (shares
/// of the height).
const SOLE: f32 = 0.02;
const FOOT_LENGTH: f32 = 0.09;
const SIDES: [&str; 4] = ["l", "left", "r", "right"];

/// Something in the wardrobe of a figure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Garment {
    /// Stays the same as long as the file does.
    pub id: String,
    /// From the names in the file. Empty for the look the file starts with.
    pub title: String,
    pub is_on: bool,
    /// It cannot be taken off now: there is nothing else over chest or hips.
    pub is_needed: bool,
    /// One of several looks, of which one is on.
    pub is_look: bool,
}

#[derive(Debug, Clone)]
enum What {
    /// Mesh instances.
    Parts(Vec<usize>),
    /// Primitives: shoes that are one mesh with the body.
    Surfaces(Vec<usize>),
    /// Shapes: mesh instance and index.
    Shapes(Vec<(usize, usize)>),
    /// An expression of the file that is none of the face.
    Expression(String),
    /// See [`crate::model::Primitive::looks`].
    Look(usize),
}

#[derive(Debug, Clone)]
struct Item {
    id: String,
    title: String,
    what: What,
    is_on: bool,
    /// Without any wish of the user.
    starts_on: bool,
    covers: Covers,
    /// In which looks it is there, empty: in all. See [`Primitive::looks`].
    looks: BTreeSet<usize>,
}

impl Item {
    fn is_in(&self, look: usize) -> bool {
        self.looks.is_empty() || self.looks.contains(&look)
    }
}

/// Which of the places nobody should see bare it goes around.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Covers {
    chest: bool,
    hips: bool,
}

impl Covers {
    const fn and(self, other: Self) -> Self {
        Self {
            chest: self.chest || other.chest,
            hips: self.hips || other.hips,
        }
    }

    const fn is_enough_for(self, needed: Self) -> bool {
        (self.chest || !needed.chest) && (self.hips || !needed.hips)
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Wardrobe {
    items: Vec<Item>,
    /// What clothes cover that are part of the body's mesh.
    always: Covers,
    /// Lowest point of the bare feet (m).
    sole: f32,
}

/// What changes at the figure.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// Per primitive: not to be seen.
    pub hidden: Vec<bool>,
    /// Shapes and their weights.
    pub shapes: Vec<(usize, usize, f32)>,
    pub expressions: Vec<(String, f32)>,
}

impl Wardrobe {
    pub(crate) fn new(model: &Model, skeleton: &Skeleton, height: f32, faces: &Faces) -> Self {
        let rings = Rings::new(skeleton, height);
        let mut out = Self::default();
        out.find_parts(model, skeleton, &rings, faces);
        out.find_shapes(model, faces);
        shorten_titles(&mut out.items);
        out.find_looks(model);
        out.items.truncate(MOST);
        for item in &mut out.items {
            let is_part = |(place, p): (usize, &Primitive)| match &item.what {
                What::Parts(parts) => parts.contains(&p.instance),
                What::Surfaces(all) => all.contains(&place),
                _ => false,
            };
            let own = || {
                let all = model.primitives.iter().enumerate();
                all.filter(|part| is_part(*part)).map(|(_, p)| p)
            };
            if own().all(|p| !p.looks.is_empty()) {
                item.looks = own().flat_map(|p| p.looks.iter().copied()).collect();
            }
        }
        out
    }

    fn find_parts(&mut self, model: &Model, skeleton: &Skeleton, rings: &Rings, faces: &Faces) {
        for (instance, mesh) in model.instances.iter().enumerate() {
            let own = || model.primitives.iter().filter(|p| p.instance == instance);
            let words = words(&model.nodes[mesh.node].name);
            let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
            let is_skin = |material: usize| {
                let words = self::words(&model.materials[material].name);
                words.iter().any(|w| w == "skin")
            };
            let is_cloth = |material: usize| {
                let words = self::words(&model.materials[material].name);
                words.iter().any(|w| w == "cloth" || w == "clothes")
            };
            if own().next().is_none() || has(&PRIVATE) {
                continue;
            }
            let covers = |only_cloth: bool| {
                let mut seen = [0_u32; 2];
                for primitive in own().filter(|p| !only_cloth || is_cloth(p.material)) {
                    let corners = rest_corners(model, skeleton, primitive, rings.top);
                    rings.go_around(&corners.unwrap_or_default(), &mut seen);
                }
                Covers {
                    chest: seen[0].count_ones() >= CLOSED,
                    hips: seen[1].count_ones() >= CLOSED,
                }
            };
            // "Ear" at the end is one, "ear pencil" is not.
            let last = without_sides(&words).filter(|w| !w.starts_with(|c: char| c.is_numeric()));
            let is_body = has(&BODY)
                || last.last().is_none_or(|w| ["ear", "head"].contains(&w))
                || faces.moves(instance)
                || own().any(|p| is_skin(p.material))
                || rings.is_all_of_it(
                    own().filter_map(|p| rest_corners(model, skeleton, p, rings.top)),
                );
            if is_body {
                self.always = self.always.and(covers(true));
                self.find_shoes(model, skeleton, rings, instance);
                continue;
            }
            let covers = covers(false);
            let id = format!("part:{}", key(&words));
            if let Some(same) = self.items.iter_mut().find(|i| i.id == id) {
                if let What::Parts(parts) = &mut same.what {
                    parts.push(instance);
                }
                same.covers = same.covers.and(covers);
                continue;
            }
            self.items.push(Item {
                id,
                title: title(&words),
                what: What::Parts(vec![instance]),
                is_on: true,
                starts_on: true,
                covers,
                looks: BTreeSet::new(),
            });
        }
    }

    /// Many figures have their shoes in the mesh of the body, as a material of
    /// their own. They come off if there is a foot in each of them.
    fn find_shoes(&mut self, model: &Model, skeleton: &Skeleton, rings: &Rings, body: usize) {
        let named = |primitive: &Primitive, list: &[&str]| {
            let words = words(&model.materials[primitive.material].name);
            words.iter().any(|w| list.contains(&w.as_str()))
        };
        let own = || {
            let all = model.primitives.iter().enumerate();
            all.filter(|(_, p)| p.instance == body)
        };
        let shoes: Vec<usize> = own()
            .filter(|(_, p)| named(p, &FOOTWEAR))
            .map(|(place, _)| place)
            .collect();
        if shoes.is_empty() {
            return;
        }
        let mut soles = [Sole::default(); 2];
        for (_, primitive) in own().filter(|(_, p)| named(p, &["skin"])) {
            let corners = rest_corners(model, skeleton, primitive, rings.top).unwrap_or_default();
            // Files keep corners that no triangle uses any more.
            for at in primitive
                .indices
                .iter()
                .filter_map(|i| corners.get(*i as usize))
            {
                soles[usize::from(at.x > 0.0)].add(*at, rings.height);
            }
        }
        if !soles.iter().all(|sole| sole.is_foot(rings.height)) {
            return;
        }
        let sole = soles[0].lowest.min(soles[1].lowest);
        // Another look may bring a body and shoes of its own.
        if let Some(item) = self.items.iter_mut().find(|item| item.id == SHOES) {
            if let What::Surfaces(all) = &mut item.what {
                all.extend(shoes);
            }
            self.sole = self.sole.min(sole);
            return;
        }
        self.sole = sole;
        self.items.push(Item {
            id: SHOES.into(),
            title: "Shoes".into(),
            what: What::Surfaces(shoes),
            is_on: true,
            starts_on: true,
            covers: Covers::default(),
            looks: BTreeSet::new(),
        });
    }

    /// Mesh instances that are something to wear and no part of the body.
    pub(crate) fn pieces(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for item in &self.items {
            if let What::Parts(parts) = &item.what {
                out.extend(parts);
            }
        }
        out
    }

    /// The look it has on, see [`Primitive::looks`].
    fn look(&self) -> usize {
        let on = self.items.iter().find_map(|item| match item.what {
            What::Look(look) if item.is_on => Some(look),
            _ => None,
        });
        on.unwrap_or(0)
    }

    /// The surfaces of its shoes, if they are off.
    pub(crate) fn shoes_off(&self, model: &Model) -> Vec<usize> {
        let look = self.look();
        let shoes = self.items.iter().find(|i| i.id == SHOES && !i.is_on);
        let Some(What::Surfaces(all)) = shoes.map(|item| &item.what) else {
            return Vec::new();
        };
        let is_in_look = |i: &&usize| model.primitives[**i].is_in(look);
        all.iter().filter(is_in_look).copied().collect()
    }

    /// How far the bare feet are above the floor while the shoes are off, or
    /// in a look without any.
    pub(crate) fn lifts_off(&self) -> f32 {
        let look = self.look();
        let is_off = |i: &Item| i.id == SHOES && !(i.is_on && i.is_in(look));
        let is_barefoot = self.items.iter().any(is_off);
        if is_barefoot { self.sole } else { 0.0 }
    }

    fn find_shapes(&mut self, model: &Model, faces: &Faces) {
        let is_wearable = |words: &[String]| {
            let is = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
            !words.is_empty() && !is(&PRIVATE) && !is(&BODY)
        };
        let mut found: Vec<(Vec<String>, What, bool)> = Vec::new();
        for (name, expression) in &model.expressions {
            let words = words(name);
            let is_face =
                Faces::is_known(name) || expression.morphs.iter().any(|b| faces.moves(b.instance));
            if !is_face && !expression.is_empty() && is_wearable(&words) {
                found.push((words, What::Expression(name.clone()), false));
            }
        }
        for (instance, mesh) in model.instances.iter().enumerate() {
            if faces.moves(instance) {
                continue;
            }
            for (shape, name) in mesh.morph_names.iter().enumerate() {
                let is_bound = model.expressions.values().any(|e| {
                    let mut binds = e.morphs.iter();
                    binds.any(|b| (b.instance, b.morph) == (instance, shape))
                });
                let words = words(name);
                if !is_bound && !Faces::is_known(name) && is_wearable(&words) {
                    let starts_on = mesh.morph_weights[shape] > 0.5;
                    found.push((words, What::Shapes(vec![(instance, shape)]), starts_on));
                }
            }
        }
        for (words, what, starts_on) in found {
            let id = format!("shape:{}", key(&words));
            if let Some(same) = self.items.iter_mut().find(|i| i.id == id) {
                if let (What::Shapes(all), What::Shapes(more)) = (&mut same.what, what) {
                    all.extend(more);
                }
                continue;
            }
            self.items.push(Item {
                id,
                title: title(&words),
                what,
                is_on: starts_on,
                starts_on,
                covers: Covers::default(),
                looks: BTreeSet::new(),
            });
        }
    }

    fn find_looks(&mut self, model: &Model) {
        let differs = |look: usize| {
            model
                .primitives
                .iter()
                .any(|p| !p.looks.is_empty() && p.looks.contains(&0) != p.looks.contains(&look))
        };
        let looks: Vec<(usize, Vec<String>)> = model
            .looks
            .iter()
            .enumerate()
            .map(|(i, name)| (i + 1, words(name)))
            .filter(|(_, words)| !words.iter().any(|w| PRIVATE.contains(&w.as_str())))
            .collect();
        if looks.is_empty() {
            return;
        }
        // Mostly the file starts with one of them.
        let first = looks.iter().map(|(look, _)| *look).find(|l| !differs(*l));
        let original = first.is_none().then(|| (0, Vec::new()));
        let looks: Vec<Item> = original
            .into_iter()
            .chain(looks)
            .map(|(look, words)| {
                let is_on = look == first.unwrap_or(0);
                Item {
                    id: format!("look:{}", key(&words)),
                    title: title(&words),
                    what: What::Look(look),
                    is_on,
                    starts_on: is_on,
                    covers: Covers::default(),
                    looks: BTreeSet::new(),
                }
            })
            .collect();
        if looks.len() > 1 {
            self.items.splice(0..0, looks);
        }
    }

    /// Dresses as the file has it, except for these wishes. Those that would
    /// leave the figure bare are ignored.
    pub(crate) fn dress(&mut self, wishes: &BTreeMap<String, bool>) {
        for item in &mut self.items {
            item.is_on = wishes.get(&item.id).copied().unwrap_or(item.starts_on);
        }
        let is_look = |item: &Item| matches!(item.what, What::Look(_));
        let chosen = self
            .items
            .iter()
            .position(|i| is_look(i) && wishes.get(&i.id) == Some(&true))
            .or_else(|| self.items.iter().position(|i| is_look(i) && i.starts_on));
        for (place, item) in self.items.iter_mut().enumerate() {
            if is_look(item) {
                item.is_on = Some(place) == chosen;
            }
        }
        for place in 0..self.items.len() {
            if !self.items[place].is_on && self.is_needed(place) {
                self.items[place].is_on = true;
            }
        }
    }

    /// Whether chest or hips are bare without it.
    fn is_needed(&self, place: usize) -> bool {
        let look = self.look();
        let others = self
            .items
            .iter()
            .enumerate()
            .filter(|(i, item)| *i != place && item.is_on && item.is_in(look))
            .fold(self.always, |all, (_, item)| all.and(item.covers));
        !others.is_enough_for(self.items[place].covers)
    }

    /// What there is to change in the look it has on.
    pub(crate) fn garments(&self) -> Vec<Garment> {
        let look = self.look();
        let garment = |(place, item): (usize, &Item)| Garment {
            id: item.id.clone(),
            title: item.title.clone(),
            is_on: item.is_on,
            is_needed: item.is_on && self.is_needed(place),
            is_look: matches!(item.what, What::Look(_)),
        };
        let all = self.items.iter().enumerate();
        all.filter(|(_, item)| item.is_in(look))
            .map(garment)
            .collect()
    }

    pub(crate) fn changes(&self, model: &Model) -> Changes {
        let mut out = Changes::default();
        let mut gone: BTreeSet<usize> = BTreeSet::new();
        let mut bare: BTreeSet<usize> = BTreeSet::new();
        let mut look = 0;
        for item in &self.items {
            let weight = f32::from(u8::from(item.is_on));
            match &item.what {
                What::Parts(parts) if !item.is_on => gone.extend(parts),
                What::Surfaces(all) if !item.is_on => bare.extend(all),
                What::Look(this) if item.is_on => look = *this,
                What::Parts(_) | What::Surfaces(_) | What::Look(_) => {}
                What::Shapes(shapes) => {
                    for &(instance, shape) in shapes {
                        // As it was, the file may have half of it.
                        let weight = if item.is_on == item.starts_on {
                            model.instances[instance].morph_weights[shape]
                        } else {
                            weight
                        };
                        out.shapes.push((instance, shape, weight));
                    }
                }
                What::Expression(name) => out.expressions.push((name.clone(), weight)),
            }
        }
        out.hidden = model
            .primitives
            .iter()
            .enumerate()
            .map(|(i, p)| gone.contains(&p.instance) || bare.contains(&i) || !p.is_in(look))
            .collect();
        out
    }
}

/// What a foot stands on, as far as it is known.
#[derive(Debug, Clone, Copy)]
struct Sole {
    lowest: f32,
    heel: f32,
    toes: f32,
}

impl Default for Sole {
    fn default() -> Self {
        Self {
            lowest: f32::MAX,
            heel: f32::MAX,
            toes: f32::MIN,
        }
    }
}

impl Sole {
    fn add(&mut self, at: Vec3, height: f32) {
        self.lowest = self.lowest.min(at.y);
        // Up to the ankle; in high heels the heel is no lower.
        if at.y < height * 0.06 {
            self.heel = self.heel.min(at.z);
            self.toes = self.toes.max(at.z);
        }
    }

    fn is_foot(self, height: f32) -> bool {
        self.lowest < height * SOLE && self.toes - self.heel > height * FOOT_LENGTH
    }
}

/// The places around which clothes have to be.
struct Rings {
    /// Above all bones, so that rigid meshes count as well.
    top: NodeId,
    /// Chest and hips, model space.
    middles: [Option<Vec3>; 2],
    height: f32,
}

impl Rings {
    fn new(skeleton: &Skeleton, height: f32) -> Self {
        let at = |bone| skeleton.bone(bone).map(|node| skeleton.rest_at(node));
        let legs = [B::LeftUpperLeg, B::RightUpperLeg].map(at);
        let hips = match legs {
            [Some(left), Some(right)] => Some((left + right) * 0.5),
            _ => at(B::Hips),
        };
        // Between the bones of the chest and the neck, below the arms.
        let chest = at(B::UpperChest)
            .or_else(|| at(B::Chest))
            .or_else(|| at(B::Spine));
        let mut top = skeleton.bone(B::Hips).unwrap_or_default();
        while let Some(parent) = skeleton.parent(top) {
            top = parent;
        }
        Self {
            top,
            middles: [chest, hips],
            height,
        }
    }

    /// Whether a mesh goes from head to foot: that is the figure itself.
    fn is_all_of_it(&self, mesh: impl Iterator<Item = Vec<Vec3>>) -> bool {
        let heights = mesh.flatten().map(|corner| corner.y);
        let (low, high) = heights.fold((f32::MAX, f32::MIN), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        high - low > self.height * WHOLE
    }

    /// Marks in `seen` the parts of the rings that have corners.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    #[allow(clippy::cast_precision_loss)]
    fn go_around(&self, corners: &[Vec3], seen: &mut [u32; 2]) {
        for (middle, seen) in self.middles.iter().zip(seen) {
            let Some(middle) = middle else { continue };
            for corner in corners {
                let to = *corner - *middle;
                let far = to.x.hypot(to.z);
                if to.y.abs() < self.height * RING && far < self.height * RING_RADIUS {
                    let turn = to.z.atan2(to.x) / std::f32::consts::TAU + 0.5;
                    let sector = (turn * SECTORS as f32) as usize % SECTORS;
                    *seen |= 1 << sector;
                }
            }
        }
    }
}

/// `Snowwhite_ChestGem.001` -> snowwhite, chest, gem, 001.
pub(crate) fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut before = ' ';
    for c in name.chars() {
        let starts = !before.is_alphanumeric() || (before.is_lowercase() && c.is_uppercase());
        if c.is_alphanumeric() {
            if starts || out.is_empty() {
                out.push(String::new());
            }
            if let Some(word) = out.last_mut() {
                word.extend(c.to_lowercase());
            }
        }
        before = c;
    }
    out
}

/// Left and right belong together.
fn without_sides(words: &[String]) -> impl Iterator<Item = &str> {
    let words = words.iter().map(String::as_str);
    words.filter(|w| !SIDES.contains(w))
}

fn key(words: &[String]) -> String {
    without_sides(words).collect::<Vec<_>>().join(" ")
}

fn title(words: &[String]) -> String {
    let capital = |word: &str| {
        let mut letters = word.chars();
        let first = letters.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + letters.as_str()
    };
    without_sides(words)
        .map(capital)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name of the figure in front of everything helps nobody.
fn shorten_titles(items: &mut [Item]) {
    let first = |item: &Item| item.title.split_once(' ').map(|(word, _)| word.to_owned());
    let Some(common) = items.first().and_then(first) else {
        return;
    };
    if items.len() > 1 && items.iter().all(|i| first(i).as_ref() == Some(&common)) {
        for item in items {
            item.title.drain(..=common.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Expression, Material, MeshInstance, MorphBind, Node, Trs};
    use crate::placeholder;

    /// The simple figure with these rigid meshes: a tube around its middle or
    /// a small patch, made of the material called so.
    fn figure(parts: &[(&str, bool, &str)]) -> Model {
        let mut model = placeholder::model();
        // Its own clothes do not count here.
        for material in &mut model.materials {
            material.name = material.name.replace("Cloth", "Paint");
        }
        for (name, is_tube, material) in parts {
            model.nodes.push(Node {
                name: (*name).into(),
                parent: Some(0),
                rest: Trs::default(),
            });
            model.instances.push(MeshInstance {
                node: model.nodes.len() - 1,
                ..MeshInstance::default()
            });
            model.materials.push(Material {
                name: (*material).into(),
                ..Material::default()
            });
            let positions: Vec<Vec3> = (40..120_u8)
                .flat_map(|y| (0..16_u8).map(move |turn| (f32::from(y), f32::from(turn))))
                .filter(|(_, turn)| *is_tube || *turn < 3.0)
                .map(|(y, turn)| {
                    let (sin, cos) = (turn / 16.0 * std::f32::consts::TAU).sin_cos();
                    Vec3::new(cos * 0.15, y * 0.01, sin * 0.15)
                })
                .collect();
            model.primitives.push(Primitive {
                instance: model.instances.len() - 1,
                material: model.materials.len() - 1,
                indices: vec![0, 1, 2],
                normals: vec![Vec3::Z; positions.len()],
                positions,
                ..Primitive::default()
            });
        }
        model
    }

    fn wardrobe(model: &Model) -> Wardrobe {
        let skeleton = Skeleton::new(model);
        Wardrobe::new(model, &skeleton, 1.6, &Faces::new(model))
    }

    fn mine(wardrobe: &Wardrobe) -> Vec<(String, bool, bool)> {
        let all = wardrobe.garments().into_iter();
        all.map(|g| (g.title, g.is_on, g.is_needed)).collect()
    }

    fn wishes(all: &[(&str, bool)]) -> BTreeMap<String, bool> {
        all.iter().map(|(id, on)| ((*id).into(), *on)).collect()
    }

    #[test]
    fn splits_names() {
        assert_eq!(words("Mia_ChestGem.001"), ["mia", "chest", "gem", "001"]);
        assert_eq!(title(&words("pauldron_L")), "Pauldron");
        assert_eq!(key(&words("RightGlove")), "glove");
    }

    #[test]
    fn finds_what_can_come_off() {
        let model = figure(&[
            ("Mia_Wing_L", false, "Gold"),
            ("Mia_Wing_R", false, "Gold"),
            ("Mia_Head_Jewelry", false, "Gold"),
            ("Mia_Hair", false, "Brown"),
            ("Mia_Head.001", false, "Plain"),
            ("Mia_Ear_L", false, "Plain"),
            ("Mia_Elf", false, "Elf_Skin"),
            ("Mia_Panties", true, "White"),
        ]);
        let mut w = wardrobe(&model);
        let names: Vec<_> = mine(&w).into_iter().map(|g| g.0).collect();
        assert_eq!(names, ["Wing", "Head Jewelry"]);
        w.dress(&wishes(&[("part:mia wing", false), ("unknown", true)]));
        let hidden = w.changes(&model).hidden;
        assert_eq!(hidden.iter().filter(|h| **h).count(), 2, "both sides");
        w.dress(&BTreeMap::new());
        assert!(!w.changes(&model).hidden.contains(&true));
    }

    #[test]
    fn a_body_in_one_piece_stays() {
        let mut model = figure(&[("Character", true, "Material"), ("Hat", false, "Red")]);
        let body = model.primitives.len() - 2;
        model.primitives[body].positions.push(Vec3::Y * 1.6);
        model.primitives[body].positions.push(Vec3::ZERO);
        assert_eq!(mine(&wardrobe(&model)), [("Hat".to_owned(), true, false)]);
    }

    #[test]
    fn never_ends_up_bare() {
        let model = figure(&[
            ("Dress_Red", true, "Red"),
            ("Dress_Blue", true, "Blue"),
            ("Panties", true, "White"),
        ]);
        let mut w = wardrobe(&model);
        assert!(mine(&w).iter().all(|g| !g.2), "one is enough");
        w.dress(&wishes(&[("part:dress red", false)]));
        let blue_only = [
            ("Red".to_owned(), false, false),
            ("Blue".to_owned(), true, true),
        ];
        assert_eq!(mine(&w), blue_only);
        w.dress(&wishes(&[
            ("part:dress red", false),
            ("part:dress blue", false),
        ]));
        assert!(mine(&w).iter().any(|g| g.1), "keeps one of them");

        // Clothes in the mesh of the body are always there.
        let model = figure(&[("Coat", true, "Red"), ("Body", true, "Tops_CLOTH")]);
        assert_eq!(mine(&wardrobe(&model)), [("Coat".to_owned(), true, false)]);
        let model = figure(&[("Coat", true, "Red"), ("Body", true, "Body_SKIN")]);
        assert_eq!(mine(&wardrobe(&model)), [("Coat".to_owned(), true, true)]);
    }

    #[test]
    fn shapes_and_expressions_that_are_no_face() {
        let mut model = figure(&[("Skirt", false, "Red"), ("Face", false, "Plain")]);
        let skirt = model.instances.len() - 2;
        let names = |all: &[&str]| all.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        model.instances[skirt].morph_names = names(&["Long", "Nude", "Sleeves"]);
        model.instances[skirt].morph_weights = vec![0.0, 0.0, 0.8];
        model.instances[skirt + 1].morph_names = names(&["happy", "Grumpy"]);
        model.instances[skirt + 1].morph_weights = vec![0.0; 2];
        let bind = |instance, morph| {
            vec![MorphBind {
                instance,
                morph,
                weight: 1.0,
            }]
        };
        let face = |morphs| Expression {
            morphs,
            ..Expression::default()
        };
        let faces = &mut model.expressions;
        faces.insert("happy".into(), face(bind(skirt + 1, 0)));
        faces.insert("Grumpy".into(), face(bind(skirt + 1, 1)));
        faces.insert("Party".into(), face(bind(skirt, 0)));
        let mut w = wardrobe(&model);
        let all = |w: &Wardrobe| {
            let all = mine(w).into_iter().map(|g| (g.0, g.1));
            all.filter(|g| g.0 != "Skirt").collect::<Vec<_>>()
        };
        let start = [("Party".to_owned(), false), ("Sleeves".to_owned(), true)];
        assert_eq!(all(&w), start);
        assert_eq!(w.changes(&model).shapes, [(skirt, 2, 0.8)]);
        w.dress(&wishes(&[("shape:sleeves", false), ("shape:party", true)]));
        let changes = w.changes(&model);
        assert_eq!(changes.shapes, [(skirt, 2, 0.0)]);
        assert_eq!(changes.expressions, [("Party".to_owned(), 1.0)]);
    }

    #[test]
    fn every_look_has_its_own_clothes_and_shoes() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../avatars/snowwhite_oakheart.vrm");
        let model = crate::load_file(&file).expect("figure");
        let mut w = wardrobe(&model);
        let mut seen = Vec::new();
        for (look, has_shoes) in [
            ("look:dress", true),
            ("look:bikini", false),
            ("look:sport", true),
            ("look:casual", true),
        ] {
            w.dress(&wishes(&[(look, true)]));
            let ids: Vec<String> = w.garments().into_iter().map(|g| g.id).collect();
            assert_eq!(ids.contains(&SHOES.to_owned()), has_shoes, "{look}");
            let has_gem = ids.iter().any(|id| id.contains("chest gem"));
            assert_eq!(has_gem, look == "look:dress", "{look}");
            assert_eq!(
                w.lifts_off() > 0.0,
                !has_shoes,
                "{look}: stands on its soles"
            );
            let hidden = w.changes(&model).hidden;
            assert!(!seen.contains(&hidden), "{look}: another one");
            seen.push(hidden);
            w.dress(&wishes(&[(look, true), (SHOES, false)]));
            assert_eq!(!w.shoes_off(&model).is_empty(), has_shoes, "{look}");
            assert!(w.lifts_off() > 0.0, "{look}: barefoot");
        }
    }

    #[test]
    fn one_look_at_a_time() {
        let mut model = figure(&[("Coat", false, "Red"), ("Coat", false, "Blue")]);
        model.looks = vec!["Day".into(), "Night".into()];
        let last = model.primitives.len() - 1;
        model.primitives[last - 1].looks = vec![0, 1];
        model.primitives[last].looks = vec![2];
        let mut w = wardrobe(&model);
        let seen = |w: &Wardrobe| {
            let hidden = w.changes(&model).hidden;
            (!hidden[last - 1], !hidden[last])
        };
        assert_eq!(seen(&w), (true, false));
        w.dress(&wishes(&[("look:night", true)]));
        assert_eq!(seen(&w), (false, true));
        let on: Vec<_> = w.garments().into_iter().filter(|g| g.is_look).collect();
        assert_eq!(on.len(), 2, "the first one is as the file has it");
        assert_eq!((on[0].is_on, on[1].is_on), (false, true));

        // None is as the file has it.
        model.primitives[last - 1].looks = vec![0];
        let w = wardrobe(&model);
        let looks: Vec<_> = w.garments().into_iter().filter(|g| g.is_look).collect();
        assert_eq!((looks.len(), looks[0].title.as_str()), (3, ""));
        assert!(looks[0].is_on);
    }
}
