//! The mapping between Google's tasks and the vault's task entities. Google's
//! notes hold the markdown itself, a line break in them a hard break here.

use av_google::tasks::Task as GoogleTask;
use av_google::tasks_sync::Fields;
use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{Bare, Remote, Roles, Source, Task};
use av_vault::markdown;
use av_vault::schema::remote::{ETAG, SNAPSHOT, TASK_ID, TASK_LIST_ID};

use crate::sys;

/// The statuses the sync writes; any but `done` is open for Google.
const TODO: &str = "todo";
pub(super) const DONE: &str = "done";

// ----------------------------------------------------------------------------
/// The synced fields of Google's `task` as the vault would keep them.
pub(super) fn from_google(task: &GoogleTask) -> Fields {
    let day = |due: &String| DateTime::from_iso8601(due).ok();
    Fields {
        title: task.title.trim().to_string(),
        notes: notes_of(&body_of(task.notes.as_deref())),
        // Google's day, whatever the time zone here.
        due: task.due.as_ref().and_then(day).map(|t| t.date.as_iso8601()),
        done: task.is_done(),
    }
}

// ----------------------------------------------------------------------------
/// The synced fields of the task `doc`.
pub(super) fn fields_of(doc: &Document) -> Fields {
    let task = doc.roles().task.clone().unwrap_or_default();
    Fields {
        title: doc.title().to_string(),
        notes: notes_of(doc.content()),
        due: task
            .due
            .map(|due| day_of(due, sys::utc_offset(due.as_unix()))),
        done: task.status.as_deref() == Some(DONE),
    }
}

// ----------------------------------------------------------------------------
/// The day of `time` on a clock `offset` seconds ahead of UTC, which is what
/// a time is in the vault; a plain date is its own.
pub(super) fn day_of(time: DateTime, offset: i64) -> String {
    let local = match time.time {
        Some(_) => time.plus_seconds(offset),
        None => time,
    };
    local.date.as_iso8601()
}

// ----------------------------------------------------------------------------
/// Google's `notes` as a body.
fn body_of(notes: Option<&str>) -> String {
    let notes = notes.unwrap_or_default().trim();
    if notes.is_empty() {
        return String::new();
    }
    markdown::hard_breaks(notes) + "\n"
}

// ----------------------------------------------------------------------------
/// The body `markdown` as Google's notes.
fn notes_of(markdown: &str) -> String {
    markdown::plain_breaks(markdown).trim().to_string()
}

// ----------------------------------------------------------------------------
/// Write what syncs of `remote` into `doc`, and only what differs: an open
/// task keeps its status, whichever it is, and a due date its time of day
/// while the day is the same.
pub(super) fn take(doc: &mut Document, remote: &GoogleTask) {
    let (here, there) = (fields_of(doc), from_google(remote));
    if here.title != there.title {
        doc.set_title(there.title);
    }
    if here.notes != there.notes {
        doc.set_content(body_of(remote.notes.as_deref()));
    }
    let time = |t: &Option<String>| DateTime::from_iso8601(t.as_deref()?).ok();
    doc.change_roles(|roles| {
        let task = roles.task.get_or_insert_default();
        if here.due != there.due {
            task.due = time(&there.due);
        }
        if there.done && !here.done {
            task.done = time(&remote.completed).or(time(&remote.updated));
            task.status = Some(DONE.to_string());
        } else if here.done && !there.done {
            task.done = None;
            task.status = Some(TODO.to_string());
        }
    });
}

// ----------------------------------------------------------------------------
/// Record in `doc` what of `account`'s task list `list_id` it was synced
/// with: `remote`, whose fields count as synced.
pub(super) fn record(doc: &mut Document, account: Id, list_id: &str, remote: &GoogleTask) {
    let snapshot = from_google(remote).snapshot();
    set_bookkeeping(doc, account, |r| {
        r.set(TASK_LIST_ID, list_id);
        r.set(TASK_ID, &remote.id);
        if let Some(etag) = &remote.etag {
            r.set(ETAG, etag);
        }
        r.set(SNAPSHOT, &snapshot);
    });
}

// ----------------------------------------------------------------------------
/// Change `doc`'s `remote:` block from `account`, a fresh one if it has none
/// from it, which keeps by whom it was made.
pub(super) fn set_bookkeeping(doc: &mut Document, account: Id, change: impl FnOnce(&mut Remote)) {
    let by = doc.source().and_then(|source| source.by()).cloned();
    let mut remote = doc
        .remote_from(Some(&account))
        .cloned()
        .unwrap_or_else(|| Remote {
            account: Some(account),
            by,
            ..Remote::default()
        });
    change(&mut remote);
    doc.set_source(Some(Source::Remote(remote)));
}

// ----------------------------------------------------------------------------
/// Google has no task for `doc` (anymore): it is new to the next sync, if it
/// is in a list.
pub(super) fn forget(doc: &mut Document) {
    let by = doc.source().and_then(|source| source.by()).cloned();
    doc.set_source(Some(Source::Created(Bare {
        by,
        ..Bare::default()
    })));
}

// ----------------------------------------------------------------------------
/// Take `doc` out of its list: a task of the vault's own from then on.
pub(super) fn detach(doc: &mut Document) {
    forget(doc);
    doc.change_roles(|roles| {
        if let Some(task) = &mut roles.task {
            task.list = None;
            task.subtask_of = None;
        }
    });
}

// ----------------------------------------------------------------------------
/// Google's `remote` as a new task of the list entity `list`, a subtask of
/// its parent's entity `parent`, if it has one.
pub(super) fn task_entity(
    remote: &GoogleTask,
    list: Id,
    parent: Option<Id>,
    account: Id,
    list_id: &str,
    now: DateTime,
) -> Document {
    let roles = Roles {
        task: Some(Task {
            list: Some(list),
            subtask_of: parent,
            status: Some(TODO.to_string()),
            ..Task::default()
        }),
        ..Roles::default()
    };
    let mut doc = Document::create(
        roles,
        Source::Created(Bare::default()),
        String::new(),
        Vec::new(),
        FileFormat::Markdown,
        now,
    );
    take(&mut doc, remote);
    record(&mut doc, account, list_id, remote);
    doc
}
