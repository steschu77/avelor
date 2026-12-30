use super::apply::apply;
use super::mapping::{fields_of, from_google, take, task_entity};
use super::plan::{build_job, find_list};
use super::sources::take_lists;
use super::*;

use av_google::tasks::{Task as GoogleTask, TaskList};
use av_google::tasks_sync::{Effect, LocalTask};
use av_utils::error::Result;
use av_vault::document::Document;
use av_vault::schema::remote::{TASK_ID, UPDATED_MIN};
use serde_json::Value;

use crate::testing::{CONNECTED, DISCONNECTED, Harness, parse, reply, shape, shown, with_google};

const READ: &str =
    "  scopes:\n    - tasks: read\n  task-lists:\n  - id: list1\n    name: Shopping\n";
const LIST: &str = "01a0e1cc-a24c-7490-82fe-e75669985b60";
const TASK: &str = "01a0e1cc-a24c-7490-82fe-e75669985b61";
const PATH: &str = "Tasks/Shopping/milk.tsk.md";
const LATER: &str = "2026-10-06T08:00:00.000Z";

// ------------------------------------------------------------------------
fn list_file() -> (&'static str, String) {
    let text = format!(
        "id: {LIST}\ntitle: Shopping\nremote:\n  account: {CONNECTED}\n  remote:\n  - task-list-id: list1\ntask-list: {{}}\n"
    );
    ("Tasks/shopping.tkl.yaml", text)
}

// ------------------------------------------------------------------------
/// The task `t1` of `LIST`, in progress and due at a time of day, its text
/// two lines.
fn task_file() -> (&'static str, String) {
    let text = format!(
        "---\nid: {TASK}\ntitle: Milk\ndate: 2026-10-05T08:00:00Z\ntags:\n- kitchen\nremote:\n  account: {CONNECTED}\n  remote:\n  - task-list-id: list1\n  - task-id: t1\n  - etag: '\"1\"'\ntask:\n  list: {LIST}\n  status: in-progress\n  due: 2026-10-07T16:00:00Z\n---\nTwo litres  \nor three\n"
    );
    (PATH, text)
}

// ------------------------------------------------------------------------
/// `t1` in Google as `task_file` has it.
fn google_task() -> GoogleTask {
    GoogleTask {
        id: "t1".into(),
        etag: Some("\"2\"".into()),
        title: "Milk".into(),
        notes: Some("Two litres\nor three".into()),
        status: "needsAction".into(),
        due: Some("2026-10-07T00:00:00.000Z".into()),
        updated: Some(LATER.into()),
        ..GoogleTask::default()
    }
}

// ------------------------------------------------------------------------
fn connected() -> Id {
    Id::parse(CONNECTED).unwrap()
}

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

// ------------------------------------------------------------------------
/// A sync of `LIST`, planned with the vault as it is; its job.
fn begin(h: &mut Harness) -> Id {
    let (_, tasks) = build_job(&h.app, connected(), id(LIST), "list1");
    let job_id = h.app.start_job(&SYNC, Text::new("email.fetching"), 1);
    h.app.tasks.sync = Some(TaskListSync {
        job_id,
        account: connected(),
        source: "list1".into(),
        name: "Shopping".into(),
        list: id(LIST),
        tasks,
    });
    h.take();
    job_id
}

// ------------------------------------------------------------------------
fn sync(h: &mut Harness, effects: Vec<Effect>) -> Vec<Value> {
    let job_id = begin(h);
    apply(&mut h.app, job_id, Ok(effects));
    parse(&h.take())
}

// ------------------------------------------------------------------------
fn doc<'a>(h: &'a Harness, id: &Id) -> &'a Document {
    h.app.vault.index().entry(id).expect("in the vault").doc()
}

// ------------------------------------------------------------------------
fn marker() -> Effect {
    Effect::SetMarker {
        updated_min: LATER.into(),
        time_min: "2026-10-01T08:00:00Z".into(),
    }
}

fn has_marker(h: &Harness) -> bool {
    let remote = doc(h, &id(LIST)).remote_from(Some(&connected()));
    remote.is_some_and(|r| r.get(UPDATED_MIN) == Some(LATER))
}

// ------------------------------------------------------------------------
#[test]
fn a_sync_is_refused_before_any_job() {
    let mut h = with_google("tasks-refused", READ, &[]);
    let args = |account: &str, list: &str| json!({ "account": account, "list": list });
    let unknown = Id::generate().to_string();
    let cases = [
        (args(&unknown, "list1"), "not_found"),
        (args(DISCONNECTED, "list1"), "not_connected"),
        (args(CONNECTED, "list2"), "invalid_argument"),
    ];
    for (args, code) in cases {
        let sent = h.call("task_list_sync", args.clone());
        assert_eq!(shape(&sent), ["reply"], "no job: {sent:?}");
        assert_eq!(sent[0]["err"]["code"], code, "{args}");
    }

    let mut h = with_google("tasks-second", READ, &[list_file()]);
    begin(&mut h);
    let sent = h.call("task_list_sync", args(CONNECTED, "list1"));
    assert_eq!(
        shown(&sent[0]["err"]["text"]),
        "Another task list sync is still running."
    );

    let mut h = with_google("tasks-no-access", "  scopes:\n    - email: read\n", &[]);
    let sent = h.call("task_list_sync", args(CONNECTED, "list1"));
    assert_eq!(
        shown(&sent[0]["err"]["text"]),
        "The account has no tasks access."
    );
}

// ------------------------------------------------------------------------
#[test]
fn a_checked_list_gets_its_entity_once_and_follows_its_name() {
    let mut h = with_google("tasks-check", "  scopes:\n    - tasks: read\n", &[]);
    let check = |h: &mut Harness, selected: bool| {
        let list = json!({ "id": "list1", "name": "Shopping" });
        let args = json!({ "account": CONNECTED, "list": list, "selected": selected });
        h.call("set_task_list_source", args)
    };
    let sent = check(&mut h, true);
    assert_eq!(shape(&sent), ["entity", "account", "reply"], "{sent:?}");
    assert_eq!(sent[0]["data"]["kind"], "task-list");
    assert_eq!(sent[1]["data"]["task_lists"][0]["name"], "Shopping");
    let list = find_list(&h.app, connected(), "list1").expect("made");

    assert_eq!(shape(&check(&mut h, false)), ["account", "reply"]);
    assert_eq!(shape(&check(&mut h, true)), ["account", "reply"]);
    assert_eq!(find_list(&h.app, connected(), "list1"), Some(list));

    let listed = [TaskList {
        id: "list1".into(),
        title: "Groceries".into(),
    }];
    take_lists(&mut h.app, connected(), &listed).unwrap();
    let sent = parse(&h.take());
    assert_eq!(sent[0]["data"]["task_lists"][0]["name"], "Groceries");
}

// ------------------------------------------------------------------------
#[test]
fn a_sync_makes_tasks_in_the_lists_folder_with_their_subtasks() {
    let mut h = with_google("tasks-create", READ, &[list_file()]);
    let sub = GoogleTask {
        id: "t2".into(),
        parent: Some("t1".into()),
        title: "Oat milk".into(),
        ..GoogleTask::default()
    };
    let effects = vec![Effect::Create(google_task()), Effect::Create(sub), marker()];
    let sent = sync(&mut h, effects);
    let end = sent.iter().rev().find(|m| m["ev"] == "job").unwrap();
    assert_eq!(end["data"]["state"], "done");

    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1");
    assert_eq!(job.updated_min.as_deref(), Some(LATER));
    assert_eq!(job.time_min, "2026-10-01T08:00:00Z");
    assert_eq!(job.tasks.len(), 2);
    for task in &job.tasks {
        assert!(task.path.starts_with("Tasks/Shopping"), "{task:?}");
        assert_eq!(task.stored_snapshot, Some(task.fields.snapshot()));
    }
    let entries = h.app.vault.index().all();
    let made = |task_id: &str| {
        let of = |d: &Document| d.remote_from(None).and_then(|r| r.get(TASK_ID)) == Some(task_id);
        entries.iter().find(|e| of(e.doc())).unwrap().doc()
    };
    assert_eq!(made("t1").content(), "Two litres  \nor three\n");
    assert_eq!(made("t2").subtask_of(), Some(made("t1").id()));
    assert_eq!(made("t2").linked_to(), None);
    let nested = |t: &&LocalTask| t.parent.as_deref() == Some("t1");
    let sub = job.tasks.iter().find(nested).expect("under t1");
    assert_eq!(sub.remote_id.as_deref(), Some("t2"));

    let (parent, path) = (made("t1").id(), sub.path.clone());
    let t1 = job.tasks.iter().find(|t| t.parent.is_none()).unwrap();
    let t1 = t1.path.clone();
    let made = made("t2").id();
    let nest = |parent: Option<&str>| Effect::Nest {
        path: path.clone(),
        parent: parent.map(str::to_string),
    };
    sync(&mut h, vec![nest(None)]);
    assert_eq!(doc(&h, &made).subtask_of(), None);
    sync(&mut h, vec![nest(Some("t1"))]);
    assert_eq!(doc(&h, &made).subtask_of(), Some(parent));
    sync(&mut h, vec![nest(Some("unknown"))]);
    assert_eq!(doc(&h, &made).subtask_of(), Some(parent));

    // Deleted in Google; what became of the subtask is a change of its own.
    sync(&mut h, vec![Effect::Trash { path: t1 }]);
    assert!(h.app.vault.index().entry(&parent).is_none());
    assert_eq!(doc(&h, &made).subtask_of(), None);
}

// ------------------------------------------------------------------------
#[test]
fn googles_version_takes_what_syncs_and_leaves_the_rest() {
    let mut h = with_google("tasks-overwrite", READ, &[list_file(), task_file()]);
    let done = GoogleTask {
        title: "Oat milk".into(),
        status: "completed".into(),
        completed: Some("2026-10-06T07:00:00.000Z".into()),
        ..google_task()
    };
    let overwrite = |remote| Effect::Overwrite {
        path: PATH.into(),
        remote,
    };
    sync(&mut h, vec![overwrite(done)]);
    let task = doc(&h, &id(TASK));
    assert_eq!(task.title(), "Oat milk");
    assert_eq!(task.labels(), ["kitchen"]);
    let role = task.roles().task.clone().unwrap();
    assert_eq!(role.status.as_deref(), Some("done"));
    assert_eq!(role.done.unwrap().as_iso8601(), "2026-10-06T07:00:00Z");
    assert_eq!(
        role.due.unwrap().as_iso8601(),
        "2026-10-07T16:00:00Z",
        "the time of day stays while the day is the same"
    );

    let path = h.app.vault.index().entry(&id(TASK)).unwrap().local();
    let reopened = Effect::Overwrite {
        path: path.to_path_buf(),
        remote: GoogleTask {
            due: None,
            ..google_task()
        },
    };
    sync(&mut h, vec![reopened]);
    let role = doc(&h, &id(TASK)).roles().task.clone().unwrap();
    assert_eq!(role.status.as_deref(), Some("todo"));
    assert!(role.done.is_none() && role.due.is_none());
}

// ------------------------------------------------------------------------
#[test]
fn an_open_task_keeps_its_status_and_an_equal_one_everything() {
    let h = with_google("tasks-equal", READ, &[list_file(), task_file()]);
    let before = doc(&h, &id(TASK));
    assert_eq!(fields_of(before), from_google(&google_task()));
    let mut after = before.copied();
    take(&mut after, &google_task());
    assert_eq!(after.roles(), before.roles());
    assert_eq!(after.content(), before.content());
}

// ------------------------------------------------------------------------
#[test]
fn a_conflict_keeps_the_vaults_version_beside_googles() {
    let mut h = with_google("tasks-conflict", READ, &[list_file(), task_file()]);
    let remote = GoogleTask {
        title: "Oat milk".into(),
        ..google_task()
    };
    let conflict = Effect::Conflict {
        path: PATH.into(),
        remote,
    };
    sync(&mut h, vec![conflict]);
    assert_eq!(doc(&h, &id(TASK)).title(), "Oat milk");
    let entries = h.app.vault.index().all();
    let copy = entries.iter().find(|e| e.doc().title() == "Milk").unwrap();
    assert_eq!(copy.doc().labels(), ["kitchen", "conflict"]);
    assert!(copy.doc().remote_from(None).is_none(), "not Google's t1");
    assert_eq!(copy.doc().linked_to(), Some(id(TASK)));
    assert!(copy.doc().roles().task.as_ref().unwrap().list.is_none());
}

// ------------------------------------------------------------------------
#[test]
fn a_task_moved_in_google_changes_its_list_and_stays_the_same_task() {
    let other = Id::generate();
    let (path, text) = task_file();
    let text = text
        .replace(LIST, &other.to_string())
        .replace("task-list-id: list1", "task-list-id: list2");
    let mut h = with_google("tasks-moved", READ, &[list_file(), (path, text)]);
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1");
    assert!(job.tasks.is_empty());
    assert_eq!(job.elsewhere[0].remote_id.as_deref(), Some("t1"));

    let sent = sync(&mut h, vec![Effect::Move { path: PATH.into() }]);
    let task = doc(&h, &id(TASK));
    assert_eq!(task.roles().task.as_ref().unwrap().list, Some(id(LIST)));
    let remote = task.remote_from(Some(&connected())).unwrap();
    assert_eq!(remote.get("task-list-id"), Some("list1"));
    assert_eq!(remote.get(TASK_ID), Some("t1"));
    let job = sent.iter().rfind(|e| e["ev"] == "job").unwrap();
    assert_eq!(shown(&job["data"]["summary"]), "1 moved");
}

// ------------------------------------------------------------------------
#[test]
fn a_task_deleted_in_google_goes_into_the_trash_out_of_its_list() {
    let mut h = with_google("tasks-trash", READ, &[list_file(), task_file()]);
    sync(&mut h, vec![Effect::Trash { path: PATH.into() }]);
    assert!(h.app.vault.index().entry(&id(TASK)).is_none());

    let sent = h.call("restore_entity", json!({ "path": PATH }));
    assert_eq!(reply(&sent)["ok"]["id"], TASK, "{sent:?}");
    let task = doc(&h, &id(TASK));
    assert!(task.remote_from(None).is_none());
    assert!(task.roles().task.as_ref().unwrap().list.is_none());
}

// ------------------------------------------------------------------------
#[test]
fn a_task_deleted_in_google_but_changed_here_stays_without_a_list() {
    let mut h = with_google("tasks-detach", READ, &[list_file(), task_file()]);
    sync(&mut h, vec![Effect::Detach { path: PATH.into() }]);
    let task = doc(&h, &id(TASK));
    assert!(task.remote_from(None).is_none());
    assert!(task.roles().task.as_ref().unwrap().list.is_none());
}

// ------------------------------------------------------------------------
#[test]
fn a_task_changed_meanwhile_is_left_and_the_marker_stays() {
    let mut h = with_google("tasks-meanwhile", READ, &[list_file(), task_file()]);
    let job_id = begin(&mut h);
    let sent = h.call("set_title", json!({ "id": TASK, "title": "Mine" }));
    assert!(reply(&sent)["err"].is_null(), "{sent:?}");
    let effects = vec![Effect::Trash { path: PATH.into() }, marker()];
    apply(&mut h.app, job_id, Ok(effects));
    assert_eq!(doc(&h, &id(TASK)).title(), "Mine");
    assert!(!has_marker(&h));

    sync(&mut h, vec![marker()]);
    assert!(has_marker(&h));
}

// ------------------------------------------------------------------------
#[test]
fn a_sync_that_failed_or_was_stopped_writes_nothing() {
    let mut h = with_google("tasks-failed", READ, &[list_file(), task_file()]);
    let files = h.files();
    for (error, summary) in [
        (Error::Expired, "reconnect the account"),
        (Error::Cancelled, "Stopped"),
    ] {
        let job_id = begin(&mut h);
        apply(&mut h.app, job_id, Err(error));
        let sent = parse(&h.take());
        let end = sent.iter().find(|m| m["ev"] == "job").unwrap();
        let said = shown(&end["data"]["summary"][0]);
        assert_eq!(said.to_lowercase(), summary.to_lowercase());
        assert!(h.app.tasks.sync.is_none());
    }
    assert_eq!(h.files(), files);
}

// ------------------------------------------------------------------------
#[test]
fn a_google_task_becomes_a_task_that_snapshots_like_it() -> Result<()> {
    let notes = "- one\n- two\n\nA line\nand *another*\n\n```\nx\n```";
    let remote = GoogleTask {
        notes: Some(notes.into()),
        ..google_task()
    };
    let made = task_entity(&remote, id(LIST), None, connected(), "list1");
    let fields = fields_of(&made);
    assert_eq!(fields, from_google(&remote));
    assert_eq!(fields.notes, notes, "Google's notes come back as they were");
    assert_eq!(fields.due.as_deref(), Some("2026-10-07"));
    Ok(())
}
