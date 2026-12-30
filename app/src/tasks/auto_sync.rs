//! A task list's auto-sync: a quiet list of Google's changes, then a sync when
//! there is something to do.

use std::collections::HashSet;

use av_google::auth::ScopeAccess;
use av_google::tasks::Task as GoogleTask;
use av_google::tasks_sync::{self, LocalTask};
use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::Source;
use av_vault::schema::remote::{SNAPSHOT, TASK_ID, TASK_LIST_ID, UPDATED_MIN};
use av_vault::vault::Entry;

use super::mapping::fields_of;
use super::plan::{build_job, find_list, list_entity, property};
use super::{SourceKey, find_source, start};
use crate::app::App;
use crate::auto_sync::{AutoSyncs, Look, Source as SyncSource, Turn, due};
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// The task lists whose auto-sync may run, in the accounts' order: switched
/// on, of a connected account with tasks access.
pub(super) fn auto_sync_sources(app: &App) -> Vec<SourceKey> {
    let accounts = app.google.iter().filter(|account| {
        let client = account.client();
        client.is_some_and(|c| c.scope().tasks != ScopeAccess::None)
    });
    accounts
        .flat_map(|account| {
            let on = account.task_lists().iter().filter(|list| list.auto_sync);
            on.map(|list| (account.id(), list.id.clone()))
        })
        .collect()
}

// ----------------------------------------------------------------------------
/// The task lists' auto-syncs: those of `auto_sync_sources`, none of whose
/// tasks is in edit mode.
pub(crate) struct TasksAutoSync;

impl SyncSource for TasksAutoSync {
    const NAME: &'static str = "Task list auto-sync";
    type Key = SourceKey;
    /// Google's changes, and how many syncs had started before they were
    /// listed (`TasksState::started`).
    type Found = (u64, Vec<GoogleTask>);

    // ------------------------------------------------------------------------
    fn schedule(app: &mut App) -> &mut AutoSyncs<SourceKey> {
        &mut app.tasks.auto
    }

    // ------------------------------------------------------------------------
    fn is_busy(app: &App) -> bool {
        app.tasks.sync.is_some()
    }

    // ------------------------------------------------------------------------
    fn keys(app: &App) -> Vec<SourceKey> {
        let editing = editing_sources(app);
        let mut sources = auto_sync_sources(app);
        sources.retain(|key| !editing.contains(key));
        sources
    }

    // ------------------------------------------------------------------------
    fn look(app: &App, (account, list_id): &SourceKey, _: DateTime) -> Option<Look<Self::Found>> {
        let client = app.google.connected(*account).ok()?;
        let list = find_list(app, *account, list_id).and_then(|id| app.vault.index().entry(&id));
        let marker = list.and_then(|e| property(e.doc(), *account, UPDATED_MIN));
        let marker = marker.map(str::to_string);
        let (list_id, started) = (list_id.clone(), app.tasks.started);
        Some(Box::new(move |cancel| {
            let listed = tasks_sync::list_changes(&client, cancel, &list_id, marker.as_deref())?;
            Ok((started, listed))
        }))
    }

    // ------------------------------------------------------------------------
    fn is_on(app: &App, key: &SourceKey) -> bool {
        auto_sync_sources(app).contains(key)
    }

    // ------------------------------------------------------------------------
    fn waiting_push(app: &App, id: &Id) -> Option<SourceKey> {
        waiting_push(app, id)
    }

    // ------------------------------------------------------------------------
    fn failure(app: &App, (account, list_id): &SourceKey) -> Text {
        let source = find_source(app, *account, list_id);
        let name = source.map_or_else(|| list_id.clone(), |source| source.name);
        Text::new("tasks.auto_sync_failed").arg("name", name)
    }

    // ------------------------------------------------------------------------
    /// Sync the list as a job with what was listed -- or do nothing, if that
    /// changes nothing and nothing waits to be pushed (no job, no write).
    fn found(app: &mut App, key: &SourceKey, (started, listed): Self::Found) -> Turn {
        // A sync started meanwhile may have written what was listed before, as
        // it was then; or one of its tasks is being edited.
        if app.tasks.started != started || editing_sources(app).contains(key) {
            return Turn::Again;
        }
        let (account, list_id) = key;
        let client = app.google.connected(*account);
        let source = find_source(app, *account, list_id);
        let (Ok(client), Some(source)) = (client, source) else {
            return Turn::Started;
        };
        let list = match list_entity(app, *account, &source) {
            Ok(list) => list,
            Err(e) => return Turn::Failed(e),
        };
        let push = client.scope().tasks == ScopeAccess::Full;
        let built = build_job(app, *account, list, list_id, push, Some(listed));
        if !built.0.has_work() {
            log::info!("Task list auto-sync of {list_id}: nothing new");
            return Turn::Worked;
        }
        start(app, client, *account, list, source, built);
        Turn::Started
    }
}

// ----------------------------------------------------------------------------
/// A task was deleted with its subtasks, `id`, and its list would delete one
/// of them in Google (`waiting_delete`, asked before): its auto-sync is due.
pub(crate) fn deleted(app: &mut App, id: &Id, key: SourceKey) {
    due::<TasksAutoSync>(app, &key, &format!("{id} was deleted"));
}

// ----------------------------------------------------------------------------
/// The list of the task `id`, if its auto-sync is on and two-way and would
/// push the task: one never synced, or changed since.
pub(super) fn waiting_push(app: &App, id: &Id) -> Option<SourceKey> {
    let entry = app.vault.index().entry(id)?;
    let key = two_way_auto_sync(app, entry)?;
    let own = |key: &SourceKey, name| property(entry.doc(), key.0, name).map(str::to_string);
    let local = LocalTask {
        path: entry.local().to_path_buf(),
        fields: fields_of(entry.doc()),
        stored_snapshot: own(&key, SNAPSHOT),
        remote_id: own(&key, TASK_ID),
        ..LocalTask::default()
    };
    local.wants_push().then_some(key)
}

// ----------------------------------------------------------------------------
/// The list of the first of the tasks `ids` Google has, if its auto-sync is on
/// and two-way: it would delete the task in Google once it is deleted here.
/// Asked before the delete (`deleted`).
pub(crate) fn waiting_delete<'a>(
    app: &App,
    ids: impl IntoIterator<Item = &'a Id>,
) -> Option<SourceKey> {
    let mut entries = ids.into_iter().filter_map(|id| app.vault.index().entry(id));
    entries.find_map(|entry| {
        let key = two_way_auto_sync(app, entry)?;
        property(entry.doc(), key.0, TASK_ID)
            .is_some()
            .then_some(key)
    })
}

// ----------------------------------------------------------------------------
/// The list source of the task `entry`, if its auto-sync is on and two-way.
fn two_way_auto_sync(app: &App, entry: &Entry) -> Option<SourceKey> {
    let key = source_of(app, entry.doc())?;
    let client = app.google.connected(key.0).ok()?;
    let two_way = client.scope().tasks == ScopeAccess::Full;
    (two_way && auto_sync_sources(app).contains(&key)).then_some(key)
}

// ----------------------------------------------------------------------------
/// The list source of the task `doc`: the account and the Google task list its
/// list entity names.
fn source_of(app: &App, doc: &Document) -> Option<SourceKey> {
    let list = doc.roles().task.as_ref()?.list?;
    let entry = app.vault.index().entry(&list)?;
    let Some(Source::Remote(remote)) = entry.doc().source() else {
        return None;
    };
    Some((remote.account?, remote.get(TASK_LIST_ID)?.to_string()))
}

// ----------------------------------------------------------------------------
/// The lists one of whose tasks the page shows in edit mode: their auto-sync
/// waits, so a change from Google never lands in an open editor.
fn editing_sources(app: &App) -> HashSet<SourceKey> {
    let editing = app.documents.editing();
    let entries = editing.filter_map(|id| app.vault.index().entry(id));
    entries.filter_map(|e| source_of(app, e.doc())).collect()
}
