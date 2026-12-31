//! Does what was chosen, on a thread of its own, and says how far it is.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Context;
use tokio_util::sync::CancellationToken;

use crate::catalog::{Backend, LIBRARIES, LIBRARIES_TITLE, Model, Plan, Runtime};
use crate::config::{Before, Outcome, Provider, Wishes};
use crate::hardware;
use crate::install::{self, Places};
use nudgeling_daemon::download::{self, Wanted};
use nudgeling_daemon::unpack;

/// Also installs the program.
#[derive(Debug, Clone)]
pub struct Installation {
    /// See [`install::payload`].
    pub payload: Arc<install::Payload>,
    pub folder: PathBuf,
    pub places: Places,
    pub on_desktop: bool,
}

/// All that has to be done.
#[derive(Debug, Clone)]
pub struct Order {
    pub plan: Plan,
    pub provider: Option<Provider>,
    pub wishes: Wishes,
    /// File name of the figure.
    pub figure: Option<String>,
    pub data_dir: PathBuf,
    /// Name of the graphics card, to find it again with Vulkan.
    pub card: Option<String>,
    pub installation: Option<Installation>,
}

/// What it is doing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Step {
    #[default]
    Starting,
    Installing,
    /// Looks whether a file that is there already is the right one.
    Checking(&'static str),
    Loading(&'static str),
    Unpacking(&'static str),
    /// Microsoft's installer runs; Windows asks the user for permission.
    Libraries,
    Writing,
    Done,
    Cancelled,
    Failed(String),
}

impl Step {
    #[must_use]
    pub const fn is_over(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled | Self::Failed(_))
    }
}

/// How far it is.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub step: Step,
    /// Bytes that are there, and all that are needed.
    pub done: u64,
    pub total: u64,
    /// Bytes per second of late.
    pub speed: f64,
}

/// A running job.
#[derive(Debug)]
pub struct Job {
    progress: Arc<Mutex<Progress>>,
    cancel: CancellationToken,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Job {
    /// Begins; `wake` is called whenever there is something new to show.
    #[must_use]
    pub fn start(order: Order, wake: impl Fn() + Send + 'static) -> Self {
        let progress = Arc::new(Mutex::new(Progress::default()));
        let cancel = CancellationToken::new();
        let mut worker = Worker {
            order,
            progress: Arc::clone(&progress),
            cancel: cancel.clone(),
            wake: Box::new(wake),
            before: 0,
            measured: (Instant::now(), 0),
        };
        let thread = std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|runtime| runtime.block_on(worker.work()));
            worker.show(match result {
                Ok(true) => Step::Done,
                Ok(false) => Step::Cancelled,
                Err(err) => {
                    tracing::error!("setup failed: {err:#}");
                    Step::Failed(format!("{err:#}"))
                }
            });
        });
        Self {
            progress,
            cancel,
            thread: Some(thread),
        }
    }

    #[must_use]
    pub fn progress(&self) -> Progress {
        lock(&self.progress).clone()
    }

    /// Stops soon; what has arrived stays for the next time.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Waits for the end.
    pub fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
        self.join();
    }
}

fn lock(progress: &Mutex<Progress>) -> MutexGuard<'_, Progress> {
    progress.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Bytes that still have to be loaded and bytes of the disk that takes.
#[must_use]
pub fn sizes(plan: &Plan, data_dir: &Path, before: &Before, has_libraries: bool) -> (u64, u64) {
    let libraries = if needs_libraries(plan, has_libraries) {
        LIBRARIES.size
    } else {
        0
    };
    let models: u64 = plan
        .models()
        .iter()
        .filter(|m| !is_known(m, data_dir, before))
        .map(|m| m.file.size)
        .sum();
    let missing = plan
        .runtimes()
        .into_iter()
        .filter(|r| !r.program(data_dir).is_file());
    let (archives, unpacked) = missing.fold((0, 0), |(a, u), r| (a + r.size(), u + r.unpacked));
    let load = models + archives + libraries;
    // Installed they take about as much again.
    (load, load + unpacked + libraries)
}

/// Whether Microsoft's libraries have to be installed for `plan`.
#[must_use]
pub fn needs_libraries(plan: &Plan, has_libraries: bool) -> bool {
    !has_libraries && plan.is_local()
}

/// It is there, or a file of the same size is in use so far.
fn is_known(model: &Model, data_dir: &Path, before: &Before) -> bool {
    let is_there = |path: &Path| download::is_there(path, model.file.size);
    is_there(&model.path(data_dir))
        || before
            .path_of(model.role)
            .is_some_and(|path| is_there(&path))
}

struct Worker {
    order: Order,
    progress: Arc<Mutex<Progress>>,
    cancel: CancellationToken,
    wake: Box<dyn Fn() + Send>,
    /// Bytes of the files that are finished.
    before: u64,
    /// When the speed was measured, and how much there was then.
    measured: (Instant, u64),
}

impl Worker {
    fn show(&self, step: Step) {
        lock(&self.progress).step = step;
        (self.wake)();
    }

    /// `false` if cancelled.
    async fn work(&mut self) -> anyhow::Result<bool> {
        let order = self.order.clone();
        if let Some(it) = &order.installation {
            self.show(Step::Installing);
            if !install::install(
                &it.payload,
                &it.folder,
                &it.places,
                it.on_desktop,
                order.wishes.ui_language,
                &self.cancel,
            )? {
                return Ok(false);
            }
        }
        let before = Before::read(&order.data_dir);
        let has_libraries = nudgeling_desktop::has_cpp_runtime();
        lock(&self.progress).total = sizes(&order.plan, &order.data_dir, &before, has_libraries).0;
        let http = download::client()?;
        // First, while the user is still there to answer Windows, and before
        // any of the programs is started.
        if needs_libraries(&order.plan, has_libraries) && !self.libraries(&http).await? {
            return Ok(false);
        }
        for runtime in order.plan.runtimes() {
            if !self.runtime(&http, runtime).await? {
                return Ok(false);
            }
        }
        let mut models = Vec::new();
        for model in order.plan.models() {
            let Some(path) = self.model(&http, model, &before).await? else {
                return Ok(false);
            };
            models.push((model, path));
        }
        self.show(Step::Writing);
        let card_of = |runtime: Option<&'static Runtime>| {
            let name = (order.card.as_deref()).filter(|_| order.plan.backend == Backend::Vulkan)?;
            hardware::vulkan_card(&runtime?.program(&order.data_dir), name)
        };
        let outcome = Outcome {
            plan: order.plan,
            provider: order.provider.as_ref(),
            wishes: order.wishes,
            figure: order.figure.as_deref(),
            models,
            mind_card: card_of(order.plan.mind_runtime()),
            speech_card: card_of(order.plan.speech_runtime()),
        };
        let stamp = jiff::ZonedDateTime::now()
            .strftime("%Y-%m-%d-%H%M%S")
            .to_string();
        outcome.write(before, &order.data_dir, &stamp)?;
        Ok(true)
    }

    /// Installs what a fresh Windows lacks; `false` if cancelled.
    async fn libraries(&mut self, http: &reqwest::Client) -> anyhow::Result<bool> {
        let downloads = self.order.data_dir.join("downloads");
        let target = downloads.join("VC_redist.x64.exe");
        let wanted = Wanted {
            url: LIBRARIES.url,
            size: LIBRARIES.size,
            sha256: LIBRARIES.sha256,
            target: &target,
        };
        if !self.load(http, LIBRARIES_TITLE, wanted).await? {
            return Ok(false);
        }
        self.show(Step::Libraries);
        // It asks for administrator rights by itself.
        let mut installer = std::process::Command::new(&target)
            .args(["/install", "/passive", "/norestart"])
            .spawn()
            .with_context(|| LIBRARIES_TITLE.to_owned())?;
        let status = loop {
            if let Some(status) = installer.try_wait()? {
                break status;
            }
            if self.cancel.is_cancelled() {
                // It has a window of its own, where it can be ended.
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        };
        // Its code also differs from 0 if a restart is due or a newer version
        // is there, so only the result counts.
        if !nudgeling_desktop::has_cpp_runtime() {
            tracing::warn!(%status, "libraries not installed");
            anyhow::bail!(self.order.wishes.ui_language.pick(
                "Die Microsoft Visual C++ Redistributable wurde nicht installiert. Ohne sie starten \
                 Sprachmodell und Stimme nicht. Bitte erlaube die Installation, wenn Windows fragt.",
                "The Microsoft Visual C++ Redistributable was not installed. Without it the language \
                 model and the voice do not start. Please allow the installation when Windows asks.", "Microsoft Visual C++ Redistributable 没有安装。没有它，语言模型和语音无法启动。Windows 询问时请允许安装。"));
        }
        let _ = std::fs::remove_file(target);
        // Only if nothing else is in it.
        let _ = std::fs::remove_dir(downloads);
        Ok(true)
    }

    async fn runtime(
        &mut self,
        http: &reqwest::Client,
        runtime: &'static Runtime,
    ) -> anyhow::Result<bool> {
        let data_dir = self.order.data_dir.clone();
        let program = runtime.program(&data_dir);
        let bring_libraries = || {
            nudgeling_desktop::bring_cpp_runtime(program.parent().unwrap_or(&data_dir))
                .context(LIBRARIES_TITLE)
        };
        if program.is_file() {
            bring_libraries()?;
            return Ok(true);
        }
        let downloads = data_dir.join("downloads");
        let mut archives = Vec::new();
        for file in runtime.archives {
            let name = file.url.rsplit('/').next().unwrap_or_default();
            let target = downloads.join(name);
            let wanted = Wanted {
                url: file.url,
                size: file.size,
                sha256: file.sha256,
                target: &target,
            };
            if !self.load(http, runtime.title, wanted).await? {
                return Ok(false);
            }
            archives.push(target);
        }
        self.show(Step::Unpacking(runtime.title));
        if !unpack::into_new_folder(&archives, &runtime.folder(&data_dir), &self.cancel)? {
            return Ok(false);
        }
        bring_libraries()?;
        for archive in archives {
            let _ = std::fs::remove_file(archive);
        }
        // Only if nothing else is in it.
        let _ = std::fs::remove_dir(downloads);
        Ok(true)
    }

    /// Where the model is; `None` if cancelled.
    async fn model(
        &mut self,
        http: &reqwest::Client,
        model: &'static Model,
        before: &Before,
    ) -> anyhow::Result<Option<PathBuf>> {
        let target = model.path(&self.order.data_dir);
        if download::is_there(&target, model.file.size) {
            return Ok(Some(target));
        }
        if let Some(path) = before
            .path_of(model.role)
            .filter(|path| download::is_there(path, model.file.size))
        {
            self.show(Step::Checking(model.title));
            match download::checksum(&path, &self.cancel)? {
                None => return Ok(None),
                Some(sum) if sum == model.file.sha256 => return Ok(Some(path)),
                Some(_) => lock(&self.progress).total += model.file.size,
            }
        }
        let wanted = Wanted {
            url: model.file.url,
            size: model.file.size,
            sha256: model.file.sha256,
            target: &target,
        };
        Ok(self
            .load(http, model.title, wanted)
            .await?
            .then_some(target))
    }

    /// `false` if cancelled.
    async fn load(
        &mut self,
        http: &reqwest::Client,
        title: &'static str,
        wanted: Wanted<'_>,
    ) -> anyhow::Result<bool> {
        self.show(Step::Loading(title));
        self.measured = (Instant::now(), 0);
        let cancel = self.cancel.clone();
        let mut there = download::arrived(wanted.target);
        let mut last = 0;
        let result = download::fetch(http, wanted, &cancel, &mut |bytes| {
            if bytes < last {
                // It started over.
                there = 0;
            }
            last = bytes;
            // What was there already is only looked at, which is no speed.
            if bytes <= there {
                self.measured = (Instant::now(), bytes);
                lock(&self.progress).done = self.before + bytes;
                (self.wake)();
            } else {
                self.report(bytes);
            }
        })
        .await;
        match result {
            Ok(()) => {
                self.before += wanted.size;
                Ok(true)
            }
            Err(download::Failure::Cancelled) => Ok(false),
            Err(err) => Err(err).with_context(|| title.to_owned()),
        }
    }

    fn report(&mut self, bytes: u64) {
        let (since, then) = self.measured;
        let seconds = since.elapsed().as_secs_f64();
        let mut progress = lock(&self.progress);
        progress.done = self.before + bytes;
        if seconds < 0.5 {
            return;
        }
        #[expect(clippy::cast_precision_loss)]
        let now = bytes.saturating_sub(then) as f64 / seconds;
        progress.speed = if progress.speed > 0.0 {
            progress.speed * 0.7 + now * 0.3
        } else {
            now
        };
        drop(progress);
        self.measured = (Instant::now(), bytes);
        (self.wake)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Brain, Voice};
    use nudgeling_daemon::settings::Settings;

    fn order(data_dir: PathBuf) -> Order {
        Order {
            plan: Plan {
                brain: Brain::None,
                voice: Voice::Off,
                ears: false,
                backend: Backend::Vulkan,
                memory: 0,
            },
            provider: None,
            wishes: Wishes::from_settings(&Settings::default()),
            figure: None,
            data_dir,
            card: None,
            installation: None,
        }
    }

    #[test]
    fn nothing_to_load_is_done_at_once() {
        let folder = std::env::temp_dir().join(format!("nudgeling-job-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut job = Job::start(order(folder.clone()), || {});
        job.join();
        assert_eq!(job.progress().step, Step::Done);
        let voice = Before::read(&folder).voice.expect("voice.toml");
        assert!(!voice.llm.enabled && voice.tts_lacks().is_some());
        std::fs::remove_dir_all(folder).expect("cleaned");
    }

    #[test]
    fn counts_what_is_missing() {
        let folder = std::env::temp_dir().join(format!("nudgeling-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let plan = Plan::recommended(8 << 30, Backend::Vulkan);
        let (load, disk) = sizes(&plan, &folder, &Before::default(), true);
        assert!(load > 4_000_000_000 && disk > load);
        let on_fresh_windows = sizes(&plan, &folder, &Before::default(), false).0;
        assert_eq!(on_fresh_windows, load + LIBRARIES.size);
        let nothing = order(folder.clone()).plan;
        assert_eq!(sizes(&nothing, &folder, &Before::default(), false), (0, 0));
        // The model that is in use elsewhere counts, by its size.
        let ears = plan.models().into_iter().last().expect("ears");
        std::fs::create_dir_all(&folder).expect("folder");
        let elsewhere = folder.join("whisper.bin");
        let file = std::fs::File::create(&elsewhere).expect("file");
        file.set_len(ears.file.size).expect("length");
        let mut voice = nudgeling_daemon::voice_config::VoiceConfig::default();
        voice.stt.model = elsewhere.display().to_string();
        let before = Before {
            voice: Some(voice),
            ..Before::default()
        };
        assert_eq!(
            sizes(&plan, &folder, &before, true).0,
            load - ears.file.size
        );
        std::fs::remove_dir_all(folder).expect("cleaned");
    }
}
