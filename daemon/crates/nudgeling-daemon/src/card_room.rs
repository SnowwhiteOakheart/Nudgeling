//! Looks before the models load whether they fit into the graphics memory.
//!
//! A server that finds no room fails, or slows everything down. So if the
//! models do not fit with what their programs need besides, it waits a moment (a program that just ended may
//! still hold memory) and then puts as much of them as possible on the card:
//! the voice and the ears first, which are of little use on the processor, then
//! as many layers of the language model as are left room for. If the system does
//! not tell how full the card is, everything goes there as always.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::Duration;

use nudgeling_desktop::GraphicsMemory;
use tokio::time::Instant;

use crate::voice::{LLM, STT, TTS};
use crate::voice_config::VoiceConfig;

/// A smaller card shares the memory of the computer; what is free there says
/// nothing.
const REAL_CARD: u64 = 3 << 30;
/// How often it looks again while it waits.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// Share of a mixture of experts that `n_cpu_moe` keeps off the card, in
/// percent of the layers it applies to.
const EXPERTS: u64 = 85;
const MIB: u64 = 1 << 20;
/// What the programs need besides their files, for context and scratch space, as
/// measured with the models of the setup. It hardly depends on the size of the
/// file: the voice takes the same with 0.6B and 1.7B.
const LLM_EXTRA: u64 = 1000 * MIB;
const TTS_EXTRA: u64 = 950 * MIB;
const STT_EXTRA: u64 = 480 * MIB;

/// Where the models go. The default is as always: completely on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fit {
    /// So many layers of the language model at most.
    pub llm_layers: Option<u32>,
    /// The voice runs on the processor.
    pub tts_off_card: bool,
    /// The ears run on the processor.
    pub stt_off_card: bool,
}

impl Fit {
    /// Not everything is on the card.
    #[must_use]
    pub fn is_cramped(&self) -> bool {
        *self != Self::default()
    }

    /// Whether the speech server `name` has to do without the card.
    #[must_use]
    pub fn is_off_card(&self, name: &str) -> bool {
        name == TTS && self.tts_off_card || name == STT && self.stt_off_card
    }
}

/// What the models that are to be started take, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Needs {
    tts: u64,
    stt: u64,
    /// The layers of the language model that go to the card.
    llm: u64,
    /// Its eyes.
    mmproj: u64,
    /// 0 = unknown.
    layers: u32,
}

/// With context and scratch space; 0 stays 0.
const fn with_extra(file: u64, extra: u64) -> u64 {
    if file == 0 { 0 } else { file + extra }
}

fn size(file: &str) -> u64 {
    std::fs::metadata(file).map_or(0, |about| about.len())
}

impl Needs {
    /// Of those servers in `names` that this program starts itself. Blocks shortly.
    fn of(config: &VoiceConfig, names: &[&str]) -> Self {
        let mut needs = Self::default();
        let is_ours = |name: &str, server: &str| names.contains(&name) && !server.is_empty();
        let llm = &config.llm;
        if llm.enabled && is_ours(LLM, &llm.server) {
            needs.layers = layers(Path::new(&llm.model)).unwrap_or(0);
            needs.mmproj = size(&llm.mmproj);
            needs.llm = size(&llm.model);
            if llm.n_cpu_moe > 0 {
                let all = u64::from(needs.layers.max(1));
                let without = u64::from(llm.n_cpu_moe).min(all);
                needs.llm -= needs.llm / 100 * EXPERTS / all * without;
            }
        }
        for (name, speech, need) in [
            (TTS, &config.tts, &mut needs.tts),
            (STT, &config.stt, &mut needs.stt),
        ] {
            if is_ours(name, &speech.server) {
                *need = size(&speech.model) + size(&speech.codec_model);
            }
        }
        needs
    }

    /// Of a larger language model than those measured also context and scratch
    /// space are larger.
    fn llm_extra(&self) -> u64 {
        LLM_EXTRA.max(self.llm / 8)
    }

    /// All of it on the card.
    fn total(&self) -> u64 {
        with_extra(self.tts, TTS_EXTRA)
            + with_extra(self.stt, STT_EXTRA)
            + with_extra(self.llm, self.llm_extra())
            + self.mmproj
    }

    fn fit(&self, free: u64) -> Fit {
        if self.total() <= free {
            return Fit::default();
        }
        let mut left = free;
        let mut has_no_room = |need: u64| {
            let has_room = need <= left;
            if has_room {
                left -= need;
            }
            !has_room
        };
        let (tts_off_card, stt_off_card) = (
            has_no_room(with_extra(self.tts, TTS_EXTRA)),
            has_no_room(with_extra(self.stt, STT_EXTRA)),
        );
        let per_layer = self.llm / u64::from(self.layers.max(1));
        let fitting = left.saturating_sub(self.mmproj + self.llm_extra()) / per_layer.max(1);
        let fitting = u32::try_from(fitting).unwrap_or(u32::MAX);
        Fit {
            // Nobody knows how large one layer is: none of them.
            llm_layers: (self.llm > 0 && (self.layers == 0 || fitting < self.layers))
                .then_some(if self.layers == 0 { 0 } else { fitting }),
            tts_off_card,
            stt_off_card,
        }
    }
}

/// Roughly how much graphics memory the models of all servers take that this
/// program starts itself. Blocks shortly.
pub(crate) fn need(config: &VoiceConfig) -> u64 {
    Needs::of(config, &[LLM, TTS, STT]).total()
}

/// How full the card is that the models go to; `None` if that is not certain.
fn memory() -> Option<GraphicsMemory> {
    let real = nudgeling_desktop::graphics_cards();
    if real.iter().filter(|card| card.memory >= REAL_CARD).count() > 1 {
        // Nobody knows which one the programs take.
        return None;
    }
    nudgeling_desktop::graphics_memory().filter(|memory| memory.total >= REAL_CARD)
}

/// Decides where the models of the servers `names` go. If they do not fit, it
/// looks again and again for up to `patience`.
pub async fn look(config: &VoiceConfig, names: &[&'static str], patience: Duration) -> Fit {
    let (config, names) = (config.clone(), names.to_vec());
    let needs = tokio::task::spawn_blocking(move || Needs::of(&config, &names)).await;
    wait_for_room(needs.unwrap_or_default(), patience, memory).await
}

async fn wait_for_room(
    needs: Needs,
    patience: Duration,
    memory: impl Fn() -> Option<GraphicsMemory> + Clone + Send + 'static,
) -> Fit {
    let deadline = Instant::now() + patience;
    loop {
        let reading = tokio::task::spawn_blocking(memory.clone()).await;
        let Some(memory) = reading.ok().flatten() else {
            return Fit::default();
        };
        let fit = needs.fit(memory.free);
        if !fit.is_cramped() {
            return fit;
        }
        if Instant::now() >= deadline {
            let (free, total) = (memory.free >> 20, memory.total >> 20);
            tracing::warn!(
                free,
                total,
                ?fit,
                "the models do not fit on the graphics card"
            );
            return fit;
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// Number of layers of the model in `file` (GGUF), as its head says.
fn layers(file: &Path) -> Option<u32> {
    let file = BufReader::new(std::fs::File::open(file).ok()?);
    layers_in(file)
}

fn layers_in(mut file: impl BufRead) -> Option<u32> {
    /// Tables of words are long, but not longer than this.
    const LONGEST: u64 = 1 << 26;
    const STRING: u32 = 8;
    const ARRAY: u32 = 9;
    fn number<const N: usize>(file: &mut impl Read) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }
    fn skip(file: &mut impl BufRead, count: u64) -> Option<()> {
        let skipped = std::io::copy(&mut file.take(count), &mut std::io::sink()).ok()?;
        (count <= LONGEST && skipped == count).then_some(())
    }
    const fn width(kind: u32) -> Option<u64> {
        Some(match kind {
            0 | 1 | 7 => 1,
            2 | 3 => 2,
            4..=6 => 4,
            10..=12 => 8,
            _ => return None,
        })
    }
    if number::<4>(&mut file)? != *b"GGUF" || u32::from_le_bytes(number(&mut file)?) < 2 {
        return None;
    }
    let _tensors = number::<8>(&mut file)?;
    let entries = u64::from_le_bytes(number(&mut file)?);
    for _ in 0..entries.min(10_000) {
        let length = u64::from_le_bytes(number(&mut file)?);
        let mut key = vec![0; usize::try_from(length).ok().filter(|l| *l <= 1 << 16)?];
        file.read_exact(&mut key).ok()?;
        let kind = u32::from_le_bytes(number(&mut file)?);
        if key.ends_with(b".block_count") && matches!(kind, 4 | 5) {
            let count = u32::from_le_bytes(number(&mut file)?);
            return (1..=1000).contains(&count).then_some(count);
        }
        match kind {
            STRING => {
                let length = u64::from_le_bytes(number(&mut file)?);
                skip(&mut file, length)?;
            }
            ARRAY => {
                let kind = u32::from_le_bytes(number(&mut file)?);
                let count = u64::from_le_bytes(number(&mut file)?);
                if kind == STRING {
                    for _ in 0..count.min(LONGEST) {
                        let length = u64::from_le_bytes(number(&mut file)?);
                        skip(&mut file, length)?;
                    }
                } else {
                    skip(&mut file, count.checked_mul(width(kind)?)?)?;
                }
            }
            kind => skip(&mut file, width(kind)?)?,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    const GB: u64 = 1 << 30;
    const NEEDS: Needs = Needs {
        tts: 2 * GB,
        stt: GB,
        llm: 8 * GB,
        mmproj: GB / 2,
        layers: 40,
    };

    #[test]
    fn what_fits_goes_to_the_card_as_always() {
        assert!(!NEEDS.fit(NEEDS.total()).is_cramped());
        assert!(NEEDS.fit(NEEDS.total() - MIB).is_cramped());
        assert!(!Needs::default().fit(0).is_cramped(), "nothing to start");
    }

    /// The sizes of the files in the setup against what was measured with them.
    #[test]
    fn comes_close_to_what_was_measured() {
        for (llm, mmproj, tts, measured) in [
            (6792, 167, 2290, 12_200),
            (5430, 167, 1265, 9830),
            (2614, 641, 2290, 8460),
            (2614, 0, 1265, 6550),
        ] {
            let needs = Needs {
                tts: tts * MIB,
                stt: 547 * MIB,
                llm: llm * MIB,
                mmproj: mmproj * MIB,
                layers: 40,
            };
            let off = (needs.total() / MIB).abs_diff(measured);
            assert!(off * 100 < measured * 5, "{off} MiB off {measured}");
        }
    }

    #[test]
    fn the_voice_comes_first_and_the_model_gets_the_rest() {
        let fit = NEEDS.fit(8 * GB);
        assert!(!fit.tts_off_card && !fit.stt_off_card);
        // 8192 - 2998 - 1504 - 512 - 1024 = 2154 MiB for layers of 204.8 MiB.
        assert_eq!(fit.llm_layers, Some(10));
        let fit = NEEDS.fit(3 * GB);
        assert_eq!((fit.tts_off_card, fit.stt_off_card), (false, true));
        assert_eq!(fit.llm_layers, Some(0));
        assert!(fit.is_off_card(STT) && !fit.is_off_card(TTS) && !fit.is_off_card(LLM));
        let fit = NEEDS.fit(0);
        assert!(fit.tts_off_card && fit.stt_off_card);
        let unknown = Needs { layers: 0, ..NEEDS };
        assert_eq!(unknown.fit(8 * GB).llm_layers, Some(0));
        // Without a language model of its own there is none to shrink.
        let speech = Needs {
            llm: 0,
            mmproj: 0,
            ..NEEDS
        };
        assert_eq!(speech.fit(2 * GB).llm_layers, None);
    }

    #[tokio::test(start_paused = true)]
    async fn waits_for_a_program_that_is_just_ending() {
        let looks = Arc::new(AtomicU64::new(0));
        let card = |free: fn(u64) -> u64| {
            let looks = Arc::clone(&looks);
            looks.store(0, Ordering::Relaxed);
            move || {
                Some(GraphicsMemory {
                    total: 16 * GB,
                    free: free(looks.fetch_add(1, Ordering::Relaxed)),
                })
            }
        };
        let patience = Duration::from_secs(5);
        let soon = card(|look| if look < 3 { GB } else { 14 * GB });
        assert!(!wait_for_room(NEEDS, patience, soon).await.is_cramped());
        assert_eq!(looks.load(Ordering::Relaxed), 4);
        let never = card(|_| 8 * GB);
        let fit = wait_for_room(NEEDS, patience, never).await;
        assert_eq!(fit.llm_layers, Some(10));
        let unknown = wait_for_room(NEEDS, patience, || None).await;
        assert_eq!(unknown, Fit::default());
    }

    fn text(value: &str) -> Vec<u8> {
        let mut out = (value.len() as u64).to_le_bytes().to_vec();
        out.extend(value.as_bytes());
        out
    }

    #[test]
    fn reads_the_layers_of_a_model() {
        let mut file = b"GGUF".to_vec();
        file.extend(3_u32.to_le_bytes());
        file.extend(7_u64.to_le_bytes());
        file.extend(5_u64.to_le_bytes());
        let mut entry = |key: &str, kind: u32, value: &[u8]| {
            file.extend(text(key));
            file.extend(kind.to_le_bytes());
            file.extend(value);
        };
        entry("general.architecture", 8, &text("gemma4"));
        entry("general.ready", 7, &[1]);
        let words = [
            &8_u32.to_le_bytes()[..],
            &2_u64.to_le_bytes(),
            &text("ab"),
            &text("c"),
        ]
        .concat();
        entry("tokenizer.tokens", 9, &words);
        let numbers = [&6_u32.to_le_bytes()[..], &3_u64.to_le_bytes(), &[0; 12]].concat();
        entry("tokenizer.scores", 9, &numbers);
        entry("gemma4.block_count", 4, &48_u32.to_le_bytes());
        assert_eq!(layers_in(file.as_slice()), Some(48));
        for broken in [&b"GGML"[..], b"", &file[..file.len() - 2], &file[..60]] {
            assert_eq!(layers_in(broken), None);
        }
    }

    #[test]
    fn counts_only_what_it_starts_itself() {
        let folder = std::env::temp_dir().join(format!("nudgeling-card-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let file = |name: &str, bytes: usize| {
            let path = folder.join(name);
            std::fs::write(&path, vec![0; bytes]).expect("file");
            path.display().to_string()
        };
        let mut config = VoiceConfig::default();
        config.llm.enabled = true;
        config.llm.server = "llama-server".into();
        config.llm.model = file("llm.gguf", 4000);
        config.llm.mmproj = file("eyes.gguf", 300);
        config.tts.server = String::new();
        config.tts.model = file("tts.gguf", 1000);
        config.stt.server = "crispasr".into();
        config.stt.model = file("stt.bin", 500);
        config.stt.codec_model = String::new();
        let all = Needs::of(&config, &[LLM, TTS, STT]);
        assert_eq!((all.llm, all.mmproj, all.tts, all.stt), (4000, 300, 0, 500));
        config.llm.n_cpu_moe = 99;
        let some = Needs::of(&config, &[LLM]);
        assert_eq!((some.llm, some.stt), (600, 0), "experts stay off the card");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
