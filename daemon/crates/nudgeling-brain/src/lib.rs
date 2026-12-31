//! # nudgeling-brain
//!
//! The "mind" of the buddy, independent of any OS or rendering concern:
//!
//! * [`llm`] — the [`llm::LlmProvider`] trait for local (`llama.cpp`) and
//!   remote (OpenAI-compatible, Gemini, Anthropic) backends plus a
//!   capability-aware [`llm::LlmRouter`].
//! * [`memory`] — the [`memory::MemoryStore`] trait and its SQLite
//!   implementation with versioned schema migrations and FTS5 recall.
//! * [`companion`] — the life with the user: bond, habits, needs, presence,
//!   touch and alarms.
//! * [`dates`] — small helpers for days and times.
//! * [`initiative`] — the gates before it does something unasked.
//! * [`mood`] — the [`mood::MoodEngine`] trait and a default engine with
//!   baseline decay, stimuli, random mood swings and label hysteresis.
//!
//! Without the feature `models` only the last four are there, and nothing
//! touches the network or a database: that is what the phone uses.

#[cfg(feature = "models")]
pub mod anthropic;
pub mod companion;
pub mod dates;
#[cfg(feature = "models")]
pub mod embedding;
#[cfg(feature = "models")]
pub mod gemini;
#[cfg(feature = "models")]
mod http;
pub mod initiative;
#[cfg(feature = "models")]
pub mod llm;
#[cfg(feature = "models")]
pub mod memory;
pub mod mood;
#[cfg(feature = "models")]
pub mod openai;
#[cfg(feature = "models")]
pub mod sse;
