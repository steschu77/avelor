# Avelor — Email

> Email from a Google account into the vault: Fetch email, the auto-sync,
> the attachments, the new-email notices and the email analysis. The
> account and its `fetch-email:` keys are `accounts.md`; the commands,
> `api.md#email`.

## Fetch email <a id="fetch-email"></a>

The Email source's Fetch email…, and the one beside the Auto-sync of the
account's Email row (`#email-auto-sync`), open Fetch email
(`features/import/email.js`) in the expanded vault area, filled with the
account's last filter (`accounts.md#google-file`).

- **The filter**: labels (any or all of them), starred, with attachment,
  unread, important, sent by the account, from and to (addresses or
  domains, any of which may match), words, and a date preset ("Since last
  time", a day, a week, a month) or a range. It compiles to a Gmail query
  (`av_google::gmail::EmailFilter`).
- **The preview** lists the matches — headers only, 50 per page, at most
  2000 matches — and marks those already in the vault, by their Gmail id
  or Message-ID. It updates as the filter is edited (Auto-update, 500 ms
  after the last change) or on request (Manual).
- **Fetch** (or Ctrl+Enter) downloads the selected emails (select new, all
  or none), converts each body to markdown — plain text: the HTML reduced
  to text, quoted replies as quotes, links kept, attached files named at
  the end — and writes it as an email entity to `Email/` in the vault. A
  selected email that is already in the vault gets its body replaced,
  keeping its frontmatter, and the analysis takes it for a type
  it lacks (`email.md#analysis`); the page asks for a second click before
  doing that, Fetch red while it can run. The fetch is a job
  (`ui.md#jobs-panel`); the page closes, and Fetch email reads its matches
  again when the job ends. Cut short by a close or a crash, it goes on
  when the vault is open again, and so do the reading and the analysis
  after it (`architecture.md#journal`). Esc closes the page.
- **Gmail's limit per minute** (about 100 emails): an email Gmail refuses
  for it goes back into the queue. The fetch starts no download for a
  minute, the jobs panel says that it waits for the limit, and Stop works.
  After five waits in a row without an email, the rest counts as failed,
  told by one notice.
- **Attachments** (section 2), a check: the file types, the size they
  are saved up to, and whether they are read, with the model that reads
  them in a Model row; on, the fetch saves the emails' attached files
  (`email.md#attachments`).
- **Analysis** (section 3): Off, Lite or Medium, with the model it runs
  with in a Model row; the new emails are analysed after the fetch
  (`email.md#analysis`).

## Email auto-sync <a id="email-auto-sync"></a>

The Email row of a connected account's access (Settings → Sources) has an
Auto-sync check. Ticked, the account fetches new email on its own: the email
that matches the filter set up underneath (Fetch email's filter form,
`renderEmailFilterForm`, without the date) and arrived since auto-sync was
switched on, then since its last complete run.

- It runs once the vault is open and indexed, then every 15 minutes while
  the app runs, one account at a time and never beside a fetch of the page
  (`architecture.md#the-clock`).
- A run that finds nothing new leaves no trace; one that does is a
  "Syncing email · <email>" job, and the account's `last-sync` moves on.
- Emails already in the vault are skipped, never replaced.
- It takes every match: Fetch email's limit of 2000 is only that page's.
- Its own attachments, set under its filter, are saved and read with the
  new emails (`email.md#attachments`); its own analysis, under them, takes
  the new emails after a run (`email.md#analysis`).
- A failed run (the search, or an email that couldn't be fetched) is
  shown once in the status bar, not again until a run finds nothing new
  or fetches every new email.
- The Email source says "auto" after its name while auto-sync is on; its
  menu's Fetch email… still opens Fetch email, and its Auto-sync switches
  it as the pane's check does.

## Attachments <a id="attachments"></a>

A filter can save the files its emails bring: Fetch email's (section 2,
Attachments, saved at once as `fetch-email.attachments`) and each
auto-sync's (under its filter, `fetch-email.auto-sync.attachments`;
`accounts.md#google-file`). It is off by default; on, it takes the file
types listed (`*.pdf *.jpg *.jpeg *.png` at first; patterns as a watch's,
`import.md#watch-files`) up to a size: 5, 10 (at first) or 25 MB.

- **What is saved**: each part of the email that isn't its text, whose name
  matches one of the types, within the size. An image the email's HTML
  shows (a logo, a signature) is never saved. A part without a name is
  `attachment`; a name without an extension takes its type's (`.pdf`,
  `.eml` for an attached email). The email's text still names every attached
  file at its end.
- **Where**: a document per file in `Attachments/`, with the file beside it
  as its original (`vault.md#document`): `linked-to` the email, its source
  the email's (`remote:` with its account, `message-id` and `gmail-id`),
  titled by the file's name without its extension, dated as the email, its
  text empty. Each is written in a vault edit of its own after its email; on
  Windows the file carries the mark of the web, so SmartScreen and
  Office's Protected View treat it as downloaded
  (`architecture.md#platforms`).
- **Once**: an email whose body is replaced gets only the files it doesn't
  have yet (no document linked to it has an original of the same name and
  size). The email lookups (`KnownEmails`, the replace's) take emails only,
  so an attachment, which names its email's message too, is never taken for
  it.
- **The job's summary** counts them, "12 new · 5 attachments"; a file that
  couldn't be written counts as "1 attachment failed" and is logged, and
  the fetch still counts as complete, since the email is in the vault.
- **Read**: with Read on (`read`, and the model in `models.read`, picked
  as every feature picks its model, `accounts.md#model-choice`), the saved
  files' text becomes their documents' bodies, so the search finds a
  bill's words. When the fetch ends (not when it was stopped), "Reading
  attachments · <email>" reads them one after another (`attachments.rs`,
  through `reader.rs`): an image (JPEG, PNG, GIF or WebP) by the model,
  transcribed into Markdown; a PDF from its text layer, else by the model
  (`import.md#reading-pdfs`); a text file as it is: Markdown, plain text
  and CSV line by line, HTML and an attached email converted. A file of
  another type stays unread; an encrypted PDF is marked, not read; one
  that fails keeps its document without text. A body is written only while
  it is still empty. The spend limit is checked before each file the model
  reads, and the read pauses at it; the filter's model is looked up then too, and
  Read switched off ends the read, on to the analysis
  (`architecture.md#jobs`). The summary: "3 read · 1 failed · 1 unread · 1 encrypted · 2
  unchanged" (documents that got text meanwhile, or were removed); one
  notice names the first failure. Stop ends it; a vault switch leaves it
  for when the vault is open again (`architecture.md#journal`). The
  analysis starts as it ends, unless it was stopped, and takes the
  attachments read too (`email.md#analysis`).
- **Explicit picks**: with Read on, the model is a row of its own under
  Read, a drop-down box (`aiModelPicker`, `accounts.md#model-choice`).
  Until a pick works, what keeps it shows in red under the attachments'
  text ("For reading attachments, pick a model."); once it does, the
  sentence of what is read with it, naming the model. Fetch waits for a
  pick that works, and the host refuses `email_fetch` before anything is
  fetched, as for the analysis. An auto-sync's pick is checked when a run saved files; refused,
  a notice says why, and the files stay unread.
- **Read later**: a fetch with Replace also reads the replaced email's
  attachments still without text: those saved while reading was off, or
  whose reading failed.
- **On the card**: the email's card lists its attachments; a double-click
  or Open opens a file in its app (`panel.md#cards`, `open_file`).

## New-email notices

After an auto-sync run wrote new email, the status bar says so
(`email::fetch::new_email_notice` → `App::inform`, an `info` notice); a
fetch the user started tells its end instead (`jobs::Answer`), both as
`ui.md#status-bar` shows. The reading of its attachments and its analysis
end on their job cards, so the fetch's notice is its one.

## Email analysis <a id="analysis"></a>

A filter can have its new email analysed: Fetch email's (section 3,
Analysis, saved at once as `fetch-email.analysis`) and each
auto-sync's (under its filter, `fetch-email.auto-sync.analysis`;
`accounts.md#google-file`). It is off by default. A filter's analysis has
a level, Off, Lite or Medium, and the model it runs with, picked as every
feature picks its model (`accounts.md#model-choice`).

- **Explicit picks**: with the analysis on, its model is a row of its
  own, a drop-down box as the reading's (`email.md#attachments`); until a
  pick works, what keeps it shows in red ("For the email analysis, pick a
  model."), and the sentence of what is sent to the model, naming it, only
  once it does. Fetch waits for a pick that works; the page says why under
  it, and the host refuses `email_fetch` too, before anything is
  fetched. An auto-sync's pick is checked when a run has new
  email; refused, a notice says why, and the emails stay fetched without it.
- **The job**: when a fetch ends (not when it was stopped), the emails it
  created go to "Analysing email · <email>", after the attachments' reading
  if the filter reads them (`email.md#attachments`), one email after
  another, then those it replaced that lack a type, then the
  attachments read. A replaced email is asked at Lite, whatever the
  filter's level, and gets only that; it is asked again at the next
  Replace while it still lacks one (a reply has none). The
  section says so under the sentence of what is sent; Stop ends it; a
  vault switch leaves it for when the vault is open again
  (`architecture.md#journal`). The filter's level and model are looked up before each email and
  attachment, so a change counts from the next one on; Off ends the
  analysis. The spend limit is checked then too; once
  it is reached, the analysis pauses, a notice says so, and Resume goes on
  (`architecture.md#jobs`).
  The summary counts the conversations Medium wrote and the tasks they
  propose: "18 analysed · 4 conversations · 3 tasks proposed · 1 unchanged ·
  1 failed".
- **Lite**: one request per email (`analysis::request::request_for`). It lists the
  types, as an attachment's request does, the labels in use (the 100
  used most) and the active projects (the first 50), then the email: its
  subject as it came (`email.subject` once the title differs), sender,
  recipients, date, the body cut at 8,000
  characters, and the text of its attachments read (the first three, each
  cut at 2,000 characters), so an email that only says its bill is attached
  is sorted by the bill. It asks for one JSON object `{type, title, labels,
  projects}`: the type of the email itself from the list — a bill or a
  booking confirmation written in it, a newsletter (news, offers or
  marketing sent to many), a notification (sent automatically: receipts,
  shipping, alerts, reminders) — none if unsure and none for a reply, its
  attached files getting their own; a clean
  title in the email's language (no "Re:", "Fwd:", reference numbers or
  tags, at most 80 characters); up to three labels
  and two projects from the lists, none if unsure. On Ollama the model's
  reasoning is off and its answer limited (`analysis::request`).
- **Medium** asks in the same request for four more fields: `check`, up
  to three points a closer look should check (an amount, a deadline, a
  claim, a condition), one sentence each; `reply`, a short reply ready to
  send, in the email's language, without a signature or placeholders, only
  when the email expects an answer from its recipient; `questions`, one to
  three questions the recipient might ask about the email; `tasks`, up to
  three things the recipient has to do, each `{title, due, why}`: the day
  only if the email names one, and the email's own sentence as why. An
  appointment is a task too, due on its day, its time in the title. The
  points, the questions and the titles are in the email's language, as the
  email's title is.
- **The answer** is read by a pure parser (`analysis::answer::parse`): the JSON
  object in it (code fences and text around it ignored); the title trimmed
  and cut at 120 characters, no change if it is empty or the email's own;
  the type, labels and projects matched to the lists in any case and
  kept in the vault's spelling, unknown ones and repeats dropped. Medium's points and
  questions are trimmed, cut at 300 characters and three at most, the
  reply cut at 4,000; a newsletter keeps none of them, a notification no
  reply, and an email left without a reply, a point or a task gets no conversation
  (questions alone don't make one). A task counts with a title, each title
  once; a `due` that is no `YYYY-MM-DD`, or lies before the email, is
  dropped and the task stays. Its `why` isn't held against the email: a
  small model often writes its own words in place of the email's. A text left at the "..." of the object
  asked for counts as empty. An answer without
  such an object is asked again, the answer sent back with a reminder of
  the object asked for (an empty one just again), three times in all;
  then the email counts as failed ("… (asked 3 times)"). An answer that was
  cut off (`StopReason::MaxTokens`) isn't asked again, as it would be cut
  off the same way: "The model ran out of room before it finished its
  answer". Every answer is in the log whole, with the model's reasoning
  (`ChatResponse::thinking`), at debug level only (`development.md#diagnosis`).
- **Written at once**, one write per email (`analysis::apply::apply_lite`): the new
  title, the subject kept as `email.subject` (`vault.md#email`), and the type as
  `document: {type}` beside `email:` (`vault.md#document`), unless the
  email has one (the card shows it, where the user can change it,
  `panel.md#field-edits`); the
  labels added to the email's own, the projects joined; a replaced email
  only its type. A title the user changed meanwhile stays. A
  wrong label or
  project is removed on the card like any other.
- **Scans**: a watch's analysis takes the documents Import scans wrote
  the same way (`import.md#import-scans`), named "Analysing scans ·
  <watch>" and "Scan analysis · <watch>" (`analysis::Batch`). A scan has no
  email, so at Medium it is asked for `check`, `questions` and `tasks` too
  (no reply), and gets a conversation "Document analysis · <title>" linked to
  it. A task's `due` is held against the date the document carries.
- **Attachments**: each attachment read gets a request of its own after
  the emails (`analysis::request::document_request`), Lite at either level: the types
  it may get (av-vault's well-known ones, then those the vault's
  documents use, never `note`), the labels and projects, then the file's
  name, the email it came with and its text cut at 8,000 characters. It
  asks for `{title, date, type, labels, projects}`: a clean title saying
  what it is and who it is from; the date the document carries; a type
  from the list. The parser (`analysis::answer::parse_document`) takes the type
  from the list only, and the date as `YYYY-MM-DD`, written as that day at
  12:00 UTC (the same day in every time zone), dropped before 1900 or
  after the day after the email. Written at once
  (`analysis::apply::apply_document`): the title and date, unless the user changed
  them meanwhile; the type, unless the document has one; labels and
  projects as for an email. An attachment gets no conversation: Medium's points to
  check are the email's, whose request has its text.
- **Medium's conversation** (`analysis::apply::medium_messages`, written by `chat::create`
  after the email): an AI conversation in `Conversations/`, `linked-to` the
  email, titled "Email analysis · <the email's title>". Its first message
  lists the points to check and proposes the tasks
  (`assistant.md#proposals`), the second is the quick reply on its own, so
  Save as document keeps just the reply; either is left out when there
  is none. Nothing is made of a task until the user applies it. Both are
  the model's replies (`model`, `account`). The questions are the last
  message's `suggestions` (`vault.md#conversation`): chips that ask them
  (`assistant.md#conversations`). The email's card marks its Ask
  while a conversation is linked to it; talking on in the conversation sends the points
  and the reply along (`assistant.md#context`).
- **Failures** (the provider's error, an unreadable answer, a failed
  write of the email or of its conversation) are counted in the job's summary and
  told in one notice at its end:
  "Email analysis · jan@gmail.com: 2 of 20 emails couldn't be analysed;
  “<title>”: <the first error>".
- The AI models page's "Used by" names "Fetch email · <email>" and
  "Auto-sync · <email>" while their analysis is on.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| G3 | Fetch email | Email source's Fetch email… → `openEmailFetch` (`features/import/email.js`) in the expanded vault area → `email_labels`; filter edits (500 ms debounce) → `email_search` (Auto-update; Manual: on Update); paging → `email_headers`; the attachments' types, size and reading, with its model; the analysis's level and model, each saved at once (`set_fetch_email`); Fetch or Ctrl+Enter → `email_fetch` | answers `{labels}`, `{matches, truncated, headers}`, `{headers}`; then `email_fetch` → `ok {job}` (page closes), job events, `entity` / `content` per email, `entity` per attachment, `account`; the job's end reads the matches again; then G7, G5 | emails in `Email/`, their attachments in `Attachments/`; filter remembered |
| G4 | Auto-sync email | Email row of the account pane → Auto-sync check, filter form (500 ms debounce), its attachments, its analysis | `set_email_sync {account, enabled?, filter?, analysis?, attachments?}` → `account`; later, on the clock: a quiet `list_message_ids` → for new email a "Syncing email" job, `entity` per email and attachment, `account`; then G7, G5 | emails in `Email/` on their own |
| G6 | Open an attachment | the card's Attachments block: Open, or a double-click on a row; an attachment's card: its File row's Open → `openOriginal` (`features/selection.js`) | `open_file {id}` → `on_ui` → ShellExecute (a `FileLauncher` on Linux) | the file in its app |
| G7 | Read attachments | a fetch or an auto-sync run with Read on ends with saved files, or a Replace's without text | `attachments::read` → `AiAccounts::choose` (refused: a `notice`) → job "Reading attachments"; per document `step_for`, for an image or a PDF `check_limit`, then `reader::read` on a worker (an image, or a PDF's scans or the whole file, by `reader::ask`; a PDF's text layer and a text file without a model); `set_content` through the vault edit → `entity`, `content`, `job`, `account`; at the end one `notice` for the failures, then G5 | the files' text in their documents |
| G5 | Analyse new email | a fetch or an auto-sync run with its analysis on ends with new emails, replaced ones lacking a type, or attachments read | `analysis::analyse` → `AiAccounts::choose` (refused: a `notice`) → job "Analysing email"; per email, then per attachment, `check_limit`, `chat_stream` on a worker, `parse` / `parse_document`, `apply_lite` / `apply_document` through the vault edit, Medium's conversation through `chat::create` → `entity`, `job`, `account`; at the end one `notice` for the failures | emails retitled, labelled, in projects, their type kept (a replaced one only that); `email.subject` kept; Medium: a chat linked to the email |

## Design <a id="design"></a>

```mermaid
sequenceDiagram
    participant P as page
    participant S as App
    participant W as workers (≤ 4)
    P->>S: email_fetch {account, ids, replace, filter}
    S->>S: plan_fetch (skip known Gmail ids)
    S-->>P: job (running), ok {job}
    loop until all ids done (or cancel_job)
        S->>W: get_raw_message(id)
        W-->>S: Downloaded::parse (av_vault::email → markdown, the wanted parts)
        S->>S: fetch_action → create / replace / skip in Email/
        S->>S: save_attachments → Attachments/
        S-->>P: entity (+ content) or notice, job
    end
    S->>S: google::finish_sync (last-sync, last-fetch)
    S-->>P: account, job (done)
    S->>S: attachments::read, then analysis::analyse
```

The fetch is plan → run → apply (`architecture.md#conventions`):

- **plan** on the UI thread: `plan_fetch` skips the Gmail ids the vault
  knows;
- **run** on up to 4 workers: the raw message, parsed by
  `Downloaded::parse` — av-vault's MIME parser (`email.rs`), which hands
  out each part's bytes decoded, and its HTML → markdown converter
  (`av_vault::html::to_markdown`); the parts the filter's attachments want
  are kept (`attachment_wanted`, pure), the others dropped there;
- **apply** on the UI thread: `fetch_action` decides create, replace or
  skip, and `email_entity` maps the email to an entity (pure, tested); the
  write goes through the vault edit. Then `save_attachments` writes each
  part the email doesn't have yet, `attachment_entity` mapping it to a
  document (pure, tested) and `Index::create_with_original` writing the
  file and the document, one vault edit each.

The analysis (`analysis.rs`) is plan → run → apply as well: the plan
gathers the vault's context and what to ask about on the UI thread; each
item's turn looks the level and the model up and reads its text, an email's
with its attachments'; the run is one request at a time under the job's `Cancel`
(streamed like the assistant's, the pieces unused); the apply reads the
answer and writes it through the vault edit, Medium's conversation through
`chat::create`, which also starts the assistant's conversations. Each analysis is
its own job in `AnalysisState`, so a fetch's and an auto-sync's can run
side by side.

The attachments' reading (`attachments.rs`) is plan → run → apply too: the
plan, per document, tells what it takes from its body and its original's
name (`step_for`, pure, tested); the run reads the file on a worker
through `reader::read`, which has the model read an image or a PDF's scans
(`reader::ask`, streamed, the pieces unused); the apply writes the text
through the vault edit. `reader.rs` is shared with Import scans
(`import.md#import-scans`). Each read is its own job in `AttachmentState`;
its end starts the analysis it was handed.

`KnownEmails` (`email/preview.rs`) tells which emails are in the vault: by `gmail-id`
from the same account, or by Message-ID from any source, on emails only. The preview's
header pages are fetched 8 in parallel (av-google's `gmail::get_headers`, scoped
threads). The fetch's state lives in `EmailState`; a newer search
supersedes a running one on the page's `email_preview` channel. The
auto-sync (`EmailAutoSync`, `sync_query`) runs from the clock with the
schedule it shares with the calendar (`SYNC_EVERY`, `AutoSyncs` in
`auto_sync.rs`): a quiet search first, and a fetch job only for new email. An
email deleted since the search (a 404 from Gmail) is left out of its
header page by `gmail::get_headers`.
