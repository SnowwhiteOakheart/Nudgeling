//! Which clip the body plays, and the way from one to the next.

use std::path::PathBuf;
use std::sync::Arc;

use glam::Vec3;

use crate::bones::HumanBone;
use crate::clip::{Clip, ClipError, Motion, Weights};
use crate::model::Trs;
use crate::rng::Rng;
use crate::skeleton::Skeleton;

/// Cross-fade between two clips in seconds.
const FADE_S: f32 = 0.35;
/// How fast the talk clip is played, different every time.
const TALK_TEMPO: (f32, f32) = (0.86, 1.12);
/// After one from a file, one of so many dances is its own.
const OWN_DANCES: usize = 3;
/// So many clips fade into each other at most.
const MAX_LAYERS: usize = 6;
/// How much of the clip the legs keep in calm roles (0 = standing straight),
/// and of the curl of the fingers. The idle clip is a wide-legged stance with
/// clenched fists; `Strain` keeps it, as its lunge reads well while pushing.
const CALM: Weights = Weights {
    hips_turn: 0.3,
    hips_move: 0.15,
    hips_way: 0.0,
    legs: 0.15,
    fingers: 0.35,
};
/// Small steps on the spot while it turns around.
const STEPPING: Weights = Weights {
    hips_turn: 0.3,
    hips_move: 0.5,
    hips_way: 0.0,
    legs: 0.5,
    fingers: 0.35,
};

/// What a clip is played for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Idle,
    Talk,
    Float,
    Strain,
    Walk,
    Step,
    Held,
    Fall,
    Land,
    Jump,
    Sit,
    /// One of the dances out of a clip.
    Extra(usize),
}

const ROLES: [Role; 11] = [
    Role::Idle,
    Role::Talk,
    Role::Float,
    Role::Strain,
    Role::Walk,
    Role::Step,
    Role::Held,
    Role::Fall,
    Role::Land,
    Role::Jump,
    Role::Sit,
];

macro_rules! clip_file {
    ($name:literal) => {
        include_bytes!(concat!("../assets/quaternius-ual/ual_", $name, ".vrma"))
    };
}

macro_rules! dances {
    ($($name:literal),+ $(,)?) => {
        [$(($name, include_bytes!(concat!("../assets/cmu-dances/", $name, ".vrma")))),+]
    };
}

/// Dances of people, out of the motion capture database of Carnegie Mellon
/// University.
const DANCES: [(&str, &[u8]); 8] = dances![
    "Macarena",
    "Twist",
    "Cabbage_Patch",
    "Egyptian_Walk",
    "Charleston",
    "Chicken_Dance",
    "Indian_Dance",
    "Salsa",
];

#[derive(Debug, Clone, Copy)]
struct Layer {
    role: Role,
    time: f32,
    /// How far it has faded in over what is below it.
    share: f32,
    /// Factor on its speed.
    tempo: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct Body {
    /// In the order of [`ROLES`].
    clips: Vec<Arc<Clip>>,
    /// The left arm of somebody who looks at their wrist.
    glance: Arc<Clip>,
    dances: Vec<(PathBuf, Arc<Clip>)>,
    /// The dance chosen for the next time; `None`: it dances by itself.
    dance: Option<usize>,
    /// Added last: that one is shown first.
    newest: Option<usize>,
    /// What plays, the oldest first.
    layers: Vec<Layer>,
    before: Vec<Trs>,
    rng: Rng,
}

impl Body {
    pub(crate) fn new(skeleton: &Skeleton) -> Result<Self, ClipError> {
        let idle = Motion::parse(clip_file!("idle"))?;
        let walk = Motion::parse(clip_file!("walk"))?;
        let make =
            |motion: &Motion, weights: &Weights| Arc::new(Clip::new(motion, skeleton, weights));
        let calm = make(&idle, &CALM);
        let fall = make(&Motion::parse(clip_file!("fall"))?, &Weights::FULL);
        let full = |bytes: &[u8]| Motion::parse(bytes).map(|m| make(&m, &Weights::FULL));
        let clips = vec![
            Arc::clone(&calm),
            make(&Motion::parse(clip_file!("talk"))?, &CALM),
            calm,
            make(&idle, &Weights::FULL),
            make(&walk, &Weights::FULL),
            make(&walk, &STEPPING),
            Arc::clone(&fall),
            fall,
            full(clip_file!("land"))?,
            full(clip_file!("jump"))?,
            full(clip_file!("sit"))?,
        ];
        let dances = DANCES.iter().map(|(name, bytes)| {
            let clip = Clip::dance(&Motion::parse(bytes)?, skeleton);
            Ok((PathBuf::from(name), Arc::new(clip)))
        });
        Ok(Self {
            clips,
            glance: full(include_bytes!("../assets/uvi/wrist_glance.vrma"))?,
            dances: dances.collect::<Result<_, ClipError>>()?,
            dance: None,
            newest: None,
            layers: vec![Layer {
                role: Role::Idle,
                time: 0.0,
                share: 1.0,
                tempo: 1.0,
            }],
            before: Vec::new(),
            rng: Rng::default(),
        })
    }

    fn clip(&self, role: Role) -> &Arc<Clip> {
        match role {
            Role::Extra(i) if i < self.dances.len() => &self.dances[i].1,
            _ => &self.clips[ROLES.iter().position(|r| *r == role).unwrap_or(0)],
        }
    }

    pub(crate) fn dance(&self) -> Role {
        self.dance.map_or(Role::Idle, Role::Extra)
    }

    /// Without a clip, see [`crate::dancing`].
    pub(crate) const fn dances_itself(&self) -> bool {
        self.dance.is_none()
    }

    /// Files that are no clips are left out with a warning.
    pub(crate) fn add_dances(&mut self, files: &[PathBuf], skeleton: &Skeleton) {
        for file in files {
            if self.dances.iter().any(|(f, _)| f == file) {
                continue;
            }
            match Motion::load(file) {
                Ok(motion) => {
                    let clip = Clip::dance(&motion, skeleton);
                    self.newest = Some(self.dances.len());
                    self.dances.push((file.clone(), Arc::new(clip)));
                }
                Err(error) => {
                    tracing::warn!(%error, file = %file.display(), "a dance cannot be used")
                }
            }
        }
    }

    /// Chooses the next dance, not the same from a file twice in a row; now and
    /// then, and always `to_music`, one of its own. Returns the length of the
    /// clip, 0 for its own.
    pub(crate) fn choose_dance(&mut self, to_music: bool) -> f32 {
        let own = self.dance.is_some() && self.rng.pick(OWN_DANCES) == 0;
        let others: Vec<usize> = (0..self.dances.len())
            .filter(|i| Some(*i) != self.dance)
            .collect();
        if to_music || (own && self.newest.is_none()) || self.dances.is_empty() {
            self.dance = None;
            return 0.0;
        }
        let any = others.get(self.rng.pick(others.len())).copied();
        let next = self.newest.take().or(any);
        self.dance = Some(next.unwrap_or(0));
        self.clip(self.dance()).length
    }

    pub(crate) fn play(&mut self, role: Role) {
        if self.layers.last().is_some_and(|l| l.role == role) {
            return;
        }
        if self.layers.len() >= MAX_LAYERS {
            self.layers.remove(0);
        }
        // Nobody begins every sentence with the same movement.
        let (time, tempo) = if role == Role::Talk {
            let (from, to) = TALK_TEMPO;
            let length = self.clip(role).length;
            (self.rng.range(0.0, length), self.rng.range(from, to))
        } else {
            (0.0, 1.0)
        };
        self.layers.push(Layer {
            role,
            time,
            share: 0.0,
            tempo,
        });
    }

    /// Moves on in time and writes the pose into the locals of `skeleton`,
    /// which must be at rest.
    pub(crate) fn update(&mut self, skeleton: &mut Skeleton, delta: f32, tempo: f32) {
        for i in 0..self.layers.len() {
            let layer = self.layers[i];
            let role = layer.role;
            let length = self.clip(role).length;
            let time = layer.time + delta * tempo * layer.tempo;
            let once = matches!(role, Role::Land | Role::Jump);
            self.layers[i].time = if once {
                time.min(length)
            } else {
                time.rem_euclid(length)
            };
            self.layers[i].share = (self.layers[i].share + delta / FADE_S).min(1.0);
        }
        if let Some(whole) = self.layers.iter().rposition(|l| l.share >= 1.0) {
            self.layers.drain(..whole);
        }
        for (i, layer) in self.layers.iter().enumerate() {
            if i == 0 {
                self.clip(layer.role).write(skeleton, layer.time);
                continue;
            }
            self.before.clone_from(&skeleton.locals);
            // Bones the clip leaves out go back to rest.
            skeleton.reset();
            self.clip(layer.role).write(skeleton, layer.time);
            for (now, before) in skeleton.locals.iter_mut().zip(&self.before) {
                if now.rotation != before.rotation {
                    now.rotation = before.rotation.slerp(now.rotation, layer.share);
                }
                now.translation = before.translation.lerp(now.translation, layer.share);
            }
        }
    }

    /// The arm that shows the time, over whatever the body does.
    pub(crate) fn glance(&self, skeleton: &mut Skeleton, time: f32, weight: f32) {
        self.glance.write_over(skeleton, time, weight);
    }

    /// Height of the hips in the sitting clip.
    pub(crate) fn sitting_hips(&self, skeleton: &Skeleton) -> Option<f32> {
        self.clip(Role::Sit).hips_height(skeleton)
    }

    /// Speed the walk clip is made for with these legs (m/s): how fast the foot
    /// on the ground moves backwards.
    pub(crate) fn measure_walk(&self, skeleton: &mut Skeleton) -> f32 {
        const SAMPLES: u16 = 48;
        let (Some(left), Some(right)) = (
            skeleton.bone(HumanBone::LeftFoot),
            skeleton.bone(HumanBone::RightFoot),
        ) else {
            return 1.0;
        };
        let clip = self.clip(Role::Walk);
        let step = clip.length / f32::from(SAMPLES);
        let mut last: Option<[Vec3; 2]> = None;
        let mut speeds = Vec::new();
        for i in 0..=SAMPLES {
            skeleton.reset();
            clip.write(skeleton, step * f32::from(i));
            skeleton.update();
            let now = [skeleton.at(left), skeleton.at(right)];
            if let Some(last) = last {
                let lower = usize::from(now[0].y >= now[1].y);
                speeds.push((last[lower].z - now[lower].z) / step);
            }
            last = Some(now);
        }
        skeleton.reset();
        skeleton.update();
        speeds.sort_by(f32::total_cmp);
        speeds[speeds.len() / 2].max(0.1)
    }
}
