// The welcome (ui.md#the-welcome): the main view while no vault is open, once
// the host has answered `ready` with none to open (`welcome`; a vault it
// opens says so only once its files are listed). `body[data-vault="none"]`
// says it is shown (css/areas/welcome.css). New vault... makes a vault in a
// folder of its own (`new_vault`, its sheet `newVaultSheet`); Open a
// vault... picks one on the host (`switchVault`).

import { $, accEl } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { store } from '../model/state.js';
import { switchVault } from './workspace/vault.js';

const welcomeEl = $('welcome');
let making = false; // New vault's sheet is open on the welcome

function renderWelcome() {
  const { welcome, vault_state } = store.getState();
  const shown = welcome && vault_state === 'none';
  if (shown) document.body.dataset.vault = 'none';
  else delete document.body.dataset.vault;
  welcomeEl.hidden = !shown;
  if (!shown) {
    making = false;
    welcomeEl.replaceChildren();
    return;
  }
  const col = accEl('div', 'welcome__col');
  col.append(accEl('h1', 'page-title', t('welcome.title')), accEl('p', 'page-text', t('welcome.text')));
  const tiles = accEl('div', 'welcome__tiles');
  const make = welcomeTile(t('vault.new_dots'), t('welcome.new_note'), t('welcome.new_tag'), () => {
    making = !making;
    renderWelcome();
  });
  make.classList.add('welcome__tile--main');
  make.setAttribute('aria-expanded', String(making));
  tiles.append(make, welcomeTile(t('vault.open_dots'), t('welcome.open_note'), t('welcome.open_tag'), switchVault));
  col.append(tiles);
  if (making) {
    col.append(newVaultSheet(() => {
      making = false;
      renderWelcome();
    }));
  }
  col.append(accEl('p', 'note', t('welcome.foot')));
  welcomeEl.replaceChildren(col);
  if (making) welcomeEl.querySelector('input')?.focus();
}

function welcomeTile(name, note, tag, run) {
  const tile = accEl('button', 'tile welcome__tile');
  tile.type = 'button';
  tile.append(accEl('span', 'subtitle', name), accEl('span', 'note', note), accEl('span', 'label', tag));
  tile.addEventListener('click', run);
  return tile;
}

// New vault's sheet: its name and the folder it goes into, `vaults_in` (the
// user's Documents\Avelor) until another is picked; Create vault makes it
// (`new_vault`), and the `vault` event that follows closes what shows it.
// A refusal (a name that is no folder's, a folder that isn't empty) stays
// on the sheet. `cancel()` closes it.
function newVaultSheet(cancel) {
  let parent = store.getState().vaults_in;
  const sheet = accEl('div', 'welcome__sheet');
  const form = accEl('div', 'form-grid');
  const name = accEl('input', 'form-input');
  name.id = 'new-vault-name';
  name.autocomplete = 'off';
  name.spellcheck = false;
  const nameLabel = accEl('label', 'label', t('vault.new_name'));
  nameLabel.htmlFor = name.id;
  const nameField = accEl('div', 'form-field');
  nameField.append(name);
  const folder = accEl('span', 'mono truncate-start', parent);
  folder.title = parent;
  const browse = accEl('button', 'btn push', t('watch.browse'));
  browse.type = 'button';
  browse.addEventListener('click', () => {
    rpcCall('pick_folder', { title: t('vault.new_pick'), full: true }).then(({ path }) => {
      if (!path) return;
      parent = path;
      folder.textContent = folder.title = path;
    });
  });
  const folderField = accEl('div', 'form-field');
  folderField.append(folder, browse);
  form.append(nameLabel, nameField, accEl('span', 'label', t('vault.new_folder')), folderField);

  const error = accEl('p', 'error-note');
  error.hidden = true;
  const create = accEl('button', 'btn btn--primary', t('vault.new_create'));
  create.type = 'button';
  create.disabled = true;
  const cancelBtn = accEl('button', 'btn btn--ghost', t('field.cancel'));
  cancelBtn.type = 'button';
  cancelBtn.addEventListener('click', cancel);
  const send = () => {
    if (create.disabled) return;
    create.disabled = true;
    rpcCall('new_vault', { name: name.value, parent }).catch(e => {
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
  const actions = accEl('div', 'welcome__actions');
  actions.append(create, cancelBtn);
  sheet.append(accEl('div', 'label', t('vault.new_head')), form, accEl('p', 'note', t('vault.new_note')), error, actions);
  return sheet;
}

store.subscribe([state => state.welcome, state => state.vault_state], renderWelcome);
