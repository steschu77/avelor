// The host's events into the model (api.md#events), the only writer of the
// Maps (model/entities.js): architecture.md#page-state.

import { setClockDay } from '../core/clock.js';
import { rpcOn } from '../core/rpc.js';
import { t } from '../core/text.js';
import { NO_FILTER, filterWithout, store } from './state.js';
import {
  accounts, aliases, entities, entityOf, keepAliases, setVaultSettings, threads, topics, watchSourceKey,
  watches,
} from './entities.js';
import { forgetDocument, forgetDocuments, onActivated, onDocContent, onFilesChanged } from './documents.js';
import { forgetNew } from './new-entry.js';
import { setSelection } from './selection.js';

// ----------------------------------------------------------------------------
// The revisions an entity raises, which the lenses, the sidebar and the
// header render on (app.js): at once, or `paced` for the entities an indexing
// brings, so a large vault isn't rendered again per batch
// (vault.md#opening). A paced raise waits RAISE_PAUSE_MS after the one
// before, and at least twice as long as the renders that one caused; the
// vault open raises what waits at once.
const RAISE_PAUSE_MS = 1000;
const waiting = new Set(); // the revisions a paced raise raises
let raiseTimer = null;
let measuring = false; // the renders of the last paced raise haven't ended
let raiseDue = 0; // Date.now() from which the next paced raise may run

function raise(rev, paced) {
  if (!paced) return store.setState({ [rev]: store.getState()[rev] + 1 });
  waiting.add(rev);
  if (raiseTimer === null && !measuring) raiseTimer = setTimeout(raiseWaiting, Math.max(0, raiseDue - Date.now()));
}

// The waiting revisions raised, as a state change; none wait any more.
function takeWaiting() {
  const state = store.getState();
  const raised = Object.fromEntries([...waiting].map(rev => [rev, state[rev] + 1]));
  waiting.clear();
  clearTimeout(raiseTimer);
  raiseTimer = null;
  return raised;
}

// The renders a raise causes run in the next frame; a task queued there runs
// once they have ended.
function raiseWaiting() {
  const start = Date.now();
  store.setState(takeWaiting());
  measuring = true;
  requestAnimationFrame(() => setTimeout(() => {
    measuring = false;
    raiseDue = Date.now() + Math.max(RAISE_PAUSE_MS, 2 * (Date.now() - start));
    if (waiting.size) raiseTimer = setTimeout(raiseWaiting, raiseDue - Date.now());
  }));
}

// ----------------------------------------------------------------------------
// A topic as it is now, with its own labels and links and its block
// (vault.md#topic): its blueprint, facts, checks, ...
function onTopic(id, meta, paced) {
  const { title: name, path, starred, archived, writable, deletable } = meta;
  const { labels = [], linked_to = [] } = meta;
  const topic = meta.topic ?? {};
  topics.set(id, { id, name, path, starred, archived, writable, deletable, labels, linked_to, topic });
  raise('topics_rev', paced);
}

// ----------------------------------------------------------------------------
// A thread as it is now: its title shows in the cards' threads lines and
// link chips, refreshed on `entities_rev`, so one restored or renamed
// shows without rebuilding the cards.
function onThread(thread_id, meta, paced) {
  threads.set(thread_id, { id: thread_id, ...meta });
  raise('entities_rev', paced);
}

// ----------------------------------------------------------------------------
// The entity events (api.md#events): an entity as it is on disk
// now, one shape for every kind; one that left the vault; a body sent
// unasked (`load_doc_content` answers with the same `source` and `html`).
// One new after the indexing -- made with New, restored from the trash -- is
// one more file; the indexing's are counted by its start, and shown paced.
rpcOn('entity', meta => {
  const known = entities.has(meta.id) || threads.has(meta.id) || topics.has(meta.id);
  const { vault_state, files_total } = store.getState();
  if (!known && vault_state === 'open') store.setState({ files_total: files_total + 1 });
  const paced = !known && vault_state === 'indexing';
  if (meta.kind === 'topic') onTopic(meta.id, meta, paced);
  else if (meta.kind === 'thread') onThread(meta.id, meta, paced);
  else onDocMeta(meta.id, meta, paced);
});
rpcOn('entity_deleted', ({ id }) => onEntityDeleted(id));
rpcOn('content', ({ id, source, html }) => onDocContent(id, source, html));

// ----------------------------------------------------------------------------
function onDocMeta(doc_id, meta, paced) {
  const doc = entityOf(meta);
  keepAliases(doc_id, doc);
  entities.set(doc_id, doc);
  raise('entities_rev', paced);
}

// ----------------------------------------------------------------------------
// An edit moved `id` to `.trash` (panel.md#structural-edits), or its file is
// gone: forget it everywhere. Its card goes with the panel rebuild the
// edit's answer triggers (`structureCall`); a deleted topic or
// contact leaves the filter, and a topic's page closes.
function onEntityDeleted(id) {
  keepAliases(id, null);
  entities.delete(id);
  threads.delete(id);
  const topic = topics.delete(id);
  forgetDocument(id);
  const { entities_rev, files_total, shown_topic, topics_rev } = store.getState();
  store.setState({
    entities_rev: entities_rev + 1,
    files_total: Math.max(0, files_total - 1),
    ...(topic && { topics_rev: topics_rev + 1 }),
    ...(shown_topic === id && { shown_topic: null }),
    ...filterWithout(topic ? 'topics' : 'people', one => one === id),
  });
  forgetNew(id);
}

// ----------------------------------------------------------------------------
// The open vault's accounts (api.md#events): the opened vault's replace the
// ones known; one connected or changed; one removed.
rpcOn('accounts', ({ items }) => {
  const ids = new Set(items.map(item => item.id));
  for (const id of [...accounts.keys()]) {
    if (!ids.has(id)) accounts.delete(id);
  }
  for (const item of items) accounts.set(item.id, item);
  store.setState({ accounts_rev: store.getState().accounts_rev + 1 });
});
rpcOn('account', meta => {
  accounts.set(meta.id, meta);
  store.setState({ accounts_rev: store.getState().accounts_rev + 1 });
});
rpcOn('account_removed', ({ id }) => {
  accounts.delete(id);
  store.setState({ accounts_rev: store.getState().accounts_rev + 1 });
});

// The open vault's folder watches (api.md#watches), the same way. A watch
// that is off or gone has no source row: a filter by it is left.
rpcOn('watches', ({ items }) => {
  const ids = new Set(items.map(item => item.id));
  const left = [];
  for (const id of [...watches.keys()]) {
    if (!ids.has(id)) {
      watches.delete(id);
      left.push(id);
    }
  }
  for (const item of items) {
    watches.set(item.id, item);
    if (!item.enabled) left.push(item.id);
  }
  onWatchesChanged(left);
});
rpcOn('watch', meta => {
  watches.set(meta.id, meta);
  onWatchesChanged(meta.enabled ? [] : [meta.id]);
});
rpcOn('watch_removed', ({ id }) => {
  watches.delete(id);
  onWatchesChanged([id]);
});

function onWatchesChanged(left) {
  const gone = left.map(watchSourceKey);
  store.setState({ watches_rev: store.getState().watches_rev + 1, ...filterWithout('sources', key => gone.includes(key)) });
}

// ----------------------------------------------------------------------------
// A vault opens (at the start, or after a switch): the page forgets the one
// shown before, so the indexing fills an empty page (vault.md#opening).
// Its accounts and folder watches came as the new vault's already
// (`accounts`, `watches`); the lens, the calendar's day and the panel's size
// stay. The documents are forgotten first, so the cards torn down by the
// selection's reset save nothing (`forgetDocuments`). A page about the old
// vault closes (app.js).
function forgetVault() {
  forgetDocuments();

  entities.clear();
  aliases.clear();
  topics.clear();
  threads.clear();

  const { topics_rev, cards_rev, entities_rev } = store.getState();
  setSelection({ selected_entity: null, selected_thread: null }, {
    filter: NO_FILTER, words: '', shown_topic: null,
    topics_rev: topics_rev + 1, cards_rev: cards_rev + 1, entities_rev: entities_rev + 1,
  });
}

// The vault being opened: its indexing starts (the vault's name, path and file
// count) and ends, and the files it couldn't read are listed on the Vault
// page. What an indexing before left waiting is dropped: forgetting the
// vault raises every revision. Its clock is set before its first entry.
rpcOn('vault', ({ state, name, path, total, sample, back, today }) => {
  if (state !== 'indexing') return store.setState({ vault_state: state, ...takeWaiting() });
  takeWaiting();
  forgetVault();
  setClockDay(today);
  raiseDue = Date.now() + RAISE_PAUSE_MS;
  store.setState({
    vault_name: sample ? t('sample.name') : name, vault_path: path, files_total: total,
    sample: sample ? { back } : null,
    vault_state: 'indexing', vault_errors: [],
  });
});
rpcOn('vault_error', ({ path, error }) => {
  store.setState({ vault_errors: [...store.getState().vault_errors, { path, error }] });
});
// A vault opened (before its indexing), or its settings changed
// (vault.md#vault-config).
rpcOn('vault_settings', settings => {
  setVaultSettings(settings);
  store.setState({ settings_rev: store.getState().settings_rev + 1 });
});
rpcOn('activated', onActivated);
rpcOn('files_changed', onFilesChanged);
