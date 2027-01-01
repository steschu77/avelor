# Avelor — Assistant

> The AI assistant: conversations about the shown document or thread, also
> beside a card in the half-open panel, and about a topic or the whole
> vault in a lens of their own, a reply kept as a document or a task, the tasks a reply
> proposes, the context it sends, what a reply looks up, and how a reply streams. The model that answers is
> picked in the
> assistant's head (`accounts.md#model-choice`); the conversation format,
> `vault.md#conversation`; the commands, `api.md#chat`.

## Conversations <a id="conversations"></a>

The assistant lives in the Conversation tab of the panel's context column
(`features/assistant/assistant.js`, `panel.md#context-column`): a chat
(`createChat`, `features/assistant/chat.js`) about what the panel shows.
Its conversations are saved in `Conversations/`, each linked to the document
or thread the panel showed when it started. A conversation linked to
topics only or to nothing (`isOwnChat`, `model/entities.js`) belongs
to no card: the panel shows it (`panel.md#the-chat-view`), but for one linked to
nothing in the Assistant lens, which has a chat of its own for these
(`ui.md#assistant-lens`). What follows holds for all three.

- A card's Ask opens the assistant beside the card
  (`toggleCardChat`): the card is selected, and the panel opens half-open
  (`panel_size: 'chat'`, `app.js`). As at full width, the panel opens
  over the main view (`.panel.is-chat`), which keeps its layout: the card
  keeps its width, and the context column comes beside it. The vault list
  stays uncovered; in a narrow window the card gives way. The Conversation
  tab is shown, with the input focused.
  The button looks pressed while the chat is open, and a second click
  goes back to the normal panel. At full width the panel stays as it is.
  Expand, collapse and × work as in the normal panel.
- The tab shows the last or newest conversation linked to the shown entity
  (`assistantShow`), and follows the selection; a task made for the entry
  covers it without replacing the selection (`panel.md#new-entries`), so the
  conversation stays with the entry under it. The page finds the
  conversations itself, from the `entity` events (`linked_to`). An AI
  conversation selected, in a lens, on the dashboard or through Go to,
  opens itself: the panel half-open on this tab (at full width it stays
  so), the card beside it the first item the conversation is linked to
  (`besideItem`); one about topics or nothing is the panel's own view. Only a
  new selection opens it, so a chat closed stays closed. Nothing shown, the tab says to select an item.
  A conversation opens at its end, and one that grew while another tab was
  shown is at its end again (`shown`); a place read further up stays.
  A card's chat
  button carries a dot while conversations are linked to the card
  (`renderCardChat`, `panel.md#card-actions`).
- The email analysis's Medium level writes a conversation about an email
  (`email.md#analysis`) that starts with the model's replies: the points to
  check with the tasks it proposes (`#proposals`), then the quick reply. Its questions show as chips under the last
  message while it ends the shown path (`renderAssistantSuggestions`, the
  message's `suggestions`); a click asks one, as if it were typed, after
  that message. They are disabled while a reply is being written or the
  chat model can't answer.
- Enter sends the input (`assistantSendInput`). The reply streams in and
  is written once it is complete; Stop ends it, and what it wrote so far
  is kept as the reply. A failed reply is shown with its error and never
  written. While another call to a model on this PC is under way, the
  reply's label says what it waits for (`architecture.md#model-calls`).
- A user's message is headed "You", or with the name of who asked if its
  `sender` is someone else (`otherSender`), and when; one without a `sender`
  is the user's. The name isn't told to the model.
- A user's message is edited by its pen, at the end of its first line
  (`ui.md#the-pen`), or a click on it, also someone else's; Enter resends it
  as a new branch beside the old one, then by the user (`assistantResend`),
  and Retry asks for a new reply.
  ‹ › switch between siblings, which writes the conversation's `active`
  leaf (`chat_select`).
- The switcher menu changes to another linked conversation or starts a new
  one (`assistantSwitch`).
- **About several items**: under the title is what else the conversation is
  linked to than the item it is shown with (`renderAssistantAbout`), a chip
  each: a click shows that item with the conversation still open, × unlinks
  it. "+" links it to one more, a topic or an entry, and it shows on that
  one too. One that was about nothing opens where it belongs then: in the
  panel, or beside the entry. In the panel's chat view the
  chips are all it is about.
- Under a written reply (done or stopped) are "+ Task from this" and Save
  as document; a reply being written or a failed one has neither.
  - **Save as document** (`assistantSaveReply`) makes a document of the
    reply (`create_entity`, type note): its markdown is the body, its
    first line that gives a title is the title (`assistantTitleOf`, as the
    host's `plain_title` makes a conversation's title, but cut at a word to
    at most 80 characters, not 60; else the conversation's title). It is
    `linked-to` the item the conversation is shown with and in its topics
    (`topicsFor`, `model/entities.js`); one about a topic only puts it into that
    topic, one about nothing into none. The conversation stays; the reply notes "Saved"
    and the title, with Open, for this session, while the document is in
    the vault. The card shows the document among its links; its title can
    be changed there.
  - **+ Task from this** (the `task.with` action: `newTaskWith`,
    `features/new.js`) makes a task for what the panel shows; from a
    conversation about a topic or nothing one linked to nothing, in that topic
    or in none; the reply its text, and opens it, its title
    being typed (`panel.md#new-entries`). A
    reply showing personal values makes it `masked`. The conversation stays
    beside it.
- The head names the model that answers, picked there from the models the
  AI accounts offer (`aiModelPicker`), and kept in the vault's settings
  (`chat-model`, `set_vault_settings`). With no model picked, or one the
  host would refuse (its account gone or without its key, no longer
  offered, its spend limit reached, or without a known price under a
  limit), the head is marked and a setup guide
  replaces the input (`renderAssistantGuide`), its button what is missing
  (`aiFix`, shared with a scan's read): Set up an AI provider, Enter
  Gemini's key and Raise the limit open Accounts, as does Choose a model
  while no account offers one, else Pick a model opens the menu of models.
  A refused message comes back in the host's words,
  nothing written, the draft back in the input.

## Proposals <a id="proposals"></a>

A reply can propose tasks (`proposals`, `vault.md#conversation`). They stand
under it, a row each with a box, the title, the day it is due and why
(`features/assistant/proposals.js`), and nothing is written until the user
applies them. A reply can have proposals and no text.

- Every row is ticked at first; what is unticked stays so for the session.
- **Apply** (`apply_proposals`) makes the ticked ones' tasks, one step to
  undo, which the status bar offers (`saving.md#undo`). A task is linked to
  all the conversation is linked to and in their topics, with the
  strictest of their classifications if one has its own, all as they are
  then, so that its words reach no model an entity itself wouldn't; why becomes the task's text. If one fails,
  those made before it stay, and Apply again makes the rest.
- An applied proposal offers Open. Nothing marks it in the conversation: it
  is applied while the vault has an entity with its `id`. So undoing it, or
  deleting the task, opens it again, however far the conversation went on;
  and one applied is refused a second time. Apply waits while the vault is
  being read (`api.md#rules`).
- × drops one for good (`drop_proposal`), no step to undo.

The model isn't told of the proposals when the conversation goes on.

## Context <a id="context"></a>

Every question in a conversation is sent with each entity it is linked to, as it is
now (`ai::context::describe` → `request_for`, `chat.rs`), in the system
prompt, fresh for every request:

- a document as its file: its frontmatter without ids, the source and the
  `avelor` block, then its text, followed by the text of an email's attachments
  read (`Index::attachments_of`, `email.md#attachments`), each under
  a line naming its file and title, an attachment not read left out;
- a thread as its members, oldest first, each with its attachments the
  same way;
- a topic as its file, its description, followed by its items
  (`member_rows`, `agent/vault.rs`): a row each as `vault_search` gives one
  (`#tools`), the newest first, without conversations, up to about 12,000
  characters, then how many more there are. They pass the gate as a
  thread's members do, and none go when the topic itself is kept out.
  The reply doesn't keep them.

Several go in the order of the conversation's links, each with a topic's
items after it.

Each entity goes as far as its classification reaches the model
(`vault.md#metadata`, `ai/policy.rs`, the one gate every request to a model
asks): whole; for a `masked` one and a model off this PC, its frontmatter
with each value a placeholder (`{checking-iban}`, its list items' ids and
its title, date, labels, topics and kind kept) and its
body left out, the model told to write a placeholder as it is where the
value belongs, and that it can't read, add up or compare the values; or
not at all (a thread's member as `left-out: true`, a linked entity as a
line saying the model can't see it). A `masked` entity with more than 60
values (a statement's transactions), or with one a placeholder can't name
(under a key that isn't text or has a dot, tagged, in a list item whose id
another item has too), goes not at all. A model is on this PC when it is an
Ollama account's at a loopback address, but not one of its cloud tags
(`gpt-oss:120b-cloud`). The conversation keeps what each placeholder
names (`vault.md#conversation`), never the value; the reply shows the
vault's value in its place, filled in by the host as it renders it (a
transaction's amount with its account's currency, its date as its day, a
contact by its title), and says it does (`personal`): saved as a document,
or + Task from this, what it makes is `masked`. The reply names what its
model wasn't given ("Kept from gpt-5: “Checking”: its personal values as
placeholders · “Diary” (sealed)"). The analysis of emails and documents and
the reading of attachments leave out what isn't wholly theirs to read, which
a notice counts; a scan read takes the vault's default, a folder's files
being in no entity yet.

After the entity come the items related to it (`ai/related.rs`; for several,
to any of them, each once, without those themselves), by exact
signals only: the email it is attached to, what it links to and what links
to it (not its attachments, whose text it holds, nor conversations), the 4 other messages of its
thread nearest in date, each of its topics with the 3 other items
nearest in date, and the 4 items nearest in date from the same sender (an
email's address, a message's sender, a document's author; none when that
is the user: a Google account's address, or the user's contact and its
addresses); at most 12, each once, under its first reason. Each is a row as
`vault_search` gives one (`#tools`), with why it is related and the start
of its text, the rows at most about 3,000 characters, so the entity's own
text never gives way to them. They pass the gate as the entity does: a
`masked` one goes to a model off this PC without its text, one kept out is
counted and named in the reply's left out, and none go when the entity
itself is kept out, since they would tell of it. Every model gets them,
with tools or without; the reply keeps them (`related`,
`vault.md#conversation`).

A conversation that starts with a reply (the email analysis's conversation) is sent
after a fixed question of the user's, "Have a look at it." (`OPENING`):
providers want a request to start with the user, and so the model sees its
points and quick reply when the conversation goes on. Past about 40,000 characters
of what the conversation is linked to, a thread's oldest members' text is
left out, and a document's text is cut, its attachments' first, as they
come last; several share those characters, each getting what those before it
leave. A conversation started with nothing selected sends what is typed;
either way, what the model looks up (`#tools`) goes to it too, and the hint of
a new conversation says so. The request also carries the conversation's shown
path, whole.

The model is the one picked for conversations, checked by the host
(`accounts.md#model-choice`). An Ollama model takes only as much of a
request as its context length allows: older Ollama versions kept the end
of a longer one, newer ones refuse it (400,
`exceed_context_size_error`). The host asks for 16,384 tokens
(`num_ctx`, `ai::CONTEXT_TOKENS`) or the account's own length
(`accounts.md#ai-account-file`), the same for every request, the email
analysis' and a scan's too: Ollama loads a model anew whenever the length
changes. The length is the client's (`AiAccounts::choose`,
`Client::with_context`), so no request goes without it. An account left to
Ollama's setting asks for none, nor does a model ollama.com runs, a cloud
tag or an account at its address: that one runs at its maximum. For long
documents or long conversations, raise the length under AI models.

## Looking things up <a id="tools"></a>

A reply looks things up in the vault before it answers, when its model
takes tools (`agent/`, `chat.rs`): the key providers' chat models do; an
Ollama model says so in its `capabilities` (`/api/show`), asked once a
session. The chat is the agent's one skill (`agent::CHAT`): its
instructions follow the system text, then the item the conversation is
about and its related items (`#context`), with the item's handle, and its
tools go with every request of the reply. The instructions and the tools,
the analysis's too, call a topic a project, as the kind and the argument
`project` do (`ai::context::kind_word`); an item's file has `topic` and
`topics`:

- `vault_search`: the items holding every word (the search's rule,
  `vault.md#search`), filtered by kinds, a topic, labels and their date;
  those whose title holds the words first, then the newest; 12 rows a page;
- `vault_get`: an item as its file, as the context gives it, a long text by
  its sections, then its links (the email it is attached to, what it is linked to, its topics
  and thread, its attachments, what links to it); a thread as its messages;
- `vault_related`: the items related to one, as the context gives them,
  a row each with why; like a search's rows, they aren't read;
- `vault_agenda`: the events and tasks of up to 92 days, a series on each of
  its days (its exceptions kept; one whose rule Avelor can't read on its
  first day, saying so), a task on its due day; times in UTC with the zone's
  name;
- `money_transactions`: the statements' transactions, each once (a pending
  one a later statement booked, as booked), by account, by words of the
  party's name, the title or the memo (or a contact), and by days, newest
  first, 25 a page;
- `calculate`: an expression with + - * / and parentheses over numbers and
  transactions' handles, each its amount as the vault has it; different
  currencies are refused, and the result names how many transactions it
  took. A model adds up nothing itself and copies no amount: it picks the
  rows, the host does the arithmetic.

A result is rows of text, at most about 6,000 characters, each item with a
handle (`e7`, `agent/handles.rs`) in place of its id: the item the
conversation is about is `e1`, its related items next, then those each
reply on the path read, then each new one as a result shows it; nothing is
kept for them. Ids in the conversation's text go to the model as handles,
and the reply is written with the ids: a link to a handle it was never
shown keeps only its label, and a label that is only the handle ("e7",
"transaction e7") becomes the item's title, for a transaction its other side
or else its title. One whose values stay on this PC gets the placeholder, so
its name is neither in the file nor in the next request; one kept from the
model keeps the label.
Each item goes through the gate as the context does (`#context`): a
`masked` one's values as placeholders, kept with the conversation, the
first result of a run that has any telling the model what they are, as the
context does unless it did; one kept out counted in a line and named in the
reply's left out. `calculate` refuses what the model may not see whole:
statements are `masked` by their kind, so a model off this PC gets their
transactions as placeholders, and no totals.

A run (`agent/run.rs`) takes at most 8 answers that call tools; then a last
call may call none and asks for the answer with what was found. A call made
before is answered "You have this result (step 3)." Each call to the model
after the first counts what the ones before spent, and the spend limit ends
the run with its error. What a model writes before its tool calls isn't
shown. While the reply is being written, its label is the step line, what it
looks up ("Looking at the transactions · step 3", `doing`), until its answer
streams in. A written reply keeps the related items it was given, and what
its run read and searched (`related`, `read`, `searched`,
`vault.md#conversation`): a line under it ("3 related items ·
Read 2 items · Searched “telekom”", `renderAssistantNotes`) opens to the
related items, then the others read, as link chips. The items a reply cites
(`[its title](id:…)`) are chips within its lines, with the icon of what each
opens (`renderCitations`); a click opens it (`openLink`), a transaction's its
card (`selectById`). Under the reply, after what its model wasn't given, a
reply that reached its steps says so until the app closes (`limited`), and
one from a model without tools says it looked nothing up (`without-tools`).
Stop and a vault switch end a run as they end a reply.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| L1 | Show for the current entity | the shown entity changes → `assistantShow` | `chat_open {id}` → `ok {conversation}` | last or newest linked conversation; an AI conversation selected opens itself, the panel half-open (`panel_size: 'chat'`) on the tab, beside the card of what it is linked to |
| L2 | Send | Enter → `assistantSendInput` | `chat_send {conversation?, text, parent \| linked_to}` → the host checks the picked model and adds the linked entity → user message written (`entity`) → `ok {id, conversation}` (writing) → with tools, a `conversation` per tool call (the step line) and an `account` per call after the first → `ai_delta` × n (coalesced) → `conversation` → `account` | reply written when complete; a refusal → `err` in the host's words, nothing written, draft back in the input |
| L3 | Stop | Stop | `chat_stop` → partial reply written, `conversation`, `ok` | — |
| L4 | Retry, edit and resend | click own message, edit, Enter → `assistantResend` | `chat_send {retry}` or `{text, parent}` | sibling branch |
| L5 | Switch sibling | ‹ › | `chat_select` → `active` written → `conversation`, `ok` | — |
| L6 | Switch / new conversation | switcher menu; Go to's New conversation (`chat.new`), about what is shown, in the chat view's place; with nothing shown or from the Assistant lens, as the dashboard's + New conversation: about the topic picked, in the panel, else about nothing, in the lens (`newConversation`); a topic's Ask (`askAbout`) | `chat_open`, or a first `chat_send` | — |
| L7 | Pick the model, setup guide | the head's picker, or the guide's button → `aiShowModels` → a model → `assistantPickModel`; without a provider or key, or at the spend limit, the guide's button opens Accounts | `set_vault_settings {chat_model}` → `vault_settings`, `ok` | chats answered by the picked model |
| L8 | Chat from a card | card's Ask → `toggleCardChat` → `selectDocument`, `panel_size: 'chat'` (not at full width), `selectContextTab('conversation', true)` | then L1 | the chat beside the card, the input focused; pressed, the button goes back to the normal panel; the card of a conversation about topics or nothing: the lens if it shows, else the panel's chat view |
| L9 | Save a reply as a document | Save as document under a written reply → `assistantSaveReply` | `create_entity {roles: {document}, title, content, topics, linked_to?}` → `entity`, `ok {id}` | the conversation stays; the reply notes the document, with Open; the card lists it among its links |
| L10 | Task from a reply | "+ Task from this" → `newTaskWith` → `makeNew('task')` | as D8 (`panel.md`) | a task for what the panel shows, from a chat about a topic or nothing one in that topic or in none, the reply its text, its title being typed |
| L11 | Apply proposals | Apply under a reply → `applyTicked` | `apply_proposals {conversation, proposals}` → `entity` each, `ok` | the ticked ones' tasks, as one step; their rows offer Open, the status bar Undo |
| L12 | Drop a proposal | a row's × | `drop_proposal {conversation, proposal}` → `conversation`, `ok` | the row is gone, for good |

## Design <a id="design"></a>

An AI reply and an OCR read (`import.md#import-scans`) share one shape:
`App::call_model` (`architecture.md#model-calls`) streams from av-llm on a worker; what it has so far is
queued to the UI thread with `Progress::send_latest`, which replaces what
hasn't arrived yet, so there is at most one update per run of the UI queue
(`architecture.md#progress`).

```mermaid
sequenceDiagram
    participant P as page
    participant S as App
    participant W as worker
    participant L as LLM provider
    P->>S: scan_read / chat_send
    S->>W: chat_stream(request)
    loop deltas
        L-->>W: SSE / NDJSON chunk
        W-->>S: Progress::send_latest (words / text so far)
        S-->>P: scan_page(reading) / ai_delta(full HTML so far)
    end
    W-->>S: final response + usage
    S->>S: write the reply / keep the page text
    S-->>P: scan_page(read) / conversation, account
```

- The reply's worker sends the whole reply so far, rendered from its
  markdown, as `ai_delta`; continuations re-check that the reply is still
  the one being written (`writing.id`), since an already queued `apply`
  still runs after a stop.
- The tree's rules — the path to `active`, the newest leaf below a
  message, adding a message, activating a branch — are av-vault's
  `conversation` (`path_to`, `leaf_from`, `add`, `activate`,
  `ConversationMessage::is_reply`); the page's helpers are
  `features/assistant/tree.js`.
- What the reply cost is recorded in the account's spend file
  (`ai::account_used`), and `account` follows.
- Opening another vault stops every reply first, writing what it has
  (`architecture.md#jobs`).
- `chat.rs` has dispatch tests against a fake Ollama
  (`testing::FakeOllama`, `development.md#checks`).
