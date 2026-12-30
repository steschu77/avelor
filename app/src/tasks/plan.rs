//! A task list's sync job, built from the vault: its list entity and its
//! tasks as last synced.

use std::path::Path;

use av_google::tasks_sync::{LocalTask, TaskListJob};
use av_utils::datetime::DateTime;
use av_utils::error::Result;
use av_utils::id::Id;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{DocumentType, Remote, Roles, Source, TaskList};
use av_vault::schema::layout;
use av_vault::schema::remote::{ETAG, SNAPSHOT, TASK_ID, TASK_LIST_ID, TIME_MIN, UPDATED_MIN};

use super::PlannedTasks;
use super::mapping::{fields_of, from_google};
use crate::app::App;
use crate::google::accounts::TaskListSource;

// ----------------------------------------------------------------------------
/// The vault's entity of the account's Google task list `list_id`, if there
/// is one.
pub(super) fn find_list(app: &App, account: Id, list_id: &str) -> Option<Id> {
    let of_list = |doc: &Document| {
        doc.kind() == DocumentType::TaskList
            && property(doc, account, TASK_LIST_ID) == Some(list_id)
    };
    let entries = app.vault.index().all();
    let entry = entries.iter().find(|e| of_list(e.doc()));
    entry.map(|e| e.doc().id())
}

// ----------------------------------------------------------------------------
/// The vault's entity of `source`, created in `Tasks/` if there is none yet.
pub(super) fn list_entity(app: &mut App, account: Id, source: &TaskListSource) -> Result<Id> {
    if let Some(list) = find_list(app, account, &source.id) {
        return Ok(list);
    }
    let roles = Roles {
        task_list: Some(TaskList::default()),
        ..Roles::default()
    };
    let mut remote = Remote {
        account: Some(account),
        ..Remote::default()
    };
    remote.set(TASK_LIST_ID, &source.id);
    let doc = Document::create(
        roles,
        Source::Remote(remote),
        source.name.clone(),
        Vec::new(),
        FileFormat::YAML,
    );
    app.edit(|index, changes| index.create(doc, Path::new(layout::TASKS), changes))
}

// ----------------------------------------------------------------------------
/// Make the entities the vault lacks of the account's checked task lists. Not
/// while the vault is indexed: one not read yet would be made a second time.
/// A failure is logged only, the list's sync makes the entity too.
pub(super) fn ensure_entities(app: &mut App, account: Id) {
    if app.indexing() {
        return;
    }
    let Ok(found) = app.google.get(account) else {
        return;
    };
    for source in found.task_lists().to_vec() {
        if let Err(e) = list_entity(app, account, &source) {
            log::warn!("Creating the task list {} failed: {e}", source.id);
        }
    }
}

// ----------------------------------------------------------------------------
/// The job for the list entity `list`, Google's `list_id`; and the ids and
/// snapshots by path of its tasks and of those synced with the account's
/// other lists.
pub(super) fn build_job(
    app: &App,
    account: Id,
    list: Id,
    list_id: &str,
) -> (TaskListJob, PlannedTasks) {
    let mut planned = PlannedTasks::new();
    let (mut tasks, mut elsewhere) = (Vec::new(), Vec::new());
    for entry in app.vault.index().all().iter() {
        let doc = entry.doc();
        let Some(of) = doc.roles().task.as_ref().and_then(|t| t.list) else {
            continue;
        };
        if of != list && property(doc, account, TASK_ID).is_none() {
            continue;
        }
        let fields = fields_of(doc);
        let path = entry.local().to_path_buf();
        planned.insert(path.clone(), (doc.id(), fields.snapshot()));
        let own = |key| property(doc, account, key).map(str::to_string);
        let side = if of == list {
            &mut tasks
        } else {
            &mut elsewhere
        };
        side.push(LocalTask {
            path,
            fields,
            stored_snapshot: own(SNAPSHOT),
            remote_id: own(TASK_ID),
            etag: own(ETAG),
            parent: doc.subtask_of().and_then(|parent| {
                let parent = app.vault.index().entry(&parent)?;
                property(parent.doc(), account, TASK_ID).map(str::to_string)
            }),
        });
    }

    let entry = app.vault.index().entry(&list);
    let marker = |key| property(entry?.doc(), account, key).map(str::to_string);
    let job = TaskListJob {
        remote_list_id: list_id.to_string(),
        updated_min: marker(UPDATED_MIN),
        time_min: marker(TIME_MIN).unwrap_or_else(|| DateTime::now().as_iso8601()),
        normalize: from_google,
        tasks,
        elsewhere,
    };
    (job, planned)
}

// ----------------------------------------------------------------------------
/// The property `key` of `doc`'s `remote:` block from `account`.
pub(super) fn property<'a>(doc: &'a Document, account: Id, key: &str) -> Option<&'a str> {
    doc.remote_from(Some(&account))?.get(key)
}
