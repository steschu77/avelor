// The Getting started card (ui.md#dashboard): the vault's setup in four
// steps, each done when the page says so, none ticked by hand -- Make a
// vault; Say who you are (a name made a contact and the vault's `me`,
// `makeMe`); Put something in (+ Source's entries, `addSourceItems`); and,
// when the user wants it, Choose who reads scans and answers questions (the
// fix `aiFix` offers, as the assistant's guide does). While the vault holds
// nothing, a line under the steps says it won't stay so. Once all are done
// the card closes itself (`setupDone`, features/dashboard/dashboard.js).

import { newEl, placeChildren } from '../../core/dom.js';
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
export function holdsSomething() {
  for (const doc of entities.values()) {
    if (doc.kind !== 'contact' && doc.kind !== 'bank-account') return true;
  }
  return false;
}

// The steps as the page is now: `{ done, title, tag?, note, action? }`,
// `action()` the control of a step to do, filled.
function steps() {
  const { vault_path } = store.getState();
  const contact = entities.get(me());
  const chat = aiModelOf(vaultSettings().chat_model);
  return [
    { done: vaultOpen(), title: t('setup.vault'), note: vault_path },
    {
      done: !!contact, title: t('setup.me'),
      note: contact ? t('setup.me_done', { name: contact.title }) : t('setup.me_note'),
      action: () => nameRow,
    },
    {
      done: holdsSomething(), title: t('setup.in'),
      note: holdsSomething() ? t('setup.in_done') : t('setup.in_note'),
      action: () => sourceButton,
    },
    {
      done: !chat.problem, title: t('setup.ai'), tag: t('setup.when_you_want'),
      note: chat.problem ? t('setup.ai_note') : t('setup.ai_done', { name: aiProvider(chat.account.kind).name, model: chat.model }),
      action: aiAction,
    },
  ];
}

// Whether every step is done: the card closes itself.
export function setupDone() {
  return steps().every(step => step.done);
}

// The card's head (how many are done), its steps, and while the vault holds
// nothing the line under them; built once, so a control of a step keeps its
// focus, and filled.
const count = newEl('span', 'meta');
const list = newEl('div', 'setup');
const empty = newEl('p', 'note setup__empty', t('dash.empty_vault'));
const stepEls = [];

export function renderSetup() {
  const all = steps();
  count.textContent = t('setup.count', { n: all.filter(step => step.done).length, total: all.length });
  all.forEach((step, i) => fillStep(stepEls[i] ??= stepEl(step), step));
  placeChildren(list, stepEls.map(step => step.el));
  return { head: [count], body: [list, ...(holdsSomething() ? [] : [empty])] };
}

function stepEl({ title, tag }) {
  const el = newEl('div');
  const mark = newEl('span', 'setup__mark');
  mark.setAttribute('role', 'img');
  const head = newEl('span', 'row-title', title);
  if (tag) head.append(' ', newEl('span', 'label', tag));
  const note = newEl('span', 'note');
  const body = newEl('div', 'setup__body');
  body.append(head, note);
  el.append(mark, body);
  return { el, mark, body, note, done: null };
}

function fillStep(step, { done, note, action }) {
  if (step.done !== done) {
    step.done = done;
    step.el.className = done ? 'setup__step setup__step--done' : 'setup__step';
    step.mark.setAttribute('aria-label', done ? t('setup.done') : t('setup.open'));
    step.mark.replaceChildren(...(done ? [iconEl('#i-checkmark')] : []));
  }
  step.note.textContent = note;
  placeChildren(step.el, [step.mark, step.body, ...(!done && action ? [action()] : [])]);
}

// The name and Save.
const nameInput = newEl('input', 'input');
nameInput.placeholder = t('setup.your_name');
nameInput.setAttribute('aria-label', t('setup.your_name'));
const nameSave = newEl('button', 'btn', t('field.save'));
nameSave.type = 'button';
const nameRow = newEl('span', 'setup__answer');
nameRow.append(nameInput, nameSave);
const saveName = () => {
  const name = nameInput.value.trim();
  if (name) makeMe(name);
};
nameSave.addEventListener('click', saveName);
nameInput.addEventListener('keydown', e => {
  if (e.key === 'Enter') saveName();
});

const sourceButton = newEl('button', 'btn', t('setup.add_source'));
sourceButton.type = 'button';
sourceButton.setAttribute('aria-haspopup', 'menu');
sourceButton.addEventListener('click', ev => {
  ev.stopPropagation();
  showMenu(sourceButton, addSourceItems());
});

// The fix of the model conversations use, as the vault has it now; a model
// picked here is the one they use.
function chatFix() {
  const choice = vaultSettings().chat_model;
  return aiFix(aiModelOf(choice), choice, picked => {
    rpcCall('set_vault_settings', { chat_model: picked }).catch(e => showError(e.message));
  });
}

const aiButton = newEl('button', 'btn');
aiButton.type = 'button';
aiButton.addEventListener('click', ev => {
  const fix = chatFix();
  if (fix.menu) ev.stopPropagation();
  fix.run(aiButton);
});

function aiAction() {
  aiButton.textContent = chatFix().label;
  return aiButton;
}
