//! A run (assistant.md#tools): one turn's model calls and tool calls, plain data
//! changed only by `advance`, which the host feeds the events and whose
//! actions it carries out: a pure core, tested without a model.

use av_llm::{
    ChatRequest, ChatResponse, Message, Part, Role, StopReason, ToolCall, ToolChoice, ToolResult,
};
use av_utils::id::Id;
use serde_json::Value;

use super::handles::Handles;
use crate::ai::context::PLACEHOLDERS;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// What a tool gives back: its text for the model, and what it read and
/// searched for the reply to keep (`vault.md#conversation`).
#[derive(Debug, Default)]
pub struct Outcome {
    pub text: String,
    /// The model can act on it, as on any result: the run goes on.
    pub failed: bool,
    pub read: Vec<Id>,
    pub searched: Option<String>,
    /// What the gate kept from the model, each by its title and why.
    pub left_out: Vec<String>,
    /// Its text has placeholders: the first such result of a run says what
    /// they are, unless the system text did.
    pub placeholders: bool,
}

impl Outcome {
    // ------------------------------------------------------------------------
    /// A call refused, with what to do instead.
    pub fn failed(text: impl Into<String>) -> Self {
        Outcome {
            text: text.into(),
            failed: true,
            ..Default::default()
        }
    }
}

// ----------------------------------------------------------------------------
pub enum Event {
    /// The model answered the last call.
    Answered(ChatResponse),
    /// The tool call `call` is done.
    Done { call: String, outcome: Outcome },
}

// ----------------------------------------------------------------------------
#[derive(Debug)]
pub enum Action {
    /// Ask the model.
    Call(ChatRequest),
    /// Run the tool call.
    Tool(ToolCall),
    /// The reply is complete: write it, its links as the vault keeps them
    /// (`Handles::for_vault`).
    Write(String),
    Fail(Text),
}

// ----------------------------------------------------------------------------
/// A tool call made earlier in the run, to refuse it once more.
struct Made {
    name: String,
    arguments: Value,
    step: usize,
}

// ----------------------------------------------------------------------------
pub struct Run {
    /// What the next call sends: the system text and the tools as at the
    /// first call, then the turns, the answers and the results since.
    pub request: ChatRequest,
    /// The answers that called tools so far.
    pub step: usize,
    /// The most steps; then a last call without tools.
    steps: usize,
    made: Vec<Made>,
    /// The step's calls, each with its result once it is in.
    awaited: Vec<(ToolCall, Option<ToolResult>)>,
    /// The last call is under way: the run answers with what it has.
    last: bool,
    /// It reached its steps.
    pub limited: bool,
    pub read: Vec<Id>,
    pub searched: Vec<String>,
    pub left_out: Vec<String>,
    pub handles: Handles,
    /// The model was told what placeholders are.
    told: bool,
}

impl Run {
    // ------------------------------------------------------------------------
    /// A run of `request` with at most `steps` answers calling its tools,
    /// the model shown `handles` so far. Without tools it is one call.
    pub fn new(request: ChatRequest, steps: usize, handles: Handles) -> Self {
        let told = request
            .system
            .as_deref()
            .is_some_and(|system| system.contains(PLACEHOLDERS));
        Run {
            request,
            step: 0,
            steps,
            made: Vec::new(),
            awaited: Vec::new(),
            last: false,
            limited: false,
            read: Vec::new(),
            searched: Vec::new(),
            left_out: Vec::new(),
            handles,
            told,
        }
    }

    // ------------------------------------------------------------------------
    /// The first call.
    pub fn start(&self) -> Action {
        Action::Call(self.request.clone())
    }
}

// ----------------------------------------------------------------------------
/// Count `event` into `run`: what the host does next.
pub fn advance(run: &mut Run, event: Event) -> Vec<Action> {
    match event {
        Event::Answered(resp) => answered(run, resp),
        Event::Done { call, outcome } => done(run, &call, outcome),
    }
}

// ----------------------------------------------------------------------------
fn answered(run: &mut Run, resp: ChatResponse) -> Vec<Action> {
    let echo = match resp.echo {
        Some(echo) if !resp.calls.is_empty() && !run.last && !run.request.tools.is_empty() => echo,
        _ => return vec![reply(resp.text, &resp.stop)],
    };
    run.step += 1;
    run.limited = run.step >= run.steps;
    run.request.messages.push(Message {
        role: Role::Assistant,
        parts: vec![Part::Echo(echo)],
    });
    let mut actions = Vec::new();
    for call in resp.calls {
        let earlier = run
            .made
            .iter()
            .find(|made| made.name == call.name && made.arguments == call.arguments);
        let at_once = if run.limited {
            Some(Outcome::failed("Not run: no steps are left."))
        } else if let Some(made) = earlier {
            let text = format!("You have this result (step {}).", made.step);
            Some(Outcome::failed(text))
        } else if !run.request.tools.iter().any(|tool| tool.name == call.name) {
            let names: Vec<&str> = run.request.tools.iter().map(|t| t.name.as_str()).collect();
            let text = format!("No tool {}: the tools are {}.", call.name, names.join(", "));
            Some(Outcome::failed(text))
        } else {
            None
        };
        let result = at_once.map(|outcome| result_of(&call, outcome));
        if result.is_none() {
            run.made.push(Made {
                name: call.name.clone(),
                arguments: call.arguments.clone(),
                step: run.step,
            });
            actions.push(Action::Tool(call.clone()));
        }
        run.awaited.push((call, result));
    }
    actions.extend(next(run));
    actions
}

// ----------------------------------------------------------------------------
fn done(run: &mut Run, call: &str, mut outcome: Outcome) -> Vec<Action> {
    let Some(at) = run
        .awaited
        .iter()
        .position(|(c, result)| c.id == call && result.is_none())
    else {
        return Vec::new();
    };
    for id in &outcome.read {
        if !run.read.contains(id) {
            run.read.push(*id);
        }
    }
    if let Some(query) = &outcome.searched
        && !run.searched.contains(query)
    {
        run.searched.push(query.clone());
    }
    for text in &outcome.left_out {
        if !run.left_out.contains(text) {
            run.left_out.push(text.clone());
        }
    }
    if outcome.placeholders && !run.told {
        run.told = true;
        outcome.text = format!("{}\n{PLACEHOLDERS}", outcome.text);
    }
    run.awaited[at].1 = Some(result_of(&run.awaited[at].0, outcome));
    next(run)
}

// ----------------------------------------------------------------------------
/// Once every call of the step is done: their results, then the next call;
/// after the last step, one that may call nothing and asks for the answer.
fn next(run: &mut Run) -> Vec<Action> {
    if run.awaited.iter().any(|(_, result)| result.is_none()) {
        return Vec::new();
    }
    let mut parts: Vec<Part> = run
        .awaited
        .drain(..)
        .filter_map(|(_, result)| result.map(Part::Result))
        .collect();
    if run.limited {
        run.last = true;
        run.request.tool_choice = ToolChoice::None;
        parts.push(Part::Text(format!(
            "That was the last of your {} steps: no more tool calls. Answer now with what \
             you found, and say what you couldn't look up.",
            run.steps
        )));
    }
    run.request.messages.push(Message {
        role: Role::User,
        parts,
    });
    vec![Action::Call(run.request.clone())]
}

// ----------------------------------------------------------------------------
fn result_of(call: &ToolCall, outcome: Outcome) -> ToolResult {
    ToolResult {
        call: call.id.clone(),
        name: call.name.clone(),
        text: outcome.text,
        failed: outcome.failed,
    }
}

// ----------------------------------------------------------------------------
/// The run's answer `text`, or why there is none.
fn reply(text: String, stop: &StopReason) -> Action {
    if !text.trim().is_empty() {
        return Action::Write(text);
    }
    match stop {
        StopReason::Refused => Action::Fail(Text::new("chat.refused")),
        _ => Action::Fail(Text::new("chat.empty_answer")),
    }
}

#[cfg(test)]
mod tests {
    use av_llm::{Echo, Tool};
    use serde_json::json;

    use super::*;

    // ------------------------------------------------------------------------
    fn tool(name: &str) -> Tool {
        Tool {
            name: name.to_string(),
            description: String::new(),
            schema: json!({"type": "object"}),
        }
    }

    // ------------------------------------------------------------------------
    fn run(steps: usize) -> Run {
        let request = ChatRequest::new("m")
            .message(Message::user("What did we pay?"))
            .tools(
                vec![tool("vault_search"), tool("calculate")],
                ToolChoice::Auto,
            );
        Run::new(request, steps, Handles::default())
    }

    // ------------------------------------------------------------------------
    fn answer(text: &str, calls: &[(&str, &str, Value)]) -> Event {
        let calls: Vec<ToolCall> = calls
            .iter()
            .map(|(id, name, arguments)| ToolCall {
                id: id.to_string(),
                name: name.to_string(),
                arguments: arguments.clone(),
            })
            .collect();
        let echo = json!({"provider": "ollama", "turn": {"role": "assistant"}});
        Event::Answered(ChatResponse {
            text: text.to_string(),
            thinking: String::new(),
            model: "m".to_string(),
            stop: if calls.is_empty() {
                StopReason::End
            } else {
                StopReason::ToolUse
            },
            echo: (!calls.is_empty()).then(|| serde_json::from_value::<Echo>(echo).unwrap()),
            calls,
            usage: Default::default(),
            cost: None,
        })
    }

    // ------------------------------------------------------------------------
    fn done(call: &str, text: &str) -> Event {
        Event::Done {
            call: call.to_string(),
            outcome: Outcome {
                text: text.to_string(),
                ..Default::default()
            },
        }
    }

    // ------------------------------------------------------------------------
    fn calls(actions: &[Action]) -> Vec<&str> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::Tool(call) => Some(call.id.as_str()),
                _ => None,
            })
            .collect()
    }

    // ------------------------------------------------------------------------
    /// The results the last request sends, as (call, text, failed).
    fn results(request: &ChatRequest) -> Vec<(String, String, bool)> {
        let last = request.messages.last().unwrap();
        last.parts
            .iter()
            .filter_map(|p| match p {
                Part::Result(r) => Some((r.call.clone(), r.text.clone(), r.failed)),
                _ => None,
            })
            .collect()
    }

    // ------------------------------------------------------------------------
    fn the_call(actions: &[Action]) -> &ChatRequest {
        match actions {
            [Action::Call(request)] => request,
            _ => panic!("one call: {actions:?}"),
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_first_result_with_placeholders_says_what_they_are() {
        let masked = |call: &str, text: &str| Event::Done {
            call: call.to_string(),
            outcome: Outcome {
                text: text.to_string(),
                placeholders: true,
                ..Default::default()
            },
        };
        let two = || {
            answer(
                "",
                &[
                    ("a", "vault_search", json!({"words": "rent"})),
                    ("b", "calculate", json!({})),
                ],
            )
        };
        let mut first = run(8);
        advance(&mut first, two());
        advance(&mut first, masked("a", "{october-amount}"));
        advance(&mut first, masked("b", "{october-amount-2}"));
        let texts = |run: &Run| -> Vec<String> {
            let results = results(&run.request).into_iter();
            results.map(|(_, text, _)| text).collect()
        };
        let told = format!("{{october-amount}}\n{PLACEHOLDERS}");
        assert_eq!(texts(&first), [told.as_str(), "{october-amount-2}"]);

        // Told in the system text, the results stay as they are.
        let mut request = run(8).request;
        request.system = Some(format!("The context. {PLACEHOLDERS}"));
        let mut run = Run::new(request, 8, Handles::default());
        advance(&mut run, two());
        advance(&mut run, masked("a", "{october-amount}"));
        advance(&mut run, masked("b", "{october-amount-2}"));
        assert_eq!(texts(&run), ["{october-amount}", "{october-amount-2}"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_calls_run_and_their_results_go_back_together() {
        let mut run = run(8);
        let words = json!({"words": "plumbing"});
        let actions = advance(
            &mut run,
            answer(
                "Let me look.",
                &[("a", "vault_search", words), ("b", "calculate", json!({}))],
            ),
        );
        assert_eq!(calls(&actions), ["a", "b"]);
        assert_eq!(run.step, 1);
        let echo = &run.request.messages[1];
        assert!(matches!(echo.parts[..], [Part::Echo(_)]));

        // One done is not enough; a result for no call is dropped.
        assert!(advance(&mut run, done("b", "2026: 240.00 EUR")).is_empty());
        assert!(advance(&mut run, done("x", "?")).is_empty());
        let mut found = Outcome {
            text: "e1 · document · Invoice".to_string(),
            ..Default::default()
        };
        found.searched = Some("plumbing".into());
        let id = Id::generate();
        found.read = vec![id];
        let actions = advance(
            &mut run,
            Event::Done {
                call: "a".into(),
                outcome: found,
            },
        );
        let request = the_call(&actions);
        assert_eq!(
            results(request),
            [
                ("a".into(), "e1 · document · Invoice".into(), false),
                ("b".into(), "2026: 240.00 EUR".into(), false),
            ]
        );
        assert_eq!(request.tool_choice, ToolChoice::Auto);
        assert_eq!(
            (run.read.clone(), run.searched.clone()),
            (vec![id], vec!["plumbing".into()])
        );

        // The answer is written; the text before the calls isn't.
        let actions = advance(&mut run, answer("You paid 240.00 EUR.", &[]));
        assert!(matches!(&actions[..], [Action::Write(text)] if text == "You paid 240.00 EUR."));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_repeated_or_unknown_call_is_refused_and_the_run_goes_on() {
        let mut run = run(8);
        let words = json!({"words": "plumbing"});
        let actions = advance(
            &mut run,
            answer("", &[("a", "vault_search", words.clone())]),
        );
        assert_eq!(calls(&actions), ["a"]);
        advance(&mut run, done("a", "rows"));
        let actions = advance(
            &mut run,
            answer(
                "",
                &[("b", "vault_search", words), ("c", "web_fetch", json!({}))],
            ),
        );
        let request = the_call(&actions);
        assert_eq!(
            results(request),
            [
                ("b".into(), "You have this result (step 1).".into(), true),
                (
                    "c".into(),
                    "No tool web_fetch: the tools are vault_search, calculate.".into(),
                    true
                ),
            ]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn at_its_steps_a_run_asks_for_the_answer_with_no_more_calls() {
        let mut run = run(2);
        advance(
            &mut run,
            answer("", &[("a", "vault_search", json!({"words": "a"}))]),
        );
        advance(&mut run, done("a", "rows"));
        assert!(!run.limited);
        let actions = advance(
            &mut run,
            answer("", &[("b", "vault_search", json!({"words": "b"}))]),
        );
        let request = the_call(&actions);
        assert!(run.limited);
        assert_eq!(request.tool_choice, ToolChoice::None);
        assert_eq!(request.tools.len(), 2, "the tools stay, for the cache");
        assert_eq!(
            results(request),
            [("b".into(), "Not run: no steps are left.".into(), true)]
        );
        let last = request.messages.last().unwrap();
        assert!(matches!(&last.parts[1], Part::Text(t) if t.contains("last of your 2 steps")));

        // A call in the last answer isn't run: the text is the reply.
        let actions = advance(
            &mut run,
            answer("Found a.", &[("c", "calculate", json!({}))]),
        );
        assert!(matches!(&actions[..], [Action::Write(text)] if text == "Found a."));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn without_tools_or_text_the_run_ends_at_once() {
        let request = ChatRequest::new("m").message(Message::user("Hi"));
        let mut run = Run::new(request, 8, Handles::default());
        let actions = advance(&mut run, answer("Hi.", &[("a", "vault_search", json!({}))]));
        assert!(matches!(&actions[..], [Action::Write(text)] if text == "Hi."));

        let mut run = self::run(8);
        let actions = advance(&mut run, answer(" ", &[]));
        assert!(matches!(&actions[..], [Action::Fail(text)] if text.key == "chat.empty_answer"));
    }
}
