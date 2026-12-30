# Avelor — Task lists

> Google Tasks ↔ vault: a checked task list's tasks brought into the vault and
> the vault's written to Google, how its sync is built. The account and its lists are `accounts.md`; the
> format, `vault.md#task-list`, `vault.md#task` and `vault.md#remote`; the
> Tasks card, `ui.md#dashboard`.

## Syncing a task list <a id="syncing"></a>

Each task list checked in the account pane is a source in the vault panel.
Its menu's Sync now, and the one on its row in the account pane, bring its
changes in Google into the vault and, with Full access, the vault's to Google
(`#two-way`), as a job with its summary (new, moved,
updated, pushed, deleted, restored, conflicts, failed) in the status bar (`ui.md#status-bar`), whose
Show filters to the list on the Dashboard. One list syncs at a time.

Checking a list creates its entity in `Tasks/`, as a calendar's
(`calendar.md#syncing`); unchecking it keeps the entity and its tasks. The
list's tasks go into a folder named after it beside it, `Tasks/Shopping/`.

- **What syncs**: the title, the text, the day a task is due, and whether it
  is done. To do, In progress and Waiting are all open for Google: a task
  ticked off there becomes Done, with Google's time, and one reopened there
  To do; an open one keeps its status. Google knows no time of day: one set
  here stays while the day is the same, which is the day on this PC's clock
  (`sys::utc_offset`). Assignee, projects, labels and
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

## Two-way <a id="two-way"></a>

With Tasks access Full (`accounts.md#access-levels`), a sync also writes what
changed here since the last one:

| Here | Google | What happens |
|---|---|---|
| new in the list | | made there, a subtask under its parent |
| changed | as last synced | changed there |
| changed | changed | a conflict, as above |
| changed | gone, or moved to an unchecked list | stays here, out of its list |
| changed | moved to a checked list | waits for that list's sync, which moves it |
| deleted | as last synced | deleted there |
| deleted | changed | back from the trash, with Google's version |
| deleted | gone | nothing |

- **A task's list** is picked on its card (`panel.md#field-edits`) until Google
  has the task; its subtasks go along. From then on it changes in Google
  only. A new task starts in the list selected in the sidebar, a subtask in
  its parent's. One in no list stays the vault's own. A new task whose
  card is still open is finished by Sync now and goes along
  (`saving.md#new-entries`).
- **Deleted together**: Google deletes a task's subtasks with it, as the vault
  does. If Google changed one of them meanwhile, or added a subtask, all come
  back. A subtask restored here on its own is made a task of its own in
  Google before its parent goes.
- **A delete it wrote** is not undone: the trashed file forgets Google's task,
  so restored from the trash it is a new one there, in the same list.
- **Too long**: Google takes 1,024 characters in a title and 8,192 in the
  text. A longer task isn't sent, and the status bar says so.
- **What failed** is told and tried again by the next sync.

With Read access, Google keeps its tasks as they are: title, text, due day,
list and whether one is done can't be changed here, nor the task deleted, as
Google's next change would bring it back (`tasks::kept_by_google`); its
assignee, labels, projects, links and which open status it has can. No task is
made in such a list. While a list doesn't sync (unchecked, its account signed
out), its tasks can be changed, and the changes wait.

## Auto-sync <a id="auto-sync"></a>

Each checked list in the account pane has an Auto-sync check, and so has its
source's menu. Ticked, the list syncs on its own as a calendar does
(`calendar.md#auto-sync`): every 15 minutes, first asking what changed, without
a trace if there is nothing to do; one list at a time.

It has a calendar's sync points too (`calendar.md#sync-points`). With Full
access, a task changed or made here, or a synced one deleted, makes its list
due, within a minute; a change to what stays in the vault (the assignee, a
label, In progress) doesn't. While one of its tasks is in edit mode, or new
with its card open, the list or that task waits. The window active again syncs
each list 30 seconds after it last asked Google, at once if that is over.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| G2 | Sync a task list | the source's Sync now, or the list's on the account pane → `syncTaskList` (`features/sources.js`) | `task_list_sync {account, list}` → `ok {job}` (refused before any job) → plan on the UI thread, `run_sync` on a worker (lists, then writes), effects applied on the UI thread → job events, `entity`, `content`, `entity_deleted`, `account` | tasks in `Tasks/<name>/`, summary in the status bar, with Show |

## Design <a id="design"></a>

- **Plan → run → apply** (`architecture.md#conventions`), as the calendars'
  (`calendar.md#design`): `build_job` builds a `TaskListJob` from the vault's
  tasks, `run_sync` (`av-google/tasks_sync.rs`) lists Google's changes and
  writes the vault's on a worker, and `apply` writes the effects through the vault edit. The
  engine's `plan` is pure and tested, and so is the mapping (`from_google`,
  `fields_of`, `task_entity`). The engine is its own, not the calendar's:
  that one is mostly recurring events, moves and event kinds.
- **A write looks first**: the API knows no condition on a write, so each one
  reads Google's task before (`push_one`) and decides on what it finds. A
  change names only the fields that differ, an emptied one as `null`. The
  writes go through a trait (`Tasks`), a stand-in for Google in the tests.
- **Made once**: Google gives a new task its id. If a run was stopped before it
  recorded one, the next sync lists it, unknown here: it is taken for the task
  here that equals it and was never synced.
- **The marker**: Google Tasks has no sync token, only a list of what changed
  since a time (`updatedMin`). The list entity keeps the newest change seen
  (`updated-min`), and the next sync lists from one second before it, so a
  change is never missed and one seen twice does nothing. It moves on only
  once every effect is applied; not for a write that failed, as the task still
  differs from its snapshot.
- **Auto-sync**: `TasksAutoSync` in the frame of `auto_sync.rs`
  (`architecture.md#the-clock`): a quiet `list_changes`, and a job only if
  `TaskListJob::has_work`. A marker alone is no work, as each sync lists its
  own writes again. What was listed before another sync began is dropped
  (`TasksState::started`): it may be older than what that one wrote.
- **What changed** is told by `snapshot`, a hash of the synced fields
  (`Fields`) at the last sync, for Google's version as the vault would store
  it (`TaskListJob::normalize`), so a form the vault doesn't keep isn't a
  change.
