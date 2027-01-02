// The AI offer (accounts.md#ai-offer): whether AI may help, with one letter as
// it comes out without and with it, and the answer, which sets up everything
// at once: the account, which model does what, and what runs by itself. It
// stands where it is put (AI models without a provider).

import { newEl, placeChildren } from '../../core/dom.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { noteCheck } from '../../ui/check.js';
import { iconEl } from '../../ui/icons.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import { notice } from '../../ui/page.js';
import { openLink } from '../selection.js';
import { aiModelIsLocal, aiProvider } from './models.js';

const GET_OLLAMA = 'https://ollama.com/download';

// ----------------------------------------------------------------------------
// the example: a letter, and what becomes of it without and with AI: `is`,
// what comes out, with a `label` and a `topic`, and `why`, how it comes to that

const LETTER = {
  from: [t('ai.offer.letter.from'), t('ai.offer.letter.from_address')],
  to: [t('ai.offer.letter.to'), t('ai.offer.letter.to_address')],
  day: t('ai.offer.letter.day'),
  about: t('ai.offer.letter.about'),
  sums: [
    [t('ai.offer.letter.used'), t('ai.offer.letter.used_sum')],
    [t('ai.offer.letter.due'), t('ai.offer.letter.due_sum')],
  ],
  end: t('ai.offer.letter.end'),
};

const NOTHING = { is: '\u2013' };
const ROWS = [
  [t('ai.offer.title_row'), { is: LETTER.from[0], why: t('ai.offer.title_without_why') }, { is: t('ai.offer.title_with') }],
  [t('ai.offer.date_row'), { is: t('ai.offer.date_without'), why: t('ai.offer.date_without_why') },
    { is: t('ai.offer.date_with'), why: t('ai.offer.date_with_why') }],
  [t('ai.offer.filed_row'), { is: t('ai.offer.filed_without') }, {
    is: t('ai.offer.filed_with'), label: t('ai.offer.filed_label'), topic: t('ai.offer.filed_topic'), why: t('ai.offer.filed_with_why'),
  }],
  [t('ai.offer.to_do_row'), NOTHING, { is: t('ai.offer.to_do_with'), why: t('ai.offer.to_do_with_why') }],
  [t('ai.offer.scan_row'), { is: t('ai.offer.scan_without') }, { is: t('ai.offer.scan_with'), why: t('ai.offer.scan_with_why') }],
  [t('ai.offer.question_row'), NOTHING, { is: t('ai.offer.question_with'), why: t('ai.offer.question_with_why') }],
];

// The letter as it came in the mail.
function letterEl({ from, to, day, about, sums, end }) {
  const sender = newEl('div', 'mailed__from');
  sender.append(newEl('b', '', from[0]), newEl('span', '', from[1]));
  const address = newEl('span', '', to[0]);
  address.append(newEl('br'), to[1]);
  const head = newEl('div', 'mailed__to');
  head.append(address, newEl('span', '', day));
  const list = newEl('div', 'mailed__sums');
  list.append(...sums.flat().map(text => newEl('span', '', text)));
  const el = newEl('div', 'mailed');
  el.append(sender, head, newEl('p', 'mailed__about', about), list, newEl('p', '', end));
  return el;
}

function resultCell({ is, label, topic, why }) {
  const cell = newEl('td', '', is);
  if (label) cell.append(' ', newEl('span', 'chip chip--label', label));
  if (topic) {
    const chip = newEl('span', 'chip');
    chip.append(iconEl('#i-home'), topic);
    cell.append(' ', chip);
  }
  if (why) cell.append(' ', newEl('span', 'note ai-offer__why', why));
  return cell;
}

function exampleEl() {
  const letter = newEl('div', 'ai-offer__letter');
  letter.append(newEl('span', 'label', t('ai.offer.example')), letterEl(LETTER));
  const head = newEl('tr');
  head.append(newEl('td'), newEl('th', 'label', t('ai.offer.without')), newEl('th', 'label', t('ai.offer.with')));
  const table = newEl('table', 'ai-offer__table');
  table.append(head, ...ROWS.map(([name, without, by]) => {
    const row = newEl('tr');
    row.append(newEl('td', 'note', name), resultCell(without), resultCell(by));
    return row;
  }));
  const el = newEl('div', 'ai-offer__example');
  el.append(letter, table);
  return el;
}

// ----------------------------------------------------------------------------
// the parts

function buttonEl(className, label, onClick) {
  const button = newEl('button', className, label);
  button.type = 'button';
  button.addEventListener('click', onClick);
  return button;
}

// A row of the answer's form: its name, and what it is set with.
function formRow(name, ...controls) {
  const field = newEl('div', 'form-field form-field--wrap');
  field.append(...controls);
  return [newEl('span', 'label', name), field];
}

// What went wrong, in words; null for a call that was cancelled or replaced.
function failure(e) {
  return ['cancelled', 'superseded'].includes(e.code) ? null : e.message;
}

// ----------------------------------------------------------------------------
// On this PC: the models Ollama has here, one picked for the analysis and the
// questions, one for scans. Each way is `{ el, open, fill, usable, reads,
// picked, leaves }`: what shows once it is chosen, `usable()` whether there is
// anything to use, `reads()` whether scans are read, `picked()` what Use AI
// sends (null while something is missing), `leaves` what leaves this PC.
// `changed` is called after each change.

function localWay(changed) {
  const ollama = aiProvider('ollama');
  const el = newEl('div', 'ai-offer__way');
  // null, 'looking', { error } or the models that run here
  let found = null;
  let chat = null;
  let scans; // null: scans stay without text; undefined: not picked yet

  const look = () => {
    found = 'looking';
    rpcCall('check_ai', { provider: ollama.kind }, { channel: 'check_ai' }).then(({ models }) => {
      found = models.filter(({ id }) => aiModelIsLocal({ kind: ollama.kind, address: ollama.address }, id));
      const readers = scanReaders();
      chat = found.length === 1 ? found[0].id : null;
      scans = readers.length > 1 ? undefined : readers[0]?.id ?? null;
      changed();
    }, e => {
      if (e.code === 'superseded') return;
      const away = ['network', 'timeout', 'cancelled'].includes(e.code);
      found = { error: away ? t('ai.offer.no_ollama') : e.message };
      changed();
    });
    changed();
  };
  const usable = () => Array.isArray(found) && found.length > 0;
  // Without those that say they don't read images.
  const scanReaders = () => found.filter(({ images }) => images !== false);

  const box = (label, items) => {
    const button = newEl('button');
    button.addEventListener('click', ev => {
      ev.stopPropagation();
      showMenu(button, items(), { matchWidth: true });
    });
    return {
      el: button,
      fill: picked => {
        dropBox(button, picked);
        button.setAttribute('aria-label', `${label}: ${picked}`);
      },
    };
  };
  const pick = (model, picked, run) => ({ label: model.id, checked: model.id === picked, run: () => { run(model.id); changed(); } });
  const chatBox = box(t('ai.offer.for_chat'), () => found.map(model => pick(model, chat, id => { chat = id; })));
  const scansBox = box(t('ai.offer.for_scans'), () => [
    ...scanReaders().map(model => pick(model, scans, id => { scans = id; })),
    { label: t('ai.offer.scans_unread'), separator: true, checked: scans === null, run: () => { scans = null; changed(); } },
  ]);
  const noReader = newEl('span', 'note', t('ai.offer.no_reader'));
  const form = newEl('div', 'form-grid');
  const scansRow = formRow(t('ai.offer.for_scans'), scansBox.el, noReader);
  form.append(...formRow(t('ai.offer.for_chat'), chatBox.el), ...scansRow);

  const text = newEl('div', 'page-text');
  const buttons = newEl('div', 'ai-offer__buttons');
  buttons.append(buttonEl('btn', t('ai.offer.get_ollama'), () => openLink(GET_OLLAMA)), buttonEl('btn', t('ai.offer.look_again'), look));

  const fill = () => {
    if (usable()) {
      chatBox.fill(chat ?? t('models.pick'));
      scansBox.fill(scans === undefined ? t('models.pick') : scans ?? t('ai.offer.scans_unread'));
      const reads = scanReaders().length > 0;
      scansBox.el.hidden = !reads;
      noReader.hidden = reads;
      placeChildren(el, [form]);
      return;
    }
    text.textContent = found === 'looking' ? t('ai.offer.looking') : found?.error ?? t('ai.offer.no_model');
    placeChildren(el, found === 'looking' ? [text] : [text, buttons]);
  };
  return {
    el, fill, usable,
    open: () => {
      if (!usable()) look();
    },
    reads: () => scans !== null,
    picked: () => (chat && scans !== undefined ? { connect: { provider: ollama.kind }, chat, scans } : null),
    leaves: t('ai.offer.local_leaves'),
  };
}

// ----------------------------------------------------------------------------
// The offer: `{ el, sending }`. Use AI stores the account first; `sending()`
// says that its picks are still on their way, and `done(account, error)` is
// called once they are there, or with what went wrong after the account.
export function aiOffer({ done }) {
  const el = newEl('div', 'ai-offer');
  let chosen = null;
  let auto = true;
  let sending = false;
  let failed = null;

  const changed = () => {
    failed = null;
    fill();
  };
  const ways = { local: localWay(changed) };
  const choice = (id, icon, name, ...notes) => {
    const tile = buttonEl('tile ai-offer__choice', undefined, () => {
      chosen = id;
      changed();
      ways[id].open();
    });
    tile.append(iconEl(icon), newEl('span', 'subtitle', name), ...notes.map(note => newEl('span', 'note', note)));
    return [id, tile];
  };
  const tiles = [
    choice('local', '#i-lock-closed', t('ai.offer.local'), t('ai.offer.local_note'), t('ai.offer.local_cost')),
  ];
  const choices = newEl('div', 'ai-offer__choices');
  choices.append(...tiles.map(([, tile]) => tile));

  const part = newEl('div', 'ai-offer__part');
  const byItself = noteCheck(() => {
    auto = !auto;
    changed();
  });
  const leaves = newEl('div', 'note');
  const error = notice('error');
  const use = buttonEl('btn btn--primary', t('ai.offer.use'), () => useAi());
  const buttons = newEl('div', 'ai-offer__buttons');
  buttons.append(use);

  // The account comes first, so that nothing is picked of one that isn't
  // there.
  async function useAi() {
    const { connect, chat, scans } = ways[chosen].picked();
    sending = true;
    changed();
    let account = null;
    let wrong = null;
    try {
      ({ id: account } = await rpcCall('connect_ai', connect, { channel: 'connect_ai' }));
      const offered = [...new Set([chat, scans].filter(Boolean))];
      await rpcCall('set_ai_settings', { account, offered });
      await rpcCall('set_vault_settings', {
        chat_model: { account, model: chat },
        reading: scans ? { auto, model: { account, model: scans } } : { auto: false },
        analysis: { level: 'medium', auto, model: { account, model: chat } },
      });
    } catch (e) {
      wrong = failure(e);
    }
    sending = false;
    if (account) done(account, wrong);
    else {
      failed = wrong;
      fill();
    }
  }

  function fill() {
    for (const [id, tile] of tiles) {
      tile.setAttribute('aria-pressed', String(id === chosen));
      tile.disabled = sending;
    }
    const way = ways[chosen];
    if (!way) return;
    way.fill();
    const picked = way.picked();
    const text = way.reads() ? t('ai.offer.by_itself') : t('ai.offer.by_itself_no_scans');
    byItself.fill(auto, text, text);
    leaves.textContent = way.leaves;
    error.textContent = failed ?? '';
    use.disabled = sending || !picked;
    use.title = picked ? '' : t('ai.offer.pick_first');
    placeChildren(part, [way.el, ...(way.usable() ? [byItself.el, leaves, ...(failed ? [error] : []), buttons] : [])]);
  }

  const body = newEl('div', 'ai-offer__body');
  body.append(newEl('div', 'pane-title', t('ai.offer.title')), newEl('div', 'page-text', t('ai.offer.note')), exampleEl(), choices, part);
  el.append(body);
  fill();
  return { el, sending: () => sending };
}
