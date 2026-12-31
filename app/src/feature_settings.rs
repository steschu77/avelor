//! The settings several features share, as their files keep them: the model a
//! feature picked, the reading, the analysis, what a watch takes, and an account's email
//! import, a block of the account file (accounts.md#google-file). Types only:
//! what a setting does is up to the feature, so nothing here knows one.

use std::collections::BTreeMap;

use av_google::gmail::EmailFilter;
use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_utils::is_false;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

// ----------------------------------------------------------------------------
/// The model a feature picked (accounts.md#model-choice): one of the models
/// an AI account offers, kept with the feature's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelChoice {
    pub account: Id,
    pub model: String,
}

// ----------------------------------------------------------------------------
/// How scans, and the files that come with an email, are read
/// (accounts.md#model-choice): by which model, and whether `auto`, as they
/// come in. What needs no model is read either way.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelChoice>,
}

// ----------------------------------------------------------------------------
/// How closely an entity is analysed (email.md#analysis): Lite sorts it,
/// Medium also drafts what to check, an email's reply too, as a conversation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalysisLevel {
    #[default]
    Lite,
    Medium,
}

// ----------------------------------------------------------------------------
/// The vault's analysis: its level, the model it runs with
/// (accounts.md#model-choice), and whether it runs `auto`, as something comes
/// in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    #[serde(default)]
    pub level: AnalysisLevel,
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelChoice>,
}

// ----------------------------------------------------------------------------
/// What a watch takes, and so how it reads a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WatchKind {
    /// Scanned pages, read by OCR; several images can be one document.
    Images,
    /// PDFs, one document each, read from their text layer and their scans
    /// (import.md#reading-pdfs).
    Pdf,
    /// A bank account's CSV statements, each imported into the account
    /// (import.md#statements).
    Statements,
}

impl WatchKind {
    // ------------------------------------------------------------------------
    /// The name used in files and messages.
    pub fn as_str(self) -> &'static str {
        match self {
            WatchKind::Images => "images",
            WatchKind::Pdf => "pdf",
            WatchKind::Statements => "statements",
        }
    }
}

// ----------------------------------------------------------------------------
/// What the email import remembers per account: the filter of the last
/// fetch, the preview's update mode, and when email was last fetched (the
/// "Since last time" preset); and the account's auto-sync.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct FetchEmail {
    #[serde(default)]
    pub filter: FetchFilter,
    #[serde(default = "auto_update_default")]
    pub auto_update: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_fetch: Option<DateTime>,
    /// Absent until auto-sync is first switched on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_sync: Option<AutoSync>,
    /// Fetch email's attachments, remembered with the filter; absent: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<AttachmentSettings>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

impl Default for FetchEmail {
    // ------------------------------------------------------------------------
    fn default() -> Self {
        Self {
            filter: FetchFilter::default(),
            auto_update: auto_update_default(),
            last_fetch: None,
            auto_sync: None,
            attachments: None,
            rest: BTreeMap::new(),
        }
    }
}

// ----------------------------------------------------------------------------
fn auto_update_default() -> bool {
    true
}

// ----------------------------------------------------------------------------
/// Fetch email's filter as the page edits it: Gmail's, with the date preset
/// its `after` and `before` come from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FetchFilter {
    #[serde(flatten)]
    pub email: EmailFilter,
    /// `last`, `day`, `week`, `month` or `custom`; none: any time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

// ----------------------------------------------------------------------------
/// What a filter does with an email's attached files (email.md#attachments):
/// whether they are saved, which ones (`patterns`, as a watch has them), and
/// up to what size, in MB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct AttachmentSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default = "max_size_default")]
    pub max_size: u32,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

// ----------------------------------------------------------------------------
fn max_size_default() -> u32 {
    10
}

// ----------------------------------------------------------------------------
/// The account's email auto-sync (email.md#email-auto-sync), run every
/// `SYNC_EVERY` by `email::EmailAutoSync`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct AutoSync {
    pub enabled: bool,
    /// Fetch email's filter without its dates: the host sets `after` itself.
    #[serde(default)]
    pub filter: EmailFilter,
    /// Email from then on is fetched: when auto-sync was switched on, then
    /// the start of the last complete run.
    pub since: DateTime,
    /// The attachments of the email it fetches; absent: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<AttachmentSettings>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

impl AutoSync {
    // ------------------------------------------------------------------------
    /// Off, fetching the email from `since` on once it is switched on.
    pub fn new(since: DateTime) -> Self {
        Self {
            enabled: false,
            filter: EmailFilter::default(),
            since,
            attachments: None,
            rest: BTreeMap::new(),
        }
    }
}
