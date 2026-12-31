//! The task lists' sync with Google (tasks.md, api.md#tasks): the mapping
//! between Google's tasks and the vault's, and the app side of
//! `av_google::tasks_sync`, as plan → run → apply like the calendars'
//! (calendar.md#design): the job is built from the vault, the engine lists
//! Google's changes and writes the vault's on a worker, and its effects are
//! applied through the vault edit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use av_google::auth::ScopeAccess;
use av_google::client::Client;
use av_google::tasks_sync::{self, TaskListJob};
use av_utils::datetime::DateTime;
use av_utils::error::Error;
use av_utils::id::Id;
use av_vault::change::{Change, TaskChange};
use av_vault::document::Document;
use av_vault::envelope::{DocumentType, Source};
use av_vault::schema::remote::{TASK_ID, TASK_LIST_ID};
use serde::Deserialize;
use serde_json::json;

use self::apply::apply;
use self::plan::{build_job, list_entity};
use crate::app::App;
use crate::auto_sync::AutoSyncs;
use crate::calendar::Access;
use crate::google::accounts::TaskListSource;
use crate::jobs::JobKind;
use crate::protocol::Req;
use crate::texts::Text;
use crate::{google, new_entries};

mod apply;
mod auto_sync;
mod mapping;
mod plan;
mod sources;

pub(crate) use self::auto_sync::{TasksAutoSync, deleted, waiting_delete};
pub(crate) use self::sources::{list_task_lists, set_task_list_source};

// ----------------------------------------------------------------------------
/// A task list's sync. Stopped, it ends itself: its continuation runs with
/// what the sync returned, and records what it already did.
pub static SYNC: JobKind = JobKind {
    name: "Task list sync",
    vault_bound: true,
    stop: Some(|_, _| {}),
    resume: None,
};

// ----------------------------------------------------------------------------
/// Per task a sync may change, by its vault-relative path: its id, and the snapshot
/// it was planned with.
type PlannedTasks = HashMap<PathBuf, (Id, String)>;

// ----------------------------------------------------------------------------
/// A task list as a source: its account, and Google's id of it.
type SourceKey = (Id, String);

// ----------------------------------------------------------------------------
/// What the app keeps for the task lists' sync.
#[derive(Default)]
pub struct TasksState {
    /// The one in progress.
    sync: Option<TaskListSync>,
    /// How many were started: what an auto-sync listed before one is old.
    started: u64,
    auto: AutoSyncs<SourceKey>,
}

// ----------------------------------------------------------------------------
/// A task list's sync in progress (`TasksState::sync`).
struct TaskListSync {
    job_id: Id,
    account: Id,
    /// Google's id of the list.
    source: String,
    /// Its name, for the answer.
    name: String,
    /// The vault's entity of the list.
    list: Id,
    tasks: PlannedTasks,
    /// Started by the auto-sync.
    auto_sync: bool,
}

// ----------------------------------------------------------------------------
/// `task_list_sync`'s args: Google's id of one of the account's checked task
/// lists.
#[derive(Deserialize)]
pub(crate) struct SyncRequest {
    account: Id,
    list: String,
}

// ----------------------------------------------------------------------------
/// `task_list_sync {account, list}`: bring the checked list's changes into
/// the vault, and with Full access the vault's to Google, as a job, answering
/// `{job}` once it started. The job's events follow: an `entity` event (and `content`, for a changed body) per entity
/// written, `entity_deleted` per task trashed, then the account (`account`,
/// its `last_sync`) and the job's end with its summary. Refused before any
/// job while another list syncs, while the vault is indexed, for an account
/// that isn't connected or has no tasks access, and for a list that isn't one
/// of its sources.
pub fn task_list_sync(app: &mut App, req: Req, request: SyncRequest) {
    new_entries::leave_all(app);
    if app.tasks.sync.is_some() {
        let what = "a second task list sync".to_string();
        return req.fail(Error::Unsupported { what }, Text::new("tasks.sync_running"));
    }
    let SyncRequest { account, list } = request;
    let client = match app.google.connected(account) {
        Ok(client) => client,
        Err(e) => return google::refuse_account(req, e),
    };
    if client.scope().tasks == ScopeAccess::None {
        let what = "a task list sync without tasks access".to_string();
        return req.fail(Error::Unsupported { what }, Text::new("tasks.no_access"));
    }
    let Some(source) = find_source(app, account, &list) else {
        return refuse_source(req);
    };
    let list = match list_entity(app, account, &source) {
        Ok(list) => list,
        Err(e) => {
            log::warn!("Creating the task list {} failed: {e}", source.id);
            return req.fail(e, Text::new("tasks.create_failed"));
        }
    };

    let push = client.scope().tasks == ScopeAccess::Full;
    let built = build_job(app, account, list, &source.id, push, None);
    let job_id = start(app, client, account, list, source, built);
    req.ok(json!({ "job": job_id }));
}

// ----------------------------------------------------------------------------
/// The checked task list `list` (Google's id) of `account`.
fn find_source(app: &App, account: Id, list: &str) -> Option<TaskListSource> {
    let lists = app.google.get(account).ok()?.task_lists();
    lists.iter().find(|l| l.id == list).cloned()
}

// ----------------------------------------------------------------------------
fn refuse_source(req: Req) {
    let arg = "list".to_string();
    req.fail(
        Error::InvalidArgument { arg },
        Text::new("tasks.not_a_source"),
    );
}

// ----------------------------------------------------------------------------
/// `set_task_list_sync`'s args.
#[derive(Deserialize)]
pub(crate) struct SyncSetting {
    account: Id,
    list: String,
    enabled: bool,
}

// ----------------------------------------------------------------------------
/// `set_task_list_sync {account, list, enabled}`: switch the auto-sync of one
/// of the account's checked task lists on or off. Switched on, it is due at
/// the clock's next tick. Answered after the `account` event.
pub fn set_task_list_sync(app: &mut App, req: Req, setting: SyncSetting) {
    let SyncSetting {
        account,
        list,
        enabled,
    } = setting;
    if let Err(e) = app.google.get(account) {
        return req.err(e);
    }
    if find_source(app, account, &list).is_none() {
        return refuse_source(req);
    }
    let updated = app
        .google
        .update(account, |a| a.set_task_list_sync(&list, enabled));
    match updated {
        Ok(_) => {
            log::info!("Task list auto-sync of {list} ({account}): {enabled}");
            if enabled {
                app.tasks.auto.due(&(account, list));
            }
            google::post(app, account);
            req.ok(());
        }
        Err(e) => req.save_failed(e, Text::new("save.account")),
    }
}

// ----------------------------------------------------------------------------
/// Sync `source` with its list entity `list` as a job, run on a worker: the
/// job built from the vault (`build_job`). One with changes listed already is
/// an auto-sync's. The list's next auto-sync is then `SYNC_EVERY` away. The
/// job's id.
fn start(
    app: &mut App,
    client: Arc<Client>,
    account: Id,
    list: Id,
    source: TaskListSource,
    (job, tasks): (TaskListJob, PlannedTasks),
) -> Id {
    let label = Text::new("tasks.syncing").arg("name", source.name.as_str());
    let job_id = app.start_job(&SYNC, label, 1);
    let auto_sync = job.listed.is_some();
    log::info!(
        "Task list sync {job_id}: {} of {account}, {} tasks, {}{}",
        source.id,
        job.tasks.len(),
        if job.push { "two-way" } else { "pull only" },
        if auto_sync { ", auto-sync" } else { "" }
    );
    let key = (account, source.id.clone());
    app.tasks.auto.ran(key, DateTime::now());
    app.tasks.started += 1;
    app.tasks.sync = Some(TaskListSync {
        job_id,
        account,
        source: source.id,
        name: source.name,
        list,
        tasks,
        auto_sync,
    });
    app.run_job(
        job_id,
        move |cancel| tasks_sync::run_sync(&client, cancel, &job),
        move |app, result| apply(app, job_id, result),
    );
    job_id
}

// ----------------------------------------------------------------------------
/// A vault opened: its task lists' auto-syncs are due as soon as its indexing
/// has ended.
pub(crate) fn vault_opened(app: &mut App) {
    app.tasks.auto.clear();
}

// ----------------------------------------------------------------------------
/// What becomes of a change to the tasks of the list entity `list` in Google,
/// if it syncs with an account.
pub fn access(app: &App, list: &Document) -> Option<Access> {
    let Some(Source::Remote(remote)) = list.source() else {
        return None;
    };
    let (account, list_id) = (remote.account?, remote.get(TASK_LIST_ID)?);
    let Ok(google) = app.google.get(account) else {
        return Some(Access::NotSynced);
    };
    let checked = google.task_lists().iter().any(|l| l.id == list_id);
    Some(match google.scope().tasks {
        ScopeAccess::ReadOnly if checked => Access::ReadOnly,
        ScopeAccess::Full if checked && app.google.connected(account).is_ok() => Access::TwoWay,
        _ => Access::NotSynced,
    })
}

// ----------------------------------------------------------------------------
/// Whether Google keeps the tasks of the list entity `list` as they are
/// (`Access::ReadOnly`), so that none is made in it here.
pub fn read_only(app: &App, list: &Id) -> bool {
    let entry = app.vault.index().entry(list);
    entry.is_some_and(|e| access(app, e.doc()) == Some(Access::ReadOnly))
}

// ----------------------------------------------------------------------------
/// `NotWritable` if the entity `id` is one of Google's tasks in a list it
/// keeps as it is (`read_only`), for a change of what it syncs: `change`
/// given, one of its title, its day, its list, or whether it is done; none,
/// its text or its delete.
pub fn kept_by_google(app: &App, id: &Id, change: Option<&Change>) -> Option<Error> {
    let entry = app.vault.index().entry(id)?;
    let doc = entry.doc();
    let task = doc.roles().task.as_ref()?;
    if change.is_some_and(|c| !syncs(c, task.status.as_deref())) {
        return None;
    }
    let googles = doc
        .remote_from(None)
        .is_some_and(|r| r.get(TASK_ID).is_some());
    let kept = googles && task.list.is_some_and(|list| read_only(app, &list));
    kept.then(|| Error::NotWritable {
        path: entry.local().to_path_buf(),
    })
}

// ----------------------------------------------------------------------------
/// Whether `change` sets what a task of the status `status` syncs
/// (`mapping::fields_of`).
fn syncs(change: &Change, status: Option<&str>) -> bool {
    match change {
        Change::Title(_) | Change::Task(TaskChange::Due(_) | TaskChange::List(_)) => true,
        Change::Task(TaskChange::Status(to)) => {
            (to.trim() == mapping::DONE) != (status == Some(mapping::DONE))
        }
        Change::Fields(fields) => fields.keys().any(|k| k == "task" || k.starts_with("task.")),
        _ => false,
    }
}

// ----------------------------------------------------------------------------
/// Send the account `account`'s task lists to the page again, their access
/// having changed with it.
pub fn post_lists(app: &App, account: Id) {
    let of_account = |doc: &Document| {
        doc.kind() == DocumentType::TaskList
            && matches!(doc.source(), Some(Source::Remote(r)) if r.account == Some(account))
    };
    let entries = app.vault.index().all();
    for entry in entries.iter().filter(|e| of_account(e.doc())) {
        app.post_entity(entry);
    }
}

#[cfg(test)]
mod tests;
