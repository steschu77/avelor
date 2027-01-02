//! AI accounts (accounts.md#ai-account-file): one YAML file per account in the
//! vault's `.avelor/accounts/`, its block named after the provider (`openai:`,
//! `ollama:`, …), and beside it what the account's calls cost per month
//! (`openai.spend.yaml`, accounts.md#spend-file). An API key is kept with
//! the app (accounts.md#secrets, `config::files::SecretFile`), or comes
//! from the environment (accounts.md#env-keys, `EnvKeys`). `AiAccounts`
//! holds the open vault's accounts; the rest of the app reaches them only
//! through it.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use av_llm::{Client, Ledger, PROVIDERS, Price, Provider, Totals};
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};

use crate::ai::{CONTEXT_TOKENS, policy};
use crate::config::files::{
    ConnectionStatus, SecretFile, free_stem, remove_if_exists, secret_hint, write_yaml,
};
use crate::feature_settings::ModelChoice;
use crate::texts::{self, Text};

/// The extension of an AI account's secret, its API key.
const KEY: &str = "key";

/// The extension of the file beside an account file that holds what its
/// calls cost (`openai.yaml` → `openai.spend.yaml`).
const SPEND: &str = "spend.yaml";

// ----------------------------------------------------------------------------
/// What an account's calls to one model added up to in one month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct ModelSpend {
    pub calls: u64,
    /// Calls whose price was unknown (not in `cost`).
    pub unpriced_calls: u64,
    /// USD, of the calls whose price was known.
    pub cost: f64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

impl ModelSpend {
    // ------------------------------------------------------------------------
    fn add(&mut self, totals: &Totals) {
        self.calls += totals.calls;
        self.unpriced_calls += totals.unpriced_calls;
        self.cost += totals.cost;
        let usage = &totals.usage;
        self.input += usage.input;
        self.output += usage.output;
        self.cache_read += usage.cache_read;
        self.cache_write += usage.cache_write;
        self.reasoning += usage.reasoning;
    }
}

/// Per month (UTC, `2026-10`), per model id.
type Months = BTreeMap<String, BTreeMap<String, ModelSpend>>;

// ----------------------------------------------------------------------------
/// The spend file: the account it belongs to (a file left by a removed
/// account isn't taken over by a new one of the same name), and its months.
#[derive(Serialize, Deserialize)]
struct SpendFile {
    account: Id,
    #[serde(default)]
    months: Months,
}

// ----------------------------------------------------------------------------
/// The month `now` is in, as the spend file names it: `2026-10`, in UTC as
/// the providers bill.
fn month_of(now: DateTime) -> String {
    let (year, month, _) = now.date.to_ymd();
    format!("{year:04}-{month:02}")
}

// ----------------------------------------------------------------------------
/// The account and model of a feature's pick (`AiAccounts::choose`), with a
/// client for them.
#[derive(Clone)]
pub struct Resolved {
    pub account: Id,
    pub model: String,
    pub client: Client,
    pub provider: Provider,
    /// Where the API lives, for the words of a failure.
    pub address: String,
}

impl Resolved {
    // ------------------------------------------------------------------------
    pub fn choice(&self) -> ModelChoice {
        ModelChoice {
            account: self.account,
            model: self.model.clone(),
        }
    }
}

// ----------------------------------------------------------------------------
/// Why a use can't go to the AI: the error, and the host's words for the
/// page (`Req::fail`).
#[derive(Debug)]
pub struct Refusal {
    pub error: Error,
    pub text: Text,
}

// ----------------------------------------------------------------------------
/// How long a context Ollama runs an account's models with: in the account
/// file and on the page a number, or `ollama`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextLength {
    /// As set in Ollama.
    Ollama,
    #[serde(untagged)]
    Tokens(u32),
}

impl ContextLength {
    /// An account's that names none.
    pub const DEFAULT: Self = Self::Tokens(CONTEXT_TOKENS);
}

// ----------------------------------------------------------------------------
/// An account's API key, and where it comes from.
#[derive(Clone)]
pub enum Key {
    /// Kept with the app (`<id>.key`, accounts.md#secrets).
    Stored(String),
    /// Its provider's environment variable's (accounts.md#env-keys): never
    /// written.
    Variable(String),
}

impl Key {
    // ------------------------------------------------------------------------
    pub fn text(&self) -> &str {
        match self {
            Key::Stored(key) | Key::Variable(key) => key,
        }
    }
}

// ----------------------------------------------------------------------------
/// The API keys the providers' environment variables held when the app
/// started (`ProviderSpec::variable`, accounts.md#env-keys): a running
/// program's environment doesn't change from outside. Tests get none
/// unless they give one.
#[derive(Debug, Clone, Default)]
pub struct EnvKeys(BTreeMap<Provider, String>);

// ----------------------------------------------------------------------------
/// What the page gets per key provider (`ready`): its variable, and the
/// ends of the key it holds, if it is set.
#[derive(Serialize)]
pub struct EnvKeyMeta {
    pub variable: &'static str,
    pub key: Option<String>,
}

impl EnvKeys {
    // ------------------------------------------------------------------------
    /// The variables that are set, not empty; their names are logged.
    pub fn read() -> Self {
        let keys: BTreeMap<Provider, String> = (PROVIDERS.iter())
            .filter_map(|spec| {
                let key = std::env::var(spec.variable?).ok()?;
                let key = key.trim();
                (!key.is_empty()).then(|| (spec.provider, key.to_string()))
            })
            .collect();
        let names: Vec<_> = keys.keys().filter_map(|p| p.spec().variable).collect();
        if !names.is_empty() {
            log::info!("AI keys in the environment: {}", names.join(", "));
        }
        Self(keys)
    }

    // ------------------------------------------------------------------------
    fn get(&self, provider: Provider) -> Option<&str> {
        self.0.get(&provider).map(String::as_str)
    }

    // ------------------------------------------------------------------------
    /// The key of `provider`'s variable, for an account that has none.
    pub fn key(&self, provider: Provider) -> Option<Key> {
        self.get(provider).map(|key| Key::Variable(key.to_string()))
    }

    // ------------------------------------------------------------------------
    /// Per key provider (`anthropic`, …), its variable and its key's ends.
    pub fn meta(&self) -> BTreeMap<&'static str, EnvKeyMeta> {
        (PROVIDERS.iter())
            .filter_map(|spec| {
                let meta = EnvKeyMeta {
                    variable: spec.variable?,
                    key: self.get(spec.provider).map(secret_hint),
                };
                Some((spec.key, meta))
            })
            .collect()
    }
}

#[cfg(test)]
impl EnvKeys {
    // ------------------------------------------------------------------------
    /// As if `provider`'s variable held `key`.
    pub fn holding(provider: Provider, key: &str) -> Self {
        Self(BTreeMap::from([(provider, key.to_string())]))
    }
}

// ----------------------------------------------------------------------------
/// An AI account's block. Unknown keys are kept, so hand-added settings
/// survive the app rewriting the file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct AiSettings {
    /// Where the API lives, if not at the provider's default address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The models offered wherever a model is picked, as the page sends
    /// them: in the provider's listing order, then those it no longer lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offered: Vec<String>,
    /// USD a month.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend_limit: Option<f64>,
    /// Ollama's, if not `ContextLength::DEFAULT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<ContextLength>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected: Option<DateTime>,
    /// When the key was forgotten: the account is meant to have none.
    /// Without it, a missing key means a new key is needed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disconnected: Option<DateTime>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

// ----------------------------------------------------------------------------
/// A configured AI account, with its key once decrypted. Clones share the
/// ledger.
#[derive(Clone)]
pub struct AiAccount {
    /// The account file.
    path: PathBuf,
    id: Id,
    provider: Provider,
    /// The block's key as found (`claude` stays `claude`).
    kind_key: String,
    settings: AiSettings,
    /// The file's other top-level keys, kept as they are.
    rest: Mapping,
    /// `None`: no key (see `status`), or no stored key can be read (e.g. the
    /// vault was opened on another computer) and the environment has none.
    key: Option<Key>,
    /// Ollama: whether the last model listing reached the server; `None`
    /// until one ran.
    reachable: Option<bool>,
    /// What the account's clients record, from their workers, until
    /// `take_spend` moves it into `spend`.
    ledger: Arc<Ledger>,
    /// What the account's calls cost, as in its spend file.
    spend: Months,
}

// ----------------------------------------------------------------------------
/// What a key or an address is checked and stored for.
#[derive(Debug, Clone, Copy)]
pub enum ConnectTo {
    Account(Id),
    /// A new account of a provider.
    New(Provider),
}

// ----------------------------------------------------------------------------
/// Whether an AI account can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AiStatus {
    /// Of a provider with a key.
    Key(ConnectionStatus),
    /// Of a server that takes none (Ollama).
    Server(ServerStatus),
}

// ----------------------------------------------------------------------------
/// Whether a server answered when it was last asked for its models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerStatus {
    Running,
    #[serde(rename = "not running")]
    NotRunning,
    /// Not asked yet.
    Unknown,
}

// ----------------------------------------------------------------------------
/// What the page gets per AI account (the `account` event).
#[derive(Serialize)]
pub struct AiAccountMeta<'a> {
    pub id: Id,
    pub kind: &'static str,
    /// The key's first and last characters (`sk-…4f2a`), if there is one.
    pub key: Option<String>,
    /// The environment variable the key comes from; `None` for a stored
    /// key.
    pub variable: Option<&'static str>,
    pub address: &'a str,
    /// See `AiAccount::status`.
    pub status: AiStatus,
    pub connected: Option<DateTime>,
    pub offered: &'a [String],
    /// The offered models' prices, where known (`Client::price`): what the
    /// pickers show beside them.
    pub prices: BTreeMap<&'a str, PriceEntry>,
    pub spend_limit: Option<f64>,
    /// Ollama's only.
    pub context_length: Option<ContextLength>,
    pub spent: Spent,
}

// ----------------------------------------------------------------------------
/// A model's price for the page: USD per million tokens.
#[derive(Serialize)]
pub struct PriceEntry {
    pub input: f64,
    pub output: f64,
}

impl From<Price> for PriceEntry {
    // ------------------------------------------------------------------------
    fn from(price: Price) -> Self {
        PriceEntry {
            input: price.input,
            output: price.output,
        }
    }
}

// ----------------------------------------------------------------------------
/// What the account's calls cost this month.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Spent {
    /// USD, of the calls whose price was known.
    pub cost: f64,
    pub calls: u64,
    /// Calls whose price was unknown (not in `cost`).
    pub unpriced: u64,
}

impl AiAccount {
    // ------------------------------------------------------------------------
    /// A new, unsaved account of `provider`, in the first free file of
    /// `folder`: `openai.yaml`, then `openai_2.yaml`, …
    pub fn new(folder: &Path, provider: Provider) -> Self {
        let kind = provider.as_str();
        let stem = free_stem(folder, kind, &["yaml"]);
        Self {
            path: folder.join(format!("{stem}.yaml")),
            id: Id::generate(),
            provider,
            kind_key: kind.to_string(),
            settings: AiSettings {
                connected: Some(DateTime::now()),
                ..AiSettings::default()
            },
            rest: Mapping::new(),
            key: None,
            reachable: None,
            ledger: Arc::new(Ledger::new()),
            spend: Months::new(),
        }
    }

    // ------------------------------------------------------------------------
    pub fn id(&self) -> Id {
        self.id
    }

    // ------------------------------------------------------------------------
    pub fn provider(&self) -> Provider {
        self.provider
    }

    // ------------------------------------------------------------------------
    /// Whether the account works with an API key; Ollama is addressed
    /// instead.
    pub fn uses_key(&self) -> bool {
        self.provider.spec().needs_key
    }

    // ------------------------------------------------------------------------
    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    // ------------------------------------------------------------------------
    /// Where the API lives.
    pub fn address(&self) -> &str {
        self.settings
            .address
            .as_deref()
            .unwrap_or(self.provider.spec().default_url)
    }

    // ------------------------------------------------------------------------
    /// A client for the account's key and address, recording into the
    /// account's ledger.
    pub fn client(&self) -> Client {
        let key = self.key.as_ref().map(|key| key.text().to_string());
        candidate(self.provider, key, self.address()).with_ledger(Arc::clone(&self.ledger))
    }

    // ------------------------------------------------------------------------
    /// An Ollama account's context length; `None` for another provider's.
    fn context_length(&self) -> Option<ContextLength> {
        let length = self.settings.context_length;
        (self.provider == Provider::Ollama).then(|| length.unwrap_or(ContextLength::DEFAULT))
    }

    // ------------------------------------------------------------------------
    /// The tokens of context to ask for with `model`; `None` where it isn't
    /// ours to say: another provider's model, one left to Ollama's setting,
    /// or one ollama.com runs, at its maximum.
    fn context(&self, model: &str) -> Option<u32> {
        match self.context_length()? {
            ContextLength::Tokens(tokens) if !policy::on_ollama_com(self.address(), model) => {
                Some(tokens)
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------------------
    /// Take a checked key (`None` keeps the current one) and address
    /// (`None` keeps it; the provider's default address is not written).
    fn set_credentials(&mut self, key: Option<Key>, address: Option<String>) {
        if let Some(key) = key {
            self.key = Some(key);
            self.settings.disconnected = None;
        }
        if let Some(address) = address {
            let default = address == self.provider.spec().default_url;
            self.settings.address = (!default).then_some(address);
        }
    }

    // ------------------------------------------------------------------------
    /// The environment variable the key comes from, if it isn't stored.
    fn variable(&self) -> Option<&'static str> {
        match self.key {
            Some(Key::Variable(_)) => self.provider.spec().variable,
            _ => None,
        }
    }

    // ------------------------------------------------------------------------
    pub fn status(&self) -> AiStatus {
        if !self.uses_key() {
            return AiStatus::Server(match self.reachable {
                Some(true) => ServerStatus::Running,
                Some(false) => ServerStatus::NotRunning,
                None => ServerStatus::Unknown,
            });
        }
        let disconnected = self.settings.disconnected.is_some();
        AiStatus::Key(ConnectionStatus::of(self.key.is_some(), disconnected))
    }

    // ------------------------------------------------------------------------
    pub fn meta(&self) -> AiAccountMeta<'_> {
        let client = candidate(self.provider, None, self.address());
        let prices = (self.settings.offered.iter())
            .filter_map(|model| Some((model.as_str(), client.price(model)?.into())))
            .collect();
        AiAccountMeta {
            id: self.id,
            kind: self.provider.as_str(),
            key: self.key.as_ref().map(|key| secret_hint(key.text())),
            variable: self.variable(),
            address: self.address(),
            status: self.status(),
            connected: self.settings.connected,
            offered: &self.settings.offered,
            prices,
            spend_limit: self.settings.spend_limit,
            context_length: self.context_length(),
            spent: self.spent(&month_of(DateTime::now())),
        }
    }

    // ------------------------------------------------------------------------
    /// What the calls of `month` cost, all models together.
    pub fn spent(&self, month: &str) -> Spent {
        let models = self.spend.get(month).into_iter().flat_map(|m| m.values());
        models.fold(Spent::default(), |mut spent, model| {
            spent.cost += model.cost;
            spent.calls += model.calls;
            spent.unpriced += model.unpriced_calls;
            spent
        })
    }

    // ------------------------------------------------------------------------
    /// Refuse a call to `model` once the account has spent its limit in
    /// `month`, or under a limit if the model has no price to count.
    fn check_limit(&self, model: &str, month: &str) -> std::result::Result<(), Refusal> {
        let Some(limit) = self.settings.spend_limit else {
            return Ok(());
        };
        let text = if self.client().price(model).is_none() {
            Text::new("ai.unpriced_under_limit").arg("model", model)
        } else if self.spent(month).cost >= limit {
            let name = self.provider.spec().display;
            let text = Text::new("ai.spend_limit_reached").arg("name", name);
            text.arg("limit", texts::money(limit, "USD"))
        } else {
            return Ok(());
        };
        let error = Error::SpendLimit;
        Err(Refusal { error, text })
    }

    // ------------------------------------------------------------------------
    /// Whether it can be called: Ollama always, a key provider with its key.
    fn usable(&self) -> bool {
        !self.uses_key() || self.has_key()
    }

    // ------------------------------------------------------------------------
    /// Move what the clients recorded since the last time into `month`;
    /// whether there was anything.
    fn take_spend(&mut self, month: &str) -> bool {
        let drained = self.ledger.drain();
        if drained.is_empty() {
            return false;
        }
        let models = self.spend.entry(month.to_string()).or_default();
        for entry in drained {
            models.entry(entry.model).or_default().add(&entry.totals);
        }
        true
    }

    // ------------------------------------------------------------------------
    /// The spend file beside the account file.
    fn spend_path(&self) -> PathBuf {
        self.path.with_extension(SPEND)
    }

    // ------------------------------------------------------------------------
    fn save_spend(&self) -> Result<()> {
        let file = SpendFile {
            account: self.id,
            months: self.spend.clone(),
        };
        write_yaml(&self.spend_path(), &file)
    }

    // ------------------------------------------------------------------------
    fn secret(&self, secrets: &Path) -> SecretFile {
        SecretFile::of(secrets, self.id, KEY)
    }

    // ------------------------------------------------------------------------
    /// The file's content: `id`, the provider block, then the other keys.
    fn to_mapping(&self, settings: &AiSettings) -> Result<Mapping> {
        let mut map = Mapping::new();
        map.insert("id".into(), serde_yaml_ng::to_value(self.id)?);
        map.insert(
            self.kind_key.as_str().into(),
            serde_yaml_ng::to_value(settings)?,
        );
        for (k, v) in &self.rest {
            map.insert(k.clone(), v.clone());
        }
        Ok(map)
    }

    // ------------------------------------------------------------------------
    /// Write a stored key (encrypted, to `secrets`) first, then the account
    /// file, so a crash in between never leaves a connected file without
    /// its key.
    fn save(&self, secrets: &Path) -> Result<()> {
        if let Some(Key::Stored(key)) = &self.key {
            self.secret(secrets).write(key)?;
        }
        write_yaml(&self.path, &self.to_mapping(&self.settings)?)?;
        log::info!("Saved AI account {}", self.path.display());
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// Forget the key but keep the account (and its id, and what it spent),
    /// marked `disconnected`. Nothing changes if writing the file fails.
    fn disconnect(&mut self, secrets: &Path) -> Result<()> {
        let mut settings = self.settings.clone();
        settings.disconnected = Some(DateTime::now());
        write_yaml(&self.path, &self.to_mapping(&settings)?)?;
        self.settings = settings;
        self.key = None;
        self.secret(secrets).remove()?;
        log::info!("Disconnected AI account {}", self.path.display());
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// Delete the account file, its spend file, and its key if there is
    /// one.
    fn remove(&self, secrets: &Path) -> Result<()> {
        remove_if_exists(&self.path)?;
        remove_if_exists(&self.spend_path())?;
        self.secret(secrets).remove()?;
        log::info!("Removed AI account {}", self.path.display());
        Ok(())
    }
}

// ----------------------------------------------------------------------------
/// A client for `provider` at `address`, e.g. to check a key before it is
/// stored.
pub fn candidate(provider: Provider, key: Option<String>, address: &str) -> Client {
    Client::new(provider, key).with_base_url(address)
}

// ----------------------------------------------------------------------------
/// The provider block's key of an account file's top level, if it is an AI
/// account's: a provider's key or alias (`claude` is Anthropic).
pub(crate) fn kind_of(map: &Mapping) -> Option<&'static str> {
    PROVIDERS
        .iter()
        .flat_map(|spec| std::iter::once(&spec.key).chain(spec.aliases))
        .copied()
        .find(|kind| map.contains_key(*kind))
}

// ----------------------------------------------------------------------------
/// Whether `path` is an AI account's spend file (`openai.spend.yaml`), not
/// an account file.
pub(crate) fn is_spend_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.to_ascii_lowercase().ends_with(&format!(".{SPEND}")))
}

// ----------------------------------------------------------------------------
/// The months of the spend file `path`, if it belongs to the account `id`.
/// A file that doesn't parse or names another account is logged, and
/// replaced on the next save.
fn load_spend(path: &Path, id: Id) -> Months {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Months::new(),
        Err(e) => {
            log::warn!("Could not read {}: {e}", path.display());
            return Months::new();
        }
    };
    match serde_yaml_ng::from_str::<SpendFile>(&text) {
        Ok(file) if file.account == id => file.months,
        Ok(file) => {
            let other = file.account;
            log::warn!("{} is account {other}'s, not {id}'s", path.display());
            Months::new()
        }
        Err(e) => {
            log::warn!("Could not read {}: {e}", path.display());
            Months::new()
        }
    }
}

// ----------------------------------------------------------------------------
/// The AI account in `path` (`map`, its parsed top level, with the block
/// `kind_key`), its key in `secrets`; without one that reads, the key of
/// its variable in `env`, unless it was disconnected.
pub(crate) fn load(
    path: &Path,
    mut map: Mapping,
    kind_key: &str,
    secrets: &Path,
    env: &EnvKeys,
) -> Result<AiAccount> {
    let provider: Provider = kind_key.parse()?;
    let block = map.shift_remove(kind_key).unwrap_or_default();
    let id = map.shift_remove("id").ok_or(Error::InvalidArgument {
        arg: "id".to_string(),
    })?;
    let id: Id = serde_yaml_ng::from_value(id)?;
    let settings: AiSettings = match block {
        Value::Null => AiSettings::default(),
        block => serde_yaml_ng::from_value(block)?,
    };

    let mut account = AiAccount {
        path: path.to_path_buf(),
        id,
        provider,
        kind_key: kind_key.to_string(),
        settings,
        rest: map,
        key: None,
        reachable: None,
        ledger: Arc::new(Ledger::new()),
        spend: Months::new(),
    };
    account.spend = load_spend(&account.spend_path(), id);
    let secret = account.secret(secrets);
    if account.uses_key() {
        match secret.read() {
            Ok(key) => account.key = Some(Key::Stored(key)),
            Err(_) if account.settings.disconnected.is_some() => {}
            Err(e) => match env.key(provider) {
                Some(key) => {
                    account.key = Some(key);
                    let variable = account.variable().unwrap_or_default();
                    log::info!(
                        "AI account {} takes its key from {variable}",
                        path.display()
                    );
                }
                None => log::warn!("AI account {} needs a new key: {e}", path.display()),
            },
        }
    }
    log::info!(
        "Loaded AI account {} ({provider}, {:?})",
        path.display(),
        account.status()
    );
    Ok(account)
}

// ----------------------------------------------------------------------------
/// The open vault's AI accounts: their files in `folder` (the vault's
/// `.avelor/accounts`), their keys in `secrets` (the config folder). Without a
/// vault it is empty, and nothing can be added.
#[derive(Default)]
pub struct AiAccounts {
    folder: PathBuf,
    secrets: PathBuf,
    list: Vec<AiAccount>,
}

impl AiAccounts {
    // ------------------------------------------------------------------------
    pub fn new(folder: PathBuf, secrets: PathBuf, list: Vec<AiAccount>) -> Self {
        Self {
            folder,
            secrets,
            list,
        }
    }

    // ------------------------------------------------------------------------
    pub fn iter(&self) -> std::slice::Iter<'_, AiAccount> {
        self.list.iter()
    }

    // ------------------------------------------------------------------------
    /// The account `id`; `NotFound` if there is none.
    pub fn get(&self, id: Id) -> Result<&AiAccount> {
        self.list
            .iter()
            .find(|a| a.id() == id)
            .ok_or(Error::NotFound)
    }

    // ------------------------------------------------------------------------
    pub fn contains(&self, id: Id) -> bool {
        self.get(id).is_ok()
    }

    // ------------------------------------------------------------------------
    /// Where the accounts are kept: the open vault's `.avelor/accounts`; empty
    /// without a vault.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    // ------------------------------------------------------------------------
    fn index(&self, id: Id) -> Result<usize> {
        self.list
            .iter()
            .position(|a| a.id() == id)
            .ok_or(Error::NotFound)
    }

    // ------------------------------------------------------------------------
    /// Store a checked key and/or address (`None` keeps the account's) for
    /// `target`; its account's id. A key from the environment is taken, not
    /// stored. A failed save leaves the accounts as they were.
    pub fn connect(
        &mut self,
        target: ConnectTo,
        key: Option<Key>,
        address: Option<String>,
    ) -> Result<Id> {
        let (index, mut account) = match target {
            ConnectTo::Account(id) => {
                let index = self.index(id)?;
                (Some(index), self.list[index].clone())
            }
            ConnectTo::New(_) if self.folder.as_os_str().is_empty() => {
                return Err(Error::InvalidPath {
                    path: PathBuf::new(),
                });
            }
            ConnectTo::New(provider) => (None, AiAccount::new(&self.folder, provider)),
        };
        account.set_credentials(key, address);
        account.reachable = Some(true);
        account.save(&self.secrets)?;
        let id = account.id();
        match index {
            Some(index) => self.list[index] = account,
            None => self.list.push(account),
        }
        Ok(id)
    }

    // ------------------------------------------------------------------------
    /// Add a copy of each of the accounts `ids` of `other`, with its settings
    /// and its key but nothing spent; the copies' ids, by the account's. All of
    /// them or none.
    pub fn adopt(
        &mut self,
        other: &Self,
        ids: impl Iterator<Item = Id>,
    ) -> Result<BTreeMap<Id, Id>> {
        let mut copies = BTreeMap::new();
        for id in ids {
            if copies.contains_key(&id) {
                continue;
            }
            match other.get(id).and_then(|account| self.add_copy(account)) {
                Ok(copy) => copies.insert(id, copy),
                Err(e) => {
                    self.forget(copies.values());
                    return Err(e);
                }
            };
        }
        Ok(copies)
    }

    // ------------------------------------------------------------------------
    fn add_copy(&mut self, account: &AiAccount) -> Result<Id> {
        let mut copy = AiAccount::new(&self.folder, account.provider);
        copy.settings = AiSettings {
            connected: copy.settings.connected,
            ..account.settings.clone()
        };
        copy.key = account.key.clone();
        let saved = copy.save(&self.secrets);
        let id = copy.id();
        self.list.push(copy);
        if let Err(e) = saved {
            self.forget([id].iter());
            return Err(e);
        }
        Ok(id)
    }

    // ------------------------------------------------------------------------
    /// Take the accounts `ids` back, with their files and keys; what can't be
    /// deleted is logged.
    pub fn forget<'a>(&mut self, ids: impl Iterator<Item = &'a Id>) {
        for id in ids {
            let Ok(index) = self.index(*id) else { continue };
            if let Err(e) = self.list.remove(index).remove(&self.secrets) {
                log::warn!("Could not remove the AI account {id}: {e}");
            }
        }
    }

    // ------------------------------------------------------------------------
    /// Change the settings of the account `id` with `f`, and save them; a
    /// failed save leaves them as they were.
    pub fn update(&mut self, id: Id, f: impl FnOnce(&mut AiSettings)) -> Result<()> {
        let index = self.index(id)?;
        let account = &mut self.list[index];
        let before = account.settings.clone();
        f(&mut account.settings);
        if let Err(e) = account.save(&self.secrets) {
            account.settings = before;
            return Err(e);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// Whether the last model listing of the account `id` reached its
    /// server (an Ollama account's status).
    pub fn set_reachable(&mut self, id: Id, reachable: bool) {
        if let Ok(index) = self.index(id) {
            self.list[index].reachable = Some(reachable);
        }
    }

    // ------------------------------------------------------------------------
    /// Forget the key of the account `id`, keep the account: marked
    /// `disconnected`.
    pub fn disconnect(&mut self, id: Id) -> Result<()> {
        let index = self.index(id)?;
        self.list[index].disconnect(&self.secrets)
    }

    // ------------------------------------------------------------------------
    /// Forget the account `id`, which must have no key (Ollama has none):
    /// its files are deleted.
    pub fn remove(&mut self, id: Id) -> Result<()> {
        let index = self.index(id)?;
        let account = &self.list[index];
        if account.uses_key() && account.has_key() {
            let what = "removing an account with a key (disconnect it first)".to_string();
            return Err(Error::Unsupported { what });
        }
        account.remove(&self.secrets)?;
        self.list.remove(index);
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// The account, model and client of `choice`, the model a feature picked
    /// for `what` ("conversations", "OCR"; accounts.md#model-choice), as the
    /// page's `aiModelOf` shows it. Refused in words if nothing is picked, the
    /// account is gone or has no key, the model isn't offered any more, or the
    /// spend limit refuses it (`check_limit`). No other model is ever tried:
    /// it could send the text elsewhere.
    pub fn choose(
        &self,
        choice: Option<&ModelChoice>,
        what: Text,
        now: DateTime,
    ) -> std::result::Result<Resolved, Refusal> {
        let resolved = self.resolve(choice, what)?;
        self.check_limit(&resolved.choice(), now)?;
        Ok(resolved)
    }

    // ------------------------------------------------------------------------
    /// As `choose`, whatever the account has spent: for a file read without
    /// asking the model.
    pub fn resolve(
        &self,
        choice: Option<&ModelChoice>,
        what: Text,
    ) -> std::result::Result<Resolved, Refusal> {
        let refuse = |error, text: Text| {
            let text = text.arg("feature", what.clone());
            Err(Refusal { error, text })
        };
        let no_model = || Error::InvalidArgument {
            arg: "model".to_string(),
        };
        let Some(choice) = choice else {
            if self.list.is_empty() {
                return refuse(Error::NotConnected, Text::new("ai.add_provider"));
            }
            return refuse(no_model(), Text::new("ai.pick_model"));
        };
        let Ok(account) = self.get(choice.account) else {
            return refuse(no_model(), Text::new("ai.picked_account_gone"));
        };
        if !account.usable() {
            let name = account.provider().spec().display;
            return refuse(
                Error::NotConnected,
                Text::new("ai.key_again").arg("name", name),
            );
        }
        let model = &choice.model;
        if !account.settings.offered.contains(model) {
            let text = Text::new("ai.not_offered").arg("model", model.as_str());
            return refuse(no_model(), text);
        }
        Ok(Resolved {
            account: account.id(),
            model: model.clone(),
            client: account.client().with_context(account.context(model)),
            provider: account.provider(),
            address: account.address().to_string(),
        })
    }

    // ------------------------------------------------------------------------
    /// Whether the account and model of `ai` may still be called in the
    /// month of `now`: refused once the account has reached its spend limit,
    /// or under a limit if the model has no price (`SpendLimit`), or if the
    /// account is gone (`NotFound`).
    pub fn check_limit(&self, ai: &ModelChoice, now: DateTime) -> std::result::Result<(), Refusal> {
        let account = self.get(ai.account).map_err(|error| Refusal {
            error,
            text: Text::new("ai.account_gone"),
        })?;
        account.check_limit(&ai.model, &month_of(now))
    }

    // ------------------------------------------------------------------------
    /// Add what the clients of the account `id` recorded since the last time
    /// to this month, and save its spend file. A failed save keeps it in
    /// memory, for the next one.
    pub fn record_spend(&mut self, id: Id) -> Result<()> {
        let index = self.index(id)?;
        let account = &mut self.list[index];
        if !account.take_spend(&month_of(DateTime::now())) {
            return Ok(());
        }
        account.save_spend()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const OPENAI: &str = "id: 01a0e1cc-a24c-7490-82fe-e75669985b30
openai:
  offered:
    - gpt-5-mini
    - gpt-5-nano
  spend-limit: 10.0
  connected: 2026-09-30T10:00:00Z
  custom: kept
note: top-level kept
";

    // ------------------------------------------------------------------------
    struct Dirs {
        root: PathBuf,
        folder: PathBuf,
        secrets: PathBuf,
    }

    impl Dirs {
        // --------------------------------------------------------------------
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("avelor-ai-test-{}", Id::generate()));
            let (folder, secrets) = (root.join("accounts"), root.join("config"));
            fs::create_dir_all(&folder).unwrap();
            fs::create_dir_all(&secrets).unwrap();
            Self {
                root,
                folder,
                secrets,
            }
        }

        // --------------------------------------------------------------------
        fn load(&self, name: &str) -> AiAccount {
            self.load_with(name, &EnvKeys::default())
        }

        // --------------------------------------------------------------------
        fn load_with(&self, name: &str, env: &EnvKeys) -> AiAccount {
            let path = self.folder.join(name);
            let text = fs::read_to_string(&path).unwrap();
            let Value::Mapping(map) = serde_yaml_ng::from_str(&text).unwrap() else {
                panic!("not a mapping");
            };
            let kind = kind_of(&map).unwrap();
            load(&path, map, kind, &self.secrets, env).unwrap()
        }

        // --------------------------------------------------------------------
        fn key(&self, id: Id) -> PathBuf {
            self.secrets.join(format!("{id}.key"))
        }
    }

    impl Drop for Dirs {
        // --------------------------------------------------------------------
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn save_keeps_unknown_keys_and_the_key_stays_out_of_the_yaml() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let mut account = dirs.load("openai.yaml");
        assert_eq!(
            account.status(),
            AiStatus::Key(ConnectionStatus::Reconnect),
            "no key, no mark"
        );
        account.set_credentials(Some(Key::Stored("sk-new-key-0123456789".into())), None);
        account.settings.offered.push("gpt-5".into());
        account.save(&dirs.secrets).unwrap();

        let text = fs::read_to_string(dirs.folder.join("openai.yaml")).unwrap();
        let again = dirs.load("openai.yaml");

        assert!(text.starts_with("id: "), "{text}");
        assert!(text.contains("custom: kept") && text.contains("note: top-level kept"));
        assert!(!text.contains("sk-new"), "the key never enters the YAML");
        assert!(
            dirs.key(account.id()).exists(),
            "the key is named by the id"
        );
        assert_eq!(again.id(), account.id());
        assert_eq!(
            again.key.as_ref().map(Key::text),
            Some("sk-new-key-0123456789")
        );
        assert_eq!(again.status(), AiStatus::Key(ConnectionStatus::Connected));
        assert_eq!(
            again.settings.offered.last().map(String::as_str),
            Some("gpt-5")
        );
        assert_eq!(again.settings.spend_limit, Some(10.0));
        assert_eq!(again.meta().key.as_deref(), Some("sk-…6789"));
        assert_eq!(again.meta().variable, None, "stored");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_environment_s_key_fills_in_where_none_is_stored() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let env = EnvKeys::holding(Provider::OpenAi, "sk-from-the-env-0123");
        let mut account = dirs.load_with("openai.yaml", &env);
        assert_eq!(account.status(), AiStatus::Key(ConnectionStatus::Connected));
        let meta = account.meta();
        assert_eq!(meta.key.as_deref(), Some("sk-…0123"));
        assert_eq!(meta.variable, Some("OPENAI_API_KEY"));

        account.settings.offered.push("gpt-5".into());
        account.save(&dirs.secrets).unwrap();
        let text = fs::read_to_string(dirs.folder.join("openai.yaml")).unwrap();
        assert!(!text.contains("sk-from"), "{text}");
        assert!(!dirs.key(account.id()).exists(), "never written");

        let other = EnvKeys::holding(Provider::Anthropic, "sk-ant-0123456789");
        assert_eq!(
            dirs.load_with("openai.yaml", &other).status(),
            AiStatus::Key(ConnectionStatus::Reconnect)
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_stored_key_wins_and_a_disconnected_account_takes_none() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let env = EnvKeys::holding(Provider::OpenAi, "sk-from-the-env-0123");
        let mut account = dirs.load("openai.yaml");
        account.set_credentials(Some(Key::Stored("sk-stored-key-4567".into())), None);
        account.save(&dirs.secrets).unwrap();
        let stored = dirs.load_with("openai.yaml", &env);
        assert_eq!(stored.meta().key.as_deref(), Some("sk-…4567"));
        assert_eq!(stored.meta().variable, None);

        let mut taken = dirs.load_with("openai.yaml", &env);
        taken.disconnect(&dirs.secrets).unwrap();
        let disconnected = dirs.load_with("openai.yaml", &env);
        assert_eq!(
            disconnected.status(),
            AiStatus::Key(ConnectionStatus::Disconnected)
        );
        assert_eq!(disconnected.meta().key, None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_page_learns_each_key_provider_s_variable() {
        let env = EnvKeys::holding(Provider::Anthropic, "sk-ant-api03-0123456789");
        let meta = serde_json::to_value(env.meta()).unwrap();
        let anthropic = serde_json::json!({ "variable": "ANTHROPIC_API_KEY", "key": "sk-…6789" });
        assert_eq!(meta["anthropic"], anthropic);
        let gemini = serde_json::json!({ "variable": "GEMINI_API_KEY", "key": null });
        assert_eq!(meta["gemini"], gemini);
        assert!(meta.get("ollama").is_none(), "{meta}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn disconnect_marks_the_account_and_remove_cleans_up() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let mut account = dirs.load("openai.yaml");
        let id = account.id();
        account.set_credentials(Some(Key::Stored("sk-0123456789ab".into())), None);
        account.save(&dirs.secrets).unwrap();
        record(&account, "gpt-5-mini", 0.5);
        account.take_spend("2026-10");
        account.save_spend().unwrap();

        account.disconnect(&dirs.secrets).unwrap();
        assert!(!dirs.key(id).exists(), "the key file is gone");
        assert!(dirs.folder.join("openai.spend.yaml").exists(), "spend kept");
        let text = fs::read_to_string(dirs.folder.join("openai.yaml")).unwrap();
        assert!(text.contains("disconnected:"), "{text}");
        let reloaded = dirs.load("openai.yaml");
        assert_eq!(
            (reloaded.id(), reloaded.status()),
            (id, AiStatus::Key(ConnectionStatus::Disconnected))
        );

        reloaded.remove(&dirs.secrets).unwrap();
        let left: Vec<_> = fs::read_dir(&dirs.folder).unwrap().collect();
        assert!(left.is_empty(), "the account and spend files are gone");
    }

    // ------------------------------------------------------------------------
    /// Record a call to `model` costing `cost` (`None`: unpriced) through
    /// `account`'s client, as a worker does.
    fn record(account: &AiAccount, model: &str, cost: impl Into<Option<f64>>) {
        let usage = av_llm::Usage {
            input: 100,
            output: 20,
            ..Default::default()
        };
        let client = account.client();
        client
            .ledger()
            .record(account.provider(), model, &usage, cost.into());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn spending_is_kept_per_month_and_read_back() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let mut account = dirs.load("openai.yaml");
        assert!(!account.take_spend("2026-09"), "nothing recorded yet");
        record(&account, "gpt-5-mini", 0.25);
        account.take_spend("2026-09");
        record(&account, "gpt-5-mini", 0.5);
        record(&account, "gpt-5-mini", 0.25);
        record(&account, "gpt-5-nano", None);
        assert!(account.take_spend("2026-10"));
        account.save_spend().unwrap();

        let text = fs::read_to_string(dirs.folder.join("openai.spend.yaml")).unwrap();
        let again = dirs.load("openai.yaml");
        let october = Spent {
            cost: 0.75,
            calls: 3,
            unpriced: 1,
        };
        assert!(
            text.starts_with(&format!("account: {}", account.id())),
            "{text}"
        );
        assert!(text.contains("cache-read: 0"), "{text}");
        assert_eq!(again.spent("2026-10"), october);
        assert_eq!(again.spent("2026-09").calls, 1);
        assert_eq!(again.spent("2026-08"), Spent::default());
        assert_eq!(again.spend["2026-10"]["gpt-5-mini"].input, 200);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_spend_file_of_another_account_is_not_taken_over() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let other = Id::generate();
        let spend = format!("account: {other}\nmonths:\n  2026-10:\n    gpt-5:\n      calls: 7\n");
        fs::write(dirs.folder.join("openai.spend.yaml"), spend).unwrap();
        let account = dirs.load("openai.yaml");
        assert_eq!(account.spent("2026-10"), Spent::default());
        assert!(is_spend_file(&dirs.folder.join("openai.Spend.yaml")));
        assert!(!is_spend_file(&dirs.folder.join("openai.yaml")));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_use_is_recorded_into_this_month() {
        let dirs = Dirs::new();
        fs::write(dirs.folder.join("openai.yaml"), OPENAI).unwrap();
        let account = dirs.load("openai.yaml");
        let id = account.id();
        record(&account, "gpt-5-mini", 0.5);
        let mut accounts =
            AiAccounts::new(dirs.folder.clone(), dirs.secrets.clone(), vec![account]);

        accounts.record_spend(id).unwrap();
        let spent = &accounts.get(id).unwrap().meta().spent;
        assert_eq!((spent.calls, spent.cost), (1, 0.5));
        let reloaded = dirs.load("openai.yaml");
        assert_eq!(reloaded.meta().spent.calls, 1, "survives a restart");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn new_accounts_take_the_first_free_file() {
        let dirs = Dirs::new();
        let mut first = AiAccount::new(&dirs.folder, Provider::OpenAi);
        assert_eq!(first.path, dirs.folder.join("openai.yaml"));
        first.set_credentials(Some(Key::Stored("sk-0123456789abcdef".into())), None);
        first.save(&dirs.secrets).unwrap();
        let second = AiAccount::new(&dirs.folder, Provider::OpenAi);
        let ollama = AiAccount::new(&dirs.folder, Provider::Ollama);

        assert_eq!(second.path, dirs.folder.join("openai_2.yaml"));
        assert_eq!(ollama.path, dirs.folder.join("ollama.yaml"));
        assert!(first.settings.connected.is_some());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_default_address_is_not_written() {
        let mut ollama = AiAccount::new(Path::new("cfg"), Provider::Ollama);
        ollama.set_credentials(None, Some("http://localhost:11434".into()));
        assert_eq!(ollama.settings.address, None);
        ollama.set_credentials(None, Some("http://nas:11434".into()));
        assert_eq!(ollama.address(), "http://nas:11434");
        assert!(!ollama.uses_key() && ollama.status() == AiStatus::Server(ServerStatus::Unknown));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_accounts_offered_models_carry_their_prices_where_known() {
        let priced = |provider, offered: &[&str]| {
            let meta = serde_json::to_value(account(provider, true, offered).meta()).unwrap();
            meta["prices"].clone()
        };
        let anthropic = priced(Provider::Anthropic, &["claude-opus-5-5", "made-up"]);
        let opus = serde_json::json!({ "claude-opus-5-5": { "input": 4.0, "output": 20.0 } });
        assert_eq!(anthropic, opus, "an unknown model has none");
        let free = serde_json::json!({ "llama3": { "input": 0.0, "output": 0.0 } });
        assert_eq!(
            priced(Provider::Ollama, &["llama3"]),
            free,
            "on this computer"
        );
    }

    // ------------------------------------------------------------------------
    /// An unsaved account of `provider`, with a key if `key`, offering
    /// `offered`.
    fn account(provider: Provider, key: bool, offered: &[&str]) -> AiAccount {
        let mut account = AiAccount::new(Path::new("accounts"), provider);
        if key {
            account.key = Some(Key::Stored("sk-0123456789abcdef".into()));
        }
        account.settings.offered = offered.iter().map(|m| m.to_string()).collect();
        account
    }

    // ------------------------------------------------------------------------
    fn list(accounts: Vec<AiAccount>) -> AiAccounts {
        AiAccounts::new(PathBuf::new(), PathBuf::new(), accounts)
    }

    // ------------------------------------------------------------------------
    fn pick(account: &AiAccount, model: &str) -> ModelChoice {
        ModelChoice {
            account: account.id(),
            model: model.to_string(),
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn every_model_ollama_runs_itself_gets_the_one_context_length() {
        let mut ollama = account(Provider::Ollama, false, &[]);
        assert_eq!(ollama.context("qwen3:8b"), Some(CONTEXT_TOKENS));
        assert_eq!(ollama.context("gpt-oss:120b-cloud"), None, "its maximum");
        ollama.settings.address = Some("http://192.168.1.20:11434".into());
        assert_eq!(ollama.context("qwen3:8b"), Some(CONTEXT_TOKENS));
        ollama.settings.address = Some("https://ollama.com".into());
        assert_eq!(ollama.context("gpt-oss:120b"), None);
        let openai = account(Provider::OpenAi, true, &[]);
        assert_eq!(openai.context("gpt-5"), None);
        assert_eq!(openai.meta().context_length, None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_account_file_names_its_context_length_or_leaves_it_to_ollama() {
        let dirs = Dirs::new();
        let read = |block: &str| {
            let file = format!("id: 01a0e1cc-a24c-7490-82fe-e75669985b30\nollama:{block}\n");
            fs::write(dirs.folder.join("ollama.yaml"), file).unwrap();
            let account = dirs.load("ollama.yaml");
            (account.meta().context_length.unwrap(), account.context("m"))
        };
        let tokens = ContextLength::Tokens;
        assert_eq!(read(""), (ContextLength::DEFAULT, Some(CONTEXT_TOKENS)));
        let picked = read("\n  context-length: 32768");
        assert_eq!(picked, (tokens(32_768), Some(32_768)));
        let by_hand = read("\n  context-length: 12000");
        assert_eq!(by_hand, (tokens(12_000), Some(12_000)));
        let own = read("\n  context-length: ollama");
        assert_eq!(own, (ContextLength::Ollama, None));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_pick_goes_to_its_account_and_model() {
        let now = DateTime::now();
        let ollama = account(Provider::Ollama, false, &["qwen", "llama"]);
        let anthropic = account(Provider::Anthropic, true, &["claude"]);
        let (llama, claude) = (pick(&ollama, "llama"), pick(&anthropic, "claude"));
        let accounts = list(vec![ollama, anthropic]);

        let chat = accounts
            .choose(Some(&llama), Text::new("feature.conversations"), now)
            .unwrap();
        assert_eq!(
            (chat.account, chat.model.as_str(), chat.provider),
            (llama.account, "llama", Provider::Ollama),
            "not the first offered model: the one picked"
        );
        let ocr = accounts
            .choose(Some(&claude), Text::new("feature.ocr"), now)
            .unwrap();
        assert_eq!(
            (ocr.account, ocr.model.as_str(), ocr.provider),
            (claude.account, "claude", Provider::Anthropic)
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_pick_that_does_not_work_is_refused_in_words_and_nothing_else_tried() {
        let refusal = |accounts: &AiAccounts, choice: Option<&ModelChoice>| {
            let refusal = accounts
                .choose(choice, Text::new("feature.ocr"), DateTime::now())
                .err()
                .unwrap();
            (refusal.error.code(), refusal.text.render())
        };
        let none = list(vec![]);
        assert_eq!(
            refusal(&none, None),
            (
                "not_connected",
                "For OCR, add an AI provider under AI models.".to_string()
            )
        );
        let keyless = account(Provider::OpenAi, false, &["gpt-5"]);
        let ollama = account(Provider::Ollama, false, &["qwen"]);
        let (gpt, unticked) = (pick(&keyless, "gpt-5"), pick(&ollama, "llama"));
        let gone = ModelChoice {
            account: Id::generate(),
            model: "qwen".to_string(),
        };
        let accounts = list(vec![keyless, ollama]);
        assert_eq!(
            refusal(&accounts, None),
            ("invalid_argument", "For OCR, pick a model.".to_string()),
            "never the first offered model"
        );
        assert_eq!(
            refusal(&accounts, Some(&gpt)),
            (
                "not_connected",
                "For OCR, enter OpenAI\u{2019}s key again under AI models.".to_string()
            )
        );
        assert_eq!(
            refusal(&accounts, Some(&gone)),
            (
                "invalid_argument",
                "For OCR, the picked model\u{2019}s account is gone; pick another model."
                    .to_string()
            )
        );
        assert_eq!(
            refusal(&accounts, Some(&unticked)),
            (
                "invalid_argument",
                "For OCR, llama is no longer offered; tick it under AI models or pick another model."
                    .to_string()
            )
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_account_at_its_limit_this_month_is_refused_and_no_other_tried() {
        let mut openai = account(Provider::OpenAi, true, &["gpt-5"]);
        openai.settings.spend_limit = Some(10.0);
        let spend = ModelSpend {
            calls: 40,
            cost: 12.5,
            ..ModelSpend::default()
        };
        openai
            .spend
            .insert("2026-09".into(), [("gpt-5".to_string(), spend)].into());
        let (id, gpt) = (openai.id(), pick(&openai, "gpt-5"));
        let ollama = account(Provider::Ollama, false, &["qwen"]);
        let accounts = list(vec![openai, ollama]);
        let september = DateTime::from_iso8601("2026-09-30T23:00:00Z").unwrap();
        let october = DateTime::from_iso8601("2026-10-01T01:00:00Z").unwrap();

        let refusal = accounts
            .choose(Some(&gpt), Text::new("feature.conversations"), september)
            .err()
            .unwrap();
        assert_eq!(refusal.error.code(), "spend_limit");
        assert_eq!(
            refusal.text.render(),
            "OpenAI has reached its spend limit of $10.00 this month; raise it under AI models."
        );
        let chat = accounts
            .choose(Some(&gpt), Text::new("feature.conversations"), october)
            .unwrap();
        assert_eq!(chat.account, id);
        assert!(accounts.check_limit(&gpt, september).is_err());
        assert!(accounts.check_limit(&gpt, october).is_ok());
        let gone = pick(&account(Provider::OpenAi, true, &[]), "gpt-5");
        let gone = accounts.check_limit(&gone, october).err().unwrap();
        assert_eq!(gone.error.code(), "not_found");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_model_without_a_price_is_refused_under_a_limit() {
        let mut anthropic = account(Provider::Anthropic, true, &["claude-opus-5-6"]);
        let opus = pick(&anthropic, "claude-opus-5-6");
        let mut ollama = account(Provider::Ollama, false, &["qwen"]);
        ollama.settings.spend_limit = Some(1.0);
        let qwen = pick(&ollama, "qwen");
        let mut accounts = list(vec![anthropic.clone(), ollama]);
        let now = DateTime::from_iso8601("2026-12-18T12:00:00Z").unwrap();
        let what = || Text::new("feature.conversations");

        assert!(
            accounts.choose(Some(&opus), what(), now).is_ok(),
            "no limit"
        );
        assert!(
            accounts.choose(Some(&qwen), what(), now).is_ok(),
            "free here"
        );
        anthropic.settings.spend_limit = Some(10.0);
        accounts = list(vec![anthropic]);
        let refusal = accounts.choose(Some(&opus), what(), now).err().unwrap();
        assert_eq!(refusal.error.code(), "spend_limit");
        assert_eq!(
            refusal.text.render(),
            "claude-opus-5-6 has no known price, so the spend limit can't count it; pick another model."
        );
        assert!(accounts.check_limit(&opus, now).is_err());
    }
}
