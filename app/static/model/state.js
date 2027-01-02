// The page's store (architecture.md#page-state).

import { timeNow } from '../core/clock.js';
import { $ } from '../core/dom.js';
import { createStore } from '../core/store.js';
import { rpcCall } from '../core/rpc.js';
import { dayStart } from '../core/format.js';

// The filter that lets everything through.
export const NO_FILTER = Object.freeze({
  topics: [], sources: [], labels: [], types: [], dates: null, people: [], has: [], words: null,
  not_topics: [], not_sources: [], not_labels: [], not_types: [], not_people: [], not_has: [],
});

// The list of what is left out, of the filter's list `key`.
export const notKey = key => `not_${key}`;

export const store = createStore({
  vault_name: '', // the open vault's folder name and path (the `vault` event)
  vault_path: '',
  sample: null, // while the sample vault is open, { back }: whether there is a vault to go back to (the `vault` event)
  vault_state: 'none', // 'none' | 'indexing' | 'open' (the `vault` event)
  vault_errors: [], // [{ path, error }] the indexing couldn't read (`vault_error`); always replaced, never mutated
  welcome: null, // whether the host opens no vault at start (`ready`, null before it): the first screen shows while none is open, or why `closed` isn't
  closed: null, // { path, name, why: 'unfinished' | 'newer' } of the last session's vault, which the host didn't open (`ready`)
  starting: false, // the first screen is open over the sample (features/start.js)
  asking: null, // the AI question on the way in (features/ask-ai.js): 'ai' while it is asked, 'vault' from its answer until the vault is open
  folder: null, // the path of a folder being asked about before it is opened (features/folder.js)
  vaults_in: '', // the folder a new vault goes into unless another is picked (`ready`)
  google_client: 'built-in', // its client: 'built-in', the user's own, or null (`ready`, features/workspace/client.js)
  // per key provider (`anthropic`, ...), `{ variable, key }`: the
  // environment variable its key may come from, and that key's ends, null
  // if it isn't set (`ready`, accounts.md#env-keys)
  env_keys: {},
  // per key provider the model the AI offer proposes, `{ id, price }`
  // (`ready`, accounts.md#ai-offer)
  proposed_models: {},
  // the commands that need a vault, and those that need it read (`ready`,
  // `canRun`)
  needs: { vault: [], indexed: [] },
  // the language picked for the next start and the run's (`ready`,
  // features/workspace/settings.js): { picked, formal, run, run_formal,
  // system, all: [{ id, forms: [{ name, says }] }] }; always replaced
  language: null,
  zoom: 100, // the page's zoom in percent (`ready`, the `zoom` event)
  // who the user is, contacts' ids, at most one per vault (`ready`,
  // `set_me`); `me()` (model/entities.js) is the open vault's
  me: [],
  // the status bar's notices, newest last (ui/statusbar.js): { key, text,
  // level: 'error' | 'info', entity? }; always replaced
  notices: [],
  // files changed outside the app, oldest first, each asked about in the
  // conflict dialog (features/conflict.js): { id, content, changed }; always
  // replaced
  conflicts: [],
  // the ids of the documents with unsaved edits (`setDirty`,
  // model/documents.js): a Set, always replaced, never mutated
  dirty_docs: new Set(),
  // the page's preferences, strings by key: the host fills them into the
  // page (#prefs, page.rs); `savePrefs` changes them; always replaced
  prefs: JSON.parse($('prefs')?.textContent || '{}'),
  // the panel's cards are built anew: bumped at the end of every structural
  // edit, failed ones too (model/selection.js)
  cards_rev: 0,
  // *_rev: bumped on every change on topics, accounts, folder watches, entities,
  // the vault's settings, and on every body an editor saved
  topics_rev: 0,
  accounts_rev: 0,
  watches_rev: 0,
  entities_rev: 0,
  settings_rev: 0,
  saved_rev: 0,
  // what the lenses show (`matchesFilter`), always replaced, never mutated:
  // in any of `topics` (ids, or NO_TOPIC: in none), from any of `sources`
  // (keyed as `sourceKeyOf`), carrying all of `labels`, of any of `types`
  // (ids, model/types.js), dated in `dates` (model/dates.js, or null), naming
  // any of `people` (contacts' ids), with all of `has` (ids, model/has.js), none
  // of what the lists `not_...` leave out, and among the hits of `words`, the host's answer for the box, { text, terms, hits: Map id ->
  // { excerpt, where } } or null
  filter: NO_FILTER,
  words: '', // the words box as typed (features/words.js)
  vault_op: null, // the Workspace op shown in the expanded vault area ("accounts", "email", "trash")
  vault_expanded: false, // the vault area is open
  // what the Sources page and AI models show: an account's or a watch's id,
  // 'new:<kind>' for a new one's pane, or null
  shown_source: null,
  shown_provider: null,
  // the panel's width: 'closed', 'normal', 'chat' (the normal panel with the
  // context column beside it, `toggleCardChat`) or 'expanded' (full width)
  panel_size: 'normal',
  selected_entity: null,
  places_rev: 0, // bumped once the places Back and Forward go through are up to date (model/history.js)
  selected_rev: 0, // bumped whenever an entity is selected, the selected one too (`setSelection`)
  // the new entity whose card the panel shows until it is left
  // (model/new-entry.js), whatever else is selected
  selected_new: null,
  selected_thread: null, // the thread shown in the panel, see renderPanel
  // a transaction of `selected_entity`, a statement: its card in the panel
  // (`selectTransaction`, features/selection.js)
  selected_transaction: null,
  // a trip's leg the panel shows, the ids of its parts (`selectLeg`,
  // features/selection.js)
  selected_leg: null,
  // a new conversation with the assistant the panel shows: the topic it is
  // about, '' for none, or null (features/panel/chat-view.js)
  selected_chat: null,
  selected_day: dayStart(timeNow()), // the day the calendar's panel shows (features/lenses/calendar.js)
  calendar_month: '', // the month the calendar shows, '2026-10' (features/lenses/calendar.js)
  selected_lens: 'dashboard', // the lens shown; the one shown last comes back on start (`restoreLens`)
  shown_topic: null, // the topic whose page the Topics lens shows, null for the tiles
  // the lessons' card (model/lessons.js): the page shown, one of the
  // introduction's, the lessons' or the sample's puzzles', null while it is closed; how
  // many steps of each were done in this run, by its id; whether Show me marks
  // the next one's place; the answer a puzzle got last, by its place
  lesson: null,
  lesson_steps: {},
  lesson_marked: false,
  lesson_answer: null,
  files_total: 0,
  // the Documents lens's order; `kind` is the last tiebreak, no column sorts
  // by it
  sort_state: [
    { key: 'date', dir: 'desc' },
    { key: 'title', dir: 'asc' },
    { key: 'kind', dir: 'asc' },
  ],
});

// Whether a vault is open, or being indexed.
export const vaultOpen = () => store.getState().vault_state !== 'none';

// Whether the host takes the command `cmd` now, or refuses it for want of a
// vault or as the vault is still being read (`needs`, api.md#rules).
export function canRun(cmd) {
  const { needs, vault_state } = store.getState();
  if (needs.indexed.includes(cmd)) return vault_state === 'open';
  return !needs.vault.includes(cmd) || vaultOpen();
}

// A patch of the store that takes the topics, sources or people (`key`) that
// are `gone` out of the filter, picked or left out; an empty one if it has none
// of them.
export function filterWithout(key, gone) {
  const { filter } = store.getState();
  const lists = [key, notKey(key)];
  if (!lists.some(list => filter[list].some(gone))) return {};
  return { filter: { ...filter, ...Object.fromEntries(lists.map(list => [list, filter[list].filter(id => !gone(id))])) } };
}

// ----------------------------------------------------------------------------
// Merge `patch` into the page's preferences and send them all to the host
// (`set_prefs`), which stores them as given and fills them into the page on
// the next start. Values are strings.
export function savePrefs(patch) {
  const prefs = { ...store.getState().prefs, ...patch };
  store.setState({ prefs });
  rpcCall('set_prefs', { prefs });
}

// ----------------------------------------------------------------------------
// Show `notice`, replacing the one with the same key. An info notice goes
// on its own (`showInfo`, ui/statusbar.js).
export function setNotice(notice) {
  const notices = store.getState().notices.filter(n => n.key !== notice.key);
  store.setState({ notices: [...notices, notice] });
}

// An error the user should see: a failed save, a link to an entity not in
// the vault. It stays until it is dismissed.
export function showError(text) {
  setNotice({ key: text, text, level: 'error' });
}
