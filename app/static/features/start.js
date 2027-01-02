// The first screen (ui.md#the-first-screen): while the host has no vault to
// open, it fills the window but for the status bar and asks what the user
// brings. A card's button asks whether AI may help (features/ask-ai.js), then
// makes the vault, in a folder named after the user (`new_vault`), and goes on
// in it with what the card says; Just looking opens the sample, Open a vault... and Open a folder... pick one on the host; a folder
// that isn't a vault yet is looked through in the cards' place
// (features/folder.js). An opened page (Settings, About) shows in its place
// until it is closed. Who has no vault of their own comes here from the sample
// too (`starting`), and back with Just looking or Esc.
// `body[data-start]` says it is shown (css/areas/start.css), from the host
// until `ready` is answered.

import { registerAction, runAction } from '../core/actions.js';
import { $, newEl } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { BLUEPRINTS } from '../model/blueprint.js';
import { makeMe } from '../model/entities.js';
import { showError, store } from '../model/state.js';
import { iconEl } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { closeVaultArea } from '../ui/page.js';
import { aiQuestion, askAi, endAsking } from './ask-ai.js';
import { folderPage } from './folder.js';
import { importFiles } from './import/files.js';
import { selectLens } from './selection.js';
import { addTopic } from './sidebar.js';
import { whenOpened } from './whose.js';
import { hasGoogleClient } from './workspace/client.js';
import { showHelpMenu } from './workspace/settings.js';
import { sendEdits } from './workspace/vault.js';

const startEl = $('start');

// What was typed, kept while a page is shown in its place: the user's name,
// the folder's (empty: it follows the user's), where it goes (null:
// `vaults_in`), and whether the folder's name is a field.
const NOTHING = { name: '', folder: '', parent: null, naming: false };
let typed = { ...NOTHING };
let bringing = null; // what was pressed in the sample to bring something in (`bringIn`): My papers goes on with it

// The first screen, in place of an opened page: New vault..., for who has none
// (`newVault`, features/welcome.js), from the sample with `then`, what runs in
// the new vault.
registerAction({
  id: 'start.open',
  run(then = null) {
    bringing = then;
    store.setState({ starting: store.getState().sample !== null });
    closeVaultArea();
    startEl.querySelector('.btn--primary').focus({ preventScroll: true });
  },
});

const toSample = () => store.setState({ starting: false });
registerAction({
  id: 'start.close', shortcut: 'Escape', when: () => store.getState().starting && !store.getState().asking && !startEl.hidden && !folderPage(), run: toSample,
});

// It goes as another vault opens, the sample from its start too, and as
// something in the sample is shown, from a page opened here.
store.subscribe([
  state => state.sample, state => state.selected_lens, state => state.selected_rev, state => state.selected_new,
  state => state.selected_thread, state => state.selected_chat, state => state.selected_day,
  state => state.shown_topic, state => state.filter,
], toSample);

const cards = 'cards';
let drawn = null; // what is shown: `cards`, a folder's page, the question, or nothing

function render() {
  const { welcome, closed, vault_state, vault_expanded, starting, asking } = store.getState();
  if (welcome === null) return; // the host's mark stays until `ready`
  if (vault_state !== 'none' && !starting) typed = { ...NOTHING };
  const shown = !vault_expanded && Boolean(asking || starting || (welcome && !closed && vault_state === 'none'));
  startEl.hidden = !shown;
  document.body.toggleAttribute('data-start', shown);
  if (asking === 'vault') return; // the question stays, answered
  const page = shown ? aiQuestion() ?? folderPage() ?? cards : null;
  if (page === drawn) return;
  const back = drawn && page !== aiQuestion();
  drawn = page;
  startEl.replaceChildren(...(shown ? [head(), page === cards ? body() : around(page)] : []));
  if (back) startEl.querySelector('.btn--primary:not(:disabled)')?.focus({ preventScroll: true });
}

function around(page) {
  const el = newEl('div', 'start__body');
  el.append(page);
  return el;
}

function button(label, run, kind = '') {
  const el = newEl('button', `btn ${kind}`.trim(), label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

function head() {
  const el = newEl('header', 'start__head');
  const tool = (icon, label, run) => {
    const one = button('', run, 'btn--ghost');
    one.append(iconEl(icon), label);
    return one;
  };
  const help = tool('#i-info', t('settings.help'), () => showHelpMenu(help));
  help.setAttribute('aria-haspopup', 'menu');
  el.append(newEl('span', 'start__app', 'Avelor'),
    tool('#i-settings', t('settings.name'), () => runAction('settings')), help);
  return el;
}

function body() {
  const { starting } = store.getState();
  const then = bringing;
  const page = newEl('div', 'start__page');
  const ways = newEl('div', 'start__ways');
  ways.append(
    then
      ? way('#i-document', t('start.papers'), t('start.papers_on_note'),
        button(t('start.papers_on'), () => bring(inDocuments(then)), 'btn--primary'))
      : way('#i-document', t('start.papers'), t('start.papers_note'),
        button(t('start.papers_go'), () => bring(inDocuments(() => importFiles(true)), true), 'btn--primary')),
    way('#i-mail', t('start.email'), hasGoogleClient() ? t('start.email_note') : t('start.email_note_client'),
      button(t('start.email_go'), () => bring(() => runAction('sources.add', 'google')))),
    way('#i-clipboard-task', t('start.going'), t('start.going_note'), goingButton()),
    way('#i-search', t('start.looking'), t('start.looking_note'),
      starting ? button(t('start.looking_back'), toSample) : button(t('start.looking_go'), () => runAction('sample.open'))),
  );
  const haves = newEl('div', 'start__haves');
  haves.append(
    have('#i-library', t('start.vault'), t('start.vault_note'), t('vault.open_dots')),
    have('#i-note', t('start.notes'), t('start.notes_note'), t('start.notes_go')),
  );
  page.append(newEl('span', 'label', t('welcome.title')), newEl('h1', 'page-title', t('start.title')), ways,
    keptRow(), haves, newEl('div', 'note', t('welcome.foot')));
  return around(page);
}

// What is going on, as a topic in the new vault: a trip, or a project for all
// else, its page open with the name to type.
function goingButton() {
  const topic = (name, label) => {
    const blueprint = BLUEPRINTS.find(one => one.name === name);
    return { label, icon: blueprint.icon, desc: blueprint.note, run: () => bring(() => addTopic(blueprint)) };
  };
  const el = button(t('start.going_go'), () => showMenu(el, [
    topic('travel', t('start.trip')), topic('project', t('start.other')),
  ]));
  el.setAttribute('aria-haspopup', 'menu');
  return el;
}

// One thing the user may bring; its button takes presses on all of the card.
function way(icon, name, note, go) {
  const el = newEl('div', 'start__way');
  el.append(iconEl(icon), newEl('span', 'subtitle', name), newEl('span', 'note', note), go);
  return el;
}

// Something the user has already: a folder, picked on the host.
function have(icon, name, note, label) {
  const el = newEl('div', 'start__have');
  const words = newEl('span', 'start__where');
  words.append(newEl('span', 'row-title', name), newEl('span', 'note', note));
  el.append(iconEl(icon), words, button(label, () => runAction('vault.switch')));
  return el;
}

// ----------------------------------------------------------------------------
// A folder's name out of a text: without what Windows allows in none.
const asFolder = text => text.replace(/[\\/:*?"<>|]/g, '').replace(/[. ]+$/, '').trim();

// The folder named after its owner; after an s German adds none.
function folderOf(name) {
  const owner = asFolder(name);
  if (!owner) return t('start.folder_plain');
  return /[s\xdfxz]$/i.test(owner) ? t('start.folder_of_s', { name: owner }) : t('start.folder_of', { name: owner });
}

const folderName = () => asFolder(typed.folder) || folderOf(typed.name);
const parentOf = () => typed.parent ?? store.getState().vaults_in;
const ownFolder = () => ({ name: folderName(), parent: parentOf() });

let refused = { folder: '', why: '' }; // the last folder the host was asked about, and why no vault can be made there
let showRefusal = () => {}; // the folder's row says why the host made none, its name open to change

// The user's name, and beside it the folder it names, which follows as one
// types; Change... makes the folder's name a field of its own, and Browse...
// picks where it goes. The host is asked about each folder named, so that one
// that is taken is said before a card is pressed.
function keptRow() {
  const row = newEl('div', 'start__kept');
  const who = newEl('label', 'start__where start__who');
  const name = newEl('input', 'input');
  name.id = 'start-name';
  name.autocomplete = 'off';
  name.spellcheck = false;
  name.maxLength = 60;
  name.placeholder = t('start.optional');
  name.value = typed.name;
  who.append(newEl('span', 'label', t('setup.your_name')), name, newEl('span', 'note', t('start.name_note')));

  const folder = newEl('div', 'start__folder');
  const where = newEl('div', 'start__where');
  const line = newEl('div', 'start__path');
  const path = newEl('span', 'mono truncate-start');
  const pathText = newEl('bdi'); // else the cut's direction moves a leading slash to the end
  path.append(pathText);
  const field = newEl('input', 'input input--mono');
  field.id = 'start-folder';
  field.autocomplete = 'off';
  field.spellcheck = false;
  field.setAttribute('aria-label', t('start.folder_name'));
  const note = newEl('span', 'note', t('start.folder_note'));
  const error = newEl('span', 'error-note');
  error.setAttribute('role', 'alert');
  line.append(path, field);
  where.append(newEl('span', 'label', t('start.folder')), line, note, error);
  const browse = button(t('watch.browse'), () => {
    rpcCall('pick_folder', { title: t('vault.new_pick'), full: true }).then(({ path: picked }) => {
      if (!picked) return;
      typed.parent = picked;
      moved();
    });
  });
  const change = button('', () => (typed.naming ? keep() : edit()));
  const acts = newEl('div', 'start__acts');
  acts.append(browse, change);
  folder.append(iconEl('#i-folder'), where, acts);
  row.append(who, folder);

  const draw = () => {
    const parent = parentOf();
    const slash = parent.includes('\\') ? '\\' : '/';
    const before = parent.endsWith(slash) ? parent : parent + slash;
    const whole = before + folderName();
    pathText.textContent = typed.naming ? before : whole;
    path.title = whole;
    field.hidden = browse.hidden = !typed.naming;
    change.textContent = typed.naming ? t('start.done') : t('start.change');
    const why = refused.folder === whole ? refused.why : '';
    error.textContent = why;
    error.hidden = !why;
    note.hidden = Boolean(why);
  };
  const refuse = why => {
    refused = { folder: path.title, why };
    draw();
  };
  const moved = () => {
    draw();
    const before = refused;
    rpcCall('check_new_vault', ownFolder(), { channel: 'check_new_vault' }).then(() => {
      if (refused === before) refuse(''); // else the host couldn't make it, said meanwhile
    }, e => e.code !== 'superseded' && refuse(e.message));
  };
  const edit = () => {
    typed.folder = field.value = folderName();
    typed.naming = true;
    draw();
    field.focus({ preventScroll: true });
  };
  const keep = () => {
    const given = asFolder(typed.folder);
    typed.folder = given === folderOf(typed.name) ? '' : given;
    typed.naming = false;
    draw();
  };
  name.addEventListener('input', () => {
    typed.name = name.value;
    moved();
  });
  field.addEventListener('input', () => {
    typed.folder = field.value;
    moved();
  });
  field.addEventListener('keydown', e => {
    if (e.key === 'Enter') keep();
  });
  showRefusal = why => {
    refuse(why);
    edit();
  };
  field.value = typed.folder;
  moved();
  return row;
}

// ----------------------------------------------------------------------------
// A card was pressed: the user picks files if it is `picking`, and is asked
// whether AI may help; then the vault is made, and `step` runs in it. That its
// folder can be made is asked first, as nothing should be answered in vain.
async function bring(step, picking = false) {
  const controls = [...startEl.querySelectorAll('.start__body :is(button, input)')];
  const sending = on => controls.forEach(el => { el.disabled = on; });
  sending(true);
  try {
    await rpcCall('check_new_vault', ownFolder());
  } catch (e) {
    sending(false);
    return showRefusal(e.message);
  }
  const n = picking ? await pickFiles() : 0;
  if (picking && !n) {
    sending(false);
    return startEl.querySelector('.btn--primary').focus({ preventScroll: true });
  }
  askAi(enter => makeVault(() => enter(step)), n);
}

// `step` in the Documents lens, where what it brings in shows.
const inDocuments = step => () => {
  selectLens('documents');
  step();
};

// Make the vault; once it is open, the user becomes its first contact, if
// named, and `run` runs.
function makeVault(run) {
  const name = typed.name.trim();
  sendEdits();
  rpcCall('new_vault', ownFolder()).then(() => whenOpened(async () => {
    if (name) await makeMe(name);
    run();
  })).catch(e => {
    endAsking();
    showRefusal(e.message);
  });
}

// How many files the user picked, which the host keeps for `importFiles`.
function pickFiles() {
  return rpcCall('pick_files').then(({ n }) => n, e => {
    showError(e.message);
    return 0;
  });
}

store.subscribe([state => state.welcome, state => state.closed, state => state.vault_state, state => state.vault_expanded,
  state => state.starting, state => state.folder, state => state.asking], render);
