//! Chooses among lines so that it does not say the same thing again soon.

use std::collections::VecDeque;

use crate::mood::XorShift;

/// So many lines are remembered as said.
const REMEMBERED: usize = 400;

/// Draws lines and remembers which ones were said, across restarts.
#[derive(Debug, Clone)]
pub(super) struct Speaker {
    rng: XorShift,
    /// Checksums of what was said, newest last.
    said: VecDeque<u32>,
}

/// FNV-1a: must stay the same, the checksums are stored.
fn checksum(line: &str) -> u32 {
    line.bytes().fold(0x811c_9dc5, |sum, byte| {
        (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

impl Speaker {
    pub(super) fn new(seed: u64, said: &[u32]) -> Self {
        Self {
            rng: XorShift::new(seed),
            said: said.iter().rev().take(REMEMBERED).rev().copied().collect(),
        }
    }

    /// What was said, to be stored.
    pub(super) fn said(&self) -> Vec<u32> {
        self.said.iter().copied().collect()
    }

    /// 0..1.
    pub(super) fn roll(&mut self) -> f32 {
        self.rng.next_f32()
    }

    /// One of `lines` that was not said yet, or else one of those said longest
    /// ago. Empty if there are none.
    pub(super) fn choose(&mut self, lines: &[String]) -> String {
        let last_said = |line: &String| {
            let sum = checksum(line);
            self.said.iter().rposition(|s| *s == sum)
        };
        // `None`, never said, sorts first.
        let mut by_age: Vec<_> = lines.iter().map(|line| (last_said(line), line)).collect();
        by_age.sort_by_key(|(at, _)| *at);
        let fresh = by_age.iter().filter(|(at, _)| at.is_none()).count();
        let open = if fresh > 0 {
            fresh
        } else {
            by_age.len().div_ceil(2)
        };
        if open == 0 {
            return String::new();
        }
        let line = by_age[self.rng.next_index(open)].1.clone();
        self.said.push_back(checksum(&line));
        if self.said.len() > REMEMBERED {
            self.said.pop_front();
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn lines(count: usize) -> Vec<String> {
        (0..count).map(|i| format!("line {i}")).collect()
    }

    #[test]
    fn says_everything_before_it_repeats_itself() {
        let lines = lines(9);
        let mut speaker = Speaker::new(3, &[]);
        let first: BTreeSet<String> = (0..9).map(|_| speaker.choose(&lines)).collect();
        assert_eq!(first.len(), 9);
        let mut before = String::new();
        for _ in 0..50 {
            let line = speaker.choose(&lines);
            assert_ne!(line, before);
            before = line;
        }
    }

    #[test]
    fn remembers_across_a_restart() {
        let lines = lines(4);
        let mut speaker = Speaker::new(3, &[]);
        let said: Vec<String> = (0..3).map(|_| speaker.choose(&lines)).collect();
        let mut again = Speaker::new(99, &speaker.said());
        assert!(!said.contains(&again.choose(&lines)));
        assert_eq!(again.choose(&[]), "");
    }
}
