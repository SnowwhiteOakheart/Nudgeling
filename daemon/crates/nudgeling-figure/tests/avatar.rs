//! Moves every figure at hand and looks where its bones go.

mod common;

use std::collections::BTreeMap;

use common::avatars;
use glam::Vec3;
use nudgeling_figure::dancing;
use nudgeling_figure::rig::{Aabb, BodyState, Grip, Rig};
use nudgeling_figure::talking::{Beat, Stroke, Talk};
use nudgeling_figure::{Avatar, Gesture, HumanBone as B, Joint};

const FRAME: f32 = 1.0 / 60.0;
/// After this it has passed over to a pose that was given at once.
const PASSED_S: f32 = 0.35;

fn run(avatar: &mut Avatar, seconds: f32) {
    let mut left = seconds;
    while left > 0.0 {
        avatar.update(FRAME);
        left -= FRAME;
    }
}

fn at(avatar: &Avatar, bone: B) -> Vec3 {
    avatar.bone_position(bone).expect("bone")
}

fn finite(avatar: &Avatar) -> bool {
    let pose = avatar.pose();
    pose.root.is_finite()
        && pose.globals.iter().all(|g| g.is_finite())
        && pose
            .morphs
            .iter()
            .flatten()
            .all(|w| (0.0..=1.0).contains(w))
}

/// Height of the lower ankle above where it is while standing.
fn feet(avatar: &Avatar) -> f32 {
    let rest = avatar.model().rest_globals();
    [B::LeftFoot, B::RightFoot, B::LeftToes, B::RightToes]
        .into_iter()
        .filter_map(|b| Some(at(avatar, b).y - rest[avatar.model().bone(b)?].translation.y))
        .fold(f32::INFINITY, f32::min)
}

/// Runs a gesture for its whole length; calls `look` after every frame.
fn gesture(avatar: &mut Avatar, gesture: Gesture, mut look: impl FnMut(&Avatar, f32)) {
    let mut t = 0.0;
    while t < gesture.duration() {
        avatar.set_gesture(gesture.name(), t);
        avatar.update(FRAME);
        look(avatar, t);
        t += FRAME;
    }
    avatar.set_gesture("", 0.0);
}

#[test]
fn stands_upright_with_its_feet_on_the_floor() {
    for (name, mut avatar) in avatars() {
        run(&mut avatar, 1.0);
        let h = avatar.height();
        assert!((0.9..2.2).contains(&h), "{name}: {h} m high");
        for _ in 0..300 {
            avatar.update(FRAME);
            assert!(
                feet(&avatar).abs() < 0.01,
                "{name}: feet at {}",
                feet(&avatar)
            );
        }
        assert!(at(&avatar, B::Head).y > 0.8 * h, "{name}: upright");
        // Arms hang down, each on its own side.
        for (hand, side) in [(B::LeftHand, 1.0), (B::RightHand, -1.0)] {
            let hand = at(&avatar, hand);
            assert!(
                hand.y < 0.7 * h && hand.x * side > 0.05 * h && hand.x.abs() < 0.3 * h,
                "{name}: hand at {hand}"
            );
        }
        assert!(
            at(&avatar, B::LeftFoot).distance(at(&avatar, B::RightFoot)) < 0.3 * h,
            "{name}: stands calmly"
        );
        assert!(
            at(&avatar, B::LeftToes).z > at(&avatar, B::LeftFoot).z,
            "{name}: faces the user"
        );
    }
}

#[test]
fn hands_and_feet_reach_what_they_are_told() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        let here = Vec3::new(1.0, 0.3, 0.1);
        avatar.set_position(here);
        for (facing, state) in [
            (0.0, BodyState::Idle),
            (1.0, BodyState::Strain),
            (-1.0, BodyState::Climb),
        ] {
            avatar.set_facing(facing);
            avatar.set_body_state(state);
            avatar.set_hand_targets(Vec3::ZERO, Vec3::ZERO, 0.0);
            run(&mut avatar, 2.0);
            let forward = Vec3::new(facing, 0.0, 1.0 - facing.abs());
            let left = Vec3::Y.cross(forward);
            let reach =
                |side: f32| (forward * 0.17 + left * side * 0.09 + Vec3::Y * 0.72) * h + here;
            avatar.set_hand_targets(reach(1.0), reach(-1.0), 1.0);
            run(&mut avatar, 0.5);
            // The feet are put on the floor after the arms, as in the original.
            for (hand, side) in [(B::LeftHand, 1.0), (B::RightHand, -1.0)] {
                let off = at(&avatar, hand).distance(reach(side));
                assert!(off < 0.02, "{name}, {state:?}: {hand:?} is {off} m off");
            }
        }
        let step = |side: f32| here + Vec3::new(0.05 * h, 0.12 * h, -side * 0.06 * h);
        avatar.set_facing(1.0);
        avatar.set_body_state(BodyState::Climb);
        run(&mut avatar, 2.0);
        avatar.set_sole_targets(step(1.0), step(-1.0), 1.0);
        run(&mut avatar, PASSED_S);
        for (foot, side) in [(B::LeftFoot, 1.0), (B::RightFoot, -1.0)] {
            assert!(
                at(&avatar, foot).distance(step(side)) < 0.02,
                "{name}: {foot:?}"
            );
        }
    }
}

#[test]
fn a_hand_closes_around_a_handle_until_it_gets_a_new_target() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        let hold = Vec3::new(-0.09, 0.72, 0.17) * h;
        let turn = |avatar: &Avatar| avatar.hand_frame(false).to_scale_rotation_translation().1;
        avatar.set_hand_targets(hold, hold, 1.0);
        run(&mut avatar, 0.5);
        let open = turn(&avatar);
        avatar.set_hand_targets(hold, hold, 1.0);
        avatar.set_grip(
            false,
            Grip {
                fingers: Vec3::Z,
                palm: Vec3::X,
                weight: 1.0,
                curl: 1.0,
            },
        );
        run(&mut avatar, PASSED_S);
        assert!(turn(&avatar).angle_between(open) > 0.3, "{name}");
        avatar.set_hand_targets(hold, hold, 1.0);
        run(&mut avatar, PASSED_S);
        assert!(turn(&avatar).angle_between(open) < 0.1, "{name}");
    }
}

#[test]
fn looks_at_its_target() {
    for (name, mut avatar) in avatars() {
        avatar.set_mood("excited", 1.0);
        run(&mut avatar, 1.0);
        let head = avatar.model().bone(B::Head).expect("head");
        let face = |avatar: &Avatar| avatar.pose().globals[head].matrix3;
        let before = face(&avatar);
        let mut turned = Vec::new();
        for target in [
            Vec3::new(3.0, 1.3, 3.0),
            Vec3::new(-3.0, 1.3, 3.0),
            Vec3::new(0.0, -1.0, 2.0),
        ] {
            avatar.set_look_target(target, 1.0);
            avatar.update(0.0);
            let turn = glam::Mat3::from(face(&avatar) * before.inverse());
            turned.push(turn * Vec3::Z);
        }
        assert!(
            turned[0].x > 0.4 && turned[1].x < -0.4 && turned[2].y < -0.3,
            "{name}: {turned:?}"
        );
        avatar.set_look_target(Vec3::new(0.0, 1.0, -5.0), 1.0);
        run(&mut avatar, 0.1);
        assert!(finite(&avatar), "{name}: something behind it");
    }
}

#[test]
fn raises_the_arm_it_is_asked_for() {
    for (name, mut avatar) in avatars() {
        run(&mut avatar, 0.5);
        let mut highest = [f32::NEG_INFINITY; 2];
        gesture(&mut avatar, Gesture::RaiseLeftArm, |a, _| {
            let head = at(a, B::Head).y;
            highest[0] = highest[0].max(at(a, B::LeftHand).y - head);
            highest[1] = highest[1].max(at(a, B::RightHand).y - head);
        });
        // The top of the head is about 0.12 body heights above its bone.
        assert!(
            highest[0] > 0.12 * avatar.height(),
            "{name}: left hand {} above the head",
            highest[0]
        );
        assert!(highest[1] < -0.2, "{name}: the right one stays down");
    }
}

#[test]
fn stretches_both_arms_up_while_it_jumps_for_something() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        // The lower hand, while the arms should be up.
        let mut lowest = f32::INFINITY;
        gesture(&mut avatar, Gesture::JumpUp, |a, t| {
            if (0.45..0.7).contains(&(t % 1.05)) {
                let head = at(a, B::Head).y;
                for hand in [B::LeftHand, B::RightHand] {
                    lowest = lowest.min(at(a, hand).y - head);
                }
            }
        });
        // The top of the head is about 0.12 body heights above its bone.
        assert!(lowest > 0.12 * h, "{name}: a hand {lowest} above the head");
    }
}

/// Every other gesture from `first` on, so that the tests share the work.
fn gestures_give_sound_poses(state: BodyState, first: usize) {
    for (name, mut avatar) in avatars() {
        avatar.set_body_state(state);
        for kind in Gesture::ALL.iter().skip(first).step_by(2) {
            let h = avatar.height();
            gesture(&mut avatar, *kind, |a, t| {
                assert!(finite(a), "{name}: {kind:?} at {t}");
                // A cartwheel goes a way.
                let most = if kind.wheels_to() == 0.0 { 1.6 } else { 2.3 };
                for b in [B::LeftHand, B::RightHand, B::Head, B::LeftFoot] {
                    assert!(at(a, b).length() < most * h, "{name}: {kind:?} at {t}");
                }
            });
        }
    }
}

#[test]
fn every_gesture_gives_a_sound_pose_standing() {
    gestures_give_sound_poses(BodyState::Idle, 0);
}

#[test]
fn every_other_gesture_gives_a_sound_pose_standing() {
    gestures_give_sound_poses(BodyState::Idle, 1);
}

#[test]
fn every_gesture_gives_a_sound_pose_sitting() {
    gestures_give_sound_poses(BodyState::Sit, 0);
}

#[test]
fn every_other_gesture_gives_a_sound_pose_sitting() {
    gestures_give_sound_poses(BodyState::Sit, 1);
}

#[test]
fn reaches_the_hand_of_a_friend() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        for (side, how, up) in [
            (1.0, "fist_bump", 0.72),
            (-1.0, "fist_bump", 0.72),
            (1.0, "high_five", 0.95),
        ] {
            let meet = avatar.position() + Vec3::new(side * 0.2, up, 0.0) * h;
            avatar.set_facing(side);
            run(&mut avatar, 1.0);
            avatar.set_meeting(Some(meet));
            avatar.set_gesture(how, 1.1);
            run(&mut avatar, PASSED_S);
            let hand = at(&avatar, B::RightHand);
            let off = hand.distance(meet) / h;
            assert!(off < 0.08, "{name}: {how} to {side}, off by {off}");
            avatar.set_gesture("", 0.0);
        }
    }
}

#[test]
fn crouches_sits_and_stands_up_again() {
    for (name, mut avatar) in avatars() {
        run(&mut avatar, 1.0);
        let h = avatar.height();
        let standing = at(&avatar, B::Hips).y;
        avatar.set_crouch(1.0);
        run(&mut avatar, PASSED_S);
        assert!(
            at(&avatar, B::Hips).y < standing - 0.15 * h,
            "{name}: crouches"
        );
        assert!(
            feet(&avatar).abs() < 0.02,
            "{name}: with its feet on the floor, {}",
            feet(&avatar)
        );
        avatar.set_crouch(0.0);
        avatar.set_body_state(BodyState::Sit);
        run(&mut avatar, 2.0);
        let hips = at(&avatar, B::Hips).y;
        assert!(
            hips < standing - 0.12 * h,
            "{name}: sits, hips from {standing} to {hips}"
        );
        let seat = avatar.seat_height();
        assert!(
            (hips - seat - 0.05 * h).abs() < 0.03 * h,
            "{name}: hips at {hips}, seat at {seat}"
        );
        assert!(
            at(&avatar, B::LeftLowerLeg).z > at(&avatar, B::Hips).z + 0.1,
            "{name}: knees in front"
        );
        avatar.set_body_state(BodyState::Idle);
        run(&mut avatar, 1.0);
        assert!(
            (at(&avatar, B::Hips).y - standing).abs() < 0.03,
            "{name}: stands again"
        );
    }
}

#[test]
fn one_foot_after_the_other_is_the_higher_one() {
    for (name, mut avatar) in avatars() {
        let height = avatar.height();
        avatar.set_facing(1.0);
        avatar.set_body_state(BodyState::Walk);
        avatar.set_walk_speed(0.7 * height);
        run(&mut avatar, 2.0);
        // As `foley.rs` of the stage finds the steps.
        let (mut steps, mut is_left_up) = (0, None);
        for _ in 0..600 {
            avatar.update(FRAME);
            let [left, right] = avatar.feet().expect("feet");
            let higher = left.y - right.y;
            if higher.abs() > 0.012 * height {
                let before = is_left_up.replace(higher > 0.0);
                steps += u32::from(before.is_some_and(|b| b != (higher > 0.0)));
            }
        }
        assert!((12..=40).contains(&steps), "{name}: {steps} steps in 10 s");
    }
}

#[test]
fn feet_do_not_slide_while_it_walks() {
    for (name, mut avatar) in avatars() {
        let speed = 0.7 * avatar.height();
        avatar.set_facing(1.0);
        avatar.set_body_state(BodyState::Walk);
        avatar.set_walk_speed(speed);
        run(&mut avatar, 2.0);
        let mut x = 0.0;
        let mut slides = Vec::new();
        let mut last: Option<[Vec3; 2]> = None;
        for _ in 0..240 {
            x += speed * FRAME;
            avatar.set_position(Vec3::X * x);
            avatar.update(FRAME);
            let now = [at(&avatar, B::LeftFoot), at(&avatar, B::RightFoot)];
            if let Some(last) = last {
                let lower = usize::from(now[1].y < now[0].y);
                slides.push(((now[lower].x - last[lower].x) / FRAME).abs());
            }
            last = Some(now);
        }
        slides.sort_by(f32::total_cmp);
        let usual = slides[slides.len() / 2];
        assert!(
            usual < 0.35 * speed,
            "{name}: the foot on the floor slides at {usual} of {speed} m/s"
        );
    }
}

#[test]
fn turns_around_once_and_faces_the_user_again() {
    for (name, mut avatar) in avatars() {
        let mut back = false;
        gesture(&mut avatar, Gesture::TurnAround, |a, _| {
            back |= a.yaw().cos() < -0.9
        });
        assert!(back, "{name}: shows its back");
        run(&mut avatar, 0.1);
        assert!(avatar.yaw().cos() > 0.99, "{name}");
        avatar.set_gesture("turn_around", 0.9);
        avatar.update(FRAME);
        avatar.set_gesture("", 0.0);
        run(&mut avatar, 2.0);
        assert!(avatar.yaw().cos() > 0.99, "{name}: broken off");
    }
}

#[test]
fn hair_and_clothes_settle_and_survive_everything() {
    for (name, mut avatar) in avatars() {
        let swinging: Vec<usize> = avatar
            .model()
            .springs
            .iter()
            .flat_map(|s| s.joints.iter().skip(1).map(|j| j.node))
            .collect();
        assert!(!swinging.is_empty(), "{name}");
        let head = |a: &Avatar| a.pose().globals[a.model().bone(B::Head).expect("head")].inverse();
        let places = |a: &Avatar| -> Vec<Vec3> {
            let (root, head) = (a.pose().root, head(a));
            assert!(root.is_finite());
            swinging
                .iter()
                .map(|n| (head * a.pose().globals[*n]).translation.into())
                .collect()
        };
        // Freeze the body (tempo cannot be stopped, so compare with a second look).
        run(&mut avatar, 3.0);
        let calm = places(&avatar);
        for i in 0..120u8 {
            let x = (f32::from(i) * 0.2).sin() * 0.4;
            avatar.set_position(Vec3::new(x, 0.0, 0.0));
            avatar.update(FRAME);
        }
        let flung = places(&avatar);
        let most = calm
            .iter()
            .zip(&flung)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f32::max);
        assert!(
            most > 0.005,
            "{name}: moving the figure swings its hair ({most})"
        );
        avatar.set_position(Vec3::new(40.0, -3.0, 0.0));
        avatar.update(FRAME);
        avatar.update(9.0);
        avatar.update(0.0);
        avatar.update(1e-6);
        run(&mut avatar, 3.0);
        assert!(finite(&avatar), "{name}");
        let after = places(&avatar);
        let most = calm
            .iter()
            .zip(&after)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f32::max);
        assert!(
            // It may stand on the other leg now, which moves far feathers most.
            most < 0.15 * avatar.height(),
            "{name}: comes to rest again ({most})"
        );
    }
}

#[test]
fn falls_as_a_ragdoll_and_lies_on_the_floor() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        avatar.set_position(Vec3::Y * 1.0);
        run(&mut avatar, 0.5);
        let mut doll = avatar.make_ragdoll(Vec3::X).expect("a ragdoll");
        doll.floor_y = 0.0;
        assert!(
            doll.at(Joint::LHand).distance(at(&avatar, B::LeftHand)) < 1e-3,
            "{name}: starts as posed"
        );
        let step = |avatar: &mut Avatar, doll: &mut nudgeling_figure::Ragdoll| {
            doll.step(FRAME);
            avatar.set_position(doll.at(Joint::Hips) - Vec3::Y * avatar.hips_height());
            avatar.set_ragdoll(Some(doll), 1.0);
            avatar.update(FRAME);
        };
        for _ in 0..300 {
            step(&mut avatar, &mut doll);
            assert!(finite(&avatar), "{name}");
        }
        assert!(
            at(&avatar, B::Hips).y < 0.35 * h,
            "{name}: lies at {}",
            at(&avatar, B::Hips)
        );
        assert!(at(&avatar, B::Head).y < 0.6 * h, "{name}: its head too");
        let knees = [doll.knee(true), doll.knee(false)];
        let elbows = [doll.elbow(true), doll.elbow(false)];
        for (joint, bone, middle) in [
            (Joint::LHand, B::LeftHand, elbows[0]),
            (Joint::RHand, B::RightHand, elbows[1]),
            (Joint::LFoot, B::LeftFoot, knees[0]),
            (Joint::RFoot, B::RightFoot, knees[1]),
        ] {
            // Where the floor lifts a knee, the leg becomes longer than it was (as in the original).
            let most = if middle.y < 0.026 * h { 0.2 } else { 0.03 };
            let off = doll.at(joint).distance(at(&avatar, bone));
            assert!(
                off < most * h,
                "{name}: {bone:?} is {off} m from the ragdoll"
            );
        }
        avatar.set_ragdoll(None, 0.0);
        avatar.set_position(Vec3::ZERO);
        run(&mut avatar, 1.0);
        assert!(feet(&avatar).abs() < 0.01, "{name}: stands again");
    }
}

#[test]
fn hangs_from_the_grip_and_swings() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        avatar.set_body_state(BodyState::Held);
        run(&mut avatar, 1.0);
        let head = at(&avatar, B::Head);
        avatar.set_swing(0.5);
        avatar.update(FRAME);
        assert!(
            at(&avatar, B::LeftFoot).x > 0.2 * h,
            "{name}: feet to screen-right"
        );
        assert!(
            at(&avatar, B::Head).distance(head) < 0.1 * h,
            "{name}: the head stays"
        );
    }
}

fn holds(outer: &Aabb, p: Vec3, by: f32) -> bool {
    p.cmpge(outer.min - by).all() && p.cmple(outer.max + by).all()
}

#[test]
fn its_outline_covers_it() {
    for (name, mut avatar) in avatars() {
        avatar.set_position(Vec3::new(2.0, 0.0, 0.0));
        gesture(&mut avatar, Gesture::RaiseArms, |a, t| {
            let (box_, pieces) = (a.visible_aabb(), a.shape());
            assert!(pieces.len() > 10, "{name}");
            for p in pieces.iter().flatten() {
                assert!(
                    holds(&box_, *p, 0.08 * a.height()),
                    "{name}: {p} is outside of {box_:?} at {t}"
                );
            }
        });
        let eyes = avatar.eye_position() - avatar.position();
        assert!(
            (0.8..1.0).contains(&(eyes.y / avatar.height())),
            "{name}: eyes at {eyes}"
        );
    }
}

#[test]
fn wears_a_blossom_that_follows_the_head() {
    for (name, mut avatar) in avatars() {
        assert!(avatar.props().is_empty());
        avatar.set_blossom("blue");
        avatar.update(FRAME);
        let place =
            |a: &Avatar| Vec3::from(a.props().last().expect("a center").transform.translation);
        let from_head = place(&avatar) - at(&avatar, B::Head);
        let h = avatar.height();
        assert!(
            from_head.x > 0.03 * h && from_head.y > 0.05 * h && from_head.z > 0.0,
            "{name}: {from_head}"
        );
        assert!(from_head.length() < 0.25 * h, "{name}: {from_head}");
        avatar.set_position(Vec3::X * 5.0);
        avatar.set_swing(1.0);
        avatar.update(FRAME);
        assert!(
            (place(&avatar).distance(at(&avatar, B::Head)) - from_head.length()).abs() < 1e-3,
            "{name}"
        );
        avatar.set_blossom("");
        assert!(avatar.props().is_empty());
    }
}

#[test]
fn has_a_face_for_everything() {
    for (name, mut avatar) in avatars() {
        let calm: Vec<Vec<f32>> = avatar.pose().morphs.clone();
        for face in [
            "happy",
            "angry",
            "sad",
            "relaxed",
            "surprised",
            "blink",
            "strain",
            "focused",
        ] {
            avatar.set_expression(face, 1.0);
            avatar.update(FRAME);
            assert_ne!(avatar.pose().morphs, calm, "{name}: {face}");
            avatar.set_expression(face, 0.0);
        }
        for viseme in ["aa", "ih", "ou", "ee", "oh"] {
            avatar.set_viseme(viseme, 1.0);
            avatar.update(FRAME);
            assert_ne!(avatar.pose().morphs, calm, "{name}: {viseme}");
        }
        avatar.set_viseme("sil", 1.0);
        for _ in 0..30 {
            avatar.update(FRAME);
        }
        assert_eq!(avatar.pose().morphs, calm, "{name}");
    }
}

#[test]
fn everybody_can_blush() {
    for (name, mut avatar) in avatars() {
        avatar.update(FRAME);
        assert_eq!(avatar.pose().blush, None, "{name}");
        avatar.set_expression("blush", 0.8);
        avatar.set_facing(1.0);
        for _ in 0..60 {
            avatar.update(FRAME);
        }
        let blush = avatar.pose().blush.expect(&name);
        assert!(blush.material < avatar.model().materials.len(), "{name}");
        // The cheeks turn with the head and lie a little below the eyes.
        let left = blush.into.inverse().transform_point3(Vec3::X * blush.apart);
        let below = (avatar.eye_position().y - left.y) / avatar.height();
        assert!((-0.02..0.06).contains(&below), "{name}: {below}");
        assert!(left.z < avatar.eye_position().z, "{name} looks to its left");
        avatar.set_expression("blush", 0.0);
        avatar.update(FRAME);
        assert_eq!(avatar.pose().blush, None, "{name}");
    }
}

#[test]
fn learns_dances_from_files() {
    let dance = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/quaternius-ual");
    let files = [
        dance.join("ual_dance.vrma"),
        dance.join("LICENSE.txt"),
        dance.join("ual_talk.vrma"),
    ];
    for (name, mut avatar) in avatars() {
        assert!(avatar.choose_dance() > 0.0, "{name}: it brings some");
        avatar.add_dances(&files);
        let lengths = [(); 40].map(|()| avatar.choose_dance());
        let own = lengths.iter().filter(|l| **l == 0.0).count();
        assert!(
            (1..25).contains(&own),
            "{name}: now and then its own, {own}"
        );
        let repeats = |pair: &[f32]| pair[0] > 0.0 && pair[0] == pair[1];
        assert!(!lengths.windows(2).any(repeats), "{name}: {lengths:?}");
        while avatar.choose_dance() == 0.0 {}
        gesture(&mut avatar, Gesture::Dance, |a, _| assert!(finite(a)));
        avatar.set_dancing(Some(dancing::Beat {
            beats: 0.0,
            per_second: 2.0,
        }));
        assert!(avatar.choose_dance() == 0.0, "{name}: to music its own");
    }
}

/// Lowest part of each foot above where it rests, and where its ankle is.
fn soles(avatar: &Avatar) -> [(f32, Vec3); 2] {
    let rest = avatar.model().rest_globals();
    let above = |bone: B| {
        let node = avatar.model().bone(bone)?;
        let root = avatar.pose().root;
        let now = root.inverse().transform_point3(at(avatar, bone));
        Some(now.y - rest[node].translation.y)
    };
    [(B::LeftFoot, B::LeftToes), (B::RightFoot, B::RightToes)].map(|(foot, toes)| {
        let ankle = above(foot).expect("a foot");
        let low = above(toes).map_or(ankle, |t| t.min(ankle));
        (low, at(avatar, foot))
    })
}

#[test]
fn dances_with_a_foot_on_the_ground() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut clips = vec![None, Some(assets.join("quaternius-ual/ual_dance.vrma"))];
    let brought = std::fs::read_dir(assets.join("cmu-dances")).expect("the dances");
    let brought = brought.map(|file| file.expect("a file").path());
    clips.extend(
        brought
            .filter(|p| p.extension().is_some_and(|e| e == "vrma"))
            .map(Some),
    );
    assert_eq!(clips.len(), 10);
    for (name, mut avatar) in avatars() {
        for clip in &clips {
            let own = clip
                .as_ref()
                .map_or("its own".into(), |p| p.display().to_string());
            if let Some(clip) = clip {
                // The newest comes first.
                avatar.add_dances(std::slice::from_ref(clip));
                assert!(avatar.choose_dance() > 0.0);
            }
            // The heels swing around the toes in both, and the Charleston hops.
            let (heights, fastest) = if own.contains("Charleston") {
                (-0.025..0.055, 0.2)
            } else if own.contains("Twist") {
                (-0.02..0.03, 0.4)
            } else {
                (-0.02..0.03, 0.06)
            };
            let mut last = None;
            let mut slides = Vec::new();
            for i in 0..(14.0 / FRAME) as usize {
                avatar.set_gesture("dance", i as f32 * FRAME);
                avatar.update(FRAME);
                assert!(finite(&avatar));
                if i as f32 * FRAME < 1.0 {
                    continue;
                }
                let feet = soles(&avatar);
                let low = feet[0].0.min(feet[1].0) / avatar.height();
                assert!(heights.contains(&low), "{name}, {own}: {low}");
                if let Some(last) = last.replace(feet) {
                    for (now, before) in feet.iter().zip::<[(f32, Vec3); 2]>(last) {
                        let is_down = now.0.max(before.0) < 0.004 * avatar.height();
                        if is_down {
                            let way = (now.1 - before.1).with_y(0.0).length();
                            slides.push(way / FRAME / avatar.height());
                        }
                    }
                }
            }
            slides.sort_by(f32::total_cmp);
            let usual = slides[slides.len() / 2];
            assert!(
                usual < fastest,
                "{name}, {own}: slides {usual} heights a second"
            );
        }
    }
}

/// `cargo test --release -- --ignored --nocapture time`
#[test]
#[ignore = "measures the time, only useful in a release build"]
fn time_of_an_update() {
    for (name, mut avatar) in avatars() {
        avatar.set_look_target(Vec3::new(1.0, 1.0, 2.0), 1.0);
        let start = std::time::Instant::now();
        for i in 0..2000u16 {
            avatar.set_gesture("raise_arms", f32::from(i % 300) * FRAME);
            avatar.update(FRAME);
        }
        println!(
            "{name}: {:.1} us per update",
            start.elapsed().as_secs_f64() * 1e6 / 2000.0
        );
    }
}

/// Rests of all kinds (VRM 0.x turned around, 1.0, rolled bones) move alike.
#[test]
fn a_clip_looks_the_same_on_every_figure() {
    let limbs = [
        (B::LeftUpperArm, B::LeftLowerArm),
        (B::LeftLowerArm, B::LeftHand),
        (B::RightUpperArm, B::RightLowerArm),
        (B::RightLowerArm, B::RightHand),
        (B::LeftUpperLeg, B::LeftLowerLeg),
        (B::LeftLowerLeg, B::LeftFoot),
        (B::RightUpperLeg, B::RightLowerLeg),
        (B::RightLowerLeg, B::RightFoot),
    ];
    let mut first: Option<Vec<Vec3>> = None;
    for (name, mut avatar) in avatars() {
        avatar.set_body_state(BodyState::Fall);
        let mut directions = Vec::new();
        for _ in 0..10 {
            run(&mut avatar, 0.4);
            directions.extend(
                limbs
                    .iter()
                    .map(|(a, b)| (at(&avatar, *b) - at(&avatar, *a)).normalize()),
            );
        }
        let first = first.get_or_insert_with(|| directions.clone());
        let most = first
            .iter()
            .zip(&directions)
            .map(|(a, b)| a.angle_between(*b).to_degrees())
            .fold(0.0, f32::max);
        assert!(most < 20.0, "{name}: {most} degrees off");
    }
}

/// Corners of the skin on a finger, a palm or the head, as posed.
fn skin(avatar: &Avatar, below: B) -> Vec<Vec3> {
    let (model, pose) = (avatar.model(), avatar.pose());
    let top = model.bone(below).expect("bone");
    let is_within = |mut node: usize| {
        loop {
            if node == top {
                return true;
            }
            match model.nodes[node].parent {
                Some(parent) => node = parent,
                None => return false,
            }
        }
    };
    let mut out = Vec::new();
    for primitive in &model.primitives {
        let Some(skin) = model.instances[primitive.instance].skin else {
            continue;
        };
        if !model.materials[primitive.material].name.contains("SKIN") {
            continue;
        }
        let skin = &model.skins[skin];
        for i in primitive.indices.iter().map(|i| *i as usize) {
            let weights = primitive.weights[i].to_array();
            let joints = primitive.joints[i].map(usize::from);
            let most = (0..4).max_by(|a, b| weights[*a].total_cmp(&weights[*b]));
            if !most.is_some_and(|m| is_within(skin.joints[joints[m]])) {
                continue;
            }
            let at = joints.iter().zip(weights).map(|(joint, weight)| {
                let global = pose.globals[skin.joints[*joint]] * skin.inverse_binds[*joint];
                global.transform_point3(primitive.positions[i]) * weight
            });
            out.push(pose.root.transform_point3(at.sum()));
        }
    }
    out
}

#[test]
fn puts_its_hands_on_the_floor_and_its_finger_on_its_nose() {
    for (name, mut avatar) in avatars() {
        if avatar.model().skins.is_empty() || name == "placeholder" {
            continue;
        }
        let h = avatar.height();
        for (how, t) in [
            ("handstand", 3.8),
            ("handstand_front", 3.8),
            ("push_ups", 3.2),
        ] {
            run(&mut avatar, 1.0);
            for _ in 0..60 {
                avatar.set_gesture(how, t);
                avatar.update(FRAME);
            }
            for hand in [B::LeftHand, B::RightHand] {
                let low = skin(&avatar, hand)
                    .iter()
                    .map(|c| c.y)
                    .fold(f32::MAX, f32::min);
                assert!(
                    low.abs() < 0.012 * h,
                    "{name}: {how}, {hand:?} {low} above the floor"
                );
            }
            avatar.set_gesture("", 0.0);
        }
        run(&mut avatar, 1.0);
        for _ in 0..60 {
            avatar.set_gesture("touch_nose", 1.7);
            avatar.update(FRAME);
        }
        let head = skin(&avatar, B::Head);
        let closest = skin(&avatar, B::RightIndexDistal)
            .iter()
            .flat_map(|tip| head.iter().map(move |c| c.distance(*tip)))
            .fold(f32::MAX, f32::min);
        assert!(
            closest < 0.012 * h,
            "{name}: its finger is {closest} from the nose"
        );
        avatar.set_gesture("", 0.0);
    }
}

#[test]
fn finds_its_arm_its_hand_its_neck_its_thighs_and_its_bottom() {
    // From which bone to which one it is, how far from there the hand may be
    // with the cloth between them (body heights), and on which side.
    let touches = [
        (
            "touch_arm",
            B::RightHand,
            [B::LeftUpperArm, B::LeftLowerArm],
            0.05,
            0.0,
        ),
        ("touch_hands", B::RightHand, [B::LeftHand; 2], 0.05, 0.0),
        ("touch_neck", B::RightHand, [B::Neck, B::Head], 0.05, -1.0),
        (
            "touch_thighs",
            B::RightHand,
            [B::RightUpperLeg, B::RightLowerLeg],
            0.11,
            1.0,
        ),
        (
            "touch_thighs",
            B::LeftHand,
            [B::LeftUpperLeg, B::LeftLowerLeg],
            0.11,
            1.0,
        ),
        (
            "rub_bottom",
            B::RightHand,
            [B::RightUpperLeg; 2],
            0.13,
            -1.0,
        ),
        ("rub_bottom", B::LeftHand, [B::LeftUpperLeg; 2], 0.13, -1.0),
    ];
    for (name, mut avatar) in avatars() {
        if avatar.model().skins.is_empty() || name == "placeholder" {
            continue;
        }
        let h = avatar.height();
        for (how, hand, [from, to], most, ahead) in touches {
            hold(&mut avatar, how);
            let at = |bone| avatar.bone_position(bone).expect("a bone");
            let (from, way) = (at(from), at(to) - at(from));
            let closest = skin(&avatar, hand)
                .iter()
                .map(|c| {
                    let along = (*c - from).dot(way) / way.length_squared().max(1e-6);
                    c.distance(from + way * along.clamp(0.0, 1.0)) / h
                })
                .fold(f32::MAX, f32::min);
            println!("{name}: {how} {hand:?} {closest}");
            assert!(closest < most, "{name}: {how}, {hand:?} {closest} away");
            assert!((at(hand).z - from.z) * ahead >= 0.0, "{name}: {how}");
        }
    }
}

/// The clip moves only the left arm, whatever the figure.
#[test]
fn holds_its_wrist_where_it_can_see_it() {
    for (name, mut avatar) in avatars() {
        let at = |a: &Avatar, bone| a.bone_position(bone);
        run(&mut avatar, 0.5);
        let (Some(rest), Some(other)) = (at(&avatar, B::LeftHand), at(&avatar, B::RightHand))
        else {
            continue;
        };
        let h = avatar.height();
        for _ in 0..40 {
            avatar.set_gesture("check_time", 2.2);
            avatar.update(FRAME);
        }
        let hand = at(&avatar, B::LeftHand).expect("a hand");
        let (Some(hips), Some(head)) = (at(&avatar, B::Hips), at(&avatar, B::Head)) else {
            continue;
        };
        assert!(hand.y > hips.y && hand.y < head.y, "{name}: {hand}");
        assert!(hand.z > hips.z + 0.05 * h, "{name}: in front of it");
        let moved = at(&avatar, B::RightHand).expect("a hand").distance(other);
        assert!(moved < 0.06 * h, "{name}: the other arm hangs, {moved}");
        avatar.set_gesture("", 0.0);
        run(&mut avatar, 1.0);
        let back = at(&avatar, B::LeftHand).expect("a hand").distance(rest);
        assert!(back < 0.06 * h, "{name}: down again, {back}");
    }
}

/// In the middle of a gesture.
fn hold(avatar: &mut Avatar, how: &str) {
    avatar.set_gesture("", 0.0);
    run(avatar, 0.7);
    for _ in 0..40 {
        avatar.set_gesture(how, 1.9);
        avatar.update(FRAME);
    }
}

#[test]
fn its_hands_lie_on_what_it_wears() {
    let (_, mut avatar) = avatars()
        .into_iter()
        .find(|(name, _)| name.starts_with("snowwhite"))
        .expect("bundled Snowwhite");
    let h = avatar.height();
    avatar.dress(&BTreeMap::from([("look:bikini".to_owned(), true)]));
    for (how, leg) in [
        ("rub_bottom", B::RightUpperLeg),
        ("touch_thighs", B::RightUpperLeg),
    ] {
        hold(&mut avatar, how);
        let there = skin(&avatar, leg);
        let closest = skin(&avatar, B::RightHand)
            .iter()
            .step_by(3)
            .flat_map(|c| there.iter().map(move |to| c.distance(*to)))
            .fold(f32::MAX, f32::min);
        println!("{how} {}", closest / h);
        assert!(closest < 0.012 * h, "{how}: {closest} above the skin");
    }
}

/// A stroke of the left hand, `time` seconds after it began.
fn stroke(beat: Beat, time: f32, size: f32) -> Talk {
    let mut talk = Talk {
        is_free: true,
        ..Talk::default()
    };
    talk.strokes[0] = Some(Stroke {
        beat,
        is_left: true,
        has_hand: true,
        is_both: false,
        size,
        time,
        hits: 0.2,
        weight: 1.0,
    });
    talk
}

#[test]
fn hands_go_along_with_words_beside_the_body_and_without_a_jump() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        avatar.set_talking(true);
        run(&mut avatar, 1.0);
        for beat in Beat::ALL {
            for size in [0.5, 1.4] {
                let hands =
                    |a: &Avatar| [true, false].map(|l| Vec3::from(a.hand_frame(l).translation));
                let mut before = hands(&avatar);
                let (mut fastest, mut highest) = (0.0_f32, [f32::MIN; 2]);
                let steps = ((0.2 + beat.lasts()) / FRAME) as u16 + 2;
                for i in 0..steps {
                    avatar.set_talk(&stroke(beat, f32::from(i) * FRAME, size));
                    avatar.update(FRAME);
                    assert!(finite(&avatar), "{name}: {beat:?}");
                    let hips = at(&avatar, B::Hips);
                    for (i, hand) in hands(&avatar).into_iter().enumerate() {
                        fastest = fastest.max(hand.distance(before[i]) / FRAME / h);
                        before[i] = hand;
                        let to = (hand - hips) / h;
                        highest[i] = highest[i].max(to.y);
                        // Not in the trunk, nor through it.
                        let inside = (to.x / 0.07).hypot(to.z / 0.055);
                        assert!(to.y < 0.05 || inside > 1.0, "{name}: {beat:?} {i} at {to}");
                    }
                }
                assert!(fastest < 4.0, "{name}: {beat:?} {fastest} heights/s");
                if size > 1.0 && beat.has_hands() {
                    assert!(highest[0] > 0.1, "{name}: {beat:?} {highest:?}");
                }
            }
        }
    }
}

#[test]
fn means_itself_with_a_hand_on_its_chest() {
    for (name, mut avatar) in avatars() {
        let h = avatar.height();
        avatar.set_talking(true);
        run(&mut avatar, 1.0);
        for i in 0..20_u8 {
            avatar.set_talk(&stroke(Beat::Me, f32::from(i) * FRAME, 1.0));
            avatar.update(FRAME);
        }
        let hand = Vec3::from(avatar.hand_frame(true).translation);
        let neck = at(&avatar, B::Neck);
        let to = (hand - neck) / h;
        assert!(
            to.x.abs() < 0.05 && (-0.12..0.0).contains(&to.y) && (0.03..0.16).contains(&to.z),
            "{name}: {to}"
        );
    }
}

#[test]
fn words_leave_the_hands_to_everything_else() {
    for (name, mut avatar) in avatars() {
        let hold = Vec3::new(-0.09, 0.72, 0.17) * avatar.height();
        avatar.set_hand_targets(hold, hold, 1.0);
        run(&mut avatar, 0.5);
        let before = at(&avatar, B::LeftHand);
        avatar.set_talk(&stroke(Beat::Shrug, 0.25, 1.4));
        run(&mut avatar, 0.3);
        assert!(at(&avatar, B::LeftHand).distance(before) < 0.01, "{name}");
        avatar.set_hand_targets(hold, hold, 0.0);
        avatar.set_body_state(BodyState::Sit);
        run(&mut avatar, 1.0);
        let without = {
            let mut other = avatar.clone();
            other.set_talk(&Talk::default());
            other.update(0.0);
            at(&other, B::LeftHand)
        };
        avatar.update(0.0);
        let hand = at(&avatar, B::LeftHand);
        assert!(hand.distance(without) < 0.02 * avatar.height(), "{name}");
    }
}

/// The farthest a hand or the head goes in one frame while `frames` pass
/// (body heights).
fn farthest(avatar: &mut Avatar, frames: usize) -> f32 {
    let bones = [B::LeftHand, B::RightHand, B::Head];
    let mut most = 0.0_f32;
    for _ in 0..frames {
        let before = bones.map(|b| at(avatar, b));
        avatar.update(FRAME);
        for (bone, before) in bones.into_iter().zip(before) {
            most = most.max(at(avatar, bone).distance(before));
        }
    }
    most / avatar.height()
}

#[test]
fn nothing_jumps_when_a_gesture_is_broken_off() {
    for (name, mut avatar) in avatars() {
        for kind in Gesture::ALL {
            // Those turn the whole body over and have a way of their own.
            if kind.tumbles() {
                continue;
            }
            run(&mut avatar, 1.0);
            let half = kind.duration().min(4.0) * 0.5;
            let mut t = 0.0;
            while t < half {
                avatar.set_gesture(kind.name(), t);
                avatar.update(FRAME);
                t += FRAME;
            }
            avatar.set_gesture("", 0.0);
            let most = farthest(&mut avatar, 30);
            assert!(most < 0.09, "{name}: {kind:?} jumps by {most}");
        }
    }
}

#[test]
fn begins_to_fall_from_where_it_lies() {
    for (name, mut avatar) in avatars() {
        avatar.set_body_state(BodyState::LieOnBelly);
        run(&mut avatar, 2.0);
        let Some(doll) = avatar.make_ragdoll(Vec3::ZERO) else {
            continue;
        };
        let before = at(&avatar, B::Hips);
        // The feet are put where they would be if it stood there.
        let feet = before - Vec3::Y * avatar.hips_height();
        avatar.set_body_state(BodyState::Fall);
        avatar.set_position(feet);
        avatar.set_ragdoll(Some(&doll), 0.05);
        avatar.update(FRAME);
        let moved = at(&avatar, B::Hips).distance(before) / avatar.height();
        assert!(moved < 0.05, "{name}: the body is elsewhere by {moved}");
    }
}
