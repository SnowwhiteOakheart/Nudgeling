//! Who understands the user: Whisper in its server, or the light recognition
//! on the processor ([`nudgeling_voice::light`]), as the user chose and as there
//! is room. Everybody who listens holds a clone, and a change counts for all at
//! once.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context as _;
use nudgeling_protocol::{Ears, Language};
use nudgeling_voice::light::LightEars;
use nudgeling_voice::speech::{SttClient, Transcript};
use nudgeling_voice::vad::VAD_SAMPLE_RATE;

use crate::ear_packs::EarPacks;
use crate::settings::SharedSettings;

/// When the light recognition listens instead of Whisper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LightWhen {
    /// The user does not want it, or its pack is not there.
    Never,
    /// Not all models fit on the graphics card, or a game needs it.
    Cramped,
    Always,
}

/// The pack in use.
#[derive(Debug, Default)]
struct Loaded(Option<(Language, Arc<LightEars>)>);

#[derive(Debug)]
struct Shared {
    settings: SharedSettings,
    packs: EarPacks,
    /// The light one listens.
    is_light: AtomicBool,
    loaded: Mutex<Loaded>,
}

/// See the [module](self).
#[derive(Debug, Clone)]
pub struct Recognizer {
    /// `None` if it is not set up.
    whisper: Option<SttClient>,
    /// Names it should know.
    pub names: Vec<String>,
    shared: Arc<Shared>,
}

impl Recognizer {
    /// With `whisper`, if it is set up, and the packs in `data_dir`.
    #[must_use]
    pub fn new(whisper: Option<SttClient>, settings: SharedSettings, data_dir: &Path) -> Self {
        Self {
            whisper,
            names: Vec::new(),
            shared: Arc::new(Shared {
                settings,
                packs: EarPacks::new(data_dir),
                is_light: AtomicBool::new(false),
                loaded: Mutex::default(),
            }),
        }
    }

    /// Names it should recognize; unknown ones are garbled otherwise.
    #[must_use]
    pub fn with_names<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut known: Vec<String> = Vec::new();
        for name in names.into_iter().map(str::trim) {
            if !name.is_empty() && !known.iter().any(|k| k == name) {
                known.push(name.to_owned());
            }
        }
        self.whisper = self
            .whisper
            .map(|whisper| whisper.with_names(known.iter().map(String::as_str)));
        self.names = known;
        self
    }

    /// What the user wants, as far as it is possible right now.
    pub(crate) fn light_when(&self) -> LightWhen {
        let settings = self.shared.settings.get();
        match settings.ears {
            _ if !self.shared.packs.has(settings.figure_language) => LightWhen::Never,
            Ears::Whisper => LightWhen::Never,
            Ears::Auto => LightWhen::Cramped,
            Ears::Light => LightWhen::Always,
        }
    }

    /// The light recognition listens from now on, or Whisper again.
    pub(crate) fn set_light(&self, is_light: bool) {
        if self.shared.is_light.swap(is_light, Ordering::Relaxed) != is_light {
            tracing::info!(is_light, "another speech recognition listens");
        }
        if !is_light {
            // Its memory is free again.
            self.lock().0 = None;
        }
    }

    /// Whether the light recognition listens.
    #[must_use]
    pub fn is_light(&self) -> bool {
        self.shared.is_light.load(Ordering::Relaxed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Loaded> {
        let loaded = self.shared.loaded.lock();
        loaded.unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets it listen to silence: the first time takes a while.
    ///
    /// # Errors
    /// It does not work.
    pub async fn warm_up(&self) -> anyhow::Result<()> {
        let silence = [0.0; VAD_SAMPLE_RATE as usize];
        let language = self.shared.settings.get().figure_language;
        self.transcribe(&silence, VAD_SAMPLE_RATE, language).await?;
        Ok(())
    }

    /// Understands mono audio spoken in `language`.
    ///
    /// # Errors
    /// The server does not answer, or there is no pack for the language.
    pub async fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
        language: Language,
    ) -> anyhow::Result<Transcript> {
        self.transcribe_expecting(samples, sample_rate, language, &[])
            .await
    }

    /// Like [`Self::transcribe`], but it expects `calls` such as "Stopp!", which
    /// alone are so short that it mishears them.
    ///
    /// # Errors
    /// The server does not answer, or there is no pack for the language.
    pub async fn transcribe_expecting(
        &self,
        samples: &[f32],
        sample_rate: u32,
        language: Language,
        calls: &[&str],
    ) -> anyhow::Result<Transcript> {
        if !self.is_light() {
            let whisper = self.whisper.as_ref().context("no speech recognition")?;
            let heard = whisper.transcribe_expecting(samples, sample_rate, language.code(), calls);
            return Ok(heard.await?);
        }
        let (this, samples) = (self.clone(), samples.to_vec());
        let calls = calls.iter().map(|&call| call.to_owned());
        let expected: Vec<String> = self.names.iter().cloned().chain(calls).collect();
        let heard = tokio::task::spawn_blocking(move || {
            let ears = this.pack(language)?;
            let heard = ears.transcribe(&samples, sample_rate, language.code(), &expected);
            anyhow::Ok(heard?)
        });
        heard.await?
    }

    /// The pack for `language`, loaded if need be. Blocks.
    fn pack(&self, language: Language) -> anyhow::Result<Arc<LightEars>> {
        let mut loaded = self.lock();
        if let Some((_, ears)) = loaded.0.as_ref().filter(|(of, _)| *of == language) {
            return Ok(Arc::clone(ears));
        }
        let (pack, detector) = self.shared.packs.files(language);
        let ears = Arc::new(LightEars::load(&pack, &detector)?);
        loaded.0 = Some((language, Arc::clone(&ears)));
        Ok(ears)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn without_a_pack_nothing_changes() {
        let settings = SharedSettings::default();
        let nowhere = Path::new("no-such-folder");
        let ears =
            Recognizer::new(None, settings.clone(), nowhere).with_names([" Mira ", "", "Mira"]);
        assert_eq!(ears.names, ["Mira"]);
        for choice in Ears::ALL {
            settings.change(|s| s.ears = choice);
            assert_eq!(ears.light_when(), LightWhen::Never);
        }
        assert!(!ears.is_light());
        assert!(ears.warm_up().await.is_err(), "nobody listens");
        ears.clone().set_light(true);
        assert!(ears.is_light(), "a change counts for all clones");
        assert!(ears.warm_up().await.is_err(), "there is no pack");
    }
}
