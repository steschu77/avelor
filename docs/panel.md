# Avelor — Side panel and structural edits

> The side panel and what the user organizes in it: the card every entity
> is shown as, a thread's members, a trip's leg, the calendar's day view, the context
> column, links, labels, topics, and the structural edits (threads,
> topics, titles, labels, links, deletes) with how they are saved. The
> lenses and the vault panel are `ui.md`; the editor inside each card,
> `editor.md`; saving its content, `saving.md`.

## Overview

The panel on the right shows what is selected: one card for an entity
outside any thread, all members of a thread as a stack of individually
editable cards, a chat with the assistant, or — under the calendar lens — the
selected day. It can be
closed, half-open with the chat beside the card, expanded to full width and
resized (`panel_size` in the store; the widths are preferences,
`ui.md#preferences`); half-open or expanded, it has the context column
(`panel.md#context-column`). Closed, a selection or a new entity
(`#new-entries`) opens it, and Open does, which stands where its × was, at the end of the
top bar (`features/layout.js`).

```mermaid
sequenceDiagram
    participant U as user
    participant T as table row (a member)
    participant A as features/selection.js
    participant S as store
    participant L as features/panel/panel.js

    U->>T: click
    T->>A: selectDocument(doc_id)
    A->>S: setSelection({ selected_entity }) -- its thread follows
    S->>L: renderPanel(state) -- the one panel subscriber
    L->>L: panelMode(state) -- 'thread': set panels' hidden first
    L->>L: renderThread(selected_thread, selected_entity) -- only if thread or cards_rev changed
    L->>L: threadMembers() -- filter entities, sort by date, then id
    L->>L: one createCard() per member, focus + scroll
```

What the panel shows is state, not a sequence of render calls: the store
holds `selected_entity`, `selected_thread`, `selected_transaction`,
`selected_leg`, `selected_new`, `selected_chat`, `selected_day`, `selected_rev` and
`cards_rev`, and `renderPanel` derives everything else from them and the lens
(`panel.md#panel-state`).

## Cards <a id="cards"></a>

`createCard(doc, { selectable, thread, occurrence })`
(`app/static/features/panel/panel.js`) builds a `.msg` card:

- a header: icon (a contact's face, a button for its photo, `ui.md#faces`), title, dirty dot, a pen that renames it
  (`panel.md#titles`), a contact's type (Person or Organization), for an entity in
  several threads a line of them (`panel.md#thread-switch`), and last its
  actions (`#card-actions`); in a thread, the header is the card's drag
  handle (`panel.md#structural-edits`);
- for a file not imported yet, Import and what it drops (`import.md#notes`);
- for an event its details — when (a day card's occurrence, and where
  Google moved it from), its schedule in words (a rule Avelor can't read as
  it is, under a note), where, the guests, its
  calendar with what becomes of a change in Google (two-way, read-only in
  Google, not synced: its entity's `access`, `api.md#events`; read-only in
  Google for a kind of event Google keeps as it is, and "from Gmail" for
  one Gmail made, which a change replaces in Google,
  `calendar.md#two-way-sync`) and Move,
  a menu of the other two-way calendars of its Google account, or of any
  for an event in none, one never synced among them
  (`calendar.md#two-way-sync`), in a work
  calendar whether it is a day off or a remote one, a
  status other than confirmed; a trip's event its trip fields instead
  (`panel.md#trip-fields`) — for a task its status, its
  due date as seen from today (tagged when overdue), its assignee and when
  it was done (`task.done`), for an email its sender, whom it went to (To, Cc, Bcc) and its subject as
  it came where the analysis gave it another title, read only, each row's
  label saying so, for another message (a letter, a document in a thread)
  its sender and recipient, for any
  entity but an event (whose start it is) its date, for a document its
  author, its type and the file it stands for, with Open
  (`vault.md#document`), for a bank account its bank,
  number, balance and holder, for a contact its circle, emails, phones,
  addresses, birthday and IBAN, for a list its items, for a statement its
  account, its transactions
  (and how many are pending) and the balance it ends with
  (`vault.md#statement`), for a recurring payment its fields
  (`panel.md#a-recurring-card`), for a record its own fields, a row each by
  its key (a value typed in edited in place, empty removing it, a list or
  a map shown as it is, x removing it, + Field adding one, named first;
  `vault.md#record`), and, last, who added it where its source says
  (Added by, `vault.md#sources`: a contact, a name, or Unknown for a contact
  the vault no longer has; `renderCardDetails`,
  `features/panel/details.js`); before Added by, which models may read it
  where the entity's own classification differs from what it would have
  without one (a sealed letter in an open vault), its name with what it
  means, a button with the card menu's choices while the host can write
  it (`#card-actions`). A document's, a mail's and a message's
  date, author, From, To and type show only filled: while empty they are
  behind + Field, the last row of a card the host can write, a menu of
  their names (an undated document's Date first); one picked there shows
  its editor with the focus, and stays, empty too, until the panel shows
  another entry. A task's fields, a document's type, a
  trip event's fields, a plain event's times, where, status and schedule,
  an event's Work, a recurring payment's fields and a
  record's fields are editable in place while the
  host can write the entity (`panel.md#field-edits`), the last
  through `edit_entities`' `fields`; the rest is read-only. An event of a
  calendar read-only in Google (`calendar.md#two-way-sync`,
  `googleLocked`) shows what it syncs as text, its title and its content
  without the pen, and its Delete dim, the tooltip saying why; so does a task
  of a list read-only there (`tasks.md#two-way`), its status buttons without
  a way into Done or out of it;
- the blocks other modules add (`registerCardBlock`): after the head,
  after the details, or before the editing toolbar and the notes, a part of
  the card under a head of its own; each filled for the card's entity,
  hidden on a card it has nothing for, and refreshed with the chips, as
  the details (`#field-edits`) but for the row that is typed in (a
  recurring payment's sum and occurrences, `features/panel/recurring-payment.js`; a
  contact's ID documents, `panel.md#id-documents`);
- its topic and label chips on one line, with the "+" menu that adds
  either (`panel.md#labels`, `panel.md#topics`), and its link chips
  (`panel.md#links`);
- an email's attachments (`attachmentsOf`; `document.attached-to`,
  `vault.md#document`), a row each with the file
  type's icon, the title, which selects the document, the size, and Open;
  a double-click on the row opens the file too (`open_file`, refused for
  anything but a PDF or an image). Refreshed on `entities_rev` with the links; hidden
  without any. An attachment's card names its email in its details, "Attached
  to", a chip that selects it, without ×;
- an editing toolbar right above its content (cloned from
  `#editor-toolbar-template`), and its own `createEditor()` instance;
- its content, with its pen at the end of its first line
  (`ui.md#the-pen`): edit mode while pressed, if the entity is `editable`
  and Google doesn't keep it, one card in edit mode at a time; again or
  Esc leaves it, the focus back on the pen.

It is used from exactly four places:

- **`renderDocument(doc)`** — an entity outside any thread: one card
  appended into `#doc-content` (inside `#panel-doc-view`).
- **`renderMembers(thread_id, members)`** — every member of a thread, in
  thread order, appended into `#thread-messages` (inside
  `#panel-thread-view`).
- **`refreshDay()`** — the cards of the calendar's day
  (`panel.md#the-day-view`), kept by id in `#day-cards` (inside
  `#panel-day-view`, under the day's head).
- **`renderLeg(ids, focusDocId)`** — the parts of a trip's leg
  (`#route`), in their order on the route, appended into `#leg-cards`
  (inside `#panel-leg-view`, under the leg's head).

The four containers share the CSS class `.msg-list`, the single
scrollable container; each card is a normal, non-scrolling child of it.

Its options: `thread` — a member of the thread shown, whose head drags it
out and whose menu takes it out; `selectable` — a click selects
its entity (`panel.md#selection`), in a thread, a leg and a day,
but not for a lone document, with nothing else on screen to select;
`occurrence` — a day card's occurrence of its event, whose times the
details show, and its own title, where Google gave it one, the head. A
card's head and details follow its entity in place on `entities_rev`, with
its links and threads lines and its Ask's dot (`refreshCardChips`).

Each card's toolbar is a clone of `#editor-toolbar-template`
(`createEditorToolbar()`, `ui/toolbar.js`), passed to `createEditor()`'s
`toolbar` option; the template's elements carry no ids.

### A card's actions <a id="card-actions"></a>

The last line of a card's head (`cardActions`,
`features/panel/card-menu.js`), at the same place on every card: Ask, the
chat beside the card (`assistant.md#conversations`; `data-cmd="chat"`,
pressed while the chat is open, a dot in its corner and "2 conversations
about it" in its title while conversations are linked to the card,
`renderCardChat`), Task and Link (the context column's Tasks and Linked
tabs), each with its word, then at the line's right end Delete, its icon
red (`data-cmd="delete"`, `#structural-edits`), dim while the entity isn't
`deletable` or Google keeps it, its tooltip saying why then
(`renderCardActions`), and ⋯, titled "Actions for" the card's title. It
and a right-click on the head (but on a title being renamed) open the
card's menu (`cardMenu`), built as it opens, so what it offers is what the
host may do now:

- **Thread ▸**: Add to a thread… and New thread with…, each picked in a
  menu as a link is (`showLinkMenu`, `#links`): a thread the card isn't in,
  another entity; dim while the host can't write the entity, Add to a
  thread also while there is no other thread. On a card shown in a thread
  Remove from thread too (`#structural-edits`).
- **Merge with…**, on a contact's card: another contact merged into it
  (`ui.md#contacts-merge`); dim while the host can't write it.
- **Duplicate**, on a document, task, event, list or record: a copy of it
  as a new entity of the vault's own (`duplicateEntity`,
  `model/new-entry.js` → `duplicate_entity`, `api.md#structure`), titled
  "… (copy)", its card open as a new one's (`#new-entries`). What is typed
  in the card is saved first, so the copy has it. An event's goes into the
  same calendar, or, if that is read-only in Google, into the one picked for
  new events, else into none; a task's into the same task list, or, if that
  is read-only in Google, into none. Dim while the host can't write the entity;
  in Go to too, for the card shown.
- **Read text**, on what has a file and no text, and **Analyse**, on a
  document or an email (`email.md#on-request`). What is typed in the card is
  saved first. Dim while the host can't write the entity; in Go to too, for
  the card shown.
- **Which models read it ▸**, what applies beside it: the entity's own
  classification, else the stricter of its kind's ("Masked · its type")
  and the vault's ("Open · the vault's"); the submenu sets its own or none,
  through `edit_entities`' `fields` (`vault.md#metadata`); dim while the
  host can't write the entity (`classificationOf`,
  `features/panel/classification.js`). Where its own differs from what it
  would have without one, the card's details show it too (`#cards`).
- **Show file in folder**: the entity's file in the file manager, picked
  out in its folder (`show_file`, `api.md`).

## Panel state <a id="panel-state"></a>

These store keys decide what the panel shows:

- `selected_entity` — the selected entity,
- `selected_thread` — the thread it's shown in, or `null`,
- `selected_transaction` — a transaction of the selected statement, or `null`
  (`selectTransaction`; any other selection clears it),
- `selected_leg` — the parts of a trip's leg it's shown with, or `null`
  (`selectLeg`, a click on the leg, `#route`; it stays while one of its
  parts is selected, unless a thread or a transaction is asked for),
- `selected_day` — the day the calendar's panel shows,
- `selected_new` — the new entity whose card is open (`#new-entries`), or
  `null` (any other selection leaves the card),
- `selected_chat` — a new conversation with the assistant
  (`#the-chat-view`): the topic it is about, `''` for none, or `null` (any
  other selection leaves it),
- `selected_rev` — an entity was selected, the selected one again too: its
  card comes into view (`#selection`),
- `cards_rev` — the cards are built anew: bumped at the end of every
  structural edit, a failed one too, even when neither selection changes
  (e.g. a member was added).

`setSelection(patch)` (`model/selection.js`) alone writes the selection's
keys: it is given what is selected, and what goes with it follows, as said
above (`selectionAfter`). A patch of only the day or the new entity leaves
the rest.

`features/panel/panel.js` registers one subscriber over all of them (plus
`selected_lens`), and it calls
`renderPanel(state)` — the only code that renders the panel.
`panelMode(state)` (`model/selection.js`) decides:

| Mode | When | Shows |
|---|---|---|
| `new` | `selected_new` is a known entity, whatever the lens | `#panel-new-view`, its card (`#new-entries`) |
| `chat` | `selected_entity` is a conversation with the assistant about topics or nothing (`isOwnChat`), or `selected_chat` is one to begin; in the Assistant lens only one about a topic | `#panel-chat-view`, the chat (`#the-chat-view`) |
| `day` | `selected_lens === 'calendar'` | `#panel-day-view`, its events, tasks |
| `transaction` | `selected_transaction` is a transaction of `selected_entity`, a statement | `#panel-transaction-view`, the transaction's card (`#transaction-card`) |
| `leg` | `selected_entity` is one of the parts of `selected_leg` | `#panel-leg-view`, the leg's head ("Leg 1 of 3 · via Frankfurt", "Springfield → Hamburg") and its parts |
| `thread` | `selected_thread` exists and `selected_entity` (if any) is one of its members | `#panel-thread-view`, all members |
| `document` | `selected_entity` is a known entity | `#panel-doc-view`, one standalone card |
| `none` | nothing selected, or the selected entity was deleted | `#panel-doc-view`, empty preview |

`renderPanel` sets the panels' `hidden` **first** and only then
renders, so a panel is never still `hidden` (`display: none`) when a
scroll call runs against it — scrolling inside a hidden ancestor is a
silent no-op with no layout box to scroll against. It is idempotent: it
remembers what it built (`renderedThreadId`, `renderedDocId`,
`renderedLeg`, `renderedRev`) and only rebuilds cards when the shown
thread, leg or standalone entity, or `cards_rev`, changed. A card's button
that had the focus gets it back on the entity's new card, by its focus key
(`focusAgain`), if it is still there.

The new entity's card is the exception: it is built once over the view it
covers, whose cards stay, and torn down when it is left (`renderNewCard`,
`dropNewCard`).

All other card-building paths start from `destroyRenderedCards()`, which tears
down every rendered card's controller (editor, content subscription,
`editorRoots` entry) and empties the containers. So switching from the
standalone card to the thread (or back; `renderedDocId` /
`renderedMembers`) never leaves an entity's editor and content
subscription twice. `renderEmpty()` is the `none` mode's builder:
after the teardown it shows a placeholder ("Nothing selected",
`.empty`) in `#doc-content`; the panel itself stays open. This is what a
deleted standalone entity leaves behind: no card, and no controller that
could still autosave the deleted id.

Nothing else calls `renderThread`/`renderDocument`. Selection changes go
through `selectDocument`; membership changes go through
`commitThreadChange` (`panel.md#structural-edits`).

## Selection, focus and scrolling <a id="selection"></a>

**`selectDocument(doc_id)`** (`features/selection.js`) sets
`selected_entity` and picks `selected_thread`: it keeps the current
thread if the entity is one of its
members — so clicking a card never jumps to another thread for an entity in
several — and otherwise uses the entity's first thread in the vault
(`threadOf`), or `null` for a standalone entity. A thread the entity still
names but that isn't in the vault — dissolved while the entity was in the
trash — is skipped. Under the calendar lens it does more
(`panel.md#the-day-view`), and in the Assistant lens an AI conversation
linked to nothing opens there (`ui.md#assistant-lens`).

Three related but independent things happen when an entity becomes "the
one in view":

- **Row selection.** The Documents lens marks the selected entity's rows
  `aria-selected` (`markSelection`, `features/lenses/documents.js`), and
  the rows of the thread the panel shows, whether or not the entity is a
  thread member (`ui.md#documents`).
- **Card focus.** `focusCard(doc_id)` (`features/panel/panel.js`) sets
  `aria-selected="true"` on that entity's `.msg` card (clearing it from
  whichever card had it before), mirroring the row's own
  `[aria-selected="true"]` — no new visual language. It is not preserved
  across a rebuild; `renderThread` re-applies it for `selected_entity`.
- **Scrolling.** `scrollToCard(doc_id)` (`{ block: 'center', behavior:
  'instant' }`, a card taller than the panel to its top) runs when the
  thread's cards are rebuilt. The cards' texts arrive after that: while one
  does, the selected card stays where it stands (`keepSelectedInPlace`). Selecting
  another member of the thread already shown only calls `focusCard`,
  which never tears down and rebuilds every card's editor. But the
  selected card is always in view: selected from anywhere else (a link, a
  row, Go to), the selected one again too (`selected_rev`), it is scrolled
  to as far as needed, one taller than the panel to its top
  (`bringIntoView`). A card clicked itself stays where it is, so the text
  under the pointer doesn't move.

Clicking a card (anywhere except one of its own buttons —
`ev.target.closest('button')`) calls `selectDocument(doc_id)`, so
selecting from inside the panel is symmetric with selecting from the
Documents lens. Clicking inside the editor body itself (read-only text,
or placing a cursor while editing) still selects the card — a card is mostly editor
body, and exempting more than buttons would leave most of it unclickable.

## Finding the words <a id="find"></a>

While the vault panel's words filter (`ui.md#words`), or once Go to opened an
entry by the words in its text (`ui.md#go-to`), the cards shown mark them, and the find strip over the panel's views steps through them
(`features/panel/find.js`).

- **The marks** are CSS highlights over the cards' text (`::highlight`),
  so the editor's DOM stays the file's: only where a search reads, a
  card's title, its details, its labels and its text, a chat's messages, not
  its path, topic chips or tools. They follow the cards: a content that arrives,
  an edit, a refreshed chip mark again (a `MutationObserver`, once per
  frame).
- **The strip**: the words, "2 of 5" ("not in this card" without any),
  Previous and Next (Shift+F3, F3). A new selection or new words start at
  the first mark in the selected card, once its text is there; the current
  mark is scrolled into view when it is out of it.
- **Whose words**: those an entry was opened by go before the filter's (the
  action `find.mark`), until something else is selected or the filter's
  words change.
- A web view without highlights (WebKitGTK before 2.42) still counts and
  steps, unmarked.

## Threads

Threads are created by the user and are linear: their members are separate
entities — letters, emails, tasks, events, … — ordered by date
(`vault.md#thread`). The user connects them in the panel: a card's menu
adds it to a thread or makes one of it and another entity
(`#card-actions`), and so does dragging a row from the Documents lens onto
the thread panel or onto a standalone card; dragging a card by its head
from the thread to the lens, or its menu, removes it
(`panel.md#structural-edits`).

`threadMembers(thread_id)` filters `entities` for entries whose `threads`
include the id and sorts them in thread order (`compareMembers`,
`vault.md#thread`). The order is always derived, never stored, so there is
nothing to reorder by hand.

In the Documents lens a thread's members fold under the thread's row
(`ui.md#documents`). "Is this a thread member" is simply "does its
`threads` list contain a thread", independent of its derived type: a
letter dragged into a thread stays a `doc`, an email stays an `eml`. Each
member keeps its own `topics`, and a thread's topics are its members'
(`vault.md#thread`, `threadTopics`): the thread view's Topic row lists
them, without an × — a member leaves a topic on its own card
(`#thread-topic`, refreshed with the cards' chips). The panel header
shows the thread's own title, with a pen that renames it
(`panel.md#titles`, `#thread-title`).

Conversations (chat exports, AI sessions) are different: each is a single
entity with all messages inline, forming a tree with siblings and an
`active` leaf. The panel doesn't show it as cards; the assistant does
(`assistant.md`), with the tree helpers of `features/assistant/tree.js`
(`childrenByParent`, `pathToActive`, `siblingsOf`, `firstLeafFrom`).
Selected, it opens there, and the panel shows what it is linked to
(`aboutConversation`): that entity's card or that thread
(`assistant.md#conversations`). Linked to topics only or to nothing, it is
the panel's chat view (`#the-chat-view`).

## Switching threads <a id="thread-switch"></a>

An entity in several threads shows the first thread of its `threads` list
that is in the vault (`threadOf`) when selected from a row outside a
thread's (`selectDocument`). Its card
then has a third line in its head, `.doc-head__threads`
(`renderCardThreads`): "Threads" and a chip per thread, in the order of its
`threads`. The thread shown is marked (`aria-current`); a click on another
calls `switchThread(doc_id, thread_id)`, which sets `selected_entity` and
`selected_thread` together, so `renderPanel` rebuilds the panel for that
thread with the entity focused and scrolled to. The line is per card, so
every member in several threads switches on its own. Like the link chips,
it is refreshed in place on `entities_rev` (`refreshCardChips`): a thread
that comes back from the trash, or is renamed, shows without rebuilding
the cards.

## New entities <a id="new-entries"></a>

New (the vault panel's New, Ctrl+N; `ui.md#keys-and-actions`) makes the
entity at once, its file with it (`makeNew`, `model/new-entry.js` →
`create_entity`), and the panel shows its card while `selected_new` names
it. There is nothing to create or to save: it is an entity like any other,
only that the host takes it back if its card is left untouched
(`saving.md#new-entries`). The panel opens for it, and an open vault page,
which covers it, closes.

- **The card** is an ordinary one (`#cards`), its title being typed, its
  text in edit mode; Enter in the title goes on to the text. An empty title
  says "Untitled" on the card as in the lenses, and what it is for while it
  is typed (`titleHint`). It isn't rebuilt while it is open, whatever else
  changes (`renderNewCard`). An event's calendar is a button that opens the
  vault's calendars but those read-only in Google, and none, where a card
  otherwise has Move: until the card is left, Google hasn't heard of the
  event (`calendar.md#sync-points`).
- **It starts** untitled in the topic selected in the sidebar; a document
  as a note; a contact as the person or the organization picked, which it
  stays; an event today from 9:00 to 10:00 in this PC's zone, in that
  topic's calendar (its `calendar` fact) if that is still in the vault and
  not read-only, else in the one picked for new events (`ui.md#settings`),
  else in none; a task in the task list selected in the sidebar, a subtask in
  its parent's, unless that is read-only in Google (`newEntryArgs`).
- **Sync now** finishes it, its card staying open (`saving.md#new-entries`).
- **It is left** when the card shows something else -- another selection,
  another day, New again --, when the panel, the app or the vault is closed,
  and with Esc outside a field and the editor (`leaveNewCard`): a title or a
  field being typed is written first, then the host hears of it
  (`reportEditing`). Another lens, or a vault page over the panel, doesn't
  leave it.
- **Untouched, it goes** with `entity_deleted`, and the selection is what it
  was before New (`forgetNew`). Else it stays, its card from then on like
  any other's. If the vault panel's filter hides it, the status bar says
  "Created “Dentist”", whose Show clears the filter (`tellIfHidden`,
  `features/new.js`).
- **A copy** (Duplicate, `#card-actions`) opens the same card. It has a
  title already, so it stays when it is left untouched.
- **A task made for an entry**, by the Tasks tab's + Task
  (`#context-column`) or an assistant reply's + Task from this
  (`assistant.md#conversations`), starts linked to it and in its topics.
  Its card covers the entry's without replacing the selection, so the tabs
  and the chat stay about the entry (`coveredMode`), which shows again once
  the task's card is left.

The day view's New event and a trip's gaps make one too (`#the-day-view`,
`#route-gaps`), the latter with the stay or journey that is missing, which
counts as something said: it stays. Undone (`saving.md#undo`), one is gone
as well.

## The chat view <a id="the-chat-view"></a>

A conversation with the assistant about topics or nothing belongs to no
card, so the panel shows it as it does any other item, the lens staying
(`features/panel/chat-view.js`): the head of its card (`renderChatHead`), to
rename, link or delete it, and under it the chat
(`assistant.md#conversations`), in place of the text. There is no Ask: this
is the chat. What it is about stands as chips over the messages, its topic
too.

- **From a topic**: its Ask and its page's Conversations open one here
  (`#topics`, `#topic-page`), and + New conversation, on the dashboard or in Go
  to, starts one while a topic is picked (`newConversation`).
- **New conversation**, in the switcher or in Go to, starts one about the same
  topic in its place (`newPanelChat`, `selected_chat`). Its first message
  makes the conversation, which is then the one selected.
- **A source** in a reply takes the chat's place; Back returns to it
  (`ui.md#back-and-forward`).
- **The width** is the panel's normal one: half-open, it goes back to that,
  as the chat needs none beside it. Expanded, the context column's Tasks and
  Linked tabs are about the conversation.
- **In the Calendar** it covers the day until a day or an event is picked.
- **In the Assistant lens** the lens shows one about nothing, and the panel its
  card (`ui.md#assistant-lens`); one about a topic is in the panel there too.
- Linked to an entry or a thread, it is no longer this view's: it opens beside
  that (`besideShown`, `features/assistant/assistant.js`).

## The day view <a id="the-day-view"></a>

Under the calendar lens (`ui.md#calendar`) the panel shows the selected
day, `selected_day`: today when the app starts, and a selected today moves
on at midnight. Its head's New event makes an event on that day
(`new.event`, `#new-entries`).

- **Events** come first: a stack of the day's event cards by start time, a
  recurring event as its occurrence on the day. Each card has the event's details
  and its description, edited like any document's body.
- **Tasks** follow: the open tasks due that day under "Due" and, on today,
  those still open from earlier days under "Overdue" (`dayTasks`), each as
  a row with its title and assignee (`dueRow`) until the task is selected,
  then its card, built here too, which stays while the day is shown. A
  day with nothing shows "No events".
- `refreshDay()` keeps the cards by id while entities change: a card that
  stays keeps its editor and its place in the DOM and takes its
  occurrence's head and details, a new one is built, one gone is torn down
  (an edit in it saved first). `renderPanel` rebuilds the day only for
  another day; a `cards_rev` bump re-keys it (`refreshDay`), as the
  calendar lens's render does once per frame after entity and filter
  changes.
- A click on an event or a task in the month grid selects its day and the
  entity in one go (`selectDay(day, doc_id)`), so its card is focused and
  scrolled to; a click on the day itself only selects the day, and today's
  overdue count selects today and scrolls to its overdue tasks
  (`scrollToOverdue`). Selecting a task the day lists as a row opens it:
  `renderPanel` re-keys the day, which builds the task's card in the row's
  place.
- While the calendar lens is shown, `selectDocument` focuses an entity the
  day lists (`dayShows`: a card or a task's row), selects the (first) day
  of any other event of the calendar and the due day of an open task it
  shows; anything else — another kind of entity, a thread (`selectById`,
  `switchThread`) — is shown in the Documents lens. So a link chip, a link in a
  body, or a guest, calendar or assignee in a card's details always shows
  something.
- The context column's tabs (`contextTarget`) and the assistant are about
  the focused day card.

## Context column <a id="context-column"></a>

The context column of the expanded or half-open panel has tabs about what
the panel shows (`features/context.js`: `registerContextTab`,
`selectContextTab`).
A tab clicked focuses its first field; one reached by an arrow key shows
with the focus staying on the strip (`ui.md#keys-and-actions`). A task made for an
entry covers it without replacing the selection: the tabs stay about the
entry under its card (`#new-entries`, `coveredMode`,
`features/selection.js`).

- **Conversation** — the assistant; the card's chat button opens the
  panel half-open on this tab (`assistant.md#conversations`). Nothing
  shown, the tab says to select an item; with the chat view beside it, that
  the conversation is there.
- **Tasks** — the subtasks of the selected card (`vault.md#task`), then the
  tasks `linked-to` it, else to the shown
  thread (`features/new.js`), each as the dashboard's board orders and dates
  them (`byDue`, `byDoneDesc`, `taskWhen`): the open ones by due date, an
  overdue one marked, then the done ones, struck through, the last done
  first; a row selects its task (the Linked tab's row, `linkedRow`).
  Under them, + Task makes a task linked to the card and in its topics,
  else the sidebar's (`topicsFor`), and opens it (`#new-entries`).
  On a task the button is + Subtask and makes one of its subtasks, in its
  topics; a subtask has no button, as it can't have subtasks. The
  card's Task button (`openTaskTab`) selects the card, expands the panel
  and opens the tab, + Task focused. Nothing shown, the tab says to
  select a document.
- **Linked** — `panel.md#links`.

## Links <a id="links"></a>

An entity can be linked to others: a task to the letter it comes from, a
reply to the letter it answers, a payment to its bill. The links are
the entity's `linked-to` (`vault.md#metadata`); the
other side is derived (`linksOf`, `model/links.js`).

- A card lists its links as chips below its labels (`renderCardLinks`,
  `features/panel/panel.js`): those it links to first, then those that link to
  it, but the conversations about the card, which the Conversation tab lists. A
  click selects the other entity, × removes the link (on an entity the app
  can't write, there is none). The chips are refreshed on `entities_rev`
  without rebuilding the card; the one pressed or focused stays usable, as
  do the card's other chips and its attachments (`drawRows`, `ui/field.js`).
- The card's Link (`openLinkedTab`, `features/context.js`) selects
  the card, expands the panel and opens the Linked tab with its search
  focused:
  "Links to", "Linked from" (conversations and transactions included), and,
  under "Link to…", a search over the titles of the entities and threads in the vault panel's
  filter (words, topic, source, labels; `matchesFilter`), so narrowing the
  filter narrows what is offered. Picking a result (a click or Enter)
  links the card to it as well; what it links to already isn't offered.
  With only a thread shown, the tab is about the thread.
- What the search and every menu that picks a link offer comes the
  likeliest first (`likelyFirst`, `model/entities.js`): what shares a
  thread with the card, then what shares a topic with it, then the rest,
  each the nearest in time to the card's date first (to today without
  one), the undated last; events after all the others, since the calendars
  bring them in numbers. A menu's list is headed Suggested.
- A transaction that links here shows as an incoming chip, under its title, and
  as a row of "Linked from"; a click selects the transaction
  (`selectTransaction`), its card in the panel (`#transaction-card`).
- A link in a document's body to `id:<uuid>` (`vault.md#links-in-content`)
  selects that entity, thread or topic when clicked in the preview. Ctrl+K
  while editing sets one (`editor.md#links`).

## A transaction's card <a id="transaction-card"></a>

A transaction is an item of its statement's file (`vault.md#statement`),
not an entity: selecting it (`selectTransaction`, a row of the Bank lens,
`ui.md#bank`, or a chip linking from it) keeps the statement as
`selected_entity` and the transaction's id as `selected_transaction`, and the
panel's `transaction` mode shows its card in `#panel-transaction-view`
(`features/panel/transaction.js`). The card renders itself, again on every
entity, topic or thread change; it has no editor, and nothing on it is
renamed or deleted.

- The head: who paid or was paid (`transactionName`, `model/bank.js`: a
  transfer's other account, with the swap arrows), the day, and the
  statement's file.
- The amount, signed in the account's currency, posted or pending and its
  type (a transfer: transfer).
- The account (a chip, then its bank and number), From or To, the other
  side's IBAN and BIC where the bank gave them (`vault.md#statement`), a
  transfer's other half (Transfer: a ⇄ chip of its account that selects
  it, its amount and day, and Not a transfer, two clicks, while both
  statements can be written: `unpair_transfer` through
  `unpairTransfer`, `model/structure.js`; a posted transaction that is no
  half, its statement writable, has "+" there instead while there are halves
  it may pair with: the unpaired posted transactions of the vault's other
  accounts with the opposite amount, within 14 days of its day, nearest
  first, each its account, amount and day, a pick pairing the two,
  `pair_transfer` through `pairTransfer`, `pairCandidates`,
  `model/bank.js`), the memo and the bank's
  reference, the statement (a chip that selects it), the account's
  balance after it (`ledger`); a pending transaction has none yet.
- Its recurring payment (`vault.md#recurring`): a chip that selects it, with × while
  the statement can be written, then "+", a menu of the account's
  recurring payments that run on the transaction's day (an ended one isn't
  offered), those of the transaction's party first (`partyNames`, the same
  name or a similar one, `similarNames`, `model/bank.js`), then New
  recurring payment, made from the transaction (`#a-new-recurring`). A
  pick or × sends `set_transaction_recurring_payment`
  (`setTransactionRecurringPayment`, `model/structure.js`).
- The topics it is in through its links, else its recurring payment
  (`linkTopics`), without ×, and "through" what it links to.
- The links: a chip each, with × while the statement can be written, then "+",
  a menu with a filter of the active topics and the likeliest entities
  and threads in the vault panel's filter (`linkedResults`,
  `features/linked.js`, `#links`), the search finding the others, but the
  statement and what it links to. A pick or × sends `set_transaction_link`
  (`setTransactionLink`, `model/structure.js`), and the statement's
  `entity` brings it back.

## A recurring payment's card <a id="a-recurring-card"></a>

A recurring payment (`vault.md#recurring`) is an entity of its own: its
card is an entity's (`#cards`), with three blocks of its own
(`features/panel/recurring-payment.js`) and its fields among the details
(`recurringPaymentFields`, `features/panel/details.js`). The contract it comes from
is its link, so the contract's card shows the recurring payment as an incoming link.

- **The sum**, after the head: the amount each time as of today
  (`amountOn`, `model/bank.js`), how often ("monthly", "twice a month",
  `howOften`), a year's (`perYear`) and the category.
- **The fields**: its account (a chip); while the host can write it, its
  party typed in, the schedule as a period (Week, Month, Quarter, Half
  year, Year) and a week's days, any of them, or the day of the month
  (`scheduleField`, `features/panel/schedule-field.js`; a schedule another
  app wrote, in words, `scheduleText`; another period and back keeps the
  week's days and the day of the month while the schedule is the one the
  field wrote), From and Until, the current amount (since when,
  and the earlier ones), Varies by and the category (the app's categories
  and those the vault's recurring payments use offered, `CATEGORIES`); each written as
  a task's fields are (`#field-edits`), the whole role through
  `set_recurring_payment` (`setRecurringPayment`, `model/structure.js`); else as
  text. Then the next occurrence after the statements that no transaction pays
  yet (`nextOccurrence`).
- **The occurrences**, after the details, newest first, as far as the
  account's statements go (`occurrences`, by the import's rule,
  `import.md#statements`): each its day, its state and the transaction that
  paid it (a chip that selects the transaction, its × taking the
  transaction out while its statement can be written) -- paid; off, more than `vary`
  off the amount on its day, with "−72.15 since November 2026: take it as
  the amount?" and Take it while the recurring payment can be written, which adds
  that amount from the occurrence's day on; missed, once the statements go
  7 days past it without a transaction; and the recurring payment's transactions that pay none
  as extras, on their own day. Their head counts them, "to 13 Nov · 3 paid
  · 1 off". An occurrence no transaction pays yet, pending ones included, that
  isn't missed yet is expected (`expectedIn`, `model/bank.js`): on the Bank
  lens's cash flow and tiles (`ui.md#bank`) and the dashboard's Payments
  card (`ui.md#dashboard`).
- **Not in it**, after the occurrences, while the recurring payment can be
  written and lists one: the account's transactions in no recurring
  payment that go its way (out or in, by its amount today), its party's
  first (`partyNames`), then under their names those of a similar name
  (`similarNames`), newest first (`looseTransactions`, `model/bank.js`),
  each with a "+", its day, name, memo and amount, its statement writable.
  The "+" adds it (`set_transaction_recurring_payment`); one from before
  From moves From to its day, and the first amount with it if that was from
  From (`withFrom`), in the same step. Add those that fit, while one fits,
  adds every one of its party the recurring payment would take as paid as
  it is: near an occurrence nothing pays yet, from From to Until, within
  Varies by of that day's amount (`fittingTransactions`, `occurrences`
  with them joining). A similar name never fits, and it never moves From.
  A transaction in it that doesn't fit stays: its occurrence says why
  (off, extra).

## A new recurring payment <a id="a-new-recurring"></a>

New recurring payment, in a transaction's Recurring payment menu, makes one
at once (`newRecurringPayment`, `features/panel/recurring-payment.js`):
titled after the transaction's other side, that party, the account, monthly
on the transaction's day, From that day and the transaction's amount, with
the transaction in it. `create_recurring_payment`, then
`set_transaction_recurring_payment`, are one step, so Ctrl+Z takes back
both. Its card shows as a new entity's (`#new-entries`, `openNew`,
`model/new-entry.js`); its title and transaction keep it from being taken
back. What else may join it is its card's Not in it (`#a-recurring-card`).

## Labels <a id="labels"></a>

Labels are the entities' `tags`. A card shows its topic chips, then its
label chips, on one line, and ends it with a "+" if the host can write the
entity (`renderCardChips`, `features/panel/panel.js`).

- The "+" opens a menu at once (`addChip`): a filter box, focused; the
  active topics, starred first; the labels in use. What the entity
  already has is left out. Typing keeps the entries that contain the text,
  and a text that names no label (in any case) adds "New label". Up and
  down move the highlight, Enter or a click picks, Esc closes.
- A topic picked joins it (`joinTopic`), a label
  is added (`setLabels`); a label chip's × removes it. Both are
  `edit_entities`' changes.
- The filter is `showMenu`'s (`ui/menu.js`), its `filter` option.

## Titles <a id="titles"></a>

Every entity's title is set by the host through `edit_entities`'
`{title}`, whatever its kind (`architecture.md#conventions`):
an empty title removes the `title` key, the card then shows in grey what
names the entity without one (`vault.md#titles`), and the file's name follows (`vault.md#filenames`). A synced event's new title waits to be pushed to
Google like any other edit of it.

- The pen right after a card's title and the thread header's
  (`#thread-rename-btn`, `ui.md#the-pen`), a click on the thread's title
  and F2 make the title editable in place (`renameEntity`
  → `editTextInPlace`, `ui/field.js`, which the topic header uses
  too). It starts with what names the entity, a title of its own or not
  (`vault.md#titles`), all selected. Enter or leaving it sends it if the
  text changed (whitespace runs, such as pasted line breaks, become one
  space), Esc cancels. The pushed `entity` renames the card, the thread
  header, and the chips and links that show the entity.
- The pen is hidden for an entity or thread the host can't write
  (`renderCardHead`, `renderThread`), and on a day card whose occurrence
  has its own title from Google, which isn't the recurring event's to rename.
- While a title is edited, nothing overwrites it (`renderCardHead`,
  `renderThread`, the topic header), and a thread card's head doesn't
  drag, so the mouse selects text.

## Topics <a id="topics"></a>

Topics are entities with the `topic` role (`vault.md#topic`); the
vault panel lists them and filters by them (`ui.md#vault-panel`).

- **Create**: the "+" on All Topics opens the New topic menu: the kinds
  of topics, the shipped blueprints (project, trip, home, car, pet, thing;
  `model/blueprint.js`, from the page's blueprints block, `page.rs`),
  each with its icon and what it has; Go to has each too. A pick
  (`addTopic`, `features/sidebar.js`) creates a topic in `Topics/`,
  named after its kind ("New trip"), with the block it starts with
  (`newTopicBlock`: its name,
  checks and labels, `vault.md#topic`); the topic becomes the filter,
  its page shows and its name opens in the header (`openNewTopic`,
  `features/header.js`).
- **Rename**: the pen right after a topic pill's name (`editTopic`), or
  the one right after its name in the vault header (`#topic-rename-btn`,
  `editTopicName`, which edits `#topic-name` in place,
  `panel.md#titles`), or F2 (`ui.md#the-pen`), each
  while the host can write the topic: the name
  becomes an input; Enter
  or leaving it sends the title if the text changed, Esc cancels. The
  pushed `entity` bumps `topics_rev`, so the header and the panel's
  topic chips follow (`renameTopicChips`, without rebuilding the
  cards).
- **Star**: the star at the start of a topic's pill, or Star in its
  menu (`toggleStar`, `features/topics.js`), sends `{starred}`;
  starred topics are listed first.
- **New here**: the first entry of a topic's menu, New's types
  (`newTypeItems`, `features/new.js`), each made in that topic rather
  than the selected one (`makeNew`'s `topic`, `#new-entries`).
- **Members**: an entity's row dropped on a topic pill or on the
  topic's row in the Documents lens (`ui.md#documents`), or a topic
  picked in a card's "+" menu (`panel.md#labels`), joins the topic
  (`joinTopic`, `{topic: {join}}`); the × on a topic chip of a
  card (`topicChips`) leaves it (`leaveTopic`,
  `{topic: {leave}}`). Only a pill is a valid target (`features/sidebar.js`),
  highlighted (`.is-drop-target`) while dragged over. A card's head dragged
  out of a thread joins a topic the same way.
- **Ask**: before the header's menu (`#topic-ask-btn`), in every lens: the
  newest conversation about the topic and no entry, in the panel, or an empty
  chat about it (`askAbout`, `features/panel/chat-view.js`, `#the-chat-view`), the lens
  staying; with a card's dot, titled with how many, while there are
  conversations about it.
- **The header's menu**: at the head's end, the pill's menu
  (`topicMenu`, `features/topics.js`), with Kind ▸ while the
  topic is a general project (`#blueprint`) and Link to…,
  which picks one as the "+" on its page does (`showLinkMenu`,
  `features/linked.js`), before its end. A right-click on the head opens
  it too (`menuOnRightClick`, `ui/menu.js`).
- **In the head**, in every lens, on one line: the name, a click on which opens
  the topic's page (`#topic-page`); Missing and Next with their counts
  (`#topic-checks`), each while it has any, which open it at that part; and
  before Ask what the topic is (`#topic-summary`), cut off first where there is
  little room: a trip's days, nights and route's places, at most four, while
  its days are open what its sketch says of them (`tripLine`,
  `model/trip.js`), another's first two facts with a value as their rows say
  them (`factText`, `features/facts.js`). All Topics and No topic have none.
- **Its end**: Done…, Sold…, Gone… or Died… in the topic's menu, its
  pill's or its header's, by its kind (`ends` of its blueprint), asks for
  the day, today at first (`askEnd`, `features/topics.js`), and sends
  `{ended: {on, as}}`, which archives the topic too; it keeps its items.
  Unarchive, in their place while it is archived, sends `{ended: null}`
  and takes both back. Its facts say how and when it ended
  (`#blueprint`);
  the sidebar folds archived topics under an "Archived" row
  (`toggleArchived`, not kept across restarts).
- **Delete**: the last entry of the topic's menu, two presses (the
  first says "Delete topic?"); the header's saves the description first:
  `delete_entity` (`deleteTopic`, `features/topics.js`), said with Undo
  once done, as a card's delete (`#structural-edits`). The host takes the
  topic out of every member (all writable and unchanged, or nothing is
  written) and moves its file to `.trash`, pushing the members as `entity`
  and the topic as `entity_deleted`; `onEntityDeleted` drops it and, if
  it was the filter, shows all documents.

### A topic's page <a id="topic-page"></a>

The Topics lens while a topic is picked (`ui.md#topics-lens`,
`features/lenses/topic-page.js`), from top to bottom; a part without content
isn't there:

- **The description**, the topic file's body, beside its kind's icon, edited
  with the pen at the end of its first line (`#topic-desc` via
  `bindDocContent`). It is loaded like a document while the page shows, and
  saved (`saving.md`) when the topic or the lens is left. A long one shows its
  first lines, then Show all; the pen shows all of it while it is edited. While it is empty and not being edited, "+
  Description" (`#topic-desc-add`) starts it, where the host can write the
  topic.
- **Its facts** (`#blueprint`).
- **Its own labels and links** (`vault.md#metadata`; `#topic-props`): its
  labels as a card's chips with × and "+", which offers labels only
  (`addChip`, `#labels`), and its links as chips with × and "+" that adds
  one as a transaction's does (`linkMenuChip`, `features/linked.js`), from
  the vault panel's filter without the topic itself,
  while the host can write the topic (`{labels}`, `{link}`). The
  label chips after the header's name are the filter's.
- **A trip's route** (`#route`), and while its days are open its **When**
  (`#when`).
- **How far it is**, a line: "documents 1 of 3 · steps 2 of 5", a trip's nights
  covered and journeys booked first, "nights 9 of 10 · journeys 2 of 3
  booked"; while a trip's days are open, what its sketch will need
  (`#route-gaps`).
- **Missing**, **Next**, **Documents** (`#blueprint`), **Money** and
  **Conversations**, two beside each other where there is room.
- **Money** (`moneyOf`, `model/topics.js`): the topic's transactions, those
  linked into it (`topicTransactions`, `model/bank.js`), transfers between the
  vault's accounts left out. Its head says how much of the budget is spent,
  over a bar, else the sum of the year of the newest transaction ("2026:
  −545.00"); under it the four newest, each opening its card, and Show in Bank,
  where the topic is the filter.
- **Conversations**: those with the assistant linked to the topic, the newest
  first, each opening in the panel, or beside the entry it is about too.

### A topic's blueprint <a id="blueprint"></a>

A topic's blueprint is its kind (`kindOf`, `model/blueprint.js`); without
one, or with one the app doesn't know, it is a general project
(`vault.md#topic`). What it asks for stands on the topic's page
(`#topic-page`; `features/blueprint.js`), and how much is missing and next
beside its name in the head (`#topics`). A general project gets another
kind from Kind ▸ in its header's menu, while the host can write it: the
shipped blueprints as New topic offers them (`#topics`), its own checked; a
pick puts its name, and the checks and labels it brings that the block lacks, into
the block (`withBlueprint`, `model/blueprint.js`, `set_topic`), keeping
what the block has. Another kind than project stays with its topic: once
set, the entry is gone. The kind's icon stands for the topic on its pill, its
group in Documents, its links and in Go to (`kindIcon`).

- **Its facts** on a line: how it ended, with its day, which a click
  changes; its owner, contacts as a contacts fact's (Responsible on a
  project and a trip); the shipped blueprint's in its order, set or
  not, then the topic's others (`factsOf`, `model/blueprint.js`), each
  with its label and its value, a dash while it has none. It is changed by
  its type (`features/facts.js`): a text or an amount typed in, by its
  pen, which shows on hover (`ui.md#the-pen`); a date, a trip's days (from
  and to; while they aren't fixed, what its sketch says of them: "Aug 2028
  · 4–5 nights · not set"; setting them opens Set the dates instead,
  `ui.md#set-the-dates`), or a pick from a menu (the vault's contacts,
  with a name typed that has none; the vault's calendars; a choice's
  values) by a click on its value, a faint line under it on hover, a
  chip's name in it still opening what it names. Enter or
  leaving the inputs writes the whole block through `set_topic`
  (`setTopic`, `model/structure.js`) if the value changed, Esc puts
  it back; empty removes the fact. The budget says what the topic's
  transactions have spent ("3,148.00 spent"). + Fact at the end adds one the
  blueprint doesn't name, while the host can write the topic: its name
  and value typed in, as a record's + Field (`newFactEl`), Enter writing
  it as text, Esc dropping it; a name the topic has a fact of already
  isn't written, that fact being changed with its own pen. A text that is an
  item's `@<id>` shows the item, a chip.
- **Missing**: what the topic's checks find (`checksOf`), each with the
  check that found it: first a trip's (`#route-gaps`); an expected
  document no entity meets yet, or none recent enough (`within`), with
  Find, a menu of the topic's entries
  whose pick is written into its `by`; a payment past its day that no
  transaction linked to what it is `for` pays; the transactions beyond the
  budget (`spentIn`: money out less money in of the topic's transactions,
  `topicTransactions`); an open task past its due day, which a click opens.
- **Next** (`nextOf`, `model/topics.js`), by day, what has none last, an
  overdue day in danger: the topic's open tasks, the payments it awaits, the
  next one of each of its recurring payments (`vault.md#recurring`) and its next
  event, of a day's a timed one first. What stands under Missing isn't there
  too. A click opens an item, but an awaited payment, which is none.
- **Documents**: every document the topic expects, met or not (a check
  while it has a pick and the checks find no gap of it, else a warning),
  with how to know one, the entries Find picked for it as
  chips (picks no longer in the vault left out), each with × while the host
  can write the topic, which takes the pick off again (its `by` without
  it, `set_topic`), and Find (`documentRows`).

A part one types in or presses isn't drawn again until it is left
(`drawRows`, `ui/field.js`).

### A trip's route <a id="route"></a>

A trip (a topic of the `travel` blueprint) shows its route on its page
(`features/route.js`): the trip as its nights, home
at both ends, named in their tooltips (`routeOf`, `model/trip.js`).

- **Dated**: while its dates are set (the Days fact), the route comes
  from the trip's events. Every night from the first day to the last is
  covered by a stay, or by a journey that runs over it. A run of nights
  at one place is a **stop**; a night without a stay is where the trip was
  the night before (its stay's place, or where a journey arrived
  since), else where the next one leaves from. Journeys with no night
  between them, or only a layover's (`type: layover`), are one **leg**,
  each a part of it, a via where they meet, the leg running over the
  layover's night; a layover without a journey on both sides covers its night
  as a stay does. A change of place without a leg is a leg missing: between two stops, a
  leg leaving from elsewhere than the trip is, one arriving elsewhere than
  the next stop, home at both ends too (a place not known differs from
  none). Each night and each leg is booked, planned
  (`status: tentative`) or missing; a stop with some nights missing says
  how many have a stay ("2 of 3").
- **Sketched**: while the days are open, the route is the sketch's
  (`vault.md#topic`): a stop per stop, its nights guessed ("~6 nights",
  "2–3") and its note under it; a leg per journey there (over night, it takes
  a night) and the journey home, its means guessed ("flight?").
- **Drawn as the nights**: a stop as wide as its nights, an overnight leg
  as wide as its night; the legs share at most a quarter of the strip, so
  it keeps to one line at any width and any number of stops. Along a
  stop's foot a cell per night: booked (ink), planned (faint), missing
  (danger), sketched (a line, a range's maybe faded); a leg's line solid
  while booked, dashed while planned, dashed in danger while missing, dotted
  while sketched, an icon per part by its means and a dot where they meet.
  Under a stop its days ("Fri 07/09 – Thu 07/15"); under a leg "not
  booked" while planned, else its vias ("via Frankfurt"), how long it takes
  or its means, and "no journey" while missing. Each part says less as it
  narrows (container queries, `topics.css`): a stop its days short
  ("9–15"), then its name or its nights alone; a leg its words, then all
  but its first part. Its tooltip says the rest, a leg's parts with their
  times (`tripSummary`).
- **A click** on a stop selects its first stay and keeps the Timeline to
  its weeks (`showWeeks`, `ui.md#timeline`); on a leg of more than one
  part, its parts, their cards in the panel as a day's events in the
  calendar's, the first focused (`selectLeg`, `#panel-state`), under the
  calendar lens the first one's day; on one of one part, that part.
  The part the panel shows is marked. A gap, a stop without a stay or a
  leg missing, opens the menu that fills it (`#route-gaps`).
- **Where the trip goes on** at a place, at a via or at the stop between
  two legs, it leaves in the zone it arrived in, and an activity at the
  stop is in that zone; the parts of a leg meet at the same place
  (`meetings`). A leg that doesn't says "zones differ" or "places differ"
  in danger, its tooltip which (`issueText`: "Zones differ in Davao:
  arrived in Manila time, leaves in Berlin time"); a stop with an activity
  in another zone says it in its tooltip. Stays are whole days, without a
  zone. The ends' zone buttons on the cards say it too (`#trip-fields`).
- **The sketch, edited in place** while the host can write the topic: a
  click picks a stop or a leg, edited in a line under the strip. A stop's
  place, nights (a number, about one `~6`, a range `2-3`; what reads as
  neither isn't written) and note, each by itself; Add a stop after it;
  Remove. A leg's means, each a menu of the others with Remove; Via, one
  more part with no night between; Over night for the journey to a stop. An
  empty sketch offers Add a stop. Each edit writes the whole block through
  `set_topic`, from the block the host last pushed.

An event of the route says on its card what it meets there
(`#trip-fields`).

### A trip's gaps <a id="route-gaps"></a>

While its dates are set, what a trip lacks (`tripGaps`, `model/trip.js`)
is listed under Missing in the order of its route, by the check that finds
it (`vault.md#topic`), each with what acts on it:

- **Nights** (`nights`): a run of a stop's nights without a stay ("No stay
  in Berlin", "the night of 07/17"), with Add; an event of the trip outside
  its days (Days), which a click opens.
- **Journeys** (`journeys`): a change of place without a leg ("No journey from Hamburg
  to Berlin"), with Add; a part planned ("Train Hamburg → Berlin not booked"),
  or the open task linked to it, named instead ("Book the train"), which a
  click opens; parts that don't meet, or a zone not the one arrived in
  ("Zones differ in Frankfurt"), which open the part that leaves.
- **Tickets** (`tickets`): an event with a `booking` but no document
  linked to it or from it (a confirmation, a ticket), which a click opens.
- **ID documents** (`id-documents`): a traveler's ID document (`#id-documents`) that
  runs out before the trip's last day, or while its days are open before
  its sketch's window ends ("Maya Yahnek's passport runs out 07/12/2027,
  before the trip ends"), which a click opens on the holder's card, its
  row saying so too (`#id-documents`); or the open task the document
  links to, named instead ("Renew Maya's passport"). The Travelers fact's
  chips say it too: a check where a traveler's documents all hold, a
  warning where one runs out first, each document in the chip's tooltip
  ("Passport, to 04/30/2031"). Whether a trip needs a passport at all, and
  how long past the stay, isn't checked.

How far it is: its nights covered by a stay or a leg that runs over them,
its legs booked, missing ones counted, and of the travelers with ID
documents those whose documents all hold ("nights 9 of 10 · journeys 2 of 3
booked · ID documents 1 of 2"). While the days are open nothing is missing yet; the line says what
the sketch will need ("Once the dates are set: about 5 nights to cover, 3
journeys to find.").

**Add**, on the route (a stop without a stay, a leg missing), on a Missing
row and on a gap's row on the Timeline (`ui.md#timeline`), opens one menu
(`fillGap`, `features/gaps.js`) under what is missing ("No stay in
Berlin"):

- **New stay…** or **New journey…** first: a new event with what is missing
  filled in (`makeNew`, `#new-entries`), in the trip and its calendar: a stay at
  its place for its nights; a journey between its places on its day, a
  day only.
- **Mark as layover**, for a single night: a layover at its place for that
  night at once (`create_entity`), booked, in the trip and its calendar,
  and its card shows; the route takes it into the leg around it.
- **At that time**: the events outside the trip on the gap's days (a journey's:
  the day before to the day after), by their starts.
- A filter over them, which also finds any other event outside the trip by
  its title ("Other events").

A picked event joins the trip (`{topic: {join}}`); if it says no part of a
trip, it becomes the gap's (a stay, a journey, `edit_entities`), and of
that kind it takes the place, or from and to, it lacks. Its card shows, to
finish there (its journey, its zones).

### When <a id="when"></a>

While a trip's days are open, its page has When under the route
(`features/when.js`): the days the trip could take (`whenOf`,
`model/when.js`). Its head names the sketch's window and length ("Tue
08/01 – Thu 08/31 · 4–5 nights"); a sketch without a window says so. Then
Change… and + Lane (below).

- **The window's days** in columns, a Monday's date over its week (the
  month's name on its first), a line down each week.
- **A lane per thing that limits them**: the block's `lanes`
  (`vault.md#topic`) in their order, then each traveler's work calendar
  not among them ("Alex's work"). A lane's name opens its menu (below);
  in a trip that can't be written, what it comes from in the panel. Its
  spans lie on its days, each with its title and days in its tooltip; an
  event's opens it, one typed in its menu:
  - **can't**, hatched: a calendar's all-day events (a timed one limits no
    day), one event, or spans typed in, counted `cant`; with `only`, the
    window's days outside its events ("after Summer break");
  - **worse**, tinted, and **a reason to be there**, a star with its
    title after it;
  - in a work calendar a day off is a reason (it costs no leave), a remote
    day worse, its other events as the lane counts them.
- **Fits**, the last row: a window per stretch of days no hatched span
  touches that holds the sketch's fewest nights, as long as the sketch
  allows there, placed to hold the most reasons, then the fewest worse
  days, then the fewest workdays, then the earliest; lettered A, B, …. The
  one chosen (the first at first) is filled, its band shading the lanes; a
  click chooses another. The tab counts them.
- **The windows**, as rows to choose with a radio: the letter, the days and
  the nights; why ("Duluth folk festival · after Team offsite, before
  Lisa's school": the reasons in it, the worse days, the hatched spans
  around it); and at the end what it costs each traveler with a work
  calendar: the workdays, Monday to Friday, from its first day to its last
  that are neither off already nor remote, and those that are ("Alex: 3
  workdays · 1 off, 1 remote").
- **Set the dates A** opens Set the dates with the chosen window's days
  (`openSetDates`, `ui.md#set-the-dates`), saying what it then proposes ("then
  proposes 2 planned stays, 5 planned journeys, the days off · nothing is written
  before Apply"). None fitting says so instead.

Each edit writes the block through `set_topic` (`setTopic`):

- **Change…** (Add a window, without one), in words with no pen: an edit
  line under the head with the window's first and last day and the
  length (`n`, `~n`, `n-m`), each written by itself on Enter or leaving
  it (the sketch's `window` and `nights`); Done closes it.
- **+ Lane**: **A calendar…** (the vault's calendars; one left out comes
  back in its place), **An event…** (the window's events outside the
  trip, a filter finding any other: `eventMenu`, `features/gaps.js`), or
  **Days typed in…**, a lane named in the edit line, the keyboard its
  icon (a calendar's and an event's is the calendar), then its first days
  (from, to and a note; Enter or Add). Each counts `cant` at first.
- **A lane's menu**: Open the calendar or the event; how its days count
  (a work calendar's other days; `only` a calendar's or an event's; a
  lane typed in sets it for all its days); Rename, in the edit line;
  Add days, for one typed in; Leave out: a work calendar's stays listed,
  `none`, any other goes.
- **A span typed in**, its menu: how it counts, by itself; Edit, its days
  and note in the edit line; Remove.

## Membership and structural edits <a id="structural-edits"></a>

Membership is edited, and entities deleted, by the host, never on the page
(`panel.md#saving-structure` explains why). Each edit is a typed command
(`api.md#structure`) sent through `structureCall(cmd, args,
select)`; once it is answered, `select(id)` (the answer's `id`) is applied
through **`commitThreadChange({ selected_entity, selected_thread })`**,
which publishes it with a bumped `cards_rev`; `renderPanel` takes it
from there. By then the host's pushes have already updated `entities` and
`threads` to what is on disk. After a failure the current selection is
kept. Either way, an entity or thread that no longer exists is dropped
from the selection. The edits:

- **Add to a thread…** (the card's menu, Thread ▸, a thread picked), or
  **a drop on the thread panel** (`#thread-messages`):
  `joinThread(doc_id, thread_id)` sends `join_thread` (nothing, if
  the entity already is a member) and selects the entity in the thread, so
  its new card appears, focused, in its date position.
- **New thread with…** (the card's menu, Thread ▸, the card the target and
  the entity picked), or **a drop on a standalone entity's card**
  (`#doc-content`): `createThread(target_id, dropped_id)` sends
  `create_thread` with
  the target's title and both entities as members; the thread's topics
  are theirs. The host
  (`Index::create_thread`) builds the thread with `Document::create`
  (`thread: {}`, `created: {}`, a fresh UUIDv7, dated now), writes it as a
  new file with its generated name (`filename::generated_name`) in the
  target's folder, never over an existing file, and adds both members. The
  target is then selected in the new thread. Dropping an entity on itself
  does nothing; an entity already in other threads just gains one more.
- **Remove from thread** (the card's menu, Thread ▸, on cards shown as
  members of the open thread): `leaveThread(doc_id,
  renderedThreadId)` sends `leave_thread`. The host (`Index::leave_thread`)
  removes the thread from the entity's `message.threads` (dropping an empty
  `message` role); if fewer than two members are left, the remaining one
  leaves as well and the thread's file moves to `.trash/` (`Index::trash`).
  The selection that follows, computed by `selectionWithout(doc_id,
  thread_id)` from the thread as it is before the request:
  - **thread dissolved** → `selected_thread = null`, and the remaining
    entity is selected, so it's shown standalone;
  - **thread still there** → it stays selected; if the removed entity was
    the selected one, its neighbor in thread order (the next member, else
    the previous one) is selected instead, otherwise the selection stays.
- **Dragging a card out**: in the thread panel, a card's head is
  draggable. Its drag carries the entity's id as `text/plain`, like an
  entity's row (so a drop on a topic pill, or on a topic's or thread's
  row in the Documents lens, joins that), and the thread it is shown in as
  `application/x-avelor-thread` (`MEMBER_DRAG`). The rest of the Documents
  lens (`#lens-documents`) and the Timeline lens (`#lens-timeline`) accept
  only such drags (`takeMemberDrops`, `ui/dropzone.js`), highlighted
  (`.is-drop-target`) while dragged over; a drop there calls
  `leaveThread`, exactly as Remove from thread does. Both card panels
  ignore them, so a card can't be dropped back into its own thread.
- **Delete button** (`data-cmd="delete"`, enabled when the entity's
  `deletable` is set: it has a file, and the file isn't read-only). Two
  clicks, no dialog, as every two-click confirm of the page (`armedButton`,
  `ui/confirm.js`): the first arms the button (`[data-armed]`, filled red,
  "Delete?" beside its icon), which disarms after 3 s or when the
  pointer leaves it; the second calls `deleteEntity(doc_id,
  thread_id)`, as a group of its own (`newGroup`), and once it is done the
  status bar says so with Undo, which brings the entity back and shows it
  (`informUndoable`, `ui.md#status-bar`). A card being edited is saved first (the save reaches the host
  before the delete, so a failed delete loses no edit), then `delete_entity`
  is sent. The host (`Index::delete`) dissolves every thread the entity
  leaves with fewer than two members, as Remove from thread does, then moves
  the entity's file to `.trash` unchanged, a task's subtasks before it in the same
  step (all of them, or nothing is written), which the status bar counts — a restore brings it back as it
  was (`vault.md#trash`), but a dissolved thread stays dissolved. The
  selection follows `selectionWithout`; a deleted standalone entity leaves
  the panel empty. `onEntityDeleted` forgets the id everywhere (`entities`,
  `threads`, the save state of `saving.md#dirty-state`) and lowers the
  vault's file count.

Both drop targets of the card panels are wired through the same
`attachDropZone(containerEl, onDrop)`; while dragging, the panel's last
card is highlighted (`.is-drop-after`) as the drop target. A drag a
target inside the panel takes (an image on a contact's face,
`ui.md#faces`) isn't theirs.

## A card's fields <a id="field-edits"></a>

A card's details block edits them in place while the entity is `writable`
(`taskFields`, `docTypeField`, `features/panel/details.js`); a read-only
one shows them as text:

- **Status**: the segmented buttons of `TASK_STATUSES` (To do, In
  progress, Waiting, Done); a status the page doesn't know presses none
  and shows as text after them. A click writes it.
- **Due**: a date input, then when that is from today (with the time of a
  due date that has one), the Overdue tag and an × that removes it. A new
  date keeps the time of day of the old one.
- **List** (a task's, once the vault has a task list): a button that opens
  those not read-only in Google, and None (`taskListMenu`), until Google has
  the task; then, and on a subtask, which goes with its parent, a chip that
  selects the list. Beside it what becomes of a change (`access`).
- **Subtask of**: a chip that selects the task it is a subtask of.
- **Assignee**: typed in, "Nobody" while there is none; a contact of the
  vault (`@id`) shows its name and stays the contact until the text is
  changed. Empty removes it.
- **Done**: when the task was marked done (`task.done`), shown only.
- **Date** (any entity's but an event's, whose start it is): its day
  typed in (`dateField`), a scan's or a mail's wrong date corrected; a
  time of day it has is kept. Through `edit_entities`' `{date}`; as text
  while the host can't write the entity. An undated document's is behind
  + Field.
- **Author** (a document, `document.author`): typed in as the Assignee
  is (`contactField`), "Unknown" while it is empty, picked from + Field;
  through `edit_entities`' `{fields}`; a chip while the host can't write
  it.
- **From** and **To** (a document, and a message that isn't a mail, a
  letter or a document in a thread: `message.sender`,
  `message.recipient`): as the Author, under it, each through `edit_entities`' `{fields}`, into the
  message block it has; a document without one, a scanned letter outside a
  thread, has them behind + Field too, the first one typed in making its
  block (`vault.md#message`).
- **A bank account's Bank, Number and Holder** (`bankAccountFields`,
  `vault.md#bank-account`): typed in, the holder as the Author is, each
  through `set_bank_account` (`setBankAccount`, `model/structure.js`),
  an empty one removing it; its balance is the statements'.
- **Type** (a document, and a mail: `document: {type}` beside its
  `email` block, its kind a mail's still): typed in, with the types the
  vault's documents and mails use offered (`#type-list`); empty removes
  it, a mail's block with it when nothing else is in it, and it is behind
  + Field while empty. A document's icon follows.
- **A contact's fields**: `#contact-fields`.
- **A list's items** (`listFields`, `vault.md#list`): a list of texts as a
  contact's emails are, written whole as `list.items`.
- **An event's Type** (`eventTypeField`, `features/panel/trip-fields.js`):
  Event, or a trip's Journey, Stay, Activity or Layover, segmented; a
  trip's kind turns a plain event's card to its trip fields
  (`#trip-fields`), Event back (`type` removed; an event in a trip still
  shows them). The vault's own field, so also where Google keeps the event
  as it is.
- **A plain event's times, where and status** (one that isn't a trip's
  event, `#trip-fields`, nor a recurring one; `plainEventFields`,
  `features/panel/event-fields.js`): Starts and Ends, each a day, a time
  and its zone as a trip's are (`#trip-fields`): an empty start time makes
  it an all-day event, the end then its last day, a time typed into it a
  timed one of an hour; a new start keeps how long it takes. All day, a
  check on a line of its own above Starts, does the same: checked its
  first day only, unchecked 9:00 to 10:00 on it. Where, typed
  in, empty removing it. Status, Confirmed or Tentative (`statusField`); a
  cancelled one shows it as text. Schedule (`eventScheduleField`,
  `features/panel/schedule-field.js`): Once, or every Day, Week (then its
  days, any of them), Month or Year on the start's date, ending never,
  Until a day typed in or after a number of Times; a timed one repeats in
  its zone (`tz`, this PC's if it had none), and a schedule the field
  doesn't write (an interval, a month's weekday) shows in words. A
  recurring event's times are its first occurrence's and move them all; on
  a day card the occurrence's own When stays above them. Each writes by
  itself through `edit_entities`, an end before its start refused
  (`api.md#structure`).
- **Work** (an event in a work calendar, one whose `work-of` names whose
  it is, `vault.md#calendar`; set on its account's pane,
  `accounts.md#account-panes`): Off or Remote, segmented buttons
  (`workField`); another value of `work` (`vault.md#event`) presses none
  and shows as text after them; an × makes it neither (a meeting, say). A
  click writes it. Read-only, it shows only with a value.
- **A recurring payment's fields** (`#a-recurring-card`): typed in, the
  period a segmented button; each writes the whole role through
  `set_recurring_payment` (`setRecurringPayment`), an empty Until, Varies by or
  category removing its key.
- **A topic's facts** (`#blueprint`): edited in place under the lens
  header, each writing the whole block through `set_topic`.
- **A trip event's fields** (`#trip-fields`): each written by itself as
  an `{event: {…}}` change.

A field writes when Enter is pressed or it is left, if its value changed;
Esc puts back what it held (`editField`, `ui/field.js`). A date input's
change fires for every digit typed, so it isn't what writes. Each edit of
a title, the labels, the link, a topic joined or left, a task, a type, an event's Work or a trip event is one `edit_entities`
for the one entity (`editEntity`, `model/structure.js`). It
publishes no selection, nor do the labels, the link, a document's topics and a recurring payment's fields, so the cards aren't rebuilt: they follow the entity's push (`refreshCardChips`). That draws every row of a block anew but the one
that is typed in, which stays until it is left, so what is typed and the
caret stay, or pressed, until its click has run (`drawRows`,
`ui/field.js`). The other inputs of a row that stays take what the host
changed: a new start's end shows its day while one is at the end's time. A
button that had the focus gets it back, and so does one whose menu was
open meanwhile, once the menu closes (`ui/menu.js`). The topic's blueprint is drawn
the same way, a row per fact (`#blueprint`). What a field writes starts
from the entity as the host last pushed it, not as it was when the field
was drawn.
An entity the host skipped because its file changed outside the app opens
the conflict dialog (`saving.md#the-dialog`); any other skip is reported
in the status bar.

The dashboard's Tasks card sets a task's status the same way, by dragging
it to another column (`ui.md#dashboard`).

### A contact's fields <a id="contact-fields"></a>

`contactFields`, `features/panel/contact-fields.js`; the fields are
`vault.md#contact`'s. Circle always shows; Called, Work, Email, Phone,
Address, Birthday and IBAN show while they hold something, whatever the
circle.

- **+ Detail** offers the others, under the circle that keeps each: Other
  email and phone; Known the address, what they are called and work; Close
  the birthday and the IBAN; Household the ID documents
  (`#id-documents`). A pick shows the field and leaves the contact in its
  circle. As with + Field, one picked shows empty until the panel shows
  another entry, and so does one emptied on the card.
- **Circle** is Household, Close, Known or Other, Known removing the key.
  An organization is Known or Other; one its file puts elsewhere shows that
  too, until it is moved. It is offered no Work and no Birthday.
- **Work** is the organization, typed in as a task's assignee is
  (`contactField`, `ui/field.js`), and the role. An organization that is a
  contact of the vault (`contactOf`, `ui.md#people`) has its face before
  it, which selects it.
- **Email, Phone and Address** are a list each (`textListField`,
  `ui/text-list.js`): each typed in, Enter adding an empty one after it,
  Backspace in an empty one removing it, x removing one, + Add one at the
  end; written whole, empty ones left out. Each has a label or + Label, a
  menu of mobile, home, work, one typed in its box, and No label.
- **IBAN** loses its spaces and is written in capitals. It and each email,
  phone and address have Copy (`copyButton`, `ui/clipboard.js`).

They are written through `edit_entities`' `fields` (`contact.email`, ...),
an empty value removing its key. The type is in the card's head and stays
as it was made (`#new-entries`).

### A contact's ID documents <a id="id-documents"></a>

The card of a contact that holds ID documents (`vault.md#id-documents`) has
a part for them, before its editing toolbar
(`features/panel/id-documents.js`): its head, "ID documents", what models
read of them by the contact's classification ("Private · numbers to local
models only", a cloud model getting each number as a placeholder; "local
models only" for a local contact, "no model" for a sealed
one; `assistant.md#context`) and + ID document. Then a row each, its
type's icon and the type ("Passport", `idDocumentType`,
`model/id-documents.js`) over:

- the number, Copy putting it on the clipboard ("Copied" for a moment); a
  type's own fields in words ("class C", "biometric",
  `idDocumentExtras`), the issuer and the country;
- what it is linked to, a chip each that selects it, x unlinking it;
- at its end the expiry ("to 09/02/2027", "ran out" after it), under it
  "runs out in 30 days" once 90 days are left (`idDocumentState`), else
  when it was issued;
- one that runs out before a trip its holder travels on ends (a trip not
  over whose `id-documents` check finds it, `#route-gaps`; `tripsShortOf`,
  `model/trip.js`): the warning for its icon, the soonest trip and the
  task it links to ("Runs out before Summer with Oma 2027 ends 07/18/2027
  · Renew Maya's passport, due 03/15/2027"), and at its end Open, which
  selects the task, else the trip.

While the host can write the contact a click on a row opens its fields
under it, another closes them: the type (the app's offered as it is
typed), number, country, issued, expiry and issuer, each written by
itself on Enter or leaving it; Link…, a menu of the vault's documents,
tasks and emails, newest first, a filter finding any; Remove, which asks
first ("Remove?"); Done.

+ ID document, and + Detail for the first one (`#contact-fields`), offers
the types (ID card, Passport, Driving licence, Residence permit, Visa), or
one typed in: an item with a new id, its fields open. Every write is the contact's own fields by path
(`edit_entities`' `fields`, `vault.md#record`): `id-documents.<id>.<key>`,
the item itself to remove it, the whole list for the first one.

### What the vault holds of a contact <a id="contact-parts"></a>

A contact's card has these parts before its editing toolbar, after its ID
documents, each while it has something
(`features/panel/contact-parts.js`). They read the whole vault, whatever
the vault panel's filter shows, by the rule the People lens counts with
(`ui.md#people`; `entriesOf`, `model/people.js`):

- **People**, of an organization: the persons whose `org` names it
  (`peopleOf`), by name, with the face and the role.
- **Next**: the events that name the contact and are on or come within a
  year, the three soonest, a recurring one by its next occurrence.
- **In the vault**: how many entries name it, how many of each kind, and
  the newest three up to now with their day. A transaction is an entry, a
  payment here.

A row's name selects what it names.

### A trip's event <a id="trip-fields"></a>

An event that says what part of a trip it is (`event.type`,
`vault.md#event`), or one in a trip (a topic of the `travel` blueprint,
`isTripEvent`, `model/trip.js`), shows its trip fields in place of when,
where and the status (`tripFields`, `features/panel/trip-fields.js`); a
recurring event keeps its own. While the host can write it:

- **Type**: Event, Journey, Stay, Activity or Layover, a segmented
  button (`eventTypeField`, `#field-edits`); an event in a trip that is none
  presses Event. The card's icon follows
  (`docIcon`, `ui/icons.js`: a journey's by its means, a stay a bed, an
  activity a ticket, a layover an hourglass).
- **State**: Planned (`status: tentative`, it holds the days in the
  calendar) or Booked (`confirmed`).
- **A journey**: its **By** (flight, train, bus, ferry, car) as icons;
  **From** and **Leaves**, **To** and **Arrives**: a place typed in, the
  places of the vault's trip events offered (`tripPlaces`), then a day
  and a time in that place's time zone, the zone named by its city
  ("Chicago time"), a button that opens the zones' menu (this
  PC's and those the trip events use, then every other, a filter finding
  one), in danger while its trip's route finds the zone isn't the one the
  trip arrived in, its tooltip saying so (`zoneIssuesOf`, `#route`);
  Arrives also says how long it takes ("8 h 15 min"). The start is
  meant in `tz`, the end in its own if it has one
  (`end-tz`). Its **Booking**, its reference.
- **A stay**, **a layover**: its **Place**, and its **Nights**: the first
  night's day and the day it ends, the morning after the last (an all-day
  end is excluded), and how many.
- **An activity**: its **Place**, and when it starts and ends, in the
  place's zone.
- **Where**: the address, `location`.

Each writes by itself (`editEntity(id, {event: {…}})`); the times
and Where are every event's (`timeFields`, `whereField`,
`features/panel/event-fields.js`). A time goes
with its zone: a new start keeps how long the event takes (the end moves
with it); another zone keeps an end's wall time there, and a journey's
arrival keeps the zone it had; a place named that had another zone moves
its end to that zone (`placeZone`: the zone the latest trip event naming
it had). A planned journey may be a day only: it has no zone, its arrival no
time; a time typed into its start makes it a timed event of an hour,
clearing that time a day-only one again. While the host can't write it,
the fields show as text; in a calendar read-only in Google, planned or
booked, the times and Where do, and a place named keeps the event's
times. Its calendar moves as a plain event's does (`#cards`).

After the calendar, **Meets**: where the event is on its trip's route
(`#route`, `routeSpot`), a journey its leg ("Springfield → Hamburg ·
leg 1 of 3, part 1 of 2 · the night of 07/08", the night it runs over
itself), a stay its stop and its nights; none for an event the route
doesn't take, an activity or one outside the trip's days.

## Saving structural edits <a id="saving-structure"></a>

Structural edits are saved the way content is (`saving.md`): the vault
file is the source of truth, a file is written only when something in it
changed, and the host answers with what is now on disk. They differ in who
applies the edit:

| | Content (`saving.md`) | Structure |
|---|---|---|
| The page sends | the full body (state) | an intent: `create_thread`, `join_thread`, `leave_thread`, `edit_entities`, `delete_entity`, … |
| The host writes | `Index::save_content` → `Index::save`, only if dirty (`saving.md#messages`) | the matching `Index` op → the same `Index::save`; deletes move the file (`Index::trash`) |
| The host answers | `ok {source, html}` with the saved source | `entity` / `entity_deleted` per changed entity, then the command's answer |
| Stale-reply guard | `editSeq` (`saving.md#staleness`) | none needed: nothing is applied optimistically; the answer only says how to select |
| On failure | an error answer; the document stays dirty (`saving.md#messages`) | an error answer, shown in the status bar; the page shows whatever the host pushed, so it never shows unsaved structure |
| File changed outside the app | `ok {conflict: {id, changed}}`, nothing written (`saving.md#the-dialog`) | the same, and the dialog offers only Use theirs (`saving.md#the-dialog`); `edit_entities` names the entity among those it `skipped` instead, and writes the others |

- **The host owns the rules.** Edits span files (a dissolve rewrites another
  member and removes the thread's file), so the rules live in av-vault where
  they are unit-tested, not in the page. Each op works on any entity,
  built on a property every entity has (`architecture.md#conventions`).
- **Validate, then write.** Every entity an edit will rewrite must be
  writable (`Entry::is_writable`: has a file, not read-only, an entity's
  by `vault.md#files`), and a deleted one deletable (`Entry::is_deletable`: broken
  frontmatter is fine, the file isn't rewritten), before anything changes; otherwise nothing is written and the
  error is `NotWritable`. Each file to rewrite must also be as the app
  last read or wrote it (its `FileStamp`, `saving.md#the-stamp`); a
  changed or deleted one makes the edit a `SaveOutcome::Conflict` that
  writes nothing. A trashed file isn't checked: it moves unchanged, so
  nothing is lost. A save that still fails (I/O) restores that entity's
  in-memory roles and envelope, so the index keeps matching the disk. A
  multi-file edit that fails part-way stays part-way: what was written is
  recorded (`vault::Changes`) and pushed
  (`architecture.md#vault-edits`).
- **Content and structure share the file.** `Index::save` writes the
  frontmatter together with the host's last saved body, so a pending
  content edit in an open card isn't lost: the next content save writes
  it along with the new frontmatter.

## What the host sends <a id="host-pushes"></a>

`app.rs` sends every indexed or written entity as the `entity` event,
one shape for every kind (`post_entity`); the page sorts it by its derived
type (`kind`, `Document::kind()`):

- `topic` → `onTopic` (the sidebar; its description is loaded and
  saved like a document),
- `thread` → `onThread` into the page's `threads` Map, which
  the Documents lens reads for a thread's row,
- everything else → `onDocMeta` into `entities`, as `entityOf` makes it
  (`model/entities.js`: its dates as Dates, whether it is all day): an entity's rows in the
  Documents lens, including thread members, emails, and conversations.

The sidebar's per-topic counts are derived on the page,
never sent: `renderSidebar` counts the `entities` entries whose `topics`
list the topic, re-rendered at most once per frame
after any `entity` or `entity_deleted` event. So every structural edit, and
every indexed entity, keeps them current. The content load and save
messages are keyed by an arbitrary `doc_id`, so any number of cards load
and save their bodies at once.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| D1 | Open | an entity's row in Documents → `selectDocument` (`features/selection.js`) → `openPanel`, `selected_entity` / `selected_thread` → `renderPanel` (`features/panel/panel.js`) → `panelMode` | — | one card, or the thread's cards |
| D3 | Edit | the content's pen (if `editable`) → `setCardEditMode` | — | one card in edit mode at a time; the pen again or Esc leaves |
| D5 | Delete | card delete, two clicks within 3 s → save first → `deleteEntity` | `delete_entity` → `Index::delete` (dissolve threads, move to `.trash/`) → `entity_deleted`, changed members as `entity`, the answer | neighbour selected (`selectionWithout`) |
| D6 | Labels | card "+" → `addChip`'s menu: a label in use or "New label", Enter or a click; a chip's × → `setLabels` | `edit_entities {labels}` → `entity` | the card's chips follow |
| D8 | Task for a card | the card's Task → `openTaskTab`; + Task → `newTaskFor`, + Subtask → `newSubtask` → `makeNew('task')` | `create_entity`, a task `linked-to` the card, or a task's `subtask-of` it → `entity`, `ok {id}`; `set_editing` | the task's card over the card, its title being typed, the Tasks tab listing it; left, the card shows again |
| D9 | Link | the card's Link → `openLinkedTab`; a result's click or Enter → `addLink` | `edit_entities {link: {add}}` → `entity` | the card's chips and the tab follow |
| D10 | Unlink | × on a link chip or a Linked tab row → `removeLink` on the entity holding the link | `edit_entities {link: {remove}}` → `entity` | the last one removed, the key goes |
| D11 | Follow a link | a link chip, a Linked tab row, or an `id:` link in a preview or a reply (`openLink`) → `selectById` | — | the entity, thread, topic or transaction selected |
| D12 | Rename | the pen in a card's head or the thread header → `renameEntity` → `editTextInPlace`; Enter or blur | `edit_entities {title}` → `entity` | the card's head, the thread header, chips and links follow; the file keeps its name |
| D13 | A task's field | a Status button; the Due input or the Assignee typed in, Enter or blur; the Due × → `editEntity(id, {task: {…}})` | `edit_entities {ids: [id], change}` → `Index::edit_entities` (done also writes `task.done`) → `entity`, `ok {changed, skipped}` | the card, the lenses and the dashboard follow; the field keeps the focus; a skip as `changed_outside` opens the conflict dialog |
| D14 | Type | the Type typed in, Enter or blur → `editEntity(id, {type})` | `edit_entities` → `entity` | the card's icon and the rows' follow |
| D15 | A transaction's link | a transaction's row in the Bank lens → `selectTransaction`; its card's "+" → a pick, or × → `setTransactionLink` | `set_transaction_link {id, transaction, link}` → `Index::change_transaction_link` → `entity` (the statement) | the card's link and topics, the lens's Linked to |
| D16 | Not a transfer | a transfer's card → Not a transfer, twice (`armedButton`) → `unpairTransfer` | `unpair_transfer {id, transaction}` → `Index::unpair_transfer` → `entity` (both statements) | both halves in In and Out again |
| D17 | A transaction's recurring payment | a transaction's card → its Recurring payment "+" → a recurring payment, or ×; a recurring payment's card → an occurrence's ×, Not in it's "+" or Add those that fit → `setTransactionRecurringPayment` | `set_transaction_recurring_payment {transactions, to}` → `Index::set_transaction_recurring_payment` → `entity` (the statement) | the row's icon and chip, the recurring payment's occurrences follow |
| D18 | New recurring payment | the Recurring payment menu's New recurring payment → `newRecurringPayment` | `create_recurring_payment` → `entity`, `ok {id}`; then `set_transaction_recurring_payment` → `entity`, one step | its card shown as a new one (`openNew`), the transaction in it |
| D19 | A recurring payment's fields | a recurring payment's card: a field typed in, Enter or blur; a period; Take it → `setRecurringPayment` | `set_recurring_payment {id, recurring_payment}` → `entity` | the card's sum, fields and occurrences follow |
| D20 | A trip event's field | a Type, State or By button; a place, day, time or booking typed in, Enter or blur; a zone picked → `editEntity(id, {event: {…}})` | `edit_entities` → `Index::edit_entities` (a new start also the entity's `date`; a recurring event's times refused) → `entity` | the card, the lenses' rows and icons follow; a synced event is pushed by its next sync |
| D21 | An event's Work | an Off or Remote button, the × → `editEntity(id, {event: {work}})` | `edit_entities` → `Index::edit_entities` → `entity` | the card follows; `work` stays the vault's, not Google's (`calendar.md`) |
| E1 | Show a thread | select a member → `threadOf` → `renderThread` | — | members by date, then id; focused and scrolled |
| E2 | Join | Add to a thread… in a card's menu, a thread picked; drop a row on `#thread-messages`, or a row or card on a thread's row in Documents → `joinThread` | `join_thread` → `entity` | card appears in date position |
| E3 | Create a thread | New thread with… in a card's menu, an entity picked; drop a row on a standalone card → `createThread` | `create_thread` → `Index::create_thread` writes a `thd` beside the target → `entity` ×3 (the thread, its two members) | target selected in the new thread |
| E4 | Leave | Remove from thread in the card's menu, or the card's head dropped on the Documents or Timeline lens → `leaveThread` | `leave_thread`; below two members the thread file goes to `.trash/` | selection per `selectionWithout` |
| E5 | Switch thread | a chip in the threads line of a card in several threads → `switchThread` | — | that thread shown, the entity still selected and focused |
| C1 | Create a topic | "+" on All Topics → the New topic menu → a kind → `addTopic` → `structureCall('create_topic', {title, topic})` | `Index::create_topic` in `Topics/` → `entity`, `ok {id}` | the topic the filter, its page shown, its name in rename mode |
| C2 | Rename a topic | pill pen or the header's pen → inline input, Enter/blur | `edit_entities {title}` → `entity` | header and chips follow (`topics_rev`) |
| C3 | Star | star icon, or Star in the pill's menu → `toggleStar` | `edit_entities {starred}` → `entity` | starred first |
| C4 | Add to a topic | drag an entity's row onto a pill or a topic's row in Documents, or a topic in a card's "+" menu → `joinTopic` | `edit_entities {topic: {join}}` → `entity` | the card's chips and the counts update |
| C5 | Remove from a topic | × on a topic chip → `leaveTopic` | `edit_entities {topic: {leave}}` → `entity` | chip gone, counts update |
| C6 | Description | the topic's page → the pen or "+ Description" → `#topic-desc` editor via `bindDocContent` | `load_doc_content` / `save_doc_content` as D2/D4 (`saving.md#flows`) | topic file body edited in place |
| C7 | End a topic | Done…, Sold…, Gone… or Died… in the pill's or the header's menu → the day → `writeEnd`; Unarchive | `edit_entities {ended}`, null for Unarchive → `entity` | pill moves under the folded "Archived" row, or back; its facts say how and when |
| C8 | Delete a topic | Delete in the pill's or the header's menu, two presses within 3 s (the header's saves the description first) → `deleteTopic` → `structureCall('delete_entity')` | `Index::delete`: members leave the topic, file to `.trash/` → `entity` per member, `entity_deleted`, the answer | filter back to all documents |
| C9 | A trip's route | a stop of a dated route → `selectDocument` (its first stay) and `showWeeks`; a leg → `selectLeg` (its parts), one of one part `selectDocument`; a gap → `fillGap` (C11) | — | the card and its Meets; the Timeline kept to the stop's weeks; the gap's menu |
| C10 | A trip's sketch | a sketched stop or leg picked; a place, nights or note typed in, Enter or blur; a means picked, Via, Over night; Add a stop, Remove → `setTopic(id, {…, sketch})` | `set_topic {id, topic}` → `entity` | the route follows |
| C11 | A trip's gap filled | Add (a gap of the route, a Missing row, a gap's row on the Timeline) → `fillGap` (`features/gaps.js`); New stay… / New journey… → `makeNew('event', {…})`; an event picked → `joinTopic`, `editEntity(id, {event: {type, place}})` (a journey's `from` and `to`), `selectDocument` | `edit_entities {ids, change}`, twice → `entity` | a new event filled in; or the event in the trip, its card shown, the route and Missing following |
| C12 | A trip's When | a fit or its radio chosen; a lane's name → its menu, Open → `selectDocument` (its calendar or event); an event's span → `selectDocument`; Set the dates A → `openSetDates(id, {from, to})` (D22) | — | the window chosen, its band and its foot; the source's card; Set the dates with its days |
| C13 | When's lanes edited | Change…: the window's days or the length typed in, Enter or blur → `writeSketch`; + Lane: a calendar or an event picked, a lane named and its days added; a lane's or a span's menu: how it counts, Rename, Add days, Edit, Remove, Leave out → `setTopic(id, {…, lanes})` | `set_topic {id, topic}` → `entity` | the lanes, the fits and their costs follow |
| C14 | A project becomes another kind | Kind ▸ (the header's menu, a general project) → a shipped blueprint → `setTopic(id, withBlueprint(…))` | `set_topic {id, topic}` → `entity` | the blueprint's block on its page, its facts and checks |
