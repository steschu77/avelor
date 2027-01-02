# Avelor — User interface

> The main window: its layout, the vault panel with its filters, the
> lenses, the status bar, the jobs panel, page keys, Go to, New and the
> preferences. The side panel is `panel.md`; the Workspace pages belong to
> their features (`accounts.md`, `import.md`, `vault.md`).

## Layout <a id="layout"></a>

Three panels:

- the **vault panel** on the left, the topics and the sources
  (`ui.md#vault-panel`); its lower area holds the jobs panel
  (`ui.md#jobs-panel`);
- the **main view** with the lenses (`ui.md#lenses`), and above them the
  filter bar (`ui.md#filter-bar`);
- the **side panel** on the right, for the selected entity, thread or day
  (`panel.md`).

Both side panels can be extended to full width for focused work and have
grips to resize them; the widths are remembered across restarts
(`ui.md#preferences`). The right panel can also be half-open, with the
assistant beside the card (`assistant.md#conversations`). Opening a panel never
moves the main view's layout. The expanded vault area hosts the
Workspace pages (Settings with its tabs, `ui.md#settings`; Vault;
Trash), About (`#about`), Fetch email, Import emails, Import scans, Import
contacts (`#contacts-import`), Set the dates
(`#set-the-dates`) and New vault (`#new-vault`). It is
expanded only while one of them is shown: a page opens it (`openVaultOp`,
`ui/page.js`); its ×, Esc on a page that registers it (`registerVaultPage`,
every one of them), a click on a filter or a lens picked (its tab, Ctrl+1
to Ctrl+8, Go to) closes it (`closeVaultArea`). While it is expanded, what
it covers (the main view and the panel) is inert: Tab and F6 stay in the
top bar and the vault panel, Tab going round in them. Menus are popups
(`showMenu`, `ui/menu.js`), which mark their anchor `aria-expanded`; one
may have a box that narrows its items as one types, a text's link menu
(`editor.md#links`) one that takes an address too, a topic's end one for
its day (`panel.md#topics`); an item may say on its right what it makes (`.menu__desc`, New topic's
kinds), open a submenu beside it, marked with a triangle (a
topic's New here), or ask once more before it runs: its first press
says what it would do ("Delete topic?") and keeps the menu open, its
second runs it, and moving off it or 3 s take it back. ⋯ stands at the
right end of what its menu is for: a pill (`#vault-panel`), the name on a topic's
page (`panel.md#topics`) and a card's head (`panel.md#card-actions`);
a right-click on it opens the same menu.

The **top bar** is one for the lenses and the pages, and stays where it is
while the vault area slides open or shut under it: Back and Forward
(`#back-and-forward`), then the tabs of what is shown, the lenses' or the
page's own (`registerPageTabs`, `ui/page.js`; only Settings has some), or the
title of a page without any, and at its end the open page's ×. A panel at full
width covers it.

## The welcome <a id="the-welcome"></a>

While no vault is open, the lenses, the filter bar and the side panel are hidden
(`body[data-vault="none"]`). The page knows it once `ready` has answered that the
host opens no vault; a vault it opens says so only once its files are listed. Who
has no vault gets the first screen; who has one that wasn't opened, the normal
window with why (`features/welcome.js`). Once a vault opens, neither comes back in
that run.

### The first screen <a id="the-first-screen"></a>

It fills the window but for the status bar (`features/start.js`,
`body[data-start]`), with Settings and Help at its head, and asks "What would you
like to get under control?". A page opened from it (Settings, About) shows in the
normal window, and closing it leads back. The host loads the page with `data-start`
when it has no vault to open (`page::html`), so the normal window never shows before
it. Each card says what the user brings:

- **My papers**, Pick files…: shows the file picker (`pick_files`); the files picked
  are imported once the vault is open (`import.md#files`), in the Documents lens, where
  they show as they come in. Cancelled, the cards stay.
- **My email and calendar**, Connect Google…: opens Sources in the new vault, where a
  Google account is connected (`accounts.md`). In a build without a Google client
  (`accounts.md#own-client`) the card says that one of the user's own is needed.
- **Something going on**, Pick what it is…: A trip, or Something else…, a project,
  made as a topic in the new vault, whose page opens with its name to type.
- **Just looking**, Open made-up papers: the sample (`#the-sample`).

Below them is where it is all kept:

- **Your name**, optional, becomes the vault's first contact, and who the user is in
  it (`set_me`).
- **Your folder**, in `Avelor` in the user's Documents, is named after the name as it
  is typed, "Robin's papers", or "Papers" without one. Characters a folder's name
  can't have on Windows are left out. Change… makes the folder's name a field and
  shows Browse…, which picks another place.

A card's button asks the AI question (`#ai-question`); its answer makes the vault
(`new_vault`), and the card's own step runs once that is open. A folder that can't be
taken, as one of that name that isn't empty, is said in its row as soon as it is named
there (`check_new_vault`); a card's button pressed all the same opens its name to change.

For who has something already: **Open a vault…** and **Open a folder…** both show the
picker, as the vault menu's Switch vault… (`switch_vault`). A folder that isn't a vault
yet is looked through first (`#your-notes`), in the cards' place.

Its foot: "Nothing leaves this PC until you connect an account."

From the sample, New vault… shows it too, over the sample, for who has no vault of
their own (`starting`): Just looking is **Back to Alex's papers** there, and Esc goes
back as well.

### The AI question <a id="ai-question"></a>

Between the first screen and the app stands whether AI may help
(`features/ask-ai.js`): the AI offer (`accounts.md#ai-offer`) in the cards' place, with
a third answer, **Not now**: Avelor works without AI, and where to set it up later;
its **Go on** goes on. After My papers the line above it says how many files wait. Just
looking and Open a vault… don't ask. Your notes (`#your-notes`) asks as well, but only
from the first screen.

After Not now it comes up again only where AI would help: at a first question
(`assistant.md`), and at Read text and Analyse on a card (`email.md#on-request`).

- **There is no vault yet.** Back and Esc lead back to the cards, or to Your notes, as
  they were left, and nothing has been made; so does closing Avelor here.
- **The answer is stored once the vault is open**, before the card's step, so that what
  comes in is read by it. A provider's key is checked when Use AI is pressed: refused,
  the question stays and says why. Until the app shows, the question stays, its buttons
  off (the store's `asking`). If the vault can't be made, what was there before the
  question is back, with why.
- **If storing it fails**, the way goes on, and AI models opens with why.
- **Settings or another page** opened meanwhile shows in its place, and closing it leads
  back. The question goes if another vault opens.

### Your notes <a id="your-notes"></a>

A folder picked that isn't a vault yet (no `.avelor/`) isn't opened at once, from
whichever button: the page **Your notes** (`features/folder.js`) looks through it, says
what is in it and what the import would do, and writes nothing until its main button is
pressed. From the first screen it takes the cards' place, else it is a page of the vault
area. Back, Esc or another folder ends the look (`survey_folder`).

- **While it is read**: its path and "Looking through it: 412 notes so far.", then how
  many of the notes are read.
- **Found**: a row only for what there is. The notes; those with lines on top, with the
  keys that stay; the keys the import drops and in how many notes (red); notes that were
  Avelor's and lost their block; the `[[links]]`, which stay as they are; the notes that
  can't be imported (red); entries that are Avelor's already; YAML files; other files,
  with their endings; folders that can't be read.
- **Which ones?** on each row lists its files, one row's at a time, the first 200 and
  how many more there are; beside a note its keys, those it loses, its links or why it
  can't be imported.
- **A tick at the start of a row** says whether its notes are imported, on the rows for
  lines on top, dropped keys, lost blocks and `[[links]]`. All are on at first. A note in
  several rows is left out if one of them isn't ticked; it stays as it is, and out of the
  backup. With none left to import, the main button is Open.
- **Import the notes**, picked first: opens the folder, then imports them as Import all
  does (`import.md#notes`), with its tick Create a backup first. From the first screen
  the Documents lens shows them.
- **Only open the folder**: no note is changed; the status bar says that they aren't
  imported yet, with Import all….
- **The home folder and a whole drive** are asked about before they are read, as both
  take long and hold other programs' files: Look through it anyway, and **Choose
  another…** as the main button. They get no backup, as nothing lies beside them.
- **Without notes**, the page says so: Open it anyway, and **Choose another…**.

Either answer makes the folder a vault (`.avelor/vault.yaml`, `vault.md#vault-config`), so
the page comes once; one that can't be written is opened all the same. The name typed on
the first screen isn't used. The import waits until that very folder is open
(`whenOpened`), as the vault before stays open while its jobs end.

### A vault that wasn't opened <a id="closed-vault"></a>

The last session's vault may not be opened at the start (`ready`'s `closed`,
`api.md#vault-cmds`). The main view then says so, "“Large” wasn't opened", with its
path and why:

- The page didn't show its last opening, as the app was closed while it read the
  vault or the page hung: "Avelor was closed before Large finished opening." **Open
  Large again** opens it without asking about the folder again; beside it Open
  another vault….
- A newer Avelor wrote it (`vault.md#vault-config`): "A newer Avelor wrote this
  vault, and only that one can open it.", with **Open another vault…**.

### New vault <a id="new-vault"></a>

New vault… (the vault button's menu, Go to) is the first screen for who has none of
their own. Else it is a sheet, in the main view that says why a vault isn't open, or a page of
the expanded vault area, closed once the new vault opens: the vault's name and the
folder it goes into, `Avelor` in the user's Documents unless Browse… picks another;
Create vault makes it a vault and opens it (`new_vault`). A refusal is said on the
sheet, as the name is typed (`check_new_vault`). The vault button's menu has Open a vault… beside it, or, with a vault open,
Switch vault… and Show in folder.

What needs a vault (marked `data-needs-vault` in `index.html`: the lens tabs, New,
the Topics and Sources rows, + Source and the Workspace pages) is greyed while none
is open and titled "Open a vault first"; a press on it, and Ctrl+N, says so in the
status bar instead ("This needs a vault. Make or open one first.") with New vault…
and Open a vault… (`askForVault`). Settings, Help and Go to stay. The pages that say
they need a vault (Sources, AI models, Vault, Settings' "You in a vault") carry the
same two buttons (`vaultButtons`).

## The sample <a id="the-sample"></a>

"Alex's papers" (`features/sample.js`) is a made-up vault to look around in
(`vault.md#sample`), and to change as one likes. Help, Go to and the first
screen's Just looking open it, also while no vault is open.

- **Under its name** in the vault panel: "All of it is made up. Here it is January 2,
  2027.", and the way out: **Back to my papers** to the vault one came from, or the
  one remembered; without one, **Start with my own papers…**, the first screen.
- **Start over**, in the vault menu and Go to, takes out what was changed; the status
  bar offers Undo until its ×.
- **Puzzles** (`#puzzles`) open at the first visit, after the introduction to the window.
- **AI set up here** can be taken along into the user's own vault, where the AI offer
  has it as its first answer (`accounts.md#sample-ai`). Nothing else comes along.

### Are these your own? <a id="whose"></a>

Before something of the user's own comes into the sample, a page asks whose it is
(`features/whose.js`, op `whose`): "You are in Alex's papers, and all of them are made
up. What you bring in would lie among them." It comes before the file picker, so
nothing is picked twice, and what was pressed goes on with the answer (`bringIn`).

- Asked by Import's four entries, + Source, and a new source on the Sources page, a
  Google account and a bank account among them. Not by what is written here, a note or
  a task, nor by a picture pasted or an AI account.
- **Make my own vault…** opens the first screen; its My papers, **Go on** then, makes
  the vault, and what was pressed goes on there. Any other card drops it, and so does
  going back. Who has a vault to go back to is offered **Back to my papers** instead,
  and it goes on there.
- **Just trying** brings it in here, and isn't asked again until Start over
  (`sample_trying`, `#preferences`).

### Puzzles <a id="puzzles"></a>

Four small puzzles show what Avelor can do, on the sample's own entries. They are on
the lessons' card (`#lessons`; `model/puzzles.js`, `features/puzzles.js`), which opens
them by itself at the first visit (`puzzles_seen`), and after that by Puzzles in Help
and Go to. Who hasn't seen the introduction to the window gets it first
(`#lessons`). They go with the sample, and so does the introduction to them.

- A puzzle starts with nothing filtered or selected, so its steps lead there. They
  show only after **Show me**, those done and the next one, whose place is marked
  until Show me is pressed again. What the side panel covers is marked by the panel's
  × first.
- **Answers** are buttons: a wrong one says where to look, the right one solves the
  puzzle. Find has none, it is solved by opening the paper.
- Solved, it says what there was to see. Which are solved is kept (`puzzles_done`)
  until Start over. The last page leads to the user's own papers, as the line under the
  sample's name does.
- If something a puzzle needs was deleted, it says so and offers Start over. The
  entries are found by their ids, which the forge keeps (`sample.rs` tests them).

| Puzzle | Steps | Solved by |
|---|---|---|
| Find | Documents; "title" in the words box; the Certificate of Title | opening it |
| Bank | the topic The Money Pit; Show in Bank on its page; the two payments from Shady Pines | $1,150 |
| Calendar | October; both entries of the movers; "movers are here" in Documents; the family's chat | 7:00 |
| Ask | Eleanor in Topics, under Done and gone; Ask on her page; ‹ and › through the conversation | No |

## The pen <a id="the-pen"></a>

The pen edits the text next to it, a name or a content, and nothing else
(`penButton`, `ui/field.js`): the same quiet button with the edit icon at
the size of small text wherever it stands (`.pen`), named after what it
changes. It stands right after a name: a topic's, a watch's and a bank
account's on its pill (while the pill is hovered or has the focus,
`#vault-panel`), a topic's on its page, a card's and the
thread's title, a fact's text or amount (`panel.md#blueprint`), a
Workspace page's field (`penField`), a title before an import
(`import.md#import-scans`); and at the end of a content's first line: the
topic's description, a card's content (edit mode while pressed,
`panel.md#cards`), a message of the user's in a chat
(`assistant.md#conversations`). A pick, a date or a form has none: its
value is clicked, a fact's contacts, calendar, choice, date and days
(`panel.md#blueprint`); a trip's window says Change… (`panel.md#when`).

A click on a name renames it too, where the click means nothing else: the
thread's title, a watch's name and
a bank account's under Sources (`.renamable`, a faint dotted line
under it on hover; a link's is solid). A card's title and a pill's name don't: a click on a card
selects it, one on a pill filters. A card's field
that can be typed into shows a faint line under it on hover. **F2**
renames what has the focus or is selected: a focused pill, else the card
that has the focus or the selected one, else the thread shown, else the
topic whose page shows, where the host can write it (`rename`,
`features/lenses/topic-page.js`).

## Vault panel <a id="vault-panel"></a>

The vault panel lists the topics and the sources (`renderSidebar`,
`features/sidebar.js`). A topic's row opens its page (`openTopic`,
`#topics-lens`), and the filter stays. A source's shows its
entries (`showSource`, `features/sources.js`): the filter's source is that one
alone, and the lens the one they live in: Bank for a bank account's, the
Calendar for a calendar's, the Dashboard for a task list's, People for an
account's contacts, Documents for any other's. The filter bar picks
several of both (`#filter-bar`). The counts per topic and source are derived on the
page, once per frame (`panel.md#host-pushes`), and follow no filter:
each the vault's entries of its topic or source, as the lenses count them; the files are counted on
the Vault page alone.



- **Import**: under New, a menu of what brings files in without a folder
  watch (`import.md#files`).

- **Go to**: under Import, places, entries, commands and keys by name
  (`ui.md#go-to`).

- **Marked** (`aria-current`) are the topic whose page shows, and the
  sources picked.
- **A pill's menu**: hovered or focused, a topic's or a source's pill
  shows ⋯ in its count's place (`.nav-item__more`), and a right-click on
  it, the Menu key or Shift+F10 opens the same menu at its point. A
  topic's starts with Filter by this, checked while it alone is the filter's
  topic, and then takes it out; from Topics and the Assistant, which aren't
  filtered, it shows Documents. New here ▸ (New's
  types, made in that topic), Star, its end (Done…, Sold…) and Delete
  follow (`features/topics.js`, `panel.md#topics`). A source's first entry
  gets something new from it: a folder watch's Import
  scans… or Import PDFs…, a bank account's Import new statements (dim
  until its folder is chosen), then Settings…, its pane under Sources;
  Email's Fetch email…, a calendar's or a task list's Sync now, Contacts'
  Import contacts…, then Auto-sync, a check,
  and Settings…, the account's pane under Sources, which has Fetch
  email… and each calendar's and task list's Sync now beside their Auto-sync, as a watch's
  pane has its Import. A refused auto-sync
  is said in the status bar. Files has none and keeps its count. A topic's pen stands right
  after its name, shown with ⋯, and renames it in place; so does a
  watch's (`set_watch`, empty its folder's name) and a bank account's, its
  account's title (`edit_entities`, never empty). An email's and a
  calendar's names are Google's and have none.
- **Topics**: the "+" at the heading, always shown, opens New topic's menu
  and doesn't fold the section; a topic's pill shows its kind's icon after the
  star; starred topics come first; archived topics are
  folded under an "Archived" row at the end, each with its page too
  (`topicsInOrder`). Creating and editing topics, and dropping rows on
  them, is `panel.md#topics`.
- **Sources**: "Files" (what
  Import brought in without a watch, `import.md#files`); each enabled
  folder watch under its name, a statements watch under its account's
  (its account's statements, whichever watch imported them), with its
  import in its menu (`import.md#folder-watches`); per
  connected Google account an Email source (unless its access is off), a
  Contacts source (with contacts access, the contacts linked to the
  account), one source per checked calendar and per checked task list. A source
  counts and filters the entities that came through it (`sourceKeyOf`),
  until its row goes (`features/sources.js`);
  its menu syncs it: a calendar or a task list right away (`calendar.md`,
  `tasks.md`), Email
  opens Fetch email (`email.md`), Contacts Import contacts
  (`#contacts-import`). While auto-sync
  is on, "auto" follows its name (`.nav-item__auto`); after it, Contacts
  shows how many of Google's contacts wait to be reviewed, hidden at none
  (`model/contacts-sync.js`, `accounts.md#contacts-sync`). The last row, "+
  Source", sets up another place things come from, a menu
  (`addSourceItems`): Email and calendar…, Scans and photos…, PDFs… and Bank
  statements…. Each opens Sources (`#sources`) with a new one's pane:
  Google's sign-in, a watch of that kind, a bank account. Nothing is made
  until it is finished there, and an entry's source stays the one it came in by.
- **Workspace**: Settings (`ui.md#settings`), Vault, Trash.
- **Help**: at the foot, under what scrolls, a menu: Getting
  started (`ui.md#dashboard`), Lessons (`#lessons`), the keyboard shortcuts (`ui.md#go-to`),
  Settings (`ui.md#settings`) and About (`ui.md#about`).

## Filter bar <a id="filter-bar"></a>

The line above every lens (`features/filter-bar.js`) holds the filter, one for
all of them (`filter`, `model/state.js`): what shows is in any of its topics,
from any of its sources, is of any of its types, dated in its dates, names
any of its people, carries all of its labels, has all that is asked for,
holds all of its words, and is, names, carries and has none of what is left out.
Filtering is on the page, where all metadata arrives with the indexing
(`matchesFilter`, `model/filter.js`); only the words are found by the host
(`#words`).

- **In the line**, from the left: the words box; a chip per criterion, "and"
  between them; "+"; Clear filters, from two criteria on, which ends them all;
  at the end what is the lens's own (its count, Cards, New contact).
- **The topics** picked are one chip, "or" between their names, and so are
  the sources, the types and the people; each label, and each thing an entry
  has, is a chip of its own. Every name has a
  × that takes it out. No topic, what is in no topic of the vault (`NO_TOPIC`),
  is one of the topics, and can stand beside
  others.
- **Left out** is what a click on its name turns to "not House", a chip of its own, and
  a second click picks it again: topics, sources, labels, types, people and With… (`turn`),
  not the dates or the words. In the filter they are lists beside those picked (`not_topics`…,
  `notKey`). No topic turns to "Any topic", "With a file" to "Without a file". A lens
  follows both lists of a kind or neither; what is picked anywhere is no longer left
  out (`selectFilter`).
- **The dates** (`filter.dates`, `model/dates.js`) are one range of days,
  either end open: "June 2026", "2026", "since Jun 1, 2026", "until …", else
  its first and last day. What counts is the date a lens lists an entry by: an
  event's start, a transaction's own day; an entry without a date drops out.
  The tracks of the Timeline and the Bank lens mark and set the same range
  (`ui.md#timeline`).
- **The types** (`model/types.js`) are ten by an entity's kind: Documents (a
  `document` but a note, a `message`), Email, Notes (the type `note`),
  Conversations, Bank (bank accounts, statements and recurring payments),
  Lists, Records, Contacts, Tasks (with task lists) and Events (with
  calendars); the documents' own types the vault uses, which a mail may have
  too (Bill, Contract…); and the tasks by state (Open tasks, all that aren't
  done, Overdue tasks, and one per status).
- **The people** are contacts, in any role: whoever a mail, a document, a task,
  an event or a payment names, as the People lens counts them (`namedIn`,
  `model/named.js`), and the contact's own entry. A contact deleted or merged
  leaves the filter, as a deleted topic does.
- **With…** (`model/has.js`) is what an entry has: a file, attachments (an
  email's), links to or from anything, a payment's too.
- **"+"** (`#filter-add-btn`) lists the kinds, each opening its list beside it:
  Topics (with No topic), Sources (with Created Here: what was made in the
  app, but an event in a Google calendar, which is under that calendar at once),
  Labels (those in use), Dates (this and last
  month, this and last year; From… and Until… ask for a day and keep the other
  end), Types, then People, Documents (their own types) and Tasks (their
  states), then With…. What is picked or left out is checked; a click takes an entry in, or out again, dates in place
  of those picked. Typing finds the entries
  of all lists, each under its list's name. An entry's count is what would
  show: a topic's, a source's, dates', a type's or a person's alone in place of
  those picked, a label's or With…'s besides them, dim without any.
  Ctrl+Shift+F opens it, or that of "3 filters".
- **What a lens follows** is listed in `model/filter.js` (`lensFollows`):
  the Topics lens the topics, the Assistant nothing, Documents and the Timeline
  everything; Bank all but the types and With…; the Dashboard and the Calendar
  the words, topics, sources, labels and people; People the same but the people.
  The rest stays in the bar for the next lens, faint, "Not used here"; its ×
  works, "+" doesn't offer it, and the box takes no typing.
- **On a short line** the box shrinks first; then the chips, "+" and Clear
  filters collapse into "3 filters" (`#filter-folded-btn`), whose menu is that
  of "+" with what is picked first, followed or not, and Clear filters at its end,
  and whose × takes out all it stands for, the words staying;
  then the box's key and the lens's count go (`fit`).
- **What needs one topic**, where something new is filed
  (`panel.md#new-entries`) or what a new conversation is about, takes the one
  whose page shows, else the one picked while it is exactly one (`topicHere`).

### Filter by words <a id="words"></a>

`features/words.js`: the box at the left of the filter bar, "Filter by
words", is a filter like a topic or a source, which every lens with entries
follows.
It filters, it doesn't search: what holds every word stays in the lens,
in its own groups and order; the rest drops out. Documents lists the hits
of the types it leaves out at its rows' end (`ui.md#documents`).

- **The words**: every one, in any order and case, also inside a longer
  word, in the title, a label or the text; the host finds them (`search`,
  `vault.md#search`). The box asks at most every 120 ms with the words as
  they are then, a newer question superseding the one before (the channel
  `search`); until the answer comes, the lenses keep the last one
  (`filter.words`). It asks again while the entities change, and when an
  editor saves a body (`saved_rev`), so an edit's new words count.
- **The box** is marked while it filters, with a × that empties it; Esc
  empties it, a second Esc leaves it; Ctrl+F goes to it in a lens that follows it, unless an editor
  or a field has the focus; an open page or the panel at full width gives way.
- **The rows** mark the words (`<mark>`, `ui/marks.js`); a row whose title
  lacks some says where they are: the line of the text or the label
  (`ui.md#documents`, `ui.md#timeline`).

- **The panel** marks them in its cards, and its find strip steps through
  them (`panel.md#find`).
- A vault switch empties the box; showing an entity in Documents
  (`showInDocuments`) does too if it doesn't hold the words.

## Lenses <a id="lenses"></a>

The main view's tabs are Dashboard, Assistant, Topics, Documents, Timeline,
Calendar, Bank and People; each lens registers itself (`registerLens`,
`features/lenses/registry.js`), a tab selects it (`selectLens`), and the visible lens is rendered again if
it is stale. The lens shown last comes back on the next start
(`restoreLens`, the `lens` preference); one that no longer exists leaves
the Dashboard. There is no task kanban of its own: the Dashboard's Tasks
card is one.

### Dashboard <a id="dashboard"></a>

`features/dashboard/`: cards over the data the page has, each following
the filter (`matchesFilter`), in a grid of six columns that
stacks as the lens narrows (container queries): paper lifted off the
shaded canvas, their days and tasks on card. A row, an event or a task
selects its entity (`selectDocument`), by click or Enter, and the
selected one is marked, every occurrence of a recurring event (`markSelection`).

- **Getting started** (full width, `features/dashboard/setup.js`): the
  vault's setup in four steps, each done when the page says so, none
  ticked by hand; the head counts them ("1 of 4 set up"). Make a vault
  (its folder); Say who you are, a name and Save, made a contact and the
  vault's `me` (`makeMe`, as Settings' New contact does); Put something
  in, done once the vault holds anything but contacts and bank accounts,
  Add source… with + Source's entries (`addSourceItems`); Choose who
  reads scans and answers questions, "when you want it", done once
  conversations have a model that works, its button the fix `aiFix` offers
  (`assistant.md#conversations`), a model picked there the one
  conversations use. While the vault holds
  nothing but contacts and bank accounts, a line under the steps says it
  won't stay so: "This looks pretty empty now. But no worries, after
  enough time has passed, this will look messier than you can imagine."
  Once all are done, the card closes itself, as its × does, once a run:
  the Cards menu has it unchecked, and checking it, Show all cards or
  Getting started (Help, Go to) shows it again, to stay.
- **Week** (full width): seven days from today, or the calendar week from
  Monday (the `week_start` preference, from the card's gear), with
  previous, next and Today; each day its open tasks due ("due") and its
  events with their time (`eventsBetween`, recurring events expanded); past days,
  today and weekends marked.
- **Tasks** (four of six columns): the entities with a task block, in the
  columns of `TASK_STATUSES` (To do, In progress, Waiting, Done; an
  unknown status under To do). The open ones by due date, an "Overdue"
  chip once it has passed, the topics named while none is selected;
  Done the last done first ("Done 11/10", `task.done`; one without a done
  date after them, the newest first), three of them, the rest behind "N
  more". The head counts the open and the overdue ones. A task the host
  can write drags to another column, which sets its status
  (`edit_entities`, as the card's Status buttons do,
  `panel.md#field-edits`): the card dims while dragged, the column it
  would go to is marked, and its own column takes no drop. The drag
  carries the task as a type only the columns take, and as text too, so
  a topic pill in the vault panel takes it like an entity's row in
  the Documents lens. Without any task, To do says how one is made ("A
  task is made with New, or from a document's card.").
- **Upcoming**: the next six events and open tasks due after the Week's
  seven days (from today while the Week card is closed), within a year.
- **Payments**: what the recurring payments of the bank accounts in the
  filter (`vault.md#recurring`; under a topic or a person, those in it) are due to
  pay or bring: the running ones' missed occurrences first, tagged
  Overdue, then those expected to the horizon (`#bank`), soonest first,
  muted as a pending transaction, five in all; then the four newest transactions,
  transfers between the accounts left out, money in bold. The head counts
  the overdue and the due ones ("2 overdue · 3 due to 31 Dec"). A payment
  due selects its recurring payment; a transaction selects itself (`selectTransaction`), only
  its row marked.
- **Recent**: the six newest dated entities that aren't events,
  tasks, calendars, task lists or conversations with an AI.
- **Recent conversations**: the four newest conversations with an AI, with their
  topics; + New conversation in the head starts one about the one topic picked, in
  the panel (`panel.md#the-chat-view`), else one about nothing, in the Assistant
  lens (`#assistant-lens`; `newConversation`, `features/panel/chat-view.js`).

The cards (`features/dashboard/cards.js`) are drawn by the lens
(`features/dashboard/dashboard.js`), again when what they show changes,
the day too (`everyNewDay`). A
card's head drags it before or after another (its own drag type, which
nothing else takes); its × closes it. The filter bar shows the date and
the Cards menu: each card, checked while shown, and Reset layout; the
button counts the closed cards. With every card closed, the lens says so
and offers Show all cards. An empty card says what fills it ("Nothing
yet. What you add or change shows here."). The order and the closed cards are
preferences (`dashboard_cards`, `dashboard_closed`); an id they don't
know is dropped, a card they don't name joins at the end.

### Assistant <a id="assistant-lens"></a>

`features/lenses/assistant.js`: a chat with the assistant about nothing in
particular, over the whole vault, with all a card's chat has
(`assistant.md#conversations`), as a column in the middle of the lens.

- **Its conversations** are those linked to nothing (`isLensChat`,
  `model/entities.js`): the switcher lists them, and a new one is linked to
  nothing too (`vault.md#conversation`). The newest shows at first, once the
  vault is read, unless a question was begun meanwhile. One about a topic is in
  the panel, from the topic's Ask or its page (`panel.md#topics`); one about an
  entity or a thread opens beside its card.
- **No filter** applies, the topic neither, and the chips of the others are
  hidden.
- **Selected in the lens**, through Go to or a link, one of its conversations
  opens there, its own card in the panel, to rename or delete it. In any other
  lens it opens in the panel, and the lens stays (`panel.md#the-chat-view`). A
  conversation picked in the switcher takes the place of the one whose
  card the panel shows (`switched`). Linked to a topic or an entry, it leaves
  the lens, which shows its newest.
- **A source** in a reply opens as its card in the panel, the reply
  beside it; that card's Ask opens the card's own chat.
- Shown, the lens is at the chat's end, the focus in its input.

### Topics <a id="topics-lens"></a>

`features/lenses/topics.js`: the topics as tiles, or the page of one of them
(`shown_topic`). Of the filter the tiles follow only the topics, a page nothing:
every chip is faint above it.

- **The tiles**, of the topics picked in the filter bar or of all, without those left out, are in groups
  (`topicGroups`, `model/topics.js`), each in the vault panel's order:
  **Projects**, with the trips; of the homes, cars, pets and things **Ours**,
  without an owner or with one who is the user or of the household, and
  **Others'**; and **Done and gone**, every archived topic, folded at first.
- **A tile** has the kind's icon, the name, the kind, what comes next with its
  day and how much is missing (`panel.md#blueprint`); a trip whose days are
  open, with nothing next, what its sketch says (`tripLine`); an archived topic
  how and when it ended. A click opens the topic's page, and no card.
- **A topic's page** (`features/lenses/topic-page.js`) opens by its tile, its
  row in the vault panel, a link or Go to (`openTopic`); the filter stays. All
  Topics, at its top, and the Topics tab lead back to the tiles, and Back to
  what was shown before (`#back-and-forward`). Another lens leaves it open:
  Topics shows it again, until the app closes or the topic is deleted. What is
  on it is `panel.md#topic-page`. An item picked on it opens its card in the
  panel, and the page stays.
- Without a topic in the vault, the lens offers New topic.

### Documents <a id="documents"></a>

`features/lenses/documents.js`: the entities in
the filter as rows, in columns Name (the fold, the type
icon, the title) and Date, with a multi-key sort (`onSortClick`, kept in
`sort_state`; `kind` is its last tiebreak, no column sorts by it). A
title is tagged read-only for a file not imported yet (`vault.md#files`),
for an entity whose file can't be written and
for an event of a calendar, or a task of a list, read-only in Google
(`calendar.md#two-way-sync`, `tasks.md#two-way`),
its tooltip saying which (`readOnlyTag`, `features/lenses/read-only.js`);
so is the Timeline's.

- **Groups**: without a topic picked, a group row per topic in the vault
  panel's order (`topicsInOrder`), with several one per topic picked: its fold, name, count of entities
  and, on hover, Filter by this, its topic alone. An entity
  shows under each of its topics; empty groups aren't shown; a group
  row stays under the head while its rows scroll (the groups sit in
  `.docs__topics`). After the last topic, a gap and a rule, then the
  entities in no topic of the vault, without a group row. With a
  topic or No topic alone picked, the list is flat.
- **Threads**: within a group, a thread's members fold under the
  thread's row: its title, "5 of 6 · 14/08 – 23/09" (its members shown
  here of all of them, their days; "2 · …" when all are here), dated and
  sorted by its newest member here. A member in several threads shows
  under each. Unfolded, the members sort like the rows.
- **Folds**: a topic's group folded or open is kept across restarts in
  the preferences (`doc_folded`), not in the vault (`vault.md#principles`);
  before the first fold, the archived topics are folded. A reveal
  (below) opens a folded group for the session only. Threads fold while
  the app runs: folded at first, a thread unfolded shows unfolded in every
  group.
- **The words**: while the filter's words filter (`ui.md#words`),
  the titles mark them, and an entity's row whose title lacks some shows
  where they are after the title (`.docs__hit`): the line of its text, or
  the label marked "Label". The hits of the types left out stand at
  the rows' end, each in no group or thread, under a head of their own
  ("In hidden types: 2 bank items and 1 event", `.docs__found`) in place of
  the line of what is left out.
- **Files**: signs right after the title, before the read-only tag, say
  what files a row has (`showFiles`, `features/lenses/files.js`, shared with
  the Timeline); a long title is cut before them. They are the
  paper clip for an email's attachments (`attachmentsOf`, `model/links.js`), its
  tooltip their number, and the symbol of a document's original
  (`vault.md#document`: a PDF's, an image's, else a plain document's,
  `fileIcon`), its tooltip the file's name and size; both, the clip first,
  for an entry with both. A thread's row has the clip for
  the attachments of its members shown here. They are only signs: a click
  selects the row, and the file opens from the card.
- **Selecting**: a row is selected by a click, an entity's in the thread
  it shows under (`selectDocument(id, thread)`), a thread's row selects
  the thread (`selectById`). The selected entity's rows are marked
  (`markSelection`), and the rows of the thread the panel shows. A
  conversation with an AI selected opens in the assistant, beside what
  it is about (`assistant.md#conversations`), or in the panel
  (`panel.md#the-chat-view`).
- **What it leaves out** (`LEFT_OUT`): events and bank items, which have
  lenses of their own, while no type is picked in the filter. The filter bar
  counts them ("62 entries · 34 hidden"), and the rows end with a line that
  names them, with Show; once shown, it offers Hide (the `doc_all`
  preference). With a type picked, just that type shows.
- **Dragging**: an entity's row drags (with a drag preview chip) onto a
  topic pill, a standalone card or the thread panel
  (`panel.md#structural-edits`), or onto a topic's or a thread's row
  here, which it joins (`joinTopic`, `joinThread`; the row
  highlighted while it is over it). The lens takes a card dragged out of
  a thread: on such a row it joins as well, anywhere else it leaves its
  thread. Thread and group rows don't drag.
- **Keyed rows** (by group, thread and entity) stay built while filtered
  out or folded, so an indexing only adds rows.
- **Shown on request** (`showInDocuments`, the `documents.show` action;
  the selection restored on start, `revealInDocuments`): the group and
  thread holding the entity's first row unfold and it is scrolled to the
  middle.
- **What was made** with New or restored from Trash is shown where it
  lives (`documents.show_made`): in the Timeline while that is the lens
  and it has a date, scrolled to (`revealInTimeline`); an event with a day
  on that day in the Calendar, as is a task due on a day while the Calendar
  is the lens; anything else here as on request. A restore makes it ready
  under the Trash page, which stays for the next.

### Timeline <a id="timeline"></a>

`features/lenses/timeline.js`:
the entities in the filter with a date, each once on its
day — a recurring event on its first start, a task on its own date — but calendars
and task lists (dated when they were connected) and cancelled events.

- **The scrubber** (`scrubber`, `features/lenses/scrub.js`, shared with
  the Bank lens): "Time · 12 entries" (the feed's), a bar per week from
  Monday over last year and this one, on to the latest entry's week past
  it (a trip next summer), as high as its entries
  against the busiest week's; the weeks to come lighter, a dashed line at
  today, the years under it. It shows the entries of every day and marks the
  weeks with a day in the filter's dates (`#filter-bar`), which the feed keeps
  to. A drag across it makes the weeks it passes the filter's dates, a click
  one week, a click on a trip's stop its weeks (`showWeeks`,
  `panel.md#route`). Today scrolls the feed to today, and takes dates without
  it out of the filter. Older and later entries are in the feed, not on the
  scrubber.
- **The feed**: newest first, a heading per month, a block per day with
  its number and weekday beside its entries (the date stays while they
  scroll), the latest first; the days to come dimmed, "Today · Tuesday 13
  October" between them and the past, while today is in the filter's dates. Once a
  vault is open, the feed starts at that line; at midnight, today moves
  on.
- **A row**: its type's icon (a trip's event by what part it is), its
  title, what its kind tells (`summaryOf`) — an event's place, times and
  rule, a trip's event planned, a journey's times each in its place's time
  ("6:05 PM Springfield → 9:20 AM Frankfurt, next day") and its booking,
  a stay's place and nights, an activity's place and time (`tripSummary`,
  `model/trip.js`), an email's sender, type and
  time, a task's status and due day, a conversation's model and messages, a
  list's items, a contact's phone or email, a bank account's bank and
  number, statements' transactions, a document's author or sender and type
  — then its topics while no topic is selected (`topicNames`), its
  labels at the right. Right after the title stand the signs of its files
  (`ui.md#documents`). While the words filter (`ui.md#words`), the title
  and the labels mark them, and a row whose title lacks some shows where
  they are instead of what its kind tells (`.tl__hit`). A click or Enter
  selects it, the selected one
  marked (`markSelection`). A planned event (tentative) is dashed
  (`.tl__row--planned`). While a trip is the filter, its nights and journeys
  missing are rows of their own on their days, dashed in danger
  (`.tl__row--gap`: "No stay in Berlin", "the night of 07/17"), each with
  Add, the menu that fills it (`fillGap`, `panel.md#route-gaps`). A row
  drags as a Documents row does; the lens
  takes a card dragged out of a thread, which leaves it
  (`takeMemberDrops`, `panel.md#structural-edits`).
- **Kept parts**: rows by entity, day blocks by day, month headings by
  month, so an indexing only adds.

### Calendar <a id="calendar"></a>

`features/lenses/calendar.js`: a month grid with previous, next and
today; recurring events
expanded on the page from their RRULE and EXDATE lines, with Google's
exceptions (`occurrencesOf`, matched by the occurrence's day), a timed
one on the wall clock of its zone (`tz`, `scheduleStarts`), so its
10:00 in Berlin stays 10:00 there across a change of daylight saving time
in either place; cancelled events hidden.

- Open tasks with a due date show on their due day, tagged "Due"; once that
  day has passed and a task is still open, its tag reads "Overdue",
  filled, and today's cell counts the overdue tasks (a click on the count
  shows them). Done tasks aren't shown.
- A click on an event, a task or a day selects the day, which the side
  panel shows (`panel.md#the-day-view`). At midnight, today moves on.
- An event whose rule Avelor can't read shows once, on its first day. Its
  chip has a warning sign after the title, also on the Dashboard's Week
  card, and its tooltip and its card say that no further events are shown.
- The selected entity's chips are marked, every occurrence of a recurring event
  (`markSelection`, `features/selection.js`, as on the Dashboard's Week
  card). A planned event (tentative) is hatched (`.cal__event--planned`); a
  trip's event has its own icon (`docIcon`).

### Bank <a id="bank"></a>

`features/lenses/bank.js`: the transactions of the bank accounts
(`vault.md`, Bank Account and Statement), as statements watches bring
them (`import.md#statements`). The scope is the filter on
the statements (`matchesFilter`); with nothing but dates narrowing it, every bank
account shows, one without statements too, else the accounts of the
statements in it and the account of a statements watch picked as the
source. Under a topic, or No topic, a transaction is in it through its
link, else its recurring payment (`linkTopics`, `model/bank.js`;
`vault.md#statement`); under a person, one that names them (`#people`); what is
left out of both, likewise. The statements are filtered without either.

- **The accounts** as tiles: type and bank, name and balance, number, what
  is pending and how far the statements go ("statement to 13 Nov"); while
  the account's recurring payments are expected to pay or bring anything
  (`panel.md#a-recurring-card`, `expectedIn`), under the balance the balance
  on the horizon, with what is pending and expected by then ("$33,631.39
  on 31 Dec", `balanceOn`). The horizon is the end of the month after the
  one holding the later of today and the day after the newest statement
  (`horizonOf`, `model/bank.js`). A click makes the account's watch's
  source the filter, a second click shows every source again; an account
  without a watch shows its card. The account of a watch that is on has
  Import in its corner, which brings its new statements in at once, as in
  the sidebar (`importWatch`); greyed, its tooltip says why it can't start
  (`importWaits`). Their count ends the strip, with a "+"
  that opens Sources with a new bank account's pane, as the empty lens's
  Add a bank account does; with several accounts, their total under it,
  with what is pending and on the horizon, while they share a currency.
  A redraw gives the focus back to the button that had it (`showParts`).
- **Under a topic** or a person, or several, or with one left out, their sums take the accounts' place: In and
  Out (with what is pending, else their count), Net (with what is
  pending), transfers in none of them; Expected, what the running
  recurring payments in the filter (`recurringPaymentMatches`) pay or bring a month,
  with the in and the out while there are both, and their count; and the
  accounts and months they
  come from, in the filter's dates. The transactions show no balance, which belongs to
  an account; the note under them says how a transaction is in a topic.
- **The cut**, for the session: In, Out and Transfers (between the
  vault's accounts, `pairOf`, `model/bank.js`, in neither In nor Out), a
  toggle each with its count in the filter's dates; then All, Linked and Not
  linked, counted within them, a transfer linked by its other half; then
  the view, Transactions or Recurring with the count of the running recurring payments.
- **Recurring**, the view of the fixed costs (`features/lenses/recurring.js`):
  the recurring payments (`vault.md#recurring`) of the accounts in the
  scope, under a topic or a person those in it (by their own topics, and who
  they name). In and Out
  count the running recurring payments, and hide the income or the fixed costs;
  Transfers, the link and the cash flow step aside, and the head counts
  the recurring payments, the ended ones and the accounts. Under the cut: Income, Fixed
  costs and Left, each a month's with a year's and how many recurring payments, and
  how many occurrences were missed or off as far as the statements go
  ("To 13 Nov", `occurrences`). Then the recurring payments by category, income first,
  then the costs, the largest a month first, each category's row with its
  sums a month and a year; a recurring payment's row has its icon and title, its
  missed and off occurrences counted (tags whose tooltip names the days),
  its party, its schedule in words (`scheduleText`, and "from" a day still
  ahead), its amount each time (as of today), a month's and a year's
  (`perYear`); where the lens is narrow, the schedule goes first, never the
  name. The ended recurring payments follow apart, in no sum. A row's click or
  Enter selects the recurring payment, its card in the panel
  (`panel.md#a-recurring-card`); its row is marked. A note, below them
  or in their place, says to make one from a transaction's card.
- **The cash flow**, the Timeline's scrubber (`scrubber`,
  `features/lenses/scrub.js`): "Cash flow · 15 weeks", a pair of bars per
  week from the first transaction's week to the later of today's and the last
  transaction's, and while payments are expected on to the horizon's, at most
  two years (older transactions are in the list, not on it); money in above
  the line, out below, each as high as the square root of its sum against
  the largest week's, so one large transaction doesn't flatten the paydays.
  The bars count the posted transactions of the cut but transfers; beyond
  them, faint, the pending ones and the payments expected (under a
  topic, its recurring payments'; In and Out cut them, the link doesn't), each named
  in the week's tooltip. The months are under it, the years over a year
  of weeks. It shows every day's and marks the weeks with a day in the filter's
  dates, which a drag, a click and Today set as on the Timeline's:
  the transactions, the cut's counts, the head's count and a topic's sums
  keep to the dates ("No transactions on these dates." while none is, "…, but 2
  payments expected." while payments are; with transactions, the note under
  them counts the payments expected), the accounts' tiles and Recurring don't.
  At midnight, today moves on.
- **The transactions** by month, newest first, a pending one before the posted
  ones of its day: the day; who paid or was paid (the sender of money in,
  the receiver of money out, else the title; a transfer after its other
  half's account, "To House fund", `transactionName`, its icon the swap
  arrows, `TRANSFER_ICON`; a transaction of a recurring payment, the recurring payment's
  icon), "Pending", then the
  memo (else the title, else the type in words; a transfer's:
  Transfer), after the account's name while the scope holds several; what
  it is linked to, a chip each that selects it (a transfer: ⇄ and the other
  account, selecting the other half, `pairChip`; without a link, its
  recurring payment); the amount, signed (a
  transfer's not marked as money in); and the account's balance after it
  (`ledger`, `model/bank.js`), which goes first where the lens is narrow. A
  month's head counts its transactions, the
  transfers and the pending ones, sums the posted ones and gives the
  accounts' balance at its end. Under the transactions, the day the first
  statements start and each account's balance then; while transfers show,
  that they count in neither In nor Out.
- **Balances** are walked back from the newest statement's balance, else
  the account's; a statement with a balance of its own sets it again at
  its last transaction. A pending transaction has none and counts in no sum.
- A transaction's click or Enter selects it (`selectTransaction`): its card in the
  panel (`panel.md#transaction-card`), where it is linked; its row is
  marked.
- **Empty**: without a bank account, the lens says where transactions come from
  and offers Add a bank account, Sources with a new bank
  account's pane (`addBankAccount`, `features/workspace/folders.js`).

### People <a id="people"></a>

`features/lenses/people.js`: the contacts (`vault.md#contact`) by circle,
closest first (`model/people.js`). The scope is the filter
as a contact takes it (`contactInScope`): under a topic, the contacts
without a topic and those in it; under No topic, those without one;
a contact without labels always, one with labels by the labels; the source and the words as for any entity. With nothing
narrowing it, every contact shows.

- **A contact's entries** (`entriesOfContacts`) are the scope's entries
  that name it (`model/named.js`): by `@id`, by an address it holds, by an IBAN it holds, by
  a link (`linked-to`), or by a name equal to its title, trimmed and case
  ignored. A person is named by a mail's From, To, Cc and Bcc, a
  message's sender and recipient, a document's author, a task's assignee,
  an event's guests, whose work a calendar is, a bank account's holder, a
  recurring payment's party, a chat's senders, who added an entity
  (`vault.md#sources`), and a transaction's sender, receiver and IBAN. In
  a mail the address decides: a name from another address isn't the
  contact's. An address, an IBAN or a title two contacts share names
  neither. An entry counts once; a transaction is one, in a topic
  through its links (`transactionMatches`), its statement isn't. A
  ContactRef finds its contact by the same rule (`contactOf`), a trip's
  traveler too, and a contact's card lists its entries by it
  (`panel.md#contact-parts`).
- **The head** counts the contacts shown, while the box filters of how
  many in the scope ("2 of 14 contacts"); New contact makes a person or
  an organization, picked from its menu (`panel.md#new-entries`); Import
  opens Import contacts (`#contacts-import`), with how many of
  Google's contacts wait to be reviewed, all accounts' together.
- **The bar**: a box that filters by name, what they are called, an
  email or a phone, every word typed in any order, case and accents aside
  (`contactFits`, `model/people.js`), emptied once the lens is left, and
  the order within a circle, for the session: Name, Recent (the newest
  entry first) or Most (the most entries first).
- **The household** as tiles: the face, the name ("me" after the user's,
  `#settings`) and the ID document that runs out first (`nextExpiry`,
  `panel.md#id-documents`), "Passport expires" and its day, marked once
  it runs out soon, red once it ran out.
- **Close, Known and Other** as rows under their circle's head, with its
  count and what it holds, the organizations after the persons under a
  head of their own: the face, the name, the first address, else the
  first phone (gone where the lens is narrow), the entries and the
  newest's date.
- A tile's or a row's click or Enter selects the contact, its card in
  the panel (`panel.md#contact-fields`); the selected one is marked.
- **Empty**: without a contact, a line, New contact and Import; with
  contacts but none in the scope or the box, a note.

#### Faces <a id="faces"></a>

`ui/face.js`: a contact's initials, the
first letters of its title's first and last words, on one of eight tints
picked by its id, so the tint stays when the name changes; a person's
round, an organization's square. A contact with a photo
(`vault.md#contact`) shows it over its initials once the host sent it
(`model/photos.js`, `contact_photos`): the faces of a moment ask
together, and a photo is kept until the host says it changed
(`contact_photo`) or the contact names another file, the old one shown
until the new one comes. The People lens, a contact's card head
(`panel.md#cards`), an organization's people, Import contacts and Merge
contacts show them.

In a contact's card head the face is a button
(`features/panel/contact-photo.js`): its menu has Choose a photo… (the
system's file picker, `contact_photo_choose`) and, with a photo, Remove
photo; an image dropped on it, or pasted while it has the focus, becomes
the photo (`contact_photo_set`). Each is a step, and the status bar says
it with Undo ("Changed the photo of Gus Pappas"). A contact that can't be
written shows its face only. On Linux a dropped image never reaches the
page, and a pasted one only from WebKitGTK 2.54.1 on
(`architecture.md#platforms`): there a photo is chosen.

#### Import contacts <a id="contacts-import"></a>

`features/import/contacts.js`, a page of the expanded vault area: a
Google account's contacts, read when it opens (`api.md#contacts`),
reviewed against the vault's (`model/contacts-import.js`), written on
Import. It shows what waits: Google's contacts whose version wasn't
reviewed and that have something for the vault (`accounts.md#contacts`),
and those deleted in Google.
Import in the People lens opens it for the one Google account with
contacts access, else offers a menu of them, else says to allow Contacts
for one, with Open Sources. Import contacts… under an account's Contacts
row and in its Contacts source's menu opens it too,
and so does Go to. Its read and its import set the number Contacts and
Import show.

- **Matching**, on exact keys only, in this order: the Google id an
  earlier import kept (`resource-name`, `vault.md#remote`); an email,
  trimmed, case ignored; a phone, its digits with a + for its country
  code (+ or 00), also in Google's E.164 form (`phoneKey`). A key two of
  the vault's contacts share finds neither. A same title alone is
  offered, not ticked. Google's contacts sharing an email or a phone are
  one row, the one imported before kept, the others' entries joined in.
- **Google's labels**: each label the new contacts shown carry, and No label,
  with how many and Close / Known / Other; a contact in two labels goes
  to the closer circle. They start at Known, else as the last import of
  the account left them (`accounts.md#google-file`).
- **Already in the vault**, each row ticked, with All and None: the
  vault's contact, its circle and what found it; what Google adds (an
  email, a phone, an address, what they are called, work, a birthday,
  its photo for a contact without one: + Photo);
  where it says otherwise (the name, the birthday, the work), Vault |
  Google, Vault pressed. One found by its name only is unticked.
- **New from Google**, each row ticked, with All and None: the face, the
  name, what they are called, else the work, else Google's note; the
  first email and phone, the labels, and Close / Known / Other, set by
  the labels until picked. A birthday without a year is said, not taken;
  Google's photo comes along, downloaded on Import (`contacts_import`).
- **Deleted in Google**, each row unticked, with All and None: the
  vault's contacts linked to the account whose contact Google deleted,
  with their circle and how to reach them. A ticked one goes to the
  trash; the others stay, without their link to Google. One a contact of
  Google's matches isn't one of them.
- Nothing waiting says "Nothing new in Google since the last import."
- **The filter**, above the parts while there are rows: the rows whose
  contact, Google's or the vault's, the words find, as People's box does;
  each part starts again at its first 20, and "No contact matches." when
  none does. A ticked row it hides stays ticked and is written; All and
  None take the rows it shows. Google's labels still list every label.
- **All · Ticked**, beside the filter: Ticked shows only the rows Import
  acts on that the words find, as they were when it was set (switched to,
  the words or the reviewed before changed, Refresh). A row unticked there
  stays in place, and Refresh beside the switch shows the ticked ones
  again, until that row is ticked again. With nothing ticked: "Nothing is
  ticked."
- **Show the N reviewed before**, after the parts: the rest, unticked, in
  Already in the vault and New from Google, those the same as the vault
  last; Hide the N reviewed before puts them away again, and a hidden row
  isn't written.
- **Left out**: the contacts without a name, and those twice in Google,
  joined into a row above.
- A part shows 20 rows, then Show N more.
- **The foot**: Import 25, merge 7, move 1 to the trash (Ctrl+Enter), or
  Mark as reviewed with nothing ticked while something waits, and that
  websites, messengers and relations stay in Google. Import writes the
  ticked rows as one step and closes the page; every contact of the read
  counts as reviewed, taken or not. The status bar says what was written
  ("Contacts from Google: 25 imported, 7 merged, 1 moved to the trash"),
  with Undo, and Show, which opens People, when contacts came in and
  another lens is shown.
- A failed read says why: without contacts access or a sign-in, with
  Open Accounts; else with Retry.

#### Merge contacts <a id="contacts-merge"></a>

`features/merge-contacts.js`, a page of the expanded vault area: another
contact merged into the one whose card is shown (`contacts_merge`,
`api.md#contacts`), which stays. Merge with… in the card's menu
(`panel.md#card-actions`) opens it, and so does Go to while a contact's
card is shown.

- **The pick**: the other contacts of its type that can be written, with
  a filter as People's box (`contactFits`); first those sharing an email or a
  phone with it, then those of its name (an offer), then the others, each
  part by name; 20, then Show N more. Enter in the filter picks the
  first.
- **The review** (`model/contacts-merge.js`, with Import contacts'
  comparison): the two faces and names, this one staying, the other going
  to the trash, and Pick another. What joins: the other's emails, phones
  and addresses this one lacks, the fields it lacks, its photo if this one
  has none, its topics, labels and ID documents, its text below this
  one's. Where both differ (the name, what they are called, the work, the
  role, the birthday, the IBAN, the circle, the photo, as the two faces):
  This | Other, This pressed. Then the line "Entries naming
  Gus P will show under Gus Pappas.": the other's id becomes an alias of
  this one (`vault.md#contact`), until Tidy up on the Vault page, or in
  Go to, has the entries name this one.
- **The foot**: Merge (Ctrl+Enter) writes it as one step and closes the
  page; the status bar says it, with Undo. A contact gone meanwhile:
  without the one that stays the page closes, without the other it asks
  again.

## Lessons <a id="lessons"></a>

Short lessons show how Avelor works, on the user's own papers: a card at the
bottom left of the main view (`features/lessons.js`), which opens by itself once and
after that by Lessons (Help, Go to), and is closed by its ×, Not now or Done; after a
restart it is closed. It
lies over the lens, whose end gets room, so its last rows can be scrolled clear
of it, and under the vault's pages and the panel at full width; a notice stays
in its place, behind the card.

- **It opens by itself** with the first papers that came into the user's own vault
  (`cameIn`, `model/entities.js`): a document, an email or a statement, whether
  imported, fetched, or there in a folder or vault that was opened. What is made in
  Avelor doesn't count, nor do contacts, calendars and events. It waits until the
  vault is read, and lies behind a vault's page that is open. Once shown there it
  doesn't open again (`lessons_seen`, `#preferences`), in no other vault either, nor
  for who has done a lesson. Closed before they are done, the status bar says where
  the lessons are.
- **The introduction**, four pages: the window as a whole, then the vault panel,
  the main view and the side panel each. It comes before the lessons, and before
  the puzzles in Alex's papers (`#puzzles`): once, wherever one is first
  (`intro_seen`, `#preferences`), and after that with Back on the first page of
  either, whose Next leads back there. What a page is about is framed in
  place and named by a pill: a number, what Avelor calls it, what it is for.
  The frames follow what they frame; what is scrolled out of the vault panel has
  none, and with the side panel closed its frame is around Open. Back goes to
  the page before.
- Then comes the lessons' first page, and a page per lesson: what it is about, its
  steps, what one sees once they are done. A dot per lesson goes to any of them, Skip and Next to
  the one after, and the last page says where the lessons are.
- **A step is done by doing it**: the page's state says so (`look`,
  `model/lessons.js`), never a press on the card. Steps are ticked in their
  order; one that is already true is ticked at once.
- **Show me** marks the place of the next step until it is done. It presses
  nothing. In a lens that doesn't follow what the step filters by, the place is
  the Documents tab first; what is folded away, a section of the vault panel
  or the filter bar's chips, is marked by what unfolds it.
- Find says how many papers are scans whose text nobody has read (`unread`), as only
  their titles are found; with a model that can read them (`email.md#on-request`) also
  that Read text on the card changes it.
- Which lessons are done is kept (`#preferences`). Lessons opens the first page
  while none is, then the first one left, and starts over once all are done.
- A vault that holds nothing but contacts and bank accounts has nothing to show
  them on: the card offers Import files… (`import.md#files`) and Alex's papers
  (`#the-sample`) instead. Without a vault there is no card.

| Lesson | Steps | Done when |
|---|---|---|
| Sources | pick a source with "+" in the filter bar; take it out with its × | the filter has a source; it has none, left out either |
| Topics | make a topic with + at Topics; in Documents, drag an entry onto it | there is a topic that isn't archived; an entry has joined a topic since |
| Lenses | click Timeline | the Timeline is shown |
| Find | type a word into Filter by words; clear it | the words have their answer; the box is empty |
| Write | pick Document or Task under New; give it a title | a new entry's card shows; it has a title of its own, or the next one made if it was left untouched |
| Import | pick scans with File… under Import | a file has come in since (the source Files) |

A lesson points only at what stays where it is, and takes a control's name from
the control's own text.

## Status bar <a id="status-bar"></a>

The status bar is a snackbar (`ui/statusbar.js`): it floats over the
bottom of the main view and slides in only while there is something to
tell (the `notice` event, a failed call), the newest message with a count
of the others.

- An error (a failed save, an email a fetch couldn't write) stays until
  dismissed with ×; a failed call says what failed, the command's name is
  the host's log's. So does an error of the page's own, an exception no
  code expected ("Something went wrong: …"), which the host logs too
  (`page_error`); each message once, 20 at most per load. One thrown by a
  store subscriber or an event's listener is shown this way, and the
  others are still called.
- A message about what an undo or a redo did, or what an auto-sync
  brought, goes on its own after 6 seconds, but not while the mouse is
  over it: "Undone: Renamed The Money Pit"; after an auto-sync wrote new
  email, "3 new emails · jan@gmail.com", or for a single email "New email:
  <title>", whose Show shows it where it lives
  (`documents.show_made`, `features/lenses/documents.js`): the email
  selected in the Documents lens, its thread unfolded and scrolled to, or in
  the Timeline while that is the lens, a
  filter that would hide it cleared and its type shown.
- What a job the user started wrote stays until dismissed, its summary
  after what it did: "Imported into Checking account · 1 statement · 28
  transactions", "Fetched from jan@gmail.com · 3 new", "Synced Family · 2
  new", "Imported from Shoebox · 4 documents" (the scans page's, which is
  no job; `informResult`). Its Show shows the one entry where it lives, or
  more as their source's row does (`sources.show`, `#vault-panel`). One that
  wrote nothing, "Imported into Checking account · No new statements",
  goes on its own; one that failed is an error, under the job's label.
- What acts at once and Ctrl+Z takes back goes on its own as an undo's
  message does, with Undo (`informUndoable`): a delete, "Deleted The
  Money Pit", an entry's or a topic's. Undo takes that step back alone (`undo` with its
  group, `saving.md#undo`): if another came after it, nothing is undone,
  and the bar says so; an entry deleted comes back selected, in the lens
  shown (`selectDocument`), the filter as it is. A link added or removed
  shows on the card and is no message. Import contacts' message has Show
  before Undo, which opens People.
- What needs a vault while none is open says so the same way, with New
  vault… and Open a vault… (`informActions`, `ui.md#the-welcome`).

A new message is read out by a screen reader: a live region beside the
bar holds the newest one's text, there while the bar is hidden too.

The vault's state and the running jobs are on the Vault page and in the
jobs panel, not in the status bar.

## Jobs panel <a id="jobs-panel"></a>

A card per job from the `job` event (`features/jobs.js`, `renderJob`): its label,
its progress, what it waits for (another call to a model on this PC, `architecture.md#model-calls`; Gmail's limit, `email.md#fetch-email`), a Stop button while it is `stoppable` (an email fetch, a calendar sync, the reading of scans or attachments, an email analysis; an indexing and a statements import can't be stopped), Pause or Resume beside it while it is `pausable` (those that ask a model), and its summary when it ends. A paused card says so, and why if the user didn't pause it (`architecture.md#jobs`); its bar is dimmed. A card is removed 1.5 s after its job is done, 8 s
when it has a summary, but for a job the user started, whose summary the
status bar tells (`answered`). How jobs run on the host: `architecture.md#jobs`.

## Keys and actions <a id="keys-and-actions"></a>

What a key, a menu, a button or Go to starts is a registered action
(`architecture.md#actions`). Go to lists the keys by where they work
(`ui.md#go-to`). The page keys, none of which acts behind an open dialog:

- **Ctrl+Shift+P** opens Go to (`ui.md#go-to`).
- **Ctrl+,** opens Settings (`ui.md#settings`).
- **Esc** closes an open menu, a submenu first, else the page in the
  expanded vault area
  (any of them), else leaves a new entity's card (`panel.md#new-entries`)
  with the focus outside a field and the editor; in an editor it leaves
  edit mode.
- **Ctrl+Enter** runs the open page's main action (Fetch, Import all,
  Create).
- **Alt+Left** and **Alt+Right** go back and forward
  (`#back-and-forward`), in a field and an editor too.
- **Ctrl+N** opens New's menu; without a vault it says it needs one
  (`ui.md#the-welcome`).
- **Ctrl+Z** undoes the last edit, **Ctrl+Y** or **Ctrl+Shift+Z** does it
  again, outside a field or an editor (`saving.md#undo`); in one, they undo
  and redo its typing (`features/undo.js`, as WebKitGTK binds no key to
  that).
- **Ctrl+F** goes to the words box in a lens that follows it, unless an
  editor or a field has the focus; in the box, Esc empties it, then leaves it (`ui.md#words`).
- **Ctrl+Shift+F** opens the menu of "+" in the filter bar (`#filter-bar`), from a field and an
  editor too, in a lens that follows more than the words.
- **F2** renames what has the focus or is selected (`#the-pen`).
- **F3** and **Shift+F3** step through the words marked in the panel
  (`panel.md#find`).
- **F6** and **Shift+F6** move between the areas: the top bar, the vault
  panel, the main view and the panel, onto what is current or selected
  there, else its first control.
- **Tab** and **Shift+Tab** go round: past the last control to the first,
  before the first to the last, as the web view would give the focus away
  (`features/layout.js`). The closed vault area, the closed panel and the
  panel's context column while it isn't open, all out of sight, are inert
  (`applyInert`). With nothing focused, as after a button that is
  disabled while it works, they go on from the control focused last.
- **Ctrl+1** to **Ctrl+8** show the lenses, in the tabs' order, closing
  the page in the expanded vault area.
- A key the editor already handled (Ctrl+I as italic) is left alone.

Every control is in the keyboard's reach (`architecture.md#css`): **Tab**
goes from one to the next, a row or a day included, and **Enter** or
**Space** presses it, as a click would. A control shown on hover shows
while its row has the focus too. In a menu **Up** and **Down** move the
highlight and **Enter** runs it, **Right** opens a submenu and **Left**
goes back; a focused grip moves with **Left** and **Right**. The lens tabs,
Settings' and the context column's are one stop for Tab each (`ui/tab-strip.js`):
**Left** and **Right** go from tab to tab, round at the ends, **Home** and
**End** to the first and the last. An arrow shows the context column's tab
at once; of the others it only moves the focus, and Enter or Space shows
the tab's page or lens, as the Assistant lens takes the focus once it is shown. A pill's
menu, a card's and a topic page's open by a right-click too, the **Menu** key and **Shift+F10**. In an editor Tab indents where it can, in a list, a quote, a
table or code, and goes on elsewhere (`editor.md#keys`); Esc leaves edit
mode, back on its pen. Left to the mouse: the Dashboard's cards reordered, a scan's pages in any
order (a first or last page still moves to the next document by its
button), a range of weeks dragged on a scrubber ("+" has From… and Until…), and
the editor's toolbar.

The host switches off the browser's accelerator keys so they reach the page
(`window/win32/webview.rs`).

**F11** enters and leaves fullscreen, as in a browser: the host takes it
before the page, and a held key's repeats are left out. Fullscreen isn't
kept: the next start opens the window as it was before. Go to has it too.

**Ctrl+Plus**, **Ctrl+Minus** and **Ctrl+0** zoom the page in, out and back
to 100%, in a browser's steps; so do Ctrl+wheel, a pinch and Go to. The host
takes the keys before the page: the browser's own went with its accelerator
keys. The zoom is kept (`config.yaml` `zoom`), in every vault: the next start
opens the page at it. A pinch magnifies the view and isn't kept.

## Back and forward <a id="back-and-forward"></a>

Back leads to what was shown before, Forward to where Back came from: the two
buttons at the start of the top bar, Alt+Left and Alt+Right, the mouse's back and
forward buttons, and Go to. The places are kept in `model/history.js`, at most
100, from the opening of a vault until the next one opens; none over a restart.

- **A place** is the lens, in Topics with the page it shows, or the Workspace page over it, each tab of Settings
  and About among them, with the panel's selection (`panel.md#panel-state`); on
  Sources and AI models also the source or the provider shown, in the Calendar
  the day. The filter and the panel's width aren't part of it and stay as they
  are.
- **A step** is every change to another place, whatever made it: a click, a
  link, an undo. What changes together, as a lens with an entity, is one.
  A page that is a task (an import, a merge) is none, and while one is open
  neither works. A new source's or provider's pane is none either: Back leads
  to what was shown before it. A conversation just begun takes the step of the
  new one it was begun in.
- **Going back**, then elsewhere, ends the way forward.
- **What is gone**, a removed account and a deleted topic's page too, is passed over, and is there again
  once it is restored; a merged contact leads to the one kept. What shows in
  place of an entity just deleted takes its step.
- A closed panel stays closed, except for an AI conversation about an entity or
  a thread, which opens beside it as ever (`assistant.md#conversations`).

WebView2 gives the page the mouse's two buttons; WebKitGTK doesn't tell which
one was pressed, so on Linux the window takes them (`window/linux/window.rs`) and
the page gets the `history` event.

A panel at full width covers the buttons; the keys and the mouse work there.

## Go to <a id="go-to"></a>

Ctrl+Shift+P, or the Go to item under New, opens a dialog over the app that
finds places, entries, commands and keys by name, and entries by the words in
their text (`features/palette.js`, the blocks of rows
`features/palette-found.js`). With nothing typed it lists what
was shown before, then the commands: the actions that have a group and apply now
(`architecture.md#actions`), under their groups: New, Edit (Rename, F2,
`#the-pen`; Duplicate, Read text and Analyse, `panel.md#card-actions`; Undo and Redo, `saving.md#undo`), Assistant, Get things in, Go to (the lenses, the Workspace pages, the tabs of Settings each, the next and the
previous area), Filter, Window, Vault, Settings (a row of the page each,
which it opens with the focus there) and Help. What the vault has brings its
own: an enabled folder watch its import, an account's Email its Fetch email,
a checked calendar or task list its sync.

- **Shown before** are the entries and threads shown since the vault opened,
  without the one selected now: at most five, the last one first, so Enter
  leads to it (`shownBefore`, `model/history.js`). A transaction counts as its
  statement. After a start there are none yet, and narrowed to the commands
  they aren't listed.
- **What is typed** is looked for in the names and in the other words one is
  found by, a command's or an entry's labels: every word, in any order, case
  and accents aside (`fit`, `core/match.js`). The words are marked, and a row
  found by another word says which ("rescan", Rebuild index). What has a name
  is collected as the dialog opens (`collect`), each name folded once, and
  again, with a new search, when the vault changes while it is open.
- **What is found** stands in blocks, the one with the best fit first, and
  of two alike in this order; within a block the best fit first, of entries
  alike the newest (`foundBlocks`):
  - **Go to**: the places: the lenses, the Workspace pages, the tabs of Settings each,
    each topic (an archived one after the
    others) and each source, with its entries counted. A
    topic shows its page, a source its entries, as a press on its
    row in the vault panel.
  - **Entries**: every entity but a calendar or a task list, and the threads. With a filter
    in the vault panel those in it come first, then, a step back and with
    their topic, those elsewhere. A row at the end shows more of them.
  - **Commands**: those that are no place.
  - **Keys**: those that are no command, at most two, by a word of theirs
    begun.
  - **In the text**, always last: the entries with a word in their text
    and the others in their title, their labels or their text, as the host
    finds them (`search`, `vault.md#search`): those in the filter first, then
    the newest. At most three that weren't found by name above, each with the
    line the word stands in; a row at the end narrows to the text for all of
    them, with their number. A
    thread has no text of its own, and accents count here.
- **The search** is asked at most every 120 ms, on a channel of its own beside
  the words box's, and not for a single letter. Until its answer comes the last one's rows
  stay, so the list doesn't jump, but Enter leaves them alone: they answer older
  words. That nothing is found is said only after it, and a search that
  failed says why in the list.
- **Enter** on an entry opens its card, as a press on a link to it does; the
  filter stays. **Ctrl+Enter** shows it in the Documents lens
  (`showInDocuments`), without the filter if that hides it. Found In the
  text, the card marks the words and scrolls to the first (`panel.md#find`).
- **Narrowed** to the commands, only those are listed, by their groups: by a
  press on Commands beside the box, by `>` typed first, or with **Tab** and
  **Shift+Tab**, which go round what it can be narrowed to. **Backspace** in
  the empty box is back at All, and **Ctrl+Shift+P** too, the box emptied.
- **Narrowed to the text**, by a press on In the text, `?` typed first or Tab,
  it lists every entry with a word in its text, also those found by name, each
  with its line, and their count: 30, and a row for more.
- **Narrowed to Keys**, by a press, Tab or its command Keyboard shortcuts,
  it lists the keys by where they work: anywhere, in the side panel, in a
  text being edited, in a menu or at a divider, in Go to itself
  (`KEY_GROUPS`, `features/keys.js`, with the commands'). One is found by
  what it does or by its keys, in the run's language or in English ("ctrl
  e"). Enter runs a command that applies now; of any other key the foot
  says where it works.
- **Its keys** stand at a command's end, each drawn as a key and named in
  the run's language (`shortcutKeys`, `core/actions.js`).
- **Up** and **Down** move the highlight, round the ends of the list, and
  **PageUp** and **PageDown** go over several rows; **Enter**, or a press
  on a row, acts on it, once the dialog is closed and the focus is
  back where it was. The foot says what Enter and Ctrl+Enter do. **Esc** or a
  press beside the dialog closes it.

## New <a id="new"></a>

The New item at the top and Ctrl+N open a menu of types
(`showNewMenu`, `features/new.js`): a document, task, event, person,
organization, list or record. The choice makes it at once in its type's
folder and opens its card in the side panel, the title being typed
(`panel.md#new-entries`).

## Sources <a id="sources"></a>

Where the vault's things come from: a tab of Settings, where + Source and a
source's Settings… lead (`features/workspace/sources-page.js`). Its list has the
Google accounts, the folder watches, the bank accounts with their statements,
then what adds each; beside it stands the pane of the one selected
(`accounts.md#account-panes`, `import.md#watch-panes`), a new one's asking for
what it needs first. The page opens with the one shown last, or the first;
without a source, its pane says what one is. Without a vault it offers to open
one. What it selects (`shown_source`) is shared with the panes' modules
(`source-shown.js`).
The ways here are the actions `sources.open`, with an account's or a watch's
id, and `sources.add`, with the kind.

## Settings <a id="settings"></a>

What is set up, on three tabs in the top bar
(`features/workspace/settings.js`): **General**, below; **Sources**
(`#sources`); **AI models** (`accounts.md#account-panes`). Settings in
Workspace and Ctrl+, open General; Go to lists each. Each tab is an op of the
vault area (`settings`, `sources`, `models`), so Back and Forward lead from one
to the other. The arrows go along the tabs, Enter shows one
(`ui.md#keys-and-actions`). Another vault opening leaves all three open.

**General** is how Avelor works for the user on this PC, not for the vault. Its
list names the page's parts with what they are set to now, a press goes to
the part, and what is set on other pages, a press goes there; it stays while
the parts scroll. A row is a setting's name over what it does, its controls
at the end. A change takes effect at once, and one that waits for the next
start says so in the row.

- **Look and language**, in every vault (`config.yaml`,
  `architecture.md#storage`):
  - **Language**: System, the language the system's take, or one of the
    catalogs', each by its own name (`localization.md#language`); beside it
    the form of address ("du" or "Sie"), where the language has both. From
    the next start.
  - **Theme**: System, Light or Dark, the page (`architecture.md#css`) and on
    Windows the title bar (`architecture.md#platforms`).
  - **Size**: the page's zoom, a step smaller or larger, as the keys do
    (`ui.md#keys-and-actions`), however it was changed; a press on the
    percentage goes back to 100%. The list names it unless it is 100%.
- **You in the vault**, in this vault, or none open and one to open:
  - **Who you are**: no one, or a contact of the vault; a name typed that no
    contact has makes one, of the household (`vault.md#contact`). `me` (`model/entities.js`, the host's `me.rs`)
    is kept in `config.yaml`, which is the system account's: contacts' ids,
    at most one per vault, as a vault has no id of its own. While the vault
    is read, this and the calendar below can't be picked: which of the ids
    are the vault's isn't known yet. What the user adds from then on names
    them (`vault.md#sources`), and the card shows it as Added by
    (`panel.md#cards`).
  - **New events go into**: none, or a calendar of the vault that isn't
    read-only, which a new event starts with unless its topic has a
    calendar of its own (`newEventCalendar`, `model/calendar.js`;
    `panel.md#new-entries`).
- **On this PC**: what Avelor keeps outside the vaults
  (`architecture.md#storage`), counted as the page opens: the settings, the
  sign-ins and keys of every vault, the index, the unfinished work
  (`architecture.md#journal`), the web view's files and the logs, each
  with its size, and the folder to show. **Remove Avelor's data**
  removes them: a first click says what goes and what stays, a second quits
  and does it; Esc takes the first back.

The page is a page of parts (`partsPage`, `ui/page.js`), as About is.

## About <a id="about"></a>

Which Avelor this is and what it comes with: the last row of Help
and a page of Go to (`features/workspace/about.js`), its list
beside its parts as Settings' is, from the host's `about` (`about.rs`),
asked once.

- **Avelor**: the version, Cargo's, the copyright and the license, its
  text on Show; Source code opens the repository, and the third-party
  licenses their file there (`development.md#notices`).
- **What leaves this PC**: Google's APIs, only for the accounts the user
  adds; the AI providers the user sets up, only what a conversation or an
  analysis sends them, and a local Ollama model nothing; nothing else, no
  telemetry, no crash reports, no update check, and the page loads nothing
  from the web (`architecture.md#threats`). The window's web view is the
  system's, under its settings.
- **Report a problem**: New issue opens one on GitHub, Report privately
  GitHub's form for a vulnerability; the log's folder, with Show in folder
  (`reveal_log`), to be looked through before it is attached.

Elsewhere, On this PC opens Settings, where the folders Avelor keeps are
shown and removed.

## Preferences <a id="preferences"></a>

The page keeps its preferences as one JSON object of strings
(`savePrefs`, `model/state.js` → `set_prefs`): `sidebar_width`,
`panel_width` and `context_width`; the lens shown last (`lens`); the
dashboard's layout (`dashboard_cards`, `dashboard_closed`, card ids
joined by commas) and the Week card's start (`week_start`: `today` or
`monday`); whether the Documents lens shows the types
it leaves out (`doc_all`: `yes` or `no`) and its folded
topics (`doc_folded`, topic ids joined by commas; topic ids are
unique across vaults, so one list serves every vault); the calendars new
events go into (`event_calendar`, calendar ids joined by commas, one per
vault at most); the selection
(`entity`, `thread`: ids, empty for none), saved once the vault's indexing
has ended and selected again after the next one (`restoreSelection`,
`features/selection.js`), if it is still in the vault and nothing else
was selected meanwhile; a vault switch clears it; the lessons done
(`lessons_done`, `#lessons`, their ids joined by commas), and that the
introduction and the lessons were shown (`intro_seen`, `lessons_seen`, `yes`); whether the
sample takes the user's own papers without asking (`sample_trying`, `yes`,
`#whose`), which of its puzzles are solved (`puzzles_done`, their ids joined by
commas) and that they opened once (`puzzles_seen`, `yes`, `#puzzles`). The host stores them as given
(`config.yaml` `prefs`) and never reads them; it fills them into the page
it loads on the next start, as JSON in
`<script type="application/json" id="prefs">` (`page::html`), which
becomes `prefs` in the store, so the layout is right from the first frame.
The half-open panel is `panel_width` plus `context_width`. The panel's mode
(`panel_size`: closed, normal, chat, expanded) isn't kept.

## Set the dates <a id="set-the-dates"></a>

Days typed into the Days fact of a trip that has a sketch (`vault.md#topic`)
aren't written at once: they open Set the dates in the expanded vault area
(`openSetDates`, `features/set-dates.js`, op `set-dates`), what they make of the
sketch (`setDatesProposal`, `model/trip.js`). The trip and its days head
it ("Tue 08/01 – Sat 08/05 · 4 nights", and what the sketch said if that
differs), then a part each, its head saying how many of its rows are
ticked, with All or None:

- **Journeys**: a journey per means of each of the sketch's legs, planned and a day
  only, in the trip's calendar: from where the trip is to the stop ("Car
  to Duluth"), a via's means each a part ("Car from Duluth", "Ferry to
  Isle Royale"), the journey home on the last day; an overnight one takes the
  night.
- **Stays**: a stay per stop, planned, for its nights in order: a stop takes
  those sketched (a range its fewest, none sketched one), the last what
  is left; one left without a night is none. Titled by its note ("At
  Oma's"), else its place; its why says whether the nights are as
  sketched.
- **Days off**: a day off range over the trip's days (`work: off`, planned)
  in the work calendar of each traveler who has one (`work-of`,
  `accounts.md`).

Each row is ticked at first: its title, why (italic) and its days; an
unticked one steps back and isn't written. Apply (Ctrl+Enter) creates the
ticked rows' events one after the other, each in the trip
(`create_entity`), then writes the days and drops the sketch
(`set_topic`); nothing is written before it. A failure stops there:
what was made stays made, Apply again makes the rest. Esc or Cancel leaves
the days as they were.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| A7 | Job progress | the `job` event → `renderJob` (`features/jobs.js`) | — | a card per job, removed 1.5 s after done (8 s with a summary, but for one the status bar tells) |
| A8 | Stop, pause or resume a job | the card's Stop, Pause or Resume | `cancel_job` → the job's requests cancelled; it ends `stopped · …`; `pause_job` → `pausing`, `paused` once the item under way is done; `resume_job` → `running` | Stop: an email fetch, a calendar sync, the reading of scans or attachments, an email analysis; Pause: the last three |
| A9 | Language | Settings → the language or its form of address → `setLanguage` (`features/workspace/settings.js`) | `set_language {language, formal}` → `config.yaml` `language` | the row says what the next start shows (`localization.md#language`) |
| A10 | Theme | Settings → System, Light, Dark → `setTheme` | `set_theme {theme}` → `config.yaml` `theme`, the title bar (`UiSignal::theme`) | the page in the theme (`data-theme`) |
| A11 | New events' calendar | Settings → the calendar → `calendarMenu` → `pickNewEventCalendar` | `set_prefs {prefs}` (`event_calendar`) | a new event starts in it |
| A12 | Remove Avelor's data | Settings → Remove…, Remove and quit | `remove_data` → a close (`saving.md#closing-the-app`) → `Shell::on_ended`, `kept::remove` | quit, and its data gone from this PC; a save that can't be made leaves both |
| A13 | Who you are | Settings → a contact, Nobody, or New contact (`create_entity` first) → `setMe` | `set_me {contact}` → `config.yaml` `me` | the box and the list name the contact |
| A14 | Panel widths | drag a grip → `saveWidth` → `savePrefs` | `set_prefs {prefs}` → `config.yaml` `prefs` | the width comes back on the next start, inside the page (`#prefs`), without easing |
| A16 | Size | Settings → −, the percentage, + → the actions `window.zoom_…`; or the keys, Ctrl+wheel | `window {step}`; the web view's change (`Shell::on_zoom`) → `config.yaml` `zoom`, `zoom` | the page zoomed, the percentage in the row |
| B1 | Filter by topic | Filter by this in a pill's menu, Show in Documents or Show in Bank on a topic's page, or "+" in the filter bar or a × there → `toggle` → `selectFilter({topics})` (`NO_TOPIC` for No topic) | — | lens, header, counts re-render |
| B8 | A topic's page | pill, tile, link or Go to → `openTopic`; All Topics or the Topics tab → the tiles | — | the page in the Topics lens, its pill marked; the filter stays |
| B2 | Filter by source | source row → `showSource(key)`, its entries' lens too, or "+" or a × in the filter bar → `toggle` → `selectFilter({sources})` | — | keys: `created`, `watch:<id>`, `<account>\nemail`, `<account>\ncalendar\n<id>` |
| B3 | Filter by labels | "+" or a × in the filter bar → `toggle` → `selectFilter({labels})` | — | entities carrying all selected labels; Clear filters from two criteria on |
| B4 | Switch lens | topbar tab, Ctrl+1 to Ctrl+8 or Go to → `selectLens` (`features/selection.js`), which closes the open vault page | `set_prefs {prefs}` (`lens`) | visible lens rendered if stale; the calendar lens shows the day view in the panel; the next start shows it again (`restoreLens`) |
| B5 | The selection on start | `vault` (open) → `restoreSelection` → `selectDocument` or `selectById`, `revealInDocuments`; a selection changed → `savePrefs` | `set_prefs {prefs}` (`entity`, `thread`) | the entity or thread shown last selected again, its row unfolded |
| B7 | Back and forward | a button, Alt+Left or Alt+Right, the mouse's buttons, Go to → `go` (`model/history.js`) → `setSelection`, `openVaultOp` or `closeVaultArea` | — | the lens or page and the selection of the place; the buttons say whether there is a way |
| B6 | Filter by words | typing in the box (`features/words.js`) → `words`, at most every 120 ms `search` on the channel `search`; the box's × or Esc → `clearWords` | `search {text, by}` → `ok {terms, hits}` | the lenses keep what holds every word, its words marked, an excerpt where the title lacks some; the find strip in the panel |
| D7 | New | New item or Ctrl+N → `showNewMenu` → `makeNew` (`panel.md#new-entries`) | `create_entity {roles, title: '', …}` → `Index::create_new` (type, folder, format, `created: {}`) → `entity`, `ok {id}`; `set_editing` with its id, and without it once its card is left → `new_entries::left` | its card, the title being typed; left untouched it is gone (`entity_deleted`), else its file has its name |
| D22 | Set the dates | the Days fact of a trip with a sketch typed in, Enter or blur (`features/facts.js`) → `openSetDates` (op `set-dates`); a row ticked, All, None; Apply or Ctrl+Enter → `apply` | `create_entity {roles, title, topics}` per row ticked → `entity`; then `set_topic {id, topic}` (the days, no sketch) → `entity` | the route from the planned events; a failure stays on the page |
| F1 | Sort / drag in Documents | header click (`onSortClick`, `features/lenses/documents.js`); row drag | — | multi-key sort in `sort_state`; drag preview chip |
| F3 | Dashboard item | a Week event or task, a task card, a row of Upcoming, Payments, Recent or Recent conversations → `selectDocument`; a transaction of Payments → `selectTransaction` | — | the entity (or the transaction) in the panel, its rows marked on the dashboard; a conversation in the assistant, beside what it is about, one about topics or nothing in the panel |
| F4 | Dashboard layout | a card's ×, the Cards menu, Show all cards, a card's head dropped on another, Reset layout; the Week card's gear | `set_prefs {prefs}` (`dashboard_cards`, `dashboard_closed`, `week_start`) | the cards in their order, the closed ones hidden and counted on the Cards button; kept across restarts |
| F5 | Task dropped on a column | a task card of the Tasks card dragged onto another column (`dragTask`, `dropColumn`, `features/dashboard/cards.js`; not into Done or out of it while Google keeps the task, `takesStatus`) → `editEntity(id, {task: {status}})` | `edit_entities` → `entity` (with `task.done` for Done), `ok {changed, skipped}` | the task in its new column, Done first; the panel's card follows |
| F6 | Fold, select, Show in Documents | a group row or a thread's fold (`toggleGroup`, `toggleThread`); Filter by this → `selectFilter`; an entity's row → `selectDocument(id, thread)`, a thread's row → `selectById`; Show or Hide | `set_prefs {prefs}` (`doc_folded`, `doc_all`) | rows folded or shown; the entity in its thread, or the thread, in the panel; the topics' folds and what Show brought in kept across restarts |
| F7 | Drop on a row in Documents | an entity's row or a card's head dropped on a topic's row → `joinTopic`, on a thread's row → `joinThread` | `edit_entities` / `join_thread` → `entity` | its rows under the topic or the thread; joined to a thread, it is shown there |
| F8 | Timeline | a drag or click across the scrubber's track (`pointerdown` … `pointerup`, `features/lenses/scrub.js`); a trip's stop (`showWeeks`, `panel.md#route`): each → `selectFilter({dates})`; Today; a row → `selectDocument`; a card's head dropped on the lens → `leaveThread` | `leave_thread` | the filter's dates, which the feed keeps to; scrolled to today; the entity in the panel; the card out of its thread |
| F2 | Calendar month and day | prev/next/today (`features/lenses/calendar.js`); day click → `selectDay`; event or task click → `selectDay(day, id)`; today's overdue count → `selectDay(today)`, `scrollToOverdue` | — | the day's events as cards, then its tasks due (today: also the overdue ones) as rows; the clicked one focused, a task opened into its card |
| F10 | Import contacts | the People lens's Import (`pickContactsImport`), an account's Import contacts… or Go to → `openContactsImport` (`features/import/contacts.js`, op `contacts`); a label's circle, a row's tick, All, None, Vault \| Google, a new row's circle; Import or Ctrl+Enter → `importContacts` | `contacts_read {account}` → `ok {read, labels, people, circles, no_label}` → `reviewOf`; `contacts_import {account, circles, no_label, create, merge}` (one step) → `entity` per contact → `ok {created, merged, failed}` | the contacts in `Contacts/`, the page closed, the status bar with Undo |
| F9 | Bank | the Bank tab; an account's tile → `selectFilter({sources})` (again: every source; without a watch: `selectDocument`); In, Out, Transfers, All, Linked, Not linked, Transactions, Recurring (`features/lenses/bank.js`); a drag or click across the cash flow's track (`features/lenses/scrub.js`) → `selectFilter({dates})`; Today; a transaction → `selectTransaction(statement, transaction)`; its Linked to chip → `selectById`, a transfer's ⇄ chip → `selectTransaction` (the other half); a recurring payment's row in Recurring → `selectDocument`; the empty state's Add a bank account, or the + beside the accounts' count → `addBankAccount` | — | the transactions in the scope and the cut, a topic's through their links, kept to the filter's dates; the fixed costs (`features/lenses/recurring.js`); the transaction's or the recurring payment's card; the Folders page with a new bank account's pane |
