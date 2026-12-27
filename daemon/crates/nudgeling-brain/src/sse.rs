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
    /// `data: {"candidates":[{"content":{"parts":[…]}}]}` (Gemini `generateContent`).
    Gemini,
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
    /// Tokens of the prompt and of the answer, as far as known.
    usage: (Option<u32>, Option<u32>),
    /// Why there will be no (complete) answer.
    error: Option<String>,
    /// Cut off: tool calls may be incomplete.
    is_cut: bool,
    is_done: bool,
}

/// One streamed piece of a tool call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ToolCallDelta {
    /// Which call it belongs to; `None` = complete in this piece.
    index: Option<u64>,
    id: Option<String>,
    name: Option<String>,
    arguments: Option<String>,
    signature: Option<String>,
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
    /// Has to go back to the provider unchanged (Gemini).
    pub signature: Option<String>,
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
        WireFormat::Gemini => parse_gemini(&value),
    }
}

/// The text at `pointer`.
fn text_at(value: &serde_json::Value, pointer: &str) -> Option<String> {
    value.pointer(pointer)?.as_str().map(str::to_owned)
}

fn number_at(value: &serde_json::Value, pointer: &str) -> Option<u32> {
    u32::try_from(value.pointer(pointer)?.as_u64()?).ok()
}

fn parse_openai(value: &serde_json::Value) -> ParsedDelta {
    let mut parsed = ParsedDelta::default();
    if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
        let message = text_at(error, "/message").or_else(|| error.as_str().map(str::to_owned));
        parsed.error = Some(message.unwrap_or_else(|| "error in the stream".into()));
    }
    let Some(first) = value
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|c| c.first())
    else {
        return parsed;
    };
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
                        index: Some(
                            call.get("index")
                                .and_then(serde_json::Value::as_u64)
                                .unwrap_or(0),
                        ),
                        signature: None,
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
    let reason = first.get("finish_reason").and_then(|f| f.as_str());
    parsed.is_done = reason.is_some_and(|reason| !reason.is_empty());
    parsed.is_cut = reason == Some("length");
    if reason == Some("error") {
        // Whatever came before it is not complete.
        let error = || "the server broke off the answer".to_owned();
        parsed.error.get_or_insert_with(error);
    }
    parsed
}

fn parse_anthropic(value: &serde_json::Value) -> ParsedDelta {
    let mut parsed = ParsedDelta::default();
    let index = value.get("index").and_then(serde_json::Value::as_u64);
    match value.get("type").and_then(|t| t.as_str()) {
        Some("message_start") => {
            // What came from the cache counts as read, too.
            parsed.usage.0 = [
                "input_tokens",
                "cache_read_input_tokens",
                "cache_creation_input_tokens",
            ]
            .into_iter()
            .filter_map(|key| number_at(value, &format!("/message/usage/{key}")))
            .reduce(u32::saturating_add);
        }
        Some("content_block_start") => {
            if text_at(value, "/content_block/type").as_deref() == Some("tool_use") {
                parsed.tool_calls.push(ToolCallDelta {
                    index,
                    id: text_at(value, "/content_block/id"),
                    name: text_at(value, "/content_block/name"),
                    ..ToolCallDelta::default()
                });
            }
        }
        Some("content_block_delta") => match text_at(value, "/delta/type").as_deref() {
            Some("text_delta") => parsed.text = text_at(value, "/delta/text"),
            Some("thinking_delta") => parsed.thought = text_at(value, "/delta/thinking"),
            Some("input_json_delta") => parsed.tool_calls.push(ToolCallDelta {
                index,
                arguments: text_at(value, "/delta/partial_json"),
                ..ToolCallDelta::default()
            }),
            _ => {}
        },
        Some("message_delta") => {
            parsed.usage.1 = number_at(value, "/usage/output_tokens");
            match text_at(value, "/delta/stop_reason").as_deref() {
                None | Some("tool_use" | "end_turn" | "stop_sequence") => {}
                Some("refusal") => parsed.error = Some("the model declined to answer".into()),
                Some(_) => parsed.is_cut = true,
            }
        }
        Some("error") => {
            parsed.error = Some(
                text_at(value, "/error/message").unwrap_or_else(|| "error in the stream".into()),
            );
        }
        Some("message_stop") => parsed.is_done = true,
        _ => {}
    }
    parsed
}

fn parse_gemini(value: &serde_json::Value) -> ParsedDelta {
    let mut parsed = ParsedDelta {
        usage: (
            number_at(value, "/usageMetadata/promptTokenCount"),
            number_at(value, "/usageMetadata/candidatesTokenCount"),
        ),
        error: text_at(value, "/error/message").or_else(|| {
            text_at(value, "/promptFeedback/blockReason").map(|why| format!("blocked: {why}"))
        }),
        ..ParsedDelta::default()
    };
    let parts = value.pointer("/candidates/0/content/parts");
    for part in parts.and_then(|p| p.as_array()).into_iter().flatten() {
        if let Some(call) = part.get("functionCall") {
            parsed.tool_calls.push(ToolCallDelta {
                index: None,
                id: text_at(call, "/id"),
                name: text_at(call, "/name"),
                arguments: call.get("args").map(ToString::to_string),
                signature: text_at(part, "/thoughtSignature"),
            });
        } else if let Some(text) = text_at(part, "/text") {
            let is_thought = part.get("thought").and_then(serde_json::Value::as_bool);
            let target = if is_thought == Some(true) {
                &mut parsed.thought
            } else {
                &mut parsed.text
            };
            target.get_or_insert_default().push_str(&text);
        }
    }
    if let Some(reason) = text_at(value, "/candidates/0/finishReason").filter(|r| !r.is_empty()) {
        parsed.is_done = true;
        parsed.is_cut = reason == "MAX_TOKENS";
        if !matches!(reason.as_str(), "STOP" | "MAX_TOKENS") {
            parsed.error = Some(format!("the answer was stopped: {reason}"));
        }
    }
    parsed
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
    usage: (Option<u32>, Option<u32>),
    error: Option<String>,
    is_cut: bool,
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
            usage: (None, None),
            error: None,
            is_cut: false,
        }
    }

    /// `true` once the stream signalled its end.
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.done
    }

    /// The limit was reached before the end.
    #[must_use]
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    /// Whether [`Self::take_error`] has something to tell.
    #[must_use]
    pub const fn has_error(&self) -> bool {
        self.error.is_some()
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
            let next = || {
                self.tool_calls
                    .keys()
                    .next_back()
                    .map_or(0, |last| last + 1)
            };
            let index = piece.index.unwrap_or_else(next);
            let call = self
                .tool_calls
                .entry(index)
                .or_insert_with(|| StreamedToolCall {
                    id: format!("call_{index}"),
                    name: String::new(),
                    arguments: String::new(),
                    signature: None,
                });
            call.signature = piece.signature.or(call.signature.take());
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
        self.usage = (
            delta.usage.0.or(self.usage.0),
            delta.usage.1.or(self.usage.1),
        );
        if delta.error.is_some() {
            self.error = delta.error;
        }
        self.is_cut |= delta.is_cut;
        self.done = delta.is_done;
    }

    /// Tokens of the prompt and of the answer, if the server told.
    #[must_use]
    pub const fn usage(&self) -> (Option<u32>, Option<u32>) {
        self.usage
    }

    /// Why the answer broke off, once.
    pub const fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    /// Server-reported timings of the finished request (llama-server), if any.
    #[must_use]
    pub const fn timings(&self) -> Option<&serde_json::Value> {
        self.timings.as_ref()
    }

    /// Tool calls collected so far (complete once the stream ended).
    /// None if the answer was cut off, they may be incomplete.
    pub fn take_tool_calls(&mut self) -> Vec<StreamedToolCall> {
        if self.is_cut {
            self.tool_calls.clear();
        }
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
                signature: None,
            }]
        );
    }

    #[test]
    fn invalid_utf8_before_done_is_an_error() {
        let mut decoder = StreamDecoder::new(WireFormat::OpenAi);
        assert!(decoder.push(b"data: \xff\n").is_err());
    }

    fn decode(format: WireFormat, events: &[&str]) -> (String, StreamDecoder) {
        let mut decoder = StreamDecoder::new(format);
        let mut text = String::new();
        for event in events {
            let line = format!("data: {event}\n\n");
            let segments = decoder.push(line.as_bytes()).expect("push");
            text.extend(
                segments
                    .into_iter()
                    .filter(|s| !s.is_thought)
                    .map(|s| s.text),
            );
        }
        let rest = decoder.finish().expect("finish");
        text.extend(rest.into_iter().filter(|s| !s.is_thought).map(|s| s.text));
        (text, decoder)
    }

    const TOOL_USE: [&str; 7] = [
        r#"{"type":"message_start","message":{"usage":{"input_tokens":5,"cache_read_input_tokens":20}}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hm"}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Klar!"}}"#,
        r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_1","name":"push_window","input":{}}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"by\":"}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"3}"}}"#,
        r#"{"type":"content_block_start","index":3,"content_block":{"type":"tool_use","id":"toolu_2","name":"list_windows","input":{}}}"#,
    ];

    #[test]
    fn anthropic_tool_calls() {
        let end = r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}"#;
        let events: Vec<&str> = TOOL_USE.into_iter().chain([end]).collect();
        let (text, mut decoder) = decode(WireFormat::Anthropic, &events);
        assert_eq!(text, "Klar!");
        assert_eq!(decoder.usage(), (Some(25), Some(9)));
        let calls = decoder.take_tool_calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].arguments, r#"{"by":3}"#);
        assert_eq!(calls[1].name, "list_windows");
    }

    #[test]
    fn cut_off_answers_run_no_tools() {
        let end = r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#;
        let events: Vec<&str> = TOOL_USE.into_iter().chain([end]).collect();
        let (_, mut decoder) = decode(WireFormat::Anthropic, &events);
        assert!(decoder.take_tool_calls().is_empty());
    }

    #[test]
    fn errors_inside_the_stream_are_told() {
        for (format, event) in [
            (
                WireFormat::OpenAi,
                r#"{"error":{"code":502,"message":"gone"}}"#,
            ),
            (WireFormat::OpenAi, r#"{"error":"gone"}"#),
            (
                WireFormat::OpenAi,
                r#"{"choices":[{"delta":{"content":""},"finish_reason":"error"}]}"#,
            ),
            (
                WireFormat::Anthropic,
                r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            ),
            (
                WireFormat::Anthropic,
                r#"{"type":"message_delta","delta":{"stop_reason":"refusal"}}"#,
            ),
            (
                WireFormat::Gemini,
                r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#,
            ),
            (
                WireFormat::Gemini,
                r#"{"candidates":[{"finishReason":"SAFETY"}]}"#,
            ),
        ] {
            let (_, mut decoder) = decode(format, &[event]);
            assert!(decoder.take_error().is_some(), "{event}");
        }
    }

    #[test]
    fn gemini_text_thoughts_and_signed_calls() {
        let (text, mut decoder) = decode(
            WireFormat::Gemini,
            &[
                r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"hm","thought":true},{"text":"Klar!"}]}}]}"#,
                r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"a","args":{"x":1},"id":"i1"},"thoughtSignature":"sig"},{"functionCall":{"name":"b"}}]}}]}"#,
                r#"{"candidates":[{"content":{"parts":[{"text":""}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":3}}"#,
            ],
        );
        assert_eq!(text, "Klar!");
        assert_eq!(decoder.usage(), (Some(7), Some(3)));
        let calls = decoder.take_tool_calls();
        assert_eq!(calls[0].signature.as_deref(), Some("sig"));
        assert_eq!(
            (calls[0].id.as_str(), calls[0].arguments.as_str()),
            ("i1", r#"{"x":1}"#)
        );
        assert_eq!(
            (calls[1].id.as_str(), calls[1].name.as_str()),
            ("call_1", "b")
        );
    }
}
