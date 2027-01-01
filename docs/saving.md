# Avelor — Saving and closing

> When an edited document is saved, how the page knows a document has
> unsaved changes, what a delayed reply may and may not do, how a file
> changed outside the app is handled, how a write is undone, and how the
> app closes without losing edits. The messages are in
> `api.md#documents`; how structural edits (threads, topics, labels)
> are saved, `panel.md#saving-structure`.

## Overview

```mermaid
sequenceDiagram
    participant U as user
    participant E as editor.js (DOM)
    participant A as model/documents.js
    participant H as host (Rust)

    A->>H: load_doc_content {id}
    H-->>A: ok {source, html}
    A->>E: setHTML(html)
    A->>A: baseline[id] = serializeMarkdown(root)

    U->>E: edits
    E->>A: onChange
    A->>A: editSeq[id]++ ; dirty = serialize(root) != baseline[id]

    Note over A: 1 s after typing pauses (at the latest 4 s), and on leaving edit mode
    A->>A: markdown = serializeMarkdown(root)
    alt markdown == baseline[id]
        A->>A: dirty = false (nothing to send)
    else
        A->>A: seq = editSeq[id]
        A->>H: save_doc_content {id, markdown}
        H->>H: write file if it differs; re-render
        H-->>A: ok {source, html}
        A->>A: baseline[id] = source ; recompute dirty
        A->>E: setHTML(html) — only if seq is current and not editing
    end
```

Everything document-shaped happens in `app/static/model/documents.js`;
the editor (`editor.js`) knows nothing about documents, markdown, or the
host, and the serializer (`markdown.js`) knows nothing about saving.
Edits are written straight to the vault file: there are no drafts on
disk (`vault.md#versioning`).

## Triggers <a id="triggers"></a>

A save is attempted:

- when a card's content's pen, or the topic description's on its
  page, is toggled off, or Escape is pressed;
- when a different document or topic is selected, or the Topics lens left,
  while the current one is in edit mode — the outgoing one is saved first; also when a card is
  closed and before a delete;
- for a document in edit mode, once its typing has paused for a second,
  and at the latest 4 seconds after its first unsaved edit while the typing
  goes on. It is a flat poll every 250 ms over the documents edited since
  their last save, or whose save failed (`autosaves` in
  `model/documents.js`): simple, and cheap, since a document nobody edits
  isn't looked at. The file is a second behind the typing once it pauses,
  and at most about 4 seconds while it goes on (`SAVE_PAUSE_MS`,
  `SAVE_LATEST_MS`), which is all Windows ending the session can count on
  (`saving.md#session-end`).

"Attempted" because `trySave` first serializes the DOM and compares it to
the document's baseline (`saving.md#dirty-state`); only a difference produces a
message.

## Messages <a id="messages"></a>

`load_doc_content` and `save_doc_content` carry a document's content
(`api.md#documents`); a body the host sends unasked (an edit, a file read
again) is the `content` event, handled the same way (`onDocContent`).
`check_files`, the `activated` and the `files_changed` events are the look at
the files when the window becomes active again (`saving.md#conflicts`); `set_editing` tells the
host which documents are in edit mode (`saving.md#edit-mode`);
`reload_entity` is the conflict dialog's Use theirs; `close` and
`close_ready` are `saving.md#closing-the-app`.

A failed save is answered with an error, shown in the status bar
(in the host's words, "Could not save the document.", `showError` in
`model/state.js`); the document stays dirty, and the poll tries again
every 4 seconds while its editor is open, in edit mode or not.

On the host, `Vault::save_content` hands the markdown to
`vault::Index::save_content`, which writes only if the document's content
or frontmatter differ from what is on disk (`Document::is_dirty`), then
renders the content it now holds (`Vault::content`) for the reply.

## Dirty state <a id="dirty-state"></a>

A document is **dirty** when its current content differs from what the
file holds. The webview decides this itself, by content, because it has
the serializer:

- **`baseline[doc_id]`** is the markdown the editor's content last
  matched on disk. It is set in two places: to `serializeMarkdown(root)`
  right after `setHTML()` loads a document into the editor, and to
  `source` from every save's answer.
- **`dirty[doc_id]`** is `serializeMarkdown(root) !== baseline[doc_id]`,
  recomputed once per animation frame after any edit (`onChange` from the
  editor), and again whenever the baseline changes (`dirty_docs`). The dot on the
  document's row and on its card's title follow it.
- Only a document currently loaded into *some* editor has a DOM to
  compare (`editorRoots[doc_id]`): every open document or thread member is
  its own card with its own editor (`panel.md#cards`), and the selected
  topic's description, while its page shows, is one more editor root,
  keyed by the topic's id. Any other document keeps the state its last
  save reply left it in: a reply covering its latest edit clears it; a
  failed save leaves it dirty.

Two consequences are the point of doing it this way:

- **Typing something and undoing it leaves the document clean**, and the
  next poll sends nothing. A counter-based scheme ("any edit happened")
  can't tell.
- **A file whose markdown is not in the serializer's canonical form is not
  dirty for being opened.** The baseline is the serialization of the *loaded
  DOM*, not the host's `source`: a file with `* item` bullets renders to the
  same DOM as `- item` and would compare unequal to its own source forever.
  Measured against the loaded DOM, it is clean until the user actually
  changes something — and only then is it rewritten, in canonical form
  (`markdown.md#round-trip`). "Unchanged documents are never rewritten"
  holds without the host having to know about canonical forms.

## The staleness guard <a id="staleness"></a>

`editSeq[doc_id]` is a per-document generation counter, bumped on every
edit. A save remembers the generation it covers with its call
(`saveDocContent`); the host never sees it. On the save's answer
(`onDocSaved`), the webview compares that value with the document's
*current* `editSeq`:

- **Equal** — the reply describes the latest edit. Its `html` may be shown
  (subject to `saving.md#live-document`).
- **Lower** — a newer edit or a newer save exists locally that this reply
  knows nothing about. Its `html` is *not* shown; its `source` still
  updates the baseline (it is what the file held as of that save, and the
  newer save's reply will update it again).

The race this closes: a save issued while an earlier save's reply is still
in flight would otherwise let that stale reply overwrite the editor's live
view with older content the moment the user returns to read-only preview.
Checking "is the document read-only right now" is not enough, because it
is read-only again by the time the stale reply lands.

Dropping a stale reply's `html` is safe because **the file on disk is
always correct regardless**: each save writes exactly the serialization
of the real last edit. A dropped reply only means the preview might not
show a cosmetic correction for a moment — never a mismatch between the
file and what was typed.

## The live document is never replaced while editing <a id="live-document"></a>

A save answer's `html` is applied via `editor.setHTML()`, which replaces
the whole DOM and therefore resets the caret. So while the document it
concerns is the one in the editor *and* edit mode is on, the reply updates
the baseline and the dirty state only; neither the editor nor the content
cache (`docContent`, whose subscription would also call `setHTML()`) is
touched, and the re-render is dropped. A reply that arrives once editing
has stopped is applied, usually that of the save that leaves edit mode.
When nothing changed since the last save, leaving sends nothing, and no
re-render comes.

An applied re-render replaces the DOM without a comparison; usually it
holds what the editor already shows (`markdown.md#round-trip`).

## Edit mode on the host <a id="edit-mode"></a>

The host knows which documents are in edit mode (`set_editing` →
`DocumentState`, `documents.rs`): the page sends the whole list whenever it changes — a
card's content's pen or Esc, a card torn down while in edit mode, the
topic description's pen — after the save that ends an edit, so the host
has the last text first (`reportEditing`, sent only when the list
changed). Edit mode is a session of edits: leaving it, not each autosave,
is the point to act on what was edited. The calendar's sync points use it
(`calendar.md#sync-points`). A new entity is in the list until its card is left (`#new-entries`). The
host forgets the list when a vault opens, and the page loading opens one.
Before a vault switch or Rebuild index every editor leaves edit mode,
saving (`leaveEditModes`, as closing the app does). When the new vault opens, the
page forgets its unsaved state, so nothing of the old vault is saved into
the new one (`vault.md#opening`).

### New entities <a id="new-entries"></a>

An entity made without a title (`create_entity`, `api.md#structure`) is new
until its card is left (`new_entries.rs`): the page names it in
`set_editing` as long as it shows the card, whether or not it has a text to
edit, and once the list lacks it, or the session ends or another vault
opens, the host finishes it.

- **Left untouched, it is taken back** (`Index::take_back`), as if it had
  never been made: its file is removed, not trashed, `entity_deleted` is
  sent, and no step has a part of it any more (`#undo`). Untouched is one
  that says nothing -- no title, no text, no type of an event -- that holds
  what it was made with, in memory and on disk, and that nothing is linked
  to. The day, topic or link it was made with doesn't keep it.
- **Else it stays**; its file's name, `untitled` when it is made, follows
  its title from the first save on, as any file's (`vault.md#filenames`).
- A copy (`duplicate_entity`) is new until its card is left too, but has a
  title or a text and stays, unless its entity has neither.
- **Sync now finishes it**, of a calendar or a task list: what is typed is
  saved, the host counts its card as left, and the card stays open as an
  ordinary one (`finishNewCard`, `features/panel/panel.js`).
- Until then no sync sends a new event or task to Google
  (`calendar.md#sync-points`), and an event goes to any calendar, or none
  (`calendar.md#two-way-sync`).

After a crash a new entity stays in the vault, untouched or not.

## Conflicts <a id="conflicts"></a>

Another program may change a vault file while the app has it open. The app
never writes over such a change, and takes it in on its own only when that
loses nothing of the app's.

### When the app looks <a id="file-checks"></a>

Before every write; when a document's content is loaded
(`load_doc_content`, opening a card); and when the window becomes active
again. Then the page saves unsaved edits at once and asks for a look at the
files of the other documents in an editor (the `activated` event,
`check_files`), and the host looks at all the vault's files
(`#look-at-all`). On Linux it also does so whenever something in the vault's
folders changes, the window active or not.

What it does:

- Unsaved edits are a conflict (the save is refused).
- No unsaved edits, and the app had only *read* the file: the change is
  taken in silently (`Index::refresh`) and logged.
- No unsaved edits, but the app had *written* its own edits to the file
  (`Entry::written`), which the change replaced — another editor saving
  its older copy: a conflict, so Use ours can write the app's version back.

### A look at all files <a id="look-at-all"></a>

`outside::look` lists the vault on a worker (av-vault's `look`) and
compares each file's stamp with the index; only a new file or one with
another stamp is read. What it finds is taken in through `App::edit`
(`Index::take_in`), 100 files at a time:

- A changed file the app had only read is taken in; a file gone, its entity
  leaves the vault.
- A new file is added, unless its `id` is another file's: a copy, which an
  indexing leaves out too. It comes in once the other one is gone.
- A file moved or renamed keeps its entity, as its `id` tells; a file without
  an `id` is a new entity at the new place. The steps to undo follow it.
- A file that holds what it did only gets its new stamp.
- A file the app had written its own edits to, changed or gone since, is left
  until it is opened, which asks; so is a document in edit mode, or one the
  conflict dialog asks about. If an editor shows it, the page asks at once.

Nothing leaves the vault by mistake: files in a folder that can't be listed
aren't gone, and a vault that lists no file at all (a drive unmounted)
changes nothing. A file the app writes during a look is looked at again. The
look waits for the indexing to end, and one asked for during another follows
it.

On Linux a watch on the vault's folders asks for a look
(`sys::FolderWatch`, one GIO monitor per folder), those the last look listed;
folders starting with a dot aren't watched. Its events only ring: they come
incomplete and may be lost, so the look finds what changed. It starts once
the watch was quiet for 0.5 s, at the latest 2 s after the first ring, and not
before ten times the last look's length has passed, so a slow drive isn't
listed all the time. The app's own saves ring too; their look finds nothing. A
folder that can't be watched (a network drive, the system's limit) still has
the look when the window becomes active.

The page then hears which entities' files changed (`files_changed`), and
rebuilds the panel if it shows one of them; not while a document is being
edited, but once the edit ends.

### The stamp <a id="the-stamp"></a>

Every document keeps the `FileStamp` (modified time, size) of the file as
it last read or wrote it, with what the file held then (`Document`'s
`OnDisk`) — taken before reading, so a change during the read shows up as
a conflict, never as a missed one. Before a write, the host compares it
with the file; a mismatch, or a missing file, is `SaveOutcome::Conflict`,
and nothing is written. A conflict is an expected outcome, not an error:
saves return `SaveOutcome::{Saved, Unchanged, Conflict}`, and the reply is
`{"ok": {"conflict": …}}`.

The catalog keeps a file's text with its stamp (`vault.md#catalog`), so a
stamp also tells the next start whether the file changed; a file read
within 2 s of its last change, or one the app wrote, keeps none.

### The dialog <a id="the-dialog"></a>

A `conflict` in the answer of `load_doc_content`, `save_doc_content` or
`check_files` (and of a structural edit) opens the conflict dialog
(`features/conflict.js`): modal, over the shaded app,
and it has to be answered (Escape doesn't close it). It names the entity,
its file and when the file changed, or that it was deleted.

- **Use theirs** sends `reload_entity`: the edits made here are dropped
  and the file is taken in (or the entity leaves, if the file is gone).
- **Use ours** — only for a document's content — sends `save_doc_content`
  with `overwrite`: the version edited here is written over the file, or as
  the deleted file again, even when the host's copy didn't change.
- A refused structural edit only offers Use theirs; the user makes the edit
  again afterwards.
- Several conflicts wait in a queue and are shown one at a time.

### Held saves <a id="held-saves"></a>

- **On the page.** While a document's conflict waits, `trySave` sends
  nothing and keeps its latest markdown for Use ours — also once its card
  is gone. After Use theirs they stay held back until the file's content
  has arrived, so none of the old content can follow the reload and
  overwrite the file after all; the reload bumps `editSeq`, making any
  in-flight reply stale.
- **On the host.** The markdown of a save refused for a conflict, or of the
  app's saved edits another program wrote over (found by `check_files` or a
  load), is held in `DocumentState` (`documents.rs`) until a save of the document goes
  through or it is reloaded. If no one is left to answer the dialog —
  Windows ends the session, another vault opens — it is kept as a new
  entity beside the file, made here and labelled `conflict`
  (`edits::keep_conflict_copy`, as calendar sync keeps its local
  version), so the edits survive and the file keeps the other program's
  version. The copy says all its entity does, its classification too, but
  names no original file and no email it came with, which stay the entity's (`Document::copied`).

### Atomic writes <a id="atomic-writes"></a>

Every overwriting write — vault files and the config folder — goes through
`av_utils::fs::write_atomic`, so a crash or a full disk leaves the old
file whole. A file another program holds open without
delete sharing can't be replaced; that save fails visibly (its error in
the status bar).

### Limits <a id="limits"></a>

- A change that keeps both the size and the modified time (FAT's 2-second
  resolution, tools that restore the time) isn't found, and with the
  catalog not at the next start either, until the file changes again or
  Rebuild index reads every file (`vault.md#catalog`).
- On Windows the indexing takes a file's stamp from the directory listing,
  which can lag behind a file another program holds open, or behind an SMB
  client's cache: a change that leaves the listing's stamp as the catalog
  has it shows the row's text, until the first save or file check finds
  the change, or Rebuild index.
- On Windows, a file changed outside the app is found before a write, on
  load and when the window becomes active — not while the app stays in front.
- An event or task whose file is deleted outside the app isn't deleted in
  Google: only the trash tells a sync of a delete (`calendar.md`).
- Typing in the very instant a taken-in file arrives (one round trip)
  loses those keystrokes to the file's version.
- Writers that can't ask (calendar sync, email fetch, the assistant) report
  a conflict as a failure of that entity ("changed outside the app",
  `Error::ChangedOutside` through `Vault::require_written`, their edits
  through `App::edit_written`).

## Undo <a id="undo"></a>

Every write keeps its step: `Changes`, the record of an operation, holds
each file it wrote with what the file held before and after
(`FileStep`): its frontmatter, and its body and a contact's photo only
where the operation changed them, so undoing a title keeps the text
written since; a photo is kept in memory, its bytes. The
frontmatter's source block, the bookkeeping of the writer the file came
from (a calendar sync's `remote` properties, `vault.md#remote`), is no
part of it: set aside when compared, kept as it is when written, so an
event edited and written back to Google since is undone all the same
(`calendar.md`). The import of a file of the vault gave it its source, so its
undo puts back the lines before the text as they were, comments and all
(`Envelope::foreign`, `import.md#notes`).
`Index::replay` takes a step back (`Op::Undo`), its files as they were
before, the last written first: what they held, the frontmatter's keys
in the app's order, as any write puts them; or forth again
(`Op::Redo`), as the step left them. A file goes from one place to
another (`Place`): one the operation made goes to the trash with the undo
and comes out of it with the redo, from where the undo put it
(`InTrash`); one it moved to the trash, a dissolved thread, comes back
and goes again. Neither writes anything unless every file is where it
was at that point and holds what it held, in memory and on disk
(`#the-stamp`), one in the trash as it went in: a file written since, by
the app or another program, is the conflict.

Every edit the user makes through a command is a step (`App::step`,
`undo.rs`): `App::edit` keeping the files it wrote, named by its command
("Renamed The Money Pit"). Ctrl+Z takes the last step back (`undo`), and
Ctrl+Y or Ctrl+Shift+Z does it again (`redo`), each an edit through
`App::edit` like any other; outside a field or an editor, which keep the
keys for their own undo (`features/undo.js`). The selection stays; with
nothing selected, the one entity brought back is. The status bar says what
was done ("Undone: Renamed The Money Pit"), or that it wasn't: a step
whose files changed since is dropped. The steps are the open vault's, in
memory, at most 100: opening a vault, or Rebuild index
(`vault.md#catalog`), forgets them, and a new step drops the ones to
redo.

A request may name a group (`step`, `api.md#rules`): an edit of the last
step's group joins it, each file going from what it held before the
first to what it held after the last (`FileStep::joined`). A document
edited in its card, or a topic's description, is one step from Edit to
leaving edit mode: its saves name the editing session
(`beginEditSession`, `model/documents.js`), and its body undone comes
back into the editor (`content`). Ctrl+Z outside the editor leaves edit
mode first, saving, so the session is the last step.
A box ticked while the content is read (`editor.md#checklists`) is saved
at once and a step of its own (`onTicked`).
A delete and a link replaced are a group of their own too, which the
status bar's Undo names (`ui.md#status-bar`): `undo` with a `group` takes
back the last step only if it is that group's, else nothing, and says
that other changes came after it.
One step too are New recurring payment, the payment and the transaction
it is made from, and a transaction added on its card with the From it
moves (`newGroup`, `core/rpc.js`); an event picked to
fill a trip's gap, joining the trip with the gap's kind and places
(`features/gaps.js`); Set the dates' Apply, the events it makes and the
trip's days (`features/set-dates.js`); and a reply's proposals applied, the
tasks they make (`assistant.md#proposals`).
What the app writes on its own is no step: a conflict copy
(`#held-saves`), what a job writes (Fetch email, with the attachments it
saves and reads, `email.md#fetch-email`, `email.md#attachments`; a
calendar's sync, `calendar.md`; the email analysis, `email.md#analysis`;
an import of scans or of statements, `import.md#import-scans`,
`import.md#statements`), the calendar entity a check makes
(`calendar.md#syncing`); nor are a conversation with the assistant and a proposal dropped
(`assistant.md`), the folder watches (`import.md#folder-watches`),
Delete for good and Empty trash (`vault.md#trash`). Making an entity is a
step like any other, gone again with one taken back untouched
(`#new-entries`); the name its file gets then is none, and its steps follow
the file.

## Closing the app <a id="closing-the-app"></a>

The window's Close doesn't destroy the window at once: the host asks
the page first (`close::on_close`; `close.rs`, `features/close.js`).

- **Refused** while a dialog or a handler runs.
- **The request.** The host sends the event `close {id}` on every Close,
  also with nothing in edit mode — an edit held for the conflict dialog or
  a save on its way is the page's to know. A second Close while it is asked
  asks nothing more.
- **What the page does.** A title or a field being typed is written, and
  every editor leaves edit mode — the card being edited, the topic
  description — which saves it as its pen does (`saving.md#triggers`). A new
  entity's card is left (`panel.md#new-entries`). Once every save and
  structural edit sent is answered (`savesInFlight`, `model/documents.js`),
  the page answers `close_ready {id, ready}`.
- **Not ready.** A save answered as a conflict, or a conflict already
  waiting, keeps the window: the conflict dialog is on screen, and closing
  again once it is answered goes on. A save that failed otherwise doesn't
  hold the close; its error was shown in the status bar.
- **Removing Avelor's data** (`ui.md#settings`) closes the same way
  (`close::and_remove`), and what Avelor keeps on this PC goes once the
  window is gone. Not ready, it all stays, and closing again only closes.
- **No answer.** A page that doesn't answer within 4 s is hung or broken
  and can't save anything: the window closes anyway.
- **Jobs** under way are cut short as the window closes: their journals
  are kept, and they go on when the vault is open again
  (`architecture.md#journal`).
- The host closes the window through the UI queue
  (`UiQueue::close_window`, the window message `WM_CLOSE_NOW`; on Linux
  an idle callback), never from a worker.

### Windows ending the session <a id="session-end"></a>

When Windows ends the session (shutdown, sign-out), the page isn't asked.
Windows wants `WM_QUERYENDSESSION` answered at once, and WebView2 may have
ended its processes by then; the UI thread never waits for the page
(`architecture.md#principles`, principle 8). So the host answers yes
and relies on what it knows: what the page saved is on
disk, a second behind the typing once it paused, at most about 4 seconds
while it went on (`saving.md#triggers`), and
at `WM_ENDSESSION` the app's version of a document still in conflict becomes
a conflict copy beside its file (`close::on_session_end`,
`saving.md#held-saves`), a new entity's card counts as left
(`saving.md#new-entries`), and the jobs' journals are kept
(`architecture.md#journal`). What was typed since the last save is lost. On
Linux the session manager's `query-end`, SIGTERM, SIGHUP and SIGINT do the
same.
Both messages are logged as they arrive. How to test it:
`development.md#session-end`.

## Flows <a id="flows"></a>

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| D2 | Load content | `createCard` → `bindDocContent` (`model/documents.js`) → `docContent` cache | `load_doc_content {id}` → the file looked at (`Index::refresh`) → `ok {source, html}`, `ok {gone}` or with `conflict` | `setHTML`; baseline = serialization of the loaded DOM |
| D4 | Save | a pause of 1 s (at the latest 4 s), leaving edit mode, switching, closing a card, before a delete → `trySave` | `save_doc_content {id, markdown}` → `Index::save_content` (writes only if changed, never over a file changed outside the app) → `ok {source, html}`, `ok {conflict}` (the dialog) or an error (the status bar) | baseline updated; HTML applied only if current and not editing |
| A6 | Close the app | the window's Close → `close::on_close` (`shell.rs`) | refused while a dialog or a handler runs; otherwise `close {id}`: every editor leaves edit mode, saving, and once the saves are answered the page answers `close_ready`; ready, the host closes the window (`WM_CLOSE_NOW`; on Linux an idle callback); a conflict keeps it; no answer in 4 s closes it anyway | nothing is synced before the window goes |
