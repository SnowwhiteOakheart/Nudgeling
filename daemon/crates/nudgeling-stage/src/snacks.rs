//! What the figure eats, as solid bodies out of which every bite takes a piece:
//! the peel, the dough or the rice ends there and what is inside shows. Built
//! once for each bite, in body heights around the middle of the snack.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use glam::{Vec3, vec2, vec3};
use nudgeling_figure::held::{CAKE_ENDS, CAKE_HIGH, bitten_from};
use nudgeling_figure::rig::PropMesh;
use nudgeling_protocol::Food;

use crate::geom::{lerp, smoothstep};

type Color = [f32; 3];
/// How far a place is outside of the snack after so many bites, and its colour there.
type Body = fn(Vec3, usize) -> (f32, Color);
type Known = HashMap<(Food, usize), Arc<PropMesh>>;

const RED: Color = [0.86, 0.17, 0.18];
const YELLOW: Color = [0.95, 0.7, 0.3];
const FLESH: Color = [0.99, 0.94, 0.76];
const HEART: Color = [0.93, 0.83, 0.55];
const SEED: Color = [0.35, 0.2, 0.12];
const RICE: Color = [0.98, 0.98, 0.95];
const SALMON: Color = [0.95, 0.52, 0.42];
const NORI: Color = [0.12, 0.17, 0.15];
const SPONGE: Color = [0.96, 0.8, 0.52];
const CRUMB: Color = [1.0, 0.89, 0.64];
const CREAM: Color = [1.0, 0.97, 0.92];
const BERRY: Color = [0.9, 0.24, 0.3];

/// Edge of the cells out of which the surface is made.
const CELL: f32 = 0.0013;

/// As it looks after so many bites. `None` once nothing is left, and for a drink.
pub(crate) fn mesh(food: Food, bites: usize) -> Option<Arc<PropMesh>> {
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let (half, body): (Vec3, Body) = match food {
        Food::Apple => (vec3(0.031, 0.024, 0.031), apple),
        Food::Onigiri if bites < RICE_BITES.len() + 1 => (vec3(0.034, 0.034, 0.016), rice_ball),
        Food::Cake if bites + 1 < CAKE_ENDS.len() => (vec3(0.036, 0.021, 0.026), cake),
        Food::Onigiri | Food::Cake | Food::Tea => return None,
    };
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let mesh = known
        .entry((food, bites))
        .or_insert_with(|| Arc::new(surface(half, |p| body(p, bites))));
    Some(Arc::clone(mesh))
}

/// Teeth leave small arcs: what is added to the radius of a bite.
fn teeth(angle: f32) -> f32 {
    0.0013 * (angle * 5.5).sin().abs()
}

fn apple(p: Vec3, bites: usize) -> (f32, Color) {
    // A thick ring without a hole: dimples above and below. Slimmer at the foot.
    let slim = 1.0 + 0.09 * smoothstep(0.004, -0.02, p.y);
    let round = vec2(p.x, p.z).length() * slim;
    let whole = vec2(round - 0.0078, p.y * 0.87).length() - 0.0195;
    let mut bitten = f32::MAX;
    for bite in 0..bites.min(5) {
        #[allow(clippy::cast_possible_truncation)]
        let (sin, cos) = bitten_from(bite as u8).sin_cos();
        let out = vec3(sin, 0.0, cos);
        let from = p - out * 0.0275;
        let across = from.dot(vec3(cos, 0.0, -sin));
        let angle = from.y.atan2(across);
        // At the rim, not in the middle of the bite.
        let rim = smoothstep(0.5, 0.95, vec2(from.y, across).length() / 0.0185);
        bitten = bitten.min(from.length() - 0.0185 - teeth(angle) * rim);
    }
    // The core stays, wider towards both ends.
    let core = round - 0.0062 - 9.0 * p.y * p.y;
    let left = whole.max((-bitten).min(core));
    let color = if whole > -0.0011 {
        let pale = smoothstep(0.011, 0.002, round) * 0.75;
        let around = p.x.atan2(p.z);
        let streak = 0.07 * ((around * 31.0).sin() * (around * 11.0 + 1.0).sin()).max(0.0);
        mix(RED, YELLOW, pale + streak * smoothstep(-0.02, 0.016, p.y))
    } else {
        // One in the middle of every other bite, where the core shows.
        let seed = [0, 2, 3]
            .map(|bite| {
                let (sin, cos) = bitten_from(bite).sin_cos();
                ((p - vec3(sin, 0.0, cos) * 0.009) * vec3(1.0, 0.55, 1.0)).length()
            })
            .into_iter()
            .fold(f32::MAX, f32::min);
        if seed < 0.0021 {
            SEED
        } else {
            mix(HEART, FLESH, smoothstep(0.006, 0.0105, round))
        }
    };
    (left, color)
}

/// Middle and radius of the bites before the last one.
const RICE_BITES: [(f32, f32, f32); 3] = [
    (0.004, 0.031, 0.0185),
    (-0.021, 0.018, 0.0225),
    (0.02, 0.008, 0.0225),
];

fn rice_ball(p: Vec3, bites: usize) -> (f32, Color) {
    // A triangle with round corners.
    let edge = [(0.0, -1.0), (0.866, 0.5), (-0.866, 0.5)]
        .iter()
        .map(|(x, y)| p.x * x + p.y * y - 0.0085)
        .fold(f32::MIN, f32::max);
    let corner = [(0.0, 0.017), (0.0147, -0.0085), (-0.0147, -0.0085)]
        .iter()
        .map(|(x, y)| vec2(p.x - x, p.y - y).length())
        .fold(f32::MAX, f32::min);
    let flat = if edge <= 0.0 {
        edge
    } else {
        // Between two corners the side counts, else the corner.
        let along = [(0.0, -1.0), (0.866, 0.5), (-0.866, 0.5)]
            .iter()
            .filter(|(x, y)| (p.x * y - p.y * x).abs() <= 0.0147 && p.x * x + p.y * y > 0.0085)
            .map(|(x, y)| p.x * x + p.y * y - 0.0085)
            .fold(f32::MAX, f32::min);
        corner.min(along)
    };
    let thick = p.z.abs() - 0.0065;
    let whole = vec2(flat.max(0.0), thick.max(0.0)).length() + flat.max(thick).min(0.0) - 0.0065;
    let bitten = (RICE_BITES.iter().take(bites))
        .map(|(x, y, r)| {
            let from = vec2(p.x - x, p.y - y);
            from.length() - r - teeth(from.to_angle() * 1.3)
        })
        .fold(f32::MAX, f32::min);
    let grains = 0.0003 * ((p.x * 2100.0).sin() * (p.y * 2300.0).sin() * (p.z * 1900.0).sin());
    let has_nori = p.x.abs() < 0.0095 && p.y < -0.001;
    let left = (whole + if has_nori { 0.0 } else { grains }).max(-bitten);
    let color = if has_nori && whole > -0.0013 {
        NORI
    } else if whole < -0.002 && vec3(p.x, p.y - 0.001, p.z * 1.2).length() < 0.009 {
        SALMON
    } else {
        RICE
    };
    (left, color)
}

fn cake(p: Vec3, bites: usize) -> (f32, Color) {
    const TIP: f32 = CAKE_ENDS[0];
    let last = CAKE_ENDS.len() - 1;
    let wide = (TIP - p.x) * 0.33 - p.z.abs();
    let round = 0.0025;
    let sides = [
        -wide * 0.95 + round,
        CAKE_ENDS[last] - p.x + round,
        p.y.abs() - CAKE_HIGH * 0.5 + round,
    ];
    let outside: f32 = sides.iter().map(|s| s.max(0.0).powi(2)).sum();
    let inside = sides.iter().copied().fold(f32::MIN, f32::max).min(0.0);
    let whole = outside.sqrt() + inside - round;
    let bitten = if bites == 0 {
        f32::MAX
    } else {
        // A round mouth from the side of the tip.
        let end = CAKE_ENDS[bites.min(last)];
        let from = vec2(p.x - end - 0.026, p.z * 0.9 + p.y * 0.1);
        from.length() - 0.026 - teeth(from.to_angle() * 2.0)
    }
    .min(if bites == 0 {
        f32::MAX
    } else {
        CAKE_ENDS[bites.min(last)] + 0.012 - p.x
    });
    let is_cut = whole < -0.001 && bitten.abs() < 0.002;
    // From above: cream, sponge, berries in cream, sponge.
    let up = p.y / CAKE_HIGH + 0.5;
    let layer = if up > 0.84 || p.x < CAKE_ENDS[last] + 0.0035 && !is_cut {
        CREAM
    } else if (0.44..0.54).contains(&up) {
        if (p.x * 900.0).sin() * (p.z * 900.0 + 1.0).cos() > -0.35 {
            BERRY
        } else {
            CREAM
        }
    } else if (0.4..0.58).contains(&up) {
        CREAM
    } else if is_cut {
        CRUMB
    } else {
        SPONGE
    };
    (whole.max(-bitten), layer)
}

fn mix(a: Color, b: Color, share: f32) -> Color {
    std::array::from_fn(|i| lerp(a[i], b[i], share.clamp(0.0, 1.0)))
}

/// Triangles around everything where `body` is below zero: one corner in every
/// cell the surface goes through, moved onto it.
fn surface(half: Vec3, body: impl Fn(Vec3) -> (f32, Color)) -> PropMesh {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (half * 2.0 / CELL)
        .ceil()
        .to_array()
        .map(|n| n as usize + 1);
    let [nx, ny, nz] = count;
    let index = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let place = |x: usize, y: usize, z: usize| vec3(x as f32, y as f32, z as f32) * CELL - half;
    let mut depth = vec![0.0; nx * ny * nz];
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                depth[index(x, y, z)] = body(place(x, y, z)).0;
            }
        }
    }
    let slope = |p: Vec3| {
        let by = CELL * 0.4;
        let along = |way: Vec3| body(p + way * by).0 - body(p - way * by).0;
        let slope = vec3(along(Vec3::X), along(Vec3::Y), along(Vec3::Z)) / (2.0 * by);
        slope.try_normalize().unwrap_or(Vec3::Y)
    };
    let mut mesh = PropMesh::default();
    let mut corner = vec![u32::MAX; depth.len()];
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let at = |i: usize| depth[index(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2))];
                let inside = (0..8).filter(|i| at(*i) < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                // The middle of where the surface crosses the edges.
                let (mut sum, mut crossings) = (Vec3::ZERO, 0.0);
                for i in 0..8_usize {
                    for step in [1, 2, 4] {
                        let j = i | step;
                        if j != i && (at(i) < 0.0) != (at(j) < 0.0) {
                            let share = at(i) / (at(i) - at(j));
                            let of = |i: usize| place(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2));
                            sum += of(i).lerp(of(j), share);
                            crossings += 1.0;
                        }
                    }
                }
                let mut p = sum / crossings;
                let normal = slope(p);
                p -= normal * body(p).0.clamp(-CELL * 0.5, CELL * 0.5);
                corner[index(x, y, z)] = u32::try_from(mesh.positions.len()).unwrap_or(0);
                mesh.positions.push(p);
                mesh.normals.push(normal);
                mesh.colors.push(body(p).1);
            }
        }
    }
    // A face across every edge of the grid that the surface crosses.
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = depth[index(x, y, z)] < 0.0;
                let c = |dx: usize, dy: usize, dz: usize| corner[index(x - dx, y - dy, z - dz)];
                let edges = [
                    (
                        depth[index(x + 1, y, z)],
                        [c(0, 0, 0), c(0, 1, 0), c(0, 1, 1), c(0, 0, 1)],
                    ),
                    (
                        depth[index(x, y + 1, z)],
                        [c(0, 0, 0), c(0, 0, 1), c(1, 0, 1), c(1, 0, 0)],
                    ),
                    (
                        depth[index(x, y, z + 1)],
                        [c(0, 0, 0), c(1, 0, 0), c(1, 1, 0), c(0, 1, 0)],
                    ),
                ];
                for (next, [a, b, c, d]) in edges {
                    if here == (next < 0.0) || [a, b, c, d].contains(&u32::MAX) {
                        continue;
                    }
                    if here {
                        mesh.indices.extend([a, b, c, a, c, d]);
                    } else {
                        mesh.indices.extend([a, c, b, a, d, c]);
                    }
                }
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Room inside a closed surface; negative if it is inside out.
    fn volume(mesh: &PropMesh) -> f32 {
        let corner = |i: u32| mesh.positions[i as usize];
        let six = |t: &[u32; 3]| corner(t[0]).dot(corner(t[1]).cross(corner(t[2])));
        mesh.indices.as_chunks::<3>().0.iter().map(six).sum::<f32>() / 6.0
    }

    #[test]
    fn every_bite_takes_a_piece() {
        for (food, bites, rest) in [
            (Food::Apple, 5, 0.2..0.45),
            (Food::Onigiri, 3, 0.15..0.5),
            (Food::Cake, 3, 0.15..0.5),
        ] {
            let whole = volume(&mesh(food, 0).expect("whole"));
            assert!(whole > 0.0, "{food:?} is not inside out");
            let mut before = whole;
            for bite in 1..=bites {
                let now = volume(&mesh(food, bite).expect("some is left"));
                assert!(now < before * 0.94, "{food:?}, bite {bite}: {now} {before}");
                before = now;
            }
            let left = before / whole;
            assert!(rest.contains(&left), "{food:?}: {left} is left");
        }
        assert!(mesh(Food::Cake, 4).is_none() && mesh(Food::Onigiri, 4).is_none());
        assert!(mesh(Food::Tea, 0).is_none());
    }

    #[test]
    fn what_is_inside_shows() {
        let has = |food, bites, color: Color| {
            let mesh = mesh(food, bites).expect("some");
            mesh.colors.contains(&color)
        };
        assert!(!has(Food::Apple, 0, FLESH) && has(Food::Apple, 1, FLESH));
        assert!(has(Food::Apple, 5, SEED), "seeds in the core");
        assert!(!has(Food::Onigiri, 0, SALMON) && has(Food::Onigiri, 3, SALMON));
        assert!(!has(Food::Cake, 0, CRUMB) && has(Food::Cake, 1, CRUMB));
    }
}
