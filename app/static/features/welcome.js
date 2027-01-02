// While no vault is open (ui.md#the-welcome), once the host has answered
// `ready` with none to open (`welcome`; a vault it opens says so only once its
// files are listed): where it didn't open the last session's vault (`closed`),
// the main view says why; else the first screen shows (features/start.js).
// Meanwhile what needs a vault is greyed and says so (`askForVault`);
// `body[data-vault="none"]` says so to the CSS (css/areas/welcome.css).
// New vault..., with its sheet (`newVaultSheet`).

import { registerAction, runAction } from '../core/actions.js';
import { $, newEl } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { showError, store } from '../model/state.js';
import { closeVaultArea, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';
import { informActions } from '../ui/statusbar.js';
import { whenOpened } from './whose.js';

const welcomeEl = $('welcome');
let making = false; // New vault's sheet is open in the main view

function renderWelcome() {
  const { welcome, vault_state, closed } = store.getState();
  const none = welcome && vault_state === 'none';
  if (none) document.body.dataset.vault = 'none';
  else delete document.body.dataset.vault;
  markNeedsVault(none);
  welcomeEl.hidden = !none || !closed;
  if (welcomeEl.hidden) {
    making = false;
    welcomeEl.replaceChildren();
    return;
  }
  const col = newEl('div', 'welcome__col');
  col.append(...closedView(closed));
  if (making) {
    col.append(newVaultSheet(() => {
      making = false;
      renderWelcome();
    }));
  }
  welcomeEl.replaceChildren(col);
  if (making) welcomeEl.querySelector('input')?.focus();
}

// Why the last session's vault isn't open: its opening wasn't shown, so it
// can be tried again, or a newer Avelor wrote it.
function closedView({ path, name, why }) {
  const where = newEl('div', 'note mono welcome__path', path);
  const row = newEl('div', 'welcome__actions');
  const another = button(t('welcome.another'), openVault);
  if (why === 'unfinished') row.append(button(t('welcome.again', { name }), () => openAgain(path)));
  row.append(another);
  row.firstChild.classList.add('btn--primary');
  const text = why === 'newer' ? t('welcome.newer') : t('welcome.unfinished', { name });
  return [newEl('h1', 'page-title', t('welcome.closed', { name })), where, newEl('div', 'page-text', text), row];
}

function button(label, run) {
  const el = newEl('button', 'btn', label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

const openVault = () => runAction('vault.switch');

// It was opened before, so a folder the host would ask about first was
// agreed to already.
function openAgain(path) {
  rpcCall('switch_vault', { path, sure: true }).catch(e => showError(e.message));
}

// New vault...: the first screen for who has none, its sheet in the main view
// that says why theirs isn't open; with a vault open a page of its own, which
// closes once the new vault opens (app.js); then `then` runs, what was pressed
// in the sample to bring something in (`bringIn`).
function newVault(then = null) {
  if (document.body.dataset.vault === 'none') {
    if (!store.getState().closed) return runAction('start.open');
    closeVaultArea();
    making = true;
    return renderWelcome();
  }
  openVaultOp('new-vault', t('vault.new_head'));
  const page = newEl('div', 'page');
  page.append(newVaultSheet(closeVaultArea, then));
  replaceVaultPage(page);
  page.querySelector('input').focus();
}
registerVaultPage('new-vault', { close: closeVaultArea });
registerAction({ id: 'vault.new', group: 'vault', title: t('vault.new_dots'), icon: '#i-library', page: true, run: newVault });

// New vault... and Open a vault..., where a page says it needs a vault.
export function vaultButtons() {
  const row = newEl('div', 'welcome__actions');
  const make = button(t('vault.new_dots'), () => newVault());
  make.classList.add('btn--primary');
  row.append(make, button(t('vault.open_dots'), openVault));
  return row;
}

// What was pressed needs a vault: the status bar says so, with New vault...
// and Open a vault....
export function askForVault() {
  informActions(t('vault.needs'), [
    { label: t('vault.new_dots'), run: () => newVault() },
    { label: t('vault.open_dots'), run: openVault },
  ]);
}

// What needs a vault, marked `data-needs-vault` in index.html: while none is
// open it is greyed and titled "Open a vault first", its field off, and a
// press on it asks for a vault instead (caught before its own handler).
const titles = new Map(); // a marked control -> its own title (null: none), while it is greyed

function markNeedsVault(none) {
  for (const el of document.querySelectorAll('[data-needs-vault]')) {
    if (none === titles.has(el)) continue;
    if (none) {
      titles.set(el, el.getAttribute('title'));
      el.title = t('vault.first');
      el.setAttribute('aria-disabled', 'true');
    } else {
      const own = titles.get(el);
      if (own === null) el.removeAttribute('title');
      else el.title = own;
      titles.delete(el);
      el.removeAttribute('aria-disabled');
    }
    for (const input of el.querySelectorAll('input')) input.disabled = none;
  }
}

document.addEventListener('click', e => {
  const el = document.body.dataset.vault === 'none' && e.target.closest?.('[data-needs-vault]');
  if (!el) return;
  e.preventDefault();
  e.stopPropagation();
  askForVault();
}, true);

// New vault's sheet: its name and the folder it goes into, `vaults_in` (the
// user's Documents\Avelor) until another is picked; Create vault makes it
// (`new_vault`), and the `vault` event that follows closes what shows it.
// A refusal (a name that is no folder's, a folder that isn't empty) is said
// as the name is typed (`check_new_vault`), in the note's place. `cancel()`
// closes it; `then` runs in the new vault.
function newVaultSheet(cancel, then = null) {
  let parent = store.getState().vaults_in;
  const sheet = newEl('div', 'welcome__sheet');
  const form = newEl('div', 'form-grid');
  const name = newEl('input', 'form-input');
  name.id = 'new-vault-name';
  name.autocomplete = 'off';
  name.spellcheck = false;
  const nameLabel = newEl('label', 'label', t('vault.new_name'));
  nameLabel.htmlFor = name.id;
  const nameField = newEl('div', 'form-field');
  nameField.append(name);
  const folder = newEl('span', 'mono truncate-start', parent);
  folder.title = parent;
  const browse = newEl('button', 'btn push', t('watch.browse'));
  browse.type = 'button';
  browse.addEventListener('click', () => {
    rpcCall('pick_folder', { title: t('vault.new_pick'), full: true }).then(({ path }) => {
      if (!path) return;
      parent = path;
      folder.textContent = folder.title = path;
      check();
    });
  });
  const folderField = newEl('div', 'form-field');
  folderField.append(folder, browse);
  form.append(nameLabel, nameField, newEl('span', 'label', t('vault.new_folder')), folderField);

  const note = newEl('p', 'note', t('vault.new_note'));
  const error = newEl('p', 'error-note');
  error.setAttribute('role', 'alert');
  const say = why => {
    error.textContent = why;
    error.hidden = !why;
    note.hidden = Boolean(why);
  };
  say('');
  const check = () => {
    if (!name.value.trim()) return say('');
    rpcCall('check_new_vault', { name: name.value, parent }, { channel: 'check_new_vault' })
      .then(() => say(''), e => e.code !== 'superseded' && say(e.message));
  };
  const create = newEl('button', 'btn btn--primary', t('vault.new_create'));
  create.type = 'button';
  create.disabled = true;
  const cancelBtn = newEl('button', 'btn btn--ghost', t('field.cancel'));
  cancelBtn.type = 'button';
  cancelBtn.addEventListener('click', cancel);
  const send = () => {
    if (create.disabled) return;
    create.disabled = true;
    rpcCall('new_vault', { name: name.value, parent }).then(() => {
      if (then) whenOpened(then);
    }).catch(e => {
      say(e.message);
      create.disabled = false;
    });
  };
  create.addEventListener('click', send);
  name.addEventListener('input', () => {
    create.disabled = !name.value.trim();
    check();
  });
  name.addEventListener('keydown', e => {
    if (e.key === 'Enter') send();
  });
  const actions = newEl('div', 'welcome__actions');
  actions.append(create, cancelBtn);
  sheet.append(newEl('div', 'label', t('vault.new_head')), form, note, error, actions);
  return sheet;
}

store.subscribe([state => state.welcome, state => state.vault_state], renderWelcome);
