//! The `Client` of one AI account, and what every provider module sends its
//! requests through.
//!
//! Provider modules build a request, send it, and turn the answer into the
//! shared types. `Client` runs them under the caller's `Cancel`, and prices
//! and records every answer. HTTP failures become `Error::Http` here, whatever
//! the provider's error body looks like.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use av_http::{Method, Request, Response};
use av_utils::base64::to_base64;
use av_utils::cancel::Cancel;
use av_utils::error::{Error, Result};
use serde_json::Value;

use crate::types::{Auth, ChatRequest, ChatResponse, FileData, ModelInfo, Part, Provider, Role};
use crate::usage::{Ledger, Price, list_price, matches_id};
use crate::{anthropic, gemini, mistral, ollama, openai};

/// Limits each phase of a chat request, waiting for the first byte
/// included: reasoning models and a local model still loading take a
/// while. A stream that keeps coming never times out.
pub(crate) const CHAT_TIMEOUT: Duration = Duration::from_secs(600);

// ----------------------------------------------------------------------------
/// `$provider::$f(args…)` for the client's provider.
macro_rules! by_provider {
    ($provider:expr, $f:ident($($arg:expr),*)) => {
        match $provider {
            Provider::Anthropic => anthropic::$f($($arg),*),
            Provider::OpenAi => openai::$f($($arg),*),
            Provider::Mistral => mistral::$f($($arg),*),
            Provider::Gemini => gemini::$f($($arg),*),
            Provider::Ollama => ollama::$f($($arg),*),
        }
    };
}

// ----------------------------------------------------------------------------
/// One AI account: a provider, its key, and where its API lives. Cheap to
/// clone; clones share the ledger.
#[derive(Clone)]
pub struct Client {
    provider: Provider,
    api_key: Option<String>,
    base_url: String,
    ledger: Arc<Ledger>,
    context: Option<u32>,
}

impl Client {
    // ------------------------------------------------------------------------
    /// A client of `provider`'s own API. `api_key` may be `None` for a local
    /// Ollama only.
    pub fn new(provider: Provider, api_key: Option<String>) -> Self {
        Self {
            provider,
            api_key: api_key.filter(|key| !key.is_empty()),
            base_url: provider.spec().default_url.to_string(),
            ledger: Arc::new(Ledger::new()),
            context: None,
        }
    }

    // ------------------------------------------------------------------------
    /// Talk to another host, e.g. a remote Ollama (`http://host:11434`) or
    /// ollama.com (`https://ollama.com`).
    pub fn with_base_url(mut self, url: &str) -> Self {
        self.base_url = url.trim_end_matches('/').to_string();
        self
    }

    // ------------------------------------------------------------------------
    /// Record into `ledger`, e.g. one shared by every account.
    pub fn with_ledger(mut self, ledger: Arc<Ledger>) -> Self {
        self.ledger = ledger;
        self
    }

    // ------------------------------------------------------------------------
    /// Run the models with a context of `tokens`; `None`: the server's
    /// default. Ollama only (`num_ctx`): the cloud providers' windows are
    /// fixed. The client's and not a request's, as Ollama loads a model anew
    /// whenever the length changes.
    pub fn with_context(mut self, tokens: Option<u32>) -> Self {
        self.context = tokens;
        self
    }

    // ------------------------------------------------------------------------
    pub(crate) fn context(&self) -> Option<u32> {
        self.context
    }

    // ------------------------------------------------------------------------
    pub fn ledger(&self) -> &Arc<Ledger> {
        &self.ledger
    }

    // ------------------------------------------------------------------------
    /// The price of `model` for this account: free for a model on this
    /// computer, else the list price.
    pub fn price(&self, model: &str) -> Option<Price> {
        let local = self.provider == Provider::Ollama && is_loopback(&self.base_url);
        list_price(self.provider, model).or(local.then_some(Price::FREE))
    }

    // ------------------------------------------------------------------------
    /// Whether `model` is the one proposed of its provider
    /// (`ProviderSpec::proposed`), under its name or a dated version's.
    pub fn proposes(&self, model: &str) -> bool {
        let proposed = self.provider.spec().proposed;
        proposed.is_some_and(|id| matches_id(model, id))
    }

    // ------------------------------------------------------------------------
    /// The models this account can chat with.
    pub fn models(&self, cancel: &Cancel) -> Result<Vec<ModelInfo>> {
        by_provider!(self.provider, models(self, cancel))
    }

    // ------------------------------------------------------------------------
    /// Free the memory `model` takes on the server, before another model is
    /// loaded. Ollama only: the cloud providers' models aren't the user's to
    /// load.
    pub fn unload(&self, cancel: &Cancel, model: &str) -> Result<()> {
        match self.provider {
            Provider::Ollama => ollama::unload(self, cancel, model),
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------------------
    /// Whether `model` can call tools: Ollama's models tell (`capabilities`),
    /// the other providers' chat models all can.
    pub fn takes_tools(&self, cancel: &Cancel, model: &str) -> Result<bool> {
        match self.provider {
            Provider::Ollama => ollama::takes_tools(self, cancel, model),
            _ => Ok(true),
        }
    }

    // ------------------------------------------------------------------------
    /// Cancelling `cancel` stops the answer.
    pub fn chat_stream(
        &self,
        cancel: &Cancel,
        req: &ChatRequest,
        mut on_delta: impl FnMut(&str),
    ) -> Result<ChatResponse> {
        self.run_chat(cancel, req, &mut on_delta)
    }

    // ------------------------------------------------------------------------
    fn run_chat(
        &self,
        cancel: &Cancel,
        req: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatResponse> {
        self.check_request(req)?;
        let body = by_provider!(self.provider, chat_body(req))?;
        let mut resp = by_provider!(
            self.provider,
            chat(self, cancel, &req.model, body, on_delta)
        )?;
        if resp.model.is_empty() {
            resp.model = req.model.clone();
        }
        resp.cost = self
            .price(&req.model)
            .or_else(|| self.price(&resp.model))
            .map(|price| price.cost(&resp.usage));
        self.ledger
            .record(self.provider, &req.model, &resp.usage, resp.cost);
        log::debug!(
            "{} {}: {:?}, {:?}, cost {:?}",
            self.provider,
            resp.model,
            resp.stop,
            resp.usage,
            resp.cost
        );
        Ok(resp)
    }

    // ------------------------------------------------------------------------
    /// Files and results only in user turns; an echo alone in an assistant
    /// turn, and of this client's provider.
    fn check_request(&self, req: &ChatRequest) -> Result<()> {
        let refuse = |what: &str| {
            Err(Error::InvalidArgument {
                arg: what.to_string(),
            })
        };
        for message in &req.messages {
            for part in &message.parts {
                match (message.role, part) {
                    (_, Part::Text(_)) | (Role::User, Part::Inline(_) | Part::Result(_)) => {}
                    (Role::Assistant, Part::Echo(echo)) if echo.provider != self.provider => {
                        return refuse("another provider's answer");
                    }
                    (Role::Assistant, Part::Echo(_)) if message.parts.len() > 1 => {
                        return refuse("an answer with more parts");
                    }
                    (Role::Assistant, Part::Echo(_)) => {}
                    (Role::Assistant, Part::Inline(_)) => {
                        return refuse("a file in an assistant message");
                    }
                    (Role::Assistant, Part::Result(_)) => {
                        return refuse("a tool's result in an assistant message");
                    }
                    (Role::User, Part::Echo(_)) => return refuse("an answer in a user message"),
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    pub(crate) fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    // ------------------------------------------------------------------------
    /// `path` (with a leading `/`) under the base URL.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    // ------------------------------------------------------------------------
    /// A request to `target` -- a path under the base URL (`/models`), or a
    /// URL as it is (an upload's) -- under `cancel`, with the provider's
    /// headers and the key the way it takes one (`ProviderSpec`).
    pub(crate) fn request(
        &self,
        cancel: &Cancel,
        method: Method,
        target: &str,
    ) -> Request<'static> {
        let url = if target.starts_with('/') {
            self.url(target)
        } else {
            target.to_string()
        };
        let spec = self.provider.spec();
        let mut req = av_http::Client::shared().request(method, &url);
        for (name, value) in spec.headers {
            req = req.header(name, value);
        }
        req = req.cancel_with(cancel);
        match (self.api_key(), spec.auth) {
            (Some(key), Auth::Bearer) => req.bearer_auth(key),
            (Some(key), Auth::Header(name)) => req.header(name, key),
            (None, _) => req,
        }
    }
}

// ----------------------------------------------------------------------------
/// Send `req` and decode its JSON answer; a non-2xx status is `Error::Http`.
pub(crate) fn send_json(req: Request<'static>) -> Result<Value> {
    parse(open(req)?.bytes()?)
}

// ----------------------------------------------------------------------------
/// JSON a provider sent; `Error::InvalidResponse` if it isn't any.
pub(crate) fn parse(json: impl AsRef<[u8]>) -> Result<Value> {
    serde_json::from_slice(json.as_ref()).map_err(|err| Error::InvalidResponse {
        msg: err.to_string(),
    })
}

// ----------------------------------------------------------------------------
/// Send `req` and return the response to read (a stream, or headers); a
/// non-2xx status is `Error::Http` with the provider's reason
/// (`Request::send_logged`, which logs method, host and path only).
pub(crate) fn open(req: Request<'static>) -> Result<Response> {
    req.send_logged(reason)
}

// ----------------------------------------------------------------------------
/// The provider's error type or code and its message, from a failed
/// response's body (`error_parts`).
fn reason(body: &[u8]) -> Option<(String, String)> {
    error_parts(&serde_json::from_slice(body).ok()?)
}

// ----------------------------------------------------------------------------
/// An error object in a stream (a failure after the 2xx status):
/// `Error::InvalidResponse` with its type and message.
pub(crate) fn stream_error(json: &Value) -> Option<Error> {
    let (reason, msg) = error_parts(json)?;
    let msg = if reason.is_empty() {
        msg
    } else {
        format!("{reason}: {msg}")
    };
    Some(Error::InvalidResponse { msg })
}

// ----------------------------------------------------------------------------
/// The error type/code and the message of a provider's error body, if it is
/// one:
/// - Anthropic `{"type": "error", "error": {"type", "message"}}`
/// - OpenAI `{"error": {"message", "type", "code"}}`, or in a stream
///   `{"type": "error", "code", "message"}`
/// - Gemini `{"error": {"code", "message", "status"}}`
/// - Mistral `{"object": "error", "message", "type", "code"}`, or
///   `{"detail": …}`
/// - Ollama `{"error": "…"}`
fn error_parts(json: &Value) -> Option<(String, String)> {
    let error = &json["error"];
    if let Some(msg) = error.as_str() {
        return Some((String::new(), msg.to_string()));
    }
    if error.is_object() {
        let reason = first_str(&[&error["status"], &error["code"], &error["type"]]);
        return Some((reason, text(&error["message"])));
    }
    let is_error = json["type"] == "error" || json["object"] == "error";
    if is_error || !json["detail"].is_null() {
        // `type` is the kind of error, unless it only says "error".
        let kind = json["type"].as_str().filter(|kind| *kind != "error");
        let reason = kind.map_or_else(|| first_str(&[&json["code"]]), str::to_string);
        let msg = if json["message"].is_null() {
            text(&json["detail"])
        } else {
            text(&json["message"])
        };
        return Some((reason, msg));
    }
    None
}

// ----------------------------------------------------------------------------
/// The first non-empty string (numeric codes say less than the next field).
fn first_str(values: &[&Value]) -> String {
    values
        .iter()
        .filter_map(|v| v.as_str())
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .to_string()
}

// ----------------------------------------------------------------------------
/// A string as is, anything else (a validation error list) as JSON.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

// ----------------------------------------------------------------------------
/// The `av_utils` error a response's `Read` wrapped; any other is the line
/// reader's own, for an answer that isn't UTF-8.
pub(crate) fn io_error(err: io::Error) -> Error {
    if !err.get_ref().is_some_and(|inner| inner.is::<Error>()) {
        return Error::InvalidResponse {
            msg: err.to_string(),
        };
    }
    let inner = err.into_inner().expect("checked to wrap an error");
    *inner
        .downcast::<Error>()
        .expect("checked to be an av_utils error")
}

// ----------------------------------------------------------------------------
/// `data:<type>;base64,<data>`, for providers taking files as URLs.
pub(crate) fn data_url(file: &FileData) -> String {
    format!("data:{};base64,{}", file.mime_type, to_base64(&file.data))
}

// ----------------------------------------------------------------------------
/// A string field, empty if absent.
pub(crate) fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

// ----------------------------------------------------------------------------
/// A count: a number, or an int64 as a string (Google); 0 if absent.
pub(crate) fn count(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(0)
}

// ----------------------------------------------------------------------------
/// A token limit a provider reports; `None` if absent or 0 (unknown).
pub(crate) fn limit(value: &Value) -> Option<u64> {
    Some(count(value)).filter(|n| *n > 0)
}

// ----------------------------------------------------------------------------
/// `Error::InvalidResponse` for a stream that ended before its last event.
pub(crate) fn cut_short() -> Error {
    Error::InvalidResponse {
        msg: "the answer broke off".to_string(),
    }
}

// ----------------------------------------------------------------------------
/// Whether `url` points at this computer.
fn is_loopback(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split('/').next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    host.eq_ignore_ascii_case("localhost") || host == "::1" || host.starts_with("127.")
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    /// The request `provider`'s client makes for `target` (a path under the
    /// base URL, or an absolute URL): its method, URL and headers.
    fn built(provider: Provider, key: Option<&str>, target: &str) -> (Method, String, String) {
        let client =
            Client::new(provider, key.map(str::to_string)).with_base_url("https://api.test/v1");
        let req = client.request(&Cancel::new(), Method::Post, target);
        (
            req.method(),
            req.url().to_string(),
            req.headers().to_string(),
        )
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_echo_goes_alone_to_its_provider_and_results_come_from_the_user() {
        use crate::types::{Echo, Message, ToolResult};
        let client = Client::new(Provider::Anthropic, Some("k".into()));
        let echo = |provider| {
            Part::Echo(Echo {
                provider,
                turn: serde_json::json!([]),
            })
        };
        let result = Part::Result(ToolResult {
            call: "c".into(),
            name: "t".into(),
            text: String::new(),
            failed: false,
        });
        let checked = |role, parts: Vec<Part>| {
            let req = ChatRequest::new("m").message(Message { role, parts });
            client.check_request(&req).map_err(|e| e.to_string())
        };
        assert!(checked(Role::Assistant, vec![echo(Provider::Anthropic)]).is_ok());
        assert!(checked(Role::User, vec![result.clone(), Part::Text("t".into())]).is_ok());
        let refused = [
            (Role::Assistant, vec![echo(Provider::Gemini)]),
            (
                Role::Assistant,
                vec![echo(Provider::Anthropic), Part::Text("t".into())],
            ),
            (Role::User, vec![echo(Provider::Anthropic)]),
            (Role::Assistant, vec![result]),
        ];
        for (role, parts) in refused {
            assert!(checked(role, parts.clone()).is_err(), "{role:?} {parts:?}");
        }
    }

    // ------------------------------------------------------------------------
    /// What every provider sends, with and without a key: the golden table
    /// the one request builder must keep (`architecture.md#crates`).
    #[test]
    fn requests_of_every_provider() {
        let url = |path: &str| format!("https://api.test/v1{path}");
        let cases = [
            (
                Provider::Anthropic,
                Some("k"),
                "/messages",
                "anthropic-version: 2023-06-01\r\nx-api-key: k\r\n",
            ),
            (
                Provider::Anthropic,
                None,
                "/messages",
                "anthropic-version: 2023-06-01\r\n",
            ),
            (
                Provider::OpenAi,
                Some("k"),
                "/responses",
                "Authorization: Bearer k\r\n",
            ),
            (Provider::OpenAi, None, "/responses", ""),
            (
                Provider::Mistral,
                Some("k"),
                "/chat/completions",
                "Authorization: Bearer k\r\n",
            ),
            (Provider::Mistral, None, "/chat/completions", ""),
            (
                Provider::Gemini,
                Some("k"),
                "/models/m:generateContent",
                "x-goog-api-key: k\r\n",
            ),
            (Provider::Gemini, None, "/models/m:generateContent", ""),
            (
                Provider::Ollama,
                Some("k"),
                "/api/chat",
                "Authorization: Bearer k\r\n",
            ),
            (Provider::Ollama, None, "/api/chat", ""),
        ];
        for (provider, key, path, headers) in cases {
            let expected = (Method::Post, url(path), headers.to_string());
            assert_eq!(built(provider, key, path), expected, "{provider} {key:?}");
        }

        // Gemini's resumable upload goes to the URL its first answer named.
        let upload = "https://upload.test/upload/v1beta/files?upload_id=1";
        let expected = (
            Method::Post,
            upload.to_string(),
            "x-goog-api-key: k\r\n".to_string(),
        );
        assert_eq!(built(Provider::Gemini, Some("k"), upload), expected);
    }

    // ------------------------------------------------------------------------
    fn http_error(body: &str) -> (String, String) {
        reason(body.as_bytes()).expect("an error body")
    }

    // ------------------------------------------------------------------------
    #[test]
    fn error_bodies_of_every_provider() {
        let anthropic = r#"{"type":"error","error":{"type":"overloaded_error",
            "message":"Overloaded"},"request_id":"req_1"}"#;
        assert_eq!(
            http_error(anthropic),
            ("overloaded_error".into(), "Overloaded".into())
        );

        let openai = r#"{"error":{"message":"Incorrect API key provided.",
            "type":"invalid_request_error","param":null,"code":"invalid_api_key"}}"#;
        assert_eq!(http_error(openai).0, "invalid_api_key");
        let openai_no_code = r#"{"error":{"message":"No.","type":"invalid_request_error",
            "param":null,"code":null}}"#;
        assert_eq!(http_error(openai_no_code).0, "invalid_request_error");

        let gemini = r#"{"error":{"code":400,"message":"API key not valid.",
            "status":"INVALID_ARGUMENT"}}"#;
        assert_eq!(
            http_error(gemini),
            ("INVALID_ARGUMENT".into(), "API key not valid.".into())
        );

        let mistral = r#"{"object":"error","message":"Invalid model: x",
            "type":"invalid_model","param":null,"code":"1500"}"#;
        assert_eq!(
            http_error(mistral),
            ("invalid_model".into(), "Invalid model: x".into())
        );
        let mistral_detail = r#"{"detail":"Unauthorized"}"#;
        assert_eq!(
            http_error(mistral_detail),
            (String::new(), "Unauthorized".into())
        );

        let ollama = r#"{"error":"model \"x\" not found, try pulling it first"}"#;
        assert_eq!(
            http_error(ollama),
            (
                String::new(),
                "model \"x\" not found, try pulling it first".into()
            )
        );

        assert_eq!(
            reason(
                b" <html>Bad Gateway</html>
"
            ),
            None,
            "the body is the message"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stream_errors_carry_type_and_message() {
        let json = serde_json::json!({"type": "error", "error":
            {"type": "overloaded_error", "message": "Overloaded"}});
        match stream_error(&json) {
            Some(Error::InvalidResponse { msg }) => assert_eq!(msg, "overloaded_error: Overloaded"),
            other => panic!("unexpected {other:?}"),
        }
        let openai = serde_json::json!({"type": "error", "code": "server_error",
            "message": "Try again."});
        match stream_error(&openai) {
            Some(Error::InvalidResponse { msg }) => assert_eq!(msg, "server_error: Try again."),
            other => panic!("unexpected {other:?}"),
        }
        assert!(stream_error(&serde_json::json!({"type": "message_stop"})).is_none());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn loopback_hosts_are_local() {
        assert!(is_loopback("http://localhost:11434"));
        assert!(is_loopback("http://127.0.0.1:11434/"));
        assert!(is_loopback("http://[::1]:11434"));
        assert!(!is_loopback("https://ollama.com"));
        assert!(!is_loopback("http://192.168.1.5:11434"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn io_errors_give_back_the_wrapped_error() {
        let wrapped = io::Error::other(Error::Cancelled);
        assert!(matches!(io_error(wrapped), Error::Cancelled));
        let plain = io::Error::new(io::ErrorKind::InvalidData, "bad utf-8");
        assert!(matches!(io_error(plain), Error::InvalidResponse { .. }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_answer_that_isnt_json_is_an_invalid_response() {
        assert_eq!(parse(r#"{"a":1}"#).unwrap()["a"], 1);
        for broken in [&b"{\"a\":"[..], b"<html>", b"", b"\"\xff\""] {
            assert!(matches!(parse(broken), Err(Error::InvalidResponse { .. })));
        }
    }
}
