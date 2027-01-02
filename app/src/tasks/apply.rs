//! A task list sync's effects applied to the vault: tasks created, changed,
//! trashed and restored.

use std::path::{Path, PathBuf};

use av_google::tasks::Task as GoogleTask;
use av_google::tasks_sync::{Effect, SyncOutput};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::filename;
use av_vault::schema::layout;
use av_vault::schema::remote::{ETAG, SNAPSHOT, TASK_ID, TASK_LIST_ID, TIME_MIN, UPDATED_MIN};

use super::TaskListSync;
use super::mapping::{detach, fields_of, forget, record, set_bookkeeping, take, task_entity};
use super::plan::property;
use crate::app::App;
use crate::edits::{self, titled};
use crate::google;
use crate::jobs::{self, Answer, Wrote};
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// What a sync came to, for the job's summary.
#[derive(Default)]
struct Counts {
    created: usize,
    moved: usize,
    updated: usize,
    pushed: usize,
    deleted: usize,
    restored: usize,
    conflicts: usize,
    failed: usize,
}

impl Counts {
    // ------------------------------------------------------------------------
    fn summary(&self) -> Vec<Text> {
        let counts = vec![
            (self.created, Text::new("count.new")),
            (self.moved, Text::new("count.moved")),
            (self.updated, Text::new("count.updated")),
            (self.pushed, Text::new("count.pushed")),
            (self.deleted, Text::new("count.deleted")),
            (self.restored, Text::new("count.restored")),
            (self.conflicts, Text::new("count.conflicts")),
            (self.failed, Text::new("count.failed")),
        ];
        jobs::count_summary(counts, Text::new("job.nothing_new"))
    }

    // ------------------------------------------------------------------------
    fn wrote(&self) -> bool {
        self.created + self.moved + self.updated + self.deleted + self.restored + self.conflicts > 0
    }
}

// ----------------------------------------------------------------------------
/// The sync ran, or was stopped while it wrote to Google and returned what it
/// did so far: apply its effects in order, and end the job. Ignored if the job
/// is gone.
pub(super) fn apply(app: &mut App, job: Id, result: Result<SyncOutput>) {
    let Some(sync) = app.tasks.sync.take_if(|s| s.job == job) else {
        return;
    };
    let SyncOutput { effects, report } = match result {
        Ok(output) => output,
        Err(Error::Cancelled) => return app.end_job(job, vec![Text::new("job.stopped")]),
        Err(e) => {
            log::warn!("Task list sync {job}: {e}");
            let why = match e {
                Error::Expired => Text::new("calendar.reconnect"),
                e => Text::new("job.failed").arg("error", e.to_string()),
            };
            return app.end_job_answering(job, vec![why], answer(&sync, Wrote::Failed));
        }
    };

    let mut counts = Counts {
        pushed: report.pushed,
        deleted: report.deleted,
        failed: report.too_long.len(),
        ..Counts::default()
    };
    // An auto-sync of a list that failed before says it only once.
    let key = (sync.account, sync.source.clone());
    let quiet = sync.auto_sync && app.tasks.auto.is_failing(&key);
    let say = |app: &App, text: Text| {
        if !quiet {
            app.notice(text);
        }
    };
    for title in &report.too_long {
        say(app, Text::new("tasks.too_long").arg("title", titled(title)));
    }
    for failure in &report.failures {
        // What the stop cancelled isn't a failure; the next sync does it.
        if !matches!(failure.error, Error::Cancelled) {
            counts.failed += 1;
            log::warn!("Writing a task to Google failed: {}", failure.error);
            say(
                app,
                Text::new("calendar.sync_failed").arg("subject", titled(&failure.subject)),
            );
        }
    }
    // The marker only moves on once everything before it is applied.
    let mut clean = true;
    for effect in effects {
        if matches!(effect, Effect::SetMarker { .. }) && !clean {
            log::info!("Task list sync {job}: marker kept for the next run");
            continue;
        }
        match apply_effect(app, &sync, effect, &mut counts) {
            Ok(applied) => clean &= applied,
            Err(e) => {
                clean = false;
                counts.failed += 1;
                log::warn!("Writing a synced task failed: {e}");
                say(app, Text::new("tasks.write_failed"));
            }
        }
    }

    if counts.failed == 0 {
        app.tasks.auto.worked(&key);
    } else if sync.auto_sync {
        app.tasks.auto.failed(key);
    }

    google::finish_sync(app, sync.account, |_| {});
    let wrote = Wrote::task_list(sync.account, &sync.source).if_any(counts.wrote());
    app.end_job_with(job, counts.summary(), answer(&sync, wrote));
}

// ----------------------------------------------------------------------------
/// What a sync the user started tells once it ended, as `wrote` says; an
/// auto-sync's tells nothing (`jobs::Answer`).
fn answer(sync: &TaskListSync, wrote: Wrote) -> Option<Answer> {
    let done = Text::new("calendar.synced").arg("name", sync.name.as_str());
    (!sync.auto_sync).then_some(Answer { done, wrote })
}

// ----------------------------------------------------------------------------
/// Apply `effect`. False: its task changed in the vault while the sync ran,
/// and is left for the next one, which plans it again.
fn apply_effect(
    app: &mut App,
    sync: &TaskListSync,
    effect: Effect,
    counts: &mut Counts,
) -> Result<bool> {
    match effect {
        Effect::Create(remote) => {
            create(app, sync, &remote)?;
            counts.created += 1;
        }
        Effect::Move { path } => {
            // Its list only: also if the task changed meanwhile. Its file stays
            // where it is.
            let Some(&(id, _)) = sync.tasks.get(&path) else {
                return Ok(false);
            };
            edit(app, id, |doc| {
                set_bookkeeping(doc, sync.account, |r| r.set(TASK_LIST_ID, &sync.source));
                doc.change_roles(|roles| {
                    if let Some(task) = &mut roles.task {
                        task.list = Some(sync.list);
                    }
                });
            })?;
            counts.moved += 1;
        }
        Effect::Overwrite { path, remote } => {
            let Some(id) = unchanged(app, sync, &path) else {
                return Ok(false);
            };
            take_remote(app, sync, id, &remote)?;
            counts.updated += 1;
        }
        Effect::Conflict { path, remote } => {
            let Some(id) = unchanged(app, sync, &path) else {
                return Ok(false);
            };
            edits::keep_conflict_copy(app, id, None, |copy| {
                detach(copy);
                copy.add_link(id);
            })?;
            take_remote(app, sync, id, &remote)?;
            counts.conflicts += 1;
        }
        Effect::Trash { path } => {
            let Some(id) = unchanged(app, sync, &path) else {
                return Ok(false);
            };
            // Their own changes in Google say what becomes of its subtasks.
            let subtasks = app.vault.index().subtasks_of(id);
            let subtasks: Vec<Id> = subtasks.map(|e| e.doc().id()).collect();
            for subtask in subtasks {
                edit(app, subtask, |doc| nest(doc, None))?;
            }
            edit(app, id, detach)?;
            app.edit_written(|index, changes| index.delete(&id, changes))?;
            counts.deleted += 1;
        }
        Effect::Detach { path } => {
            let Some(id) = unchanged(app, sync, &path) else {
                return Ok(false);
            };
            edit(app, id, detach)?;
            counts.updated += 1;
        }
        Effect::Restore { path, remote } => return restore(app, sync, &path, remote, counts),
        Effect::Forget { path } => {
            let Some(&(id, _)) = sync.tasks.get(&path) else {
                return Ok(false);
            };
            forget_trashed(app, id, &path)?;
        }
        Effect::SetRemote {
            path,
            remote_id,
            etag,
            snapshot,
        } => {
            // Bookkeeping only: also if the task changed meanwhile, which
            // then still counts as changed.
            let Some(&(id, _)) = sync.tasks.get(&path) else {
                return Ok(false);
            };
            edit(app, id, |doc| {
                set_bookkeeping(doc, sync.account, |r| {
                    r.set(TASK_LIST_ID, &sync.source);
                    r.set(TASK_ID, &remote_id);
                    if let Some(etag) = &etag {
                        r.set(ETAG, etag);
                    }
                    r.set(SNAPSHOT, &snapshot);
                });
            })?;
        }
        Effect::Nest { path, parent } => {
            let Some(&(id, _)) = sync.tasks.get(&path) else {
                return Ok(false);
            };
            let under = parent
                .as_deref()
                .and_then(|of| find_task(app, sync.account, of));
            // A parent that isn't here (done before the first sync) leaves it.
            if under.is_some() || parent.is_none() {
                edit(app, id, |doc| nest(doc, under))?;
            }
        }
        Effect::SetMarker {
            updated_min,
            time_min,
        } => edit(app, sync.list, |doc| {
            set_bookkeeping(doc, sync.account, |r| {
                r.set(UPDATED_MIN, &updated_min);
                r.set(TIME_MIN, &time_min);
            });
        })?,
    }
    Ok(true)
}

// ----------------------------------------------------------------------------
fn edit(app: &mut App, id: Id, change: impl FnOnce(&mut Document)) -> Result<()> {
    app.edit_written(|index, changes| index.edit(&id, changes, change))?;
    Ok(())
}

// ----------------------------------------------------------------------------
/// The id of the task at `path`, if it is still what the job planned with.
fn unchanged(app: &App, sync: &TaskListSync, path: &Path) -> Option<Id> {
    let (id, planned) = sync.tasks.get(path)?;
    let doc = app.vault.index().entry(id)?.doc();
    (fields_of(doc).snapshot() == *planned).then_some(*id)
}

// ----------------------------------------------------------------------------
/// Google's version takes the task `id`.
fn take_remote(app: &mut App, sync: &TaskListSync, id: Id, remote: &GoogleTask) -> Result<()> {
    edit(app, id, |doc| {
        take(doc, remote);
        record(doc, sync.account, &sync.source, remote);
    })
}

// ----------------------------------------------------------------------------
/// A task deleted here, its file at `path` under `.trash`, comes back, with
/// Google's version `remote`, if it changed. If the restore is refused (a file
/// in its place, the file gone), Google's version is a new task.
fn restore(
    app: &mut App,
    sync: &TaskListSync,
    path: &Path,
    remote: Option<GoogleTask>,
    counts: &mut Counts,
) -> Result<bool> {
    let Some(&(id, _)) = sync.tasks.get(path) else {
        return Ok(false);
    };
    let local = in_trash(path).to_path_buf();
    match app.edit(|index, changes| index.restore(&local, changes)) {
        Ok(restored) => {
            if let Some(remote) = &remote {
                edit(app, restored, |doc| {
                    doc.change_roles(|roles| {
                        if let Some(task) = &mut roles.task {
                            task.list = Some(sync.list);
                        }
                    });
                })?;
                take_remote(app, sync, restored, remote)?;
            }
            counts.restored += 1;
        }
        Err(e) => {
            log::info!("{}: not restored ({e})", path.display());
            let Some(remote) = remote else {
                return Ok(false);
            };
            create(app, sync, &remote)?;
            forget_trashed(app, id, path)?;
            counts.created += 1;
        }
    }
    Ok(true)
}

// ----------------------------------------------------------------------------
/// The trashed file of the task `id`, at `path` under `.trash`, forgets
/// Google's task (`mapping::forget`). A file that left the trash meanwhile or
/// holds another entity is left alone.
fn forget_trashed(app: &App, id: Id, path: &Path) -> Result<()> {
    let edited = app.vault.index().edit_trashed(in_trash(path), |doc| {
        if doc.id() == id {
            forget(doc);
        }
    });
    match edited {
        Err(Error::FileNotFound { .. }) => {
            log::info!("{}: no longer in the trash", path.display());
            Ok(())
        }
        edited => edited.map(|_| ()),
    }
}

// ----------------------------------------------------------------------------
/// `path` (under `.trash`) relative to the trash.
fn in_trash(path: &Path) -> &Path {
    path.strip_prefix(layout::TRASH).unwrap_or(path)
}

// ----------------------------------------------------------------------------
/// Make the task `doc` a subtask of `parent`, or of none.
fn nest(doc: &mut Document, parent: Option<Id>) {
    doc.change_roles(|roles| {
        if let Some(task) = &mut roles.task {
            task.subtask_of = parent;
        }
    });
}

// ----------------------------------------------------------------------------
/// A new task for `remote` in the list's folder; a subtask is one of its
/// parent, if that is in the vault.
fn create(app: &mut App, sync: &TaskListSync, remote: &GoogleTask) -> Result<()> {
    let parent = remote.parent.as_deref();
    let parent = parent.and_then(|id| find_task(app, sync.account, id));
    let doc = task_entity(
        remote,
        sync.list,
        parent,
        sync.account,
        &sync.source,
        app.now(),
    );
    let folder = tasks_folder(app, sync.list);
    app.edit(|index, changes| index.create(doc, &folder, changes))?;
    Ok(())
}

// ----------------------------------------------------------------------------
/// The vault's task of the account's Google task `task_id`.
fn find_task(app: &App, account: Id, task_id: &str) -> Option<Id> {
    let entries = app.vault.index().all();
    let entry = entries
        .iter()
        .find(|e| property(e.doc(), account, TASK_ID) == Some(task_id));
    entry.map(|e| e.doc().id())
}

// ----------------------------------------------------------------------------
/// Where the tasks of the list entity `list` go: a folder named after it,
/// beside it.
fn tasks_folder(app: &App, list: Id) -> PathBuf {
    let entry = app.vault.index().entry(&list);
    let beside = entry
        .and_then(|e| e.local().parent())
        .unwrap_or(Path::new(layout::TASKS));
    let title = entry.map_or("", |e| e.doc().title());
    beside.join(filename::folder_name(title))
}
