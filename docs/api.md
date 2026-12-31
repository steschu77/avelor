# Avelor — Host/WebView API

> The protocol between the Rust host and the WebView page: the transport,
> its rules, the page's side, and every command and event. A command's row
> says what it takes, answers, pushes and refuses.

## Transport <a id="transport"></a>

One string per message in each direction (`PostWebMessageAsString`,
`chrome.webview.postMessage`; on Linux `evaluate_javascript` and the script
message handler `host`, both behind the page's `window.host`,
`architecture.md#platforms`), each a JSON object: a request from the page,
a reply or an event from the host (`app/src/protocol.rs`,
`app/static/core/rpc.js`).

```text
page → host  {"id": 17, "cmd": "set_title", "args": {"id": "01a0…", "title": "Taxes"}}
host → page  {"re": 17, "ok": {…}}                          exactly one reply per request
             {"re": 17, "err": {"code": "not_writable", "text": {…}}}
             {"re": 17, "ok": {"job": "01a1…"}}             a long operation started
             {"ev": "entity", "data": {…}}                  a push
```

The host reads a message in `protocol::on_message` and finds its command in
one table, `COMMANDS` (`app/src/commands.rs`): a name, what it needs of the
vault (`Needs`), and what decodes its `args` and calls its feature module's
function, which answers through a `Req`.

## Rules <a id="rules"></a>

- **Exactly one reply per request**: `ok` with the command's value, or
  `err` with a `code` and a `text`, what the page shows
  (`localization.md#host-texts`).
- **A request** is `{id, cmd, args}`, and `step`, a group the page names:
  the edits of one group are one step to undo (`saving.md#undo`).
- **Two-step decode** (envelope first, then the command), so a bad payload
  still has an `id` to answer: a request whose command or `args` don't
  decode is answered `bad_request`. A message that isn't JSON, or has no
  numeric `id`, can't be answered; the host only logs it.
- **`Req` is a must-answer token.** It is consumed by `ok`/`err`/`fail`, or
  moved into a continuation; if it is dropped unanswered (an aborted task, a
  forgotten branch, the app closing) its `Drop` sends `{"err": {"code":
  "cancelled"}}` through the UI queue, so every promise on the page settles.
  `Req` is `Send` and holds only the `UiQueue`, never the outbox or the
  webview: an aborted task drops its `apply`, and the `Req` inside it, on
  the worker thread.
- **Events before replies**: the events a command causes are posted before
  its reply (`PostWebMessageAsString` keeps order), so the page's data is
  current when the reply arrives.
- **What a command needs** is checked before its `args` are decoded, and
  refused as `not_initialized`: a vault ("No vault is open."), or the vault
  read to its end ("The vault is still being read; try again in a
  moment."), for what looks up in the index whether the vault has an entity
  already, and would make one not read yet a second time. The table says
  which; `ready` tells the page the names (`needs`), and the page asks
  `canRun(cmd)` (`model/state.js`): it dims what acts at once; Fetch email,
  Import scans and Import contacts say that they wait, and ask once the
  vault is open. Commands about an entity or an account need neither:
  without a vault they answer `not_found`.
- **Long operations answer once they have started**: a job (email fetch,
  calendar sync, scan read) with `{job}`, then reports through `job`
  events; `chat_send` once the user's message is written, its reply
  following as events.
- **Error codes** are the names of `av_utils::Error`'s variants in
  snake_case (`Error::code()`): `bad_request`, `invalid_argument`,
  `cancelled`, `not_found` (no entity, account, watch, job or message with that id), `wrong_kind` (the id
  names something of another kind than the command takes), `not_writable`,
  `changed_outside`, `file_not_found`, `file_write`, `file_exists`, `spend_limit`, `win32`, `gtk`, `http`, …. `Req::fail` answers in the host's own
  words where the page shows them, `Req::err` with the code's own text
  ("Something went wrong (http)."; `expired`'s asks to reconnect the
  account).
- The page sends **strings** (`JSON.stringify`), since the host reads with
  `TryGetWebMessageAsString`.
- **No enum of all commands**: each entry of the table reads its command's
  own small args struct (`serde_json::from_value`).
  serde's derive for an adjacently tagged enum cost more, built once
  through its `Content` buffer and once through `Value`.
- **DTOs stay typed**: `App::post_event` writes the `{ev, data}`
  envelope as a struct with `serde_json::to_string`, and a DTO such as
  `EntityMeta` goes in as itself. Through `json!` it would pass a `Value`
  serializer, which cost more; `json!` is for small
  payloads (`{id}`, `{job}`).
- The preferences reach the page inside it, not as a message
  (`ui.md#preferences`).

## The page side <a id="the-page-side"></a>

`rpc.js` is the page's only door to the host.

- `rpcCall(cmd, args, {channel, step})` sends a command, `step` its group
  (`#rules`), and returns a promise of its one reply, which rejects with
  an `RpcError {cmd, code, message}`.
- Of the calls on one channel only the latest counts: the one before is
  rejected as `superseded` at once (a code the page adds), and its late
  reply is ignored.
- `rpcOn(event, fn)` listens for the pushes.
- A failed call nobody handles is shown in the status bar as an error that
  stays until dismissed, unless it is `superseded` or `cancelled`, so no
  failure is only a console line.

The structural commands go through `structureCall`
(`panel.md#structural-edits`).

## Commands

### Vault commands <a id="vault-cmds"></a>

Host modules: `api.rs`, `vaults.rs`, `open.rs`, `settings.rs`, `me.rs`,
`kept.rs`, `about.rs`, `indexing.rs`, `vault_settings.rs`, `search.rs`.

| Command | Args | Reply and pushes |
|---|---|---|
| `ready` | — | The page is loaded and listens. A `config.yaml` that couldn't be read at start is told first (`notice`). The host opens the vault of the last session (or the one the command line names), if there is one (`vault.md#flows`, A1), unless the page didn't show its last opening (`config.yaml` `opening`, see `vault_shown`; at the start only, a reload opens it) or its format is newer (`vault.md#vault-config`: a `notice`, nothing opened): its accounts, watches and settings (`accounts`, `watches`, `vault_settings`), then the indexing (`vault`, an `entity` per file, `vault_error`, the indexing's `job` events; `vault.md#opening`). `{vault, unfinished, google_client, language, me, vaults_in, env_keys, needs}` once the indexing has started: the vault it opens, null for none (the page then shows its welcome, `ui.md#the-welcome`); `unfinished`, the vault it didn't open as its opening wasn't shown, `{path, name}`, else null; Google's client: `"built-in"`, the user's own as `{id, secret}` (the secret's ends only), or null while there is none (`accounts.md#design`); the language (`localization.md#language`): `{picked, formal, run, run_formal, system, all}`, the one picked for the next start (null: the system's) and whether formally, the run's, the one the system's languages take, and those there are, each `{id, forms}`, its forms of address as `{name, says}`, none where it has one; who the user is, `me` as `config.yaml` has it, contacts' ids (`set_me`); `vaults_in`, where a new vault goes unless another folder is picked, `Avelor` in the user's Documents (`new_vault`); `env_keys`, per key provider (`anthropic`, `openai`, `mistral`, `gemini`), `{variable, key}`: the environment variable its key may come from, and the ends of the key it held when the app started, null if it isn't set (`accounts.md#env-keys`); `needs`, `{vault, indexed}`: the names of the commands that need a vault, and of those that need it read (`#rules`). |
| `switch_vault` | `{ path?, sure? }` | Open the vault at `path`, or (without one, as the page sends it) the folder picked in a dialog owned by the main window. Unless `sure`, a folder that isn't a vault yet (no `.avelor/`) and is the user's home folder, a drive's root, or holds 10,000 files or more (counted as the indexing walks it) isn't opened: `ok {path, ask: {why, files}}`, `why` `home`, `root` or `many`, `files` counted up to that many; the page asks, and sends it again with `sure`. Remembered for the next start (`config.yaml` `vault`), opened once the work bound to the open vault has stopped (`architecture.md#jobs`), and indexed as on `ready`. `ok {path}`, the vault being opened, once the switch is under way; `path` is null when the dialog was cancelled, which keeps the open vault; `unsupported` for a vault of a newer format ("This vault was written by a newer Avelor …", `vault.md#vault-config`), which keeps it too and isn't remembered. The page sends its unsaved edits first. |
| `new_vault` | `{ name, parent? }` | Make the folder `name` in `parent` (absent: `vaults_in`, `ready`), with its `.avelor/vault.yaml` naming the vault's format (`vault.md#vault-config`), and switch to it as `switch_vault` does: `ok {path}`. A name that isn't one folder's is `invalid_argument` ("“..” can't be a folder's name."), a folder of that name that isn't empty `file_exists`; nothing is made then. An empty folder of that name is taken. |
| `set_vault_settings` | `{ chat_model?, classification? }` | Change the open vault's settings (`.avelor/vault.yaml`, `vault.md#vault-config`); only the fields given change. `chat_model` is `{account, model}`, the model the assistant answers with, checked when it is used (`accounts.md#model-choice`); `classification` that of an entity without one of its own (`vault.md#metadata`), `open` not written. Pushes `vault_settings`, then `null`; `not_initialized` (no vault is open), or the failed save ("Could not save the vault's settings."). |
| `set_prefs` | `{ prefs }` | Store the page's preferences, `{ key: value }` with string values, replacing the ones stored (`ui.md#preferences`). `null`, or the failed save ("Could not save the settings"); a value that isn't a string is `bad_request`. |
| `set_language` | `{ language, formal? }` | The language of the next start (`config.yaml` `language`), one of `ready`'s `all` or null for the system's, and whether its texts address the user formally. `null`; `invalid_argument` for another language, or the failed save ("Could not save the settings"). |
| `set_theme` | `{ theme }` | `"system"`, `"light"` or `"dark"`: the title bar at once, where it follows (`architecture.md#platforms`), and the next start (`config.yaml` `theme`); the page changes its own colors. `null`; `bad_request` for another theme, or the failed save ("Could not save the settings"). |
| `set_me` | `{ contact }` | Who the user is in the open vault (`ui.md#settings`): a contact of it, or null. The ids in `me` that aren't contacts of the open vault stay (another vault's). Answers `me` as it is now; `not_found`, `wrong_kind` (not a contact), `not_initialized` ("No vault is open.", or "The vault is still being read …"), or the failed save ("Could not save the settings"). |
| `kept` | — | What Avelor keeps on this PC outside the vaults (`architecture.md#storage`), counted on a worker: `{folder, settings, secrets, google, ai, client, catalog, journal, web, log}`: the settings' folder; the bytes of the settings, the secrets, the catalogs, the journals of unfinished jobs (`architecture.md#journal`), the web view's files and the logs; how many Google sign-ins and AI keys are among the secrets, and whether the user's own Google client is. |
| `reveal_data` | — | Open the settings' folder, as `reveal_vault` does the vault's. `null`, or the shell's error ("Could not show Avelor's folder."). |
| `about` | — | About (`ui.md#about`): `{version, license, log}`: Cargo's version, the LICENSE's text and the log's folder. |
| `reveal_log` | — | Open the log's folder, as `reveal_data` does the settings'. `null`, or the shell's error ("Could not show the log's folder."). |
| `remove_data` | — | Close the window as its Close does (`saving.md#closing-the-app`) and remove what `kept` counts once it is gone; a close that doesn't come about leaves both, and a later one is just that. `null`. |
| `reveal_vault` | — | Open the vault's folder in Explorer (on Linux the file manager) once the handler has returned. `null`; `not_initialized` ("No vault is open."), or the shell's error ("Could not show the vault's folder."). |
| `vault_shown` | — | The page has rendered the vault open, after its `vault` (open): the host clears `config.yaml` `opening`, which every opening sets (`ready`). `null`. |
| `rebuild_index` | — | Empty the open vault's catalog and open the vault again, as `switch_vault` to the same folder does, so every file is read (`vault.md#catalog`); not remembered. With a switch waiting for the old vault's jobs, its vault is the one rebuilt. `null` once it is under way; `not_initialized` ("No vault is open."). The page sends its unsaved edits first. |
| `window` | `{ step }` | What the host's own keys do, from the page (`ui.md#keys-and-actions`): `zoom_in`, `zoom_out` and `zoom_reset` zoom the page a step in or out or back to 100%, `fullscreen` enters or leaves fullscreen. `null`; `bad_request` for another step. |
| `search` | `{ text }` | The entities holding every word of `text`, in any order and case, also inside a longer word (`vault.md#search`). `ok {terms, hits: [{id, excerpt?, where?}]}` in no order: `terms`, the words as searched (lower case, each once); per hit, when its title lacks a word, `excerpt`, the first line of its text holding one, cut around it, or a label with `where`, the text "Label". A newer `search` supersedes a running one, which answers `cancelled` (channel `search`). `invalid_argument` without a word; `not_initialized` ("No vault is open."); `unsupported` ("Search isn't available: the catalog couldn't be opened.", or "… is behind; open the vault again." after a failed write); `sqlite` ("… can't be read."). |
| `open_url` | `{ url }` | Open a link in its default app (the browser, the email app). Only `http://`, `https://`, `mailto:` and `tel:` links, else `invalid_argument`: anything else could start a program or open a file. `null` once the shell has taken the link, or the shell's error ("Could not open …"). An `id:` link never reaches the host (`editor.md#links`). |
| `open_file` | `{ id }` | Open the document's original (`vault.md#document`; an email's attachment) in its default app once the handler has returned. Only a PDF or an image (`.pdf`, `.png`, `.jpg`, `.jpeg`, `.webp`), the types the app takes in, else `invalid_argument` ("… isn't opened from the app: only PDFs and images are."): any other could run a program (`open::may_open`). `null`, or the shell's error ("Could not open …"); `not_found` without an original, or with its file gone. |
| `show_file` | `{ id }` | Show the entity's file in the file manager once the handler has returned, picked out in its folder (Explorer; on Linux the file manager GTK hands it to, where it can). `null`, or the shell's error ("Could not show the file in its folder."); `not_found` without the entity, or with its file gone. |

### Document commands <a id="documents"></a>

Host module: `documents.rs`. The page side is `saving.md`.

| Command | Args | Reply and pushes |
|---|---|---|
| `load_doc_content` | `{ id }` | A document's content for an editor, once its file was looked at (`saving.md#conflicts`). What was taken in is pushed first (`entity`, `content`, `entity_deleted`). `ok {source, html}`: the markdown body and its `to_html` rendering, `html` empty for a YAML record; with `conflict: {id, changed}` too if the app's own saved edits were written over; or `ok {gone: true}` if the entity left the vault (its file gone, or its `id` changed by hand), after `entity_deleted`, or if the open vault doesn't hold it (the page asked before it heard that another vault opened). |
| `save_doc_content` | `{ id, markdown, overwrite? }` | Save an editor's markdown (`serializeMarkdown(root)`), written only if the content or the frontmatter differs from the file. `ok {source, html}` after every successful save, also when nothing changed: `source` is the body now on disk, `html` its rendering. `ok {conflict: {id, changed}}` if the file changed outside the app since it was last read or written, nothing written: `changed` is its modified time now (ISO 8601), empty if it was deleted. `overwrite: true` (Use ours) writes over the changed file, or as the deleted file again. The host holds a refused save (`saving.md#held-saves`). A failure in the host's words ("Could not save the document."). An event Google keeps as it is (`calendar.md#two-way-sync`) is refused, `not_writable`. A step; the saves of one editing session, its group, are one (`saving.md#undo`). |
| `check_files` | `{ ids }` | The documents in an editor without unsaved edits, once the window is active again: changes made outside the app are taken in and pushed (`entity`, `content`, `entity_deleted`), then `ok {taken_in, conflicts: [{id, changed}]}`. `taken_in`: entities were taken in or removed, so the panel is rebuilt; each conflict replaced the app's own saved edits. An id the open vault doesn't hold is left out, as for `load_doc_content`. |
| `set_editing` | `{ ids }` | The documents in edit mode now, all of them, sent whenever the list changes and after the save that ends an edit (`saving.md#edit-mode`), a new entity among them until its card is left: one left untouched is taken back, with `entity_deleted`, before the answer (`saving.md#new-entries`). `null`. |

### Structural commands <a id="structure"></a>

Host module: `structure.rs`. Each pushes the `entity` / `entity_deleted`
events of what it wrote, then answers `ok {id}` with the id below, or
`ok {conflict: {id, changed}}` when a file changed outside the app and
nothing was written, or an error: `not_writable` when an entity to rewrite
has no file, is read-only or has broken frontmatter, `not_found`,
`wrong_kind` (a project or thread that isn't one), …. The rules are
`panel.md#saving-structure`.

| Command | Args | Does | Answer `id` |
|---|---|---|---|
| `create_entity` | `{ roles, title, date?, projects?, labels?, linked_to?, content?, classification?, fields? }` | Make an entity: `roles` are its frontmatter blocks, e.g. `{"task": {"status": "todo", "due": "2026-10-09"}}`, and decide its type — a document, task, event, contact, list or record; anything else is `invalid_argument`, as are an event without `start`, a non-project in `projects`, a `linked_to` that isn't in the vault, a `subtask-of` that isn't a task or is a subtask itself (`vault.md#task`), a message block naming threads, a `list` that isn't a task list, and an event in a calendar or a task in a list read-only in Google (`calendar.md#two-way-sync`, `tasks.md#two-way`). Written with `created: {}` into its type's folder (`vault.md#vault-layout`), a list or record as YAML without `content`; `date` is an event's start, else the one given, else now; `classification` its own (`vault.md#metadata`); `fields` its own fields by path, a record's keys (`vault.md#record`), as `edit_entities`' `fields` take them, `invalid_argument` if they reach more. With an empty `title` it has no `title` key and is new until its card is left (`saving.md#new-entries`). | the new entity |
| `duplicate_entity` | `{ id, title, calendar? }` | A copy of the document, task, event, list or record `id` as a new entity made here (`created`), titled `title`, in the folder `create_entity` makes its type in. It has the entity's projects, labels, link, classification, own fields and body, but not its star, its place in the archive, its threads or its original file. It is dated now, an event its start. A task is `todo`, in the same list unless that is read-only in Google; an event is in `calendar` (none without one), without guests and exceptions, and not cancelled. Another type is `wrong_kind`, an entity the host can't write `not_writable`, a `calendar` that isn't one or is read-only in Google `invalid_argument`. Known as new until its card is left (`saving.md#new-entries`). A step (`saving.md#undo`). | the copy |
| `create_thread` | `{ title, members }` | A thread with these members, without projects of its own (`vault.md#thread`); its file goes beside its first member. | the new thread |
| `join_thread` | `{ id, thread }` | Make `id` a member of `thread`. | the thread |
| `leave_thread` | `{ id, thread }` | Remove `id` from `thread`; a thread left with fewer than two members dissolves: the other member leaves too, and the thread's file goes to `.trash`. | the thread |
| `create_project` | `{ title, project? }` | A project titled `title`, as a markdown file in `Projects/`, its block `project` (`vault.md#project`: a blueprint's, else empty). | the new project |
| `set_project` | `{ id, project }` | The project `id`'s block as given (`vault.md#project`); `not_found` for an entity that is no project. A step (`saving.md#undo`). | the project |
| `join_project` | `{ id, project }` | Make `id` a member of the project; nothing if it already is. | the project |
| `leave_project` | `{ id, project }` | Remove `id` from the project. | the project |
| `set_title` | `{ id, title }` | Set the title of any entity; an empty title removes the `title` key. The file's name follows it (`vault.md#filenames`). An event Google keeps as it is is refused, `not_writable`. | the entity |
| `set_starred` | `{ id, starred }` | Star or unstar any entity; unstarring removes the key. | the entity |
| `set_archived` | `{ id, archived }` | Archive any entity, or take it out of the archive; unarchiving removes the key. | the entity |
| `set_labels` | `{ id, labels }` | Set the labels of any entity: each trimmed, empty ones dropped, a repeated one kept once; none removes the key. | the entity |
| `set_link` | `{ id, to }` | Set the `linked-to` of any entity to `to`, another entity in the vault (not `id`); `null` removes the key. | the entity |
| `set_transaction_link` | `{ id, transaction, to }` | Set the `linked-to` of the transaction `transaction` of the statement `id` (`vault.md#statement`) to `to`, another entity in the vault (not the statement); `null` removes the key; the statement is written. `invalid_argument` for a transaction the statement doesn't have, or another `to`. A step (`saving.md#undo`). | the statement |
| `unpair_transfer` | `{ id, transaction }` | The transaction `transaction` of the statement `id` and its other half (`transfer`, `vault.md#statement`) are no transfer any more: the key is removed from both, and both statements are written; a transaction without a pair is left as it is. `invalid_argument` for a transaction the statement doesn't have. A step (`saving.md#undo`). | the statement |
| `pair_transfer` | `{ id, transaction, other: { id, transaction } }` | The transaction `transaction` of the statement `id` and the transaction `other.transaction` of the statement `other.id` are a transfer's two halves: each one's `transfer` (`vault.md#statement`) names the other, and both statements are written. `invalid_argument` for a transaction the statement lacks, a pending one or one that is a half already (`transaction`), or two whose amounts aren't opposite or that are in the same account (`other`); `not_writable` for a statement the host can't write. A step (`saving.md#undo`). | the statement |
| `edit_entities` | `{ ids, change }` | One change to every entity named, each written as its own vault edit: `change` is `{type}` (a document's, or a mail's beside its `email` block), `{date}` (any entity's but an event's, whose date is its start), `{task: {status}}`, `{task: {due}}`, `{task: {assignee}}` or `{task: {list}}` (a task's; its list, a task list entity or null, only while Google doesn't have the task, its subtasks along with it: `tasks.md#two-way`), `{event: {…}}` (an event's fields by the block's keys, `vault.md#event`: `type`, `by`, `from`, `to`, `place`, `booking`, `work`, `start`, `end`, `tz`, `end-tz`, `location`, `status`, `schedule`, `calendar` (another calendar entity, a move: `calendar.md#two-way-sync`); those given change, a start also the entity's `date`, a recurring event's times every occurrence; an empty or null `schedule` makes it a single event), `{calendar: {work-of}}` (a calendar's), or `{fields: {path: value}}`, an entity's own fields by path (`vault.md#record`); a null or empty value removes the key. A key the event's or the calendar's block doesn't know is `bad_request`, as the change doesn't decode. Refused with nothing written (`invalid_argument`): an empty task status, a status other than `confirmed` or `tentative`, a type other than `journey`, `stay`, `activity` or `layover`, a start removed, a schedule that isn't one RRULE with a FREQ beside EXDATE and RDATE lines, no field at all. A status becoming `done` writes `task.done` (now), leaving it removes it. The answer is `ok {changed: [id], skipped: [{id, reason, changed?}]}` instead: what was written, and what wasn't, with the error code a single command would answer — `changed_outside` (with `changed`, as in a conflict), `not_writable`, `not_found`, `read_only_in_google` for an event change of what it syncs (its times, zones, place, status, schedule, calendar) where Google keeps it as it is, its calendar read-only in Google or its kind one Google keeps (`calendar.md#two-way-sync`), and for a task change of what it syncs (its due day, its list, into Done or out of it) in a list read-only in Google, or into such a list (`tasks.md#two-way`), `move_refused` for a move of a synced event but between two-way calendars of one Google account, or of another into a read-only one, or `invalid_argument` for a change the entity can't take (a task's field on a non-task, a type on what isn't a document or a mail, a date on an event, a calendar that isn't a calendar entity, a synced event's calendar removed, a list that isn't a task list entity, the list of a task Google has, an end before its start, a timed schedule without a zone, a day's end to a time's start or the other way round, fields that lead nowhere, don't read, or reach its id, title, date, labels, projects, link, flags, source, threads, conversation, project or event block, or a message block but its `sender` and `recipient` (`vault.md#message`), where it isn't a mail's, or an email block). An entity the change leaves as it was is in neither list. | — |
| `delete_entity` | `{ id }` | Move `id`'s file to `.trash`; every thread it leaves with fewer than two members dissolves. A task's subtasks are deleted with it (`vault.md#task`). A project's members (threads included) leave it first; if one of them is read-only or changed outside the app, nothing is written. Threads can't be deleted this way, nor an event or a task Google keeps as it is, or a task with such a subtask (`not_writable`). | — |
| `reload_entity` | `{ id }` | Read the file again and take in what it holds (the conflict dialog's Use theirs): pushes `entity` and `content`, or `entity_deleted` if the file is gone or holds another entity's `id` now (a copy, left out as an indexing leaves it). | the id the file has now; none if it is gone or a copy |

### Undo and redo

Host module: `undo.rs`. Each edit of the commands above is a step
(`saving.md#undo`).

| Command | Args | Does | Answer |
|---|---|---|---|
| `undo` | `{ group? }` | Take the last step back: pushes what it wrote (`entity`), and says what it did (`notice`, level info), or that its files changed since (level error; the step is dropped). With `group`, only a last step of that group (`step`, a notice's Undo, `saving.md#undo`); another one said instead ("Not undone: other changes came after it"). | `true` if a step was taken back, else `false` |
| `redo` | — | Do the last step undone again, in the same way. | `true` if a step was done again, else `false` |

### Jobs and closing

Host modules: `jobs.rs`, `close.rs`, `api.rs` (`page_error`).

| Command | Args | Reply and pushes |
|---|---|---|
| `cancel_job` | `{ id }` | Stop the job `id`: its requests are cancelled and it ends through its `job` events — an email fetch at once, writing nothing more; a calendar sync once it has recorded what it already did; the reading of scans with the files left `stopped`. `null` once the stop is under way; `not_found` for a job that isn't running, `unsupported` for an indexing or a statements import. |
| `pause_job` | `{ id }` | Pause the job `id`, which asks a model (`pausable`): the item under way is finished, and no other starts until `resume_job` (`architecture.md#jobs`). `null`; `not_found` for a job that isn't running, `unsupported` for one that can't be paused. |
| `resume_job` | `{ id }` | Go on with the paused job `id`, with its settings and account as they are now (`architecture.md#jobs`); paused again, with why, if the pick is still refused. `null`; `not_found` for a job that isn't running. |
| `page_error` | `{ message, at? }` | An error the page didn't expect, an exception or a rejection that isn't a failed call (`ui.md#status-bar`), logged with `at`, where it was thrown (its stack's first frame). `null`. |
| `close_ready` | `{ id, ready }` | The page's answer to the `close` event `id`, sent once every save it sent is answered (`saving.md#closing-the-app`): `ready` closes the window; not ready keeps it. An answer to an earlier close changes nothing. `null`. |

### Trash commands <a id="trash"></a>

Host module: `trash.rs`. `vault.md#trash`.

| Command | Args | Reply and pushes |
|---|---|---|
| `list_trash` | — | The files in `.trash/`, newest first: `ok {items: [{path, id?, kind, title, type?, date?, error?}]}`. `path` is relative to `.trash/` and names the file in the commands below; `id` is missing for a file without one, `error`, a text, says why a file couldn't be read, or what is wrong with its frontmatter. |
| `restore_entity` | `{ path }` | Move the trashed file back to where it was: pushes `entity` (a document, thread or project alike), then `ok {id}`. `file_exists` if a file is in that place or an entity with its `id` is in the vault, `invalid_path` for a path that leaves `.trash/`, `file_not_found` if it isn't there; each in the host's words ("Could not restore …"). |
| `delete_trashed` | `{ path }` | Delete the trashed file for good: `ok {}`; the errors as for `restore_entity` ("Could not delete … for good."). |
| `empty_trash` | — | Delete every file `list_trash` lists for good, and the folders this leaves empty: `ok {}`. |

### Google account commands <a id="google"></a>

Host module: `google.rs`, `google/oauth.rs` (the client), `calendar/sources.rs` (the calendars), `tasks/sources.rs` (the task lists), `accounts.rs` (both kinds). `accounts.md`.

| Command | Args | Reply and pushes |
|---|---|---|
| `connect_google` | `{ account?, levels }` | Connect a Google account (no `account`) or reconnect one, asking for `levels` (`{"email": "read", "calendar": "full", …}`, each `off`/`read`/`full`). The browser opens for the sign-in (loopback redirect, 5-minute limit); a new connect replaces the pending one, which answers `cancelled`, and so do `cancel_connect` and opening another vault. Reconnecting keeps the account's id and must sign in as the same email (`wrong_account`); a new connect of an email the vault has updates that account. Pushes `account`, then `ok {id}`. Else `timeout` or `denied` (the sign-in), `not_found` (no such account, or it was removed meanwhile), `not_initialized` (no vault is open to keep it in), `unsupported` (no OAuth client: none in the build, or none of the user's own yet, `accounts.md#design`). |
| `cancel_connect` | — | Abandon the pending sign-in, if there is one: `null`; the connect answers `cancelled`. |
| `set_google_client` | `{ id, secret }` | The user's own OAuth client (`accounts.md#own-client`), in a build without one of its own: checked with Google first, then kept in `google.client`, replacing the one before; a newer one supersedes a check under way, which answers `cancelled`. Pushes `google_client`, then `null`. Else `invalid_argument` (an id that doesn't end in `.apps.googleusercontent.com`, no secret), `http` (Google doesn't know the client, or its secret is wrong), `unsupported` (a build with its own client). |
| `load_google_client` | — | As `set_google_client`, with the client from the file Google hands out, picked in a dialog owned by the main window: a Desktop app's (`installed`); a web application's is `unsupported`, a file that isn't one `invalid_file_type` or `serde`. `null` when the dialog was cancelled too. |
| `list_calendars` | `{ account }` | The account's calendars: `ok {calendars: [{id, name, color, primary, access}]}`, the primary calendar first, then by name; `access` is Google's for the account (`accounts.md#google-file`). Checked calendars take their current names, colors and access, and one without a calendar entity in the vault gets it (`calendar.md#syncing`): `entity` for each made, then `account` if the list changed any, are pushed first. `not_found`, `not_connected`, `unsupported` while the user's own client isn't given ("Add your Google client first."), or the request's error. |
| `set_calendar_source` | `{ account, calendar: {id, name, color, access}, selected }` | Check or uncheck a calendar as a source, stored in the account file; one checked gets its calendar entity, if the vault has none (`calendar.md#syncing`). Pushes `entity` for one made, `account` (also when nothing changed), then `null`. |
| `list_task_lists` | `{ account }` | The account's task lists: `ok {lists: [{id, name}]}`, in Google's order. Checked ones take their current names, and one without an entity in the vault gets it (`tasks.md#syncing`): `entity` for each made, then `account` if a name changed; the errors as `list_calendars`'. |
| `set_task_list_source` | `{ account, list: {id, name}, selected }` | Check or uncheck a task list as a source, stored in the account file; one checked gets its entity, if the vault has none. Pushes `entity` for one made and for the account's others, whose `access` may have changed, `account` (also when nothing changed), then `null`. |
| `disconnect_account` | `{ account }` | Either kind: a Google account's token is revoked at Google (best effort) and deleted, an AI account's key deleted; the account file stays, marked `disconnected` (`accounts.md#connection`). Pushes `account`, then `null`; a token or key file that can't be deleted fails the request after `account` all the same. |
| `remove_account` | `{ account }` | Forget an account that isn't connected (`disconnected` or `reconnect`; an Ollama account in any state): its file and secret are deleted. Pushes `account_removed`, then `null`; `unsupported` for a connected account. |

### AI account commands <a id="ai"></a>

Host module: `ai.rs`. `accounts.md`.

| Command | Args | Reply and pushes |
|---|---|---|
| `connect_ai` | `{ account?, provider?, key?, address? }` | Check and store a key or an address: for a new account of `provider` (`anthropic`, `openai`, `mistral`, `gemini`, `ollama`; no `account`), or for `account`; what is left out stays. A key provider given no key, whose account has none either (a new one, a disconnected one), takes the key of its environment variable, which is never stored (`accounts.md#env-keys`). The check lists the provider's models with the new values; only if it works is the account created or updated. Pushes `account`, then `ok {id, models}`, the models as for `list_ai_models`. A failed check answers its error (`http`, `network`, `timeout`, …) with a `text` worded for the page ("The key was rejected: …", "Ollama isn't reachable at … Is it running?"), with nothing stored. A newer `connect_ai` supersedes a running one, which answers `cancelled` (channel `connect_ai`), and so does opening another vault. Else `invalid_argument` (no provider for a new account, no key for a key provider, none in the environment either), `not_found`, `not_initialized` (no vault is open to keep it in). |
| `list_ai_models` | `{ account }` | `ok {models: [{id, name, context_window, price: {input, output} \| null}]}`, the price in USD per million tokens (0 for a local Ollama, null if unknown). Pushes `account` first: an Ollama account's status follows the listing. A failed listing answers as a failed `connect_ai` check; `not_connected` for a key provider without its key, `not_found`. |
| `set_ai_settings` | `{ account, offered?, spend_limit?, context_length? }` | Only the fields given change: `offered` replaces the models offered in the pickers, `spend_limit: null` removes the limit, `context_length` is an Ollama account's, in tokens, or `"ollama"` for Ollama's own setting. Pushes `account`, then `null`; `invalid_argument` for a limit that isn't above 0, a length under 16,384 or another provider's, `not_found`. |

### Watch commands <a id="watches"></a>

Host module: `watches/folders.rs`. `import.md#folder-watches`.

| Command | Args | Reply and pushes |
|---|---|---|
| `create_watch` | `{ type, folder, patterns?, collect?, account?, new_account? }` | Create a folder watch in the open vault; the page fills in the type's defaults. The folder must exist once its `%VAR%`s are expanded (on Linux `~` and `$NAME`s); a `statements` watch's may be left out, to be set later (`set_watch`). An empty name shows the folder's; patterns are trimmed, without empty entries and repeats. A `statements` watch imports into `account`, a bank account no other watch has, or into `new_account` `{title, number, type, bank?}`, written first into `Accounts/` with those fields, trimmed (its `entity` pushed); `type` is `checking`, `savings` or `credit-card`. Written to the first free `.avelor/watches/watch_<type>[_n].yaml`, enabled and added now. Pushes `watch`, then `ok {id}`. Else, with no watch stored: `invalid_argument` ("Enter a folder.", "Another watch imports into that bank account.", "Choose the bank account." for neither or both of `account` and `new_account`, "Enter the account's name.", "Enter the account's number.", "Choose the account's kind."), `file_not_found` ("There's no folder at …"), `not_found` (the account isn't a bank account of the vault), `not_initialized` (no vault is open to keep it in), or the failed save's error. |
| `set_watch` | `{ watch, name?, folder?, subfolders?, patterns?, collect?, models?, analysis?, keep_original?, pair_transfers?, enabled? }` | Only the fields given change: a new folder is checked as in `create_watch` (an empty one refused, also for a statements watch), `name: ""` removes the name, `patterns` replaces the list; `models` (`{step: {account, model}}`) sets the picks of the steps it names (`read` for reading the files), the others keep theirs; `analysis` (`{level, model?}`) replaces the analysis, as given; a pick is checked when it is used (`accounts.md#model-choice`); `pair_transfers` switches a statements watch's Pair transfers step (`import.md#statements`). Pushes `watch`, then `null`; `not_found`, or the check's or the save's error, with nothing changed. |
| `remove_watch` | `{ watch }` | Delete the watch's file; what it imported stays in the vault. Pushes `watch_removed`, then `null`; `not_found`. |
| `pick_folder` | `{ title, full? }` | Show the folder picker, headed `title`, owned by the main window: `ok {path}`, the folder chosen, under the user's profile as `%USERPROFILE%\…` (on Linux `~/…`), its whole path if `full` (New vault's sheet); `path` is null if the dialog was cancelled. |

### Scan commands <a id="scans"></a>

Host module: `scans.rs`. `import.md#import-scans`.

| Command | Args | Reply and pushes |
|---|---|---|
| `scan_list` | `{ watch }` | List the files of any watch on a worker: `ok {listed, files: [{ file, size, taken, modified, in_vault, read: { words, title, encrypted? } \| null, status: "queued"\|"reading" \| null }], job}`, by when they were taken. `file` is the path relative to the watch's folder; `modified` tells a changed file (and its preview) from the one before; `in_vault` the document it was imported into, or null; `read` what it read to, if it was read and hasn't changed since; `status` where a running read has it; `job` the job reading this watch's files, or null, so a page opened again can stop it. `not_found` (also when the watch was removed meanwhile), `file_not_found` ("There's no folder at …"). |
| `scan_read` | `{ watch, files, again? }` | Read `files` one after the other through `reader.rs` (`import.md#reading-pdfs`), images and scanned pages with the model the watch picked for reading (its `models.read`, `accounts.md#model-choice`), as a job ("Reading scans · <watch>", "Reading PDFs · <watch>"): a file of another type than the watch's fails ("Only PDF files can be read."), a `scan_page` event per file, the job ending with its summary, then `account` (its spending). Files read before and unchanged are answered at once, unless `again`. One read at a time: a request for the watch being read adds to it, and the files not read yet take the watch's pick as it is now. Once the spend limit is reached, the read stops before the next file (`accounts.md#model-choice`), the files left `stopped`. `ok {job}`, null if every file was read before; `cancel_job` stops it. Refused: `unsupported` (another watch is being read), `not_found` (the watch is gone), `not_connected` (no AI account, or the picked model's account has no key), `invalid_argument` (no model picked, its account gone, or the model no longer offered), `spend_limit` (its account has reached its monthly limit). A PDF watch isn't refused for its pick: it reads on without a model, and a scanned page fails with the refusal's words. Refused too while the watch's analysis is on without a model that works (the analysis pick's error and words). |
| `scan_previews` | `{ watch, files }` | A `scan_preview` event per file, in that order. Previews made before (of the files as they are now) come at once; the others are made on a worker. A newer request stops what is left of the one before. `null` once the work is queued; `not_found`. |
| `scan_open` | `{ watch, file }` | Open the file in its default app (the image viewer) once the handler has returned; only a file inside the watch's folder, else `invalid_path`, and only a PDF or an image, as for `open_file`. `null`, or the shell's error ("Could not open …"); `not_found`. |
| `scan_import` | `{ watch, docs: [{ title, files, replace? }] }` | Write each document into `Scans/` (`import.md#import-scans`), one of one file with the file beside it if the watch keeps originals, one of several images (JPEG, PNG) a PDF of them (an encrypted PDF always keeps its file); `title` is the user's, empty for the one proposed; `replace` the document in the vault whose pages these are, read again: its text is replaced (only with all of its pages), its frontmatter kept. A document that can't be written is named in `failed`. Pushes `entity` per document, then `ok {imported: [{ files, id }], failed: [{ files, error }]}`; `not_found`. With the watch's analysis on, the documents written and replaced are then analysed as a job (`email.md#analysis`), a title given kept; refused as `scan_read` is while the analysis has no model that works. |

`scan_read` and `scan_import` refuse a statements watch (`unsupported`):
its files go into its account (`#statements`).

### Statement commands <a id="statements"></a>

Host module: `bank.rs`. `import.md#statements`.

| Command | Args | Reply and pushes |
|---|---|---|
| `statements_import` | `{ watch }` | Import the statements watch's files that aren't in the vault (by the origins of the account's statements, whichever watch imported them) into its account, as a job ("Importing statements · <account>"): listed and read on a worker, then written the oldest first, each a statement in `Accounts/`, but a file without a transaction the account lacks; the older statements whose pending transactions a newer one replaces, the other accounts' statements holding a new transfer's other half and the account (its balance, its currency) are written too. An `entity` per entity written; the job's summary counts the statements, transactions, pending transactions, transfers paired, transactions put into a recurring payment (`import.md#statements`) and those in the vault already ("No new statements"), and names each file left out (not a statement, another account's), each whose balances don't add up, and each later write that failed (an older statement, the transfers' halves, the balance). `ok {job}`, at once; the job can't be stopped. Refused: `not_found` (the watch is gone, or its bank account isn't in the vault), `unsupported` (not a statements watch), `invalid_argument` ("Choose the folder of the account's statements first."). |
| `set_bank_account` | `{ entity, bank?, number?, type?, holder? }` | Change the bank account's fields given; an empty `bank`, `number` or `holder` removes it; `type` is `checking`, `savings` or `credit-card`, `holder` a contact of the vault (`@<uuid>`) or a name. Answered as a structural command (`#structure`): `entity`, then `ok {id}` (the account) or `ok {conflict}`. `not_found` (no bank account with that id), `invalid_argument` (another `type`). A step (`saving.md#undo`). |
| `create_recurring_payment` | `{ title, recurring_payment, linked_to?, projects?, labels? }` | A new recurring payment (`vault.md#recurring`) in `Accounts/`, titled `title`, its role `recurring-payment`, dated its `from`, linked to `linked_to` (the contract or policy it comes from). Host module: `recurring_payments.rs`. Answered as a structural command: `entity`, then `ok {id}`. `invalid_argument` names what is missing or wrong: `title`, `account` (not a bank account of the vault), `every` or `amounts` (empty), `from`, `vary` (negative), `linked_to` (not in the vault). A step (`saving.md#undo`). |
| `set_recurring_payment` | `{ id, recurring_payment }` | The recurring payment `id`'s role as given, checked as `create_recurring_payment` checks it. Answered as a structural command; `not_found` for an entity without the role. A step (`saving.md#undo`). |
| `set_transaction_recurring_payment` | `{ transactions: [{ id, transaction }], to }` | Put the transactions named (the transaction `transaction` of the statement `id`) into the recurring payment `to`, a recurring payment of their statement's account, or with `null` take them out (their `recurring-payment`, `vault.md#statement`); each statement is written once. Answered as a structural command, the first statement's change. `invalid_argument` for a transaction a statement doesn't have, or another `to`. A step (`saving.md#undo`). |

### Email commands <a id="email"></a>

Host module: `email.rs`. `email.md`. The errors of every `email_*`:
`not_found` (no such account), `not_connected`, `unsupported` while the
user's own client isn't given, and Gmail's (`http`, `network`, …) in the
host's words ("Searching failed."), the error in the log.

| Command | Args | Reply and pushes |
|---|---|---|
| `email_labels` | `{ account }` | The account's own Gmail labels: `ok {labels: [{ id, name }]}`, by name. |
| `email_search` | `{ account, filter }` | `ok {matches: [{ id, in_vault }], truncated, headers}`: every match's Gmail id, newest first (at most 2000; `truncated` if there are more), `in_vault` if an entity from this account names it as `gmail-id`, and the first page's `headers` (as `email_headers`). A newer `email_search` or `email_headers` supersedes a running one: its work is aborted and it answers `cancelled` (channel `email-preview`). |
| `email_headers` | `{ account, ids }` | The preview headers of up to 50 emails, a page: `ok {headers: [{ id, date, from, subject, in_vault }]}`, `in_vault` also by Message-ID from any source. Supersedes like `email_search`. |
| `email_fetch` | `{ account, ids, replace?, filter?, auto_update? }` | Fetch the emails `ids` into `Email/` as a job, `ok {job}` once it started; `filter` and `auto_update` are remembered in the account first. With the account's analysis on, or its attachments read (`set_fetch_email`), their picks are checked before anything is fetched (`accounts.md#model-choice`): refused, the fetch answers the refusal (`invalid_argument`, `not_connected`, `spend_limit`) and nothing is fetched; else the attachments it saved are read after it (with those of a replaced email still without text), then the emails it created are analysed, and the attachments read (`email.md#analysis`). An email already in the vault (by Gmail id from this account, else by Message-ID) is skipped — without a download if its Gmail id is known — or has its body replaced if its id is in `replace`. With `attachments` enabled, each email written (new or replaced) gets the attached files it doesn't have yet, each a document in `Attachments/`. Every email and attachment written arrives as `entity`, a replaced body also as `content`; each failed email as a `notice`; at the end `account` (`last_sync`, and `email.last_fetch` if all were fetched and none failed), then the job's end with the summary ("3 new · 1 skipped · 2 attachments"). One fetch at a time: `unsupported` ("Another fetch is still running."). |
| `set_fetch_email` | `{ account, analysis?, attachments? }` | Change what Fetch email does with the account's new emails: `analysis` (`{level: "off"\|"lite"\|"medium", model?: {account, model}}`) and `attachments` (`{enabled, patterns, max-size, read?, models?: {read: {account, model}}}`, `email.md#attachments`), each replaced as given; their picks are checked by `email_fetch`. Pushes `account`, then `null`; `not_found`, or the failed save ("Could not save the account."). |
| `set_email_sync` | `{ account, enabled?, filter?, analysis?, attachments? }` | Change the account's email auto-sync (`email.md#email-auto-sync`): `filter` replaces its filter, without dates (`since`, `after`, `before` are dropped); `analysis` replaces its analysis, as given (its pick is checked when a run has new email); `attachments` replaces its attachments, as given (their reading's pick is checked when a run saved files); `enabled: true` starts it from now; `enabled: false` keeps the filter. Pushes `account` (its `email.auto_sync`), then `null`; `not_found`, or the failed save ("Could not save the account."). |

### Calendar commands <a id="calendar"></a>

Host module: `calendar.rs`. `calendar.md`.

| Command | Args | Reply and pushes |
|---|---|---|
| `calendar_sync` | `{ account, calendar }` | Sync the checked calendar `calendar` (Google's id) as a job (`calendar.md#syncing`), `ok {job}` once it started. Every entity written arrives as `entity`, a changed body also as `content`; each failed event as a `notice`; at the end `account` (`last_sync`), then the job's end with the summary ("3 new · 1 updated") or why it failed. Stopped (`cancel_job`), it still records what it did. Refused before any job: `unsupported` while another sync runs ("Another calendar sync is still running.") or for an account without calendar access, as while the user's own client isn't given, `not_found` (no such account), `not_connected`, `invalid_argument` for a calendar that isn't one of the account's sources. |
| `set_calendar_sync` | `{ account, calendar, enabled }` | Switch the auto-sync of the account's checked calendar on or off (`calendar.md#auto-sync`), stored in the account file (`auto-sync: true`); switched on, the calendar is due at the clock's next tick. Pushes `account` (its `calendars[].auto_sync`), then `null`; `not_found`, `invalid_argument` for a calendar that isn't one of the account's sources, or the failed save ("Could not save the account."). |

### Task list commands <a id="tasks"></a>

Host module: `tasks.rs`. `tasks.md`.

| Command | Args | Reply and pushes |
|---|---|---|
| `task_list_sync` | `{ account, list }` | Bring the changes of the checked task list `list` (Google's id) into the vault, and with Full access the vault's to Google (`tasks.md#two-way`), as a job (`tasks.md#syncing`), `ok {job}` once it started. Every entity written arrives as `entity`, a changed body also as `content`, a task trashed as `entity_deleted`; one that couldn't be written, here or in Google, as a `notice`; stopped, it records what it wrote so far; at the end `account` (`last_sync`), then the job's end with the summary or why it failed. Refused before any job as `calendar_sync` is, for an account without tasks access or a list that isn't one of its sources. |
| `set_task_list_sync` | `{ account, list, enabled }` | Switch the auto-sync of the account's checked task list on or off (`tasks.md#auto-sync`), stored in the account file (`auto-sync: true`); switched on, the list is due at the clock's next tick. Pushes `account` (its `task_lists[].auto_sync`), then `null`; refused as `set_calendar_sync` is. |

### Contacts commands <a id="contacts"></a>

Host modules: `google/contacts.rs`, `contacts.rs` (`contacts_merge`,
`contacts_tidy`),
`contacts/photos.rs` (the photos). `accounts.md#contacts`.

| Command | Args | Reply and pushes |
|---|---|---|
| `contacts_read` | `{ account }` | The account's contacts, read on a worker: `ok {read, labels, people, gone, circles, no_label}`; `labels` the names of the user's labels that hold a contact; `people` each contact as `{resource, etag, title, contact, text, labels, e164, birthday_without_year, photo, in_vault, seen}`: Google's `resource` name and `etag`, the contact in the vault's shape (`accounts.md#contacts`; `title` empty without a name), Google's note as `text`, its labels' names, `e164` each phone's E.164 form by the phone as written, where Google could read it, whether Google holds a birthday without a year, `photo` the URL of its own photo (not the letter Google draws for one without) or null, `in_vault`, the id of the contact an earlier import of the account wrote, and `seen`, whether this version of it was reviewed (`accounts.md#contacts`); `gone` each contact of the vault linked to the account whose contact Google deleted, as `{id, title}`; `circles` and `no_label`, what the last import kept (`accounts.md#google-file`). Refused: `not_found`, `not_connected`, `unsupported` without contacts access ("The account has no contacts access.") or while the user's own client isn't given; a People API off in the Cloud project says so ("Turn on the People API in your Google Cloud project."); else Google's error. |
| `contacts_import` | `{ account, circles, no_label, create: [{resource, etag, title, contact, text, photo?}], merge: [{id, resource, etag, title?, add, text, photo?}], seen, unlink, trash }` | Write the picked contacts into `Contacts/` as one step to undo ("Imported 3 contacts from Google"): each of `create` a new contact, unless an earlier import of the account wrote it; each of `merge` into the vault's contact `id`, `add` holding the entries and fields it takes (`accounts.md#contacts`); each of `unlink`, the ids of contacts deleted in Google that are kept, loses its links to the account; each of `trash` goes to the trash. Either only for a contact linked to the account. A `photo`, the URL `contacts_read` gave, is downloaded first, on workers, and becomes the contact's photo (`vault.md#contact`), a merged contact's only if it has none; one that can't be had is left out. Then `circles`, `no_label` and `seen`, the `etag` of every contact of the read by its `resource`, are kept in the account file. Every contact written arrives as `entity`; `ok {created, merged, unlinked, trashed, failed}`, `merged` counting the contacts it changed, `failed` the `resource` of each one not written (no title, no contact, changed outside the app) or the `id` of one not unlinked or moved. `not_found` for no such account. |
| `set_contacts_sync` | `{ account, enabled }` | Switch the account's contacts auto-sync on or off (`accounts.md#contacts-sync`), stored in the account file (`contacts.auto-sync`); switched on, it reads at the clock's next tick. Pushes `account`, then `ok`. `not_found` for no such account. |
| `contacts_merge` | `{ keep, other, title?, take, photo? }` | Merge the contact `other` into the contact `keep` as one step to undo ("Merged Gus P into Gus Pappas"). `keep` takes the entries of `take` it lacks and the fields `take` sets, its circle too (its type is ignored), and `title` if given, and with `photo` the other's photo (`vault.md#contact`); then the other's projects, labels and ID documents, its text below its own, and its Google links of the same account (`accounts.md#contacts`). `other` and the contacts merged into it become `keep`'s `merged` (`vault.md#contact`), and `other` goes to the trash. Pushes `entity` and `content` for `keep`, `entity_deleted` for `other`; answers as a structural edit (`#structure`), `ok {id}` the id of `keep`. Refused: the same contact twice (`invalid_argument`), another entity (`wrong_kind`), an id that is only an alias (`not_found`), an `other` that can't go to the trash (`not_writable`). |
| `contacts_tidy` | `{dry?}` | Name the kept contact wherever a contact merged into it is named (`vault.md#contact`), as one step to undo ("Tidied up merged contacts"): in every entry Avelor can write, each string of its frontmatter that is such an id, whole, or holds one as an `id:` link or an `@` mention, whether the app reads its key or not (a fact, a key it keeps unread), but for a contact's `merged`; and each such link and mention in its text. Then each alias no entry names any more leaves its contact's `merged`. One that an entry Avelor can't write names stays, as do those of a kept contact it can't write; one that is an entity's id again, restored from the trash, is only dropped, what names it naming that entity. With `dry`, the same answer without writing anything. `me` (`ui.md#settings`) follows, outside the step. Answers `ok {rewritten, dropped, kept}`, the entries rewritten and the aliases dropped and kept, with `conflict` as a structural edit has it (`#structure`) where a file changed outside the app stopped it. Its undo leaves a source's `by` naming the kept contact: no step holds the source block (`saving.md#undo`). Refused while the vault is read (`not_initialized`). |
| `contact_photos` | `{ ids }` | The photos of those contacts that have one: `ok {<id>: url}`, each a JPEG `data:` URL. |
| `contact_photo_choose` | `{ id }` | A photo for the contact `id`, picked in the system's file picker (images: JPEG, PNG, GIF, BMP, WebP, TIFF, HEIC), then as `contact_photo_set`. Answers as a structural edit (`#structure`); without an `id` if the dialog was cancelled. |
| `contact_photo_set` | `{ id, data }` | The image `data` (its file's bytes in base64, dropped or pasted) made the photo of the contact `id` on a worker (`vault.md#contact`), written over the one it has, as a step to undo ("Changed the photo of Gus Pappas"). Pushes `contact_photo`, and `entity` when the contact's file changed; answers as a structural edit (`#structure`), `ok {id}`. Refused: an image it can't read ("This isn't an image Avelor can read."), another entity (`wrong_kind`), a contact that can't be written (`not_writable`). |
| `contact_photo_remove` | `{ id }` | The photo of the contact `id` removed, as a step to undo ("Removed the photo of Gus Pappas"). Pushes `contact_photo` and `entity`; answers as a structural edit. |

### Chat commands <a id="chat"></a>

Host modules: `chat.rs`, `proposals.rs`. `assistant.md`.

| Command | Args | Reply and pushes |
|---|---|---|
| `chat_open` | `{ id }` | The conversation `id` as the assistant shows it: `ok {conversation}`, the `conversation` event's data; `not_found` if there is no such entity, `wrong_kind` if it is no conversation. The page calls it on the channel `chat-open`. |
| `chat_send` | `{ conversation?, text?, parent?, linked_to?, retry? }` | A user turn: `text` after the message `parent` (none: a first message, or an edited first message beside it), or a new reply to the user message `retry`. Without `conversation` it starts one in `Conversations/`, titled after `text` and linked to `linked_to`. The host checks the model picked for conversations (the vault's settings, `accounts.md#model-choice`) and builds the context (`assistant.md#context`). The user message is written first (`entity`), then `ok {id, conversation}` shows the reply being written; `ai_delta` streams it, `conversation` ends it, and `account` (its spending) follows. While its model looks things up (`assistant.md#tools`), a `conversation` shows each tool call's step line, and an `account` what each call spent before the next. Refused in the host's words, with nothing written: `not_connected` ("For chats, add an AI provider under AI models.", or the picked model's key is missing), `invalid_argument` ("For chats, pick a model.", its account gone, the model no longer offered; "The message is empty."), `spend_limit` ("OpenAI has reached its spend limit of $10.00 this month; raise it under AI models.", or a model without a known price under a limit — no other model is tried), `not_found` (the conversation, the message it follows, or the one to answer again is gone), `wrong_kind` (the one to answer again is a reply), `invalid_argument` ("The message it follows is gone." for a new conversation's first message that follows another; `retry` without `conversation`), `unsupported` ("A reply is still being written."), or the failed write ("Could not save the conversation."). |
| `chat_stop` | `{ conversation }` | Stop the reply being written; what it wrote so far is written as the reply (`status: "stopped"` until the app closes). Pushes `conversation`, then `null`; also `null` when no reply is being written. Opening another vault stops every reply the same way first. |
| `chat_select` | `{ conversation, message }` | Show another branch: the leaf below `message` (following the newest child; a failed reply stands for its question) is written as the conversation's `active` (`vault.md#conversation`). Pushes `conversation`, then `null`; `not_found`, `wrong_kind` (`conversation` is no conversation), or the failed write ("Could not save the branch."). |
| `apply_proposals` | `{ conversation, proposals }` | Make the tasks of the reply's proposals `proposals` (their ids, `assistant.md#proposals`), each linked to what the conversation is linked to, with its projects and its own classification. Pushes `entity` per task, then `null`. `not_found` ("The proposal is gone."; nothing is made), `wrong_kind`, `invalid_argument` (none named, or the vault has an entity with the id: applied already), or the failed write ("Could not save the change."); what was made before a failure stays. A step (`saving.md#undo`). |
| `drop_proposal` | `{ conversation, proposal }` | Take the proposal out of its reply. Pushes `conversation`, then `null`, also when the reply has it no more; `not_found`, `wrong_kind`, or the failed write ("Could not save the conversation."). |

## Events <a id="events"></a>

What the host pushes; the page listens with `rpcOn`.

| Event | Data | Pushed when |
|---|---|---|
| `vault` | `{ state, name, path, total }` | An indexing started, `state` `indexing` (on `ready`, after `switch_vault`), or read every file, `state` `open`: the vault's folder name and path, and the number of files found. Every entity comes in between as an `entity` event, with the indexing's `job` events. A new indexing starts the page's vault over. |
| `vault_settings` | `{ chat_model, classification }` | A vault opened (before its indexing), or its settings changed (`set_vault_settings`): `chat_model` is `{account, model}` or null, `classification` the vault's default. |
| `vault_error` | `{ path, error }` | Something an opening vault holds couldn't be read: a folder or a file of the indexing, which stays out of the index; an account or a watch file (`accounts.md#account-files`, `import.md#watch-files`), told once the indexing has started; or a file whose frontmatter doesn't fit, which is indexed as its body (`vault.md#files`). The indexing's job ends with the count as its summary. |
| `activated` | `null` | The window is active again: the page saves its unsaved edits and looks at the files of the others (`check_files`). |
| `history` | `{ step }` | The mouse's back button (`step` -1) or its forward one (1) was pressed, on Linux, where the web view doesn't give them to the page (`ui.md#back-and-forward`). |
| `close` | `{ id }` | The window's Close (`saving.md#closing-the-app`). |
| `job` | `{ id, label, state: "running"\|"pausing"\|"paused"\|"stopping"\|"done", done, total, summary, waiting?, why?, stoppable, pausable, answered }`, `label`, `waiting` and `why` a text, `summary` a list of them (`localization.md#host-texts`) | A job started, made progress, is pausing (its item under way not done yet), paused, stopping, or ended: an indexing, an email fetch, a calendar sync, a statements import, the reading of scans, the reading of attachments (`email.md#attachments`), an email analysis (`email.md#analysis`). `summary` is an ended job's summary (what it did, what failed, or why it failed; `architecture.md#jobs`); a job that ended without a stop did all its steps (`done` = `total`). `waiting`: what it waits for: its next call to a model on this PC for another (`architecture.md#model-calls`), an email fetch for Gmail's limit (`email.md#fetch-email`). `why`: what paused it, if the user didn't (`architecture.md#jobs`). `pausable`: it can be paused and resumed. `answered`: the ended job, one the user started, tells its result in a `notice` too (`ui.md#status-bar`). |
| `entity` | `{ id, kind, title, path, source, type, date, projects, labels, linked_to, starred, archived, threads, editable, writable, deletable, classification?, fields? }` plus the role blocks, flattened | An entity as it is on disk now, one shape for every kind: once per entity during an indexing, and for every entity an edit created or rewrote, whatever the edit (a structural command, an email fetch, a calendar sync, the assistant, an import, a file read again). `kind` is the derived type (kebab-case, e.g. `bank-account`); `threads` is `message.threads`; `classification` its own, where it has one (`vault.md#metadata`); `fields` a record's own fields (`vault.md#record`); an email's `email` block carries `subject` and `kind` once the email analysis wrote them (`vault.md#email`). A calendar synced with a Google account carries `access`, what becomes of a change to its events in Google: `two-way` (written back), `read-only` (the account's calendar access is Read, or Google lets the account only see the calendar: `accounts.md#google-file`) or `not-synced` (unchecked, its account signed out or without calendar access: it waits); it is sent again whenever that may have changed. A task list's `access` says the same of its tasks (`tasks.md#two-way`). A thread carries no member list: members are derived from their `threads`. |
| `entity_deleted` | `{ id }` | The entity left the vault: its file was moved to `.trash` (a delete, a dissolved thread) or is gone. |
| `contacts_waiting` | `{ account, read }` | An auto-sync read the account's contacts (`accounts.md#contacts-sync`); `read` as `contacts_read` answers. |
| `contact_photo` | `{ id }` | An edit wrote or removed the contact's photo (`vault.md#contact`), an undo or a redo too: a view showing it loads it again (`contact_photos`). |
| `content` | `{ id, source, html }` | The entity's body as it is now, sent unasked: an edit rewrote it (a sync, an email fetched again, an undo or a redo), or its file was read again. `load_doc_content` answers with the same `source` and `html`. |
| `accounts` | `{ items: [account…] }` | A vault opened: its accounts, from `.avelor/accounts/`, replacing the ones the page has. Each item is an `account`'s data. |
| `account` | Google: `{ id, kind: "google", email, scope: { email, calendar, contacts, tasks }, connected, last_sync, status, calendars: [{ id, name, color, auto_sync }], email: { filter, auto_update, last_fetch, analysis, auto_sync: { enabled, filter, since, analysis } \| null } \| null, contacts_auto_sync }`; AI: `{ id, kind: "anthropic"\|"openai"\|"mistral"\|"gemini"\|"ollama", key, variable, address, status, connected, offered, prices: { <model>: { input, output } }, spend_limit, context_length, spent: { cost, calls, unpriced } }`, `context_length` an Ollama account's (tokens or `"ollama"`; null for the others), `prices` the offered models' where known (USD per million tokens; free on this PC) | An account was connected, changed, used or disconnected. Each `scope` level is `off`/`read`/`full`; `status` is `connected`, `disconnected` or `reconnect`, an Ollama account's `running`/`not running`/`unknown` (`accounts.md#connection`). `key` is only the key's ends (`sk-…4f2a`) or null, `variable` the environment variable it comes from, null for a stored key (`accounts.md#env-keys`); `spent` is what the account's calls cost this month (UTC): USD of the priced calls, all calls, and the calls whose price is unknown. An email `analysis` is `{level, model?}` or null (off). |
| `account_removed` | `{ id }` | The account was removed (`remove_account`); its files are gone. |
| `google_client` | `{ id, secret }` | The user's own Google client was kept (`set_google_client`, `load_google_client`): its id and its secret's ends. |
| `watches` | `{ items: [watch…] }` | A vault opened: its folder watches, from `.avelor/watches/`, replacing the ones the page has. Each item is a `watch`'s data. |
| `watch` | `{ id, type: "images"\|"pdf"\|"statements", name, folder, subfolders, patterns, collect, account, models, analysis, keep_original, pair_transfers, enabled, added }` | A watch was created or changed. `name` is the folder's name if the watch has none (the page shows a statements watch's account's title instead); `folder` is as stored (`%USERPROFILE%\…`, on Linux `~/…`), empty for a statements watch whose folder isn't chosen yet; `collect` is `together`, `single`, or null (always for a PDF watch); `account` the bank account a statements watch imports into, else null; `models` maps a step (`read`) to its pick, `{account, model}`; empty until one is picked; `analysis` is `{level, model}` or null; `pair_transfers` whether a statements watch's imports pair transfers (`import.md#statements`). |
| `watch_removed` | `{ id }` | The watch was removed (`remove_watch`); its file is gone. |
| `scan_page` | `{ watch, file, status: "queued" }`, `{ …, status: "reading", words }`, `{ …, status: "read", words, title, encrypted? }`, `{ …, status: "failed", error }` (a text) or `{ …, status: "stopped" }` | Where a file stands in a `scan_read`: queued, being read (with the words so far), read (with its words and the title proposed from its text; `encrypted: true` for an encrypted PDF, without text), failed (why), or stopped (`cancel_job`, a vault switch); `queued` again when the read pauses for its model (`architecture.md#jobs`). A file asked for that was read before (and is unchanged) is `read` at once. |
| `scan_preview` | `{ watch, file, url }` | A preview `scan_previews` asked for: `url` is a JPEG `data:` URL at most 360 x 508, upright by its EXIF orientation; empty if Windows (on Linux gdk-pixbuf) can't decode the file. |
| `conversation` | `{ id, title, linked_to, active, messages: [{ id, parent, role: "user"\|"assistant", sender?, model, date, content, html, status: "done"\|"writing"\|"stopped"\|"failed", waiting?, error?, suggestions?, left_out?, proposals?, related?, read?, searched?, without_tools?, doing?, limited?, personal? }] }` | A conversation changed without the page asking: a reply done, failed or stopped, or waiting for its turn or asked now, a branch selected. `chat_open` and `chat_send` answer with the same shape. `suggestions` are questions offered to ask next (the email analysis's chat, `vault.md#conversation`); `error` a text; `waiting` too, what a reply being written waits for before its model is asked (`architecture.md#model-calls`); `left_out` what the reply's model wasn't given, in the language of the run that wrote it; `proposals` the tasks it proposes, each `{id, title, why?, task}` (`assistant.md#proposals`); `related` the ids of the items related to what the conversation is linked to that its model was given (`assistant.md#context`), `read` the ids its run read and `searched` what it searched, `doing` the step line of one being written, `limited` a text if its run reached its steps (until the app closes), `without_tools` true if its model takes none (`assistant.md#tools`); `content` and `html` show personal values in place of the placeholders the model wrote, and then `personal` is true (`assistant.md#context`). `messages` are the file's plus the reply being written and the failed ones, which are never written. The page shows the path from the first message to `active`, then on down the newest children, and derives the siblings from `parent`. |
| `ai_delta` | `{ conversation, message, html }` | The reply being written, all of it so far, rendered from its markdown. Coalesced: at most one per run of the host's queue, however fast the model writes. The page ignores it for a conversation it doesn't show. |
| `notice` | `{ level: "error"\|"info", text, entity?, source?, stays? }`, `text` a text or a list of them | `error`: one entity of a job failed (an email, an event; the job's summary counts it too), the settings couldn't be saved where no command asked for it (the window's size, the vault remembered on a switch, the vault being opened), `config.yaml` couldn't be read at start (on `ready`), a step wasn't undone or redone, or a job the user started failed (its label, then its summary). `info`: what an undo or a redo did, what an auto-sync brought (new email, with `entity` when it is one), or the end of a job the user started (a fetch, a sync, a statements import; not the reading of attachments or the analysis it starts): what it did, then its summary, with `stays` when it wrote something, and `entity` (the one entity) or `source` (the vault panel's key of the source whose entries it wrote, `sourceKeyOf`). A notice without `level` counts as an error. The page shows them in the status bar (`ui.md#status-bar`). |
