//! The email import from Gmail (email.md, `email_*`): the Fetch-email page's
//! labels, live query, match preview and paging, and the fetch job that
//! downloads, converts, and writes the selected emails into `Email/`. And an
//! email saved as a file (`files`), which `scans::import_files` brings in, and
//! a folder of them (`folder`), searched as an account is.
//!
//! The fetch as plan → run → apply, its attachments, and what it hands on to
//! their reading and the analysis: email.md#design. The auto-sync:
//! email.md#email-auto-sync. A later preview tells the emails already in the
//! vault by their `remote:` block (vault.md#remote).

use av_utils::id::Id;

use self::fetch::EmailFetch;
use self::folder::EmailFolder;
use crate::auto_sync::AutoSyncs;

mod apply;
mod auto_sync;
mod entities;
mod fetch;
mod files;
mod folder;
mod preview;

pub(crate) use self::auto_sync::{EmailAutoSync, set_email_sync, vault_opened};
pub(crate) use self::entities::Keep;
#[cfg(test)]
pub(crate) use self::fetch::FETCH;
pub(crate) use self::fetch::{email_fetch, go_on, set_fetch_email};
pub(crate) use self::files::{EmailFile, write_email};
pub(crate) use self::folder::{email_folder, email_folder_search, folder_paths};
pub(crate) use self::preview::{email_headers, email_labels, email_search};

/// The most matches Fetch email's search lists, of an account or a folder.
const MATCH_CAP: usize = 2000;

// ----------------------------------------------------------------------------
/// What the app keeps for the email import: the fetch in progress (one at
/// a time), the auto-sync's schedule, and the folders of emails picked.
#[derive(Default)]
pub struct EmailState {
    fetch: Option<EmailFetch>,
    /// The accounts' auto-syncs.
    auto: AutoSyncs<Id>,
    /// The folders picked in this vault to import emails from.
    folders: Vec<EmailFolder>,
}

impl EmailState {
    // ------------------------------------------------------------------------
    pub fn is_fetching(&self) -> bool {
        self.fetch.is_some()
    }
}

#[cfg(test)]
mod tests;
