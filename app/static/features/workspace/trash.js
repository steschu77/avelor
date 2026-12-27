// Workspace -> Trash: the files a delete moved to the vault's `.trash`
// (vault.md#trash), rendered into the expanded vault area while its
// op is "trash". Each can be restored -- it comes back where it was, and is
// made ready where it lives under the page -- or deleted for good; Empty trash deletes them all. The list
// is asked for (`list_trash`) when the page opens, after each of its own
// commands, and when an entity leaves the vault while it is shown, or one
// it lists comes back (an undone delete). A failure shows in the host's
// words.

import { runAction } from '../../core/actions.js';
import { accEl, oncePerFrame, placeChildren } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { DATE_FORMAT, parseDate } from '../../core/format.js';
import { t, textOf } from '../../core/text.js';
import { showError, store } from '../../model/state.js';
import { entities } from '../../model/entities.js';
import { docIcon, iconEl } from '../../ui/icons.js';
import { armedButton } from '../../ui/confirm.js';
import { replaceVaultPage } from '../../ui/page.js';
import { selectById } from '../selection.js';

let trashItems = null; // the last `list_trash` answer, null before it

const scheduleLoadTrash = oncePerFrame(loadTrash);

function loadTrash() {
  if (store.getState().vault_op !== 'trash') return;
  rpcCall('list_trash', {}, { channel: 'trash' }).then(({ items }) => {
    trashItems = items;
    renderTrash();
  }, e => {
    if (e.code !== 'superseded') showError(t('trash.read_failed', { error: e.message }));
  });
}

const els = {}; // the page's elements, built as it opens (`buildTrash`)
const rows = new Map(); // a file's path -> { row, of: its item as JSON }

function renderTrash() {
  if (store.getState().vault_op !== 'trash') return;
  const opening = !els.page?.isConnected;
  if (opening) buildTrash();
  const items = trashItems ?? [];
  els.count.textContent = trashItems ? t('count.files', { n: items.length }) : '';
  placeChildren(els.head, [els.title, ...(trashItems ? [els.count] : []), ...(items.length ? [els.empty] : [])]);
  placeChildren(els.list, items.map(trashRow));
  const listed = new Set(items.map(item => item.path));
  for (const path of rows.keys()) if (!listed.has(path)) rows.delete(path);
  placeChildren(els.page, [els.head, ...(trashItems && !items.length ? [els.none] : []), ...(items.length ? [els.list] : [])]);
  if (opening) replaceVaultPage(els.page);
}

function buildTrash() {
  rows.clear();
  els.page = accEl('div', 'page trash');
  els.head = accEl('div', 'page-head');
  els.title = accEl('div', 'page-title', t('workspace.trash'));
  els.count = accEl('span', 'meta');
  els.empty = accEl('button', 'btn push', t('trash.empty'));
  els.empty.type = 'button';
  els.empty.title = t('trash.empty_title');
  armedButton(els.empty, t('trash.empty_again'), emptyTrash);
  els.none = accEl('div', 'page-text', t('trash.is_empty'));
  els.list = accEl('div', 'trash__list');
}

// One file: its icon, title, folder and date (or what is wrong with it),
// then Restore -- not for a file that couldn't be read -- and Delete. Kept
// while the file is listed as it was, so an armed Delete stays armed.
function trashRow(item) {
  const of = JSON.stringify(item);
  const kept = rows.get(item.path);
  if (kept?.of === of) return kept.row;
  const row = accEl('div', 'list-row trash__row');
  const name = item.title || item.path.split(/[\\/]/).pop();
  const icon = iconEl(item.kind ? docIcon(item) : '', 'table__icon');
  const title = accEl('span', 'row-title', name);
  title.title = name;
  const folder = accEl('span', 'mono truncate-start', item.path);
  folder.title = item.path;
  const date = parseDate(item.date);
  const error = item.error && textOf(item.error);
  const when = accEl('span', 'meta truncate-start', error || (date ? DATE_FORMAT.format(date) : '\u2014'));
  if (error) when.title = error;

  const restore = accEl('button', 'tool');
  restore.type = 'button';
  restore.append(iconEl('#i-arrow-undo'));
  restore.title = item.kind ? t('trash.restore') : t('trash.unreadable');
  restore.setAttribute('aria-disabled', String(!item.kind));
  restore.addEventListener('click', () => {
    if (restore.getAttribute('aria-disabled') !== 'true') restoreTrashed(item);
  });

  const remove = accEl('button', 'tool tool--danger');
  remove.type = 'button';
  remove.append(iconEl('#i-delete'));
  remove.title = t('trash.delete');
  armedButton(remove, t('trash.delete_again'), () => deleteTrashed(item));

  row.append(icon, title, folder, when, restore, remove);
  rows.set(item.path, { row, of });
  return row;
}

// Put `item` back into the vault, an entity made ready where it lives under
// the page, which stays for the next (`documents.show_made`), anything else
// selected; the host pushes the entity before it answers.
function restoreTrashed(item) {
  rpcCall('restore_entity', { path: item.path }).then(({ id }) => {
    if (entities.has(id)) runAction('documents.show_made', id, { behind: true });
    else selectById(id);
    loadTrash();
  }, e => {
    showError(e.message);
    loadTrash();
  });
}

function deleteTrashed(item) {
  rpcCall('delete_trashed', { path: item.path }).then(loadTrash, e => {
    showError(e.message);
    loadTrash();
  });
}

function emptyTrash() {
  rpcCall('empty_trash').then(loadTrash, e => {
    showError(e.message);
    loadTrash();
  });
}

// Opening the page lists the trash again; what was listed before shows
// meanwhile, unless it was another vault's.
let trashVaultPath = null;
store.subscribe([state => state.vault_op, state => state.vault_expanded, state => state.vault_path],
  ([vault_op, vault_expanded, vault_path]) => {
    if (vault_path !== trashVaultPath) {
      trashVaultPath = vault_path;
      trashItems = null;
    }
    if (vault_op !== 'trash' || !vault_expanded) return;
    renderTrash();
    loadTrash();
  });

// A delete elsewhere (or a dissolved thread) adds to the trash; an undone
// delete takes from it.
rpcOn('entity_deleted', scheduleLoadTrash);
rpcOn('entity', ({ id }) => {
  if (trashItems?.some(item => item.id === id)) scheduleLoadTrash();
});
