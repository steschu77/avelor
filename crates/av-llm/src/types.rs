//! The provider-neutral request and answer types.

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use av_utils::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::usage::Usage;

// ----------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    OpenAi,
    Mistral,
    Gemini,
    Ollama,
}

impl Provider {
    // ------------------------------------------------------------------------
    /// What the app knows of it (`PROVIDERS`).
    pub fn spec(self) -> &'static ProviderSpec {
        &PROVIDERS[self as usize]
    }

    // ------------------------------------------------------------------------
    /// Its name in account files, messages and logs (`ProviderSpec::key`).
    pub fn as_str(self) -> &'static str {
        self.spec().key
    }
}

impl fmt::Display for Provider {
    // ------------------------------------------------------------------------
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Provider {
    type Err = Error;

    // ------------------------------------------------------------------------
    /// A provider's key or one of its aliases, in any case (`claude` is
    /// Anthropic, the account kind in accounts.md#ai-account-file).
    fn from_str(s: &str) -> Result<Self> {
        let s = s.to_ascii_lowercase();
        PROVIDERS
            .iter()
            .find(|spec| spec.key == s || spec.aliases.contains(&s.as_str()))
            .map(|spec| spec.provider)
            .ok_or(Error::InvalidArgument {
                arg: format!("unknown provider {s:?}"),
            })
    }
}

// ----------------------------------------------------------------------------
/// How a provider takes the API key.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Auth {
    /// `Authorization: Bearer <key>`.
    Bearer,
    /// The key as this header's value.
    Header(&'static str),
}

// ----------------------------------------------------------------------------
/// What the app knows of a provider, in one place (`architecture.md#crates`):
/// the account files, the AI models page and every request read it here.
#[derive(Debug)]
pub struct ProviderSpec {
    pub provider: Provider,
    /// Its name in account files, messages and logs.
    pub key: &'static str,
    /// Other names an account file may give it.
    pub aliases: &'static [&'static str],
    /// The name the user reads.
    pub display: &'static str,
    /// Where the API lives, unless the account names another host (a
    /// remote Ollama, ollama.com).
    pub default_url: &'static str,
    /// Whether it takes an API key; one that doesn't is addressed instead
    /// (Ollama, on this computer or another).
    pub needs_key: bool,
    /// The environment variable a PC keeps its key in, as the provider's
    /// own tools read it.
    pub variable: Option<&'static str>,
    /// Whether it keeps uploaded files (`Client::upload`); else files go
    /// inline.
    pub uploads: bool,
    /// Whether it reads a PDF sent inline; every provider reads images.
    pub pdf: bool,
    /// The small, cheap model the AI offer proposes for everything
    /// (accounts.md#ai-offer): one that reads images and PDFs, with a known
    /// price. None where the user's own computer decides.
    pub proposed: Option<&'static str>,
    /// How the key is sent, if the account has one.
    pub(crate) auth: Auth,
    /// Headers every request carries.
    pub(crate) headers: &'static [(&'static str, &'static str)],
}

// ----------------------------------------------------------------------------
/// Every provider, in the order of `Provider`'s variants.
pub const PROVIDERS: [ProviderSpec; 5] = [
    ProviderSpec {
        provider: Provider::Anthropic,
        key: "anthropic",
        aliases: &["claude"],
        display: "Anthropic",
        default_url: "https://api.anthropic.com/v1",
        needs_key: true,
        variable: Some("ANTHROPIC_API_KEY"),
        uploads: true,
        pdf: true,
        proposed: Some("claude-haiku-5-5"),
        auth: Auth::Header("x-api-key"),
        headers: &[("anthropic-version", "2023-06-01")],
    },
    ProviderSpec {
        provider: Provider::OpenAi,
        key: "openai",
        aliases: &[],
        display: "OpenAI",
        default_url: "https://api.openai.com/v1",
        needs_key: true,
        variable: Some("OPENAI_API_KEY"),
        uploads: true,
        pdf: true,
        proposed: Some("gpt-6-luna"),
        auth: Auth::Bearer,
        headers: &[],
    },
    ProviderSpec {
        provider: Provider::Mistral,
        key: "mistral",
        aliases: &[],
        display: "Mistral",
        default_url: "https://api.mistral.ai/v1",
        needs_key: true,
        variable: Some("MISTRAL_API_KEY"),
        uploads: true,
        pdf: true,
        proposed: Some("mistral-small-latest"),
        auth: Auth::Bearer,
        headers: &[],
    },
    ProviderSpec {
        provider: Provider::Gemini,
        key: "gemini",
        aliases: &[],
        display: "Gemini",
        default_url: "https://generativelanguage.googleapis.com/v1beta",
        needs_key: true,
        // Not GOOGLE_API_KEY, which Google's tools read too: it is as often
        // another of Google's APIs' key.
        variable: Some("GEMINI_API_KEY"),
        uploads: true,
        pdf: true,
        proposed: Some("gemini-3.8-flash"),
        auth: Auth::Header("x-goog-api-key"),
        headers: &[],
    },
    ProviderSpec {
        provider: Provider::Ollama,
        key: "ollama",
        aliases: &[],
        display: "Ollama",
        default_url: "http://localhost:11434",
        needs_key: false,
        variable: None,
        uploads: false,
        pdf: false,
        proposed: None,
        auth: Auth::Bearer,
        headers: &[],
    },
];

// ----------------------------------------------------------------------------
/// An address as a base URL: `nas:11434` → `http://nas:11434`, without a
/// trailing slash.
pub fn base_url(address: &str) -> String {
    let address = address.trim().trim_end_matches('/');
    if address.contains("://") {
        address.to_string()
    } else {
        format!("http://{address}")
    }
}

// ----------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

// ----------------------------------------------------------------------------
/// One turn of the conversation. Files belong in user turns only.
#[derive(Clone, Debug)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<Part>,
}

impl Message {
    // ------------------------------------------------------------------------
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            parts: vec![Part::Text(text.into())],
        }
    }

    // ------------------------------------------------------------------------
    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            parts: vec![Part::Text(text.into())],
        }
    }

    // ------------------------------------------------------------------------
    pub fn with(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }
}

// ----------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub enum Part {
    Text(String),
    /// A file sent along with the request.
    Inline(FileData),
    /// The model's answer with its tool calls, sent back as it came
    /// (`ChatResponse::echo`): an assistant message's only part.
    Echo(Echo),
    /// A tool's answer to a call of the assistant message before: in a user
    /// message, the results before its text.
    Result(ToolResult),
}

// ----------------------------------------------------------------------------
/// A tool the model may call.
#[derive(Clone, Debug)]
pub struct Tool {
    /// Letters, digits, `_` and `-`, at most 128: what every provider takes.
    pub name: String,
    /// What it does and what its result means, for the model.
    pub description: String,
    /// The JSON schema of its arguments, an object.
    pub schema: Value,
}

// ----------------------------------------------------------------------------
/// Whether the model may call the request's tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolChoice {
    /// As it sees fit.
    #[default]
    Auto,
    /// Not at all: it answers. Ollama, which has no such choice, is sent no
    /// tools then.
    None,
}

// ----------------------------------------------------------------------------
/// A call the model made.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    /// The provider's id for it, or one made up where it gives none (Ollama,
    /// Gemini's older models), which is sent nowhere.
    pub id: String,
    pub name: String,
    /// An object, `{}` for none.
    pub arguments: Value,
}

// ----------------------------------------------------------------------------
/// A tool's answer to a call.
#[derive(Clone, Debug)]
pub struct ToolResult {
    /// The call's `id`.
    pub call: String,
    /// The tool's name: Ollama and Gemini match a result by it.
    pub name: String,
    pub text: String,
    /// Whether `text` says what went wrong.
    pub failed: bool,
}

// ----------------------------------------------------------------------------
/// An answer as its provider sent it, for the next request of a tool loop:
/// the providers want the model's thinking and signatures back unchanged
/// with its calls. It can be kept as JSON and read back, as it was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Echo {
    pub provider: Provider,
    pub(crate) turn: Value,
}

// ----------------------------------------------------------------------------
/// The id of a provider's `n`th call that came without one.
pub(crate) fn made_up_id(n: usize) -> String {
    format!("{MADE_UP}{n}")
}

// ----------------------------------------------------------------------------
/// Whether `id` is one av-llm made up (`made_up_id`).
pub(crate) fn is_made_up(id: &str) -> bool {
    id.starts_with(MADE_UP)
}

const MADE_UP: &str = "avelor-call-";

// ----------------------------------------------------------------------------
/// A file's name, type, and content: to send inline.
#[derive(Clone, Debug)]
pub struct FileData {
    pub name: String,
    pub mime_type: String,
    pub data: Vec<u8>,
}

impl FileData {
    // ------------------------------------------------------------------------
    /// Read `path`, its type guessed from the extension.
    pub fn from_path(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|_| Error::FileRead {
            path: path.to_path_buf(),
        })?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Self {
            name,
            mime_type: av_utils::mime::type_for(path).to_string(),
            data,
        })
    }

    // ------------------------------------------------------------------------
    pub fn is_image(&self) -> bool {
        self.mime_type.starts_with("image/")
    }
}

// ----------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub struct ChatRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<Message>,
    /// Whether a model that can reason does so before it answers; `None`:
    /// the model's default. Ollama only (`think`).
    pub think: Option<bool>,
    /// The most tokens the answer may take; `None`: no limit asked for.
    /// Ollama only (`num_predict`), which sets none itself.
    pub max_output: Option<u32>,
    /// What the model may call; a tool loop sends the same ones with each
    /// request of a run.
    pub tools: Vec<Tool>,
    pub tool_choice: ToolChoice,
}

impl ChatRequest {
    // ------------------------------------------------------------------------
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            system: None,
            messages: Vec::new(),
            think: None,
            max_output: None,
            tools: Vec::new(),
            tool_choice: ToolChoice::Auto,
        }
    }

    // ------------------------------------------------------------------------
    pub fn system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    // ------------------------------------------------------------------------
    pub fn message(mut self, message: Message) -> Self {
        self.messages.push(message);
        self
    }

    // ------------------------------------------------------------------------
    pub fn think(mut self, think: bool) -> Self {
        self.think = Some(think);
        self
    }

    // ------------------------------------------------------------------------
    pub fn max_output(mut self, tokens: u32) -> Self {
        self.max_output = Some(tokens);
        self
    }

    // ------------------------------------------------------------------------
    pub fn tools(mut self, tools: Vec<Tool>, choice: ToolChoice) -> Self {
        self.tools = tools;
        self.tool_choice = choice;
        self
    }
}

// ----------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub struct ChatResponse {
    /// The answer's text (reasoning and thinking left out).
    pub text: String,
    /// The model's reasoning, where the provider hands it out (Ollama: its
    /// `thinking`, or what a model wrote before `</think>`); empty
    /// otherwise.
    pub thinking: String,
    /// The model that answered, as the provider names it (may be a dated
    /// version of the requested one).
    pub model: String,
    pub stop: StopReason,
    /// The tools the model called, in its order.
    pub calls: Vec<ToolCall>,
    /// The answer to send back in the loop's next request, if it called
    /// any (`Part::Echo`).
    pub echo: Option<Echo>,
    pub usage: Usage,
    /// USD; `None` if the model's price is unknown.
    pub cost: Option<f64>,
}

impl ChatResponse {
    // ------------------------------------------------------------------------
    /// Nothing yet: what a stream fills in.
    pub(crate) fn empty() -> Self {
        Self {
            text: String::new(),
            thinking: String::new(),
            model: String::new(),
            stop: StopReason::Other(String::new()),
            calls: Vec::new(),
            echo: None,
            usage: Usage::default(),
            cost: None,
        }
    }

    // ------------------------------------------------------------------------
    /// With `calls`, and `turn` as `provider` sent it to echo them: the stop
    /// a tool use, unless the answer was cut off.
    pub(crate) fn called(&mut self, provider: Provider, calls: Vec<ToolCall>, turn: Value) {
        if calls.is_empty() {
            return;
        }
        if matches!(self.stop, StopReason::End | StopReason::Other(_)) {
            self.stop = StopReason::ToolUse;
        }
        self.calls = calls;
        self.echo = Some(Echo { provider, turn });
    }
}

// ----------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The model finished its answer.
    End,
    /// The model stopped to call tools (`ChatResponse::calls`).
    ToolUse,
    /// The answer hit `max_tokens`.
    MaxTokens,
    /// The model or the provider's filter declined.
    Refused,
    /// Anything else, as the provider named it.
    Other(String),
}

// ----------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelInfo {
    /// What `ChatRequest::model` takes.
    pub id: String,
    /// For display.
    pub name: String,
    /// Input limit in tokens, where the provider tells.
    pub context_window: Option<u64>,
    /// Output limit in tokens, where the provider tells.
    pub max_output: Option<u64>,
    /// Whether it reads images, where the provider tells.
    pub images: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn every_provider_has_its_spec_and_is_found_by_its_names() {
        for (i, spec) in PROVIDERS.iter().enumerate() {
            assert_eq!(spec.provider as usize, i, "{} out of order", spec.key);
            assert_eq!(spec.provider.spec().key, spec.key);
            assert_eq!(spec.key.parse::<Provider>().unwrap(), spec.provider);
            assert_eq!(spec.variable.is_some(), spec.needs_key, "{}", spec.key);
        }
        assert_eq!("Claude".parse::<Provider>().unwrap(), Provider::Anthropic);
        assert_eq!("OpenAI".parse::<Provider>().unwrap(), Provider::OpenAi);
        assert!("gpt".parse::<Provider>().is_err());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn addresses_get_a_scheme_and_lose_the_trailing_slash() {
        assert_eq!(base_url(" nas:11434/ "), "http://nas:11434");
        assert_eq!(base_url("https://ollama.com"), "https://ollama.com");
    }
}
