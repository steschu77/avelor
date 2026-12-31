//! Thin typed client for the Google Tasks API v1 -- only the calls and
//! fields the sync uses: the account's task lists, and a list's tasks read,
//! made, changed and deleted.

use av_http::Method;
use av_utils::cancel::Cancel;
use av_utils::error::Result;
use av_utils::url::encode_url_component;
use serde::Deserialize;
use serde_json::Value;

use crate::client::{Client, Page, execute, execute_empty, unless_gone};

// ----------------------------------------------------------------------------
const BASE: &str = "https://tasks.googleapis.com/tasks/v1";

/// The status of a task that is done, and of an open one.
pub(crate) const COMPLETED: &str = "completed";
pub(crate) const NEEDS_ACTION: &str = "needsAction";

// ----------------------------------------------------------------------------
/// A task list of the account.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct TaskList {
    pub id: String,
    pub title: String,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub etag: Option<String>,
    pub title: String,
    pub notes: Option<String>,
    pub status: String,
    /// The day it is due, as a timestamp; Google drops the time of day.
    pub due: Option<String>,
    /// When it was marked done.
    pub completed: Option<String>,
    pub updated: Option<String>,
    /// The task it is a subtask of.
    pub parent: Option<String>,
    pub deleted: bool,
}

impl Task {
    // ------------------------------------------------------------------------
    pub fn is_done(&self) -> bool {
        self.status == COMPLETED
    }
}

// ----------------------------------------------------------------------------
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", bound = "T: serde::de::DeserializeOwned")]
struct Items<T> {
    /// Absent for an empty list.
    #[serde(default)]
    items: Vec<T>,
    next_page_token: Option<String>,
}

impl<T: serde::de::DeserializeOwned> Page for Items<T> {
    type Item = T;
    // ------------------------------------------------------------------------
    fn into_parts(self) -> (Vec<T>, Option<String>, Option<String>) {
        (self.items, self.next_page_token, None)
    }
}

// ----------------------------------------------------------------------------
/// The account's task lists.
pub fn list_task_lists(client: &Client, cancel: &Cancel) -> Result<Vec<TaskList>> {
    let url = format!("{BASE}/users/@me/lists");
    let listed = client.list_all::<Items<TaskList>>(cancel, &url, &[("maxResults", "100")])?;
    Ok(listed.items)
}

// ----------------------------------------------------------------------------
/// The tasks of the list `list_id`: its open ones, or, with `updated_min`,
/// each one changed since, the done, cleared and deleted ones too. Those
/// assigned from Docs or Chat are listed only on request, and aren't here.
pub(crate) fn list_tasks(
    client: &Client,
    cancel: &Cancel,
    list_id: &str,
    updated_min: Option<&str>,
) -> Result<Vec<Task>> {
    let url = tasks_url(list_id);
    let listed = client.list_all::<Items<Task>>(cancel, &url, &query(updated_min))?;
    Ok(listed.items)
}

// ----------------------------------------------------------------------------
fn tasks_url(list_id: &str) -> String {
    format!("{BASE}/lists/{}/tasks", encode_url_component(list_id))
}

// ----------------------------------------------------------------------------
fn task_url(list_id: &str, task_id: &str) -> String {
    format!("{}/{}", tasks_url(list_id), encode_url_component(task_id))
}

// ----------------------------------------------------------------------------
/// The writes to one account's task lists, and the read before each; a task
/// is named by its list's id and its own. A trait for the sync's tests.
pub(crate) trait Tasks {
    /// The task as Google has it; `None` if it isn't in the list (anymore).
    fn get(&self, list: &str, task: &str) -> Result<Option<Task>>;
    /// Make a task of `body`, a subtask of `parent`.
    fn insert(&self, list: &str, parent: Option<&str>, body: &Value) -> Result<Task>;
    /// Change what `body` names; `null` clears a field.
    fn patch(&self, list: &str, task: &str, body: &Value) -> Result<Task>;
    /// Delete the task, which deletes its subtasks.
    fn delete(&self, list: &str, task: &str) -> Result<()>;
    /// Make a subtask a task of its own.
    fn unnest(&self, list: &str, task: &str) -> Result<()>;
}

// ----------------------------------------------------------------------------
pub(crate) struct Api<'a> {
    pub client: &'a Client,
    pub cancel: &'a Cancel,
}

impl Tasks for Api<'_> {
    // ------------------------------------------------------------------------
    fn get(&self, list: &str, task: &str) -> Result<Option<Task>> {
        let url = task_url(list, task);
        let got = unless_gone(self.client.get::<Task>(self.cancel, &url, &[]))?;
        Ok(got.filter(|t| !t.deleted))
    }

    // ------------------------------------------------------------------------
    fn insert(&self, list: &str, parent: Option<&str>, body: &Value) -> Result<Task> {
        let url = tasks_url(list);
        let mut req = self.client.request(self.cancel, Method::Post, &url)?;
        if let Some(parent) = parent {
            req = req.query(&[("parent", parent)]);
        }
        execute(req.json(body)?)
    }

    // ------------------------------------------------------------------------
    fn patch(&self, list: &str, task: &str, body: &Value) -> Result<Task> {
        let url = task_url(list, task);
        let req = self.client.request(self.cancel, Method::Patch, &url)?;
        execute(req.json(body)?)
    }

    // ------------------------------------------------------------------------
    fn delete(&self, list: &str, task: &str) -> Result<()> {
        let url = task_url(list, task);
        let req = self.client.request(self.cancel, Method::Delete, &url)?;
        unless_gone(execute_empty(req)).map(|_| ())
    }

    // ------------------------------------------------------------------------
    fn unnest(&self, list: &str, task: &str) -> Result<()> {
        let url = format!("{}/move", task_url(list, task));
        execute_empty(self.client.request(self.cancel, Method::Post, &url)?)
    }
}

// ----------------------------------------------------------------------------
fn query(updated_min: Option<&str>) -> Vec<(&str, &str)> {
    let mut query = vec![("maxResults", "100")];
    match updated_min {
        None => query.push(("showCompleted", "false")),
        Some(since) => query.extend([
            ("showCompleted", "true"),
            ("showDeleted", "true"),
            ("showHidden", "true"),
            ("updatedMin", since),
        ]),
    }
    query
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn a_page_of_tasks_is_read() {
        let page = r#"{"kind": "tasks#tasks", "nextPageToken": "p2", "items": [
            {"id": "a", "etag": "\"1\"", "title": "Milk", "status": "needsAction",
             "due": "2026-10-05T00:00:00.000Z", "updated": "2026-10-04T08:00:00.000Z",
             "position": "00000000000000000000", "links": []},
            {"id": "b", "status": "completed", "parent": "a", "deleted": true, "hidden": true}
        ]}"#;
        let (items, next, _) = serde_json::from_str::<Items<Task>>(page)
            .unwrap()
            .into_parts();
        assert_eq!(next.as_deref(), Some("p2"));
        assert!(!items[0].is_done() && !items[0].deleted);
        assert!(items[1].is_done() && items[1].deleted);
        assert_eq!(items[1].parent.as_deref(), Some("a"));

        let empty = serde_json::from_str::<Items<TaskList>>("{}").unwrap();
        assert!(empty.into_parts().0.is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_first_list_asks_for_open_tasks_and_a_later_one_for_every_change() {
        assert!(query(None).contains(&("showCompleted", "false")));
        let later = query(Some("2026-10-04T08:00:00Z"));
        for key in ["showCompleted", "showDeleted", "showHidden"] {
            assert!(later.contains(&(key, "true")), "{key}");
        }
        assert!(later.contains(&("updatedMin", "2026-10-04T08:00:00Z")));
    }
}
