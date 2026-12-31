//! The protocol between host and page (`api.md#transport`,
//! `api.md#rules`): a JSON envelope per request, exactly
//! one reply to each, events pushed.

use std::sync::Arc;

use av_utils::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::{App, UiQueue};
use crate::commands;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// A request from the page: `{"id": 17, "cmd": "open_url", "args": {…}}`,
/// read before its command (`api.md#rules`).
#[derive(Deserialize)]
struct Envelope {
    id: u64,
    cmd: String,
    #[serde(default)]
    args: Value,
    /// The group of edits the page makes one step of (`saving.md#undo`).
    #[serde(default)]
    step: Option<String>,
}

// ----------------------------------------------------------------------------
/// A message of the typed protocol arrived from the page. One that isn't a
/// request can't be answered, and is only logged.
pub fn on_message(app: &mut App, text: &str) {
    let envelope = match serde_json::from_str::<Envelope>(text) {
        Ok(envelope) => envelope,
        Err(e) => return log::warn!("A message from the page isn't a request: {e}"),
    };
    let req = app
        .req(envelope.id)
        .in_group(envelope.step)
        .for_command(&envelope.cmd);
    commands::run(app, req, &envelope.cmd, envelope.args);
}

// ----------------------------------------------------------------------------
/// The answer to the page's request `id`, a must-answer token
/// (`api.md#rules`): `ok`, `err`, `fail`, `save_failed` and `answer`
/// consume it.
pub struct Req {
    id: u64,
    cmd: String,
    ui: Arc<UiQueue>,
    answered: bool,
    group: Option<String>,
}

impl Req {
    // ------------------------------------------------------------------------
    pub fn new(id: u64, ui: Arc<UiQueue>) -> Self {
        Self {
            id,
            cmd: String::new(),
            ui,
            answered: false,
            group: None,
        }
    }

    // ------------------------------------------------------------------------
    /// The request, `cmd` its command, which the log names where it fails.
    pub fn for_command(mut self, cmd: &str) -> Self {
        self.cmd = cmd.to_string();
        self
    }

    // ------------------------------------------------------------------------
    /// The request, its edit one step with the others of `group`
    /// (`saving.md#undo`).
    pub fn in_group(mut self, group: Option<String>) -> Self {
        self.group = group;
        self
    }

    // ------------------------------------------------------------------------
    /// The group of edits the request's is one step with, if the page named
    /// one.
    pub fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }

    // ------------------------------------------------------------------------
    /// Answer with `data`: `{"re": id, "ok": data}`.
    pub fn ok(mut self, data: impl Serialize) {
        match serde_json::to_value(data) {
            Ok(data) => self.send(json!({ "re": self.id, "ok": data })),
            Err(e) => self.send_error(&Error::from(e)),
        }
    }

    // ------------------------------------------------------------------------
    /// Answer with `error`: `{"re": id, "err": {"code", "text"}}`, the text
    /// naming the code (an expired sign-in's asking to reconnect); the error
    /// goes to the log.
    pub fn err(mut self, error: Error) {
        self.send_error(&error);
    }

    // ------------------------------------------------------------------------
    /// Answer with `error`, but with `text` to show instead of the code's:
    /// the host words what went wrong (e.g. "The key was rejected: ..."),
    /// the page still sees its code.
    pub fn fail(mut self, error: Error, text: Text) {
        let err = json!({ "code": error.code(), "text": text });
        let reply = json!({ "re": self.id, "err": err });
        self.send(reply);
    }

    // ------------------------------------------------------------------------
    /// Answer a save that failed with `text`, a sentence for the page
    /// ("Could not save the account."); the error is logged.
    pub fn save_failed(self, error: Error, text: Text) {
        log::warn!("{} ({}): {error}", text.key, self.cmd);
        self.fail(error, text);
    }

    // ------------------------------------------------------------------------
    /// Answer with `result`: its value (`ok`), or its error (`err`).
    pub fn answer<T: Serialize>(self, result: Result<T>) {
        match result {
            Ok(data) => self.ok(data),
            Err(error) => self.err(error),
        }
    }

    // ------------------------------------------------------------------------
    fn send_error(&mut self, error: &Error) {
        log::info!("Request {} ({}) failed: {error}", self.id, self.cmd);
        let reply = error_reply(self.id, error);
        self.send(reply);
    }

    // ------------------------------------------------------------------------
    fn send(&mut self, reply: Value) {
        self.answered = true;
        let text = reply.to_string();
        self.ui.send_to_ui(move |app| app.post_text(&text));
    }
}

impl Drop for Req {
    // ------------------------------------------------------------------------
    fn drop(&mut self) {
        if !self.answered {
            self.send_error(&Error::Cancelled);
        }
    }
}

// ----------------------------------------------------------------------------
fn error_reply(id: u64, error: &Error) -> Value {
    let mut text = Text::new("error.code").arg("code", error.code());
    match error {
        // The argument named, for the page that sent it (not shown).
        Error::InvalidArgument { arg } => text = text.arg("arg", arg.as_str()),
        // The one code the user acts on: the account signs in again.
        Error::Expired => text = Text::new("error.expired"),
        _ => {}
    }
    let err = json!({ "code": error.code(), "text": text });
    json!({ "re": id, "err": err })
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::UiTask;
    use crate::testing::{Harness, parse};

    // ------------------------------------------------------------------------
    fn error_code(reply: &Value, id: u64) -> &str {
        assert_eq!(reply["re"], id, "{reply}");
        reply["err"]["code"].as_str().unwrap()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn links_that_are_no_web_email_or_phone_links_are_refused() {
        let mut h = Harness::new("refused");
        let urls = [
            "file:///C:/Windows/notepad.exe",
            "javascript:alert(1)",
            "C:/Windows/notepad.exe",
            "notes/a.md",
        ];
        for (id, url) in (1..).zip(urls) {
            let request = json!({ "id": id, "cmd": "open_url", "args": { "url": url } });
            let replies = parse(&h.send(&request.to_string()));
            assert_eq!(replies.len(), 1, "{url}");
            assert_eq!(error_code(&replies[0], id), "invalid_argument", "{url}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_web_link_is_opened_after_the_handler_and_answered_once() {
        let mut h = Harness::new("web-link");
        let request =
            r#"{"id": 7, "cmd": "open_url", "args": {"url": "HTTPS://example.com/a?b=1"}}"#;
        h.app.on_web_message(request.to_string());
        // The shell runs as a dialog does, after the handler: nothing is
        // opened or answered yet.
        let Some(UiTask::Modal(open)) = h.ui.pop() else {
            panic!("expected the link to be opened outside the handler");
        };
        assert!(h.take().is_empty());
        // Dropped without running (the app closed), it still answers.
        drop(open);
        h.run_queue();
        let replies = parse(&h.take());
        assert_eq!(error_code(&replies[0], 7), "cancelled");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_page_s_own_error_is_logged_and_answered() {
        let mut h = Harness::new("page-error");
        let args = json!({ "message": "x is undefined", "at": "at f (about:blank:9:3)" });
        let request = json!({ "id": 4, "cmd": "page_error", "args": args });
        assert_eq!(
            parse(&h.send(&request.to_string())),
            [json!({ "re": 4, "ok": null })]
        );
        let request = json!({ "id": 5, "cmd": "page_error", "args": { "message": "y" } });
        assert_eq!(
            parse(&h.send(&request.to_string())),
            [json!({ "re": 5, "ok": null })]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_request_that_does_not_decode_is_answered_as_a_bad_request() {
        let mut h = Harness::new("bad-request");
        let requests = [
            (2, r#"{"id": 2, "cmd": "no_such_command"}"#),
            (3, r#"{"id": 3, "cmd": "open_url", "args": {}}"#),
            (4, r#"{"id": 4, "cmd": "open_url"}"#),
            (5, r#"{"id": 5, "cmd": "open_url", "args": {"url": 5}}"#),
        ];
        for (id, request) in requests {
            let replies = parse(&h.send(request));
            assert_eq!(replies.len(), 1, "{request}");
            assert_eq!(error_code(&replies[0], id), "bad_request", "{request}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_message_without_an_id_is_not_answered() {
        let mut h = Harness::new("no-id");
        for message in [
            r#"{"cmd": "open_url"}"#,
            r#"{"id": "x", "cmd": "open_url"}"#,
            "{oops",
        ] {
            assert!(h.send(message).is_empty(), "{message}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_req_answers_once_and_cancelled_when_dropped_anywhere() {
        let mut h = Harness::new("req");
        h.app.req(1).ok(json!({ "a": 1 }));
        h.app.req(2).answer(Ok(()));
        let req = h.app.req(3);
        std::thread::spawn(move || drop(req)).join().unwrap();
        h.run_queue();
        let replies = parse(&h.take());
        assert_eq!(replies[0], json!({ "re": 1, "ok": { "a": 1 } }));
        assert_eq!(replies[1], json!({ "re": 2, "ok": null }));
        assert_eq!(error_code(&replies[2], 3), "cancelled");
        assert_eq!(replies.len(), 3);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_reply_follows_the_events_of_its_handler() {
        let mut h = Harness::new("order");
        let req = h.app.req(1);
        req.ok("done");
        h.app.post_event("entity", json!({ "id": "x" }));
        h.run_queue();
        let sent = parse(&h.take());
        assert_eq!(sent[0], json!({ "ev": "entity", "data": { "id": "x" } }));
        assert_eq!(sent[1], json!({ "re": 1, "ok": "done" }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_expired_sign_in_asks_to_reconnect() {
        let reply = error_reply(1, &Error::Expired);
        assert_eq!(error_code(&reply, 1), "expired");
        assert_eq!(reply["err"]["text"]["key"], "error.expired");
        let other = error_reply(2, &Error::Timeout);
        assert_eq!(other["err"]["text"]["key"], "error.code");
    }
}
