//! What the commands that edit the vault share: how an edit's result is
//! answered, a file changed outside the app among them
//! (`saving.md#conflicts`), what a step to undo names an entity by, and the
//! copy that keeps a version a conflict would lose.

use std::path::Path;

use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::envelope::Roles;
use av_vault::vault::SaveOutcome;
use serde::Serialize;
use serde_json::Value;

use crate::app::App;
use crate::protocol::Req;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// The label of a version kept beside its entity (`keep_conflict_copy`).
pub(crate) const CONFLICT_LABEL: &str = "conflict";

// ----------------------------------------------------------------------------
/// The answer of a structural command.
#[derive(Serialize)]
struct Done {
    /// The entity the command is about: the new thread or project, the
    /// thread or project of a membership edit, the entity itself; none for
    /// a delete.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Id>,
    /// Nothing was written: a file changed outside the app.
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<Conflict>,
}

// ----------------------------------------------------------------------------
/// The entity whose file changed outside the app, to ask about: the
/// conflict dialog (`saving.md#the-dialog`).
#[derive(Serialize)]
pub(crate) struct Conflict {
    id: Id,
    /// When the file changed (ISO 8601), empty if it is gone.
    pub(crate) changed: String,
}

impl Conflict {
    // ------------------------------------------------------------------------
    /// The conflict over `id`, whose file changed outside the app.
    pub(crate) fn of(app: &App, id: Id) -> Self {
        Self {
            id,
            changed: app
                .vault
                .changed_at(&id)
                .map(|t| t.as_iso8601())
                .unwrap_or_default(),
        }
    }
}

// ----------------------------------------------------------------------------
/// Answer the edit's `result`: `id` if it was written (or had nothing to
/// write), the conflict if a file changed outside the app, else the error,
/// in the host's words.
pub(crate) fn answer(app: &App, req: Req, result: Result<SaveOutcome>, id: Option<Id>) {
    match result {
        Ok(SaveOutcome::Conflict(changed)) => {
            log::info!("Structural edit: {changed} changed outside the app");
            req.ok(Done {
                id: None,
                conflict: Some(Conflict::of(app, changed)),
            });
        }
        Ok(SaveOutcome::Saved | SaveOutcome::Unchanged) => req.ok(Done { id, conflict: None }),
        Err(err) => {
            log::warn!("Structural edit failed: {err}");
            let text = match err {
                Error::NotWritable { .. } => Text::new("save.change_not_writable"),
                Error::NotFound => Text::new("save.change_gone"),
                _ => Text::new("save.change"),
            };
            req.fail(err, text);
        }
    }
}

// ----------------------------------------------------------------------------
/// What a step names `id` by (`saving.md#undo`): its title, or `instead`
/// while it has none, "Untitled" without either.
pub(crate) fn named(app: &App, id: &Id, instead: &str) -> Value {
    let title = app
        .vault
        .index()
        .get(id)
        .map(|d| d.title())
        .unwrap_or_default();
    titled(if title.is_empty() { instead } else { title })
}

// ----------------------------------------------------------------------------
/// `title` for a text, "Untitled" for an empty one.
pub(crate) fn titled(title: &str) -> Value {
    match title.trim() {
        "" => Text::new("untitled").into(),
        title => title.into(),
    }
}

// ----------------------------------------------------------------------------
/// Keep a version of `id` that a conflict would lose as a new entity beside
/// it (`Document::copied`), labelled `conflict`: with `content` as its body
/// (none: the entity's own), and its roles as `roles` leaves them. Calendar sync
/// keeps the vault's version of an event Google changed too
/// (`calendar::apply::keep_local_version`). The new entity's id.
pub(crate) fn keep_conflict_copy(
    app: &mut App,
    id: Id,
    content: Option<String>,
    roles: impl FnOnce(&mut Roles),
) -> Result<Id> {
    let Some(entry) = app.vault.index().entry(&id) else {
        return Err(Error::NotFound);
    };
    let mut copy = entry.doc().copied();
    copy.change_roles(roles);
    if let Some(content) = content {
        copy.set_content(content);
    }
    let mut labels = copy.labels().to_vec();
    if !labels.iter().any(|t| t == CONFLICT_LABEL) {
        labels.push(CONFLICT_LABEL.to_string());
    }
    copy.set_labels(labels);
    let folder = entry
        .local()
        .parent()
        .unwrap_or(Path::new(""))
        .to_path_buf();
    app.edit(|index, changes| index.create(copy, &folder, changes))
}
