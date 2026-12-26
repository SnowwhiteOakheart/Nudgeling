//! What the buddy picks up about everyday life: its favourite place, when the
//! user usually shows up and what they do together. Only coarse numbers,
//! never programs or windows.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::bond::Care;

const SPOTS: usize = 10;
/// Other places fade by this with every new visit to one.
const SPOT_FADE: f32 = 0.96;
/// A place means something from this weight on.
const SPOT_KNOWN: f32 = 4.0;
/// Days of arrivals kept / needed for a habit.
const ARRIVALS: usize = 10;
const ARRIVALS_KNOWN: usize = 4;
/// Most arrivals must be this close to the middle one (minutes).
const ARRIVAL_SPREAD: i32 = 60;
/// Within this of the usual time the user is punctual (minutes).
const PUNCTUAL: i32 = 45;
/// A favourite thing: done this often and clearly more than the rest.
const DONE_KNOWN: u32 = 8;
const DONE_LEAD: f64 = 1.3;
/// The hours of the user fade by this with every day.
const HOURS_FADE: f32 = 0.93;
/// They are used to an hour from this many days on ...
const HOUR_KNOWN: f32 = 3.0;
/// ... and this share of the days with the most usual one.
const HOUR_SHARE: f32 = 0.35;
const DAY_MIN: i32 = 24 * 60;

/// Picked-up habits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Habits {
    /// How much each tenth of the floor (left to right) means to it.
    pub spots: [f32; SPOTS],
    /// Minute of the day of the last arrivals, one per day, oldest first.
    pub arrivals: Vec<u16>,
    /// How often they did what together.
    pub done: BTreeMap<Care, u32>,
    /// On about how many of the last days the user was there in each hour.
    pub hours: [f32; 24],
    /// The day and hour that were counted last.
    pub seen: Option<(NaiveDate, u16)>,
    /// The last night on which it said that it is late.
    pub late_on: Option<NaiveDate>,
}

/// From `a` to `b` around the clock, -720..720.
fn apart(a: u16, b: u16) -> i32 {
    (i32::from(b) - i32::from(a) + DAY_MIN * 3 / 2).rem_euclid(DAY_MIN) - DAY_MIN / 2
}

impl Habits {
    /// The user put it at `share` (0 left .. 1 right) or was nice to it there.
    pub fn spot_used(&mut self, share: f32, weight: f32) {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let at = ((share.clamp(0.0, 1.0) * SPOTS as f32) as usize).min(SPOTS - 1);
        for (i, spot) in self.spots.iter_mut().enumerate() {
            *spot = spot.mul_add(SPOT_FADE, if i == at { weight } else { 0.0 });
        }
    }

    /// Middle of its favourite place (0 left .. 1 right).
    #[must_use]
    pub fn favorite_spot(&self) -> Option<f32> {
        let (best, weight) = self
            .spots
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        #[allow(clippy::cast_precision_loss)]
        let middle = (best as f32 + 0.5) / SPOTS as f32;
        (*weight >= SPOT_KNOWN).then_some(middle)
    }

    /// First sight of the user on a new day.
    pub fn arrived(&mut self, minute: u16) {
        self.arrivals.push(minute);
        let excess = self.arrivals.len().saturating_sub(ARRIVALS);
        self.arrivals.drain(..excess);
    }

    /// The user is there in this hour.
    pub fn sees(&mut self, day: NaiveDate, hour: u16) {
        if self.seen == Some((day, hour)) {
            return;
        }
        if self.seen.is_none_or(|(then, _)| then != day) {
            for hour in &mut self.hours {
                *hour *= HOURS_FADE;
            }
        }
        self.seen = Some((day, hour));
        if let Some(count) = self.hours.get_mut(usize::from(hour)) {
            *count += 1.0;
        }
    }

    /// The user is often there in this hour.
    #[must_use]
    pub fn is_used_to(&self, hour: u16) -> bool {
        let count = self.hours.get(usize::from(hour)).copied().unwrap_or(0.0);
        let most = self.hours.iter().copied().fold(0.0, f32::max);
        count >= HOUR_KNOWN && count >= HOUR_SHARE * most
    }

    /// Minute of the day the user usually comes.
    #[must_use]
    pub fn usual_arrival(&self) -> Option<u16> {
        if self.arrivals.len() < ARRIVALS_KNOWN {
            return None;
        }
        // The one closest to all others, around the clock, so late nights work.
        let middle = *self.arrivals.iter().min_by_key(|m| {
            self.arrivals
                .iter()
                .map(|other| apart(**m, *other).abs())
                .sum::<i32>()
        })?;
        let near = self
            .arrivals
            .iter()
            .filter(|m| apart(middle, **m).abs() <= ARRIVAL_SPREAD)
            .count();
        (near * 2 > self.arrivals.len()).then_some(middle)
    }

    /// Arriving at `minute` is right on the usual time.
    #[must_use]
    pub fn is_punctual(&self, minute: u16) -> bool {
        self.usual_arrival()
            .is_some_and(|usual| apart(usual, minute).abs() <= PUNCTUAL)
    }

    /// They did this together.
    pub fn did(&mut self, care: Care) {
        let count = self.done.entry(care).or_default();
        *count = count.saturating_add(1);
    }

    /// What they do together most, if one thing stands out.
    #[must_use]
    pub fn favorite_thing(&self) -> Option<Care> {
        let mut counts: Vec<(u32, Care)> = self.done.iter().map(|(c, n)| (*n, *c)).collect();
        counts.sort_unstable_by(|a, b| b.cmp(a));
        let (first, care) = *counts.first()?;
        let second = counts.get(1).map_or(0, |(n, _)| *n);
        (first >= DONE_KNOWN && f64::from(first) >= f64::from(second) * DONE_LEAD).then_some(care)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrivals(minutes: &[u16]) -> Habits {
        Habits {
            arrivals: minutes.to_vec(),
            ..Habits::default()
        }
    }

    #[test]
    fn usual_arrival_needs_days_and_agreement() {
        assert_eq!(arrivals(&[540, 545, 550]).usual_arrival(), None);
        assert_eq!(
            arrivals(&[540, 545, 550, 1200]).usual_arrival(),
            Some(545),
            "one outlier is fine"
        );
        assert_eq!(arrivals(&[60, 400, 800, 1200]).usual_arrival(), None);
    }

    #[test]
    fn arrivals_work_around_midnight() {
        let habits = arrivals(&[1430, 1435, 5, 10]);
        let usual = habits.usual_arrival().expect("habit");
        assert!(usual == 1435 || usual == 5, "{usual}");
        assert!(habits.is_punctual(20));
        assert!(!habits.is_punctual(720));
    }

    #[test]
    fn only_recent_arrivals_are_kept() {
        let mut habits = Habits::default();
        for m in 0..30 {
            habits.arrived(m);
        }
        assert_eq!(habits.arrivals, (20..30).collect::<Vec<u16>>());
    }

    #[test]
    fn favorites_must_stand_out() {
        let mut habits = Habits::default();
        habits.spot_used(1.0, 2.0);
        assert_eq!(habits.favorite_spot(), None);
        for _ in 0..3 {
            habits.spot_used(1.0, 2.0);
        }
        assert_eq!(habits.favorite_spot(), Some(0.95));
        for _ in 0..8 {
            habits.did(Care::Pat);
        }
        assert_eq!(habits.favorite_thing(), Some(Care::Pat));
        for _ in 0..7 {
            habits.did(Care::Talk);
        }
        assert_eq!(habits.favorite_thing(), None);
    }
}
