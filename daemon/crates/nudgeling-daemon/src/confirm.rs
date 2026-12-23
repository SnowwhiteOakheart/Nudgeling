//! Asks the user before something that needs their consent.
//!
//! Only a click on the button in the avatar's speech bubble counts. A spoken
//! or typed "yes" does not: speech recognition mishears, and the microphone
//! also hears the buddy itself.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use nudgeling_protocol::{DaemonToStage, StageToDaemon};
use tokio::sync::Mutex;
use tokio::sync::broadcast::error::RecvError;

use crate::ipc::StageHub;

/// How long the question stays open.
const PATIENCE: Duration = Duration::from_secs(30);
/// How often it is checked whether the stage is still there.
const STAGE_CHECK: Duration = Duration::from_millis(500);

/// What came of a question. Everything but [`Self::Accepted`] means no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// The user pressed yes.
    Accepted,
    /// The user pressed no.
    Declined,
    /// No answer in time.
    TimedOut,
    /// Nobody to ask: no stage, or it went away.
    NoStage,
}

impl Decision {
    /// For the audit log.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Declined => "declined",
            Self::TimedOut => "timed_out",
            Self::NoStage => "no_stage",
        }
    }

    /// For the model.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Accepted => "the user agreed",
            Self::Declined => "not done: the user said no",
            Self::TimedOut => "not done: the user did not press a button in time",
            Self::NoStage => "not done: the user cannot be asked, your body is not on the screen",
        }
    }
}

/// Puts questions to the user, one at a time.
#[derive(Debug, Clone)]
pub struct Confirmer {
    hub: StageHub,
    patience: Duration,
    next_id: Arc<AtomicU64>,
    one_at_a_time: Arc<Mutex<()>>,
}

/// Takes the question off the screen, also if the waiting is given up.
struct OpenQuestion<'a> {
    hub: &'a StageHub,
    id: u64,
}

impl Drop for OpenQuestion<'_> {
    fn drop(&mut self) {
        self.hub
            .send(DaemonToStage::CloseConfirmation { id: self.id });
    }
}

impl Confirmer {
    /// Asks through the stages of `hub`.
    #[must_use]
    pub fn new(hub: StageHub) -> Self {
        Self {
            hub,
            patience: PATIENCE,
            next_id: Arc::new(AtomicU64::new(1)),
            one_at_a_time: Arc::default(),
        }
    }

    /// Waits only this long for an answer.
    #[must_use]
    pub const fn with_patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    /// Shows `question` and waits for the click. Dropping the future takes
    /// the question back.
    pub async fn ask(&self, question: &str) -> Decision {
        let _turn = self.one_at_a_time.lock().await;
        if self.hub.connected_stages() == 0 {
            return Decision::NoStage;
        }
        // Never used again, so a late click cannot answer the next question.
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut events = self.hub.subscribe_events();
        self.hub.send(DaemonToStage::AskConfirmation {
            id,
            text: question.to_owned(),
            timeout_ms: u32::try_from(self.patience.as_millis()).unwrap_or(u32::MAX),
        });
        let _open = OpenQuestion { hub: &self.hub, id };
        let deadline = tokio::time::sleep(self.patience);
        tokio::pin!(deadline);
        let mut check = tokio::time::interval(STAGE_CHECK);
        loop {
            tokio::select! {
                () = &mut deadline => return Decision::TimedOut,
                _ = check.tick() => {
                    if self.hub.connected_stages() == 0 {
                        return Decision::NoStage;
                    }
                }
                event = events.recv() => match event {
                    Ok(event) => {
                        if let StageToDaemon::ConfirmationAnswered { id: answered, accepted } =
                            event.message
                            && answered == id
                        {
                            return if accepted { Decision::Accepted } else { Decision::Declined };
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return Decision::NoStage,
                },
            }
        }
    }
}
