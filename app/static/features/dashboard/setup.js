// The Getting started card (ui.md#dashboard): the vault's setup in four
// steps, each done when the page says so, none ticked by hand -- Make a
// vault; Say who you are (a name made a contact and the vault's `me`,
// `makeMe`); Put something in (+ Source's entries, `addSourceItems`); and,
// when the user wants it, Choose who reads scans and answers questions (the
// fix `aiFix` offers, as the assistant's guide does). While the vault holds
// nothing, a line under the steps says it won't stay so. Once all are done
// the card closes itself (`setupDone`, features/dashboard/dashboard.js).

import { accEl } from '../../core/dom.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { entities, makeMe, me, vaultSettings } from '../../model/entities.js';
import { showError, store, vaultOpen } from '../../model/state.js';
import { iconEl } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { addSourceItems } from '../sources.js';
import { aiFix, aiModelOf, aiProvider } from '../workspace/models.js';

// Whether the vault holds anything but contacts and bank accounts: what
// came in or was written.
function holdsSomething() {
  for (const doc of entities.values()) {
    if (doc.kind !== 'contact' && doc.kind !== 'bank-account') return true;
  }
  return false;
}

// The steps as the page is now: `{ done, title, tag?, note, action? }`,
// `action()` the control of a step to do.
function steps() {
  const { vault_path } = store.getState();
  const contact = entities.get(me());
  const choice = vaultSettings().chat_model;
  const chat = aiModelOf(choice);
  return [
    { done: vaultOpen(), title: t('setup.vault'), note: vault_path },
    {
      done: !!contact, title: t('setup.me'),
      note: contact ? t('setup.me_done', { name: contact.title }) : t('setup.me_note'),
      action: nameAnswer,
    },
    {
      done: holdsSomething(), title: t('setup.in'),
      note: holdsSomething() ? t('setup.in_done') : t('setup.in_note'),
      action: addSourceButton,
    },
    {
      done: !chat.problem, title: t('setup.ai'), tag: t('setup.when_you_want'),
      note: chat.problem ? t('setup.ai_note') : t('setup.ai_done', { name: aiProvider(chat.account.kind).name, model: chat.model }),
      action: () => aiButton(chat, choice),
    },
  ];
}

// Whether every step is done: the card closes itself.
export function setupDone() {
  return steps().every(step => step.done);
}

// The card's head (how many are done), its steps, and while the vault holds
// nothing the line under them.
export function renderSetup() {
  const all = steps();
  const count = accEl('span', 'meta', t('setup.count', { n: all.filter(step => step.done).length, total: all.length }));
  const list = accEl('div', 'setup');
  list.append(...all.map(stepEl));
  const empty = holdsSomething() ? [] : [accEl('p', 'note setup__empty', t('dash.empty_vault'))];
  return { head: [count], body: [list, ...empty] };
}

function stepEl({ done, title, tag, note, action }) {
  const el = accEl('div', done ? 'setup__step setup__step--done' : 'setup__step');
  const mark = accEl('span', 'setup__mark');
  mark.setAttribute('role', 'img');
  mark.setAttribute('aria-label', done ? t('setup.done') : t('setup.open'));
  if (done) mark.append(iconEl('#i-checkmark'));
  const head = accEl('span', 'row-title', title);
  if (tag) head.append(' ', accEl('span', 'label', tag));
  const body = accEl('div', 'setup__body');
  body.append(head, accEl('span', 'note', note));
  el.append(mark, body);
  if (!done && action) el.append(action());
  return el;
}

// The name and Save, built once, so a redraw keeps what is typed.
const nameInput = accEl('input', 'input');
nameInput.placeholder = t('setup.your_name');
nameInput.setAttribute('aria-label', t('setup.your_name'));
const nameSave = accEl('button', 'btn', t('field.save'));
nameSave.type = 'button';
const nameRow = accEl('span', 'setup__answer');
nameRow.append(nameInput, nameSave);
const saveName = () => {
  const name = nameInput.value.trim();
  if (name) makeMe(name);
};
nameSave.addEventListener('click', saveName);
nameInput.addEventListener('keydown', e => {
  if (e.key === 'Enter') saveName();
});

function nameAnswer() {
  return nameRow;
}

function addSourceButton() {
  const button = accEl('button', 'btn', t('setup.add_source'));
  button.type = 'button';
  button.setAttribute('aria-haspopup', 'menu');
  button.addEventListener('click', ev => {
    ev.stopPropagation();
    showMenu(button, addSourceItems());
  });
  return button;
}

// A model picked here is the one conversations use.
function aiButton(chat, choice) {
  const fix = aiFix(chat, choice, picked => {
    rpcCall('set_vault_settings', { chat_model: picked }).catch(e => showError(e.message));
  });
  const button = accEl('button', 'btn', fix.label);
  button.type = 'button';
  button.addEventListener('click', ev => {
    if (fix.menu) ev.stopPropagation();
    fix.run(button);
  });
  return button;
}
