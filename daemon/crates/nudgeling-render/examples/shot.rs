//! Renders a figure at rest into a PNG, without a window:
//! `shot <model> <out.png> [--size WxH] [--yaw deg] [--face] [--morph name=weight]
//! [--time seconds] [--background r,g,b] [--props] [--wear accessory] [--blush 0..1] [--dress id=0|1] [--no-outline] [--bench frames]`

use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::{Affine3A, Mat4, Quat, Vec3};
use nudgeling_figure::rig::{Pose, Prop, PropShape, Rig as _};
use nudgeling_figure::{Avatar, HumanBone, Model};
use nudgeling_render::offscreen::{Offscreen, rest_pose};
use nudgeling_render::{Camera, Lights};

type Failure = Box<dyn std::error::Error>;

#[derive(Default)]
struct Options {
    files: Vec<PathBuf>,
    size: Option<(u32, u32)>,
    yaw: f32,
    face: bool,
    time: f32,
    morphs: Vec<(String, f32)>,
    background: Option<[u8; 3]>,
    props: bool,
    wears: String,
    blush: f32,
    /// See `inspect`.
    dress: std::collections::BTreeMap<String, bool>,
    no_outline: bool,
    bench: u32,
}

fn main() -> Result<(), Failure> {
    let options = parse(std::env::args().skip(1))?;
    let [input, output] = options.files.as_slice() else {
        return Err("usage: shot <model> <out.png> [options]".into());
    };
    let (width, height) = options.size.unwrap_or((500, 700));
    let mut model = nudgeling_figure::load_file(input)?;
    if options.no_outline {
        for toon in model.materials.iter_mut().filter_map(|m| m.toon.as_mut()) {
            toon.outline = nudgeling_figure::model::OutlineMode::None;
        }
    }
    let mut pose = rest_pose(&model);
    wear(&model, &mut pose, &options.morphs)?;
    for (state, m) in pose.materials.iter_mut().zip(&model.materials) {
        if let Some(moves) = m.uv_animation {
            state.scroll = moves.scroll * options.time;
            state.turn = moves.rotation * options.time;
        }
    }
    pose.root = Affine3A::from_quat(Quat::from_rotation_y(options.yaw.to_radians()));

    let mut props = if options.props {
        sample_props()
    } else {
        Vec::new()
    };
    let mut eyes = None;
    if !options.wears.is_empty() || options.blush > 0.0 || !options.dress.is_empty() {
        // Stands as it does on the desktop, not in the pose of the file.
        let mut avatar = Avatar::new(nudgeling_figure::load_file(input)?)?;
        avatar.set_accessory(&options.wears);
        avatar.dress(&options.dress);
        avatar.set_expression("blush", options.blush);
        avatar.update(1.0 / 60.0);
        let root = pose.root;
        eyes = Some(root.transform_point3(avatar.eye_position()));
        pose = avatar.pose().clone();
        props.extend(avatar.props().into_iter().map(|prop| turned(prop, root)));
        pose.root = root * pose.root;
        if let Some(blush) = &mut pose.blush {
            blush.into *= root.inverse();
        }
    }

    let (low, high) = extent(&model, &pose);
    let (centre, span) = if let Some(eyes) = eyes.filter(|_| options.face) {
        (eyes, 0.26)
    } else if options.face {
        let head = model.bone(HumanBone::Head).ok_or("the model has no head")?;
        let neck = pose.globals[head].translation.y;
        (Vec3::Y * (neck + high) * 0.5, (high - neck) * 1.25)
    } else {
        (Vec3::Y * (low + high) * 0.5, (high - low) * 1.08)
    };
    let fov = 30_f32.to_radians();
    let distance = span * 0.5 / (fov * 0.5).tan();
    let camera = Camera::front(centre + Vec3::Z * distance, fov, width, height);
    let mut shot = Offscreen::new(width, height)?;
    let started = Instant::now();
    shot.renderer.upload(&model);
    shot.wait()?;
    println!(
        "{} on {}, upload {:?}",
        input.display(),
        shot.card.adapter.get_info().name,
        started.elapsed()
    );
    let picture = shot.shoot(&camera, Some(&pose), &props, &Lights::default())?;
    save(&picture, options.background, output)?;
    if options.bench > 0 {
        let started = Instant::now();
        for i in 0..options.bench {
            // Moves, so that the matrices are uploaded each time.
            #[allow(clippy::cast_precision_loss)]
            let turn = Quat::from_rotation_y((options.yaw + i as f32 * 0.01).to_radians());
            pose.root = Affine3A::from_quat(turn);
            shot.draw(&camera, Some(&pose), &props, &Lights::default());
        }
        let processor = started.elapsed() / options.bench;
        shot.wait()?;
        println!(
            "{:?} per frame, of it the processor {processor:?}",
            started.elapsed() / options.bench
        );
    }
    Ok(())
}

fn save(
    picture: &nudgeling_render::offscreen::Picture,
    background: Option<[u8; 3]>,
    to: &Path,
) -> Result<(), Failure> {
    match background {
        Some(color) => picture.over(color).save(to)?,
        None => picture.save(to)?,
    }
    Ok(())
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, Failure> {
    let mut o = Options::default();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                o.size = Some((w.parse()?, h.parse()?));
            }
            "--yaw" => o.yaw = value()?.parse()?,
            "--time" => o.time = value()?.parse()?,
            "--face" => o.face = true,
            "--props" => o.props = true,
            "--blush" => o.blush = value()?.parse()?,
            "--wear" => o.wears = value()?,
            "--dress" => {
                let v = value()?;
                let (id, on) = v.rsplit_once('=').ok_or("--dress id=0|1")?;
                o.dress.insert(id.to_owned(), on == "1");
            }
            "--no-outline" => o.no_outline = true,
            "--bench" => o.bench = value()?.parse()?,
            "--morph" => {
                let v = value()?;
                let (name, weight) = v.split_once('=').ok_or("--morph name=weight")?;
                o.morphs.push((name.to_owned(), weight.parse()?));
            }
            "--background" => {
                let v: Vec<u8> = value()?
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()?;
                o.background = Some(v.try_into().map_err(|_| "--background r,g,b")?);
            }
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}").into()),
            _ => o.files.push(arg.into()),
        }
    }
    Ok(o)
}

/// Expressions first, then single morph targets on top.
fn wear(model: &Model, pose: &mut Pose, wanted: &[(String, f32)]) -> Result<(), Failure> {
    let (faces, morphs): (Vec<_>, Vec<_>) = wanted
        .iter()
        .map(|(n, w)| (n.as_str(), *w))
        .partition(|(n, _)| model.expressions.contains_key(*n));
    nudgeling_figure::wear(model, &faces, pose);
    for (name, weight) in morphs {
        let mut found = false;
        for (instance, weights) in model.instances.iter().zip(&mut pose.morphs) {
            for (_, w) in instance
                .morph_names
                .iter()
                .zip(weights)
                .filter(|(n, _)| *n == name)
            {
                *w = weight;
                found = true;
            }
        }
        if !found {
            return Err(format!(
                "no expression and no morph target {name:?}; there are {:?}",
                model.expressions.keys()
            )
            .into());
        }
    }
    Ok(())
}

/// Lowest and highest point of the figure.
fn extent(model: &Model, pose: &Pose) -> (f32, f32) {
    let mut range = (f32::MAX, f32::MIN);
    for p in &model.primitives {
        let instance = &model.instances[p.instance];
        for i in &p.indices {
            let i = *i as usize;
            let matrix = match (instance.skin, p.joints.get(i)) {
                (Some(skin), Some(joints)) => {
                    let skin = &model.skins[skin];
                    (0..4)
                        .map(|k| (usize::from(joints[k]), p.weights[i][k]))
                        .fold(Mat4::ZERO, |m, (j, w)| {
                            m + Mat4::from(pose.globals[skin.joints[j]]) * skin.inverse_binds[j] * w
                        })
                }
                _ => pose.globals[instance.node].into(),
            };
            let y = matrix.transform_point3(p.positions[i]).y;
            range = (range.0.min(y), range.1.max(y));
        }
    }
    range
}

/// The prop after the whole figure was turned.
fn turned(mut prop: Prop, by: Affine3A) -> Prop {
    if let PropShape::Tube { points, .. } = &mut prop.shape {
        for point in points {
            *point = by.transform_point3(*point);
        }
    }
    prop.transform = by * prop.transform;
    prop
}

fn sample_props() -> Vec<Prop> {
    let at = |shape, scale: Vec3, x, y, color| Prop {
        shape,
        transform: Affine3A::from_scale_rotation_translation(
            scale,
            Quat::from_rotation_x(0.4),
            Vec3::new(x, y, 0.3),
        ),
        color,
    };
    let rope = (0..20_u8)
        .map(|i| f32::from(i) / 19.0)
        .map(|t| Vec3::new(t - 0.5, 0.6 + (t * 9.0).sin() * 0.05, 0.35));
    vec![
        at(
            PropShape::Sphere,
            Vec3::splat(0.2),
            -0.35,
            1.0,
            [0.9, 0.3, 0.3, 1.0],
        ),
        at(
            PropShape::Cylinder,
            Vec3::new(0.1, 0.25, 0.1),
            0.35,
            1.0,
            [0.6, 0.4, 0.2, 1.0],
        ),
        at(
            PropShape::Cube,
            Vec3::splat(0.15),
            0.35,
            0.3,
            [0.3, 0.5, 0.9, 1.0],
        ),
        at(
            PropShape::Sphere,
            Vec3::splat(0.25),
            -0.2,
            0.3,
            [0.3, 0.9, 0.5, 0.5],
        ),
        at(
            PropShape::Tube {
                points: rope.collect(),
                radius: 0.012,
            },
            Vec3::ONE,
            0.0,
            0.0,
            [0.8, 0.7, 0.5, 1.0],
        ),
    ]
}
