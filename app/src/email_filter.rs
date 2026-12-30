//! The email filter a job's emails came through, where the job looks its
//! settings up (`architecture.md#jobs`): below the fetch, the attachments'
//! reading and the analysis, which all do.

use av_utils::id::Id;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::feature_settings::{Analysis, AttachmentSettings};

// ----------------------------------------------------------------------------
/// Why a fetch runs: the page's Fetch, or an account's auto-sync.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Manual,
    AutoSync,
}

// ----------------------------------------------------------------------------
/// The filter emails came through: the account's Fetch email, or its
/// auto-sync. A job over them looks its settings up here before each item, and
/// keeps no copy, so that a change counts at once.
#[derive(Clone, Serialize, Deserialize)]
pub struct FilterOf {
    account: Id,
    origin: Origin,
    /// The account's address, for the jobs' names.
    pub email: String,
}

impl FilterOf {
    // ------------------------------------------------------------------------
    pub fn new(account: Id, origin: Origin, email: String) -> Self {
        Self {
            account,
            origin,
            email,
        }
    }

    // ------------------------------------------------------------------------
    /// Its analysis as it is now; none while it is off, or the account gone.
    pub fn analysis(&self, app: &App) -> Option<Analysis> {
        let settings = app.google.get(self.account).ok()?.fetch_email()?;
        let analysis = match self.origin {
            Origin::Manual => &settings.analysis,
            Origin::AutoSync => &settings.auto_sync.as_ref()?.analysis,
        };
        analysis.clone().filter(Analysis::is_on)
    }

    // ------------------------------------------------------------------------
    /// Its attachments as they are now; none while they aren't saved, or the
    /// account gone.
    pub fn attachments(&self, app: &App) -> Option<AttachmentSettings> {
        let settings = app.google.get(self.account).ok()?.fetch_email()?;
        let attachments = match self.origin {
            Origin::Manual => &settings.attachments,
            Origin::AutoSync => &settings.auto_sync.as_ref()?.attachments,
        };
        attachments.clone().filter(|a| a.enabled)
    }
}
