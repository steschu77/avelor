//! A tool loop with real models, run by hand: `cargo test -p av-llm --test
//! live -- --ignored --nocapture`. Each provider whose key is set takes part
//! (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `MISTRAL_API_KEY`,
//! `GEMINI_API_KEY`); Ollama on this computer only with the model named in
//! `AVELOR_LIVE_OLLAMA`, as it loads the model. The model ids per provider
//! can be set in `AVELOR_LIVE_<PROVIDER>_MODEL`.

use av_llm::{ChatRequest, Client, Message, Part, Provider, Role, StopReason};
use av_llm::{Tool, ToolChoice, ToolResult};
use av_utils::cancel::Cancel;
use serde_json::json;

// ----------------------------------------------------------------------------
fn weather() -> Tool {
    Tool {
        name: "get_weather".into(),
        description: "The weather at a place now: its temperature and sky.".into(),
        schema: json!({
            "type": "object",
            "properties": {"place": {"type": "string", "description": "A city"}},
            "required": ["place"],
        }),
    }
}

// ----------------------------------------------------------------------------
/// The clients to try, each with its provider and model.
fn clients() -> Vec<(Client, Provider, String)> {
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let mut clients = Vec::new();
    let keyed = [
        (Provider::Anthropic, "ANTHROPIC", "claude-haiku-5-5"),
        (Provider::OpenAi, "OPENAI", "gpt-6.1-terra"),
        (Provider::Mistral, "MISTRAL", "mistral-5-flash"),
        (Provider::Gemini, "GEMINI", "gemini-4-hydrogen"),
    ];
    for (provider, name, model) in keyed {
        if let Some(key) = env(&format!("{name}_API_KEY")) {
            let model = env(&format!("AVELOR_LIVE_{name}_MODEL")).unwrap_or(model.into());
            clients.push((Client::new(provider, Some(key)), provider, model));
        }
    }
    if let Some(model) = env("AVELOR_LIVE_OLLAMA") {
        clients.push((Client::new(Provider::Ollama, None), Provider::Ollama, model));
    }
    clients
}

// ----------------------------------------------------------------------------
#[test]
#[ignore = "asks real models, with the keys in the environment"]
fn a_tool_loop_with_real_models() {
    let cancel = Cancel::new();
    let clients = clients();
    assert!(!clients.is_empty(), "no key set");
    for (client, provider, model) in clients {
        let question = Message::user("What is the weather in Paris right now? Answer in one line.");
        let req = ChatRequest::new(&model)
            .system("You answer from the tools' results.")
            .message(question.clone())
            .tools(vec![weather()], ToolChoice::Auto);
        let first = client.chat_stream(&cancel, &req, |_| {}).unwrap();
        println!("{provider} {model}: {:?} {:?}", first.stop, first.calls);
        assert_eq!(first.stop, StopReason::ToolUse, "{provider}");
        let call = &first.calls[0];
        assert_eq!(call.name, "get_weather");
        let results = first.calls.iter().map(|call| {
            Part::Result(ToolResult {
                call: call.id.clone(),
                name: call.name.clone(),
                text: "14 °C, light rain".into(),
                failed: false,
            })
        });
        let echo = Part::Echo(first.echo.clone().unwrap());
        let req = req
            .message(Message {
                role: Role::Assistant,
                parts: vec![echo],
            })
            .message(Message {
                role: Role::User,
                parts: results.collect(),
            });
        let second = client.chat_stream(&cancel, &req, |_| {}).unwrap();
        println!(
            "{provider} {model}: {:?} {}",
            second.stop,
            second.text.trim()
        );
        assert_eq!(second.stop, StopReason::End, "{provider}");
        assert!(second.text.contains("14"), "{provider}: {}", second.text);
        let none = req.tools(vec![weather()], ToolChoice::None);
        let third = client.chat_stream(&cancel, &none, |_| {}).unwrap();
        assert!(third.calls.is_empty(), "{provider}: none means none");
    }
}
