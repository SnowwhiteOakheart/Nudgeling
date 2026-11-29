//! Wire encoding abstraction.
//!
//! Only JSON is implemented today. A MessagePack codec can be added as a
//! second [`Codec`] implementation; message types are designed to be
//! format-agnostic (no `untagged`/`flatten`).

use serde::{Serialize, de::DeserializeOwned};

/// A single transport frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// UTF-8 text frame (JSON).
    Text(String),
    /// Binary frame (e.g. MessagePack).
    Binary(Vec<u8>),
}

/// Errors raised while encoding/decoding protocol frames.
#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    /// JSON (de)serialization failed.
    #[error("invalid JSON message: {0}")]
    Json(#[from] serde_json::Error),
    /// The frame kind does not match the codec (e.g. binary frame for JSON).
    #[error("unexpected {got} frame for {codec} codec")]
    UnexpectedFrame {
        /// Codec name.
        codec: &'static str,
        /// Received frame kind.
        got: &'static str,
    },
}

/// Encodes and decodes protocol messages to/from transport frames.
pub trait Codec: Send + Sync + 'static {
    /// Short codec name for logs.
    fn name(&self) -> &'static str;

    /// Encodes a message.
    ///
    /// # Errors
    /// Returns [`CodecError`] if the message cannot be serialized.
    fn encode<T: Serialize>(&self, message: &T) -> Result<Frame, CodecError>;

    /// Decodes a message.
    ///
    /// # Errors
    /// Returns [`CodecError`] for malformed payloads or wrong frame kinds.
    fn decode<T: DeserializeOwned>(&self, frame: &Frame) -> Result<T, CodecError>;
}

/// JSON text-frame codec (default).
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonCodec;

impl Codec for JsonCodec {
    fn name(&self) -> &'static str {
        "json"
    }

    fn encode<T: Serialize>(&self, message: &T) -> Result<Frame, CodecError> {
        Ok(Frame::Text(serde_json::to_string(message)?))
    }

    fn decode<T: DeserializeOwned>(&self, frame: &Frame) -> Result<T, CodecError> {
        match frame {
            Frame::Text(text) => Ok(serde_json::from_str(text)?),
            Frame::Binary(_) => Err(CodecError::UnexpectedFrame {
                codec: "json",
                got: "binary",
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DaemonToStage, LookTarget};

    #[test]
    fn json_roundtrip() {
        let codec = JsonCodec;
        let msg = DaemonToStage::LookAt {
            target: LookTarget::Cursor,
        };
        let frame = codec.encode(&msg).expect("encode");
        let back: DaemonToStage = codec.decode(&frame).expect("decode");
        assert_eq!(msg, back);
    }

    #[test]
    fn json_rejects_binary() {
        let err = JsonCodec
            .decode::<DaemonToStage>(&Frame::Binary(vec![1, 2, 3]))
            .expect_err("binary must be rejected");
        assert!(matches!(err, CodecError::UnexpectedFrame { .. }));
    }
}
