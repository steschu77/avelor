// The welcome (ui.md#the-welcome): the main view while no vault is open, once
// the host has answered `ready` with none to open (`welcome`; a vault it
// opens says so only once its files are listed). `body[data-vault="none"]`
// says it is shown (css/areas/welcome.css). New vault... makes a vault in a
// folder of its own (`new_vault`, its sheet `newVaultSheet`); Open a
// vault... picks one on the host (`vault.switch`); Alex's papers opens the
// sample (features/sample.js). Where the host didn't open the last session's
// vault (`closed`), the main view says why instead (`closedView`). Meanwhile
// what needs a vault is greyed and says so (`askForVault`).

import { registerAction, runAction } from '../core/actions.js';
import { $, newEl } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { showError, store } from '../model/state.js';
import { closeVaultArea, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';
import { informActions } from '../ui/statusbar.js';
import { whenOpened } from './whose.js';

const welcomeEl = $('welcome');
let making = false; // New vault's sheet is open on the welcome

function renderWelcome() {
  const { welcome, vault_state, closed } = store.getState();
  const shown = welcome && vault_state === 'none';
  if (shown) document.body.dataset.vault = 'none';
  else delete document.body.dataset.vault;
  markNeedsVault(shown);
  welcomeEl.hidden = !shown;
  if (!shown) {
    making = false;
    welcomeEl.replaceChildren();
    return;
  }
  const col = newEl('div', 'welcome__col');
  col.append(...closed ? closedView(closed) : newcomerView());
  if (making) {
    col.append(newVaultSheet(() => {
      making = false;
      renderWelcome();
    }));
  }
  if (!closed) col.append(newEl('p', 'note', t('welcome.foot')));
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

function newcomerView() {
  const tiles = newEl('div', 'welcome__tiles');
  const make = welcomeTile(t('vault.new_dots'), t('welcome.new_note'), t('welcome.new_tag'), () => {
    making = !making;
    renderWelcome();
  });
  make.setAttribute('aria-expanded', String(making));
  make.classList.add('welcome__tile--main');
  tiles.append(make, welcomeTile(t('vault.open_dots'), t('welcome.open_note'), t('welcome.open_tag'), openVault),
    welcomeTile(t('sample.name'), t('sample.tile'), t('sample.tile_tag'), () => runAction('sample.open')));
  return [newEl('h1', 'page-title', t('welcome.title')), newEl('p', 'page-text', t('welcome.text')), tiles];
}

function welcomeTile(name, note, tag, run) {
  const tile = newEl('button', 'tile welcome__tile');
  tile.type = 'button';
  tile.append(newEl('span', 'subtitle', name), newEl('span', 'note', note), newEl('span', 'label', tag));
  tile.addEventListener('click', run);
  return tile;
}

const openVault = () => runAction('vault.switch');

// It was opened before, so a folder the host would ask about first was
// agreed to already.
function openAgain(path) {
  rpcCall('switch_vault', { path, sure: true }).catch(e => showError(e.message));
}

// New vault...: on the welcome its sheet; with a vault open a page of its
// own, which closes once the new vault opens (app.js); then `then` runs,
// what was pressed in the sample to bring something in (`bringIn`).
function newVault(then = null) {
  if (document.body.dataset.vault === 'none') {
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
// A refusal (a name that is no folder's, a folder that isn't empty) stays
// on the sheet. `cancel()` closes it; `then` runs in the new vault.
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
    });
  });
  const folderField = newEl('div', 'form-field');
  folderField.append(folder, browse);
  form.append(nameLabel, nameField, newEl('span', 'label', t('vault.new_folder')), folderField);

  const error = newEl('p', 'error-note');
  error.hidden = true;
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
      error.textContent = e.message;
      error.hidden = false;
      create.disabled = false;
    });
  };
  create.addEventListener('click', send);
  name.addEventListener('input', () => {
    create.disabled = !name.value.trim();
    error.hidden = true;
  });
  name.addEventListener('keydown', e => {
    if (e.key === 'Enter') send();
  });
  const actions = newEl('div', 'welcome__actions');
  actions.append(create, cancelBtn);
  sheet.append(newEl('div', 'label', t('vault.new_head')), form, newEl('p', 'note', t('vault.new_note')), error, actions);
  return sheet;
}

store.subscribe([state => state.welcome, state => state.vault_state], renderWelcome);
