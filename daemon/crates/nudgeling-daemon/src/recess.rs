//! A break with the user: the figure shows some exercises, looks into the
//! distance or drinks, and the user joins in. When one is due is decided in
//! [`nudgeling_brain::companion::rests`]. Whether the user joins is told by the
//! time without any input alone.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use jiff::ZonedDateTime;
use nudgeling_brain::companion::lines::Topic;
use nudgeling_brain::companion::rests::Rests;
use nudgeling_brain::companion::{Now, Reaction};
use nudgeling_protocol::{Expression, Gesture};

use crate::life::{Life, lock};

/// An exercise: what it says, and the gestures with the seconds until the next.
type Exercise = (Topic, &'static [(Gesture, f32)]);

const EXERCISES: [Exercise; 5] = [
    (
        Topic::MoveReach,
        &[
            (Gesture::Stretch, 3.2),
            (Gesture::Stretch, 3.2),
            (Gesture::RaiseArms, 5.6),
        ],
    ),
    (
        Topic::MoveShoulders,
        &[
            (Gesture::CircleShoulders, 3.6),
            (Gesture::CircleShoulders, 3.6),
            (Gesture::CircleShoulders, 3.8),
        ],
    ),
    (
        Topic::MoveNeck,
        &[
            (Gesture::TiltHeadLeft, 3.0),
            (Gesture::TiltHeadRight, 3.0),
            (Gesture::TiltHeadLeft, 3.0),
            (Gesture::TiltHeadRight, 3.2),
        ],
    ),
    (
        Topic::MoveSides,
        &[(Gesture::BendSideways, 4.3), (Gesture::BendSideways, 4.5)],
    ),
    (
        Topic::MoveHands,
        &[
            (Gesture::WiggleFingers, 3.4),
            (Gesture::WiggleFingers, 3.4),
            (Gesture::WiggleFingers, 3.6),
        ],
    ),
];
/// It invites the user and leaves time to get up.
const INVITES: Duration = Duration::from_secs(6);
/// Until its line is over, and twenty seconds more.
const LOOKS_AFAR: Duration = Duration::from_secs(25);
/// It waits so long at most until nobody talks.
const PATIENCE: Duration = Duration::from_secs(15);
/// The user has joined in if there was no input for so long at the end.
const JOINED: Duration = Duration::from_secs(15);
/// With input this short ago after the first exercise the user works on.
const WORKS_ON: Duration = Duration::from_secs(4);

/// Whether a break goes on.
#[derive(Debug, Clone, Default)]
pub(crate) struct Recess {
    state: Arc<State>,
    /// Which exercise is left out next.
    left_out: Arc<AtomicUsize>,
}

#[derive(Debug, Default)]
struct State {
    runs: AtomicBool,
    ends: AtomicBool,
}

/// The break goes on until this is dropped.
#[derive(Debug)]
pub(crate) struct Running(Arc<State>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.runs.store(false, Ordering::Release);
    }
}

impl Recess {
    /// A new one, unless one goes on.
    fn begin(&self) -> Option<Running> {
        if self.state.runs.swap(true, Ordering::AcqRel) {
            return None;
        }
        self.state.ends.store(false, Ordering::Release);
        Some(Running(Arc::clone(&self.state)))
    }

    pub(crate) fn runs(&self) -> bool {
        self.state.runs.load(Ordering::Acquire)
    }

    /// The user has enough of it. `false`: none goes on.
    pub(crate) fn end(&self) -> bool {
        let runs = self.runs();
        self.state.ends.store(true, Ordering::Release);
        runs
    }

    fn is_ending(&self) -> bool {
        self.state.ends.load(Ordering::Acquire)
    }

    /// All but one of the exercises, another one each time. `is_close`: only those
    /// for which head and chest are enough.
    fn exercises(&self, is_close: bool) -> Vec<Exercise> {
        let shows = |(_, gestures): &Exercise| gestures.iter().all(|(g, _)| g.shows_close());
        let mut all: Vec<Exercise> = (EXERCISES.into_iter())
            .filter(|exercise| !is_close || shows(exercise))
            .collect();
        let out = self.left_out.fetch_add(1, Ordering::Relaxed) % all.len().max(1);
        if out < all.len() {
            all.remove(out);
        }
        all
    }
}

/// `text` ends a break that goes on.
pub(crate) fn is_enough(text: &str) -> bool {
    const ENOUGH: &[&str] = &[
        "stopp",
        "stop",
        "genug",
        "schluss",
        "aufhören",
        "später",
        "keine zeit",
        "nicht jetzt",
        "enough",
        "later",
        "no time",
        "not now",
        "arrête",
        "plus tard",
        "assez",
        "para",
        "basta",
        "luego",
        "più tardi",
        "chega",
        "depois",
        "стоп",
        "хватит",
        "потом",
        "停",
        "以后",
        "やめて",
        "あとで",
        "그만",
        "나중에",
    ];
    let text = text.to_lowercase();
    if text.split_whitespace().count() > 5 || text.chars().count() > 40 {
        return false;
    }
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    ENOUGH.iter().any(|end| {
        if end.contains(' ')
            || !end
                .chars()
                .any(|c| c.is_alphabetic() && u32::from(c) < 0x3000)
        {
            text.contains(end)
        } else {
            words.contains(end)
        }
    })
}

fn now() -> Now {
    Now::at(&ZonedDateTime::now())
}

impl Life {
    /// Takes a break with the user. `is_asked`: the user wants it, so nobody has
    /// to be invited, and it goes on whatever the user does. `false`: one goes on.
    pub(crate) fn takes_break(&self, rests: Rests, is_asked: bool) -> bool {
        let Some(running) = self.recess().begin() else {
            return false;
        };
        tracing::info!(?rests, is_asked, "a break together");
        let life = self.clone();
        let goes_on = move || {
            tokio::spawn(async move { life.guides(rests, is_asked, running).await });
        };
        self.puts_all_aside();
        // Face to face it stands already, and stays there.
        if rests.moves && !self.body().view().close {
            self.body().once_on_the_floor(goes_on);
        } else {
            goes_on();
        }
        true
    }

    async fn guides(self, rests: Rests, is_asked: bool, running: Running) {
        let is_through = self.shows_break(rests, is_asked).await;
        if !is_asked {
            // On systems that do not tell, nobody is blamed.
            let joined = self.without_input().is_none_or(|time| time >= JOINED);
            lock(self.companion()).rested(rests, joined);
            if is_through && joined {
                self.praises(rests);
            }
        } else if is_through {
            self.praises(rests);
        }
        // Who works on can drink all the same.
        if rests.drink && self.may_rest() {
            tokio::time::sleep(Duration::from_secs(4)).await;
            if self.waits_for_silence().await {
                let reaction = lock(self.companion()).drinks_along();
                self.react(reaction);
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
        drop(running);
    }

    /// `false`: it was ended early.
    async fn shows_break(&self, rests: Rests, is_asked: bool) -> bool {
        if rests.moves {
            if is_asked {
                // It answers the user first.
                tokio::time::sleep(Duration::from_secs(3)).await;
            } else if !self.says(Topic::MoveTogether, None, INVITES).await {
                return false;
            }
            let exercises = self.recess().exercises(self.body().view().close);
            for (i, (topic, gestures)) in exercises.into_iter().enumerate() {
                let works_on =
                    i > 0 && !is_asked && self.without_input().is_some_and(|t| t < WORKS_ON);
                if works_on {
                    tracing::info!("the user works on, no exercises");
                    return false;
                }
                for (n, (gesture, seconds)) in gestures.iter().enumerate() {
                    let time = Duration::from_secs_f32(*seconds);
                    let goes_on = if n == 0 {
                        self.says(topic, Some(*gesture), time).await
                    } else {
                        self.moves(*gesture, time).await
                    };
                    if !goes_on {
                        return false;
                    }
                }
            }
        }
        if rests.eyes {
            if is_asked {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            return self
                .says(Topic::EyesRest, Some(Gesture::LookAfar), LOOKS_AFAR)
                .await;
        }
        true
    }

    fn praises(&self, rests: Rests) {
        let (topic, gesture) = if rests.moves {
            (Topic::MoveDone, Gesture::Cheer)
        } else {
            (Topic::EyesDone, Gesture::Nod)
        };
        self.says_now(topic, Some(gesture));
    }

    fn says_now(&self, topic: Topic, gesture: Option<Gesture>) {
        let line = lock(self.companion()).words(topic);
        let reaction = Reaction {
            face: Some((Expression::Happy, 4000)),
            gesture,
            line: Some(line),
            ..Reaction::default()
        };
        self.react_with(reaction, false);
    }

    /// Once nobody talks; `false`: the break is over.
    async fn says(&self, topic: Topic, gesture: Option<Gesture>, time: Duration) -> bool {
        if !self.waits_for_silence().await {
            return false;
        }
        self.says_now(topic, gesture);
        self.rests_for(time).await
    }

    async fn moves(&self, gesture: Gesture, time: Duration) -> bool {
        self.react(Reaction {
            gesture: Some(gesture),
            ..Reaction::default()
        });
        self.rests_for(time).await
    }

    async fn waits_for_silence(&self) -> bool {
        let since = tokio::time::Instant::now();
        while self.is_talking() && since.elapsed() < PATIENCE {
            if !self.rests_for(Duration::from_millis(250)).await {
                return false;
            }
        }
        self.may_rest()
    }

    async fn rests_for(&self, time: Duration) -> bool {
        let until = tokio::time::Instant::now() + time;
        loop {
            let left = until.saturating_duration_since(tokio::time::Instant::now());
            if !self.may_rest() {
                return false;
            }
            if left.is_zero() {
                return true;
            }
            tokio::time::sleep(left.min(Duration::from_millis(250))).await;
        }
    }

    /// Nobody ended it, and the figure can be seen.
    fn may_rest(&self) -> bool {
        !self.recess().is_ending() && self.can_take_break()
    }

    /// The user asks for a break.
    pub(crate) fn is_asked_for_break(&self, rests: Rests) -> bool {
        lock(self.companion()).rests_now(now(), rests);
        self.takes_break(rests, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_one_break_at_a_time() {
        let recess = Recess::default();
        let running = recess.begin().expect("begins");
        assert!(recess.runs() && recess.begin().is_none());
        assert!(recess.end() && recess.is_ending());
        drop(running);
        assert!(!recess.runs() && !recess.end());
        let _again = recess.begin().expect("begins again");
        assert!(!recess.is_ending());
    }

    #[test]
    fn shows_other_exercises_each_time_for_about_a_minute() {
        let recess = Recess::default();
        let mut left_out = Vec::new();
        for _ in 0..EXERCISES.len() {
            let all: Vec<Exercise> = recess.exercises(false);
            assert_eq!(all.len(), 4);
            let seconds: f32 = all.iter().flat_map(|e| e.1).map(|g| g.1).sum();
            assert!((35.0..55.0).contains(&seconds), "{seconds}");
            left_out.extend(
                EXERCISES
                    .iter()
                    .map(|e| e.0)
                    .find(|t| all.iter().all(|e| e.0 != *t)),
            );
        }
        left_out.dedup();
        assert_eq!(left_out.len(), EXERCISES.len());
    }

    #[test]
    fn face_to_face_it_shows_what_can_be_seen_there() {
        let recess = Recess::default();
        for _ in 0..EXERCISES.len() {
            let all = recess.exercises(true);
            assert_eq!(all.len(), 3);
            assert!(all.iter().flat_map(|e| e.1).all(|(g, _)| g.shows_close()));
        }
    }

    #[test]
    fn hears_when_it_is_enough() {
        for text in [
            "Stopp!",
            "Nicht jetzt",
            "ok, später bitte",
            "stop it",
            "Not now.",
            "やめて",
        ] {
            assert!(is_enough(text), "{text}");
        }
        for text in [
            "Wie spät ist es?",
            "Das macht Spaß",
            "Erzähl mir später noch einmal in Ruhe die Geschichte",
        ] {
            assert!(!is_enough(text), "{text}");
        }
    }
}
