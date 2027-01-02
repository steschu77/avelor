// Import all, on the Vault page (import.md#notes): how many files of the vault
// aren't imported yet, and what importing all its markdown files does, shown
// before the button that does it, with the tick of a backup. The page Your
// notes (features/folder.js) imports with them too.

import { registerAction } from '../../core/actions.js';
import { timeNow } from '../../core/clock.js';
import { newEl } from '../../core/dom.js';
import { compareText, localDay } from '../../core/format.js';
import { newGroup, rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { entities } from '../../model/entities.js';
import { commitExistingSelection } from '../../model/selection.js';
import { canRun, showError, store } from '../../model/state.js';
import { checkButton, setCheck } from '../../ui/check.js';
import { openVaultOp } from '../../ui/page.js';
import { informUndoable } from '../../ui/statusbar.js';

let open = false; // whether what it does is shown
let importing = false;
let backup = true; // whether the files are copied first
let without = new Set(); // the lines that aren't ticked: 'own', 'drops'
let redraw = () => {};

// The files not imported yet: the markdown ones that can be, those that
// can't, each with why, and the YAML files, which are imported on their cards.
function waitingFiles() {
  const files = { ready: [], refused: [], yaml: [] };
  for (const doc of entities.values()) {
    if (!doc.import) continue;
    const why = doc.import.refused ?? (doc.deletable ? null : t('notes.read_only'));
    if (!/\.md$/i.test(doc.path)) files.yaml.push(doc);
    else if (why) files.refused.push([doc.path, why]);
    else files.ready.push(doc);
  }
  files.refused.sort(([a], [b]) => compareText(a, b));
  return files;
}

// The part of the Vault page, filled; null while every file is imported.
// `render` draws the page again.
export function fillNotes(part, render) {
  redraw = render;
  const { ready, refused, yaml } = waitingFiles();
  const total = ready.length + refused.length + yaml.length;
  if (!total) {
    open = false;
    return null;
  }
  const head = newEl('div', 'label section-head', t('import.note_yet'));
  head.append(newEl('span', 'section-head__note', String(total)));
  part.replaceChildren(head, ...(open ? summary(ready, refused, yaml) : [button(t('notes.all'), () => show(true), importing)]));
  return part;
}

function show(on) {
  open = on;
  backup = true;
  without = new Set();
  redraw();
}

function button(label, run, disabled = false) {
  const el = newEl('button', 'btn', label);
  el.type = 'button';
  el.disabled = disabled || !canRun('import_notes');
  el.addEventListener('click', run);
  return el;
}

function summary(ready, refused, yaml) {
  const drops = new Map(); // key -> how many files
  for (const { import: { drops: keys } } of ready) for (const key of keys) drops.set(key, (drops.get(key) ?? 0) + 1);
  const own = ready.filter(doc => doc.import.own).length;
  // A file is left out if a line it is in isn't ticked.
  const taken = ready.filter(doc => !(without.has('own') && doc.import.own) && !(without.has('drops') && doc.import.drops.length));
  const line = text => newEl('div', 'meta', text);
  const actions = newEl('div', 'vault__actions');
  if (ready.length) actions.append(button(t('notes.go', { n: taken.length }), () => importAll(taken.map(doc => doc.doc_id), backup), importing || !taken.length));
  actions.append(button(t('field.cancel'), () => show(false)));
  return [
    line(ready.length ? t('notes.intro') : t('notes.none')),
    ...(own ? [tickLine('own', t('notes.own', { n: own }))] : []),
    ...(drops.size ? [tickLine('drops', t('notes.dropped')), rows([...drops].sort(([a], [b]) => compareText(a, b)).map(([key, n]) => [key, t('count.files', { n })]))] : []),
    ...(yaml.length ? [line(t('notes.yaml', { n: yaml.length }))] : []),
    ...(refused.length ? [line(t('notes.refused')), rows(refused)] : []),
    ...(ready.length ? [backupTick(store.getState().vault_path, backup, () => {
      backup = !backup;
      redraw();
    })] : []),
    actions,
  ];
}

// A line with the tick that has its files imported.
function tickLine(name, text) {
  const el = newEl('label', 'check-label');
  const check = checkButton(() => {
    if (!without.delete(name)) without.add(name);
    redraw();
  });
  setCheck(check, !without.has(name), t('notes.take'));
  el.append(check, newEl('span', 'meta', text));
  return el;
}

// The tick Create a backup first, `on` or not, for the notes of the folder at
// `path`, whose backup is named after it. `onToggle` switches it.
export function backupTick(path, on, onToggle) {
  const folder = path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
  const file = `${t('notes.backup_file', { folder, date: localDay(timeNow()) })}.zip`;
  const el = newEl('label', 'check-label backup');
  const check = checkButton(onToggle);
  setCheck(check, on, t('notes.backup'));
  const words = newEl('span');
  words.append(newEl('span', 'row-title', t('notes.backup')), ' ', newEl('span', 'meta', t('notes.backup_note', { file })));
  el.append(check, words, newEl('span', 'note backup__undo', t('notes.backup_undo')));
  return el;
}

// A row for each of `items`, a name and what is said of it.
function rows(items) {
  const list = newEl('div', 'vault__notes-list');
  list.append(...items.map(([name, note]) => {
    const row = newEl('div', 'list-row vault__file');
    const nameEl = newEl('span', 'mono truncate-start', name);
    nameEl.title = name;
    row.append(nameEl, newEl('span', 'meta', note));
    return row;
  }));
  return list;
}

// Import the files at `paths`, a Set, that can be, `copyFirst` after a backup.
export function importNotes(paths, copyFirst) {
  importAll(waitingFiles().ready.filter(doc => paths.has(doc.path)).map(doc => doc.doc_id), copyFirst);
}

function importAll(ids, copyFirst) {
  if (importing) return;
  importing = true;
  show(false);
  const group = newGroup('import');
  rpcCall('import_notes', { ids, backup: copyFirst }, { step: group }).then(({ imported, backup: file }) => {
    // The panel's card, of a file imported meanwhile, can be edited now.
    commitExistingSelection(store.getState());
    if (imported) informUndoable(file ? t('notes.done_backup', { n: imported, file }) : t('notes.done', { n: imported }), group);
  }, e => showError(e.message)).finally(() => {
    importing = false;
    redraw();
  });
}

registerAction({
  id: 'notes.import_all', group: 'vault', title: t('notes.action'), icon: '#i-library', also: t('notes.action_also'),
  when: () => canRun('import_notes') && [...entities.values()].some(doc => doc.import),
  run: () => {
    open = true;
    openVaultOp('vault');
    redraw();
  },
});
