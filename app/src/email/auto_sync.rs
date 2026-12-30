//! The email auto-sync: a quiet search on the clock, then a fetch of what is
//! new.

use std::collections::HashSet;

use av_google::gmail::{self, EmailFilter};
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::envelope::DocumentType;
use serde::Deserialize;

use super::Origin;
use super::fetch::{FetchPlan, find_account_email, plan_fetch, pump, start_fetch};
use crate::app::App;
use crate::auto_sync::{AutoSyncs, Look, Source, Turn};
use crate::feature_settings::{Analysis, AttachmentSettings, AutoSync};
use crate::google;
use crate::protocol::Req;
use crate::texts::Text;
use av_vault::schema::remote::GMAIL_ID;

// ----------------------------------------------------------------------------
/// `set_email_sync`'s args: the fields that change.
#[derive(Deserialize)]
pub(crate) struct SyncChange {
    pub(super) account: Id,
    #[serde(default)]
    pub(super) enabled: Option<bool>,
    #[serde(default)]
    pub(super) filter: Option<EmailFilter>,
    #[serde(default)]
    pub(super) analysis: Option<Analysis>,
    #[serde(default)]
    pub(super) attachments: Option<AttachmentSettings>,
}

// ----------------------------------------------------------------------------
/// `set_email_sync {account, enabled?, filter?, analysis?, attachments?}`:
/// change the account's auto-sync. Its filter drops the dates (the host
/// sets them); its analysis (its pick is checked when it runs) and
/// attachments are stored as given; switching it on starts it from now --
/// only email that arrives from then on is fetched -- and switching it off
/// keeps the filter. Answered after the `account` event.
pub fn set_email_sync(app: &mut App, req: Req, change: SyncChange) {
    let now = DateTime::now();
    let updated = app.google.update(change.account, |account| {
        let email = account.fetch_email_mut();
        let sync = email.auto_sync.get_or_insert_with(|| AutoSync::new(now));
        if let Some(filter) = change.filter {
            sync.filter = without_dates(filter);
        }
        if let Some(analysis) = change.analysis {
            sync.analysis = Some(analysis);
        }
        if let Some(attachments) = change.attachments {
            sync.attachments = Some(attachments);
        }
        if let Some(enabled) = change.enabled {
            if enabled && !sync.enabled {
                sync.since = now;
            }
            sync.enabled = enabled;
        }
        true
    });
    answer_saved(app, req, change.account, updated);
}

// ----------------------------------------------------------------------------
/// Answer a change of the settings of `account`, saved or not (`updated`),
/// after the `account` event.
pub(super) fn answer_saved(app: &mut App, req: Req, account: Id, updated: Result<bool>) {
    match updated {
        Ok(_) => {
            google::post(app, account);
            req.ok(());
        }
        Err(Error::NotFound) => req.err(Error::NotFound),
        Err(e) => req.save_failed(e, Text::new("save.account")),
    }
}

// ----------------------------------------------------------------------------
/// `filter` without its date conditions.
fn without_dates(mut filter: EmailFilter) -> EmailFilter {
    filter.after = None;
    filter.before = None;
    filter
}

// ----------------------------------------------------------------------------
/// The Gmail query of an auto-sync: `filter`, for the email that arrived
/// since `since`.
pub(super) fn sync_query(filter: &EmailFilter, since: DateTime) -> String {
    let mut filter = without_dates(filter.clone());
    filter.after = Some(since);
    filter.to_query()
}

// ----------------------------------------------------------------------------
/// A vault opened: its accounts' auto-syncs are due as soon as its indexing
/// has ended.
pub(crate) fn vault_opened(app: &mut App) {
    app.email.auto.clear();
}

// ----------------------------------------------------------------------------
/// The accounts' email auto-syncs, those with auto-sync on and a client.
pub(crate) struct EmailAutoSync;

// ----------------------------------------------------------------------------
/// What a search found.
pub(crate) struct Searched {
    pub(super) ids: Vec<String>,
    /// When it began: where the next one starts, once all is fetched.
    pub(super) started: DateTime,
}

impl Source for EmailAutoSync {
    const NAME: &'static str = "Email auto-sync";
    type Key = Id;
    type Found = Searched;

    // ------------------------------------------------------------------------
    fn schedule(app: &mut App) -> &mut AutoSyncs<Id> {
        &mut app.email.auto
    }

    // ------------------------------------------------------------------------
    fn is_busy(app: &App) -> bool {
        app.email.fetch.is_some()
    }

    // ------------------------------------------------------------------------
    fn keys(app: &App) -> Vec<Id> {
        let accounts = app.google.iter().map(|account| account.id());
        accounts
            .filter(|id| Self::is_on(app, id) && app.google.connected(*id).is_ok())
            .collect()
    }

    // ------------------------------------------------------------------------
    fn look(app: &App, account: &Id, _now: DateTime) -> Option<Look<Searched>> {
        let client = app.google.connected(*account).ok()?;
        let sync = settings(app, account)?;
        let query = sync_query(&sync.filter, sync.since);
        log::debug!("Email auto-sync of {account}: the search `{query}`");
        let started = DateTime::now();
        // All of them: the next run starts after this one, so what a limit
        // left out would never come.
        Some(Box::new(move |cancel| {
            let (ids, _more) = gmail::list_message_ids(&client, cancel, &query, usize::MAX)?;
            Ok(Searched { ids, started })
        }))
    }

    // ------------------------------------------------------------------------
    fn is_on(app: &App, account: &Id) -> bool {
        settings(app, account).is_some_and(|sync| sync.enabled)
    }

    // ------------------------------------------------------------------------
    fn failure(app: &App, account: &Id) -> Text {
        Text::new("email.auto_sync_failed").arg("email", find_account_email(app, *account))
    }

    // ------------------------------------------------------------------------
    /// Fetch the new emails as a job -- or do nothing, if there are none (no
    /// job, no write); a fetch's end tells whether it worked
    /// (`fetch::finish`).
    fn found(app: &mut App, account: &Id, Searched { ids, started }: Searched) -> Turn {
        let account = *account;
        // As it is now: a change made while the search ran counts.
        let sync = settings(app, &account);
        let analysis = sync.and_then(|sync| sync.analysis.clone());
        let attachments = sync
            .and_then(|sync| sync.attachments.clone())
            .filter(|a| a.enabled);
        let known = app
            .vault
            .index()
            .remote_values(DocumentType::Email, Some(&account), GMAIL_ID);
        let (queue, _) = plan_fetch(ids, &HashSet::new(), &known);
        if queue.is_empty() {
            log::info!("Email auto-sync of {account}: nothing new");
            return Turn::Worked;
        }
        if app.email.fetch.is_some() {
            return Turn::Again;
        }
        let client = match app.google.connected(account) {
            Ok(client) => client,
            Err(_) => return Turn::Started,
        };
        let email = find_account_email(app, account);
        let plan = FetchPlan {
            account,
            client,
            queue,
            skipped: 0,
            replace: HashSet::new(),
            origin: Origin::AutoSync,
            started,
            analysis,
            attachments,
        };
        start_fetch(app, Text::new("email.syncing").arg("email", email), plan);
        pump(app);
        Turn::Started
    }
}

// ----------------------------------------------------------------------------
/// The auto-sync's settings of `account`.
fn settings<'a>(app: &'a App, account: &Id) -> Option<&'a AutoSync> {
    let account = app.google.get(*account).ok()?;
    account.fetch_email()?.auto_sync.as_ref()
}
