// Your notes (ui.md#your-notes): a folder picked that isn't a vault yet is
// looked through before it is opened (`survey_folder`), and the page says what
// is in it and what the import would do; only its button writes. It takes the
// place of the first screen's cards (`folderPage`, features/start.js), else it
// is a page of the vault area.

import { registerAction, runAction } from '../core/actions.js';
import { newEl } from '../core/dom.js';
import { compareText } from '../core/format.js';
import { rpcCall, rpcOn } from '../core/rpc.js';
import { t } from '../core/text.js';
import { showError, store } from '../model/state.js';
import { checkButton, setCheck } from '../ui/check.js';
import { iconEl } from '../ui/icons.js';
import { closeVaultArea, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';
import { informActions } from '../ui/statusbar.js';
import { askAi, endAsking } from './ask-ai.js';
import { backupTick, importNotes } from './import/all-notes.js';
import { selectLens } from './selection.js';
import { whenOpened } from './whose.js';
import { sendEdits } from './workspace/vault.js';

const SHOWN_KEYS = 4; // the keys and endings a row names
const LISTED = 200; // the notes a row lists; of other files the host sends as many

// The folder asked about: { path, new, start }, the host's words for it
// (`switch_vault`) and whether the first screen shows it. null: none.
let folder = null;
// What is chosen on the page: what to do with the notes, the rows that aren't
// ticked, whether a backup is made first, and the row whose files are listed.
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
    chosen = { importing: true, without: new Set(), backup: true, which: null };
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
registerAction({ id: 'folder.back', shortcut: 'Escape', when: () => !!folder?.start && onStart() && !store.getState().asking, run: back });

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
  const files = found.others.n + found.yaml.n;
  if (!found.notes.length && !found.refused.length && !found.own.n) {
    const lines = [files ? t('folder.none', { n: files }) : t('folder.empty')];
    if (files && folder.start) lines.push(t('folder.none_papers'));
    return show(against(lines, t('vault.open_anyway'), () => open([])));
  }
  const title = head(t('folder.looked'));
  title.append(another());
  const importable = found.notes.length > 0;
  chosen.importing = importable;
  const main = newEl('div', 'folder__main');
  const go = button('', () => open(taken(found)), 'btn--primary');
  const table = rows(found);
  const choices = importable ? choose(found) : { parts: [], fill() {} };
  main.append(title, newEl('div', 'section-head', t('folder.found')), table.el, ...choices.parts);
  fill = () => {
    const n = taken(found).length;
    go.textContent = n ? t('folder.go_import', { n }) : t('folder.go_open');
    table.fill();
    choices.fill();
  };
  fill();
  show([main, foot(t('folder.settings_note'), go)]);
}

// The rows with a tick, and which of the notes that can be imported are in
// each. A note may be in several: it is left out if one of them isn't ticked.
const TICKED = {
  headed: note => note.keys || note.drops,
  dropped: note => note.drops,
  lost: note => note.own,
  links: note => note.links,
};

// The notes the main button imports.
function taken({ notes }) {
  if (!chosen.importing) return [];
  const without = [...chosen.without].map(row => TICKED[row]);
  return notes.filter(note => !without.some(isIn => isIn(note)));
}

// The keys `notes` have in `field`, the most frequent first.
function keysOf(notes, field) {
  const often = new Map();
  for (const note of notes) for (const key of note[field] ?? []) often.set(key, (often.get(key) ?? 0) + 1);
  return [...often].sort(([a, n], [b, m]) => m - n || compareText(a, b)).map(([key]) => key);
}

// What was found, a row for each that there is: what it is, and what becomes
// of it. Which files they are is listed at a press, one list at a time.
function rows(found) {
  const el = newEl('div', 'folder__rows');
  const fills = [];
  // `files`: { n, first }, of `first` what is said of one and its path.
  const row = (name, icon, what, meta, does, files, warns = false) => {
    const line = newEl('div', 'list-row folder__row');
    const ticks = Object.hasOwn(TICKED, name);
    const words = newEl(ticks ? 'label' : 'span', 'folder__what');
    words.append(newEl('span', 'row-title', what), ...(meta ? [newEl('span', 'meta', meta)] : []));
    const note = newEl('span', 'note', `${does} `);
    line.append(ticks ? tick(name, words, line) : newEl('span'), iconEl(icon), words, note);
    line.classList.toggle('is-warning', warns);
    which(name, files, note, line);
    el.append(line);
  };
  const tick = (name, words, line) => {
    const check = checkButton(() => {
      if (!chosen.without.delete(name)) chosen.without.add(name);
      fill();
    });
    check.id = `folder-${name}`;
    words.htmlFor = check.id;
    fills.push(() => {
      const on = chosen.importing && !chosen.without.has(name);
      setCheck(check, on, t('notes.take'));
      check.disabled = !chosen.importing;
      line.classList.toggle('is-out', !on);
    });
    return check;
  };
  const which = (name, { n, first }, note, line) => {
    const list = newEl('div', 'folder__which');
    list.id = `folder-which-${name}`;
    const press = newEl('button', 'folder__which-btn');
    press.type = 'button';
    press.setAttribute('aria-controls', list.id);
    press.addEventListener('click', () => {
      chosen.which = chosen.which === name ? null : name;
      fill();
    });
    fills.push(() => {
      const on = chosen.which === name;
      if (on && !list.hasChildNodes()) list.append(...listed(n, first()));
      press.textContent = on ? t('folder.hide_them') : t('folder.which');
      press.setAttribute('aria-expanded', String(on));
      list.hidden = !on;
    });
    note.append(press);
    line.append(list);
  };
  const some = names => names.slice(0, SHOWN_KEYS).join(' \u00B7 ');
  const of = (notes, say = () => '') => ({ n: notes.length, first: () => notes.slice(0, LISTED).map(note => [note.path, say(note)]) });
  const plain = ({ n, first }) => ({ n, first: () => first.map(path => [path, '']) });

  const { notes, refused, folders, own, yaml, others, kinds, unread } = found;
  const all = [...notes, ...refused];
  const isIn = Object.fromEntries(Object.entries(TICKED).map(([name, test]) => [name, notes.filter(test)]));
  const { headed, dropped, lost, links } = isIn;
  if (all.length) row('notes', '#i-note', t('folder.notes', { n: all.length }), folders ? t('folder.in_folders', { n: folders }) : '', t('folder.notes_does', { n: all.length }), of(all));
  if (headed.length) row('headed', '#i-text-bullet-list-ltr', t('folder.headed', { n: headed.length }), some(keysOf(headed, 'keys')), t('folder.headed_does'), of(headed, note => [...(note.keys ?? []), ...(note.drops ?? [])].join(', ')));
  if (dropped.length) row('dropped', '#i-warning', keysOf(dropped, 'drops').join(', '), t('folder.in_notes', { n: dropped.length }), t('folder.drops_does'), of(dropped, note => note.drops.join(', ')), true);
  if (lost.length) row('lost', '#i-library', t('folder.lost', { n: lost.length }), '', t('folder.lost_does', { n: lost.length }), of(lost));
  if (links.length) {
    const n = links.reduce((sum, note) => sum + note.links, 0);
    row('links', '#i-link', t('folder.links', { n }), t('folder.in_notes', { n: links.length }), t('folder.links_does', { n }), of(links, note => t('folder.links', { n: note.links })));
  }
  if (refused.length) row('refused', '#i-warning', t('folder.refused', { n: refused.length }), '', t('folder.refused_does', { n: refused.length }), of(refused, ({ why }) => why ?? t('notes.read_only')), true);
  if (own.n) row('own', '#i-library', t('folder.own', { n: own.n }), '', t('folder.own_does', { n: own.n }), plain(own));
  if (yaml.n) row('yaml', '#i-document', t('folder.yaml', { n: yaml.n }), '', t('folder.yaml_does', { n: yaml.n }), plain(yaml));
  if (others.n) row('others', '#i-document-pdf', t('folder.others', { n: others.n }), some(kinds), t('folder.others_does', { n: others.n }), plain(others));
  if (unread.n) row('unread', '#i-folder', t('folder.unread', { n: unread.n }), '', t('folder.unread_does'), plain(unread), true);
  return { el, fill: () => fills.forEach(one => one()) };
}

// The `files`, [path, what is said of it], and how many of the `n` aren't
// among them.
function listed(n, files) {
  const lines = files.map(([path, say]) => {
    const one = newEl('div');
    one.append(newEl('span', 'mono', path), ' ', newEl('span', 'meta', say));
    return one;
  });
  if (n > files.length) lines.push(newEl('div', 'meta', t('folder.more', { n: n - files.length })));
  return lines;
}

// What to do with the notes, and the import's tick, off while none is
// imported: choosing moves nothing.
function choose(found) {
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
      const copies = taken(found).length > 0;
      tiles.forEach((tile, i) => tile.setAttribute('aria-pressed', String(importing === (i === 0))));
      if (folder.new !== 'folder') return; // nothing lies beside the home folder or a drive
      const focused = options.contains(document.activeElement);
      const tick = backupTick(folder.path, backup && copies, () => {
        chosen.backup = !chosen.backup;
        fill();
      });
      tick.classList.toggle('is-off', !copies);
      tick.querySelector('.check').disabled = !copies;
      options.replaceChildren(tick);
      if (focused) tick.querySelector('.check').focus({ preventScroll: true });
    },
  };
}

// ----------------------------------------------------------------------------
// Open the folder, which makes it a vault; once it is open and read, `notes` of
// it are imported, or the status bar says that none are. From the first screen,
// whether AI may help is asked before (features/ask-ai.js), and the notes show
// in Documents as they come in.
function open(notes) {
  const { path, start } = folder;
  const backup = chosen.backup && folder.new === 'folder';
  const waiting = !!page.querySelector('.folder__way'); // there are notes to import
  const step = () => {
    if (start && notes.length) selectLens('documents');
    if (notes.length) importNotes(new Set(notes.map(note => note.path)), backup);
    else if (waiting) informActions(t('folder.opened', { folder: store.getState().vault_name }), [{ label: t('notes.all'), run: () => runAction('notes.import_all') }]);
  };
  if (start) return askAi(enter => openFolder(path, () => enter(step), endAsking));
  const controls = [...page.querySelectorAll('button')].filter(el => !el.disabled);
  const sending = on => controls.forEach(el => { el.disabled = on; });
  sending(true);
  openFolder(path, step, () => sending(false));
}

// `run` once the folder at `path` is open, `failed` if it isn't.
function openFolder(path, run, failed) {
  sendEdits();
  rpcCall('switch_vault', { path, sure: true }).then(({ path: opening }) => whenOpened(run, opening, failed)).catch(e => {
    failed();
    showError(e.message);
  });
}
