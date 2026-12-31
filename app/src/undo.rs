//! Undo and redo (`saving.md#undo`): each edit the user makes through a
//! command is a step, the files it wrote as `Changes` recorded them;
//! `undo` takes the last step back, `redo` does it again, each an edit
//! through `App::edit`. The steps are the open vault's, in memory.

use std::path::Path;

use av_utils::error::Result;
use av_utils::id::Id;
use av_vault::vault::{Changes, FileStep, Index, Op, SaveOutcome};

use crate::app::App;
use crate::protocol::Req;
use crate::texts::Text;

/// The most steps kept; the oldest goes first.
const KEPT: usize = 100;

// ----------------------------------------------------------------------------
/// An edit the user made, named for the notices ("Renamed The Money Pit"):
/// several, when the page made them one group.
struct Step {
    name: Text,
    group: Option<String>,
    files: Vec<FileStep>,
}

// ----------------------------------------------------------------------------
/// The open vault's steps: the done ones to undo, the last on top, and the
/// undone ones to redo.
#[derive(Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl History {
    // ------------------------------------------------------------------------
    /// Keep `step`, the newest; the steps to redo go with it. One of the
    /// last step's group joins it.
    fn push(&mut self, step: Step) {
        self.undone.clear();
        if let Some(last) = self.done.last_mut() {
            if step.group.is_some() && last.group == step.group {
                let files = std::mem::take(&mut last.files);
                last.files = FileStep::joined(files, step.files);
                return;
            }
        }
        self.done.push(step);
        if self.done.len() > KEPT {
            self.done.remove(0);
        }
    }

    // ------------------------------------------------------------------------
    /// The step `op` takes: the last one done to undo, the last one undone
    /// to redo.
    fn take(&mut self, op: Op) -> Option<Step> {
        match op {
            Op::Undo => self.done.pop(),
            Op::Redo => self.undone.pop(),
        }
    }

    // ------------------------------------------------------------------------
    /// What the step that made `id` did, while it isn't undone.
    pub fn making(&self, id: &Id) -> Option<&FileStep> {
        let mut files = self.done.iter().flat_map(|step| &step.files);
        files.find(|file| file.id() == id && file.is_making())
    }

    // ------------------------------------------------------------------------
    /// `id` is gone for good, as if it had never been made: no step has a
    /// part of it any more.
    pub fn forget(&mut self, id: &Id) {
        for steps in [&mut self.done, &mut self.undone] {
            for step in steps.iter_mut() {
                step.files.retain(|file| file.id() != id);
            }
            steps.retain(|step| !step.files.is_empty());
        }
    }

    // ------------------------------------------------------------------------
    /// `id`'s file was renamed to `local`: its steps put it there.
    pub fn renamed(&mut self, id: &Id, local: &Path) {
        let steps = self.done.iter_mut().chain(&mut self.undone);
        for file in steps.flat_map(|step| &mut step.files) {
            if file.id() == id {
                file.renamed(local);
            }
        }
    }

    // ------------------------------------------------------------------------
    /// The group of the step `op` would take, if it has one.
    fn next_group(&self, op: Op) -> Option<&str> {
        let next = match op {
            Op::Undo => self.done.last(),
            Op::Redo => self.undone.last(),
        };
        next.and_then(|step| step.group.as_deref())
    }

    // ------------------------------------------------------------------------
    /// Keep `step`, which `op` took, for the other way.
    fn taken(&mut self, op: Op, step: Step) {
        match op {
            Op::Undo => self.undone.push(step),
            Op::Redo => self.done.push(step),
        }
    }
}

impl App {
    // ------------------------------------------------------------------------
    /// Run the user's edit `f`, the request `req`'s, as `App::edit` does,
    /// and keep what it wrote as the step `name`, to undo.
    pub fn step<R>(
        &mut self,
        req: &Req,
        name: Text,
        f: impl FnOnce(&mut Index, &mut Changes) -> Result<R>,
    ) -> Result<R> {
        let mut files = Vec::new();
        let result = self.edit(|index, changes| {
            let result = f(index, changes);
            files = std::mem::take(&mut changes.files);
            result
        });
        self.keep_step(req, name, files);
        result
    }

    // ------------------------------------------------------------------------
    /// Keep `files`, what the request `req`'s edit wrote, as the step
    /// `name`, to undo. An edit that wrote nothing is no step; one that
    /// failed part-way is the step of what it wrote.
    pub fn keep_step(&mut self, req: &Req, name: Text, files: Vec<FileStep>) {
        if !files.is_empty() {
            let group = req.group().map(str::to_string);
            self.vault.history.push(Step { name, group, files });
        }
    }
}

// ----------------------------------------------------------------------------
/// `undo` and `redo` (`Op::Undo`, `Op::Redo`): the last step taken back, or
/// the last one undone done again, said in the status bar (`notice`). A
/// step whose files changed since is said and dropped, as is one that
/// failed. With `group`, the step of that group alone (a notice's Undo):
/// none if another came after it, which is said too. Answers whether it
/// took a step back or did it again.
pub fn replay(app: &mut App, req: Req, op: Op, group: Option<String>) {
    if group.is_some() && app.vault.history.next_group(op) != group.as_deref() {
        app.inform(Text::new("undo.not_last"), None);
        return req.ok(false);
    }
    let Some(mut step) = app.vault.history.take(op) else {
        let nothing = match op {
            Op::Undo => Text::new("undo.nothing"),
            Op::Redo => Text::new("undo.nothing_redo"),
        };
        app.inform(nothing, None);
        return req.ok(false);
    };
    let result = app.edit(|index, changes| index.replay(&mut step.files, op, changes));
    let name = step.name.clone();
    let replayed = matches!(result, Ok(SaveOutcome::Saved | SaveOutcome::Unchanged));
    match result {
        Ok(SaveOutcome::Saved | SaveOutcome::Unchanged) => {
            app.vault.history.taken(op, step);
            let done = match op {
                Op::Undo => Text::new("undo.undone").arg("step", name),
                Op::Redo => Text::new("undo.redone").arg("step", name),
            };
            app.inform(done, None);
        }
        Ok(SaveOutcome::Conflict(id)) => {
            log::info!("Step not replayed: {id} changed since");
            app.notice(match op {
                Op::Undo => Text::new("undo.changed").arg("step", name),
                Op::Redo => Text::new("undo.changed_redo").arg("step", name),
            });
        }
        Err(err) => {
            log::warn!("Step not replayed: {err}");
            app.notice(match op {
                Op::Undo => Text::new("undo.failed").arg("step", name),
                Op::Redo => Text::new("undo.failed_redo").arg("step", name),
            });
        }
    }
    req.ok(replayed);
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::testing::{notes, shown};

    // ------------------------------------------------------------------------
    /// The notice the page got: its level and its text in English.
    fn notice(sent: &[Value]) -> (String, String) {
        let notice = sent.iter().find(|m| m["ev"] == "notice").expect("a notice");
        let level = notice["data"]["level"].as_str().unwrap().to_string();
        (level, shown(&notice["data"]["text"]))
    }

    // ------------------------------------------------------------------------
    #[test]
    fn undo_and_redo_say_what_they_did() {
        let (mut h, ids) = notes("undo-says", 1);
        let sent = h.call("undo", json!({}));
        assert_eq!(notice(&sent), ("info".into(), "Nothing to undo".into()));

        h.edit(ids[0], json!({ "title": "Renamed" }));
        let sent = h.call("undo", json!({}));
        assert_eq!(
            notice(&sent),
            ("info".into(), "Undone: Renamed Note 0".into())
        );
        assert_eq!(sent.last().unwrap(), &json!({ "re": 1, "ok": true }));
        let sent = h.call("redo", json!({}));
        assert_eq!(
            notice(&sent),
            ("info".into(), "Redone: Renamed Note 0".into())
        );
        let sent = h.call("redo", json!({}));
        assert_eq!(notice(&sent), ("info".into(), "Nothing to redo".into()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_notices_undo_takes_back_its_step_alone() {
        let (mut h, ids) = notes("undo-group", 1);
        let args = json!({ "ids": [ids[0]], "change": { "title": "Renamed" } });
        let request = json!({ "id": 2, "cmd": "edit_entities", "args": args, "step": "rename:1" });
        h.send(&request.to_string());
        let sent = h.call("undo", json!({ "group": "rename:1" }));
        assert_eq!(notice(&sent).1, "Undone: Renamed Note 0");
        assert_eq!(sent.last().unwrap(), &json!({ "re": 1, "ok": true }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_notices_undo_takes_nothing_back_after_another_step() {
        let (mut h, ids) = notes("undo-group-later", 2);
        let args = json!({ "ids": [ids[0]], "change": { "title": "A" } });
        let request = json!({ "id": 2, "cmd": "edit_entities", "args": args, "step": "rename:1" });
        h.send(&request.to_string());
        h.edit(ids[1], json!({ "title": "B" }));
        let before = h.files();
        let sent = h.call("undo", json!({ "group": "rename:1" }));
        let said = (
            "info".into(),
            "Not undone: other changes came after it".into(),
        );
        assert_eq!(notice(&sent), said);
        assert_eq!(sent.last().unwrap(), &json!({ "re": 1, "ok": false }));
        assert_eq!(h.files(), before);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_step_whose_file_changed_since_is_dropped() {
        let (mut h, ids) = notes("undo-changed", 1);
        h.edit(ids[0], json!({ "title": "Renamed" }));
        let path = h.vault().join("Notes/n0.md");
        std::fs::write(
            &path,
            format!("---\ntitle: Theirs\navelor:\n  id: {}\n---\n", ids[0]),
        )
        .unwrap();
        let theirs = std::fs::read_to_string(&path).unwrap();

        let sent = h.call("undo", json!({}));
        let said = (
            "error".into(),
            "Not undone, changed since: Renamed Note 0".into(),
        );
        assert_eq!(notice(&sent), said);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        let sent = h.call("undo", json!({}));
        assert_eq!(notice(&sent).1, "Nothing to undo", "the step is gone");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn rebuilding_the_index_forgets_the_steps() {
        let (mut h, ids) = notes("undo-rebuild", 1);
        h.edit(ids[0], json!({ "title": "Renamed" }));
        h.call("rebuild_index", json!({}));
        h.wait_indexed();
        let sent = h.call("undo", json!({}));
        assert_eq!(notice(&sent).1, "Nothing to undo");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_edit_drops_the_steps_to_redo() {
        let (mut h, ids) = notes("undo-new-edit", 2);
        h.edit(ids[0], json!({ "title": "A" }));
        h.call("undo", json!({}));
        h.edit(ids[1], json!({ "title": "B" }));
        let sent = h.call("redo", json!({}));
        assert_eq!(notice(&sent).1, "Nothing to redo");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn opening_a_vault_forgets_its_steps() {
        let (mut h, ids) = notes("undo-reopened", 1);
        h.edit(ids[0], json!({ "title": "Renamed" }));
        let root = h.vault();
        crate::vaults::switch_to(&mut h.app, root);
        h.wait_indexed();
        let sent = h.call("undo", json!({}));
        assert_eq!(notice(&sent).1, "Nothing to undo");
    }
}
