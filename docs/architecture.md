# Avelor — Architecture

> The entry point to the documentation: what the app is, the constraints
> and principles it is built on, how host, page and crates are structured,
> the runtime, storage, build and conventions — and the map of the other
> documents.

## What the app is

Avelor manages personal documents in a **vault**: a folder of plain
markdown and YAML files that the user owns (`vault.md#principles`). It
holds:

* chat messages, emails and letters,
* notes and documents,
* data records and lists,
* tasks, contacts and calendar events,
* bank accounts and their statements.

The app lets the user:

* import, browse and edit documents — a WYSIWYG editor saves straight to
  the file;
* assign documents to topics and group them into threads;
* cross-link documents with each other (bills to the transactions that paid them, a
  task to its letter, …);
* have AI-powered conversations about documents, threads or topics;
* present documents in their native UI (a calendar for events, a board
  for tasks, …).

Imports happen by hand, from a folder watch or a Google account, whose
email and calendars also sync on their own, and add the initial metadata
(an identifier, title, creation date, …): email from a Google account,
events from Google Calendar, scanned pictures read by OCR.

## Constraints

| Constraint | Consequence |
|---|---|
| Windows and Linux desktop, Rust host + WebView2 page (WebKitGTK on Linux) | Win32 window and message loop, COM, WinHTTP, DPAPI, WIC (`windows` crate); GTK4 and WebKitGTK 6.0 on Linux (`architecture.md#platforms`) |
| Minimal dependencies | Only `serde`, `serde_json`, `serde_yaml_ng`, `log`, `pulldown-cmark`, `windows`, `webview2-com` (+ `oxc`, `embed-resource`, `miniz_oxide`, `static_vcruntime` at build time); on Linux `gtk4` (with the `gdk_pixbuf` it brings), `webkit6`, `soup3`, `gio`, `glib`, `glib-unix` and `libc` instead of `windows` and `webview2-com`. SQLite is the system's (`winsqlite3.dll`, libsqlite3), a library of the platform as WinHTTP and libsoup are, through a hand-written binding (`av-store`). UUIDv7, dates, the inflater (`av-utils`, from the author's `miniz-rs`), ZIP files written and PDFs (`av-pdf`) are hand-written |
| No npm, no third-party bundler | ES modules, checked and bundled into one classic script by `app/build.rs` with `av-bundle` (`development.md#the-bundled-page`) |
| Small executable | release profile for size (`architecture.md#build`), no async runtime, PNG icon frames, CSS minified; new code and dependencies are measured with a `bloat` profile (`development.md#measuring-size`) |
| The vault is the source of truth | No database of record, no drafts (New makes an entity's file at once, `panel.md#new-entries`); every edit is written to the file; the index is built by an indexing; the catalog beside the vault is only a cache of the files (`vault.md#catalog`) |
| Host resolves, page presents | Filenames, conflicts, structural rules live in Rust; the page renders and forwards intents |
| One coordinator | `App` alone runs background work (`run*`, `UiQueue`) and posts to the page; workers never reach the webview (no `Send` wrapper around `ICoreWebView2`) |

## Documents <a id="documents"></a>

| Document | Covers |
|---|---|
| **`architecture.md`** | this file: what the app is, principles, structure, runtime, storage, build, conventions |
| `development.md` | checks, CI and releases, third-party notices, the bundled page, testing session end, diagnosis, measuring size, line endings |
| `vault.md` | the file format: identity, topics, roles, types, sources, metadata, file names, the vault's settings and layout, the forged vault; opening and indexing a vault, the catalog, the search, the trash, the Vault page |
| `api.md` | the protocol: transport, rules, the page's side, every command and event |
| `ui.md` | the main window: layout, the first screen, the pen, vault panel and filters, lenses, status bar, jobs panel, keys, Go to, New, Settings, About, preferences, Set the dates |
| `panel.md` | the side panel: cards, threads, finding the words, new entities, the day view, the context column, links, the transaction and recurring payment cards, labels, titles, topics and their blueprints (a trip's route, gaps and When), a card's fields with ID documents and a trip's event, structural edits and how they are saved |
| `editor.md` | the WYSIWYG editor |
| `markdown.md` | markdown ⟷ editor DOM: the contract, both converters, their tests |
| `saving.md` | dirty state, autosave, the staleness guard, edit mode, conflicts, held saves, atomic writes, undo, closing |
| `accounts.md` | Google and AI accounts: files, secrets, states, the accounts' panes, AI uses and the spend limit |
| `email.md` | Fetch email, the email auto-sync, attachments and notices, the email analysis |
| `calendar.md` | calendar sync, its rules, auto-sync and sync points |
| `tasks.md` | Google's task lists synced with the vault, the auto-sync |
| `import.md` | folder watches and their panes, Import scans, reading PDFs, account statements |
| `assistant.md` | the assistant: conversations, context, streaming |
| `localization.md` | the app's texts: the catalogs, the page's and the host's, the run's language, the build's check, a new language |

## Doc conventions

- **One owner per fact**: each fact is described in one document; the
  others link to it.
- **References** point at an id: `` `saving.md#conflicts` `` in the docs,
  `` `#conflicts` `` alone within `saving.md` itself (a `` `#x` `` that
  names no section of its doc is an element id of the page), and the full
  form, ASCII, in code comments (`saving.md#conflicts`; every `.md` file
  is in `docs/`).
  A section something refers to carries its id at the end of its heading
  line: `` ## Conflicts <a id="conflicts"></a> ``. An id is a lowercase
  word or two, at most 16 characters, unique within its file and never
  reused for another section, so a heading can be reworded without
  touching a reference. Headings carry no numbers. A test checks them
  (`development.md#checks`).
- **`file:line`**: host files are under `app/src/`, page files under
  `app/static/`, crate files under `crates/<crate>/src/` (written
  `av-vault/vault.rs:201`).
- **Flows** have ids by area (A vault, B navigation, C topics, D
  documents and cards, E threads, F lenses, G sync sources, H Google
  accounts, I AI accounts, J watches, K Import scans, L assistant, M
  statements): trigger
  on the page → page functions → command → what the host does and sends
  back → result. Message names are the protocol's (`api.md`).
- **Tables are unaligned** (`|---|`); the docs are LF.

## Principles <a id="principles"></a>

The rules the code follows, and every change to it:

1. **Keep the stack, add no dependency.** Rust + WebView2 (WebKitGTK on
   Linux), hand-written utilities, no npm, no third-party bundler, no async
   runtime.
2. **One way to do each thing.** One message format and one way to answer,
   one job helper, one account persistence, one confirm widget, one place
   that turns vault changes into page updates.
3. **Boundaries by types and rules, not by layers of folders.** The host
   doesn't need `services/` and
   `repositories/`; it needs state that can only be changed through its own
   methods, and modules that don't reach into each other and form no
   cycle, which a test checks (`architecture.md#ownership`).
4. **Every request gets exactly one answer; every failure is visible.**
5. **The vault crate owns the vault's schema**; the app orchestrates; the
   page presents.
6. **Pure core, thin shell.** Mapping and decision logic are pure functions
   with tests (as `av_google::calendar_sync::plan` is); I/O sits at the
   edges.
7. **One coordinator.** `App` (`app.rs`) is the only place that runs
   background work and posts to the page; no worker gets a path of its own to the webview. Each new
   coordination primitive (`Req`, `on_ui`, the re-entrancy net, the jobs
   helper, the clock, the catalog's thread) is designed with
   the user before it is built.
8. **The UI thread never waits for the page.** The page is reached only
   through the UI thread's message queue, so a wait for it there needs a
   nested message loop. A Win32 message that needs an answer at once
   (`WM_QUERYENDSESSION`) gets it from what the host already knows, and the
   page keeps the host up to date ahead of time: `set_editing`, saves within a second of a
   pause, the saves a conflict refused. Modal dialogs through `on_ui` stay
   the only modal loops. A request the page can answer later (`WM_CLOSE`)
   is asked, with a timeout.

## Big picture

```mermaid
flowchart LR
    subgraph page["WebView2 / WebKitGTK page — app/static"]
        ui["sidebar · lenses · panel<br/>workspace pages · assistant"]
        ed["editor.js · markdown.js"]
        br["rpc.js<br/>rpcCall · rpcOn"]
    end
    subgraph host["Rust host — app/src"]
        win["shell.rs · page.rs · window/ · sys/"]
        ses["App<br/>protocol + runtime + all state"]
        feat["structure · documents · trash · close<br/>api · ai · chat · email · calendar · scans · folders"]
        cfg["config · accounts<br/>ai::accounts · watches"]
    end
    subgraph crates["crates"]
        vault["av-vault"]
        store["av-store"]
        google["av-google"]
        llm["av-llm"]
        pdf["av-pdf"]
        http["av-http"]
        utils["av-utils"]
    end
    br <-- "JSON envelope" --> win
    win --> ses --> feat
    feat --> cfg
    feat --> vault
    feat --> store
    feat --> google
    feat --> llm
    feat --> pdf
    google --> http
    llm --> http
    vault --> utils
    store --> utils
    pdf --> utils
    http --> utils
    vault --> files[("vault folder")]
    store --> catalog[("catalog")]
    cfg --> conf[("config folder")]
    google --> gapi(["Google APIs"])
    llm --> lapi(["LLM providers"])
```

## Runtime

### Threads

| Thread | Runs | Back to the UI thread via |
|---|---|---|
| UI thread | Win32 message loop (GTK's main loop on Linux); owns `App` and everything in it; every command handler; the indexing's batches into the index; every vault write; every change of the index queued for the catalog | — |
| `avelor-catalog`, one for the app's life (`catalog.rs`) | the open vault's catalog (`vault.md#catalog`): its opening, the changes `Vault` queues, in that order, and what is asked of it after them: a worker's `CatalogThread::ask` (the indexing's cached rows), and `App::run_on_catalog`'s work (a search, `search.rs`) | a worker's `ask` waits for its answer, the UI thread never does; `run_on_catalog` as the run family |
| `avelor-worker`, one new OS thread per `App::run*` (`app/runtime.rs`) | the indexing's walk and reads (`indexing.rs`); the look at the vault's files (`outside.rs`); HTTP (Google, LLMs), the OAuth wait, LLM streams, WIC previews (gdk-pixbuf on Linux); email header pages fan out to 8 scoped threads (`gmail::get_headers`); the close's wait | `UiQueue::send_to_ui` → `PostMessageW(WM_TASK)` → `Shell::run_tasks` (`app/runtime.rs`, `shell.rs`; on Linux an idle callback) |
| WebView2 processes (WebKitGTK's on Linux) | the page | `PostWebMessageAsString` / `WebMessageReceived` (on Linux `evaluate_javascript` / the script message handler) |

### The run family

Three variants: plain (`run`), with ordered progress callbacks
(`run_with_progress`), and superseding per channel (`run_superseding`;
channels `check_ai`, `connect_ai`, `google_client`, `email_preview`, `search`,
`search_go_to`); continuations are
`FnOnce(&mut App, T)`. `run_on_catalog` and `run_superseding_on_catalog`
run the work on the catalog's thread instead, after the changes queued
there before it (`catalog.rs`). One OS thread per task is right without an async runtime:
the OAuth wait and AI streams block for minutes, and a bounded pool would
queue previews behind a sign-in. `Task(Cancel)` aborts
(`av-utils/cancel.rs`) and skips `apply` if it isn't queued yet;
dropping a `Task` leaves its work running. A sign-in runs under a
`Cancel` of its own (`accounts.md#design`). Continuations re-check identity themselves
(`writing.id`, `job`, batch ids), because an already queued `apply`
still runs, and so does progress queued before the abort.

### Coalesced progress <a id="progress"></a>

`Progress::send_latest` (`app/runtime.rs`) replaces a not-yet-delivered update
of the same stream, so at most one `ai_delta` per run of the UI queue. The
reply's worker and a scan read's word count use it; previews keep
`send`, where every item counts.

### One way in <a id="one-way-in"></a>

Every way into `App` — page messages, worker results, the window
state — goes through the `UiQueue` queue, and `App` is taken only
while a task runs:

- The window procedure hands out only `&WindowProc`, which `run` owns
  until the message loop has ended (`window/win32/window.rs`); its fields are
  `Cell`s and `RefCell`s, and no COM call runs while a borrow is held.
- `run_tasks` runs the tasks queued so far, one at a time, each with
  `RefCell<Option<App>>` taken by `try_borrow_mut`. A task queued
  meanwhile (a batch of the indexing) waits for its own `WM_TASK` (on Linux an idle callback), so
  the message loop runs in between. Nothing else takes `App`, and nothing
  calls `borrow_mut()` on it: with `panic = "abort"` a second borrow ends
  the app.
- A message that finds `App` taken leaves its task in the queue. The task
  holding it re-posts `WM_TASK` (on Linux an idle callback) once it
  returns.
- Because every page message goes through the queue, a later one can't
  run before a deferred one.

### Dialogs

`App::on_ui(work: FnOnce(&Owner) -> T, apply: FnOnce(&mut App, T))`
queues a `UiTask::Modal`, whose `work` runs on the UI thread *after* the
current handler has released `App`. The main window is the dialog's
owner, and `apply` then runs with `App`. While the dialog is open,
other messages run normally, and a close is refused. The folder pickers,
Explorer and opening URLs or files use it. On Linux the dialog
waits in a nested `glib::MainLoop` (`sys/linux/dialogs.rs`), as a Win32
dialog waits in its modal loop.

### Jobs <a id="jobs"></a>

`App::start_job` / `update_job` / `end_job` / `run_job` (`jobs.rs`): a card
per job in the jobs panel (the `job` event, `ui.md#jobs-panel`), its
requests under one `Cancel`, Stop through `cancel_job {id}`. A stopped job's
`apply` still runs, so a calendar sync records the pushes it made before the
stop and ends itself. Feature slots that hold snapshots for `apply`
(`email.fetch`, `calendar.sync`) stay in their sub-states. A failure of one
entity (an email, an event) is a `notice` plus the job's summary. A job's
kind is a record its feature declares (`JobKind`): its name in the log,
whether it is bound to the vault, and the feature's own stop and resume;
`jobs.rs` knows no feature. `end_job` keeps its summary in the log too,
under the job's kind; `end_job_with` makes it of the job's counts, "stopped
· " before them. A job the user started ends through `end_job_answering`,
its `Answer` telling the status bar what it did and what it wrote (`Wrote`:
nothing, a failure, one entity, or a source's entries; `ui.md#status-bar`),
which an auto-sync's doesn't. A job that has a model take its items one
after the other keeps them in an `AiQueue` (`ai/queue.rs`), and asks it in
turn (`architecture.md#model-calls`). Such a job can be paused (`pausable`,
its kind has a `resume`: the reading of scans or attachments, an email
analysis): `pause_job` lets the item under way finish and starts no other,
as its `pump` asks `App::job_rests` first; `resume_job` goes on.

A job keeps no copy of its settings: the email analysis and the reading of
attachments or scans look up their level and model in the vault's settings
before each item, as the fetch looks up which attachments to save in its
account's. So a change counts from the next item on, whether
the job runs, was paused or goes on after a restart; an analysis switched
off, or a read whose watch is gone, ends, what is left counted. The model may be
one elsewhere now, so each item's classification is checked for the model it
is about to go to (`ai::policy`), and its text read from the vault only then;
what is kept from it is left out, told in a notice as the job ends. Scans
aren't in the vault yet: while its classification keeps them from the model
picked, their read is paused. What
would meet every item, not one, pauses it too, with the reason on its card
and in a notice (`App::hold_job`): the spend limit reached, the server out
of reach, the key refused, nothing left to pay with, the model gone, too
many requests (`ai::meets_all`). The item that met it is asked again on
Resume, not counted as failed. Stop ends a paused job as a running one. A
vault switch stops the jobs bound to the vault and the assistant's replies,
and opens the new vault once they have ended (`switch_to` in `vaults.rs`,
through `App::stop_vault_jobs`), stopping a reply begun meanwhile; Rebuild
index opens the same vault this way. Those that keep a journal go on when
their vault is open again (`#journal`). A new long operation becomes a job
through this helper, not a slot with callbacks of its own.

### Calls to a model <a id="model-calls"></a>

Every call to a model starts in `App::call_model` (`ai/calls.rs`): a chat's
reply, the email analysis's questions, the reading of attachments and scans.
A cloud model's starts at once. The models on this PC (`policy::is_local`)
share its memory and its processor, so their calls take turns:

- **One call at a time**, whatever the model and the account. A call under
  way isn't interrupted.
- **A chat's reply first**, as the user waits for it, then the jobs in the
  order they started. A reply's call brings what it needs of the chat
  (`ReplyCalls`), as a job's kind does. A job keeps its turn until it is
  done: it asks for its next call before the turn is passed on. Two jobs in
  alternation would load their models anew for every item.
- **One model in memory**: before another model than the last one, the last
  is unloaded (`Client::unload`). Ollama keeps a model for five minutes
  after its last request and loads a second one beside it, which can take
  more memory than the PC has.
- **What waits says for what**: `waiting` in the `job` event and in the
  reply's message.
- The turn ends when the call's worker has returned, after a stop too, as
  Ollama works on until then. A call stopped while it waits is dropped.
- **A paused job gives its turn away**: its call waits on, and the next one
  goes (`#jobs`).

A PDF takes its turn even if its text layer turns out to be enough, which
only its worker finds out.

### The journal <a id="journal"></a>

A job cut short by a close, a vault switch or a crash goes on by itself
when its vault is open again: the email fetch, the reading of attachments
and the email analysis keep a journal (`journal.rs`), a file per job in
the app's folder of this PC (`#storage`), named after the vault's path and
the job. Not in the vault: another PC would do the same work again.

- **What it holds**: first the work as the job began (`Work`: the account or
  the watch, the items), then a line per item begun and done, the
  user's Pause and Resume, and `closed` when the window closes or the
  vault is left. Each line is on the disk before the job goes on. Ids,
  and the account's address or the watch's name for the job's; no settings
  (`#jobs`), and never an email's or a document's text: the items are read from the vault again,
  so their classification is checked again too.
- **`jobs.rs` keeps it**: a job started with its `Work` has one
  (`App::journal_job`), written and read by its feature alone; a feature
  tells its items through `job_begun` and `job_done`, and the job's end
  removes it, Stop's too. A vault switch and the window's close
  (`App::close_journals`, the session's end too) leave it.
- **Going on** (`go_on` in `indexing.rs`): once the vault is indexed, before the
  auto-syncs, each journal of the vault that no other Avelor holds (each
  is locked while it is open) starts its job again with what is left. One
  the user paused stays paused; one paused for a reason tries again, and
  pauses as a running job does if its pick is still refused. One fetch at a time: a second
  waits for the next opening.
- **The chain**: a fetch's `done` names the email and the attachments it
  wrote, which the jobs after it take. A job hands its work on before it
  ends (`App::hand_over`), and the next job's journal names the one it
  follows: after a crash between the two, the one named goes.
- **Nothing twice**: a read writes a text only into an empty body, Lite
  changes nothing the second time, and Medium's conversation gets the id
  its `begun` line names, so an email whose conversation is in the vault
  counts as done.
- **No crash loop**: going on writes `crashed` for each item that was
  under way when the app ended without closing; one that was under way at
  two such ends is left out and counted as failed, as it may be what ended
  the app.
- A line cut off at the end is ignored. Left out: the reading of scans
  (the page holds how they are arranged, and Read starts again), a
  statements import (run again, it leaves out what is there), a calendar's
  sync and the indexing (both catch up by themselves), a chat's reply
  (Retry).

### The clock <a id="the-clock"></a>

Work the app starts on its own goes through `App::on_clock`: the
window's timer (`SetTimer`, once a minute; on Linux a GLib timeout) queues it through the UI queue
as `WM_ACTIVATE` queues `on_activated`, so it runs like every other way
in, with no thread or handle of its own. It starts the email, calendar,
task list and contacts auto-syncs that are due; the end of an indexing calls it too.
What they do alike is written once, in `auto_sync.rs`: `tick` waits for the
indexing and for a running fetch or sync, then has a worker look at the
first source that is due, one look at a time; `answered` drops the look if
another vault opened or the setting changed, says a failure once, and hands
on what was found. A source (the trait `Source`: `EmailAutoSync`,
`CalendarAutoSync`, `TasksAutoSync`, `ContactsAutoSync`) brings its look, which writes
nothing, and what becomes of what it found: a job, or nothing. Its
schedule is an `AutoSyncs`, every `SYNC_EVERY` or an interval of its own,
the contacts' daily. The job, its journal and the marker of how far a sync
came are the source's.
A calendar or a task list is also made due by its sync points
(`calendar.md#sync-points`): a change here that waits to be written to
Google (`App::changed`), the window active again (`activated`).

### Closing

The window's Close asks the page to save first and goes on once the saves
are answered; Windows ending the session waits
for nothing (principle 8); on Linux the session manager's `query-end`,
SIGTERM, SIGHUP and SIGINT end it the same way. Both are
`saving.md#closing-the-app`.

### Vault edits and the outbox <a id="vault-edits"></a>

Every vault edit by the app goes through `App::edit`, which hands the
edit av-vault's `Index` and pushes every entity it wrote or trashed —
also when it failed part-way:

```rust
pub fn unpair_transfer(app: &mut App, req: Req, id: Id, transaction: Id) {
    let step = Text::new("undo.unpair_transfer").arg("title", named(app, &id, ""));
    let result = app.step(&req, step, |index, changes| {
        index.unpair_transfer(&id, &transaction, changes)
    });
    answer(app, req, result, Some(id));
}
```

av-vault's `Changes` names what an edit wrote, trashed, and whose body it
changed, so the same push sends `entity`, `entity_deleted` and `content`
(`post_entity` serves indexed entries and edits alike). The
editor's own save (`Vault::save_content`, answered by `save_doc_content`)
stays apart. A change made outside the app is taken in through `App::edit`
too (`Index::reload`, `Index::refresh`, `Index::take_in`), so it reaches the page, the catalog
and Google's auto-syncs as an edit does. An edit the
user makes goes through `App::step`, `App::edit` keeping what it wrote
as a step to undo (`saving.md#undo`); the editor's saves keep theirs
too. `Vault` (`app/vault.rs`), the open
vault's folder and index, keeps both private: the index is read through
`Vault::index` and changed only by `App::edit`, the indexing and these
methods.

`App` posts through an **outbox** (`Box<dyn Fn(&str)>`, given to
`App::new`): the web view in the app, a `Vec<String>` in tests. With the
test running the UI queue itself, a command is dispatched against a
temporary vault and its events and reply asserted (`testing.rs`:
`Harness::call`, `notes`); work on a worker is waited for (`wait_for`,
`wait_indexed`). Every feature module has such dispatch tests;
the assistant's run against a fake Ollama (`testing::FakeOllama`).

## Crates <a id="crates"></a>

```mermaid
flowchart BT
    utils["av-utils<br/>error, datetime, base64, sha256,<br/>secret (DPAPI), logger, text, url, fs, cancel, inflate, zip"]
    http["av-http<br/>WinHTTP / libsoup client"]
    vault["av-vault<br/>envelope, document, index, schema, schedule,<br/>filenames, markdown, email, html, conversation"]
    store["av-store<br/>SQLite binding, catalog"]
    google["av-google<br/>OAuth, Gmail, Calendar, People, Tasks, sync engines"]
    llm["av-llm<br/>5 providers, streaming, usage, prices"]
    pdf["av-pdf<br/>text layer, scanned pages, writing"]
    bundle["av-bundle<br/>the page's scripts: dependency check;<br/>its CSS and icons; the app's texts<br/>(build only)"]
    app["app"]
    http --> utils
    vault --> utils
    store --> utils
    pdf --> utils
    google --> http
    llm --> http
    app --> vault
    app --> store
    app --> google
    app --> llm
    app --> pdf
    app -. build .-> bundle
```

| Crate | Owns | Notes |
|---|---|---|
| av-utils | shared `Error`, `DateTime`, the serde skip `is_false`, `Id` (UUIDv7), base64, SHA-256 (BCrypt), FNV, DPAPI `secret`, logger, random (BCrypt), url (the link schemes, `is_link`), text normalization, unique names and a text cut with a marker (`text`), charsets, a file's stamp and atomic writes (`fs`: `FileStamp`, `write_atomic`), MIME types by extension (`mime`), a patch's fields, absent or null (`patch`), cross-thread `Cancel`, DEFLATE and zlib data inflated (`inflate`, from the author's miniz-rs), a ZIP file written, uncompressed (`zip`) | |
| av-http | blocking `Client` / `Request` / `Response`; the process's one session (`Client::shared`); `Request::send_logged`, the one way the APIs are called: logged as `METHOD host/path` (a failure always, a success with its time in a debug build only), a non-2xx status as `Error::Http` with the reason the caller's parser reads from the body | WinHTTP; libsoup 3 on Linux, one session per worker thread; WinHTTP's IPv6 fast fallback on (a network whose IPv6 goes nowhere cost 21 s per new connection); a streamed read takes what has arrived (`WinHttpQueryDataAvailable`) |
| av-vault | entity model (`envelope.rs`, `document.rs`, `shared.rs`), the schema's names (`schema.rs`), `Index` with structural ops, `Changes` and their steps undone and redone (`vault.rs`, its parts in `vault/`: `steps.rs`, `indexing.rs`, `survey.rs` (a folder looked through before it is a vault), `look.rs`, `create.rs`, `structure.rs`, `properties.rs`, `trash.rs`, `photos.rs`, the tests in `vault/tests.rs`), the entity edits' `Change` (`change.rs`, `Index::edit_entities`), a file of the vault imported (`adopt.rs`), an event's schedule (`schedule`: its lines checked, `is_schedule`, and its days, `occurrences`), the indexing (`index_vault`, events applied by `Index::apply`), filenames, `to_html`, `MdWriter`, `plain_title`, a document's `plain_text`, HTML → markdown, MIME parser, conversation trees | no network, no UI; also hosts email parsing |
| av-store | what Avelor keeps beside a vault: the catalog, a row per file of the index with its words in FTS5 (`Catalog`: `open`, `cached` with each file's `FileStamp`, `put`, `forget`, `keep_only`, `search`; `SETTLED`; `vault.md#catalog`), the SQLite binding (`sqlite.rs`: `Db`, `Stmt`, closed on drop) | plain types only, no av-vault; the system's SQLite (`architecture.md#platforms`); a connection stays on the thread that opened it |
| av-google | OAuth loopback + PKCE (the wait under a `av_utils::cancel::Cancel`), token refresh, Gmail (filter → query, ids, headers, raw), Calendar v3 subset, the two-way sync engine (`plan` is pure), the contacts, labels and photos of People (a photo fetched without the token, only from Google's photo host), the task lists and their sync engine (`tasks_sync.rs`, its `plan` pure too); Google's error bodies (`reason`) | sends through `send_logged` |
| av-bundle | the page's bundler (oxc): the ES modules from the entry through their imports, in the order they run, each a function scope in one classic script; its checks (`development.md#the-bundled-page`); the CSS minified and its colors found (`css`); the icons' sprite (`icons`); the app's texts (`texts`, `localization.md#catalogs`): a catalog read (`Catalog::parse`) and checked against English and the keys used (`check`), a language over English (`over`), the keys the page's script uses (its `t` calls, through oxc) and the host's (`texts::text`) | build-only: `app`'s build dependency, nothing of it in the exe |
| av-pdf | a PDF read (`Document::parse`: cross-reference tables and streams, object streams, rebuilt by scanning for `n g obj`; the page tree) and its pages (`Document::page` → `Page`: the text layer through the fonts' `ToUnicode` maps or encodings, laid out in lines and paragraphs, `usable`; `blank`; `cover`; `scan`, a scanned page's JPEG as a `Scan`); writing one (`Writer`, `zlib_stored`), a PDF of image pages (`image_pages`: a JPEG as it is, its headers read by `jpeg.rs`; a PNG's image data with its predictors, its chunks read by `png.rs`); Flate through av-utils' `inflate` | av-utils only; an encrypted file refused (`Error::Encrypted`); tolerant: what can't be read is left out, never a panic; the module doc lists what it leaves out |
| av-llm | `Client` over Anthropic, OpenAI (Responses API, not Chat Completions), Mistral, Gemini, Ollama; the providers' facts in one table (`ProviderSpec`, `PROVIDERS`: names, alias, default URL, key and its environment variable, uploads, auth) and one request builder from it (`Client::request`); streaming (SSE/NDJSON); tool calls: a request's tools, the model's calls parsed, its answer sent back in the loop's next request as the provider gave it (`Echo`: thinking, reasoning and signatures the providers want back), the results (`ToolResult`), whether a model takes tools (`Client::takes_tools`); normalized `Usage`, price table, `Ledger`; the providers' error bodies | sends through `send_logged`; dispatch by macro, no trait |

The graph is acyclic and the network
side never touches the vault side; `app` is the only bridge. av-store
knows neither: `app` turns the indexing's texts into its rows.

### av-vault's core

- **`schema`**: the remote keys and folder names as constants, next to the
  roles they describe, and the vault's format (`VAULT_FORMAT`,
  `vault.md#vault-config`); the app imports them (`vault.md#remote`,
  `vault.md#vault-layout`).

  ```rust
  pub mod remote { pub const GMAIL_ID: &str = "gmail-id"; pub const MESSAGE_ID: &str = "message-id"; /* calendar-id, sync-token, time-min, event-id, etag, snapshot, event-type */ }
  pub mod layout { pub const TOPICS: &str = "Topics"; pub const EMAIL: &str = "Email"; /* the folders New writes to, Calendar, Conversations, Scans, Attachments, Accounts (BANK_ACCOUNTS), .trash, .avelor/accounts, .avelor/watches, .avelor/vault.yaml */ }
  ```

- **One copy of the truth in `Document`**: the envelope holds the metadata,
  read through accessors and changed through setters. `envelope` is an
  `Option` — a file without frontmatter, or with a broken one, has none, and
  is never written (`vault.md#files`) — and `Document` keeps its `id` beside
  it, since such a file goes by the catalog's, or one made up. `OnDisk`
  holds what the file held at the last read or write, with its stamp (`saving.md#the-stamp`); a conflict or a failed
  write in `Index::write_change`, which `update` and `save_content` call,
  puts back a clone of envelope and body.

  ```rust
  pub struct Document {
      id: Id,
      envelope: Option<Envelope>,  // the only copy of the metadata
      content: String,
      format: FileFormat,
      disk: Option<OnDisk>,        // what the file held at the last read or write
      err: Result<()>,
  }
  ```

- **`conversation`**: an `impl Conversation` with `path_to`, `leaf_from`,
  `add`, `activate` and `ConversationMessage::is_reply`, the tree rules the
  assistant follows.

## Host modules

| Module | Responsibility |
|---|---|
| `main.rs` | logger, panic hook, the config (`load_config`), the run's language (`texts::init`, given the system's languages), a failed start's box with the log's folder |
| `shell.rs` | what the main window decides on every platform: its state, the UI task loop (`run_tasks`) and the re-entrancy net, Close to `App` (`architecture.md#platforms`) |
| `page.rs` | the page (`app/static/index.html`), the same on every platform, with its preferences, the shipped blueprints, the texts in the run's language, its own filled in (`worded`), the platform's `BRIDGE_JS`, and its content security policy (`with_policy`) |
| `embedded.rs` | what the build compressed into the exe, inflated (`text`, `bytes`): the page, the catalogs and the sample vault |
| `texts.rs` | the catalogs the build wrote, the run's language (`init`, `locale`: its catalog and its tag), the texts the host shows or writes itself (`text`, `filled`, `of`, `Text::render`), a text the page shows (`Text`: a key and its arguments, a date or money among them); its tests |
| `blueprints.rs` | the shipped blueprints (`app/blueprints/*.yaml`, `vault.md#topic`), the kinds of topics: their facts with their types and which identify, how they end, checks and labels, read with `shipped`, as the page's data block (`json`), their words keys of the catalogs worded in the run's language; their tests |
| `window.rs` | the main window with the page: what each platform's backend provides (`run`, `UiSignal`, `BRIDGE_JS`; `architecture.md#platforms`) |
| `sys.rs` | the platform's services: what each backend provides (`architecture.md#platforms`), the app's folders (`Folders`), the page's zoom levels |
| `sys/win32/paths.rs`, `sys/win32/dialogs.rs` | the app's folders (`folders`: the config, the log, the web view's profile, the catalogs), the mark of the web; folder picker, message boxes, ShellExecute |
| `window/win32.rs`, `window/win32/window.rs` | `run`; Win32 window, wndproc, size persistence, the session's end; the clock's timer (`WM_TIMER` → `App::on_clock`); `UiSignal` (`WM_TASK`, `WM_CLOSE_NOW`); Close to `App` |
| `sys/win32/images.rs` | image previews with WIC (`preview`): decoded, upright by the EXIF orientation, scaled to fit, JPEG; COM on a worker (`ComThread`); of an image's bytes through a file in the user's temporary folder (`preview_bytes`) |
| `window/win32/webview.rs` | WebView2 environment/controller, message handler, the page held to itself (`hold`), `NavigateToString`; App's outbox (`PostWebMessageAsString`) |
| `sys/linux/paths.rs`, `sys/linux/dialogs.rs` | the same in the XDG folders, with GTK |
| `window/linux.rs`, `window/linux/window.rs` | `run`: the `gtk::Application`, the page loaded (`load_html`), the session's end; the window, size persistence; the clock (a GLib timeout); `UiSignal` (`glib::idle_add_once`); Close to `App` |
| `sys/linux/images.rs` | the same with gdk-pixbuf, an image's bytes read in memory (`PixbufLoader`) |
| `window/linux/webview.rs` | the WebKitGTK web view with its network session, the script message handler `host`, the page held to itself (`hold`), App's outbox (`evaluate_javascript`) |
| `app.rs` | `App` (all state), the config writes no request asked for (`save_window_state`, `remember_vault`), `on_web_message` (every message to `protocol`), `post_text` / `post_event` through the outbox, `edit` and `edit_written`, entity pushes, `on_clock`, `access_changed` |
| `app/vault.rs` | `Vault`: the open vault's folder, av-vault's `Index` and the catalog's thread, private: read through `index`, edited through `App::edit`; `content`, `save_content`, `reload`, `refresh`, `changed_at`, `require_written`; every change of the index sent to the catalog in its order, `catalog_key`; its steps, `history` |
| `app/runtime.rs` | `run*` (with `run_on_catalog`), `on_ui`, `Progress` (`send`, coalescing `send_latest`), `UiQueue` / `UiTask` (`close_window`) |
| `catalog.rs` | the catalog's thread (`CatalogThread`, `vault.md#catalog`): `open`, the writes `put`, `forget`, `keep_only`, logged when they fail and leaving the catalog behind, `ask` for a worker; what it holds (`CatalogState::current`, `Unavailable`) |
| `search.rs` | `search` (`vault.md#search`): an entity's words (`words_of`), the catalog's rows on its thread (`rows_holding`, the agent's `vault_search` too), one rule for them (`holds`), the excerpt; its dispatch tests |
| `indexing.rs` | the indexing (`vault.md#opening`): `run_indexing` with av-vault's `index_vault` on a worker, its batches into the index, the catalog and the page (`Vault::apply_indexed`, `keep_indexed`, `indexing_done`), `indexing`; then the jobs whose journals say what is left (`go_on`); its dispatch tests |
| `protocol.rs` | the protocol: envelope, `Req`; the dispatch tests |
| `commands.rs` | the table of the page's commands (`COMMANDS`), what each needs of the vault (`Needs`, `needs`), their args, `run` |
| `testing.rs` | the test harness: a temporary vault, `Harness::call`, the collected events, `undoes`, `FakeOllama` (with tools and tool calls too) |
| `close.rs` | closing the app (`CloseState`): the `close` event, its answer `close_ready`, the wait for a page that doesn't answer; the session ending, answered without the page (`on_session_end`); its dispatch tests |
| `jobs.rs` | the jobs helper: a job's kind (`JobKind`); start, update, stop and end a job (the `job` event), `run_job`, `cancel_job`, what waits for the end of the vault's jobs (`stop_vault_jobs`); their journals (`journal_job`, `hand_over`, `close_journals`); Pause and Resume (`pause_job`, `resume_job`, `job_rests`, `hold_job`); a job's summary (`count_summary`); its tests |
| `journal.rs` | a job's journal on this PC (`Journal`, `Work`, its lines) and what a vault's journals say is left (`left`): the chain, what ended the app twice; its tests |
| `api.rs` | the app's own commands: `ready`, `set_prefs`, `window`, `page_error` |
| `vaults.rs` | the vault's lifecycle: `switch_vault`, once the old vault's jobs have ended (`switch_to`), `new_vault` and its check ahead (`check_new_vault`), a folder looked through before it is one (`survey_folder`), a vault opened with its accounts, watches and settings (`open_vault`), `vault_shown`, `rebuild_index`, `reveal_vault` |
| `open.rs` | what Avelor opens outside: `open_url`, `open_file` and the types it opens (`may_open`), `show_file`, a folder shown (`reveal`), a navigation the web view refused (`open_refused`) |
| `outside.rs` | files changed outside the app: a look at all the vault's files on a worker (`look`, `saving.md#look-at-all`), what it found taken in, the event `files_changed`; the watch that asks for one (`watch`, `rung`); its tests |
| `documents.rs` | a document's content in the editors: `load_doc_content`, `save_doc_content`, `check_files`, taking in files changed outside the app; `set_editing`; `DocumentState`, the documents in edit mode and the app's version of each one in conflict; the versions held, kept when nobody answers (`keep_held`); their dispatch tests |
| `edits.rs` | what the commands that edit the vault share: an edit's answer (`answer`, with `Conflict`), what a step names an entity by (`named`), the copy a conflict leaves (`keep_conflict_copy`, calendar sync's too) |
| `trash.rs` | the trash: `list_trash`, `restore_entity` (an edit, answered like the structural commands), `delete_trashed`, `empty_trash` |
| `structure.rs` | the structural commands: `create_entity`, `duplicate_entity`, threads, topics (`create_topic`, `set_topic`), a transaction's link and transfer, `edit_entities` (titles, stars, archiving, labels, links, a topic joined or left, each type's fields), deletes, `reload_entity`; their answers; their dispatch tests |
| `notes.rs` | Import a file of the vault that isn't Avelor's yet (`import.md#notes`): what its card says, `import_note`, and the job of `import_notes` with its backup |
| `new_entries.rs` | the new entities whose card is open (`saving.md#new-entries`): left untouched, one is taken back; its dispatch tests |
| `undo.rs` | undo and redo (`saving.md#undo`): `History`, `App::step`, the commands `undo` and `redo`; their dispatch tests |
| `args.rs` | the command line: the vault to open, whether the lessons start, the day it is (`development.md#command-line`) |
| `clock.rs` | the vault's clock: `App::now`, which dates every new entry, and `App::today`; the system's, or a day the command line or the sample sets |
| `config.rs` | `config.yaml` (`ConfigStore`: read through its getters, each setter writes the file) |
| `contacts.rs`, `contacts/` | two contacts made one (`contacts_merge`): the other's topics, labels, text and Google links joined, its id an alias (`contact.merged`) that `Index::entry` follows, until `contacts_tidy` names the kept contact wherever the alias was (`Document::rename_refs`, on the frontmatter as YAML) and drops it; the entries and fields a contact takes, shared with the contacts import; contacts' photos (`photos.rs`): chosen, dropped, pasted or Google's, made JPEGs of at most 512 x 512 (`sys::preview`, `preview_bytes`), set and removed as steps (`Index::set_photo`), sent as `data:` URLs; the tests in `contacts/tests.rs` |
| `accounts.rs` | both kinds of account: the one pass over `.avelor/accounts/` on vault open, the events `accounts` / `account_removed`, `disconnect_account`, `remove_account`; their dispatch tests |
| `google/accounts.rs`, `google/sign_in.rs`, `google/oauth.rs`, `google/contacts.rs`, `google.rs` | Google account files, scope levels, the `GoogleAccounts` sub-state; an account connected through the browser, or that cancelled (`SignIn`, `connect_google`); the OAuth client, the build's or the user's own (`google.client`); the contacts import (`contacts_read`, `contacts_import`, Google's contact as the vault's, its photo downloaded on Import, what was reviewed and what Google deleted) and its daily read (`set_contacts_sync`, `auto_sync`); disconnecting; `finish_sync`, the end of every sync of an account |
| `auto_sync.rs` | what the auto-syncs share (`#the-clock`): a source (`Source`), its look (`tick`) and the look's answer (`answered`, `Turn`), the sync points (`changed`, `activated`), the schedule (`AutoSyncs`, `SYNC_EVERY`); it knows no source; its tests, with a source of their own |
| `feature_settings.rs` | the settings several features share, as their files keep them: `ModelChoice`, `Reading`, `Analysis`, `WatchKind`, and an account's email import (`FetchEmail`, `FetchFilter`, `AttachmentSettings`, `AutoSync`); types only, it knows no feature |
| `config/files.rs` | the config-file helpers (`accounts.md#design`): `SecretFile`, `ConnectionStatus`, `write_yaml`, `load_config_files`, `free_stem` |
| `settings.rs` | what the Settings page sets: the language as `ready` tells it (`language`), `set_language`, `set_theme`; its dispatch tests |
| `me.rs` | who the user is in the open vault (`config.yaml` `me`): `set_me`, `by`, which `App::edit` has a new entity's source name (`vault.md#sources`); its dispatch tests |
| `sample.rs` | the sample vault (`vault.md#sample`): its copy written, opened and left (`open_sample`, `leave_sample`), started over and that undone (`restart_sample`, `undo_restart_sample`); its dispatch tests |
| `kept.rs` | what Avelor keeps on this PC outside the vaults, in the app's folders (`sys::Folders`), the journals among it: `kept`, `reveal_data`, `remove_data`, and the removal once the window is gone (`remove`); its dispatch tests |
| `about.rs` | About (`ui.md#about`): `about`, the version, the license and the log's folder, and `reveal_log`; its dispatch tests |
| `vault_settings.rs` | the vault's own settings (`.avelor/vault.yaml`): the `VaultSettings` sub-state, loaded on vault open, `set_vault_settings`, the event `vault_settings`; its dispatch tests |
| `ai/context.rs` | the context builder: what the AI is told about a conversation's linked document or thread, each as its file with its attachments' read text, within a budget, each as far as its classification reaches the model; an item's file for a tool (`file_of`); its tests |
| `ai/policy.rs` | what reaches a model: how far an entity's classification reaches one on this PC and one off it, whether a model runs on this PC, a `masked` entity's values as placeholders and the reply's values filled in; its tests |
| `chat.rs` | the assistant: `chat_open`, `chat_send`, `chat_stop`, `chat_select`, the events `conversation` and `ai_delta`; a reply as a run of the chat's skill: whether its model takes tools (asked once a session), the run's actions carried out (its model's calls, the spend limit before each after the first, the tools, a search on the catalog's thread), the step line; streamed replies, the request from the shown path and the linked entity, ids as handles; `create`, a new AI conversation (also the email analysis's chat); dispatch tests against a fake Ollama |
| `agent.rs`, `agent/` | the agent (`assistant.md#tools`): a skill's record (`Skill`, `CHAT`: its tools, steps, instructions, model pick, its prompts' version); a run as plain data changed only by `run::advance` (the steps, a call made before refused, a last call without tools); handles for ids (`handles.rs`); the tools (`tools.rs`: each declared once, lenient arguments, rows within a budget through the gate; `vault.rs`: search, get, agenda; `money.rs`: transactions and `calculate`, its expressions in `calc.rs`); its tests on a vault |
| `proposals.rs` | the tasks a reply proposes (`assistant.md#proposals`): `apply_proposals`, `drop_proposal`; their dispatch tests |
| `ai/accounts.rs`, `ai.rs` | AI account files, key and spend file, the `AiAccounts` sub-state with `choose` and `check_limit` (a feature's model pick checked; the spend limit); the AI commands (connect, models, settings) and `account_used` |
| `sample/ai.rs` | the AI set up in the sample taken along into the open vault (`accounts.md#sample-ai`): `sample_ai`, `take_sample_ai` |
| `ai/calls.rs` | every call to a model (`App::call_model`): those to the models on this PC one at a time, one model in memory (`architecture.md#model-calls`); its tests |
| `ai/queue.rs` | an AI job's queue (`AiQueue`): its items one after the other on one account, what a stop left, the failures and their notice; the email analysis's, the attachments' and the scans' reading; its tests |
| `email.rs`, `email/` | Fetch email: `email_labels`, `email_search`, `email_headers`, `email_fetch`, `set_fetch_email`, `set_email_sync`; `EmailState`; the fetch job as plan → run → apply with its pure pieces (`plan_fetch`, `Downloaded::parse`, `Keep`, `fetch_action`, `email_entity`, `attachment_entity`); the attachments saved in the apply; the auto-sync (`auto_sync`, `sync_query`); a fetch's attachments handed to their reading, its new emails to the analysis; an email saved as a file (`EmailFile`, `write_email`, `import.md#files`), and a folder of them (`email_folder`, `email_folder_search`, `import.md#email-folder`); their tests; its parts in `email/`: `preview.rs`, `fetch.rs`, `entities.rs`, `apply.rs`, `files.rs`, `folder.rs`, `auto_sync.rs`, the tests in `email/tests.rs` |
| `attachments.rs` | the attachments' reading (`email.md#attachments`): what a document takes (`step_for`, pure), the read job one file at a time (`read`, `AttachmentState`), the text written while the body is empty, the analysis started at its end; its tests against a fake Ollama |
| `analysis.rs`, `analysis/` | the email analysis (`email.md#analysis`): the vault's `context`, the request per level, its parser and its writes (pure: `request_for`, `parse`, `apply_lite`, `medium_messages`), a document's, an attachment or a scan (`document_request`, `parse_document`, `apply_document`), the analysis job one email or document at a time (`analyse`, named by its `Batch`, `AnalysisState`); its tests against a fake Ollama; its parts in `analysis/`: `context.rs`, `request.rs`, `answer.rs`, `apply.rs`, `job.rs`, the tests in `analysis/tests.rs` |
| `calendar.rs`, `calendar/` | Google ⟷ vault event mapping (pure: `from_google`, `to_google`, `event_entity`, `exception_of`); an account's calendars listed and checked as sources (`list_calendars`, `set_calendar_source`); `calendar_sync` and `set_calendar_sync`; `CalendarState`; the sync job as plan → run → apply, with the trash's deletes; the auto-sync (`CalendarAutoSync`) and what waits for it (`waiting_push`, `waiting_delete`); their dispatch tests; its parts in `calendar/`: `sources.rs`, `mapping.rs`, `auto_sync.rs`, `plan.rs`, `apply.rs`, the tests in `calendar/tests.rs` |
| `tasks.rs`, `tasks/` | Google's task lists ↔ vault (`tasks.md`): the mapping (pure: `from_google`, `fields_of`, `task_entity`); the lists listed and checked as sources (`list_task_lists`, `set_task_list_source`); `task_list_sync`, the sync job as plan → run → apply; what becomes of a change (`access`, `kept_by_google`); the auto-sync (`set_task_list_sync`, `TasksAutoSync`); `TasksState`; their dispatch tests; its parts in `tasks/`: `sources.rs`, `mapping.rs`, `auto_sync.rs`, `plan.rs`, `apply.rs`, the tests in `tasks/tests.rs` |
| `watches.rs`, `watches/folders.rs` | watch files in `.avelor/watches/` (`images` and `pdf` watches, with Keep original; `statements` watches with their bank account), the `Watches` sub-state, globbing, listing; the watch commands, the events `watches` / `watch` / `watch_removed`, their dispatch tests |
| `bank.rs`, `bank/` | account statements (`import.md#statements`): the reader of comdirect's CSV export (`read`), what a statement adds to its account (`plan`) and the transfers it pairs (`pairs`), each pure; `statements_import` as a job, `set_bank_account`; their tests, the reader's on `data/statements`; its parts in `bank/`: `comdirect.rs`, `plan.rs`, the tests in `bank/tests.rs` |
| `bank_accounts.rs` | the vault's bank accounts for the features that ask about one: `is_account`, `new_account`, `currency_of`, an amount as a model reads it (`money_text`), transactions by their statement (`by_statement`) |
| `recurring_payments.rs` | recurring payments (`vault.md#recurring`): `create_recurring_payment`, `set_recurring_payment`, `set_transaction_recurring_payment`; the recurring payment a new transaction of the import joins (`join`, pure; `join_new`), a recurring payment's days from av-vault's `schedule`; their tests, on the forged vault's recurring payments and the December statement |
| `scans.rs`, `scans/` | Import scans and PDFs (`import.md#import-scans`): `scan_list`, `scan_read`, `scan_previews`, `scan_open`, `scan_import`; files and folders picked without a watch (`import.md#files`): `pick_files`, `import_files`, `email_folder_import`, `scan_folder`; the events `scan_page` / `scan_preview`, reading as a job (`readable`, the file read through `reader.rs`), `scan_document` (pages → document), the file kept beside its document or a PDF of its images, the documents imported handed to the analysis; their dispatch tests; its parts in `scans/`: `read.rs`, `import.rs`, `previews.rs`, the tests in `scans/tests.rs` |
| `reader.rs` | what a file reads to, shared by Import scans and the attachments' reading: its `Kind` by extension; `read` with an `Engine` (a model), its failures in words (`ReadError`); a PDF's plan (`plan_pdf`, pure, tested; `import.md#reading-pdfs`); a text file's markdown (`text_of`), the model's request (`ask`, streamed) and its answer cleaned (`clean`, `word_count`); its tests |

## Platforms <a id="platforms"></a>

**Platform code, by area**

| Area | Windows | Where | Linux |
|---|---|---|---|
| Folders | `%LOCALAPPDATA%\Avelor` (known folder): config, log, WebView2 profile, catalogs, journals | `sys/*/paths.rs` | `$XDG_CONFIG_HOME/avelor` for the config; `$XDG_STATE_HOME/avelor/log` and `…/journal`; `$XDG_DATA_HOME/avelor/webkit` and the cache folder for the web view; `$XDG_CACHE_HOME/avelor/catalog` for the catalogs |
| Window, main loop, UI queue | Win32 window; `PostMessageW(WM_TASK)` wakes `run_tasks` | `window/*/window.rs` (`UiSignal`) | `gtk::Application` (`NON_UNIQUE`, one process per start as on Windows) and an `ApplicationWindow`; `glib::idle_add_once` wakes the queue (`MainContext::invoke` would run it at once on the UI thread, inside the task that woke it) |
| Fullscreen | F11 from the controller's `AcceleratorKeyPressed`, or the page's `window`; the frame removed and the monitor filled, the placement from before restored | `window/*/window.rs`, `window/win32/webview.rs` | F11 from an `EventControllerKey` in the capture phase, ahead of the web view; `fullscreen()`, `unfullscreen()` |
| Zoom | Ctrl+Plus, Ctrl+Minus and Ctrl+0 from the controller's `AcceleratorKeyPressed`, or the page's `window`, `SetZoomFactor`; Ctrl+wheel and a pinch are WebView2's own (`SetIsZoomControlEnabled`); kept on `ZoomFactorChanged` | `sys.rs` (`Zoom`: Chromium's levels), `window/linux/window.rs`, `window/win32/webview.rs` | the keys from F11's `EventControllerKey`, Ctrl+wheel from an `EventControllerScroll`, both in the capture phase, ahead of the web view; `set_zoom_level`, kept when `zoom-level` changes; a pinch is WebKitGTK's own |
| Session end | `WM_QUERYENDSESSION`, `WM_ENDSESSION` | `window/win32/window.rs`, `window/linux.rs` | `query-end` (the application registers with the session manager), SIGTERM, SIGHUP and SIGINT (Ctrl+C in a terminal) |
| Web view | WebView2: `PostWebMessageAsString`, `WebMessageReceived`, `NavigateToString`; `NavigationStarting` and `NewWindowRequested` refuse leaving the page, the context menu and DevTools in a debug build only, `ProcessFailed` logged | `window/*/webview.rs` (`BRIDGE_JS`, `hold`); `rpc.js` | WebKitGTK 6.0: a script message handler `host`, `evaluate_javascript`, `load_html`; `decide-policy` refuses leaving the page, the context menu (`context-menu`) and developer extras in a debug build only, `web-process-terminated` logged |
| Theme | the one picked (`config.yaml` `theme`), else Windows' theme for apps (`AppsUseLightTheme`): the title bar (`DWMWA_USE_IMMERSIVE_DARK_MODE`) and the web view's ground before the page paints (`SetDefaultBackgroundColor`), again on `WM_SETTINGCHANGE` and when another is picked (`UiSignal::theme`); WebView2's `prefers-color-scheme` follows Windows' setting | `window/win32/window.rs`, `window/win32/webview.rs` | GTK's theme: the window's, whatever is picked, and through it WebKitGTK's color scheme |
| Language | the display languages (`GetUserPreferredUILanguages`); WebView2's `Language` | `sys/*.rs` (`languages`), `window/*/webview.rs` | the languages GLib reads from the environment (`language_names`); the web context's preferred languages |
| Dialogs and shell | `IFileOpenDialog`, `MessageBoxW`, `ShellExecuteW` | `sys/*/dialogs.rs` | `gtk::FileDialog`, `gtk::AlertDialog`, `gtk::UriLauncher` and `FileLauncher` (they use the XDG desktop portal where there is one) |
| Saved attachments | the mark of the web: zone 3 in the file's `Zone.Identifier` stream (`mark_downloaded`), for SmartScreen and Office's Protected View | `sys/*/paths.rs` | none: Linux has no such mark |
| Image previews, EXIF, HEIC | WIC | `sys/*/images.rs` | gdk-pixbuf (`apply_embedded_orientation`); WebP and HEIC where their loaders are installed |
| HTTP | WinHTTP; cancelling closes the handles | `av-http/src/win32.rs`, `linux.rs` | libsoup 3 (`soup3`): it comes with WebKitGTK as WinHTTP comes with Windows; a session per worker thread and timeout, since a libsoup session stays on the thread that made it; cancelled through a `gio::Cancellable` |
| SQLite | `winsqlite3.dll` in System32, linked by `raw-dylib` (no import library); FTS5's trigram tokenizer needs 3.34 or later | `av-store/sqlite.rs` | libsqlite3, which WebKitGTK brings; `libsqlite3-dev` to link |
| Secrets at rest | DPAPI | `av-utils/secret.rs`, `fs.rs` | a key file only the user can read: `protect` keeps the bytes, `fs::write_private` writes the file (0600) |
| Random | BCrypt | `av-utils/random.rs` | `getrandom` |
| SHA-256 | BCrypt | `av-utils/sha256.rs` | GLib's `Checksum`, as glib comes with GTK |
| File permissions | `readonly()`, `set_readonly(false)` before deleting from the trash | av-vault `vault/trash.rs` | a Unix form for each: `readonly()` is true only when no one may write; `set_readonly(false)` makes a file world-writable (`delete_trashed`) |
| Editor | developed against WebView2 (Chromium): `contenteditable`, the selection | `editor/editor.js` | WebKitGTK's `contenteditable` and selection differ; `markdown.selftest.html` runs in both (`markdown.md#testing`) |
| Files from outside | WebView2 gives the page a dropped file and a pasted image (`DataTransfer` `files`) | `features/panel/contact-photo.js`, `ui/dropzone.js` | WebKitGTK keeps them from the page: `DataTransfer::allowsFileAccess` is false on every port but Apple's (webkit.org/b/271957), so a drag or a paste from outside lists no `Files` type and holds no file, and `getData('text/uri-list')` leaves out its `file:` addresses; text and web addresses come. A pasted image held in memory comes again from 2.54.1 on (webkit.org/b/325114), a dropped or copied file doesn't (webkit.org/b/320301). Only the host can read an image on the clipboard (GDK's clipboard) |
| Icons and fonts | inline SVGs from Fluent UI System Icons (MIT), one sprite (`app/static/icons`, `build.rs`); Segoe UI | `css/tokens.css` (`--f-chrome`) | the same SVGs, since the Segoe font can't be shipped; `--f-chrome` already ends in `system-ui` |

**The platform layer.** `app/src/window/` holds the main window and its web
view, `app/src/sys/` the platform's services, which know neither the window's
decisions nor the page: a module per platform in each. `window.rs` and
`sys.rs` state the contract, what each backend provides, and re-export one
backend's items. They hold the only `cfg(target_os)` in `app/src`
outside tests. Two of the items stand in for an `HWND`: `UiSignal`
(`Send + Sync`), which `UiQueue` holds to reach the window (tests use
`UiSignal::none()`), and `Owner`, what a `UiTask::Modal` gets. The
dialogs wait in the platform's modal loop (`IFileOpenDialog`;
`gtk::FileDialog` in a nested `glib::MainLoop`), so `App::on_ui` keeps
its meaning.

**The shared shell.** `shell.rs` holds what the main window decides:

- the queue runner and the re-entrancy net (`App` in a
  `RefCell<Option<_>>`, the deferred flag, the modal count;
  `architecture.md#one-way-in`);
- close, the app's own close and the session end;
- the window active again (`App::on_activated`);
- the clock (`App::on_clock`);
- the window state;
- a navigation the web view refused (`open::open_refused`).

Each platform's window only turns its native events into calls on it,
so the subtle part is written once:

| Event | Windows | GTK4 |
|---|---|---|
| Close | `WM_CLOSE` | `close-request` |
| Activation | `WM_ACTIVATE` | `notify::is-active` |
| Clock | `WM_TIMER` | `timeout_add_seconds_local(60)` |
| Window state | `WM_EXITSIZEMOVE`, a change of maximized; never while fullscreen | `notify::maximized`; the size on close (GTK4 has no window position); before fullscreen, never during it |

**The page's bridge.** `page.rs` builds the page for both platforms:
the bundle, the preferences and texts blocks and the platform's
`BRIDGE_JS` inlined before the bundle. The
bridge defines `window.host.post(text)` and calls
`window.host.receive(text)`, which `rpc.js` sets. On WebKitGTK the page
posts to `webkit.messageHandlers.host`, and a reply is
`evaluate_javascript` of `host.receive(…)` with the text as a JSON string
literal.

**The page held to itself.** The page trusts its own bundle only
(`architecture.md#threats`), and the web view holds it to that:

- **Its policy**: a content security policy (`page::with_policy`) lets
  only the two scripts the page carries run, by their SHA-256, so no
  handler or `javascript:` link in a document or a model's reply does;
  styles inline; images only as `data:` URLs (the scans' previews), so a
  web image never loads, nor carries anything out in its address; nothing
  fetched, framed or sent.
- **No way out**: the page's own load goes through, every navigation after
  it and every new window is refused (`hold`); the app opens a web, email
  or phone link in its default app, as `open_url` does
  (`open::open_refused`), and only logs anything else. The page refuses a
  drop nothing takes, so a file dropped onto the window never replaces it
  (`ui/dropzone.js`).
- **Release builds**: no context menu and no DevTools; a debug build has
  both.

**The crates.** av-http's `client.rs` is portable (the builder, logging,
multipart, `send_logged`), with a backend module per platform behind the
same `Client` / `Request` / `Response`; a `Response` isn't
`Send` on either. av-utils picks its `random` and `secret` per platform.
av-store's binding is the same on both; only the library it links
differs (`cfg_attr` on its `extern` block).

## Page <a id="page"></a>

ES modules
make the page, each with its own scope: a file's dependencies are its
`import` lines, and the order the modules run in follows from them
(`development.md#the-bundled-page`). Every module but `app.js`, the entry,
is in a layer folder (`core/`, `editor/`, `model/`, `ui/`, `features/`) and
imports only from its own layer or a lower one, which the build checks;
nothing imports `app.js`.

| File | Role |
|---|---|
| `core/clock.js` | the vault's clock (`clock.rs`): `timeNow`, which whatever means today or now asks in place of `new Date()` (`tests/page.rs` looks), `setClockDay`, and `everyNewDay`, run at midnight and when the day is set |
| `core/dom.js`, `core/store.js`, `core/cache.js`, `core/format.js` | `$`, the element factory `newEl` (every element `features/` and `ui/` make), `pressable` (with the keydown that presses one), `titled`, `oncePerFrame`, `placeChildren`, `keyedList`, `typing`; observable store (`setState`/`subscribe` with `Object.is`, one selector or an array of them, a subscriber's error reported as uncaught, `reportLater`); per-id content cache; the date helpers (`parseDate`, `isoInstant`, `dayStart`, `daysBetween`, `addDays`, `sameDay`, `weekStartOf`, `monthStartOf`, `monthEndOf`, `localDay`, `relativeDay`), and every date format of the page (`TIME_FORMAT`, `MONTH_YEAR`, …, `shortDate`, `pageDate`) and the order of texts (`compareText`), in the page's locale |
| `core/text.js` | the page's texts: `t`, a text of the run's catalog, `parts`, one with an element in it, `textOf`, one the host sent, `ordinal`, and the run's `locale` (`localization.md`) |
| `core/rpc.js` | the protocol: `rpcCall`, `rpcOn`, `RpcError` (`api.md#the-page-side`); an undo step's group (`newGroup`) |
| `core/actions.js`, `core/match.js` | the action registry, the commands and the keys Go to lists (`listedActions`, `keyedActions`), the one global key handler and the keys' names (`shortcutKeys`, `shortcutText`); names found by words typed (`fit`) |
| `editor/editor.js`, `editor/markdown.js` | `createEditor`, which makes its parts for each editor (`editor/selection.js`, `editor/blocks.js`, `editor/tables.js`, `editor/shortcuts.js`, `editor/copy.js`, `editor/paste.js`); `isLink` (`editor/links.js`); the tags both read (`editor/tags.js`); `serializeMarkdown` |
| `model/state.js` | the store and its schema (the vault's state, the selection, the filter, `NO_FILTER` while it holds nothing back, the list of what is left out beside each list (`notKey`), and what is gone taken out of both (`filterWithout`), the words box, the counters, `dirty_docs`, `conflicts`, `notices`, the preferences); `savePrefs`, `setNotice`, `showError` |
| `model/entities.js` | the Maps `entities`, `topics`, `threads`, `accounts`, `watches`, the vault's settings (`vaultSettings()`); the merged contacts' `aliases` and the entity a reference names (`entityById`, an alias followed); the selectors (`inTopics` with `NO_TOPIC`, `topicScope`, `pageTopic`, `topicHere`, `topicsInOrder`, `topicNames`, `sourceKeyOf`, a synced calendar's entity (`calendarEntityOf`), `accountWatch`, `getMeta`, `knownThreads`, `threadMembers`, `threadTopics`, the conversations with an AI, what a link is likeliest to go to: `likelyFirst`) |
| `model/filter.js` | the filter: a test per criterion (`matchesFilter`, `failedBy`, whether it holds anything back: `narrows`), which of them each lens follows (`lensFollows`, `lensFilter`, and for what to link to `linkFilter`) |
| `model/dates.js` | the filter's dates: whether a date is in them (`inDates`), in words (`datesText`), the ranges to pick by name (`namedDates`) |
| `model/named.js` | the vault's contacts by their keys (`contactIndex`, `phoneKey`), the contact a ContactRef names (`contactOf`), those an entity or a transaction names (`namedIn`, `namedInTransaction`), found once per change |
| `model/has.js` | what an entry has, as the filter asks for it: a file, attachments, links, and its lack in words (`HAS`) |
| `model/types.js` | the types the filter offers: the ten by kind, the documents' own, the tasks' states (`TYPES`, `ownTypes`, `TASK_STATES`), those of an entity (`typesOf`, `typeOf`), whether a task is overdue (`isOverdue`) |
| `model/lessons.js` | the lessons (`ui.md#lessons`): their steps, when each is done (`look`), which lessons are (`lessonsDone`); the puzzles' progress too |
| `model/puzzles.js` | the sample's puzzles (`ui.md#puzzles`): their entries, their steps, whether all they need is there |
| `model/selection.js` | the one writer of the selection (`setSelection`, by the rules of `selectionAfter`), what the panel shows of it (`panelMode`), what a new entity's card covers (`coveredMode`), the day view's listing (`dayShows`); the selection published minus what is gone (`commitExistingSelection`) |
| `model/links.js` | what an entity or a thread links to and what links to it (`linksOf`), and an email's attachments (`attachmentsOf`), from one index of all links, made anew when it is first asked for after an entity changed |
| `model/bank.js` | the bank accounts: their types (`ACCOUNT_TYPES`), an account's statements (`statementsOf`) and how far they go (`statementsEnd`), its ledger, the posted transactions with the balance after each (`ledger`); a transaction by its id (`transactionById`), its types, party, name, a transfer's other half and its topics through its link or its recurring payment (`TRANSACTION_TYPES`, `partyRef`, `transactionName`, `pairOf`, `linkTopics`); the accounts and statements in the filter, and whether a transaction is in it (`bankScope`, `transactionMatches`); the recurring payments: a transaction's day, party's name and recurring payment, an account's recurring payments, their amounts, party names, occurrences paid, off, missed or extra, those expected to a day, the next, how often and how many a year (`transactionDay`, `partyName`, `recurringPaymentOf`, `recurringPaymentsIn`, `amountsOf`, `withAmount`, `amountOn`, `partyNames`, `occurrences`, `expectedIn`, `nextOccurrence`, `howOften`, `perYear`); the horizon and an account's balance on it (`horizonOf`, `balanceOn`) |
| `model/calendar.js` | what the calendar shows: the events in the filter with their recurring events expanded (RFC 5545 lines), the tasks due, a task's statuses in words (`TASK_STATUSES`), the day an entity shows on (`calendarDayOf`) |
| `model/schedule.js` | the schedules, an event's and a recurring payment's: their RFC 5545 lines read (`parseSchedule`, `ruleSupported`) and expanded from a first start (`scheduleStarts`); a recurring payment's period and its day as an RRULE line and back, and how many times a year a rule repeats (`scheduleLine`, `periodOf`, `timesAYear`) |
| `model/documents.js` | the save pipeline (`saving.md`): the content cache, the dirty state, saves and autosave, an editing session's group (`beginEditSession`), the conflicts, the documents in edit mode (`editorRoots`, `reportEditing`) |
| `model/trip.js` | a trip's events: their types, means and states, whether an event is one (`isTripEvent`), the zones of its ends, the places the vault's name and the zone each had last (`placeZone`, `tripPlaces`), what a row tells of one (`tripSummary`); a trip's route, its stops and legs from its events or its sketch (`routeOf`, `nightsOf`), where it doesn't go on as it arrived (`issueText`, `zoneIssuesOf`), where an event is on it (`routeSpot`), what it lacks (`tripGaps`), the trips a person's ID documents run out before (`tripsShortOf`), what setting its dates proposes (`setDatesProposal`), and its travelers' work calendars (`workCalendarsOf`) |
| `model/id-documents.js` | a person's ID documents: their contact's list, a type in words and its icon, a type's own fields in words (`idDocumentExtras`), how an expiry stands (`idDocumentState`) and the one that runs out first (`nextExpiry`), a new item's id |
| `model/people.js` | the contacts' circles (`CIRCLES`, `circleOf`), whether a contact is in the filter (`contactInScope`) and its entries there (`entriesOfContacts`, `ui.md#people`) |
| `model/when.js` | a sketched trip's When: its window's days, its lanes and their spans, the windows that fit and what each costs in workdays (`whenOf`) |
| `model/blueprint.js` | the shipped blueprints from the page's blueprints block (`BLUEPRINTS`, `blueprintOf`), a topic's kind and its icon (`kindOf`, `kindIcon`), how one ends (`ENDS`), and the block a new topic of one starts with (`newTopicBlock`); a topic's facts as its page shows them (`factsOf`, `withFact`, `withOwner`), its entries (`membersOf`), what it has spent (`spentIn`), and what its checks find: the gaps, the next steps, how far it is (`checksOf`) |
| `model/topics.js` | the Topics lens's data (`ui.md#topics-lens`): the groups of its tiles (`topicGroups`), what comes next for a topic (`nextOf`) and its money (`moneyOf`) |
| `model/structure.js`, `model/events.js`, `model/new-entry.js` | the structural requests (`structureCall`, the panel's `joinThread`, …, `setTopic`, `editEntity`, `setTitle`, `reloadEntity`); New's entities, made at once and what each starts with (`makeNew`, `openNew`, `forgetNew`, `panel.md#new-entries`); the host's events into the model (`entity`, `entity_deleted`, `content`, the accounts and watches, `vault`, `vault_settings`, `activated`; `forgetVault`), the only writer of the Maps |
| `ui/icons.js`, `ui/menu.js`, `ui/confirm.js`, `ui/toolbar.js` | the icons (`KIND_ICONS`, an entity's by its kind, type or part of a trip: `docIcon`, `iconEl`) and a kind in words (`kindName`); the popup menu (`showMenu`) with its Esc, and a drop-down box that opens one (`dropBox`); the two-click confirm (`armedButton`: one armed button page-wide, which a page rebuilt on every change names by a key); the editors' toolbar, and a tool button with a label and an icon (`toolButton`) |
| `ui/page.js`, `ui/field.js`, `ui/segmented.js`, `ui/check.js`, `ui/text-list.js`, `ui/clipboard.js` | the vault area (`openVaultOp`, `closeVaultArea`) and its pages: their Esc and Ctrl+Enter (`registerVaultPage`), `registerView`, a page declared with what it follows, its `build` and its `fill`; `focusOnPage`, a control focused while the area slides open; `replaceVaultPage`, which shows one as it opens; the top bar's tabs or title (`registerPageTabs`); the parts of a list + detail page (`listDetailPage`, `pageList`, `itemCard` filled by `fillItemCard`, `markCurrent`, `addTile`, `detailPane`, `detailHead`, `stats`, `statCell` filled by `fillStat`, `notice`, `failedRetry`, `detailFooter`), a page of parts beside a list that stays (`partsPage`, `partRow`, `fillPartRow`) and the changes a page shows until the host has them (`sentDrafts`); editing in place (`editTextInPlace`), a card's fields (`fieldInput`, `editField`, a contact typed in: `contactField`), its blocks drawn anew but for the row typed in or pressed (`drawRows`), the Workspace pages' editable field (`penField`, `fillPenField`) and file patterns (`patternField`, `fillPatternField`); the segmented control (`accSeg`, pressed in place by `setSeg`; `accSegMany`), its options words or icons; a check, for what is on or off (`checkButton`, `setCheck`), its mark drawn by the CSS, as each system's font has another; a list of texts as a field (`textListField`); a text on the clipboard and the Copy beside it (`copyText`, `copyButton`) |
| `ui/tab-strip.js` | a strip of tabs, the lens tabs, Settings' and the context column's: one Tab stop, the arrow keys, Home and End (`tabStrip`), each tab tied to the part it shows (`tieTab`) |
| `ui/face.js`, `model/photos.js` | a contact's face (`faceEl`, `ui.md#faces`), its photo when it has one; the photos asked of the host and kept (`photoOf`) |
| `ui/proposal.js` | a proposal's row (`proposalRow`): its box, its icon, its title and why, what stands at its end; Set the dates' and the assistant's |
| `ui/shortcuts.js` | shortcuts drawn as their keys (`keysEl`) |
| `ui/marks.js` | the words of the filter marked (`ui.md#words`): `termsRegex`, `markedNodes`, `excerptNodes` |
| `ui/statusbar.js`, `ui/dropzone.js` | the snackbar of the store's notices, failed calls nobody handled among them, an info notice going on its own, one with Undo (`informUndoable`); what takes a drop and marks where it would land (`dropTarget`, one mark page-wide, every drop target of the page), and dragging an entity between the lenses and the panel (the drag preview, `MEMBER_DRAG` and the lenses that take it, the panel's drop zones) |
| `features/selection.js`, `features/context.js` | the selection (`selectDocument`, `selectById` (a transaction too), `selectDay`, a trip's leg: `selectLeg`, the filter, `openLink`, the marks on what shows the selected entity: `markSelection`; kept across restarts: `restoreSelection`); the context column's tabs and the card's buttons that open them |
| `features/lenses/registry.js` | the lens registry: the tabs, the lenses' elements, and renders (`registerLens`), at most one render per frame of the shown lens (`invalidateLenses`), the lens shown last on start (`restoreLens`) |
| `features/panel/details.js`, `features/panel/id-documents.js`, `features/panel/contact-parts.js`, `features/panel/trip-fields.js`, `features/panel/event-fields.js`, `features/panel/schedule-field.js`, `features/panel/contact-fields.js`, `features/panel/contact-photo.js`, `features/panel/card-menu.js`, `features/panel/classification.js`, `features/panel/panel.js`, `features/panel/chat-view.js`, `features/panel/transaction.js`, `features/panel/recurring-payment.js`, `features/panel/find.js` | what a card shows of its event, task, email, document, recurring payment, record or contact, a task's fields, a type, the fields a document shows only filled and their + Field, a record's own fields, a contact's ID documents (`panel.md#id-documents`), a trip event's fields (`panel.md#trip-fields`), an event's times and Where and the menu of calendars (`calendarMenu`), a schedule as a field and in words, a contact's fields, its face a button for its photo, and a recurring payment's fields editable in place; a card's actions and its menu (`cardActions`, `cardMenu`: which models read it, `classificationOf`, also a card's row where its own differs); the side panel renderer (day view, thread, a trip's leg, standalone card, a new entity's card: `renderNewCard`, `leaveNewCard`, the blocks other modules add to a card, `registerCardBlock`), a conversation about topics or nothing, a topic's Ask and + New conversation (`panel.md#the-chat-view`), a transaction's card (`panel.md#transaction-card`), a recurring payment's sum, occurrences and what may join it, and New recurring payment (`panel.md#a-recurring-card`, `panel.md#a-new-recurring`), its chips, the structural edits it starts, its subscriptions; the find strip, the words marked in the cards shown and stepped through (`panel.md#find`) |
| `features/dashboard/dashboard.js`, `features/dashboard/cards.js`, `features/dashboard/setup.js` | the Dashboard lens: its cards' order and the closed ones, the Cards menu, dragging a card; the cards Getting started (the vault's setup in steps, `setupDone`), Week, Tasks (a task dragged to another column), Upcoming, Payments, Recent files and Recent conversations |
| `features/lenses/assistant.js`, `features/lenses/topics.js`, `features/lenses/topic-page.js`, `features/lenses/documents.js`, `features/lenses/timeline.js`, `features/lenses/calendar.js`, `features/lenses/bank.js`, `features/lenses/recurring.js`, `features/lenses/people.js`, `features/lenses/read-only.js`, `features/lenses/files.js` | lenses, a row's read-only tag and the signs of its files; Assistant is the chat about the whole vault (`ui.md#assistant-lens`); Topics has the topics as tiles by group, and the picked one's page with its description, whose editor `leaveEditModes` leaves with the cards' (`ui.md#topics-lens`, `panel.md#topic-page`); Documents groups its rows by topic and thread, takes entities dropped on those rows, and shows an entity on request (`showInDocuments`, `revealInDocuments`); Timeline has the scrubber with its range (a trip's stop's too, `showWeeks`) and the feed of day blocks, a trip's gaps among them; Bank has the accounts in the scope as tiles, the cash flow and the transactions by month, and its Recurring view the fixed costs (`ui.md#bank`); People has the contacts by circle, the household as tiles (`ui.md#people`) |
| `features/lenses/scrub.js` | the scrubber of the Timeline and Bank lenses (`scrubber`): its head with Today, a track of a bar per week the lens draws, a dashed line at today and the labels under it, the weeks in the filter's dates marked and set by a drag; dates without a day dropped (`leaveDatesWithout`); the weeks (`weeksBetween`, `weekOf`) |
| `features/workspace/models.js` | the models features pick: the AI providers, `aiModelOf`, the picker (`aiModelPicker`), `aiMissingHint`; its way to the AI models page is the `models.open` action |
| `features/workspace/sources-page.js`, `features/workspace/source-shown.js`, `features/workspace/folders.js` | the Sources page (`ui.md#sources`) and what it has selected; the cards and panes of the folder watches, with their types |
| `features/workspace/trash.js` | the Trash page |
| `features/workspace/ai-offer.js` | the AI offer (`accounts.md#ai-offer`): the example, the answer, and what it sets up |
| `features/workspace/accounts.js`, `features/workspace/google-accounts.js`, `features/workspace/ai-accounts.js`, `features/workspace/client.js` | the accounts: what both kinds share (the last failed call, Disconnect); Google's cards and panes, on the Sources page (a calendar's Work of); the AI models page, with the providers' cards and panes; the user's own Google client |
| `features/import/files.js`, `features/import/scans.js`, `features/import/email.js` | Import's menu; Import scans; Fetch email, also on a folder of emails, and an account's email auto-sync |
| `features/import/notes.js`, `features/import/all-notes.js` | Import on the card of a file not imported yet, and Import all on the Vault page (`import.md#notes`) |
| `features/import/contacts.js`, `model/contacts-import.js`, `model/contacts-sync.js` | Import contacts (`ui.md#contacts-import`): the page; Google's contacts matched with the vault's, joined, what each adds and what waits, and what Import sends; each account's last read and how many of it wait (`waitingOf`) |
| `features/merge-contacts.js`, `model/contacts-merge.js` | Merge contacts (`ui.md#contacts-merge`): the page; the contacts one may merge with, the likely first, the review of two, and what Merge sends |
| `features/conflict.js`, `features/close.js` | the conflict dialog (`saving.md#the-dialog`); the page's side of closing the app (`saving.md#closing-the-app`) |
| `features/jobs.js` | job cards from the `job` event, with Stop |
| `features/palette.js` | Go to (`ui.md#go-to`): the dialog; the hints naming a key |
| `features/palette-found.js` | what Go to finds: the places, the entries, the commands and the keys, as blocks of rows |
| `features/keys.js` | the keys that are no command, by where they work (Go to's Keys) |
| `features/window.js` | the page's zoom and full screen as commands, the zoom's event |
| `features/history.js`, `model/history.js` | back and forward (`ui.md#back-and-forward`): the buttons, the keys and the mouse's buttons; the places shown, and the entries shown before (`shownBefore`) |
| `features/undo.js` | Ctrl+Z and Ctrl+Y as the actions `undo` and `redo` |
| `features/filter-bar.js`, `features/words.js` | the filter bar (`ui.md#filter-bar`): a chip per criterion, a name turned to what is left out, the "+" menu, Clear filters, the chips collapsed; its words box (`ui.md#words`) |
| `features/blueprint.js`, `features/facts.js`, `features/route.js`, `features/gaps.js`, `features/when.js`, `features/set-dates.js` | the parts of a topic's page its blueprint asks for (`panel.md#blueprint`): its facts, a trip's route (its parts' clicks, the sketch edited in place), When, Missing, Next, Documents with Find; the menu that fills a trip's gap (`fillGap`, also the Timeline's) and its events (`eventMenu`, also When's); When, the windows a sketched trip's days could take and its lanes edited (`panel.md#when`); Set the dates, a sketched trip's days proposed as planned events (`ui.md#set-the-dates`); a fact's value and its editor by its type; the menu of contacts (`contactMenu`, also Sources' and Settings') |
| `features/sidebar.js`, `features/sources.js`, `features/topics.js` | the vault panel: topics, the New topic menu and sources with their counts and their menus, the vault menu; the sources (`vaultSources`) and where the entries of each show (`showSource`); a topic's menu, its pill's and its page's (`topicMenu`) |
| `features/chips.js` | the chips: a topic, a label, a link, a contact, an entity by its name, selecting it, with its x (`chipRemove`); the "+" that adds a label or a topic (`addChip`); a task's tags |
| `features/new.js`, `features/linked.js` | New: the menu of types, each made at once (`panel.md#new-entries`); the Tasks tab: the tasks linked to what is shown, + Task one linked to it; the Linked tab: links to, linked from, a search to link to |
| `features/workspace/vault.js` | the Vault page; `switchVault`, `revealVault`, Rebuild index, Tidy up for merged contacts |
| `features/sample.js` | the sample vault's ways in, the line under its name with the way out, and Start over (`ui.md#the-sample`) |
| `features/whose.js` | Are these your own?, asked in the sample before something of the user's own comes in (`bringIn`), and what then goes on in the user's vault (`whenOpened`; `ui.md#whose`) |
| `features/start.js` | the first screen (`ui.md#the-first-screen`), while there is no vault: what the user brings, their name and the folder named after it; its cards ask whether AI may help, make the vault, and go on in it |
| `features/ask-ai.js` | whether AI may help, asked between the first screen and the app (`ui.md#ai-question`) |
| `features/folder.js` | Your notes: a folder picked that isn't a vault yet, looked through before it is opened, on the first screen or as a page (`ui.md#your-notes`) |
| `features/welcome.js` | why the last session's vault isn't open (`ui.md#closed-vault`); New vault and its sheet (`vault.new`); what needs a vault greyed, a press on it asking for one (`askForVault`); New vault and Open a vault where a page needs a vault (`vaultButtons`) |
| `features/lessons.js` | the lessons' card: its pages and texts, where Show me marks the next step; the puzzles on it |
| `features/puzzles.js` | the puzzles' texts, answers and places (`ui.md#puzzles`) |
| `features/places.js` | places Show me marks, for both: a lens's tab, a row of the vault panel |
| `features/workspace/settings.js` | the Settings page (`ui.md#settings`), its tabs, the rows of General as commands, Help |
| `features/workspace/about.js` | the About page (`ui.md#about`) |
| `features/assistant/tree.js`, `features/assistant/proposals.js`, `features/assistant/chat.js`, `features/assistant/assistant.js` | conversation tree helpers; the tasks a reply proposes; a chat with the assistant, in any element (`createChat`); the context column's, about what the panel shows; the lens's is `features/lenses/assistant.js`, the panel's `features/panel/chat-view.js` |
| `features/layout.js` | the shell's layout: the resizing grips with the widths in the preferences, the vault area's and the panel's layout, the page items, the sidebar's sections, the panel's close, open and expand buttons |
| `app.js` | the entry: its imports run the modules that act when they load, in the order they act; the lenses' start, the renders wired to the model, the dirty dots, `ready` |
| `css/` | the stylesheets in cascade order (`architecture.md#css`) |
| `icons/` | the icons, Fluent UI System Icons (MIT, `icons/LICENSE`), each a file as it comes, joined into the page's sprite by `build.rs` |

A page is drawn in one of three ways, by what it must keep while it
changes:

- **Built once and patched**: the panel and the pages of the vault area,
  whose editors, inputs, armed buttons and scroll position must survive
  a change. Such a page builds its elements when it opens, shows them
  once with `replaceVaultPage`, and a render fills them: texts, states
  and the pressed option in place, a list's rows kept by key
  (`keyedList`). The Workspace pages, Settings and About are declared
  with `registerView` and leave the when to it: built as one opens or its
  shape changes, filled as it opens and on a change of what it follows,
  and left alone while it is closed.
- **Reconciled by key** (`placeChildren`): the lenses and the sidebar,
  long lists whose rows keep their hover, focus and drop state. The
  sidebar keeps its rows with `keyedList`; the Documents lens and the
  Timeline have their own, as they keep a row while its entity is in the
  vault, shown or not.
- **Drawn anew row by row**: the panel's blocks and the topic's
  blueprint, but for the row that is typed in or pressed (`drawRows`);
  a button that had the focus is found again by its focus key
  (`panel.md#field-edits`).

An element kept across renders, such as People's filter box, is placed
with `placeChildren`, never put back with `replaceChildren` or
`insertBefore`: WebKit drops the focus of a node taken out of the page
even for a moment, with no blur event; so `placeChildren` never moves the
one with the focus, but the others around it. Its listeners read the state when
they run, never a value taken when it was built: a segmented control
keeps what is pressed, and `setSeg` presses another.

### Page state <a id="page-state"></a>

The store (`model/state.js`) holds selection and UI state, the documents
with unsaved edits, the conflicts and the notices, plus revision counters
(`topics_rev`, `cards_rev`, `accounts_rev`, …). The domain data lives
in Maps outside it (`entities`, `topics`, `threads`, `accounts`,
`watches`, in `model/entities.js`), changed in place; `aliases` follows
`entities` (`keepAliases`). Only the host's
events write them, in `model/events.js`, each followed by a counter's
bump; a vault being opened clears them (`forgetVault`). A page that keeps
its own state about an account or a watch (its drafts, what it shows
selected) listens to the same events, and its listener runs after the
model's: `rpcOn` calls the listeners in the order they came, and `app.js`
imports `model/events.js` before every feature.

The model calls no render. The renders subscribe to the store (`app.js`,
the features): the lenses and the sidebar to the counters, the dirty dots
to `dirty_docs`, the conflict dialog to `conflicts`, the status bar to
`notices`. A render that follows several values subscribes with an array
of selectors (`store.subscribe([s => s.filter.topics, s =>
s.topics_rev], …)`), called when any of them changed.

A render never sends a change to the host. It may ask once for data it
shows and the page doesn't hold, guarded by a cache that marks it as
loading: an account's calendars (`features/workspace/google-accounts.js`) and models
(`features/workspace/ai-accounts.js`), an account's email labels (`features/import/email.js`).

### Actions <a id="actions"></a>

What a key, a menu, a button or Go to (`ui.md#go-to`) starts is registered
once (`registerAction({id, title, shortcut, outsideFields, host, when, run,
group, place, icon, also, page, end, archived, where})`, `runAction(id,
…args)`, `core/actions.js`). One `keydown` handler runs the first action
with the key's shortcut, or one of its shortcuts, whose `when` holds; a key
something else already handled (`defaultPrevented`, Ctrl+I as italic in an
editor) is left alone, so is one of an action `outsideFields` while a field
or an editor has the focus, none acts behind an open dialog, and one of a
`host` action is only shown: the host takes it. An action with a `group` is
a command Go to lists by its `title`, found by `also` too, while its `when`
holds; one with a `place` is a place it goes to, with `end()` at its row's
end. Its list of keys has the commands with a shortcut, those that don't
apply now too, under the part of the app they work in (`where`). The
commands and places of what the vault has come from functions asked each
time it opens (`registerActions(list)`), a source's import or sync, a
topic, a source. A global command is registered beside what it runs. The
pages of the expanded vault area register what Esc and Ctrl+Enter do on them
(`registerVaultPage`, `ui/page.js`). An action is also how a lower layer
starts something above it: a new email's notice in the status bar runs
`documents.show_made` (`showMade`, `features/lenses/documents.js`). The
keys in use: `ui.md#keys-and-actions`.

### CSS <a id="css"></a>

The stylesheets are split by cascade layer, not by feature: `index.html`
links them in the order they cascade, and `build.rs` joins them in that
order into the page's one `<style>`. The order stands in one place, as
`app.js`'s imports order the modules.

| File | Holds |
|---|---|
| `css/tokens.css` | the colors, each light and dark, the fonts, sizes, insets, heights, radii, shadows and layers |
| `css/base.css` | the box model, the page's ground, links, the global states (`[hidden]`, `.is-resizing`), controls |
| `css/type.css` | the type roles (`label`, `heading`, `meta`, `row-title`, `page-title`, …) and the utilities (`mono`, `icon`, `truncate-start`, `push`, `stack`) |
| `css/components.css` | what several areas share: `btn`, `tool`, `seg`, `chip`, `check`, `input`, `menu`, `tile`, a contact's `face`, `list-row`, `section-head`, the lenses' scrubber (`scrub`), the words marked (`mark`, `::highlight`), the forms, `pane-head`, the dialogs, the vault area's `page`, the list + detail page (`ui/page.js`), a proposal's rows to tick (`proposal`, Set the dates), … |
| `css/areas/*.css` | one file per area, in this order: shell, sidebar (with the jobs), dashboard, topics (with the facts, the route and When), documents, timeline, calendar, bank, people, panel, editor, assistant (with the context column), workspace (the vault area's pages, the form of Set the dates), import (Import scans, Fetch email), filter (the filter bar), lessons, palette (Go to), welcome, start (the first screen) |

Conventions the page keeps:

- Tokens for sizes, insets and heights (`--fs-*`, `--p-*`, `--h-*`);
  shared components (`btn`, `tool`, `icon-btn` and its `pen`, `seg`, `chip`, `input`,
  `list-row`, `pane-section`, `page`, the list + detail page's
  `list-detail`, `item-card`, `add-tile`, `detail-head`, `stats`,
  `notice`, `detail-footer`, `edit-field`, …) and type roles (`label`,
  `heading`, `meta`, `row-title`, `page-title`, …) come before the areas' files, so a block
  rule can override a component; values that must change together live in
  one token or class; BEM without prefix; states as ARIA attributes where
  one fits, `is-*` otherwise; every class defined is used, and one used
  has a rule or is what a script finds the element by. No check holds
  this.
- **Layers** (the Recede design): the chrome sits on `--c-shade`, lists on
  `--c-paper`, the active content on `--c-card` with `--shadow-raise` /
  `--shadow-card`. New UI follows these layers.
- **Two themes**: every color is a token, `light-dark()` holding its light
  and its dark value and the theme picking one (`color-scheme`): the
  system's, or the one on the root (`data-theme`), which the page is loaded
  with and Settings changes (`ui.md#settings`); a rule never sets a color of
  its own, which fails the build (`#build`). Text or an icon on an accent or
  danger fill takes `--c-on-accent`, dark in both; the accent as a line of
  2px or less (a ring, a border) `--c-accent-line`, 3:1 on the grounds, and
  danger as text, an icon or a thin line `--c-danger-ink`, 4.5:1; the pale
  accent and danger stay for fills.
- **Keyboard**: what is clicked is a `<button>`, or, when it holds
  controls of its own (a row with its buttons), `pressable`
  (`core/dom.js`): Tab reaches it, Enter or Space presses it; tabs are a
  `tabStrip`, one stop for all. A control
  shown on hover shows on its row's `:focus-within` too, never
  `visibility: hidden` alone, which takes it out of the Tab order. The
  focus shows as `base.css`'s ring; a rule that sets `outline: none`
  shows it another way (an input's border). A block the panel draws
  anew gives the focus back by a focus key (`drawRows`,
  `data-focus-key`); a page keeps its elements, and so their focus.
- **Names**: a control that shows a glyph (an x, a +, an arrow, a check
  mark) or an icon alone is named by its tooltip's words: `titled` in a
  script, `data-t-title` with `data-t-aria-label` in the markup, an icon
  alone by its `data-t-title`. The areas are labelled landmarks, and a
  new notice is read out (`ui.md#status-bar`). A segmented control is a
  group, its name the first thing `accSeg` takes.
  A field is named by the label beside it, given where the row is made
  (`nameFields`) or as the field is (`penField`, `patternField`,
  `textListField`), never by its placeholder, which goes once something is
  typed; a text or a title is a named text box while it is edited. What slides or fades
  stops when the system asks for less motion (`base.css`).
- **The trade-off**: a control is made reachable, named and visible
  where that is small (a button, an attribute, a rule, a token); where
  more would add code or steps to the UI, it stays as it is and
  `ui.md#keys-and-actions` says so. No conformance to a standard is
  claimed.
- **Build from what exists** before adding a class: the utilities `push`,
  `stack`, `truncate-start`; `.page-head`, `.select-bar`; typography that
  must match a role joins that role's selector list. The global `[hidden]`
  rule and button reset aren't repeated per block.
- **Specificity**: a block rule that sets the same property as a component
  overrides it, so a block class and a component are combined only when
  their properties don't overlap. A bare `.is-x` loses to any later block
  rule of the same specificity: qualify it with its block
  (`.panel.is-expanded`), or, for a state
  across blocks, use `!important` like `[hidden]` and `.is-resizing`.
- A small visual change is fine when it simplifies the CSS, as long as it
  is pointed out.

### ASCII-only sources <a id="ascii"></a>

No literal non-ASCII in `app/static`: `\u2026` in JS, `&#x2026;` in HTML,
`"\2026"` in CSS. The build checks it (`development.md#the-bundled-page`). The
catalogs are UTF-8, outside it (`localization.md#catalogs`).

## Storage and configuration <a id="storage"></a>

The app's configuration lives in `%LOCALAPPDATA%\Avelor\` (`config.rs`,
`folders` in `sys/*/paths.rs`), on Linux in the XDG folders (`architecture.md#platforms`):

- `config.yaml`: the vault of the last session (`vault`), the window's
  size and maximized state, the page's zoom (`zoom`, in percent, none at
  100%), the language the user picked (`language`,
  `localization.md#language`) and the theme (`theme`: `light` or `dark`,
  else the system's), who the user is in each vault (`me`, contacts' ids,
  `ui.md#settings`), and the page's preferences (`prefs`,
  `ui.md#preferences`);
- the accounts' DPAPI secrets, `<id>.token` and `<id>.key`, and the
  user's own Google client, `google.client` (`accounts.md#secrets`);
- the WebView2 profile in `…\Avelor\WebView2`;
- the log files, one per run, in `…\Avelor\log`
  (`development.md#diagnosis`);
- the vaults' catalogs in `…\Avelor\catalog` (`vault.md#catalog`),
  written through SQLite's transactions;
- the journals of unfinished jobs in `…\Avelor\journal`
  (`#journal`);
- the sample vault's copy in `…\Avelor\sample` (`vault.md#sample`), on Linux in the
  XDG data folder.

Settings shows what is kept there and can remove it (`ui.md#settings`):
once the window is gone, the app's files by their names (`kept::remove`),
the web view's and the sample vault's as a whole, so another file of a name of its own stays; what can't be removed is named in a box.

A broken `config.yaml` is set aside at start as `config.yaml.broken`,
without a question (`config::set_aside`). A key `config.yaml` doesn't
know is kept as it is, so the settings of another version survive a save. Everything the vault's
entities name by id — accounts — is kept in the vault's `.avelor/`, and so are
the vault's own settings (`vault.md#vault-config`). Every overwriting
write, in the vault and here, is atomic (`saving.md#atomic-writes`).

## Threat model <a id="threats"></a>

Avelor runs as the user, on their PC, with their files. It trusts its own
bundle (the page and its scripts, built into the exe), the user, and the
account it runs under. Another program running as that account reads the
vault and the app's folders as the app does: that is the system's to
prevent, not the app's.

What comes from elsewhere is not trusted, and each kind is held where it
comes in:

- **Mail**: MIME and HTML from anyone (av-utils' `mime` and `charsets`,
  av-vault's `email`). The HTML becomes markdown (`html.rs`): its links
  only web, email or phone links (`is_link`), its images their text. An
  attachment is saved with the mark of the web
  (`architecture.md#platforms`), and opened from the app only if it is a
  PDF or an image (`open::may_open`).
- **Files**: PDFs (av-pdf, av-utils' `inflate`), images (`sys::preview`),
  a bank's statements (`bank.rs`), markdown other tools wrote. A
  document's original or a watch's file is opened in its default app only
  if it is a PDF or an image; a watch's file only from inside its folder
  (`invalid_path`).
- **Web pages**: never loaded. The web view holds the page to itself, and
  a link goes to the browser (`architecture.md#platforms`).
- **The models' answers**: markdown like a document's, raw HTML escaped
  (`markdown::to_html`), shown under the page's policy: no script in it
  runs and no web image loads, so an answer steered by a mail it read
  can't carry the vault out in an image's address. A link in it opens
  only when clicked, in the browser.
- **The services' replies**: Google's and the AI providers' JSON, read
  into types (serde); a reply that doesn't fit is an error, not data.
- **The page's messages**: each command's `args` are decoded into a type
  (`commands.rs`), and name an entity by its id.

Secrets at rest are the system's to protect: DPAPI on Windows, a file only
the user can read on Linux (`architecture.md#platforms`). The log holds
no secret, and what it keeps is said in `development.md#diagnosis`.

## Build <a id="build"></a>

`app/build.rs` builds the page with `av-bundle`: it bundles the page's
modules, from `app.js` through its imports, into one classic script and
checks them
(`development.md#the-bundled-page`), parses it with oxc on every build, joins
the CSS files `index.html` links in their order (`architecture.md#css`;
a rule with a color of its own, outside `tokens.css`, fails the build),
minifies JS (oxc, mangling) and CSS (hand-written) in release builds,
inlines both into `index.html` in `OUT_DIR`, with the icons of
`app/static/icons` as one hidden SVG of symbols (an icon nothing refers to,
the page's sources or a shipped blueprint, or a reference to one that isn't
there, fails the build), checks the catalogs against the keys the page
and the host use and writes each language's texts for the host, which hands
the page the run's (`localization.md#check`), compresses the page and the
texts, which the host inflates as it needs them (`embedded.rs`), and embeds the
manifest, the icon and the version (a VERSIONINFO from the workspace's
version), on Windows; a manifest whose version isn't the workspace's
fails the build (`development.md#ci`). On Linux the desktop entry and the icon are
files (`app/res`), installed as `README.md` says. The markdown selftest gets
a bundle of its own beside it (`markdown.md#testing`). The host fills the
preferences, the shipped blueprints and the run's texts into the page
(`page::html`), with its content security policy, and
loads it with
`NavigateToString`, on Linux with `load_html`.

The release profile is built for size: `opt-level = "z"`, LTO, one codegen
unit, `strip`, `panic = "abort"` (`Cargo.toml`); the panic hook
`log_panics` (`logger.rs`) logs thread, message and location before the
abort. Where the bundle lands and how to measure the size:
`development.md#the-bundled-page`, `development.md#measuring-size`.

## Conventions <a id="conventions"></a>

- **Every import or sync has the same shape**: *plan* on the UI thread from
  the vault (what is there, what to ask for) → *run* on a worker (remote
  I/O, no vault access) → *apply* on the UI thread through the vault edit
  (`App::edit`). Calendar sync (`build_job`, the engine, `apply`) and
  email fetch (`plan_fetch`, the downloads, `fetch_action`) work this way;
  the scan import has its plan and its apply. The mapping between remote
  data and entities is a pure function with tests (`event_entity`,
  `email_entity`, `scan_document`).

  ```mermaid
  flowchart LR
      plan["plan<br/>UI thread, reads the vault"] --> run["run<br/>worker, remote I/O only"] --> apply["apply<br/>UI thread, App::edit"]
      apply --> events["entity / content / job events"]
  ```

- **AI use** names the model its feature picked (a `ModelChoice`, kept
  with the feature's settings); the host reads the pick there and checks
  it with `AiAccounts::choose`, and never puts another model in its place
  (`accounts.md#model-choice`).
- **Naming**: a feature's commands, sub-state and module share its name. A module of several parts keeps its file and puts its parts in a folder of its name beside it (`sys.rs` and `sys/win32.rs`), a split module its tests in a file of their own there; modules that belong to another go into its folder.
- **Errors**: only `av_utils::Error` crosses a crate's border
  (`av-utils/error.rs`: logging, vault, files, OAuth, transport, Win32, GTK,
  SQLite). A type of its own stays inside its crate, which converts it on
  the way out: to a case of its own where another crate acts on it
  (`Encrypted`), else to a message (`InvalidData { msg }`). The exception
  is av-bundle, which the build uses and which doesn't depend on av-utils:
  it returns words. Expected
  outcomes are success variants, not errors (`SaveOutcome::Conflict`,
  `PushOutcome::Conflict` in av-google). An id that names nothing is
  `NotFound`, one that names something of another kind `WrongKind`; a
  failed write is `FileWrite { path, err }`. A failed HTTP call is
  `Error::Http { status, reason, msg }` (`Request::send_logged`, the
  reason read by the calling crate's parser) or `Error::Network { msg }`;
  the service module reads the status codes it knows by matching
  `Error::Http { status, .. }`. A caller that can't ask the user turns a
  save conflict into `Error::ChangedOutside { path }` through
  `Vault::require_written`, an edit of its own through `App::edit_written`
  (`saving.md#limits`). A function whose failure
  is a reason the user reads, not an error a caller matches on, returns
  those words as a `Text` (`texts.rs`, `localization.md#host-texts`: a
  page of Import scans that read no text, an answer of the email analysis
  that wasn't JSON); one that answers a request with a code and the
  host's words returns both (`ai::accounts::Refusal`).
- **Entity ops are generic**: a vault or host op is built on a property
  every entity has, for any entity (`Index::set_title`, not
  `rename_topic`), even when the UI offers it for one kind. An empty
  value removes the key (an untitled entity is valid) instead of being
  refused.
- **Google access** is Off / Read / Full per service, and nothing else
  (`accounts.md#access-levels`).
- **Remote versions are compared in one place**: the calendar sync
  engine's two hooks (`calendar.md#design`).
- **Sync and commit points come from the edit state**: an edit ends when
  its document leaves edit mode, not with each autosave
  (`saving.md#edit-mode`).
- **Reuse before writing**: `av_vault::markdown::plain_title`,
  `jobs::count_summary`, `Req::save_failed`, `AiQueue`, `App::edit_written`,
  `text::{cut_marked, unique_trimmed}`, `av_utils::is_false`,
  `DateTime::{from_system_time, plus_seconds}`,
  `OneOrMany::{as_slice, from_vec}`; on the
  page the pieces named in `architecture.md#page` and `architecture.md#css`.
  A new shared helper replaces every existing copy of its pattern in the
  same change.
- **Unsafe code** gets a `// SAFETY:` comment where it is sound for a reason
  the code doesn't show: who frees a string, which thread it needs, what the
  API promises, what callers must keep to.
- **Formatting**: Rust code is rustfmt-formatted; `cargo fmt --all` is
  fine on any file at any time. The page's scripts have two spaces, single
  quotes and one `import` per module, which the bundler checks.
- **Rules**: `// ` and dashes up to column 79 above every function and type,
  tests too, over its doc comment and attributes, so that each is seen where
  it begins: a blank line stands inside functions as well. What is declared
  without a body, or inside a function, has none (`app/tests/style.rs`).
- **Imports**: three groups, each after a blank line: the standard
  library, other crates (`av_*` among them), then `crate`, `super` and the
  file's own modules, written `self::`, which rustfmt takes for other crates
  without it. One `use` per module, its names in braces. What a file passes on
  (`pub use`) from its own modules follows their `mod` lines.
  `bash tools/imports.sh` sorts them (`development.md#checks`).

## Ownership <a id="ownership"></a>

| Part | Owns | Must not |
|---|---|---|
| av-utils | the one `Error` every crate returns, with each crate's cases (`error.rs`); primitives with no domain (dates, ids, encodings, inflating, hashing, DPAPI, atomic writes) | know about vaults, Google, LLMs or the network, but for `Error`'s cases; carry network types |
| av-http | transport, cancellation | know any API |
| av-vault | the vault's schema, files, index, rules, conversions | do network or UI; start threads (the app decides where indexing runs) |
| av-store | the SQLite binding, the catalog's tables | know av-vault; hold anything the vault's files don't |
| av-pdf | reading and writing PDF files | know vaults or models; read or write files itself |
| av-google / av-llm | their remote APIs, pure sync and pricing logic | touch the vault or the page's presets |
| `app` feature modules | orchestration: plan → run → apply, accounts and watches files | parse messages, render, touch another feature's state |
| `app` shell + protocol | Win32, WebView2, GTK, WebKitGTK, dialogs; message decoding and replies | contain feature logic |
| page | rendering, user input, the page's copy of the data | resolve filenames, conflicts or structural rules |

A feature calls another's functions; the state it keeps in `App` is changed
only by its own module. The modules of `app/src` form no cycle, which
`app/tests/modules.rs` checks: what two features need of each other goes
into a module below both (`edits.rs`, `feature_settings.rs`), or is handed
over by the caller. `app.rs`, `commands.rs` and `protocol.rs` are left
out, as they reach every feature and every feature uses them.