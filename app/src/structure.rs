//! The structural commands (`panel.md#saving-structure`): new entities,
//! threads, topics, the edits of what an entity has, deletes -- and
//! `reload_entity`, the conflict dialog's Use theirs, which ends like
//! them. Typed commands (`api.md#structure`): each edit goes through
//! `App::step`, `App::edit` keeping the step to undo, which pushes every
//! entity it wrote (`entity`, `entity_deleted`) before the answer:
//! `ok {id}`, `ok {conflict: {id, changed}}` if a file changed outside
//! the app (nothing is written), or an error. `edit_entities` -- a title,
//! a type, a task's field -- answers with the entities it wrote and those it
//! skipped instead.

use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::change::{Change, Link, Membership, TaskChange};
use av_vault::envelope::Topic;
use av_vault::vault::{Changes, Copy, Index, NewEntity, SaveOutcome, TransactionRef};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::edits::{Conflict, answer, named, titled};
use crate::protocol::Req;
use crate::texts::Text;
use crate::{calendar, tasks};

// ----------------------------------------------------------------------------
/// `create_thread`: a thread of `members`, titled `title`; it is written
/// beside its first member (`panel.md#structural-edits`).
pub fn create_thread(app: &mut App, req: Req, title: String, members: Vec<Id>) {
    let mut created = None;
    let now = app.now();
    let step = Text::new("undo.create_thread").arg("title", title.clone());
    let result = app.step(&req, step, |index, changes| {
        let outcome = index.create_thread(title, &members, now, changes);
        created = changes.created.first().copied();
        outcome
    });
    answer(app, req, result, created);
}

// ----------------------------------------------------------------------------
/// `create_entity`: the entity `new`, made with New -- a document, task,
/// event, contact, list or record (`Index::create_new`), in its type's
/// folder. One without a title is known as new until its card is left
/// (`new_entries`).
pub fn create_entity(app: &mut App, req: Req, mut new: NewEntity) {
    let calendar = new.roles.event.as_ref().and_then(|e| e.calendar);
    if calendar.is_some_and(|id| calendar::read_only(app, &id)) {
        let arg = "event.calendar".to_string();
        return req.fail(
            Error::InvalidArgument { arg },
            Text::new("calendar.read_only"),
        );
    }
    let list = new.roles.task.as_ref().and_then(|t| t.list);
    if list.is_some_and(|id| tasks::read_only(app, &id)) {
        let arg = "task.list".to_string();
        return req.fail(Error::InvalidArgument { arg }, Text::new("tasks.read_only"));
    }
    let step = Text::new("undo.create_entity").arg("title", titled(&new.title));
    let id = Id::generate();
    if new.title.trim().is_empty() {
        app.new_entries.opened(id);
    }
    new.id = Some(id);
    let now = app.now();
    let created = app.step(&req, step, |index, changes| {
        index.create_new(new, now, changes)
    });
    if created.is_err() {
        app.new_entries.refused(&id);
    }
    let id = created.as_ref().ok().copied();
    answer(app, req, created.map(|_| SaveOutcome::Saved), id);
}

// ----------------------------------------------------------------------------
/// `duplicate_entity`'s args.
#[derive(Deserialize)]
pub struct NewCopy {
    id: Id,
    title: String,
    #[serde(default)]
    calendar: Option<Id>,
}

// ----------------------------------------------------------------------------
/// `duplicate_entity`: a copy of the entity `id`, titled `title`, an event's
/// in `calendar`, a task's in the same list, unless that is read-only in
/// Google (`Index::duplicate`). It is known as new until its card is
/// left (`new_entries`), so no sync sends an event before.
pub fn duplicate_entity(app: &mut App, req: Req, new: NewCopy) {
    if new.calendar.is_some_and(|id| calendar::read_only(app, &id)) {
        let arg = "calendar".to_string();
        return req.fail(
            Error::InvalidArgument { arg },
            Text::new("calendar.read_only"),
        );
    }
    let step = Text::new("undo.create_entity").arg("title", titled(&new.title));
    let source = app.vault.index().get(&new.id);
    let list = source.and_then(|d| d.roles().task.as_ref()?.list);
    let copy = Copy {
        id: Id::generate(),
        title: new.title,
        calendar: new.calendar,
        list: list.filter(|id| !tasks::read_only(app, id)),
    };
    let id = copy.id;
    app.new_entries.opened(id);
    let now = app.now();
    let made = app.step(&req, step, |index, changes| {
        index.duplicate(&new.id, copy, now, changes)
    });
    if made.is_err() {
        app.new_entries.refused(&id);
    }
    let id = made.as_ref().ok().copied();
    answer(app, req, made.map(|_| SaveOutcome::Saved), id);
}

// ----------------------------------------------------------------------------
/// `create_topic`'s and `set_topic`'s args: the topic's block
/// (`vault.md#topic`), a blueprint's or empty.
#[derive(Deserialize)]
pub(crate) struct NewTopic {
    title: String,
    #[serde(default)]
    topic: Topic,
}

// ----------------------------------------------------------------------------
#[derive(Deserialize)]
pub(crate) struct TopicChange {
    id: Id,
    topic: Topic,
}

// ----------------------------------------------------------------------------
/// `create_topic`: a topic titled `title`, its block `topic`, in
/// `Topics/`.
pub fn create_topic(app: &mut App, req: Req, new: NewTopic) {
    let step = Text::new("undo.create_topic").arg("title", new.title.clone());
    let now = app.now();
    let created = app.step(&req, step, |index, changes| {
        index.create_topic(new.title, new.topic, now, changes)
    });
    let id = created.as_ref().ok().copied();
    answer(app, req, created.map(|_| SaveOutcome::Saved), id);
}

// ----------------------------------------------------------------------------
/// `set_topic`: the topic `id`'s block as given; `not_found` for an
/// entity that is no topic.
pub fn set_topic(app: &mut App, req: Req, change: TopicChange) {
    let id = change.id;
    let doc = app.vault.index().get(&id);
    if doc.is_none_or(|doc| doc.roles().topic.is_none()) {
        return req.err(Error::NotFound);
    }
    let step = Text::new("undo.set_topic").arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| {
        index.edit(&id, changes, |d| d.set_topic(Some(change.topic)))
    });
    answer(app, req, result, Some(id));
}

// ----------------------------------------------------------------------------
/// An entity joining or leaving a thread; the answer names the thread.
/// Leaving one dissolves it below two members. The step `name` names both.
pub fn membership(
    app: &mut App,
    req: Req,
    id: Id,
    thread: Id,
    name: Text,
    op: impl FnOnce(&mut Index, &Id, &Id, &mut Changes) -> Result<SaveOutcome>,
) {
    let step = name
        .arg("title", named(app, &id))
        .arg("group", named(app, &thread));
    let result = app.step(&req, step, |index, changes| {
        op(index, &id, &thread, changes)
    });
    answer(app, req, result, Some(thread));
}

// ----------------------------------------------------------------------------
/// `set_transaction_link`: add or remove a link of the transaction
/// `transaction` of the statement `id` (`Index::change_transaction_link`).
/// Answered as the statement's change.
pub fn set_transaction_link(app: &mut App, req: Req, id: Id, transaction: Id, link: Link) {
    let step = Text::new("undo.set_transaction_link").arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| {
        index.change_transaction_link(&id, &transaction, link, changes)
    });
    answer(app, req, result, Some(id));
}

// ----------------------------------------------------------------------------
/// `unpair_transfer`: the transaction `transaction` of the statement `id` and
/// its other half are no transfer any more (`Index::unpair_transfer`); both
/// statements are written. Answered as the statement's change.
pub fn unpair_transfer(app: &mut App, req: Req, id: Id, transaction: Id) {
    let step = Text::new("undo.unpair_transfer").arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| {
        index.unpair_transfer(&id, &transaction, changes)
    });
    answer(app, req, result, Some(id));
}

// ----------------------------------------------------------------------------
/// `pair_transfer`: the transactions `half` and `other` are a transfer's two
/// halves (`Index::pair_transfer`); both statements are written and pushed.
/// Answered as the change of `half`'s statement.
pub fn pair_transfer(app: &mut App, req: Req, half: TransactionRef, other: TransactionRef) {
    let id = half.statement;
    let step = Text::new("undo.pair_transfer").arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| {
        index.pair_transfer(half, other, changes)
    });
    answer(app, req, result, Some(id));
}

// ----------------------------------------------------------------------------
/// The answer of `edit_entities`: the entities written, and those skipped.
#[derive(Serialize)]
struct Edited {
    changed: Vec<Id>,
    skipped: Vec<Skipped>,
}

// ----------------------------------------------------------------------------
/// An entity `edit_entities` didn't write: why, as the error code a single
/// command would answer with -- `changed_outside` with when its file
/// changed, as in a [`Conflict`].
#[derive(Serialize)]
struct Skipped {
    id: Id,
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<String>,
}

// ----------------------------------------------------------------------------
/// What the step of `change` to `ids` is named: what was done to a single
/// entity, or how many changed.
fn edit_step(app: &App, ids: &[Id], change: &Change) -> Text {
    let first = ids.first().map(|id| named(app, id)).unwrap_or_default();
    let several = || Text::new("undo.edit_entities").arg("n", ids.len());
    if ids.len() != 1 {
        return several().arg("title", first);
    }
    let step = match change {
        Change::Title(title) => {
            let old = app.vault.index().get(&ids[0]).map(|d| d.title());
            let old = old.filter(|old| !old.is_empty());
            return Text::new("undo.set_title").arg("title", titled(old.unwrap_or(title)));
        }
        Change::Starred(true) => Text::new("undo.set_starred"),
        Change::Starred(false) => Text::new("undo.set_unstarred"),
        Change::Archived(true) => Text::new("undo.set_archived"),
        Change::Archived(false) | Change::Ended(None) => Text::new("undo.set_unarchived"),
        Change::Ended(Some(_)) => Text::new("undo.set_ended"),
        Change::Labels(_) => Text::new("undo.set_labels"),
        Change::Link(_) => Text::new("undo.set_link"),
        Change::Topic(Membership::Join(topic)) => {
            Text::new("undo.join_topic").arg("group", named(app, topic))
        }
        Change::Topic(Membership::Leave(topic)) => {
            Text::new("undo.leave_topic").arg("group", named(app, topic))
        }
        _ => several(),
    };
    step.arg("title", first)
}

// ----------------------------------------------------------------------------
/// `edit_entities`: `change` to each of `ids` (`Index::edit_entities`)
/// in one vault edit, every entity it wrote pushed before the answer. One
/// that changed outside the app, can't be written or can't take the change
/// is skipped and named, not asked about; an invalid change writes nothing.
/// A task takes its subtasks along into another list.
pub fn edit_entities(app: &mut App, req: Req, mut ids: Vec<Id>, change: Change) {
    if let Err(err) = change.check() {
        return req.err(err);
    }
    let list = match &change {
        Change::Task(TaskChange::List(list)) => {
            let index = app.vault.index();
            let subtasks = ids.iter().flat_map(|id| index.subtasks_of(*id));
            let subtasks = subtasks.map(|e| e.doc().id());
            let subtasks: Vec<Id> = subtasks.filter(|id| !ids.contains(id)).collect();
            ids.extend(subtasks);
            *list
        }
        _ => None,
    };
    let list_kept = list.is_some_and(|list| tasks::read_only(app, &list));
    let now = app.now();
    let (locked, ids): (Vec<Id>, Vec<Id>) = ids
        .into_iter()
        .partition(|id| list_kept || app.kept_by_google(id, Some(&change)).is_some());
    let to = match &change {
        Change::Event(event) => event.calendar.flatten(),
        _ => None,
    };
    let (refused, ids): (Vec<Id>, Vec<Id>) = ids
        .into_iter()
        .partition(|id| to.is_some_and(|to| calendar::move_refused(app, id, &to)));
    let step = edit_step(app, &ids, &change);
    let edited = app.step(&req, step, |index, changes| {
        Ok(index.edit_entities(&ids, &change, now, changes))
    });
    let edited = match edited {
        Ok(edited) => edited,
        Err(err) => return req.err(err),
    };
    let mut answer = Edited {
        changed: Vec::new(),
        skipped: Vec::new(),
    };
    for (id, outcome) in edited {
        let skipped = match outcome {
            Ok(SaveOutcome::Saved) => {
                answer.changed.push(id);
                continue;
            }
            Ok(SaveOutcome::Unchanged) => continue,
            Ok(SaveOutcome::Conflict(changed)) => Skipped {
                id: changed,
                reason: "changed_outside",
                changed: Some(Conflict::of(app, changed).changed),
            },
            Err(err) => Skipped {
                id,
                reason: err.code(),
                changed: None,
            },
        };
        log::info!("Edit of {}: skipped ({})", skipped.id, skipped.reason);
        answer.skipped.push(skipped);
    }
    for id in locked {
        log::info!("Edit of {id}: skipped (Google keeps it as it is)");
        answer.skipped.push(Skipped {
            id,
            reason: "read_only_in_google",
            changed: None,
        });
    }
    for id in refused {
        log::info!("Edit of {id}: skipped (not a move between two-way calendars of one account)");
        answer.skipped.push(Skipped {
            id,
            reason: "move_refused",
            changed: None,
        });
    }
    req.ok(answer);
}

// ----------------------------------------------------------------------------
/// `delete_entity`: move `id`'s file to `.trash`; threads it leaves with
/// fewer than two members are dissolved (`panel.md#structural-edits`), and a
/// topic's members leave it first. A task's subtasks go with it.
pub fn delete_entity(app: &mut App, req: Req, id: Id) {
    let subtasks = app.vault.index().subtasks_of(id);
    let subtasks: Vec<Id> = subtasks.map(|e| e.doc().id()).collect();
    let mut deleted = subtasks.iter().chain([&id]);
    if let Some((err, why)) = deleted.find_map(|id| app.kept_by_google(id, None)) {
        return req.fail(err, why);
    }
    // Its calendar or task list deletes it in Google: due once it is gone.
    let calendar = calendar::waiting_delete(app, &id);
    let task_list = tasks::waiting_delete(app, subtasks.iter().chain([&id]));
    let step = match subtasks.len() {
        0 => Text::new("undo.delete_entity"),
        n => Text::new("undo.delete_with_subtasks").arg("n", n),
    };
    let step = step.arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| index.delete(&id, changes));
    if let (Ok(SaveOutcome::Saved), Some(key)) = (&result, calendar) {
        calendar::deleted(app, &id, key);
    }
    if let (Ok(SaveOutcome::Saved), Some(key)) = (&result, task_list) {
        tasks::deleted(app, &id, key);
    }
    answer(app, req, result, None);
}

// ----------------------------------------------------------------------------
/// `reload_entity`: read `id`'s file again and take in what it holds now, the
/// conflict dialog's Use theirs (`saving.md#the-dialog`). The entity as it is
/// now and its content are pushed, or `entity_deleted` if the file is gone or
/// holds another entity's `id` now (a file whose `id` was changed by hand
/// comes back as a new entity); the answer names the id the file has now. A
/// save held for the conflict is dropped with it.
pub fn reload_entity(app: &mut App, req: Req, id: Id) {
    match app.edit(|index, changes| index.reload(&id, changes)) {
        Ok(now) => {
            app.documents.release(&id);
            match now {
                Some(_) => log::info!("Reloaded {id}"),
                None => log::info!("Reloaded {id}: the file is gone"),
            }
            answer(app, req, Ok(SaveOutcome::Saved), now);
        }
        Err(err) => {
            log::warn!("Could not reload {id}: {err}");
            req.fail(err, Text::new("documents.reload_failed"));
        }
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::fs;

    use av_utils::error::Error;
    use av_utils::id::Id;
    use av_vault::vault::SaveOutcome;
    use serde_json::{Value, json};

    use crate::testing::{Harness, notes, parse, reply, shape, shown, trashed, undoes};

    // ------------------------------------------------------------------------
    /// The vault-relative path and the text of the copy of `id` that
    /// `duplicate_entity` makes, undone and redone.
    fn copied(h: &mut Harness, id: &str) -> (String, String) {
        let before = h.files();
        let args = json!({ "id": id, "title": "Again" });
        let sent = undoes(h, "duplicate_entity", args);
        assert_eq!(shape(&sent), ["entity", "reply"], "{sent:?}");
        assert_eq!(sent[1]["ok"]["id"], sent[0]["data"]["id"]);
        assert_ne!(sent[1]["ok"]["id"], id);
        let mut files = h.files().into_iter();
        let (path, text) = files.find(|(p, _)| !before.contains_key(p)).unwrap();
        assert!(
            text.contains("title: Again") && !text.contains(id),
            "{text}"
        );
        (path.to_string_lossy().replace('\\', "/"), text)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_copy_is_a_new_one_of_the_vaults_own() {
        const ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b61";
        let topic = "01a0e1cc-a24c-7490-82fe-e75669985b62";
        let thread = "01a0e1cc-a24c-7490-82fe-e75669985b63";
        let head = format!(
            "title: Once\ndate: 2025-01-02\ntags:\n- tax\ntopics: {topic}\nlinked-to: {topic}\navelor:\n  id: {ID}\n  classification: local\n  starred: true\n  archived: true\n"
        );
        let cases = [
            (
                "Mail/a.doc.md",
                format!(
                    "---\n{head}via: scan\ndocument:\n  type: letter\n  original:\n    file: a.pdf\nmessage:\n  threads:\n  - {thread}\n---\nText\n"
                ),
                "Documents/",
                vec!["type: letter", "\nText\n"],
                vec!["original", "scan", "message:"],
            ),
            (
                "Mail/a.tsk.md",
                format!(
                    "---\n{head}via: created\ntask:\n  status: done\n  due: 2025-01-09\n  done: 2025-01-08\n---\nText\n"
                ),
                "Tasks/",
                vec!["status: todo", "due: 2025-01-09", "\nText\n"],
                vec!["done"],
            ),
            (
                "Mail/a.evt.md",
                format!(
                    "---\n{head}via: created\nevent:\n  status: cancelled\n  start: 2025-01-02T08:00:00Z\n  location: Room 2\n  schedule:\n  - RRULE:FREQ=WEEKLY;BYDAY=TH\n  guests:\n  - Rita\n  exceptions:\n  - original: 2025-01-09T08:00:00Z\n    status: cancelled\n---\n"
                ),
                "Calendar/",
                vec![
                    "date: 2025-01-02T08:00:00Z",
                    "location: Room 2",
                    "FREQ=WEEKLY",
                ],
                vec!["Rita", "exceptions", "cancelled"],
            ),
            (
                "Mail/a.lst.yaml",
                format!("{head}via: created\nlist:\n  items:\n  - passports\n"),
                "Lists/",
                vec!["items: passports"],
                vec![],
            ),
            (
                "Mail/a.rec.yaml",
                format!("{head}via: created\nrecord: {{}}\nplate: HH-AB 12\n"),
                "Records/",
                vec!["plate: HH-AB 12"],
                vec![],
            ),
        ];
        for (i, (file, text, folder, says, lacks)) in cases.into_iter().enumerate() {
            let files = [
                (file, text),
                (
                    "Topics/p.tpc.md",
                    format!("---\ntitle: House\ntopic: {{}}\navelor:\n  id: {topic}\n---\n"),
                ),
            ];
            let mut h = Harness::with_vault(&format!("duplicate-{i}"), &files);
            let (path, copy) = copied(&mut h, ID);
            assert!(path.starts_with(folder), "{path}");
            let kept = [
                "via: created",
                "- tax",
                "classification: local",
                &format!("topics: {topic}"),
                &format!("linked-to: {topic}"),
            ];
            for said in kept.iter().chain(&says) {
                assert!(copy.contains(said), "{said}: {copy}");
            }
            for lacking in ["starred", "archived", "2025-01-02\n"].iter().chain(&lacks) {
                assert!(!copy.contains(lacking), "{lacking}: {copy}");
            }
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_copy_left_untouched_stays() {
        let (mut h, ids) = notes("duplicate-left", 1);
        let sent = h.call("duplicate_entity", json!({ "id": ids[0], "title": "Note" }));
        let id = reply(&sent)["ok"]["id"].clone();
        h.call("set_editing", json!({ "ids": [id] }));
        assert_eq!(
            shape(&h.call("set_editing", json!({ "ids": [] }))),
            ["reply"]
        );
        assert_eq!(h.files().len(), 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_new_doesnt_make_isnt_copied() {
        let id = Id::generate();
        let file = |name: &'static str, block: &str| {
            [(
                name,
                format!("---\ntitle: A\n{block}\navelor:\n  id: {id}\n---\n"),
            )]
        };
        for (name, files, code) in [
            ("contact", file("a.md", "contact: {}"), "wrong_kind"),
            (
                "mail",
                file("a.md", "document: {}\nemail: {}"),
                "wrong_kind",
            ),
            ("topic", file("a.md", "topic: {}"), "wrong_kind"),
        ] {
            let mut h = Harness::with_vault(&format!("duplicate-no-{name}"), &files);
            let before = h.files();
            let sent = h.call("duplicate_entity", json!({ "id": id, "title": "B" }));
            assert_eq!(reply(&sent)["err"]["code"], code, "{name}");
            assert_eq!(h.files(), before);
        }
        let (mut h, ids) = notes("duplicate-no-calendar", 1);
        let args = json!({ "id": ids[0], "title": "B", "calendar": ids[0] });
        let sent = h.call("duplicate_entity", args);
        assert_eq!(reply(&sent)["err"]["code"], "invalid_argument");
        let sent = h.call("duplicate_entity", json!({ "id": id, "title": "B" }));
        assert_eq!(reply(&sent)["err"]["code"], "not_found");
        assert_eq!(h.files().len(), 1);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_title_is_written_pushed_and_then_answered() {
        let (mut h, ids) = notes("set-title", 1);
        let sent = h.edit(ids[0], json!({ "title": "Renamed" }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let entity = &sent[0]["data"];
        assert_eq!(entity["id"], ids[0].to_string());
        assert_eq!(
            (&entity["title"], &entity["kind"]),
            (&json!("Renamed"), &json!("document"))
        );
        assert_eq!(sent[1]["ok"], json!({ "changed": [ids[0]], "skipped": [] }));
        let text = fs::read_to_string(h.vault().join("Notes/n0.md")).unwrap();
        assert!(text.contains("title: Renamed"), "{text}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_title_is_undone_and_redone() {
        let (mut h, ids) = notes("undo-title", 1);
        undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [ids[0]], "change": { "title": "Renamed" } }),
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_thread_and_its_members_are_pushed_before_the_answer() {
        let (mut h, ids) = notes("create-thread", 2);
        let sent = h.call("create_thread", json!({ "title": "Trip", "members": ids }));
        assert_eq!(shape(&sent), ["entity", "entity", "entity", "reply"]);
        assert_eq!(sent[0]["data"]["kind"], "thread");
        assert_eq!(sent[3]["ok"]["id"], sent[0]["data"]["id"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_thread_made_or_dissolved_is_undone() {
        let (mut h, ids) = notes("undo-thread", 2);
        let sent = undoes(
            &mut h,
            "create_thread",
            json!({ "title": "Trip", "members": ids }),
        );
        let thread = sent[0]["data"]["id"].as_str().unwrap().to_string();
        let sent = h.call("undo", json!({}));
        assert_eq!(
            shape(&sent),
            ["entity", "entity", "entity_deleted", "notice", "reply"],
            "the members left it, the thread went to the trash"
        );
        h.call("redo", json!({}));

        // Leaving dissolves it; the undo brings it back from the trash.
        let args = json!({ "id": ids[0], "thread": thread });
        let sent = undoes(&mut h, "leave_thread", args);
        assert!(shape(&sent).contains(&"entity_deleted"), "{sent:?}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn deleting_a_member_pushes_the_dissolved_thread_too() {
        let (mut h, ids) = notes("delete", 2);
        let sent = h.call("create_thread", json!({ "title": "Trip", "members": ids }));
        let thread = sent[0]["data"]["id"].as_str().unwrap().to_string();

        let sent = h.call("delete_entity", json!({ "id": ids[0] }));
        assert_eq!(
            shape(&sent),
            ["entity", "entity_deleted", "entity_deleted", "reply"]
        );
        assert_eq!(sent[0]["data"]["id"], ids[1].to_string(), "the member left");
        let mut deleted = [&sent[1]["data"]["id"], &sent[2]["data"]["id"]].map(|v| v.to_string());
        deleted.sort();
        let mut expected = [json!(thread), json!(ids[0])].map(|v| v.to_string());
        expected.sort();
        assert_eq!(deleted, expected);
        assert_eq!(sent[3], json!({ "re": 1, "ok": {} }));
        assert!(trashed(&h.vault(), "Notes/n0.md"));

        // The undo brings back the member, its thread and the other member's
        // place in it.
        h.call("undo", json!({}));
        h.call("redo", json!({}));
        let sent = h.call("undo", json!({}));
        let back = shape(&sent).iter().filter(|e| **e == "entity").count();
        assert_eq!(back, 3, "{sent:?}");
        assert!(!trashed(&h.vault(), "Notes/n0.md"));
        let thread_file = h
            .files()
            .into_keys()
            .filter(|p| p.extension().is_some_and(|e| e == "yaml"));
        assert_eq!(thread_file.count(), 1, "the thread back");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_changed_outside_is_answered_with_the_conflict() {
        let (mut h, ids) = notes("conflict", 1);
        let path = h.vault().join("Notes/n0.md");
        let theirs = format!(
            "---\ntitle: Theirs, longer\ndocument: {{}}\navelor:\n  id: {}\n---\nBody\n",
            ids[0]
        );
        fs::write(&path, &theirs).unwrap();

        let sent = h.edit(ids[0], json!({ "title": "Ours" }));
        assert_eq!(shape(&sent), ["reply"], "nothing written, nothing pushed");
        let skipped = &sent[0]["ok"]["skipped"][0];
        assert_eq!(
            (&skipped["id"], &skipped["reason"]),
            (&json!(ids[0]), &json!("changed_outside"))
        );
        assert!(!skipped["changed"].as_str().unwrap().is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_failed_edit_is_answered_in_the_hosts_words() {
        let (mut h, _) = notes("failed", 1);
        let sent = h.call("delete_entity", json!({ "id": Id::generate() }));
        assert_eq!(shape(&sent), ["reply"]);
        assert_eq!(sent[0]["err"]["code"], "not_found");
        assert_eq!(
            shown(&sent[0]["err"]["text"]),
            "Could not save the change: it is no longer in the vault."
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_topic_is_undone_and_made_again() {
        let (mut h, _) = notes("undo-new-topic", 1);
        let sent = undoes(&mut h, "create_topic", json!({ "title": "Move" }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let topic = sent[1]["ok"]["id"].as_str().unwrap().to_string();

        let sent = h.call("undo", json!({}));
        assert_eq!(shape(&sent), ["entity_deleted", "notice", "reply"]);
        assert_eq!(sent[0]["data"]["id"], topic);
        let sent = h.call("redo", json!({}));
        assert_eq!(shape(&sent), ["entity", "notice", "reply"]);
        assert_eq!(sent[0]["data"]["id"], topic);
        assert_eq!(shown(&sent[1]["data"]["text"]), "Redone: Created Move");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topics_file_is_named_after_it() {
        let (mut h, _) = notes("topic-named", 1);
        let sent = h.call("create_topic", json!({ "title": "New topic" }));
        assert!(
            sent[0]["data"]["path"]
                .as_str()
                .unwrap()
                .contains(".new-topic.")
        );
        let topic = sent[1]["ok"]["id"].as_str().unwrap().to_string();
        let sent = undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [topic], "change": { "title": "Move" } }),
        );
        let path = sent[0]["data"]["path"].as_str().unwrap();
        let files = h.files();
        assert!(path.contains(".move.") && files.keys().any(|f| f.to_string_lossy() == path));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_task_is_pushed_before_the_answer() {
        let (mut h, ids) = notes("create-entity", 1);
        let sent = h.call(
            "create_entity",
            json!({
                "roles": { "task": { "status": "todo", "due": "2026-10-09" } },
                "title": "Call the landlord",
                "labels": ["home"],
                "linked_to": ids[0],
            }),
        );
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let entity = &sent[0]["data"];
        assert_eq!(entity["kind"], "task");
        assert_eq!(entity["source"], json!({ "created": {} }));
        assert_eq!(entity["linked_to"], json!([ids[0]]));
        assert_eq!(entity["task"]["status"], "todo");
        assert!(
            entity["path"].as_str().unwrap().starts_with("Tasks"),
            "{entity}"
        );
        assert_eq!(sent[1]["ok"]["id"], entity["id"]);

        let args = json!({ "roles": { "task": { "status": "todo" } }, "title": "Pay the rent" });
        undoes(&mut h, "create_entity", args);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn subtasks_are_one_level_deep_and_deleted_with_their_task() {
        let (mut h, ids) = notes("subtasks", 1);
        let make = |h: &mut Harness, title: &str, task: Value, linked: Option<&str>| {
            let mut args = json!({ "roles": { "task": task }, "title": title });
            if let Some(to) = linked {
                args["linked_to"] = json!(to);
            }
            let sent = h.call("create_entity", args);
            let reply = reply(&sent).clone();
            let id = reply["ok"]["id"].as_str().map(str::to_string);
            id.ok_or(reply["err"]["code"].clone())
        };
        let parent = make(&mut h, "Move", json!({}), None).unwrap();
        let under = |id: &str| json!({ "subtask-of": id });
        let first = make(&mut h, "Boxes", under(&parent), None).unwrap();
        make(&mut h, "Van", under(&parent), None).unwrap();
        let linked = make(&mut h, "Keys", json!({}), Some(&parent)).unwrap();
        for not_a_parent in [
            first.as_str(),
            &ids[0].to_string(),
            &Id::generate().to_string(),
        ] {
            let refused = make(&mut h, "Tape", under(not_a_parent), None);
            assert_eq!(refused, Err(json!("invalid_argument")));
        }
        let change = json!({ "fields": { "task.subtask-of": null } });
        let sent = h.call("edit_entities", json!({ "ids": [first], "change": change }));
        assert_eq!(reply(&sent)["ok"]["changed"], json!([]), "{sent:?}");

        let sent = undoes(&mut h, "delete_entity", json!({ "id": parent }));
        let gone = sent.iter().filter(|m| m["ev"] == "entity_deleted");
        assert_eq!(gone.count(), 3, "{sent:?}");
        let linked = Id::parse(&linked).unwrap();
        assert!(h.app.vault.index().entry(&linked).is_some());
        let sent = h.call("undo", json!({}));
        let said = sent.iter().find(|m| m["ev"] == "notice").unwrap();
        assert_eq!(
            shown(&said["data"]["text"]),
            "Undone: Deleted Move and its 2 subtasks"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_entity_of_another_type_is_refused() {
        let (mut h, _) = notes("create-refused", 1);
        let args = json!({ "roles": { "topic": {} }, "title": "Move" });
        let sent = h.call("create_entity", args);
        assert_eq!(shape(&sent), ["reply"]);
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topic_is_made_and_set_with_its_blueprint() {
        let (mut h, ids) = notes("blueprint", 1);
        let block = json!({ "blueprint": "travel", "checks": ["budget"], "labels": ["travel"] });
        let sent = h.call("create_topic", json!({ "title": "Trip", "topic": block }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["topic"], block);
        let topic = sent[1]["ok"]["id"].clone();

        let facts = json!({ "home": "Springfield", "budget": 6000 });
        let sketch = json!({
            "window": { "from": "2028-08-01", "to": "2028-08-31" }, "nights": 5,
            "stops": [{ "place": "Hamburg", "nights": "~6", "by": ["car", "ferry"] }],
        });
        let changed =
            json!({ "blueprint": "travel", "facts": facts, "sketch": sketch, "phase": "kept" });
        let sent = undoes(
            &mut h,
            "set_topic",
            json!({ "id": topic, "topic": changed }),
        );
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["topic"], changed);
        assert_eq!(sent[1]["ok"]["id"], topic);

        let sent = h.call("set_topic", json!({ "id": ids[0], "topic": {} }));
        assert_eq!(sent[0]["err"]["code"], "not_found");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topic_is_joined_and_left() {
        let (mut h, ids) = notes("join-topic", 1);
        let sent = h.call("create_topic", json!({ "title": "Move" }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["kind"], "topic");
        let topic = sent[1]["ok"]["id"].clone();

        let sent = h.edit(ids[0], json!({ "topic": { "join": topic } }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["topics"], json!([topic]));
        assert_eq!(sent[1]["ok"]["changed"], json!([ids[0]]));

        for change in ["leave", "join"] {
            let change = json!({ "topic": { change: topic } });
            let args = json!({ "ids": [ids[0]], "change": change });
            undoes(&mut h, "edit_entities", args);
        }
        for other in [ids[0], Id::generate()] {
            let sent = h.edit(ids[0], json!({ "topic": { "join": other } }));
            assert_eq!(shape(&sent), ["reply"], "not a topic of the vault");
            assert_eq!(sent[0]["ok"]["skipped"][0]["reason"], "invalid_argument");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn archiving_pushes_the_topic_before_the_answer() {
        let (mut h, _) = notes("archive", 1);
        let sent = h.call("create_topic", json!({ "title": "Move" }));
        assert_eq!(sent[0]["data"]["archived"], false);
        let topic = sent[1]["ok"]["id"].clone();

        let sent = h.edit(&topic, json!({ "archived": true }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["archived"], true);
        assert_eq!(sent[1]["ok"]["changed"], json!([topic]));

        undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [topic], "change": { "archived": false } }),
        );
        let sent = undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [topic], "change": { "ended": { "on": "2026-10-10", "as": "done" } } }),
        );
        let ended = json!({ "on": "2026-10-10", "as": "done" });
        assert_eq!(sent[0]["data"]["topic"]["ended"], ended);
        assert_eq!(sent[0]["data"]["archived"], true);
        undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [topic], "change": { "ended": null } }),
        );
        undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [topic], "change": { "starred": true } }),
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn deleting_a_topic_pushes_its_members_then_the_topic() {
        let (mut h, ids) = notes("delete-topic", 2);
        let sent = h.call("create_topic", json!({ "title": "Move" }));
        let topic = sent[1]["ok"]["id"].clone();
        for id in &ids {
            h.edit(id, json!({ "topic": { "join": topic } }));
        }

        let sent = h.call("delete_entity", json!({ "id": topic }));
        assert_eq!(
            shape(&sent),
            ["entity", "entity", "entity_deleted", "reply"]
        );
        assert_eq!(sent[0]["data"]["topics"], json!([]));
        assert_eq!(sent[1]["data"]["topics"], json!([]));
        assert_eq!(sent[2]["data"]["id"], topic);
        assert_eq!(sent[3], json!({ "re": 1, "ok": {} }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn labels_are_set_on_the_entity_and_pushed_before_the_answer() {
        let (mut h, ids) = notes("set-labels", 1);
        let sent = h.edit(ids[0], json!({ "labels": ["bill", " paid "] }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["labels"], json!(["bill", "paid"]));
        assert_eq!(sent[0]["data"]["writable"], true);
        assert_eq!(sent[1]["ok"], json!({ "changed": [ids[0]], "skipped": [] }));
        let text = fs::read_to_string(h.vault().join("Notes/n0.md")).unwrap();
        assert!(text.contains("- bill") && text.contains("- paid"), "{text}");

        undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [ids[0]], "change": { "labels": ["tax"] } }),
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_link_is_written_pushed_and_removed() {
        let (mut h, ids) = notes("set-link", 2);
        let sent = h.edit(ids[0], json!({ "link": { "add": ids[1] } }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["linked_to"], json!([ids[1]]));
        assert_eq!(sent[1]["ok"], json!({ "changed": [ids[0]], "skipped": [] }));
        let text = fs::read_to_string(h.vault().join("Notes/n0.md")).unwrap();
        assert!(text.contains(&format!("linked-to: {}", ids[1])), "{text}");

        let sent = h.edit(ids[0], json!({ "link": { "remove": ids[1] } }));
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["linked_to"], json!([]));
        let text = fs::read_to_string(h.vault().join("Notes/n0.md")).unwrap();
        assert!(!text.contains("linked-to"), "{text}");

        undoes(
            &mut h,
            "edit_entities",
            json!({ "ids": [ids[0]], "change": { "link": { "add": ids[1] } } }),
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_link_to_itself_or_outside_the_vault_is_refused() {
        let (mut h, ids) = notes("set-link-refused", 1);
        for to in [ids[0], Id::generate()] {
            let sent = h.edit(ids[0], json!({ "link": { "add": to } }));
            assert_eq!(shape(&sent), ["reply"], "nothing written, nothing pushed");
            assert_eq!(sent[0]["ok"]["skipped"][0]["reason"], "invalid_argument");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_edits_step_says_what_was_done_to_one_entity_or_how_many_changed() {
        let (mut h, ids) = notes("edit-steps", 2);
        let sent = h.call("create_topic", json!({ "title": "Move" }));
        let topic = sent[1]["ok"]["id"].clone();
        let steps = [
            (json!({ "title": "Lease" }), "Renamed Note 0"),
            (json!({ "title": "" }), "Renamed Lease"),
            (json!({ "title": "Note 0" }), "Renamed Note 0"),
            (json!({ "starred": true }), "Starred Note 0"),
            (json!({ "starred": false }), "Unstarred Note 0"),
            (json!({ "archived": true }), "Archived Note 0"),
            (json!({ "archived": false }), "Unarchived Note 0"),
            (json!({ "labels": ["a"] }), "Changed the labels of Note 0"),
            (
                json!({ "link": { "add": ids[1] } }),
                "Changed the link of Note 0",
            ),
            (
                json!({ "topic": { "join": topic } }),
                "Added Note 0 to Move",
            ),
            (
                json!({ "topic": { "leave": topic } }),
                "Took Note 0 out of Move",
            ),
            (json!({ "type": "bill" }), "Changed Note 0"),
        ];
        let undone = |h: &mut Harness| {
            let sent = h.call("undo", json!({}));
            let said = sent.iter().find(|m| m["ev"] == "notice").unwrap();
            shown(&said["data"]["text"])
        };
        for (change, step) in steps {
            h.edit(ids[0], change.clone());
            assert_eq!(undone(&mut h), format!("Undone: {step}"), "{change}");
            h.call("redo", json!({}));
        }

        let args = json!({ "ids": ids, "change": { "starred": true } });
        let sent = h.call("edit_entities", args);
        assert_eq!(shape(&sent), ["entity", "entity", "reply"]);
        assert_eq!(undone(&mut h), "Undone: Changed 2 items");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_transactions_link_is_written_pushed_and_removed() {
        let (statement, transaction, note) = (Id::generate(), Id::generate(), Id::generate());
        let files = [
            (
                "Accounts/s.txs.yaml".to_string(),
                format!(
                    "title: Statement
statement:
  transactions:
  - id: {transaction}
    title: Rent
    amount: -1150.0
avelor:
  id: {statement}
"
                ),
            ),
            (
                "Notes/n.md".to_string(),
                format!(
                    "---
title: Lease
document: {{}}
avelor:
  id: {note}
---
Body
"
                ),
            ),
        ];
        let mut h = crate::testing::Harness::with_vault("set-transaction-link", &files);
        let args = json!({ "id": statement, "transaction": transaction, "link": { "add": note } });
        let sent = undoes(&mut h, "set_transaction_link", args);
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let items = &sent[0]["data"]["statement"]["transactions"];
        assert_eq!(items[0]["linked-to"], note.to_string());
        assert_eq!(sent[1], json!({ "re": 1, "ok": { "id": statement } }));
        let path = h.vault().join("Accounts/s.txs.yaml");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("linked-to: {note}")), "{text}");

        let args =
            json!({ "id": statement, "transaction": transaction, "link": { "remove": note } });
        let sent = h.call("set_transaction_link", args);
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert!(!fs::read_to_string(&path).unwrap().contains("linked-to"));

        for (id, item, to) in [
            (statement, Id::generate(), note),
            (note, transaction, statement),
            (statement, transaction, statement),
            (statement, transaction, Id::generate()),
        ] {
            let args = json!({ "id": id, "transaction": item, "link": { "add": to } });
            let sent = h.call("set_transaction_link", args);
            assert_eq!(shape(&sent), ["reply"], "nothing written, nothing pushed");
            assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn reloading_pushes_the_file_as_it_is_now() {
        let (mut h, ids) = notes("reload", 2);
        let path = h.vault().join("Notes/n0.md");
        let theirs = format!(
            "---\ntitle: Theirs\ndocument: {{}}\navelor:\n  id: {}\n---\nTheirs\n",
            ids[0]
        );
        fs::write(&path, theirs).unwrap();

        let sent = h.call("reload_entity", json!({ "id": ids[0] }));
        assert_eq!(shape(&sent), ["entity", "content", "reply"]);
        assert_eq!(sent[0]["data"]["title"], "Theirs");
        assert_eq!(sent[1]["data"]["source"], "Theirs\n");
        assert_eq!(sent[2], json!({ "re": 1, "ok": { "id": ids[0] } }));

        // A file that is gone leaves the vault.
        fs::remove_file(h.vault().join("Notes/n1.md")).unwrap();
        let sent = h.call("reload_entity", json!({ "id": ids[1] }));
        assert_eq!(shape(&sent), ["entity_deleted", "reply"]);
        assert_eq!(sent[0]["data"]["id"], ids[1].to_string());
        assert_eq!(sent[1], json!({ "re": 1, "ok": {} }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_edit_that_rewrites_a_body_pushes_the_content() {
        let (mut h, ids) = notes("content", 1);
        let id = ids[0];
        let edited = h
            .app
            .edit(|index, changes| index.set_content(&id, "New body\n".into(), changes));
        assert_eq!(edited.unwrap(), SaveOutcome::Saved);
        let sent = parse(&h.take());
        assert_eq!(shape(&sent), ["entity", "content"]);
        assert_eq!(sent[1]["data"]["id"], id.to_string());
        assert_eq!(sent[1]["data"]["source"], "New body\n");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_edit_that_fails_part_way_still_pushes_what_it_wrote() {
        let (mut h, ids) = notes("part-way", 2);
        let edited = h.app.edit(|index, changes| {
            let written = index.set_title(&ids[0], "Written".into(), changes)?;
            assert_eq!(written, SaveOutcome::Saved);
            index.set_title(&Id::generate(), "Unknown".into(), changes)
        });
        assert!(matches!(edited, Err(Error::NotFound)));
        let sent = parse(&h.take());
        assert_eq!(shape(&sent), ["entity"]);
        assert_eq!(sent[0]["data"]["id"], ids[0].to_string());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_records_own_fields_are_edited_by_path_and_reach_the_page() {
        const RECORD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b60";
        let record =
            format!("title: Insurance\nrecord: {{}}\npolicy: SH-1\navelor:\n  id: {RECORD}\n");
        let mut h = Harness::with_vault("edit-fields", &[("Records/i.rec.yaml", record)]);
        let change = json!({ "fields": { "policy": "SH-2", "insurer": "Steady Hands", "classification": "masked" } });
        let sent = h.call(
            "edit_entities",
            json!({ "ids": [RECORD], "change": change }),
        );
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let entity = &sent[0]["data"];
        assert_eq!(
            (
                &entity["fields"]["policy"],
                &entity["fields"]["insurer"],
                &entity["classification"]
            ),
            (&json!("SH-2"), &json!("Steady Hands"), &json!("masked"))
        );
        let text = fs::read_to_string(h.vault().join("Records/i.rec.yaml")).unwrap();
        assert!(
            text.contains("classification: masked") && text.contains("policy: SH-2"),
            "{text}"
        );

        let title = json!({ "fields": { "title": "Other" } });
        let sent = h.call("edit_entities", json!({ "ids": [RECORD], "change": title }));
        assert_eq!(
            sent[0]["ok"]["skipped"],
            json!([{ "id": RECORD, "reason": "invalid_argument" }])
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_documents_sender_gives_it_a_message_block() {
        const LETTER: &str = "01a0e1cc-a24c-7490-82fe-e75669985b61";
        let letter =
            format!("---\ntitle: City Hall\ndocument: {{}}\navelor:\n  id: {LETTER}\n---\nText\n");
        let path = "Documents/l.doc.md";
        let mut h = Harness::with_vault("edit-letter", &[(path, letter)]);
        let change = json!({ "fields": { "message.sender": "City Hall" } });
        let sent = h.call(
            "edit_entities",
            json!({ "ids": [LETTER], "change": change }),
        );
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["message"]["sender"], "City Hall");
        let text = fs::read_to_string(h.vault().join(path)).unwrap();
        assert!(text.contains("message:\n  sender: City Hall"), "{text}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_marked_done_is_pushed_with_its_done_date_then_answered() {
        let (mut h, _) = notes("edit-done", 1);
        let task = new_task(&mut h, "Pay the bill");
        let done = json!({ "ids": [task], "change": { "task": { "status": "done" } } });

        let sent = h.call("edit_entities", done.clone());
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let entity = &sent[0]["data"];
        assert_eq!(entity["task"]["status"], "done");
        assert!(
            !entity["task"]["done"].as_str().unwrap().is_empty(),
            "{entity}"
        );
        assert_eq!(sent[1]["ok"], json!({ "changed": [task], "skipped": [] }));

        let sent = h.call("edit_entities", done);
        assert_eq!(shape(&sent), ["reply"], "done again writes nothing");
        assert_eq!(sent[0]["ok"], json!({ "changed": [], "skipped": [] }));

        let open = json!({ "ids": [task], "change": { "task": { "status": "todo" } } });
        undoes(&mut h, "edit_entities", open);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn several_entities_edited_are_one_step() {
        let (mut h, _) = notes("edit-several", 1);
        let tasks = [new_task(&mut h, "Pay the bill"), new_task(&mut h, "Call")];
        let done = json!({ "ids": tasks, "change": { "task": { "status": "done" } } });
        undoes(&mut h, "edit_entities", done.clone());
        let sent = h.call("undo", json!({}));
        let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
        assert_eq!(shown(&notice["data"]["text"]), "Undone: Changed 2 items");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_contacts_fields_are_written_by_their_paths() {
        let (mut h, _) = notes("edit-contact", 1);
        let new = json!({ "roles": { "contact": { "type": "person" } }, "title": "Ann" });
        let sent = h.call("create_entity", new);
        let id = reply(&sent)["ok"]["id"].as_str().unwrap().to_string();
        let mut edit = |fields: Value| {
            let sent = h.call(
                "edit_entities",
                json!({ "ids": [id], "change": { "fields": fields } }),
            );
            assert_eq!(reply(&sent)["ok"]["changed"], json!([id]), "{sent:?}");
            sent[0]["data"]["contact"].clone()
        };
        let emails = json!(["ann@example.com", "ann@work.example"]);
        let contact = edit(json!({ "contact.email": emails, "contact.type": "org" }));
        assert_eq!(contact["email"], emails);
        assert_eq!(contact["type"], "org");
        let contact = edit(json!({ "contact.birthday": "1990-05-01", "contact.iban": "DE00123" }));
        assert_eq!(
            (&contact["birthday"], &contact["iban"]),
            (&json!("1990-05-01"), &json!("DE00123"))
        );
        let contact = edit(json!({ "contact.email": null, "contact.circle": "close" }));
        assert!(contact.get("email").is_none(), "{contact}");
        assert_eq!(contact["circle"], "close");

        let phones = json!(["+1-555-0177", { "value": "+1-555-0178", "label": "work" }]);
        let contact = edit(json!({ "contact.phone": phones, "contact.org": "City Hall" }));
        assert_eq!(
            (&contact["phone"], &contact["org"]),
            (&phones, &json!("City Hall"))
        );

        let friends = json!({ "fields": { "contact.circle": "friends" } });
        let sent = h.call("edit_entities", json!({ "ids": [id], "change": friends }));
        assert_eq!(
            sent[0]["ok"]["skipped"],
            json!([{ "id": id, "reason": "invalid_argument" }])
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_lists_items_are_written_whole() {
        let (mut h, _) = notes("edit-list", 1);
        let new = json!({ "roles": { "list": { "items": ["Passport"] } }, "title": "Packing" });
        let sent = h.call("create_entity", new);
        let id = reply(&sent)["ok"]["id"].as_str().unwrap().to_string();
        let items = json!(["Passport", "Charger"]);
        let change = json!({ "fields": { "list.items": items } });
        let sent = h.call("edit_entities", json!({ "ids": [id], "change": change }));
        assert_eq!(sent[0]["data"]["list"]["items"], items);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_documents_date_is_set_by_its_card() {
        let (mut h, ids) = notes("edit-date", 1);
        let change = json!({ "date": "2026-09-30" });
        let sent = h.call(
            "edit_entities",
            json!({ "ids": [ids[0]], "change": change }),
        );
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["date"], "2026-09-30");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_tasks_due_date_and_assignee_are_set_and_removed() {
        let (mut h, _) = notes("edit-task", 1);
        let task = new_task(&mut h, "Call the landlord");
        let mut edit = |change| {
            let sent = h.call("edit_entities", json!({ "ids": [task], "change": change }));
            assert_eq!(shape(&sent), ["entity", "reply"]);
            sent[0]["data"]["task"].clone()
        };
        let due = edit(json!({ "task": { "due": "2026-10-20" } }));
        assert_eq!(due["due"], "2026-10-20");
        let assigned = edit(json!({ "task": { "assignee": " Jane Doe " } }));
        assert_eq!(assigned["assignee"], "Jane Doe");
        let cleared = edit(json!({ "task": { "due": null } }));
        assert_eq!(
            (&cleared["due"], &cleared["assignee"]),
            (&json!(null), &json!("Jane Doe"))
        );
        let unassigned = edit(json!({ "task": { "assignee": "" } }));
        assert_eq!(unassigned["assignee"], json!(null));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_change_an_entity_cannot_take_is_skipped_and_nothing_pushed() {
        let (mut h, _) = notes("edit-skipped", 1);
        let task = new_task(&mut h, "Pay the bill");
        let args = json!({ "ids": [task], "change": { "type": "bill" } });
        let sent = h.call("edit_entities", args);
        assert_eq!(shape(&sent), ["reply"]);
        let skipped = json!([{ "id": task, "reason": "invalid_argument" }]);
        assert_eq!(sent[0]["ok"], json!({ "changed": [], "skipped": skipped }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_entity_changed_outside_is_skipped_while_the_others_are_written() {
        let (mut h, ids) = notes("edit-conflict", 2);
        let path = h.vault().join("Notes/n0.md");
        let theirs = format!(
            "---\ntitle: Theirs, longer\ndocument: {{}}\navelor:\n  id: {}\n---\nBody\n",
            ids[0]
        );
        fs::write(&path, &theirs).unwrap();

        let args = json!({ "ids": ids, "change": { "type": "bill" } });
        let sent = h.call("edit_entities", args);
        assert_eq!(shape(&sent), ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["id"], ids[1].to_string());
        assert_eq!(sent[0]["data"]["type"], "bill");
        let answer = &sent[1]["ok"];
        assert_eq!(answer["changed"], json!([ids[1]]));
        let skipped = &answer["skipped"][0];
        assert_eq!(
            (&skipped["id"], &skipped["reason"]),
            (&json!(ids[0]), &json!("changed_outside"))
        );
        assert!(!skipped["changed"].as_str().unwrap().is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_empty_status_or_an_unknown_change_writes_nothing() {
        let (mut h, _) = notes("edit-invalid", 1);
        let task = new_task(&mut h, "Pay the bill");
        let sent = h.call(
            "edit_entities",
            json!({ "ids": [task], "change": { "task": { "status": " " } } }),
        );
        assert_eq!(shape(&sent), ["reply"]);
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");

        let sent = h.call(
            "edit_entities",
            json!({ "ids": [task], "change": { "color": "red" } }),
        );
        assert_eq!(shape(&sent), ["reply"]);
        assert!(sent[0]["err"].is_object(), "{}", sent[0]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_planned_flight_is_booked_and_a_recurring_event_moves_with_new_times() {
        let (mut h, _) = notes("edit-event", 1);
        let mut new_event = |event: serde_json::Value, title: &str| {
            let args = json!({ "roles": { "event": event }, "title": title });
            let sent = h.call("create_entity", args);
            sent[1]["ok"]["id"].as_str().unwrap().to_string()
        };
        let flight = new_event(
            json!({ "start": "2027-07-08", "status": "tentative" }),
            "HF 229",
        );
        let recurring = new_event(
            json!({ "start": "2026-10-05T08:00:00Z", "schedule": ["RRULE:FREQ=WEEKLY"] }),
            "Standup",
        );
        let times = json!({
            "start": "2027-07-08T23:05:00Z", "tz": "America/Chicago",
            "end": "2027-07-09T12:20:00Z", "end-tz": "Europe/Berlin",
        });
        let booked = json!({ "event": {
            "type": "journey", "by": "flight", "from": "ORD", "to": "HAM",
            "booking": "X7K2PL", "status": "confirmed",
        } });
        let sent = h.call(
            "edit_entities",
            json!({ "ids": [flight], "change": booked }),
        );
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let event = &sent[0]["data"]["event"];
        assert_eq!(
            (&event["by"], &event["booking"], &event["status"]),
            (&json!("flight"), &json!("X7K2PL"), &json!("confirmed"))
        );

        let args = json!({ "ids": [flight, recurring], "change": { "event": times } });
        let sent = h.call("edit_entities", args);
        assert_eq!(shape(&sent), ["entity", "entity", "reply"]);
        assert_eq!(sent[0]["data"]["event"]["end-tz"], "Europe/Berlin");
        assert_eq!(sent[0]["data"]["date"], "2027-07-08T23:05:00Z");
        assert_eq!(
            sent[1]["data"]["event"]["schedule"],
            json!(["RRULE:FREQ=WEEKLY"])
        );
        assert_eq!(
            sent[1]["data"]["date"], "2027-07-08T23:05:00Z",
            "the series moved"
        );
        assert_eq!(
            sent[2]["ok"],
            json!({ "changed": [flight, recurring], "skipped": [] })
        );

        let cancelled = json!({ "event": { "status": "cancelled" } });
        let sent = h.call(
            "edit_entities",
            json!({ "ids": [flight], "change": cancelled }),
        );
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
    }

    // ------------------------------------------------------------------------
    /// A new task in `h`'s vault, titled `title`, to do; its id.
    fn new_task(h: &mut crate::testing::Harness, title: &str) -> String {
        let args = json!({ "roles": { "task": { "status": "todo" } }, "title": title });
        let sent = h.call("create_entity", args);
        sent[1]["ok"]["id"].as_str().unwrap().to_string()
    }
}
