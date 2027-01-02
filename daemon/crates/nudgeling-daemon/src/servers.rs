//! Child processes for the local model servers (llama-server, CrispASR).
//!
//! Each server runs on a loopback port, logs to `<data>/logs/<name>.log` and
//! is killed when its [`ManagedServer`] is dropped or the daemon ends in any way
//! ([`crate::child`]). If no executable is configured, an already running
//! server on the port is used instead.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use tokio::process::{Child, Command};

use crate::card_room::Fit;
use crate::voice_config::{EmbeddingConfig, LlmServerConfig, SpeechServerConfig};

/// A started (or adopted) server.
#[derive(Debug)]
pub struct ManagedServer {
    /// Short name for logs.
    pub name: &'static str,
    /// Base URL, e.g. `http://127.0.0.1:47830`.
    pub url: String,
    child: Option<Child>,
}

impl ManagedServer {
    /// `true` if this process owns the child.
    #[must_use]
    pub const fn is_owned(&self) -> bool {
        self.child.is_some()
    }

    /// Its process, if this one owns it.
    #[must_use]
    pub fn process_id(&self) -> Option<u32> {
        self.child.as_ref().and_then(Child::id)
    }

    /// Ends it if this process owns it; its memory is free afterwards.
    pub async fn stop(mut self) {
        if let Some(child) = &mut self.child
            && let Err(err) = child.kill().await
        {
            tracing::warn!(name = self.name, %err, "server not stopped");
        }
    }
}

/// The process of the language model. While it writes, the voice takes several
/// times as long on the same graphics card.
#[derive(Debug, Clone, Default)]
pub struct ModelProcess(Arc<AtomicU32>);

impl ModelProcess {
    /// Another one, or none that is ours.
    pub fn set(&self, process_id: Option<u32>) {
        self.0.store(process_id.unwrap_or(0), Ordering::Relaxed);
    }

    /// Others go first on the graphics card until the result is dropped.
    #[must_use]
    pub fn step_aside(&self) -> Aside {
        let id = self.0.load(Ordering::Relaxed);
        Aside((id != 0 && nudgeling_desktop::set_aside(id, true)).then_some(id))
    }
}

/// See [`ModelProcess::step_aside`].
#[derive(Debug)]
pub struct Aside(Option<u32>);

impl Drop for Aside {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            nudgeling_desktop::set_aside(id, false);
        }
    }
}

/// Models that think before they answer keep the user waiting for seconds and
/// use up the few tokens of a spoken answer, so that nothing is said at all.
/// As a variable, since a llama-server too old for the option would refuse to
/// start with an argument it does not know. Other servers ignore it.
const NO_THINKING: (&str, &str) = ("LLAMA_ARG_REASONING", "off");

pub(crate) fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// Polls `GET /health` until it answers 200 or `timeout` passes.
async fn wait_healthy(
    name: &str,
    url: &str,
    child: &mut Option<Child>,
    timeout: Duration,
    log: &Path,
) -> anyhow::Result<()> {
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()?;
    let started = Instant::now();
    loop {
        if let Ok(response) = http.get(format!("{url}/health")).send().await
            && response.status().is_success()
        {
            return Ok(());
        }
        if let Some(c) = child.as_mut()
            && let Some(status) = c.try_wait()?
        {
            bail!(
                "{name} exited during startup ({status}); see {}",
                log.display()
            );
        }
        if started.elapsed() > timeout {
            bail!(
                "{name} did not become healthy within {timeout:?}; see {}",
                log.display()
            );
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// What to start.
#[derive(Clone, Copy)]
struct Program<'a> {
    exe: &'a str,
    /// Working directory.
    folder: Option<&'a Path>,
    /// Graphics card, see [`LlmServerConfig::card`].
    card: Option<u32>,
}

async fn spawn(
    name: &'static str,
    program: Program<'_>,
    args: &[String],
    port: u16,
    log_dir: &Path,
    timeout: Duration,
) -> anyhow::Result<ManagedServer> {
    let Program { exe, folder, card } = program;
    let url = base_url(port);
    std::fs::create_dir_all(log_dir)?;
    let log_path = log_dir.join(format!("{name}.log"));
    if exe.is_empty() {
        let mut none = None;
        wait_healthy(name, &url, &mut none, Duration::from_secs(2), &log_path)
            .await
            .with_context(|| {
                format!("no {name} executable configured and nothing listens on {url}")
            })?;
        tracing::info!(name, %url, "using already running server");
        return Ok(ManagedServer {
            name,
            url,
            child: None,
        });
    }
    let log = std::fs::File::create(&log_path)?;
    let mut command = Command::new(exe);
    command
        .args(args)
        .env(NO_THINKING.0, NO_THINKING.1)
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .stdin(Stdio::null());
    if let Some(dir) = folder {
        command.current_dir(dir);
    }
    if let Some(card) = card {
        // Otherwise a build for Vulkan may take the slow card in the processor.
        command.env("GGML_VK_VISIBLE_DEVICES", card.to_string());
    }
    #[cfg(windows)]
    {
        // No console window per server.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let started = Instant::now();
    let mut child = Some(
        crate::child::spawn(&mut command).with_context(|| format!("starting {name} ({exe})"))?,
    );
    wait_healthy(name, &url, &mut child, timeout, &log_path).await?;
    tracing::info!(name, %url, secs = started.elapsed().as_secs_f32(), "server ready");
    Ok(ManagedServer { name, url, child })
}

/// `layers`: so many of the model go to the graphics card, `None` = all.
fn llm_args(cfg: &LlmServerConfig, layers: Option<u32>) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-m".into(),
        cfg.model.clone(),
        "-c".into(),
        cfg.context.to_string(),
        "--parallel".into(),
        "1".into(),
        "-ngl".into(),
        layers.unwrap_or(99).to_string(),
        "-fa".into(),
        "on".into(),
        "--cache-type-k".into(),
        "q8_0".into(),
        "--cache-type-v".into(),
        "q8_0".into(),
        "--jinja".into(),
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        cfg.port.to_string(),
    ];
    if !cfg.mmproj.is_empty() {
        args.extend(["--mmproj".into(), cfg.mmproj.clone()]);
        if layers == Some(0) {
            // Its eyes would go to the card all the same.
            args.push("--no-mmproj-offload".into());
        }
    }
    if cfg.n_cpu_moe > 0 {
        args.extend(["--n-cpu-moe".into(), cfg.n_cpu_moe.to_string()]);
    }
    args
}

/// Starts llama-server, with as much of it on the graphics card as `fit` says.
///
/// # Errors
/// Spawn failure or health timeout.
pub async fn start_llm(
    cfg: &LlmServerConfig,
    fit: &Fit,
    log_dir: &Path,
) -> anyhow::Result<ManagedServer> {
    let args = llm_args(cfg, fit.llm_layers);
    spawn(
        "llm",
        Program {
            exe: &cfg.server,
            folder: None,
            card: cfg.card,
        },
        &args,
        cfg.port,
        log_dir,
        Duration::from_secs(240),
    )
    .await
}

/// Starts llama-server with the embedding model, on the processor: the
/// graphics card is full already.
///
/// # Errors
/// Spawn failure or health timeout.
pub async fn start_embedding(
    exe: &str,
    cfg: &EmbeddingConfig,
    log_dir: &Path,
) -> anyhow::Result<ManagedServer> {
    let port = cfg.port.to_string();
    let args = [
        "-m",
        &cfg.model,
        "--embedding",
        "--device",
        "none",
        "-c",
        "1024",
        "-b",
        "1024",
        "-ub",
        "1024",
        "--parallel",
        "1",
        "--host",
        "127.0.0.1",
        "--port",
        &port,
    ]
    .map(str::to_owned);
    let timeout = Duration::from_secs(60);
    let program = Program {
        exe,
        folder: None,
        card: None,
    };
    spawn("embedding", program, &args, cfg.port, log_dir, timeout).await
}

/// `is_off_card`: it runs on the processor.
fn speech_args(
    cfg: &SpeechServerConfig,
    language: &str,
    voice_dir: &Path,
    is_off_card: bool,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--server".into(),
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        cfg.port.to_string(),
        "-m".into(),
        cfg.model.clone(),
        // Else it loads a model for punctuation from the internet, unasked.
        "--punc-model".into(),
        "none".into(),
    ];
    if !cfg.backend.is_empty() {
        args.extend(["--backend".into(), cfg.backend.clone()]);
    }
    if !cfg.codec_model.is_empty() {
        args.extend(["--codec-model".into(), cfg.codec_model.clone()]);
        args.extend(["--voice-dir".into(), voice_dir.display().to_string()]);
    } else if !language.is_empty() {
        // STT: language hint for whisper.
        args.extend(["-l".into(), language.to_owned()]);
    }
    if is_off_card {
        args.push("--no-gpu".into());
    }
    args
}

/// Starts a CrispASR server (TTS or STT depending on `cfg.backend`), on the
/// graphics card if `fit` says so.
///
/// # Errors
/// Spawn failure or health timeout.
pub async fn start_speech(
    name: &'static str,
    cfg: &SpeechServerConfig,
    fit: &Fit,
    language: &str,
    data_dir: &Path,
) -> anyhow::Result<ManagedServer> {
    let voice_dir: PathBuf = data_dir.join("voices");
    std::fs::create_dir_all(&voice_dir)?;
    let args = speech_args(cfg, language, &voice_dir, fit.is_off_card(name));
    spawn(
        name,
        Program {
            exe: &cfg.server,
            folder: Some(&voice_dir),
            card: cfg.card,
        },
        &args,
        cfg.port,
        &data_dir.join("logs"),
        Duration::from_secs(120),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice_config::VoiceConfig;

    #[test]
    fn asks_for_the_card_unless_there_is_no_room() {
        let config = VoiceConfig::default();
        let layers = |layers| {
            let args = llm_args(&config.llm, layers);
            let at = args.iter().position(|a| a == "-ngl").expect("layers");
            args[at + 1].clone()
        };
        assert_eq!((layers(None), layers(Some(12))), ("99".into(), "12".into()));
        let mut seeing = config.llm.clone();
        seeing.mmproj = "eyes.gguf".into();
        let eyes_stay_off =
            |layers| llm_args(&seeing, layers).contains(&"--no-mmproj-offload".to_owned());
        assert!(eyes_stay_off(Some(0)) && !eyes_stay_off(Some(12)) && !eyes_stay_off(None));
        let has_no_card = |is_off| {
            let args = speech_args(&config.tts, "de", Path::new("voices"), is_off);
            args.contains(&"--no-gpu".to_owned())
        };
        assert!(has_no_card(true) && !has_no_card(false));
    }

    #[test]
    fn speech_servers_load_nothing_from_the_internet() {
        let config = VoiceConfig::default();
        for speech in [&config.tts, &config.stt] {
            let args = speech_args(speech, "de", Path::new("voices"), false);
            assert!(args.windows(2).any(|a| a == ["--punc-model", "none"]));
        }
    }
}
