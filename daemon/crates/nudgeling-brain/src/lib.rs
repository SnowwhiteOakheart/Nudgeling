//! # nudgeling-brain
//!
//! The "mind" of the buddy, independent of any OS or rendering concern:
//!
//! * [`llm`] — the [`llm::LlmProvider`] trait for local (`llama.cpp`) and
//!   remote (OpenAI-compatible, Gemini, Anthropic) backends plus a
//!   capability-aware [`llm::LlmRouter`].
//! * [`memory`] — the [`memory::MemoryStore`] trait and its SQLite
//!   implementation with versioned schema migrations and FTS5 recall.
//! * [`mood`] — the [`mood::MoodEngine`] trait and a default engine with
//!   baseline decay, stimuli, random mood swings and label hysteresis.

pub mod llm;
pub mod memory;
pub mod mood;
pub mod openai;
pub mod sse;
