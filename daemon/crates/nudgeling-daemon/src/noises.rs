//! Sounds it makes with its own voice, without words: a huff, a giggle, a yawn.
//!
//! They are made once for each voice and language and wait in memory, so that
//! one comes in the very moment. Nothing here needs the language model.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nudgeling_brain::companion::Reaction;
use nudgeling_brain::mood::Stimulus;
use nudgeling_protocol::{Expression, Gesture, Language};
use nudgeling_voice::wav::Pcm;

/// Between two of them ...
const LEAST_GAP: Duration = Duration::from_secs(3);
/// ... and before the same comes again.
const SAME_AGAIN: Duration = Duration::from_secs(9);
/// Longer than this it is no sound but something the model made up.
const LONGEST_SECS: f32 = 3.0;
/// All are equally loud; a shout is not louder than a sentence.
const PEAK: f32 = 0.5;
/// Quieter than this part of the peak is silence before and after.
const SILENCE: f32 = 0.03;

/// A sound without words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Noise {
    /// Offended.
    Huff,
    /// Amused, or up to something.
    Giggle,
    /// Loses its balance.
    Whoa,
    /// Somebody does something to it.
    Hey,
    /// Surprised.
    Gasp,
    /// Tired.
    Yawn,
    /// Weary or relieved.
    Sigh,
    /// That was hard work.
    Oof,
    /// Sticks out its tongue.
    Bleh,
    /// Laughs from above.
    Ohoho,
}

impl Noise {
    /// Every one.
    pub const ALL: [Self; 10] = [
        Self::Huff,
        Self::Giggle,
        Self::Whoa,
        Self::Hey,
        Self::Gasp,
        Self::Yawn,
        Self::Sigh,
        Self::Oof,
        Self::Bleh,
        Self::Ohoho,
    ];

    /// What goes with a gesture.
    #[must_use]
    pub const fn with(gesture: Gesture) -> Option<Self> {
        match gesture {
            Gesture::Sulk | Gesture::FlingAway => Some(Self::Huff),
            Gesture::Yawn => Some(Self::Yawn),
            Gesture::Sigh | Gesture::RollEyes | Gesture::Facepalm => Some(Self::Sigh),
            Gesture::StickOutTongue | Gesture::PullEyelid | Gesture::MakeFace => Some(Self::Bleh),
            Gesture::NobleLaugh => Some(Self::Ohoho),
            Gesture::Flinch | Gesture::PushAway => Some(Self::Hey),
            Gesture::PushUps | Gesture::Handstand | Gesture::TouchToes => Some(Self::Oof),
            _ => None,
        }
    }

    /// What goes with a reaction.
    #[must_use]
    pub fn of(reaction: &Reaction) -> Option<Self> {
        if let Some(noise) = reaction.gesture.and_then(Self::with) {
            return Some(noise);
        }
        match (reaction.face.map(|(face, _)| face), reaction.stimulus) {
            (Some(Expression::Angry | Expression::Pout), _) => Some(Self::Huff),
            (Some(Expression::Smirk), _) => Some(Self::Giggle),
            (Some(Expression::Surprised), _) => Some(Self::Gasp),
            (Some(Expression::Sad | Expression::Dizzy), Some(Stimulus::Startled)) => {
                Some(Self::Oof)
            }
            _ => None,
        }
    }

    /// How it is spelled for the speech server.
    #[must_use]
    pub const fn spelled(self, language: Language) -> &'static str {
        // de, en, es, fr, it, ja, ko, pt, ru, zh
        let all: [&str; 10] = match self {
            Self::Huff => [
                "Hmpf!",
                "Hmph!",
                "¡Hum!",
                "Hmpf !",
                "Uff!",
                "ふんっ！",
                "흥!",
                "Hunf!",
                "Хм!",
                "哼！",
            ],
            Self::Giggle => [
                "Hihihi!",
                "Hehehe!",
                "¡Jijiji!",
                "Hihihi !",
                "Ihihih!",
                "ふふふっ！",
                "히히히!",
                "Hihihi!",
                "Хи-хи-хи!",
                "嘻嘻嘻！",
            ],
            Self::Whoa => [
                "Woah!",
                "Whoa!",
                "¡Uaaa!",
                "Ouaah !",
                "Uooh!",
                "うわっ！",
                "우와!",
                "Uoou!",
                "Ого!",
                "哇啊！",
            ],
            Self::Hey => [
                "Hey!",
                "Hey!",
                "¡Eh!",
                "Hé !",
                "Ehi!",
                "ちょっと！",
                "야!",
                "Ei!",
                "Эй!",
                "喂！",
            ],
            Self::Gasp => [
                "Oh!",
                "Oh!",
                "¡Oh!",
                "Oh !",
                "Oh!",
                "あっ！",
                "앗!",
                "Oh!",
                "Ой!",
                "啊！",
            ],
            Self::Yawn => [
                "Uaaah…",
                "Aaahh…",
                "Uaaah…",
                "Ouaaah…",
                "Uaaah…",
                "ふわぁ…",
                "하암…",
                "Uaaah…",
                "Уааах…",
                "啊哈……",
            ],
            Self::Sigh => [
                "Hach…",
                "Haah…",
                "Ay…",
                "Pfff…",
                "Ahh…",
                "はぁ…",
                "하아…",
                "Ahh…",
                "Эх…",
                "唉……",
            ],
            Self::Oof => [
                "Uff!",
                "Oof!",
                "¡Uf!",
                "Ouf !",
                "Uff!",
                "よいしょ！",
                "으쌰!",
                "Ufa!",
                "Уф!",
                "嘿咻！",
            ],
            Self::Bleh => [
                "Bäääh!",
                "Bleeeh!",
                "¡Bleee!",
                "Beeeh !",
                "Bleeeh!",
                "べーっ！",
                "메롱!",
                "Bleee!",
                "Бе-е-е!",
                "略略略！",
            ],
            Self::Ohoho => [
                "Ohohoho!",
                "Ohohoho!",
                "¡Jojojojo!",
                "Oh oh oh oh !",
                "Ohohoho!",
                "おーほっほっほ！",
                "오호호호!",
                "Ohohoho!",
                "О-хо-хо-хо!",
                "哦呵呵呵！",
            ],
        };
        all[match language {
            Language::De => 0,
            Language::En => 1,
            Language::Es => 2,
            Language::Fr => 3,
            Language::It => 4,
            Language::Ja => 5,
            Language::Ko => 6,
            Language::Pt => 7,
            Language::Ru => 8,
            Language::Zh => 9,
        }]
    }

    /// How the speech server shall say that.
    #[must_use]
    pub const fn style(self) -> &'static str {
        match self {
            Self::Huff => "offended, pouting",
            Self::Giggle => "giggling, amused",
            Self::Whoa => "startled, losing balance",
            Self::Hey => "indignant, playful",
            Self::Gasp => "surprised gasp",
            Self::Yawn => "yawning, sleepy",
            Self::Sigh => "sighing",
            Self::Oof => "straining, exhausted",
            Self::Bleh => "mocking, cheeky, sticking out the tongue",
            Self::Ohoho => "haughty, triumphant laugh",
        }
    }
}

/// Only the sound itself, as loud as the others. `None` if that is none.
#[must_use]
pub fn trimmed(mut pcm: Pcm) -> Option<Pcm> {
    let peak = pcm
        .samples
        .iter()
        .fold(0.0_f32, |most, s| most.max(s.abs()));
    if peak < 0.005 {
        return None;
    }
    let is_loud = |s: &f32| s.abs() > peak * SILENCE;
    let from = pcm.samples.iter().position(is_loud)?;
    let to = pcm.samples.iter().rposition(is_loud)?;
    // A little air, or it clicks.
    let air = (pcm.sample_rate / 50) as usize;
    let end = (to + air).min(pcm.samples.len());
    pcm.samples.truncate(end);
    pcm.samples.drain(..from.saturating_sub(air));
    pcm.samples.iter_mut().for_each(|s| *s *= PEAK / peak);
    (pcm.duration_secs() <= LONGEST_SECS).then_some(pcm)
}

/// Whose sounds are ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voicing {
    /// Preset voice of the speech server.
    pub voice: Option<String>,
    /// The language it speaks.
    pub language: Language,
}

#[derive(Debug, Default)]
struct State {
    of: Option<Voicing>,
    ready: HashMap<Noise, Arc<Pcm>>,
    /// They are being made.
    is_making: bool,
    last: Option<(Noise, Instant)>,
}

/// The sounds that are ready, and when the last one came.
#[derive(Debug, Default)]
pub struct Noises(Mutex<State>);

impl Noises {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether they have to be made; then it counts as begun.
    pub fn begins(&self, of: &Voicing) -> bool {
        let mut state = self.state();
        if state.is_making || state.of.as_ref() == Some(of) {
            return false;
        }
        state.is_making = true;
        state.ready.clear();
        true
    }

    /// One was made.
    pub fn keep(&self, noise: Noise, pcm: Pcm) {
        self.state().ready.insert(noise, Arc::new(pcm));
    }

    /// They are made, or could not be: `of` tells for whom, `None` tries again.
    pub fn ends(&self, of: Option<Voicing>) {
        let mut state = self.state();
        state.is_making = false;
        state.of = of;
    }

    /// The sound, if it is ready and not too soon after another.
    #[must_use]
    pub fn take(&self, noise: Noise, of: &Voicing, now: Instant) -> Option<Arc<Pcm>> {
        let mut state = self.state();
        if state.of.as_ref() != Some(of) {
            return None;
        }
        if let Some((last, at)) = state.last {
            let gap = if last == noise { SAME_AGAIN } else { LEAST_GAP };
            if now.saturating_duration_since(at) < gap {
                return None;
            }
        }
        let pcm = state.ready.get(&noise).cloned()?;
        state.last = Some((noise, now));
        Some(pcm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(silence: usize, sound: usize) -> Pcm {
        let mut samples = vec![0.0; silence];
        samples.extend((0..sound).map(|i| if i % 2 == 0 { 0.1 } else { -0.1 }));
        samples.extend(vec![0.0; silence]);
        Pcm {
            sample_rate: 1000,
            samples,
        }
    }

    #[test]
    fn fits_what_happens() {
        let sulks = Reaction {
            gesture: Some(Gesture::Sulk),
            face: Some((Expression::Angry, 1000)),
            ..Reaction::default()
        };
        assert_eq!(Noise::of(&sulks), Some(Noise::Huff));
        let petted = Reaction {
            stimulus: Some(Stimulus::Petted),
            face: Some((Expression::Happy, 1000)),
            ..Reaction::default()
        };
        assert_eq!(Noise::of(&petted), None, "being petted is quiet");
        assert_eq!(Noise::of(&Reaction::default()), None);
        for noise in Noise::ALL {
            for language in Language::ALL {
                assert!(!noise.spelled(language).is_empty());
            }
        }
    }

    #[test]
    fn only_the_sound_is_left_and_all_are_equally_loud() {
        let pcm = trimmed(tone(400, 300)).expect("a sound");
        assert!((300..=345).contains(&pcm.samples.len()));
        let peak = pcm.samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!((peak - PEAK).abs() < 1e-3);
        assert!(trimmed(tone(300, 0)).is_none(), "silence");
        assert!(trimmed(tone(0, 5000)).is_none(), "a speech");
    }

    #[test]
    fn made_once_for_each_voice_and_never_too_often() {
        let noises = Noises::default();
        let of = |voice: &str| Voicing {
            voice: Some(voice.into()),
            language: Language::De,
        };
        let start = Instant::now();
        let after = |s| start + Duration::from_secs(s);
        assert!(noises.begins(&of("a")) && !noises.begins(&of("a")));
        noises.keep(Noise::Huff, tone(0, 10));
        noises.keep(Noise::Yawn, tone(0, 10));
        assert!(noises.take(Noise::Huff, &of("a"), start).is_none());
        noises.ends(Some(of("a")));
        assert!(noises.take(Noise::Huff, &of("a"), start).is_some());
        assert!(noises.take(Noise::Yawn, &of("a"), after(1)).is_none());
        assert!(noises.take(Noise::Huff, &of("a"), after(5)).is_none());
        assert!(noises.take(Noise::Yawn, &of("a"), after(5)).is_some());
        assert!(!noises.begins(&of("a")));
        assert!(noises.take(Noise::Huff, &of("b"), after(60)).is_none());
        assert!(noises.begins(&of("b")), "another voice");
    }
}
