//! The calendar sync with Google (calendar.md, api.md#calendar): the mapping
//! between Google's events and the vault's event entities, and the app side of
//! `av_google::calendar_sync` -- building the job from the vault and applying
//! its effects, both on the UI thread.
//!
//! A sync goes plan → run → apply (calendar.md#design): the job is built from
//! the vault, the engine lists and pushes on a worker, and its effects are
//! applied through the vault edit.
//!
//! The auto-sync and its sync points: calendar.md#auto-sync,
//! calendar.md#sync-points; the trash's deletes: calendar.md#two-way-sync;
//! the bookkeeping in the files' `remote:` blocks: vault.md#remote.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use av_google::auth::ScopeAccess;
use av_google::calendar::KEPT_TYPES;
use av_google::calendar_sync::{self, SyncJob};
use av_google::client::Client;
use av_utils::datetime::DateTime;
use av_utils::error::Error;
use av_utils::id::Id;
use av_vault::change::Change;
use av_vault::document::Document;
use av_vault::envelope::{DocumentType, Source};
use av_vault::schema::remote::{CALENDAR_ID, EVENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::json;

use self::apply::apply;
use self::plan::{build_job, calendar_entity};
use crate::app::App;
use crate::auto_sync::AutoSyncs;
use crate::google::accounts::CalendarSource;
use crate::jobs::JobKind;
use crate::protocol::Req;
use crate::texts::Text;
use crate::{google, new_entries};

mod apply;
mod auto_sync;
mod mapping;
mod plan;
mod sources;

pub(crate) use self::auto_sync::{CalendarAutoSync, deleted, waiting_delete};
pub(crate) use self::sources::{list_calendars, set_calendar_source};

// ----------------------------------------------------------------------------
/// A calendar sync. Stopped, it ends itself: its continuation runs with what
/// the sync returned, and records what it already did.
pub static SYNC: JobKind = JobKind {
    name: "Calendar sync",
    vault_bound: true,
    stop: Some(|_, _| {}),
    resume: None,
};

// ----------------------------------------------------------------------------
/// The status of an event deleted in Google.
const CANCELLED: &str = "cancelled";

// ----------------------------------------------------------------------------
/// A calendar source: the account, and Google's id of the calendar.
type SourceKey = (Id, String);

/// Per event of a sync, by its vault-relative path: its id, and the
/// snapshot it was planned with.
type PlannedEvents = HashMap<PathBuf, (Id, String)>;

// ----------------------------------------------------------------------------
/// What the app keeps for the calendar sync: the sync in progress (one
/// at a time), and the auto-syncs' schedule.
#[derive(Default)]
pub struct CalendarState {
    sync: Option<CalendarSync>,
    /// The calendars' auto-syncs.
    auto: AutoSyncs<SourceKey>,
}

// ----------------------------------------------------------------------------
/// A calendar sync in progress (`CalendarState::sync`).
struct CalendarSync {
    job_id: Id,
    account: Id,
    /// Google's id of the synced calendar.
    source: String,
    /// Its name, for the answer of a sync the user started.
    name: String,
    /// The vault's calendar entity of the synced calendar.
    calendar: Id,
    events: PlannedEvents,
    /// Started by the auto-sync: what failed is shown only if the calendar
    /// isn't failing already (`AutoSyncs::is_failing`).
    auto_sync: bool,
}

// ----------------------------------------------------------------------------
/// `calendar_sync`'s args: Google's id of one of the account's checked
/// calendars.
#[derive(Deserialize)]
pub(crate) struct SyncRequest {
    account: Id,
    calendar: String,
}

// ----------------------------------------------------------------------------
/// `calendar_sync {account, calendar}`: sync the checked calendar with the
/// vault as a job, answering `{job}` once it started. The job's events
/// follow: an `entity` event (and `content`, for a changed body) per entity
/// written, a `notice` per failure, then the account (`account`, its
/// `last_sync`) and the job's end with its summary. Stopped (`cancel_job`),
/// the sync still records what it did so far. Refused before any job while
/// another sync runs, while the vault is indexed, for an account that isn't
/// connected or has no calendar access, and for a calendar that isn't one of
/// its sources. It is the user's Sync now, so a new entity whose card is open
/// counts as left (`new_entries`) and goes along.
pub fn calendar_sync(app: &mut App, req: Req, request: SyncRequest) {
    new_entries::leave_all(app);
    if app.calendar.sync.is_some() {
        let what = "a second calendar sync".to_string();
        return req.fail(
            Error::Unsupported { what },
            Text::new("calendar.sync_running"),
        );
    }
    let account = request.account;
    let client = match app.google.connected(account) {
        Ok(client) => client,
        Err(e) => return google::refuse_account(req, e),
    };
    let access = client.scope().calendar;
    if access == ScopeAccess::None {
        let what = "a calendar sync without calendar access".to_string();
        return req.fail(Error::Unsupported { what }, Text::new("calendar.no_access"));
    }
    let Some(source) = find_source(app, account, &request.calendar) else {
        return refuse_source(req);
    };
    let calendar = match calendar_entity(app, account, &source) {
        Ok(calendar) => calendar,
        Err(e) => {
            log::warn!("Creating the calendar {} failed: {e}", source.id);
            return req.fail(e, Text::new("calendar.create_failed"));
        }
    };
    let push = two_way(access, &source);
    let built = build_job(app, account, calendar, &source, push, None);
    let job_id = start(app, client, account, calendar, &source, built);
    req.ok(json!({ "job": job_id }));
}

// ----------------------------------------------------------------------------
/// Whether a sync of `source` writes back to Google: the account's calendar
/// access is Full, and Google lets it change the calendar's events
/// (`CalendarSource::writable`).
fn two_way(access: ScopeAccess, source: &CalendarSource) -> bool {
    access == ScopeAccess::Full && source.writable()
}

// ----------------------------------------------------------------------------
/// What becomes of a change to a synced calendar's events in Google, as its
/// entity tells the page (`EntityMeta::access`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// The sync writes it back.
    TwoWay,
    /// Google keeps its own: the account's calendar access is Read, or
    /// Google lets the account only see the calendar.
    ReadOnly,
    /// It waits: the calendar isn't checked, or its account isn't signed in,
    /// or has no calendar access, so nothing syncs now.
    NotSynced,
}

// ----------------------------------------------------------------------------
/// The access of the calendar entity `calendar`, if it syncs with a Google
/// account.
pub fn access(app: &App, calendar: &Document) -> Option<Access> {
    let Some(Source::Remote(remote)) = calendar.source() else {
        return None;
    };
    let (account, calendar_id) = (remote.account?, remote.get(CALENDAR_ID)?);
    let Ok(google) = app.google.get(account) else {
        return Some(Access::NotSynced);
    };
    let scope = google.scope().calendar;
    let source = find_source(app, account, calendar_id);
    Some(match source {
        Some(source) if scope == ScopeAccess::ReadOnly || !source.writable() => Access::ReadOnly,
        Some(_) if scope == ScopeAccess::Full && app.google.connected(account).is_ok() => {
            Access::TwoWay
        }
        _ => Access::NotSynced,
    })
}

// ----------------------------------------------------------------------------
/// Whether the calendar entity `calendar` is one Google keeps as it is
/// (`Access::ReadOnly`): what its events sync isn't changed in the vault,
/// and they aren't deleted, as the next change in Google would bring them
/// back.
pub fn read_only(app: &App, calendar: &Id) -> bool {
    let entry = app.vault.index().entry(calendar);
    entry.is_some_and(|e| access(app, e.doc()) == Some(Access::ReadOnly))
}

// ----------------------------------------------------------------------------
/// `NotWritable` if the entity `id` is an event Google keeps as it is, of a
/// calendar read-only in Google (`read_only`) or of a kind it keeps
/// (`kept_kind`), for a change of what it syncs: `change` given,
/// one that sets its title, times, zones, place, status, schedule or
/// calendar (a trip's fields and `work` are the vault's own); none, its body
/// or its delete.
pub fn kept_by_google(app: &App, id: &Id, change: Option<&Change>) -> Option<Error> {
    if change.is_some_and(|c| !syncs(c)) {
        return None;
    }
    let entry = app.vault.index().entry(id)?;
    let calendar = entry.doc().roles().event.as_ref()?.calendar;
    let kept = kept_kind(entry.doc()) || calendar.is_some_and(|c| read_only(app, &c));
    kept.then(|| Error::NotWritable {
        path: entry.local().to_path_buf(),
    })
}

// ----------------------------------------------------------------------------
/// Whether the event `doc` is of a kind Google keeps as it is (a birthday,
/// an out of office, ..., `KEPT_TYPES`), as its sync recorded it
/// (`event-type`).
fn kept_kind(doc: &Document) -> bool {
    let Some(Source::Remote(remote)) = doc.source() else {
        return false;
    };
    remote
        .get(EVENT_TYPE)
        .is_some_and(|kind| KEPT_TYPES.contains(&kind))
}

// ----------------------------------------------------------------------------
/// Whether `change` sets what an event syncs with Google (`mapping::EventFields`).
fn syncs(change: &Change) -> bool {
    let event = match change {
        Change::Title(_) => return true,
        Change::Event(event) => event,
        _ => return false,
    };
    event.start.is_some()
        || event.end.is_some()
        || event.tz.is_some()
        || event.end_tz.is_some()
        || event.location.is_some()
        || event.status.is_some()
        || event.schedule.is_some()
        || event.calendar.is_some()
}

// ----------------------------------------------------------------------------
/// Whether the event `id` may move to the calendar `to` (`move_refused`):
/// into a two-way calendar (`Access::TwoWay`), from none or from another
/// two-way one of the same account; Google moves an event within one
/// account only, and a plain one only (no `event-type`). One that was never
/// synced may go to any calendar it could be made in.
pub fn move_refused(app: &App, id: &Id, to: &Id) -> bool {
    let entry = |id: &Id| app.vault.index().entry(id);
    let account = |doc: &Document| match doc.source() {
        Some(Source::Remote(remote)) => remote.account,
        _ => None,
    };
    let Some(target) = entry(to) else {
        return false;
    };
    if entry(id).is_some_and(|e| !matches!(e.doc().source(), Some(Source::Remote(_)))) {
        return read_only(app, to);
    }
    if access(app, target.doc()) != Some(Access::TwoWay) {
        return true;
    }
    let plain = |doc: &Document| match doc.source() {
        Some(Source::Remote(remote)) => remote.get(EVENT_TYPE).is_none(),
        _ => true,
    };
    if entry(id).is_some_and(|e| !plain(e.doc())) {
        return true;
    }
    let from = entry(id).and_then(|e| e.doc().roles().event.as_ref()?.calendar);
    match from.as_ref().and_then(entry) {
        Some(from) if from.doc().id() == *to => false,
        Some(from) => {
            access(app, from.doc()) != Some(Access::TwoWay)
                || account(from.doc()) != account(target.doc())
        }
        None => false,
    }
}

// ----------------------------------------------------------------------------
/// Make the calendar entities the vault lacks of the account's checked
/// calendars, so an event can be moved into one before its first sync. Not
/// while the vault is indexed: one not read yet would be made a second time.
/// A failure is logged only, the calendar's sync makes the entity too.
fn ensure_entities(app: &mut App, account: Id) {
    if app.indexing() {
        return;
    }
    let Ok(found) = app.google.get(account) else {
        return;
    };
    for source in found.calendars().to_vec() {
        if let Err(e) = calendar_entity(app, account, &source) {
            log::warn!("Creating the calendar {} failed: {e}", source.id);
        }
    }
}

// ----------------------------------------------------------------------------
/// Send the account `account`'s calendar entities to the page again, their
/// access having changed with it.
pub fn post_calendars(app: &App, account: Id) {
    let index = app.vault.index();
    let of_account = |doc: &Document| {
        doc.kind() == DocumentType::Calendar
            && matches!(doc.source(), Some(Source::Remote(r)) if r.account == Some(account))
    };
    for entry in index.all().iter().filter(|e| of_account(e.doc())) {
        app.post_entity(entry);
    }
}

// ----------------------------------------------------------------------------
fn find_source(app: &App, account: Id, calendar_id: &str) -> Option<CalendarSource> {
    let account = app.google.get(account).ok()?;
    let calendars = account.calendars();
    calendars.iter().find(|c| c.id == calendar_id).cloned()
}

// ----------------------------------------------------------------------------
/// Refuse a request for a calendar that isn't one of the account's sources.
fn refuse_source(req: Req) {
    let arg = "calendar".to_string();
    req.fail(
        Error::InvalidArgument { arg },
        Text::new("calendar.not_a_source"),
    );
}

// ----------------------------------------------------------------------------
/// `set_calendar_sync`'s args.
#[derive(Deserialize)]
pub(crate) struct SyncSetting {
    account: Id,
    calendar: String,
    enabled: bool,
}

// ----------------------------------------------------------------------------
/// `set_calendar_sync {account, calendar, enabled}`: switch the auto-sync of
/// one of the account's checked calendars on or off. Switched on, it is due
/// at the clock's next tick. Answered after the `account` event.
pub fn set_calendar_sync(app: &mut App, req: Req, setting: SyncSetting) {
    let SyncSetting {
        account,
        calendar,
        enabled,
    } = setting;
    if let Err(e) = app.google.get(account) {
        return req.err(e);
    }
    if find_source(app, account, &calendar).is_none() {
        return refuse_source(req);
    }
    let updated = app
        .google
        .update(account, |a| a.set_calendar_sync(&calendar, enabled));
    match updated {
        Ok(_) => {
            log::info!("Calendar auto-sync of {calendar} ({account}): {enabled}");
            if enabled {
                app.calendar.auto.due(&(account, calendar));
            }
            google::post(app, account);
            req.ok(());
        }
        Err(e) => req.save_failed(e, Text::new("save.account")),
    }
}

// ----------------------------------------------------------------------------
/// Sync `source` with its calendar entity `calendar` as a job, run on a
/// worker: the job built from the vault (`build_job`). A job with changes
/// listed already is an auto-sync's. The calendar's next auto-sync is then
/// `SYNC_EVERY` away. The job's id.
fn start(
    app: &mut App,
    client: Arc<Client>,
    account: Id,
    calendar: Id,
    source: &CalendarSource,
    (job, events): (SyncJob, PlannedEvents),
) -> Id {
    let label = Text::new("calendar.syncing").arg("name", source.name.as_str());
    let job_id = app.start_job(&SYNC, label, 1);
    let auto_sync = job.calendar.listed.is_some();
    log::info!(
        "Calendar sync {job_id}: {} of {account}, {} events, {}{}",
        source.id,
        events.len(),
        if job.push { "two-way" } else { "pull only" },
        if auto_sync { ", auto-sync" } else { "" }
    );
    let key = (account, source.id.clone());
    app.calendar.auto.ran(key, DateTime::now());
    app.calendar.sync = Some(CalendarSync {
        job_id,
        account,
        source: source.id.clone(),
        name: source.name.clone(),
        calendar,
        events,
        auto_sync,
    });
    app.run_job(
        job_id,
        move |cancel| calendar_sync::run_sync(&client, cancel, job),
        move |app, result| apply(app, job_id, result),
    );
    job_id
}

// ----------------------------------------------------------------------------
/// A vault opened: its calendars' auto-syncs are due as soon as its indexing
/// has ended.
pub(crate) fn vault_opened(app: &mut App) {
    app.calendar.auto.clear();
}

#[cfg(test)]
mod tests;
