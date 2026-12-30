# Avelor — Calendar sync

> Google Calendar ⟷ vault: syncing a checked calendar, the rules of the
> two-way sync, the auto-sync and its sync points, how the sync is built. The account and its calendars are
> `accounts.md`; the event format, `vault.md#event` and `vault.md#remote`; the
> calendar lens, `ui.md#calendar`.

## Syncing a calendar <a id="syncing"></a>

Each calendar checked in the account pane is a source in the vault panel.
Its menu's Sync now, and the one on its row in the account pane, sync that
calendar right away, as a job: the jobs panel
shows it, and the status bar its summary (new, updated, pushed, deleted,
restored, conflicts, skipped occurrences, failed) once it ended
(`ui.md#status-bar`); an auto-sync's stays on the job card. Its Stop ends it early — what
it already did is kept, the rest waits for the next sync. One calendar
syncs at a time: a sync asked for while another runs is refused, with a
message in the status bar.

Checking a calendar creates its calendar entity in `Calendar/`
(`calendar::ensure_entities`), so an event can be moved into it before its
first sync; so do the account pane's list, for a checked one that has none,
and a sync. None is created while the vault is indexed, as one not read yet
would be created a second time: the check and the list leave it, and a sync
is refused until then (`api.md#rules`). Unchecking a calendar keeps its
entity.

The first sync fetches the events from a year back on; later syncs only
fetch what changed since (Google's sync token, `vault.md#remote`). Events
are written to a folder named after the calendar beside it, e.g.
`Calendar/Personal/`: without the characters and the device names
Windows refuses, and without a leading dot, which would hide it from the
vault's walk.

## Two-way sync <a id="two-way-sync"></a>

- With Calendar access Full, the sync is two-way: an event changed in the
  vault (title, body, time, location, status) is written back to Google,
  a field removed in the vault removed there too, and an event made in the
  vault in a synced calendar is created there.
  With Read access it only fetches. So it does for a calendar Google lets
  the account only see (its `access`, `accounts.md#google-file`), whatever
  the account's access. A change that would stay in the vault isn't made:
  such a calendar's events keep what they sync (title, body, times, zones,
  place, status) as Google has them, and aren't deleted in the vault, as
  Google's next change would bring them back; their labels, projects,
  links, a trip's fields and a work day's off or remote stay the vault's
  to change, and no new event goes into such a calendar. So does an event
  of a kind Google keeps as it is in any calendar, a birthday, an out of
  office, a working location or a focus time (its `event-type`,
  `vault.md#remote`, from Google's `eventType`); one changed in the vault
  anyway takes Google's version back at its push. An event Gmail made from
  a mail (a flight, a hotel stay), which Google lets no app change but
  lets one delete, stays editable, its card saying so: its push deletes
  Gmail's event and makes the vault's version in its place, an ordinary
  event from then on, no longer linked to the mail. A calendar not
  syncing now (unchecked, its account signed out) keeps its events
  editable: a change goes to Google once it syncs two-way again.
- An event changed on both sides since the last sync is a conflict: the
  vault's version is kept as a new event beside it, labelled `conflict`
  and linked to it (without the recurring event's exceptions), and Google's
  version takes the file.
  With Full access, the next sync creates the kept version in Google, so
  neither is lost.
- An event deleted in Google is kept with `status: cancelled` and no
  longer shown in the calendar.
- An edit in the vault can be undone after the sync wrote it back
  (`saving.md#undo`); the next sync writes the undone version too. A
  delete it wrote back is not undone: the trashed file holds the
  cancelled event.
- Guests come from Google only and are never written back. A copy of an
  event (`panel.md#card-actions`) comes without them and without exceptions,
  and is an event of its own to Google.
- An arrival in another zone than the start's keeps its own
  (`event.end-tz`), both ways. A trip's fields (`type`, `by`,
  `booking`, …, `vault.md#event`) and a work day's `work` stay in the
  vault; a pull keeps them.
- A recurring event is one entity; the calendar shows its occurrences. A single
  occurrence moved, renamed, given another place or deleted in Google is
  kept on the recurring event (`event.exceptions`) and shown that way; its card
  says where it was moved from. Its own description and guests aren't
  kept, and single occurrences changed in the vault aren't written back.
  Its schedule and its times changed in the vault are (Google's
  `recurrence`), and new times move every occurrence; the kept
  exceptions stay until Google says otherwise. Occurrences of a recurring
  event that isn't in the vault count as skipped.
- An event moves to another calendar from its card (Move): between the
  two-way calendars of one Google account, as Google moves one only within
  an account and a plain one only (not one Gmail made); never out of or
  into a read-only one, nor into none. An event never synced may go to any
  calendar but a read-only one, or to none. Its new calendar's sync, the first
  one too, moves it in Google (`#design`); the move undone
  (`saving.md#undo`), its old calendar's moves it back.
- The body is written to Google as HTML and read back as markdown. Bold,
  italic, struck-out text, links and lists (also numbered and nested)
  survive the way back; headings, code and tables come back as plain text.
- With Full access, an event deleted in the vault is deleted in Google by
  the next sync (within a minute if the calendar syncs on its own,
  `#sync-points`). Its file in the trash is then marked cancelled, so
  restoring it brings it back hidden. If it changed in Google before that sync, it isn't deleted: it comes back
  from the trash with Google's version, keeping its labels, projects and
  links (or as a new event if the restore is refused). With Read access a
  delete stays in the vault, and the event comes back as a new one once it
  changes in Google. Emptying the trash before the sync means the event
  isn't deleted in Google.

## Auto-sync <a id="auto-sync"></a>

Each checked calendar in the account pane has an Auto-sync check. Ticked,
the calendar syncs on its own as an account's email does
(`email.md#email-auto-sync`): one calendar at a time, never beside another
sync; a sync from its source's Sync now counts as a run.

- Each run first asks Google what changed, writing nothing. A run with
  nothing to fetch and nothing to write back leaves no trace; otherwise it
  is a "Syncing calendar · <name>" job like Sync now's.
- The calendar source says "auto" after its name while auto-sync is on;
  its menu's Sync now still syncs right away, and its Auto-sync switches
  it as the pane's check does.

## Sync points <a id="sync-points"></a>

An auto-synced calendar also syncs sooner:

- With Full access, an event changed in the app makes it due: its
  description once you leave edit mode (the content's pen again, Esc, or
  closing its card), anything else once it is saved — an event made with
  New, an edit undone or redone (`saving.md#undo`), a change made outside
  the app that the app takes in, an edit saved outside edit mode. Deleting
  a synced event makes it due too. It syncs at the clock's next tick,
  within a minute (`architecture.md#the-clock`); with several calendars
  due, each tick starts one.
- A change still waiting when the app closes or another vault opens is
  synced once its vault is open again and indexed.
- While one of its events is in edit mode, the calendar's auto-sync waits,
  so a change made in Google never replaces text you are typing; it runs
  at the next tick after you leave edit mode. An event left in edit mode
  isn't synced until you leave it — there is no cap, and Sync now doesn't
  wait. A new event isn't synced on its own either until its card is left;
  Sync now finishes it and takes it along (`saving.md#new-entries`).
- Switching back to the app syncs the calendars that haven't asked Google
  in the last 30 seconds, the first at once and one more with each tick, and
  the others once those 30 seconds are over, so a change just made in Google
  Calendar shows soon.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| G1 | Sync a calendar | the source's Sync now, or the calendar's on the account pane → `syncCalendar` (`features/sources.js`) | `calendar_sync {account, calendar}` → `ok {job}` (refused before any job; the first sync's start, a year back, is the host's) → plan on the UI thread, `run_sync` on a worker, effects applied on the UI thread → job events, `entity`, `content`, a `notice` per failed event, `account` | events in `Calendar/<name>/`, summary in the status bar, with Show |

## Design <a id="design"></a>

```mermaid
sequenceDiagram
    participant P as page
    participant S as App
    participant W as worker
    participant G as Google
    P->>S: calendar_sync {account, calendar}
    S->>S: build SyncJob from the vault's events
    S-->>P: ok {job}
    S->>W: run_sync(job)
    W->>G: list changes (sync token), push local changes
    W-->>S: effects + report
    S->>S: apply effects (write/conflict/cancel), sync token last
    S-->>P: entity*, content*, notice*, account, job (done, summary)
```

- **Plan → run → apply** (`architecture.md#conventions`): `build_job`
  builds a `SyncJob` from the vault's events on the UI thread (the first
  sync's window from `first_sync_start`); the engine
  (`av-google/calendar_sync.rs`) runs on a worker and talks to Google
  only; its effects are applied on the UI thread through the vault edit,
  the sync token last, and none at all after a failed push of that
  calendar, so the next run lists the same changes again. The engine's `plan` is pure and tested, and so is
  the mapping between Google's events and entities (`from_google`,
  `to_google`, `event_entity`, `exception_of`). The sync's state lives in
  `CalendarState`.
- **A push is a patch** (`patch_event`), which keeps what it doesn't
  name: it reads Google's version first and also names what the vault
  dropped (`patch_body`), so an all-day event can become a timed one and
  back. A patch Google refuses is logged by its keys alone.
- **A move** (an event's `calendar` set to another calendar of the
  account) is pushed by the calendar it went to: it moves the event in
  Google (`move_event`), then what Google has decides (`after_move`), as a
  pull's delta would: nothing more if it holds the vault's version, a patch
  if only the vault changed it since, Google's version taken if only
  Google did, a conflict if both did. Until then the calendar it left
  leaves its changes alone (`CalendarJob::elsewhere`).
- **Remote versions are compared in one place**: the engine's two hooks,
  `SyncJob::normalize` (an event the way the vault would push it back) and
  `SyncJob::exception` (a recurring event's instance), both given by `calendar/mapping.rs`,
  are the only code that compares Google's version with the vault's. The
  bookkeeping keys (`etag`, `snapshot`, `sync-token`, …) are `vault.md#remote`.
- **Exceptions**: Google's instances are kept on the recurring event as
  `event.exceptions` (moved: start and end; cancelled; a title or place of
  their own), Google → vault only, outside change detection; through
  `SyncJob::exception` an instance that changes nothing kept is no work. A
  new recurring event brings its instances (`CreateLocal`), a known one gets
  `SetExceptions`; those of a recurring event not in the vault are skipped and
  counted. Attendees are likewise Google → vault only, outside change
  detection.
- **Descriptions**: Google → vault goes through
  `av_vault::html::to_markdown` (`body_of`), the email converter, so the
  lists and emphasis come back as the editor writes them.
- **Deletes**: with Full access, the calendar's trashed events that Google
  still has are deleted there (`delete_one`, with `If-Match`), and each
  trashed file is rewritten `cancelled` (`cancel_trashed`,
  `Index::edit_trashed`); one changed in Google since is restored from the
  trash with Google's version (`restore_event`).
- **Resuming**: a sync stopped mid-way (Stop, a close) resumes without
  duplicates. A change pushed but not recorded is matched as equal and
  recorded, and an insert is idempotent (`plan`, `google_id_for`).
- **Auto-sync**: `CalendarAutoSync` runs from the clock
  (`architecture.md#the-clock`) and after the indexing, waiting for the
  indexing and for a running calendar sync or list, not for an email
  fetch: a quiet `list_changes` first, and a job only if `SyncJob::has_work`. Its schedule (`SYNC_EVERY`,
  `AutoSyncs`) and the steps around the list are shared in `auto_sync.rs`.
- **Sync points**: an event waiting to be pushed (`LocalEvent::wants_push`)
  makes its auto-synced, two-way calendar due — when it leaves edit mode
  (`DocumentState::is_editing`, `saving.md#edit-mode`), or at once
  when written by the app (`App::edit`), saved outside edit mode or
  taken in (`App::changed`); deleting a synced event makes it due
  (`waiting_delete`); the window active again makes each calendar due
  30 seconds after its last look at Google (`auto_sync::activated`).
