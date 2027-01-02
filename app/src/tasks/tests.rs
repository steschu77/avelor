use av_google::calendar_sync::Failure;
use av_google::tasks::{Task as GoogleTask, TaskList};
use av_google::tasks_sync::{Effect, LocalTask, Report, SyncOutput};
use av_utils::datetime::DateTime;
use av_utils::error::Result;
use av_vault::document::Document;
use av_vault::schema::remote::{TASK_ID, UPDATED_MIN};
use serde_json::Value;

use super::apply::apply;
use super::auto_sync::{auto_sync_sources, waiting_push};
use super::mapping::{day_of, fields_of, from_google, take, task_entity};
use super::plan::{build_job, find_list};
use super::sources::take_lists;
use super::*;
use crate::auto_sync::{activated, answered, tick};
use crate::testing::{CONNECTED, DISCONNECTED, Harness, parse, reply, shape, shown, with_google};

const READ: &str =
    "  scopes:\n    - tasks: read\n  task-lists:\n  - id: list1\n    name: Shopping\n";
const FULL: &str =
    "  scopes:\n    - tasks: full\n  task-lists:\n  - id: list1\n    name: Shopping\n";
const LIST: &str = "01a0e1cc-a24c-7490-82fe-e75669985b60";
const TASK: &str = "01a0e1cc-a24c-7490-82fe-e75669985b61";
const PATH: &str = "Tasks/Shopping/milk.tsk.md";
const LATER: &str = "2026-10-06T08:00:00.000Z";

// ----------------------------------------------------------------------------
fn list_file() -> (&'static str, String) {
    let text = format!(
        "title: Shopping\ntask-list: {{}}\nvia:\n  remote:\n    account: {CONNECTED}\n    remote:\n    - task-list-id: list1\navelor:\n  id: {LIST}\n"
    );
    ("Tasks/shopping.tkl.yaml", text)
}

// ----------------------------------------------------------------------------
/// The task `t1` of `LIST`, in progress and due at a time of day, its text
/// two lines.
fn task_file() -> (&'static str, String) {
    let text = format!(
        "---\ntitle: Milk\ndate: 2026-10-05T08:00:00Z\ntags:\n- kitchen\ntask:\n  list: {LIST}\n  status: in-progress\n  due: 2026-10-07T10:30:00Z\nvia:\n  remote:\n    account: {CONNECTED}\n    remote:\n    - task-list-id: list1\n    - task-id: t1\n    - etag: '\"1\"'\navelor:\n  id: {TASK}\n---\nTwo litres  \nor three\n"
    );
    (PATH, text)
}

// ----------------------------------------------------------------------------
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

// ----------------------------------------------------------------------------
fn connected() -> Id {
    Id::parse(CONNECTED).unwrap()
}

// ----------------------------------------------------------------------------
fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

// ----------------------------------------------------------------------------
/// A sync of `LIST`, planned with the vault as it is; its job.
fn begin(h: &mut Harness) -> Id {
    let (_, tasks) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
    let job = h.app.start_job(&SYNC, Text::new("email.fetching"), 1);
    h.app.tasks.sync = Some(TaskListSync {
        job,
        account: connected(),
        source: "list1".into(),
        name: "Shopping".into(),
        list: id(LIST),
        tasks,
        auto_sync: false,
    });
    h.take();
    job
}

// ----------------------------------------------------------------------------
fn output(effects: Vec<Effect>) -> SyncOutput {
    SyncOutput {
        effects,
        ..SyncOutput::default()
    }
}

// ----------------------------------------------------------------------------
fn sync(h: &mut Harness, effects: Vec<Effect>) -> Vec<Value> {
    let job = begin(h);
    apply(&mut h.app, job, Ok(output(effects)));
    parse(&h.take())
}

// ----------------------------------------------------------------------------
fn doc<'a>(h: &'a Harness, id: &Id) -> &'a Document {
    h.app.vault.index().entry(id).expect("in the vault").doc()
}

// ----------------------------------------------------------------------------
fn marker() -> Effect {
    Effect::SetMarker {
        updated_min: LATER.into(),
        time_min: "2026-10-01T08:00:00Z".into(),
    }
}

// ----------------------------------------------------------------------------
fn has_marker(h: &Harness) -> bool {
    let remote = doc(h, &id(LIST)).remote_from(Some(&connected()));
    remote.is_some_and(|r| r.get(UPDATED_MIN) == Some(LATER))
}

// ----------------------------------------------------------------------------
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

// ----------------------------------------------------------------------------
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

    assert_eq!(shape(&check(&mut h, false)), ["entity", "account", "reply"]);
    assert_eq!(shape(&check(&mut h, true)), ["entity", "account", "reply"]);
    assert_eq!(find_list(&h.app, connected(), "list1"), Some(list));

    let listed = [TaskList {
        id: "list1".into(),
        title: "Groceries".into(),
    }];
    take_lists(&mut h.app, connected(), &listed).unwrap();
    let sent = parse(&h.take());
    assert_eq!(sent[0]["data"]["task_lists"][0]["name"], "Groceries");
}

// ----------------------------------------------------------------------------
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

    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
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
    assert!(made("t2").linked_to().is_empty());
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

// ----------------------------------------------------------------------------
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
        "2026-10-07T10:30:00Z",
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

// ----------------------------------------------------------------------------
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

// ----------------------------------------------------------------------------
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
    assert_eq!(copy.doc().linked_to(), [id(TASK)]);
    assert!(copy.doc().roles().task.as_ref().unwrap().list.is_none());
}

// ----------------------------------------------------------------------------
#[test]
fn a_task_moved_in_google_changes_its_list_and_stays_the_same_task() {
    let other = Id::generate();
    let (path, text) = task_file();
    let text = text
        .replace(LIST, &other.to_string())
        .replace("task-list-id: list1", "task-list-id: list2");
    let mut h = with_google("tasks-moved", READ, &[list_file(), (path, text)]);
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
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

// ----------------------------------------------------------------------------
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

// ----------------------------------------------------------------------------
#[test]
fn a_task_deleted_in_google_but_changed_here_stays_without_a_list() {
    let mut h = with_google("tasks-detach", READ, &[list_file(), task_file()]);
    sync(&mut h, vec![Effect::Detach { path: PATH.into() }]);
    let task = doc(&h, &id(TASK));
    assert!(task.remote_from(None).is_none());
    assert!(task.roles().task.as_ref().unwrap().list.is_none());
}

// ----------------------------------------------------------------------------
#[test]
fn a_task_changed_meanwhile_is_left_and_the_marker_stays() {
    let mut h = with_google("tasks-meanwhile", FULL, &[list_file(), task_file()]);
    let job = begin(&mut h);
    let sent = h.edit(TASK, json!({ "title": "Mine" }));
    assert_eq!(refused(&sent), Value::Null, "{sent:?}");
    let effects = vec![Effect::Trash { path: PATH.into() }, marker()];
    apply(&mut h.app, job, Ok(output(effects)));
    assert_eq!(doc(&h, &id(TASK)).title(), "Mine");
    assert!(!has_marker(&h));

    sync(&mut h, vec![marker()]);
    assert!(has_marker(&h));
}

// ----------------------------------------------------------------------------
#[test]
fn a_sync_that_failed_or_was_stopped_writes_nothing() {
    let mut h = with_google("tasks-failed", READ, &[list_file(), task_file()]);
    let files = h.files();
    for (error, summary) in [
        (Error::Expired, "reconnect the account"),
        (Error::Cancelled, "Stopped"),
    ] {
        let job = begin(&mut h);
        apply(&mut h.app, job, Err(error));
        let sent = parse(&h.take());
        let end = sent.iter().find(|m| m["ev"] == "job").unwrap();
        let said = shown(&end["data"]["summary"][0]);
        assert_eq!(said.to_lowercase(), summary.to_lowercase());
        assert!(h.app.tasks.sync.is_none());
    }
    assert_eq!(h.files(), files);
}

// ----------------------------------------------------------------------------
#[test]
fn a_google_task_becomes_a_task_that_snapshots_like_it() -> Result<()> {
    let notes = "- one\n- two\n\nA line\nand *another*\n\n```\nx\n```";
    let remote = GoogleTask {
        notes: Some(notes.into()),
        ..google_task()
    };
    let made = task_entity(
        &remote,
        id(LIST),
        None,
        connected(),
        "list1",
        DateTime::now(),
    );
    let fields = fields_of(&made);
    assert_eq!(fields, from_google(&remote));
    assert_eq!(fields.notes, notes, "Google's notes come back as they were");
    assert_eq!(fields.due.as_deref(), Some("2026-10-07"));
    Ok(())
}

// ----------------------------------------------------------------------------
/// `task_file` with what a sync recorded of it, so nothing is pending.
fn synced_file() -> (&'static str, String) {
    let (path, text) = task_file();
    let snapshot = from_google(&google_task()).snapshot();
    let etag = "    - etag: '\"1\"'\n";
    assert!(text.contains(etag));
    let with = format!("{etag}    - snapshot: {snapshot}\n");
    (path, text.replace(etag, &with))
}

// ----------------------------------------------------------------------------
/// A subtask of `TASK`, `t2` in Google if `googles`.
fn subtask_file(googles: bool) -> (&'static str, String) {
    let (_, text) = task_file();
    let text = text
        .replace(TASK, SUB)
        .replace("title: Milk", "title: Oat milk")
        .replace(
            "task-id: t1",
            if googles { "task-id: t2" } else { "note: x" },
        )
        .replace("  status:", &format!("  subtask-of: {TASK}\n  status:"));
    ("Tasks/Shopping/oat-milk.tsk.md", text)
}

const SUB: &str = "01a0e1cc-a24c-7490-82fe-e75669985b62";

// ----------------------------------------------------------------------------
/// The code `sent`'s reply was refused with, or that of the first it skipped.
fn refused(sent: &[Value]) -> Value {
    let reply = reply(sent);
    match &reply["err"]["code"] {
        Value::Null => reply["ok"]["skipped"][0]["reason"].clone(),
        code => code.clone(),
    }
}

// ----------------------------------------------------------------------------
fn edit_task(h: &mut Harness, id: &str, change: Value) -> Value {
    let args = json!({ "ids": [id], "change": { "task": change } });
    refused(&h.call("edit_entities", args))
}

// ----------------------------------------------------------------------------
#[test]
fn a_list_tells_what_becomes_of_a_change_in_it() {
    for (name, google, access) in [
        ("full", FULL, Access::TwoWay),
        ("read", READ, Access::ReadOnly),
        (
            "off",
            "  task-lists:\n  - id: list1\n    name: S\n",
            Access::NotSynced,
        ),
    ] {
        let h = with_google(&format!("tasks-access-{name}"), google, &[list_file()]);
        assert_eq!(
            super::access(&h.app, doc(&h, &id(LIST))),
            Some(access),
            "{name}"
        );
    }
    let mut h = with_google("tasks-access-unchecked", FULL, &[list_file()]);
    let list = json!({ "id": "list1", "name": "Shopping" });
    let args = json!({ "account": CONNECTED, "list": list, "selected": false });
    let sent = h.call("set_task_list_source", args);
    assert_eq!(shape(&sent), ["entity", "account", "reply"], "{sent:?}");
    assert_eq!(sent[0]["data"]["access"], "not-synced");
}

// ----------------------------------------------------------------------------
#[test]
fn under_read_a_google_task_keeps_what_syncs() {
    let files = [list_file(), synced_file(), subtask_file(false)];
    let mut h = with_google("tasks-locked", READ, &files);
    let text = json!({ "id": TASK, "markdown": "Mine", "overwrite": false });
    let locked = [
        ("save_doc_content", text),
        ("delete_entity", json!({ "id": TASK })),
    ];
    for (cmd, args) in locked {
        let sent = h.call(cmd, args);
        assert_eq!(refused(&sent), "not_writable", "{cmd}");
        let said = shown(&reply(&sent)["err"]["text"]);
        assert_eq!(said, "This task list is read-only in Google.");
    }
    let kept = json!("read_only_in_google");
    let title = json!({ "title": "Mine" });
    assert_eq!(refused(&h.edit(TASK, title.clone())), kept);
    let due = json!({ "due": "2026-10-09" });
    assert_eq!(edit_task(&mut h, TASK, due.clone()), kept);
    assert_eq!(edit_task(&mut h, TASK, json!({ "status": "done" })), kept);
    assert_eq!(edit_task(&mut h, TASK, json!({ "list": null })), kept);
    assert_eq!(
        edit_task(&mut h, TASK, json!({ "status": "waiting" })),
        Value::Null
    );
    assert_eq!(
        edit_task(&mut h, TASK, json!({ "assignee": "Ann" })),
        Value::Null
    );
    // One Google doesn't have is the vault's own.
    assert_eq!(edit_task(&mut h, SUB, due), Value::Null);
    assert_eq!(refused(&h.edit(SUB, title)), Value::Null);
    let new = json!({ "roles": { "task": { "list": LIST } }, "title": "New" });
    assert_eq!(refused(&h.call("create_entity", new)), "invalid_argument");
    let sent = h.call("duplicate_entity", json!({ "id": TASK, "title": "Copy" }));
    assert!(sent[0]["data"]["task"].get("list").is_none(), "{sent:?}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_task_isnt_deleted_while_google_keeps_a_subtask() {
    let (path, text) = subtask_file(true);
    let (_, parent) = task_file();
    let parent = parent.replace("    - task-id: t1\n", "");
    let files = [list_file(), (PATH, parent), (path, text)];
    let mut h = with_google("tasks-locked-subtask", READ, &files);
    let before = h.files();
    let sent = h.call("delete_entity", json!({ "id": TASK }));
    assert_eq!(refused(&sent), "not_writable");
    assert_eq!(h.files(), before);
}

// ----------------------------------------------------------------------------
#[test]
fn a_task_gets_a_list_with_its_subtasks_until_google_has_it() {
    let files = [list_file(), synced_file()];
    let mut h = with_google("tasks-list", FULL, &files);
    let make = |h: &mut Harness, title: &str, task: Value| {
        let sent = h.call(
            "create_entity",
            json!({ "roles": { "task": task }, "title": title }),
        );
        reply(&sent)["ok"]["id"].as_str().unwrap().to_string()
    };
    let own = make(&mut h, "Own", json!({}));
    let sub = make(&mut h, "Sub", json!({ "subtask-of": own }));
    assert_eq!(
        edit_task(&mut h, &own, json!({ "list": TASK })),
        "invalid_argument"
    );
    assert_eq!(
        edit_task(&mut h, &own, json!({ "list": LIST })),
        Value::Null
    );
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
    let at = |t: &str| job.tasks.iter().find(|l| l.fields.title == t).unwrap();
    assert_eq!(at("Sub").under.as_ref(), Some(&at("Own").path));
    assert!(at("Own").under.is_none() && at("Milk").remote_id.is_some());

    for of in [&own, &sub] {
        let task = doc(&h, &id(of)).roles().task.clone().unwrap();
        assert_eq!(task.list, Some(id(LIST)));
    }
    assert_eq!(
        edit_task(&mut h, TASK, json!({ "list": null })),
        "invalid_argument"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_new_task_is_sent_once_its_card_is_left() {
    let mut h = with_google("tasks-new", FULL, &[list_file()]);
    let new = json!({ "roles": { "task": { "list": LIST } }, "title": "" });
    let sent = h.call("create_entity", new);
    let made = reply(&sent)["ok"]["id"].clone();
    h.call("set_editing", json!({ "ids": [made] }));
    h.edit(made, json!({ "title": "Eggs" }));
    let count = |h: &Harness| {
        let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
        job.tasks.len()
    };
    assert_eq!(count(&h), 0);
    h.call("set_editing", json!({ "ids": [] }));
    assert_eq!(count(&h), 1);
}

// ----------------------------------------------------------------------------
#[test]
fn sync_now_takes_a_new_task_along_and_an_untouched_one_back() {
    let mut h = with_google("tasks-new-now", FULL, &[list_file()]);
    // One running keeps this test's from asking Google.
    begin(&mut h);
    let make = |h: &mut Harness| {
        let new = json!({ "roles": { "task": { "list": LIST } }, "title": "" });
        let made = reply(&h.call("create_entity", new))["ok"]["id"].clone();
        h.call("set_editing", json!({ "ids": [made] }));
        made
    };
    let count = |h: &Harness| {
        let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
        job.tasks.len()
    };
    let sync_now = |h: &mut Harness| {
        let args = json!({ "account": CONNECTED, "list": "list1" });
        h.call("task_list_sync", args)
    };
    let made = make(&mut h);
    h.edit(made, json!({ "title": "Eggs" }));
    assert_eq!(count(&h), 0);
    sync_now(&mut h);
    assert_eq!(count(&h), 1);

    make(&mut h);
    assert!(shape(&sync_now(&mut h)).contains(&"entity_deleted"));
    assert_eq!(count(&h), 1);
}

// ----------------------------------------------------------------------------
/// The trash's file of the task `id` in the job, and whether there is one.
fn in_trash(h: &Harness, title: &str) -> Option<LocalTask> {
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
    let mut tasks = job.tasks.into_iter();
    tasks.find(|t| t.deleted && t.fields.title == title)
}

// ----------------------------------------------------------------------------
#[test]
fn a_deleted_task_is_googles_to_delete_and_new_once_restored() {
    let files = [list_file(), synced_file(), subtask_file(true)];
    let mut h = with_google("tasks-deleted", FULL, &files);
    assert!(refused(&h.call("delete_entity", json!({ "id": TASK }))).is_null());
    let (one_way, _) = build_job(&h.app, connected(), id(LIST), "list1", false, None);
    assert!(one_way.tasks.is_empty());
    let (milk, sub) = (
        in_trash(&h, "Milk").unwrap(),
        in_trash(&h, "Oat milk").unwrap(),
    );
    assert_eq!(sub.parent, milk.remote_id);
    assert_eq!(milk.path, std::path::Path::new(".trash").join(PATH));

    let report = Report {
        deleted: 2,
        ..Report::default()
    };
    let forget = |t: LocalTask| Effect::Forget { path: t.path };
    let job = begin(&mut h);
    let effects = vec![forget(sub), forget(milk)];
    apply(&mut h.app, job, Ok(SyncOutput { effects, report }));
    let sent = parse(&h.take());
    let job = sent.iter().rfind(|e| e["ev"] == "job").unwrap();
    assert_eq!(shown(&job["data"]["summary"]), "2 deleted");
    assert!(in_trash(&h, "Milk").is_none(), "deleted once");

    h.call("restore_entity", json!({ "path": PATH }));
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
    assert_eq!(job.tasks.len(), 1);
    assert!(job.tasks[0].remote_id.is_none() && !job.tasks[0].deleted);
}

// ----------------------------------------------------------------------------
#[test]
fn a_deleted_task_google_changed_comes_back_with_its_version() {
    let files = [list_file(), synced_file(), subtask_file(true)];
    let mut h = with_google("tasks-back", FULL, &files);
    h.call("delete_entity", json!({ "id": TASK }));
    let path = |title| in_trash(&h, title).unwrap().path;
    let remote = GoogleTask {
        title: "Goat milk".into(),
        ..google_task()
    };
    let effects = vec![
        Effect::Restore {
            path: path("Milk"),
            remote: Some(remote),
        },
        Effect::Restore {
            path: path("Oat milk"),
            remote: None,
        },
    ];
    sync(&mut h, effects);
    let task = doc(&h, &id(TASK));
    assert_eq!(task.title(), "Goat milk");
    assert_eq!(task.labels(), ["kitchen"]);
    assert_eq!(doc(&h, &id(SUB)).subtask_of(), Some(id(TASK)));
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
    assert!(
        job.tasks
            .iter()
            .all(|t| !t.deleted && t.remote_id.is_some())
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_written_task_is_recorded_and_what_wasnt_written_is_said() {
    let mut h = with_google("tasks-written", FULL, &[list_file()]);
    let new = json!({ "roles": { "task": { "list": LIST } }, "title": "Eggs" });
    let sent = h.call("create_entity", new);
    let made = id(reply(&sent)["ok"]["id"].as_str().unwrap());
    let (job, _) = build_job(&h.app, connected(), id(LIST), "list1", true, None);
    let effect = Effect::SetRemote {
        path: job.tasks[0].path.clone(),
        remote_id: "t9".into(),
        etag: Some("e".into()),
        snapshot: job.tasks[0].fields.snapshot(),
    };
    let report = Report {
        pushed: 1,
        too_long: vec!["Novel".into()],
        failures: vec![Failure {
            subject: "Bread".into(),
            error: Error::NotFound,
        }],
        ..Report::default()
    };
    let job = begin(&mut h);
    let effects = vec![effect];
    apply(&mut h.app, job, Ok(SyncOutput { effects, report }));
    let sent = parse(&h.take());
    let notices = sent.iter().filter(|e| e["ev"] == "notice");
    let said: Vec<_> = notices.map(|e| shown(&e["data"]["text"])).collect();
    assert!(said[0].starts_with("“Novel” is too long"), "{said:?}");
    assert_eq!(said[1], "Could not sync Bread.");
    let job = sent.iter().rfind(|e| e["ev"] == "job").unwrap();
    let summary = shown(&job["data"]["summary"]);
    assert!(
        summary.contains("1 pushed") && summary.contains("2 failed"),
        "{summary}"
    );

    let remote = doc(&h, &made).remote_from(Some(&connected())).unwrap();
    assert_eq!(remote.get(TASK_ID), Some("t9"));
    assert_eq!(remote.get("task-list-id"), Some("list1"));
    assert_eq!(
        edit_task(&mut h, &made.to_string(), json!({ "list": null })),
        "invalid_argument"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_time_is_due_on_its_day_here() {
    let day = |iso: &str, hours: i64| day_of(DateTime::from_iso8601(iso).unwrap(), hours * 3600);
    let evening = "2026-10-08T02:30:00Z";
    assert_eq!(day(evening, -7), "2026-10-07", "an evening in California");
    assert_eq!(day(evening, 2), "2026-10-08");
    assert_eq!(day("2026-10-07T23:30:00Z", 2), "2026-10-08");
    assert_eq!(
        day("2026-10-07", -7),
        "2026-10-07",
        "a plain day is that day"
    );
}

// ----------------------------------------------------------------------------
// The auto-sync

// ----------------------------------------------------------------------------
/// `LIST`, synced before.
fn synced_list() -> (&'static str, String) {
    let (path, text) = list_file();
    let marker = "- task-list-id: list1\n    - updated-min: 2026-10-06T08:00:00.000Z\n    - time-min: 2026-10-01T08:00:00Z\n";
    (path, text.replace("- task-list-id: list1\n", marker))
}

// ----------------------------------------------------------------------------
fn switch_on(h: &mut Harness) -> SourceKey {
    let args = json!({ "account": CONNECTED, "list": "list1", "enabled": true });
    let sent = h.call("set_task_list_sync", args);
    assert_eq!(shape(&sent), ["account", "reply"], "{sent:?}");
    assert_eq!(sent[0]["data"]["task_lists"][0]["auto_sync"], true);
    (connected(), "list1".to_string())
}

// ----------------------------------------------------------------------------
/// Not due for ten minutes.
fn not_due(h: &mut Harness, key: &SourceKey) {
    let next = DateTime::now().plus_seconds(600);
    h.app.tasks.auto.next.insert(key.clone(), next);
}

// ----------------------------------------------------------------------------
fn is_due(h: &Harness, key: &SourceKey) -> bool {
    !h.app.tasks.auto.next.contains_key(key)
}

// ----------------------------------------------------------------------------
#[test]
fn a_lists_auto_sync_is_switched_and_kept_in_the_account_file() {
    let mut h = with_google("tasks-auto-switch", READ, &[synced_list()]);
    assert!(auto_sync_sources(&h.app).is_empty());
    let key = switch_on(&mut h);
    assert_eq!(auto_sync_sources(&h.app), std::slice::from_ref(&key));

    // Another name in Google leaves it on.
    let renamed = TaskList {
        id: "list1".into(),
        title: "Groceries".into(),
    };
    take_lists(&mut h.app, connected(), &[renamed]).unwrap();
    assert_eq!(auto_sync_sources(&h.app).len(), 1);

    let setting = |list, enabled| json!({ "account": CONNECTED, "list": list, "enabled": enabled });
    let sent = h.call("set_task_list_sync", setting("list2", true));
    assert_eq!(refused(&sent), "invalid_argument");
    h.call("set_task_list_sync", setting("list1", false));
    assert!(auto_sync_sources(&h.app).is_empty());
}

// ----------------------------------------------------------------------------
#[test]
fn a_change_that_waits_to_be_pushed_makes_its_list_due() {
    let mut h = with_google("tasks-due", FULL, &[synced_list(), synced_file()]);
    h.edit(TASK, json!({ "title": "Goat milk" }));
    assert_eq!(waiting_push(&h.app, &id(TASK)), None, "auto-sync off");
    let key = switch_on(&mut h);
    assert_eq!(waiting_push(&h.app, &id(TASK)), Some(key.clone()));
    h.edit(TASK, json!({ "title": "Milk" }));
    assert_eq!(waiting_push(&h.app, &id(TASK)), None, "as last synced");

    not_due(&mut h, &key);
    edit_task(&mut h, TASK, json!({ "status": "waiting" }));
    edit_task(&mut h, TASK, json!({ "assignee": "Ann" }));
    assert!(!is_due(&h, &key), "the vault's own");
    edit_task(&mut h, TASK, json!({ "status": "done" }));
    assert!(is_due(&h, &key));

    // Its text once edit mode is left. Another look in flight keeps this
    // test's from going out.
    h.call("set_editing", json!({ "ids": [TASK] }));
    not_due(&mut h, &key);
    let text = json!({ "id": TASK, "markdown": "Three litres", "overwrite": false });
    h.call("save_doc_content", text);
    assert!(!is_due(&h, &key), "still edited");
    h.app.tasks.auto.next.clear();
    tick::<TasksAutoSync>(&mut h.app, DateTime::now());
    assert!(!h.app.tasks.auto.is_listing(), "waits while edited");
    not_due(&mut h, &key);
    h.app.tasks.auto.listing = Some(key.clone());
    h.call("set_editing", json!({ "ids": [] }));
    assert!(is_due(&h, &key));

    // A new one once its card is left.
    not_due(&mut h, &key);
    let new = json!({ "roles": { "task": { "list": LIST } }, "title": "" });
    let made = reply(&h.call("create_entity", new))["ok"]["id"].clone();
    h.call("set_editing", json!({ "ids": [made] }));
    h.edit(made, json!({ "title": "Eggs" }));
    assert!(!is_due(&h, &key), "its card is open");
    h.call("set_editing", json!({ "ids": [] }));
    assert!(is_due(&h, &key));
}

// ----------------------------------------------------------------------------
#[test]
fn a_delete_makes_its_list_due_if_google_has_the_task_or_a_subtask() {
    let (path, text) = task_file();
    let own = (path, text.replace("    - task-id: t1\n", ""));
    for (name, sub, due) in [("sub", true, true), ("own", false, false)] {
        let files = [synced_list(), own.clone(), subtask_file(sub)];
        let mut h = with_google(&format!("tasks-due-delete-{name}"), FULL, &files);
        let key = switch_on(&mut h);
        not_due(&mut h, &key);
        assert!(refused(&h.call("delete_entity", json!({ "id": TASK }))).is_null());
        assert_eq!(is_due(&h, &key), due, "{name}");
    }
    let mut h = with_google("tasks-due-read", READ, &[synced_list(), synced_file()]);
    let key = switch_on(&mut h);
    not_due(&mut h, &key);
    edit_task(&mut h, TASK, json!({ "status": "waiting" }));
    assert!(!is_due(&h, &key), "nothing is written under Read");
}

// ----------------------------------------------------------------------------
#[test]
fn an_auto_sync_starts_a_job_only_for_something_to_do() {
    let files = [synced_list(), synced_file()];
    let mut h = with_google("tasks-auto", FULL, &files);
    let key = switch_on(&mut h);
    h.take();
    let root = Some(h.vault());
    let found = |h: &mut Harness, started: u64, listed: Vec<GoogleTask>| {
        let found = Ok((started, listed));
        answered::<TasksAutoSync>(&mut h.app, key.clone(), root.clone(), found);
    };
    let before = h.files();
    found(&mut h, 0, vec![]);
    assert!(h.take().is_empty() && h.app.tasks.sync.is_none());
    assert_eq!(h.files(), before, "nothing new: no job, no write");

    let eggs = || GoogleTask {
        id: "t2".into(),
        title: "Eggs".into(),
        ..google_task()
    };
    found(&mut h, 0, vec![eggs()]);
    assert!(h.app.tasks.sync.as_ref().unwrap().auto_sync);
    let sent = h.wait_for(|sent| sent.iter().any(|m| m.contains("\"ev\":\"account\"")));
    assert!(
        !sent.concat().contains("\"ev\":\"notice\""),
        "quiet: {sent:?}"
    );
    assert!(h.app.tasks.sync.is_none());
    let entries = h.app.vault.index().all();
    assert_eq!(
        entries.iter().filter(|e| e.doc().title() == "Eggs").count(),
        1
    );

    // Listed before that sync, answered after it: listed again.
    let goat = GoogleTask {
        title: "Goat milk".into(),
        ..google_task()
    };
    found(&mut h, 0, vec![goat]);
    assert!(h.app.tasks.sync.is_none());
    let next = h.app.tasks.auto.next[&(connected(), "list1".to_string())];
    assert!(next <= DateTime::now(), "again at the next tick");
}

// ----------------------------------------------------------------------------
#[test]
fn an_auto_syncs_failure_is_said_once() {
    let mut h = with_google("tasks-auto-failing", FULL, &[synced_list()]);
    let key = switch_on(&mut h);
    h.take();
    let root = Some(h.vault());
    for _ in 0..2 {
        let offline = Error::Network {
            msg: "offline".into(),
        };
        answered::<TasksAutoSync>(&mut h.app, key.clone(), root.clone(), Err(offline));
    }
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["notice"]);
    let said = shown(&sent[0]["data"]["text"]);
    assert_eq!(said, "Task list auto-sync of Shopping failed.");

    // Too long, at every run: said by the first only.
    let mut too_long = |auto_sync| {
        let job = begin(&mut h);
        h.app.tasks.sync.as_mut().unwrap().auto_sync = auto_sync;
        let report = Report {
            too_long: vec!["Novel".into()],
            ..Report::default()
        };
        let output = SyncOutput {
            report,
            ..SyncOutput::default()
        };
        apply(&mut h.app, job, Ok(output));
        let sent = parse(&h.take());
        let texts = sent.iter().filter(|e| e["ev"] == "notice");
        let mut texts = texts.map(|e| shown(&e["data"]["text"]));
        texts.any(|text| text.contains("too long"))
    };
    assert!(!too_long(true), "it was failing");
    assert!(too_long(false), "Sync now says it");
}

// ----------------------------------------------------------------------------
#[test]
fn the_window_active_again_looks_at_a_list_not_seen_lately() {
    let mut h = with_google("tasks-activated", FULL, &[synced_list()]);
    let key = switch_on(&mut h);
    // Another look in flight keeps this test's from going out.
    h.app.tasks.auto.listing = Some(key.clone());
    let now = DateTime::now();
    for (ago, due_in) in [(40, 0), (10, 20)] {
        h.app.tasks.auto.ran(key.clone(), now.plus_seconds(-ago));
        activated::<TasksAutoSync>(&mut h.app, now);
        // Again meanwhile: no later, and no sooner.
        activated::<TasksAutoSync>(&mut h.app, now.plus_seconds(5));
        let due = |at: DateTime| h.app.tasks.auto.first_due([key.clone()], at).is_some();
        assert!(due(now.plus_seconds(due_in)), "looked {ago} seconds ago");
        assert!(due_in == 0 || !due(now.plus_seconds(due_in - 1)));
    }
}
