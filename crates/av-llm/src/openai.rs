//! OpenAI: the Responses API and Models
//! (developers.openai.com/api/docs). Nothing is stored at OpenAI
//! (`store: false`); the conversation is sent in full every turn, as with
//! every other provider.

use std::io::Read;

use av_http::Method;
use av_utils::cancel::Cancel;
use av_utils::error::Result;
use serde_json::Value;
use serde_json::json;

use crate::client::data_url;
use crate::client::{CHAT_TIMEOUT, cut_short, open, stream_error};
use crate::client::{Client, count, send_json, string};
use crate::stream::read_sse;
use crate::types::ModelInfo;
use crate::types::{ChatRequest, ChatResponse, Part, Role, StopReason};
use crate::types::{Provider, ToolCall, ToolChoice};
use crate::usage::Usage;

// ----------------------------------------------------------------------------
/// Every model of the account (the API doesn't tell which ones chat),
/// newest first.
pub(crate) fn models(client: &Client, cancel: &Cancel) -> Result<Vec<ModelInfo>> {
    let list: Value = send_json(client.request(cancel, Method::Get, "/models"))?;
    let mut models: Vec<_> = list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|model| {
            let id = string(&model["id"]);
            let info = ModelInfo {
                name: id.clone(),
                id,
                context_window: None,
                max_output: None,
            };
            (count(&model["created"]), info)
        })
        .collect();
    models.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(models.into_iter().map(|(_, info)| info).collect())
}

// ----------------------------------------------------------------------------
/// An echo is the answer's output items as they came (reasoning, message,
/// calls), a result an item of its own before its message's text.
pub(crate) fn chat_body(req: &ChatRequest) -> Result<Value> {
    let mut input = Vec::new();
    for message in &req.messages {
        match (message.role, message.parts.as_slice()) {
            (Role::Assistant, [Part::Echo(echo)]) => {
                input.extend(echo.turn.as_array().into_iter().flatten().cloned());
            }
            // Text only (checked by the client).
            (Role::Assistant, parts) => {
                let text: String = parts.iter().filter_map(text_of).collect();
                input.push(json!({"role": "assistant", "content": text}));
            }
            (Role::User, parts) => {
                for part in parts {
                    if let Part::Result(result) = part {
                        input.push(json!({
                            "type": "function_call_output", "call_id": result.call, "output": result.text,
                        }));
                    }
                }
                let content: Vec<Value> = parts.iter().filter_map(input_part).collect();
                if !content.is_empty() {
                    input.push(json!({"role": "user", "content": content}));
                }
            }
        }
    }
    let mut body = json!({"model": req.model, "input": input, "store": false});
    if let Some(system) = &req.system {
        body["instructions"] = json!(system);
    }
    if !req.tools.is_empty() {
        // Left out, `strict` is made true where the schema allows.
        let tools = req.tools.iter().map(|tool| {
            json!({
                "type": "function", "name": tool.name, "description": tool.description,
                "parameters": tool.schema, "strict": false,
            })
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
fn text_of(part: &Part) -> Option<&str> {
    match part {
        Part::Text(text) => Some(text),
        _ => None,
    }
}

// ----------------------------------------------------------------------------
/// A user message's content; results and echoes are items of their own.
fn input_part(part: &Part) -> Option<Value> {
    let part = match part {
        Part::Text(text) => json!({"type": "input_text", "text": text}),
        Part::Inline(file) if file.is_image() => {
            json!({"type": "input_image", "image_url": data_url(file), "detail": "auto"})
        }
        Part::Inline(file) => {
            json!({"type": "input_file", "filename": file.name, "file_data": data_url(file)})
        }
        Part::Echo(_) | Part::Result(_) => return None,
    };
    Some(part)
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
        .request(cancel, Method::Post, "/responses")
        .timeout(CHAT_TIMEOUT)
        .json(&body)?;
    read_stream(open(req)?, on_delta)
}

// ----------------------------------------------------------------------------
/// A response object: its message text (reasoning items left out), why it
/// stopped, and its usage.
fn parse_response(resp: &Value) -> Result<ChatResponse> {
    if resp["status"] == "failed" {
        return Err(stream_error(resp).unwrap_or_else(cut_short));
    }
    let mut text = String::new();
    let mut refused = false;
    let messages = resp["output"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "message");
    for content in messages.flat_map(|m| m["content"].as_array().into_iter().flatten()) {
        match content["type"].as_str().unwrap_or_default() {
            "output_text" => text.push_str(content["text"].as_str().unwrap_or_default()),
            "refusal" => {
                text.push_str(content["refusal"].as_str().unwrap_or_default());
                refused = true;
            }
            _ => {}
        }
    }
    let stop = match resp["status"].as_str().unwrap_or_default() {
        _ if refused => StopReason::Refused,
        "completed" => StopReason::End,
        "incomplete" => match resp["incomplete_details"]["reason"].as_str() {
            Some("max_output_tokens") => StopReason::MaxTokens,
            Some("content_filter") => StopReason::Refused,
            other => StopReason::Other(other.unwrap_or("incomplete").to_string()),
        },
        other => StopReason::Other(other.to_string()),
    };
    Ok(ChatResponse {
        text,
        model: string(&resp["model"]),
        stop,
        usage: usage(&resp["usage"]),
        ..ChatResponse::empty()
    })
}

// ----------------------------------------------------------------------------
/// The function calls among an answer's output `items`.
fn calls(items: &[Value]) -> Result<Vec<ToolCall>> {
    let calls = items.iter().filter(|item| item["type"] == "function_call");
    calls
        .map(|item| {
            let arguments = item["arguments"].as_str().unwrap_or_default();
            Ok(ToolCall {
                id: string(&item["call_id"]),
                name: string(&item["name"]),
                arguments: if arguments.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(arguments)?
                },
            })
        })
        .collect()
}

// ----------------------------------------------------------------------------
/// Cached tokens are part of `input_tokens`, reasoning of `output_tokens`.
fn usage(usage: &Value) -> Usage {
    let cached = count(&usage["input_tokens_details"]["cached_tokens"]);
    Usage {
        input: count(&usage["input_tokens"]).saturating_sub(cached),
        output: count(&usage["output_tokens"]),
        cache_read: cached,
        cache_write: 0,
        reasoning: count(&usage["output_tokens_details"]["reasoning_tokens"]),
    }
}

// ----------------------------------------------------------------------------
/// Text deltas as they come; the final `response.completed` (or
/// `.incomplete`) event carries the whole response. The output items are
/// taken from their `response.output_item.done`, where a reasoning item's
/// encrypted content is complete.
fn read_stream(body: impl Read, on_delta: &mut dyn FnMut(&str)) -> Result<ChatResponse> {
    let mut last = None;
    let mut items = Vec::new();
    read_sse(body, |_, data| {
        if data == "[DONE]" {
            return Ok(());
        }
        let event: Value = serde_json::from_str(data)?;
        match event["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" | "response.refusal.delta" => {
                let delta = event["delta"].as_str().unwrap_or_default();
                if !delta.is_empty() {
                    on_delta(delta);
                }
            }
            "response.output_item.done" => items.push(event["item"].clone()),
            "response.completed" | "response.incomplete" => {
                last = Some(parse_response(&event["response"])?);
                if items.is_empty() {
                    items = (event["response"]["output"].as_array().cloned()).unwrap_or_default();
                }
            }
            "response.failed" => {
                return Err(stream_error(&event["response"]).unwrap_or_else(cut_short));
            }
            "error" => return Err(stream_error(&event).unwrap_or_else(cut_short)),
            _ => {}
        }
        Ok(())
    })?;
    let mut resp = last.ok_or_else(cut_short)?;
    resp.called(Provider::OpenAi, calls(&items)?, json!(items));
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::FileData;
    use crate::types::Message;
    use crate::types::{Echo, Tool, ToolResult};
    use av_utils::error::Error;

    // ------------------------------------------------------------------------
    #[test]
    fn chat_body_offers_tools_and_sends_the_echo_and_its_results() {
        let turn = json!([
            {"type": "reasoning", "id": "rs_1", "encrypted_content": "gAAA", "summary": []},
            {"type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "get_weather",
             "arguments": "{\"location\":\"Paris\"}"},
        ]);
        let echo = Echo {
            provider: Provider::OpenAi,
            turn: turn.clone(),
        };
        let result = ToolResult {
            call: "call_1".into(),
            name: "get_weather".into(),
            text: "22 °C".into(),
            failed: false,
        };
        let tool = Tool {
            name: "get_weather".into(),
            description: "The weather at a place.".into(),
            schema: json!({"type": "object"}),
        };
        let req = ChatRequest::new("gpt-6.2-sol")
            .message(Message::user("Weather?"))
            .message(Message {
                role: Role::Assistant,
                parts: vec![Part::Echo(echo)],
            })
            .message(Message {
                role: Role::User,
                parts: vec![Part::Result(result), Part::Text("Thanks.".into())],
            })
            .tools(vec![tool], ToolChoice::None);
        let body = chat_body(&req).unwrap();
        assert_eq!(
            body["input"],
            json!([
                {"role": "user", "content": [{"type": "input_text", "text": "Weather?"}]},
                turn[0],
                turn[1],
                {"type": "function_call_output", "call_id": "call_1", "output": "22 °C"},
                {"role": "user", "content": [{"type": "input_text", "text": "Thanks."}]},
            ])
        );
        assert_eq!(
            body["tools"],
            json!([{"type": "function", "name": "get_weather", "description": "The weather at a place.",
                "parameters": {"type": "object"}, "strict": false}])
        );
        assert_eq!(body["tool_choice"], "none");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_gives_the_calls_and_echoes_the_items_done() {
        let body = r#"data: {"type":"response.output_item.added","output_index":0,"item":{"type":"reasoning","id":"rs_1","summary":[]}}

data: {"type":"response.output_item.done","output_index":0,"item":{"type":"reasoning","id":"rs_1","encrypted_content":"gAAA","summary":[]}}

data: {"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"get_weather","arguments":""}}

data: {"type":"response.function_call_arguments.delta","item_id":"fc_1","output_index":1,"delta":"{\"location\":"}

data: {"type":"response.function_call_arguments.delta","item_id":"fc_1","output_index":1,"delta":"\"Paris\"}"}

data: {"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"get_weather","arguments":"{\"location\":\"Paris\"}"}}

data: {"type":"response.completed","response":{"status":"completed","model":"gpt-6.2-sol","output":[{"type":"reasoning","id":"rs_1","summary":[]},{"type":"function_call","id":"fc_1","call_id":"call_1","name":"get_weather","arguments":"{\"location\":\"Paris\"}"}],"usage":{"input_tokens":30,"output_tokens":12}}}

"#;
        let resp = read_stream(body.as_bytes(), &mut |_| {}).unwrap();
        assert_eq!(resp.stop, StopReason::ToolUse);
        assert_eq!(
            resp.calls,
            [ToolCall {
                id: "call_1".into(),
                name: "get_weather".into(),
                arguments: json!({"location": "Paris"}),
            }]
        );
        let echo = resp.echo.unwrap();
        assert_eq!(
            echo.turn[0]["encrypted_content"], "gAAA",
            "from the item done"
        );
        assert_eq!(echo.turn.as_array().unwrap().len(), 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn chat_body_has_input_items() {
        let image = FileData {
            name: "a.png".into(),
            mime_type: "image/png".into(),
            data: vec![1, 2, 3],
        };
        let req = ChatRequest::new("gpt-6-sol")
            .system("Be brief.")
            .message(Message::user("Hi").with(Part::Inline(image)))
            .message(Message::assistant("Hello."))
            .message(Message::user("And this?"));
        assert_eq!(
            chat_body(&req).unwrap(),
            json!({
                "model": "gpt-6-sol",
                "store": false,
                "instructions": "Be brief.",
                "stream": true,
                "input": [
                    {"role": "user", "content": [
                        {"type": "input_text", "text": "Hi"},
                        {"type": "input_image", "image_url": "data:image/png;base64,AQID",
                            "detail": "auto"},
                    ]},
                    {"role": "assistant", "content": "Hello."},
                    {"role": "user", "content": [
                        {"type": "input_text", "text": "And this?"},
                    ]},
                ],
            })
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn response_gives_text_stop_and_normalized_usage() {
        let resp = json!({
            "id": "resp_1", "object": "response", "status": "incomplete",
            "incomplete_details": {"reason": "max_output_tokens"},
            "model": "gpt-6-sol-2026-07-01",
            "output": [
                {"type": "reasoning", "id": "rs_1", "summary": []},
                {"type": "message", "role": "assistant", "content": [
                    {"type": "output_text", "text": "Part", "annotations": []},
                ]},
            ],
            "usage": {"input_tokens": 1000, "input_tokens_details": {"cached_tokens": 800},
                "output_tokens": 300, "output_tokens_details": {"reasoning_tokens": 250},
                "total_tokens": 1300},
        });
        let resp = parse_response(&resp).unwrap();
        assert_eq!(resp.text, "Part");
        assert_eq!(resp.model, "gpt-6-sol-2026-07-01");
        assert_eq!(resp.stop, StopReason::MaxTokens);
        assert_eq!(
            resp.usage,
            Usage {
                input: 200,
                output: 300,
                cache_read: 800,
                cache_write: 0,
                reasoning: 250
            }
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_gives_deltas_and_the_completed_response() {
        let body = r#"event: response.created
data: {"type":"response.created","sequence_number":0,"response":{"id":"resp_1","status":"in_progress","output":[]}}

event: response.output_text.delta
data: {"type":"response.output_text.delta","sequence_number":4,"item_id":"msg_1","output_index":0,"content_index":0,"delta":"Hi"}

event: response.output_text.delta
data: {"type":"response.output_text.delta","sequence_number":5,"item_id":"msg_1","output_index":0,"content_index":0,"delta":" there"}

event: response.completed
data: {"type":"response.completed","sequence_number":9,"response":{"id":"resp_1","status":"completed","model":"gpt-6-luna","output":[{"type":"message","content":[{"type":"output_text","text":"Hi there"}]}],"usage":{"input_tokens":9,"output_tokens":2}}}

"#;
        let mut deltas = Vec::new();
        let resp = read_stream(body.as_bytes(), &mut |d| deltas.push(d.to_string())).unwrap();
        assert_eq!(deltas, ["Hi", " there"]);
        assert_eq!(resp.text, "Hi there");
        assert_eq!(resp.stop, StopReason::End);
        assert_eq!((resp.usage.input, resp.usage.output), (9, 2));

        let failed = "data: {\"type\":\"response.failed\",\"response\":{\"status\":\"failed\",\
                      \"error\":{\"code\":\"server_error\",\"message\":\"Oops.\"}}}\n\n";
        match read_stream(failed.as_bytes(), &mut |_| {}) {
            Err(Error::InvalidResponse { msg }) => assert_eq!(msg, "server_error: Oops."),
            other => panic!("unexpected {other:?}"),
        }
    }
}
