// Workspace -> Folders (import.md#the-folders-page;
// api.md#watches): the open vault's folder watches, each reading one folder on this
// PC. The page follows Workspace -> Accounts: a card per watch, a menu of
// the watch types, and a new watch's pane that asks for its folder first.
// Once the host has found the folder, the watch is saved with its type's
// file types, and its full pane shows. A bank account is added here with
// its statements watch, whose folder can wait: its pane asks for the
// account, then the folder. Import, here and on the watch's source in the
// sidebar (`importWatch`), opens the import page of its type (images and
// PDFs: features/import/scans.js, through the `watch.import` action), or
// imports a statements watch's files into its account at once. The sidebar
// follows `watches_rev` (app.js).

import { accEl, placeChildren } from '../../core/dom.js';
import { oncePerFrame } from '../../core/dom.js';
import { titled } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { money, pageDate } from '../../core/format.js';
import { registerAction, registerActions, runAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { showError, store, vaultIndexing } from '../../model/state.js';
import { entities, parseContact, watches } from '../../model/entities.js';
import { ACCOUNT_TYPES, ledger, statementsOf } from '../../model/bank.js';
import { setBankAccountLocal, structureCall } from '../../model/structure.js';
import { showMenu } from '../../ui/menu.js';
import { armedButton } from '../../ui/confirm.js';
import { iconEl } from '../../ui/icons.js';
import { IMPORT_ICON, KIND_ICONS } from '../../ui/icons.js';
import {
  addTile, detailFooter, detailHead, detailPane, draftKind, fillItemCard, itemCard, listDetailPage, listSection,
  notice, openVaultOp, pageList, replaceVaultPage, sentDrafts, stat, stats,
} from '../../ui/page.js';
import {
  fieldEditKey, fieldEdits, fillPatternField, fillPenField, patternField, penField,
} from '../../ui/field.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { AI_ANALYSIS_OFF, aiPickerWithHint } from './models.js';
import { vaultButtons } from '../welcome.js';

// The reading step's key in a watch's `models` (the host's `READ_STEP`).
export const WATCH_READ_STEP = 'read';

// The watch types (`type` in the watch file): how they show, what a new one
// suggests, how a file is read (`read`, always the first step: `collect`
// for pages joined into documents, `optional` if a file reads without a
// model, `what` the model reads in a refusal's words, `used` in "Used by",
// `previews` if the files have previews), the steps' notes and the import
// page's title, blurb and a file's date (an image's taken, a PDF's date, the
// earlier of its created and modified times either way). Account statements have none of these: each file
// goes into the watch's bank account as it is (import.md#statements). A new
// watch suggests the user's pictures or documents, on Linux under `~`.
const WATCH_HOME = navigator.platform.startsWith('Win') ? '%USERPROFILE%\\' : '~/';
const WATCH_TYPES = [
  {
    type: 'images', command: name => t('watch.import_scans', { name }), also: t('watch.scans_also'),
    name: t('watch.type.images'), hint: 'OCR', kind: t('watch.kind.images'), icon: '#i-image',
    files: t('watch.files.images'),
    folder: `${WATCH_HOME}Pictures`,
    patterns: ['*.jpg', '*.jpeg', '*.png', '*.webp'],
    read: {
      name: t('watch.read.image_ocr'), ocr: true, collect: true, previews: true, what: t('feature.ocr'), used: t('feature.ocr'),
      note: t('watch.read.images_note'),
    },
    analysis: {
      what: t('feature.scan_analysis'),
      off: t('watch.analysis_off.images'),
    },
    keep: {
      on: t('watch.keep_on.images'),
      off: t('watch.keep_off.images'),
    },
    page: {
      title: t('import.scans_title'),
      date: t('scans.taken'),
      dated: date => t('scans.taken_at', { date }),
    },
  },
  {
    type: 'pdf', command: name => t('watch.import_pdfs', { name }),
    name: 'PDF', hint: t('watch.hint.pdf'), kind: t('watch.kind.pdf'), icon: '#i-document-pdf',
    files: t('watch.files.pdf'),
    folder: `${WATCH_HOME}Documents`,
    patterns: ['*.pdf'],
    read: {
      name: t('watch.read.pdf'), ocr: true, optional: true, what: t('feature.scanned_pages'), used: t('accounts.step.reading'),
      note: t('watch.read.pdf_note'),
    },
    analysis: {
      what: t('feature.pdf_analysis'),
      off: t('watch.analysis_off.pdf'),
    },
    keep: {
      on: t('watch.keep_on.pdf'),
      off: t('watch.keep_off.pdf'),
    },
    page: {
      title: t('import.pdfs_title'),
      blurb: t('import.pdfs_blurb'),
      date: t('scans.date'),
      dated: date => t('scans.date_at', { date }),
    },
  },
  {
    type: 'statements', command: name => t('watch.import_new_statements', { name }), also: t('watch.statements_also'),
    name: t('watch.type.statements'), hint: 'CSV', kind: t('watch.type.statements'),
    icon: KIND_ICONS['bank-account'].icon,
    folder: `${WATCH_HOME}Documents`,
    patterns: ['*.csv'],
  },
];

let selectedWatch = null; // a watch id, 'new:<type>' for a new watch's pane, or null
const watchDrafts = sentDrafts(); // watch id -> the changes sent, shown until done
let watchError = null; // { watch, message } from the last failed op
const knownWatches = new Set(); // the ids of the watches the page knows
// A new bank account's pane ('new:statements', `newAccountPane`).
let accountDraft = newAccountDraft();

// What the new bank account's pane holds: the vault's account picked (its
// id; null for a new one), the new one's fields, the folder, whether it is
// being added, and the last refusal (the folder's apart).
function newAccountDraft() {
  return {
    account: null, title: '', number: '', type: null, bank: '', folder: '',
    saving: false, error: null, folderError: null,
  };
}

export function watchType(type) {
  return WATCH_TYPES.find(entry => entry.type === type);
}

// The watch's settings, with what was sent but isn't confirmed yet.
export function watchSettings(id) {
  return { ...watches.get(id), ...watchDrafts.get(id) };
}

// A watch's name: a statements watch's is its bank account's title.
export function watchName(watch) {
  if (watch.type !== 'statements') return watch.name;
  return entities.get(watch.account)?.title || t('kind.bank_account');
}

// Import, here and on the watch's source: a statements watch's new files
// go into its account as a job (`statements_import`, its result in the
// status bar); the others open the import page of their type
// (`watch.import`). A refusal shows in the status bar.
export function importWatch(id) {
  if (watches.get(id)?.type === 'statements') rpcCall('statements_import', { watch: id });
  else runAction('watch.import', id);
}

// Whether a watch's Import works now: its folder is chosen, and a statements
// watch's, which imports at once, waits until the vault is read.
export function canImport(watch) {
  return !!watch.folder && !(watch.type === 'statements' && vaultIndexing());
}

// What a watch's Import says it does, on its pane and in its source's
// menu: a statements watch's imports at once, the others' open their page.
export function importLabel(watch) {
  if (watch.type === 'statements') return t('sidebar.menu_import_new');
  return watch.type === 'pdf' ? t('sidebar.menu_import_pdfs') : t('sidebar.menu_import_scans');
}

registerActions(() => [...watches.values()].filter(watch => watch.enabled && canImport(watch)).map(watch => {
  const type = watchType(watch.type);
  return {
    id: `import.${watch.id}`, group: 'get', title: type.command(watchName(watch)), icon: IMPORT_ICON,
    also: type.also, page: watch.type !== 'statements',
    run: () => importWatch(watch.id),
  };
}));

// ----------------------------------------------------------------------------
// host events: the page's own state about the watches, after the model
// wrote them (model/events.js)

// The opened vault's watches replace the ones shown.
rpcOn('watches', ({ items }) => {
  const ids = new Set(items.map(item => item.id));
  for (const id of [...knownWatches]) {
    if (!ids.has(id)) onWatchRemoved(id);
  }
  for (const item of items) onWatch(item);
});
rpcOn('watch', meta => onWatch(meta));
rpcOn('watch_removed', ({ id }) => onWatchRemoved(id));

function onWatch(meta) {
  knownWatches.add(meta.id);
  if (selectedWatch === null) selectedWatch = meta.id;
}

function onWatchRemoved(id) {
  knownWatches.delete(id);
  watchDrafts.forget(id);
  for (const key of fieldEdits.keys()) {
    if (key.startsWith(fieldEditKey(id, ''))) fieldEdits.delete(key);
  }
  if (selectedWatch === id) selectedWatch = watches.keys().next().value ?? null;
}

// A failed call's message for the page; the host words most of them.
function watchErrorText(e) {
  return e.code === 'not_found' ? t('watch.gone') : e.message;
}

// ----------------------------------------------------------------------------
// actions

// Send `set_watch` with `change` for `watch`; what of it is `shown` at
// once (`watchSettings`) stays until the last of the watch's calls has
// settled: the host's `watch` event, which comes before the reply, has the
// settings then.
function watchSetCall(watch, change, shown = {}) {
  return watchDrafts.send(watch, shown, () => rpcCall('set_watch', { watch, ...change }))
    .finally(scheduleRenderFolders);
}

// Show a new watch's pane, its folder ready for input; a new bank
// account's, its name.
function watchStartDraft(type) {
  const draft = `new:${type}`;
  fieldEdits.delete(fieldEditKey(draft, 'folder'));
  selectedWatch = draft;
  watchError = null;
  accountDraft = newAccountDraft();
  focusDraft = true;
  scheduleRenderFolders();
}

// The Folders page with a new watch's pane, of `type`: "+ Source"'s
// entries (the `folders.add_watch` action, features/sources.js).
function addWatch(type) {
  watchStartDraft(type);
  openVaultOp('folders');
}
registerAction({ id: 'folders.add_watch', run: addWatch });

// The Folders page with a new bank account's pane: the Bank lens's empty
// state.
export function addBankAccount() {
  addWatch('statements');
}

// The Folders page with the watch `id`'s pane: its source's Settings...
// (features/sidebar.js).
export function openWatch(id) {
  selectedWatch = id;
  watchError = null;
  openVaultOp('folders');
  scheduleRenderFolders();
}

// Check and store `folder` for `watch` (an id, or 'new:<type>', which
// creates the watch with its type's defaults). The field shows it as being
// checked until the host answers; then it closes, or opens again with the
// error.
function watchSaveFolder(watch, folder) {
  const key = fieldEditKey(watch, 'folder');
  fieldEdits.set(key, { value: folder, checking: true, error: null });
  watchError = null;
  const type = watchType(draftKind(watch));
  let saved;
  if (type) {
    const settings = { type: type.type, folder, patterns: type.patterns };
    if (type.read.collect) settings.collect = 'together';
    saved = rpcCall('create_watch', settings).then(({ id }) => {
      if (selectedWatch === watch) selectedWatch = id;
    });
  } else {
    saved = watchSetCall(watch, { folder });
  }
  saved.then(() => fieldEdits.delete(key), e => {
    if (!fieldEdits.has(key)) return;
    fieldEdits.set(key, { ...fieldEdits.get(key), checking: false, error: watchErrorText(e) });
  }).finally(scheduleRenderFolders);
  scheduleRenderFolders();
}

// A watch's new name from its pill (features/sidebar.js), its folder's
// while it is empty; a refusal is said in the status bar.
export function renameWatch(id, name) {
  watchSet(id, { name }, e => showError(watchErrorText(e)));
}

// Change some settings of `watch`; they show at once, and the host's
// `watch` event confirms them. A refusal shows in the watch's pane, or goes
// to `onError` (Import scans picking its model).
function watchSet(watch, change, onError = null) {
  watchError = null;
  watchSetCall(watch, change, change).catch(e => {
    if (onError) onError(e);
    else watchError = { watch, message: watchErrorText(e) };
  });
  scheduleRenderFolders();
}

// Browse: the folder picked is checked and stored.
function watchBrowse(watch) {
  rpcCall('pick_folder', { title: t('watch.pick_title') }).then(({ path }) => {
    if (path) watchSaveFolder(watch, path);
  });
}

// Remove `watch`, on the second click of its button (`armedButton`).
function watchRemove(watch) {
  rpcCall('remove_watch', { watch }).catch(e => {
    watchError = { watch, message: watchErrorText(e) };
  }).finally(scheduleRenderFolders);
}

// The vault's bank accounts no watch imports into.
function freeAccounts() {
  const taken = new Set([...watches.values()].map(watch => watch.account).filter(Boolean));
  return [...entities.values()].filter(doc => doc.kind === 'bank-account' && !taken.has(doc.id));
}

// The vault's account the new bank account's pane picked, while no watch
// has it; else null, a new account.
function pickedAccount() {
  return freeAccounts().find(doc => doc.id === accountDraft.account) ?? null;
}

// Whether the new bank account's pane can be added: an account picked, or
// a new one's name, number and type given.
function canAddAccount() {
  const d = accountDraft;
  if (d.saving) return false;
  return !!pickedAccount() || !!(d.title.trim() && d.number.trim() && d.type);
}

// Add the bank account of the new pane with its statements watch
// (`create_watch`): the account picked, or a new one of the fields given;
// the folder if one is given. A folder that isn't there shows under the
// folder, any other refusal under the pane's parts.
function addAccount() {
  if (!canAddAccount()) return;
  const d = accountDraft;
  const type = watchType('statements');
  const args = { type: type.type, patterns: type.patterns };
  if (d.folder.trim()) args.folder = d.folder.trim();
  const picked = pickedAccount();
  if (picked) {
    args.account = picked.id;
  } else {
    args.new_account = {
      title: d.title.trim(), number: d.number.trim(), type: d.type, bank: d.bank.trim(),
    };
  }
  Object.assign(d, { saving: true, error: null, folderError: null });
  rpcCall('create_watch', args).then(({ id }) => {
    if (selectedWatch === `new:${type.type}`) selectedWatch = id;
    if (accountDraft === d) accountDraft = newAccountDraft();
  }, e => {
    Object.assign(d, { saving: false, [e.code === 'file_not_found' ? 'folderError' : 'error']: e.message });
  }).finally(scheduleRenderFolders);
  scheduleRenderFolders();
}

// ----------------------------------------------------------------------------
// rendering: the page is built as it opens, and again as the vault opens
// or closes; its cards are kept by watch id, and the detail pane is built
// for the item selected and filled while it stays

const scheduleRenderFolders = oncePerFrame(renderFolders);

// The page's elements; `open`: whether they are an open vault's; `detail`:
// the pane shown, `{ key, el, fill, first }` (`watchDetail`).
const els = {};
// A new pane's first field takes the focus once the pane is built
// (`watchStartDraft`).
let focusDraft = false;

function renderFolders() {
  const state = store.getState();
  if (state.vault_op !== 'folders') return;
  const open = !!state.vault_path;
  const opening = !els.page?.isConnected || els.open !== open;
  if (opening) buildFolders(open);
  if (open) {
    fillWatchList();
    fillWatchDetail();
  }
  if (opening) replaceVaultPage(els.page);
  if (focusDraft && open) els.detail.first?.()?.focus();
  focusDraft = false;
}

function buildFolders(open) {
  els.open = open;
  els.list = pageList(t('vault_op.folders'), t('watch.intro'));
  els.detail = null;
  if (!open) {
    els.list.append(accEl('div', 'page-text', t('watch.no_vault')), vaultButtons());
    els.page = listDetailPage(els.list, detailPane());
    return;
  }
  els.listTop = [...els.list.children];
  els.cards = new Map();
  els.watchesHead = listSection(t('watch.section.watches'));
  els.accountsHead = listSection(t('watch.section.accounts'));
  els.addHead = listSection(t('watch.section.add'));
  els.addWatch = renderWatchAdd();
  els.addAccount = renderAccountAdd();
  els.page = listDetailPage(els.list, detailPane());
}

function markCurrent(el, current) {
  if (current) el.setAttribute('aria-current', 'true');
  else el.removeAttribute('aria-current');
}

function fillWatchList() {
  for (const id of els.cards.keys()) {
    if (!watches.has(id)) els.cards.delete(id);
  }
  const all = [...watches.values()];
  const cards = part => part.map(watch => {
    let card = els.cards.get(watch.id);
    if (!card) {
      card = itemCard({
        icon: watchType(watch.type).icon,
        onSelect: () => {
          selectedWatch = watch.id;
          scheduleRenderFolders();
        },
      });
      els.cards.set(watch.id, card);
    }
    fillWatchCard(card, watch);
    return card;
  });
  const others = cards(all.filter(watch => watch.type !== 'statements'));
  const statements = cards(all.filter(watch => watch.type === 'statements'));
  const kind = draftKind(selectedWatch);
  markCurrent(els.addWatch, !!kind && kind !== 'statements');
  markCurrent(els.addAccount, kind === 'statements');
  placeChildren(els.list, [
    ...els.listTop,
    ...(others.length ? [els.watchesHead, ...others] : []),
    ...(statements.length ? [els.accountsHead, ...statements] : []),
    els.addHead, els.addWatch, els.addAccount,
  ]);
}

// A watch's card; a statements watch's names its account, by the end of
// its number.
function fillWatchCard(card, watch) {
  const type = watchType(watch.type);
  const settings = watchSettings(watch.id);
  const patterns = settings.patterns.length ? settings.patterns.join(' ') : t('watch.no_file_types');
  const number = entities.get(watch.account)?.['bank-account']?.number;
  const status = settings.enabled ? (number ? `\u2026${number.slice(-4)}` : '') : t('watch.status_off');
  fillItemCard(card, {
    kind: type.kind,
    status,
    title: watchName(settings),
    sub: `${settings.folder || t('watch.folder_unset')} \u00b7 ${patterns}`,
    cut: true,
    current: watch.id === selectedWatch,
  });
}

// "Watch a folder": a menu of the types; choosing one opens its new pane.
// A statements watch comes with its bank account (`renderAccountAdd`).
function renderWatchAdd() {
  return addTile({
    label: t('watch.add_watch'),
    hint: t('watch.add_watch_hint'),
    onClick: tile => {
      const items = WATCH_TYPES.filter(type => type.type !== 'statements').map(type => ({
        label: type.name,
        hint: type.hint,
        run: () => watchStartDraft(type.type),
      }));
      showMenu(tile, items, { matchWidth: true });
    },
  });
}

// "Add a bank account": the new bank account's pane.
function renderAccountAdd() {
  return addTile({
    label: t('bank.add_account'),
    hint: 'CSV',
    onClick: () => watchStartDraft('statements'),
  });
}

// The pane of what is selected: a new watch's or bank account's, a watch's
// (a statements watch's without its account apart), or a hint while there
// is none; built when that changes.
function fillWatchDetail() {
  const type = watchType(draftKind(selectedWatch));
  const watch = watches.get(selectedWatch);
  let key = 'none';
  if (type) key = selectedWatch;
  else if (watch) key = watch.type === 'statements' && !entities.has(watch.account) ? `${watch.id}\ngone` : watch.id;
  if (els.detail?.key !== key) {
    els.detail = { key, ...watchDetail(type, watch) };
    placeChildren(els.page, [els.list, els.detail.el]);
  }
  els.detail.fill();
}

function watchDetail(type, watch) {
  if (type) return type.type === 'statements' ? newAccountPane(type) : newWatchPane(type);
  if (watch) return watchPane(watch);
  const el = detailPane();
  el.append(accEl('div', 'page-text', t('watch.none_yet')));
  return { el, fill: () => {} };
}

// A grid of form rows; `row(label, ...content)` adds one and returns its
// field.
function watchFormGrid() {
  const grid = accEl('div', 'form-grid');
  const row = (label, ...content) => {
    const field = accEl('div', 'form-field');
    field.append(...content);
    grid.append(accEl('span', 'label', label), field);
    return field;
  };
  return [grid, row];
}

// Show or hide a row of `watchFormGrid` by its field.
function showRow(field, shown) {
  field.hidden = !shown;
  field.previousElementSibling.hidden = !shown;
}

// The folder of `id` (a watch, or 'new:<type>'): text with its pen, or an
// input until the host has found it, and Browse to pick one instead; its
// note (being checked, or the error) on a line of its own. `fill(saved,
// { value, placeholder })`: the input starts with `value`.
function watchFolder(id) {
  const field = penField(id, 'folder');
  field.wrap.classList.add('watch__folder');
  field.note.classList.add('watch__note');
  const browse = accEl('button', 'btn', t('watch.browse'));
  browse.type = 'button';
  browse.addEventListener('click', () => watchBrowse(id));
  const fill = (saved, { value = saved, placeholder = value } = {}) => {
    fillPenField(field, {
      saved,
      required: true,
      checked: true,
      mono: true,
      value: value ?? '',
      placeholder: placeholder ?? '',
      editTitle: t('watch.change_folder'),
      after: [browse],
      onSave: folder => watchSaveFolder(id, folder),
      rerender: scheduleRenderFolders,
    });
    browse.disabled = !!fieldEdits.get(field.key)?.checking;
  };
  return { field, els: [field.wrap, field.note], fill };
}

// A new watch's pane: its folder.
function newWatchPane(type) {
  const id = `new:${type.type}`;
  const el = detailPane();
  el.append(
    detailHead(t('watch.new_head', { kind: type.kind }), { icon: type.icon }),
    accEl('div', 'pane-title', type.name),
    accEl('div', 'page-text', t('watch.new_note', { patterns: type.patterns.join(' '), files: type.files })));
  const part = accEl('div', 'watch__part');
  const [grid, row] = watchFormGrid();
  const folder = watchFolder(id);
  row(t('watch.folder'), ...folder.els);
  part.append(accEl('div', 'section-head', t('watch.folder')), grid);
  el.append(part, accEl('div', 'page-text', t('watch.set_once_saved')));
  return { el, first: () => folder.field.input, fill: () => folder.fill(null, { value: type.folder }) };
}

// A new bank account's pane (`accountDraft`, read as it is when a control
// runs, since a new start replaces it): the account -- a new one's name,
// number and type, which it needs, and its bank; or one of the vault's no
// watch has --, then the folder of its statements, which can wait. Add
// account saves both (`addAccount`).
function newAccountPane(type) {
  const el = detailPane();
  const title = accEl('div', 'pane-title');
  el.append(detailHead(t('watch.new_account_head', { kind: type.kind }), { icon: type.icon }), title,
    accEl('div', 'page-text', t('watch.new_account_note')));

  const add = accEl('button', 'btn btn--primary', t('watch.add_account'));
  add.type = 'button';
  add.addEventListener('click', addAccount);
  // An input of the draft's `field`, in a field as wide as the row: typing
  // keeps it there and updates Add account, Enter adds.
  const inputs = new Map();
  const input = (field, placeholder, mono = false) => {
    const input = accEl('input', mono ? 'input input--mono edit-field__input' : 'input edit-field__input');
    input.type = 'text';
    input.placeholder = placeholder;
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.addEventListener('input', () => {
      accountDraft[field] = input.value;
      add.disabled = !canAddAccount();
    });
    input.addEventListener('keydown', e => {
      if (e.key === 'Enter') {
        e.preventDefault();
        addAccount();
      }
    });
    inputs.set(field, input);
    const wrap = accEl('span', 'edit-field edit-field--edit watch__folder');
    wrap.append(input);
    return wrap;
  };

  const account = accEl('div', 'watch__part');
  const [grid, row] = watchFormGrid();
  const pick = renderAccountPick();
  const pickRow = row(t('props.account'), pick);
  const bank = accEl('span');
  const number = accEl('span', 'mono');
  const kind = accEl('span');
  const pickedRows = [row(t('props.bank'), bank), row(t('props.number'), number), row(t('props.type'), kind)];
  const types = accSeg(ACCOUNT_TYPES, null, value => {
    accountDraft.type = value;
    scheduleRenderFolders();
  });
  const newRows = [
    row(t('docs.name'), input('title', t('watch.name_placeholder'))),
    row(t('props.number'), input('number', t('watch.number_placeholder'), true),
      accEl('span', 'note watch__note', t('watch.number_note'))),
    row(t('props.type'), types),
    row(t('props.bank'), input('bank', t('watch.optional'))),
  ];
  account.append(accEl('div', 'section-head', t('props.account')), grid);

  const statements = accEl('div', 'watch__part');
  const head = accEl('div', 'section-head', t('watch.statements'));
  head.append(accEl('span', 'section-head__note', t('watch.can_wait')));
  const [folderGrid, folderRow] = watchFormGrid();
  const folder = input('folder', type.folder, true);
  const browse = accEl('button', 'btn', t('watch.browse'));
  browse.type = 'button';
  browse.addEventListener('click', () => {
    const d = accountDraft;
    rpcCall('pick_folder', { title: t('watch.pick_statements_title') }).then(({ path }) => {
      if (!path) return;
      Object.assign(d, { folder: path, folderError: null });
      scheduleRenderFolders();
    });
  });
  folder.append(browse);
  const folderError = accEl('span', 'error-note watch__note');
  folderRow(t('watch.folder'), folder, folderError);
  folderRow(t('watch.format'), accEl('span', '', 'comdirect (CSV)'), accEl('span', 'note watch__note',
    t('watch.takes_statements', { patterns: type.patterns.join(' ') })));
  statements.append(head, folderGrid);

  const error = notice('error');
  el.append(account, statements, error, detailFooter(t('watch.change_once_added'), add));

  const fill = () => {
    const d = accountDraft;
    const free = freeAccounts();
    const picked = pickedAccount();
    title.textContent = picked ? picked.title || t('untitled') : t('kind.bank_account');
    showRow(pickRow, free.length > 0);
    pick.firstChild.textContent = picked ? picked.title || t('untitled') : t('watch.new_account');
    pick.disabled = d.saving;
    for (const field of pickedRows) showRow(field, !!picked);
    for (const field of newRows) showRow(field, !picked);
    if (picked) {
      const fields = picked['bank-account'] ?? {};
      bank.textContent = fields.bank || '\u2014';
      number.textContent = fields.number || '\u2014';
      kind.textContent = ACCOUNT_TYPES.find(([value]) => value === fields.type)?.[1] ?? '\u2014';
    }
    setSeg(types, d.type, d.saving);
    for (const [field, el] of inputs) {
      if (el !== document.activeElement && el.value !== d[field]) el.value = d[field];
      el.disabled = d.saving;
    }
    browse.disabled = d.saving;
    folderError.textContent = d.folderError ?? '';
    folderError.hidden = !d.folderError;
    error.textContent = d.error ?? '';
    error.hidden = !d.error;
    add.disabled = !canAddAccount();
  };
  return { el, first: () => inputs.get('title'), fill };
}

// The new bank account's pick: a new account, or one of the vault's that
// no watch has.
function renderAccountPick() {
  const pick = accEl('button', 'tool');
  pick.type = 'button';
  pick.setAttribute('aria-haspopup', 'menu');
  pick.append(document.createTextNode(''), iconEl('#i-chevron-down'));
  pick.addEventListener('click', () => {
    const choose = account => () => {
      Object.assign(accountDraft, { account, error: null });
      scheduleRenderFolders();
    };
    const items = [{ label: t('watch.new_account'), hint: '', run: choose(null) }, ...freeAccounts().map(doc => ({
      label: doc.title || t('untitled'),
      hint: doc['bank-account']?.number ?? '',
      run: choose(doc.id),
    }))];
    showMenu(pick, items, { matchWidth: true });
  });
  return pick;
}

// The pane's Import button (`importWatch`), named by what it does
// (`importLabel`); without a folder or while it can't (`canImport`) it
// waits.
function importButton(id) {
  const button = accEl('button', 'btn');
  button.type = 'button';
  button.append(iconEl(IMPORT_ICON), document.createTextNode(''));
  button.addEventListener('click', () => importWatch(id));
  return button;
}

function fillImportButton(button, watch, folder) {
  let title = '';
  if (!folder) title = t('watch.choose_folder_first');
  else if (!canImport({ ...watch, folder })) title = t('vault.being_read');
  if (title) button.title = title;
  else button.removeAttribute('title');
  button.disabled = !!title;
  button.lastChild.data = importLabel(watch);
}

// A watch's pane: its head with Import, its name (a statements watch: its
// bank account, `statementsParts`), its folder, the steps every file takes,
// an error, and Remove.
function watchPane(watch) {
  const id = watch.id;
  const type = watchType(watch.type);
  const statements = watch.type === 'statements';
  const el = detailPane();
  const button = importButton(id);
  el.append(detailHead(t('watch.head', { kind: type.kind, date: pageDate(watch.added) }),
    { icon: type.icon, button }));
  const name = statements ? statementsParts(id, watch.account) : watchNamePart(id);
  const folder = watchFolderPart(id);
  const steps = statements ? statementSteps(id) : watchSteps(id, type);
  const error = notice('error');
  const remove = accEl('button', 'btn btn--ghost', t('watch.remove_dots'));
  remove.type = 'button';
  armedButton(remove, t('watch.remove_again'), () => watchRemove(id));
  el.append(...name.els, folder.el, steps.el, error,
    detailFooter(statements ? t('watch.remove_note_statements') : t('watch.remove_note'), remove));

  const fill = () => {
    const now = watches.get(id);
    const settings = watchSettings(id);
    fillImportButton(button, now, !statements || !!settings.folder);
    name.fill(settings);
    folder.fill(settings);
    steps.fill(settings);
    error.textContent = watchError?.watch === id ? watchError.message : '';
    error.hidden = watchError?.watch !== id;
  };
  return { el, fill };
}

// A watch's name, its folder's while it has none.
function watchNamePart(id) {
  const field = penField(id, 'name');
  const fill = settings => fillPenField(field, {
    saved: settings.name,
    value: settings.name,
    textClass: 'pane-title edit-field__text',
    placeholder: t('watch.name_empty'),
    editTitle: t('panel.rename'),
    byClick: true,
    onSave: value => {
      fieldEdits.delete(field.key);
      watchSet(id, { name: value });
    },
    rerender: scheduleRenderFolders,
  });
  return { els: [field.wrap, field.note], fill };
}

// A statements watch's bank account (import.md#the-folders-page): what it
// holds, its name (the watch's), bank, number, type and holder, its currency
// and file as they are. Import writes the new files into the account at
// once, once the folder is chosen. Without its account, a note.
function statementsParts(id, accountId) {
  if (!entities.has(accountId)) {
    return {
      els: [accEl('div', 'pane-title', t('kind.bank_account')), notice('error', t('watch.account_gone_note'))],
      fill: () => {},
    };
  }
  const name = accountNamePart(id, accountId);
  const stats = accountStats(accountId);
  const part = accountPart(id, accountId);
  return {
    els: [...name.els, stats.el, part.el],
    fill: () => {
      const account = entities.get(accountId);
      name.fill(account);
      stats.fill(account);
      part.fill(account);
    },
  };
}

// The account's name, the watch's too: renamed with `set_title`.
function accountNamePart(id, accountId) {
  const field = penField(id, 'account');
  const fill = account => fillPenField(field, {
    saved: account.title || null,
    value: account.title,
    required: true,
    textClass: 'pane-title edit-field__text',
    editTitle: t('watch.rename_account'),
    byClick: true,
    onSave: title => {
      fieldEdits.delete(field.key);
      structureCall('set_title', { id: accountId, title });
      scheduleRenderFolders();
    },
    rerender: scheduleRenderFolders,
  });
  return { els: [field.wrap, field.note], fill };
}

// What the account holds: its balance and what is pending, its transactions,
// and its newest statement.
function accountStats(accountId) {
  const cell = label => {
    const value = accEl('span', 'subtitle');
    const note = accEl('span', 'meta');
    return { el: stat(label, value, note), value, note };
  };
  const show = (part, value, note) => {
    part.value.textContent = value;
    part.note.textContent = note ?? '';
    part.note.hidden = !note;
  };
  const balance = cell(t('props.balance'));
  const transactions = cell(t('props.transactions'));
  const newest = cell(t('watch.newest_statement'));
  const fill = account => {
    const fields = account['bank-account'] ?? {};
    const statements = statementsOf(accountId);
    const book = ledger(account);
    const pending = book.pending.length;
    const last = statements.reduce((a, b) => (a && a.date >= b.date ? a : b), null);
    show(balance, book.balance != null ? money(book.balance, fields.currency) : '\u2014',
      pending ? t('watch.transactions_pending', { n: pending }) : null);
    show(transactions, String(book.entries.length),
      statements.length ? t('watch.from_statements', { n: statements.length }) : t('watch.none_imported'));
    show(newest, last?.title || t('watch.none'), last?.source?.import?.origin ?? null);
  };
  return { el: stats(balance.el, transactions.el, newest.el), fill };
}

// The account's fields: bank, number, type and holder changed here
// (`set_bank_account`), currency and file as they are.
function accountPart(id, accountId) {
  const edits = [];
  const edit = (field, title, mono = false, shown = fields => fields[field]) => {
    const pen = penField(id, field);
    pen.wrap.classList.add('watch__folder');
    edits.push(fields => {
      const value = shown(fields);
      fillPenField(pen, {
        saved: value ?? null,
        empty: '\u2014',
        value: value ?? '',
        mono,
        editTitle: title,
        onSave: next => {
          fieldEdits.delete(pen.key);
          setBankAccountLocal(accountId, { [field]: next });
          scheduleRenderFolders();
        },
        rerender: scheduleRenderFolders,
      });
    });
    return [pen.wrap, pen.note];
  };
  const part = accEl('div', 'watch__part');
  const head = accEl('div', 'section-head', t('props.account'));
  head.append(accEl('span', 'section-head__note', t('watch.name_is_source')));
  const [grid, row] = watchFormGrid();
  row(t('props.bank'), ...edit('bank', t('watch.change_bank')));
  row(t('props.number'), ...edit('number', t('watch.change_number'), true),
    accEl('span', 'note watch__note', t('watch.number_note')));
  const type = accSeg(ACCOUNT_TYPES, null, value => setBankAccountLocal(accountId, { type: value }));
  row(t('props.type'), type);
  const currency = accEl('span');
  row(t('watch.currency'), currency);
  row(t('props.holder'), ...edit('holder', t('watch.change_holder'), false,
    fields => (fields.holder ? parseContact(fields.holder).name : null)));
  const path = accEl('span', 'meta truncate-start');
  row(t('accounts.in_vault'), path);
  part.append(head, grid);
  const fill = account => {
    const fields = account['bank-account'] ?? {};
    for (const fillEdit of edits) fillEdit(fields);
    setSeg(type, fields.type ?? null);
    currency.className = fields.currency ? '' : 'note';
    currency.textContent = fields.currency || t('watch.currency_from_file');
    path.textContent = path.title = account.path;
  };
  return { el: part, fill };
}

// The steps a statement takes (import.md#statements), each always but
// Pair transfers, switched by its check (`pair_transfers`).
function statementSteps(id) {
  const part = accEl('div', 'watch__part');
  const head = accEl('div', 'section-head', t('watch.import_process'));
  head.append(accEl('span', 'section-head__note', t('watch.for_each_file')));
  const always = (name, label, note) => {
    const step = watchStep(name, label);
    step.fill({ note });
    return step;
  };
  const read = always(t('watch.step.read_rows'), t('watch.label.read'), t('watch.step.read_rows_note'));
  const skip = always(t('watch.step.skip'), t('watch.label.rule'), t('watch.step.skip_note'));
  const pair = watchStep(t('watch.step.pair'), t('watch.label.rule'), () => {
    watchSet(id, { pair_transfers: watchSettings(id).pair_transfers === false });
  });
  const balance = always(t('watch.step.balance'), t('watch.label.rule'), t('watch.step.balance_note'));
  const steps = accEl('div', 'steps');
  steps.append(read.row, skip.row, pair.row, balance.row);
  part.append(head, steps);
  const fill = settings => {
    const on = settings.pair_transfers !== false;
    pair.fill({ on, note: on ? t('watch.step.pair_on') : t('watch.step.pair_off') });
  };
  return { el: part, fill };
}

// Where to look and which files to take, and whether the watch is a source.
// A statements watch's folder may not be chosen yet: then its field is open.
function watchFolderPart(id) {
  const part = accEl('div', 'watch__part');
  const [grid, row] = watchFormGrid();
  const folder = watchFolder(id);
  row(t('watch.folder'), ...folder.els);
  const subNote = accEl('span', 'note');
  const sub = accSeg([[true, t('watch.include')], [false, t('watch.ignore')]], null,
    subfolders => watchSet(id, { subfolders }));
  row(t('watch.subfolders'), subNote, sub);
  const patterns = patternField(row(t('watch.file_types')), id, value => watchSet(id, { patterns: value }));
  const sourceNote = accEl('span', 'note');
  const source = accSeg([[true, t('watch.on')], [false, t('watch.off')]], null, enabled => watchSet(id, { enabled }));
  row(t('watch.source'), sourceNote, source);
  part.append(accEl('div', 'section-head', t('watch.folder')), grid);
  const fill = settings => {
    folder.fill(settings.folder || null, { value: settings.folder, placeholder: watchType(settings.type)?.folder });
    subNote.textContent = settings.subfolders ? t('watch.subfolders_in') : t('watch.subfolders_out');
    setSeg(sub, settings.subfolders);
    fillPatternField(patterns, settings.patterns);
    sourceNote.textContent = settings.enabled ? t('watch.source_on') : t('watch.source_off');
    setSeg(source, settings.enabled);
  };
  return { el: part, fill };
}

// The import process: the type's read step, which always runs, then the
// analysis and Keep original, each switched by its check
// (import.md#the-folders-page); a step that sends the file to an AI shows
// the model it runs with, picked there (accounts.md#model-choice).
function watchSteps(id, type) {
  const part = accEl('div', 'watch__part');
  const head = accEl('div', 'section-head', t('watch.import_process'));
  head.append(accEl('span', 'section-head__note', t('watch.for_each_file')));

  const read = watchStep(type.read.name, t('watch.label.read'));
  const readModel = type.read.ocr ? watchModel(id, WATCH_READ_STEP, type.read.what) : null;
  const collect = type.read.collect ? watchCollect(id) : null;
  const analysis = watchAnalysis(id, type);
  const keep = watchStep(t('watch.step.keep'), t('watch.label.keep'), () => {
    watchSet(id, { keep_original: !watchSettings(id).keep_original });
  });
  const steps = accEl('div', 'steps');
  steps.append(read.row, analysis.row, keep.row);
  part.append(head, steps);
  const fill = settings => {
    read.fill({
      note: type.read.note, ...(readModel ? readModel(settings) : {}),
      options: collect ? collect(settings) : null,
    });
    analysis.fill(settings);
    const on = !!settings.keep_original;
    keep.fill({ on, note: on ? type.keep.on : type.keep.off });
  };
  return { el: part, fill };
}

// The model `step` runs with (`WATCH_READ_STEP` for reading): its picker,
// kept, and what keeps the picked model from it (`aiPickerWithHint`), the
// hint kept while it says the same.
function watchModel(id, step, what) {
  const button = accEl('button');
  let shown = null;
  return settings => {
    const choice = settings.models?.[step] ?? null;
    const { picker, hint } = aiPickerWithHint(choice, pick => watchSetModel(id, step, pick), what,
      { button, hint: shown });
    shown = hint;
    return { where: picker, hint };
  };
}

// The analysis of the documents imported (`analysis`, as an email filter's):
// its check switches it on at Lite, or off, keeping the model; while on,
// its level and the model it runs with.
function watchAnalysis(id, type) {
  const analysisOf = () => ({ ...AI_ANALYSIS_OFF, ...watchSettings(id).analysis });
  const set = next => watchSet(id, { analysis: next });
  const step = watchStep(t('watch.step.analysis'), t('watch.label.analyse'), () => {
    const analysis = analysisOf();
    set({ ...analysis, level: analysis.level !== 'off' ? 'off' : 'lite' });
  });
  const button = accEl('button');
  let shown = null;
  const options = accEl('dl', 'props step__opts');
  const value = accEl('dd');
  const level = accSeg([['lite', t('watch.level.lite')], ['medium', t('watch.level.medium')]], null,
    next => set({ ...analysisOf(), level: next }));
  value.append(level);
  options.append(accEl('dt', 'label', t('watch.level')), value);
  const fill = settings => {
    const analysis = { ...AI_ANALYSIS_OFF, ...settings.analysis };
    if (analysis.level === 'off') {
      step.fill({ on: false, note: type.analysis.off });
      return;
    }
    const { picker, hint } = aiPickerWithHint(analysis.model,
      model => set({ ...analysisOf(), model }), type.analysis.what, { button, hint: shown });
    shown = hint;
    setSeg(level, analysis.level);
    const note = analysis.level === 'medium' ? t('watch.analysis_note_medium') : t('watch.analysis_note_lite');
    step.fill({ on: true, note, where: picker, hint, options });
  };
  return { row: step.row, fill };
}

// Pick `step`'s model. The whole map is sent, so the watch shows the other
// steps' picks while this one is unconfirmed (`watchSettings`).
export function watchSetModel(id, step, choice, onError = null) {
  const models = { ...watchSettings(id).models, [step]: choice };
  watchSet(id, { models }, onError);
}

// One step: its check -- switching it (`onToggle`), or always on --, its
// title and kind (`label`); `fill({ on, note, options, hint, where })` its
// note, options and what keeps its model from it (`hint`), and the picker
// of the model it runs with (`where`), if it sends the file to an AI.
function watchStep(name, label, onToggle = null) {
  const row = accEl('div', 'step');
  const check = accEl('button', 'check');
  check.type = 'button';
  if (onToggle) {
    check.addEventListener('click', onToggle);
  } else {
    check.setAttribute('aria-disabled', 'true');
    titled(check, t('watch.always_runs'));
  }
  const body = accEl('span', 'step__body');
  const title = accEl('span', 'step__title', name);
  title.append(accEl('span', 'label', label));
  const noteEl = accEl('span', 'note');
  const model = accEl('span', 'meta step__model');
  row.append(check, body, model);
  const fill = ({ on = true, note, options = null, hint = null, where = null }) => {
    check.textContent = on ? '\u2713' : '';
    check.setAttribute('aria-pressed', String(on));
    if (onToggle) titled(check, on ? t('watch.turn_off') : t('watch.turn_on'));
    noteEl.textContent = note;
    placeChildren(body, [title, noteEl, ...(options ? [options] : []), ...(hint ? [hint] : [])]);
    placeChildren(model, where ? [where] : []);
  };
  return { row, fill };
}

// Images: whether images taken together are one document.
function watchCollect(id) {
  const options = accEl('dl', 'props step__opts');
  const value = accEl('dd');
  const seg = accSeg([['together', t('watch.collect.together')], ['single', t('watch.collect.single')]],
    null, collect => watchSet(id, { collect }));
  value.append(seg);
  options.append(accEl('dt', 'label', t('watch.collect')), value);
  return settings => {
    setSeg(seg, settings.collect ?? 'together');
    return options;
  };
}

// Re-render while visible when the op, the vault, the watches, the AI
// accounts (the reading step's model), or the entities (a statements
// watch's account) change.
store.subscribe(
  [state => state.vault_op, state => state.vault_path, state => state.watches_rev, state => state.accounts_rev,
    state => state.entities_rev, state => state.vault_state],
  () => scheduleRenderFolders());
