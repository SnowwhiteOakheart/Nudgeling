//! Asks the user before something that needs their consent.
//!
//! Only a click on the button in the avatar's speech bubble counts. A spoken
//! or typed "yes" does not: speech recognition mishears, and the microphone
//! also hears the buddy itself.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, MutexGuard, PoisonError};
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
    /// The user pressed yes for as long as the program runs.
    AcceptedForSession,
    /// The user pressed no.
    Declined,
    /// No answer in time.
    TimedOut,
    /// Nobody to ask: no stage, or it went away.
    NoStage,
}

impl Decision {
    /// The user agreed, once or for longer.
    #[must_use]
    pub const fn is_yes(self) -> bool {
        matches!(self, Self::Accepted | Self::AcceptedForSession)
    }

    /// For the audit log.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::AcceptedForSession => "accepted_for_session",
            Self::Declined => "declined",
            Self::TimedOut => "timed_out",
            Self::NoStage => "no_stage",
        }
    }

    /// For the model.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Accepted | Self::AcceptedForSession => "the user agreed",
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
    /// What the user agreed to until the program ends. Never stored.
    lasting: Arc<std::sync::Mutex<HashSet<Lasting>>>,
    from_corner: bool,
}

/// What the user can agree to once for as long as the program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lasting {
    /// Pictures of windows and of the screen. Not of the webcam.
    LookAtScreen,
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
            lasting: Arc::default(),
            from_corner: false,
        }
    }

    /// The figure asks with a very large head from a corner of the screen.
    #[must_use]
    pub const fn from_corner(mut self) -> Self {
        self.from_corner = true;
        self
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
        self.show(question, false).await
    }

    /// The same with a third button, with which the user agrees to all of
    /// `what` until the program ends. Then [`Self::is_granted`].
    pub async fn ask_lasting(&self, question: &str, what: Lasting) -> Decision {
        let decision = self.show(question, true).await;
        if decision == Decision::AcceptedForSession {
            self.granted().insert(what);
        }
        decision
    }

    /// Whether the user agreed to `what` until the program ends.
    #[must_use]
    pub fn is_granted(&self, what: Lasting) -> bool {
        self.granted().contains(&what)
    }

    fn granted(&self) -> MutexGuard<'_, HashSet<Lasting>> {
        self.lasting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn show(&self, question: &str, offers_session: bool) -> Decision {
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
            offers_session,
            from_corner: self.from_corner,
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
                        if let StageToDaemon::ConfirmationAnswered { id: answered, accepted, for_session } =
                            event.message
                            && answered == id
                        {
                            return match (accepted, for_session && offers_session) {
                                (false, _) => Decision::Declined,
                                (true, false) => Decision::Accepted,
                                (true, true) => Decision::AcceptedForSession,
                            };
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return Decision::NoStage,
                },
            }
        }
    }
}
