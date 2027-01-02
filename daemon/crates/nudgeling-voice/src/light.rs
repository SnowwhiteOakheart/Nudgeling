//! Speech recognition on the processor (TinyASR): no server, no graphics
//! memory, about 100 MB. Less exact than Whisper in long sentences, but it
//! invents nothing out of noises.

use std::path::Path;

use crate::speech::Transcript;
use crate::vad::VAD_SAMPLE_RATE;
use crate::wav;

/// More threads hardly help with the short things people say.
const MOST_THREADS: usize = 4;

/// Why it does not understand anything.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LightError {
    /// A file is missing or broken.
    #[error("the pack cannot be used: {0}")]
    Pack(String),
    /// The pack is for other languages.
    #[error("{0}")]
    Language(String),
}

/// A loaded pack of some languages.
pub struct LightEars {
    models: tinyasr::Models,
}

impl std::fmt::Debug for LightEars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LightEars")
            .field("languages", &self.models.langs())
            .finish()
    }
}

impl LightEars {
    /// Loads `pack` and the speech detector it needs. Blocks for 0.1 s.
    ///
    /// # Errors
    /// [`LightError::Pack`] if one of the files is missing or broken.
    pub fn load(pack: &Path, detector: &Path) -> Result<Self, LightError> {
        let mut models = tinyasr::Models::load_file(pack, detector)
            .map_err(|err| LightError::Pack(err.to_owned()))?;
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        models.set_threads((cores / 2).clamp(1, MOST_THREADS));
        Ok(Self { models })
    }

    /// Understands mono audio spoken in `language` (a code, e.g. `de`), and
    /// `names` a little better than without. Blocks; a short sentence takes
    /// less than 0.1 s.
    ///
    /// # Errors
    /// [`LightError::Language`] if the pack is for others.
    pub fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
        language: &str,
        names: &[String],
    ) -> Result<Transcript, LightError> {
        let mut pass = tinyasr::Transcription::new(&self.models, language, tinyasr::DEFAULT_BEAM)
            .map_err(LightError::Language)?;
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        pass.set_context_phrases(&names, tinyasr::DEFAULT_CONTEXT_SCORE);
        if sample_rate == VAD_SAMPLE_RATE {
            pass.push(samples);
        } else {
            pass.push(&wav::resample(samples, sample_rate, VAD_SAMPLE_RATE));
        }
        pass.finish();
        Ok(Transcript {
            text: text_of(pass.flatten()),
            // It does not tell, but it finds no words in noises either.
            confidence: None,
        })
    }
}

/// The words as a sentence; in Chinese and Japanese there is nothing between
/// them.
fn text_of(words: impl Iterator<Item = tinyasr::Word>) -> String {
    let mut text = String::new();
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_words_together() {
        let word = |text: &str, join| tinyasr::Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        };
        let text = |words: Vec<tinyasr::Word>| text_of(words.into_iter());
        assert_eq!(
            text(vec![word("Komm", false), word("her!", false)]),
            "Komm her!"
        );
        assert_eq!(text(vec![word("你", false), word("好", true)]), "你好");
        assert_eq!(text(Vec::new()), "");
    }

    #[test]
    fn says_when_a_pack_is_missing() {
        let nowhere = Path::new("no-such-pack");
        assert!(matches!(
            LightEars::load(nowhere, nowhere),
            Err(LightError::Pack(_))
        ));
    }
}
