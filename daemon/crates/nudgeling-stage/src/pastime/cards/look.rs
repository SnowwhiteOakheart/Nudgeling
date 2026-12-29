//! How a playing card, the table and the tray look.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use super::{
    Affine3A, BRASS, Card, CardWish, DARK_WOOD, DEEP, FELT, HALF, LYING, Paint, Prop, PropMesh,
    PropShape, Quat, Suit, TABLE_Z, TOP, UiLanguage, Vec3, WOOD, in_tray, part, vec3,
};
use nudgeling_stage_ui::card_art::{self, Mark};

const PAPER: [f32; 4] = [0.98, 0.96, 0.9, 1.0];
/// What is painted on a card lies above its paper, in thicknesses of the card:
/// one layer above the other, but not higher than all of it.
const LAYER: f32 = 0.03;
const PAINTED: f32 = 0.4;

type Known = HashMap<(Option<Card>, UiLanguage), Arc<PropMesh>>;

/// Painted once each.
static CARDS: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

/// A card in a unit cube: `face` looks along +z and the back along -z; without
/// a face both sides are backs. It is the same painting as in the panel of the
/// user.
pub(super) fn mesh(face: Option<Card>, language: UiLanguage) -> Arc<PropMesh> {
    let mut known = CARDS.lock().unwrap_or_else(PoisonError::into_inner);
    let mesh = known
        .entry((face, language))
        .or_insert_with(|| Arc::new(cut_out(face, language)));
    Arc::clone(mesh)
}

fn cut_out(face: Option<Card>, language: UiLanguage) -> PropMesh {
    let mut mesh = PropMesh::default();
    let back = card_art::flat(None, language);
    let edge = outline(&back.positions);
    let front = match face {
        Some(face) => card_art::flat(Some(face), language),
        None => back.clone(),
    };
    for (side, flat) in [(1.0, front), (-1.0, back)] {
        let first = count(&mesh);
        let top = flat.positions.iter().map(|p| p[2]).fold(1.0, f32::max);
        let step = LAYER.min(PAINTED / top);
        for [x, y, layer] in flat.positions {
            // Turned around, not mirrored.
            let at = vec3(x * side, y, side * (0.5 + layer * step));
            mesh.positions.push(at);
            mesh.normals.push(Vec3::Z * side);
        }
        mesh.colors.extend(flat.colors);
        mesh.indices.extend(flat.indices.iter().map(|i| first + i));
    }
    let [r, g, b, _] = PAPER;
    for (i, &from) in edge.iter().enumerate() {
        let to = edge[(i + 1) % edge.len()];
        let out = vec3(to.y - from.y, from.x - to.x, 0.0).normalize_or(Vec3::X);
        let first = count(&mesh);
        for (at, z) in [(from, -0.5), (to, -0.5), (to, 0.5), (from, 0.5)] {
            mesh.positions.push(at.with_z(z));
            mesh.normals.push(out);
            mesh.colors.push([r, g, b]);
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    mesh
}

fn count(mesh: &PropMesh) -> u32 {
    u32::try_from(mesh.positions.len()).unwrap_or(0)
}

/// Around all of these, against the clock.
fn outline(positions: &[[f32; 3]]) -> Vec<Vec3> {
    let mut all: Vec<Vec3> = positions.iter().map(|p| vec3(p[0], p[1], 0.0)).collect();
    all.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |all: &mut dyn Iterator<Item = Vec3>| {
        let mut half: Vec<Vec3> = Vec::new();
        for at in all {
            while let [.., a, b] = half[..]
                && (b - a).cross(at - b).z <= 1e-7
            {
                half.pop();
            }
            half.push(at);
        }
        half.pop();
        half
    };
    let mut edge = half(&mut all.iter().copied());
    edge.extend(half(&mut all.iter().rev().copied()));
    edge
}

/// What is thicker than one card is a block of paper with one card on it.
pub(super) fn card(
    place: Affine3A,
    size: Vec3,
    face: Option<Card>,
    language: UiLanguage,
    props: &mut Vec<Prop>,
) {
    let white = [1.0; 4];
    let mesh = PropShape::Mesh(mesh(face, language));
    if size.z <= LYING.z * 1.5 {
        props.push(Prop {
            shape: mesh,
            transform: place * Affine3A::from_scale(size),
            color: white,
        });
        return;
    }
    let block = vec3(size.x * 0.97, size.y * 0.98, size.z - LYING.z);
    props.push(Prop {
        shape: PropShape::Cube,
        transform: place * part(block, Quat::IDENTITY, Vec3::Z * LYING.z * -0.5),
        color: PAPER,
    });
    let top = Vec3::Z * (size.z - LYING.z) * 0.5;
    props.push(Prop {
        shape: mesh,
        transform: place * part(size.with_z(LYING.z), Quat::IDENTITY, top),
        color: white,
    });
}

/// A round chip with what the next card has to be, at the corner of the pile.
pub(super) fn chip(frame: Affine3A, wish: CardWish, props: &mut Vec<Prop>) {
    let (mark, color, ground) = match wish {
        CardWish::Suit { suit } => (Mark::Suit(suit), card_art::suit_color(suit), PAPER),
        CardWish::Paint { paint } => {
            let ground = rgba(card_art::paint_color(paint));
            (Mark::Paint(paint), card_art::PAPER, ground)
        }
    };
    let at = frame * in_tray(1.0, 0.012) * Affine3A::from_translation(vec3(0.05, 0.085, 0.004));
    let upright = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    props.push(Prop {
        shape: PropShape::Cylinder,
        transform: at * part(vec3(0.07, 0.006, 0.07), upright, Vec3::ZERO),
        color: ground,
    });
    let size = Vec3::splat(0.046);
    let place = at * part(size, Quat::IDENTITY, Vec3::Z * 0.005);
    props.push(sign(place, mark, rgba(color)));
}

fn rgba(color: egui::Color32) -> [f32; 4] {
    let [r, g, b, _] = color.to_array().map(|v| f32::from(v) / 255.0);
    [r, g, b, 1.0]
}

pub(super) fn half_table(frame: Affine3A, side: f32, props: &mut Vec<Prop>) {
    let mut add = |shape, size, at: Vec3, color| {
        props.push(Prop {
            shape,
            transform: frame * part(size, Quat::IDENTITY, at * vec3(side, 1.0, 1.0)),
            color,
        });
    };
    let cube = || PropShape::Cube;
    let x = HALF * 0.5;
    add(
        cube(),
        vec3(HALF, 0.018, DEEP),
        vec3(x, TOP - 0.009, TABLE_Z),
        WOOD,
    );
    let edge = vec3(x, TOP - 0.02, TABLE_Z);
    add(cube(), vec3(HALF - 0.012, 0.006, DEEP - 0.01), edge, BRASS);
    let below = vec3(x, TOP - 0.037, TABLE_Z);
    add(
        cube(),
        vec3(HALF - 0.03, 0.03, DEEP - 0.04),
        below,
        DARK_WOOD,
    );
    for z in [-0.07, 0.07] {
        let high = TOP - 0.05;
        let leg = vec3(HALF - 0.04, FLOOR + (high - FLOOR) * 0.5, TABLE_Z + z);
        add(
            PropShape::Cylinder,
            vec3(0.024, high - FLOOR, 0.024),
            leg,
            DARK_WOOD,
        );
        let shoe = vec3(0.028, 0.014, 0.028);
        add(PropShape::Cylinder, shoe, leg.with_y(FLOOR + 0.007), BRASS);
    }
}

/// Seen from above the front of the room is lower on the screen; the table
/// stands as low as the feet all the same.
const FLOOR: f32 = 0.045;

/// `side`: -1 has the stock, 1 the pile.
pub(super) fn half_tray(frame: Affine3A, side: f32, props: &mut Vec<Prop>) {
    let board = in_tray(0.0, 0.0);
    let mut add = |size: Vec3, at: Vec3, color| {
        props.push(Prop {
            shape: PropShape::Cube,
            transform: frame * board * part(size, Quat::IDENTITY, at.with_x(side * size.x * 0.5)),
            color,
        });
    };
    let back = vec3(0.0, 0.0, -0.014);
    add(vec3(0.131, 0.166, 0.01), back, DARK_WOOD);
    add(vec3(0.123, 0.152, 0.012), back, FELT);
    let ledge = vec3(0.0, -LYING.y * 0.5 - 0.009, 0.006);
    add(vec3(0.131, 0.012, 0.034), ledge, WOOD);
}

fn sign(transform: Affine3A, mark: Mark, color: [f32; 4]) -> Prop {
    let mesh = SIGNS.get(&mark).unwrap_or(&DISC);
    Prop {
        shape: PropShape::Mesh(Arc::clone(mesh)),
        transform,
        color,
    }
}

static SIGNS: LazyLock<HashMap<Mark, Arc<PropMesh>>> = LazyLock::new(|| {
    (Suit::ALL.map(Mark::Suit).into_iter())
        .chain(Paint::ALL.map(Mark::Paint))
        .map(|mark| (mark, Arc::new(flat(card_art::pieces(mark)))))
        .collect()
});

static DISC: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    let round = (0..28_u8).map(|i| egui::Vec2::angled(f32::from(i) / 28.0 * std::f32::consts::TAU));
    Arc::new(flat(vec![round.map(|v| v * 0.5).collect()]))
});

/// Convex pieces as triangles that look along +z.
fn flat(pieces: Vec<Vec<egui::Vec2>>) -> PropMesh {
    let mut mesh = PropMesh::default();
    for piece in pieces {
        let first = u32::try_from(mesh.positions.len()).unwrap_or(0);
        let count = u32::try_from(piece.len()).unwrap_or(0);
        for v in piece {
            mesh.positions.push(vec3(v.x, v.y, 0.0));
            mesh.normals.push(Vec3::Z);
        }
        for i in 1..count.saturating_sub(1) {
            mesh.indices.extend([first, first + i, first + i + 1]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_protocol::Rank;

    fn every_card() -> Vec<Card> {
        let mut all = vec![Card::Wild, Card::WildFour];
        for suit in Suit::ALL {
            all.extend(Rank::ALL.map(|rank| Card::Suited { suit, rank }));
        }
        for paint in Paint::ALL {
            all.extend((0..=9).map(|number| Card::Number { paint, number }));
            all.push(Card::Skip { paint });
            all.push(Card::Reverse { paint });
            all.push(Card::DrawTwo { paint });
        }
        all
    }

    #[test]
    fn different_cards_look_different_on_the_table() {
        let look = |face, language| {
            let mesh = mesh(Some(face), language);
            let bits = |all: &[Vec3]| all.iter().map(|v| v.to_array().map(f32::to_bits)).collect();
            let at: Vec<_> = bits(&mesh.positions);
            let colors: Vec<_> = mesh.colors.iter().map(|c| c.map(f32::to_bits)).collect();
            (at, colors)
        };
        let mut seen = std::collections::HashSet::new();
        for face in every_card() {
            assert!(seen.insert(look(face, UiLanguage::De)), "{face:?}");
        }
        let jack = Card::Suited {
            suit: Suit::Clubs,
            rank: Rank::Jack,
        };
        assert_ne!(look(jack, UiLanguage::De), look(jack, UiLanguage::En));
    }

    #[test]
    fn a_card_is_closed_and_every_side_looks_outwards() {
        for face in [None, Some(Card::Wild)] {
            let mesh = mesh(face, UiLanguage::En);
            assert_eq!(mesh.positions.len(), mesh.colors.len());
            assert_eq!(mesh.positions.len(), mesh.normals.len());
            let (mut front, mut back, mut walls) = (0, 0, 0);
            for corners in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corners[i] as usize]);
                let normal = mesh.normals[corners[0] as usize];
                assert!((b - a).cross(c - a).dot(normal) >= -1e-6, "{normal}");
                match normal.z {
                    z if z > 0.5 => front += 1,
                    z if z < -0.5 => back += 1,
                    _ => walls += 1,
                }
            }
            assert!(front > 10 && back > 10 && walls > 10);
            let most = Vec3::new(0.501, 0.501, 0.5 + PAINTED + 0.001);
            assert!(mesh.positions.iter().all(|p| p.abs().cmple(most).all()));
        }
    }

    #[test]
    fn signs_look_at_the_viewer() {
        for mesh in SIGNS.values().chain([&*DISC]) {
            for corners in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corners[i] as usize]);
                assert!((b - a).cross(c - a).z >= -1e-6);
            }
        }
    }
}
