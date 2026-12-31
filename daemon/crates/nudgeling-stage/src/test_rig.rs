//! A figure without a body: notes what the behaviour asks of it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use glam::{Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Pose, Rig};
use nudgeling_figure::{Joint, Model, Ragdoll};
use nudgeling_protocol::ScreenRect;

use crate::controller::Controller;
use crate::layout::{Layout, Screen};
use crate::space::Space;

pub const DT: f32 = 1.0 / 60.0;

/// What it was asked for last.
#[derive(Debug, Default)]
pub struct Seen {
    /// Where its shoes stand.
    pub shoes: Option<Vec3>,
    pub position: Vec3,
    pub state: BodyState,
    /// How often that changed.
    pub states: usize,
    pub airborne: bool,
    pub facing: f32,
    pub crouch: f32,
    pub hands: (Vec3, Vec3, f32),
    pub look: (Vec3, f32),
    pub head: Option<Vec3>,
    pub talk: nudgeling_figure::talking::Talk,
    pub viseme: (String, f32),
    pub gesture: String,
    pub mood: String,
    pub blossom: String,
    pub accessory: String,
    pub dances: usize,
    pub dancing: Option<nudgeling_figure::dancing::Beat>,
    pub wishes: std::collections::BTreeMap<String, bool>,
    pub talking: bool,
    pub tilt: f32,
    /// Pace of the steps (m/s).
    pub walk_speed: f32,
    pub pajamas: bool,
    /// 0 until it was squashed.
    pub squash: f32,
    /// Set by a test: it lies on something.
    pub lies: bool,
}

#[derive(Debug)]
pub struct TestRig {
    seen: Rc<RefCell<Seen>>,
    pose: Pose,
    model: Model,
    height: f32,
}

impl TestRig {
    pub fn tall(height: f32) -> Self {
        Self {
            seen: Rc::default(),
            pose: Pose::default(),
            model: Model::default(),
            height,
        }
    }

    pub fn seen(&self) -> Rc<RefCell<Seen>> {
        Rc::clone(&self.seen)
    }
}

impl Rig for TestRig {
    fn set_position(&mut self, feet: Vec3) {
        self.seen.borrow_mut().position = feet;
    }
    fn position(&self) -> Vec3 {
        self.seen.borrow().position
    }
    fn height(&self) -> f32 {
        self.height
    }
    fn set_facing(&mut self, direction: f32) {
        self.seen.borrow_mut().facing = direction;
    }
    fn set_expression(&mut self, _: &str, _: f32) {}
    fn set_viseme(&mut self, name: &str, weight: f32) {
        self.seen.borrow_mut().viseme = (name.to_owned(), weight);
    }
    fn set_look_target(&mut self, target: Vec3, weight: f32) {
        self.seen.borrow_mut().look = (target, weight);
    }
    fn set_head_target(&mut self, target: Option<Vec3>) {
        self.seen.borrow_mut().head = target;
    }
    fn set_talk(&mut self, talk: &nudgeling_figure::talking::Talk) {
        self.seen.borrow_mut().talk = *talk;
    }
    fn set_hand_targets(&mut self, left: Vec3, right: Vec3, weight: f32) {
        self.seen.borrow_mut().hands = (left, right, weight);
    }
    fn set_sole_targets(&mut self, _: Vec3, _: Vec3, _: f32) {}
    fn set_crouch(&mut self, amount: f32) {
        self.seen.borrow_mut().crouch = amount;
    }
    fn lies(&self) -> bool {
        self.seen.borrow().lies
    }
    fn set_effort(&mut self, _: f32, _: f32) {}
    fn set_body_state(&mut self, state: BodyState) {
        let mut seen = self.seen.borrow_mut();
        seen.states += usize::from(seen.state != state);
        seen.state = state;
    }
    fn set_walk_speed(&mut self, meters_per_s: f32) {
        self.seen.borrow_mut().walk_speed = meters_per_s;
    }
    fn set_breath(&mut self, _: f32) {}
    fn set_blossom(&mut self, color: &str) {
        self.seen.borrow_mut().blossom = color.to_owned();
    }
    fn set_accessory(&mut self, name: &str) {
        self.seen.borrow_mut().accessory = name.to_owned();
    }
    fn wardrobe(&self) -> Vec<nudgeling_figure::Garment> {
        let garment = |id: &str, is_look| nudgeling_figure::Garment {
            id: id.into(),
            title: id.into(),
            is_on: self.seen.borrow().wishes.get(id).copied().unwrap_or(true),
            is_needed: false,
            is_look,
        };
        vec![
            garment("day", true),
            garment("night", true),
            garment("hat", false),
            garment("shoes", false),
        ]
    }
    fn dress(&mut self, wishes: &std::collections::BTreeMap<String, bool>) {
        self.seen.borrow_mut().wishes.clone_from(wishes);
    }
    fn set_pajamas(&mut self, is_on: bool) {
        self.seen.borrow_mut().pajamas = is_on;
    }
    fn leave_shoes(&mut self, at: Option<(Vec3, f32)>) {
        self.seen.borrow_mut().shoes = at.map(|(at, _)| at);
    }
    fn add_dances(&mut self, files: &[PathBuf]) {
        self.seen.borrow_mut().dances = files.len();
    }
    fn choose_dance(&mut self) -> f32 {
        0.0
    }
    fn set_dancing(&mut self, beat: Option<nudgeling_figure::dancing::Beat>) {
        self.seen.borrow_mut().dancing = beat;
    }
    fn set_gesture(&mut self, gesture: &str, _: f32) {
        self.seen.borrow_mut().gesture = gesture.to_owned();
    }
    fn make_ragdoll(&self, velocity: Vec3) -> Option<Ragdoll> {
        let mut body = [Vec3::ZERO; Joint::ALL.len()];
        for (joint, x, y) in [
            (Joint::Hips, 0.0, 0.88),
            (Joint::Chest, 0.0, 1.1),
            (Joint::Neck, 0.0, 1.35),
            (Joint::HeadTop, 0.0, 1.6),
            (Joint::LShoulder, 0.12, 1.3),
            (Joint::RShoulder, -0.12, 1.3),
            (Joint::LHip, 0.08, 0.83),
            (Joint::RHip, -0.08, 0.83),
            (Joint::LHand, 0.3, 0.85),
            (Joint::RHand, -0.3, 0.85),
            (Joint::LFoot, 0.08, 0.08),
            (Joint::RFoot, -0.08, 0.08),
        ] {
            body[joint.index()] = vec3(x, y, 0.0) * (self.height() / 1.6);
        }
        let now = body.map(|p| p + self.position());
        let (arm, leg) = (vec2(0.24, 0.23), vec2(0.37, 0.38));
        Some(Ragdoll::new(&body, &now, velocity, self.height(), arm, leg))
    }
    fn set_ragdoll(&mut self, _: Option<&Ragdoll>, _: f32) {}
    fn set_swing(&mut self, _: f32) {}
    fn set_tilt(&mut self, angle: f32) {
        self.seen.borrow_mut().tilt = angle;
    }
    fn set_squash(&mut self, width: f32) {
        self.seen.borrow_mut().squash = width;
    }
    fn set_airborne(&mut self, airborne: bool) {
        self.seen.borrow_mut().airborne = airborne;
    }
    fn set_talking(&mut self, talking: bool) {
        self.seen.borrow_mut().talking = talking;
    }
    fn set_mood(&mut self, label: &str, _: f32) {
        self.seen.borrow_mut().mood = label.to_owned();
    }
    fn update(&mut self, _: f32) {}
    fn pose(&self) -> &Pose {
        &self.pose
    }
    fn model(&self) -> &Model {
        &self.model
    }
}

/// The primary monitor, and a smaller one to the left of it.
pub fn two_screens() -> Layout {
    Layout::new(vec![
        Screen {
            rect: ScreenRect::new(0, 0, 2560, 1600),
            floor: 1540.0,
        },
        Screen {
            rect: ScreenRect::new(-2400, 0, 2400, 1350),
            floor: 1290.0,
        },
    ])
    .expect("two screens")
}

pub fn controller_and_rig() -> (Controller, Rc<RefCell<Seen>>) {
    let mut space = Space::new(two_screens(), 190.0, 30.0);
    space.follow_with(vec2(892.0, 768.0), vec2(446.0, 616.0));
    let rig = TestRig::tall(1.6);
    let seen = rig.seen();
    (
        Controller::new(space, Box::new(rig), PathBuf::from("test.vrm")),
        seen,
    )
}

pub fn controller() -> Controller {
    controller_and_rig().0
}

pub fn run(c: &mut Controller, seconds: f32) {
    for _ in 0..(seconds / DT).round() as usize {
        c.update(DT);
    }
}

pub fn near(a: Vec2, b: Vec2) -> bool {
    a.distance(b) < 0.02
}

/// Snowwhite after a while in this state.
pub fn snowwhite(state: BodyState) -> Controller {
    use nudgeling_figure::avatar::Avatar;
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../avatars/snowwhite_oakheart.vrm");
    let model = nudgeling_figure::load_file(&file).expect("bundled Snowwhite");
    let mut avatar = Avatar::new(model).expect("rig");
    avatar.set_body_state(state);
    for _ in 0..180 {
        avatar.update(1.0 / 60.0);
    }
    let mut space = Space::new(two_screens(), 700.0, 30.0);
    space.follow_with(vec2(892.0, 768.0), vec2(446.0, 1200.0));
    Controller::new(space, Box::new(avatar), file)
}
