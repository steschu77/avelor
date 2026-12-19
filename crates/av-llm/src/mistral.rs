//! Mistral: Chat Completions and Models (docs.mistral.ai/api).

use std::io::Read;

use av_http::Method;
use av_utils::cancel::Cancel;
use av_utils::error::Result;
use serde_json::Value;
use serde_json::json;

use crate::client::data_url;
use crate::client::{CHAT_TIMEOUT, cut_short, open, stream_error};
use crate::client::{Client, count, limit, parse, send_json, string};
use crate::stream::read_sse;
use crate::types::ModelInfo;
use crate::types::{ChatRequest, ChatResponse, Part, Role, StopReason};
use crate::types::{Provider, ToolCall, ToolChoice};
use crate::usage::Usage;

// ----------------------------------------------------------------------------
/// The chat models (aliases like `mistral-large-latest` included), newest
/// first.
pub(crate) fn models(client: &Client, cancel: &Cancel) -> Result<Vec<ModelInfo>> {
    let list: Value = send_json(client.request(cancel, Method::Get, "/models"))?;
    let mut models: Vec<_> = list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| model["capabilities"]["completion_chat"] == true)
        .map(|model| {
            let id = string(&model["id"]);
            let info = ModelInfo {
                name: id.clone(),
                id,
                context_window: limit(&model["max_context_length"]),
                max_output: None,
            };
            (count(&model["created"]), info)
        })
        .collect();
    models.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(models.into_iter().map(|(_, info)| info).collect())
}

// ----------------------------------------------------------------------------
pub(crate) fn chat_body(req: &ChatRequest) -> Result<Value> {
    let mut messages = Vec::new();
    if let Some(system) = &req.system {
        messages.push(json!({"role": "system", "content": system}));
    }
    for message in &req.messages {
        match (message.role, message.parts.as_slice()) {
            (Role::Assistant, [Part::Echo(echo)]) => messages.push(echo.turn.clone()),
            // Text only (checked by the client).
            (Role::Assistant, parts) => {
                let text: String = parts
                    .iter()
                    .filter_map(|part| match part {
                        Part::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .collect();
                messages.push(json!({"role": "assistant", "content": text}));
            }
            (Role::User, parts) => {
                for part in parts {
                    if let Part::Result(result) = part {
                        messages.push(json!({
                            "role": "tool", "name": result.name, "content": result.text,
                            "tool_call_id": result.call,
                        }));
                    }
                }
                let content = parts.iter().filter_map(content_chunk).collect::<Vec<_>>();
                if !content.is_empty() {
                    messages.push(json!({"role": "user", "content": content}));
                }
            }
        }
    }
    let mut body = json!({"model": req.model, "messages": messages});
    if !req.tools.is_empty() {
        let tools = req.tools.iter().map(|tool| {
            json!({"type": "function", "function": {
                "name": tool.name, "description": tool.description, "parameters": tool.schema,
            }})
        });
        body["tools"] = json!(tools.collect::<Vec<_>>());
        if req.tool_choice == ToolChoice::None {
            body["tool_choice"] = json!("none");
        }
    }
    body["stream"] = json!(true);
    Ok(body)
}

// ----------------------------------------------------------------------------
/// Images as `image_url`, documents as `document_url`: data URLs inline.
/// Results and echoes are messages of their own.
fn content_chunk(part: &Part) -> Option<Value> {
    let chunk = match part {
        Part::Echo(_) | Part::Result(_) => return None,
        Part::Text(text) => json!({"type": "text", "text": text}),
        Part::Inline(file) if file.is_image() => {
            json!({"type": "image_url", "image_url": data_url(file)})
        }
        Part::Inline(file) => json!({
            "type": "document_url", "document_url": data_url(file), "document_name": file.name,
        }),
    };
    Some(chunk)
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
        .request(cancel, Method::Post, "/chat/completions")
        .timeout(CHAT_TIMEOUT)
        .json(&body)?;
    read_stream(open(req)?, on_delta)
}

// ----------------------------------------------------------------------------
/// A message's content: a string, or chunks of which the text ones count
/// (reasoning models add `thinking` chunks).
fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(chunks) => chunks
            .iter()
            .filter(|chunk| chunk["type"] == "text")
            .filter_map(|chunk| chunk["text"].as_str())
            .collect(),
        _ => String::new(),
    }
}

// ----------------------------------------------------------------------------
fn stop_reason(reason: &str) -> StopReason {
    match reason {
        "stop" => StopReason::End,
        "tool_calls" => StopReason::ToolUse,
        "length" | "model_length" => StopReason::MaxTokens,
        other => StopReason::Other(other.to_string()),
    }
}

// ----------------------------------------------------------------------------
/// Cached tokens, where reported, are part of `prompt_tokens`.
fn usage(usage: &Value) -> Usage {
    let cached = count(&usage["prompt_tokens_details"]["cached_tokens"]);
    Usage {
        input: count(&usage["prompt_tokens"]).saturating_sub(cached),
        output: count(&usage["completion_tokens"]),
        cache_read: cached,
        cache_write: 0,
        reasoning: 0,
    }
}

// ----------------------------------------------------------------------------
/// Chunks with content deltas; the last one has the finish reason and the
/// usage; `[DONE]` ends the stream. A call comes as pieces under its
/// `index`, its arguments a JSON string in parts.
fn read_stream(body: impl Read, on_delta: &mut dyn FnMut(&str)) -> Result<ChatResponse> {
    let mut resp = ChatResponse::empty();
    let mut calls: Vec<Value> = Vec::new();
    let mut finished = false;
    read_sse(body, |_, data| {
        if data == "[DONE]" {
            return Ok(());
        }
        let chunk = parse(data)?;
        if let Some(err) = stream_error(&chunk) {
            return Err(err);
        }
        if resp.model.is_empty() {
            resp.model = string(&chunk["model"]);
        }
        let choice = &chunk["choices"][0];
        let text = content_text(&choice["delta"]["content"]);
        if !text.is_empty() {
            resp.text.push_str(&text);
            on_delta(&text);
        }
        let pieces = choice["delta"]["tool_calls"]
            .as_array()
            .into_iter()
            .flatten();
        for (n, piece) in pieces.enumerate() {
            let index = piece["index"].as_u64().map_or(n, |i| i as usize);
            if calls.len() <= index {
                calls.resize(index + 1, json!({"type": "function", "function": {}}));
            }
            add_piece(&mut calls[index], piece);
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            resp.stop = stop_reason(reason);
            finished = true;
        }
        if chunk["usage"].is_object() {
            resp.usage = usage(&chunk["usage"]);
        }
        Ok(())
    })?;
    if !finished {
        return Err(cut_short());
    }
    let parsed = calls.iter().map(tool_call).collect::<Result<Vec<_>>>()?;
    let turn = json!({"role": "assistant", "content": resp.text, "tool_calls": calls});
    resp.called(Provider::Mistral, parsed, turn);
    Ok(resp)
}

// ----------------------------------------------------------------------------
/// `piece` of a streamed call added to `call`: its id and name as they
/// come, its arguments appended (or whole, as an object).
fn add_piece(call: &mut Value, piece: &Value) {
    for field in ["id", "type"] {
        if piece[field].is_string() {
            call[field] = piece[field].clone();
        }
    }
    let function = &piece["function"];
    if function["name"].is_string() {
        call["function"]["name"] = function["name"].clone();
    }
    match &function["arguments"] {
        Value::String(more) => {
            let had = call["function"]["arguments"].as_str().unwrap_or_default();
            call["function"]["arguments"] = json!(format!("{had}{more}"));
        }
        Value::Object(_) => {
            call["function"]["arguments"] = json!(function["arguments"].to_string())
        }
        _ => {}
    }
}

// ----------------------------------------------------------------------------
fn tool_call(call: &Value) -> Result<ToolCall> {
    let arguments = call["function"]["arguments"].as_str().unwrap_or_default();
    Ok(ToolCall {
        id: string(&call["id"]),
        name: string(&call["function"]["name"]),
        arguments: if arguments.trim().is_empty() {
            json!({})
        } else {
            parse(arguments)?
        },
    })
}

#[cfg(test)]
mod tests {
    use av_utils::error::Error;

    use super::*;
    use crate::types::FileData;
    use crate::types::Message;
    use crate::types::{Echo, Tool, ToolResult};

    // ------------------------------------------------------------------------
    #[test]
    fn chat_body_offers_tools_and_sends_the_echo_and_its_results() {
        let turn = json!({"role": "assistant", "content": "", "tool_calls": [
            {"id": "D681PevKs", "type": "function",
             "function": {"name": "retrieve_payment_status", "arguments": "{\"transaction_id\": \"T1001\"}"}},
        ]});
        let echo = Echo {
            provider: Provider::Mistral,
            turn: turn.clone(),
        };
        let result = ToolResult {
            call: "D681PevKs".into(),
            name: "retrieve_payment_status".into(),
            text: "Paid".into(),
            failed: false,
        };
        let tool = Tool {
            name: "retrieve_payment_status".into(),
            description: "A payment's status.".into(),
            schema: json!({"type": "object"}),
        };
        let req = ChatRequest::new("mistral-large-latest")
            .message(Message::user("Paid?"))
            .message(Message {
                role: Role::Assistant,
                parts: vec![Part::Echo(echo)],
            })
            .message(Message {
                role: Role::User,
                parts: vec![Part::Result(result)],
            })
            .tools(vec![tool], ToolChoice::None);
        let body = chat_body(&req).unwrap();
        assert_eq!(
            body["messages"],
            json!([
                {"role": "user", "content": [{"type": "text", "text": "Paid?"}]},
                turn,
                {"role": "tool", "name": "retrieve_payment_status", "content": "Paid",
                 "tool_call_id": "D681PevKs"},
            ])
        );
        assert_eq!(
            body["tools"],
            json!([{"type": "function", "function": {"name": "retrieve_payment_status",
                "description": "A payment's status.", "parameters": {"type": "object"}}}])
        );
        assert_eq!(body["tool_choice"], "none");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_joins_a_calls_pieces_by_its_index() {
        let body = r#"data: {"model":"mistral-large-latest","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}

data: {"choices":[{"index":0,"delta":{"tool_calls":[{"id":"D681PevKs","index":0,"type":"function","function":{"name":"retrieve_payment_status","arguments":""}}]},"finish_reason":null}]}

data: {"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"transaction_id\": "}}]},"finish_reason":null}]}

data: {"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"T1001\"}"}},{"id":"x2Fz9QwLp","index":1,"type":"function","function":{"name":"retrieve_payment_date","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":90,"completion_tokens":30}}

data: [DONE]

"#;
        let resp = read_stream(body.as_bytes(), &mut |_| {}).unwrap();
        assert_eq!(resp.stop, StopReason::ToolUse);
        assert_eq!(
            resp.calls,
            [
                ToolCall {
                    id: "D681PevKs".into(),
                    name: "retrieve_payment_status".into(),
                    arguments: json!({"transaction_id": "T1001"}),
                },
                ToolCall {
                    id: "x2Fz9QwLp".into(),
                    name: "retrieve_payment_date".into(),
                    arguments: json!({}),
                },
            ]
        );
        assert_eq!(
            resp.echo.unwrap().turn["tool_calls"][0],
            json!({"id": "D681PevKs", "type": "function", "function": {
                "name": "retrieve_payment_status", "arguments": "{\"transaction_id\": \"T1001\"}"}})
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn chat_body_has_system_message_and_url_chunks() {
        let image = FileData {
            name: "b.png".into(),
            mime_type: "image/png".into(),
            data: vec![1, 2, 3],
        };
        let req = ChatRequest::new("mistral-medium-latest")
            .system("Be brief.")
            .message(Message::user("Look.").with(Part::Inline(image)));
        assert_eq!(
            chat_body(&req).unwrap(),
            json!({
                "model": "mistral-medium-latest",
                "stream": true,
                "messages": [
                    {"role": "system", "content": "Be brief."},
                    {"role": "user", "content": [
                        {"type": "text", "text": "Look."},
                        {"type": "image_url", "image_url": "data:image/png;base64,AQID"},
                    ]},
                ],
            })
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_gives_deltas_and_usage_of_the_last_chunk() {
        let body = r#"data: {"id":"c1","object":"chat.completion.chunk","model":"mistral-small-latest","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}

data: {"id":"c1","object":"chat.completion.chunk","model":"mistral-small-latest","choices":[{"index":0,"delta":{"content":"Bon"},"finish_reason":null}]}

data: {"id":"c1","object":"chat.completion.chunk","model":"mistral-small-latest","choices":[{"index":0,"delta":{"content":"jour"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"total_tokens":8,"completion_tokens":3}}

data: [DONE]

"#;
        let mut deltas = Vec::new();
        let resp = read_stream(body.as_bytes(), &mut |d| deltas.push(d.to_string())).unwrap();
        assert_eq!(deltas, ["Bon", "jour"]);
        assert_eq!(resp.text, "Bonjour");
        assert_eq!(resp.model, "mistral-small-latest");
        assert_eq!(resp.stop, StopReason::End);
        assert_eq!((resp.usage.input, resp.usage.output), (5, 3));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_calls_broken_arguments_are_an_invalid_response() {
        let call = json!({ "id": "a", "function": { "name": "f", "arguments": "{\"q\":" } });
        assert!(matches!(
            tool_call(&call),
            Err(Error::InvalidResponse { .. })
        ));
    }
}
