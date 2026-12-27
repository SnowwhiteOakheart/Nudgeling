//! What it does while it says nothing in a talk: listens, nods in a pause,
//! thinks about the answer. Knows neither bones nor screen: it says where the
//! eyes go and how the body is held. Time is passed in.

use std::f32::consts::PI;

use glam::{Vec2, Vec3, vec3};
use nudgeling_protocol::{Attention, Posture};

use super::damped::Damped;
use crate::geom::{Rng, lerp};

/// Nobody told it that the talk is over: it stops by itself (s).
const LISTENS_S: f64 = 60.0;
const PAUSES_S: f64 = 20.0;
const THINKS_S: f64 = 45.0;
/// How often a pause gets a nod, how deep it is (radians), how long one takes,
/// and how soon after the last one (s).
const NOD_SHARE: f32 = 0.65;
const NOD_DEPTH: (f32, f32) = (0.06, 0.15);
const NOD_S: (f32, f32) = (0.42, 0.62);
const NODS_AGAIN_S: f64 = 1.8;
const TWICE_SHARE: f32 = 0.3;
/// Lean and tilt (radians) change after so many seconds, at this rate (1/s).
const LEANS: (f32, f32) = (0.03, 0.1);
const TILTS: (f32, f32) = (0.03, 0.1);
const SWAYS_S: (f32, f32) = (3.5, 9.0);
const SWAY_RATE: f32 = 3.2;
/// Thinking it looks at the user first, away, and at times back at them (s).
const TAKES_IT_IN_S: (f32, f32) = (0.15, 0.45);
const AWAY_S: (f32, f32) = (1.0, 2.2);
const BACK_S: (f32, f32) = (0.5, 1.1);
const BACK_SHARE: f32 = 0.4;
/// Faster than this (1/s) it moves so much that every frame counts.
const STILL: f32 = 0.05;

/// Where the eyes go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Eyes {
    User,
    /// Past them: x = -1..1 sideways, y = up.
    Aside(Vec2),
}

/// How its posture shapes that.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Manner {
    /// Seconds its eyes stay on the user and beside them while it listens.
    on_user: (f32, f32),
    beside: (f32, f32),
    /// It looks down instead of up.
    is_down: bool,
    /// Factors on how far it leans in, and on nods and tilts.
    lean: f32,
    moves: f32,
}

impl Manner {
    #[must_use]
    pub fn of(posture: Posture, is_sleepy: bool) -> Self {
        let usual = Self {
            on_user: (4.0, 11.0),
            beside: (0.35, 0.8),
            is_down: false,
            lean: 1.0,
            moves: if is_sleepy { 0.6 } else { 1.0 },
        };
        match posture {
            Posture::Natural => usual,
            Posture::Confident => Self {
                on_user: (6.0, 14.0),
                ..usual
            },
            Posture::Tender => Self {
                on_user: (6.0, 14.0),
                lean: 1.3,
                ..usual
            },
            Posture::Proud => Self {
                lean: 0.3,
                moves: 0.7,
                ..usual
            },
            Posture::Shy => Self {
                on_user: (1.2, 3.2),
                beside: (0.7, 1.7),
                is_down: true,
                lean: 0.4,
                moves: 0.8,
            },
            Posture::Sulky => Self {
                lean: 0.0,
                moves: 0.4,
                ..usual
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Nod {
    start: f64,
    length: f32,
    depth: f32,
    /// Once or twice.
    times: f32,
}

impl Nod {
    /// How far the head is down.
    fn at(self, now: f64) -> f32 {
        let whole = ((now - self.start) as f32 / self.length).clamp(0.0, 1.0);
        let down = (self.times * PI * whole).sin().powi(2);
        self.depth * down * (1.0 - 0.45 * whole * (self.times - 1.0))
    }

    fn is_over(self, now: f64) -> bool {
        now >= self.start + f64::from(self.length)
    }
}

/// Its part in a talk while it is silent.
#[derive(Debug, Clone)]
pub struct Listening {
    state: Attention,
    since: f64,
    eyes: Eyes,
    eyes_until: f64,
    /// x = leans in, z = head tilted.
    held: Damped,
    wanted: Vec3,
    sways_at: f64,
    nod: Option<Nod>,
    nodded: f64,
    rng: Rng,
}

impl Listening {
    #[must_use]
    pub fn new(rng: Rng) -> Self {
        Self {
            state: Attention::Free,
            since: 0.0,
            eyes: Eyes::User,
            eyes_until: 0.0,
            held: Damped::default(),
            wanted: Vec3::ZERO,
            sways_at: 0.0,
            nod: None,
            nodded: f64::NEG_INFINITY,
            rng,
        }
    }

    #[must_use]
    pub const fn state(&self) -> Attention {
        self.state
    }

    /// `manner` as for [`Self::update`].
    pub fn set(&mut self, state: Attention, now: f64, manner: Manner) {
        let before = std::mem::replace(&mut self.state, state);
        self.since = now;
        if before == state {
            return;
        }
        if state == Attention::Pauses {
            self.maybe_nod(now, manner);
        }
        let hears = |state| matches!(state, Attention::Listens | Attention::Pauses);
        if hears(before) && hears(state) {
            // One and the same talk goes on.
            return;
        }
        self.sways_at = now;
        self.eyes = Eyes::User;
        let first = if state == Attention::Thinks {
            TAKES_IT_IN_S
        } else {
            manner.on_user
        };
        self.eyes_until = now + self.span(first);
    }

    /// It has something to say: enough of thinking and of nodding.
    pub fn speaks(&mut self) {
        if matches!(self.state, Attention::Thinks | Attention::Pauses) {
            self.state = Attention::Free;
        }
    }

    /// `takes_part`: its body has nothing more important to do.
    pub fn update(&mut self, now: f64, delta: f32, manner: Manner, takes_part: bool) {
        let patience = match self.state {
            Attention::Free => f64::INFINITY,
            Attention::Listens => LISTENS_S,
            Attention::Pauses => PAUSES_S,
            Attention::Thinks => THINKS_S,
        };
        if now - self.since > patience {
            self.state = Attention::Free;
        }
        if self.state != Attention::Free && now >= self.eyes_until {
            self.look_elsewhere(now, manner);
        }
        if self.nod.is_some_and(|nod| !takes_part || nod.is_over(now)) {
            self.nod = None;
        }
        self.sway(now, manner);
        let goal = if takes_part { self.wanted } else { Vec3::ZERO };
        self.held.follow(goal, SWAY_RATE, delta);
    }

    /// Where it looks; `None`: wherever it likes.
    #[must_use]
    pub fn eyes(&self) -> Option<Eyes> {
        (self.state != Attention::Free).then_some(self.eyes)
    }

    /// How far it leans in (radians).
    #[must_use]
    pub fn lean(&self) -> f32 {
        self.held.at.x
    }

    /// Head: x = down, z = tilted (radians).
    #[must_use]
    pub fn head(&self, now: f64) -> Vec3 {
        let nod = self.nod.map_or(0.0, |nod| nod.at(now));
        vec3(nod, 0.0, self.held.at.z)
    }

    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.nod.is_some() || self.held.speed.length() > STILL
    }

    fn span(&mut self, (from, to): (f32, f32)) -> f64 {
        f64::from(self.rng.range(from, to))
    }

    fn side(&mut self) -> f32 {
        if self.rng.share() < 0.5 { -1.0 } else { 1.0 }
    }

    fn maybe_nod(&mut self, now: f64, manner: Manner) {
        if now - self.nodded < NODS_AGAIN_S || self.rng.share() >= NOD_SHARE {
            return;
        }
        let times = if self.rng.share() < TWICE_SHARE {
            2.0
        } else {
            1.0
        };
        let (from, to) = NOD_DEPTH;
        self.nod = Some(Nod {
            // Nobody reacts at once.
            start: now + self.span((0.05, 0.3)),
            length: self.span(NOD_S) as f32 * lerp(1.0, times, 0.6),
            depth: self.rng.range(from, to) * manner.moves,
            times,
        });
        self.nodded = now;
    }

    fn look_elsewhere(&mut self, now: f64, manner: Manner) {
        let was_on_user = self.eyes == Eyes::User;
        let side = self.side();
        let (eyes, time) = if self.state == Attention::Thinks {
            if !was_on_user && self.rng.share() < BACK_SHARE {
                (Eyes::User, BACK_S)
            } else {
                let up = self.rng.range(0.35, 0.7);
                let up = if manner.is_down { -0.8 * up } else { up };
                let at = Vec2::new(side * self.rng.range(0.45, 0.8), up);
                (Eyes::Aside(at), AWAY_S)
            }
        } else if was_on_user {
            let up = self.rng.range(-0.12, 0.05) - if manner.is_down { 0.22 } else { 0.0 };
            let at = Vec2::new(side * self.rng.range(0.15, 0.35), up);
            (Eyes::Aside(at), manner.beside)
        } else {
            (Eyes::User, manner.on_user)
        };
        if self.state == Attention::Thinks
            && let Eyes::Aside(at) = eyes
        {
            // The head tilts to where it looks.
            let (from, to) = TILTS;
            self.wanted = vec3(0.0, 0.0, -at.x.signum() * self.rng.range(from, to)) * manner.moves;
        }
        self.eyes = eyes;
        self.eyes_until = now + self.span(time);
    }

    /// Lean and tilt come and go.
    fn sway(&mut self, now: f64, manner: Manner) {
        match self.state {
            Attention::Free => self.wanted = Vec3::ZERO,
            Attention::Thinks => self.wanted.x = 0.0,
            Attention::Listens | Attention::Pauses if now >= self.sways_at => {
                let (from, to) = TILTS;
                // Now and then it holds its head straight.
                let tilt = if self.rng.share() < 0.3 {
                    0.0
                } else {
                    self.side() * self.rng.range(from, to)
                };
                let (from, to) = LEANS;
                let lean = self.rng.range(from, to);
                self.wanted = vec3(lean * manner.lean, 0.0, tilt * manner.moves);
                self.sways_at = now + self.span(SWAYS_S);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Eyes, Listening, Manner};
    use crate::geom::Rng;
    use nudgeling_protocol::{Attention, Posture};

    const DT: f32 = 1.0 / 60.0;

    fn usual() -> Manner {
        Manner::of(Posture::Natural, false)
    }

    /// Share of the time its eyes are on the user.
    fn on_user(state: Attention, posture: Posture, seconds: f64) -> f32 {
        let mut l = Listening::new(Rng::new(4));
        let manner = Manner::of(posture, false);
        let (mut on, mut all) = (0, 0);
        let mut now = 0.0;
        while now < seconds {
            if now % 30.0 < f64::from(DT) {
                l.set(state, now, manner);
            }
            now += f64::from(DT);
            l.update(now, DT, manner, true);
            on += usize::from(l.eyes() == Some(Eyes::User));
            all += 1;
        }
        on as f32 / all as f32
    }

    #[test]
    fn a_listener_looks_at_the_user_and_a_shy_one_less() {
        let natural = on_user(Attention::Listens, Posture::Natural, 600.0);
        let shy = on_user(Attention::Listens, Posture::Shy, 600.0);
        assert!((0.88..0.99).contains(&natural), "{natural}");
        assert!((0.4..0.8).contains(&shy), "{shy}");
    }

    #[test]
    fn thinking_it_looks_away_but_not_all_the_time() {
        let share = on_user(Attention::Thinks, Posture::Natural, 600.0);
        assert!((0.08..0.4).contains(&share), "{share}");
        let mut l = Listening::new(Rng::new(4));
        l.set(Attention::Thinks, 0.0, usual());
        l.update(0.6, 0.6, usual(), true);
        let Some(Eyes::Aside(at)) = l.eyes() else {
            panic!("away after a moment");
        };
        assert!(at.y > 0.2 && at.x.abs() > 0.3, "up and aside: {at}");
    }

    #[test]
    fn leans_in_and_tilts_its_head_for_a_while() {
        let mut l = Listening::new(Rng::new(4));
        l.set(Attention::Listens, 0.0, usual());
        let (mut tilts, mut before) = (Vec::new(), 0.0);
        for i in 1..=3000_u16 {
            let now = f64::from(i) * f64::from(DT);
            l.update(now, DT, usual(), true);
            assert!((l.head(now).z - before).abs() < 0.01, "without a jump");
            before = l.head(now).z;
            tilts.push(before);
            if i > 120 {
                assert!((0.02..0.11).contains(&l.lean()), "{}", l.lean());
            }
        }
        assert!(tilts.iter().any(|t| *t > 0.02) && tilts.iter().any(|t| *t < -0.02));
        for i in 0..180_u8 {
            l.update(50.0 + f64::from(i) * f64::from(DT), DT, usual(), false);
        }
        assert!(l.lean().abs() < 0.001, "something else is more important");
    }

    #[test]
    fn nods_in_a_pause_but_not_in_every_one() {
        let mut l = Listening::new(Rng::new(9));
        let mut depths = Vec::new();
        for pause in 0..40_u8 {
            let start = f64::from(pause) * 4.0;
            l.set(Attention::Pauses, start, usual());
            let mut deepest = 0.0_f32;
            for i in 0..120_u8 {
                let now = start + f64::from(i) * f64::from(DT);
                l.update(now, DT, usual(), true);
                deepest = deepest.max(l.head(now).x);
            }
            depths.push(deepest);
            l.set(Attention::Listens, start + 2.0, usual());
        }
        let nods: Vec<f32> = depths.iter().copied().filter(|d| *d > 0.01).collect();
        assert!((15..=35).contains(&nods.len()), "{} of 40", nods.len());
        let (least, most) = nods
            .iter()
            .fold((1.0_f32, 0.0_f32), |(a, b), d| (a.min(*d), b.max(*d)));
        assert!(most < 0.16 && most - least > 0.03, "{least} to {most}");
    }

    #[test]
    fn a_talk_nobody_ends_is_over_by_itself() {
        for (state, seconds) in [
            (Attention::Listens, 60.0),
            (Attention::Pauses, 20.0),
            (Attention::Thinks, 45.0),
        ] {
            let mut l = Listening::new(Rng::new(1));
            l.set(state, 5.0, usual());
            l.update(4.0 + seconds, DT, usual(), true);
            assert_eq!(l.state(), state);
            l.update(6.0 + seconds, DT, usual(), true);
            assert_eq!((l.state(), l.eyes()), (Attention::Free, None));
        }
    }

    #[test]
    fn speaking_ends_thinking_and_not_listening() {
        let mut l = Listening::new(Rng::new(1));
        l.set(Attention::Thinks, 0.0, usual());
        l.speaks();
        assert_eq!(l.state(), Attention::Free);
        l.set(Attention::Listens, 0.0, usual());
        l.speaks();
        assert_eq!(l.state(), Attention::Listens, "the user interrupts it");
    }
}
