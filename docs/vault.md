# Avelor — Vault

> The vault's file format and its life cycle: what an entity file holds,
> identity, roles, types and sources, file names, the layout; opening,
> switching and indexing a vault, the catalog, the search, the trash,
> the Vault page. The account
> and watch files in `.avelor/` are described in `accounts.md` and
> `import.md`, how an edited document reaches its file in `saving.md`.

## Principles <a id="principles"></a>

1. **Plain Text**: a folder tree of plain text files; documents are
   markdown with YAML frontmatter or pure YAML.
2. **Data Ownership**: the user owns the files, 3rd party tools might
   modify vault files at any time. No hidden state, no lock-in.
3. **One Structured Format**: YAML everywhere: frontmatter, standalone
   records, lists.
4. **Source of Truth**: the vault files are the source of truth for both
   documents (markdown) and structured records. The index is built by an
   indexing; the catalog outside the vault is only a cache of the files
   (`vault.md#catalog`).
5. **ID-based Links**: every file has a unique ID (UUIDv7). Files can be
   renamed and moved freely; identity lives in frontmatter, not in the path.
6. **Transparency**: the vault's state is always accessible to the user,
   including errors and file system restrictions (read-only state).
7. **No view state**: how the app shows the vault (folds, sort orders,
   layouts, the selection) is kept, if at all, in the preferences
   (`ui.md#preferences`), never in a vault file, so looking around doesn't
   change the vault's history.

## Non-Goals

Obsidian interop isn't a goal: the vault stays close where it's free
(frontmatter, `tags`) and differs where its model is better (ID-based links).

## Files <a id="files"></a>

Each file in the vault is either a markdown file with YAML frontmatter or a
pure YAML file (`*.md`, `*.yaml` or `*.yml`, in upper or lower case). The YAML
frontmatter holds the file's metadata. The BOM and the line endings are
kept as they are (`av_utils::text::renormalize`), and so are the keys the
app doesn't know, in the frontmatter, its blocks and the entries of their
lists (`extra` in each type of `av-vault/envelope.rs`). A save writes the
YAML anew, so its comments (`# …`) are lost.
The indexing reads no other file; a document can name one as its original
(`vault.md#document`), a contact one as its photo (`vault.md#contact`). It skips every name that starts with a dot, files
and folders, and doesn't follow symbolic links. A folder it can't read is
listed as unreadable (`vault_error`), as is any file it can't read.

Its `avelor` block (`vault.md#metadata`) tells which of three kinds a file
is (`Document::is_foreign`, `is_broken`):

- **With a block that fits**: an entity, as these documents describe it.
- **Without the block**: a file from elsewhere, not imported yet
  (`import.md#notes`, `Document::is_foreign`). Its keys may mean anything,
  so only its `title`, `date` and `tags` are read, each if it fits; it has no role, source or
  star, and nothing is reported. It shows as a document, or a record for a
  YAML file, whose text is the whole file; without a `title`, by its file's
  name (`#titles`). A frontmatter that doesn't parse, or isn't a map of keys,
  shows as text. The app writes the file only to import it, and can move it
  to the trash. Only the catalog knows its id (`#identity`), so nothing may name
  it: a link to it and a question about it are refused
  (`Index::check_named`, `unsupported`), and the page doesn't offer it.
- **With the block, but broken**: the YAML doesn't parse, the block has no
  `id`, a key is there twice, or a value doesn't fit its key: a contact's
  `type` other than `person` or `org`, a date or an id that isn't one,
  `topic: Kitchen`. It loads as a body with the error kept, is never
  written, and nothing may name it either. The Vault page lists it with the
  unreadable files, and the key at fault (`vault_error`).

An id that is well formed but names nothing in the vault is no error: what
it names may be in the trash.

A read-only file can't be edited (`Entry::is_editable` / `is_writable` /
`is_deletable`).

In these documents, **entity** means any vault file, markdown or YAML.
**Document** refers to the `document` role (`vault.md#well-known-roles`) and its
derived type-id `doc`.

## Identity <a id="identity"></a>

Every entity — markdown file or YAML record — carries a stable `id`.

- Scheme: **UUIDv7** (48-bit Unix-ms timestamp + version/variant bits +
  74 random bits): time-ordered, standard, no coordination needed.
  Implemented in-house: timestamp from `SystemTime`, randomness
  from the system-preferred RNG.
- Filenames are display/convenience only and are app-generated
  (`vault.md#filenames`). Hand-renaming in any tool is always safe: identity
  is the `id` in the `avelor` block, never the path. The `id` never changes.
- All references between entities use IDs.
- A file without an `avelor` block goes by the id the catalog last knew its
  path by (`#catalog`), so links to a file whose block another program removed
  go on working; without one, by a new random one. An entity with that id in its
  block goes before it (`Index::make_way`), and the file gets a new one.

## Topics

Every entity can belong to zero or more topics; a thread's topics
are its members' (`vault.md#thread`). Topics are themselves entities
with a `topic:` block and a `title`. Entities are linked to topics via
their `topics` metadata field. Creating, renaming, starring,
archiving and deleting topics is in `panel.md#topics`.

## External Edits

The vault files can be edited by other programs at any time. The app
detects such a change before it writes and when it looks at a file again;
if nothing of the app's own is lost, it takes the change in, otherwise it
asks the user which version to keep. The rules are in `saving.md#conflicts`.
Files added, moved or deleted show as well, on Linux at once, on Windows once
the window is active again (`saving.md#look-at-all`). A file changed while the app was closed shows by
its stamp at the next open (`vault.md#catalog`).

## Saving and Versioning <a id="versioning"></a>

There are no drafts or temporary copies on disk: the app always saves
edits directly to the original vault file, and New makes an entity's file
at once (`panel.md#new-entries`). As a safety net, the vault is meant to
be versioned with git, so any earlier state of a file can be recovered.

## Trash <a id="trash"></a>

Deleting an entity moves its file, unchanged, to `.trash/` at its
vault-relative path: `Documents/a.md` goes to `.trash/Documents/a.md`. A
document's original goes along, next to it (`vault.md#document`), as
does a contact's photo (`vault.md#contact`). If a file of either name is already there, the new ones get the prefix
`YYYYMMDD_hhmmss.`, the time of the delete. The indexing skips `.trash/` like
every dot-folder. Ctrl+Z after a delete (`saving.md#undo`) brings the file
back with its original, and what the delete did elsewhere: the members of
a deleted topic join it again, a thread it dissolved is whole again.

- **Workspace > Trash** (`features/workspace/trash.js`) lists what is there
  by the entity's `date`, newest first, not by the time of the delete.
- **Restore** moves a file back to where it was, without that prefix,
  with its original, and shows it where it lives under the page
  (`ui.md#documents`): the entity is in the vault again. It
  is refused when a file is already in its place or its original's, or
  when an entity with the file's `id` is in the vault.
- A restore brings back what the file holds, not what the delete did
  elsewhere: a thread the delete dissolved stays dissolved (its other
  member left it), and a topic deleted since then is gone (its members
  left it). The file still names them in `threads` and `topics`; the app
  doesn't show references to entities that aren't in the vault, the same
  as links (`vault.md#metadata`). Ctrl+Z after a delete does bring them
  back (above); a restore is a step too, and Ctrl+Z puts the file back in
  the trash.
- **Calendar events.** A two-way calendar sync deletes a trashed event in
  Google and marks its file in the trash cancelled
  (`calendar.md#two-way-sync`).
- **Delete** in the trash and **Empty trash** remove files for good; both
  take two clicks. Empty removes the markdown and YAML files the trash
  lists with their originals, and the folders this leaves empty; anything
  else put into `.trash/` stays. Neither is a step, and a delete whose file
  is gone for good can't be undone.

## Roles, Types and Sources

An entity is described along two independent, stored axes:

* its **roles** — *what is this entity made of?*
* its **source** — *which door did it come through?*

A third property, the **type**, is not stored but derived from the roles
(`vault.md#types`).

### Roles <a id="roles"></a>

Roles describe the structural roles an entity plays. An entity may carry
multiple roles at the same time, combining their fields and semantics.

Each role is expressed by a role-named block in the frontmatter
(`document:`, `email:`, `message:`, `task:`, ...; `vault.md#well-known-roles`).
An entity's kind is never written: its roles say it. A role's `type` says what it is within the role.

For example, an email imported from an inbox might carry:

```yaml
document:
  type: contract
email:
  from: legal@example.com
message:
  threads: [01a0c33f-4a20-7269-bc56-cf275a720bc1]
```

Together, these roles express that the file is:

* a document with user-facing document metadata (here: a contract),
* an email with email-specific fields,
* and part of a message thread.

Roles are compositional: adding or removing a role adds or removes the
fields associated with that role without affecting the others. For example,
dragging a letter into a thread adds the `message` role (listing that
thread) to it.

Because the block itself acts as both the role marker and the container for
its fields, adopted roles are always written explicitly — even when empty
(e.g. `document: {}`) — so role information survives save/reload
round-trips.

An entity with no role blocks is considered a plain document (markdown) or
a plain record (YAML).

### Types <a id="types"></a>

Roles aren't a user-facing mechanism. Instead, roles let the user do
specific things with entities, like attaching them to a message thread, or
add metadata the application understands (email addresses, event
locations, etc.).

To simplify the representation of an entity's roles, the app maintains a
set of well-known types, which are derived only, never set or stored
(`vault.md#kind-derivation`).

The type of an entity is used for filtering, sorting, and visual indication
using icons. It is also used in the filename, so users can filter by type
in any file manager.

### Source <a id="source"></a>

The source describes the entity's provenance: the channel through which it
entered the vault.

Unlike roles, an entity has exactly one source, under the key `via`: its
name alone, or a block with the source's own fields (`vault.md#sources`):

```yaml
via: created
```

```yaml
via:
  scan:
    origin: scan_20260827T133609.jpg
```

A name that isn't a source's, or fields that don't fit
(`via: {scan: {watch: 3}}`), break the frontmatter (`#files`).

Typical sources include:

* `created` — authored inside the app,
* `file` — added from a local file,
* `remote` — synchronized from an external account such as email,
* `scan` — imported from scanned paper,
* `web` — clipped from a web page,
* `ai` — generated as part of an AI interaction,
* `import` — imported from an external export file.

The source is assigned when the entity enters the vault and is fixed
afterwards.

## Well-known Metadata Fields <a id="metadata"></a>

The frontmatter is an **envelope** (`av-vault/envelope.rs`): these
well-known fields, any number of role blocks, everything else kept
verbatim, the source, and last the `avelor` block. They are written in this
order:

* `title`: string, written only once one is given (`#titles`),
* `date`: Date,
* `tags`: [string],
* `topics`: [UUIDv7],
* `linked-to`: [Entity ID],
* the roles (`#well-known-roles`) and the keys the app doesn't know,
* `via`: the source (`#source`),
* `avelor`: what only tells Avelor what to do:
  * `id`: UUIDv7, in every entity's file,
  * `classification`: string, which models may read it,
  * `rename`: boolean,
  * `starred`: boolean,
  * `archived`: boolean.

```yaml
title: Kitchen quotes
date: 2026-12-28
tags:
- renovation
topics: 01a0c33f-4a20-7269-bc56-cf275a720bc1
document:
  type: quote
via: created
avelor:
  id: 01a0c33f-4a20-74d4-bcd3-7cf22e58f379
  classification: local
```

Outside the block, `id` or `starred` is a key like any other the app doesn't
know.

These lists take a single item in place of a list, and are written so when
they hold one: `topics`, `linked-to`, a message's `threads`, a contact's `email`, `phone`
and `address`, a list's `items`, an email's `to`, `cc` and `bcc`, and a
scan's `origin` and `hash`. `tags` takes one too, but is always written as a list, which other
tools often expect.

`tags` are the labels the user sees.

`classification` says which AI models may read the entity: `open` any,
`masked` one on this PC, one off it only as placeholders
(`assistant.md#context`), `local` only one on this PC, `sealed` none; a value the app
doesn't know counts as `sealed`. An entity's own wins; without one, the
stricter of its kind's and the vault's default (`open`) applies, in the
order open, masked, local, sealed: a bank account and its statements are
`masked` by their kind. An entity's own shows on its card where it differs
from that (`panel.md#cards`), and in the card's menu always
(`panel.md#card-actions`).

`starred` marks a favorite. It is only written as `starred: true`; a
missing key means not starred.

`archived` puts an entity away without deleting it. Like `starred`, it is
only written as `archived: true`; a missing key means not archived.

`rename: false` keeps the file's name as it is: the app doesn't rename it
(`#filenames`).

The `date` field carries a date, or a date-time in UTC.

`linked-to` links the entity to others it belongs with: a task
to the letter it originates from, an event to its booking confirmation, a
reply to the letter it answers, a conversation to the document it discusses, a
scan of a passport to its holder. Any entity can carry links; removing the last
one removes the key. An attachment names its email by a key of its own
(`vault.md#document`). The other side is
derived, never stored: an entity is *linked from* every entity whose
`linked-to` names it. Deleting an entity leaves the links to it in place,
so restoring it from `.trash` brings them back; a link to an id that isn't
in the vault is not shown.

### Links in content <a id="links-in-content"></a>

A markdown body links to another entity by its id, with the `id:` scheme:

```markdown
See [the landlord's letter](id:01a0c33f-4a20-74d4-bcd3-7cf22e58f379).
```

Such a link is not a `linked-to`.

## Shared Types <a id="shared-types"></a>

### ContactRef

* "@" + contact ID, or
* any name.

### ColorRef

* "#RRGGBB", "#RGB", or
* any name.

### Date

* ISO 8601 date string, or
* ISO 8601 date-time string.

### DateTime

* ISO 8601 date-time string: `YYYY-MM-DDTHH:MM`, the seconds optional, a
  space allowed for the `T`, `Z` or an offset (converted to UTC); a value
  that isn't one makes the file broken.

### EmailAddress

* Email
* Name + "<" + Email + ">"

### Inline records

* {field: value, …}

## Well-known Roles <a id="well-known-roles"></a>

The following roles are well-known to the app. Each role is written as the
named block and carries a set of additional fields beyond the well-known
metadata fields above. The type-id each role leads to is listed in
`vault.md#kind-derivation`.

### Topic <a id="topic"></a>

Block: `topic:`

A topic file is either a markdown or a pure YAML file. The content of
the markdown is the topic's description, shown and edited on the
topic's page (`panel.md#topic-page`). Entities are linked to the topic via their `topics`
metadata field.

A topic is a project, or something that stays while projects about it come
and go: a house, a car, a pet. The block says which, whose it is, how it
ended, and can carry what the topic needs, as data in its own file. Every
field is optional; an empty one is `topic: {}`.

* `blueprint`: string, its kind, the shipped blueprint it came from (the
  name of its file in `app/blueprints`): `project`, `travel`, `home`,
  `car`, `pet` or `thing`. Without one, or with one the app doesn't know, it
  is a general project. Set when the topic is made, or later on a project
  (`panel.md#blueprint`), never taken off,
* `owner`: ContactRef, or a list of them: whose it is, or who is
  responsible for a project or a trip,
* `ended`: how and when it ended: `on` (Date), and `as`, one of `done`,
  `sold`, `gone`, `died`; another value stays and reads as `gone`. The
  app writes it together with `archived` (`#metadata`); a topic archived
  without it ended without saying how,
* `facts`: map, the topic's own values by name (`home: Springfield`,
  `budget: 6000`); what each is, the blueprint says,
* `documents`: [ExpectedDocument], what the topic expects:
  * `name`: string,
  * `type`: Type, `label`: string, `from`: ContactRef, how to know one,
  * `within`: string, how recent it must be, a span (`90d`),
  * `after`: string, the fact it comes after (`handover`),
  * `several`: boolean, one or several,
  * `by`: [ID], the entities that meet it,
* `payments`: [ExpectedPayment], what the topic waits to be paid, or to
  pay: `name`, `amount`, `from` or `to` (ContactRef), `due` (Date), `for`
  (the ID of the entity it is about; a transaction linked to it meets it),
* `checks`: [string], the gaps the header shows, by their kind
  (`documents`, `payments`, `budget`, `deadlines`; a trip's `nights`,
  `journeys`, `tickets` and `id-documents`, `panel.md#route-gaps`),
* `afterwards`: [Afterwards], tasks written when the topic ends:
  `title`, and `due`, a fact plus a span (`handover + 5y`),
* `labels`: [string], what the topic is about, carried by its members
  and its tasks,
* `sketch`: a trip, roughly, while its days are open (it has no `days`
  fact yet):
  * `window`: `from` and `to` (Date), the days it falls within,
  * `nights`: how long it takes, a number or text (`~6` about six, `2-3`
    a range),
  * `stops`: [Stop], in order, each with `place`, `nights`, `note`, `by`
    (the journey there: one of an event's `by`s, or a list for a via without
    a night: `[car, ferry]`) and `overnight` (the journey there takes a night),
  * `back`: the journey home, its `by`.

  Each part is optional: a sketch may be a window and a length, stops
  only later. A night on the way is a stop of its own. Fixing the trip's
  days writes the `days` fact (`{from, to}`), turns the sketch into planned
  events and removes it, what is proposed ticked first (`ui.md#set-the-dates`).
* `lanes`: [Lane], what limits a trip's days, a lane each; they stay
  once the dates are set:
  * `name`: string, else its calendar's or event's title,
  * `calendar`: ID, a calendar whose all-day events it shows, or `event`:
    ID, one event, or neither, its `spans` typed in: [Span], each with
    `from` and `to` (Date, the first day and the last), `counts` and
    `note`,
  * `counts`: string, how its days count: `cant`, `worse` (possible but
    worse), `reason` (a reason to be there), a calendar's or an event's
    also `only` (the days outside its events can't, a school's breaks);
    `none` leaves the lane out. A span's own `counts` goes before its lane's. A value the
    app doesn't know counts as `cant`.

  In a work calendar (`work-of`, `#calendar`) an event's `work` goes
  before the lane's `counts`: a day off is a reason, a remote day worse. A
  traveler's work calendar is a lane without being listed; listed, its
  `counts` is how its other events count, `none` leaves it out.

```yaml
topic:
  blueprint: car
  owner: ["@01a0…"]
  ended: {on: 2026-10-10, as: sold}
  facts: {plate: ELNR 67, vin: 7F02C112358}
```

```yaml
topic:
  blueprint: travel
  facts:
    home: Springfield
  sketch:
    window: {from: 2028-08-01, to: 2028-08-31}
    nights: 4-5
    stops:
    - {place: Duluth, nights: 1, by: car}
    - {place: Isle Royale, nights: 3, by: [car, ferry]}
    back: {by: [ferry, car]}
  lanes:
  - {name: Lisa's school, calendar: 01a0…, counts: only}
  - {event: 01a0…, counts: cant}
  - name: Grandma
    spans:
    - {from: 2028-08-14, to: 2028-08-20, counts: cant, note: visiting}
```

Keys the app doesn't know stay, at every level. A topic made from a
shipped blueprint keeps in its file what it took (its checks, its labels),
so a release changes no topic.

### Document <a id="document"></a>

Block: `document:`

A document is a markdown file with the following additional optional
fields:

* `type`: string,
* `author`: ContactRef,
* `attached-to`: [Entity ID], the email its file came with,
* `original`: the file the document stands for.

**Type** — *what does the user call it?* A free-text label such as
"bill", "contract", "letter", or "statement". Purely a user-facing
distinction with no effect on which fields are valid — easy to change at
any time, only available for entities with the `document` role. A mail
gets the role for a type (on its card, or from the email analysis,
`email.md#analysis`), beside its `email` block, and loses it with
the type when nothing else is in it; its kind stays a mail's
(`vault.md#kind-derivation`).

**Attached to** — an attachment names its email, and only
Fetch email, the auto-sync and the import of an email write it
(`email.md#attachments`, `import.md#files`); the other side, an email's
attachments, is derived. It is a fact, not a link: what else the attachment belongs with,
such as the contract a bill is for, goes into its `linked-to`. Deleting
the email leaves its attachments and their `attached-to`.

**Original** — a file that isn't markdown, such as an email's attachment
or a scan (a document of several scanned images keeps a PDF of them),
next to the document's own file:

* `file`: its name in the document's folder: the document's generated
  name with the file's own extension (`vault.md#filenames`). Only a plain
  name counts, and none the indexing would read as an entity,
* `name`: the name the file came with,
* `size`: its size in bytes when it was saved,
* `encrypted`: `true` for an encrypted PDF, which no model is sent
  (`import.md#reading-pdfs`); absent: it isn't.

```yaml
document:
  attached-to: 01a0c33f-4a20-74d4-bcd3-7cf22e58f379
  original:
    file: 20261012T0930.rechnung-oktober.ab12.doc.pdf
    name: Rechnung_Oktober.pdf
    size: 182344
```

The original moves with its document: into the trash, back on a restore,
out for good with it (`vault.md#trash`), and to its new name when the
document's follows its title (`vault.md#filenames`).

Emails can be imported directly from a Google account.

### Record <a id="record"></a>

Block: `record:`

A record is a pure YAML file with additional custom fields. Its card shows
them and edits them in place (`panel.md#cards`): an entity's own fields are
written by path, a key, `role.key`, or `role.<item id>.key` of a list's
item (by its `id`, else its index; a map under an item id not there adds
the item), null removing it; the host reads the
result as an envelope before it writes, and the id, title, date, labels,
topics, link, flags and source stay (`edit_entities`' `fields`,
`api.md`).

### List <a id="list"></a>

Block: `list:`

A list is a pure YAML file with the following additional fields:

* `items`: [string].

### Contact <a id="contact"></a>

Block: `contact:`

A contact is a markdown file with the following additional fields:

* `type`: `person` or `org`, picked in New (`ui.md#new`) and fixed from then
  on in the app,
* `circle`: how close the contact is to the household, closest first:
  `household` (the vault's users), `close` (family and friends), `known`
  (people and firms the household deals with) or `other` (seen in the
  vault, nothing more); without one, `known`, which isn't written,
* `called`: string, what they are called,
* `org`: ContactRef, where they work,
* `role`: string, what they do there,
* `email`, `phone`, `address`: a list each, an entry its text or, with a
  label, a map of `value` and `label`,
* `birthday`: Date,
* `iban`: string,
* `photo`: string, the file name of its photo: a JPEG beside the contact's
  file, at most 512 x 512 and upright by its EXIF orientation (made as the
  scans' previews are, `sys::preview`), named as the contact's file with
  `jpg`. It moves with its contact as a document's original does: into
  the trash, back on a restore, and to its new name
  (`vault.md#filenames`). A step keeps a photo it wrote over or removed,
  in memory (`saving.md#undo`); the page gets photos as `data:` URLs
  (`api.md#contacts`),
* `merged`: [UUIDv7], the contacts merged into this one, and those merged
  into them (`api.md#contacts`): an id of theirs finds this contact,
  unless an entity of that id is in the vault; until Tidy up on the Vault
  page (`contacts_tidy`) has every entry name this contact instead and
  drops it. An entry in the
  trash isn't tidied: restored, it names the old id, which finds no one
  once dropped.

```yaml
contact:
  type: person
  org: Springfield Middle School
  role: teacher
  email: [john.keating@example.com]
  phone:
  - +1-555-0177
  - value: +1-555-0178
    label: work
```

A label is any text; the card offers `mobile`, `home` and `work`
(`panel.md#contact-fields`). An entry whose label goes is its text again.

The content of the markdown can be used to store additional information
about the contact.

#### ID documents <a id="id-documents"></a>

Block: `id-documents:`, beside `contact:`

The ID documents the contact holds, any number, several of a kind, a list
of items each with:

* `id`: UUIDv7, ID of the item, which a path to its fields names
  (`#record`),
* `type`: string, `passport`, `id-card`, `driving-license`,
  `residence-permit`, `visa`, or any other,
* `number`: string,
* `country`: string, the country that issued it,
* `issued`: Date,
* `expiry`: Date,
* `issued-by`: string,
* `linked-to`: [Entity ID], its scan, a task to renew it; as a
  statement's transactions, an item links on its own (`#statement`),
* a type's own fields, kept as written (`is-biometric`,
  `vehicle-categories`).

The block is `masked` by its kind (`#metadata`): a model off this PC gets
each number as a placeholder named by its holder and type
(`{maya-yahnek-passport-number}`), its type, country, dates and issuer as
they are (`assistant.md#context`). A search finds the type, country and
issuer, not the number.

```yaml
id-documents:
- id: 01a2…
  type: passport
  number: C4X9K2L7P
  country: US
  issued: 2017-07-13
  expiry: 2027-07-12
  issued-by: Springfield Passport Agency
  linked-to: [01a0…]
  is-biometric: true
```

### Calendar <a id="calendar"></a>

Block: `calendar:`

A calendar is a YAML file with the following additional fields:

* `color`: ColorRef,
* `tz`: string,
* `work-of`: ContactRef, whose work calendar it is: its events' `work`
  says on which days they are off or work remotely.

### Task list <a id="task-list"></a>

Block: `task-list:`

A task list is a YAML file without further fields. Its tasks name it in
`list` (`vault.md#task`); its `remote:` block names the Google task list it
syncs with. A task made in the app goes there once its list syncs
(`tasks.md#two-way`).

### Event <a id="event"></a>

Block: `event:`

An event is a markdown file with the following additional fields:

* `calendar`: Calendar ID; a move to another calendar of its account waits
  for that calendar's sync (`remote`'s `calendar-id`),
* `status`: string (`confirmed`, `tentative`; `cancelled` once deleted in
  Google -- the file stays, the calendar doesn't show it),
* `start`: Date, a date without a time for an all-day event,
* `end`: Date; for an all-day event the day after the last (as Google
  keeps it),
* `tz`: string, the IANA time zone the times are meant in (e.g.
  `Europe/Berlin`); a recurring event repeats in it. Optional,
* `end-tz`: string, the end's own zone, only if it isn't the
  start's (a flight from Chicago arriving in Berlin). Optional,
* `schedule`: [string], a recurring event's RFC 5545 lines as Google keeps them
  (`RRULE:FREQ=WEEKLY;BYDAY=MO`, `EXDATE:…`). A recurring event is one entity; the
  calendar shows its occurrences, or only the first if Avelor can't read the
  rule (`BYSETPOS`, say), which is kept as it is. Optional,
* `location`: string,
* `guests`: [ContactRef]; on an event synced from Google, Google's guest
  list (`Name <email>`), replaced whenever Google's version is taken,
* `exceptions`: [Exception], the occurrences of a recurring event that Google
  reports changed, each with only what differs from the recurring event:
  * `original`: Date, the start the recurring event gives the occurrence,
  * `status`: `cancelled` for an occurrence deleted from the recurring event,
  * `start`, `end`: Date, where it was moved to (also for another length),
  * `title`, `location`: string, its own.

  Taken from Google only and never written back; an occurrence that
  differs in nothing kept here (e.g. only its description or guests) isn't
  listed, unless it has keys the app doesn't know. Optional.

A trip's events (vault.md#topic) say what part of it they are; all
optional, and the vault's own (never written to Google):

* `type`: `journey`, `stay`, `activity` or `layover` (a night on the
  way between two journeys, without a stay); absent for any other event,
* `by`: a journey's, `flight`, `train`, `bus`, `ferry` or `car`,
* `from`, `to`: string, where a journey leaves from and arrives (`ORD`,
  `Hamburg Hbf`),
* `place`: string, where a stay, a layover or an activity is,
* `booking`: string, a journey's booking reference (`X7K2PL`).

Planned or booked is the `status`: `tentative` while it is planned, `confirmed`
once booked. A planned journey may be date-only.

In a work calendar (`work-of`), an all-day event's `work` is `off` or
`remote`; other text is kept as it is. A day counts as remote when a remote
event covers it, else as off when an off event does.

```yaml
event:
  calendar: 01a0...
  status: confirmed
  start: 2027-07-08T23:05:00Z
  end: 2027-07-09T12:20:00Z
  tz: America/Chicago
  end-tz: Europe/Berlin
  type: journey
  by: flight
  from: ORD
  to: HAM
  booking: X7K2PL
```

The markdown content describes the event. The `date` of an event is its
start.

### Task <a id="task"></a>

Block: `task:`

A task is a markdown file with the following additional fields:

* `list`: UUIDv7, the task list it is in (`vault.md#task-list`). Optional,
* `subtask-of`: UUIDv7, the task it is a subtask of. Optional,
* `status`: string,
* `assignee`: ContactRef?,
* `due`: Date, when the task is due. Optional,
* `done`: Date, when the task was marked done. The app writes it when the
  status becomes `done` and removes it when the status changes again; a
  file edited by hand may lack it. Optional.

The `date` metadata field keeps its usual meaning (when the task was
created); the due date lives in `due`.

A subtask is a task of its own that belongs to another one, its parent, by
`subtask-of`; `linked-to` stays free for anything else. There is one level: a
subtask has no subtasks. Deleting a task deletes its subtasks with it
(`panel.md#structural-edits`), and a `subtask-of` naming a task that isn't in
the vault is kept and not shown.

### Thread <a id="thread"></a>

Block: `thread: {}`

A thread is a YAML file without additional fields. It is a user-created,
linear grouping of separate entities — messages, emails, letters, other
documents — that belong together, such as an exchange with an authority.

* **Members**: the entities whose `message.threads` lists the thread's `id`.
  The thread file itself holds no member list. The user adds and removes
  members at any time; an entity can be a member of several threads.
* **Order**: members are ordered by their `date`, ties broken by `id`
  (UUIDv7). There is exactly one path through a thread: no parent/child
  links, no siblings, no active branch.
* **Presentation**: the thread manages its members, which are separate
  entities; the Documents lens folds them under the thread's row
  (`ui.md#documents`). The thread's `title` describes the thread itself.
* **Topics**: a thread has none of its own; its topics are its
  members' `topics`. The app writes none into a thread file, and a
  `topics` key an older thread file has is kept but not read.

### Message <a id="message"></a>

Block: `message:`

The message role makes an entity a member of one or more threads. It
carries the following additional fields:

* `threads`: [Thread ID],
* `sender`: ContactRef,
* `recipient`: ContactRef.

Adding an entity to a thread appends the thread's `id` to `threads`, adding
the `message` role if it's missing. Removing an entity from a thread removes
the `id` again; if the `message` block ends up empty, the role is dropped.
The entity keeps all its other roles.

A document outside a thread, a letter, gets the block with the first
`sender` or `recipient` the user types in (`api.md#structure`'s
`edit_entities`), and keeps it when both are removed. A plain file gets
`document: {}` beside it, so it stays a document
(`vault.md#kind-derivation`).

If the entity also carries the `email` role, the email's `from` / `to`
fields are authoritative and `sender` / `recipient` are omitted.

### Email <a id="email"></a>

Block: `email:`

An email is a markdown file holding the email's body with the following
additional fields:

* `subject`: string, the subject as the email came; it names the email
  while it has no title of its own (`#titles`),
* `from`: EmailAddress,
* `to`: [EmailAddress],
* `cc`: [EmailAddress],
* `bcc`: [EmailAddress].

### Conversation <a id="conversation"></a>

Block: `conversation:`

A conversation is a single YAML file holding all its messages inline, and
is shown as a single entity. It is used for chat exports and AI sessions,
where individual messages aren't entities on their own — as opposed to a
thread, whose members are separate entities.

It carries the following additional fields:

* `messages`: list of messages in the conversation with the following fields:
  * `id`: UUIDv7, ID of the message,
  * `parent`: UUIDv7, ID of the message's parent; absent for the first message,
  * `sender`: ContactRef,
  * `model`: string, the AI model that wrote the message; absent for a
    person's message,
  * `account`: UUIDv7, ID of the AI account the model was called through,
  * `date`: DateTime,
  * `content`: string, the message text as markdown,
  * `suggestions`: [string], questions offered to ask next, shown while the
    message ends the shown path (the email analysis's conversation,
    `email.md#analysis`),
  * `left-out`: [string], what the reply's model wasn't given, by their
    classification (`#metadata`),
  * `related`: [UUIDv7], the entities related to the one the conversation
    is linked to, as the reply's model was given them
    (`assistant.md#context`),
  * `read`: [UUIDv7], the entities the reply's tools read
    (`assistant.md#tools`), transactions among them,
  * `searched`: [string], what they searched for, as the reply shows it,
  * `skill`: string, what wrote the reply: `chat`,
  * `without-tools`: bool, the reply's model takes no tools, so it looked
    nothing up; absent if false,
  * `proposals`: list, the tasks the reply proposes
    (`assistant.md#proposals`), each with
    * `id`: UUIDv7, the ID the task gets,
    * `title`: string,
    * `why`: string, the reason the model gives,
    * `task`: the task's block (`#task`).
* `active`: UUIDv7, ID of the leaf message of the currently shown path.
* `placeholders`: map, what each placeholder a model was given stands for
  (`assistant.md#context`), by its name: `entity` (ID) and `path` (keys
  by dots, a list's item by its `id` or its index), never the value.

A message with a `model` is an AI reply. In an AI conversation (the `ai`
source) a user's message names in `sender` who asked, if someone was picked
(`ui.md#settings`, Who you are); an older one has none. The app writes its
conversations to `Conversations/`, `linked-to` (the metadata field) the document,
thread or topic the conversation was started about, one about a topic in
its `topics` too; a reply is written once it is
complete or stopped, and a failed reply isn't written at all. The email
analysis writes a conversation that starts with replies, `linked-to` its email.

Messages are ordered by their `parent` links, forming a tree. Messages that
share a parent are siblings, e.g. an AI re-run, or an AI re-run with a
modified prompt. The UI shows the path from the first message to `active`
and lets the user toggle between siblings along it; toggling writes the new
leaf to `active`. The tree's rules are av-vault's `conversation` module
(`path_to`, `leaf_from`, `add`, `activate`).

Whether a proposal was applied isn't written: it is while the vault has an
entity with its `id`.

The tree itself is fixed: it is determined by the importer or the AI
conversation, and the user can't reorder messages.

### Bank Account <a id="bank-account"></a>

Block: `bank-account:`

A bank account is a pure YAML file with the following additional fields:

* `type`: string: `checking`, `savings` or `credit-card`,
* `number`: string,
* `currency`: string,
* `balance`: number,
* `holder`: ContactRef,
* `bank`: string.

A statements watch imports into one account, which takes its balance and
currency from the statements (`import.md#statements`). Its holder is the
account's side of the transactions imported after it is set; a transaction keeps
the side it was written with.

### Statement <a id="statement"></a>

Block: `statement:`

A statement is a YAML file containing a set of transactions for a given
bank account, as a statements watch imports one per
file (`import.md#statements`).

It carries the following additional fields:

* `account`: UUIDv7, account ID the given transactions belong to,
* `amount`: number, the sum of its transactions but the pending ones,
* `balance`: number, the account's balance at its end, the pending
  transactions not counted,
* `transactions`: list of transactions with the following fields:
  * `id`: UUIDv7
  * `title`: string,
  * `date`: Date, the day it was posted; a pending one's, the day its card
    was used,
  * `status`: string: `posted`, or `pending` while it is announced but not
    booked,
  * `amount`: number, negative for money out,
  * `sender`: ContactRef,
  * `receiver`: ContactRef,
  * `memo`: string, what it is for, in the bank's words,
  * `type`: string: `card`, `direct-debit`, `transfer`, `cash` or `fee`,
  * `ref`: string, the bank's reference, which tells a transaction imported
    twice,
  * `iban`, `bic`: string, the other side's account number or IBAN and its
    bank, on a transfer out,
  * `linked-to`: [Entity ID], e.g. the bill or task a payment belongs to, or
    a topic. Optional; set with `set_transaction_link` (`api.md#structure`).
    The transaction is in the topics of all it links to: the topic
    itself, a thread's, or an entity's; without a link, in its recurring
    payment's.
  * `transfer`: UUIDv7, the other half's `id`, on a transfer between two
    of the vault's accounts. Optional; set by the import
    (`import.md#statements`) or by hand with `pair_transfer`, removed with
    `unpair_transfer` (`api.md#structure`). Each half names the other.
  * `recurring-payment`: Entity ID, the recurring payment the transaction belongs to
    (`vault.md#recurring`), on the transaction's account. Optional; set by the
    import (`import.md#statements`) or with `set_transaction_recurring_payment`
    (`api.md#statements`).

### Recurring payment <a id="recurring"></a>

Block: `recurring-payment:`

A payment the vault expects on a schedule: a rent, a premium, a
subscription, a salary. A pure YAML file of its own in `Accounts/`, related
to the contract it comes from by its `linked-to`. Its fields:

* `account`: UUIDv7, the bank account it is paid from or into,
* `party`: ContactRef, the other side,
* `schedule`: list of RFC 5545 lines (`RRULE:…`), as an event's `schedule`,
* `from`: Date, the first occurrence,
* `until`: Date, the last day an occurrence may fall on; optional,
* `amounts`: list of `{from: Date, amount: number}`: from each date on,
  the amount, negative for money out; the last one current,
* `vary`: number, how far a transaction may differ from the amount and still
  pay it as it is; optional,
* `category`: string, such as `housing`, `insurance`, `utilities`,
  `subscriptions` or `income`; optional.

Its transactions name it in their `recurring-payment` (`vault.md#statement`).

## Kind derivation <a id="kind-derivation"></a>

The type of an entity is derived by these rules, in order; the first match
wins. Specific structural roles win over generic ones (`record`,
`document`, `message`), so e.g. an email that is also a document and a
thread member derives as `eml`.

* if the entity has the `topic` role: -> type-id: `tpc`
* if the entity has the `calendar` role: -> type-id: `cal`
* if the entity has the `task-list` role: -> type-id: `tkl`
* if the entity has the `thread` role: -> type-id: `thd`
* if the entity has the `bank-account` role: -> type-id: `bnk`
* if the entity has the `contact` role: -> type-id: `cnt`
* if the entity has the `event` role: -> type-id: `evt`
* if the entity has the `task` role: -> type-id: `tsk`
* if the entity has the `list` role: -> type-id: `lst`
* if the entity has the `email` role: -> type-id: `eml`
* if the entity has the `conversation` role: -> type-id: `cvn`
* if the entity has the `statement` role: -> type-id: `txs`
* if the entity has the `record` role: -> type-id: `rec`
* if the entity has the `document` role: -> type-id: `doc`
* if the entity has the `recurring-payment` role: -> type-id: `rcp`
* if the entity has the `message` role: -> type-id: `msg`
* otherwise, a markdown file is a plain document: -> type-id: `doc`
* otherwise, a YAML file is a plain record: -> type-id: `rec`

For documents, the type field can further be used to distinguish between
different types of documents. This doesn't change its type-id, but can be
used in iconography and filtering.

## Well-known Sources <a id="sources"></a>

Each source is named after its channel and stands under `via`
(`#source`). Each takes, after its own fields:

* `by`: ContactRef, who made the entity or brought it in: the user
  (`ui.md#settings`, Who you are), for what the app did by itself too, an
  auto-sync or an analysis, the user whose app it was. Written only for a
  new entity, and only if someone is picked. A note, not proof: whoever has
  the folder can edit it. Anything but a text is ignored.

### Created

`via: created`

The entity has been created inside the app. An event's becomes `remote` when
it is first pushed to Google, its `by` staying.

### File

`via: file`

The entity was a file of the vault without an `avelor` block, which was
imported (`import.md#notes`).

### Remote <a id="remote"></a>

In `remote`:

* `account`: UUIDv7, ID of the account the entity was synchronized from;
  absent for an email imported from a file (`import.md#files`),
* `remote`: list of properties to identify the entity inside the account.

Well-known properties (named in `av_vault::schema::remote`):

* `message-id`: an email's RFC 5322 Message-ID (e.g. `"<abc@example.com>"`),
* `gmail-id`: an email's id in the Gmail account (e.g. `"18c2f0e4a1b2c3d4"`),
  so the import recognizes emails it already fetched without reading their
  headers. An email's attachments carry its `message-id` and `gmail-id` too;
  the import looks among emails only,
* `sha256`: of an email imported from a file and without a Message-ID, the
  file's SHA-256 in lower-case hex, which it is known by,
* `calendar-id`: on a calendar entity, the Google calendar it syncs with;
  its events belong to that source. On an event, the Google calendar it was
  last synced with; another than its calendar's is a move waiting to be
  pushed,
* `task-list-id`: on a task list entity, the Google task list it syncs with;
  on a task, the one it was last synced with,
* `task-id`: a task's id in Google,
* `updated-min`, `time-min`: on a task list entity, the newest change its
  last sync saw, where the next one continues, and when it was first synced
  (`tasks.md#design`),
* `sync-token`, `time-min`: on a calendar entity, where the next sync
  continues (Google's sync token), and the start of the window its first
  sync covered,
* `event-id`: an event's id in its Google calendar,
* `resource-name`: a contact's id in the Google account (e.g.
  `"people/c1234"`), so a later import finds it (`accounts.md#contacts`);
  a contact merged with another holds the other's too,
* `etag`: the version of the Google event, task or contact last seen; a
  contact's follows the `resource-name` it belongs to,
* `snapshot`: a hash of the event's or task's synced fields at the last sync;
  one whose fields hash differently has been changed in the vault since,
* `event-type`: Google's kind of the event, where it isn't a plain one:
  `fromGmail` (made from a mail), or one Google keeps as it is,
  `birthday`, `outOfOffice`, `workingLocation`, `focusTime`
  (`calendar.md#two-way-sync`).

### Scan <a id="scan"></a>

In `scan`:

* `watch`: UUIDv7, ID of the folder watch the scan was imported from
  (`import.md#folder-watches`); absent for a scan that came another way,
* `origin`: string or list of strings, the scanned files (jpg, png, webp
  or pdf), in page order; relative to the watch's folder when `watch` is
  given. The import from a watch knows a file as in the vault by both,
* `hash`: string or list of strings, the files' SHA-256 in lower-case hex, in
  page order: the import without a watch knows a file by it, whatever it is
  called (`import.md#files`).

```yaml
via:
  scan:
    watch: 0193a7c1-4b0e-7c1a-9d2f-3a51c8e05be0
    origin:
    - scan_20260928T0801.jpg
    - scan_20260928T0802.jpg
    hash:
    - 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08
    - 60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752
```

### Web

In `web`:

* `url`: string, URL of the imported web page

### AI

`via: ai`

The entity was generated by an LLM / AI, e.g. an assistant reply or an
AI-written summary.

### Import <a id="import"></a>

The entity was imported from an external file. In `import`:

* `watch`: UUIDv7, ID of the folder watch the file was imported from
  (`import.md#folder-watches`); absent for a file that came another way,
* `origin`: string, filename of the imported file (csv, txt, json, ics,
  vcf); relative to the watch's folder when `watch` is given. The
  statements import knows a file as in the vault by its account and
  origin, whichever watch imported it (`import.md#statements`).

## Titles <a id="titles"></a>

A `title` is written only when someone gives one: the user, the analysis
(`email.md#analysis`), or a source whose items have titles of their own (a
calendar, a task list). An import writes none. An entity without one is
shown with the first of these it has (`Document::shown_title`):

1. an email's `subject`,
2. the first heading of a markdown text, else its first line with a word in
   it (`markdown::first_title`),
3. its original's name, else its first scanned file's, without the
   extension,
4. "Untitled".

A file not imported yet (`#files`) without a `title` goes by its file's name,
without the extension (`Document::named_by_file`), and its import writes that
as the title. A name the app generated (`#filenames`) isn't taken: the text says
more.

It is worked out whenever it is needed and never stored. The card shows it
in grey where the title goes (`panel.md#titles`); lists, Go to and a search
(`#search`) use it like a title. A model is told a text's first line only
where it may have the text; otherwise the name is the stored one alone
(`Document::stored_name`).

## Filenames <a id="filenames"></a>

Filenames are a **generated presentation layer** over the well-known
metadata fields (`av-vault/filename.rs`).

Formula: `{YYYYMMDDThhmm}.{slug(title)}.{id4}.{type-id}.{ext}`

Every field boundary is a dot — one separator, no special characters. The
slug never contains a dot (the slug rule replaces them), so the name is
always exactly five dot-separated segments: `prefix.slug.id4.type-id.ext`.

- **`YYYYMMDDThhmm`** — a datetime prefix on **every** file, using the
  `date` field of the frontmatter, so a plain directory sort is
  chronological. No dashes, `T` separator, `hhmm` 24h. Date-only sources
  (all-day events, most letters) use `T0000`. No seconds — the prefix is
  to-the-minute only; exact chronological order within a minute comes from
  sorting on the `id` (UUIDv7), not the filename.
- **slug** — from the `title`, else what is stored beside it (an email's
  subject, the original's name), never the text, whose edits would rename
  the file: lowercased, ASCII-folded by a table of
  letters (`Meißen` → `meissen`), every run of other characters (spaces,
  dots, punctuation, letters the table lacks) → one `-`, cut to 20
  characters, no `-` at either end; `untitled` if nothing is left.
  Deterministic: the same title always yields the same slug.
- **`id4`** — last 4 hex of the `id`. Mandatory. Guarantees filename
  uniqueness so no `foo 2.md` collision counters: two documents with the
  same title still differ here.
- **`type-id`** — three-letter code for the entity's derived type, one per
  well-known type, so glob filters (`*.evt.md`) are type-aware.
- **`ext`** — `md` for markdown files, `yaml` for pure YAML files.

A document's original takes the document's name with its own extension
in place of `md` (`….ab12.doc.pdf`), so the two sort together, and follows
it: when the document's name changes, its original's does in the same
save, and `original.file` with it (`filename::original_renamed`); a
contact's photo follows its contact's name the same way, and `photo` with
it. The original is the file the document names, else the one it named before the
save, as an Undo puts back a name the file doesn't have yet; one named by
hand keeps its name. An
extension the indexing reads gets `.txt` after it (`….doc.md.txt`), and one
that isn't a short ASCII word becomes `bin`.

Only the files the app creates get generated names, and they follow: after
every save through `Index::update` (every edit but the editor's text, of
which no name is made), a file whose name is one generated for its entity,
with its `id4` and its format's extension, gets the one its date, title
and type give now (`filename::renamed`). A name gone stale changes at the
next save. An entity without a `date` keeps its name's date part, which
would otherwise follow the clock. Names chosen by hand or by another app
keep theirs, and so does a file that says `rename: false`. Nothing is
renamed while the vault is read. A rename that fails, the name taken or the
file held open by another program, leaves the name for the next save. The
steps to undo follow the file (`History::renamed`), and Undo puts the name
back with the title.

## Vault Configuration <a id="vault-config"></a>

What the vault's entities name by id is kept in the vault, in `.avelor/`, which
the indexing skips like every dot-folder:

- `.avelor/accounts/` (`av_vault::schema::layout::ACCOUNTS`): one YAML file per
  Google or AI account, and beside an AI account its monthly spending. An
  entity names the account it arrived from in its `remote:` block, an
  assistant reply the AI account it came through. The secrets stay with the
  app and never enter the vault. `accounts.md#account-files`.
- `.avelor/watches/` (`av_vault::schema::layout::WATCHES`): one YAML file per
  folder watch; the documents a watch imported name it in `scan.watch`.
  `import.md#watch-files`.
- `.avelor/vault.yaml` (`av_vault::schema::layout::VAULT_SETTINGS`): the
  vault's own settings, read when it opens (`vault_settings.rs`; changed
  with `set_vault_settings`, pushed as `vault_settings`). `chat-model`, the model the assistant answers with, `{account, model}`
  (`accounts.md#model-choice`); `reading`, how files are read: the `model`, and
  `auto`, `true` if attachments that take one are read as they come in;
  `analysis`: its `level` (`lite`, when absent, or `medium`), its `model`, and
  `auto`, `true` if what comes in is analysed (`email.md#analysis`);
  `classification`, that of an entity
  without one of its own (`#metadata`), `open` when absent, set under
  AI models (`accounts.md#account-panes`); a missing file is the defaults, a broken one too (logged),
  and keys the app doesn't know are kept. `format`, the vault's format
  (1, `av_vault::schema::VAULT_FORMAT`), is written with every save, and
  1 when absent; a vault of a higher one, written by a newer Avelor,
  isn't opened: `switch_vault` answers `unsupported`, `ready` names it as
  `closed` (`api.md`), and nothing is written into it. A vault
  made with New vault (`new_vault`) has it from the start, with nothing
  but its `format`.

```yaml
format: 1
chat-model:
  account: 0193a7c1-4b0e-7c1a-9d2f-3a51c8e05be0
  model: gpt-5-mini
reading:
  auto: true
  model:
    account: 019ff8a6-aa60-7e31-ab4b-3e861cb75fe1
    model: gemini-3.8-flash
analysis:
  level: medium
  auto: true
  model:
    account: 0193a7c1-4b0e-7c1a-9d2f-3a51c8e05be0
    model: gpt-5-mini
classification: masked
```

Opening another vault switches to its accounts, watches and settings.

## Vault layout <a id="vault-layout"></a>

A convention, not law. The folders the app writes into are named in
`av_vault::schema::layout`. Typed collections get conventional folders;
markdown documents may live anywhere — discovery is by indexing the frontmatter,
not by location:

```
Vault/
  .avelor/                 # vault config
    accounts/          # *.yaml per account (Google, AI providers), without secrets;
                       # *.spend.yaml: an AI account's spending per month
    watches/           # watch_<type>.yaml per folder watch
    vault.yaml         # the vault's own settings (the chat model)
  Topics/            # *.md / *.yaml topic descriptors
  Conversations/       # *.yaml conversations
  Documents/           # *.md notes made with New
  Contacts/            # *.md per contact
  Records/             # *.yaml (IDs, passports, …)
  Tasks/               # *.md per task; *.yaml task lists + subfolders of *.md tasks each
  Lists/               # *.yaml
  Calendar/            # *.yaml calendar descriptors + subfolders of *.md events each
    Created Here/      # *.md events made with New, in no calendar
  Email/                # *.md emails fetched from an account
  Attachments/         # an email's attached files, each beside its *.md document
  Scans/               # *.md documents imported from folder watches (scans, PDFs)
  Accounts/            # *.yaml bank accounts, the statements imported into them,
                       # and the recurring payments
  .trash/              # deleted entities, at their vault-relative path (§ Trash)
  …any user folders for notes, letters, tasks…
```

New in the app (`create_entity`, `Index::create_new`) writes a document into
`Documents/`, a task into `Tasks/`, an event into `Calendar/Created Here/`,
a contact into `Contacts/`, a list into `Lists/` and a record into
`Records/`, each with its generated name (`vault.md#filenames`). A new
thread goes beside its first member; calendar sync writes a calendar's
events into `Calendar/<calendar>/`, a task list's sync its tasks into
`Tasks/<list>/`, and an email fetch its attachments into
`Attachments/`, each document with its original (`email.md#attachments`). A
bank account added under Sources is written into `Accounts/` with
its statements watch, that watch's import the statements
(`import.md#statements`), and a recurring payment made from a transaction
(`create_recurring_payment`, `panel.md#a-new-recurring`) beside them.

## The forged vault <a id="forged-vault"></a>

The forged vault (`data/forged`, which `python tools/forge/forge.py` writes;
its story in `tools/forge/story.md`) shows the model in use:

| File | Type | Roles + source | Shows |
|---|---|---|---|
| `Threads/…0bc1.thd.yaml` | thread | `thread`, `created` | a thread has no member list and no topics |
| `Scans/…c1cf.msg.md`, `…ccdd.msg.md` | message | `message`, `scan` | scanned letters as thread members |
| `Email/…f379.eml.md`, `…a44c.eml.md`, `…1136.eml.md` | email | `email` + `message`, `remote` | emails in the same thread |
| `Tasks/…3871.tsk.md` | task | `task` + `message`, `created` | a task in a thread, `linked-to` the letter |
| `Calendar/Personal/…7a3d.evt.md` | event | `event` + `message`, `created` | an event in a thread, `linked-to` the booking email |
| `Calendar/…bdf8.cal.yaml` | calendar | `calendar`, `created` | events live in a folder named after it |
| `Conversations/…65ed.cvn.yaml` | conversation | `conversation`, `ai` | branched message tree, `active` leaf, `linked-to` an email |
| `Accounts/…d9a1.bnk.yaml` | bank account | `bank-account`, `created` | |
| `Accounts/…675b.txs.yaml` | statement | `statement`, `import` | transactions `linked-to` the task they paid for |
| `Accounts/…b6e7.rcp.yaml` | recurring payment | `recurring-payment`, `created` | the statements' transactions name it in `recurring-payment` |
| `Topics/…7947.tpc.md` | topic | `topic`, `created` | body = topic description (The Money Pit, starred); a blueprint of its own: the documents it expects, a payment back |
| `Topics/…c947.tpc.md` | topic | `topic`, `created` | a trip (`blueprint: travel`): its dates set, the travelers as contacts, a payment to make |
| `Topics/…8b55.tpc.md` | topic | `topic`, `created` | a trip sketched: the window, the length, the stops |
| `Topics/…6e83.tpc.md` | topic | `topic`, `created` | a car (`blueprint: car`): `ended`, sold, and `archived` |
| `Topics/…ad6c.tpc.yaml` | topic | `topic`, `created` | a pet and its `owner`, a pure YAML file |
| `Calendar/Family/…4481.evt.md` | event | `event`, `remote` | a flight: `type`, `by`, `booking`, its arrival in its own zone |
| `Attachments/…c7c2.doc.md` | document | `document`, `remote` | an attachment: its `original` beside it, `attached-to` its email |
| `Calendar/…d6f1.cal.yaml` | calendar | `calendar`, `remote` | a work calendar (`work-of`) |

These are the ID card thread's entities, then the trips'; the whole vault
has every type. It also has fields the app keeps without reading them, a
bill's amount among them (`tools/forge/story.md`, 5.13).

## The sample vault <a id="sample"></a>

The app carries the forged vault as a sample to look around in, "Alex's papers"
(`ui.md#the-sample`, `sample.rs`): its files, without the edge cases, the accounts
and the watches, are `app/sample`, which `python tools/forge/forge.py --sample
app/sample` writes, and `build.rs` packs into the exe (`sample.z`). After a change of
the forge, write them again; CI compares the two.

- **The copy**: opening it writes the files to `sample/copy` in the app's data folder
  (`architecture.md#storage`), once; what the user changes there stays. A newer Avelor
  with another sample leaves the copy as it is until Start over.
- **Its hours are this PC's.** In `app/sample` the story's times have no zone
  (`2026-11-04T07:00:00`), and its own zone is `local`. The copy has them in UTC for
  the same time of day on this PC, in the zone the page names (`placed`): 7:00 in the
  story is 7:00 everywhere. What has a zone of its own, a flight, a call with Hamburg,
  keeps its instant. The files are named by the dates they have then.
- **Its today** is January 2, 2027, the day the story ends on (`clock.rs`), with this
  PC's time of day.
- **Never remembered**: it is the session's vault, as one the command line names. A
  reload opens it again, the next start the user's own vault, else the first screen. The
  user is Alex in it (`me`).
- **Start over** moves what the copy holds to `sample/before` and writes it anew, its
  catalog emptied; the undo swaps the two. `before` goes at the next start.

## Flows <a id="flows"></a>

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| A1 | Startup | page load → `rpcCall('ready')` (`app.js`) | the page comes with its preferences (`ui.md#preferences`); `api::ready`: if `config.vault` is set, `config.opening` doesn't name it and its format isn't newer (else the page says why it isn't open, `ui.md#closed-vault`), `open_vault`, which sets `config.opening` until the page sends `vault_shown`: its accounts (`accounts`), its watches (`watches`), its settings (`vault_settings`), then the indexing: `vault` (indexing), the indexing's `job`, per file an `entity` and a `job` update, `vault_error` per account or watch file, folder or file that couldn't be read and per frontmatter that doesn't fit, `vault` (open), the `job` ended (with a summary if any failed); answered once the indexing has started (`api.md`, `ready`) | sidebar, lens and counts fill while indexing; the Vault page lists unreadable files |
| A2 | Switch vault | vault menu → "Switch vault…", or the Vault page → `switchVault`: `sendEdits` (every editor leaves edit mode, `leaveEditModes`; `save_doc_content` per unsaved edit), then `switch_vault` (no path) | modal folder picker (cancel: `path: null`, nothing else happens; a folder that isn't a vault yet: `new`, and the page looks through it first, `ui.md#your-notes`); the old vault's jobs and the assistant's replies stopped, the new vault opened once they have ended (`architecture.md#jobs`); `config.vault` saved; new indexing as A1 | `vault` (indexing) → `forgetVault`: the page forgets the old vault, the indexing fills it with the new one; the next start opens the new vault |
| A3 | Show in folder | vault menu or Vault page → `reveal_vault` | `sys::open_path` on the vault folder after the handler (`on_ui`); `not_initialized` if none is open, shown in the status bar | Explorer (on Linux the file manager) shows the vault |
| A4 | Vault page | Workspace → Vault (op `vault`) → `renderVault` (`features/workspace/vault.js`) | — | name, path, file count ("Indexing" until `vault` says `open`), Show in folder, Rebuild index, Switch vault, the files not imported yet with Import all (`import.md#notes`), Merged contacts while a contact lists merged ones, with how many entries still name them (`contacts_tidy` with `dry`, asked again as the page opens and as the aliases change), the unreadable files |
| A15 | Tidy up | Vault page's Merged contacts (greyed while the vault is read), or Go to → `tidyContacts`: `sendEdits` as A2, then `contacts_tidy` (`api.md#contacts`) | each writable entry naming a merged contact names the kept one, the aliases no entry names any more dropped (`#contact`), one step | the status bar: how many entries now name the kept contacts, how many merged contacts stay, with Undo |
| A5 | Rebuild index | Vault page → `rebuildIndex`: `sendEdits` as A2, then `rebuild_index` | the vault's jobs stopped as for a switch, then the vault opened again with its catalog emptied (`vault.md#catalog`); nothing remembered; new indexing as A1, every file read; `not_initialized` if none is open, shown in the status bar | `vault` (indexing) → `forgetVault`: the page starts over as on a switch, the selection gone; the log says 0 files came from the catalog |
| E6 | Restore | Workspace > Trash, Restore → `restore_entity` | `Index::restore` moves the file back → `entity` | the restored entity shown where it lives, under the page; a thread the delete dissolved stays dissolved |

## Opening and indexing <a id="opening"></a>

```mermaid
sequenceDiagram
    participant P as page
    participant S as App (UI thread)
    participant C as catalog thread
    participant W as worker (avelor-worker)
    P->>S: ready
    S->>S: accounts::open (.avelor/accounts/)
    S-->>P: accounts
    S->>S: watches::folders::open (.avelor/watches/)
    S-->>P: watches
    S->>S: vault_settings::open (.avelor/vault.yaml)
    S-->>P: vault_settings
    S->>C: open the vault's catalog
    S->>W: run_indexing(root)
    W->>W: walk the tree
    W->>S: [Start, Failed for a folder, …]
    S-->>P: vault (indexing), job (running), vault_error
    W->>C: the cached rows?
    C-->>W: their texts and stamps
    loop a batch: at most 100 files, or what 50 ms read
        W->>W: parse the files: the cached from their rows, the others read
        W->>S: [Entry, Failed, …]
        S-->>P: entity, vault_error, job
        S->>C: the reads the index took, with their words
    end
    W->>S: […, Done]
    S-->>P: vault (open), job (done)
    W->>S: the end
    S->>C: keep the index's files only
```

The worker walks the vault, asks its catalog for its cached rows
(`vault.md#catalog`) and reads the files
(`indexing.rs`, av-vault's `index_vault`), taking a file whose stamp is its
row's from the row instead, and sends what it read in batches through
`run_with_progress`: the start alone, then a batch once it holds 100
events or 50 ms have passed since the one before, the end with the last
one. The UI thread puts each batch into the index, hands the reads the
index took to the catalog and tells the page, so a file that is slow to
read (a network share, an online-only file of a cloud folder) never
blocks the window. The page gets one `entity` per file, as from any edit,
and shows the indexing's new files paced: the lenses, the sidebar and the
header render them a second after the last time at the earliest, and no
sooner than twice as long as that render took; once the vault is open, at
once (`raise`, `model/events.js`).
When it ends, the log says how many files the indexing read in how many
milliseconds and how many came from the catalog, the catalog keeps the
index's files only, and the auto-syncs that are due start.

An indexing can't be stopped; a new one replaces it (a vault switch). An
indexing is named by an id: the one replaced is aborted, and the batches and
the end it already queued are dropped, so none of it reaches the index or
the catalog; its worker runs on until it next looks. While
the worker walks, the app
may write a file the walk then finds too (New, a restore): `Index::apply`
skips an entry whose id the index already has, since the app's own entry
is the newer one. Until the indexing ends (`App::indexing`), the index holds
the files read so far: a command for an entity not read yet answers
`not_found`, the auto-syncs wait, and a sync or an import is refused
(`api.md#rules`).

An indexing starts only when a vault opens, so `vault` (indexing) starts the
page's vault over (`forgetVault`, `model/events.js`). The page forgets:

- the entities, topics and threads and their content (`docContent`);
- the unsaved state. No editor of the old vault saves any more: its edits
  were sent before the switch, when every editor left edit mode
  (`sendEdits`).
- the conflicts;
- the selection and the filter;
- a page about the old vault: Fetch email, Import scans.

The lens, the calendar's day, the panel's size and the Vault page stay.
The accounts and folder watches arrive before the indexing as the new
vault's (`accounts`, `watches`), so
they aren't touched.

## The catalog <a id="catalog"></a>

The vault's files as the app holds them, a row per file of the index with
the words a search reads (`vault.md#search`), in SQLite outside the vault
(`av-store`'s `Catalog`, on a thread of its own, `catalog.rs`). What memory doesn't hold is looked up there before a file
is read: an indexing takes a file unchanged since its row from the row. It
holds nothing the files don't, but the ids of files without a block
(`#identity`): deleting it costs one full read and those.

- **Where**: an SQLite file per vault in the app's `catalog` folder
  (`architecture.md#platforms`), named by a hash of the vault's path and
  the format, `<fnv1a_64 in hex>-v<format>.db`. The path is kept inside: a file made
  for another vault under the same name starts empty. Not in the vault,
  where a sync service or git would carry it along (`vault.md#principles`).
- **A row** is a file's vault-relative path, its parts joined by `/`, the id
  the app knows it by, and its text as the app holds it: as read, BOM and
  line endings kept, or as
  the app wrote it (`Entry::file_text`). A file whose path isn't Unicode
  can't have one, so the indexing reports it as unreadable (`vault_error`),
  and it isn't in the index either.
- **Its words**: the file's title, labels and text as a search reads them
  (`search::words_of`, made on the indexing's worker for a read, on the UI
  thread for the app's own rows), in an FTS5 table of trigrams under the
  row's rowid, written in the same transaction. The app makes them, so a
  change of how is another format.
- **The stamp** makes a row a cache (`saving.md#the-stamp`). A text read
  from its file keeps the stamp the file had then, once the file had
  settled: changed at least 2 s before it was read (`SETTLED`), since a
  second change within the same clock tick and of the same size keeps the
  stamp, and the stale text would come back on every start. The walk
  takes each file's stamp from the directory listing; a file whose stamp
  is its row's is parsed from the row, as a file read is, and isn't
  opened. Every other file is read, and its row replaced. A change of the
  parser never makes a row wrong.
- **One writer**: `Vault`, the one way the index changes, sends every
  change to the catalog's thread in the order it changed the index: the
  reads of an indexing's batch the index took, an edit or a change taken in
  (`App::edit`), an editor's save, a trashed file's row dropped. The app's own rows have no stamp: a file the
  app just wrote or read again hasn't settled, and is read again at the
  next open. What is asked of the catalog after a change sees it. Writes
  still queued when another vault opens, or the same one again, are dropped:
  their files are read again at that vault's next open.
  So are they when the app ends, which waits for the write that runs, 5 s
  at most (`CatalogThread::finish`): the process doesn't go while SQLite is
  at work.
- **What waits**: an indexing reads far faster than the catalog writes. Once
  64 MB of texts and words wait, the reads of its next batches wait as paths
  only, and the catalog's thread reads those files again at their turn
  (`CatalogThread::put_later`); one gone by then has no row.
  When a vault opens, what the one before held goes back to the system
  (`sys::release_memory`), or each read of a large vault could take as much
  memory again.
- **What goes**: once an indexing read every file, the catalog keeps exactly
  the index's files: the rows of the files gone or unreadable go with
  their words, and those of a file whose id another file has. A file the app made meanwhile
  stays. A stopped or replaced indexing drops nothing.
- **Rebuild index** on the Vault page empties the catalog and opens the
  vault again as a switch to it does (flow A5), so every file is read: for
  a change the stamp can't tell (`saving.md#limits`).
- **Changes outside the app** reach the catalog as they reach the index:
  when the app looks at the file again (`saving.md#file-checks`), or at the
  next open. Until then both hold the old text.
- **Formats**: another format is another file; the next indexing reads every
  file once into it. A vault's files of other formats are removed when it
  opens, unless another instance holds them.
- **Failures** are logged; the page sees nothing. A catalog that can't be
  opened leaves the vault without one, and every file is read at each
  open. A write that fails leaves its rows as they were and the catalog
  behind, so a search fails (`vault.md#search`) until the next open sets
  them right, since such a row's stamp isn't its file's. Only a file
  SQLite calls no database, or damaged, is removed and made anew; one
  that is busy or can't be written is left alone.
- **Several instances** share a file (WAL, a busy timeout): a row counts
  only while its stamp is the file's, so two writers cost at most a read,
  never a wrong text. Another instance's indexing can drop the row of a file
  this one made, and its Rebuild index empties this one's rows, until this
  one opens the vault again.
- **Size**: a few times the vault's markdown and YAML: the texts, the
  words and their trigrams. The catalog of a vault no longer opened stays
  until the folder is deleted.

## Search <a id="search"></a>

A search reads an entity's words: the title it is shown with
(`#titles`), its labels and its text
(`search::words_of`). The text is the body as plain text
(`markdown::plain_text`), then
the envelope's texts: the names, places, items, categories and messages
its roles hold, and every string under a top-level key the app doesn't
know, of any entity, dates too (`Envelope::text`); of the fields it knows,
no ids, dates, states or sources, and nothing under a key it doesn't know
inside a role block. The catalog keeps every file's words
(`vault.md#catalog`). The command `search` finds the entities holding
every word of a text (`search.rs`), for the filter bar's words box
(`ui.md#words`) and Go to (`ui.md#go-to`):

- **The rule**: every word is in the title, a label or the text, in any
  order and case, also inside a longer word ("rechnung" finds
  "Stromrechnung"); one function decides (`search::holds`).
- **The catalog's rows** are read on its thread, after every change asked
  before it (`run_superseding_on_catalog`), so an edit is found by its new
  words at once: the words of 3 characters or more narrow the rows by
  their trigrams (FTS5's MATCH, each word as a string); shorter ones are
  left to the rule, which then reads every row. A row stands for the
  entity at its path now.
- **The excerpt**, for an entity whose title lacks some of the words: the
  first line of its text holding one, from a word at most 40 characters
  before it, at most 200 long, with "…" where it was cut; else such a
  label, as `where: "Label"`. Go to finds titles and labels itself: for it
  one word at least is in the text, and the line is from there, also when
  the title has every word.
- **Failures**: without a catalog, or after a write to it failed, the
  search fails until the vault opens again; so does a catalog that can't
  be read.
- **Limits**: a word of 1 or 2 letters reads every row. SQLite, Rust and
  the page fold a few letters' case differently (`İ`, `ẞ`), so such a
  word may miss a row or a mark. Diacritics count: "Koln" doesn't find
  "Köln". A change made outside the app is found once the app takes it
  in (`vault.md#catalog`).
