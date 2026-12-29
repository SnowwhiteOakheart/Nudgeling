//! Says the same German sentences with the voice in `[tts]` and with the one in
//! `[german_voice]` of `voice.toml`, one server after the other, and writes them
//! as WAV files. Plays nothing. Quit Nudgeling before, or the second set of
//! models may find no room on the graphics card.
//! `cargo run --release -p nudgeling-daemon --example german_voices -- <folder> [<data folder>]`

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use nudgeling_daemon::conversation::voice_style;
use nudgeling_daemon::feeling::Feeling;
use nudgeling_daemon::voice::{TTS, tts_client};
use nudgeling_daemon::voice_config::VoiceConfig;
use nudgeling_daemon::{card_room, paths, servers};
use nudgeling_protocol::{Language, MoodLabel};
use nudgeling_voice::wav;

/// Not the port of a Nudgeling that runs.
const PORT: u16 = 47_841;

/// `None`: without any style.
const SENTENCES: [(&str, Option<Feeling>, &str); 3] = [
    (
        "1-neutral",
        None,
        "Morgen früh um halb neun hast du einen Termin beim Zahnarzt.",
    ),
    (
        "2-happy",
        Some(Feeling::Happy),
        "Haha, das hast du wirklich großartig gemacht, ich freue mich so für dich!",
    ),
    (
        "3-sad",
        Some(Feeling::Sad),
        "Ohhh, schade, ich hätte heute so gern noch ein bisschen mit dir gespielt.",
    ),
];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let folder = args.next().context("which folder?")?;
    let data = args.next().unwrap_or_else(paths::default_data_dir);
    let path = data.join("voice.toml");
    anyhow::ensure!(path.is_file(), "there is no {}", path.display());
    let config = VoiceConfig::load_or_create(&path)?;
    std::fs::create_dir_all(&folder)?;

    says(&config, "tts", &folder).await?;
    let Some(german) = &config.german_voice else {
        anyhow::bail!("there is no [german_voice] in {}", path.display());
    };
    if let Some(what) = german.lacks() {
        anyhow::bail!("{what} is no file, see docs/GUIDE.md");
    }
    let config = VoiceConfig {
        tts: german.instead_of(&config.tts),
        ..config
    };
    says(&config, "german_voice", &folder).await
}

/// Starts the server of `config.tts`, lets it say everything and ends it.
async fn says(config: &VoiceConfig, name: &str, folder: &Path) -> anyhow::Result<()> {
    let mut config = config.clone();
    anyhow::ensure!(!config.tts.server.is_empty(), "tts.server is empty");
    config.tts.port = PORT;
    let fit = card_room::look(&config, &[TTS], Duration::from_secs(2)).await;
    println!("{name}: {} ({})", config.tts.backend, config.tts.voice);
    if fit.is_off_card(TTS) {
        println!("  no room on the graphics card, on the processor it is slow");
    }
    // Its log and its folder for voices stay away from those of the user.
    let server = servers::start_speech(TTS, &config.tts, &fit, "de", folder).await?;
    let said = says_all(&config, &server.url, name, folder).await;
    server.stop().await;
    said
}

async fn says_all(
    config: &VoiceConfig,
    url: &str,
    name: &str,
    folder: &Path,
) -> anyhow::Result<()> {
    let client = tts_client(&config.tts, url)?;
    let language = Language::De.code();
    // The first sentence takes longer.
    client.synthesize("Hallo!", language, None).await?;
    for (file, feeling, text) in SENTENCES {
        let style = feeling
            .map(|feeling| voice_style(Some(feeling), MoodLabel::Cheerful, client.has_emotions()));
        let started = Instant::now();
        let pcm = client.synthesize(text, language, style).await?;
        let took = started.elapsed().as_secs_f32();
        let path = folder.join(format!("{file}-{name}.wav"));
        std::fs::write(&path, wav::encode_pcm16(&pcm.samples, pcm.sample_rate))?;
        println!(
            "  {} [{}] {:.1} s of speech in {took:.1} s",
            path.display(),
            style.unwrap_or("-"),
            pcm.duration_secs()
        );
    }
    Ok(())
}
