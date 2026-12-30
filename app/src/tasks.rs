//! The task lists' sync with Google (tasks.md, api.md#tasks): the mapping
//! between Google's tasks and the vault's, and the app side of
//! `av_google::tasks_sync`, as plan → run → apply like the calendars'
//! (calendar.md#design): the job is built from the vault, the engine lists
//! Google's changes on a worker, and its effects are applied through the
//! vault edit. Nothing is written to Google.

use std::collections::HashMap;
use std::path::PathBuf;

use av_google::auth::ScopeAccess;
use av_google::tasks_sync;
use av_utils::error::Error;
use av_utils::id::Id;
use serde::Deserialize;
use serde_json::json;

use crate::app::App;
use crate::google;
use crate::jobs::JobKind;
use crate::protocol::Req;
use crate::texts::Text;
use apply::apply;
use plan::{build_job, list_entity};

mod apply;
mod mapping;
mod plan;
mod sources;

pub(crate) use sources::{list_task_lists, set_task_list_source};

// ----------------------------------------------------------------------------
/// A task list's sync.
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
/// What the app keeps for the task lists' sync: the one in progress.
#[derive(Default)]
pub struct TasksState {
    sync: Option<TaskListSync>,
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
}

/// `task_list_sync`'s args: Google's id of one of the account's checked task
/// lists.
#[derive(Deserialize)]
pub(crate) struct SyncRequest {
    account: Id,
    list: String,
}

// ----------------------------------------------------------------------------
/// `task_list_sync {account, list}`: bring the checked list's changes into
/// the vault as a job, answering `{job}` once it started. The job's events
/// follow: an `entity` event (and `content`, for a changed body) per entity
/// written, `entity_deleted` per task trashed, then the account (`account`,
/// its `last_sync`) and the job's end with its summary. Refused before any
/// job while another list syncs, while the vault is indexed, for an account
/// that isn't connected or has no tasks access, and for a list that isn't one
/// of its sources.
pub fn task_list_sync(app: &mut App, req: Req, request: SyncRequest) {
    let Some(req) = app.once_indexed(req) else {
        return;
    };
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
    let checked = app.google.get(account).ok().and_then(|a| {
        let mut lists = a.task_lists().iter();
        lists.find(|l| l.id == list).cloned()
    });
    let Some(source) = checked else {
        let arg = "list".to_string();
        return req.fail(
            Error::InvalidArgument { arg },
            Text::new("tasks.not_a_source"),
        );
    };
    let list = match list_entity(app, account, &source) {
        Ok(list) => list,
        Err(e) => {
            log::warn!("Creating the task list {} failed: {e}", source.id);
            return req.fail(e, Text::new("tasks.create_failed"));
        }
    };

    let (job, tasks) = build_job(app, account, list, &source.id);
    let label = Text::new("tasks.syncing").arg("name", source.name.as_str());
    let job_id = app.start_job(&SYNC, label, 1);
    log::info!(
        "Task list sync {job_id}: {} of {account}, {} tasks",
        source.id,
        job.tasks.len()
    );
    app.tasks.sync = Some(TaskListSync {
        job_id,
        account,
        source: source.id,
        name: source.name,
        list,
        tasks,
    });
    app.run_job(
        job_id,
        move |cancel| tasks_sync::run_sync(&client, cancel, &job),
        move |app, result| apply(app, job_id, result),
    );
    req.ok(json!({ "job": job_id }));
}

#[cfg(test)]
mod tests;
