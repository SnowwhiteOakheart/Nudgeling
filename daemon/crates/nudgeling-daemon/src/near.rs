//! What the figure does by itself while it stands face to face with the user:
//! now and then a small gesture, or something at the glass between them.

use nudgeling_protocol::Gesture;

/// Until the first one, and from one to the next (ms), at least and at most.
const FIRST_MS: (i64, i64) = (12_000, 25_000);
const NEXT_MS: (i64, i64) = (25_000, 70_000);

/// How often each comes; the last ones only while the user does not type.
const CALM: [(Gesture, f32); 6] = [
    (Gesture::BrushHair, 4.0),
    (Gesture::RestChin, 3.0),
    (Gesture::TiltHeadLeft, 1.5),
    (Gesture::TiltHeadRight, 1.5),
    (Gesture::Yawn, 1.0),
    (Gesture::CircleShoulders, 1.0),
];
const LIVELY: [(Gesture, f32); 3] = [
    (Gesture::BreatheGlass, 1.6),
    (Gesture::KnockGlass, 1.6),
    (Gesture::Wave, 1.0),
];
/// It yawns so much more often when it is tired.
const TIRED: f32 = 5.0;

/// When the next one comes.
#[derive(Debug, Default)]
pub(crate) struct Near {
    next: Option<i64>,
    last: Option<Gesture>,
}

/// Any number, 0..1.
pub(crate) fn share() -> f32 {
    let mut bytes = [0_u8; 2];
    if getrandom::fill(&mut bytes).is_err() {
        return 0.5;
    }
    f32::from(u16::from_le_bytes(bytes)) / 65_536.0
}

/// How things are.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Moment {
    /// Any clock (ms).
    pub now: i64,
    /// It stands there and does nothing else.
    pub at_ease: bool,
    pub is_tired: bool,
    /// The user types, or it is a time to be quiet.
    pub is_calm: bool,
}

impl Near {
    /// It went back to its place.
    pub fn leaves(&mut self) {
        *self = Self::default();
    }

    /// What it does now, if anything. The rolls are 0..1.
    pub fn take(&mut self, moment: Moment, [which, when]: [f32; 2]) -> Option<Gesture> {
        let after = |(least, most): (i64, i64)| {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let more = ((most - least) as f32 * when) as i64;
            moment.now + least + more
        };
        let next = *self.next.get_or_insert_with(|| after(FIRST_MS));
        if moment.now < next || !moment.at_ease {
            return None;
        }
        self.next = Some(after(NEXT_MS));
        let all = || {
            CALM.iter()
                .chain(LIVELY.iter().filter(|_| !moment.is_calm))
                .filter(|(gesture, _)| self.last != Some(*gesture))
                .map(|(gesture, often)| {
                    let yawns = moment.is_tired && *gesture == Gesture::Yawn;
                    (*gesture, if yawns { often * TIRED } else { *often })
                })
        };
        let mut at = which * all().map(|(_, often)| often).sum::<f32>();
        let found = all().find(|(_, often)| {
            at -= often;
            at < 0.0
        });
        self.last = found
            .or_else(|| all().next_back())
            .map(|(gesture, _)| gesture);
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOMENT: Moment = Moment {
        now: 0,
        at_ease: true,
        is_tired: false,
        is_calm: false,
    };

    /// All it does within five hours, one look in a second.
    fn hours(moment: Moment) -> Vec<Gesture> {
        let mut near = Near::default();
        (0..18_000_u16)
            .filter_map(|second| {
                let roll = |step: f32| (f32::from(second) * step).fract();
                let now = i64::from(second) * 1000;
                near.take(Moment { now, ..moment }, [roll(0.618_034), roll(0.414_214)])
            })
            .collect()
    }

    #[test]
    fn does_something_else_every_now_and_then() {
        let all = hours(MOMENT);
        assert!((250..=720).contains(&all.len()), "{}", all.len());
        assert!(all.windows(2).all(|two| two[0] != two[1]));
        for (gesture, _) in CALM.iter().chain(&LIVELY) {
            assert!(all.contains(gesture), "{gesture:?}");
            assert!(gesture.shows_close(), "{gesture:?}");
        }
    }

    #[test]
    fn does_not_knock_while_the_user_types() {
        let all = hours(Moment {
            is_calm: true,
            ..MOMENT
        });
        assert!(!all.is_empty());
        assert!(LIVELY.iter().all(|(gesture, _)| !all.contains(gesture)));
    }

    #[test]
    fn yawns_when_it_is_tired() {
        let yawns = |is_tired| {
            let all = hours(Moment { is_tired, ..MOMENT });
            all.iter().filter(|g| **g == Gesture::Yawn).count()
        };
        assert!(yawns(true) > 2 * yawns(false));
    }

    #[test]
    fn waits_while_it_plays() {
        assert!(
            hours(Moment {
                at_ease: false,
                ..MOMENT
            })
            .is_empty()
        );
    }
}
