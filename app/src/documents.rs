//! A document's content in the page's editors (`saving.md`): loading
//! it, saving the editor's markdown, and looking at the files again when the
//! window is active. Typed commands (`api.md#documents`). A file changed
//! outside the app: `saving.md#conflicts`; one taken in pushes `entity` and
//! `content` before the answer. The documents in edit mode (`set_editing`):
//! `saving.md#edit-mode`. The app's version held while the dialog asks, and
//! kept as a conflict copy if no one is left to answer (`keep_held`):
//! `saving.md#held-saves`.

use std::collections::{HashMap, HashSet};

use av_utils::datetime::DateTime;
use av_utils::error::Error;
use av_utils::id::Id;
use av_utils::is_false;
use av_vault::vault::{Changes, OnConflict, Refresh, SaveOutcome};
use serde::Serialize;

use crate::app::App;
use crate::calendar::CalendarAutoSync;
use crate::edits::{self, Conflict, keep_conflict_copy};
use crate::protocol::Req;
use crate::tasks::TasksAutoSync;
use crate::texts::Text;
use crate::{attachments, auto_sync, new_entries};

// ----------------------------------------------------------------------------
/// The documents in the page's editors (`App::documents`).
#[derive(Default)]
pub struct DocumentState {
    /// The documents the page shows in edit mode (`set_editing`): more edits
    /// of them are coming, so leaving edit mode is the point to sync them.
    /// Cleared when a vault opens (the page loading opens it too).
    editing: HashSet<Id>,
    /// The app's version of each document whose file changed outside the
    /// app while the conflict dialog asks about it -- a refused save
    /// (`save_doc_content`), or the app's saved edits written over
    /// (`refresh`) -- until the dialog is answered: kept as conflict copies
    /// if no one is left to answer it (`keep_held`).
    held: HashMap<Id, String>,
}

impl DocumentState {
    // ------------------------------------------------------------------------
    /// Whether the page shows `id` in edit mode.
    pub fn is_editing(&self, id: &Id) -> bool {
        self.editing.contains(id)
    }

    // ------------------------------------------------------------------------
    pub fn editing(&self) -> impl Iterator<Item = &Id> {
        self.editing.iter()
    }

    // ------------------------------------------------------------------------
    /// The documents in edit mode and those the conflict dialog asks about:
    /// a change of their files is the page's to take in or to ask about.
    pub fn asked_or_editing(&self) -> Vec<Id> {
        self.editing
            .iter()
            .chain(self.held.keys())
            .copied()
            .collect()
    }

    // ------------------------------------------------------------------------
    /// Drop the app's version of `id` held for the conflict dialog: the file
    /// was read again (Use theirs, `structure::reload_entity`).
    pub fn release(&mut self, id: &Id) {
        self.held.remove(id);
    }

    // ------------------------------------------------------------------------
    /// The app's version of `id` held for the conflict dialog, if any.
    #[cfg(test)]
    pub fn held(&self, id: &Id) -> Option<&str> {
        self.held.get(id).map(String::as_str)
    }
}

// ----------------------------------------------------------------------------
/// The answer of `load_doc_content` and `save_doc_content`: the content as
/// the file holds it now -- its markdown `source` and the editor `html`
/// rendered from it, as in the `content` event -- or that the file is gone,
/// or the conflict to ask about.
#[derive(Default, Serialize)]
struct Content {
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<String>,
    /// The entity left the vault: its file is gone, or its `id` was changed
    /// by hand (it comes back as a new entity).
    #[serde(skip_serializing_if = "is_false")]
    gone: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<Conflict>,
}

impl Content {
    // ------------------------------------------------------------------------
    /// `id`'s content as it is now.
    fn of(app: &App, id: &Id) -> Self {
        let (source, html) = app.vault.content(id);
        Self {
            source: Some(source),
            html: Some(html),
            ..Default::default()
        }
    }
}

// ----------------------------------------------------------------------------
/// The answer of `check_files`.
#[derive(Serialize)]
struct Checked {
    /// The entities taken in or gone; the page rebuilds its panel if any.
    taken_in: usize,
    /// The files changed outside the app after it saved its own edits.
    conflicts: Vec<Conflict>,
}

// ----------------------------------------------------------------------------
/// `load_doc_content`: `id`'s content, once its file was looked at -- the
/// content as it is then, `gone`, or with the `conflict` over it (the app's
/// version is shown, so Use ours can write it back).
pub fn load_doc_content(app: &mut App, req: Req, id: Id) {
    let refreshed = refresh(app, &id);
    if app.vault.index().entry(&id).is_none() {
        return req.ok(Content {
            gone: true,
            ..Default::default()
        });
    }
    let mut content = Content::of(app, &id);
    if refreshed == Some(Refresh::Conflict) {
        content.conflict = Some(Conflict::of(app, id));
    }
    req.ok(content);
}

// ----------------------------------------------------------------------------
/// `save_doc_content`: save `markdown` (the page's serialization of the
/// editor's DOM, `saving.md#messages`) as `id`'s new content, answered with
/// what the file holds then (also when nothing changed: the page takes it as
/// the acknowledgment). A file changed outside the app is answered as a
/// conflict and not written, unless `on_conflict` is the dialog's Use ours. A
/// refused save is held until a save of the document goes through or it is
/// reloaded (`DocumentState::held`). A saved event or task may wait to be
/// pushed to Google (`App::changed`, which waits for the end of edit mode). A
/// failure is answered in the host's words. A step: the saves of one editing
/// session, the page's group, are one (`saving.md#undo`). The page is sent
/// the entity too when its text named it and does so differently now
/// (`vault.md#titles`), or is its first.
pub fn save_doc_content(
    app: &mut App,
    req: Req,
    id: Id,
    markdown: String,
    on_conflict: OnConflict,
) {
    if let Some((err, why)) = app.kept_by_google(&id, None) {
        return req.fail(err, why);
    }
    let told = told_by_text(app, &id);
    let mut changes = Changes::default();
    let saved = app
        .vault
        .save_content(&id, &markdown, on_conflict, &mut changes);
    let step = Text::new("undo.save_doc_content").arg("title", edits::named(app, &id));
    app.keep_step(&req, step, changes.files);
    match saved {
        Ok(SaveOutcome::Conflict(_)) => {
            log::info!("Not saving {id}: changed outside the app");
            let conflict = Conflict::of(app, id);
            app.documents.held.insert(id, markdown);
            req.ok(Content {
                conflict: Some(conflict),
                ..Default::default()
            });
        }
        Ok(SaveOutcome::Saved) => {
            app.documents.held.remove(&id);
            app.changed(&[id]);
            if told_by_text(app, &id) != told
                && let Some(entry) = app.vault.index().entry(&id)
            {
                app.post_entity(entry);
            }
            req.ok(Content::of(app, &id));
        }
        Ok(SaveOutcome::Unchanged) => {
            app.documents.held.remove(&id);
            req.ok(Content::of(app, &id));
        }
        Err(err) => {
            log::warn!("Could not save {id}: {err}");
            let text = match err {
                Error::NotFound => Text::new("save.document_gone"),
                _ => Text::new("save.document"),
            };
            req.fail(err, text);
        }
    }
}

// ----------------------------------------------------------------------------
/// What the page is told of `id` that its text decides: the title it is shown
/// with, and whether it is unread; `None` for an entity that is gone.
fn told_by_text(app: &App, id: &Id) -> Option<(String, bool)> {
    let doc = app.vault.index().get(id)?;
    Some((doc.shown_title().into_owned(), attachments::is_unread(doc)))
}

// ----------------------------------------------------------------------------
/// Keep the app's version of every document still in conflict
/// (`DocumentState::held`) as a conflict copy (`keep_conflict_copy`), when
/// no one is left to answer the dialog: the session ends
/// (`close::on_session_end`), another vault opens (`vaults::open_vault`).
pub(crate) fn keep_held(app: &mut App) {
    for (id, markdown) in std::mem::take(&mut app.documents.held) {
        match keep_conflict_copy(app, id, Some(markdown), |_| {}) {
            Ok(copy) => log::info!("Kept the edits of {id} held for a conflict as {copy}"),
            Err(e) => log::warn!("Could not keep the edits of {id} held for a conflict: {e}"),
        }
    }
}

// ----------------------------------------------------------------------------
/// A vault opens (`vaults::open_vault`): nothing is in edit mode until the page
/// says so.
pub(crate) fn vault_opened(app: &mut App) {
    app.documents.editing.clear();
}

// ----------------------------------------------------------------------------
/// `set_editing`: the documents the page shows in edit mode now, all of
/// them, sent after every change -- after the save that ends an edit, which
/// so arrives first. A new entity is among them until its card is left
/// (`new_entries`). A document that left edit mode is a sync point: an
/// event or task waiting to be pushed syncs its source (`App::changed`),
/// right away if it can.
pub fn set_editing(app: &mut App, req: Req, ids: Vec<Id>) {
    let editing: HashSet<Id> = ids.into_iter().collect();
    let ended: Vec<Id> = app
        .documents
        .editing
        .difference(&editing)
        .copied()
        .collect();
    app.documents.editing = editing;
    new_entries::left(app, &ended);
    if !ended.is_empty() {
        app.changed(&ended);
        auto_sync::tick::<CalendarAutoSync>(app, DateTime::now());
        auto_sync::tick::<TasksAutoSync>(app, DateTime::now());
    }
    req.ok(());
}

// ----------------------------------------------------------------------------
/// `check_files`: look at the files of `ids` -- the documents the page shows
/// without unsaved edits, once the window is active again -- and take in
/// what was changed outside the app, unless it replaced the app's own
/// edits: those are answered as conflicts (`saving.md#conflicts`).
pub fn check_files(app: &mut App, req: Req, ids: Vec<Id>) {
    let mut checked = Checked {
        taken_in: 0,
        conflicts: Vec::new(),
    };
    for id in ids {
        match refresh(app, &id) {
            Some(Refresh::TakenIn(_)) => checked.taken_in += 1,
            Some(Refresh::Conflict) => checked.conflicts.push(Conflict::of(app, id)),
            Some(Refresh::Unchanged) | None => {}
        }
    }
    req.ok(checked);
}

// ----------------------------------------------------------------------------
/// Refresh `id` (`Index::refresh`), logging what came of it and pushing
/// what was taken in (`App::edit`). A conflict -- the app's own
/// saved edits written over -- is left to the caller's answer; the app's
/// version, still the index's, is held for the dialog like a refused save
/// (`DocumentState::held`). `None` if the file couldn't be looked at, or
/// the vault doesn't hold `id`: the page asked before it heard that another
/// vault opened (the `vault` event), which is no failure to log.
fn refresh(app: &mut App, id: &Id) -> Option<Refresh> {
    let path = app.vault.index().entry(id)?.local().display().to_string();
    match app.edit(|index, changes| index.refresh(id, changes)) {
        Ok(Refresh::TakenIn(now)) => {
            log::info!("Took in {path}: changed outside the app");
            Some(Refresh::TakenIn(now))
        }
        Ok(Refresh::Conflict) => {
            log::info!("{path} was changed outside the app after the app saved it");
            let (ours, _) = app.vault.content(id);
            app.documents.held.insert(*id, ours);
            Some(Refresh::Conflict)
        }
        Ok(Refresh::Unchanged) => Some(Refresh::Unchanged),
        Err(err) => {
            log::warn!("Could not look at {path}: {err}");
            None
        }
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::fs;

    use av_utils::id::Id;
    use serde_json::json;

    use super::keep_conflict_copy;
    use crate::testing::{Harness, notes, parse, shape};

    // ------------------------------------------------------------------------
    /// The text of `Notes/n0.md` as changed by another program: longer, so
    /// its stamp differs within the same second too.
    fn theirs(id: Id) -> String {
        format!("---\ntitle: Note 0\ndocument: {{}}\navelor:\n  id: {id}\n---\nTheirs, longer\n")
    }

    // ------------------------------------------------------------------------
    #[test]
    fn loading_answers_with_the_content() {
        let (mut h, ids) = notes("load", 1);
        let sent = h.call("load_doc_content", json!({ "id": ids[0] }));
        assert_eq!(shape(&sent), ["reply"]);
        assert_eq!(sent[0]["ok"]["source"], "Body 0\n");
        assert!(sent[0]["ok"]["html"].as_str().unwrap().contains("Body 0"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn loading_takes_in_a_file_the_app_only_read() {
        let (mut h, ids) = notes("load-taken-in", 1);
        fs::write(h.vault().join("Notes/n0.md"), theirs(ids[0])).unwrap();
        let sent = h.call("load_doc_content", json!({ "id": ids[0] }));
        assert_eq!(shape(&sent), ["entity", "content", "reply"]);
        assert_eq!(sent[2]["ok"]["source"], "Theirs, longer\n");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn loading_a_removed_file_answers_gone() {
        let (mut h, ids) = notes("load-gone", 1);
        fs::remove_file(h.vault().join("Notes/n0.md")).unwrap();
        let sent = h.call("load_doc_content", json!({ "id": ids[0] }));
        assert_eq!(shape(&sent), ["entity_deleted", "reply"]);
        assert_eq!(sent[1]["ok"], json!({ "gone": true }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn saving_writes_and_answers_with_what_the_file_holds() {
        let (mut h, ids) = notes("save", 1);
        let args = json!({ "id": ids[0], "markdown": "Ours\n" });
        let sent = h.call("save_doc_content", args);
        assert_eq!(shape(&sent), ["reply"]);
        assert_eq!(sent[0]["ok"]["source"], "Ours\n");
        let text = fs::read_to_string(h.vault().join("Notes/n0.md")).unwrap();
        assert!(text.ends_with("---\nOurs\n"), "{text}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_save_that_names_the_document_anew_sends_it() {
        let id = Id::generate();
        let text = format!("---\ndocument: {{}}\navelor:\n  id: {id}\n---\nMilk\n");
        let mut h = Harness::with_vault("save-names", &[("Notes/a.md", text)]);
        let mut save = |markdown: &str| {
            let args = json!({ "id": id, "markdown": markdown });
            h.call("save_doc_content", args)
        };
        let sent = save("Bread\n\nMilk\n");
        assert_eq!(shape(&sent), ["entity", "reply"]);
        let meta = &sent[0]["data"];
        assert_eq!(
            (&meta["title"], &meta["titled"]),
            (&json!("Bread"), &json!(false))
        );
        assert_eq!(shape(&save("Bread\n\nEggs\n")), ["reply"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_save_over_a_changed_file_is_a_conflict_until_overwritten() {
        let (mut h, ids) = notes("save-conflict", 1);
        let path = h.vault().join("Notes/n0.md");
        fs::write(&path, theirs(ids[0])).unwrap();

        let args = json!({ "id": ids[0], "markdown": "Ours\n" });
        let sent = h.call("save_doc_content", args);
        assert_eq!(shape(&sent), ["reply"]);
        let ok = &sent[0]["ok"];
        assert_eq!(ok["conflict"]["id"], ids[0].to_string());
        assert!(ok.get("source").is_none(), "{ok}");
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs(ids[0]));

        let args = json!({ "id": ids[0], "markdown": "Ours\n", "overwrite": true });
        let sent = h.call("save_doc_content", args);
        assert_eq!(sent[0]["ok"]["source"], "Ours\n");
        assert!(fs::read_to_string(&path).unwrap().ends_with("---\nOurs\n"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_saves_of_one_editing_session_are_one_step() {
        let (mut h, ids) = notes("save-step", 1);
        let before = h.files();
        for (n, markdown) in ["One\n", "Two\n"].iter().enumerate() {
            let args = json!({ "id": ids[0], "markdown": markdown, "overwrite": false });
            let request =
                json!({ "id": n, "cmd": "save_doc_content", "args": args, "step": "edit:1" });
            h.send(&request.to_string());
        }
        let after = h.files();
        let sent = parse(&h.send(r#"{"id": 3, "cmd": "undo"}"#));
        assert_eq!(shape(&sent), ["entity", "content", "notice", "reply"]);
        assert_eq!(
            sent[1]["data"]["source"], "Body 0\n",
            "the editor gets the body back"
        );
        assert_eq!(h.files(), before);
        h.send(r#"{"id": 4, "cmd": "redo"}"#);
        assert_eq!(h.files(), after);

        // Another session is another step.
        let args = json!({ "id": ids[0], "markdown": "Three\n", "overwrite": false });
        let request = json!({ "id": 5, "cmd": "save_doc_content", "args": args, "step": "edit:2" });
        h.send(&request.to_string());
        h.send(r#"{"id": 6, "cmd": "undo"}"#);
        assert_eq!(h.files(), after);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_refused_save_is_held_until_the_conflict_is_answered() {
        let (mut h, ids) = notes("save-held", 1);
        let id = ids[0];
        // An edit of `markdown` over the file changed outside the app.
        let refuse = |h: &mut crate::testing::Harness, markdown: &str| {
            fs::write(h.vault().join("Notes/n0.md"), theirs(id)).unwrap();
            let sent = h.call(
                "save_doc_content",
                json!({ "id": id, "markdown": markdown }),
            );
            assert!(sent[0]["ok"]["conflict"].is_object(), "{sent:?}");
            assert_eq!(h.app.documents.held[&id], markdown);
        };

        refuse(&mut h, "Ours\n");
        let use_ours = json!({ "id": id, "markdown": "Ours\n", "overwrite": true });
        h.call("save_doc_content", use_ours);
        assert!(h.app.documents.held.is_empty(), "Use ours went through");

        refuse(&mut h, "Ours again\n");
        h.call("reload_entity", json!({ "id": id }));
        assert!(h.app.documents.held.is_empty(), "Use theirs");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_switch_keeps_a_held_save_as_a_conflict_copy() {
        let (mut h, ids) = notes("save-held-switch", 1);
        let old = h.vault();
        fs::write(old.join("Notes/n0.md"), theirs(ids[0])).unwrap();
        h.call(
            "save_doc_content",
            json!({ "id": ids[0], "markdown": "Ours\n" }),
        );

        let other = old.with_file_name("other");
        fs::create_dir_all(&other).unwrap();
        crate::vaults::switch_to(&mut h.app, other.clone());
        h.wait_indexed();
        assert!(h.app.documents.held.is_empty());
        let notes: Vec<String> = fs::read_dir(old.join("Notes"))
            .unwrap()
            .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes.contains(&theirs(ids[0])), "theirs stays");
        let copy = notes.iter().find(|n| **n != theirs(ids[0])).unwrap();
        assert!(
            copy.contains("conflict") && copy.ends_with("Ours\n"),
            "{copy}"
        );
        let _ = fs::remove_dir_all(&other);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_conflict_copy_says_what_its_entity_says_but_leaves_it_its_original() {
        let (id, to) = (Id::generate(), Id::generate());
        let text = format!(
            "---\ntitle: Lease\nlinked-to: {to}\ndocument:\n  type: contract\n\
             \x20 attached-to: {to}\n  original:\n    file: lease.pdf\nplate: HH-AB 12\nvia: scan\navelor:\n\
             \x20 id: {id}\n  starred: true\n  classification: sealed\n---\nText\n"
        );
        let mut h = Harness::with_vault("conflict-copy", &[("Documents/lease.md", text)]);
        let copy = keep_conflict_copy(&mut h.app, id, None, |_| {}).unwrap();
        let entry = h.app.vault.index().entry(&copy).unwrap();
        let kept = entry.doc().save().unwrap();
        for said in [
            "classification: sealed",
            &format!("linked-to: {to}"),
            "type: contract",
            "plate: HH-AB 12",
            "via: created",
            "- conflict",
            "\nText\n",
        ] {
            assert!(kept.contains(said), "{said}: {kept}");
        }
        for not_its_own in [
            "original",
            "attached-to",
            "starred",
            "scan:",
            &id.to_string(),
        ] {
            assert!(!kept.contains(not_its_own), "{not_its_own}: {kept}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn checking_takes_in_read_files_and_asks_about_saved_ones() {
        let (mut h, ids) = notes("check", 2);
        // n1 is saved by the app first, so a change over it is a conflict.
        let args = json!({ "id": ids[1], "markdown": "Ours\n" });
        h.call("save_doc_content", args);
        for (i, id) in ids.iter().enumerate() {
            let text = format!(
                "---\ntitle: Note {i}\ndocument: {{}}\navelor:\n  id: {id}\n---\nTheirs, longer\n"
            );
            fs::write(h.vault().join(format!("Notes/n{i}.md")), text).unwrap();
        }

        let sent = h.call("check_files", json!({ "ids": ids }));
        assert_eq!(shape(&sent), ["entity", "content", "reply"]);
        assert_eq!(sent[1]["data"]["id"], ids[0].to_string());
        let ok = &sent[2]["ok"];
        assert_eq!(ok["taken_in"], 1);
        assert_eq!(ok["conflicts"][0]["id"], ids[1].to_string());
        // The app's version waits for the dialog's answer.
        assert_eq!(h.app.documents.held.len(), 1);
        assert_eq!(h.app.documents.held[&ids[1]], "Ours\n");
    }
}
