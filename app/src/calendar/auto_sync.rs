//! A calendar's auto-sync: a quiet list of Google's changes, then a sync when
//! there is something to do.

use std::collections::HashSet;

use av_google::auth::ScopeAccess;
use av_google::calendar_sync;
use av_google::calendar_sync::Changes;
use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::Source;

use super::plan::{
    build_job, calendar_entity, calendar_job, find_calendar, first_sync_start, local_event,
};
use super::{SourceKey, find_source, start, two_way};
use crate::app::App;
use crate::auto_sync::{AutoSyncs, Look, SYNC_EVERY, Source as SyncSource, Turn, tick};
use crate::texts::Text;
use av_vault::schema::remote::CALENDAR_ID;

/// How long after it last looked at Google a calendar syncs when the
/// window is active again, in seconds.
const ACTIVATED_AFTER: i64 = 2 * 60;

// ----------------------------------------------------------------------------
/// The calendars whose auto-sync may run, in the accounts' order: switched
/// on, of a connected account with calendar access.
pub(super) fn auto_sync_sources(app: &App) -> Vec<SourceKey> {
    app.google
        .iter()
        .filter(|account| {
            let client = account.client();
            client.is_some_and(|c| c.scope().calendar != ScopeAccess::None)
        })
        .flat_map(|account| {
            let sources = account.calendars().iter();
            let on = sources.filter(|source| source.auto_sync);
            on.map(|source| (account.id(), source.id.clone()))
        })
        .collect()
}

// ----------------------------------------------------------------------------
/// The calendars' auto-syncs: those of `auto_sync_sources`, none of whose
/// events is in edit mode.
pub(crate) struct CalendarAutoSync;

impl SyncSource for CalendarAutoSync {
    const NAME: &'static str = "Calendar auto-sync";
    type Key = SourceKey;
    type Found = Changes;

    // ------------------------------------------------------------------------
    fn schedule(app: &mut App) -> &mut AutoSyncs<SourceKey> {
        &mut app.calendar.auto
    }

    // ------------------------------------------------------------------------
    fn is_busy(app: &App) -> bool {
        app.calendar.sync.is_some()
    }

    // ------------------------------------------------------------------------
    fn keys(app: &App) -> Vec<SourceKey> {
        let editing = editing_sources(app);
        let mut sources = auto_sync_sources(app);
        sources.retain(|key| !editing.contains(key));
        sources
    }

    // ------------------------------------------------------------------------
    /// The list of Google's changes.
    fn look(app: &App, (account, calendar_id): &SourceKey, now: DateTime) -> Option<Look<Changes>> {
        let client = app.google.connected(*account).ok()?;
        let source = find_source(app, *account, calendar_id)?;
        let calendar = find_calendar(app, *account, calendar_id);
        let cal = calendar_job(app, *account, calendar, &source);
        let time_min = first_sync_start(now).as_iso8601();
        Some(Box::new(move |cancel| {
            calendar_sync::list_changes(&client, cancel, &cal, &time_min)
        }))
    }

    // ------------------------------------------------------------------------
    fn is_on(app: &App, key: &SourceKey) -> bool {
        auto_sync_sources(app).contains(key)
    }

    // ------------------------------------------------------------------------
    fn failure(app: &App, (account, calendar_id): &SourceKey) -> Text {
        let source = find_source(app, *account, calendar_id);
        let name = source.map_or_else(|| calendar_id.clone(), |source| source.name);
        Text::new("calendar.auto_sync_failed").arg("name", name)
    }

    // ------------------------------------------------------------------------
    /// Sync the calendar as a job with what was listed -- or do nothing, if
    /// that changes nothing and nothing waits to be pushed (no job, no
    /// write).
    fn found(app: &mut App, key: &SourceKey, changes: Changes) -> Turn {
        if app.calendar.sync.is_some() || editing_sources(app).contains(key) {
            // A sync started meanwhile, or one of its events is being
            // edited: once either ends.
            return Turn::Again;
        }
        let (account, calendar_id) = key;
        let client = app.google.connected(*account);
        let source = find_source(app, *account, calendar_id);
        let (Ok(client), Some(source)) = (client, source) else {
            return Turn::Started;
        };
        // Without a calendar entity (deleted, or its calendar checked while
        // the vault was indexed) there was no sync token: the full list is
        // work, and the entity is made for it.
        let calendar = match calendar_entity(app, *account, &source) {
            Ok(calendar) => calendar,
            Err(e) => return Turn::Failed(e),
        };
        let push = two_way(client.scope().calendar, &source);
        let built = build_job(app, *account, calendar, &source, push, Some(changes));
        if !built.0.has_work() {
            log::info!("Calendar auto-sync of {calendar_id}: nothing new");
            return Turn::Worked;
        }
        start(app, client, *account, calendar, &source, built);
        Turn::Started
    }
}

// ----------------------------------------------------------------------------
/// Entities the vault now holds differently: written by the app
/// (`App::edit`), saved from an editor, taken in from outside, or
/// leaving edit mode (`documents::set_editing`). An event that waits to be
/// pushed makes its calendar's auto-sync due -- unless it is in edit mode,
/// or new and its card open, whose end is the sync point. Only for a
/// calendar that syncs on its own, two-way.
pub(crate) fn changed<'a>(app: &mut App, ids: impl IntoIterator<Item = &'a Id>) {
    for id in ids {
        if app.documents.is_editing(id) || app.new_entries.is_open(id) {
            continue;
        }
        if let Some(key) = waiting_push(app, id) {
            make_due(app, key, &format!("{id} waits to be pushed"));
        }
    }
}

// ----------------------------------------------------------------------------
/// The event `id` was deleted, and its calendar would delete it in Google
/// (`waiting_delete`, asked before): its auto-sync is due.
pub(crate) fn deleted(app: &mut App, id: &Id, key: SourceKey) {
    make_due(app, key, &format!("{id} was deleted"));
}

// ----------------------------------------------------------------------------
/// The auto-sync of `key` is due now, for the reason `why`.
fn make_due(app: &mut App, key: SourceKey, why: &str) {
    log::info!("Calendar auto-sync of {}: due, {why}", key.1);
    app.calendar.auto.due(&key);
}

// ----------------------------------------------------------------------------
/// The calendar of the event `id`, if its auto-sync is on and two-way and
/// would push the event: one never synced, changed since, or moved to it.
pub(super) fn waiting_push(app: &App, id: &Id) -> Option<SourceKey> {
    let entry = app.vault.index().entry(id)?;
    let key = two_way_auto_sync(app, entry.doc())?;
    let local = local_event(entry.doc(), entry.local(), key.0);
    local.wants_push(&key.1).then_some(key)
}

// ----------------------------------------------------------------------------
/// The calendar of the event `id`, if its auto-sync is on and two-way and
/// would delete the event in Google once it is deleted here: one synced
/// with it, not cancelled. Asked before the delete (`deleted`).
pub(crate) fn waiting_delete(app: &App, id: &Id) -> Option<SourceKey> {
    let entry = app.vault.index().entry(id)?;
    let key = two_way_auto_sync(app, entry.doc())?;
    let local = local_event(entry.doc(), entry.local(), key.0);
    (local.remote_event_id.is_some() && !local.cancelled).then_some(key)
}

// ----------------------------------------------------------------------------
/// The calendar source of the event `doc`, if its auto-sync is on and
/// two-way.
fn two_way_auto_sync(app: &App, doc: &Document) -> Option<SourceKey> {
    let key = source_of(app, doc)?;
    let client = app.google.connected(key.0).ok()?;
    let source = find_source(app, key.0, &key.1)?;
    let two_way = two_way(client.scope().calendar, &source);
    (two_way && auto_sync_sources(app).contains(&key)).then_some(key)
}

// ----------------------------------------------------------------------------
/// The calendar source of the event `doc`: the account and the Google
/// calendar its calendar entity names.
fn source_of(app: &App, doc: &Document) -> Option<SourceKey> {
    let calendar = doc.roles().event.as_ref()?.calendar?;
    let entry = app.vault.index().entry(&calendar)?;
    let Some(Source::Remote(remote)) = entry.doc().source() else {
        return None;
    };
    Some((remote.account?, remote.get(CALENDAR_ID)?.to_string()))
}

// ----------------------------------------------------------------------------
/// The calendars one of whose events the page shows in edit mode: their
/// auto-sync waits, so a change from Google never lands in an open editor.
fn editing_sources(app: &App) -> HashSet<SourceKey> {
    let entries = app
        .documents
        .editing()
        .filter_map(|id| app.vault.index().entry(id));
    entries.filter_map(|e| source_of(app, e.doc())).collect()
}

// ----------------------------------------------------------------------------
/// The window is active again (`App::on_activated`): a calendar whose
/// auto-sync last looked at Google 2 minutes ago or more is due -- a change
/// just made in Google Calendar shows soon -- and the first due runs now.
pub(crate) fn activated(app: &mut App, now: DateTime) {
    // Each look sets the next one `SYNC_EVERY` out (`tick`, `start`):
    // one at least `ACTIVATED_AFTER` ago left the next one that much nearer.
    let stale = now.plus_seconds(SYNC_EVERY - ACTIVATED_AFTER);
    let sources = auto_sync_sources(app);
    app.calendar.auto.due_if_older(&sources, stale);
    tick::<CalendarAutoSync>(app, now);
}
