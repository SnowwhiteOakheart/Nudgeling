//! Server-sent-events decoding for streaming chat completions.
//!
//! Ported from OtakuSoul's `otakusoul-stream` crate (same author, relicensed
//! under MIT for Nudgeling). Handles:
//! * UTF-8 decoding only at complete lines (multi-byte chars split across
//!   network chunks stay intact),
//! * OpenAI-compatible (`choices[0].delta`) and Anthropic
//!   (`content_block_delta`) wire formats,
//! * reasoning separated from the answer — native `reasoning_content` /
//!   `thinking_delta` fields and inline `<think>…</think>` tags, even when a
//!   tag is split across chunks.

/// Wire format of the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireFormat {
    /// `data: {"choices":[{"delta":{"content":…}}]}` (llama-server, OpenAI, OpenRouter).
    OpenAi,
    /// `data: {"type":"content_block_delta",…}` (Anthropic Messages API).
    Anthropic,
}

/// One decoded piece of the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// `true` for reasoning that must not be spoken or shown as answer.
    pub is_thought: bool,
    /// Text of the segment.
    pub text: String,
}

impl Segment {
    fn new(is_thought: bool, text: impl Into<String>) -> Self {
        Self {
            is_thought,
            text: text.into(),
        }
    }
}

/// Stream decoding error.
#[derive(Debug, thiserror::Error)]
#[error("invalid UTF-8 in stream: {0}")]
pub struct StreamError(#[from] std::string::FromUtf8Error);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ParsedDelta {
    text: Option<String>,
    thought: Option<String>,
    tool_calls: Vec<ToolCallDelta>,
    timings: Option<serde_json::Value>,
    is_done: bool,
}

/// One streamed piece of a tool call (OpenAI `delta.tool_calls[]`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ToolCallDelta {
    index: u64,
    id: Option<String>,
    name: Option<String>,
    arguments: Option<String>,
}

/// A fully streamed tool call: arguments are the raw JSON text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamedToolCall {
    /// Call id (generated if the server sent none).
    pub id: String,
    /// Tool name.
    pub name: String,
    /// Concatenated JSON arguments.
    pub arguments: String,
}

fn parse_sse_line(line: &str, format: WireFormat) -> ParsedDelta {
    let trimmed = line.trim();
    let Some(json) = trimmed.strip_prefix("data:").map(str::trim) else {
        return ParsedDelta::default();
    };
    if json == "[DONE]" {
        return ParsedDelta {
            is_done: true,
            ..ParsedDelta::default()
        };
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return ParsedDelta::default();
    };
    match format {
        WireFormat::OpenAi => parse_openai(&value),
        WireFormat::Anthropic => parse_anthropic(&value),
    }
}

fn parse_openai(value: &serde_json::Value) -> ParsedDelta {
    let Some(first) = value
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|c| c.first())
    else {
        return ParsedDelta::default();
    };
    let mut parsed = ParsedDelta::default();
    if let Some(delta) = first.get("delta") {
        parsed.text = delta
            .get("content")
            .and_then(|c| c.as_str())
            .map(str::to_owned);
        parsed.thought = delta
            .get("reasoning_content")
            .or_else(|| delta.get("thought"))
            .and_then(|t| t.as_str())
            .map(str::to_owned);
        if let Some(calls) = delta.get("tool_calls").and_then(|c| c.as_array()) {
            parsed.tool_calls = calls
                .iter()
                .map(|call| {
                    let function = call.get("function");
                    ToolCallDelta {
                        index: call
                            .get("index")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0),
                        id: call.get("id").and_then(|v| v.as_str()).map(str::to_owned),
                        name: function
                            .and_then(|f| f.get("name"))
                            .and_then(|v| v.as_str())
                            .map(str::to_owned),
                        arguments: function
                            .and_then(|f| f.get("arguments"))
                            .and_then(|v| v.as_str())
                            .map(str::to_owned),
                    }
                })
                .collect();
        }
    }
    parsed.timings = value.get("timings").cloned();
    parsed.is_done = first
        .get("finish_reason")
        .and_then(|f| f.as_str())
        .is_some_and(|f| !f.is_empty());
    parsed
}

fn parse_anthropic(value: &serde_json::Value) -> ParsedDelta {
    match value.get("type").and_then(|t| t.as_str()) {
        Some("content_block_delta") => {
            let Some(delta) = value.get("delta") else {
                return ParsedDelta::default();
            };
            match delta.get("type").and_then(|t| t.as_str()) {
                Some("text_delta") => ParsedDelta {
                    text: delta
                        .get("text")
                        .and_then(|t| t.as_str())
                        .map(str::to_owned),
                    ..ParsedDelta::default()
                },
                Some("thinking_delta") => ParsedDelta {
                    thought: delta
                        .get("thinking")
                        .and_then(|t| t.as_str())
                        .map(str::to_owned),
                    ..ParsedDelta::default()
                },
                _ => ParsedDelta::default(),
            }
        }
        Some("message_stop") => ParsedDelta {
            is_done: true,
            ..ParsedDelta::default()
        },
        _ => ParsedDelta::default(),
    }
}

/// Splits inline `<think>…</think>` blocks out of streamed text, also when a
/// tag is split across deltas.
#[derive(Debug, Default)]
struct ThinkTagFilter {
    pending: String,
    in_think_block: bool,
}

impl ThinkTagFilter {
    fn push(&mut self, content: &str) -> Vec<Segment> {
        self.pending.push_str(content);
        let mut segments = Vec::new();
        loop {
            let tag = if self.in_think_block {
                "</think>"
            } else {
                "<think>"
            };
            if let Some(position) = self.pending.find(tag) {
                if position > 0 {
                    segments.push(Segment::new(self.in_think_block, &self.pending[..position]));
                }
                self.pending.drain(..position + tag.len());
                self.in_think_block = !self.in_think_block;
                continue;
            }
            // Hold back a possible tag prefix at the end.
            let keep = (1..tag.len())
                .rev()
                .find(|len| self.pending.ends_with(&tag[..*len]))
                .unwrap_or(0);
            let emit_len = self.pending.len() - keep;
            if emit_len > 0 {
                segments.push(Segment::new(self.in_think_block, &self.pending[..emit_len]));
                self.pending.drain(..emit_len);
            }
            return segments;
        }
    }

    fn finish(&mut self) -> Option<Segment> {
        (!self.pending.is_empty())
            .then(|| Segment::new(self.in_think_block, std::mem::take(&mut self.pending)))
    }
}

/// Incremental decoder for a streaming completion response body.
#[derive(Debug)]
pub struct StreamDecoder {
    format: WireFormat,
    bytes: Vec<u8>,
    filter: ThinkTagFilter,
    done: bool,
    /// Tool calls being streamed, by index.
    tool_calls: std::collections::BTreeMap<u64, StreamedToolCall>,
    /// Server timings (llama-server sends them with the last chunk).
    timings: Option<serde_json::Value>,
    finished: bool,
}

impl StreamDecoder {
    /// Creates a decoder for `format`.
    #[must_use]
    pub fn new(format: WireFormat) -> Self {
        Self {
            format,
            bytes: Vec::new(),
            filter: ThinkTagFilter::default(),
            done: false,
            finished: false,
            tool_calls: std::collections::BTreeMap::new(),
            timings: None,
        }
    }

    /// `true` once the stream signalled its end.
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.done
    }

    fn next_line(&mut self) -> Result<Option<String>, StreamError> {
        let Some(end) = self.bytes.iter().position(|b| *b == b'\n') else {
            return Ok(None);
        };
        let line: Vec<u8> = self.bytes.drain(..=end).collect();
        Ok(Some(String::from_utf8(line)?))
    }

    fn process_line(&mut self, line: &str, out: &mut Vec<Segment>) {
        let delta = parse_sse_line(line, self.format);
        if let Some(thought) = delta.thought.filter(|t| !t.is_empty()) {
            out.push(Segment::new(true, thought));
        }
        if let Some(text) = delta.text {
            out.extend(self.filter.push(&text));
        }
        for piece in delta.tool_calls {
            let call = self
                .tool_calls
                .entry(piece.index)
                .or_insert_with(|| StreamedToolCall {
                    id: format!("call_{}", piece.index),
                    name: String::new(),
                    arguments: String::new(),
                });
            if let Some(id) = piece.id.filter(|i| !i.is_empty()) {
                call.id = id;
            }
            if let Some(name) = piece.name {
                call.name.push_str(&name);
            }
            if let Some(args) = piece.arguments {
                call.arguments.push_str(&args);
            }
        }
        if delta.timings.is_some() {
            self.timings = delta.timings;
        }
        self.done = delta.is_done;
    }

    /// Server-reported timings of the finished request (llama-server), if any.
    #[must_use]
    pub const fn timings(&self) -> Option<&serde_json::Value> {
        self.timings.as_ref()
    }

    /// Tool calls collected so far (complete once the stream ended).
    pub fn take_tool_calls(&mut self) -> Vec<StreamedToolCall> {
        std::mem::take(&mut self.tool_calls)
            .into_values()
            .filter(|c| !c.name.is_empty())
            .collect()
    }

    /// Feeds raw bytes; returns the segments that are complete.
    ///
    /// # Errors
    /// [`StreamError`] if a complete line is not valid UTF-8.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<Segment>, StreamError> {
        if self.done || self.finished {
            return Ok(Vec::new());
        }
        self.bytes.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(line) = self.next_line()? {
            self.process_line(&line, &mut out);
            if self.done {
                break;
            }
        }
        Ok(out)
    }

    /// Flushes what is left at the end of the body.
    ///
    /// # Errors
    /// [`StreamError`] if the unterminated last line is not valid UTF-8.
    pub fn finish(&mut self) -> Result<Vec<Segment>, StreamError> {
        if self.finished {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        if !self.done && !self.bytes.is_empty() {
            let line = String::from_utf8(std::mem::take(&mut self.bytes))?;
            self.process_line(&line, &mut out);
        }
        self.bytes.clear();
        if let Some(segment) = self.filter.finish() {
            out.push(segment);
        }
        self.finished = true;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn openai(text: &str) -> String {
        format!(
            "data: {}\n\n",
            serde_json::json!({"choices":[{"delta":{"content":text}}]})
        )
    }

    fn join(segments: &[Segment], thought: bool) -> String {
        segments
            .iter()
            .filter(|s| s.is_thought == thought)
            .map(|s| s.text.as_str())
            .collect()
    }

    #[test]
    fn every_chunk_boundary_keeps_utf8_and_filters_think_tags() {
        let wire = format!(
            ": keepalive\r\n\r\n{}{}data: [DONE]\r\n",
            openai("Grüße <thi"),
            openai("nk>考え</think>世界!")
        );
        for boundary in 0..=wire.len() {
            let mut decoder = StreamDecoder::new(WireFormat::OpenAi);
            let mut segments = decoder.push(&wire.as_bytes()[..boundary]).expect("push");
            segments.extend(decoder.push(&wire.as_bytes()[boundary..]).expect("push"));
            segments.extend(decoder.finish().expect("finish"));
            assert_eq!(join(&segments, false), "Grüße 世界!", "boundary {boundary}");
            assert_eq!(join(&segments, true), "考え", "boundary {boundary}");
            assert!(decoder.is_done());
        }
    }

    #[test]
    fn done_discards_the_rest() {
        let mut decoder = StreamDecoder::new(WireFormat::OpenAi);
        let mut bytes = openai("Antwort").into_bytes();
        bytes.extend_from_slice(b"data: [DONE]\n\ndata: \xff\n");
        assert_eq!(
            decoder.push(&bytes).expect("push"),
            vec![Segment::new(false, "Antwort")]
        );
        assert!(decoder.finish().expect("finish").is_empty());
    }

    #[test]
    fn native_reasoning_is_a_thought() {
        let mut decoder = StreamDecoder::new(WireFormat::OpenAi);
        let wire = r#"data: {"choices":[{"delta":{"reasoning_content":"Gedanke"}}]}"#;
        assert!(decoder.push(wire.as_bytes()).expect("push").is_empty());
        assert_eq!(
            decoder.finish().expect("finish"),
            vec![Segment::new(true, "Gedanke")]
        );
    }

    #[test]
    fn anthropic_stops_at_message_stop() {
        let wire = concat!(
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Plan\"}}\r\n\r\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hallo\"}}\n\n",
            "data: {\"type\":\"message_stop\"}\n\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Falsch\"}}"
        );
        let mut decoder = StreamDecoder::new(WireFormat::Anthropic);
        assert_eq!(
            decoder.push(wire.as_bytes()).expect("push"),
            vec![Segment::new(true, "Plan"), Segment::new(false, "Hallo")]
        );
        assert!(decoder.is_done());
    }

    #[test]
    fn streamed_tool_calls_are_assembled() {
        let piece = |delta: serde_json::Value| {
            format!(
                "data: {}\n\n",
                serde_json::json!({"choices":[{"delta":{"tool_calls":[delta]}}]})
            )
        };
        let wire = [
            piece(serde_json::json!({"index":0,"id":"abc","type":"function","function":{"name":"move_window","arguments":"{\""}})),
            piece(serde_json::json!({"index":0,"function":{"arguments":"direction\": \"right\"}"}})),
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n".to_owned(),
        ]
        .concat();
        let mut decoder = StreamDecoder::new(WireFormat::OpenAi);
        assert!(decoder.push(wire.as_bytes()).expect("push").is_empty());
        assert!(decoder.is_done());
        assert_eq!(
            decoder.take_tool_calls(),
            vec![StreamedToolCall {
                id: "abc".into(),
                name: "move_window".into(),
                arguments: "{\"direction\": \"right\"}".into(),
            }]
        );
    }

    #[test]
    fn invalid_utf8_before_done_is_an_error() {
        let mut decoder = StreamDecoder::new(WireFormat::OpenAi);
        assert!(decoder.push(b"data: \xff\n").is_err());
    }
}
