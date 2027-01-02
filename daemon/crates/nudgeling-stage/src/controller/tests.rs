use std::path::{Path, PathBuf};

use glam::{Vec2, vec2};
use nudgeling_figure::Gesture;
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::{
    Descent, FloorPose, HorizontalDirection, Locomotion, LookTarget, Loss, MoodLabel, ScreenPoint,
    ScreenRect, Viseme, VisemeFrame, WindowId,
};

use super::carry::Carry;
use super::perch::{Perch, REACH};
use super::{Controller, Event, Exploration};
use crate::body::carry_physics::SIDE_MARGIN;
use crate::layout::{Layout, Screen};
use crate::ledge::Step;
use crate::test_rig::{DT, TestRig, controller, controller_and_rig, near, run};

const WINDOW: WindowId = WindowId(7);

fn thrown(c: &mut Controller, to: Vec2) {
    c.pick_up(c.anchor);
    c.carry_to(to, to);
}

fn landings(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Landed(_)))
        .count()
}

#[test]
fn walks_and_falls_on_two_monitors() {
    let mut c = controller();
    assert_eq!(
        c.anchor,
        vec2(2048.0, 1540.0),
        "starts on the primary monitor"
    );
    c.move_to(vec2(-600.0, 0.0), Locomotion::Walk, 400.0);
    run(&mut c, 9.0);
    assert_eq!(
        c.anchor,
        vec2(-600.0, 1290.0),
        "walks over to the other monitor's floor"
    );
    assert_eq!(c.take_events(), [Event::Arrived]);

    c.pick_up(c.anchor);
    c.carry_to(vec2(-60.0, 1500.0), vec2(-60.0, 1300.0));
    run(&mut c, 0.1);
    assert_eq!(
        c.anchor,
        vec2(-60.0, 1290.0),
        "feet stay above the invisible corner"
    );
    c.carry_to(vec2(30.0, 1700.0), vec2(30.0, 1500.0));
    run(&mut c, 0.1);
    assert_eq!(
        c.anchor,
        vec2(SIDE_MARGIN, 1540.0),
        "carried over to the primary monitor"
    );
    c.carry_to(vec2(-900.0, 600.0), vec2(-900.0, 500.0));
    run(&mut c, 0.1);
    c.let_go();
    run(&mut c, 3.0);
    assert_eq!(
        c.anchor.y,
        c.space.layout.floor_at(c.anchor),
        "falls onto the floor below it"
    );
    assert!(!c.is_carried() && landings(&c.take_events()) == 1);

    c.teleport(vec2(-900.0, 1290.0));
    c.set_layout(Layout::one(Screen {
        rect: ScreenRect::new(0, 0, 2560, 1600),
        floor: 1540.0,
    }));
    run(&mut c, 3.0);
    assert_eq!(
        c.anchor,
        vec2(SIDE_MARGIN, 1540.0),
        "comes back when its monitor is unplugged"
    );
}

#[test]
fn tumbles_as_a_ragdoll() {
    let mut c = controller();
    c.ragdoll_falls = true;
    let start = c.anchor;
    thrown(&mut c, start - vec2(200.0, 600.0));
    run(&mut c, 1.5);
    assert!(
        c.anchor.y < start.y - 100.0,
        "hangs in the air at {}",
        c.anchor
    );
    c.let_go();
    assert_eq!(c.carry.state, Carry::Tumbling);
    run(&mut c, 6.0);
    assert!(c.is_free() && c.anchor.y == start.y, "gets up again");
    assert_eq!(landings(&c.take_events()), 1);
}

#[test]
fn rubs_its_bottom_after_a_fall_on_it() {
    // It kicks by chance while it hangs, so not every fall ends on the bottom.
    let falls = |c: &mut Controller| {
        c.ragdoll_falls = true;
        // Held by its collar it comes down upright and sits down hard.
        thrown(c, c.anchor - vec2(0.0, 500.0));
        run(c, 1.5);
        c.let_go();
        let mut rubbed = false;
        for _ in 0..600 {
            c.update(DT);
            rubbed |= c.gesture() == Some(Gesture::RubBottom);
            assert!(!rubbed || !c.is_carried(), "only once it stands");
        }
        assert!(c.is_free() && !c.is_gesturing());
        rubbed
    };
    let mut c = controller();
    let start = c.anchor;
    assert!((0..60).any(|_| {
        c = controller();
        falls(&mut c)
    }));
    // Not if it goes somewhere else.
    c.topple(1.0);
    c.carry.is_sore = true;
    c.carry.walk_after = Some(start.x);
    for _ in 0..600 {
        c.update(DT);
        assert_ne!(c.gesture(), Some(Gesture::RubBottom));
    }
}

#[test]
fn sits_on_windows() {
    let (mut c, seen) = controller_and_rig();
    let sunk = vec2(0.0, c.rig().seat_height() * 190.0);
    let hangs_at = 700.0 + 1.6 * REACH * 190.0;
    c.sit_on(WINDOW, vec2(1500.0, 700.0), false);
    assert_eq!(c.seated_on(), None, "has to get there first");
    let mut hung = false;
    for _ in 0..540 {
        c.update(DT);
        if c.perch.state == Perch::Hang && c.time > 0.0 && !std::mem::replace(&mut hung, true) {
            c.update(DT);
            assert!((c.anchor.y - hangs_at).abs() < 1.0, "hangs below the edge");
            assert_eq!(seen.borrow().hands.2, 1.0);
        }
    }
    assert!(
        hung && !c.perch.hands_on_edge && seen.borrow().hands.2 == 0.0,
        "catches a high edge, then lets go"
    );
    assert_eq!(c.seated_on(), Some(WINDOW));
    assert!(
        near(c.anchor, vec2(1500.0, 700.0) + sunk),
        "sits with its seat on the edge"
    );
    c.move_seat(WindowId(8), Vec2::ZERO);
    c.move_seat(WINDOW, vec2(1600.0, 650.0));
    run(&mut c, 0.1);
    assert!(
        near(c.anchor, vec2(1600.0, 650.0) + sunk),
        "rides along with its window"
    );
    c.leave_seat();
    run(&mut c, 3.0);
    assert_eq!(
        (c.seated_on(), c.anchor),
        (None, vec2(1600.0, 1540.0)),
        "hops down to the floor"
    );

    let seat = vec2(-1000.0, 500.0);
    c.sit_on(WINDOW, seat, false);
    run(&mut c, 11.0);
    assert!(
        c.seated_on().is_some() && c.anchor.x == -1000.0,
        "reaches a window on the other monitor"
    );
    c.move_to(vec2(-700.0, 0.0), Locomotion::Walk, 200.0);
    run(&mut c, 6.0);
    assert_eq!(
        (c.seated_on(), c.anchor),
        (None, vec2(-700.0, 1290.0)),
        "hops down before it walks on"
    );

    c.sit_on(WINDOW, vec2(-1000.0, 1100.0), false);
    run(&mut c, 9.0);
    assert!(
        c.seated_on().is_some() && !c.perch.climbs,
        "simply jumps onto a low window"
    );
    c.pick_up(c.anchor);
    assert_eq!(c.seated_on(), None, "can be picked up from its seat");
    c.let_go();
    run(&mut c, 3.0);
    c.move_to(vec2(-300.0, 1290.0), Locomotion::Walk, 100.0);
    run(&mut c, 0.5);
    c.sit_on(WINDOW, seat, false);
    run(&mut c, 0.5);
    c.leave_seat();
    run(&mut c, 1.0);
    assert!(!c.is_seat_bound(), "changes its mind in the air");
    assert_eq!(c.anchor.y, 1290.0);
    run(&mut c, 1.0);
    c.sit_on(WINDOW, vec2(-1800.0, 500.0), false);
    run(&mut c, 0.5);
    assert_eq!(c.perch.state, Perch::Approach);
    c.leave_seat();
    run(&mut c, 0.1);
    assert!(
        c.is_free() && !c.walk.is_moving && c.anchor.y == 1290.0,
        "or on the way"
    );
}

#[test]
fn is_interrupted_on_the_way_up() {
    let mut c = controller();
    c.teleport(vec2(-900.0, 1290.0));
    for state in [Perch::Jump, Perch::Hang, Perch::PullUp] {
        for grabbed in [false, true] {
            c.sit_on(WINDOW, vec2(-1000.0, 500.0), false);
            for _ in 0..720 {
                c.update(DT);
                if c.perch.state == state {
                    break;
                }
            }
            assert!(c.perch.state == state && c.is_lively(), "gets to {state:?}");
            run(&mut c, 0.1);
            if grabbed {
                c.pick_up(c.anchor);
                run(&mut c, 0.2);
                assert!(
                    !c.perch.hands_on_edge,
                    "the hand lets go when it is grabbed"
                );
                c.let_go();
            } else {
                c.leave_seat();
            }
            run(&mut c, 4.0);
            assert!(
                c.is_free() && !c.perch.hands_on_edge && c.anchor.y == 1290.0,
                "back on the floor from {state:?}"
            );
        }
    }
}

#[test]
fn is_dropped_onto_a_window() {
    let mut c = controller();
    c.teleport(vec2(-900.0, 1290.0));
    let seat = vec2(-1000.0, 700.0);
    let sunk = vec2(0.0, c.rig().seat_height() * 190.0);
    // Above the window, beside the seat, and with the legs already below the edge.
    for ragdoll in [false, true] {
        for from in [
            vec2(-1000.0, 600.0),
            vec2(-820.0, 640.0),
            vec2(-1000.0, 860.0),
        ] {
            c.ragdoll_falls = ragdoll;
            thrown(&mut c, from);
            run(&mut c, 1.5);
            c.take_events();
            c.let_go();
            c.sit_on(WINDOW, seat, false);
            run(&mut c, 3.0);
            assert!(
                c.seated_on().is_some() && near(c.anchor, seat + sunk),
                "lands on the window from {from}"
            );
            assert!(
                landings(&c.take_events()) == 1 && !c.is_carried(),
                "tells once that it landed"
            );
        }
    }
    c.ragdoll_falls = false;
    c.pick_up(c.anchor);
    c.let_go();
    c.sit_on(WINDOW, vec2(-1000.0, 1100.0), false);
    c.leave_seat();
    run(&mut c, 3.0);
    assert!(
        c.anchor.y == 1290.0 && c.is_free(),
        "falls on if the window is gone"
    );
}

fn seat_at(c: &mut Controller, seat: Vec2) {
    c.sit_on(WINDOW, seat, false);
    for _ in 0..1200 {
        c.update(DT);
        if c.seated_on().is_some() {
            return;
        }
    }
    panic!("sits first");
}

fn plan(seat: Vec2, edge_x: f32, depth: f32, descent: Option<Descent>) -> Exploration {
    Exploration {
        seat,
        edge: vec2(edge_x, seat.y),
        depth,
        descent,
        thought: "Hm".into(),
    }
}

#[test]
fn explores_a_window_and_comes_down_in_every_way() {
    let mut c = controller();
    let seat = vec2(1500.0, 700.0);
    c.explore(WINDOW, plan(seat, 1800.0, 400.0, Some(Descent::Rope)));
    assert!(c.trip.trip.is_none(), "only from its seat");
    for side in [-1.0, 1.0] {
        for way in [
            None,
            Some(Descent::Jump),
            Some(Descent::Climb),
            Some(Descent::Rope),
        ] {
            for depth in [400.0, 2000.0] {
                let what = format!("{way:?} {side} {depth}");
                let edge = 1500.0 + side * 300.0;
                seat_at(&mut c, seat);
                c.take_events();
                c.explore(WINDOW, plan(vec2(1450.0, 700.0), edge, depth, way));
                let (mut stood, mut furthest, mut fastest) = (false, 0.0_f32, 0.0_f32);
                let mut had_props = false;
                for _ in 0..3600 {
                    let last = c.anchor;
                    c.update(DT);
                    fastest = fastest.max(last.distance(c.anchor));
                    if c.trip.trip.is_some() {
                        stood |= (c.anchor.y - 700.0).abs() < 0.5;
                        furthest = furthest.max((c.anchor.x - 1500.0) * side);
                        had_props |= !c.props().is_empty() && !c.prop_rects().is_empty();
                    } else if !c.is_carried() {
                        break;
                    }
                }
                assert!(stood && furthest > 200.0, "walks to the corner: {what}");
                let thoughts = c
                    .take_events()
                    .iter()
                    .filter(|e| **e == Event::Thought("Hm".into()))
                    .count();
                assert_eq!(thoughts, 1, "thinks about it once: {what}");
                assert!(fastest < 45.0, "moves smoothly ({fastest} px): {what}");
                assert_eq!(
                    had_props,
                    way == Some(Descent::Rope),
                    "shows peg and rope: {what}"
                );
                if way.is_none() {
                    assert!(
                        c.seated_on().is_some() && near(c.seat_px(), vec2(1450.0, 700.0)),
                        "sits again: {what}"
                    );
                } else {
                    let beside = (c.anchor.x - edge) * side > 0.0;
                    assert!(
                        c.is_free() && c.anchor.y == 1540.0 && beside,
                        "gets down beside the window: {what}"
                    );
                }
                assert!(
                    c.props().is_empty() && c.prop_rects().is_empty(),
                    "leaves nothing behind: {what}"
                );
            }
        }
    }
}

#[test]
fn the_hammer_hits_four_times() {
    let mut c = controller();
    let seat = vec2(1500.0, 700.0);
    seat_at(&mut c, seat);
    c.explore(WINDOW, plan(seat, 1800.0, 400.0, Some(Descent::Rope)));
    let mut hits = 0;
    let mut steps = 0;
    for _ in 0..3600 {
        c.update(DT);
        hits += u32::from(c.hammers(DT));
        steps += u32::from(c.is_stepping());
    }
    assert_eq!(hits, 4);
    assert!(steps > 30, "walks on the window: {steps}");
}

#[test]
fn a_trip_is_interrupted_at_any_moment() {
    let mut c = controller();
    let seat = vec2(1500.0, 700.0);
    for step in [
        Step::StandUp,
        Step::WalkOut,
        Step::Hammer,
        Step::Throw,
        Step::Abseil,
        Step::Tug,
    ] {
        for grabbed in [false, true] {
            seat_at(&mut c, seat);
            c.explore(WINDOW, plan(seat, 1800.0, 400.0, Some(Descent::Rope)));
            let is_at = |c: &Controller| c.trip.trip.as_ref().is_some_and(|t| t.step == step);
            for _ in 0..3600 {
                c.update(DT);
                if is_at(&c) {
                    break;
                }
            }
            run(&mut c, 0.1);
            assert!(is_at(&c) && c.is_lively(), "gets to {step:?}");
            c.play(Gesture::Wave);
            assert!(!c.is_gesturing(), "has its hands full");
            if grabbed {
                c.pick_up(c.anchor);
                run(&mut c, 0.1);
                assert!(
                    c.seated_on().is_none() && c.props().is_empty(),
                    "drops everything when grabbed"
                );
                c.let_go();
            } else {
                c.leave_seat();
            }
            run(&mut c, 4.0);
            assert!(
                c.is_free() && c.anchor.y == 1540.0 && c.props().is_empty(),
                "back on the floor from {step:?}"
            );
        }
    }
    seat_at(&mut c, seat);
    c.explore(WINDOW, plan(seat, 1800.0, 1000.0, Some(Descent::Climb)));
    while c.trip.trip.as_ref().is_some_and(|t| t.step != Step::Climb) {
        c.update(DT);
    }
    let before = c.anchor;
    c.move_seat(WINDOW, seat - vec2(50.0, 0.0));
    run(&mut c, 1.0 / 30.0);
    assert!(
        (c.anchor.x - before.x + 50.0).abs() < 1.0,
        "rides along while it climbs"
    );
}

#[test]
fn keeps_its_back_to_the_user_until_asked_again() {
    let (mut c, _) = controller_and_rig();
    let shows = |c: &Controller| c.gesture.motion == Some(Gesture::ShowBack);
    c.play(Gesture::ShowBack);
    run(&mut c, 1.5);
    c.play(Gesture::ShowBack);
    run(&mut c, 15.0);
    assert!(shows(&c), "told twice at once it stays");
    c.play(Gesture::ShowBack);
    run(&mut c, 1.5);
    assert!(!c.is_gesturing(), "asked again it turns back");
    c.play(Gesture::ShowBack);
    run(&mut c, 2.0);
    c.play(Gesture::FaceUser);
    run(&mut c, 1.5);
    assert!(!c.is_gesturing(), "it looks at the user");
}

#[test]
fn waves_to_whoever_it_is_with() {
    let (mut c, seen) = controller_and_rig();
    let facing = || seen.borrow().facing;
    let point = ScreenPoint::new(c.anchor.x as i32 - 400, 1200);
    c.set_look_target(LookTarget::Friend { point });
    run(&mut c, 1.0);
    let to_friend = facing();
    assert!(to_friend < 0.0);
    c.play(Gesture::Wave);
    assert_eq!(facing(), to_friend, "to the friend beside it");
    run(&mut c, 3.0);
    c.set_look_target(LookTarget::Cursor);
    c.move_to(c.anchor + vec2(120.0, 0.0), Locomotion::Walk, 200.0);
    run(&mut c, 2.0);
    assert!(facing() > 0.5, "it came from the side");
    c.play(Gesture::Wave);
    assert_eq!(facing(), 0.0, "to the user");
}

#[test]
fn stands_sideways_until_told_otherwise() {
    let (mut c, seen) = controller_and_rig();
    let facing = || seen.borrow().facing;
    c.play(Gesture::TurnLeft);
    run(&mut c, 60.0);
    assert!(!c.is_gesturing() && c.stands_sideways());
    assert_eq!(facing(), -1.0, "still to the left of the screen");
    c.play(Gesture::Nod);
    run(&mut c, 0.5);
    assert_eq!(facing(), 0.0, "nods to the user");
    run(&mut c, 2.0);
    assert_eq!(facing(), -1.0);
    c.move_to(c.anchor + vec2(120.0, 0.0), Locomotion::Walk, 200.0);
    run(&mut c, 0.3);
    assert_eq!(facing(), 1.0, "looks where it goes");
    run(&mut c, 2.0);
    assert_eq!(facing(), -1.0, "and stands as before");
    c.play(Gesture::TurnRight);
    run(&mut c, 2.0);
    assert_eq!(facing(), 1.0);
    c.play(Gesture::FaceUser);
    run(&mut c, 2.0);
    assert!(!c.stands_sideways() && facing() == 0.0);
    c.play(Gesture::TurnRight);
    c.play(Gesture::ShowBack);
    run(&mut c, 2.0);
    assert!(!c.stands_sideways() && facing() == 0.0);
    c.play(Gesture::TurnLeft);
    run(&mut c, 2.0);
    assert_eq!(facing(), -1.0, "from its back to the side");
    c.pick_up(c.anchor);
    c.update(DT);
    assert!(!c.stands_sideways());
}

#[test]
fn handstand_respects_the_requested_view_and_turns_back() {
    use nudgeling_protocol::Gesture as P;
    let (mut c, seen) = controller_and_rig();
    c.set_fitness(1.0);
    let fate = super::Fate {
        gets_up: true,
        holds_s: 3.0,
        falls: false,
    };
    for (request, expected, facing) in [
        (P::HandstandSide, Gesture::Handstand, 1.0),
        (P::HandstandFront, Gesture::HandstandFront, 0.0),
    ] {
        c.play_with(super::gesture_of(request), fate);
        run(&mut c, 3.5);
        assert_eq!(c.gesture.motion, Some(expected));
        assert_eq!(seen.borrow().facing.abs(), facing);
        run(&mut c, 4.5);
        assert!(!c.is_gesturing());
        assert_eq!(seen.borrow().facing, 0.0);
    }
}

#[test]
fn a_handstand_lasts_as_long_as_it_can() {
    use nudgeling_protocol::HandstandState::{Down, Failed, Fell, Up};
    let (mut c, _) = controller_and_rig();
    c.set_fitness(1.0);
    let at = c.anchor;
    let mut fate = super::Fate {
        gets_up: true,
        holds_s: 10.0,
        falls: false,
    };
    c.play_with(Gesture::Handstand, fate);
    run(&mut c, 11.5);
    assert!(c.is_gesturing(), "still up");
    run(&mut c, 3.0);
    assert!(!c.is_gesturing());
    assert_eq!(
        c.take_events(),
        [Event::Handstand(Up, 0.0), Event::Handstand(Down, 10.0)]
    );
    fate.gets_up = false;
    c.play_with(Gesture::HandstandFront, fate);
    run(&mut c, 6.2);
    assert_eq!(c.take_events(), [Event::Handstand(Failed, 0.0)]);
    fate = super::Fate {
        gets_up: true,
        holds_s: 2.0,
        falls: true,
    };
    c.play_with(Gesture::Handstand, fate);
    run(&mut c, 4.3);
    assert_eq!(
        c.take_events(),
        [Event::Handstand(Up, 0.0), Event::Handstand(Fell, 2.0)]
    );
    assert_eq!(c.carry.state, Carry::Tumbling);
    run(&mut c, 7.0);
    assert!(c.is_free() && c.anchor.y == at.y, "gets up again");
    // That was exhausting.
    let _ = c.take_events();
    // Broken off it says nothing.
    c.play_with(Gesture::Handstand, fate);
    run(&mut c, 1.0);
    c.stop_gesture();
    assert!(c.take_events().is_empty());
}

#[test]
fn its_eyes_follow_its_hand() {
    let (mut c, seen) = controller_and_rig();
    c.set_look_target(nudgeling_protocol::LookTarget::User);
    run(&mut c, 1.0);
    let eyes = c.rig().eye_position();
    let ahead = seen.borrow().look.0 - eyes;
    c.play(Gesture::ThumbsUp);
    run(&mut c, 0.8);
    let look = seen.borrow().look.0 - eyes;
    assert!(look.y < ahead.y - 0.1, "down to its hand: {look}");
    run(&mut c, 1.2);
    let look = seen.borrow().look.0 - eyes;
    assert!(look.distance(ahead) < 0.05, "back to the user");
}

#[test]
fn acrobatics_leave_it_out_of_breath() {
    let pants_after = |fitness| {
        let (mut c, seen) = controller_and_rig();
        c.set_fitness(fitness);
        c.play(Gesture::PushUps);
        run(&mut c, 8.6);
        let rests = c.take_events().contains(&Event::OutOfBreath);
        let mouth = seen.borrow().viseme.clone();
        run(&mut c, 45.0);
        assert!(!c.is_panting() && !c.is_gesturing());
        (rests, mouth)
    };
    let (rests, (viseme, open)) = pants_after(0.0);
    assert!(rests && viseme == "aa" && open > 0.2, "{viseme} {open}");
    assert!(!pants_after(1.0).0, "in training it takes more than that");

    let (mut c, seen) = controller_and_rig();
    c.play(Gesture::Wave);
    run(&mut c, 3.0);
    assert!(!c.is_panting() && seen.borrow().viseme.0 != "aa");
}

#[test]
fn nothing_remains_of_a_gesture() {
    let (mut c, seen) = controller_and_rig();
    let (feet, bounds, ground) = (c.anchor, c.screen_bounds(), seen.borrow().position.y);
    c.play(Gesture::Jump);
    let mut highest = 0.0_f32;
    for _ in 0..180 {
        c.update(DT);
        highest = highest.max(seen.borrow().position.y - ground);
        assert_eq!(
            (c.anchor, c.screen_bounds()),
            (feet, bounds),
            "a hop is only for the picture"
        );
    }
    assert!(
        highest > 0.25 * 1.6 && highest < 0.3 * 1.6,
        "hops {highest} m high"
    );
    assert!(!c.is_gesturing() && seen.borrow().position.y == ground && seen.borrow().crouch == 0.0);

    for kind in [
        Gesture::Jump,
        Gesture::Crouch,
        Gesture::TurnAround,
        Gesture::Backflip,
    ] {
        for how in ["stop", "pick_up", "walk", "push"] {
            c.teleport(feet);
            c.play(kind);
            run(
                &mut c,
                if kind == Gesture::Jump {
                    32.0 * DT
                } else {
                    1.0
                },
            );
            assert!(
                kind != Gesture::Jump || seen.borrow().position.y > ground + 0.3,
                "is in the air: {how}"
            );
            assert!(
                kind != Gesture::Crouch || seen.borrow().crouch > 1.0,
                "is down: {how}"
            );
            match how {
                "stop" => c.stop_gesture(),
                "pick_up" => thrown(&mut c, feet),
                "walk" => c.move_to(feet - vec2(30.0, 0.0), Locomotion::Walk, 200.0),
                _ => c.busy = true,
            }
            run(&mut c, if how == "stop" { 20.0 * DT } else { 1.5 });
            assert!(
                !c.is_gesturing() && c.gesture.hop == 0.0 && c.gesture.squat == 0.0,
                "{kind:?}, {how}"
            );
            assert_eq!(
                (seen.borrow().crouch, seen.borrow().gesture.as_str()),
                (0.0, ""),
                "{kind:?}, {how}"
            );
            let stands = c.space.screen_to_world(c.anchor, 0.0).y;
            assert!(
                (seen.borrow().position.y - stands).abs() < 1e-5,
                "stands where it should: {kind:?}, {how}"
            );
            c.busy = false;
            c.let_go();
            run(&mut c, 2.0);
        }
    }
    c.move_to(feet - vec2(60.0, 0.0), Locomotion::Walk, 200.0);
    run(&mut c, 1.0);
    c.play(Gesture::PointLeft);
    run(&mut c, 1.0);
    assert!(
        seen.borrow().facing == 0.0 && c.face.gaze.eyes.x < -0.3,
        "faces the user and looks where it points"
    );

    c.set_mood(nudgeling_protocol::MoodLabel::Playful, 0.5);
    c.beg(true);
    assert_eq!(seen.borrow().mood, "sad");
    c.set_mood(nudgeling_protocol::MoodLabel::Cheerful, 0.5);
    assert_eq!(seen.borrow().mood, "sad", "whatever the mood is");
    c.beg(false);
    assert_eq!(seen.borrow().mood, "cheerful");

    seat_at(&mut c, vec2(1500.0, 700.0));
    for kind in [
        Gesture::Jump,
        Gesture::Crouch,
        Gesture::TurnAround,
        Gesture::Dance,
    ] {
        c.play(kind);
        assert_eq!(
            c.gesture.motion,
            Some(Gesture::Cheer),
            "cheers on its seat instead"
        );
        run(&mut c, 0.5);
        assert!(c.gesture.hop == 0.0 && seen.borrow().crouch == 0.0 && c.seated_on().is_some());
    }
    c.play(Gesture::Nod);
    assert_eq!(c.gesture.motion, Some(Gesture::Nod), "works while sitting");
}

#[test]
fn looks_where_it_is_about_to_walk() {
    let (mut c, seen) = controller_and_rig();
    run(&mut c, 1.0);
    c.move_to(c.anchor - vec2(900.0, 0.0), Locomotion::Walk, 200.0);
    let at = c.anchor;
    run(&mut c, 0.1);
    let look = seen.borrow().look.0 - c.rig().eye_position();
    assert!(
        look.x < -0.6 && c.anchor == at,
        "before the first step: {look}"
    );
}

#[test]
fn listens_and_nods_on_its_seat_with_its_hands_down() {
    use nudgeling_protocol::{Attention, BeatKind, SpeechBeat};
    let (mut c, seen) = controller_and_rig();
    seat_at(&mut c, vec2(1500.0, 700.0));
    c.set_attention(Attention::Listens);
    run(&mut c, 3.0);
    assert!(seen.borrow().talk.lean > 0.01, "leans in");
    let frame = VisemeFrame {
        start_ms: 0,
        duration_ms: 2000,
        viseme: Viseme::Aa,
        weight: 0.5,
    };
    c.speak(1, vec![frame]);
    let beat = SpeechBeat {
        at_ms: 300,
        kind: BeatKind::Yes,
        strength: 1.0,
    };
    c.set_beats(1, vec![beat]);
    run(&mut c, 0.35);
    let talk = seen.borrow().talk;
    assert!(talk.strokes[0].is_some() && !talk.is_free);
    assert!(c.seated_on().is_some());
}

#[test]
fn eats_up_or_not() {
    let (mut c, seen) = controller_and_rig();
    c.play(Gesture::Eat);
    run(&mut c, 0.95);
    assert!(c.is_eating() && seen.borrow().viseme.0 == "aa" && seen.borrow().viseme.1 > 0.3);
    run(&mut c, 6.5);
    assert_eq!(c.take_events(), [Event::MealOver { finished: true }]);
    c.play(Gesture::EatApple);
    run(&mut c, 0.7);
    c.pick_up(c.anchor);
    assert_eq!(c.take_events(), [Event::MealOver { finished: false }]);
}

#[test]
fn sits_up_before_it_eats() {
    let (mut c, seen) = controller_and_rig();
    seen.borrow_mut().lies = true;
    c.play(Gesture::Eat);
    run(&mut c, 0.85);
    let mouth = seen.borrow().viseme.clone();
    assert!(
        c.is_eating() && (mouth.0 != "aa" || mouth.1 < 0.05),
        "{mouth:?}"
    );
    run(&mut c, 0.95);
    assert!(seen.borrow().viseme.0 == "aa" && seen.borrow().viseme.1 > 0.3);
    run(&mut c, 6.5);
    assert_eq!(c.take_events(), [Event::MealOver { finished: true }]);
}

#[test]
fn the_core_of_the_apple_does_not_count() {
    let (mut c, _) = controller_and_rig();
    c.play(Gesture::EatApple);
    run(&mut c, 9.0);
    c.pick_up(c.anchor);
    assert_eq!(c.take_events(), [Event::MealOver { finished: true }]);
}

#[test]
fn drinks_with_pursed_lips() {
    let (mut c, seen) = controller_and_rig();
    c.play(Gesture::Drink);
    run(&mut c, 1.4);
    assert!(c.is_eating() && seen.borrow().viseme.0 == "ou" && seen.borrow().viseme.1 > 0.3);
    run(&mut c, 4.0);
    assert_eq!(c.take_events(), [Event::MealOver { finished: true }]);
    assert_eq!(seen.borrow().viseme.0, "sil");
}

#[test]
fn loses_its_balance_on_one_leg() {
    use nudgeling_protocol::OneLeg::{Down, Fell, Stands, Wobbles};
    let (mut c, _) = controller_and_rig();
    let at = c.anchor;
    c.play(Gesture::RaiseLeftLeg);
    run(&mut c, 9.0);
    c.lower_leg();
    run(&mut c, 1.5);
    let states = [Stands, Wobbles, Down].map(Event::OneLeg);
    assert_eq!(c.take_events(), states);
    assert!(!c.is_gesturing() && c.is_free());
    c.play(Gesture::RaiseRightLeg);
    run(&mut c, 21.5);
    let states = [Stands, Wobbles, Down, Fell].map(Event::OneLeg);
    assert_eq!(c.take_events(), states);
    assert_eq!(c.carry.state, Carry::Tumbling);
    run(&mut c, 7.0);
    assert!(c.is_free() && c.anchor.y == at.y, "gets up again");
    assert!(c.take_events().is_empty(), "nobody dropped it");
}

#[test]
fn raises_its_arms_while_it_stands_on_one_leg() {
    use nudgeling_protocol::OneLeg::{Down, Stands};
    let (mut c, seen) = controller_and_rig();
    // As the daemon says it: one right after the other.
    c.play(Gesture::RaiseLeftLeg);
    c.play(Gesture::RaiseRightArm);
    run(&mut c, 2.0);
    assert_eq!(seen.borrow().gesture, Gesture::RaiseLeftLegRightArm.name());
    // Asked for the other one later, the leg stays up.
    c.play(Gesture::RaiseLeftArm);
    run(&mut c, 1.0);
    assert_eq!(seen.borrow().gesture, Gesture::RaiseLeftLegArms.name());
    assert!(c.gesture_time() > 2.9);
    assert_eq!(c.take_events(), [Event::OneLeg(Stands)]);
    c.lower_leg();
    run(&mut c, 1.5);
    assert_eq!(c.take_events(), [Event::OneLeg(Down)]);
    assert!(!c.is_gesturing());
    // The arms first.
    c.play(Gesture::RaiseArms);
    run(&mut c, 1.0);
    c.play(Gesture::RaiseRightLeg);
    run(&mut c, 1.0);
    assert_eq!(seen.borrow().gesture, Gesture::RaiseRightLegArms.name());
    // Anything else ends it.
    c.play(Gesture::Wave);
    run(&mut c, 0.5);
    assert_eq!(seen.borrow().gesture, Gesture::Wave.name());
}

#[test]
fn moves_its_lips() {
    let (mut c, seen) = controller_and_rig();
    let frame = |start_ms, viseme| VisemeFrame {
        start_ms,
        duration_ms: 100,
        viseme,
        weight: 0.8,
    };
    c.speak(1, vec![frame(0, Viseme::Aa), frame(100, Viseme::Oh)]);
    c.update(DT);
    assert_eq!(
        (seen.borrow().viseme.0.as_str(), seen.borrow().talking),
        ("aa", true)
    );
    run(&mut c, 0.12);
    assert_eq!(seen.borrow().viseme.0, "oh");
    c.stop_speaking(2);
    assert!(c.is_talking(), "another sentence");
    run(&mut c, 0.12);
    assert!(!c.is_talking() && !seen.borrow().talking && seen.borrow().viseme.0 == "sil");
    c.speak(3, vec![frame(0, Viseme::Aa)]);
    c.speak(3, vec![frame(100, Viseme::Ou)]);
    run(&mut c, 0.12);
    assert_eq!(seen.borrow().viseme.0, "ou", "the rest came later");
    run(&mut c, 0.12);
    assert!(!c.is_talking());
    c.speak(3, vec![frame(200, Viseme::Ih)]);
    c.update(DT);
    assert_eq!(seen.borrow().viseme.0, "ih", "too late, but still");
    c.stop_speaking(3);
    assert!(!c.is_talking());
}

#[test]
fn turns_into_another_model_once_it_stands() {
    let mut c = controller();
    c.set_mood(MoodLabel::Sleepy, 0.4);
    let other = PathBuf::from("other.glb");
    let rig = || TestRig::tall(1.2);
    assert!(!c.change_model(PathBuf::from("test.vrm")), "is it already");
    assert!(c.change_model(other.clone()));
    assert!(!c.change_model(other.clone()), "asks only once");
    c.model_loaded(Path::new("late.glb"), Some(Box::new(rig())));
    c.model_loaded(&other, None);
    c.update(DT);
    assert_eq!(c.model(), Path::new("test.vrm"), "stays as it is");

    assert!(c.change_model(other.clone()), "may try again");
    c.pick_up(c.anchor);
    let new = rig();
    let seen = new.seen();
    c.model_loaded(&other, Some(Box::new(new)));
    run(&mut c, 0.5);
    assert_eq!(c.rig().height(), 1.6, "not while it is carried");
    c.let_go();
    run(&mut c, 3.0);
    assert_eq!((c.rig().height(), c.model()), (1.2, other.as_path()));
    assert!(c.take_events().contains(&Event::ModelChanged));
    assert_eq!(seen.borrow().mood, "sleepy", "is still in the same mood");
    assert_eq!(
        seen.borrow().position,
        c.space.screen_to_world(c.anchor, 0.0)
    );
}

#[test]
fn peeks_over_a_window_and_comes_out_again() {
    let mut c = controller();
    let floor = c.anchor.y;
    // Reaches down to the floor, so it has to go around it.
    let rect = ScreenRect::new(1000, 900, 900, 700);
    c.teleport(vec2(1500.0, floor));
    c.peek_over(WINDOW, rect, vec2(1300.0, 900.0));
    assert_eq!(c.hidden_by(), None, "still in front of it");
    while c.hidden_by().is_none() {
        run(&mut c, DT);
        assert!(c.seated_on().is_none());
    }
    let beside = c.anchor.x;
    assert!(
        !(1000.0..=1900.0).contains(&beside),
        "went around: {beside}"
    );
    run(&mut c, 12.0);
    assert_eq!(c.seated_on(), Some(WINDOW));
    assert_eq!(c.anchor.x, 1300.0);
    let top = c.anchor.y - c.height_px();
    assert!(top < 900.0 && c.anchor.y > 900.0, "only its head: {top}");
    assert!(c.is_covered(vec2(1300.0, 950.0)) && !c.is_covered(vec2(1300.0, 890.0)));

    // The user moves the window.
    c.peek_over(
        WINDOW,
        ScreenRect::new(1100, 850, 900, 700),
        vec2(1400.0, 850.0),
    );
    run(&mut c, 0.1);
    assert_eq!(c.anchor.x, 1400.0);
    c.stop_peeking();
    run(&mut c, 0.1);
    assert_eq!(c.seated_on(), None);
    run(&mut c, 9.0);
    assert!(c.is_free() && c.hidden_by().is_none());
    assert_eq!(c.anchor, vec2(beside, floor));
}

#[test]
fn a_window_that_stops_on_its_way_up_throws_it() {
    // How far above its seat it gets when the window goes up by `speed` (px/s).
    let flies = |speed: f32| {
        let mut c = controller();
        c.set_misses(0.0);
        let mut seat = vec2(1300.0, 1100.0);
        c.sit_on(WINDOW, seat, false);
        run(&mut c, 8.0);
        assert!(c.is_at_rest());
        for _ in 0..18 {
            seat.y -= speed * DT;
            c.move_seat(WINDOW, seat);
            run(&mut c, DT);
            assert!(
                (c.seat_px().y - seat.y).abs() < 1.0,
                "sits while it goes up"
            );
        }
        let mut most = 0.0_f32;
        for _ in 0..120 {
            run(&mut c, DT);
            most = most.max(seat.y - c.seat_px().y);
        }
        assert!((c.seat_px().y - seat.y).abs() < 1.0, "sits there again");
        assert!(c.is_at_rest());
        most / c.height_px()
    };
    assert!(flies(1.5 * controller().height_px()).abs() < 0.01);
    let high = flies(5.0 * controller().height_px());
    assert!((0.3..0.8).contains(&high), "{high}");
}

/// Sits on a window that throws it into the air, and misses its seat.
fn misses_its_seat(y: f32) -> (Controller, Vec2) {
    let mut c = controller();
    c.set_misses(1.0);
    let mut seat = vec2(1300.0, y);
    c.sit_on(WINDOW, seat, false);
    run(&mut c, 8.0);
    let speed = 5.0 * c.height_px();
    for _ in 0..18 {
        seat.y -= speed * DT;
        c.move_seat(WINDOW, seat);
        run(&mut c, DT);
    }
    for _ in 0..150 {
        run(&mut c, DT);
        if c.perch.state == Perch::Slip {
            break;
        }
    }
    (c, seat)
}

#[test]
fn catches_the_edge_when_it_misses_its_seat() {
    let (mut c, mut seat) = misses_its_seat(1100.0);
    assert_eq!(c.perch.state, Perch::Slip);
    let (mut lowest, mut aside, mut was) = (f32::MIN, 0.0_f32, c.anchor);
    for _ in 0..240 {
        run(&mut c, DT);
        assert_eq!(c.seated_on(), Some(WINDOW), "for the daemon it never left");
        assert!(c.anchor.distance(was) < 0.12 * c.height_px(), "no jumps");
        was = c.anchor;
        lowest = lowest.max((c.anchor.y - seat.y) / c.height_px());
        aside = aside.max((c.anchor.x - seat.x).abs() / c.height_px());
    }
    assert!(
        (lowest - REACH).abs() < 0.02,
        "hangs at arm's length: {lowest}"
    );
    assert!((0.1..0.4).contains(&aside), "swings: {aside}");
    run(&mut c, 1.0);
    assert!(
        c.is_at_rest() && near(c.seat_px(), seat),
        "sits there again"
    );

    // It goes along with the window, and falls when that is closed.
    (c, seat) = misses_its_seat(1100.0);
    run(&mut c, 1.0);
    assert_eq!(c.perch.state, Perch::Hang);
    seat.x += 60.0;
    c.move_seat(WINDOW, seat);
    run(&mut c, DT);
    assert!((c.anchor.x - seat.x).abs() < 0.4 * c.height_px());
    c.leave_seat();
    run(&mut c, 4.0);
    assert!(c.is_free() && c.seated_on().is_none());
    assert!(c.lean.tilt.abs() < 0.01, "stands upright");
}

#[test]
fn lands_on_its_seat_where_it_cannot_hang() {
    let c = controller();
    let low = c.space.layout.floor_at(vec2(1300.0, 1100.0)) - 0.8 * c.height_px();
    // The window ends up that low.
    let (c, _) = misses_its_seat(low + 5.0 * c.height_px() * 18.0 * DT);
    assert_ne!(c.perch.state, Perch::Slip);
}

#[test]
fn pulls_itself_up_hands_first() {
    // Down to the floor, and high above it.
    for (top, height) in [(900.0, 700), (500.0, 300)] {
        let mut c = controller();
        let rect = ScreenRect::new(1000, top as i32, 900, height);
        c.peek_over(WINDOW, rect, vec2(1300.0, top));
        while !c.holds_on_behind() {
            run(&mut c, DT);
            assert!(c.reaches_over().is_none());
        }
        let head = |c: &Controller| c.anchor.y - c.height_px();
        while c.reaches_over().is_none() {
            run(&mut c, DT);
        }
        let one = c.reaches_over().expect("a hand");
        assert_eq!(one.hands.iter().flatten().count(), 1, "one after the other");
        run(&mut c, 0.8);
        let both = c.reaches_over().expect("hands").hands;
        let [Some(a), Some(b)] = both else {
            panic!("holds on with both: {both:?}");
        };
        assert!(a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0], "apart");
        assert_eq!((a[1], b[1]), (top as i32, top as i32));
        assert!(head(&c) > top - 1.0, "only its hands are seen");
        run(&mut c, 5.0);
        assert!(c.is_up_behind());
        assert!(c.reaches_over().is_none_or(|over| over.hands == [None; 2]));
        assert!(head(&c) < top - 0.2 * c.height_px());
        c.stop_peeking();
        run(&mut c, 9.0);
        assert!(c.is_free() && !c.holds_on_behind());
        assert_eq!(c.anchor.y, c.space.layout.floor_at(c.anchor));
    }
}

#[test]
fn does_not_hide_behind_a_closed_window_or_in_the_hand() {
    for by_hand in [false, true] {
        let mut c = controller();
        c.peek_over(
            WINDOW,
            ScreenRect::new(1000, 900, 900, 700),
            vec2(1300.0, 900.0),
        );
        run(&mut c, 12.0);
        assert!(c.hidden_by().is_some());
        if by_hand {
            c.pick_up(c.anchor);
            assert_eq!(c.hidden_by(), None);
            c.let_go();
        } else {
            c.leave_seat();
        }
        assert_eq!(c.hidden_by(), None);
        run(&mut c, 4.0);
        assert!(c.is_free());
        assert_eq!(c.anchor.y, c.space.layout.floor_at(c.anchor));
    }
}

#[test]
fn knows_when_there_is_nothing_below_its_feet() {
    let (mut c, seen) = controller_and_rig();
    run(&mut c, 0.1);
    assert!(!seen.borrow().airborne, "stands on the floor");
    let up = c.anchor - vec2(100.0, 400.0);
    c.start_moving(up, Locomotion::Float, 2000.0);
    run(&mut c, 1.0);
    assert!(c.anchor == up && seen.borrow().airborne, "stays up there");
    c.fall_to_floor();
    run(&mut c, 3.0);
    assert!(!seen.borrow().airborne, "down again");
    c.sit_on(WINDOW, vec2(1500.0, 700.0), false);
    run(&mut c, 9.0);
    assert_eq!(c.seated_on(), Some(WINDOW));
    assert!(!seen.borrow().airborne, "sits on something");
}

#[test]
fn what_it_feels_stays_in_its_face() {
    use nudgeling_protocol::{Expression, Posture};
    let mut c = controller();
    c.set_mood(MoodLabel::Cheerful, 0.5);
    assert!(c.felt(Expression::Happy) > 0.0);
    c.set_expression(Expression::Happy, 1.0, 100);
    c.set_expression(Expression::Neutral, 1.0, 100);
    assert!(c.felt(Expression::Happy) > 0.0, "the mood goes on");
    c.set_posture(Posture::Sulky);
    assert!(c.felt(Expression::Angry) > 0.0 && c.felt(Expression::Happy) <= 0.0);
    c.set_expression(Expression::Angry, 1.0, 100);
    c.set_expression(Expression::Angry, 0.0, 100);
    assert!(c.felt(Expression::Angry) > 0.0);
    c.set_posture(Posture::Natural);
    assert!(c.felt(Expression::Happy) > 0.0, "back to the mood");
}

#[test]
fn leans_on_a_window_until_it_is_taken_away() {
    for (sits, state) in [(true, BodyState::SitOnFloor), (false, BodyState::LeanLeft)] {
        let (mut c, seen) = controller_and_rig();
        let wall = c.anchor.x + 400.0;
        let foot = vec2(wall, c.anchor.y);
        c.lean_on(WINDOW, foot, HorizontalDirection::Right, sits);
        run(&mut c, 0.2);
        assert!(c.seated_on().is_none() && !c.is_free(), "on its way");
        run(&mut c, 8.0);
        assert_eq!(c.seated_on(), Some(WINDOW));
        assert_eq!(seen.borrow().state, state);
        let gap = wall - c.anchor.x;
        assert!(gap > 0.0 && gap < 0.3 * c.height_px(), "{gap}");
        assert!(c.leans_at().is_some());
        // Pushed along by the window.
        c.lean_on(
            WINDOW,
            foot - vec2(60.0, 0.0),
            HorizontalDirection::Right,
            sits,
        );
        run(&mut c, 1.0);
        assert!((wall - 60.0 - c.anchor.x - gap).abs() < 1.0);
        c.lose_support(false);
        assert!(c.seated_on().is_none());
        let told = c.take_events();
        assert!(told.contains(&Event::SupportLost(Loss::Fell)), "{told:?}");
        run(&mut c, 8.0);
        assert!(c.is_free(), "on its feet again");
    }
}

#[test]
fn stumbles_and_finds_its_feet() {
    for side in [HorizontalDirection::Left, HorizontalDirection::Right] {
        let (mut c, seen) = controller_and_rig();
        c.lean_on(WINDOW, vec2(1500.0, 1540.0), side, false);
        run(&mut c, 12.0);
        assert!(c.leans());
        c.take_events();
        let from = c.anchor.x;
        c.lose_support(true);
        assert_eq!(c.take_events(), [Event::SupportLost(Loss::Stumbled)]);
        assert!(c.is_stumbling() && !c.is_free());
        let mut most = 0.0f32;
        for _ in 0..120 {
            c.update(DT);
            most = most.max(seen.borrow().tilt.abs());
        }
        assert!(most > 0.1, "sways: {most}");
        let way = (c.anchor.x - from) * side.sign() as f32;
        assert!((40.0..200.0).contains(&way), "towards the window: {way}");
        assert!(c.is_free() && !c.is_carried() && c.anchor.y == 1540.0);
        let seen = seen.borrow();
        assert_eq!((seen.tilt, seen.state), (0.0, BodyState::Idle));
        assert_eq!(seen.hands.2, 0.0);
        assert_eq!(c.gesture(), Some(Gesture::TouchNeck), "embarrassed");
    }
    // Sent away in the middle of it.
    let mut c = controller();
    c.lean_on(
        WINDOW,
        vec2(1500.0, 1540.0),
        HorizontalDirection::Left,
        false,
    );
    run(&mut c, 12.0);
    c.lose_support(true);
    run(&mut c, 0.3);
    c.move_to(vec2(1000.0, 0.0), Locomotion::Walk, 400.0);
    run(&mut c, 0.1);
    assert!(!c.is_stumbling() && c.is_walking());
}

#[test]
fn a_seat_that_is_gone_is_a_loss_and_the_next_window_catches_it() {
    let mut c = controller();
    seat_at(&mut c, vec2(1600.0, 500.0));
    c.take_events();
    c.lose_support(false);
    assert_eq!(c.take_events(), [Event::SupportLost(Loss::Seat)]);
    let below = WindowId(8);
    c.sit_on(below, vec2(1600.0, 1000.0), false);
    run(&mut c, 3.0);
    assert_eq!(c.seated_on(), Some(below));
    assert_eq!(landings(&c.take_events()), 0, "nobody dropped it");
}

#[test]
fn is_squashed_between_two_windows_and_springs_back() {
    let (mut c, seen) = controller_and_rig();
    let (x, height) = (c.anchor.x, c.height_px());
    let squash = || seen.borrow().squash;
    c.squeeze_between(x - 60.0, x + 0.5 * height);
    run(&mut c, 0.5);
    assert!(c.is_squeezed() && !c.is_free());
    assert!((squash() - 1.0).abs() < 0.01, "still room for its body");
    assert_eq!(seen.borrow().hands.2, 1.0, "braces itself");
    let (left, right) = (x - 0.1 * height, x + 0.1 * height);
    c.squeeze_between(left, right);
    run(&mut c, 0.5);
    let narrow = squash();
    assert!((0.4..0.7).contains(&narrow), "{narrow}");
    assert!((c.anchor.x - x).abs() < 1.0, "in the middle");
    c.squeeze_ends();
    let mut widest = 0.0f32;
    for _ in 0..240 {
        c.update(DT);
        widest = widest.max(squash());
    }
    assert!(widest > 1.03, "wobbles: {widest}");
    assert_eq!(squash(), 1.0);
    assert!(c.is_free() && seen.borrow().hands.2 == 0.0);

    // Picked up it slips out, and on a window nothing can catch it.
    c.squeeze_between(left, right);
    run(&mut c, 0.3);
    c.pick_up(c.anchor);
    run(&mut c, 2.0);
    assert!(!c.is_squeezed());
    c.let_go();
    run(&mut c, 3.0);
    seat_at(&mut c, vec2(1600.0, 500.0));
    c.squeeze_between(1500.0, 1600.0);
    assert!(!c.is_squeezed());
}

#[test]
fn a_window_shoves_it_along_but_never_pulls_it_back() {
    let (mut c, seen) = controller_and_rig();
    let (x, height) = (c.anchor.x, c.height_px());
    let half = 0.18 * height;
    c.shove_aside(x + 100.0 - half, 1.0);
    run(&mut c, 0.5);
    assert!((c.anchor.x - x - 100.0).abs() < 1.0, "{}", c.anchor.x);
    assert!(c.is_squeezed() && (seen.borrow().squash - 1.0).abs() < 0.01);
    assert_eq!(seen.borrow().hands.2, 1.0, "holds against it");
    c.shove_aside(x - half, 1.0);
    run(&mut c, 0.3);
    assert!((c.anchor.x - x - 100.0).abs() < 1.0, "stays there");
    assert_eq!(seen.borrow().state, BodyState::Idle);
    // Dragged on it goes along on its feet, backwards.
    let mut steps = 0;
    for i in 0..60 {
        c.shove_aside(x + 100.0 - half + i as f32 * 4.0, 1.0);
        c.update(DT);
        let seen = seen.borrow();
        steps += u32::from(seen.state == BodyState::Walk && seen.walk_speed < 0.0);
        assert!(i < 20 || c.is_stepping());
    }
    assert!(steps > 45, "{steps}");
    run(&mut c, 0.6);
    assert_eq!(seen.borrow().state, BodyState::Idle, "stands again");
    let x = c.anchor.x - 100.0;
    // Another window on the other side: now it is caught.
    c.squeeze_between(x + 60.0, x + 60.0 + 0.2 * height);
    run(&mut c, 0.5);
    assert!(seen.borrow().squash < 0.7);
    c.squeeze_ends();
    run(&mut c, 2.0);
    assert!(c.is_free() && seen.borrow().hands.2 == 0.0);
}

#[test]
fn lies_on_the_floor_and_stands_up() {
    let (mut c, seen) = controller_and_rig();
    let floor = c.anchor.y;
    let there = c.anchor.x + 200.0;
    c.lie_on_floor(vec2(there, floor + 40.0), FloorPose::Belly);
    run(&mut c, 0.2);
    assert_eq!(c.seated_on(), None, "walks there first");
    run(&mut c, 8.0);
    assert_eq!(c.seated_on(), Some(WindowId::FLOOR));
    assert_eq!(seen.borrow().state, BodyState::LieOnBelly);
    assert_eq!(c.anchor, vec2(there, floor));
    c.sit_up();
    run(&mut c, 3.0);
    assert!(c.is_free() && c.anchor.y == floor);
    // From a window it jumps down there.
    c.sit_on(WINDOW, vec2(1500.0, 700.0), false);
    run(&mut c, 12.0);
    c.lie_on_floor(vec2(1200.0, floor), FloorPose::Back);
    run(&mut c, 6.0);
    assert_eq!(c.seated_on(), Some(WindowId::FLOOR));
    assert_eq!(c.anchor, vec2(1200.0, floor));
    assert_eq!(seen.borrow().state, BodyState::LieOnBack);
    // Something else there needs no way.
    for (pose, state) in [
        (FloorPose::Front, BodyState::LieOnFront),
        (
            FloorPose::SideAway,
            BodyState::LieOnSide {
                away: true,
                curls: false,
            },
        ),
        (FloorPose::Meditation, BodyState::Meditate),
        (FloorPose::Yoga, BodyState::Yoga),
    ] {
        c.lie_on_floor(vec2(1200.0, floor), pose);
        assert_eq!(seen.borrow().state, state);
        assert_eq!(c.floor_pose(), Some(pose));
        run(&mut c, 0.5);
    }
    // On a window it only lies on its belly.
    c.sit_on(WINDOW, vec2(1500.0, 700.0), true);
    run(&mut c, 8.0);
    assert_eq!(seen.borrow().state, BodyState::LieOnBelly);
    assert_eq!(c.floor_pose(), None);
}

#[test]
fn on_its_side_it_curls_up_after_a_while() {
    let (mut c, seen) = controller_and_rig();
    c.lie_on_floor(c.anchor, FloorPose::Side);
    let side = |curls| BodyState::LieOnSide { away: false, curls };
    run(&mut c, 15.0);
    assert_eq!(seen.borrow().state, side(false));
    run(&mut c, 20.0);
    assert_eq!(seen.borrow().state, side(true));
    run(&mut c, 45.0);
    assert_eq!(seen.borrow().state, side(false), "and looks up again");
}

#[test]
fn lies_on_a_window_and_sits_up() {
    let (mut c, seen) = controller_and_rig();
    let seat = vec2(1500.0, 700.0);
    c.sit_on(WINDOW, seat, true);
    run(&mut c, 12.0);
    assert!(c.lies_on_window() && c.is_at_rest());
    assert_eq!(seen.borrow().state, BodyState::LieOnBelly);
    assert_eq!(c.anchor, seat, "nothing hangs down");
    c.sit_up();
    assert_eq!(seen.borrow().state, BodyState::Sit);
    assert!(c.anchor.y > seat.y && c.seat_px() == seat);
}

#[test]
fn looks_where_it_goes_before_it_sets_off() {
    let (mut c, seen) = controller_and_rig();
    let from = c.anchor;
    c.move_to(from - vec2(600.0, 0.0), Locomotion::Walk, 200.0);
    run(&mut c, 0.2);
    assert!(c.is_walking() && !c.is_stepping());
    assert_eq!(c.anchor, from);
    assert_eq!(
        (seen.borrow().facing, seen.borrow().state),
        (-1.0, BodyState::Idle)
    );
    run(&mut c, 0.2);
    assert!(c.anchor.x < from.x && c.is_stepping());
    assert_eq!(seen.borrow().state, BodyState::Walk);
}

#[test]
fn sets_off_at_once_for_a_short_way_in_a_hurry_and_in_the_air() {
    for (way, locomotion, hurries) in [
        (100.0, Locomotion::Walk, false),
        (600.0, Locomotion::Walk, true),
        (600.0, Locomotion::Float, false),
    ] {
        let mut c = controller();
        let from = c.anchor;
        let to = from - vec2(way, 0.0);
        if hurries {
            c.hurry_to(to, 200.0);
        } else {
            c.move_to(to, locomotion, 200.0);
        }
        run(&mut c, 0.1);
        assert!(c.anchor.x < from.x, "{way} {locomotion:?}");
    }
}

#[test]
fn the_steps_follow_its_speed() {
    let (mut c, seen) = controller_and_rig();
    let ppm = c.space.pixels_per_meter();
    c.move_to(c.anchor - vec2(600.0, 0.0), Locomotion::Walk, 190.0);
    run(&mut c, 0.35);
    let early = seen.borrow().walk_speed;
    assert!(early > 0.05 && early * ppm < 100.0, "{early}");
    run(&mut c, 1.0);
    let full = seen.borrow().walk_speed * ppm;
    assert!((full - 190.0).abs() < 0.1, "{full}");
}

#[test]
fn brakes_before_it_turns_back() {
    let (mut c, seen) = controller_and_rig();
    let from = c.anchor;
    c.move_to(from - vec2(900.0, 0.0), Locomotion::Walk, 300.0);
    run(&mut c, 1.0);
    let turns_at = c.anchor.x;
    c.move_to(from, Locomotion::Walk, 300.0);
    c.update(DT);
    assert!(c.anchor.x < turns_at, "still carried on");
    assert_eq!(seen.borrow().facing, -1.0);
    run(&mut c, 0.3);
    assert_eq!(seen.borrow().facing, 1.0);
    run(&mut c, 4.0);
    assert_eq!(c.anchor, from);
    assert_eq!(c.take_events(), [Event::Arrived]);
}

#[test]
fn a_target_named_again_every_frame_does_not_slow_it_down() {
    let mut c = controller();
    let from = c.anchor;
    let to = from - vec2(1500.0, 0.0);
    for _ in 0..120 {
        c.move_to(to, Locomotion::Walk, 300.0);
        c.update(DT);
    }
    let way = from.x - c.anchor.x;
    assert!(way > 300.0 * 1.5, "{way}");
}

/// Climbs a ladder at the right corner until `up` is reached.
fn on_the_ladder(
    up: f32,
) -> (
    Controller,
    std::rc::Rc<std::cell::RefCell<crate::test_rig::Seen>>,
) {
    let (mut c, seen) = controller_and_rig();
    let floor = c.space.layout.floor_at(vec2(1500.0, 900.0));
    let edge = floor - 2.6 * c.height_px();
    c.climb_onto(WINDOW, vec2(1500.0, edge), false, vec2(1800.0, edge), 600.0);
    assert_eq!(c.perch.state, Perch::Ladder);
    for _ in 0..1800 {
        c.update(DT);
        if c.anchor.y < floor - up * c.height_px() {
            return (c, seen);
        }
    }
    panic!("it does not get up there: {}", c.anchor);
}

#[test]
fn climbs_a_ladder_onto_a_window() {
    let (mut c, seen) = on_the_ladder(1.0);
    assert_eq!(seen.borrow().state, BodyState::Climb);
    assert!(seen.borrow().tilt < -0.1, "leans like the ladder");
    assert!(!c.ladder_props().is_empty() && c.is_lively());
    assert_eq!(c.seated_on(), None, "not there yet");
    run(&mut c, 12.0);
    assert_eq!(c.seated_on(), Some(WINDOW));
    assert_eq!(seen.borrow().state, BodyState::Sit);
    assert!(c.perch.state == Perch::Seated && c.ladder_props().is_empty());
    assert!((c.seat_px() - c.perch.seat).length() < 1.0);
    assert!(seen.borrow().tilt.abs() < 0.01 && seen.borrow().hands.2 < 0.01);
}

#[test]
fn its_window_stands_still_on_the_ladder() {
    for side in [-1.0, 1.0] {
        let mut c = controller();
        let height = c.height_px();
        let floor = c.space.layout.floor_at(vec2(1500.0, 900.0));
        let edge = floor - 2.6 * height;
        c.space
            .follow_with(vec2(1.6, 2.2) * height, vec2(0.8, 1.6) * height);
        let corner = vec2(1500.0 + side * 300.0, edge);
        c.climb_onto(WINDOW, vec2(1500.0, edge), false, corner, 600.0);
        let mut places = Vec::new();
        for _ in 0..1800 {
            c.space.show_also(None);
            c.update(DT);
            if !c.ladder_props().is_empty() {
                places.push(c.space.window_px());
            }
        }
        assert_eq!(c.seated_on(), Some(WINDOW));
        places.dedup();
        assert!(places.len() <= 2, "side {side}: {places:?}");
    }
}

#[test]
fn falls_with_the_ladder_if_the_window_goes_away() {
    let fell = |c: &mut Controller| {
        let floor = c.space.layout.floor_at(c.anchor);
        let mut lost = 0;
        for _ in 0..720 {
            c.update(DT);
            lost += (c.take_events().iter())
                .filter(|e| matches!(e, Event::SupportLost(Loss::Fell)))
                .count();
        }
        assert_eq!(lost, 1);
        assert!(!c.is_seat_bound() && c.ladder_props().is_empty());
        assert_eq!(c.anchor.y, floor);
    };
    // Closed.
    let (mut c, _) = on_the_ladder(0.8);
    c.lose_support(false);
    assert_eq!(c.perch.state, Perch::Ladder, "the ladder has to fall first");
    fell(&mut c);
    // Moved away.
    let (mut c, _) = on_the_ladder(0.8);
    let seat = c.perch.seat;
    c.move_seat(WINDOW, seat - vec2(900.0, 0.0));
    fell(&mut c);
    // A little further it only leans over more.
    let (mut c, _) = on_the_ladder(0.8);
    c.move_seat(WINDOW, c.perch.seat - vec2(20.0, 0.0));
    run(&mut c, 14.0);
    assert_eq!(c.seated_on(), Some(WINDOW));
}

#[test]
fn needs_no_ladder_for_a_low_window() {
    let mut c = controller();
    let floor = c.space.layout.floor_at(vec2(1500.0, 900.0));
    let low = floor - 0.3 * c.legs_px();
    c.climb_onto(WINDOW, vec2(1500.0, low), false, vec2(1800.0, low), 200.0);
    assert_eq!(c.perch.state, Perch::Approach);
    run(&mut c, 9.0);
    assert_eq!(c.seated_on(), Some(WINDOW));
    assert!(c.perch.crossed && (c.anchor.y - low).abs() < 1.0);
    // With room below it lets its legs hang down, and pulls them up again.
    c.move_seat(WINDOW, vec2(1500.0, floor - 1.5 * c.legs_px()));
    assert!(!c.perch.crossed);
    c.move_seat(WINDOW, vec2(1500.0, low));
    assert!(c.perch.crossed);
    // Taken from the ladder.
    let (mut c, seen) = on_the_ladder(0.6);
    c.pick_up(c.anchor);
    run(&mut c, 0.3);
    assert!(seen.borrow().hands.2 < 0.01);
    c.let_go();
    run(&mut c, 5.0);
    assert!(c.is_free() && c.ladder_props().is_empty());
}

/// Whatever it is at, a new seat is reached, and so is a climb with a ladder.
#[test]
fn reaches_a_new_seat_at_any_moment() {
    const OTHER: WindowId = WindowId(8);
    let mut lost = Vec::new();
    for (name, ladder, leaves) in [
        ("leap", false, false),
        ("leap after leaving", false, true),
        ("ladder after leaving", true, true),
    ] {
        for step in 0_u8..40 {
            let wait = f32::from(step) * 0.1;
            let mut c = controller();
            let floor = c.space.layout.floor_at(vec2(1500.0, 900.0));
            let edge = floor - 2.6 * c.height_px();
            c.sit_on(OTHER, vec2(900.0, floor - 1.8 * c.height_px()), false);
            if leaves {
                run(&mut c, 12.0);
                assert_eq!(c.seated_on(), Some(OTHER));
                c.leave_seat();
            }
            run(&mut c, if leaves { wait } else { wait * 2.0 });
            if ladder {
                c.climb_onto(WINDOW, vec2(1500.0, edge), false, vec2(1800.0, edge), 600.0);
            } else {
                c.sit_on(WINDOW, vec2(1500.0, edge), false);
            }
            run(&mut c, if ladder { 40.0 } else { 14.0 });
            if c.seated_on() != Some(WINDOW) {
                lost.push((name, wait));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}
