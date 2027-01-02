//! The vault's own settings (vault.md#vault-config): `.avelor/vault.yaml`,
//! beside the vault's accounts and watches, read when the vault opens. The
//! model the assistant answers with, how files are read and entities analysed
//! (accounts.md#model-choice), and the classification of what has none of its
//! own (vault.md#metadata). Keys the app doesn't know are kept.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use av_utils::error::{Error, Result};
use av_vault::schema::{VAULT_FORMAT, layout};
use av_vault::shared::Classification;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use crate::app::App;
use crate::config::files::write_yaml;
use crate::feature_settings::{Analysis, ModelChoice, Reading};
use crate::protocol::Req;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// The file's content.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct SettingsFile {
    /// The vault's format (`schema::VAULT_FORMAT`), written with every save;
    /// absent: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format: Option<u32>,
    /// The model the assistant answers with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chat_model: Option<ModelChoice>,
    #[serde(default, skip_serializing_if = "is_default")]
    reading: Reading,
    #[serde(default, skip_serializing_if = "is_default")]
    analysis: Analysis,
    /// The classification of an entity without one of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    classification: Option<Classification>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

// ----------------------------------------------------------------------------
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

// ----------------------------------------------------------------------------
/// The open vault's settings. Without a vault they are the defaults, and
/// can't be changed.
#[derive(Default)]
pub struct VaultSettings {
    /// The open vault's `.avelor/vault.yaml`; empty without a vault.
    path: PathBuf,
    file: SettingsFile,
}

// ----------------------------------------------------------------------------
/// Which model does what (accounts.md#model-choice), and what runs by itself.
pub struct Picks {
    chat_model: Option<ModelChoice>,
    reading: Reading,
    analysis: Analysis,
}

impl Picks {
    // ------------------------------------------------------------------------
    /// The models picked, the assistant's first.
    pub fn models(&self) -> impl Iterator<Item = &ModelChoice> {
        let [reading, analysis] = [&self.reading.model, &self.analysis.model];
        [&self.chat_model, reading, analysis].into_iter().flatten()
    }

    // ------------------------------------------------------------------------
    /// Each pick as `f` has it. What loses its model doesn't run by itself.
    pub fn map(self, f: impl Fn(ModelChoice) -> Option<ModelChoice>) -> Self {
        let (reading, analysis) = (self.reading, self.analysis);
        let [reads, analyses] = [reading.model, analysis.model].map(|pick| pick.and_then(&f));
        Self {
            chat_model: self.chat_model.and_then(&f),
            reading: Reading {
                auto: reading.auto && reads.is_some(),
                model: reads,
            },
            analysis: Analysis {
                level: analysis.level,
                auto: analysis.auto && analyses.is_some(),
                model: analyses,
            },
        }
    }
}

// ----------------------------------------------------------------------------
/// What the page gets (the `vault_settings` event).
#[derive(Serialize)]
struct SettingsMeta<'a> {
    chat_model: Option<&'a ModelChoice>,
    reading: &'a Reading,
    analysis: &'a Analysis,
    classification: Classification,
}

impl VaultSettings {
    // ------------------------------------------------------------------------
    /// The settings in `path`. A missing file is the defaults; so is one
    /// that doesn't read (logged), which stays as it is until the next save.
    pub(crate) fn load(path: PathBuf) -> Self {
        let file = match fs::read_to_string(&path) {
            Ok(text) => serde_yaml_ng::from_str::<Option<SettingsFile>>(&text)
                .unwrap_or_else(|e| {
                    log::warn!("Could not read {}: {e}", path.display());
                    None
                })
                .unwrap_or_default(),
            Err(e) if e.kind() == ErrorKind::NotFound => SettingsFile::default(),
            Err(e) => {
                log::warn!("Could not read {}: {e}", path.display());
                SettingsFile::default()
            }
        };
        Self { path, file }
    }

    // ------------------------------------------------------------------------
    pub fn chat_model(&self) -> Option<&ModelChoice> {
        self.file.chat_model.as_ref()
    }

    // ------------------------------------------------------------------------
    pub fn reading(&self) -> &Reading {
        &self.file.reading
    }

    // ------------------------------------------------------------------------
    pub fn analysis(&self) -> &Analysis {
        &self.file.analysis
    }

    // ------------------------------------------------------------------------
    pub fn picks(&self) -> Picks {
        Picks {
            chat_model: self.file.chat_model.clone(),
            reading: self.file.reading.clone(),
            analysis: self.file.analysis.clone(),
        }
    }

    // ------------------------------------------------------------------------
    /// Put `picks` in place of the vault's, and save them.
    pub fn set_picks(&mut self, picks: Picks) -> Result<()> {
        self.update(|file| {
            file.chat_model = picks.chat_model;
            file.reading = picks.reading;
            file.analysis = picks.analysis;
        })
    }

    // ------------------------------------------------------------------------
    /// Change how files are read, and save it.
    #[cfg(test)]
    pub fn set_reading(&mut self, reading: Reading) {
        self.update(|file| file.reading = reading).unwrap();
    }

    // ------------------------------------------------------------------------
    /// Change the analysis, and save it.
    #[cfg(test)]
    pub fn set_analysis(&mut self, analysis: Analysis) {
        self.update(|file| file.analysis = analysis).unwrap();
    }

    // ------------------------------------------------------------------------
    /// The classification of an entity without one of its own: `open`
    /// unless the vault says otherwise.
    pub fn classification(&self) -> Classification {
        self.file
            .classification
            .clone()
            .unwrap_or(Classification::Open)
    }

    // ------------------------------------------------------------------------
    fn meta(&self) -> SettingsMeta<'_> {
        SettingsMeta {
            chat_model: self.chat_model(),
            reading: self.reading(),
            analysis: self.analysis(),
            classification: self.classification(),
        }
    }

    // ------------------------------------------------------------------------
    /// Change the settings with `f` and save them; `InvalidPath` without a
    /// vault. A failed save leaves them as they were.
    fn update(&mut self, f: impl FnOnce(&mut SettingsFile)) -> Result<()> {
        if self.path.as_os_str().is_empty() {
            return Err(Error::InvalidPath {
                path: PathBuf::new(),
            });
        }
        let mut file = self.file.clone();
        f(&mut file);
        file.format = Some(VAULT_FORMAT);
        write_yaml(&self.path, &file)?;
        self.file = file;
        Ok(())
    }
}

// ----------------------------------------------------------------------------
/// Make the folder `root` a vault (`vaults::new_vault`): its settings with
/// nothing but the format, so it is one from the start.
pub(crate) fn create(root: &Path) -> Result<()> {
    let file = SettingsFile {
        format: Some(VAULT_FORMAT),
        ..SettingsFile::default()
    };
    write_yaml(&root.join(layout::VAULT_SETTINGS), &file)
}

// ----------------------------------------------------------------------------
/// Why the vault `root` isn't opened, if its settings name a format newer
/// than this app's (`schema::VAULT_FORMAT`).
pub(crate) fn refused(root: &Path) -> Option<Text> {
    let format = VaultSettings::load(root.join(layout::VAULT_SETTINGS))
        .file
        .format?;
    (format > VAULT_FORMAT).then(|| {
        let text = Text::new("vault.newer_format").arg("format", format);
        text.arg("reads", VAULT_FORMAT)
    })
}

// ----------------------------------------------------------------------------
/// The vault `root` opens: its settings replace the ones before, and the page
/// gets them (`vault_settings`).
pub(crate) fn open(app: &mut App, root: &Path) {
    app.settings = VaultSettings::load(root.join(layout::VAULT_SETTINGS));
    post(app);
}

// ----------------------------------------------------------------------------
/// The `vault_settings` event.
pub(crate) fn post(app: &App) {
    app.post_event("vault_settings", app.settings.meta());
}

// ----------------------------------------------------------------------------
/// `set_vault_settings`' arguments; only the fields given change, each stored
/// whole.
#[derive(Deserialize)]
pub(crate) struct SettingsChange {
    #[serde(default)]
    chat_model: Option<ModelChoice>,
    #[serde(default)]
    reading: Option<Reading>,
    #[serde(default)]
    analysis: Option<Analysis>,
    #[serde(default)]
    classification: Option<Classification>,
}

// ----------------------------------------------------------------------------
/// `set_vault_settings {chat_model?, reading?, analysis?, classification?}`:
/// change the open vault's settings. Answered after the `vault_settings`
/// event; nothing changes if saving fails. A model is checked when it is used
/// (`AiAccounts::choose`).
pub fn set_vault_settings(app: &mut App, req: Req, change: SettingsChange) {
    let updated = app.settings.update(|file| {
        if let Some(model) = change.chat_model {
            file.chat_model = Some(model);
        }
        if let Some(reading) = change.reading {
            file.reading = reading;
        }
        if let Some(analysis) = change.analysis {
            file.analysis = analysis;
        }
        if let Some(class) = change.classification {
            file.classification = (class != Classification::Open).then_some(class);
        }
    });
    match updated {
        Ok(()) => {
            log::info!("Vault settings saved");
            post(app);
            req.ok(());
        }
        Err(e) => req.save_failed(e, Text::new("save.vault_settings")),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use crate::testing::{Harness, parse, shape};

    const OLLAMA: &str = "01a0e1cc-a24c-7490-82fe-e75669985b40";

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_opens_with_its_settings() {
        let settings = format!("chat-model:\n  account: {OLLAMA}\n  model: qwen\nrename: false\n");
        let mut h = Harness::new("settings-open");
        let root = h.vault();
        fs::create_dir_all(root.join(".avelor")).unwrap();
        fs::write(root.join(".avelor/vault.yaml"), settings).unwrap();
        crate::vaults::switch_to(&mut h.app, root);
        h.wait_indexed();
        let sent = parse(&h.take());

        let event = sent.iter().find(|m| m["ev"] == "vault_settings").unwrap();
        let model = json!({ "account": OLLAMA, "model": "qwen" });
        assert_eq!(event["data"]["chat_model"], model);
        assert_eq!(h.app.settings.chat_model().unwrap().model, "qwen");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_change_is_saved_and_pushed_and_unknown_keys_are_kept() {
        let mut h =
            Harness::with_vault("settings-set", &[(".avelor/vault.yaml", "rename: false\n")]);
        let model = json!({ "account": OLLAMA, "model": "llama" });
        let sent = h.call("set_vault_settings", json!({ "chat_model": model }));

        assert_eq!(shape(&sent), ["vault_settings", "reply"]);
        assert_eq!(sent[0]["data"]["chat_model"], model);
        assert_eq!(sent[1]["ok"], Value::Null);
        let text = fs::read_to_string(h.vault().join(".avelor/vault.yaml")).unwrap();
        assert!(
            text.contains("chat-model:") && text.contains("model: llama"),
            "{text}"
        );
        assert!(text.contains("rename: false"), "{text}");
        assert!(text.starts_with("format: 1\n"), "{text}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn reading_and_analysis_are_each_stored_whole() {
        let files: [(&str, &str); 0] = [];
        let mut h = Harness::with_vault("settings-uses", &files);
        let model = json!({ "account": OLLAMA, "model": "qwen" });
        let reading = json!({ "auto": true, "model": model });
        let sent = h.call("set_vault_settings", json!({ "reading": reading }));
        assert_eq!(sent[0]["data"]["reading"], reading);
        assert_eq!(sent[0]["data"]["analysis"], json!({ "level": "lite" }));

        let analysis = json!({ "level": "medium", "model": model });
        let sent = h.call("set_vault_settings", json!({ "analysis": analysis }));
        assert_eq!(sent[0]["data"]["reading"], reading, "as it was");
        assert_eq!(sent[0]["data"]["analysis"], analysis);
        let text = fs::read_to_string(h.vault().join(".avelor/vault.yaml")).unwrap();
        assert!(text.contains("reading:\n  auto: true\n  model:"), "{text}");
        assert!(
            text.contains("analysis:\n  level: medium\n  model:"),
            "{text}"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn without_a_vault_nothing_is_saved() {
        let mut h = Harness::new("settings-no-vault");
        let model = json!({ "account": OLLAMA, "model": "llama" });
        let sent = h.call("set_vault_settings", json!({ "chat_model": model }));
        assert_eq!(sent[0]["err"]["code"], "not_initialized");
    }
}
