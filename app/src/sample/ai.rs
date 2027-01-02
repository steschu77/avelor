//! The AI set up in the sample, taken along into the user's own vault
//! (accounts.md#sample-ai), so that no key is typed twice.

use std::collections::BTreeMap;

use av_utils::error::Error;
use av_utils::id::Id;
use av_vault::schema::layout;
use serde::Serialize;
use serde_json::json;

use crate::ai::accounts::AiAccounts;
use crate::ai::policy;
use crate::app::App;
use crate::feature_settings::ModelChoice;
use crate::protocol::Req;
use crate::texts::Text;
use crate::vault_settings::{Picks, VaultSettings};
use crate::{accounts, ai, vault_settings};

// ----------------------------------------------------------------------------
/// The sample's accounts, and what it picked of them that works.
struct SampleAi {
    accounts: AiAccounts,
    picks: Picks,
}

// ----------------------------------------------------------------------------
/// What the page gets of one account: its provider, the models picked of it,
/// and whether they all run on this PC.
#[derive(Serialize)]
struct Use {
    provider: &'static str,
    models: Vec<String>,
    local: bool,
}

impl SampleAi {
    // ------------------------------------------------------------------------
    /// As the sample's copy has it; none without a copy, or if nothing it
    /// picked can be used.
    fn load(app: &App) -> Option<Self> {
        let copy = app.folders.sample_copy();
        if !copy.is_dir() {
            return None;
        }
        let folder = copy.join(layout::ACCOUNTS);
        let secrets = app.config.dir();
        let oauth = &app.sign_in.oauth;
        let (_, list) = accounts::load(&folder, secrets, oauth, &app.env_keys, &mut Vec::new());
        let accounts = AiAccounts::new(folder, secrets.to_path_buf(), list);
        let works = |choice: &ModelChoice| {
            accounts
                .resolve(Some(choice), Text::new("feature.conversations"))
                .is_ok()
        };
        let settings = VaultSettings::load(copy.join(layout::VAULT_SETTINGS));
        let picks = settings
            .picks()
            .map(|choice| works(&choice).then_some(choice));
        let any = picks.models().next().is_some();
        any.then_some(Self { accounts, picks })
    }

    // ------------------------------------------------------------------------
    fn uses(&self) -> Vec<Use> {
        let mut models: BTreeMap<Id, Vec<String>> = BTreeMap::new();
        for ModelChoice { account, model } in self.picks.models() {
            let of = models.entry(*account).or_default();
            if !of.contains(model) {
                of.push(model.clone());
            }
        }
        let uses = models.into_iter().filter_map(|(id, models)| {
            let account = self.accounts.get(id).ok()?;
            let (provider, address) = (account.provider(), account.address());
            let local = |model: &String| policy::is_local(provider, address, model);
            Some(Use {
                provider: provider.spec().key,
                local: models.iter().all(local),
                models,
            })
        });
        uses.collect()
    }
}

// ----------------------------------------------------------------------------
/// `sample_ai {}`: what `take_sample_ai` would take along, per account
/// `{provider, models, local}`, or null. No key is answered. Needs no vault:
/// it is asked before the user's own is made.
pub fn sample_ai(app: &App, req: Req) {
    req.ok(SampleAi::load(app).map(|sample| sample.uses()));
}

// ----------------------------------------------------------------------------
/// `take_sample_ai {}`: copy the accounts the sample's picks use into the open
/// vault, each under a new id, with its key and its limit but not what it
/// spent, and set the picks and the switches as the sample has them. All of it
/// or nothing. Answers `{id}`, an account's, after the `account` events and
/// `vault_settings`; `not_found` if there is nothing to take, and in the
/// sample itself.
pub fn take_sample_ai(app: &mut App, req: Req) {
    let sample = SampleAi::load(app).filter(|_| !app.in_sample());
    let Some(SampleAi { accounts, picks }) = sample else {
        return req.err(Error::NotFound);
    };
    let used = picks.models().map(|choice| choice.account);
    let taken = match app.ai.adopt(&accounts, used) {
        Ok(taken) => taken,
        Err(e) => return req.save_failed(e, Text::new("save.account")),
    };
    let picks = picks.map(|ModelChoice { account, model }| {
        let account = *taken.get(&account)?;
        Some(ModelChoice { account, model })
    });
    let first = picks.models().next().map(|choice| choice.account);
    if let Err(e) = app.settings.set_picks(picks) {
        app.ai.forget(taken.values());
        return req.save_failed(e, Text::new("save.vault_settings"));
    }
    log::info!("{} AI account(s) taken along from the sample", taken.len());
    for id in taken.values() {
        ai::post(app, *id);
    }
    vault_settings::post(app);
    req.ok(json!({ "id": first }));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    use av_llm::Provider;
    use serde_json::Value;

    use super::*;
    use crate::ai::accounts::EnvKeys;
    use crate::config::files::SecretFile;
    use crate::testing::{Harness, shape};

    const CLOUD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b31";
    const LOCAL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b32";
    const KEY: &str = "sk-from-the-sample-0123";

    // ------------------------------------------------------------------------
    /// A vault of the user's own open, and the sample's copy with `files`
    /// beside its two accounts, Anthropic's with a key if `key`.
    fn with_sample(name: &str, key: bool, settings: &str) -> Harness {
        let h = Harness::with_vault(name, &[("Notes/.keep", "")]);
        let accounts = h.app.folders.sample_copy().join(layout::ACCOUNTS);
        fs::create_dir_all(&accounts).unwrap();
        let cloud = format!(
            "id: {CLOUD}\nanthropic:\n  offered:\n    - claude-haiku-5-5\n  spend-limit: 10.0\n"
        );
        fs::write(accounts.join("anthropic.yaml"), cloud).unwrap();
        let spend = format!(
            "account: {CLOUD}\nmonths:\n  2026-10:\n    claude-haiku-5-5:\n      cost: 3.5\n"
        );
        fs::write(accounts.join("anthropic.spend.yaml"), spend).unwrap();
        let local = format!("id: {LOCAL}\nollama:\n  offered:\n    - qwen3:1.7b\n");
        fs::write(accounts.join("ollama.yaml"), local).unwrap();
        if key {
            let id = Id::parse(CLOUD).unwrap();
            let secret = SecretFile::of(h.app.config.dir(), id, "key");
            secret.write(KEY).unwrap();
        }
        let path = h.app.folders.sample_copy().join(layout::VAULT_SETTINGS);
        fs::write(path, settings).unwrap();
        h
    }

    // ------------------------------------------------------------------------
    /// Both accounts picked: Anthropic's for questions and scans, Ollama's for
    /// the analysis.
    fn both() -> String {
        let cloud = format!("{{account: {CLOUD}, model: claude-haiku-5-5}}");
        format!(
            "format: 1\nchat-model: {cloud}\nreading: {{auto: true, model: {cloud}}}\nanalysis: {{level: medium, auto: true, model: {{account: {LOCAL}, model: 'qwen3:1.7b'}}}}\n"
        )
    }

    // ------------------------------------------------------------------------
    fn offered(h: &mut Harness) -> Value {
        let sent = h.call("sample_ai", json!({}));
        assert!(!format!("{sent:?}").contains(KEY));
        sent[0]["ok"].clone()
    }

    // ------------------------------------------------------------------------
    /// The sample's files, and what the config folder holds.
    fn files(h: &Harness) -> BTreeMap<PathBuf, Vec<u8>> {
        let copy = h.app.folders.sample_copy().join(".avelor");
        let dirs = [copy.clone(), copy.join("accounts")];
        let entries = dirs.iter().flat_map(|dir| fs::read_dir(dir).unwrap());
        let paths = entries.map(|entry| entry.unwrap().path());
        paths
            .filter(|path| path.is_file())
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_the_sample_picked_is_taken_along_under_ids_of_its_own() {
        let mut h = with_sample("sample-ai", true, &both());
        let before = files(&h);
        let uses = json!([
            { "provider": "anthropic", "models": ["claude-haiku-5-5"], "local": false },
            { "provider": "ollama", "models": ["qwen3:1.7b"], "local": true },
        ]);
        assert_eq!(offered(&mut h), uses);

        let sent = h.call("take_sample_ai", json!({}));
        assert!(!format!("{sent:?}").contains(KEY));
        assert_eq!(
            shape(&sent),
            ["account", "account", "vault_settings", "reply"]
        );
        let [cloud, local] = [&sent[0]["data"], &sent[1]["data"]];
        assert!(cloud["id"] != CLOUD && local["id"] != LOCAL, "new ids");
        assert_eq!(cloud["status"], "connected");
        assert_eq!(cloud["spend_limit"], 10.0);
        assert_eq!(cloud["spent"]["cost"], 0.0, "each vault counts for itself");
        let choice = |of: &Value, model: &str| json!({ "account": of["id"], "model": model });
        let [haiku, qwen] = [
            choice(cloud, "claude-haiku-5-5"),
            choice(local, "qwen3:1.7b"),
        ];
        let settings = &sent[2]["data"];
        assert_eq!(settings["chat_model"], haiku);
        assert_eq!(settings["reading"], json!({ "auto": true, "model": haiku }));
        let analysis = json!({ "level": "medium", "auto": true, "model": qwen });
        assert_eq!(settings["analysis"], analysis);
        assert_eq!(sent[3]["ok"]["id"], cloud["id"]);

        let id: Id = serde_json::from_value(cloud["id"].clone()).unwrap();
        let stored = SecretFile::of(h.app.config.dir(), id, "key");
        assert_eq!(stored.read().unwrap(), KEY);
        let text = fs::read_to_string(h.vault().join(".avelor/accounts/anthropic.yaml")).unwrap();
        assert!(!text.contains(KEY), "never in the vault");
        assert_eq!(files(&h), before, "the sample keeps its own");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_environments_key_is_taken_not_stored() {
        let mut h = with_sample("sample-ai-env", false, &both());
        h.app.env_keys = EnvKeys::holding(Provider::Anthropic, KEY);
        let sent = h.call("take_sample_ai", json!({}));
        assert_eq!(sent[0]["data"]["variable"], "ANTHROPIC_API_KEY");
        let id: Id = serde_json::from_value(sent[0]["data"]["id"].clone()).unwrap();
        assert!(
            SecretFile::of(h.app.config.dir(), id, "key")
                .read()
                .is_err()
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn only_what_works_is_offered() {
        // Without its key, or disconnected, Anthropic's is left out.
        let mut h = with_sample("sample-ai-keyless", false, &both());
        let local = json!([{ "provider": "ollama", "models": ["qwen3:1.7b"], "local": true }]);
        assert_eq!(offered(&mut h), local);
        let sent = h.call("take_sample_ai", json!({}));
        assert_eq!(shape(&sent), ["account", "vault_settings", "reply"]);
        let settings = &sent[1]["data"];
        assert_eq!(settings["chat_model"], json!(null));
        assert_eq!(settings["reading"], json!({}), "no switch without a model");

        // Nothing picked, and no sample.
        let mut h = with_sample("sample-ai-none", true, "format: 1\n");
        assert_eq!(offered(&mut h), json!(null));
        let sent = h.call("take_sample_ai", json!({}));
        assert_eq!(sent[0]["err"]["code"], "not_found");
        let mut h = Harness::with_vault("sample-ai-no-copy", &[("Notes/.keep", "")]);
        assert_eq!(offered(&mut h), json!(null));
    }

    // ------------------------------------------------------------------------
    /// The first screen is opened over the sample too.
    #[test]
    fn the_sample_offers_its_ai_but_takes_none() {
        let mut h = with_sample("sample-ai-itself", true, &both());
        let copy = h.app.folders.sample_copy();
        crate::vaults::switch_to(&mut h.app, copy);
        h.wait_indexed();
        h.take();
        assert_eq!(offered(&mut h).as_array().map(Vec::len), Some(2));
        let sent = h.call("take_sample_ai", json!({}));
        assert_eq!(sent[0]["err"]["code"], "not_found");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_cant_be_written_leaves_nothing_behind() {
        let mut h = with_sample("sample-ai-failed", true, &both());
        let settings = h.vault().join(layout::VAULT_SETTINGS);
        let _ = fs::remove_file(&settings);
        fs::create_dir_all(settings.join("in the way")).unwrap();
        let sent = h.call("take_sample_ai", json!({}));
        assert_eq!(shape(&sent), ["reply"], "{sent:?}");
        assert_eq!(sent[0]["err"]["text"]["key"], "save.vault_settings");
        assert_eq!(h.app.ai.iter().count(), 0);
        let left = fs::read_dir(h.vault().join(layout::ACCOUNTS)).unwrap();
        assert_eq!(left.count(), 0);
        let keys = fs::read_dir(h.app.config.dir()).unwrap();
        let keys = keys.filter(|entry| {
            let path = entry.as_ref().unwrap().path();
            path.extension().is_some_and(|ext| ext == "key")
        });
        assert_eq!(keys.count(), 1, "the sample's own");
    }
}
