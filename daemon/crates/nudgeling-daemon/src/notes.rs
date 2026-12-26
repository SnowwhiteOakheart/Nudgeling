//! Now and then something arrives on a paper plane or stands on a small sign
//! instead of being in the usual bubble.

use std::sync::atomic::{AtomicU32, Ordering};

use nudgeling_protocol::{DaemonToStage, NoteLook};

/// After so many texts it starts over: most of them are bubbles.
const ROUND: u32 = 6;

/// Counts what was said, so that the change is regular but rare.
#[derive(Debug, Default)]
pub struct Notes(AtomicU32);

impl Notes {
    /// The message that shows `text` for `duration_ms`, whatever it looks like.
    pub fn message(&self, text: &str, duration_ms: u32) -> DaemonToStage {
        let text = text.to_owned();
        let look = match self.0.fetch_add(1, Ordering::Relaxed) % ROUND {
            2 => NoteLook::PaperPlane,
            5 => NoteLook::Sign,
            _ => return DaemonToStage::ShowBubble { text, duration_ms },
        };
        DaemonToStage::ShowNote {
            text,
            duration_ms,
            look,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_texts_stay_bubbles() {
        let notes = Notes::default();
        let all: Vec<_> = (0..12).map(|_| notes.message("Tee!", 5000)).collect();
        let is_bubble = |m: &&DaemonToStage| matches!(m, DaemonToStage::ShowBubble { .. });
        assert_eq!(all.iter().filter(is_bubble).count(), 8);
        for message in all {
            let (DaemonToStage::ShowBubble { text, duration_ms }
            | DaemonToStage::ShowNote {
                text, duration_ms, ..
            }) = message
            else {
                panic!("something else");
            };
            assert_eq!((text.as_str(), duration_ms), ("Tee!", 5000));
        }
    }
}
