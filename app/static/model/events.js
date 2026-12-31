// The host's events into the model (api.md#events), the only writer of the
// Maps (model/entities.js): architecture.md#page-state.

import { rpcOn } from '../core/rpc.js';
import { store } from './state.js';
import { NO_WORDS } from './state.js';
import { entities, entityOf } from './entities.js';
import { aliases, keepAliases } from './entities.js';
import { projects } from './entities.js';
import { threads } from './entities.js';
import { accounts } from './entities.js';
import { setVaultSettings } from './entities.js';
import { watches } from './entities.js';
import { watchSourceKey } from './entities.js';
import { forgetDocument, forgetDocuments } from './documents.js';
import { onDocContent } from './documents.js';
import { onActivated, onFilesChanged } from './documents.js';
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
// A project as it is now, with its own labels and link and its block
// (vault.md#project): its blueprint, facts, checks, ...
function onProject(id, meta, paced) {
  const { title: name, path, starred, archived, writable, deletable } = meta;
  const { labels = [], linked_to = null } = meta;
  const project = meta.project ?? {};
  projects.set(id, { id, name, path, starred, archived, writable, deletable, labels, linked_to, project });
  raise('projects_rev', paced);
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
  const known = entities.has(meta.id) || threads.has(meta.id) || projects.has(meta.id);
  const { vault_state, files_total } = store.getState();
  if (!known && vault_state === 'open') store.setState({ files_total: files_total + 1 });
  const paced = !known && vault_state === 'indexing';
  if (meta.kind === 'project') onProject(meta.id, meta, paced);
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
// edit's answer triggers (`structureCall`); a deleted project that was
// the filter leaves it, back to all documents.
function onEntityDeleted(id) {
  keepAliases(id, null);
  entities.delete(id);
  threads.delete(id);
  const project = projects.delete(id);
  forgetDocument(id);
  const { entities_rev, files_total, projects_rev, selected_project } = store.getState();
  store.setState({
    entities_rev: entities_rev + 1,
    files_total: Math.max(0, files_total - 1),
    ...(project && { projects_rev: projects_rev + 1 }),
    ...(selected_project === id && { selected_project: null }),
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
  const { selected_source, watches_rev } = store.getState();
  const unfiltered = left.some(id => selected_source === watchSourceKey(id));
  store.setState({ watches_rev: watches_rev + 1, ...(unfiltered && { selected_source: null }) });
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
  projects.clear();
  threads.clear();

  const { projects_rev, cards_rev, entities_rev } = store.getState();
  setSelection({ selected_entity: null, selected_thread: null }, {
    selected_project: null, selected_source: null, selected_labels: [], ...NO_WORDS,
    projects_rev: projects_rev + 1, cards_rev: cards_rev + 1, entities_rev: entities_rev + 1,
  });
}

// The vault being opened: its indexing starts (the vault's name, path and file
// count) and ends, and the files it couldn't read are listed on the Vault
// page. What an indexing before left waiting is dropped: forgetting the
// vault raises every revision.
rpcOn('vault', ({ state, name, path, total }) => {
  if (state !== 'indexing') return store.setState({ vault_state: state, ...takeWaiting() });
  takeWaiting();
  forgetVault();
  raiseDue = Date.now() + RAISE_PAUSE_MS;
  store.setState({
    vault_name: name, vault_path: path, files_total: total,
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
