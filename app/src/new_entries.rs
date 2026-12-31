//! The new entities whose card is open (`saving.md#new-entries`): New makes
//! an entity at once, without a title, and the page keeps it among those in
//! edit mode until its card is left (`documents::set_editing`). Left as it
//! was made, it is taken back as if New had never been picked.

use std::collections::HashSet;

use av_utils::id::Id;

use crate::app::App;

// ----------------------------------------------------------------------------
/// The new entities whose card wasn't left yet (`App::new_entries`).
#[derive(Default)]
pub struct NewEntries {
    open: HashSet<Id>,
}

impl NewEntries {
    // ------------------------------------------------------------------------
    /// Whether `id` is new and its card open: no sync sends it yet.
    pub fn is_open(&self, id: &Id) -> bool {
        self.open.contains(id)
    }

    // ------------------------------------------------------------------------
    pub fn opened(&mut self, id: Id) {
        self.open.insert(id);
    }

    // ------------------------------------------------------------------------
    /// `id` wasn't made after all.
    pub fn refused(&mut self, id: &Id) {
        self.open.remove(id);
    }
}

// ----------------------------------------------------------------------------
/// The cards of `ids` were left.
pub(crate) fn left(app: &mut App, ids: &[Id]) {
    for id in ids {
        if app.new_entries.open.remove(id) {
            finish(app, id);
        }
    }
}

// ----------------------------------------------------------------------------
/// No card counts as open any more, without the page saying so: the session
/// ends (`close::on_session_end`), another vault opens (`vaults::open_vault`),
/// or the user syncs a calendar or a task list now (`calendar_sync`,
/// `task_list_sync`).
pub(crate) fn leave_all(app: &mut App) {
    let open: Vec<Id> = app.new_entries.open.iter().copied().collect();
    left(app, &open);
}

// ----------------------------------------------------------------------------
/// Take `id` back if it is as it was made. A failure is logged only: the
/// entity stays as it is.
fn finish(app: &mut App, id: &Id) {
    let Some(made) = app.vault.history.making(id).cloned() else {
        return;
    };
    match app.edit(|index, changes| index.take_back(&made, changes)) {
        Ok(true) => {
            log::info!("New entity {id}: left as it was made, taken back");
            app.vault.history.forget(id);
        }
        Ok(false) => {}
        Err(err) => log::warn!("New entity {id}: not taken back: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use av_utils::id::Id;
    use serde_json::{Value, json};

    use crate::testing::{Harness, notes, shape, shown};

    // ------------------------------------------------------------------------
    /// Make an entity without a title of `roles`, with `more` of
    /// `create_entity`'s args, and open its card; its id.
    fn opened(h: &mut Harness, roles: Value, more: Value) -> String {
        let mut args = json!({ "roles": roles, "title": "" });
        let more = more.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(more);
        let sent = h.call("create_entity", args);
        assert_eq!(shape(&sent), ["entity", "reply"], "{sent:?}");
        let id = sent[1]["ok"]["id"].as_str().unwrap().to_string();
        assert!(h.call("set_editing", json!({ "ids": [id] }))[0]["ok"].is_null());
        id
    }

    // ------------------------------------------------------------------------
    fn leave(h: &mut Harness) -> Vec<Value> {
        h.call("set_editing", json!({ "ids": [] }))
    }

    // ------------------------------------------------------------------------
    /// The vault's files but the `n` notes it started with.
    fn made(h: &Harness) -> Vec<PathBuf> {
        let files = h.files().into_keys();
        files.filter(|path| !path.starts_with("Notes")).collect()
    }

    // ------------------------------------------------------------------------
    fn trash(h: &Harness) -> bool {
        h.vault().join(".trash").exists()
    }

    const NOTE: fn() -> Value = || json!({ "document": { "type": "note" } });

    // ------------------------------------------------------------------------
    #[test]
    fn one_left_untouched_is_taken_back_with_its_step() {
        let (mut h, ids) = notes("new-untouched", 1);
        h.edit(ids[0], json!({ "title": "Renamed" }));
        for roles in [
            NOTE(),
            json!({ "task": { "status": "todo" } }),
            json!({ "event": { "start": "2026-10-06T08:00:00Z", "tz": "Europe/Berlin" } }),
            json!({ "list": { "items": [] } }),
        ] {
            let id = opened(&mut h, roles, json!({ "linked_to": ids[0] }));
            assert_eq!(made(&h).len(), 1);
            let sent = leave(&mut h);
            assert_eq!(shape(&sent), ["entity_deleted", "reply"]);
            assert_eq!(sent[0]["data"]["id"], *id);
            assert!(made(&h).is_empty() && !trash(&h), "gone for good");
        }
        let sent = h.call("undo", json!({}));
        let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
        assert_eq!(shown(&notice["data"]["text"]), "Undone: Renamed Note 0");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn one_typed_into_and_emptied_again_is_taken_back_too() {
        let (mut h, _) = notes("new-emptied", 1);
        let id = opened(&mut h, NOTE(), json!({}));
        h.edit(&id, json!({ "title": "Shopping" }));
        h.edit(&id, json!({ "title": "" }));
        for markdown in ["Milk\n", ""] {
            let save = json!({ "id": id, "markdown": markdown, "overwrite": false });
            h.call("save_doc_content", save);
        }
        assert_eq!(shape(&leave(&mut h)), ["entity_deleted", "reply"]);
        assert!(made(&h).is_empty());
        let sent = h.call("undo", json!({}));
        let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
        assert_eq!(shown(&notice["data"]["text"]), "Nothing to undo");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn one_titled_is_named_after_its_title_at_once() {
        let (mut h, _) = notes("new-titled", 1);
        let id = opened(&mut h, NOTE(), json!({ "date": "2026-10-06" }));
        let untitled = made(&h).remove(0);
        assert!(untitled.to_string_lossy().contains(".untitled."));
        let sent = h.edit(id, json!({ "title": "Shopping list" }));
        let named = made(&h);
        assert_eq!(named.len(), 1);
        let name = named[0].file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("20261006T0000.shopping-list."), "{name}");
        assert_eq!(sent[0]["data"]["path"], *named[0].to_string_lossy());
        assert_eq!(shape(&leave(&mut h)), ["reply"], "left, it stays");
        assert_eq!(made(&h), named);

        // Undone it goes back to its first name, done again to this one.
        h.call("undo", json!({}));
        assert_eq!(made(&h), [untitled.as_path()]);
        h.call("undo", json!({}));
        assert!(made(&h).is_empty() && trash(&h));
        h.call("redo", json!({}));
        assert_eq!(made(&h), [untitled.as_path()]);
        h.call("redo", json!({}));
        assert_eq!(made(&h), named);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn one_that_came_with_something_stays() {
        let (mut h, _) = notes("new-prefilled", 1);
        let stay = json!({ "event": { "start": "2026-10-06", "end": "2026-10-07", "type": "stay", "place": "Bergen" } });
        opened(&mut h, stay, json!({}));
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        let task = json!({ "task": { "status": "todo" } });
        opened(&mut h, task, json!({ "content": "Call them back" }));
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        assert_eq!(made(&h).len(), 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn one_something_links_to_stays() {
        let (mut h, ids) = notes("new-linked", 1);
        let id = opened(&mut h, NOTE(), json!({}));
        h.edit(ids[0], json!({ "link": { "add": id } }));
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        assert_eq!(made(&h).len(), 1);

        // An attachment that names it keeps it too.
        let id = opened(&mut h, NOTE(), json!({}));
        let roles = json!({ "document": { "attached-to": id } });
        h.call("create_entity", json!({ "roles": roles, "title": "Bill" }));
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        assert_eq!(made(&h).len(), 3);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn one_changed_outside_stays() {
        let (mut h, _) = notes("new-outside", 1);
        let id = opened(&mut h, NOTE(), json!({}));
        let path = h.vault().join(&made(&h)[0]);
        let theirs = format!("---\ndocument: {{}}\navelor:\n  id: {id}\n---\nTheirs\n");
        std::fs::write(&path, &theirs).unwrap();
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn one_whose_making_is_undone_stays_in_the_trash() {
        let (mut h, _) = notes("new-undone", 1);
        opened(&mut h, NOTE(), json!({}));
        let sent = h.call("undo", json!({}));
        let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
        assert_eq!(shown(&notice["data"]["text"]), "Undone: Created Untitled");
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        assert!(trash(&h));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn another_editors_end_leaves_no_card_the_page_hasnt_shown() {
        let (mut h, ids) = notes("new-not-shown", 1);
        h.call("set_editing", json!({ "ids": [ids[0]] }));
        h.call("create_entity", json!({ "roles": NOTE(), "title": "" }));
        assert_eq!(shape(&leave(&mut h)), ["reply"]);
        assert_eq!(made(&h).len(), 1);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_sessions_end_and_another_vault_leave_its_card() {
        let (mut h, _) = notes("new-session-end", 1);
        opened(&mut h, NOTE(), json!({}));
        crate::close::on_session_end(&mut h.app);
        h.take();
        assert!(made(&h).is_empty());

        let id = opened(&mut h, NOTE(), json!({}));
        opened(&mut h, NOTE(), json!({}));
        assert_eq!(made(&h).len(), 1, "the first one's card was left");
        let id = Id::parse(&id).unwrap();
        assert!(!h.app.new_entries.is_open(&id));
        let root = h.vault();
        crate::vaults::switch_to(&mut h.app, root);
        h.wait_indexed();
        assert!(made(&h).is_empty());
    }
}
