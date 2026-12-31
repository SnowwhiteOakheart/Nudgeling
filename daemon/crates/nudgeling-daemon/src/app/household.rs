//! What the user's devices get to do here, see [`crate::devices`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use jiff::ZonedDateTime;
use nudgeling_brain::companion::Now;
use nudgeling_brain::companion::travel::{Merge, Traveller};
use nudgeling_brain::mood::DefaultMoodEngine;
use nudgeling_protocol::{DaemonToStage, StageToDaemon, UiLanguage};
use tokio::sync::{broadcast, watch};

use super::Ctx;
use crate::devices::House;
use crate::life;

/// The way to the door may be long; then it is gone without it.
const LEAVES_WITHIN: Duration = Duration::from_secs(16);
/// Who lives here until the user chooses somebody else.
const FIRST_FIGURE: &str = "snowwhite_oakheart.vrm";

/// The program, as the devices see it.
pub(super) struct Household {
    pub ctx: Ctx,
    /// See [`crate::stage_process::StageCommand::at_door`].
    pub at_door: Arc<AtomicBool>,
}

impl Household {
    fn mood(&self) -> MutexGuard<'_, DefaultMoodEngine> {
        (self.ctx.mood.lock()).unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl House for Household {
    fn travels(&self) -> Traveller {
        let mood = self.mood().vector();
        life::lock(self.ctx.life.companion()).travels(mood)
    }

    fn hears_from(&self, traveller: Traveller, how: Merge) {
        let life = &self.ctx.life;
        let mood = life::lock(life.companion()).hears_from(traveller, how);
        if let Some(mood) = mood {
            let snapshot = self.mood().set(mood);
            self.ctx.hub.send(DaemonToStage::SetMood(snapshot));
        }
        self.ctx.hub.send(life.bond());
    }

    async fn goes(&self) {
        let ctx = &self.ctx;
        if !ctx.is_hidden() && ctx.hub.connected_stages() > 0 {
            let mut events = ctx.hub.subscribe_events();
            ctx.life.drops_everything();
            if let Some(conversation) = ctx.conversation.get() {
                conversation.interrupt();
            }
            ctx.hub.send(DaemonToStage::Leave);
            let left = async {
                while let Ok(event) = events.recv().await {
                    if event.message == StageToDaemon::Left {
                        return;
                    }
                }
            };
            tokio::select! {
                () = left => {}
                () = tokio::time::sleep(LEAVES_WITHIN) => {
                    tracing::info!("the way to the door took too long");
                }
                () = ctx.shutdown.cancelled() => {}
            }
        }
        ctx.hide(true);
    }

    fn comes(&self) {
        self.at_door.store(true, Ordering::Relaxed);
        self.ctx.hide(false);
    }

    fn is_on_device(&self, is_away: bool, is_there: bool) {
        self.ctx.life.is_on_device(is_there);
        {
            let mut companion = life::lock(self.ctx.life.companion());
            companion.set_on_phone(is_away);
            companion.set_led_elsewhere(is_away);
        }
        if is_away {
            // However it comes home: through the door.
            self.at_door.store(true, Ordering::Relaxed);
        }
        if is_away && !self.ctx.is_hidden() {
            self.ctx.hide(true);
        }
    }

    fn hidden(&self) -> watch::Receiver<bool> {
        self.ctx.life.hidden().subscribe()
    }

    async fn answer(&self, text: &str) -> Option<String> {
        let line = match self.ctx.conversation.get() {
            Some(conversation) => conversation.respond(text).await.reply,
            None => {
                let line = self.ctx.answers_alone(text).await;
                // Put away, it would say nothing.
                if self.ctx.is_hidden() {
                    self.ctx.hub.send(DaemonToStage::ShowBubble {
                        text: line.clone(),
                        duration_ms: life::bubble_ms(&line),
                    });
                } else {
                    self.ctx.says(line.clone());
                }
                line
            }
        };
        let line = line.trim();
        (!line.is_empty()).then(|| line.to_owned())
    }

    fn commands(&self) -> broadcast::Receiver<DaemonToStage> {
        self.ctx.hub.subscribe_commands()
    }

    async fn figure(&self) -> Option<(PathBuf, String)> {
        let chosen = self.ctx.avatar().await.ok().flatten();
        let own = self.ctx.figures.clone();
        let find = move || {
            let chosen = chosen.and_then(|file| find_figure(&own, &file));
            chosen.or_else(|| find_figure(&own, FIRST_FIGURE))
        };
        let path = tokio::task::spawn_blocking(find).await.ok()??;
        Some((path, self.ctx.identity.name()))
    }

    fn language(&self) -> UiLanguage {
        self.ctx.settings().ui_language
    }

    fn now_ms(&self) -> i64 {
        Now::at(&ZonedDateTime::now()).ms
    }
}

/// In the user's folder or in the one that came with the program, as the stage
/// looks for it (`figures.rs`).
fn find_figure(own: &Path, file: &str) -> Option<PathBuf> {
    if Path::new(file).file_name()?.to_str()? != file {
        return None;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let bundled = (exe.ancestors().skip(1))
        .map(|dir| dir.join("avatars"))
        .find(|dir| dir.is_dir());
    let mut paths = std::iter::once(own.to_owned())
        .chain(bundled)
        .map(|dir| dir.join(file));
    paths.find(|path| path.is_file())
}
