//! What the behaviour may ask of a figure, and what the renderer gets.

use std::path::PathBuf;

use glam::{Affine3A, Mat4, Vec3};

use crate::model::MaterialState;

/// Locomotion / body states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BodyState {
    #[default]
    Idle,
    Walk,
    Float,
    Strain,
    /// Carried by the user.
    Held,
    /// Falls after being let go.
    Fall,
    /// Just landed.
    Land,
    /// Jumps up to a seat.
    Jump,
    Sit,
    /// Hangs from its hands; hands and feet are placed by the controller.
    Climb,
    /// Lies in bed, see [`Rig::set_tilt`].
    Lie,
    /// Sits on the floor, its back against something.
    SitOnFloor,
    /// Stands with crossed arms and ankles, its left or right shoulder against
    /// something; [`Rig::set_tilt`] leans it there.
    LeanLeft,
    LeanRight,
    /// Lies on its belly, the chin in its hands, the head where it faces.
    LieOnBelly,
    /// Lies on its back on a sofa, propped up against its arm, the feet where
    /// it faces.
    Recline,
    /// Lies flat on its back, the feet where it faces.
    LieOnBack,
    /// Lies flat on its belly, the cheek on its hands, the head where it faces.
    LieOnFront,
    /// Lies on its side, the feet where it faces. Facing the user or `away`
    /// from them, propped up on an elbow or curled up (`curls`) to sleep.
    LieOnSide {
        away: bool,
        curls: bool,
    },
    /// Sits cross-legged, the hands on its knees.
    SitCrossed,
    /// The same with a straight back and open hands.
    Meditate,
    /// Goes from one yoga pose to the next.
    Yoga,
}

/// One frame of the figure, ready to be drawn.
#[derive(Debug, Clone, Default)]
pub struct Pose {
    /// Model space -> world.
    pub root: Affine3A,
    /// Every node in model space (index = node of the model).
    pub globals: Vec<Affine3A>,
    /// Morph weights per mesh instance of the model.
    pub morphs: Vec<Vec<f32>>,
    /// Per material of the model; may be empty (= as in the file).
    pub materials: Vec<MaterialState>,
    /// Per primitive of the model: it is not there. May be empty (= all of
    /// the look the file starts with are).
    pub hidden: Vec<bool>,
    /// Shoes that stand beside it, see [`Rig::leave_shoes`].
    pub left: Option<Left>,
    /// Red cheeks.
    pub blush: Option<Blush>,
}

/// Where the skin of the face turns red, and how much.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blush {
    /// World -> cheeks: they lie at `(+-apart, 0)` and are about 1 large there,
    /// z points out of the face.
    pub into: Affine3A,
    pub apart: f32,
    /// Material of the model that is the skin.
    pub material: usize,
    /// `0.0..=1.0`.
    pub strength: f32,
}

/// Parts of the model that stay somewhere, as they lie in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    /// Model space -> world.
    pub root: Affine3A,
    /// Primitives of the model.
    pub primitives: Vec<usize>,
}

impl Pose {
    #[must_use]
    pub fn node_to_world(&self, node: usize) -> Mat4 {
        Mat4::from(self.root * self.globals[node])
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    #[must_use]
    pub fn of(points: &[Vec3]) -> Option<Self> {
        let first = *points.first()?;
        Some(points.iter().fold(
            Self {
                min: first,
                max: first,
            },
            |b, p| Self {
                min: b.min.min(*p),
                max: b.max.max(*p),
            },
        ))
    }

    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    #[must_use]
    pub fn grow(self, by: f32) -> Self {
        Self {
            min: self.min - by,
            max: self.max + by,
        }
    }

    #[must_use]
    pub fn corners(&self) -> [Vec3; 8] {
        std::array::from_fn(|i| {
            Vec3::new(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            )
        })
    }
}

/// Radius of a private zone compared to the height.
pub(crate) const PRIVATE_SHARE: f32 = 0.05;

/// Everything the behaviour asks of a figure. World units are meters, the
/// figure stands with its feet at `set_position`.
///
/// Names of expressions are those of the protocol (`happy`, `strain`, ...),
/// of visemes `sil, aa, ih, ou, ee, oh`, of gestures `wave`, `stretch`, ...
/// (snake case, as in the protocol; plus `eat`).
pub trait Rig {
    fn set_position(&mut self, feet: Vec3);
    fn position(&self) -> Vec3;

    /// Standing height.
    fn height(&self) -> f32;
    /// Height of the hands above the feet when the arms reach forward.
    fn hand_height(&self) -> f32 {
        self.height() * 0.62
    }
    /// Horizontal distance from the root to the hands when the arms reach forward.
    fn reach(&self) -> f32 {
        self.height() * 0.28
    }
    /// Height of the seat above the root while sitting.
    fn seat_height(&self) -> f32 {
        self.height() * 0.28
    }
    /// Height of the hips above the root while standing.
    fn hips_height(&self) -> f32 {
        self.height() * 0.53
    }
    /// Box for clicks and the bounds told to the daemon, world space.
    fn world_aabb(&self) -> Aabb {
        let (h, at) = (self.height(), self.position());
        Aabb {
            min: at + Vec3::new(-h * 0.2, 0.0, -h * 0.1),
            max: at + Vec3::new(h * 0.2, h, h * 0.1),
        }
    }
    /// Box around everything drawn, stretched arms included.
    fn visible_aabb(&self) -> Aabb {
        self.world_aabb()
    }
    /// Convex pieces (points in world space) that together cover everything drawn.
    fn shape(&self) -> Vec<Vec<Vec3>> {
        vec![self.visible_aabb().corners().to_vec()]
    }
    fn eye_position(&self) -> Vec3 {
        self.position() + Vec3::Y * self.height() * 0.9
    }

    /// The middle of a hand as posed by the last `update`, world space: at rest
    /// (T-pose, palms down) without rotation, so y points out of its back.
    fn hand_frame(&self, is_left: bool) -> Affine3A {
        let h = self.height();
        let x = if is_left { 0.07 } else { -0.07 };
        Affine3A::from_translation(self.position() + Vec3::new(x, 0.72, 0.17) * h)
    }

    /// Left and right ankle as posed by the last `update`, world space, if it
    /// has any.
    fn feet(&self) -> Option<[Vec3; 2]> {
        None
    }

    /// Where every part of its body is; empty if nobody knows.
    fn places(&self) -> Vec<crate::parts::Place> {
        Vec::new()
    }

    /// Where nobody wants to be stroked: middles and radii, world space.
    fn private_zones(&self) -> Vec<(Vec3, f32)> {
        let h = self.height();
        vec![(self.position() + Vec3::Y * h * 0.5, h * PRIVATE_SHARE)]
    }

    /// -1 = faces screen-left, 1 = screen-right, 0 = the user.
    /// -1 to the left of the screen, 0 to the viewer, 1 to the right, 2 or -2
    /// away from the viewer.
    fn set_facing(&mut self, direction: f32);
    fn set_expression(&mut self, name: &str, weight: f32);
    /// Sets this viseme and resets the others.
    fn set_viseme(&mut self, name: &str, weight: f32);
    /// Where the eyes look, and the head too as long as it has no target of
    /// its own.
    fn set_look_target(&mut self, target: Vec3, weight: f32);
    /// Turns the head as if it looked there, while the eyes stay on theirs;
    /// `None`: it goes with the eyes.
    fn set_head_target(&mut self, target: Option<Vec3>) {
        let _ = target;
    }
    /// Palms in world space.
    fn set_hand_targets(&mut self, left: Vec3, right: Vec3, weight: f32);
    /// Closes a hand around something, after [`Self::set_hand_targets`], which
    /// opens both again.
    fn set_grip(&mut self, is_left: bool, grip: Grip) {
        let _ = (is_left, grip);
    }
    /// How far the elbows go out to the sides instead of down, `0.0..=1.0`, after
    /// [`Self::set_hand_targets`], which lets them hang again.
    fn set_elbows(&mut self, out: f32) {
        let _ = out;
    }
    /// Somebody pulls at a hand or a foot; `None`: nobody does.
    fn set_pull(&mut self, pull: Option<crate::pulled::Pull>) {
        let _ = pull;
    }
    /// Ankles in world space.
    fn set_sole_targets(&mut self, left: Vec3, right: Vec3, weight: f32);
    /// With [`BodyState::Lie`] and feet that are placed: how far its skirt lies
    /// as on a seat (`0.0..=1.0`), and how far its toes point up from where the
    /// body faces (radians).
    fn set_folded(&mut self, seated: f32, toes: f32) {
        let _ = (seated, toes);
    }
    /// 0 standing, 1 crouching, 1.6 squatting deeply; the feet stay.
    fn set_crouch(&mut self, amount: f32);
    /// Lean -1..1 (positive = into the facing direction), strain 0..1.
    fn set_effort(&mut self, lean: f32, strain: f32);
    fn set_body_state(&mut self, state: BodyState);
    /// It lies on something, on whatever side, and sits up to eat.
    fn lies(&self) -> bool {
        false
    }
    /// So that the steps match the way (m/s); negative: it goes backwards.
    fn set_walk_speed(&mut self, meters_per_s: f32);
    /// About -1 (out) .. 1 (in).
    fn set_breath(&mut self, breath: f32);
    /// Blossom in the hair (a name of the protocol's colors), `""` takes it out.
    fn set_blossom(&mut self, color: &str);
    /// Something to wear on the head (a name of the protocol's accessories);
    /// `""` and `none` take it off.
    fn set_accessory(&mut self, name: &str);
    /// Something to wear from a file, instead of the accessory.
    fn set_thing(&mut self, thing: Option<std::sync::Arc<crate::thing::Thing>>) {
        let _ = thing;
    }
    /// What it can take off, put on or change by itself.
    fn wardrobe(&self) -> Vec<crate::Garment> {
        Vec::new()
    }
    /// Dresses as its file has it, except for these: id and whether it is on.
    fn dress(&mut self, wishes: &std::collections::BTreeMap<String, bool>) {
        let _ = wishes;
    }
    /// Puts on pajamas instead of its clothes, if there are some for it.
    fn set_pajamas(&mut self, is_on: bool) {
        let _ = is_on;
    }
    /// The shoes it took off stand on the floor there (world space), turned by
    /// this angle around the vertical axis. `None`: nowhere.
    fn leave_shoes(&mut self, at: Option<(Vec3, f32)>) {
        let _ = at;
    }
    /// More dances: `.vrma` files.
    fn add_dances(&mut self, files: &[PathBuf]);
    /// Chooses the next dance: the length of its clip in seconds, 0 if it
    /// dances by itself.
    fn choose_dance(&mut self) -> f32;
    /// Dances by itself to this beat, unless a dance from a file is running;
    /// `None`: it stops. Tell it in every frame.
    fn set_dancing(&mut self, beat: Option<crate::dancing::Beat>) {
        let _ = beat;
    }
    /// Running gesture and its time in seconds, `""` = none.
    fn set_gesture(&mut self, gesture: &str, time: f32);
    /// Where its hands touch a friend during a gesture that greets, world space.
    fn set_meeting(&mut self, at: Option<Vec3>) {
        let _ = at;
    }
    /// Where a hand touches the glass between it and the user, world space, see
    /// [`crate::glass`].
    fn set_glass(&mut self, at: Option<Vec3>) {
        let _ = at;
    }
    /// How far the tongue is out, 0 to 1.
    fn set_tongue(&mut self, out: f32) {
        let _ = out;
    }
    /// Where a joint is right now, world space; `None` if the figure has none.
    fn joint(&self, joint: crate::ragdoll::Joint) -> Option<Vec3> {
        self.make_ragdoll(Vec3::ZERO).map(|doll| doll.at(joint))
    }
    /// The body as a ragdoll in its present pose, moving with `velocity`.
    fn make_ragdoll(&self, velocity: Vec3) -> Option<crate::ragdoll::Ragdoll>;
    /// Lets the body follow the ragdoll by `weight`; `None` = not at all.
    fn set_ragdoll(&mut self, doll: Option<&crate::ragdoll::Ragdoll>, weight: f32);
    /// Pendulum angle in radians while carried (positive = feet to screen-right).
    fn set_swing(&mut self, angle: f32);
    /// Tips the whole figure over around its feet, in radians (positive = head
    /// to screen-right).
    fn set_tilt(&mut self, angle: f32);
    /// Squashed from both sides to this share of its width, and a little taller
    /// for it; 1 = as usual. Only the picture: joints and targets stay where
    /// they would be without.
    fn set_squash(&mut self, width: f32) {
        let _ = width;
    }
    fn set_talking(&mut self, talking: bool);
    /// Small movements of a talk on top of everything else, until the next call.
    fn set_talk(&mut self, talk: &crate::talking::Talk) {
        let _ = talk;
    }
    /// Nothing below its feet, whatever it does there: wings have to beat.
    fn set_airborne(&mut self, airborne: bool) {
        let _ = airborne;
    }
    fn set_mood(&mut self, label: &str, energy: f32);

    /// Small things it wears (blossom, hat, glasses), as posed by the last `update`.
    fn props(&self) -> Vec<Prop> {
        Vec::new()
    }

    /// Advances animation, IK and springs and computes the pose.
    fn update(&mut self, delta: f32);
    fn pose(&self) -> &Pose;
    /// The model that `pose` belongs to; the renderer uploads it once.
    fn model(&self) -> &crate::Model;
}

/// How a hand holds something, world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grip {
    /// Where the hand points.
    pub fingers: Vec3,
    /// Where the palm faces: to what it holds.
    pub palm: Vec3,
    /// How much of this counts, `0.0..=1.0`.
    pub weight: f32,
    /// 0 = the fingers lie flat on it, 1 = closed around a handle.
    pub curl: f32,
}

/// Small things beside the figure (rope, peg, hammer), world space.
#[derive(Debug, Clone)]
pub struct Prop {
    pub shape: PropShape,
    /// The shapes are 1 m large and centered; cylinders stand along Y.
    pub transform: Affine3A,
    /// sRGB color with alpha.
    pub color: [f32; 4],
}

/// Opacity of something that shines by itself, whatever the light: a screen.
pub const GLOWS: f32 = 2.0;

#[derive(Debug, Clone)]
pub enum PropShape {
    /// A softly squared cushion with rounded edges.
    Cushion,
    /// Right half of a unit disc in the XY plane.
    HalfDisc,
    Sphere,
    Cylinder,
    Cube,
    /// A disc that faces the viewer and fades to its rim, without light or
    /// shade: shadows and glows.
    Soft,
    /// A tube along these points (world space, `transform` is ignored).
    Tube {
        points: Vec<Vec3>,
        radius: f32,
    },
    /// From a file, in meters.
    Mesh(std::sync::Arc<PropMesh>),
}

/// Triangles in one color, or with a color for each corner.
#[derive(Debug, Clone, Default)]
pub struct PropMesh {
    pub positions: Vec<Vec3>,
    /// As many as `positions`.
    pub normals: Vec<Vec3>,
    /// sRGB, as many as `positions`, multiplied with the color of the prop; empty:
    /// that color alone.
    pub colors: Vec<[f32; 3]>,
    /// Opacity, as many as `positions`, multiplied with that of the prop; empty:
    /// that alone. The prop itself must not be opaque then.
    pub alphas: Vec<f32>,
    pub indices: Vec<u32>,
}
