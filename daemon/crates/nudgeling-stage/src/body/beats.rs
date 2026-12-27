//! Which small movements go with the words, and when. They come by the
//! utterance, before or after the lip-sync of it, and play by its clock. Time
//! is passed in.

use nudgeling_figure::talking::{Beat, STROKES, Stroke};
use nudgeling_protocol::{BeatKind, SpeechBeat};

use crate::geom::{Rng, lerp, smoothstep};

/// A hand winds up this long before the word (s); shorter if there is no time.
const WINDS_UP_S: (f32, f32) = (0.14, 0.24);
/// Later than this (s) a movement no longer fits its word.
const TOO_LATE_S: f32 = 0.3;
/// Movements of the hands and of the head alone are at least this far apart (s).
const HANDS_APART_S: f64 = 0.42;
const APART_S: f64 = 0.2;
/// Nobody spoke the utterance: forgotten after this long (s).
const WAITS_S: f64 = 10.0;
/// Broken off it lets go within this time (s).
const LETS_GO_S: f32 = 0.22;
/// Size for a strength of 0 and 1, and how much it varies.
const SIZES: (f32, f32) = (0.55, 1.05);
const VARIES: (f32, f32) = (0.82, 1.18);
/// Larger ones may take both hands, so often.
const BOTH_FROM: f32 = 0.9;
const BOTH_SHARE: f32 = 0.35;
/// A question moves a hand as well, so often.
const ASKS_WITH_HAND: f32 = 0.45;

#[derive(Debug)]
struct Waiting {
    utterance: u64,
    since: f64,
    /// The next one is the last.
    beats: Vec<SpeechBeat>,
}

#[derive(Debug, Clone, Copy)]
struct Playing {
    start: f64,
    stroke: Stroke,
    broken_off: Option<f64>,
}

impl Playing {
    fn at(&self, now: f64) -> Stroke {
        let gone = self.broken_off.map_or(0.0, |at| (now - at) as f32);
        Stroke {
            time: (now - self.start) as f32,
            weight: 1.0 - smoothstep(0.0, LETS_GO_S, gone),
            ..self.stroke
        }
    }

    fn is_over(&self, now: f64) -> bool {
        let stroke = self.at(now);
        stroke.time >= stroke.hits + stroke.beat.lasts() || stroke.weight <= 0.0
    }
}

#[derive(Debug)]
pub struct Beats {
    waiting: Vec<Waiting>,
    playing: Vec<Playing>,
    /// The utterance it says or said last.
    said: Option<u64>,
    is_left: bool,
    moved: f64,
    hands_moved: f64,
    rng: Rng,
}

const fn beat_of(kind: BeatKind) -> Beat {
    match kind {
        BeatKind::Stress => Beat::Stress,
        BeatKind::Open => Beat::Open,
        BeatKind::Shrug => Beat::Shrug,
        BeatKind::Yes => Beat::Yes,
        BeatKind::No => Beat::No,
        BeatKind::Me => Beat::Me,
        BeatKind::You => Beat::You,
        BeatKind::Ask => Beat::Ask,
    }
}

impl Beats {
    #[must_use]
    pub fn new(mut rng: Rng) -> Self {
        Self {
            waiting: Vec::new(),
            playing: Vec::new(),
            said: None,
            is_left: rng.share() < 0.5,
            moved: f64::NEG_INFINITY,
            hands_moved: f64::NEG_INFINITY,
            rng,
        }
    }

    /// What goes with this utterance, whether it says that already or not yet.
    pub fn add(&mut self, utterance: u64, beats: Vec<SpeechBeat>, now: f64) {
        if beats.is_empty() {
            return;
        }
        self.waiting.retain(|w| now - w.since < WAITS_S);
        let place = self.waiting.iter().position(|w| w.utterance == utterance);
        let place = place.unwrap_or_else(|| {
            self.waiting.push(Waiting {
                utterance,
                since: now,
                beats: Vec::new(),
            });
            self.waiting.len() - 1
        });
        let waiting = &mut self.waiting[place];
        waiting.beats.extend(beats);
        waiting.beats.sort_by_key(|b| std::cmp::Reverse(b.at_ms));
    }

    /// It does not say (the rest of) this utterance.
    pub fn stop(&mut self, utterance: u64, now: f64) {
        self.waiting.retain(|w| w.utterance != utterance);
        if self.said == Some(utterance) {
            for playing in &mut self.playing {
                playing.broken_off.get_or_insert(now);
            }
        }
    }

    /// `says`: the utterance it says now and how far it is (ms), `size`: how
    /// large its movements are, 1 = as usual.
    pub fn update(&mut self, now: f64, says: Option<(u64, u32)>, size: f32) {
        self.playing.retain(|p| !p.is_over(now));
        let Some((utterance, said_ms)) = says else {
            return;
        };
        if self.said != Some(utterance) {
            // Whatever is left of the last one is too late.
            if let Some(last) = self.said.replace(utterance) {
                self.waiting.retain(|w| w.utterance != last);
            }
        }
        let Some(place) = self.waiting.iter().position(|w| w.utterance == utterance) else {
            return;
        };
        while let Some(beat) = self.waiting[place].beats.last().copied() {
            let left = (f64::from(beat.at_ms) - f64::from(said_ms)) as f32 / 1000.0;
            if left > WINDS_UP_S.1 {
                return;
            }
            self.waiting[place].beats.pop();
            if left > -TOO_LATE_S {
                self.begin(now, beat, left.max(WINDS_UP_S.0), size);
            }
        }
        self.waiting.swap_remove(place);
    }

    fn begin(&mut self, now: f64, wanted: SpeechBeat, hits: f32, size: f32) {
        if now - self.moved < APART_S || self.playing.len() >= STROKES {
            return;
        }
        let beat = beat_of(wanted.kind);
        let strength = if wanted.strength.is_finite() {
            wanted.strength.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let varies = self.rng.range(VARIES.0, VARIES.1);
        let size = (lerp(SIZES.0, SIZES.1, strength) * varies * size).clamp(0.1, 1.5);
        let is_wished = match beat {
            // Not every stressed word is worth a hand.
            Beat::Stress => self.rng.share() < 0.4 + 0.6 * strength,
            Beat::Ask => self.rng.share() < ASKS_WITH_HAND,
            _ => true,
        };
        let has_hand = beat.has_hands() && is_wished && now - self.hands_moved >= HANDS_APART_S;
        if has_hand {
            self.is_left = !self.is_left;
            self.hands_moved = now;
        }
        self.moved = now;
        let is_both = beat == Beat::Shrug
            || (beat == Beat::Open && size > BOTH_FROM && self.rng.share() < BOTH_SHARE);
        self.playing.push(Playing {
            start: now,
            stroke: Stroke {
                beat,
                is_left: self.is_left,
                has_hand,
                is_both,
                size,
                time: 0.0,
                hits,
                weight: 1.0,
            },
            broken_off: None,
        });
    }

    /// What moves right now, the oldest first.
    #[must_use]
    pub fn strokes(&self, now: f64) -> [Option<Stroke>; STROKES] {
        std::array::from_fn(|i| self.playing.get(i).map(|p| p.at(now)))
    }

    #[must_use]
    pub fn is_moving(&self) -> bool {
        !self.playing.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::Beats;
    use crate::geom::Rng;
    use nudgeling_figure::talking::{Beat, Stroke};
    use nudgeling_protocol::{BeatKind, SpeechBeat};

    const DT: f64 = 1.0 / 60.0;

    fn beat(at_ms: u32, kind: BeatKind) -> SpeechBeat {
        SpeechBeat {
            at_ms,
            kind,
            strength: 1.0,
        }
    }

    /// Plays from `from` to `to` (s) an utterance that began at `begun`, and
    /// returns when each movement hits.
    fn play(b: &mut Beats, utterance: u64, begun: f64, from: f64, to: f64) -> Vec<(f64, Stroke)> {
        let mut out: Vec<(f64, Stroke)> = Vec::new();
        for i in 0..((to - from) / DT) as u32 {
            let now = from + f64::from(i) * DT;
            let said = ((now - begun) * 1000.0) as u32;
            b.update(now, Some((utterance, said)), 1.0);
            for stroke in b.strokes(now).into_iter().flatten() {
                if stroke.time == 0.0 {
                    out.push((now + f64::from(stroke.hits), stroke));
                }
            }
        }
        out
    }

    #[test]
    fn hits_with_the_word_and_takes_turns_with_the_hands() {
        let mut b = Beats::new(Rng::new(1));
        let words = [500, 1200, 2000, 2900].map(|at| beat(at, BeatKind::Stress));
        b.add(1, words.to_vec(), 0.0);
        let seen = play(&mut b, 1, 0.0, 0.0, 4.0);
        assert_eq!(seen.len(), 4);
        for ((hit, stroke), word) in seen.iter().zip(words) {
            assert!((hit - f64::from(word.at_ms) / 1000.0).abs() < 0.02, "{hit}");
            assert!(stroke.has_hand);
        }
        assert!(seen.windows(2).all(|w| w[0].1.is_left != w[1].1.is_left));
        assert!(seen.windows(2).any(|w| w[0].1.size != w[1].1.size));
        assert!(!b.is_moving() && b.waiting.is_empty());
    }

    #[test]
    fn beats_may_come_before_or_after_the_first_viseme() {
        let mut b = Beats::new(Rng::new(1));
        // The next sentence is announced while it still says this one.
        b.add(1, vec![beat(900, BeatKind::Yes)], 0.0);
        b.add(2, vec![beat(300, BeatKind::No)], 0.1);
        let first = play(&mut b, 1, 0.0, 0.0, 1.0);
        assert_eq!(first.len(), 1, "only its own");
        assert_eq!(first[0].1.beat, Beat::Yes);
        let second = play(&mut b, 2, 1.0, 1.0, 2.0);
        assert!(second.iter().any(|(_, s)| s.beat == Beat::No));
        // Late: one is over, one still fits.
        let mut b = Beats::new(Rng::new(1));
        play(&mut b, 3, 0.0, 0.0, 0.5);
        b.add(
            3,
            vec![beat(100, BeatKind::Yes), beat(450, BeatKind::Me)],
            0.5,
        );
        let seen = play(&mut b, 3, 0.0, 0.5, 1.0);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].1.beat, Beat::Me);
    }

    #[test]
    fn nothing_moves_on_once_it_is_silenced() {
        let mut b = Beats::new(Rng::new(1));
        b.add(
            1,
            vec![beat(200, BeatKind::Open), beat(900, BeatKind::Me)],
            0.0,
        );
        play(&mut b, 1, 0.0, 0.0, 0.25);
        let before = b.strokes(0.25)[0].map_or(0.0, |s| s.share());
        b.stop(1, 0.25);
        let after = b.strokes(0.26)[0].map_or(0.0, |s| s.share());
        assert!(
            before > 0.5 && (before - after).abs() < 0.1,
            "lets go softly"
        );
        assert!(play(&mut b, 1, 0.0, 0.27, 2.0).is_empty(), "no other one");
        assert!(!b.is_moving());
        // Stopped before it began.
        b.add(5, vec![beat(200, BeatKind::Open)], 2.0);
        b.stop(5, 2.0);
        assert!(play(&mut b, 5, 2.0, 2.0, 3.0).is_empty());
    }

    #[test]
    fn a_flood_of_beats_becomes_a_few_movements() {
        let mut b = Beats::new(Rng::new(2));
        let words = (0..60).map(|i| beat(i * 50, BeatKind::Stress)).collect();
        b.add(1, words, 0.0);
        let seen = play(&mut b, 1, 0.0, 0.0, 3.5);
        let hands = seen.iter().filter(|(_, s)| s.has_hand).count();
        assert!(seen.len() <= 16 && hands <= 8, "{} {hands}", seen.len());
    }

    #[test]
    fn beats_nobody_speaks_are_forgotten() {
        let mut b = Beats::new(Rng::new(2));
        for i in 0..100_u32 {
            b.add(u64::from(i), vec![beat(0, BeatKind::Yes)], f64::from(i));
        }
        assert!(b.waiting.len() <= 10);
    }
}
