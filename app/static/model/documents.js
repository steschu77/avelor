// The documents' content in the editors (saving.md): the content cache,
// the dirty state, the saves and autosave, the conflicts the conflict
// dialog asks about (features/conflict.js), and the documents in edit
// mode. The editors are the panel's cards (features/panel/panel.js) and
// the project description (features/header.js); they register their
// roots in `editorRoots`.


import { oncePerFrame } from '../core/dom.js';
import { newGroup, rpcCall } from '../core/rpc.js';
import { createCache } from '../core/cache.js';
import { serializeMarkdown } from '../editor/markdown.js';
import { entities, projects } from './entities.js';
import { store } from './state.js';
import { showError } from './state.js';
import { commitExistingSelection, panelShows } from './selection.js';

const docContent = createCache();

// The save path (saving.md): the DOM serialized here (`serializeMarkdown`)
// and sent as `save_doc_content`. `baseline` and the dirty state:
// saving.md#dirty-state; `editSeq`, the stale-reply guard:
// saving.md#staleness; `conflicted` and `reloading`, the saves held while a
// conflict waits: saving.md#held-saves.
const editSeq = new Map(); // doc_id -> generation of the latest edit
const baseline = new Map(); // doc_id -> markdown last known to match the file
const sentMarkdown = new Map(); // doc_id -> markdown of the latest save sent
const conflicted = new Map(); // doc_id -> markdown to overwrite the file with
const reloading = new Set(); // doc_ids whose file is being read again
// The editing sessions, from Edit to leaving edit mode: their saves are one
// step to undo (saving.md#undo), the group each names.
const sessions = new Map(); // doc_id -> its session's group

export function isDirty(doc_id) {
  return store.getState().dirty_docs.has(doc_id);
}

// The store's `dirty_docs` changes only when `doc_id`'s state flips; the
// dots in the table's rows and on the cards follow it (app.js).
function setDirty(doc_id, dirty) {
  const { dirty_docs } = store.getState();
  if (dirty_docs.has(doc_id) === dirty) return;
  const next = new Set(dirty_docs);
  if (dirty) next.add(doc_id); else next.delete(doc_id);
  store.setState({ dirty_docs: next });
}

// A registry of "editor root elements currently loaded", keyed by doc_id,
// so refreshDirty/onEdited/trySave can find the right DOM to serialize
// whether the doc_id belongs to one of the panel's cards (the panel
// registers/unregisters its own controllers' roots here) or to the
// selected project's description under the vault header.
export const editorRoots = new Map(); // doc_id -> root element

// Whether `doc_id` is loaded into an editor that is in edit mode.
function isEditing(doc_id) {
  return editorRoots.get(doc_id)?.getAttribute('contenteditable') === 'true';
}

// Tell the host which documents are in edit mode (`set_editing`,
// saving.md#edit-mode), a new entity until its card is left among them
// (panel.md#new-entries); `left` is being left. A failed send is repeated
// with the next change.
let reportedEditing = '';
export function reportEditing(left = null) {
  const { selected_new } = store.getState();
  const ids = [...new Set([...editorRoots.keys()].filter(isEditing).concat(selected_new ?? []))].filter(id => id !== left).sort();
  if (rebuildWaits && !ids.length) {
    rebuildWaits = false;
    setTimeout(rebuildPanel, 0); // once the edit has ended
  }
  const key = ids.join(',');
  if (key === reportedEditing) return Promise.resolve();
  reportedEditing = key;
  return rpcCall('set_editing', { ids }).catch(() => { reportedEditing = null; });
}

// Show `doc_id`'s content in `editor` (on `root`) whenever it arrives, and
// load it. The baseline is the DOM as loaded (saving.md#dirty-state); `onShown`
// runs after each load. Returns the unsubscribe function.
export function bindDocContent(doc_id, editor, root, onShown = null) {
  const unsubscribe = docContent.subscribe(doc_id, ({ html }) => {
    editor.setHTML(html);
    baseline.set(doc_id, serializeMarkdown(root));
    refreshDirty(doc_id);
    onShown?.();
  });
  docContent.request(doc_id, () => loadDocContent(doc_id));
  return unsubscribe;
}

// Load `doc_id`'s content, once the host has looked at its file: the
// content as it is then, or -- the file gone -- the panel without it, or
// the content with the conflict over it (the app's version is shown, so
// Use ours can write it back). A failed load can be asked again.
function loadDocContent(doc_id) {
  rpcCall('load_doc_content', { id: doc_id }).then(({ source, html, gone, conflict }) => {
    if (gone) {
      docContent.update(doc_id, { source: '', html: '' });
      commitExistingSelection(store.getState());
      return;
    }
    onDocContent(doc_id, source, html);
    if (conflict) onDocConflict(doc_id, conflict.changed);
  }, e => {
    docContent.failed(doc_id);
    throw e;
  });
}

// Re-derive a loaded document's dirty state from its DOM. Docs with no
// registered root (not currently loaded into any editor) keep whatever
// state their last save reply left.
function refreshDirty(doc_id) {
  const root = editorRoots.get(doc_id);
  if (!root) return;
  setDirty(doc_id, serializeMarkdown(root) !== (baseline.get(doc_id) ?? ''));
}

// One serialization per edited document and animation frame no matter how
// many edit events a keystroke produces (same shape as the editor's own
// toolbar refresh).
const pendingDirty = new Set();

const scheduleRefreshDirty = oncePerFrame(() => {
  for (const doc_id of pendingDirty) refreshDirty(doc_id);
  pendingDirty.clear();
});

// Autosave (below): the documents it has to save, and when. `latest`: the
// time an edit can't put it off past.
const autosaves = new Map(); // doc_id -> { due, latest }
const SAVE_PAUSE_MS = 1000;
const SAVE_LATEST_MS = 4000;

export function onEdited(doc_id) {
  if (!doc_id) return;
  editSeq.set(doc_id, (editSeq.get(doc_id) ?? 0) + 1);
  pendingDirty.add(doc_id);
  scheduleRefreshDirty();
  const now = Date.now();
  const latest = autosaves.get(doc_id)?.latest ?? now + SAVE_LATEST_MS;
  autosaves.set(doc_id, { due: Math.min(now + SAVE_PAUSE_MS, latest), latest });
}

export function trySave(doc_id) {
  autosaves.delete(doc_id);
  const root = editorRoots.get(doc_id);
  if (!doc_id || !root) return;
  const markdown = serializeMarkdown(root);
  if (conflicted.has(doc_id)) {
    conflicted.set(doc_id, markdown); // waits for Use theirs or Use ours
    return;
  }
  if (markdown === (baseline.get(doc_id) ?? '')) {
    setDirty(doc_id, false);
    return;
  }
  sentMarkdown.set(doc_id, markdown);
  saveDocContent(doc_id, markdown, false);
}

// `doc_id`'s editing session begins: its saves until it ends are one step
// (saving.md#undo).
export function beginEditSession(doc_id) {
  sessions.set(doc_id, newGroup(`edit:${doc_id}`));
}

// `doc_id`'s editing session ends, after the save that leaves it.
export function endEditSession(doc_id) {
  sessions.delete(doc_id);
}

// A box was ticked in `doc_id`'s content while it is read: saved at once,
// a step of its own to undo.
export function onTicked(doc_id) {
  beginEditSession(doc_id);
  onEdited(doc_id);
  trySave(doc_id);
  endEditSession(doc_id);
}

// The saves sent and not answered yet, the structural edits among them
// (model/structure.js); closing the app waits for them (features/close.js).
export const savesInFlight = new Set();

// Send `markdown` as `doc_id`'s content; `overwrite` writes it over a file
// changed outside the app (Use ours). The edit generation it is sent at
// stays with the call, so a reply overtaken by newer edits is known as
// stale (saving.md#staleness). A failure shows in the status bar, in the
// host's words, and autosave tries again.
function saveDocContent(doc_id, markdown, overwrite) {
  const seq = editSeq.get(doc_id) ?? 0;
  const step = sessions.get(doc_id);
  const saved = rpcCall('save_doc_content', { id: doc_id, markdown, overwrite }, { step }).then(({ source, html, conflict }) => {
    if (conflict) onDocConflict(doc_id, conflict.changed);
    else onDocSaved(doc_id, seq, source, html);
  }, e => {
    if (e.code === 'cancelled') return;
    showError(e.message);
    const latest = Date.now() + SAVE_LATEST_MS;
    if (!autosaves.has(doc_id)) autosaves.set(doc_id, { due: latest, latest });
  }).finally(() => savesInFlight.delete(saved));
  savesInFlight.add(saved);
}

// The host refused a save of `doc_id`, or found its file changed after the
// app's own save: it changed outside the app at `changed` (empty: it was
// deleted). It stays dirty, and the conflict dialog asks what to do.
function onDocConflict(doc_id, changed) {
  const root = editorRoots.get(doc_id);
  const markdown = root ? serializeMarkdown(root) : sentMarkdown.get(doc_id);
  conflicted.set(doc_id, markdown);
  setDirty(doc_id, true);
  showConflict(doc_id, markdown !== undefined, changed);
}

// Use ours: save `doc_id` over its changed file -- the editor's content
// if it is loaded, else what was kept when the save was refused. The
// conflict ends with the save's answer (`onDocSaved`).
export function overwriteDocContent(doc_id) {
  const root = editorRoots.get(doc_id);
  const markdown = root ? serializeMarkdown(root) : conflicted.get(doc_id);
  if (markdown === undefined) return;
  saveDocContent(doc_id, markdown, true);
}

// Use theirs (`reloadEntity`, model/structure.js): `doc_id`'s file is read
// again, and its saves are held back until the content arrives
// (`onDocContent`).
export function startReload(doc_id) {
  reloading.add(doc_id);
}

// The window is active again, maybe back from another program that changed
// a file shown here (saving.md#file-checks). Unsaved edits are saved now, so a
// changed file asks at once; the host looks at the files of the others and
// takes in what changed (`check_files`). Their content is in their editors
// then; the panel is rebuilt for their heads and without what is gone, and
// nothing is rebuilt if nothing changed. A file changed after the app's own
// save is asked about.
export function onActivated() {
  checkFiles([...editorRoots]);
}

function checkFiles(editors) {
  const clean = [];
  for (const [doc_id, root] of editors) {
    if (conflicted.has(doc_id) || reloading.has(doc_id)) continue;
    if (serializeMarkdown(root) !== (baseline.get(doc_id) ?? '')) trySave(doc_id);
    else clean.push(doc_id);
  }
  if (!clean.length) return;
  rpcCall('check_files', { ids: clean }).then(({ taken_in, conflicts }) => {
    for (const { id, changed } of conflicts) onDocConflict(id, changed);
    if (taken_in > 0) rebuildPanel();
  });
}

// The host found the files of the entities `ids` changed, new or gone, and
// took in what it could (`files_changed`): those it left are looked at here if
// an editor shows them, and the panel is rebuilt if it shows one of them.
export function onFilesChanged({ ids }) {
  const changed = new Set(ids);
  checkFiles([...editorRoots].filter(([doc_id]) => changed.has(doc_id) && inVault(doc_id)));
  if (ids.some(id => editorRoots.has(id) || panelShows(id))) rebuildPanel();
}

// The panel as the vault is now. That ends an edit mode, so it waits while a
// document is being edited (`reportEditing`), unless that one is gone.
let rebuildWaits = false;
const inVault = id => entities.has(id) || projects.has(id);
function rebuildPanel() {
  const editing = [...editorRoots.keys()].filter(isEditing);
  rebuildWaits = editing.length > 0 && editing.every(inVault);
  if (!rebuildWaits) commitExistingSelection(store.getState());
}

// The conflict over `doc_id` is answered (or the entity is gone).
function endConflict(doc_id) {
  conflicted.delete(doc_id);
  reloading.delete(doc_id);
  clearConflict(doc_id);
}

// Autosave, a flat poll: saving.md#triggers.
setInterval(() => {
  const now = Date.now();
  for (const [doc_id, { due }] of autosaves) {
    if (now >= due) trySave(doc_id);
  }
}, 250);

// A save of `doc_id`, sent at edit generation `seq`, went through: the file
// holds `source` now.
function onDocSaved(doc_id, seq, source, html) {
  endConflict(doc_id); // a Use ours went through
  const current = seq === (editSeq.get(doc_id) ?? 0);
  // A body that changed has other words to search (features/words.js).
  if (baseline.get(doc_id) !== source) store.setState({ saved_rev: store.getState().saved_rev + 1 });
  // `source` is what the file now holds, stale reply or not. Only a loaded
  // document has a DOM to compare against it.
  baseline.set(doc_id, source);
  const root = editorRoots.get(doc_id);
  if (root) refreshDirty(doc_id);
  else if (current) setDirty(doc_id, false);
  // A stale reply's html is never shown (saving.md#staleness), and a live
  // document is never replaced while being edited (saving.md#live-document): both this and the
  // cache subscription in `bindDocContent` go through a full `setHTML()`.
  if (!current) return;
  if (isEditing(doc_id)) return;
  docContent.update(doc_id, { source, html });
}

// ----------------------------------------------------------------------------
// `onDocContent` is part of the document lifecycle -- see saving.md#messages.
// `source` is the markdown body, `html` its editor rendering
export function onDocContent(doc_id, source, html) {
  // The file's content after Use theirs: the unsaved changes are dropped,
  // and an in-flight reply is stale (saving.md#held-saves).
  if (reloading.has(doc_id)) {
    endConflict(doc_id);
    editSeq.set(doc_id, (editSeq.get(doc_id) ?? 0) + 1);
    setDirty(doc_id, false);
  }
  docContent.update(doc_id, { source, html });
}

// ----------------------------------------------------------------------------
// `id`'s file changed outside the app at `changed` (ISO 8601; empty: it
// was deleted). `content`: a save of its body was refused, so Use ours is
// offered; otherwise a structural edit was. A conflict already waiting is
// updated in place and stays a content conflict.
export function showConflict(id, content, changed) {
  const { conflicts } = store.getState();
  const waiting = conflicts.find(c => c.id === id);
  const conflict = { id, content: content || (waiting?.content ?? false), changed };
  store.setState({
    conflicts: waiting
      ? conflicts.map(c => (c === waiting ? conflict : c))
      : [...conflicts, conflict],
  });
}

function clearConflict(id) {
  const { conflicts } = store.getState();
  if (conflicts.some(c => c.id === id)) {
    store.setState({ conflicts: conflicts.filter(c => c.id !== id) });
  }
}

// A vault switch: the old vault's files are no longer the question.
function clearConflicts() {
  store.setState({ conflicts: [] });
}

// ----------------------------------------------------------------------------
// `id` left the vault (`entity_deleted`, model/events.js): its edits and
// its conflict are forgotten.
export function forgetDocument(id) {
  editSeq.delete(id);
  baseline.delete(id);
  autosaves.delete(id);
  setDirty(id, false);
  endConflict(id);
  sentMarkdown.delete(id);
}

// Another vault opens (`forgetVault`, model/events.js). No editor of the
// old vault saves any more: its edits were saved before the switch
// (`switchVault`, features/workspace/vault.js), and the open vault is another one now. The
// cards and the project description torn down after this find no root to
// save (`trySave`). An unanswered conflict was about the old vault's files.
export function forgetDocuments() {
  editorRoots.clear();
  for (const map of [editSeq, baseline, sentMarkdown, autosaves, conflicted]) map.clear();
  for (const set of [pendingDirty, reloading]) set.clear();
  store.setState({ dirty_docs: new Set() });
  clearConflicts();
  docContent.clear();
}
