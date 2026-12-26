//! Small enamel badges on the outside of the laptop. Positions are in
//! thousandths of a body height, relative to the middle of the lid.
use super::{Body, CASE, Prop, PropShape, part};
use glam::{Affine3A, Quat, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

const WHITE: [f32; 4] = [0.96, 0.98, 1., 1.];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Badge {
    #[default]
    Doll,
    Pear,
    Capybara,
}

pub(super) const ALL: [Badge; 3] = [Badge::Doll, Badge::Pear, Badge::Capybara];

pub(super) fn attach(body: &Body, lid: Affine3A, badge: Badge, props: &mut Vec<Prop>) {
    let frame = lid * part(Vec3::splat(0.001), Quat::IDENTITY, vec3(0., 0.071, 0.006));
    let mut oval = |x, y, z, w, h, angle, color| {
        let turn = Quat::from_rotation_z(angle) * Quat::from_rotation_x(FRAC_PI_2);
        props.push(body.prop(
            PropShape::Cylinder,
            frame * part(vec3(w, 0.6, h), turn, vec3(x, y, z)),
            color,
        ));
    };
    match badge {
        Badge::Pear => {
            // Broad base, tapering neck and a single bite out of the flank.
            oval(0., -12., 0., 70., 62., 0., WHITE);
            oval(-2., 6., 0.2, 46., 64., -0.14, WHITE);
            oval(11., 45., 0., 31., 13., 0.62, WHITE);
            oval(34., 0., 1., 33., 33., 0., CASE);
        }
        Badge::Capybara => {
            // Capybara in profile, with a tangerine balanced on its head.
            let fur = [0.88, 0.59, 0.32, 1.];
            let dark = [0.24, 0.12, 0.105, 1.];
            oval(-10., -7., 0., 74., 65., 0., fur);
            oval(11., -10., 0.3, 71., 52., -0.18, fur);
            oval(-31., 18., 0.6, 19., 23., 0.52, fur);
            oval(-31., 18., 1.2, 10., 13., 0.52, dark);
            oval(29., -13., 1., 38., 38., 0., [0.53, 0.29, 0.19, 1.]);
            oval(39., -6., 1.7, 14., 10., 0., dark);
            oval(1., 0., 1.4, 11., 8., 0., dark);
            oval(-4., 37., 1., 32., 28., 0., [1., 0.44, 0.06, 1.]);
            oval(5., 51., 1.7, 18., 8., 0.32, [0.52, 0.85, 0.35, 1.]);
        }
        Badge::Doll => {
            let mut stroke = |points: Vec<(f32, f32)>, radius: f32| {
                let points = points
                    .into_iter()
                    .map(|(x, y)| frame.transform_point3(vec3(x, y, 2.)));
                props.push(body.tube(
                    points,
                    radius * frame.transform_vector3(Vec3::X).length(),
                    WHITE,
                ));
            };
            let ring = |r: f32| {
                (0..=48u8)
                    .map(|n| {
                        let a = f32::from(n) * TAU / 48.;
                        (a.cos() * r, a.sin() * r)
                    })
                    .collect()
            };
            stroke(ring(52.), 2.7);
            stroke(
                vec![
                    (-38., -12.),
                    (-38., 12.),
                    (-30., 12.),
                    (-23., 6.),
                    (-23., -6.),
                    (-30., -12.),
                    (-38., -12.),
                ],
                3.,
            );
            stroke(
                vec![(-16., -6.), (-10., 12.), (0., 7.), (-6., -11.), (-16., -6.)],
                3.,
            );
            for x in [7., 26.] {
                stroke(vec![(x, 13.), (x, -11.), (x + 13., -11.)], 3.);
            }
        }
    }
}
