//! The Google Tasks sync engine (tasks.md#design): a task list's changes in
//! Google as effects on the vault, and, two-way, the vault's written to
//! Google. Effects are applied in order; `SetMarker` comes last and must only
//! be applied if everything before it was.
//!
//! The decision core is `plan()`, a pure function over (local tasks, remote
//! changes); `sync()` carries out the writes it asks for. A task is locally
//! changed iff the snapshot of its synced fields differs from the one stored
//! at the last sync; remotely changed iff the snapshot of Google's version,
//! as the local side would store it, does.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::calendar_sync::{Failure, snapshot};
use crate::client::Client;
use crate::tasks::{self, Api, COMPLETED, NEEDS_ACTION, Task, Tasks};

/// The longest title and notes Google takes, in characters.
const LONGEST_TITLE: usize = 1024;
const LONGEST_NOTES: usize = 8192;

// ----------------------------------------------------------------------------
/// What of a task syncs, as Google keeps it.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Fields {
    pub title: String,
    pub notes: String,
    /// The day it is due, `yyyy-mm-dd`.
    pub due: Option<String>,
    pub done: bool,
}

impl Fields {
    // ------------------------------------------------------------------------
    /// The change-detection hash of the fields.
    pub fn snapshot(&self) -> String {
        snapshot(self)
    }

    // ------------------------------------------------------------------------
    fn too_long(&self) -> bool {
        let longer = |text: &str, longest| text.encode_utf16().count() > longest;
        longer(&self.title, LONGEST_TITLE) || longer(&self.notes, LONGEST_NOTES)
    }

    // ------------------------------------------------------------------------
    /// What to write to Google, which has `remote`: only what differs, an
    /// emptied field as `null`.
    fn body(&self, remote: &Fields) -> Value {
        let mut body = Map::new();
        if self.title != remote.title {
            body.insert("title".into(), json!(self.title));
        }
        if self.notes != remote.notes {
            let notes = Some(&self.notes).filter(|n| !n.is_empty());
            body.insert("notes".into(), json!(notes));
        }
        if self.due != remote.due {
            let due = self.due.as_ref().map(|day| format!("{day}T00:00:00.000Z"));
            body.insert("due".into(), json!(due));
        }
        if self.done != remote.done {
            // Google says when it was done; reopened, that goes.
            match self.done {
                true => body.insert("status".into(), json!(COMPLETED)),
                false => {
                    body.insert("completed".into(), Value::Null);
                    body.insert("status".into(), json!(NEEDS_ACTION))
                }
            };
        }
        Value::Object(body)
    }
}

// ----------------------------------------------------------------------------
// job input (built on the caller's UI thread)

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone)]
pub struct LocalTask {
    pub path: PathBuf,
    /// Its synced fields as the file has them.
    pub fields: Fields,
    /// The snapshot recorded at the last sync.
    pub stored_snapshot: Option<String>,
    /// Google's id of it; none for one never synced.
    pub remote_id: Option<String>,
    pub etag: Option<String>,
    /// Google's id of the task it is a subtask of.
    pub parent: Option<String>,
    /// Where that task is, if it is one of the list's.
    pub under: Option<PathBuf>,
    /// Deleted here: its file is in the trash (`path`). A two-way sync deletes
    /// it in Google.
    pub deleted: bool,
}

impl LocalTask {
    // ------------------------------------------------------------------------
    fn changed(&self) -> bool {
        self.stored_snapshot != Some(self.fields.snapshot())
    }

    // ------------------------------------------------------------------------
    /// Whether a two-way sync has something of it to write, if Google changed
    /// nothing.
    pub fn wants_push(&self) -> bool {
        match self.remote_id {
            Some(_) => self.deleted || self.changed(),
            None => !self.deleted,
        }
    }

    // ------------------------------------------------------------------------
    /// Whether `remote`, its synced fields `there`, is as last synced: by its
    /// etag (e.g. the echo of a write of ours), or by what it holds.
    fn untouched_by(&self, remote: &Task, there: &Fields) -> bool {
        (remote.etag.is_some() && remote.etag == self.etag)
            || self.stored_snapshot == Some(there.snapshot())
    }

    // ------------------------------------------------------------------------
    /// Google's id of the task it was deleted with here, itself if it is no
    /// subtask.
    fn deleted_with(&self) -> Option<&str> {
        self.parent.as_deref().or(self.remote_id.as_deref())
    }
}

// ----------------------------------------------------------------------------
pub struct TaskListJob {
    /// Google's id of the list.
    pub remote_list_id: String,
    /// The newest change seen (`Effect::SetMarker`); none before the first
    /// sync, which takes the open tasks only.
    pub updated_min: Option<String>,
    /// When the list was first synced; now, for its first sync.
    pub time_min: String,
    /// Write the vault's changes to Google; else they stay pending.
    pub push: bool,
    /// Google's changes, if listed already (`list_changes`, an auto-sync's).
    pub listed: Option<Vec<Task>>,
    /// A remote task's synced fields as the local side would store them.
    pub normalize: fn(&Task) -> Fields,
    pub tasks: Vec<LocalTask>,
    /// The tasks synced with the account's other lists, one of which may have
    /// been moved to this one: Google keeps its id, and tells the list it left
    /// nothing.
    pub elsewhere: Vec<LocalTask>,
    /// Google's ids of those lists that sync, where a task gone from this one
    /// may be.
    pub other_lists: Vec<String>,
}

impl TaskListJob {
    // ------------------------------------------------------------------------
    /// Whether running the job would change anything, given what was listed;
    /// not listed yet counts as work, as does a first sync, which sets the
    /// marker. A marker alone doesn't: every sync lists its own writes again.
    pub fn has_work(&self) -> bool {
        let (Some(changes), Some(_)) = (&self.listed, &self.updated_min) else {
            return true;
        };
        let (effects, pushes) = plan(self, changes);
        let marker = |e: &Effect| matches!(e, Effect::SetMarker { .. });
        !pushes.is_empty() || !effects.iter().all(marker)
    }
}

// ----------------------------------------------------------------------------
// output (applied on the caller's UI thread)

// ----------------------------------------------------------------------------
#[derive(Debug, PartialEq)]
pub enum Effect {
    /// A new task; a subtask comes after its parent.
    Create(Task),
    /// Moved here from another list; what else changed of it comes after.
    Move { path: PathBuf },
    /// Google's version takes the file.
    Overwrite { path: PathBuf, remote: Task },
    /// Both sides changed: the local version is kept beside, then Google's
    /// takes the file.
    Conflict { path: PathBuf, remote: Task },
    /// Deleted in Google, unchanged here: into the trash, out of its list.
    Trash { path: PathBuf },
    /// Deleted in Google, changed here: it stays, out of its list.
    Detach { path: PathBuf },
    /// Deleted here, changed in Google since, or deleted together with one
    /// that was: back from the trash (`path`), with Google's version if it
    /// differs.
    Restore { path: PathBuf, remote: Option<Task> },
    /// Deleted here and gone in Google: its file in the trash (`path`) forgets
    /// Google's task, but not its list, so restored it goes there as a new one.
    Forget { path: PathBuf },
    /// Only the bookkeeping moves: it is Google's task `remote_id`.
    SetRemote {
        path: PathBuf,
        remote_id: String,
        etag: Option<String>,
        snapshot: String,
    },
    /// In Google it is a subtask of `parent` now, or of none.
    Nest {
        path: PathBuf,
        parent: Option<String>,
    },
    /// Where the next sync continues.
    SetMarker {
        updated_min: String,
        time_min: String,
    },
}

// ----------------------------------------------------------------------------
/// What a sync wrote to Google, and what it couldn't.
#[derive(Debug, Default)]
pub struct Report {
    pub pushed: usize,
    /// Tasks deleted in Google because they were deleted here.
    pub deleted: usize,
    /// The titles of the tasks longer than Google takes.
    pub too_long: Vec<String>,
    pub failures: Vec<Failure>,
}

// ----------------------------------------------------------------------------
/// Everything a sync produced.
#[derive(Debug, Default)]
pub struct SyncOutput {
    pub effects: Vec<Effect>,
    pub report: Report,
}

// ----------------------------------------------------------------------------
/// List the changes of `job`'s list in Google, decide what they do here, and
/// write the vault's (`TaskListJob::push`).
pub fn run_sync(client: &Client, cancel: &Cancel, job: &TaskListJob) -> Result<SyncOutput> {
    let api = Api { client, cancel };
    if let Some(changes) = &job.listed {
        return Ok(sync(&api, job, changes));
    }
    let since = job.updated_min.as_deref();
    let changes = list_changes(client, cancel, &job.remote_list_id, since)?;
    Ok(sync(&api, job, &changes))
}

// ----------------------------------------------------------------------------
/// What changed in Google's list `list_id` since `updated_min`, the marker of
/// the last sync; its open tasks without one. Writes nothing.
pub fn list_changes(
    client: &Client,
    cancel: &Cancel,
    list_id: &str,
    updated_min: Option<&str>,
) -> Result<Vec<Task>> {
    let since = updated_min.map(list_from);
    tasks::list_tasks(client, cancel, list_id, since.as_deref())
}

// ----------------------------------------------------------------------------
/// Carry out the plan for `changes`. A write that failed is told in the
/// report and done by the next run: the task still differs from its snapshot,
/// so the marker may move on without it. Stopped, the rest isn't tried.
fn sync(api: &impl Tasks, job: &TaskListJob, changes: &[Task]) -> SyncOutput {
    let (mut effects, pushes) = plan(job, changes);
    let marker = effects.pop_if(|e| matches!(e, Effect::SetMarker { .. }));
    let mut report = Report::default();
    let mut made = HashMap::new();
    for local in pushes {
        let path = local.path.clone();
        let effect = match push_one(api, job, local, &made, &mut effects) {
            Ok(Pushed::Written(remote)) => {
                report.pushed += 1;
                made.insert(local.path.as_path(), remote.id.clone());
                synced(local, &remote)
            }
            Ok(Pushed::Same(remote)) => synced(local, &remote),
            Ok(Pushed::Conflict(remote)) => Effect::Conflict { path, remote },
            Ok(Pushed::Deleted) => {
                report.deleted += 1;
                Effect::Forget { path }
            }
            Ok(Pushed::Gone) if local.deleted => Effect::Forget { path },
            Ok(Pushed::Gone) => Effect::Detach { path },
            Ok(Pushed::Back(remote)) => Effect::Restore {
                path,
                remote: Some(remote),
            },
            Ok(Pushed::Later) => continue,
            Ok(Pushed::TooLong) => {
                report.too_long.push(local.fields.title.clone());
                continue;
            }
            Err(error) => {
                let stopped = matches!(error, Error::Cancelled);
                report.failures.push(Failure {
                    subject: local.fields.title.clone(),
                    error,
                });
                match stopped {
                    true => break,
                    false => continue,
                }
            }
        };
        effects.push(effect);
    }
    effects.extend(marker);
    SyncOutput { effects, report }
}

// ----------------------------------------------------------------------------
/// `local` is synced as it is, Google's `remote` its counterpart.
fn synced(local: &LocalTask, remote: &Task) -> Effect {
    Effect::SetRemote {
        path: local.path.clone(),
        remote_id: remote.id.clone(),
        etag: remote.etag.clone(),
        snapshot: local.fields.snapshot(),
    }
}

// ----------------------------------------------------------------------------
/// What a push came to (failures are `Err`).
enum Pushed {
    /// Made or changed in Google, which has this now.
    Written(Task),
    /// Google has the same already.
    Same(Task),
    /// Changed in Google too.
    Conflict(Task),
    /// Deleted in Google, as it was here.
    Deleted,
    /// In none of the lists that sync.
    Gone,
    /// Deleted here, changed in Google.
    Back(Task),
    /// Left to a later run: it is in another list by now, whose sync takes it,
    /// or its parent isn't in Google yet.
    Later,
    TooLong,
}

// ----------------------------------------------------------------------------
/// Write `local` to Google, after a look at what it has: the API knows no
/// condition on a write. `made` holds Google's ids of the tasks this run made.
fn push_one(
    api: &impl Tasks,
    job: &TaskListJob,
    local: &LocalTask,
    made: &HashMap<&Path, String>,
    effects: &mut Vec<Effect>,
) -> Result<Pushed> {
    let list = job.remote_list_id.as_str();
    if !local.deleted && local.fields.too_long() {
        return Ok(Pushed::TooLong);
    }
    let Some(id) = local.remote_id.as_deref() else {
        return insert_one(api, list, local, made);
    };
    let Some(remote) = api.get(list, id)? else {
        for other in &job.other_lists {
            if api.get(other, id)?.is_some() {
                return Ok(Pushed::Later);
            }
        }
        return Ok(Pushed::Gone);
    };
    let there = (job.normalize)(&remote);
    let untouched = local.untouched_by(&remote, &there) || there == local.fields;
    if local.deleted {
        if !untouched {
            return Ok(Pushed::Back(remote));
        }
        // Google would delete a subtask restored here with its parent.
        let kept = |t: &&LocalTask| !t.deleted && t.parent.as_deref() == Some(id);
        for subtask in job.tasks.iter().filter(kept) {
            if let Some(subtask_id) = &subtask.remote_id {
                api.unnest(list, subtask_id)?;
                effects.push(Effect::Nest {
                    path: subtask.path.clone(),
                    parent: None,
                });
            }
        }
        api.delete(list, id)?;
        return Ok(Pushed::Deleted);
    }
    if there == local.fields {
        return Ok(Pushed::Same(remote));
    }
    if !untouched {
        return Ok(Pushed::Conflict(remote));
    }
    let body = local.fields.body(&there);
    Ok(Pushed::Written(api.patch(list, id, &body)?))
}

// ----------------------------------------------------------------------------
/// Make `local`, never synced, in Google, a subtask under its parent. A parent
/// Google refuses (gone meanwhile, or a subtask there) leaves it on its own.
fn insert_one(
    api: &impl Tasks,
    list: &str,
    local: &LocalTask,
    made: &HashMap<&Path, String>,
) -> Result<Pushed> {
    let parent = match (&local.parent, &local.under) {
        (Some(parent), _) => Some(parent),
        (None, Some(under)) => match made.get(under.as_path()) {
            Some(parent) => Some(parent),
            None => return Ok(Pushed::Later),
        },
        (None, None) => None,
    };
    let body = local.fields.body(&Fields::default());
    let refused = |e: &Error| {
        matches!(
            e,
            Error::Http {
                status: 400 | 404,
                ..
            }
        )
    };
    let task = match api.insert(list, parent.map(String::as_str), &body) {
        Err(e) if parent.is_some() && refused(&e) => api.insert(list, None, &body)?,
        result => result?,
    };
    Ok(Pushed::Written(task))
}

// ----------------------------------------------------------------------------
/// Where a list starts that continues from the change seen last at
/// `updated_min`: a second before, as another change may share its second.
fn list_from(updated_min: &str) -> String {
    match DateTime::from_iso8601(updated_min) {
        Ok(time) => time.plus_seconds(-1).as_iso8601(),
        Err(_) => updated_min.to_string(),
    }
}

// ----------------------------------------------------------------------------
/// What `changes`, Google's, do here, and the local tasks to write to Google,
/// two-way only:
///
/// | remote          | not here | unchanged here | changed here  | deleted here |
/// |-----------------|----------|----------------|---------------|--------------|
/// | deleted         | nothing  | trash          | detach        | forget       |
/// | equal to local  |          | refresh        | refresh       | write        |
/// | untouched       |          | refresh        | write         | write        |
/// | otherwise       | create   | overwrite      | conflict      | restore      |
///
/// One way, one changed here stays pending. One not here but in another list
/// of the account was moved: it comes into this one, and the table's row for
/// one here follows. One not here that equals a task here never synced is that
/// one, made by a run that was stopped before it recorded it.
///
/// One done before the list's first sync isn't taken: that sync brought only
/// the open ones, and an old one is listed later when it is cleared. A
/// refresh that would record what is recorded already is left out. The last
/// of a task's changes counts. Which task it is a subtask of follows Google
/// beside all this, as it isn't changed here.
///
/// Google deletes a task's subtasks with it, so what was deleted together here
/// comes back together if Google changed any of it, or added a subtask.
///
/// The writes come parents first, but deletes subtasks first.
pub(crate) fn plan<'a>(
    job: &'a TaskListJob,
    changes: &[Task],
) -> (Vec<Effect>, Vec<&'a LocalTask>) {
    let (known, elsewhere) = (by_remote_id(&job.tasks), by_remote_id(&job.elsewhere));
    let last: BTreeMap<&str, &Task> = changes.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut unsynced: Vec<&LocalTask> = job.tasks.iter().filter(|_| job.push).collect();
    unsynced.retain(|l| l.remote_id.is_none() && !l.deleted);

    let mut effects = Vec::new();
    let (mut new, mut nested) = (Vec::new(), Vec::new());
    let (mut settled, mut pushes) = (HashSet::new(), Vec::new());
    let mut back: HashSet<&str> = HashSet::new();
    for (&id, &remote) in &last {
        let there = (job.normalize)(remote);
        let mut local = known.get(id).or_else(|| elsewhere.get(id)).copied();
        if local.is_none() && !remote.deleted {
            let same = unsynced.iter().position(|l| l.fields == there);
            local = same.map(|i| unsynced.remove(i));
        }
        let Some(local) = local else {
            // Deleted: not here, or in the list it was moved to.
            if !remote.deleted && !done_before(remote, &job.time_min) {
                back.extend(remote.parent.as_deref());
                new.push(remote);
            }
            continue;
        };
        let moved = !known.contains_key(id) && local.remote_id.is_some();
        if moved && remote.deleted {
            continue;
        }
        if moved && !local.deleted {
            let path = local.path.clone();
            effects.push(Effect::Move { path });
        }
        if !remote.deleted && !local.deleted && local.parent != remote.parent {
            nested.push(Effect::Nest {
                path: local.path.clone(),
                parent: remote.parent.clone(),
            });
        }
        settled.insert(&local.path);
        match change_of(local, remote, &there, job.push) {
            Change::Nothing => {}
            Change::Push => pushes.push(local),
            Change::Effect(effect) => {
                if matches!(*effect, Effect::Restore { .. }) {
                    back.extend(local.deleted_with());
                }
                effects.push(*effect);
            }
        }
    }
    // Google nests one level: the parents, then their subtasks.
    new.sort_by_key(|t| t.parent.is_some());
    effects.extend(new.into_iter().cloned().map(Effect::Create));
    // Under a parent that may be new itself.
    effects.extend(nested);

    if job.push {
        // Of a task deleted here and one here by the same id, the latter.
        let held = |l: &LocalTask| {
            let id = l.remote_id.as_deref();
            id.is_none_or(|id| known.get(id).is_some_and(|k| k.path == l.path))
        };
        let left = job.tasks.iter().filter(|l| !settled.contains(&l.path));
        pushes.extend(left.filter(|l| l.wants_push() && held(l)));
    }
    pushes.retain(|l| {
        let returns = l.deleted && l.deleted_with().is_some_and(|id| back.contains(id));
        if returns {
            effects.push(Effect::Restore {
                path: l.path.clone(),
                remote: None,
            });
        }
        !returns
    });
    pushes.sort_by_key(|l| match l.deleted {
        true => l.parent.is_none(),
        false => l.under.is_some(),
    });

    let seen = changes.iter().filter_map(|t| t.updated.as_deref());
    let updated_min = seen
        .chain(job.updated_min.as_deref())
        .max_by_key(|t| DateTime::from_iso8601(t).map_or(i64::MIN, |t| t.as_unix()));
    // An empty list has no change to continue from: from its first sync on.
    let updated_min = updated_min.unwrap_or(&job.time_min).to_string();
    if job.updated_min.as_ref() != Some(&updated_min) {
        effects.push(Effect::SetMarker {
            updated_min,
            time_min: job.time_min.clone(),
        });
    }
    (effects, pushes)
}

// ----------------------------------------------------------------------------
/// The tasks by Google's id; of one deleted here and one here, the latter.
fn by_remote_id(tasks: &[LocalTask]) -> HashMap<&str, &LocalTask> {
    let (deleted, here): (Vec<_>, Vec<_>) = tasks.iter().partition(|l| l.deleted);
    let tasks = deleted.into_iter().chain(here);
    tasks
        .filter_map(|l| Some((l.remote_id.as_deref()?, l)))
        .collect()
}

// ----------------------------------------------------------------------------
/// Whether `task` was done before `time`; one done at a time unknown counts
/// as done when it was last changed.
fn done_before(task: &Task, time: &str) -> bool {
    let done = task.completed.as_deref().or(task.updated.as_deref());
    let unix = |t: &str| DateTime::from_iso8601(t).ok().map(|t| t.as_unix());
    task.is_done() && done.and_then(unix) < unix(time)
}

// ----------------------------------------------------------------------------
/// What a change in Google does (`plan`).
enum Change {
    Nothing,
    Effect(Box<Effect>),
    /// The local task goes to Google.
    Push,
}

// ----------------------------------------------------------------------------
/// What the change `remote`, its synced fields `there`, does to `local`, the
/// task it is of (`plan`).
fn change_of(local: &LocalTask, remote: &Task, there: &Fields, push: bool) -> Change {
    let effect = |effect| Change::Effect(Box::new(effect));
    let path = local.path.clone();
    let same = *there == local.fields;
    let untouched = local.untouched_by(remote, there);
    if local.deleted {
        return match remote.deleted {
            true => effect(Effect::Forget { path }),
            false if same || untouched => Change::Push,
            false => effect(Effect::Restore {
                path,
                remote: Some(remote.clone()),
            }),
        };
    }
    let changed = local.changed();
    if remote.deleted {
        return effect(match changed {
            true => Effect::Detach { path },
            false => Effect::Trash { path },
        });
    }
    if untouched && !same && changed && push {
        return Change::Push;
    }
    if same || untouched {
        // What counts as synced: a change made here stays one.
        let snapshot = match (&local.stored_snapshot, same) {
            (Some(stored), false) => stored.clone(),
            _ => there.snapshot(),
        };
        let recorded = local.stored_snapshot.as_ref() == Some(&snapshot)
            && local.remote_id.is_some()
            && remote.etag == local.etag;
        return match recorded {
            true => Change::Nothing,
            false => effect(Effect::SetRemote {
                path,
                remote_id: remote.id.clone(),
                etag: remote.etag.clone(),
                snapshot,
            }),
        };
    }
    let remote = remote.clone();
    effect(match changed {
        true => Effect::Conflict { path, remote },
        false => Effect::Overwrite { path, remote },
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const FIRST: &str = "2026-10-01T08:00:00Z";
    const SEEN: &str = "2026-10-02T08:00:00.000Z";
    const NOW: &str = "2026-10-03T08:00:00.000Z";

    // ------------------------------------------------------------------------
    fn normalize(task: &Task) -> Fields {
        Fields {
            title: task.title.clone(),
            notes: task.notes.clone().unwrap_or_default(),
            due: task.due.as_ref().map(|d| d[..10].to_string()),
            done: task.is_done(),
        }
    }

    // ------------------------------------------------------------------------
    fn remote(id: &str, title: &str) -> Task {
        Task {
            id: id.into(),
            title: title.into(),
            etag: Some("new".into()),
            updated: Some(NOW.into()),
            status: "needsAction".into(),
            ..Task::default()
        }
    }

    // ------------------------------------------------------------------------
    fn done(id: &str, at: &str) -> Task {
        Task {
            status: "completed".into(),
            completed: Some(at.into()),
            ..remote(id, "Done")
        }
    }

    // ------------------------------------------------------------------------
    /// The task `id`, synced as `synced`, `title` here now.
    fn local(id: &str, synced: &str, title: &str) -> LocalTask {
        LocalTask {
            path: PathBuf::from(id),
            fields: normalize(&remote(id, title)),
            stored_snapshot: Some(normalize(&remote(id, synced)).snapshot()),
            remote_id: Some(id.into()),
            etag: Some("old".into()),
            ..LocalTask::default()
        }
    }

    // ------------------------------------------------------------------------
    fn job(tasks: Vec<LocalTask>) -> TaskListJob {
        TaskListJob {
            remote_list_id: "list".into(),
            updated_min: Some(SEEN.into()),
            time_min: FIRST.into(),
            push: false,
            listed: None,
            normalize,
            tasks,
            elsewhere: vec![],
            other_lists: vec!["other".into()],
        }
    }

    // ------------------------------------------------------------------------
    /// The effects but the marker, which is checked on its own.
    fn planned(tasks: Vec<LocalTask>, changes: &[Task]) -> Vec<Effect> {
        let mut effects = plan(&job(tasks), changes).0;
        effects.retain(|e| !matches!(e, Effect::SetMarker { .. }));
        effects
    }

    // ------------------------------------------------------------------------
    #[test]
    fn each_change_does_what_the_table_says() {
        let path = || PathBuf::from("a");
        let there = remote("a", "There");
        let gone = Task {
            deleted: true,
            ..remote("a", "Old")
        };
        let same = || vec![local("a", "Old", "Old")];
        let mine = || vec![local("a", "Old", "Mine")];
        let (new, overwrite, conflict) = (
            Effect::Create(there.clone()),
            Effect::Overwrite {
                path: path(),
                remote: there.clone(),
            },
            Effect::Conflict {
                path: path(),
                remote: there.clone(),
            },
        );
        let refresh = |title| Effect::SetRemote {
            path: path(),
            remote_id: "a".into(),
            etag: Some("new".into()),
            snapshot: normalize(&remote("a", title)).snapshot(),
        };
        let cases = [
            (vec![], &there, Some(new)),
            (vec![], &gone, None),
            (same(), &there, Some(overwrite)),
            (mine(), &there, Some(conflict)),
            (same(), &gone, Some(Effect::Trash { path: path() })),
            (mine(), &gone, Some(Effect::Detach { path: path() })),
        ];
        for (i, (tasks, change, effect)) in cases.into_iter().enumerate() {
            let effects = planned(tasks, std::slice::from_ref(change));
            assert_eq!(effects, Vec::from_iter(effect), "case {i}");
        }
        // Google's is the one synced last, or already the one here.
        assert_eq!(planned(same(), &[remote("a", "Old")]), [refresh("Old")]);
        assert_eq!(planned(mine(), &[remote("a", "Old")]), [refresh("Old")]);
        assert_eq!(planned(mine(), &[remote("a", "Mine")]), [refresh("Mine")]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_change_recorded_already_is_nothing_new() {
        let recorded = LocalTask {
            etag: Some("new".into()),
            ..local("a", "Old", "Old")
        };
        assert_eq!(planned(vec![recorded], &[remote("a", "Old")]), []);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_moved_from_another_list_stays_the_same_task() {
        let moved = |title: &str, change: Task| {
            let job = TaskListJob {
                updated_min: Some(NOW.into()),
                elsewhere: vec![local("a", "Old", title)],
                ..job(vec![])
            };
            plan(&job, &[change]).0
        };
        let path = || PathBuf::from("a");
        let here = || Effect::Move { path: path() };
        let there = || remote("a", "There");
        let overwrite = Effect::Overwrite {
            path: path(),
            remote: there(),
        };
        let conflict = Effect::Conflict {
            path: path(),
            remote: there(),
        };
        assert_eq!(moved("Old", there()), [here(), overwrite]);
        assert_eq!(moved("Mine", there()), [here(), conflict]);
        let unchanged = Task {
            etag: Some("old".into()),
            ..remote("a", "Old")
        };
        assert_eq!(moved("Old", unchanged), [here()]);
        let gone = Task {
            deleted: true,
            ..there()
        };
        assert_eq!(moved("Old", gone), [], "deleted here, or moved on");
        assert!(moved("Old", done("a", FIRST)).contains(&here()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_done_before_the_first_sync_isnt_taken() {
        let (before, since) = (done("a", "2026-09-30T08:00:00Z"), done("b", NOW));
        let effects = planned(vec![], &[before.clone(), since.clone()]);
        assert_eq!(effects, [Effect::Create(since)]);

        let known = planned(vec![local("a", "Old", "Old")], &[before]);
        assert!(
            matches!(known[..], [Effect::Overwrite { .. }]),
            "one here is"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn subtasks_come_after_their_parents_and_a_tasks_last_change_counts() {
        let sub = Task {
            parent: Some("b".into()),
            ..remote("a", "Sub")
        };
        let effects = planned(
            vec![],
            &[remote("b", "First"), sub.clone(), remote("b", "Last")],
        );
        assert_eq!(
            effects,
            [Effect::Create(remote("b", "Last")), Effect::Create(sub)]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_nested_in_google_follows() {
        let under = |parent: Option<&str>, of: Option<&str>| {
            let task = LocalTask {
                parent: parent.map(str::to_string),
                etag: Some("new".into()),
                ..local("a", "Old", "Old")
            };
            let change = Task {
                parent: of.map(str::to_string),
                ..remote("a", "Old")
            };
            planned(vec![task], &[change])
        };
        let nest = |parent: Option<&str>| Effect::Nest {
            path: "a".into(),
            parent: parent.map(str::to_string),
        };
        assert_eq!(under(None, Some("p")), [nest(Some("p"))]);
        assert_eq!(under(Some("p"), None), [nest(None)]);
        assert_eq!(under(Some("p"), Some("p")), []);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_marker_is_the_newest_change_seen() {
        let marker = |updated_min: Option<&str>, changes: &[Task]| {
            let job = TaskListJob {
                updated_min: updated_min.map(str::to_string),
                ..job(vec![])
            };
            plan(&job, changes).0.into_iter().find_map(|e| match e {
                Effect::SetMarker {
                    updated_min,
                    time_min,
                } => Some((updated_min, time_min)),
                _ => None,
            })
        };
        let at = |updated: &str| Some((updated.to_string(), FIRST.to_string()));
        let older = Task {
            updated: Some("2026-09-01T08:00:00.000Z".into()),
            ..remote("a", "A")
        };
        assert_eq!(marker(None, &[remote("b", "B"), older.clone()]), at(NOW));
        assert_eq!(marker(None, &[]), at(FIRST), "an empty list");
        assert_eq!(marker(Some(SEEN), &[older]), None, "never back");
        assert_eq!(marker(Some(SEEN), &[]), None);
        assert_eq!(list_from(SEEN), "2026-10-02T07:59:59Z");
    }

    // ------------------------------------------------------------------------
    /// Google's side of a two-way sync: its tasks by list and id, and the
    /// calls that changed them.
    #[derive(Default)]
    struct Fake {
        tasks: RefCell<BTreeMap<(String, String), Task>>,
        calls: RefCell<Vec<String>>,
        /// The call that fails, by how it starts, and its status.
        fails: Option<(&'static str, u16)>,
    }

    impl Fake {
        // --------------------------------------------------------------------
        fn with(tasks: &[Task]) -> Self {
            let fake = Self::default();
            for task in tasks {
                fake.put("list", task.clone());
            }
            fake
        }

        // --------------------------------------------------------------------
        fn put(&self, list: &str, task: Task) {
            let key = (list.to_string(), task.id.clone());
            self.tasks.borrow_mut().insert(key, task);
        }

        // --------------------------------------------------------------------
        fn call(&self, call: String) -> Result<()> {
            self.calls.borrow_mut().push(call.clone());
            match self.fails {
                Some((start, status)) if call.starts_with(start) => Err(Error::Http {
                    status,
                    reason: String::new(),
                    msg: String::new(),
                }),
                _ => Ok(()),
            }
        }

        // --------------------------------------------------------------------
        /// `task` with what `body` names.
        fn take(mut task: Task, body: &Value) -> Task {
            let text = |v: &Value| v.as_str().map(str::to_string);
            for (key, value) in body.as_object().unwrap() {
                match key.as_str() {
                    "title" => task.title = text(value).unwrap(),
                    "notes" => task.notes = text(value),
                    "due" => task.due = text(value),
                    "status" => task.status = text(value).unwrap(),
                    "completed" => task.completed = text(value),
                    other => panic!("{other}"),
                }
            }
            task.etag = Some("written".into());
            task
        }
    }

    impl Tasks for Fake {
        // --------------------------------------------------------------------
        fn get(&self, list: &str, task: &str) -> Result<Option<Task>> {
            let key = (list.to_string(), task.to_string());
            Ok(self.tasks.borrow().get(&key).cloned())
        }

        // --------------------------------------------------------------------
        fn insert(&self, list: &str, parent: Option<&str>, body: &Value) -> Result<Task> {
            let title = body["title"].as_str().unwrap();
            let under = parent.map(|p| format!(" under {p}")).unwrap_or_default();
            self.call(format!("insert {title}{under}"))?;
            let task = Task {
                id: format!("new-{title}"),
                parent: parent.map(str::to_string),
                status: NEEDS_ACTION.into(),
                ..Task::default()
            };
            let task = Self::take(task, body);
            self.put(list, task.clone());
            Ok(task)
        }

        // --------------------------------------------------------------------
        fn patch(&self, list: &str, task: &str, body: &Value) -> Result<Task> {
            self.call(format!("patch {task} {body}"))?;
            let task = Self::take(self.get(list, task)?.unwrap(), body);
            self.put(list, task.clone());
            Ok(task)
        }

        // --------------------------------------------------------------------
        fn delete(&self, list: &str, task: &str) -> Result<()> {
            self.call(format!("delete {task}"))?;
            let mut tasks = self.tasks.borrow_mut();
            tasks.retain(|(l, id), t| {
                l != list || (id != task && t.parent.as_deref() != Some(task))
            });
            Ok(())
        }

        // --------------------------------------------------------------------
        fn unnest(&self, _: &str, task: &str) -> Result<()> {
            self.call(format!("unnest {task}"))
        }
    }

    // ------------------------------------------------------------------------
    /// A two-way sync of `tasks` with `fake`, which lists `changes`: its
    /// calls, its effects but the marker, and its report.
    fn two_way(
        fake: &Fake,
        tasks: Vec<LocalTask>,
        changes: &[Task],
    ) -> (Vec<String>, Vec<Effect>, Report) {
        let job = TaskListJob {
            push: true,
            listed: None,
            ..job(tasks)
        };
        let SyncOutput {
            mut effects,
            report,
        } = sync(fake, &job, changes);
        effects.retain(|e| !matches!(e, Effect::SetMarker { .. }));
        (fake.calls.take(), effects, report)
    }

    // ------------------------------------------------------------------------
    /// The task `title`, never synced, in the file of that name.
    fn made(title: &str) -> LocalTask {
        LocalTask {
            path: PathBuf::from(title),
            fields: normalize(&remote("", title)),
            ..LocalTask::default()
        }
    }

    // ------------------------------------------------------------------------
    fn trashed(id: &str) -> LocalTask {
        LocalTask {
            deleted: true,
            ..local(id, "Old", "Old")
        }
    }

    // ------------------------------------------------------------------------
    fn recorded(path: &str, remote_id: &str, title: &str) -> Effect {
        Effect::SetRemote {
            path: path.into(),
            remote_id: remote_id.into(),
            etag: Some("written".into()),
            snapshot: normalize(&remote("", title)).snapshot(),
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_change_here_is_written_whether_google_lists_the_task_or_not() {
        let old = remote("a", "Old");
        let mine = || vec![local("a", "Old", "Mine")];
        for changes in [&[][..], std::slice::from_ref(&old)] {
            let fake = Fake::with(std::slice::from_ref(&old));
            let (calls, effects, report) = two_way(&fake, mine(), changes);
            assert_eq!(calls, [r#"patch a {"title":"Mine"}"#]);
            assert_eq!(effects, [recorded("a", "a", "Mine")]);
            assert_eq!(report.pushed, 1);
        }
        // Changed there too, though not listed yet; the same there already.
        let fake = Fake::with(&[remote("a", "There")]);
        let conflict = Effect::Conflict {
            path: "a".into(),
            remote: remote("a", "There"),
        };
        assert_eq!(two_way(&fake, mine(), &[]).1, [conflict]);
        let fake = Fake::with(&[remote("a", "Mine")]);
        let (calls, effects, _) = two_way(&fake, mine(), &[]);
        assert!(calls.is_empty() && matches!(effects[..], [Effect::SetRemote { .. }]));
        // One way, nothing is asked or written.
        assert!(plan(&job(mine()), &[]).1.is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_write_names_only_what_differs_and_clears_with_null() {
        let full = Fields {
            title: "T".into(),
            notes: "N".into(),
            due: Some("2026-10-05".into()),
            done: true,
        };
        let empty = Fields {
            title: "T".into(),
            ..Fields::default()
        };
        assert_eq!(
            full.body(&empty),
            json!({ "notes": "N", "due": "2026-10-05T00:00:00.000Z", "status": "completed" })
        );
        assert_eq!(
            empty.body(&full),
            json!({ "notes": null, "due": null, "status": "needsAction", "completed": null })
        );
        assert_eq!(full.body(&full), json!({}));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_task_is_made_before_its_subtasks() {
        let sub = |title: &str, parent: Option<&str>, under: &str| LocalTask {
            parent: parent.map(str::to_string),
            under: Some(under.into()),
            ..made(title)
        };
        let tasks = || {
            let known = local("a", "Old", "Old");
            vec![
                sub("Sub", None, "New"),
                made("New"),
                known,
                sub("Of a", Some("a"), "a"),
            ]
        };
        let (calls, effects, report) = two_way(&Fake::default(), tasks(), &[]);
        assert_eq!(
            calls,
            [
                "insert New",
                "insert Sub under new-New",
                "insert Of a under a"
            ]
        );
        assert_eq!(effects[1], recorded("Sub", "new-Sub", "Sub"));
        assert_eq!(report.pushed, 3);

        // Its parent failed: the next run's. The others aren't held up.
        let fake = Fake {
            fails: Some(("insert New", 500)),
            ..Fake::default()
        };
        let (calls, effects, report) = two_way(&fake, tasks(), &[]);
        assert_eq!(calls, ["insert New", "insert Of a under a"]);
        assert_eq!((effects.len(), report.failures.len()), (1, 1));
        // A parent Google refuses: a task of its own.
        let fake = Fake {
            fails: Some(("insert Of a under", 400)),
            ..Fake::default()
        };
        let calls = two_way(&fake, tasks(), &[]).0;
        assert_eq!(calls.last().unwrap(), "insert Of a");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_made_by_a_run_that_was_stopped_isnt_made_again() {
        let there = remote("x", "New");
        let (calls, effects, _) = two_way(&Fake::default(), vec![made("New")], &[there]);
        assert!(calls.is_empty());
        let adopted = Effect::SetRemote {
            path: "New".into(),
            remote_id: "x".into(),
            etag: Some("new".into()),
            snapshot: normalize(&remote("", "New")).snapshot(),
        };
        assert_eq!(effects, [adopted]);

        // Only one of two alike.
        let twice = vec![
            made("New"),
            LocalTask {
                path: "2".into(),
                ..made("New")
            },
        ];
        let calls = two_way(&Fake::default(), twice, &[remote("x", "New")]).0;
        assert_eq!(calls, ["insert New"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_gone_when_written_leaves_its_list_unless_another_has_it() {
        let mine = || vec![local("a", "Old", "Mine")];
        let detach = Effect::Detach { path: "a".into() };
        assert_eq!(two_way(&Fake::default(), mine(), &[]).1, [detach]);
        let moved = Fake::default();
        moved.put("other", remote("a", "Old"));
        let (calls, effects, _) = two_way(&moved, mine(), &[]);
        assert!(calls.is_empty() && effects.is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_delete_here_is_written_unless_google_changed_the_task() {
        let forget = || Effect::Forget { path: "a".into() };
        let back = |remote| Effect::Restore {
            path: "a".into(),
            remote,
        };
        let fake = Fake::with(&[remote("a", "Old")]);
        let (calls, effects, report) = two_way(&fake, vec![trashed("a")], &[]);
        assert_eq!((calls, effects), (vec!["delete a".into()], vec![forget()]));
        assert_eq!(report.deleted, 1);

        let there = remote("a", "There");
        let fake = Fake::with(std::slice::from_ref(&there));
        for changes in [&[][..], std::slice::from_ref(&there)] {
            let (calls, effects, _) = two_way(&fake, vec![trashed("a")], changes);
            assert!(calls.is_empty());
            assert_eq!(effects, [back(Some(there.clone()))]);
        }
        let gone = Task {
            deleted: true,
            ..remote("a", "Old")
        };
        for changes in [&[][..], &[gone]] {
            let (calls, effects, report) = two_way(&Fake::default(), vec![trashed("a")], changes);
            assert!(calls.is_empty() && report.deleted == 0);
            assert_eq!(effects, [forget()]);
        }
        // One here holds Google's id: the trashed one is an older copy.
        let both = LocalTask {
            path: "trash/a".into(),
            ..trashed("a")
        };
        let here = local("a", "Old", "Old");
        let fake = Fake::with(&[remote("a", "Old")]);
        assert!(two_way(&fake, vec![here, both], &[]).0.is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_was_deleted_together_goes_or_comes_back_together() {
        let sub = |task: LocalTask| LocalTask {
            parent: Some("a".into()),
            ..task
        };
        let there = |id: &str, title: &str| Task {
            parent: (id != "a").then(|| "a".into()),
            ..remote(id, title)
        };
        let both = || vec![trashed("a"), sub(trashed("b"))];
        let google = || Fake::with(&[there("a", "Old"), there("b", "Old")]);
        let calls = two_way(&google(), both(), &[]).0;
        assert_eq!(calls, ["delete b", "delete a"]);

        let (calls, effects, _) = two_way(&google(), both(), &[there("b", "There")]);
        assert!(calls.is_empty());
        let restored = |path: &str, remote| Effect::Restore {
            path: path.into(),
            remote,
        };
        let changed = Some(there("b", "There"));
        assert_eq!(effects, [restored("b", changed), restored("a", None)]);
        // A subtask added there brings its parent back.
        let (calls, effects, _) = two_way(&google(), both(), &[there("c", "Added")]);
        assert!(calls.is_empty());
        assert!(effects.contains(&restored("a", None)));

        // Restored here on its own, it doesn't go with its parent.
        let tasks = vec![trashed("a"), sub(local("b", "Old", "Old"))];
        let (calls, effects, _) = two_way(&google(), tasks, &[]);
        assert_eq!(calls, ["unnest b", "delete a"]);
        let own = Effect::Nest {
            path: "b".into(),
            parent: None,
        };
        assert!(effects.contains(&own));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_moved_and_changed_here_is_written_in_its_new_list() {
        let old = remote("a", "Old");
        let fake = Fake::with(std::slice::from_ref(&old));
        let job = TaskListJob {
            push: true,
            listed: None,
            elsewhere: vec![local("a", "Old", "Mine")],
            ..job(vec![])
        };
        let effects = sync(&fake, &job, &[old]).effects;
        assert_eq!(fake.calls.take(), [r#"patch a {"title":"Mine"}"#]);
        let moved = Effect::Move { path: "a".into() };
        assert_eq!(effects[..2], [moved, recorded("a", "a", "Mine")]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_too_long_or_refused_stays_pending_and_is_told() {
        let long = LocalTask {
            fields: Fields {
                title: "Long".into(),
                notes: "x".repeat(LONGEST_NOTES + 1),
                ..Fields::default()
            },
            ..made("Long")
        };
        let fake = Fake {
            fails: Some(("insert Bad", 400)),
            ..Fake::default()
        };
        let tasks = vec![long, made("Bad"), made("Good")];
        let (calls, effects, report) = two_way(&fake, tasks, &[]);
        assert_eq!(calls, ["insert Bad", "insert Good"]);
        assert_eq!(effects, [recorded("Good", "new-Good", "Good")]);
        assert_eq!(report.too_long, ["Long"]);
        assert_eq!(report.failures[0].subject, "Bad");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_google_altered_of_a_write_isnt_a_change() {
        let echo = Task {
            etag: Some("old".into()),
            ..remote("a", "Altered")
        };
        let known = || vec![local("a", "Old", "Old")];
        assert_eq!(planned(known(), std::slice::from_ref(&echo)), []);
        let mine = vec![local("a", "Old", "Mine")];
        let calls = two_way(&Fake::with(std::slice::from_ref(&echo)), mine, &[echo]).0;
        assert_eq!(calls, [r#"patch a {"title":"Mine"}"#]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_job_has_work_only_if_something_would_change() {
        let synced = || LocalTask {
            etag: Some("new".into()),
            ..local("t1", "Milk", "Milk")
        };
        let with = |tasks, listed| TaskListJob {
            push: true,
            listed,
            ..job(tasks)
        };
        assert!(with(vec![synced()], None).has_work(), "not listed yet");
        assert!(!with(vec![synced()], Some(vec![])).has_work());
        let echo = Some(vec![remote("t1", "Milk")]);
        assert!(!with(vec![synced()], echo).has_work(), "its own write");
        let new = Some(vec![remote("t2", "Eggs")]);
        assert!(with(vec![synced()], new).has_work());
        let first = TaskListJob {
            updated_min: None,
            ..with(vec![], Some(vec![]))
        };
        assert!(first.has_work(), "the marker is set");

        let changed = || vec![local("t1", "Milk", "Oat milk")];
        assert!(with(changed(), Some(vec![])).has_work());
        let one_way = TaskListJob {
            push: false,
            ..with(changed(), Some(vec![]))
        };
        assert!(!one_way.has_work(), "a change here waits under Read");
    }
}
