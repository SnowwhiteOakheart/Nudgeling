//! Draws a small made-up figure offscreen and looks at the pixels.
//! Without a graphics card the tests do nothing.

use std::ops::{Deref, DerefMut};
use std::sync::{Mutex, MutexGuard, PoisonError};

use glam::{Affine3A, Vec2, Vec3, Vec4};
use nudgeling_figure::Model;
use nudgeling_figure::model::{
    Alpha, ColorSlot, Map, Material, MeshInstance, Morph, Node, OutlineMode, Primitive, Skin,
    Texture, Toon, Trs, UvAnimation, UvBind,
};
use nudgeling_figure::rig::{Pose, Prop, PropShape};
use nudgeling_render::offscreen::{Offscreen, Picture, ShotError, rest_pose};
use nudgeling_render::{Camera, Lights};
use wgpu::TextureFormat;

const SIZE: u32 = 128;

/// One card at a time: the Vulkan loader of Linux now and then crashes if
/// several threads open and close it at once.
static ONE_CARD: Mutex<()> = Mutex::new(());

/// Closes the card before the next test may open one.
struct Studio {
    offscreen: Offscreen,
    _only: MutexGuard<'static, ()>,
}

impl Deref for Studio {
    type Target = Offscreen;
    fn deref(&self) -> &Offscreen {
        &self.offscreen
    }
}

impl DerefMut for Studio {
    fn deref_mut(&mut self) -> &mut Offscreen {
        &mut self.offscreen
    }
}

fn open(format: TextureFormat, samples: u32) -> Option<Studio> {
    let only = ONE_CARD.lock().unwrap_or_else(PoisonError::into_inner);
    match Offscreen::with(SIZE, SIZE, format, samples) {
        Ok(offscreen) => Some(Studio {
            offscreen,
            _only: only,
        }),
        Err(ShotError::Gpu(error)) => {
            eprintln!("left out, no graphics card: {error}");
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// The picture is 2 m high.
fn camera() -> Camera {
    Camera::front(Vec3::new(0.0, 0.0, 10.0), 2.0 * 0.1_f32.atan(), SIZE, SIZE)
}

/// Draws and makes sure that wgpu had nothing to complain about.
fn shoot(o: &mut Offscreen, model: Option<&Model>, pose: Option<&Pose>, props: &[Prop]) -> Picture {
    let scope = o
        .card
        .device
        .push_error_scope(wgpu::ErrorFilter::Validation);
    if let Some(model) = model {
        o.renderer.upload(model);
    }
    let picture = o
        .shoot(&camera(), pose, props, &Lights::default())
        .expect("draws");
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "{error:?}");
    picture
}

fn check_premultiplied(p: &Picture) {
    for (i, c) in p.rgba.as_chunks::<4>().0.iter().enumerate() {
        assert!(c[..3].iter().all(|v| *v <= c[3]), "pixel {i}: {c:?}");
    }
    for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
        assert_eq!(p.pixel(x, y), [0; 4], "corner {x} {y}");
    }
}

/// Slightly turned squares, so that their edges cut through pixels.
fn square(material: usize, centre: Vec3, size: f32) -> Primitive {
    let (s, c) = 0.2_f32.sin_cos();
    let corner =
        |x: f32, y: f32| centre + Vec3::new(x * c - y * s, x * s + y * c, 0.0) * size * 0.5;
    Primitive {
        material,
        positions: vec![
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ],
        normals: vec![Vec3::Z; 4],
        uvs: vec![Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::X, Vec2::ZERO],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Primitive::default()
    }
}

fn model(primitives: Vec<Primitive>, materials: Vec<Material>) -> Model {
    let morphs = primitives.iter().map(|p| p.morphs.len()).max().unwrap_or(0);
    let mut out = Model {
        nodes: vec![Node {
            name: "body".into(),
            ..Node::default()
        }],
        instances: vec![MeshInstance {
            morph_names: vec!["m".into(); morphs],
            morph_weights: vec![0.0; morphs],
            ..MeshInstance::default()
        }],
        primitives,
        materials,
        ..Model::default()
    };
    // Left half visible, right half not (and bright red, which must not show).
    let rgba = (0..64 * 64)
        .flat_map(|i| {
            if i % 64 < 32 {
                [255; 4]
            } else {
                [255, 0, 0, 0]
            }
        })
        .collect();
    out.textures.push(Texture {
        width: 64,
        height: 64,
        rgba,
        repeat: false,
    });
    out
}

fn unlit(color: Vec4) -> Material {
    Material {
        base_color: color,
        unlit: true,
        ..Material::default()
    }
}

#[test]
fn edges_have_no_fringes() {
    for (format, samples) in [
        (TextureFormat::Rgba8Unorm, 4),
        (TextureFormat::Rgba8UnormSrgb, 4),
        (TextureFormat::Rgba8Unorm, 1),
    ] {
        let Some(mut o) = open(format, samples) else {
            return;
        };
        let m = model(vec![square(0, Vec3::ZERO, 1.0)], vec![unlit(Vec4::ONE)]);
        let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
        check_premultiplied(&p);
        assert_eq!(p.pixel(SIZE / 2, SIZE / 2), [255; 4]);
        let edge: Vec<[u8; 4]> = p
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .filter(|c| c[3] > 0 && c[3] < 255)
            .collect();
        assert_eq!(edge.is_empty(), samples == 1);
        for c in edge {
            // White stays white, however little of the pixel it covers.
            assert!(
                c[..3].iter().all(|v| v.abs_diff(c[3]) <= 2),
                "{format:?}: {c:?}"
            );
        }
    }
}

#[test]
fn colors_come_out_as_they_went_in() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    // Linear 0.2140 is sRGB 0.5; half transparent it is stored as 0.25.
    let color = Vec4::new(0.214, 0.214, 0.0, 1.0);
    let blend = Material {
        alpha: Alpha::Blend,
        depth_write: false,
        ..unlit(color.truncate().extend(0.5))
    };
    let m = model(
        vec![
            square(0, Vec3::X * -0.5, 0.6),
            square(1, Vec3::X * 0.5, 0.6),
        ],
        vec![unlit(color), blend],
    );
    let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
    check_premultiplied(&p);
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(
        near(p.pixel(SIZE / 4, SIZE / 2), [128, 128, 0, 255]),
        "{:?}",
        p.pixel(SIZE / 4, SIZE / 2)
    );
    assert!(
        near(p.pixel(SIZE * 3 / 4, SIZE / 2), [64, 64, 0, 128]),
        "{:?}",
        p.pixel(SIZE * 3 / 4, SIZE / 2)
    );
}

#[test]
fn holes_are_empty_and_sharp() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let mask = Material {
        alpha: Alpha::Mask,
        base_texture: Some(0),
        ..unlit(Vec4::ONE)
    };
    let m = model(vec![square(0, Vec3::ZERO, 1.0)], vec![mask]);
    let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
    check_premultiplied(&p);
    assert_eq!(p.pixel(SIZE / 2 - 12, SIZE / 2), [255; 4]);
    assert_eq!(p.pixel(SIZE / 2 + 12, SIZE / 2), [0; 4]);
    let clean = |c: &[u8; 4]| c[..3].iter().all(|v| v.abs_diff(c[3]) <= 3);
    assert!(
        p.rgba.as_chunks::<4>().0.iter().all(clean),
        "the invisible red shows"
    );
}

#[test]
fn every_kind_of_surface_draws() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let mut materials = Vec::new();
    let mut primitives = Vec::new();
    for i in 0..32_u8 {
        let on = |bit: u8| i & (1 << bit) != 0;
        let toon = Toon {
            shade_color: Vec3::splat(0.4),
            matcap: Vec3::ONE,
            matcap_texture: Some(0),
            rim_color: Vec3::ONE,
            outline: if on(0) {
                OutlineMode::World
            } else {
                OutlineMode::Screen
            },
            outline_width: 0.02,
            outline_texture: Some(0),
            ..Toon::default()
        };
        materials.push(Material {
            alpha: [Alpha::Opaque, Alpha::Mask, Alpha::Blend, Alpha::Blend]
                [usize::from(i >> 1 & 3)],
            depth_write: on(1),
            double_sided: on(3),
            toon: on(4).then_some(toon),
            base_texture: Some(0),
            normal_texture: Some(0),
            // Far brighter than white.
            emissive: Vec3::splat(5.0),
            metallic: 0.5,
            roughness: 0.3,
            ..Material::default()
        });
        let at = Vec3::new(f32::from(i % 6) - 2.5, f32::from(i / 6) - 2.5, 0.0) * 0.28;
        primitives.push(square(usize::from(i), at, 0.2));
    }
    let m = model(primitives, materials);
    let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
    check_premultiplied(&p);
    assert!(p.rgba.contains(&255));
}

#[test]
fn a_morph_changes_the_picture_and_goes_back() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let mut part = square(0, Vec3::ZERO, 0.6);
    part.morphs.push(Morph {
        vertices: vec![2],
        positions: vec![Vec3::new(0.3, 0.3, 0.0)],
        normals: vec![Vec3::ZERO],
    });
    let m = model(vec![part], vec![unlit(Vec4::ONE)]);
    let mut pose = rest_pose(&m);
    let before = shoot(&mut o, Some(&m), Some(&pose), &[]);
    pose.morphs[0][0] = 1.0;
    let moved = shoot(&mut o, None, Some(&pose), &[]);
    assert_ne!(before, moved);
    pose.morphs[0][0] = 0.0;
    assert_eq!(before, shoot(&mut o, None, Some(&pose), &[]));
}

#[test]
fn skins_nodes_and_the_root_move_the_figure() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    for skinned in [false, true] {
        let mut m = model(vec![square(0, Vec3::ZERO, 0.4)], vec![unlit(Vec4::ONE)]);
        m.nodes.push(Node {
            parent: Some(0),
            rest: Trs {
                translation: Vec3::X * 0.5,
                ..Trs::default()
            },
            ..Node::default()
        });
        m.instances[0].node = 1;
        if skinned {
            // The inverse bind matrix takes the bone's place away again.
            let bind = glam::Mat4::from_translation(Vec3::X * -0.5);
            m.skins.push(Skin {
                joints: vec![0, 1],
                inverse_binds: vec![glam::Mat4::IDENTITY, bind],
            });
            m.instances[0].skin = Some(0);
            m.primitives[0].joints = vec![[1, 0, 0, 0]; 4];
            m.primitives[0].weights = vec![Vec4::X; 4];
        }
        let mut pose = rest_pose(&m);
        let full = |p: &Picture, x: f32| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let px = ((x + 1.0) * 0.5 * SIZE as f32) as u32;
            p.pixel(px, SIZE / 2)[3] == 255
        };
        let p = shoot(&mut o, Some(&m), Some(&pose), &[]);
        assert_eq!((full(&p, 0.0), full(&p, 0.5)), (skinned, !skinned));
        pose.globals[1].translation.x -= 0.5;
        pose.root = Affine3A::from_translation(Vec3::X * 0.5);
        let p = shoot(&mut o, None, Some(&pose), &[]);
        assert_eq!((full(&p, 0.0), full(&p, 0.5)), (skinned, !skinned));
    }
}

#[test]
fn outlines_have_the_width_they_ask_for() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    // A box, so that there is a back side to be seen around the front.
    let mut corners = Primitive::default();
    for i in 0..8_u8 {
        let sign = |bit: u8| if i & (1 << bit) != 0 { 1.0 } else { -1.0 };
        let at = Vec3::new(sign(0), sign(1), sign(2) * 0.1);
        corners.positions.push(at * 0.3);
        corners.normals.push(at.normalize());
        corners.uvs.push(Vec2::ZERO);
    }
    corners.indices = vec![
        4, 5, 7, 4, 7, 6, 1, 0, 2, 1, 2, 3, 0, 4, 6, 0, 6, 2, 5, 1, 3, 5, 3, 7, 6, 7, 3, 6, 3, 2,
        0, 1, 5, 0, 5, 4,
    ];
    let widest = |p: &Picture| (0..SIZE).filter(|x| p.pixel(*x, SIZE / 2)[3] > 127).count();
    for (mode, width) in [
        (OutlineMode::None, 0.0),
        (OutlineMode::World, 0.1),
        (OutlineMode::Screen, 0.05),
    ] {
        let toon = Toon {
            outline: mode,
            outline_width: width,
            ..Toon::default()
        };
        let m = model(
            vec![corners.clone()],
            vec![Material {
                toon: Some(toon),
                ..Material::default()
            }],
        );
        let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
        check_premultiplied(&p);
        let left = p.pixel(SIZE / 2 - 22, SIZE / 2);
        if mode == OutlineMode::None {
            assert!((37..=41).contains(&widest(&p)), "{}", widest(&p));
            assert_eq!(left, [0; 4]);
        } else {
            // Diagonal normals: 0.1 m or 5% of 128 px, times 0.7 to each side.
            assert!((45..=51).contains(&widest(&p)), "{mode:?} {}", widest(&p));
            assert_eq!(left, [0, 0, 0, 255], "the outline is black");
        }
    }
}

#[test]
fn props_are_drawn_without_a_figure() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let empty = shoot(&mut o, None, None, &[]);
    assert!(empty.rgba.iter().all(|v| *v == 0));
    let at = |shape, x: f32, alpha| Prop {
        shape,
        transform: Affine3A::from_scale_rotation_translation(
            Vec3::splat(0.4),
            glam::Quat::IDENTITY,
            Vec3::X * x,
        ),
        color: [0.9, 0.5, 0.1, alpha],
    };
    let points = vec![Vec3::new(-0.8, 0.6, 0.0), Vec3::new(0.8, 0.6, 0.0)];
    let props = [
        at(PropShape::Sphere, -0.6, 1.0),
        at(PropShape::Cylinder, 0.0, 0.5),
        at(PropShape::Cube, 0.6, 1.0),
        at(
            PropShape::Tube {
                points,
                radius: 0.05,
            },
            0.0,
            1.0,
        ),
    ];
    let p = shoot(&mut o, None, None, &props);
    check_premultiplied(&p);
    assert_eq!(p.pixel(26, 64)[3], 255);
    assert_eq!(p.pixel(64, 64)[3], 128);
    assert_eq!(p.pixel(102, 64)[3], 255);
    assert_eq!(p.pixel(64, 26)[3], 255);
}

#[test]
fn wrong_input_does_no_harm() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let mut broken = square(7, Vec3::ZERO, 0.5);
    let mut odd = square(0, Vec3::ZERO, 0.5);
    odd.joints = vec![[900; 4]; 4];
    odd.indices.push(77);
    broken.instance = 3;
    let mut m = model(
        vec![broken, odd],
        vec![Material {
            base_texture: Some(42),
            ..unlit(Vec4::ONE)
        }],
    );
    m.textures[0].rgba.truncate(5);
    let p = shoot(&mut o, Some(&m), Some(&Pose::default()), &[]);
    assert!(
        p.rgba.iter().all(|v| *v == 0),
        "a pose of another model is not drawn"
    );
    let p = shoot(&mut o, None, Some(&rest_pose(&m)), &[]);
    assert_eq!(p.pixel(SIZE / 2, SIZE / 2), [255; 4]);
    shoot(&mut o, Some(&Model::default()), Some(&Pose::default()), &[]);
    o.resize(0, 0);
    shoot(&mut o, None, None, &[]);
}

/// Red, green, blue and white: top left, top right, bottom left, bottom right.
fn four_colors() -> Texture {
    let rgba = (0..64 * 64)
        .flat_map(|i| match (i % 64 < 32, i / 64 < 32) {
            (true, true) => [255, 0, 0, 255],
            (false, true) => [0, 255, 0, 255],
            (true, false) => [0, 0, 255, 255],
            (false, false) => [255; 4],
        })
        .collect();
    Texture {
        width: 64,
        height: 64,
        rgba,
        repeat: true,
    }
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255; 4];

/// The colors in the four quarters of the square.
fn quarters(p: &Picture) -> [[u8; 4]; 4] {
    let (a, b) = (SIZE / 2 - 12, SIZE / 2 + 12);
    [(a, a), (b, a), (a, b), (b, b)].map(|(x, y)| p.pixel(x, y))
}

#[test]
fn pictures_are_placed_and_move() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let mut m = model(
        vec![square(0, Vec3::ZERO, 1.0)],
        vec![Material {
            base_texture: Some(1),
            ..unlit(Vec4::ONE)
        }],
    );
    m.textures.push(four_colors());
    let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
    assert_eq!(quarters(&p), [RED, GREEN, BLUE, WHITE]);

    // Fixed in the file: half a picture to the side.
    m.materials[0].uv[Map::Base as usize].offset = Vec2::new(0.5, 0.0);
    let p = shoot(&mut o, Some(&m), Some(&rest_pose(&m)), &[]);
    assert_eq!(quarters(&p), [GREEN, RED, WHITE, BLUE]);
    m.materials[0].uv[Map::Base as usize].offset = Vec2::ZERO;

    // By time: a quarter turn of the coordinates to the left turns the
    // picture to the right.
    m.materials[0].uv_animation = Some(UvAnimation::default());
    let mut pose = rest_pose(&m);
    pose.materials = vec![m.materials[0].at_rest()];
    pose.materials[0].turn = std::f32::consts::FRAC_PI_2;
    let turned = shoot(&mut o, Some(&m), Some(&pose), &[]);
    assert_eq!(quarters(&turned), [BLUE, RED, WHITE, GREEN]);
    pose.materials[0].turn = 0.0;
    pose.materials[0].scroll = Vec2::new(0.0, 0.5);
    let p = shoot(&mut o, None, Some(&pose), &[]);
    assert_eq!(quarters(&p), [BLUE, WHITE, RED, GREEN]);

    // The mask has red everywhere on top, blue nowhere there.
    m.materials[0].uv_animation = Some(UvAnimation {
        mask: Some(2),
        mask_in_red: true,
        ..UvAnimation::default()
    });
    m.textures.push(Texture {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 255],
        repeat: true,
    });
    let p = shoot(&mut o, Some(&m), Some(&pose), &[]);
    assert_eq!(quarters(&p), [BLUE, WHITE, RED, GREEN]);
    m.materials[0].uv_animation = Some(UvAnimation {
        mask: Some(2),
        ..UvAnimation::default()
    });
    let p = shoot(&mut o, Some(&m), Some(&pose), &[]);
    assert_eq!(quarters(&p), [RED, GREEN, BLUE, WHITE], "held by the mask");
}

#[test]
fn faces_change_materials_and_give_them_back() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 4) else {
        return;
    };
    let mut m = model(
        vec![square(0, Vec3::ZERO, 1.0)],
        vec![Material {
            base_texture: Some(1),
            alpha: Alpha::Mask,
            ..unlit(Vec4::ONE)
        }],
    );
    // Right half of the first picture is a hole, which must move along.
    m.materials[0].base_texture = Some(0);
    m.expressions.insert(
        "happy".into(),
        nudgeling_figure::model::Expression {
            uvs: vec![UvBind {
                material: 0,
                offset: Vec2::new(-0.5, 0.0),
                scale: Vec2::ONE,
            }],
            ..Default::default()
        },
    );
    m.textures[0].repeat = true;
    let rest = rest_pose(&m);
    let before = shoot(&mut o, Some(&m), Some(&rest), &[]);
    assert_eq!(quarters(&before), [WHITE, [0; 4], WHITE, [0; 4]]);
    let mut happy = rest.clone();
    nudgeling_figure::wear(&m, &[("happy", 1.0)], &mut happy);
    let p = shoot(&mut o, None, Some(&happy), &[]);
    assert_eq!(quarters(&p), [[0; 4], WHITE, [0; 4], WHITE]);
    happy.materials[0] = m.materials[0].at_rest();
    happy.materials[0].colors[ColorSlot::Base as usize] = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let p = shoot(&mut o, None, Some(&happy), &[]);
    assert_eq!(quarters(&p), [RED, [0; 4], RED, [0; 4]]);
    assert_eq!(before, shoot(&mut o, None, Some(&rest), &[]));
}

#[test]
fn leaves_out_what_is_taken_off() {
    let Some(mut o) = open(TextureFormat::Rgba8Unorm, 1) else {
        return;
    };
    let color = |color| Material {
        base_color: color,
        unlit: true,
        ..Material::default()
    };
    let mut night = square(1, Vec3::ZERO, 1.0);
    night.looks = vec![1];
    let model = model(
        vec![square(0, Vec3::ZERO, 1.0), night],
        vec![
            color(Vec4::new(1.0, 0.0, 0.0, 1.0)),
            color(Vec4::new(0.0, 1.0, 0.0, 1.0)),
        ],
    );
    let mut pose = rest_pose(&model);
    let middle = |p: &Picture| p.pixel(SIZE / 2, SIZE / 2);
    let red = middle(&shoot(&mut o, Some(&model), Some(&pose), &[]));
    assert!(red[0] > 200 && red[1] < 50, "the look of the file: {red:?}");
    pose.hidden = vec![true, false];
    let green = middle(&shoot(&mut o, None, Some(&pose), &[]));
    assert!(green[1] > 200 && green[0] < 50, "{green:?}");
    pose.hidden = vec![true, true];
    assert_eq!(middle(&shoot(&mut o, None, Some(&pose), &[])), [0; 4]);
}
