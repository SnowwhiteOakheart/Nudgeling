//! Somebody talks while the buddy does: the user, or only a noise?
//!
//! It lowers its voice at once, and falls silent when somebody goes on talking or
//! wants it to stop. After a noise or a short "ja, stimmt" it goes on as loud
//! as before.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::conversation::Conversation;

/// Audio needed for the first look, and more for each further one. The
/// utterance starts up to 0.3 s before the voice; 0.4 s of a voice were enough
/// in all of six sentences.
const LOOK_AFTER: Duration = Duration::from_millis(550);
const LOOK_AGAIN: Duration = Duration::from_millis(250);
/// So many looks in a row must find words while it goes on, unless they are a
/// command such as "stopp", which counts at once. Of sounds like a
/// voice the first often had one, surely, and the next none.
const LOOKS: u32 = 2;

/// Whoever talks for less than this (with up to 0.3 s before the voice) only
/// throws something in.
const SHORT: Duration = Duration::from_millis(2100);
/// At a pause so much silence is part of the utterance.
const PAUSE: Duration = Duration::from_millis(260);

/// What was looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Heard {
    /// An utterance that goes on.
    Part,
    /// All of it, up to a pause.
    Whole,
}

/// What the user said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Words {
    /// Nothing, it was a noise.
    None,
    Some,
    /// Its name. Noises become that, too, as the ears expect it.
    Call,
    /// It should be silent at once.
    Halt,
}

/// What a buddy that is talked over has to do.
pub(crate) trait Speaks: Send + Sync {
    /// Lowers its voice, or raises it again.
    fn soften(&self, softly: bool);
    /// Falls silent.
    fn interrupt(&self);
}

impl Speaks for Conversation {
    fn soften(&self, softly: bool) {
        Self::soften(self, softly);
    }

    fn interrupt(&self) {
        Self::interrupt(self);
    }
}

/// One such moment. When the last clone is gone it is over, and the buddy
/// speaks as loud as before.
#[derive(Clone)]
pub(crate) struct TalkOver(Arc<Inner>);

struct Inner {
    buddy: Arc<dyn Speaks>,
    /// Held while it falls silent: whoever comes later finds that done and
    /// cannot cut off the answer.
    is_decided: Mutex<bool>,
    /// Looks in a row that found words.
    in_a_row: AtomicU32,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.buddy.soften(false);
    }
}

impl TalkOver {
    /// Lowers the voice of `buddy`.
    pub fn start(buddy: Arc<dyn Speaks>) -> Self {
        tracing::info!("somebody talks too, it lowers its voice");
        buddy.soften(true);
        Self(Arc::new(Inner {
            buddy,
            is_decided: Mutex::new(false),
            in_a_row: AtomicU32::new(0),
        }))
    }

    /// `words` were found in an utterance that took `length` so far. Once it is
    /// certain that the user wants to talk, the buddy falls silent.
    pub fn looked(&self, heard: Heard, words: Words, length: Duration) {
        if words == Words::None {
            self.0.in_a_row.store(0, Ordering::Relaxed);
            return;
        }
        let looks = self.0.in_a_row.fetch_add(1, Ordering::Relaxed) + 1;
        if heard == Heard::Part && words != Words::Halt && looks < LOOKS {
            return;
        }
        let short = match heard {
            Heard::Part => SHORT,
            Heard::Whole => SHORT + PAUSE,
        };
        if words == Words::Some && length < short {
            return;
        }
        let mut is_decided = self
            .0
            .is_decided
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !std::mem::replace(&mut *is_decided, true) {
            tracing::info!("barge-in");
            self.0.buddy.interrupt();
        }
    }

    /// Whether it fell silent for the user.
    #[must_use]
    pub fn is_decided(&self) -> bool {
        *self
            .0
            .is_decided
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// When to look at an utterance that goes on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Looks {
    next: Duration,
}

impl Default for Looks {
    fn default() -> Self {
        Self { next: LOOK_AFTER }
    }
}

impl Looks {
    /// Whether it is time with this much audio.
    pub fn is_due(&mut self, heard: Duration) -> bool {
        let is_due = heard >= self.next;
        if is_due {
            self.next = heard + LOOK_AGAIN;
        }
        is_due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicI32;

    const LONG: Duration = Duration::from_secs(3);

    #[derive(Default)]
    struct Buddy {
        soft: AtomicI32,
        interrupted: AtomicI32,
    }

    impl Speaks for Buddy {
        fn soften(&self, softly: bool) {
            self.soft
                .fetch_add(if softly { 1 } else { -1 }, Ordering::Relaxed);
        }

        fn interrupt(&self) {
            self.interrupted.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_noise_only_lowers_the_voice_for_a_moment() {
        let buddy = Arc::new(Buddy::default());
        let moment = TalkOver::start(buddy.clone());
        let look = moment.clone();
        drop(moment);
        assert_eq!(buddy.soft.load(Ordering::Relaxed), 1, "still looking");
        assert!(!look.is_decided());
        drop(look);
        assert_eq!(buddy.soft.load(Ordering::Relaxed), 0);
        assert_eq!(buddy.interrupted.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn the_user_silences_it_only_once() {
        let buddy = Arc::new(Buddy::default());
        let moment = TalkOver::start(buddy.clone());
        moment.looked(Heard::Whole, Words::Some, LONG);
        // A look that comes late must not cut off the answer.
        moment.clone().looked(Heard::Whole, Words::Some, LONG);
        assert!(moment.is_decided());
        assert_eq!(buddy.interrupted.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn while_it_goes_on_two_looks_must_agree() {
        let buddy = Arc::new(Buddy::default());
        let moment = TalkOver::start(buddy.clone());
        for words in [Words::Some, Words::None, Words::Some] {
            moment.looked(Heard::Part, words, LONG);
            assert!(!moment.is_decided());
        }
        moment.looked(Heard::Part, Words::Some, LONG);
        assert_eq!(buddy.interrupted.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_few_words_do_not_stop_it_unless_they_say_so() {
        let buddy = Arc::new(Buddy::default());
        let moment = TalkOver::start(buddy.clone());
        for ms in [600, 900, 1200, 1500, 1800] {
            moment.looked(Heard::Part, Words::Some, Duration::from_millis(ms));
        }
        moment.looked(Heard::Whole, Words::Some, Duration::from_millis(2200));
        assert!(!moment.is_decided(), "only thrown in");
        // The user goes on after the pause.
        moment.looked(Heard::Part, Words::Some, Duration::from_millis(2400));
        assert!(moment.is_decided());
        let moment = TalkOver::start(buddy.clone());
        moment.looked(Heard::Whole, Words::Halt, Duration::from_millis(900));
        assert!(moment.is_decided());
        assert_eq!(buddy.interrupted.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_command_counts_at_once_and_the_name_at_the_second_look() {
        let buddy = Arc::new(Buddy::default());
        let moment = TalkOver::start(buddy.clone());
        moment.looked(Heard::Part, Words::Halt, LOOK_AFTER);
        assert!(moment.is_decided());
        let moment = TalkOver::start(buddy.clone());
        moment.looked(Heard::Part, Words::Call, LOOK_AFTER);
        assert!(!moment.is_decided());
        moment.looked(Heard::Part, Words::Call, LOOK_AFTER + LOOK_AGAIN);
        assert!(moment.is_decided());
    }

    #[test]
    fn looks_again_while_it_goes_on() {
        let mut looks = Looks::default();
        let due: Vec<u64> = (0..20)
            .map(|i| i * 100)
            .filter(|&ms| looks.is_due(Duration::from_millis(ms)))
            .collect();
        assert_eq!(due, [600, 900, 1200, 1500, 1800]);
    }
}
