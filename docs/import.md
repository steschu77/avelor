# Avelor — Import

> Import without a watch; folder watches and importing from them: the watch
> files, their panes, Import scans and PDFs, reading a PDF, account
> statements. The commands are `api.md#watches`, `api.md#scans` and
> `api.md#statements`; the `scan:` source, `vault.md#scan`; a statement,
> `vault.md#statement`.

## Overview

A folder watch names a folder on this PC, the files to take from it
(patterns, subfolders) and how to read them (its type).
Importing turns those files into vault entities:

1. **List**: the files in the folder that match the watch, with what is
   known about each (date, size), and whether it is already in the vault.
2. **Read**: turn each file into text. Images need OCR; a PDF has its
   text, or scanned pages that need it.
3. **Arrange**: group the read files into documents (several scanned pages
   are one letter), order their pages, and give each a title. A PDF is a
   document of its own.
4. **Import**: write the documents into the vault, each with a source block
   naming the watch and its files, so a later listing knows them.

Nothing is imported without the user pressing Import; reading may cost money
(an AI provider) or time (a local model), so it only runs on the files the
user chose. An account statements watch reads its files as they are, each
into the watch's bank account (`#statements`).

## Import files <a id="files"></a>

Import, under New in the vault panel, brings files in without a folder
watch (`features/import/files.js`); its menu's entries are in Go to too:

- **File…** (`import_files`, `scans/files.rs`): the system's file dialog, for
  one file or several, PDFs, images (JPEG, PNG, WebP, GIF) and emails (`.eml`,
  below) mixed. Each is imported at once, a PDF or an image as a document of its
  own with the file beside it, as the job "Importing files"; the card of a
  single one opens. The documents have no
  text yet: "Reading files" then reads them as it does attachments
  (`email.md#attachments`), a PDF's text layer always, what takes a model with
  Auto-read on; the analysis follows with Auto-analysis on. So no model is
  needed, and Read text on the card reads what stayed unread. On the first
  screen they are picked ahead (`pick_files`) and come in once the AI question
  is answered and the vault open (`ui.md#ai-question`).
- **Images from a folder…**, **PDFs from a folder…** (`scan_folder`,
  `scans/folder.rs`): the folder dialog, then Import scans or Import PDFs
  (`#import-scans`) on that folder, with the file types a new watch of the type
  has, its images within two minutes of each other one document, and the
  original kept. The host keeps the folder as a watch that is neither saved nor
  listed, until another vault is opened; picked again meanwhile, its page is as
  it was left.
- **Emails from a folder…** (`email_folder`, `email/folder.rs`): the folder
  dialog, then Fetch email's page on that folder (`#email-folder`).

**An email** (`email/files.rs`) becomes an entity in `Email/` as a fetched one
does (`email.md#fetch-email`), its text converted, the `.eml` itself not kept.
It is dated by its `Date` header, else as its file. Every file its sender
attached is saved as Fetch email saves them (`email.md#attachments`), of any
type and size; they are read first, then the email analysed with their text. A
file with none of the headers From, Subject, Date and Message-ID is refused.

What comes in goes into the topic shown or picked, as New's
entries do (an email's attachments don't), and stands under the
source Files: `via` is a `scan` without a `watch` (`vault.md#scan`), an email's
a `remote` without an `account` (`vault.md#remote`).

**A file is known by its content**, the SHA-256 in that `scan`: a copy of a
file imported before, from a watch too, isn't imported again, renamed or moved
as it may be; an email's attachment isn't known so. File… says so in the status bar, with Show for its document; a
picked folder's list counts it as in the vault, for which its files are read
in full once. An email is known by its Message-ID, so one fetched from an
account isn't imported again, nor fetched after it was imported; one without
is known by its file's SHA-256. When the document or email is deleted, the file
can come in again.

### Emails from a folder <a id="email-folder"></a>

Import emails (`features/import/email.js`) is Fetch email's page
(`email.md#fetch-email`) on the `.eml` files of a picked folder and its
subfolders. What differs from an account:

- **The filter**: from, to (Cc counts too), words, with attachment, and a date,
  at first any. From and to match any part of the header. Every word has to be in
  the subject, the text, the addresses or the attachments' names, as in the
  search (`search::holds`); Gmail's operators mean nothing here.
- **The list** has every email's header at once, newest first, at most 2000. Each
  file is read in full on a worker, and again only once it has changed: what the
  filter needs is kept until another vault is opened. A file that is no email is
  left out.
- **An email in the vault can't be ticked**: it is never replaced.
- **Attachments** are on at first, with PDFs and images up to 10 MB. Nothing set on
  the page is remembered.
- **Import** closes the page and brings the emails in as File… does, as the job
  "Importing files", with the attachments wanted.

## Notes of the vault <a id="notes"></a>

A markdown or YAML file without an `avelor` block isn't Avelor's yet
(`vault.md#files`). Its card has a line on top, "Not imported yet", with
Import (`features/import/notes.js`), which makes it an entity where it is
(`import_note`, `Index::import_note`), as a step to undo. Nothing is sent to a
model.

- **Its keys** (`Document::adoption`, `av-vault/adopt.rs`): `title`, `date`
  and `tags` stay if they fit. A key Avelor doesn't know stays as it is. Any
  other is Avelor's word (`task`, `email`, `topics`, ...) with a meaning of the
  file's own, so it is dropped, even where it would fit: `task: {status: open}`
  makes no task of a note. The card names what is dropped beforehand, in
  red, and Import then takes two clicks (`armedButton`, "Import anyway?"); a
  key that says nothing (`task:`) goes without a word.
- **A file with a source** (`via`, a valid one) was Avelor's before and lost its
  block to another program, so every key that fits is taken, and it keeps its
  source. Its own classification, star and place in the archive were in the
  block; the card says that they are gone.
- **Written**: the block with the id the file goes by (`vault.md#identity`),
  `via: file` and `rename: false`, so it keeps its name; without a title, the
  one it is shown with, its file's name (`vault.md#titles`). The text stays
  as it is. The frontmatter is written anew, as by any save, without its
  comments.
- **A YAML file** becomes a record, its keys the record's own fields.
- **Import all** (`features/import/all-notes.js`), on the Vault page's "Not
  imported yet" and in Go to, takes every markdown file (`import_notes`). It
  says first what it does: how many files, which keys are dropped and in how many
  files, and which files can't be imported and why. YAML files are left out, as
  they may belong to another program, which may refuse the block. Files that lose a
  key or lost their block have a tick there, which leaves them out. It is a job,
  "Importing notes", writing for 40 ms at a time so the window stays usable;
  stopped, it keeps what it imported. All of it is one step to undo.
- **With a folder just picked**, the page Your notes says the same before the folder is
  opened, and imports its notes then (`ui.md#your-notes`).
- **Create a backup first**, a tick of both that is on, copies the
  files it will write into one ZIP file beside the vault's folder, never in it,
  where every note would be there twice: `Notes backup 2027-01-02.zip`, or
  ` 2` after it if that is taken. It holds the files as they are, uncompressed
  (av-utils' `zip`), before the first is written. If it can't be made, nothing
  is imported, and the status bar says so; stopped meanwhile, the import
  removes it. Undo takes the import back too, but only until Avelor is closed.
- **Not imported**: a frontmatter that doesn't parse, a YAML file that isn't a map
  of keys (the card says why), a read-only file. One that changed on disk since
  it was read is read again instead, and its card says anew what is dropped.

## Folder watches <a id="folder-watches"></a>

Watches belong to a vault, like accounts: the documents a watch imported
name it by its `id` (`scan.watch`). Opening another vault switches to its
watches (`watches::folders::open`, on every vault open), and without an open vault
there are none. Each enabled watch is listed in the vault panel's Sources
under its name, a statements watch under its account's; the source counts
and filters the entities imported from it, a statements watch's its
account's statements, whichever watch imported them. Its menu's first
entry, like the button heading the watch's pane, worded alike
(`importLabel`), opens Import scans for an images watch (Import scans…)
and a PDF watch (Import PDFs…), and imports a statements watch's new
files into its account (Import new statements, `#statements`); its
Settings… opens the watch's pane.

### Watch files <a id="watch-files"></a>

Each watch is a YAML file in the vault's `.avelor/watches/` folder, named
`watch_<type>.yaml`, then `watch_<type>_2.yaml`, …. It is read as an
account file is (`accounts.md#vault-accounts`). The file contains:

* `id`: UUIDv7, unique identifier for the watch
* `folder-watch`:
  * `type`: what the watch takes, chosen when it is added: `images` (scanned
    pages, OCR; several images can be one document), `pdf` (one document
    per PDF, read as `#reading-pdfs` says) or `statements` (a bank
    account's CSV statements, `#statements`)
  * `name`: shown in the sidebar; absent: the folder's name. A statements
    watch shows its account's title instead
  * `folder`: as entered; `%VAR%`s such as `%USERPROFILE%` are expanded
    where it is used (on Linux a leading `~` and `$NAME`s). A folder
    picked with Browse under the user's profile is written as
    `%USERPROFILE%\…` (on Linux `~/…`; `sys::collapse_env`). Absent: not
    chosen yet, which only a `statements` watch may be; it imports nothing
    until it is
  * `subfolders`: `true` if files in subfolders are taken too (absent:
    only the folder's own files)
  * `patterns`: file name patterns (`*.jpg`); a file matching any of them
    is taken
  * `collect`: an `images` watch's only: `together` (images taken within 2
    minutes of each other are the pages of one document) or `single` (one
    document per image)
  * `account`: a `statements` watch's only: the id of the bank account
    (`vault.md`, Bank Account) its files go into; no other watch has it
  * `keep-original`: `true` if a document keeps its file beside it (one
    of several images a PDF of them, `vault.md#document`); absent: it
    doesn't, but an encrypted PDF always does
  * `pair-transfers`: a `statements` watch's only: `false` if its imports
    don't pair transfers (`#statements`); absent: they do
  * `enabled`: `false` while the watch is off; it isn't listed under
    Sources then
  * `added`: when the watch was added

```yaml
id: 0193a7c1-4b0e-7c1a-9d2f-3a51c8e05be0
folder-watch:
  type: images
  name: Scanner
  folder: '%USERPROFILE%\Scans'
  patterns: ['*.jpg', '*.jpeg', '*.png']
  collect: together
  keep-original: true
  added: 2026-01-03T10:00:00Z
```

### The watches' panes <a id="watch-panes"></a>

The Sources page (`ui.md#sources`) lists the open vault's watches and adds new
ones; their cards and panes are `features/workspace/folders.js`:

- "Watch a folder" asks for the type first (Images, PDF), then for the
  folder, suggested per type (Pictures, Documents), typed or picked with
  Browse (`pick_folder`). The folder is looked for before the watch is
  saved; the new watch takes its type's file types (and Collect: taken
  within 2 min, for images).
- "Add a bank account" adds a bank account with its statements watch, the
  two listed under Bank accounts. Its pane asks for the account: a new
  one, whose name, number and kind (nothing picked at first) it needs and
  whose bank it may have; or one of the vault's no watch has. Then for the
  folder of its statements, typed or picked with Browse, which can wait:
  without one the watch is saved anyway, its folder field stays open and
  Import waits for it, on the pane and its source. Add account saves both,
  the watch with `*.csv`.
- A watch's pane changes its name (its pen, or a click on it,
  `ui.md#the-pen`), folder, subfolders, file types, whether
  it is a source, and its import process: the reading step, which always
  runs, then Keep original, switched on or off by its check. The model that
  reads is the vault's, and so is the analysis (`accounts.md#model-choice`).
- A statements watch's pane shows its account instead of a name: its
  balance (and what is pending), its transactions and its newest statement;
  its name, which is the watch's (`edit_entities`; its pen, or a click on it), its bank, number, kind and
  holder (`set_bank_account`), each saved on Enter or leaving it
  (`accounts.md#account-panes`), its currency and file as they are. Then its
  folder, as any watch's, and the steps a file takes: Read the rows, Skip
  what is there and Check the balance, which always run, and Pair
  transfers, switched by its check (`pair_transfers`).
- Removing a watch deletes its file; what it imported stays in the vault,
  a statements watch's account too.

## Import scans <a id="import-scans"></a>

A watch's Import scans… opens Import scans, and Import PDFs… Import PDFs
for a PDF watch (`features/import/scans.js`), in the expanded vault area,
its steps numbered as Fetch email's sections are: 1 · Files, 2 · Read the
text, 3 · Check and 4 · Import, the last two once something is read:

- **Files** lists the watch's files that aren't in the vault: the files
  in its folder (and subfolders, if the watch says so) whose names match
  one of its patterns (`*` and `?`, in any case), with their date and
  size. A file read stays in the list, with what it read to, until it is
  imported, so the documents under it hold still while files are read. A file's date is when it was made:
  its creation time, or its modified time if that is earlier (a copied
  file keeps its modified time). The section counts the files already in
  the vault and says when the folder was listed; the folder can be listed
  again. The files in the vault are hidden; "Show the N in the vault"
  lists them too, to read them again: read again, a file's pages replace
  its document's text on import.
- **Previews**: the selected file of Files (a click on its row
  selects it; the first one at first) is shown large beside the list, and
  each document in Check has a strip of its pages' thumbnails
  (three at a time, with arrows to the others) beside its page rows. A
  click on a thumbnail or a page row makes that page the document's
  current one, marked in both. A double-click on a preview opens the file
  in its default app (the image viewer). Previews are upright by the
  image's EXIF orientation; a file Windows (on Linux gdk-pixbuf) can't
  decode keeps a striped box ("no preview"), and so does a PDF.
- **Read the text**: Read sends a file to the vault's model for
  reading (picked in the step, "Read by", or under AI models;
  `accounts.md#model-choice`),
  with the instruction to transcribe the page into Markdown (`reader.rs`,
  which reads an email's attachments too, `email.md#attachments`), one file
  after the other, as a job in the jobs panel that can be stopped. The
  page shows each file as queued, then the words read so far. A file that
  fails shows why, and can be read again. An images watch reads JPEG, PNG,
  GIF and WebP images only, a PDF watch PDFs only (`#reading-pdfs`): their
  text without a model, so Read works without a pick, which only the
  scanned pages need; an encrypted PDF reads as "encrypted", without
  text. Since a file is in no entity yet, the vault's default
  classification decides whether the picked model may read it whole
  (`assistant.md#context`); where it may not, an images watch's Read is
  refused, and a PDF watch reads its text layers only.
  What a file read to is kept while the app runs, as long as the file
  doesn't change; reading it again replaces it. With nothing left to read
  there is no Read. "Go on without reading" takes the files not read into Check
  as they are, to be imported without their text; Read still reads them there.
  While the pick can't read (no provider, no key, its
  limit reached, no model picked), the step's button is what is missing,
  as the assistant's guide has it (`aiFix`, `assistant.md#conversations`).
- **Check** groups the read pages into documents: with the
  watch's Collect "taken within 2 min", a page joins the document with a
  page taken within two minutes of it, in the order they were taken; with
  "one per image", every page is a document of its own. Documents go by
  their first page. The user arranges them: drag a page before another
  one, onto a document's head (to its end), or onto "Drop here to make it a
  document of its own"; the arrows move a document's first page to the
  document before, its last page to the document after; Split makes a
  document of every page. Each document shows the title its first
  page's text gives (its first heading, else its first line), which can be edited
  in place: a click into it, or its pen right after it (`ui.md#the-pen`);
  Enter leaves it, and only a changed one is stored. Read reads a document's pages again. A PDF watch's documents are a PDF
  each, not arranged: no dragging, arrows or Split.
- **Import** (per document, or Import all for the ticked ones, also
  Ctrl+Enter) writes each document to `Scans/` in the vault: a `document`
  whose text is its pages' text in order, a blank line between them, dated
  by its first page, with the source `scan: { watch, origin: [files], hash:
  [SHA-256] }`; a
  title is written only as typed (`vault.md#titles`). With Keep original, a document of
  one file (an image, a PDF) keeps it beside it as its original
  (`vault.md#document`), named as the file; one of several images keeps a
  PDF of them, a page each as it is (`av_pdf::image_pages`: a JPEG as it
  is, a PNG's image data as it is; sized by its density, else fitted into
  A4, a JPEG turned by its EXIF orientation), named after the first file;
  one with another image (WebP, GIF, a PNG with alpha) keeps none. An
  encrypted PDF always keeps its file, marked `encrypted: true`,
  and its body stays empty. So does that of a document with a page not read
  ("Go on without reading"): it always keeps its file, and is read like the
  files of File… (`#files`), or later by Read text on its card; several images
  no PDF can keep must be read first. A document whose pages changed since they
  were read, are no longer in the folder or are in the vault already,
  isn't written and shows why. Imported documents leave the page; their
  files count as in the vault from then on, and the status bar tells them
  (`informResult`, `ui.md#status-bar`). While the vault is being read,
  Import is off and says so, beside Import all and in each document's
  tooltip; Read goes on, as it needs nothing of the vault.
- **Import again**: pages in the vault, read again, form a document of
  their own (an images watch joins them only with pages of the same
  document), marked "replaces “<title>”" and shown with the title the
  document has. Its Import, and Import all with it, takes a second click
  (`armedButton`, as Fetch email's Replace); a note says the texts are
  replaced and edits to them lost. Importing replaces the document's text
  (`replace`), only when its pages are all of the document's own
  (`scan.origin`; `scan.hash` for a picked folder's), else it shows why; its frontmatter and kept file stay,
  a title typed replaces its title, the encrypted mark follows the new
  read, and the analysis runs on it again.
- **Analysis**: with the vault's Auto-analysis on (`accounts.md#model-choice`), the documents imported go to
  "Analysing scans · <watch>" ("Analysing PDFs · <watch>" for a PDF watch;
  `analysis::analyse`), the email analysis's job
  and request for a document (`email.md#analysis`): a clean title, the
  date the document carries, a type, labels and topics, written at
  once; a title typed before the import stays. At Medium a document also
  gets its points to check, questions and proposed tasks, as a conversation
  "Document analysis · <title>" linked to it, as no email carries them. A document without text
  (an encrypted PDF) is left out. Cut short by a close or a crash, the
  analysis goes on when the vault is open again (`architecture.md#journal`);
  the reading of scans doesn't, as the page holds how they are arranged. Without a
  model that works they are imported all the same, and a notice says why they
  weren't analysed.

Escape closes the page; opening it again for the same watch lists the
folder again and keeps the documents as arranged.

## Reading PDFs <a id="reading-pdfs"></a>

A PDF, an email's attachment (`email.md#attachments`) or a PDF watch's file
(`#import-scans`), is read through `reader.rs` and `av-pdf`
(`architecture.md#crates`), page by page:

- **Text layer**: a page whose text layer has at least 20 letters, at most
  one glyph in ten without its character, is that text, laid out in lines
  and paragraphs by position, as plain text. A page with a little text and
  no large image (a cover sheet) is text too; a blank page is skipped.
  When every page is text or blank, the file is read from its text layer
  without a model: free, at once, and nothing leaves the PC.
- **Scans by the model**: otherwise a page without a text layer whose
  largest image is a JPEG covering at least half of it (a scan, often
  fitted with a margin: its `DCTDecode` stream as it is) is read by the
  model as an image, a request per page, and a text page as it is; the
  pages follow each other, a blank line between them. A text page never
  leaves the PC.
- **The whole file**: a PDF with a page that is neither (an image of
  another kind, drawings, text whose characters its fonts don't name), or
  that can't be parsed or would take more to read than a PDF may (a
  gigabyte copied or decoded, 8 million glyphs, 4 million codes its fonts
  define: `av-pdf`'s budget), is sent whole to a model that takes PDFs (every
  provider but Ollama, `ProviderSpec::pdf`); so is one with a scan larger
  than 3.75 MB (Anthropic takes images up to 5 MB as base64). On Ollama
  such a PDF fails, naming the page.
- **Encrypted**: an encrypted PDF is sent to no model. Its original is
  marked (`encrypted: true`, `vault.md#document`), its body stays empty,
  and its card's File row says "encrypted".

## Account statements <a id="statements"></a>

A statements watch imports the CSV exports of one bank account
(`bank.rs`). Import, on the watch's source or pane or the account's tile in
the Bank lens, lists the watch's files
that aren't in the vault and reads them on a worker, then writes each into
the account, the oldest first, as a job "Importing statements ·
<account>"; its summary counts the statements and transactions that came in, the
transfers paired and the transactions put into a recurring payment ("5 in
recurring payments"), and names each file left out, each balance that
doesn't add up, and each write after the statement's that failed: the
pending transactions taken out of an older statement, the transfers'
other halves, the account's balance. A file counts as in the vault by its account and origin:
the `import.origin` of a statement of the account (`vault.md#import`),
whichever watch imported it.

- **The format** is comdirect's export of an account's transactions
  ("Umsätze"): UTF-8 or Windows-1252; quoted cells, each followed by `;`;
  the balance before and after the transactions ("Alter Kontostand", "Neuer
  Kontostand", with the currency); the rows after the header row
  (Buchungstag, Wertstellung (Valuta), Vorgang, Buchungstext, Umsatz in …)
  up to a blank line, newest first; days as `dd.mm.yyyy`, `offen` for a
  pending card payment; amounts as `-1.927,35`. A file without the header
  row, or with a row that can't be read, is left out.
- **A row** is a transaction. Its Buchungstext names who (`Auftraggeber:`, or
  `Empfänger:` with their `Kto/IBAN:` and `BLZ/BIC:`), the memo after
  `Buchungstext:`, and the bank's reference (`Ref.`). A card payment's
  memo is its merchant line, followed by the time the card was used
  (and, once posted, `KFN` and `VJ`); a pending row names the account's
  own number. A transfer's or direct debit's memo comes cut into lines
  of 35 characters joined by a space; they are joined again. The type
  follows the Vorgang and the card's text: `card`, `direct-debit`,
  `transfer`, `cash` (Auszahlung GAA), `fee` (Kontoführungsentgelt).
- **Another account's** file, whose pending rows name another number than
  the account's (compared by their digits; one may end with the other, as
  an IBAN ends with the account number), is left out.
- **What is there** is left out: a posted row whose reference the account
  has, or without one, a row of the same day, amount and memo; a file
  with nothing else writes no statement. The statement whose last transaction
  is the account's newest replaces the account's pending transactions: they
  leave the older statements, and a new transaction of a removed one's card
  day and amount takes its `id`, `linked-to`, `recurring-payment` and the keys
  the app doesn't know. An older statement brings no pending transactions.
- **Transfers**: a posted transaction out whose `iban` names another bank
  account of the vault (by the number's digits, as an IBAN ends with it)
  and a posted transaction of the same amount into that account, at most 3
  days apart, are the two halves of a transfer: each names the other
  (`transfer`, `vault.md#statement`), the nearest day first, each half
  once. Whichever statement comes second pairs them, and the other
  account's statement is written too. The watch's Pair transfers step
  turns this off; the pairs made stay. A pair the import doesn't see (no
  `iban`, more days apart) is made by hand on a transaction's card
  (`panel.md#transaction-card`).
- **Recurring payments**: a new transaction without a recurring payment joins the
  account's recurring payment (`vault.md#recurring`) whose party it names
  (the same name, case aside: the recurring payment's `party`, or the party of one of
  its transactions, so a name added by hand is known from then on), going the
  same way (in or out), within 7 days (or half the smaller gap to the
  occurrence before or after it) of
  an occurrence of the recurring payment no transaction pays yet: its `recurring-payment` names
  the recurring payment, in the same write. Of several, the one whose amount is
  nearest, then whose occurrence is; the amount doesn't decide, so one off
  shows as off on the recurring payment's card (`panel.md#a-recurring-card`). Only new
  transactions are matched: one taken out by hand stays out. The occurrences
  are read from `schedule` as the page reads them (`av_vault::schedule`,
  `model/schedule.js`: daily, weekly, monthly or yearly, with `INTERVAL`,
  `BYDAY` (with an ordinal in a month), `BYMONTHDAY`, `BYMONTH`, `COUNT`,
  `UNTIL` and `EXDATE`); a recurring payment of another schedule joins
  nothing at import.
- **The balances**: the balance before plus the posted rows is the balance
  after; and the balance before is the one the statement before it ends
  with, if that one ends before this one starts. Otherwise the job's summary
  names the file.
- **Written**: a statement per file in `Accounts/`
  (`vault.md#statement`), titled "<account>, December 2026" (across
  months "Nov – Dec 2026"), dated by its first transaction, its transactions oldest
  first, the pending ones last. The account takes the balance of its
  newest statement, and the file's currency while it has none.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| J1 | Add a watch | "Watch a folder" → type (Images, PDF) → folder typed or Browse (`pick_folder` → `ok {path}`) → `watchSaveFolder` | `create_watch {type, folder, …}` → folder checked → `.avelor/watches/watch_<type>[_n].yaml` → `watch`, `ok {id}` | watch card and source |
| J2 | Edit | name, folder, subfolders, patterns, source on/off, collect → `watchSet` (optimistic) | `set_watch {watch, …change}` → `watch`, `null` | — |
| J3 | Remove | two clicks within 3 s | `remove_watch {watch}` → `watch_removed`, `null` | imports stay |
| J4 | Add a bank account | "Add a bank account" → a new account's name, number, type, bank, or a vault's account picked (`renderNewAccountPane`) → folder typed, Browse or none → Add account (`addAccount`) | `create_watch {type: statements, folder?, patterns, account \| new_account}` → folder checked if given → the new account's fields checked, it is written (`entity`) → `.avelor/watches/watch_statements[_n].yaml` → `watch`, `ok {id}` | the account's card and source |
| J5 | Import files | Import → File… → `importFiles` (`features/import/files.js`) | `import_files {topics}` → `on_ui` → the file dialog → job "Importing files": per file read on a worker, looked for by its SHA-256 (an email by its Message-ID), written → `entity`; the `notice`, `ok {imported}`; then `attachments::read_files` (G7's steps) | a document per file in `Scans/`, an email in `Email/` with its attachments, one alone shown |
| J6 | Import from a folder | Import → Images or PDFs from a folder… → `importFolder` (`features/import/scans.js`) | `scan_folder {title, type, patterns, collect?}` → `on_ui` → the folder dialog → `ok {watch}`, then K1 with its `id` | Import scans or Import PDFs on the folder |
| J7 | Import emails from a folder | Import → Emails from a folder… → `importEmails` (`features/import/email.js`) | `email_folder {title}` → `on_ui` → the folder dialog → `ok {folder}`, then `email_folder_search {folder, filter}` per filter edit (500 ms debounce, superseding) → the files read on a worker → `ok {matches, truncated, headers}`; Import → `email_folder_import {folder, files, attachments, topics}`, J5's job on them | Import emails on the folder; then an email per file in `Email/` with its attachments |
| K1 | Open Import scans | the watch source's Import scans… or the watch pane's Import → `openScanImport` (`features/import/scans.js`) | `scan_list {watch}` → `ok {listed, files, job}`; `scan_previews` → `scan_preview` per file | file list, large preview |
| K2 | Read | per file or Read all → `scanRead` | `scan_read {watch, files, again}` → the host checks the vault's model for reading (a PDF watch reads on without one) → `ok {job}`; one file after another on workers through `reader::read` → `scan_page` queued / reading (words) / read (words, title, encrypted) / failed; job events; `account` | text per page |
| K3 | Stop reading | Stop (or the job card's Stop) | `cancel_job {id: job}` → remaining pages `stopped`, job ends | — |
| K4 | Arrange | drag pages, merge with previous/next, split, edit titles, tick | page only (`scanPlace`, `features/import/scans.js`) | documents as arranged |
| K5 | Import | Import, Import all, Ctrl+Enter → `scanImport` | `scan_import {watch, docs: [{title, files}]}` → `entity` per document, `ok {imported, failed}`; with Auto-analysis on, the job "Analysing scans" or "Analysing PDFs" (G5's steps) → `entity`, `job`, `account` | documents in `Scans/`, analysed; one file kept beside its document |
| K6 | Open original | double-click a preview | `scan_open {watch, file}` → `on_ui` → ShellExecute (a `FileLauncher` on Linux) | default image viewer |
| M1 | Import statements | a statements watch's source or pane (Import new statements), once its folder is chosen → `importWatch` (`features/workspace/folders.js`) | `statements_import {watch}` → `ok {job}` (`invalid_argument` without a folder); the files listed and read on the job's worker → per file `entity` (the statement, the older ones it took pending transactions from, the other accounts' statements holding a transfer's other half, the account) → `job` with its summary, which the status bar tells (`ui.md#status-bar`) | statements in `Accounts/`, the account's balance, its transfers paired, its transactions in their recurring payments |
| M2 | Change the account | the pane's name, Bank, Number, Type, Holder | `edit_entities {ids, change: {title}}`; `set_bank_account {entity, bank?, number?, type?, holder?}` → `entity`, `ok` | the account, the watch's name |

## Design <a id="design"></a>

- **Listing**: `watches.rs` matches a watch's files (patterns,
  subfolders, globbing); `scan_list` lists on a worker.
  A watch's scan counts as in the vault by its watch and origin (`scan.watch` +
  `scan.origin`, `Index::scan_origins`), a picked file and a picked folder's by
  its content (`scan.hash`, `Index::scan_hashes`), a statement by its account and
  origin (`import.origin`, `bank::account_origins`).
- **Statements**: the reader (`bank::comdirect::read`), what a statement adds to its
  account (`bank::plan`), the transfers it pairs (`bank::plan::pairs`) and the
  recurring payments its transactions join (`recurring_payments::join`) are pure functions with
  tests, the reader's
  on the December statement in `data/statements`; the files
  are listed and read on the job's worker, and written on the UI thread,
  one vault edit per entity.
- **Previews**: the host renders a preview per file with WIC (Windows
  Imaging Component, through the `windows` crate: no new dependency,
  `sys/win32/images.rs`; on Linux gdk-pixbuf, which comes with GTK,
  `sys/linux/images.rs`): decoded, turned upright by its EXIF orientation,
  scaled down to fit 360 x 508 (`PREVIEW_W`, `PREVIEW_H`), encoded as
  JPEG (about 80 KB for a scanned page) and sent as a `data:` URL. One preview serves both sizes. Previews are made on a
  worker, the file shown large first, and kept per file while it doesn't
  change (size and modified time), like the read text; a newer request
  stops what is left of the one before. The page keeps one `<img>` per
  file and moves it into each render, so a preview is decoded once.
- **Reading**: reading is a job (`App::read_for_job`, `reader.rs`)
  through `reader::read`, streaming from av-llm with `Part::Inline` images
  where a model reads; the words so far reach the page coalesced
  (`assistant.md#design` shows the shared streaming shape). The watch's
  pick is looked up and checked before each file (`engine_of`,
  `AiAccounts::choose`; a PDF watch without a usable
  one reads with `Engine::None`, its text layers only), the spend limit
  too, the read paused at it
  (`architecture.md#jobs`). The read text is kept in
  memory while the app runs. Ollama runs the model with the
  context length of every request (`assistant.md#context`): a scanned page
  alone came to 4,118 tokens, which its default of 4,096 refuses. Its
  answer is limited too (`PAGE_TOKENS`), as a model that repeats itself
  wouldn't end. A page whose answer was cut off, by any model, fails
  instead of being kept in part.
- **Importing**: `scans::import::gather_pages` gathers the pages (the plan), and
  `scans::import::scan_document` turns pages into a document — a pure function
  with tests — written through the vault edit. The import has no run step:
  its pages are read (OCR) before the import, which leaves nothing for a
  worker to do. The import stays on the UI thread.
