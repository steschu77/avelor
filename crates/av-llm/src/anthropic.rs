//! Anthropic: the Messages API and Models
//! (platform.claude.com/docs/en/api).

use std::io::Read;

use av_http::Method;
use av_utils::base64::to_base64;
use av_utils::cancel::Cancel;
use av_utils::error::Error;
use av_utils::error::Result;
use serde_json::Value;
use serde_json::json;

use crate::client::{CHAT_TIMEOUT, count, cut_short, open, stream_error};
use crate::client::{Client, limit, parse, send_json, string};
use crate::stream::read_sse;
use crate::types::ModelInfo;
use crate::types::{ChatRequest, ChatResponse, Part, StopReason};
use crate::types::{Provider, ToolCall, ToolChoice};
use crate::usage::Usage;

/// The API requires a limit; enough for a long answer.
const DEFAULT_MAX_TOKENS: u32 = 8192;

// ----------------------------------------------------------------------------
/// Newest first, as the API lists them.
pub(crate) fn models(client: &Client, cancel: &Cancel) -> Result<Vec<ModelInfo>> {
    let mut models = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let mut req = client
            .request(cancel, Method::Get, "/models")
            .query(&[("limit", "1000")]);
        if let Some(after) = &after {
            req = req.query(&[("after_id", after)]);
        }
        let page: Value = send_json(req)?;
        for model in page["data"].as_array().into_iter().flatten() {
            let id = string(&model["id"]);
            models.push(ModelInfo {
                name: model["display_name"].as_str().unwrap_or(&id).to_string(),
                context_window: limit(&model["max_input_tokens"]),
                max_output: limit(&model["max_tokens"]),
                id,
            });
        }
        match page["last_id"].as_str() {
            Some(last) if page["has_more"] == true => after = Some(last.to_string()),
            _ => return Ok(models),
        }
    }
}

// ----------------------------------------------------------------------------
/// An echo is the answer's content blocks as they came, thinking and its
/// signatures included; results go first in their message.
pub(crate) fn chat_body(req: &ChatRequest) -> Result<Value> {
    let mut messages = Vec::new();
    for message in &req.messages {
        let content = match message.parts.as_slice() {
            [Part::Echo(echo)] => echo.turn.clone(),
            parts => {
                let results = parts.iter().filter(|p| matches!(p, Part::Result(_)));
                let others = parts.iter().filter(|p| !matches!(p, Part::Result(_)));
                let blocks = results.chain(others).map(content_block);
                json!(blocks.collect::<Result<Vec<_>>>()?)
            }
        };
        messages.push(json!({"role": message.role, "content": content}));
    }
    let mut body = json!({
        "model": req.model,
        "max_tokens": DEFAULT_MAX_TOKENS,
        "messages": messages,
    });
    if let Some(system) = &req.system {
        body["system"] = json!(system);
    }
    if !req.tools.is_empty() {
        let tools = req.tools.iter().map(|tool| {
            json!({"name": tool.name, "description": tool.description, "input_schema": tool.schema})
        });
        body["tools"] = json!(tools.collect::<Vec<_>>());
        if req.tool_choice == ToolChoice::None {
            body["tool_choice"] = json!({"type": "none"});
        }
    }
    body["stream"] = json!(true);
    Ok(body)
}

// ----------------------------------------------------------------------------
/// Images as image blocks, PDFs as document blocks.
fn content_block(part: &Part) -> Result<Value> {
    let block = match part {
        Part::Result(result) => {
            let mut block = json!({
                "type": "tool_result", "tool_use_id": result.call, "content": result.text,
            });
            if result.failed {
                block["is_error"] = json!(true);
            }
            block
        }
        Part::Echo(_) => {
            return Err(Error::InvalidArgument {
                arg: "an answer with more parts".to_string(),
            });
        }
        Part::Text(text) => json!({"type": "text", "text": text}),
        Part::Inline(file) if file.is_image() => json!({
            "type": "image",
            "source": {"type": "base64", "media_type": file.mime_type, "data": to_base64(&file.data)},
        }),
        Part::Inline(file) if file.mime_type == "application/pdf" => document(
            &file.name,
            json!({"type": "base64", "media_type": file.mime_type, "data": to_base64(&file.data)}),
        ),
        Part::Inline(file) => {
            return Err(Error::Unsupported {
                what: format!("{} files on Anthropic", file.mime_type),
            });
        }
    };
    Ok(block)
}

// ----------------------------------------------------------------------------
fn document(title: &str, source: Value) -> Value {
    let mut block = json!({"type": "document", "source": source});
    if !title.is_empty() {
        block["title"] = json!(title);
    }
    block
}

// ----------------------------------------------------------------------------
pub(crate) fn chat(
    client: &Client,
    cancel: &Cancel,
    _model: &str,
    body: Value,
    on_delta: &mut dyn FnMut(&str),
) -> Result<ChatResponse> {
    let req = client
        .request(cancel, Method::Post, "/messages")
        .timeout(CHAT_TIMEOUT)
        .json(&body)?;
    read_stream(open(req)?, on_delta)
}

// ----------------------------------------------------------------------------
fn stop_reason(reason: &Value) -> StopReason {
    match reason.as_str().unwrap_or_default() {
        "end_turn" | "stop_sequence" => StopReason::End,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" => StopReason::MaxTokens,
        "refusal" => StopReason::Refused,
        other => StopReason::Other(other.to_string()),
    }
}

// ----------------------------------------------------------------------------
/// Thinking is part of `output_tokens`; input counts leave the cache out.
fn usage(usage: &Value) -> Usage {
    Usage {
        input: count(&usage["input_tokens"]),
        output: count(&usage["output_tokens"]),
        cache_read: count(&usage["cache_read_input_tokens"]),
        cache_write: count(&usage["cache_creation_input_tokens"]),
        reasoning: 0,
    }
}

// ----------------------------------------------------------------------------
/// `message_start` brings the model and the input usage; each content
/// block (text, thinking, a tool call) a start, its deltas and a stop;
/// `message_delta` the stop reason and the final (cumulative) counts,
/// `message_stop` the end. The blocks are kept whole for an echo: a call's
/// input comes as pieces of JSON, complete at the block's stop.
fn read_stream(body: impl Read, on_delta: &mut dyn FnMut(&str)) -> Result<ChatResponse> {
    let mut resp = ChatResponse::empty();
    let mut blocks: Vec<Block> = Vec::new();
    let mut done = false;
    read_sse(body, |_, data| {
        let event = parse(data)?;
        let index = event["index"].as_u64().unwrap_or(0) as usize;
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                resp.model = string(&event["message"]["model"]);
                resp.usage = usage(&event["message"]["usage"]);
            }
            "content_block_start" => {
                if blocks.len() <= index {
                    blocks.resize_with(index + 1, Block::default);
                }
                blocks[index].value = event["content_block"].clone();
            }
            "content_block_delta" => {
                let Some(block) = blocks.get_mut(index) else {
                    return Err(cut_short());
                };
                let delta = &event["delta"];
                let text = delta["text"].as_str().unwrap_or_default();
                if delta["type"] == "text_delta" && !text.is_empty() {
                    resp.text.push_str(text);
                    on_delta(text);
                }
                block.add(delta);
            }
            "content_block_stop" => {
                if let Some(block) = blocks.get_mut(index) {
                    block.stop()?;
                }
            }
            "message_delta" => {
                resp.stop = stop_reason(&event["delta"]["stop_reason"]);
                let counts = &event["usage"];
                let fields = [
                    ("output_tokens", &mut resp.usage.output),
                    ("input_tokens", &mut resp.usage.input),
                    ("cache_read_input_tokens", &mut resp.usage.cache_read),
                    ("cache_creation_input_tokens", &mut resp.usage.cache_write),
                ];
                for (name, field) in fields {
                    if let Some(n) = counts[name].as_u64() {
                        *field = n;
                    }
                }
            }
            "message_stop" => done = true,
            "error" => return Err(stream_error(&event).unwrap_or_else(cut_short)),
            _ => {}
        }
        Ok(())
    })?;
    if !done {
        return Err(cut_short());
    }
    let calls = blocks.iter().filter_map(Block::call).collect();
    let turn = blocks.into_iter().filter(|b| b.stopped).map(|b| b.value);
    resp.called(Provider::Anthropic, calls, json!(turn.collect::<Vec<_>>()));
    Ok(resp)
}

// ----------------------------------------------------------------------------
/// A content block as it streams in.
#[derive(Default)]
struct Block {
    value: Value,
    /// A call's input so far.
    input: String,
    stopped: bool,
}

impl Block {
    // ------------------------------------------------------------------------
    fn add(&mut self, delta: &Value) {
        let piece = |field: &str| delta[field].as_str().unwrap_or_default();
        let append = |value: &mut Value, field: &str, text: &str| {
            let had = value[field].as_str().unwrap_or_default();
            value[field] = json!(format!("{had}{text}"));
        };
        match delta["type"].as_str().unwrap_or_default() {
            "text_delta" => append(&mut self.value, "text", piece("text")),
            "thinking_delta" => append(&mut self.value, "thinking", piece("thinking")),
            "signature_delta" => append(&mut self.value, "signature", piece("signature")),
            "input_json_delta" => self.input.push_str(piece("partial_json")),
            _ => {}
        }
    }

    // ------------------------------------------------------------------------
    /// A call's input is complete: `{}` if none came.
    fn stop(&mut self) -> Result<()> {
        if self.value["type"] == "tool_use" {
            let input = if self.input.trim().is_empty() {
                json!({})
            } else {
                parse(&self.input)?
            };
            self.value["input"] = input;
        }
        self.stopped = true;
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// The call it is, once complete.
    fn call(&self) -> Option<ToolCall> {
        (self.stopped && self.value["type"] == "tool_use").then(|| ToolCall {
            id: string(&self.value["id"]),
            name: string(&self.value["name"]),
            arguments: self.value["input"].clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::FileData;
    use crate::types::Message;
    use crate::types::{Echo, Role, Tool, ToolResult};

    // ------------------------------------------------------------------------
    fn weather() -> Tool {
        Tool {
            name: "get_weather".into(),
            description: "The weather at a place.".into(),
            schema: json!({"type": "object", "properties": {"location": {"type": "string"}}}),
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn chat_body_offers_tools_and_sends_the_echo_and_its_results_first() {
        let turn = json!([
            {"type": "thinking", "thinking": "", "signature": "sig"},
            {"type": "tool_use", "id": "toolu_1", "name": "get_weather", "input": {"location": "Paris"}},
            {"type": "tool_use", "id": "toolu_2", "name": "get_weather", "input": {"location": "Rome"}},
        ]);
        let echo = Echo {
            provider: Provider::Anthropic,
            turn: turn.clone(),
        };
        let result = |call: &str, text: &str, failed| {
            Part::Result(ToolResult {
                call: call.into(),
                name: "get_weather".into(),
                text: text.into(),
                failed,
            })
        };
        let results = Message {
            role: Role::User,
            parts: vec![
                Part::Text("Thanks.".into()),
                result("toolu_1", "22 °C", false),
                result("toolu_2", "No such place", true),
            ],
        };
        let req = ChatRequest::new("claude-sonnet-5-5")
            .message(Message::user("Weather?"))
            .message(Message {
                role: Role::Assistant,
                parts: vec![Part::Echo(echo)],
            })
            .message(results)
            .tools(vec![weather()], ToolChoice::None);
        let body = chat_body(&req).unwrap();
        assert_eq!(
            body["messages"][1],
            json!({"role": "assistant", "content": turn})
        );
        assert_eq!(
            body["messages"][2]["content"],
            json!([
                {"type": "tool_result", "tool_use_id": "toolu_1", "content": "22 °C"},
                {"type": "tool_result", "tool_use_id": "toolu_2", "content": "No such place", "is_error": true},
                {"type": "text", "text": "Thanks."},
            ])
        );
        assert_eq!(
            body["tools"],
            json!([{"name": "get_weather", "description": "The weather at a place.",
                "input_schema": {"type": "object", "properties": {"location": {"type": "string"}}}}])
        );
        assert_eq!(body["tool_choice"], json!({"type": "none"}));
        let auto = chat_body(&req.tools(vec![weather()], ToolChoice::Auto)).unwrap();
        assert!(auto.get("tool_choice").is_none(), "auto is the default");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_gives_the_calls_and_echoes_the_blocks_whole() {
        let body = r#"event: message_start
data: {"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":40,"output_tokens":1}}}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"EqQB"}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}

event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Let me look."}}

event: content_block_stop
data: {"type":"content_block_stop","index":1}

event: content_block_start
data: {"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_01T1","name":"get_weather","input":{}}}

event: content_block_delta
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"location\":"}}

event: content_block_delta
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":" \"Paris\"}"}}

event: content_block_stop
data: {"type":"content_block_stop","index":2}

event: content_block_start
data: {"type":"content_block_start","index":3,"content_block":{"type":"tool_use","id":"toolu_01T2","name":"get_time","input":{}}}

event: content_block_stop
data: {"type":"content_block_stop","index":3}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":89}}

event: message_stop
data: {"type":"message_stop"}

"#;
        let mut deltas = Vec::new();
        let resp = read_stream(body.as_bytes(), &mut |d| deltas.push(d.to_string())).unwrap();
        assert_eq!(deltas, ["Let me look."]);
        assert_eq!(resp.stop, StopReason::ToolUse);
        assert_eq!(
            resp.calls,
            [
                ToolCall {
                    id: "toolu_01T1".into(),
                    name: "get_weather".into(),
                    arguments: json!({"location": "Paris"}),
                },
                ToolCall {
                    id: "toolu_01T2".into(),
                    name: "get_time".into(),
                    arguments: json!({}),
                },
            ]
        );
        let echo = resp.echo.unwrap();
        assert_eq!(echo.provider, Provider::Anthropic);
        assert_eq!(
            echo.turn,
            json!([
                {"type": "thinking", "thinking": "", "signature": "EqQB"},
                {"type": "text", "text": "Let me look."},
                {"type": "tool_use", "id": "toolu_01T1", "name": "get_weather", "input": {"location": "Paris"}},
                {"type": "tool_use", "id": "toolu_01T2", "name": "get_time", "input": {}},
            ])
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn chat_body_has_blocks_per_part() {
        let pdf = FileData {
            name: "a.pdf".into(),
            mime_type: "application/pdf".into(),
            data: b"%PDF".to_vec(),
        };
        let req = ChatRequest::new("claude-sonnet-5-5")
            .system("Be brief.")
            .message(Message::user("Compare.").with(Part::Inline(pdf)))
            .message(Message::assistant("Done."));
        assert_eq!(
            chat_body(&req).unwrap(),
            json!({
                "model": "claude-sonnet-5-5",
                "max_tokens": 8192,
                "system": "Be brief.",
                "stream": true,
                "messages": [
                    {"role": "user", "content": [
                        {"type": "text", "text": "Compare."},
                        {"type": "document", "title": "a.pdf", "source":
                            {"type": "base64", "media_type": "application/pdf", "data": "JVBERg=="}},
                    ]},
                    {"role": "assistant", "content": [{"type": "text", "text": "Done."}]},
                ],
            })
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_gives_deltas_and_final_counts() {
        let body = r#"event: message_start
data: {"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","model":"claude-haiku-4-5-20251001","content":[],"stop_reason":null,"usage":{"input_tokens":25,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}

event: ping
data: {"type":"ping"}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" you"}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":15}}

event: message_stop
data: {"type":"message_stop"}

"#;
        let mut deltas = Vec::new();
        let resp = read_stream(body.as_bytes(), &mut |d| deltas.push(d.to_string())).unwrap();
        assert_eq!(deltas, ["Hi", " you"]);
        assert_eq!(resp.text, "Hi you");
        assert_eq!(resp.model, "claude-haiku-4-5-20251001");
        assert_eq!(resp.stop, StopReason::End);
        assert_eq!((resp.usage.input, resp.usage.output), (25, 15));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_errors_and_cut_offs_fail() {
        let overloaded = "event: error\ndata: {\"type\":\"error\",\"error\":\
                          {\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        match read_stream(overloaded.as_bytes(), &mut |_| {}) {
            Err(Error::InvalidResponse { msg }) => assert_eq!(msg, "overloaded_error: Overloaded"),
            other => panic!("unexpected {other:?}"),
        }
        let cut = "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\
                   \"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}\n\n";
        assert!(matches!(
            read_stream(cut.as_bytes(), &mut |_| {}),
            Err(Error::InvalidResponse { .. })
        ));
        let broken = "event: message_start\ndata: {\"type\":\n\n";
        assert!(matches!(
            read_stream(broken.as_bytes(), &mut |_| {}),
            Err(Error::InvalidResponse { .. })
        ));
    }
}
