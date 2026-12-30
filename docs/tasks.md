# Avelor — Task lists

> Google Tasks → vault: a checked task list's tasks brought into the vault,
> how its sync is built. The account and its lists are `accounts.md`; the
> format, `vault.md#task-list`, `vault.md#task` and `vault.md#remote`; the
> Tasks card, `ui.md#dashboard`.

## Syncing a task list <a id="syncing"></a>

Each task list checked in the account pane is a source in the vault panel.
Its menu's Sync now, and the one on its row in the account pane, bring its
changes in Google into the vault, as a job with its summary (new, moved,
updated, deleted, conflicts, failed) in the status bar (`ui.md#status-bar`), whose
Show filters to the list on the Dashboard. One list syncs at a time. Nothing
is written to Google, whichever access the account has: a change made here
stays here.

Checking a list creates its entity in `Tasks/`, as a calendar's
(`calendar.md#syncing`); unchecking it keeps the entity and its tasks. The
list's tasks go into a folder named after it beside it, `Tasks/Shopping/`.

- **What syncs**: the title, the text, the day a task is due, and whether it
  is done. To do, In progress and Waiting are all open for Google: a task
  ticked off there becomes Done, with Google's time, and one reopened there
  To do; an open one keeps its status. Google knows no time of day: one set
  here stays while the day is the same. Assignee, projects, labels and
  classification are the vault's alone.
- **The text** in Google is the markdown itself. A single line break there is
  a hard break here (`markdown::hard_breaks`).
- **The first sync** takes the open tasks. Later ones take every change; a
  task not here that was done before the first sync isn't taken, so clearing
  a list in Google doesn't bring in its old ones.
- **A subtask** is one of its parent here too (`subtask-of`, `vault.md#task`),
  and follows a move under another parent, or out of it. One whose parent isn't
  in the vault is a task without one.
- **A repeating task** arrives as a task of its own each time, as Google
  tells no rule. Tasks assigned from Google Docs or Chat are left out.
- **Moved to another list in Google**: with both lists checked, it stays the
  same task and changes its list when the new one syncs; until then it is
  still in the old one, as Google doesn't tell that list. Its file stays where
  it is.
- **Changed on both sides**: Google's version takes the file, and the one
  from here stays beside it as a copy, labelled `conflict`, linked to the task,
  out of the list and nobody's subtask.
- **Deleted in Google**: it goes into the trash, out of its list, so one
  restored is the vault's own. One changed here since the last sync stays
  instead, out of its list. Google deletes a task's subtasks with it and says
  so of each, so the same goes for each of them.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| G2 | Sync a task list | the source's Sync now, or the list's on the account pane → `syncTaskList` (`features/sources.js`) | `task_list_sync {account, list}` → `ok {job}` (refused before any job) → plan on the UI thread, `run_sync` on a worker, effects applied on the UI thread → job events, `entity`, `content`, `entity_deleted`, `account` | tasks in `Tasks/<name>/`, summary in the status bar, with Show |

## Design <a id="design"></a>

- **Plan → run → apply** (`architecture.md#conventions`), as the calendars'
  (`calendar.md#design`): `build_job` builds a `TaskListJob` from the vault's
  tasks, `run_sync` (`av-google/tasks_sync.rs`) lists Google's changes on a
  worker, and `apply` writes the effects through the vault edit. The
  engine's `plan` is pure and tested, and so is the mapping (`from_google`,
  `fields_of`, `task_entity`). The engine is its own, not the calendar's:
  that one is mostly recurring events, moves and event kinds.
- **The marker**: Google Tasks has no sync token, only a list of what changed
  since a time (`updatedMin`). The list entity keeps the newest change seen
  (`updated-min`), and the next sync lists from one second before it, so a
  change is never missed and one seen twice does nothing. It moves on only
  once every effect is applied.
- **What changed** is told by `snapshot`, a hash of the synced fields
  (`Fields`) at the last sync, for Google's version as the vault would store
  it (`TaskListJob::normalize`), so a form the vault doesn't keep isn't a
  change.
