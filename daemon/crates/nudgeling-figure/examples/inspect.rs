//! Says what a figure file holds and what is missing:
//! `cargo run -p nudgeling-figure --example inspect -- figure.glb`

use nudgeling_figure::HumanBone;
use nudgeling_figure::rig::Rig as _;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let model = nudgeling_figure::load_file(path.as_ref())?;
        let globals = model.rest_globals();
        println!("{path}");
        let points: usize = model.primitives.iter().map(|p| p.positions.len()).sum();
        println!(
            "  {} surfaces, {points} points, {} materials, {} textures",
            model.primitives.len(),
            model.materials.len(),
            model.textures.len()
        );
        for bone in [
            HumanBone::Hips,
            HumanBone::Head,
            HumanBone::LeftHand,
            HumanBone::LeftFoot,
        ] {
            match model.bone(bone) {
                Some(node) => println!(
                    "  {:<12} {:<20} {:.3}",
                    bone.name(),
                    model.nodes[node].name,
                    globals[node].translation
                ),
                None => println!("  {:<12} MISSING", bone.name()),
            }
        }
        let missing: Vec<_> = HumanBone::ALL
            .iter()
            .filter(|b| model.bone(**b).is_none())
            .map(|b| b.name())
            .collect();
        println!("  without bones for: {missing:?}");
        println!(
            "  faces: {:?}",
            model
                .expressions
                .iter()
                .filter(|(_, b)| !b.is_empty())
                .map(|(n, _)| n)
                .collect::<Vec<_>>()
        );
        println!("  gaze: {:?}", model.look);
        match nudgeling_figure::Avatar::new(model.clone()) {
            Ok(avatar) => {
                for g in avatar.wardrobe() {
                    println!("  wardrobe: {:?} {g:?}", g.id);
                }
            }
            Err(err) => println!("  {err}"),
        }
        for (name, e) in &model.expressions {
            let rules = (e.is_binary, e.blink, e.look, e.mouth);
            if !e.colors.is_empty() || !e.uvs.is_empty() || rules != Default::default() {
                println!(
                    "  {name}: colors {:?}, pictures {:?}, binary and rules {rules:?}",
                    e.colors, e.uvs
                );
            }
        }
        for m in model.materials.iter().filter(|m| m.uv_animation.is_some()) {
            println!("  {} moves: {:?}", m.name, m.uv_animation);
        }
        for c in model.collider_groups.iter().flatten() {
            println!(
                "  collider {:<20} {:.3} radius {:.3}",
                model.nodes[c.node].name,
                globals[c.node].transform_point3(c.offset),
                c.radius
            );
        }
        for s in &model.springs {
            let Some((first, last)) = s.joints.first().zip(s.joints.last()) else {
                continue;
            };
            println!(
                "  spring {:<18} {} joints to {:<18} stiffness {:.2} drag {:.2} gravity {:.2} radius {:.3}",
                model.nodes[first.node].name,
                s.joints.len(),
                model.nodes[last.node].name,
                first.stiffness,
                first.drag,
                first.gravity_power,
                first.hit_radius
            );
        }
        println!(
            "  toon materials: {}, constraints: {}",
            model.materials.iter().filter(|m| m.toon.is_some()).count(),
            model.constraints.len()
        );
    }
    Ok(())
}
