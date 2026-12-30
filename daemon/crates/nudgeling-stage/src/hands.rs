//! Rock, paper, scissors with the figure itself: three hands float in front of
//! it, the user clicks one, both count along and show their hands at the same
//! moment. The daemon draws the figure's hand, keeps the score and says how a
//! round went; here is only what can be seen.

use glam::{Affine3A, Quat, Vec2, Vec3, vec3};
use nudgeling_figure::Gesture;
use nudgeling_figure::gesture::BEAT_S;
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_protocol::{Hand, LookTarget, Shown, StageToDaemon, Together};

use crate::closeup::Closeup;
use crate::controller::Controller;
use crate::geom::{Rect, follow, smoothstep};
use crate::pastime::Body;
use crate::ui_model::UiCommand;

/// The user has this long to choose a hand.
const PATIENCE_S: f32 = 40.0;
/// The daemon answers at once, or never.
const ANSWER_S: f32 = 4.0;
/// Both hands are open now.
const SHOWN_S: f32 = BEAT_S * 3.0;
/// So long after it they talk about the round.
const LOOK_S: f32 = 0.35;
/// The next round comes after this time, later if it is still talking.
const ROUND_S: f32 = 4.4;
const ROUND_MOST_S: f32 = 12.0;
const COUNT_MS: u32 = 420;

/// In the order of the row.
const HANDS: [Hand; 3] = [Hand::Rock, Hand::Scissors, Hand::Paper];
/// Places in body heights from between the eyes: x to its left, z forward.
const ROW: Vec3 = vec3(0.24, -0.56, 0.3);
const SIZE: f32 = 0.1;
/// Face to face there is only room for a smaller row before its chest.
const CLOSE_ROW: Vec3 = vec3(0.1, -0.17, 0.2);
const CLOSE_SIZE: f32 = 0.055;
const CLOSE_OPPOSITE: Vec3 = vec3(0.1, -0.12, 0.2);
const CLOSE_SCORE: Vec3 = vec3(0.13, 0.03, 0.05);
/// The user's hand, opposite to that of the figure.
const OPPOSITE: Vec3 = vec3(0.17, -0.2, 0.3);
/// Won rounds, beside the head.
const SCORE: Vec3 = vec3(0.2, 0.0, 0.05);
const NEEDED: u8 = 2;

const GLOVE: [f32; 4] = [1.0, 0.83, 0.42, 1.0];
const CUFF: [f32; 4] = [0.42, 0.4, 0.72, 1.0];
const GOLD: [f32; 4] = [1.0, 0.78, 0.2, 1.0];
const EMPTY: [f32; 4] = [0.35, 0.35, 0.42, 1.0];

/// A round as the daemon decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    pub user: Hand,
    pub buddy: Hand,
    /// One word for each beat.
    pub count: Vec<String>,
    /// Won so far, this round included: by the user, by the figure.
    pub wins: [u8; 2],
    pub is_last: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
enum Phase {
    #[default]
    Off,
    /// The figure comes closer.
    Comes,
    Chooses,
    /// Waits for the daemon.
    Chosen(Hand),
    Plays(Round),
}

#[derive(Debug, Default)]
pub struct HandGame {
    phase: Phase,
    time: f32,
    /// Asked for while it was still coming.
    next: Option<Round>,
    wins: [u8; 2],
    /// Beats counted, and whether the daemon knows that the hands are open.
    beats: usize,
    has_told: bool,
    /// How large each hand of the row is, `0.0..=1.0` and a little more.
    sizes: [f32; 3],
    /// It stands face to face with the user.
    is_close: bool,
    props: Vec<Prop>,
}

impl HandGame {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.phase != Phase::Off
    }

    #[must_use]
    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    pub fn start(&mut self, closeup: &mut Closeup, c: &mut Controller) {
        if !self.is_playing() {
            *self = Self::default();
            self.enter(Phase::Comes);
            closeup.come(c);
        }
    }

    /// The daemon has decided a round.
    pub fn play(&mut self, round: Round, closeup: &mut Closeup, c: &mut Controller) {
        self.start(closeup, c);
        self.next = Some(round);
    }

    pub fn stop(
        &mut self,
        closeup: &mut Closeup,
        c: &mut Controller,
        out: &mut Vec<StageToDaemon>,
    ) {
        if self.is_playing() {
            *self = Self::default();
            closeup.go();
            c.set_look_target(LookTarget::Cursor);
            out.push(StageToDaemon::Shown {
                what: Shown::HandsOver,
            });
        }
    }

    /// The hands the user can click, window pixels.
    #[must_use]
    pub fn targets(&self, c: &Controller) -> Vec<Rect> {
        if self.phase != Phase::Chooses {
            return Vec::new();
        }
        let body = Body::of(c);
        let half = Vec2::splat(c.height_px() * self.size() * 0.95);
        (0..HANDS.len())
            .map(|i| {
                let at = c.space.world_to_local(body.at(self.place(i)));
                Rect {
                    min: at - half,
                    max: at + half,
                }
            })
            .collect()
    }

    /// Where a hand of the row floats.
    fn place(&self, i: usize) -> Vec3 {
        let row = if self.is_close { CLOSE_ROW } else { ROW };
        row * vec3(i as f32 - 1.0, 1.0, 1.0)
    }

    const fn size(&self) -> f32 {
        if self.is_close { CLOSE_SIZE } else { SIZE }
    }

    fn under(&self, at: Vec2, c: &Controller) -> Option<usize> {
        let at = c.space.to_local(at);
        self.targets(c).iter().position(|r| r.contains(at))
    }

    /// The user clicks at `at` (desktop pixels).
    pub fn choose(&mut self, at: Vec2, c: &Controller, out: &mut Vec<StageToDaemon>) {
        if let Some(i) = self.under(at, c) {
            let hand = HANDS[i];
            self.enter(Phase::Chosen(hand));
            out.push(StageToDaemon::DoTogether {
                what: Together::ShowHand { hand },
            });
        }
    }

    pub fn update(
        &mut self,
        delta: f32,
        closeup: &mut Closeup,
        c: &mut Controller,
        out: &mut Vec<StageToDaemon>,
        commands: &mut impl Extend<UiCommand>,
    ) {
        self.props.clear();
        if !self.is_playing() {
            return;
        }
        self.is_close = closeup.is_face_to_face();
        self.time += delta;
        if self.phase == Phase::Comes {
            if !closeup.is_near() {
                return;
            }
            self.enter(Phase::Chooses);
        }
        if !c.is_free() || c.is_walking() || !c.visible {
            self.stop(closeup, c, out);
            return;
        }
        if matches!(self.phase, Phase::Chooses | Phase::Chosen(_))
            && let Some(round) = self.next.take()
        {
            c.play(match round.buddy {
                Hand::Rock => Gesture::Rock,
                Hand::Paper => Gesture::Paper,
                Hand::Scissors => Gesture::Scissors,
            });
            self.enter(Phase::Plays(round));
        }
        c.set_look_target(LookTarget::User);
        match &self.phase {
            Phase::Chooses if self.time > PATIENCE_S => {
                self.stop(closeup, c, out);
                return;
            }
            Phase::Chosen(_) if self.time > ANSWER_S => self.enter(Phase::Chooses),
            Phase::Plays(round) => {
                if let Some(word) = round.count.get(self.beats)
                    && self.time >= self.beats as f32 * BEAT_S
                {
                    self.beats += 1;
                    commands.extend([UiCommand::ShowBubble {
                        text: word.clone(),
                        duration_ms: COUNT_MS,
                    }]);
                }
                if self.time >= SHOWN_S + LOOK_S && !self.has_told {
                    self.has_told = true;
                    self.wins = round.wins;
                    out.push(StageToDaemon::Shown { what: Shown::Hands });
                }
                let is_done = self.time >= ROUND_S && !c.is_talking();
                if is_done || self.time >= ROUND_MOST_S {
                    if round.is_last {
                        self.stop(closeup, c, out);
                        return;
                    }
                    self.enter(Phase::Chooses);
                }
            }
            _ => {}
        }
        self.draw(delta, c);
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.0;
        self.beats = 0;
        self.has_told = false;
    }

    fn draw(&mut self, delta: f32, c: &Controller) {
        let body = Body::of(c);
        let hovered = self.under(c.pointer, c);
        let (opposite, score) = if self.is_close {
            (CLOSE_OPPOSITE, CLOSE_SCORE)
        } else {
            (OPPOSITE, SCORE)
        };
        let mut props = Vec::with_capacity(48);
        for (i, hand) in HANDS.into_iter().enumerate() {
            let wanted = match self.phase {
                Phase::Chooses if hovered == Some(i) => 1.2,
                Phase::Chooses => 1.0,
                Phase::Chosen(chosen) if chosen == hand => 1.2,
                _ => 0.0,
            };
            self.sizes[i] += (wanted - self.sizes[i]) * follow(12.0, delta);
            if self.sizes[i] > 0.02 {
                // They sway a little, each on its own.
                let sway = (self.time * 1.8 + i as f32 * 2.0).sin();
                let at = self.place(i) + Vec3::Y * 0.08 * self.size() * sway;
                let turn = Quat::from_rotation_z(0.06 * sway);
                props.extend(glove(&body, hand, at, turn, self.size() * self.sizes[i]));
            }
        }
        if let Phase::Plays(round) = &self.phase {
            let is_open = self.time >= SHOWN_S;
            // Down on every beat, like the hand of the figure.
            let up = if is_open {
                0.0
            } else {
                0.7 * self.size() * (self.time / BEAT_S * std::f32::consts::PI).cos().abs()
            };
            let hand = if is_open { round.user } else { Hand::Rock };
            let grown = smoothstep(0.0, 0.2, self.time)
                * (1.0 - smoothstep(ROUND_S - 0.3, ROUND_S, self.time));
            if grown > 0.02 {
                let turn = Quat::from_rotation_z(0.5);
                let size = self.size() * 1.15 * grown;
                props.extend(glove(&body, hand, opposite + Vec3::Y * up, turn, size));
            }
        }
        for (side, wins) in [1.0, -1.0].into_iter().zip(self.wins) {
            for i in 0..NEEDED {
                let at = score * vec3(side, 1.0, 1.0) + Vec3::Y * 0.045 * f32::from(i);
                let color = if i < wins { GOLD } else { EMPTY };
                let size = if i < wins { 0.036 } else { 0.024 };
                props.push(ball(&body, at, Vec3::splat(size), Quat::IDENTITY, color));
            }
        }
        self.props = props;
    }
}

fn ball(body: &Body, at: Vec3, size: Vec3, turn: Quat, color: [f32; 4]) -> Prop {
    let part = Affine3A::from_scale_rotation_translation(size, turn, at);
    body.prop(PropShape::Sphere, part, color)
}

/// A hand in a glove, fingers up, its back to the figure. `size`: from the
/// wrist to the finger tips, about.
fn glove(body: &Body, hand: Hand, at: Vec3, turn: Quat, size: f32) -> Vec<Prop> {
    let to = |p: Vec3| at + turn * (p * size);
    let mut props = vec![
        ball(
            body,
            to(vec3(0.0, -0.08, 0.0)),
            vec3(0.68, 0.66, 0.36) * size,
            turn,
            GLOVE,
        ),
        body.prop(
            PropShape::Cylinder,
            Affine3A::from_scale_rotation_translation(
                vec3(0.5, 0.16, 0.36) * size,
                turn,
                to(vec3(0.0, -0.42, 0.0)),
            ),
            CUFF,
        ),
    ];
    let mut finger = |points: &[Vec3], thick: f32| {
        for end in [points.first(), points.last()].into_iter().flatten() {
            let round = Vec3::splat(thick * 2.0 * size);
            props.push(ball(body, to(*end), round, turn, GLOVE));
        }
        props.push(body.tube(points.iter().map(|p| to(*p)), thick * size, GLOVE));
    };
    for (i, long) in [0.42, 0.5, 0.47, 0.36].into_iter().enumerate() {
        let x = 0.23 - 0.153 * i as f32;
        let (is_out, spread) = match hand {
            Hand::Rock => (false, 0.0),
            Hand::Paper => (true, 0.35),
            Hand::Scissors => (i < 2, if i == 0 { 0.75 } else { -1.6 }),
        };
        if is_out {
            let tip = vec3(
                x + spread * x.abs().max(0.07) * x.signum(),
                0.16 + long,
                0.0,
            );
            finger(&[vec3(x, 0.1, 0.0), tip], 0.082);
        } else {
            let knuckle = vec3(x, 0.2, 0.1);
            finger(&[knuckle, vec3(x, 0.14, 0.24), vec3(x, -0.06, 0.24)], 0.085);
        }
    }
    if hand == Hand::Paper {
        finger(&[vec3(0.26, -0.16, 0.02), vec3(0.52, 0.12, 0.05)], 0.085);
    } else {
        let over = [
            vec3(0.27, -0.16, 0.1),
            vec3(0.2, -0.1, 0.3),
            vec3(-0.06, -0.04, 0.36),
        ];
        finger(&over, 0.085);
    }
    props
}
