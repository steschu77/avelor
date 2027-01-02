# Avelor — Accounts

> The accounts the app works with: Google accounts (Gmail, Calendar,
> Contacts, Tasks; `#access-levels`) and AI
> providers (chat, OCR) — their files, secrets and states, the Accounts
> page, and how a feature picks its AI model. What a Google account syncs
> is in `email.md`, `calendar.md` and `tasks.md`; the assistant, `assistant.md`.

## Accounts in a vault <a id="vault-accounts"></a>

Accounts belong to a vault: entities name the account they arrived from by
its `id` in their `remote:` source block (`vault.md#remote`), and an
assistant's replies the AI account they came through. Each account is a YAML
file in the vault's `.avelor/accounts/` folder (`accounts.md#account-files`);
opening another vault switches to its accounts (`accounts::open`, on every
vault open), and without an open vault there is nowhere to keep an account —
the Sources and AI models pages say so. A file without a valid `id` is skipped, logged
and listed on the Vault page as unreadable (`api.md`, `vault_error`); keys
the app doesn't know are kept.

## Secrets <a id="secrets"></a>

An account's secret (a Google refresh token, an API key) stays with the app,
never in a vault: it is a file in the configuration folder
(`architecture.md#storage`) named after
the account's id, `<id>.token` or `<id>.key`, DPAPI-encrypted for the
current Windows user (`av-utils/secret.rs`). On Linux the file holds the
secret as it is, and only the
user can read it (0600, `fs::write_private`). So no file in the vault names
its secret, and a backup of the vault never holds one. Only the key's ends
reach the page (`sk-…4f2a`). The user's own Google client (`#own-client`)
is kept the same way, its id and secret in `google.client`.

## Keys from the environment <a id="env-keys"></a>

An AI account of a key provider without a stored key that reads takes
the key of its provider's environment variable, if it is set and the
account isn't marked `disconnected`: `ANTHROPIC_API_KEY`,
`OPENAI_API_KEY`, `MISTRAL_API_KEY`, `GEMINI_API_KEY`
(`ProviderSpec::variable`). A stored key wins. Given no key, `connect_ai`
connects a new account or a disconnected one with it (`api.md#ai`). The
variables are read once, when the app starts (`EnvKeys`): a running
program's environment doesn't change from outside, so a variable set or
changed later counts from the next start. Such a key is never written or
logged: the log names the variable, the page gets the key's ends and the
variable's name (`variable`, `api.md#events`).

A program started from the desktop sees the session's variables, not a
shell's: on Linux what `~/.profile` or `environment.d` sets, not
`~/.bashrc`; on Windows the user's variables, set before Avelor starts.
There such a key is plain text in the user's registry, where a stored
key is DPAPI-encrypted.

## Connection status <a id="connection"></a>

`ConnectionStatus` (`config/files.rs`):

- **connected** — the secret can be read, or an AI account's key comes
  from the environment (`#env-keys`);
- **reconnect** — the secret is missing or can't be decrypted (the vault
  opened on another computer, or as another user), the environment holds
  no key for it, and the file isn't marked `disconnected`: the account
  shows as "needs reconnect" (for an AI provider: "needs a key");
- **disconnected** — the user disconnected it: the file is marked
  `disconnected`, which tells a deliberate disconnect from a secret
  missing on this computer, and the secret is deleted. Connecting again
  removes the mark.

Removing an account deletes its file and its secret. A local Ollama
account needs no key; its status is whether the server answers:
`running`, `not running`, or `unknown` (not checked yet).

## Account files <a id="account-files"></a>

Files are named `<kind>_<name>.yaml`: a Google account
`google_<email>.yaml`, e.g. `google_jan@gmail.com.yaml`; a new AI account
`<provider>.yaml`, then `<provider>_2.yaml`, …. The kind of a file is its
top-level key. One pass over `.avelor/accounts/` when a vault opens
(`accounts::load`) hands each file to the loader of its kind.

Every account file has:

* `id`: UUIDv7, unique identifier for the account

A Google account file also has:

* `last-sync`: when the account last synced (optional)

### Google account file <a id="google-file"></a>

* `google`: Google specific account information
  * `email`: the account's email address, recorded on connect
  * `scopes`: one `service: level` entry per granted service; a service
    that isn't listed is off (`accounts.md#access-levels`)
  * `calendars`: the calendars chosen as sources, each with
    * `id`: Google's calendar id
    * `name`, `color`: as Google shows them, refreshed whenever the list is
      loaded
    * `access`: what Google lets the account do with the calendar
      (`owner`, `writer`, `reader`, `freeBusyReader`), refreshed with them;
      one it only lets see (`reader`, `freeBusyReader`) syncs one way, as
      under Read access
    * `auto-sync`: `true` while the calendar syncs on its own
      (`calendar.md#auto-sync`); absent when off
  * `task-lists`: the task lists chosen as sources, each with Google's `id`
    and its `name`, refreshed whenever the lists are loaded, and
    `auto-sync`: `true` while the list syncs on its own
    (`tasks.md#auto-sync`); absent when off
  * `connected`: when the account was first connected
  * `disconnected`: when the account was disconnected (`accounts.md#connection`)
  * `fetch-email`: what the email import remembers (`email.md`), written on each
    fetch, `attachments` as they change:
    * `filter`: the filter of the last fetch, filled in when Fetch email
      opens again: `labels` (names), `every` (all labels instead of any),
      `starred`, `attachment`, `unread`, `important`, `sent` (by the
      account), `from` and `to` (addresses or domains, any of which may
      match), `words`, `since` (the date preset: `last`, `day`, `week`,
      `month`, `custom`), `after` and `before`
    * `auto-update`: whether the match preview updates as the filter is
      edited (default) or only on request
    * `last-fetch`: when the last fetch without failures started; the
      "Since last time" preset
    * `attachments`: what Fetch email saves of the files new email brings
      (`email.md#attachments`): `enabled`; `patterns`, the file types, as a
      watch's; `max-size`, in MB (absent: 10); kept while off; absent: off
    * `auto-sync`: the account's email auto-sync (`email.md#email-auto-sync`),
      absent until it is first switched on: `enabled`; `filter`, its own
      filter, apart from the one above and without dates; `since`, from when
      email is fetched: when it was switched on, then the start of the last
      complete run; `attachments`, its own, as above
  * `contacts`: what Import contacts keeps (`#contacts`), written on each
    import: `circles`, the circle each of Google's labels puts its
    contacts in (`close`, `known`, `other`), by the label's name;
    `no-label`, the circle of contacts without a label; `seen`, Google's
    `etag` of each contact the import reviewed, taken or not, by its
    `resource-name`; and `auto-sync: true` while the contacts are read on
    their own (absent: off)


```yaml
id: 01a0e1cc-a24c-7490-82fe-e75669985b24
google:
  email: jan@gmail.com
  scopes:
    - email: read
    - calendar: full
  calendars:
    - id: jan@gmail.com
      name: Jan
      color: "#9fe1e7"
      auto-sync: true
  connected: 2026-09-27T10:14:00Z
  fetch-email:
    filter:
      labels: [Umzug, Rechnungen]
      starred: true
      from: [telekom.de, hausverwaltung-krause.de]
      since: week
      after: 2026-09-20T22:00:00Z
    auto-update: true
    last-fetch: 2026-09-22T12:10:00Z
    attachments:
      enabled: true
      patterns: ['*.pdf', '*.jpg', '*.jpeg', '*.png']
      max-size: 10
    auto-sync:
      enabled: true
      filter:
        labels: [Rechnungen]
        from: [stadtwerke-springfield.example]
      since: 2026-09-27T08:00:00Z
      attachments:
        enabled: true
        patterns: ['*.pdf']
        max-size: 25
  contacts:
    circles:
      Familie: close
      Arbeit: other
    no-label: known
    seen:
      people/c1874: '%EgUBAgMuPTcaBAECBQciDE1ZcXdrQ1JYYlVvPQ=='
    auto-sync: true
last-sync: 2026-09-27T10:30:00Z
```

### AI account file <a id="ai-account-file"></a>

* `anthropic`, `openai`, `mistral`, `gemini`, `ollama`: an AI provider's
  account (the block is named after the provider; `claude` is read as
  `anthropic`)
  * `address`: where the API lives, if not at the provider's default
    address (Ollama: `http://localhost:11434`)
  * `offered`: the models offered wherever a model is picked (ticked on
    the AI models page; `accounts.md#model-choice`)
  * `spend-limit`: USD a month; once this month's calls cost that much,
    the account takes no more until the next month or a higher limit. A
    model without a known price can't be counted, so under a limit it
    isn't called at all (`#model-choice`)
  * `context-length`: Ollama's: the tokens of context it runs the
    account's models with (`assistant.md#context`), or `ollama`, as set in
    Ollama; without it 16,384
  * `connected`: when the account was first connected
  * `disconnected`: when its key was forgotten, as for a Google account

```yaml
id: 0193a7c1-4b0e-7c1a-9d2f-3a51c8e05be0
openai:
  offered: [gpt-5, gpt-5-mini, gpt-5-nano]
  spend-limit: 10
  connected: 2026-09-30T10:00:00Z
```

### Spend file <a id="spend-file"></a>

What an AI account's calls cost is kept beside its file, in
`<name>.spend.yaml` (`openai.yaml` → `openai.spend.yaml`): per month (UTC,
as the providers bill) and per model, the calls, the calls whose price the
app doesn't know (they count as free), the cost in USD from the price
table, and the tokens. The table (av-llm's `usage.rs`) prices a model by
its id, or by the id it is a dated version of (`claude-haiku-4-5-20251001`,
`gpt-5-2025-08-07`) or with `-latest`; any other model has no price, a
new minor version too (`claude-opus-5-6` isn't Opus 5). Ollama on this
PC is free. It is written after every use: an assistant
reply, an email or a document analysed, a file read
(`ai::account_used` → `AiAccounts::record_spend`), so the
account's "This month" survives a restart; a stopped reply records
nothing. The file names the account's `id`; one that names another
account (left by a removed account of the same name) is not taken over.
Disconnecting keeps it; removing the account deletes it.

```yaml
account: 0193a7c1-4b0e-7c1a-9d2f-3a51c8e05be0
months:
  2026-10:
    gpt-5-mini:
      calls: 12
      unpriced-calls: 0
      cost: 0.0123
      input: 3400
      output: 1200
      cache-read: 0
      cache-write: 0
      reasoning: 0
```

## Google access levels <a id="access-levels"></a>

Access is chosen per service — `email` (Gmail), `calendar`, `contacts`,
`tasks` — as Off, Read or Full in the UI, `read` / `full` in the account
file (a service not listed is off), and `av_google::auth::ScopeAccess {
None, ReadOnly, Full }` in the code. Full means read and write; for `email`
it includes sending. Name and email address (identity) are always requested.
Contacts are read by Import contacts (`#contacts`), at Read or Full;
nothing writes them. Tasks are synced one way at Read and both ways at Full
(`tasks.md#two-way`). A new account asks for all four at Read.
There is no Write or Send level; vocabulary elsewhere
maps onto these three.

## Google's contacts <a id="contacts"></a>

Import contacts reads a Google account's contacts, with contacts access
(`google/contacts.rs`, `api.md#contacts`): the contacts of the People API
(`people/me/connections`) and the user's own labels (contact groups).
Gmail's "Other contacts" aren't read. Nothing is written until the user
imports, and nothing goes back to Google. A contact takes what a contact
card holds (`vault.md#contact`):

- the name: Google's display name, else the given and family names; a
  contact without one is left out;
- `called`: the first nickname; `org` and `role`: the first
  organization's name and title. A contact with only an organization is
  an organization (`type: org`);
- emails, phones and addresses, each value once, labelled `home`, `work`
  or `mobile` as Google has them, without a label for `other`, in
  Google's own words for any other type; an address on one line, Google's
  formatted text, else its parts;
- the birthday, only with a year;
- Google's note, as the text;
- its own photo, not the letter Google draws for one without: downloaded
  on Import for the contacts that take it, and made the contact's photo
  (`vault.md#contact`); a contact of the vault that has one keeps its own.

Websites, messengers, relations and other dates stay in Google.

An import writes into `Contacts/` as one step to undo. A new contact's
source is `remote` (`vault.md#remote`): the account, Google's
`resource-name` and `etag`, and who imported it. A contact of the vault
merged with one of Google's takes the emails, phones and addresses it
lacks, the name, nickname, work and birthday the user took from Google,
and the note, if its text is empty; its type and circle stay. Made in the
app (`created`), it becomes the account's (`remote`), keeping its `by`;
from another source, it keeps that source. Undo takes back what the
contacts hold, not the `remote` block (`saving.md#undo`). A contact an
earlier import wrote is known by its `resource-name` and isn't made
twice. A contact merged with another (`api.md#contacts`) takes the other's
`resource-name` and `etag` of the same account, so an import finds it by
either; a link of another account is dropped. An undone merge leaves the
link on the kept contact, as undo does; the contact whose first link it
is wins. The circles the user gave the labels are kept in the account file
(`#google-file`).

Each import also keeps what it reviewed: the `etag`, Google's version, of
every contact of the read, taken or not (`seen`). A contact of a later
read is reviewed when its `etag` is that one or the one its link holds;
any other waits: new in Google, changed in Google since, or left out
before without being reviewed. A contact's own edits in the vault change
no `etag`, so Google's older values aren't offered back. A contact linked
to the account none of whose `resource-name`s Google still lists is
deleted in Google: on Import a kept one loses the account's links (its
`resource-name`s and `etag`s) and keeps the rest of its source; one
moved to the trash keeps them, so an undo brings it back as it was.

### Auto-sync <a id="contacts-sync"></a>

With Auto-sync on (`contacts.auto-sync`, `set_contacts_sync`), the
account's contacts are read on their own: when a vault opens, once its
indexing has ended, then every 24 hours while the app runs
(`ContactsAutoSync`, `READ_EVERY`, through the clock,
`architecture.md#the-clock`). One read runs at a time, never while the
vault is indexed. It writes nothing: the read goes to the page
(`contacts_waiting`), which counts what the review would show. A failed
read is said once ("Contacts auto-sync of jan@gmail.com failed.") and
not again until one works.

## Your own Google client <a id="own-client"></a>

A build without a client of its own (without the two variables,
`#design`) signs in through the user's: a
Desktop client of a Google Cloud project of their own, so no client is
shared between users, and none needs Google's verification. It is made
once and serves every vault and every Google account of the Windows user
who gave it:

1. In the Google Cloud console, a new project.
2. Under APIs & Services → Library, the Gmail API, the Google Calendar
   API, the Google Tasks API and the People API, each enabled; the Tasks
   API is for task lists (`tasks.md`).
3. Under Google Auth Platform:
   - Branding: the app's name (Avelor), and the user's email as its
     support and developer contact.
   - Audience: External, then Publish app, to In production, without
     submitting it for verification. In Testing, only the test users
     listed there can sign in, and a sign-in lasts 7 days.
4. Under Clients, Create client, of the type Desktop app; then Download
   JSON at once: Google shows the secret only then.
5. In Avelor, Accounts → Google account: Load Google's file…, or its
   client ID and client secret entered; Save checks them with Google.

Signing in then shows "Google hasn't verified this app": Advanced, then
Go to Avelor, goes on to the access asked for. An unverified client takes
up to 100 users. A client replaced signs every Google account out, as
their tokens were issued to the one before: each signs in again.

## The accounts' panes <a id="account-panes"></a>

The open vault's Google accounts are on the Sources page (`ui.md#sources`;
`features/workspace/google-accounts.js`), its AI providers on the next tab
of Settings, AI models (`features/workspace/ai-accounts.js`): a list with a
detail pane, which without a provider has the AI offer (`#ai-offer`). Under the
list, Which model does what has the vault's picks, its analysis's level and
what runs by itself (`#model-choice`), and What AI may read sets the classification of what
has none of its own (`set_vault_settings`, `vault.md#vault-config`). A model picker opens the page
(the action `models.open`). What both share is `features/workspace/accounts.js`.

- **Google**: in a build without a client of its own, the connect pane
  and each Google account's show the user's own above the access rows
  (`#own-client`, `features/workspace/client.js`): its client ID and
  secret, or Google's file loaded, checked with Google before it is kept,
  then its id and its secret's ends with Replace; Sign in, Reconnect and
  an account's calendars wait for it. Off/Read/Full per
  service, then "Sign in with Google" connects an account; reconnecting (also to change the access) keeps the
  account's id and must sign in as the same email. Disconnecting revokes
  the token and deletes it but keeps the account file, marked
  `disconnected`, so connecting the same Google account again keeps the
  account's `id` (and with it every document's `remote:` link). Removing
  a disconnected account deletes its file. The pane lists the account's
  calendars, one Google lets the account only see marked read-only; a
  checked one becomes a source (`calendar.md`) and gets its calendar
  entity, with its Auto-sync check and Sync now (`calendar.md#syncing`)
  beside it, and its **Work of**: whose
  work calendar it is, a menu of the vault's contacts (or Nobody) written
  to the vault's calendar entity (`work-of`, `vault.md#calendar`;
  `edit_entities`), its events then telling that person's days off and
  remote days (`panel.md#field-edits`); the Email row has its own Auto-sync
  check and filter (`email.md#email-auto-sync`), and Fetch email… beside
  them (`email.md#fetch-email`); the Contacts row, with access, Import
  contacts… (`ui.md#contacts-import`) and its Auto-sync check
  (`#contacts-sync`); the Tasks row, with access, the account's task lists,
  each checked one a source with its entity, its Auto-sync check and Sync now
  (`tasks.md#syncing`).
- **AI providers**: the AI provider menu offers Anthropic, OpenAI, Mistral
  and Gemini with an API key, and Ollama by its address. A key or an
  address is checked by listing the provider's models before it is stored;
  until then it stays an input, with Save and ×. A key from the
  environment (`#env-keys`) shows its ends with the variable's name, on
  the card ("sk-…4f2a from ANTHROPIC_API_KEY") and under the field; while
  a new or disconnected account has no key and the variable is set, a
  hint under the pane's figures names it with its key's ends, and its
  button, Use ANTHROPIC_API_KEY, checks that key as a typed one is
  checked. An account without a key asks for it or for the variable.
  While conversations have
  no model that works, the pane offers one first, "For conversations: Pick
  a model", the account's listed models with their prices: a pick ticks it
  and picks it for conversations at once (`set_ai_settings`, then
  `set_vault_settings`). Under "Models you can pick" the pane lists the
  models with their price
  per million tokens, in the provider's order, ticked or not, a ticked one
  the provider no longer lists after them in red: ticking one offers it in
  the features' pickers, which offer them in that order, and
  "Used by" names, read only, what picked it (`accounts.md#model-choice`):
  Conversations, Reading, Analysis; an unticked
  model still names them, as they are refused until they pick another.
  Under them, what leaves this PC: the question and the entries it is
  about, as their classification allows (`vault.md#metadata`), or nothing
  for an Ollama here whose models all run on it (`aiRunsHere`). A
  key provider's pane shows what its calls cost this month
  (`accounts.md#spend-file`); an Ollama account shows whether the server
  answers instead, and its context length, a drop-down box: 16k to 256k,
  or Ollama's own setting. Disconnecting forgets the key but keeps the account and
  its id, marked `disconnected`; removing deletes its files (Ollama
  accounts are removed directly).
- The page widgets the Workspace pages share are `ui/`'s (`ui/page.js`,
  `ui/field.js`, `ui/segmented.js`); the model picker every feature uses
  is `features/workspace/models.js` (`accounts.md#model-choice`). A
  field shows its text with its pen (`penField`, `ui.md#the-pen`);
  edited, Enter or leaving it saves what changed, as a card's field does,
  and Esc cancels, but for one the host checks first: a key, an address,
  a watch's folder (`import.md#watch-panes`), which waits for its
  Save.

## The AI offer <a id="ai-offer"></a>

"Let AI help with your papers?": one answer that sets up the account, the
three picks and the two switches (`#model-choice`). It stands on AI models as
long as the vault has no AI provider, and after the first screen, where Not now is
an answer too (`ui.md#ai-question`). It is `features/workspace/ai-offer.js`:
`aiOffer({ done })` stores the answer, `aiOffer({ onTheWay })` hands it over, as there
is no vault yet, for `setUpAi` to store.

- **The example**: one letter on paper, and what becomes of its title, its
  date, its filing, a task, a scan and a question without and with AI, each
  result with how it comes about. In a narrow pane the letter goes.
- **On this PC**: asks the Ollama at its usual address for its models
  (`check_ai`), and offers those that run here, no cloud tags
  (`aiModelIsLocal`). One is picked for the analysis and the questions, one
  for scans, out of those that don't say they can't read images; where only
  one fits, it is picked. Scans can stay without text, and do where no model
  reads them. Without Ollama or a model it says what to do, with Get Ollama…
  and Look again.
- **With a provider's key**: the provider, its key (or the environment's,
  `#env-keys`), where its keys are given out, a spend limit, $10 a month until
  changed, none if emptied, and one model for everything: the small, cheap one
  proposed of each provider (`ProviderSpec::proposed`; `ready` tells its price,
  so it shows before there is a key), or another of the key's through Change….
  A proposed model reads images and PDFs and has a known price, which a limit
  needs (`#model-choice`). Use AI lists the key's models first (`check_ai`):
  with a key refused, or a model the key doesn't have, nothing is stored.
- **As in Alex's papers**, first, if AI is set up in the sample
  (`ui.md#the-sample`): its providers and models named, and no key to type
  (`#sample-ai`).
- **Read and analyse what comes in by itself**, ticked: Auto-read, if scans
  are read, and Auto-analysis.

Use AI sends `connect_ai`, `set_ai_settings` with the models offered and the
limit, then `set_vault_settings` with the picks, the analysis at Medium: the
limit is set before anything can use the account. The offer stays until the
last has answered, then, on AI models, the account's pane shows. If the first fails, nothing
is stored and the offer says why; if a later one does, the account is there,
its pane says why, and Which model does what shows what is missing.

### The sample's AI <a id="sample-ai"></a>

AI set up in the sample can be taken along into the user's own vault
(`sample/ai.rs`). `sample_ai` tells the page, which asks before that vault is made,
the providers and models of the sample's picks that work; an account that is disconnected or has no key is left
out, as are its picks. `take_sample_ai` copies the accounts they use, under new
ids, the key and the spend limit with them, then sets the picks, the level and
the two switches as the sample has them. What was spent in the sample stays
there, as each vault counts for itself (`#spend-file`). If something can't be
written, nothing is kept. The sample keeps its own accounts.

## Model choice and the spend limit <a id="model-choice"></a>

What calls an AI has its model picked: one of the models the vault's AI
accounts offer, `{account, model}` (a `ModelChoice`), kept in the vault's
settings (`vault.md#vault-config`; `set_vault_settings`):

| Use | Kept in `.avelor/vault.yaml` | Picked in |
|---|---|---|
| The assistant | `chat-model` | AI models; the assistant's head |
| Reading images and scanned pages, of Import scans (`import.md#import-scans`) and of an email's attachments (`email.md#attachments`) | `reading` | AI models; Import scans, "Read by" |
| The analysis of email and documents (`email.md#analysis`), whichever way they came in | `analysis`, with its `level`, Lite or Medium | AI models |

Two switches there, both off at first, say what runs by itself as something
comes in: **Auto-read** (`reading.auto`) reads the attachments a fetch saved
that take a model, **Auto-analysis** (`analysis.auto`) analyses new email, the
attachments read and the documents Import scans wrote. What needs no model, a
PDF's text layer or a text file, is read either way. Import scans' Read, and
Read text and Analyse on a card (`email.md#on-request`), are the user's own and
work with both off. A pick that doesn't work keeps nothing out: the email is
fetched, the scans are imported, and a notice says why they weren't read or
analysed.

The host reads the pick where it is kept and checks it,
`AiAccounts::choose(choice, what, now)`: a `Resolved` (account, model,
client) or a `Refusal` in the host's words. The page sends no model with
a request; `aiModelOf(choice)` mirrors the check for its hints. Refused:

- nothing picked: "For conversations, pick a model." (`invalid_argument`), or
  "add an AI provider under AI models." without one (`not_connected`);
- the account gone: "the picked model's account is gone; pick another
  model.";
- its key missing: "enter OpenAI's key again under AI models."
  (`not_connected`);
- the model no longer offered (unticked): "gpt-5 is no longer offered;
  tick it under AI models or pick another model.";
- the spend limit reached: the assistant shows "has reached its spend
  limit" and takes no input; Import scans and the attachments' reading
  pause before their next file, the email analysis before its next email
  (each with a notice; `AiAccounts::choose` before each), and go on with Resume
  once the limit allows (`architecture.md#jobs`); a call already running finishes (`Error::SpendLimit`);
- under a spend limit, a model without a known price (`#spend-file`):
  "claude-opus-5-6 has no known price, so the spend limit can't count it;
  pick another model." (`spend_limit`), as for a reached limit.

No other model is ever tried in place of the pick: it could send a
document to another provider. The picker (`aiModelPicker`, `aiShowModels`
in `features/workspace/models.js`) names the picked model, marked while it is refused:
a tool in a feature's line (the assistant's head, Import scans), or a
drop-down box in a form (AI models). It opens a menu of every account's offered models, by account,
each with its price, in and out per million tokens (the account's
`prices`, the list prices the host knows; `aiPrice`); an
account without its key is dimmed, and a model on this PC
(`aiModelIsLocal`, `assistant.md#context`) says so: the one that reads
what is `masked` or `local` (`vault.md#metadata`). Where a pick is refused the page shows
why (`aiMissingHint`), with a button to AI models where the fix is there;
beside a box in red, nothing picked too, which a tool says itself.

## Flows

| # | Flow | Trigger → page | Host → events | Result |
|---|---|---|---|---|
| H1 | Open the page | Settings → Sources or AI models → `openVaultOp` | — (the accounts came with the vault: `accounts`) | list + detail pane; without a vault, a hint with New vault… and Open a vault… (`ui.md#the-welcome`) |
| H2 | Connect Google | Off/Read/Full per service → "Sign in with Google" → `connectGoogle` | `connect_google {levels}` → the browser opened after the handler → consent (loopback, PKCE) → code redeemed and user info fetched on workers → `GoogleAccounts::connect`: account YAML in `.avelor/accounts/` + DPAPI token `<id>.token` → `account`, `ok {id}` | card; sidebar sources |
| H3 | Reconnect / change access | same with the account id | as H2 with `{account, levels}`; must be the same email (`wrong_account`) | id and `remote:` links kept |
| H4 | Cancel sign-in | Cancel | `cancel_connect` → `ok`; the connect answers `cancelled` | — |
| H5 | Calendars as sources | account pane renders, once there is a client → `list_calendars`; checkbox → `set_calendar_source {account, calendar, selected}` | `ok {calendars}` (after `entity` per calendar entity made, `account` if names changed); `entity` for one made, `account`, `ok` | checked calendars become sources, each with its calendar entity |
| H9 | Task lists as sources | account pane renders, once there is a client → `list_task_lists`; checkbox → `set_task_list_source {account, list, selected}` | as H5, with `ok {lists}` | checked lists become sources, each with its entity |
| H6 | Disconnect / remove | two clicks within 3 s | `disconnect_account` (revoke on a worker, file marked `disconnected`, token deleted) → `account`, `ok`; `remove_account` (file and token deleted) → `account_removed`, `ok` | — |
| H7 | A work calendar | a checked calendar's Work of → a contact, or Nobody → `editEntity(id, {calendar: {"work-of": …}})` | `edit_entities` → `Index::edit_entities` → `entity` | the row names the owner; the calendar's events show Work on their cards |
| H8 | Your own client | the client on the connect pane or an account's → Save, or Load Google's file… → `set_google_client` / `load_google_client` | the file picked in a dialog (`sys::pick_file`) and read → `auth::check_client` on a worker → `google.client` written, the accounts' `OAuth` set → `google_client`, `ok` | Sign in with Google |
| I1 | Add an AI provider | "AI provider" menu → draft pane → key or address → Save → `aiConnect` | `connect_ai {provider, key \| address}` (channel `connect_ai`) → models listed with the new values on a worker → only then stored in `.avelor/accounts/` (the key as `<id>.key`) → `account`, `ok {id, models}` | card with models |
| I11 | The AI offer | AI models without a provider → On this PC → the models, or With a provider's key → the key → Use AI | `check_ai {provider, key?}` → `ok {models}`; `connect_ai {provider, key?}`, `set_ai_settings {account, offered, spend_limit}`, `set_vault_settings {chat_model, reading, analysis}`, one after the other | the account's pane, the picks made |
| I2 | Models, refresh, test | pane renders, Refresh, Test | `list_ai_models {account}` → `account` (Ollama: running?), `ok {models}` | — |
| I3 | Offer a model | tick | `set_ai_settings {account, offered}` → `account`, `ok` | pickers offer it |
| I8 | Pick a model | a feature's picker → `aiShowModels` → a model | `set_vault_settings {chat_model \| reading \| analysis}` → `vault_settings`, `ok` | the feature uses it; "Used by" names the feature |
| I4 | Spend limit | its pen, then Enter or leaving it | `set_ai_settings {account, spend_limit}` → `account`, `ok` | enforced: at the limit a chat is refused and a job that asks the model pauses before its next item |
| I9 | Context length | an Ollama account's box → a length, or Ollama's own setting | `set_ai_settings {account, context_length}` → `account`, `ok` | every request from then on; Ollama loads the model anew once |
| I5 | Replace key | edit key | `connect_ai {account, key}` | — |
| I10 | Use the environment's key | a new or disconnected account's Use ANTHROPIC_API_KEY → `aiConnect(id, 'key')` | `connect_ai {provider \| account}` without a key → the variable's key checked as in I1 → the account stored without `<id>.key` → `account` (`variable`), `ok {id, models}` | card with the key's ends and the variable |
| I6 | Disconnect / remove | two clicks within 3 s | `disconnect_account` / `remove_account`, shared with Google (H6) | — |
| I7 | Spending | an assistant reply, an email or a document analysed, a file read | `ai::account_used`: what the ledger recorded → this month in `<name>.spend.yaml` → `account` | "This month", also after a restart |

## Design <a id="design"></a>

```mermaid
sequenceDiagram
    participant P as page
    participant S as App
    participant W as worker
    participant B as browser
    P->>S: connect_google {account?, levels}
    S->>S: begin_consent (loopback port, PKCE)
    S->>B: open consent URL (after the handler, on_ui)
    B->>W: redirect with code
    W-->>S: on_consent_code
    S->>W: redeem code, get user info
    W-->>S: on_consent_redeemed
    S->>S: GoogleAccounts::connect: YAML in .avelor/accounts/ + DPAPI <id>.token
    S-->>P: account, ok {id}
```

The sign-in uses a loopback redirect with PKCE and a 5-minute limit. The
pending sign-in lives in `App` with its own `av_utils::cancel::Cancel`, which ends
the OAuth wait and the requests that redeem the code and ask who signed
in; a new connect, `cancel_connect` or a vault switch cancels it. The
OAuth client is the build's with both `AVELOR_GOOGLE_CLIENT_ID` and
`AVELOR_GOOGLE_CLIENT_SECRET` in its environment (`av-google/auth.rs`),
one of them alone failing the build; with neither, it is the user's own
(`#own-client`, `google/oauth.rs`), read from `google.client` at start. The app holds it
in one `av_google::auth::OAuth`, which every account's client refreshes
through, so a client given or replaced counts at once; a token another
client issued is refused (`unauthorized_client`), and its account has to
reconnect (`expired`: "Google no longer accepts this sign-in. Reconnect
the account."). While the user's own client isn't given, a sign-in is
refused (`unsupported`), and so is every request of a signed-in account
(`GoogleAccounts::connected`, "Add your Google client first."); the
auto-syncs skip it.

What the account files share is in `config/files.rs`: `SecretFile`, an
account's secret (`SecretFile::of`, by its id) or `google.client`
(`SecretFile::named`); `secret_hint`, a secret's ends for the page;
`ConnectionStatus`; `write_yaml`; `load_config_files`; and `free_stem`
(the next free file name).
`GoogleAccounts` (`google/accounts.rs`) and `AiAccounts`
(`ai/accounts.rs`) are the sub-states that own the files; `accounts.rs`
does what both kinds share (the pass on vault open, disconnect, remove,
the events `accounts` and `account_removed`). The `finish_sync` of
`google.rs` ends every sync of an account (`last-sync`).

What the app knows of each provider is av-llm's one table, `PROVIDERS`
(`av-llm/types.rs`, `architecture.md#crates`): the account files' kinds,
the key's checks and the error wording read it there.
