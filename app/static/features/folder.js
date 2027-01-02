// Your notes (ui.md#your-notes): a folder picked that isn't a vault yet is
// looked through before it is opened (`survey_folder`), and the page says what
// is in it and what the import would do; only its button writes. It takes the
// place of the first screen's cards (`folderPage`, features/start.js), else it
// is a page of the vault area.

import { registerAction, runAction } from '../core/actions.js';
import { newEl } from '../core/dom.js';
import { rpcCall, rpcOn } from '../core/rpc.js';
import { t } from '../core/text.js';
import { showError, store } from '../model/state.js';
import { iconEl } from '../ui/icons.js';
import { closeVaultArea, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';
import { informActions } from '../ui/statusbar.js';
import { backupTick, importReady } from './import/all-notes.js';
import { whenOpened } from './whose.js';
import { sendEdits } from './workspace/vault.js';

const SHOWN_KEYS = 4; // the keys and endings a row names

// The folder asked about: { path, new, start }, the host's words for it
// (`switch_vault`) and whether the first screen shows it. null: none.
let folder = null;
// What is chosen on the page: what to do with the notes, whether a backup is
// made first, and whether the notes that can't be imported are listed.
let chosen = null;
let page = null; // its element, while there is a folder
let fill = () => {}; // shows what is chosen on it

const onStart = () => document.body.hasAttribute('data-start');

registerAction({
  id: 'folder.ask',
  run(picked) {
    forget();
    const start = onStart();
    page = newEl('div', start ? 'folder' : 'page folder');
    if (!start) {
      openVaultOp('folder', t('folder.title'));
      replaceVaultPage(page);
    }
    folder = { ...picked, start };
    chosen = { importing: true, backup: true, which: false };
    store.setState({ folder: picked.path });
    if (folder.new === 'folder') look();
    else show(against([folder.new === 'home' ? t('folder.home') : t('folder.root'), t('folder.pick')], t('folder.look_anyway'), look));
  },
});

// The page's element, for the first screen; null if it doesn't show one.
export const folderPage = () => (folder?.start ? page : null);

// Back, and whatever else takes the page away: the look ends.
function forget() {
  if (!folder) return;
  folder = page = null;
  fill = () => {};
  rpcCall('survey_folder').catch(() => {});
  store.setState({ folder: null });
}

const back = () => (folder?.start ? forget() : closeVaultArea());
registerVaultPage('folder', { close: closeVaultArea });
registerAction({ id: 'folder.back', shortcut: 'Escape', when: () => !!folder?.start && onStart(), run: back });

// It goes with its page in the vault area, and as a vault opens.
store.subscribe([state => state.vault_op, state => state.vault_expanded], ([op, expanded]) => {
  if (folder && !folder.start && !(op === 'folder' && expanded)) forget();
});
store.subscribe(state => state.vault_path, forget);

const button = (label, run, kind = '') => {
  const el = newEl('button', `btn ${kind}`.trim(), label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
};
const another = (kind = '') => button(t('vault.choose_another'), () => runAction('vault.switch'), kind);

// Show `parts` as the page; its main button has the focus.
function show(parts) {
  page.replaceChildren(...parts);
  page.querySelector('.btn--primary:not(:disabled)')?.focus({ preventScroll: true });
}

function head(...lines) {
  const el = newEl('div', 'folder__head');
  const words = newEl('div');
  words.append(newEl('h1', 'page-title', t('folder.title')), newEl('p', 'mono folder__path', folder.path),
    ...lines.map(line => (typeof line === 'string' ? newEl('p', 'page-text', line) : line)));
  el.append(words);
  return el;
}

// Back at the left, and what goes on at the right, after `say`.
function foot(say, ...goOn) {
  const el = newEl('div', 'folder__foot');
  el.append(button(t('folder.back'), back, 'btn--ghost'), newEl('span', 'note', say), ...goOn);
  return el;
}

// Why the folder may be the wrong one: another is the main button.
function against(lines, anyway, run) {
  return [head(...lines), foot('', ...(run ? [button(anyway, run, 'btn--ghost')] : []), another('btn--primary'))];
}

// ----------------------------------------------------------------------------
// Look through the folder; nothing is written. Another folder or Back ends it.
function look() {
  const { path } = folder;
  const progress = newEl('p', 'page-text', t('folder.looking', { n: 0 }));
  show([head(progress), foot('', button(t('folder.import'), () => {}, 'btn--primary'))]);
  page.querySelector('.btn--primary').disabled = true;
  folder.told = ({ found, read }) => {
    progress.textContent = read ? t('folder.reading', { n: read, total: found }) : t('folder.looking', { n: found });
  };
  const asked = folder;
  rpcCall('survey_folder', { path }).then(found => {
    if (folder === asked) showFound(found);
  }, e => {
    if (folder === asked) show(against([e.code === 'file_read' ? t('folder.unreadable') : e.message]));
  });
}
rpcOn('survey', ({ path, ...at }) => {
  if (folder?.path === path) folder.told?.(at);
});

function showFound(found) {
  const files = found.others + found.yaml;
  if (!found.notes && !found.own) {
    const lines = [files ? t('folder.none', { n: files }) : t('folder.empty')];
    if (files && folder.start) lines.push(t('folder.none_papers'));
    return show(against(lines, t('vault.open_anyway'), () => open(false, 0)));
  }
  const title = head(t('folder.looked'));
  title.append(another());
  const importable = found.ready > 0;
  chosen.importing = importable;
  const main = newEl('div', 'folder__main');
  const go = button('', () => open(chosen.importing, found.ready), 'btn--primary');
  const choices = importable ? choose(found) : { parts: [], fill() {} };
  main.append(title, newEl('div', 'section-head', t('folder.found')), rows(found), ...choices.parts);
  fill = () => {
    go.textContent = chosen.importing ? t('folder.go_import', { n: found.ready }) : t('folder.go_open');
    choices.fill();
  };
  fill();
  show([main, foot(t('folder.settings_note'), go)]);
}

// What was found, a row for each that there is: what it is, and what becomes
// of it.
function rows(found) {
  const el = newEl('div', 'folder__rows');
  const row = (icon, what, meta, does, warns = false) => {
    const line = newEl('div', 'list-row folder__row');
    const words = newEl('span', 'folder__what');
    words.append(newEl('span', 'row-title', what), ...(meta ? [newEl('span', 'meta', meta)] : []));
    line.append(iconEl(icon), words, newEl('span', 'note', does));
    line.classList.toggle('is-warning', warns);
    el.append(line);
    return line;
  };
  const some = names => names.slice(0, SHOWN_KEYS).join(' \u00B7 ');
  if (found.notes) row('#i-note', t('folder.notes', { n: found.notes }), found.folders ? t('folder.in_folders', { n: found.folders }) : '', t('folder.notes_does', { n: found.notes }));
  if (found.headed) row('#i-text-bullet-list-ltr', t('folder.headed', { n: found.headed }), some(found.keys), t('folder.headed_does'));
  if (found.dropped) row('#i-warning', found.drops.join(', '), t('folder.in_notes', { n: found.dropped }), t('folder.drops_does'), true);
  if (found.lost) row('#i-library', t('folder.lost', { n: found.lost }), '', t('folder.lost_does', { n: found.lost }));
  if (found.links) row('#i-link', t('folder.links', { n: found.links }), t('folder.in_text'), t('folder.links_does', { n: found.links }));
  if (found.refused.length) refused(row, found.refused);
  if (found.own) row('#i-library', t('folder.own', { n: found.own }), '', t('folder.own_does', { n: found.own }));
  if (found.yaml) row('#i-document', t('folder.yaml', { n: found.yaml }), '', t('folder.yaml_does', { n: found.yaml }));
  if (found.others) row('#i-document-pdf', t('folder.others', { n: found.others }), some(found.kinds), t('folder.others_does', { n: found.others }));
  if (found.unread) row('#i-folder', t('folder.unread', { n: found.unread }), '', t('folder.unread_does'), true);
  return el;
}

// The notes that can't be imported, listed with why at a press.
function refused(row, notes) {
  const line = row('#i-warning', t('folder.refused', { n: notes.length }), '', `${t('folder.refused_does', { n: notes.length })} `, true);
  const list = newEl('div', 'folder__which');
  list.id = 'folder-refused';
  list.append(...notes.map(({ path, why }) => {
    const one = newEl('div');
    one.append(newEl('span', 'mono', path), ' ', newEl('span', 'meta', why ?? t('notes.read_only')));
    return one;
  }));
  const which = newEl('button', 'folder__which-btn');
  which.type = 'button';
  which.setAttribute('aria-controls', list.id);
  const draw = () => {
    which.textContent = chosen.which ? t('folder.hide_them') : t('folder.which');
    which.setAttribute('aria-expanded', String(chosen.which));
    list.hidden = !chosen.which;
  };
  which.addEventListener('click', () => {
    chosen.which = !chosen.which;
    draw();
  });
  draw();
  line.lastChild.append(which);
  line.append(list);
}

// What to do with the notes, and the import's tick, off while none is
// imported: choosing moves nothing.
function choose() {
  const ways = newEl('div', 'folder__ways');
  ways.setAttribute('role', 'group');
  ways.setAttribute('aria-label', t('folder.ways'));
  const way = (importing, icon, name, note) => {
    const tile = newEl('button', 'tile folder__way');
    tile.type = 'button';
    tile.append(iconEl(icon), newEl('span', 'subtitle', name), newEl('span', 'note', note));
    tile.addEventListener('click', () => {
      chosen.importing = importing;
      fill();
    });
    ways.append(tile);
    return tile;
  };
  const tiles = [
    way(true, '#i-arrow-import', t('folder.import'), t('folder.import_note')),
    way(false, '#i-book-open', t('folder.open'), t('folder.open_note')),
  ];
  const options = newEl('div', 'folder__options');
  return {
    parts: [ways, options],
    fill() {
      const { importing, backup } = chosen;
      tiles.forEach((tile, i) => tile.setAttribute('aria-pressed', String(importing === (i === 0))));
      if (folder.new !== 'folder') return; // nothing lies beside the home folder or a drive
      const focused = options.contains(document.activeElement);
      const tick = backupTick(folder.path, backup && importing, () => {
        chosen.backup = !chosen.backup;
        fill();
      });
      tick.classList.toggle('is-off', !importing);
      tick.querySelector('.check').disabled = !importing;
      options.replaceChildren(tick);
      if (focused) tick.querySelector('.check').focus({ preventScroll: true });
    },
  };
}

// ----------------------------------------------------------------------------
// Open the folder, which makes it a vault; once it is open and read, its notes
// are imported (`importing`), or the status bar says that they aren't.
function open(importing, ready) {
  const { path } = folder;
  const backup = chosen.backup && folder.new === 'folder';
  const controls = [...page.querySelectorAll('button')].filter(el => !el.disabled);
  controls.forEach(el => { el.disabled = true; });
  sendEdits();
  rpcCall('switch_vault', { path, sure: true }).then(({ path: opening }) => {
    whenOpened(() => {
      if (importing) return importReady(backup);
      if (ready) informActions(t('folder.opened', { folder: store.getState().vault_name }), [{ label: t('notes.all'), run: () => runAction('notes.import_all') }]);
    }, opening);
  }).catch(e => {
    controls.forEach(el => { el.disabled = false; });
    showError(e.message);
  });
}
