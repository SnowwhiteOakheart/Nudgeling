//! # nudgeling-voice
//!
//! Everything between the user's voice and the avatar's mouth:
//!
//! * [`audio`] — microphone capture (16 kHz mono) and speaker playback with
//!   a clip queue that reports when each clip is actually heard.
//! * [`beat`] — finds the beat of the music the computer plays.
//! * [`vad`] — cuts the microphone stream into utterances, with a stricter
//!   barge-in mode.
//! * [`foley`] — small sounds of what the figure does, computed.
//! * [`formants`] — which vowel is heard.
//! * [`light`] — speech recognition on the processor, without a server.
//! * [`playback`] — the queue of clips itself, also for a phone.
//! * [`silero`] — neural speech detector behind the VAD.
//! * [`speech`] — clients for OpenAI-compatible STT/TTS servers (CrispASR).
//! * [`chunker`] — sentence chunking of streamed LLM text, TTS cleanup.
//! * [`stretch`] — faster or slower speech at the same pitch.
//! * [`visemes`] — lip-sync keyframes from synthesized audio.
//! * [`wav`] — WAV codec and resampling.
//!
//! A phone goes without the feature `computer`: it has its own ways to microphone
//! and speaker, and the speech is made for it.

#[cfg(feature = "computer")]
pub mod audio;
#[cfg(feature = "computer")]
pub mod beat;
pub mod chunker;
#[cfg(feature = "computer")]
pub mod devices;
#[cfg(feature = "computer")]
pub mod foley;
pub mod formants;
#[cfg(feature = "computer")]
pub mod light;
pub mod playback;
pub mod silero;
#[cfg(feature = "computer")]
pub mod speech;
pub mod stretch;
pub mod vad;
pub mod visemes;
pub mod wav;
