//! A figure that moves: clips, IK, constraints and springs, in this order
//! every frame, each on top of the one before.

use std::f32::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;
use std::sync::OnceLock;

use glam::{Affine3A, Quat, Vec3};

use crate::accessory::Head;
use crate::blossom::Blossom;
use crate::blush::Cheeks;
use crate::body::{Body, Role};
use crate::bones::HumanBone as B;
use crate::clip::ClipError;
use crate::comic::{self, Comic, DRAWN};
use crate::constraints::Constraints;
use crate::dancing::{self, Beat, Posed};
use crate::doll_pose::{self, DollPose};
use crate::ease::{lerp_angle, move_toward, smoothstep, wrap_angle};
use crate::faces::Faces;
use crate::flow::Flows;
use crate::gesture::{Gesture, toes};
use crate::hoop::Hoop;
use crate::ik::{Ik, Reach};
use crate::lounge::Lounging;
use crate::model::{Material, Model, NodeId};
use crate::moves::Tumble;
use crate::pajamas::Pajamas;
use crate::passing::{Manner, Passing};
use crate::pulled::Pull;
use crate::ragdoll::{Joint, Ragdoll};
use crate::rig::{Aabb, BodyState, Grip, Left, PRIVATE_SHARE, Pose, Prop, Rig};
use crate::rising::Rising;
use crate::rng::Rng;
use crate::shape::BodyShape;
use crate::skeleton::Skeleton;
use crate::springs::{Springs, Whirl};
use crate::stance::{self, Stance};
use crate::talking::Talk;
use crate::tongue::Tongue;
use crate::touch::Touch;
use crate::wardrobe::Wardrobe;
use crate::wings::Wish;

/// The head bone sits this far up the body.
/// Where it faces at most while it sits up to eat (1 = to the side).
const SITS_UP_FACING: f32 = 0.22;
const HEAD_SHARE: f32 = 0.88;
/// From the hips down to the seat (share of the body height).
const SEAT_BELOW_HIPS: f32 = 0.05;
/// The walk clip is never played slower or faster than this.
const WALK_TEMPO: (f32, f32) = (0.6, 2.2);
/// Against something heavy the steps may be that slow.
const HEAVY_TEMPO: f32 = 0.25;
/// Height the body hangs from while carried (share of the body height).
const GRIP_HEIGHT: f32 = 0.85;
/// What is around the bones (share of the body height).
const FLESH: f32 = 0.09;

/// Seconds until the arms go along with its words, or no longer do.
const HANDS_FREE_S: f32 = 0.18;

#[derive(Debug, thiserror::Error)]
pub enum AvatarError {
    #[error("the figure has no bone for {0}")]
    MissingBone(&'static str),
    #[error("a built-in clip is broken: {0}")]
    Clip(#[from] ClipError),
}

#[derive(Debug, Clone)]
pub struct Avatar {
    model: Model,
    skeleton: Skeleton,
    body: Body,
    ik: Ik,
    passing: Passing,
    rising: Rising,
    /// Seen from there while it sits up or lies down, from the ground.
    risen: Option<Affine3A>,
    constraints: Constraints,
    springs: Springs,
    hoop: Option<Hoop>,
    /// Bones of a female chest, if there is one.
    chest: Vec<NodeId>,
    costume: Option<crate::snowwhite::Costume>,
    faces: Faces,
    flows: Flows,
    shape: BodyShape,
    blossom: Option<Blossom>,
    /// Name of the color; empty without a blossom.
    blossom_color: String,
    /// Measured once it wears something.
    head: Option<Head>,
    accessory: String,
    /// Measured once it blushes.
    cheeks: OnceLock<Option<Cheeks>>,
    tongue: OnceLock<Option<Tongue>>,
    tongue_out: f32,
    /// How strongly each of [`DRAWN`] shows, and for how long they moved (s).
    drawn: [f32; DRAWN.len()],
    drawn_s: f32,
    comic: OnceLock<Option<Comic>>,
    blush: f32,
    thing: Option<std::sync::Arc<crate::thing::Thing>>,
    wardrobe: Wardrobe,
    /// `None`: there are none that would fit.
    pajamas: Option<Pajamas>,
    /// Nodes that move the meshes.
    bones: Vec<NodeId>,
    /// Around all bones as posed, model space.
    outline: Option<Aabb>,
    pose: Pose,

    height: f32,
    seat_height: f32,
    clip_walk_speed: f32,

    position: Vec3,
    state: BodyState,
    talking: bool,
    airborne: bool,
    walk_speed: f32,
    dancing: Dancing,
    stance: Stance,
    facing: f32,
    /// Smoothed facing (radians) and the turn of a gesture on top of it.
    yaw: f32,
    turn: f32,
    /// Leans forward around its toes, as for push-ups.
    prone: f32,
    /// Turned over by a flip, a handstand or a cartwheel.
    tumble: Tumble,
    /// How fast it turns over.
    whirls: Vec3,
    /// Leans to its side, losing the balance.
    sway: f32,
    swing: f32,
    tilt: f32,
    /// Share of its usual width.
    squash: f32,
}

impl Avatar {
    /// The model needs at least hips and a head; what else is missing does not move.
    pub fn new(mut model: Model) -> Result<Self, AvatarError> {
        for bone in [B::Hips, B::Head] {
            if model.bone(bone).is_none() {
                return Err(AvatarError::MissingBone(bone.name()));
            }
        }
        let mut skeleton = Skeleton::new(&model);
        let head = skeleton
            .bone(B::Head)
            .map_or(0.0, |n| skeleton.rest_at(n).y);
        let height = if head > 0.01 { head / HEAD_SHARE } else { 1.6 };
        // Before anything counts its shapes.
        comic::sew_cheeks(&mut model, &skeleton, height);
        let body = Body::new(&skeleton)?;
        let clip_walk_speed = body.measure_walk(&mut skeleton);
        let seat_height = body
            .sitting_hips(&skeleton)
            .map_or(height * 0.28, |h| (h - height * SEAT_BELOW_HIPS).max(0.0));
        let mut bones: Vec<NodeId> = model
            .skins
            .iter()
            .flat_map(|s| s.joints.iter().copied())
            .collect();
        bones.extend(model.humanoid.values());
        // The tips of feathers are far from the bones that move them.
        let springs = model.springs.iter().flat_map(|c| &c.joints);
        bones.extend(springs.map(|j| j.node).filter(|n| {
            let name = &model.nodes[*n].name;
            name.contains("Feather")
        }));
        bones.sort_unstable();
        bones.dedup();
        let mut pose = Pose {
            root: Affine3A::IDENTITY,
            globals: skeleton.globals.clone(),
            morphs: model
                .instances
                .iter()
                .map(|i| i.morph_weights.clone())
                .collect(),
            materials: model.materials.iter().map(Material::at_rest).collect(),
            hidden: Vec::new(),
            left: None,
            blush: None,
        };
        let mut ik = Ik::new(&skeleton, height);
        ik.look_at = model.look;
        ik.touch = Touch::measure(&model, &skeleton, height, &[]);
        let hoop = Hoop::new(&model, &skeleton);
        ik.lounge.has_skirt = hoop.is_some();
        let faces = Faces::new(&model);
        let wardrobe = Wardrobe::new(&model, &skeleton, height, &faces);
        // Everything else only knows what the file has.
        let (shape, chest) = (BodyShape::new(&model, &skeleton, &[]), female_chest(&model));
        let flows = Flows::new(&model);
        let pajamas = Pajamas::sew(&mut model, &skeleton, height, &faces, &wardrobe.pieces());
        let known = pose.materials.len();
        let sewn = &model.materials[known..];
        pose.materials.extend(sewn.iter().map(Material::at_rest));
        let missing = model.instances.len() - pose.morphs.len();
        pose.morphs.extend(vec![Vec::new(); missing]);
        let mut out = Self {
            wardrobe,
            pajamas,
            ik,
            passing: Passing::new(&skeleton, height),
            rising: Rising::default(),
            risen: None,
            constraints: Constraints::new(&model, &skeleton),
            costume: crate::snowwhite::Costume::new(&model, &skeleton),
            springs: Springs::new(&model, &skeleton),
            hoop,
            chest,
            faces,
            flows,
            shape,
            blossom: None,
            blossom_color: String::new(),
            head: None,
            accessory: String::new(),
            cheeks: OnceLock::new(),
            tongue: OnceLock::new(),
            tongue_out: 0.0,
            drawn: [0.0; DRAWN.len()],
            drawn_s: 0.0,
            comic: OnceLock::new(),
            blush: 0.0,
            thing: None,
            bones,
            outline: None,
            pose,
            height,
            seat_height,
            clip_walk_speed,
            position: Vec3::ZERO,
            state: BodyState::Idle,
            talking: false,
            airborne: false,
            walk_speed: 1.0,
            dancing: Dancing::default(),
            stance: Stance::default(),
            facing: 0.0,
            yaw: 0.0,
            turn: 0.0,
            prone: 0.0,
            tumble: Tumble::default(),
            whirls: Vec3::ZERO,
            sway: 0.0,
            swing: 0.0,
            tilt: 0.0,
            squash: 1.0,
            model,
            skeleton,
            body,
        };
        out.dress(&std::collections::BTreeMap::new());
        out.update(0.0);
        Ok(out)
    }

    /// Where a bone is in the world, as last posed.
    #[must_use]
    pub fn bone_position(&self, bone: B) -> Option<Vec3> {
        Some(
            self.shown_root()
                .transform_point3(self.skeleton.at(self.skeleton.bone(bone)?)),
        )
    }

    /// Shows what it has on.
    fn wear(&mut self) {
        let mut changes = self.wardrobe.changes(&self.model);
        let skirt = self.hoop.as_ref();
        self.ik.lounge.has_skirt = skirt.is_some_and(|hoop| hoop.is_worn(&changes.hidden));
        if let Some(pajamas) = &self.pajamas {
            pajamas.cover(&mut changes.hidden);
        }
        for (instance, shape, weight) in changes.shapes {
            self.pose.morphs[instance][shape] = weight;
        }
        for (name, weight) in changes.expressions {
            self.faces.set(&name, weight);
        }
        if self.pose.hidden != changes.hidden {
            self.shape = BodyShape::new(&self.model, &self.skeleton, &changes.hidden);
            // A hand lies on the skirt or, without one, on what is below it.
            let hidden = &changes.hidden;
            self.ik.touch = Touch::measure(&self.model, &self.skeleton, self.height, hidden);
            self.pose.hidden = changes.hidden;
        }
    }

    /// How far it is lowered to stand on its soles without shoes.
    fn lifts_off(&self) -> f32 {
        match &self.pajamas {
            Some(pajamas) if pajamas.is_on => pajamas.sole,
            _ => self.wardrobe.lifts_off(),
        }
    }

    fn set_drawn(&mut self, which: usize, weight: f32) {
        self.drawn[which] = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.drawn[which] > 0.0 {
            self.comic.get_or_init(|| {
                let blink = self.faces.binds("blink");
                Comic::fit(&self.model, &self.skeleton, self.height, blink)
            });
        }
    }

    fn set_blush(&mut self, weight: f32) {
        self.blush = weight.clamp(0.0, 1.0);
        if self.blush > 0.0 {
            self.cheeks.get_or_init(|| {
                let head = Head::measure(&self.model, &self.skeleton, self.height)?;
                let glasses = &head.spectacles;
                Cheeks::fit(&self.model, &self.skeleton, head.node, head.middle, glasses)
            });
        }
    }

    /// Rotation around the vertical axis (0 = faces the user, positive = to screen-right).
    #[must_use]
    pub fn yaw(&self) -> f32 {
        self.yaw + self.turn
    }

    /// Model space -> world. Swings around the grip point while carried.
    fn root(&self) -> Affine3A {
        self.upright_root() * self.tumble.place(self.height)
    }

    /// Model space as it is shown -> world.
    fn shown_root(&self) -> Affine3A {
        self.risen.map_or_else(
            || self.root(),
            |risen| Affine3A::from_translation(self.position) * risen,
        )
    }

    /// The same `root`, but to the ground below it.
    fn on_ground(&self, root: &Affine3A) -> Affine3A {
        Affine3A::from_translation(-self.position) * *root
    }

    /// Pressed together around its feet: what is drawn, not how it moves.
    fn squashed(&self) -> Affine3A {
        if self.squash == 1.0 {
            return Affine3A::IDENTITY;
        }
        let size = Vec3::new(self.squash, self.squash.powf(-SQUASH_LIFTS), 1.0);
        Affine3A::from_translation(self.position)
            * Affine3A::from_scale(size)
            * Affine3A::from_translation(-self.position)
    }

    /// The same as if it was not turned over.
    fn upright_root(&self) -> Affine3A {
        let grip = Vec3::Y * self.height * GRIP_HEIGHT;
        let upright = 0.5 + 0.5 * self.tumble.angle().cos();
        let tilted = Affine3A::from_rotation_translation(
            Quat::from_rotation_z(self.sway - self.tilt),
            // Without its shoes it stands on its soles.
            self.position - Vec3::Y * self.lifts_off() * upright,
        );
        tilted
            * Affine3A::from_rotation_translation(Quat::from_rotation_z(self.swing), grip)
            * Affine3A::from_rotation_translation(Quat::from_rotation_y(self.yaw()), -grip)
            * Affine3A::from_rotation_translation(
                Quat::from_rotation_x(self.prone),
                Vec3::Y * self.height * toes(self.prone),
            )
            * (self.ik.lounge).root(self.hips_height(), self.height, self.yaw())
    }

    fn play(&mut self) {
        let role = match self.state {
            BodyState::Idle => match self.ik.gesture {
                Some(Gesture::Dance) => self.body.dance(),
                Some(gesture) if gesture.steps(self.ik.gesture_time) => Role::Step,
                _ if self.talking => Role::Talk,
                _ => Role::Idle,
            },
            BodyState::Walk => Role::Walk,
            BodyState::Float => Role::Float,
            BodyState::Strain => Role::Strain,
            BodyState::Held => Role::Held,
            BodyState::Fall => Role::Fall,
            BodyState::Land => Role::Land,
            BodyState::Jump => Role::Jump,
            BodyState::Sit => Role::Sit,
            // Hands and feet are placed by the controller.
            BodyState::Climb
            | BodyState::Lie
            | BodyState::SitOnFloor
            | BodyState::LeanLeft
            | BodyState::LeanRight
            | BodyState::LieOnBelly
            | BodyState::Recline
            | BodyState::LieOnBack
            | BodyState::LieOnFront
            | BodyState::LieOnSide { .. }
            | BodyState::SitCrossed
            | BodyState::Meditate
            | BodyState::Yoga => Role::Idle,
        };
        self.body.play(role);
    }

    /// What wings do in this state; `None`: whatever they like.
    fn wing_wish(&self) -> Option<Wish> {
        // A limp body, or one that leans in from an edge of the screen.
        if self.ik.doll_weight > 0.5 || self.tilt != 0.0 {
            return Some(Wish::Folded);
        }
        match self.state {
            // Jumps up to an edge or lets go of it: no wings are needed there.
            BodyState::Jump | BodyState::Fall if self.ik.hands.weight > 0.0 => Some(Wish::Folded),
            BodyState::Float | BodyState::Jump | BodyState::Held => Some(Wish::Beat),
            BodyState::Idle | BodyState::Strain if self.airborne => Some(Wish::Beat),
            BodyState::Fall => Some(Wish::Glide),
            BodyState::Walk
            | BodyState::Strain
            | BodyState::Sit
            | BodyState::Climb
            | BodyState::Lie
            | BodyState::SitOnFloor
            | BodyState::LeanLeft
            | BodyState::LeanRight
            | BodyState::LieOnBelly
            | BodyState::Recline
            | BodyState::LieOnFront
            | BodyState::LieOnSide { .. }
            | BodyState::SitCrossed
            | BodyState::Meditate
            | BodyState::Yoga => Some(Wish::Folded),
            // Spread out below it.
            BodyState::LieOnBack => Some(Wish::Open),
            // In the way of a friend's arms.
            BodyState::Idle if self.ik.meeting.is_some() => Some(Wish::Folded),
            BodyState::Idle if self.prone > 0.1 || self.tumble != Tumble::default() => {
                Some(Wish::Folded)
            }
            // Hangs on to something or holds it, such as the edge it peeks over.
            BodyState::Idle if self.ik.hands.weight > 0.5 && self.ik.gesture.is_none() => {
                Some(Wish::Folded)
            }
            BodyState::Land => Some(Wish::Open),
            BodyState::Idle => None,
        }
    }

    /// Moves on in its own dance, or gets out of it.
    fn step_dance(&mut self, delta: f32) {
        let sits = self.state == BodyState::Sit;
        let gesture = self.ik.gesture;
        let time = self.ik.gesture_time;
        // Without music it has a beat of its own.
        let own = (gesture == Some(Gesture::Dance) && self.body.dances_itself()).then_some(Beat {
            beats: time * Beat::OWN,
            per_second: Beat::OWN,
        });
        let may = (self.state == BodyState::Idle || sits) && (gesture.is_none() || own.is_some());
        let beat = self.dancing.beat.or(own).filter(|_| may);
        if let Some(posed) = self.dancing.step(beat, sits, delta) {
            self.ik.dances_seated = sits;
            self.ik.dance = Some(posed);
        } else {
            self.ik.dance = None;
        }
    }

    /// Stands on one leg or the other, or as its gesture has it.
    fn step_stance(&mut self, delta: f32, turned: f32) {
        let gesture = self.ik.gesture;
        // Only with nothing else that has a say about its legs.
        let is_free = self.state == BodyState::Idle
            && !self.airborne
            && self.ik.soles.weight <= 0.001
            && self.ik.crouch <= 0.001
            && self.ik.doll_weight <= 0.001
            && self.tilt == 0.0
            && self.ik.dance.is_none();
        let may = is_free && gesture.is_none_or(stance::leaves_the_legs);
        let pace = self.ik.posture.clip_speed;
        self.stance.update(delta, may, pace, turned);
        let along = gesture
            .filter(|_| is_free)
            .and_then(|g| stance::goes_along(g, self.ik.gesture_time))
            .filter(|(_, weight)| *weight > 0.001);
        self.ik.stance = match (self.stance.posed(), along) {
            (Some((stands, much)), Some((moves, share))) => {
                Some((stands.toward(moves, share), much.max(share)))
            }
            (stands, along) => stands.or(along),
        };
        let walks = if self.state == BodyState::Walk {
            1.0
        } else {
            0.0
        };
        self.ik.walks = move_toward(self.ik.walks, walks, delta * 3.0);
    }

    /// `turn` is applied as it is, as a full turn is no way at all for `lerp_angle`.
    /// From lying down, for a meal.
    fn sits_up(&self) -> bool {
        self.lies() && self.ik.gesture.is_some_and(Gesture::fills_mouth)
    }

    fn step_yaw(&mut self, delta: f32) {
        let turn = self
            .ik
            .gesture
            .map_or(0.0, |g| g.turn(self.ik.gesture_time))
            + self.ik.dance.map_or(0.0, |(posed, _)| posed.turn);
        if turn == 0.0 && self.turn != 0.0 {
            // Over, or broken off: from there back the short way.
            self.yaw = wrap_angle(self.yaw + self.turn);
        }
        self.turn = turn;
        // Broken off it gets up quickly, but not at once.
        let before = self.tumble;
        self.tumble = match self.ik.gesture.map(|g| g.tumble(self.ik.gesture_time)) {
            Some(tumble) if tumble != Tumble::default() => tumble,
            _ => self.tumble.settled(delta),
        };
        self.whirls = self.tumble.speed_since(before, delta);
        let prone = self
            .ik
            .gesture
            .map_or(0.0, |g| g.prone(self.ik.gesture_time));
        self.prone = move_toward(self.prone, prone, delta * 4.0);
        let sway = self
            .ik
            .gesture
            .map_or(0.0, |g| g.sway(self.ik.gesture_time));
        self.sway = move_toward(self.sway, sway, delta * 1.5);
        let facing = if self.sits_up() {
            self.facing.clamp(-SITS_UP_FACING, SITS_UP_FACING)
        } else {
            self.facing
        };
        self.yaw = lerp_angle(self.yaw, facing * FRAC_PI_2, (delta * 8.0).min(1.0));
    }

    /// Posture of the mood, dangling legs and feet on the ground. Returns the
    /// tempo of the clip.
    fn step_posture(&mut self, delta: f32) -> f32 {
        let idle = self.state == BodyState::Idle;
        let sits = self.state == BodyState::Sit;
        let gesture = self.ik.gesture;
        let quiet = !self.talking || self.ik.posture.is_meant();
        let hands_free = idle && quiet && gesture.is_none() && self.ik.dance.is_none();
        let lounges = if self.sits_up() {
            Some(Lounging::Crossed(false))
        } else {
            Lounging::of(self.state)
        };
        let from = self.shown_root();
        if (self.ik.lounge).update(lounges, self.facing.clamp(-1.0, 1.0), delta) {
            let ground = self.on_ground(&from);
            self.rising.begin(&self.skeleton, &ground, self.sits_up());
            // This is the soft way.
            self.passing.forget();
        } else if lounges.is_none() {
            self.rising.stop();
        }
        let curls = matches!(self.state, BodyState::LieOnSide { curls: true, .. });
        self.ik.lounge.curl(curls, delta);
        let stays = idle || sits || lounges.is_some();
        self.ik.posture.update(delta, hands_free, stays);
        // Only standing there, with nothing in its hands.
        let talks_with_hands =
            self.ik.talk.is_free && idle && gesture.is_none() && self.ik.hands.weight <= 0.001;
        self.ik.talk_arms = move_toward(
            self.ik.talk_arms,
            if talks_with_hands { 1.0 } else { 0.0 },
            delta / HANDS_FREE_S,
        );
        self.ik.dangle = move_toward(self.ik.dangle, if sits { 1.0 } else { 0.0 }, delta * 2.0);
        self.ik.dangle_time = (self.ik.dangle_time + delta) % (PI * 2000.0);
        // The feet of a clip to dance to are placed when it is loaded.
        let dances = gesture == Some(Gesture::Dance) && !self.body.dances_itself();
        let on_ground = matches!(
            self.state,
            BodyState::Idle
                | BodyState::Walk
                | BodyState::Strain
                | BodyState::LeanLeft
                | BodyState::LeanRight
        ) && !dances;
        self.ik.grounded = move_toward(
            self.ik.grounded,
            if on_ground { 1.0 } else { 0.0 },
            delta * 4.0,
        );
        let calm = (idle && !self.talking && !dances && gesture != Some(Gesture::TurnAround))
            || sits
            || lounges.is_some();
        if self.state == BodyState::Walk {
            let pushes = self.ik.hands.weight > 0.5;
            let slowest = if pushes { HEAVY_TEMPO } else { WALK_TEMPO.0 };
            let tempo = self.walk_speed / self.clip_walk_speed;
            // Negative: backwards.
            tempo.abs().clamp(slowest, WALK_TEMPO.1).copysign(tempo)
        } else if calm {
            self.ik.posture.clip_speed
        } else {
            1.0
        }
    }
}

/// Its own dance: where in it it is.
#[derive(Debug, Clone, Default)]
struct Dancing {
    /// What it was told to dance to.
    beat: Option<Beat>,
    beats: f32,
    per_second: f32,
    /// How much of the body dances.
    weight: f32,
    /// Which moves follow each other.
    seed: u32,
}

impl Dancing {
    /// Gets into it and out of it within these times (s).
    const BEGINS_S: f32 = 0.6;
    const ENDS_S: f32 = 0.45;
    /// Catches up with music that went ahead by so many beats per second.
    const CATCHES_UP: f32 = 0.5;

    fn step(&mut self, beat: Option<Beat>, sits: bool, delta: f32) -> Option<(Posed, f32)> {
        if let Some(beat) = beat {
            self.per_second = beat.per_second;
            if self.weight <= 0.0 {
                self.beats = beat.beats.rem_euclid(1.0);
                self.seed = Rng::default().pick(840) as u32;
            } else {
                self.beats += beat.per_second * delta;
                // Only the phase counts: it goes on with the move it is in.
                let off = (beat.beats - self.beats + 0.5).rem_euclid(1.0) - 0.5;
                let most = Self::CATCHES_UP * delta;
                self.beats += off.clamp(-most, most);
            }
            self.weight = (self.weight + delta / Self::BEGINS_S).min(1.0);
        } else {
            self.beats += self.per_second * delta;
            self.weight = (self.weight - delta / Self::ENDS_S).max(0.0);
        }
        let share = smoothstep(0.0, 1.0, self.weight);
        (share > 0.0).then(|| (dancing::pose(self.beats, self.seed, sits), share))
    }
}

impl Rig for Avatar {
    fn set_position(&mut self, feet: Vec3) {
        self.position = feet;
    }

    fn position(&self) -> Vec3 {
        self.position
    }

    fn height(&self) -> f32 {
        self.height
    }

    fn seat_height(&self) -> f32 {
        self.seat_height
    }

    fn hips_height(&self) -> f32 {
        self.ik
            .rest_points
            .map_or(self.height * 0.53, |p| p[Joint::Hips.index()].y)
    }

    fn world_aabb(&self) -> Aabb {
        let h = self.height;
        let mut upright = Aabb {
            min: Vec3::new(-h * 0.2, 0.0, -h * 0.1),
            max: Vec3::new(h * 0.2, h, h * 0.1),
        };
        if let Some((low, share)) = self.ik.lounge.bounds(h, self.yaw) {
            upright.min = upright.min.lerp(low.min, share);
            upright.max = upright.max.lerp(low.max, share);
        }
        let turn = Quat::from_rotation_z(-self.tilt);
        let squashed = self.squashed();
        let corners = upright.corners();
        Aabb::of(&corners.map(|p| squashed.transform_point3(self.position + turn * p)))
            .unwrap_or(upright)
    }

    fn visible_aabb(&self) -> Aabb {
        let body = self.world_aabb();
        let root = self.squashed() * self.shown_root();
        self.outline
            .and_then(|o| Aabb::of(&o.corners().map(|c| root.transform_point3(c))))
            .map_or(body, |o| body.merge(o.grow(self.height * FLESH)))
    }

    fn shape(&self) -> Vec<Vec<Vec3>> {
        let pieces = self.shape.posed(
            &self.skeleton.globals,
            &(self.squashed() * self.shown_root()),
        );
        if pieces.is_empty() {
            vec![self.visible_aabb().corners().to_vec()]
        } else {
            pieces
        }
    }

    fn eye_position(&self) -> Vec3 {
        self.bone_position(B::Head)
            .unwrap_or(self.position + Vec3::Y * self.height * 0.86)
            + Vec3::Y * self.height * 0.04
    }

    fn set_facing(&mut self, direction: f32) {
        self.facing = direction.clamp(-2.0, 2.0);
    }

    fn set_expression(&mut self, name: &str, weight: f32) {
        if name == "blush" && !self.faces.has_blush() {
            self.set_blush(weight);
        }
        if let Some(i) = DRAWN.iter().position(|drawn| *drawn == name) {
            self.set_drawn(i, weight);
        }
        self.faces.set(name, weight);
    }

    fn set_viseme(&mut self, name: &str, weight: f32) {
        self.faces.set_viseme(name, weight);
    }

    fn set_look_target(&mut self, target: Vec3, weight: f32) {
        self.ik.look_target = target;
        self.ik.look_weight = weight.clamp(0.0, 1.0);
    }

    fn set_head_target(&mut self, target: Option<Vec3>) {
        self.ik.head_target = target;
    }

    fn set_hand_targets(&mut self, left: Vec3, right: Vec3, weight: f32) {
        self.ik.grips = [None; 2];
        self.ik.elbows = 0.0;
        self.ik.hands = Reach {
            right,
            left,
            weight: weight.clamp(0.0, 1.0),
        };
    }

    fn set_grip(&mut self, is_left: bool, grip: Grip) {
        self.ik.grips[usize::from(is_left)] = Some(grip);
    }

    fn set_elbows(&mut self, out: f32) {
        self.ik.elbows = out.clamp(0.0, 1.0);
    }

    fn set_pull(&mut self, pull: Option<Pull>) {
        self.ik.pull = pull.filter(|pull| pull.at.is_finite() && pull.weight > 0.0);
    }

    fn set_sole_targets(&mut self, left: Vec3, right: Vec3, weight: f32) {
        self.ik.soles = Reach {
            right,
            left,
            weight: weight.clamp(0.0, 1.0),
        };
    }

    fn set_folded(&mut self, seated: f32, toes: f32) {
        self.ik.folded = seated.clamp(0.0, 1.0);
        self.ik.toes = toes;
    }

    fn set_crouch(&mut self, amount: f32) {
        self.ik.crouch = amount;
    }

    fn set_effort(&mut self, lean: f32, strain: f32) {
        self.ik.lean = lean * (0.5 + 0.5 * strain);
    }

    fn set_body_state(&mut self, state: BodyState) {
        self.state = state;
        self.play();
    }

    fn lies(&self) -> bool {
        Lounging::of(self.state).is_some_and(Lounging::lies)
    }

    fn set_walk_speed(&mut self, meters_per_s: f32) {
        self.walk_speed = meters_per_s;
    }

    fn hand_frame(&self, is_left: bool) -> Affine3A {
        let bone = if is_left { B::LeftHand } else { B::RightHand };
        let Some(hand) = self.skeleton.bone(bone) else {
            return Affine3A::from_translation(self.position + Vec3::Y * self.height * 0.7);
        };
        let turn = self.skeleton.turn(hand) * self.skeleton.rest_turns[hand].inverse();
        let out = Vec3::X * if is_left { 1.0 } else { -1.0 };
        let middle = self.skeleton.at(hand) + turn * out * self.height * HALF_HAND;
        self.shown_root() * Affine3A::from_rotation_translation(turn, middle)
    }

    fn feet(&self) -> Option<[Vec3; 2]> {
        Some([
            self.bone_position(B::LeftFoot)?,
            self.bone_position(B::RightFoot)?,
        ])
    }

    fn places(&self) -> Vec<crate::parts::Place> {
        crate::parts::places(
            &self.skeleton,
            &self.ik.touch,
            self.shown_root(),
            self.height,
        )
    }

    fn private_zones(&self) -> Vec<(Vec3, f32)> {
        let root = self.shown_root();
        let at = |node| root.transform_point3(self.skeleton.at(node));
        let radius = self.height * PRIVATE_SHARE;
        let legs = [B::LeftUpperLeg, B::RightUpperLeg].map(|b| self.skeleton.bone(b));
        let lap = match (legs, self.skeleton.bone(B::Hips)) {
            ([Some(left), Some(right)], _) => Some((at(left) + at(right)) * 0.5),
            (_, Some(hips)) => Some(at(hips)),
            _ => None,
        };
        let chest = self.chest.iter().map(|node| at(*node));
        lap.into_iter()
            .chain(chest)
            .map(|middle| (middle, radius))
            .collect()
    }

    fn set_breath(&mut self, breath: f32) {
        self.ik.breath = breath;
    }

    fn set_blossom(&mut self, color: &str) {
        if self.blossom.is_none() && !color.is_empty() {
            self.blossom = Blossom::wear(&self.model, &self.skeleton, self.height);
        }
        color.clone_into(&mut self.blossom_color);
    }

    fn set_accessory(&mut self, name: &str) {
        if self.head.is_none() && !matches!(name, "" | "none") {
            self.head = Head::measure(&self.model, &self.skeleton, self.height);
        }
        name.clone_into(&mut self.accessory);
    }

    fn wardrobe(&self) -> Vec<crate::Garment> {
        self.wardrobe.garments()
    }

    fn dress(&mut self, wishes: &std::collections::BTreeMap<String, bool>) {
        self.wardrobe.dress(wishes);
        self.wear();
    }

    fn set_pajamas(&mut self, is_on: bool) {
        if let Some(pajamas) = &mut self.pajamas
            && pajamas.is_on != is_on
        {
            pajamas.is_on = is_on;
            self.wear();
        }
    }

    fn leave_shoes(&mut self, at: Option<(Vec3, f32)>) {
        self.pose.left = at.and_then(|(at, turn)| {
            let primitives = self.wardrobe.shoes_off(&self.model);
            (!primitives.is_empty()).then(|| Left {
                root: Affine3A::from_rotation_translation(Quat::from_rotation_y(turn), at),
                primitives,
            })
        });
    }

    fn set_thing(&mut self, thing: Option<std::sync::Arc<crate::thing::Thing>>) {
        if self.head.is_none() && thing.is_some() {
            self.head = Head::measure(&self.model, &self.skeleton, self.height);
        }
        self.thing = thing;
    }

    fn props(&self) -> Vec<Prop> {
        let mut props = match &self.blossom {
            Some(blossom) if !self.blossom_color.is_empty() => {
                blossom.props(&self.blossom_color, &self.pose.globals, &self.pose.root)
            }
            _ => Vec::new(),
        };
        if self.drawn.iter().any(|w| *w > 0.01)
            && let Some(Some(comic)) = self.comic.get()
        {
            let (globals, root) = (&self.pose.globals, &self.pose.root);
            props.extend(comic.props(&self.drawn, self.drawn_s, globals, root));
        }
        if self.tongue_out > 0.01
            && let Some(Some(tongue)) = self.tongue.get()
        {
            let (globals, root) = (&self.pose.globals, &self.pose.root);
            props.push(tongue.prop(self.tongue_out, globals, root));
        }
        if let Some(head) = &self.head {
            let (globals, root) = (&self.pose.globals, &self.pose.root);
            props.extend(match &self.thing {
                Some(thing) => head.wears(thing, globals, root),
                None => head.props(&self.accessory, globals, root),
            });
        }
        props
    }

    fn add_dances(&mut self, files: &[PathBuf]) {
        self.body.add_dances(files, &self.skeleton);
    }

    fn choose_dance(&mut self) -> f32 {
        self.body.choose_dance(self.dancing.beat.is_some())
    }

    fn set_dancing(&mut self, beat: Option<Beat>) {
        self.dancing.beat = beat.map(Beat::danced);
    }

    fn set_gesture(&mut self, gesture: &str, time: f32) {
        let gesture = Gesture::from_name(gesture);
        self.ik.gesture_time = time;
        if gesture != self.ik.gesture {
            self.ik.gesture = gesture;
            // The next one begins as it stands now.
            self.yaw = wrap_angle(self.yaw + std::mem::take(&mut self.turn));
        }
        // It may begin or stop to step on the spot.
        self.play();
    }

    fn set_meeting(&mut self, at: Option<Vec3>) {
        self.ik.meeting = at;
    }

    fn set_glass(&mut self, at: Option<Vec3>) {
        self.ik.glass = at.filter(|at| at.is_finite());
    }

    fn set_tongue(&mut self, out: f32) {
        self.tongue_out = out.clamp(0.0, 1.0);
        if self.tongue_out > 0.0 {
            self.tongue.get_or_init(|| {
                let open = self.faces.binds("bleh");
                Tongue::fit(&self.model, &self.skeleton, self.height, open)
            });
        }
    }

    fn joint(&self, joint: crate::ragdoll::Joint) -> Option<Vec3> {
        let now = doll_pose::points(&self.skeleton, false, self.height)?;
        Some(self.shown_root().transform_point3(now[joint.index()]))
    }

    fn make_ragdoll(&self, velocity: Vec3) -> Option<Ragdoll> {
        let rest = self.ik.rest_points?;
        let now = doll_pose::points(&self.skeleton, false, self.height)?;
        let root = self.shown_root();
        let world = |points: [Vec3; 12]| points.map(|p| root.transform_point3(p));
        let arm = doll_pose::lengths(
            &self.skeleton,
            [B::LeftUpperArm, B::LeftLowerArm, B::LeftHand],
        )?;
        let leg = doll_pose::lengths(
            &self.skeleton,
            [B::LeftUpperLeg, B::LeftLowerLeg, B::LeftFoot],
        )?;
        Some(Ragdoll::new(
            &world(rest),
            &world(now),
            velocity,
            self.height,
            arm,
            leg,
        ))
    }

    fn set_ragdoll(&mut self, doll: Option<&Ragdoll>, weight: f32) {
        self.ik.doll = doll.map(DollPose::of);
        self.ik.doll_weight = weight.clamp(0.0, 1.0);
    }

    fn set_swing(&mut self, angle: f32) {
        self.swing = angle;
    }

    fn set_tilt(&mut self, angle: f32) {
        self.tilt = angle;
    }

    fn set_squash(&mut self, width: f32) {
        self.squash = if width.is_finite() {
            width.clamp(0.2, 2.0)
        } else {
            1.0
        };
    }

    fn set_talking(&mut self, talking: bool) {
        self.talking = talking;
        self.play();
    }

    fn set_talk(&mut self, talk: &Talk) {
        self.ik.talk = *talk;
    }

    fn set_airborne(&mut self, airborne: bool) {
        self.airborne = airborne;
    }

    fn set_mood(&mut self, label: &str, _energy: f32) {
        self.ik.posture.set_mood(label);
    }

    fn update(&mut self, delta: f32) {
        let delta = if delta.is_finite() {
            delta.max(0.0)
        } else {
            0.0
        };
        // Small numbers stay exact.
        self.drawn_s = (self.drawn_s + delta) % 600.0;
        self.step_dance(delta);
        let tempo = self.step_posture(delta);
        let before = self.yaw;
        self.step_yaw(delta);
        self.step_stance(delta, wrap_angle(self.yaw - before));
        let root = self.root();

        self.skeleton.reset();
        self.body.update(&mut self.skeleton, delta, tempo);
        if self.ik.gesture == Some(Gesture::CheckTime) {
            let time = self.ik.gesture_time;
            let weight = Gesture::CheckTime.weight(time);
            self.body.glance(&mut self.skeleton, time, weight);
        }
        self.skeleton.update();
        let (yaw, pitch) = self.ik.apply(&mut self.skeleton, &root.inverse());
        let to_ground = self.on_ground(&root);
        self.risen = self.rising.apply(&mut self.skeleton, &to_ground, delta);
        let root = self.shown_root();
        let manner = if self.ik.is_limp() {
            Manner::Limp
        } else if self.ik.gesture.is_some_and(Gesture::tumbles) {
            Manner::Wild
        } else {
            Manner::Calm
        };
        self.passing.apply(&mut self.skeleton, &root, manner, delta);
        if let Some(risen) = &mut self.risen {
            self.rising.lift(&self.skeleton, risen);
        }
        let root = self.shown_root();
        if let Some(look) = &self.model.look {
            self.faces.set_look(look, yaw, pitch);
        }
        self.faces.move_lips(delta);
        self.faces
            .write(&mut self.pose.morphs, &mut self.pose.materials);
        self.flows.update(delta, &mut self.pose.materials);
        let wish = self.wing_wish();
        let seated = self
            .ik
            .dangle
            .max(self.ik.lounge.seated())
            .max(self.ik.folded);
        if let Some(costume) = &mut self.costume {
            let still = self.ik.gesture.is_none() && self.ik.dance.is_none();
            let idle = self.state == BodyState::Idle && !self.talking && still;
            let free = self.ik.hands.weight <= 0.001 && still;
            let held = self.ik.pull.as_ref().map_or(1.0, Pull::leaves_arms);
            let free = if free { held } else { 0.0 };
            costume.sit(&mut self.skeleton, seated, free);
            costume.spread(&mut self.skeleton, delta, wish, idle);
            costume.raise_wings(&mut self.skeleton, self.ik.lounge.on_belly());
        }
        if let Some(pull) = &self.ik.pull {
            pull.seated_foot(&mut self.skeleton, &root.inverse());
        }
        self.constraints.apply(&mut self.skeleton);
        if let Some(hoop) = &self.hoop {
            hoop.press(&mut self.skeleton, self.ik.lounge.presses());
        }
        let upright = (self.risen).map_or_else(|| self.upright_root(), |_| root);
        let whirl = Whirl {
            center: upright.transform_point3(Tumble::center(self.height)),
            speed: upright.transform_vector3(self.whirls),
            over: 0.5 - 0.5 * self.tumble.angle().cos(),
            lies: self.ik.lounge.limp(),
            rests: self.ik.lounge.lies(),
            slack: self.hoop.as_ref().map_or(0.0, |hoop| hoop.slack),
            // The hem is wider than the bones in it.
            floor: self.position.y + 0.05 * self.height,
            ground: self.position.y + 0.01 * self.height,
        };
        self.springs
            .update(&mut self.skeleton, &root, &upright, whirl, delta);
        if let Some(costume) = &self.costume {
            costume.drape(&mut self.skeleton, seated, self.ik.lounge.knee_up());
        }
        // Something went very wrong (a target of NaN): better stiff than gone.
        if self.skeleton.globals.iter().any(|g| !g.is_finite()) {
            self.skeleton.reset();
            self.skeleton.update();
            self.springs.reset();
            self.passing.forget();
        }

        self.outline = self
            .bones
            .iter()
            .map(|b| self.skeleton.at(*b))
            .fold(None, |all, at| {
                let point = Aabb { min: at, max: at };
                Some(all.map_or(point, |a: Aabb| a.merge(point)))
            });
        let root = self.squashed() * root;
        self.pose.root = root;
        self.pose.globals.copy_from_slice(&self.skeleton.globals);
        self.pose.blush = match self.cheeks.get() {
            Some(Some(cheeks)) if self.blush > 0.0 => {
                Some(cheeks.blush(&self.skeleton, &self.pose.globals, &root, self.blush))
            }
            _ => None,
        };
    }

    fn pose(&self) -> &Pose {
        &self.pose
    }

    fn model(&self) -> &Model {
        &self.model
    }
}
/// How much of the lost width goes into its height.
const SQUASH_LIFTS: f32 = 0.22;
/// From the wrist to the middle of the hand, in body heights.
const HALF_HAND: f32 = 0.045;

/// Files do not say whether a figure is a woman. But only then does VRoid
/// Studio (and whoever works like it) let springs move the bones of the chest.
fn female_chest(model: &Model) -> Vec<NodeId> {
    let is_chest = |node: NodeId| {
        let name = model.nodes[node].name.to_lowercase();
        ["bust", "breast"].iter().any(|word| name.contains(word))
    };
    let places = model.rest_globals();
    let mut found: Vec<NodeId> = Vec::new();
    for chain in &model.springs {
        let mut joints = chain.joints.iter().map(|j| j.node);
        let Some(node) = joints.find(|node| is_chest(*node)) else {
            continue;
        };
        // Another look may have a body of its own, with bones in the same place.
        let at = places[node].translation;
        let is_same = |other: &NodeId| places[*other].translation.distance(at) < 0.03;
        if !found.iter().any(is_same) {
            found.push(node);
        }
    }
    found
}
