//! The one gate between the model and everything it can do.
//!
//! The conversation only knows the [`ToolRegistry`]. It looks up the tier the
//! tool itself declares (nothing the model says changes it), asks the user
//! where that is needed, runs the call and writes it to the audit log. A name
//! nobody declared is refused.

use std::sync::Arc;

use async_trait::async_trait;
use nudgeling_brain::llm::ToolSpec;
use nudgeling_brain::memory::{AuditEntry, MemoryStore};
use serde_json::Value;

use crate::confirm::{Confirmer, Lasting};
use crate::settings::SharedSettings;
use crate::web::Looked;

/// Longest text of one audit column.
const AUDIT_TEXT: usize = 500;

/// Tool interface used by the conversation.
#[async_trait]
pub trait VoiceTools: Send + Sync + std::fmt::Debug {
    /// Tool definitions offered to the model.
    fn specs(&self) -> Vec<ToolSpec>;
    /// Executes a call; returns a short result text for the model.
    async fn call(&self, name: &str, args: &Value) -> String;
    /// The user will have to click first.
    fn asks_first(&self, _name: &str) -> bool {
        false
    }
    /// The tool's result contains what others wrote, see [`Tool::outside`].
    fn is_outside(&self, _name: &str) -> bool {
        false
    }
    /// What the last call searched the internet for; told only once.
    fn looked_up(&self) -> Option<Looked> {
        None
    }
}

/// How dangerous a tool is (ARCHITECTURE.md §9). What must never happen is
/// not a tier: such tools do not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Runs directly.
    Safe,
    /// Needs the user's click first.
    Confirm,
}

/// A tool and the rules for it.
#[derive(Debug, Clone)]
pub struct Tool {
    /// What the model gets to see.
    pub spec: ToolSpec,
    /// Rules for running it.
    pub tier: Tier,
    /// Deals with personal things: the audit log only notes that it ran.
    pub private: bool,
    /// The result contains what others wrote (e.g. text in a window). No other
    /// tool runs in the same turn afterwards, so it cannot give orders.
    pub outside: bool,
    /// The user may agree to it until the program ends.
    pub lasting: Option<Lasting>,
    /// It only looks at something and changes nothing: not asked for if the
    /// user gave full access.
    pub looks: bool,
}

impl Tool {
    /// A tool that runs directly.
    #[must_use]
    pub const fn safe(spec: ToolSpec) -> Self {
        Self {
            spec,
            tier: Tier::Safe,
            private: false,
            outside: false,
            lasting: None,
            looks: false,
        }
    }

    /// A tool that needs the user's click.
    #[must_use]
    pub const fn confirm(spec: ToolSpec) -> Self {
        Self {
            spec,
            tier: Tier::Confirm,
            private: false,
            outside: false,
            lasting: None,
            looks: false,
        }
    }

    /// The user may agree to it until the program ends.
    #[must_use]
    pub const fn lasting(mut self, what: Lasting) -> Self {
        self.lasting = Some(what);
        self
    }

    /// It only looks at something.
    #[must_use]
    pub const fn looks(mut self) -> Self {
        self.looks = true;
        self
    }

    /// The result contains what others wrote.
    #[must_use]
    pub const fn outside(mut self) -> Self {
        self.outside = true;
        self
    }

    /// Keeps the contents out of the audit log.
    #[must_use]
    pub const fn private(mut self) -> Self {
        self.private = true;
        self
    }
}

/// A checked call that only waits for the user's yes.
pub struct Prepared {
    /// Shown to the user. Built from checked data, never from the model's
    /// words, so that it says what will really happen.
    pub question: String,
    /// Does exactly what the question says (may block).
    pub run: Box<dyn FnOnce() -> String + Send>,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("question", &self.question)
            .finish_non_exhaustive()
    }
}

/// Tools as they are implemented, without any gate.
#[async_trait]
pub trait ToolBox: Send + Sync + std::fmt::Debug {
    /// All tools with their rules.
    fn tools(&self) -> Vec<Tool>;
    /// Runs a [`Tier::Safe`] tool.
    async fn call(&self, name: &str, args: &Value) -> String;
    /// Checks a call of a [`Tier::Confirm`] tool without doing anything yet
    /// (may block).
    ///
    /// # Errors
    /// Why it cannot be done, for the model.
    fn prepare(&self, name: &str, args: &Value) -> Result<Prepared, String>;
    /// See [`VoiceTools::looked_up`].
    fn looked_up(&self) -> Option<Looked> {
        None
    }
}

/// Gate in front of a [`ToolBox`].
#[derive(Debug)]
pub struct ToolRegistry {
    toolbox: Arc<dyn ToolBox>,
    confirmer: Confirmer,
    audit: Option<Arc<dyn MemoryStore>>,
    settings: SharedSettings,
}

/// Row of the audit log. Written when dropped, so that a call the user talked
/// over is on record too.
struct Record {
    audit: Option<Arc<dyn MemoryStore>>,
    private: bool,
    entry: AuditEntry,
}

impl Record {
    fn finish(mut self, decision: &str, result: String) -> String {
        decision.clone_into(&mut self.entry.decision);
        self.entry.result = if self.private {
            "(private)".into()
        } else {
            shorten(&result)
        };
        result
    }
}

impl Drop for Record {
    fn drop(&mut self) {
        let entry = std::mem::take(&mut self.entry);
        // What was said, remembered or read is only in the audit log.
        tracing::info!(
            tool = %entry.tool, tier = %entry.tier, decision = %entry.decision, "tool call"
        );
        let (Some(audit), Ok(runtime)) = (self.audit.take(), tokio::runtime::Handle::try_current())
        else {
            return;
        };
        runtime.spawn_blocking(move || {
            if let Err(err) = audit.log_tool_call(&entry) {
                tracing::warn!(%err, "tool call not written to the audit log");
            }
        });
    }
}

fn shorten(text: &str) -> String {
    text.chars().take(AUDIT_TEXT).collect()
}

impl ToolRegistry {
    /// Puts the gate in front of `toolbox`.
    #[must_use]
    pub fn new(
        toolbox: Arc<dyn ToolBox>,
        confirmer: Confirmer,
        audit: Option<Arc<dyn MemoryStore>>,
    ) -> Self {
        Self {
            toolbox,
            confirmer,
            audit,
            settings: SharedSettings::default(),
        }
    }

    /// Does not ask where the user gave full access.
    #[must_use]
    pub fn with_settings(mut self, settings: SharedSettings) -> Self {
        self.settings = settings;
        self
    }

    /// Why nobody has to be asked for `tool`, for the audit log.
    fn is_free(&self, tool: &Tool) -> Option<&'static str> {
        if tool.looks && self.settings.get().looks_freely() {
            return Some("full_access");
        }
        // Agreed to when nobody else was watching.
        let is_granted = !self.settings.get().in_public
            && tool.lasting.is_some_and(|w| self.confirmer.is_granted(w));
        is_granted.then_some("granted_before")
    }

    async fn confirmed(&self, name: &str, args: &Value, tool: &Tool, record: Record) -> String {
        let toolbox = Arc::clone(&self.toolbox);
        let (owned_name, owned_args) = (name.to_owned(), args.clone());
        let prepared =
            tokio::task::spawn_blocking(move || toolbox.prepare(&owned_name, &owned_args)).await;
        let prepared = match prepared {
            Ok(Ok(prepared)) => prepared,
            Ok(Err(reason)) => return record.finish("refused", format!("error: {reason}")),
            Err(err) => return record.finish("refused", format!("error: {err}")),
        };
        let decision = match self.is_free(tool) {
            Some(why) => why,
            None => {
                let decision = match tool.lasting {
                    Some(what) => self.confirmer.ask_lasting(&prepared.question, what).await,
                    None => self.confirmer.ask(&prepared.question).await,
                };
                if !decision.is_yes() {
                    return record.finish(decision.as_str(), decision.explanation().into());
                }
                decision.as_str()
            }
        };
        let result = tokio::task::spawn_blocking(prepared.run)
            .await
            .unwrap_or_else(|err| format!("error: {err}"));
        record.finish(decision, result)
    }
}

#[async_trait]
impl VoiceTools for ToolRegistry {
    fn specs(&self) -> Vec<ToolSpec> {
        self.toolbox.tools().into_iter().map(|t| t.spec).collect()
    }

    fn asks_first(&self, name: &str) -> bool {
        self.toolbox
            .tools()
            .iter()
            .any(|t| t.spec.name == name && t.tier == Tier::Confirm && self.is_free(t).is_none())
    }

    fn is_outside(&self, name: &str) -> bool {
        self.toolbox
            .tools()
            .iter()
            .any(|t| t.outside && t.spec.name == name)
    }

    fn looked_up(&self) -> Option<Looked> {
        self.toolbox.looked_up()
    }

    async fn call(&self, name: &str, args: &Value) -> String {
        let tool = self
            .toolbox
            .tools()
            .into_iter()
            .find(|t| t.spec.name == name);
        let private = tool.as_ref().is_some_and(|t| t.private);
        let record = Record {
            audit: self.audit.clone(),
            private,
            entry: AuditEntry {
                tool: shorten(name),
                args: if private {
                    "(private)".into()
                } else {
                    shorten(&args.to_string())
                },
                tier: match tool.as_ref().map(|t| t.tier) {
                    Some(Tier::Safe) => "safe",
                    Some(Tier::Confirm) => "confirm",
                    None => "unknown",
                }
                .into(),
                decision: "cancelled".into(),
                ..AuditEntry::default()
            },
        };
        let Some(tool) = tool else {
            return record.finish("refused", format!("error: unknown tool '{name}'"));
        };
        match tool.tier {
            Tier::Safe => {
                let result = self.toolbox.call(name, args).await;
                record.finish("allowed", result)
            }
            Tier::Confirm => self.confirmed(name, args, &tool, record).await,
        }
    }
}
