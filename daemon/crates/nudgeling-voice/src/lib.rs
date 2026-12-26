//! # nudgeling-voice
//!
//! Everything between the user's voice and the avatar's mouth:
//!
//! * [`audio`] — microphone capture (16 kHz mono) and speaker playback with
//!   a clip queue that reports when each clip is actually heard.
//! * [`beat`] — finds the beat of the music the computer plays.
//! * [`vad`] — cuts the microphone stream into utterances, with a stricter
//!   barge-in mode.
//! * [`silero`] — neural speech detector behind the VAD.
//! * [`speech`] — clients for OpenAI-compatible STT/TTS servers (CrispASR).
//! * [`chunker`] — sentence chunking of streamed LLM text, TTS cleanup.
//! * [`visemes`] — lip-sync keyframes from synthesized audio.
//! * [`wav`] — WAV codec and resampling.

pub mod audio;
pub mod beat;
pub mod chunker;
pub mod devices;
pub mod silero;
pub mod speech;
pub mod vad;
pub mod visemes;
pub mod wav;
