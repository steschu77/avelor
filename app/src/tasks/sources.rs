//! The task lists of a Google account and those checked as sources
//! (api.md#google): `list_task_lists`, `set_task_list_source`.

use av_google::tasks::{self, TaskList};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use serde::Serialize;

use super::plan::ensure_entities;
use super::post_lists;
use crate::app::App;
use crate::google;
use crate::google::accounts::TaskListSource;
use crate::protocol::Req;

// ----------------------------------------------------------------------------
/// One list of `list_task_lists`' answer.
#[derive(Serialize)]
struct ListInfo<'a> {
    id: &'a str,
    name: &'a str,
}

// ----------------------------------------------------------------------------
/// `list_task_lists`' answer.
#[derive(Serialize)]
struct Lists<'a> {
    lists: Vec<ListInfo<'a>>,
}

// ----------------------------------------------------------------------------
/// `list_task_lists {account}`: the task lists of the connected account, in
/// Google's order. Checked ones take their current names along the way (the
/// `account` event), and get the vault's entities they lack.
pub fn list_task_lists(app: &mut App, req: Req, id: Id) {
    let client = match app.google.connected(id) {
        Ok(client) => client,
        Err(e) => return google::refuse_account(req, e),
    };
    log::info!("Listing the task lists of {id}");
    app.run(
        move |cancel| tasks::list_task_lists(&client, cancel),
        move |app, result| {
            let listed = match result {
                Ok(listed) => listed,
                Err(e) => return req.err(e),
            };
            if let Err(e) = take_lists(app, id, &listed) {
                return req.err(e);
            }
            log::info!("{} task lists of {id}", listed.len());
            let lists = listed
                .iter()
                .map(|l| ListInfo {
                    id: &l.id,
                    name: &l.title,
                })
                .collect();
            req.ok(Lists { lists });
        },
    );
}

// ----------------------------------------------------------------------------
/// Take the account's task lists as Google lists them: its checked ones
/// their names, and the vault's entities they lack. `not_found` for an
/// account gone since.
pub(super) fn take_lists(app: &mut App, id: Id, listed: &[TaskList]) -> Result<()> {
    let refreshed = match app.google.update(id, |a| a.refresh_task_lists(listed)) {
        Ok(refreshed) => refreshed,
        Err(Error::NotFound) => return Err(Error::NotFound),
        // Only display names changed: a failed save isn't worth an error.
        Err(e) => {
            log::warn!("Saving the renamed task lists of {id} failed: {e}");
            false
        }
    };
    ensure_entities(app, id);
    if refreshed {
        google::post(app, id);
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// `set_task_list_source {account, list, selected}`: check or uncheck a task
/// list (`{id, name}` of `list_task_lists`) as a source, one checked getting
/// its entity in the vault; the account's lists follow with their access (the
/// `entity` event). The account follows as the
/// `account` event, also when nothing changed.
pub fn set_task_list_source(app: &mut App, req: Req, id: Id, list: TaskListSource, selected: bool) {
    log::info!(
        "{} task list {} of {id}",
        if selected { "Checking" } else { "Unchecking" },
        list.id
    );
    let set = app.google.update(id, |a| a.set_task_list(list, selected));
    if set.is_ok() {
        post_lists(app, id);
        if selected {
            ensure_entities(app, id);
        }
        google::post(app, id);
    }
    req.answer(set.map(|_| ()));
}
