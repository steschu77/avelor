//! AI accounts' commands (api.md#ai): check a key or an address, and store
//! it, list the models, keep the offered models and settings; and what
//! using an account cost (`account_used`). The accounts themselves:
//! `ai::accounts`.

use std::collections::BTreeMap;

use av_llm::{Client, PROVIDERS, Provider};
use av_utils::cancel::Cancel;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_utils::patch::present;
use av_utils::text::unique_trimmed;
use serde::{Deserialize, Serialize};

use self::accounts::{ConnectTo, ContextLength, Key, PriceEntry};
use crate::app::App;
use crate::protocol::Req;
use crate::texts::Text;

pub(crate) mod accounts;
pub(crate) mod calls;
pub(crate) mod context;
pub(crate) mod policy;
pub(crate) mod queue;
pub(crate) mod related;

/// The context length Ollama runs a model with unless its account names
/// another (`ContextLength`; assistant.md#context). A scanned page alone
/// comes to about 4,100 tokens, the largest analysis request to about
/// 4,000; the answer and a thinking model's reasoning need the rest.
/// Ollama's default of 4,096 refuses the page.
pub const CONTEXT_TOKENS: u32 = 16_384;

// ----------------------------------------------------------------------------
/// Send the account `id` to the page, if there is one: the `account` event.
pub fn post(app: &App, id: Id) {
    if let Ok(account) = app.ai.get(id) {
        app.post_event("account", account.meta());
    }
}

// ----------------------------------------------------------------------------
/// One model of the answers to `check_ai`, `connect_ai` and
/// `list_ai_models`.
#[derive(Serialize)]
struct ModelEntry {
    id: String,
    name: String,
    context_window: Option<u64>,
    /// USD per million tokens; `None` if unknown.
    price: Option<PriceEntry>,
    /// Whether it reads images, scans among them; `None` if the provider
    /// doesn't tell.
    images: Option<bool>,
    /// The AI offer's, of its provider's (`Client::proposes`).
    proposed: bool,
}

// ----------------------------------------------------------------------------
/// `connect_ai`'s answer.
#[derive(Serialize)]
struct Connected {
    id: Id,
    models: Vec<ModelEntry>,
}

// ----------------------------------------------------------------------------
/// The answer to `check_ai` and `list_ai_models`.
#[derive(Serialize)]
struct Models {
    models: Vec<ModelEntry>,
}

// ----------------------------------------------------------------------------
/// The model the AI offer proposes of a key provider, as `ready` tells it.
#[derive(Serialize)]
pub struct Proposed {
    id: &'static str,
    price: Option<PriceEntry>,
}

// ----------------------------------------------------------------------------
/// Per key provider (`anthropic`, ...) the model proposed of it: the page shows
/// it with its price before there is a key to list the models with.
pub fn proposed_models() -> BTreeMap<&'static str, Proposed> {
    (PROVIDERS.iter())
        .filter_map(|spec| {
            let id = spec.proposed?;
            let price = Client::new(spec.provider, None).price(id);
            let price = price.map(PriceEntry::from);
            Some((spec.key, Proposed { id, price }))
        })
        .collect()
}

// ----------------------------------------------------------------------------
/// The models `client` can chat with, priced for the page.
fn list_models_of(client: &Client, cancel: &Cancel) -> Result<Vec<ModelEntry>> {
    let models = client.models(cancel)?;
    Ok(models
        .into_iter()
        .map(|model| ModelEntry {
            price: client.price(&model.id).map(PriceEntry::from),
            proposed: client.proposes(&model.id),
            id: model.id,
            name: model.name,
            context_window: model.context_window,
            images: model.images,
        })
        .collect())
}

// ----------------------------------------------------------------------------
/// What went wrong checking an account, for the page.
fn check_error(provider: Provider, address: &str, err: &Error) -> Text {
    let name = provider.spec().display;
    let failed = || {
        let text = Text::new("ai.check_failed").arg("name", name);
        text.arg("error", err.to_string())
    };
    error_text(provider, address, err).unwrap_or_else(failed)
}

// ----------------------------------------------------------------------------
/// What went wrong in a chat, for the page.
pub fn chat_error(provider: Provider, address: &str, err: &Error) -> Text {
    let name = provider.spec().display;
    let failed = || {
        let text = Text::new("ai.failed").arg("name", name);
        text.arg("error", err.to_string())
    };
    error_text(provider, address, err).unwrap_or_else(failed)
}

// ----------------------------------------------------------------------------
/// Whether `err` would meet every request to the model, not this one alone:
/// the server out of reach, the key refused, nothing left to pay with, the
/// model gone, too many requests.
pub fn meets_all(err: &Error) -> bool {
    match err {
        Error::Network { .. } => true,
        Error::Http { status, .. } => matches!(status, 401 | 402 | 403 | 404 | 429),
        _ => false,
    }
}

// ----------------------------------------------------------------------------
/// A rejected key, an HTTP error, or an unreachable server, in words;
/// `None` for anything else.
fn error_text(provider: Provider, address: &str, err: &Error) -> Option<Text> {
    let spec = provider.spec();
    let name = spec.display;
    let text = match err {
        Error::Http {
            status: 401 | 403,
            msg,
            ..
        } if spec.needs_key => {
            if msg.is_empty() {
                Text::new("ai.key_rejected")
            } else {
                Text::new("ai.key_rejected_why").arg("why", msg.as_str())
            }
        }
        Error::Http { status, msg, .. } => Text::new("ai.answered")
            .arg("name", name)
            .arg("status", *status)
            .arg("why", msg.as_str()),
        // A server of the user's own.
        Error::Network { .. } | Error::Timeout if !spec.needs_key => Text::new("ai.not_running")
            .arg("name", name)
            .arg("address", address),
        Error::Network { msg } => Text::new("ai.unreachable")
            .arg("name", name)
            .arg("why", msg.as_str()),
        Error::Timeout => Text::new("ai.timeout").arg("name", name),
        _ => return None,
    };
    Some(text)
}

// ----------------------------------------------------------------------------
/// The key a new account of `provider` starts with: the one `typed`, else
/// the environment's (accounts.md#env-keys).
fn first_key(app: &App, provider: Provider, typed: Option<String>) -> Option<Key> {
    let typed = typed.map(|key| key.trim().to_string());
    match typed.filter(|key| !key.is_empty()) {
        Some(key) => Some(Key::Stored(key)),
        None => app.env_keys.key(provider),
    }
}

// ----------------------------------------------------------------------------
/// The `address` given, as it is stored; `None` for a blank one.
fn given_address(address: Option<String>) -> Option<String> {
    let address = address.filter(|address| !address.trim().is_empty())?;
    Some(av_llm::base_url(&address))
}

// ----------------------------------------------------------------------------
/// Answer that the provider's key is missing.
fn ask_for_key(req: Req) {
    let arg = "key".to_string();
    req.fail(Error::InvalidArgument { arg }, Text::new("ai.enter_key"));
}

// ----------------------------------------------------------------------------
/// `check_ai`'s arguments.
#[derive(Deserialize)]
pub struct Check {
    provider: Provider,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    address: Option<String>,
}

// ----------------------------------------------------------------------------
/// `check_ai {provider, key?, address?}`: the models a new account of
/// `provider` would have, listed as `connect_ai` lists them, with nothing
/// stored: the AI offer asks before there is an account
/// (accounts.md#ai-offer). A newer one supersedes a running one.
pub fn check_ai(app: &mut App, req: Req, check: Check) {
    let provider = check.provider;
    let key = first_key(app, provider, check.key);
    if provider.spec().needs_key && key.is_none() {
        return ask_for_key(req);
    }
    let address = given_address(check.address);
    let address = address.unwrap_or_else(|| provider.spec().default_url.to_string());
    let client = accounts::candidate(provider, key.map(|k| k.text().to_string()), &address);

    let op = Id::generate();
    log::info!("Check AI {op}: {provider} at {address}");
    let work = move |cancel: &Cancel| list_models_of(&client, cancel);
    app.run_superseding(
        "check_ai",
        &op.to_string(),
        work,
        move |_, result| match result {
            Ok(models) => {
                log::info!("Check AI {op}: {} models", models.len());
                req.ok(Models { models });
            }
            Err(e) => {
                let message = check_error(provider, &address, &e);
                log::info!("Check AI {op}: {message}");
                req.fail(e, message);
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `connect_ai {account?, provider?, key?, address?}`: check a key or an
/// address by listing the models with it, and only then store it for `target`,
/// `account` or else a new one of `provider`; what is left out stays as it is. Without a key on either, the environment's is taken
/// (accounts.md#env-keys). Answers the account's id and its models, after
/// the `account` event; nothing is stored if the check fails. A newer
/// `connect_ai` supersedes a running one, which answers `cancelled`, and so
/// does a vault switch.
pub fn connect_ai(
    app: &mut App,
    req: Req,
    target: ConnectTo,
    key: Option<String>,
    address: Option<String>,
) {
    // The vault the account is kept in; a switch meanwhile drops the result.
    let folder = app.ai.folder().to_path_buf();
    let (account, provider) = match target {
        ConnectTo::Account(id) => match app.ai.get(id) {
            Ok(account) => (Some(account), account.provider()),
            Err(e) => return req.err(e),
        },
        ConnectTo::New(provider) => (None, provider),
    };
    let has_key = account.is_some_and(|account| account.has_key());
    let typed = key.filter(|key| !key.trim().is_empty());
    let key = if has_key && typed.is_none() {
        None
    } else {
        first_key(app, provider, typed)
    };
    let address = given_address(address);

    // Checked with what is new, and the account's own for the rest.
    let check_address = match (&address, account) {
        (Some(address), _) => address.clone(),
        (None, Some(account)) => account.address().to_string(),
        (None, None) => provider.spec().default_url.to_string(),
    };
    let client = match (account, &key) {
        (Some(account), None) => account.client().with_base_url(&check_address),
        (_, key) => {
            let key = key.as_ref().map(|key| key.text().to_string());
            accounts::candidate(provider, key, &check_address)
        }
    };
    if provider.spec().needs_key && !has_key && key.is_none() {
        return ask_for_key(req);
    }

    let op = Id::generate();
    log::info!(
        "Connect AI {op}: checking {provider} at {check_address}{}",
        match &key {
            Some(Key::Stored(_)) => " with a new key",
            Some(Key::Variable(_)) => " with the environment's key",
            None => "",
        }
    );
    let work = move |cancel: &Cancel| list_models_of(&client, cancel);
    let latest = op.to_string();
    app.run_superseding("connect_ai", &latest, work, move |app, result| {
        let models = match result {
            Ok(models) => models,
            Err(e) => {
                let message = check_error(provider, &check_address, &e);
                log::info!("Connect AI {op}: {message}");
                return req.fail(e, message);
            }
        };
        if app.ai.folder() != folder {
            log::info!("Connect AI {op}: the vault was switched meanwhile");
            return req.err(Error::Cancelled);
        }
        match app.ai.connect(target, key, address) {
            Ok(id) => {
                let count = models.len();
                log::info!("Connect AI {op}: {provider} account {id} stored, {count} models");
                post(app, id);
                req.ok(Connected { id, models });
            }
            Err(Error::NotFound) => req.err(Error::NotFound), // removed meanwhile
            Err(e) => req.save_failed(e, Text::new("save.account")),
        }
    });
}

// ----------------------------------------------------------------------------
/// `list_ai_models {account}`: the account's models, after the `account`
/// event (an Ollama account's status follows the listing).
pub fn list_ai_models(app: &mut App, req: Req, id: Id) {
    let account = match app.ai.get(id) {
        Ok(account) => account,
        Err(e) => return req.err(e),
    };
    if account.uses_key() && !account.has_key() {
        return req.fail(Error::NotConnected, Text::new("ai.no_key"));
    }
    let (provider, address) = (account.provider(), account.address().to_string());
    let client = account.client();
    log::info!("Listing the models of {id}");
    app.run(
        move |cancel| list_models_of(&client, cancel),
        move |app, result| {
            if !app.ai.contains(id) {
                return req.err(Error::NotFound);
            }
            // An error status still means the server is there.
            let reached = !matches!(&result, Err(Error::Network { .. } | Error::Timeout));
            app.ai.set_reachable(id, reached);
            post(app, id);
            match result {
                Ok(models) => {
                    log::info!("{} models of {id}", models.len());
                    req.ok(Models { models });
                }
                Err(e) => {
                    let message = check_error(provider, &address, &e);
                    log::info!("Listing the models of {id}: {message}");
                    req.fail(e, message);
                }
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `set_ai_settings`' arguments; only the fields given change.
#[derive(Deserialize)]
pub struct SettingsChange {
    account: Id,
    #[serde(default)]
    offered: Option<Vec<String>>,
    /// USD a month; `null` for no limit.
    #[serde(default, deserialize_with = "present")]
    spend_limit: Option<Option<f64>>,
    /// An Ollama account's; `ContextLength::DEFAULT` isn't written.
    #[serde(default)]
    context_length: Option<ContextLength>,
}

// ----------------------------------------------------------------------------
/// `set_ai_settings {account, offered?, spend_limit?, context_length?}`:
/// change the offered models, the spend limit or the context length.
/// Answered after the `account` event; nothing changes if saving fails.
pub fn set_ai_settings(app: &mut App, req: Req, change: SettingsChange) {
    let id = change.account;
    if let Some(Some(limit)) = change.spend_limit {
        if !(limit.is_finite() && limit > 0.0) {
            let arg = "spend_limit".to_string();
            let text = Text::new("ai.spend_limit_above_zero");
            return req.fail(Error::InvalidArgument { arg }, text);
        }
    }
    if let Some(length) = change.context_length {
        let account = match app.ai.get(id) {
            Ok(account) => account,
            Err(e) => return req.err(e),
        };
        let short = matches!(length, ContextLength::Tokens(tokens) if tokens < CONTEXT_TOKENS);
        if short || account.provider() != Provider::Ollama {
            let arg = "context_length".to_string();
            return req.err(Error::InvalidArgument { arg });
        }
    }
    let updated = app.ai.update(id, |settings| {
        if let Some(offered) = change.offered {
            settings.offered = unique_trimmed(offered);
        }
        if let Some(limit) = change.spend_limit {
            settings.spend_limit = limit;
        }
        if let Some(length) = change.context_length {
            settings.context_length = (length != ContextLength::DEFAULT).then_some(length);
        }
    });
    match updated {
        Ok(()) => {
            log::info!("Settings of AI account {id} saved");
            post(app, id);
            req.ok(());
        }
        Err(Error::NotFound) => req.err(Error::NotFound),
        Err(e) => req.save_failed(e, Text::new("save.account")),
    }
}

// ----------------------------------------------------------------------------
/// The account `id` was used (a chat reply, a page read): what it spent is
/// added to its spend file, and the account follows as the `account` event.
pub fn account_used(app: &mut App, id: Id) {
    match app.ai.record_spend(id) {
        // Gone: the vault was switched meanwhile.
        Ok(()) | Err(Error::NotFound) => {}
        Err(e) => log::warn!("Could not save what AI account {id} spent: {e}"),
    }
    post(app, id);
}

// ----------------------------------------------------------------------------
/// The AI half of `disconnect_account`: forget the key of the account `id`,
/// keep the account (and its id), marked `disconnected`. The account
/// follows as the `account` event, also when its key file couldn't be
/// removed after the mark was written.
pub fn disconnect(app: &mut App, id: Id) -> Result<()> {
    log::info!("Disconnecting AI account {id}");
    let disconnected = app.ai.disconnect(id);
    post(app, id);
    disconnected
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::ai::accounts::EnvKeys;
    use crate::testing::{FakeOllama, Harness, shape, shown};

    // ------------------------------------------------------------------------
    #[test]
    fn a_null_spend_limit_removes_it_and_absent_keeps_it() {
        let parse = |json: &str| serde_json::from_str::<SettingsChange>(json).unwrap();
        let id = Id::generate();
        let change = parse(&format!(r#"{{"account": "{id}", "spend_limit": null}}"#));
        assert_eq!(change.spend_limit, Some(None));
        let change = parse(&format!(r#"{{"account": "{id}", "offered": []}}"#));
        assert_eq!(change.spend_limit, None);
        let change = parse(&format!(r#"{{"account": "{id}", "spend_limit": 10}}"#));
        assert_eq!(change.spend_limit, Some(Some(10.0)));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn rejected_keys_and_a_stopped_ollama_read_well() {
        let rejected = Error::Http {
            status: 401,
            reason: "invalid_api_key".into(),
            msg: "Incorrect API key provided.".into(),
        };
        assert_eq!(
            check_error(Provider::OpenAi, "https://api.openai.com/v1", &rejected).render(),
            "The key was rejected: Incorrect API key provided."
        );
        let refused = Error::Network {
            msg: "connection refused".into(),
        };
        assert_eq!(
            check_error(Provider::Ollama, "http://localhost:11434", &refused).render(),
            "Ollama isn't reachable at http://localhost:11434. Is it running?"
        );
    }

    // ------------------------------------------------------------------------
    /// A harness with an empty vault open.
    fn with_vault(name: &str) -> Harness {
        Harness::with_vault(name, &[("Notes/.keep", "")])
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_ollama_account_is_stored_once_its_address_answers() {
        let mut h = with_vault("ai-connect");
        let address = FakeOllama::new(&["qwen3:8b", "llama3.2"]).start();
        let args = json!({ "provider": "ollama", "address": address });
        let sent = h.call_waiting("connect_ai", args);

        assert_eq!(shape(&sent), ["account", "reply"]);
        assert_eq!(sent[0]["data"]["kind"], "ollama");
        assert_eq!(sent[0]["data"]["status"], "running");
        let id = sent[1]["ok"]["id"].as_str().unwrap();
        assert_eq!(sent[0]["data"]["id"], id);
        let models: Vec<_> = sent[1]["ok"]["models"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect();
        assert_eq!(models, ["llama3.2", "qwen3:8b"]);
        let text = std::fs::read_to_string(h.vault().join(".avelor/accounts/ollama.yaml")).unwrap();
        assert!(text.contains(&address), "{text}");

        let sent = h.call_waiting("list_ai_models", json!({ "account": id }));
        assert_eq!(shape(&sent), ["account", "reply"]);
        assert_eq!(sent[1]["ok"]["models"].as_array().unwrap().len(), 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_check_lists_the_models_without_a_vault_and_stores_nothing() {
        let mut h = Harness::new("ai-check");
        let address = FakeOllama::new(&["gemma3:4b", "nomic-embed-text", "old", "qwen3:1.7b"])
            .telling("gemma3:4b", &["completion", "vision"])
            .telling("nomic-embed-text", &["embedding"])
            .telling("qwen3:1.7b", &["completion", "tools"])
            .start();
        let args = json!({ "provider": "ollama", "address": address });
        let sent = h.call_waiting("check_ai", args);

        assert_eq!(shape(&sent), ["reply"]);
        let models = sent[0]["ok"]["models"].as_array().unwrap();
        let images: Vec<_> = (models.iter())
            .map(|m| (m["id"].as_str().unwrap(), m["images"].as_bool()))
            .collect();
        assert_eq!(
            images,
            [
                ("gemma3:4b", Some(true)),
                ("old", None),
                ("qwen3:1.7b", Some(false))
            ]
        );
        assert!(h.app.ai.iter().next().is_none());

        let sent = h.call("check_ai", json!({ "provider": "openai" }));
        assert_eq!(shown(&sent[0]["err"]["text"]), "Enter the API key.");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_proposed_model_has_a_price_and_is_found_by_a_dated_id() {
        let proposed = proposed_models();
        assert_eq!(
            proposed.keys().copied().collect::<Vec<_>>(),
            ["anthropic", "gemini", "mistral", "openai"]
        );
        // A spend limit refuses a model without one.
        assert!(proposed.values().all(|model| model.price.is_some()));
        let client = |provider| Client::new(provider, None);
        assert!(client(Provider::Anthropic).proposes("claude-haiku-5-5"));
        assert!(client(Provider::Anthropic).proposes("claude-haiku-5-5-20261001"));
        assert!(!client(Provider::Anthropic).proposes("claude-haiku-5"));
        assert!(!client(Provider::Ollama).proposes("claude-haiku-5-5"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_address_that_does_not_answer_stores_nothing() {
        let mut h = with_vault("ai-refused");
        // Nothing listens on port 1: the tests' servers take free ports
        // (port 0), which a port freed for this test could become.
        let address = "http://127.0.0.1:1".to_string();
        let args = json!({ "provider": "ollama", "address": address });
        let sent = h.call_waiting("connect_ai", args);

        assert_eq!(shape(&sent), ["reply"]);
        assert_eq!(sent[0]["err"]["code"], "network");
        let message = format!("Ollama isn't reachable at {address}. Is it running?");
        assert_eq!(shown(&sent[0]["err"]["text"]), message);
        assert!(h.app.ai.iter().next().is_none());
        assert!(!h.vault().join(".avelor/accounts/ollama.yaml").exists());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_key_provider_needs_a_key_and_a_vault() {
        let mut h = Harness::new("ai-no-vault");
        let args = json!({ "provider": "openai", "key": "sk-0123456789abcdef" });
        let sent = h.call("connect_ai", args);
        assert_eq!(sent[0]["err"]["code"], "not_initialized");

        let mut h = with_vault("ai-no-key");
        let sent = h.call("connect_ai", json!({ "provider": "openai", "key": " " }));
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        assert_eq!(shown(&sent[0]["err"]["text"]), "Enter the API key.");
        let sent = h.call("connect_ai", json!({ "provider": "lmstudio" }));
        assert_eq!(sent[0]["err"]["code"], "bad_request");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn without_a_key_the_environment_s_is_checked_and_taken() {
        let mut h = with_vault("ai-env-key");
        // To Gemini's listing the fake's models are none that generate.
        let address = FakeOllama::new(&["qwen3:8b"]).start();
        let args = json!({ "provider": "gemini", "address": address });
        let sent = h.call("connect_ai", args.clone());
        assert_eq!(shown(&sent[0]["err"]["text"]), "Enter the API key.");

        h.app.env_keys = EnvKeys::holding(Provider::Gemini, "AIza-from-the-env-0123");
        let sent = h.call_waiting("connect_ai", args);
        assert_eq!(shape(&sent), ["account", "reply"]);
        let account = &sent[0]["data"];
        assert_eq!(account["status"], "connected");
        assert_eq!(account["key"], "AIz…0123");
        assert_eq!(account["variable"], "GEMINI_API_KEY");
        let keys = std::fs::read_dir(h.app.config.dir()).unwrap().flatten();
        let stored: Vec<_> = keys
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "key"))
            .collect();
        assert!(stored.is_empty(), "never written: {stored:?}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn settings_are_saved_and_pushed() {
        let id = "01a0e1cc-a24c-7490-82fe-e75669985b32";
        let ollama = format!("id: {id}\nollama:\n  custom: kept\n");
        let mut h = Harness::with_vault("ai-settings", &[(".avelor/accounts/ollama.yaml", ollama)]);
        let change = json!({
            "account": id,
            "offered": ["qwen", "llama", "qwen", ""],
            "spend_limit": 5,
        });
        let sent = h.call("set_ai_settings", change);

        assert_eq!(shape(&sent), ["account", "reply"]);
        assert_eq!(sent[0]["data"]["offered"], json!(["qwen", "llama"]));
        assert_eq!(sent[1]["ok"], Value::Null);
        let text = std::fs::read_to_string(h.vault().join(".avelor/accounts/ollama.yaml")).unwrap();
        assert!(
            text.contains("spend-limit: 5") && text.contains("custom: kept"),
            "{text}"
        );

        let sent = h.call(
            "set_ai_settings",
            json!({ "account": id, "spend_limit": 0 }),
        );
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        let unknown = Id::generate();
        let sent = h.call(
            "set_ai_settings",
            json!({ "account": unknown, "offered": ["x"] }),
        );
        assert_eq!(sent[0]["err"]["code"], "not_found");
        let sent = h.call("list_ai_models", json!({ "account": unknown }));
        assert_eq!(sent[0]["err"]["code"], "not_found");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_ollama_accounts_context_length_is_saved_unless_the_default() {
        let (ollama, openai) = (Id::generate(), Id::generate());
        let files = [
            (
                ".avelor/accounts/ollama.yaml",
                format!("id: {ollama}\nollama: {{}}\n"),
            ),
            (
                ".avelor/accounts/openai.yaml",
                format!("id: {openai}\nopenai: {{}}\n"),
            ),
        ];
        let mut h = Harness::with_vault("ai-context", &files);
        let file = h.vault().join(".avelor/accounts/ollama.yaml");
        let mut set = |account: Id, length: Value| {
            let args = json!({ "account": account, "context_length": length });
            let sent = h.call("set_ai_settings", args);
            let saved = std::fs::read_to_string(&file).unwrap();
            let line = saved.lines().find(|line| line.contains("context-length"));
            (sent, line.map(|line| line.trim().to_string()))
        };

        let (sent, line) = set(ollama, json!(32_768));
        assert_eq!(shape(&sent), ["account", "reply"]);
        assert_eq!(sent[0]["data"]["context_length"], 32_768);
        assert_eq!(line.as_deref(), Some("context-length: 32768"));
        let (sent, line) = set(ollama, json!("ollama"));
        assert_eq!(sent[0]["data"]["context_length"], "ollama");
        assert_eq!(line.as_deref(), Some("context-length: ollama"));

        // Refused, what was saved kept: too short, and not an Ollama's.
        let (sent, line) = set(ollama, json!(4096));
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        assert_eq!(line.as_deref(), Some("context-length: ollama"));
        let (sent, _) = set(openai, json!(32_768));
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        let (sent, _) = set(Id::generate(), json!(32_768));
        assert_eq!(sent[0]["err"]["code"], "not_found");

        let (sent, line) = set(ollama, json!(CONTEXT_TOKENS));
        assert_eq!(sent[0]["data"]["context_length"], CONTEXT_TOKENS);
        assert_eq!(line, None, "the default isn't written");
    }
}
