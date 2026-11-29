//! # nudgeling-voice
//!
//! Everything between the user's voice and the avatar's mouth:
//!
//! * [`audio`] — microphone capture (16 kHz mono) and speaker playback with
//!   a clip queue that reports when each clip is actually heard.
//! * [`vad`] — energy VAD with adaptive noise floor and a stricter
//!   barge-in mode.
//! * [`speech`] — clients for OpenAI-compatible STT/TTS servers (CrispASR).
//! * [`chunker`] — sentence chunking of streamed LLM text, TTS cleanup.
//! * [`visemes`] — lip-sync keyframes from synthesized audio.
//! * [`wav`] — WAV codec and resampling.

pub mod audio;
pub mod chunker;
pub mod speech;
pub mod vad;
pub mod visemes;
pub mod wav;
