//! What Google's accounts share (api.md#google): the page told of one, the end
//! of every sync, the auto-syncs' schedule, and disconnecting one
//! (`accounts::disconnect_account`). The accounts themselves:
//! `google::accounts`; connecting one: `google::sign_in`; the OAuth client
//! they sign in with: `google::oauth`; their calendars: `calendar::sources`.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use av_google::auth;
use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::Error;
use av_utils::id::Id;

use crate::app::App;
use crate::google::accounts::Account;
use crate::protocol::Req;
use crate::texts::Text;

pub(crate) mod accounts;
pub(crate) mod contacts;
pub(crate) mod oauth;
pub(crate) mod sign_in;

// ----------------------------------------------------------------------------
/// How often an auto-sync runs (an account's email, a calendar), in seconds.
pub const SYNC_EVERY: i64 = 15 * 60;

// ----------------------------------------------------------------------------
/// Send `account` to the page: the `account` event.
pub fn post_account(app: &App, account: &Account) {
    app.post_event("account", account.meta());
}

// ----------------------------------------------------------------------------
/// Send the account `id` to the page, if there is one.
pub fn post(app: &App, id: Id) {
    if let Ok(account) = app.google.get(id) {
        post_account(app, account);
    }
}

// ----------------------------------------------------------------------------
/// Send the account `id` to the page, and its calendar entities, whose
/// access follows its sign-in, its access and its checked calendars
/// (`calendar::access`).
pub fn post_with_calendars(app: &App, id: Id) {
    post(app, id);
    app.access_changed(id);
}

// ----------------------------------------------------------------------------
/// Answer a request whose account has no client (`GoogleAccounts::connected`
/// failed): `not_found`, `not_connected`, or `unsupported` while the user's
/// own OAuth client isn't given.
pub fn refuse_account(req: Req, error: Error) {
    match error {
        Error::NotConnected => req.fail(error, Text::new("google.not_connected")),
        Error::Unsupported { .. } => req.fail(error, Text::new("google.no_client")),
        error => req.err(error),
    }
}

// ----------------------------------------------------------------------------
/// A sync of the account `id` ended (an email fetch, a calendar sync): its
/// `last_sync` is now, `record` notes what else it did (an email fetch's
/// `last_fetch`), the account file is saved, and the page gets the account.
/// A failed save is logged; what the sync wrote stays in the vault.
pub fn finish_sync(app: &mut App, id: Id, record: impl FnOnce(&mut Account)) {
    let updated = app.google.update(id, |account| {
        account.file.last_sync = Some(DateTime::now());
        record(account);
        true
    });
    match updated {
        Ok(_) => post(app, id),
        Err(e) => log::warn!("Saving the last sync of {id} failed: {e}"),
    }
}

// ----------------------------------------------------------------------------
/// The auto-syncs of one kind (an account's email, a calendar, an account's
/// contacts), by key: when each may run next, the one whose look at Google
/// is in flight, and those whose last run failed, which said so once.
pub struct AutoSyncs<K> {
    /// How long after a run the next one is due, in seconds.
    every: i64,
    /// When each may run next; none: at the next chance. Cleared when a
    /// vault opens.
    pub(crate) next: HashMap<K, DateTime>,
    /// The one whose list or search is in flight.
    pub(crate) listing: Option<K>,
    /// Those whose last auto-sync failed: only the first failure is shown.
    pub(crate) failing: HashSet<K>,
}

impl<K> Default for AutoSyncs<K> {
    fn default() -> Self {
        Self {
            every: SYNC_EVERY,
            next: HashMap::new(),
            listing: None,
            failing: HashSet::new(),
        }
    }
}

impl<K> AutoSyncs<K> {
    // ------------------------------------------------------------------------
    /// Auto-syncs that run every `seconds`, not every `SYNC_EVERY`.
    pub fn every(seconds: i64) -> Self {
        Self {
            every: seconds,
            ..Self::default()
        }
    }
}

impl<K: Eq + Hash + Clone> AutoSyncs<K> {
    // ------------------------------------------------------------------------
    /// The first of `keys` whose auto-sync is due at `now`: never run, or
    /// its time has come.
    pub fn first_due(&self, keys: impl IntoIterator<Item = K>, now: DateTime) -> Option<K> {
        keys.into_iter()
            .find(|key| self.next.get(key).is_none_or(|at| *at <= now))
    }

    // ------------------------------------------------------------------------
    pub fn is_listing(&self) -> bool {
        self.listing.is_some()
    }

    // ------------------------------------------------------------------------
    /// The auto-sync of `key` looks at Google now; it runs next a run's
    /// interval later.
    pub fn listing(&mut self, key: K, now: DateTime) {
        self.ran(key.clone(), now);
        self.listing = Some(key);
    }

    // ------------------------------------------------------------------------
    /// The look at Google answered.
    pub fn listed(&mut self) {
        self.listing = None;
    }

    // ------------------------------------------------------------------------
    /// `key` was synced at `at`: it runs next a run's interval later.
    pub fn ran(&mut self, key: K, at: DateTime) {
        self.next.insert(key, at.plus_seconds(self.every));
    }

    // ------------------------------------------------------------------------
    /// `key` runs again at the next tick.
    pub fn again(&mut self, key: K) {
        self.next.insert(key, DateTime::now());
    }

    // ------------------------------------------------------------------------
    /// `key` is due at once.
    pub fn due(&mut self, key: &K) {
        self.next.remove(key);
    }

    // ------------------------------------------------------------------------
    /// Those of `keys` whose next run was set before `stale` are due at
    /// once.
    pub fn due_if_older(&mut self, keys: &[K], stale: DateTime) {
        self.next
            .retain(|key, at| !keys.contains(key) || *at > stale);
    }

    // ------------------------------------------------------------------------
    /// The auto-sync of `key` failed; whether that is new, to be said.
    pub fn failed(&mut self, key: K) -> bool {
        self.failing.insert(key)
    }

    // ------------------------------------------------------------------------
    pub fn worked(&mut self, key: &K) {
        self.failing.remove(key);
    }

    // ------------------------------------------------------------------------
    pub fn is_failing(&self, key: &K) -> bool {
        self.failing.contains(key)
    }

    // ------------------------------------------------------------------------
    /// A vault opened: every auto-sync is due, and no failure said.
    pub fn clear(&mut self) {
        self.next.clear();
        self.failing.clear();
    }
}

// ----------------------------------------------------------------------------
/// The Google half of `disconnect_account`: revoke the token at Google
/// (best effort), then forget it but keep the account, marked
/// `disconnected`, so connecting the same Google account again keeps its
/// id. Answered after the `account` event, which also follows when the
/// token file couldn't be removed after the mark was written.
pub fn disconnect(app: &mut App, req: Req, id: Id) {
    let account = match app.google.get(id) {
        Ok(account) => account,
        Err(e) => return req.err(e),
    };
    log::info!(
        "Disconnecting {id} ({})",
        account.email().unwrap_or("no email")
    );
    let token = account
        .client
        .as_ref()
        .map(|c| c.refresh_token().to_string());
    app.run(
        move |cancel| revoke(cancel, id, token),
        move |app, ()| {
            let disconnected = app.google.disconnect(id);
            post_with_calendars(app, id);
            req.answer(disconnected);
        },
    );
}

// ----------------------------------------------------------------------------
/// Revoke `token` at Google, if there is one; failures are only logged
/// (the token file is deleted either way).
fn revoke(cancel: &Cancel, id: Id, token: Option<String>) {
    let Some(token) = token else {
        return;
    };
    match auth::revoke(cancel, &token) {
        Ok(()) => log::info!("Revoked the token of account {id}"),
        Err(e) => log::warn!("Revoking the token of account {id} failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn the_first_due_is_one_never_run_or_whose_time_has_come() {
        let (a, b) = (Id::generate(), Id::generate());
        let now = DateTime::from_unix_millis(1_790_000_000_000);
        let mut syncs = AutoSyncs::default();
        assert_eq!(syncs.first_due([a, b], now), Some(a), "never run: due");
        syncs.listing(a, now);
        assert!(syncs.is_listing());
        assert_eq!(syncs.next[&a], now.plus_seconds(SYNC_EVERY));
        assert_eq!(syncs.first_due([a, b], now), Some(b));
        syncs.next.insert(b, now);
        assert_eq!(syncs.first_due([a, b], now), Some(b), "due at its time");
        syncs.next.insert(b, now.plus_seconds(1));
        assert_eq!(syncs.first_due([a, b], now), None);
        syncs.due(&b);
        assert_eq!(syncs.first_due([a, b], now), Some(b), "made due");
        syncs.listed();
        assert!(!syncs.is_listing());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn auto_syncs_of_their_own_interval_run_that_much_later() {
        let a = Id::generate();
        let now = DateTime::from_unix_millis(1_790_000_000_000);
        let mut syncs = AutoSyncs::every(24 * 60 * 60);
        syncs.listing(a, now);
        assert_eq!(syncs.first_due([a], now.plus_seconds(SYNC_EVERY)), None);
        let day = now.plus_seconds(24 * 60 * 60);
        assert_eq!(syncs.first_due([a], day), Some(a));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_failure_is_said_once_until_it_works_again() {
        let a = Id::generate();
        let mut syncs = AutoSyncs::default();
        assert!(syncs.failed(a), "said");
        assert!(!syncs.failed(a), "not again");
        assert!(syncs.is_failing(&a));
        syncs.worked(&a);
        assert!(syncs.failed(a), "said again");
        syncs.clear();
        assert!(!syncs.is_failing(&a));
    }
}
