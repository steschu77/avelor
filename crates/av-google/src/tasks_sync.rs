//! The Google Tasks sync engine (tasks.md#design), one way: a task list's
//! changes in Google as effects on the vault. Effects are applied in order;
//! `SetMarker` comes last and must only be applied if everything before it
//! was.
//!
//! The decision core is `plan()`, a pure function over (local tasks, remote
//! changes). A task is locally changed iff the snapshot of its synced fields
//! differs from the one stored at the last sync; remotely changed iff the
//! snapshot of Google's version, as the local side would store it, does.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::Result;
use serde::Serialize;

use crate::calendar_sync::snapshot;
use crate::client::Client;
use crate::tasks::{self, Task};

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
}

// ----------------------------------------------------------------------------
// job input (built on the caller's UI thread)

#[derive(Debug, Clone)]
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
    /// A remote task's synced fields as the local side would store them.
    pub normalize: fn(&Task) -> Fields,
    pub tasks: Vec<LocalTask>,
    /// The tasks synced with the account's other lists, one of which may have
    /// been moved to this one: Google keeps its id, and tells the list it left
    /// nothing.
    pub elsewhere: Vec<LocalTask>,
}

// ----------------------------------------------------------------------------
// output (applied on the caller's UI thread)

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
    /// Only the bookkeeping moves.
    SetRemote {
        path: PathBuf,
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
/// List the changes of `job`'s list in Google and decide what they do here.
pub fn run_sync(client: &Client, cancel: &Cancel, job: &TaskListJob) -> Result<Vec<Effect>> {
    let since = job.updated_min.as_deref().map(list_from);
    let changes = tasks::list_tasks(client, cancel, &job.remote_list_id, since.as_deref())?;
    Ok(plan(job, &changes))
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
/// What `changes`, Google's, do here:
///
/// | remote          | not here          | unchanged here | changed here  |
/// |-----------------|-------------------|----------------|---------------|
/// | deleted         | nothing           | trash          | detach        |
/// | equal to local  |                   | refresh        | refresh       |
/// | untouched       |                   | refresh        | stays pending |
/// | otherwise       | create            | overwrite      | conflict      |
///
/// One not here but in another list of the account was moved: it comes into
/// this one, and the table's row for one here follows.
///
/// One done before the list's first sync isn't taken: that sync brought only
/// the open ones, and an old one is listed later when it is cleared. A
/// refresh that would record what is recorded already is left out. The last
/// of a task's changes counts. Which task it is a subtask of follows Google
/// beside all this, as it isn't changed here.
pub(crate) fn plan(job: &TaskListJob, changes: &[Task]) -> Vec<Effect> {
    let (known, elsewhere) = (by_remote_id(&job.tasks), by_remote_id(&job.elsewhere));
    let last: BTreeMap<&str, &Task> = changes.iter().map(|t| (t.id.as_str(), t)).collect();

    let mut effects = Vec::new();
    let (mut new, mut nested) = (Vec::new(), Vec::new());
    for (&id, &remote) in &last {
        let local = known.get(id).or_else(|| elsewhere.get(id));
        if let Some(local) = local.filter(|l| !remote.deleted && l.parent != remote.parent) {
            nested.push(Effect::Nest {
                path: local.path.clone(),
                parent: remote.parent.clone(),
            });
        }
        if let Some(local) = known.get(id) {
            effects.extend(change_of(local, remote, job.normalize));
        } else if remote.deleted {
            // Not here, or in the list it was moved to.
        } else if let Some(local) = elsewhere.get(id) {
            let path = local.path.clone();
            effects.push(Effect::Move { path });
            effects.extend(change_of(local, remote, job.normalize));
        } else if !done_before(remote, &job.time_min) {
            new.push(remote);
        }
    }
    // Google nests one level: the parents, then their subtasks.
    new.sort_by_key(|t| t.parent.is_some());
    effects.extend(new.into_iter().cloned().map(Effect::Create));
    // Under a parent that may be new itself.
    effects.extend(nested);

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
    effects
}

// ----------------------------------------------------------------------------
fn by_remote_id(tasks: &[LocalTask]) -> HashMap<&str, &LocalTask> {
    let tasks = tasks.iter();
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
/// What the change `remote` does to `local`, the task it is of (`plan`).
fn change_of(local: &LocalTask, remote: &Task, normalize: fn(&Task) -> Fields) -> Option<Effect> {
    let path = local.path.clone();
    let here = local.fields.snapshot();
    let changed = local.stored_snapshot.as_ref() != Some(&here);
    if remote.deleted {
        return Some(match changed {
            true => Effect::Detach { path },
            false => Effect::Trash { path },
        });
    }
    let there = normalize(remote).snapshot();
    let untouched = local.stored_snapshot.as_ref() == Some(&there);
    if there == here || untouched {
        // `there` is what counts as synced: a change made here stays one.
        let recorded = untouched && remote.etag == local.etag;
        return (!recorded).then(|| Effect::SetRemote {
            path,
            etag: remote.etag.clone(),
            snapshot: there,
        });
    }
    let remote = remote.clone();
    Some(match changed {
        true => Effect::Conflict { path, remote },
        false => Effect::Overwrite { path, remote },
    })
}

#[cfg(test)]
mod tests {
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
            parent: None,
        }
    }

    // ------------------------------------------------------------------------
    fn job(tasks: Vec<LocalTask>) -> TaskListJob {
        TaskListJob {
            remote_list_id: "list".into(),
            updated_min: Some(SEEN.into()),
            time_min: FIRST.into(),
            normalize,
            tasks,
            elsewhere: vec![],
        }
    }

    // ------------------------------------------------------------------------
    /// The effects but the marker, which is checked on its own.
    fn planned(tasks: Vec<LocalTask>, changes: &[Task]) -> Vec<Effect> {
        let mut effects = plan(&job(tasks), changes);
        effects.retain(|e| !matches!(e, Effect::SetMarker { .. }));
        effects
    }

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

    #[test]
    fn a_change_recorded_already_is_nothing_new() {
        let recorded = LocalTask {
            etag: Some("new".into()),
            ..local("a", "Old", "Old")
        };
        assert_eq!(planned(vec![recorded], &[remote("a", "Old")]), []);
    }

    #[test]
    fn a_task_moved_from_another_list_stays_the_same_task() {
        let moved = |title: &str, change: Task| {
            let job = TaskListJob {
                updated_min: Some(NOW.into()),
                elsewhere: vec![local("a", "Old", title)],
                ..job(vec![])
            };
            plan(&job, &[change])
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

    #[test]
    fn the_marker_is_the_newest_change_seen() {
        let marker = |updated_min: Option<&str>, changes: &[Task]| {
            let job = TaskListJob {
                updated_min: updated_min.map(str::to_string),
                ..job(vec![])
            };
            plan(&job, changes).into_iter().find_map(|e| match e {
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
}
