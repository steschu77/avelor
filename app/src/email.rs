//! The email import from Gmail (email.md, `email_*`): the Fetch-email page's
//! labels, live query, match preview and paging, and the fetch job that
//! downloads, converts, and writes the selected emails into `Email/`.
//!
//! The fetch as plan → run → apply, its attachments, and what it hands on to
//! their reading and the analysis: email.md#design. The auto-sync:
//! email.md#email-auto-sync. A later preview tells the emails already in the
//! vault by their `remote:` block (vault.md#remote).

use av_utils::id::Id;
use serde::{Deserialize, Serialize};

use crate::auto_sync::AutoSyncs;
use fetch::EmailFetch;

mod apply;
mod auto_sync;
mod entities;
mod fetch;
mod preview;

pub(crate) use auto_sync::{EmailAutoSync, SyncChange, set_email_sync, vault_opened};
#[cfg(test)]
pub(crate) use fetch::FETCH;
pub(crate) use fetch::{FetchChange, FetchRequest, email_fetch, go_on, set_fetch_email};
pub(crate) use preview::{
    HeadersRequest, SearchRequest, email_headers, email_labels, email_search,
};
/// The most matches Fetch email's search lists.
const MATCH_CAP: usize = 2000;

// ----------------------------------------------------------------------------
/// What the app keeps for the email import: the fetch in progress (one at
/// a time), and the auto-sync's schedule.
#[derive(Default)]
pub struct EmailState {
    fetch: Option<EmailFetch>,
    /// The accounts' auto-syncs.
    auto: AutoSyncs<Id>,
}

impl EmailState {
    // ------------------------------------------------------------------------
    pub fn is_fetching(&self) -> bool {
        self.fetch.is_some()
    }
}

// ----------------------------------------------------------------------------
/// Why a fetch runs: the page's Fetch, or an account's auto-sync.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Origin {
    Manual,
    AutoSync,
}

#[cfg(test)]
mod tests;
