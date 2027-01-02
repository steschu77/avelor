// The AI offer (accounts.md#ai-offer): whether AI may help, with one letter as
// it comes out without and with it, and the answer, which sets up everything
// at once: the account, which model does what, and what runs by itself. It
// stands where it is put: AI models without a provider, and the way in
// (features/ask-ai.js), where Not now is an answer too.

import { newEl, placeChildren } from '../../core/dom.js';
import { rpcCall } from '../../core/rpc.js';
import { parts, t } from '../../core/text.js';
import { store } from '../../model/state.js';
import { noteCheck } from '../../ui/check.js';
import { iconEl } from '../../ui/icons.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import { notice } from '../../ui/page.js';
import { openLink } from '../selection.js';
import { AI_PROVIDERS, aiLimitOf, aiModelIsLocal, aiPrice, aiProvider } from './models.js';

const GET_OLLAMA = 'https://ollama.com/download';
// Where a provider gives out its keys.
const GET_KEY = {
  anthropic: 'https://platform.claude.com/settings/keys',
  openai: 'https://platform.openai.com/api-keys',
  mistral: 'https://console.mistral.ai/api-keys',
  gemini: 'https://aistudio.google.com/apikey',
};
const LIMIT = '10'; // USD a month, filled in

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
  letter.append(newEl('span', 'heading', t('ai.offer.example')), letterEl(LETTER));
  const head = newEl('tr');
  head.append(newEl('td'), newEl('th', 'heading', t('ai.offer.without')), newEl('th', 'heading', t('ai.offer.with')));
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
// questions, one for scans. Each way is `{ el, open, fill, usable, missing,
// reads, answer, leaves }`: what shows once it is chosen, `usable()` whether
// there is anything to use, `missing()` what is still to do before Use AI, or
// null, `reads()` whether scans are read (none: nothing is asked about what
// runs by itself), `answer()` what Use AI sets up, for `setUpAi`, and
// `leaves()` what leaves this PC. `changed` is called after each change.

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
    missing: () => (chat && scans !== undefined ? null : t('ai.offer.pick_first')),
    reads: () => scans !== null,
    answer: () => ({ connect: { provider: ollama.kind }, limit: null, chat, scans }),
    leaves: () => t('ai.offer.local_leaves'),
  };
}

// ----------------------------------------------------------------------------
// With a provider's key: one small, cheap model for everything, the
// provider's `proposed` one until the user changes it, within a limit.

// What keeps the answer from being sent, in words the page has.
class OfferError extends Error {}

function keyWay(changed) {
  const kinds = AI_PROVIDERS.filter(({ local }) => !local);
  let kind = kinds[0].kind;
  const typed = {}; // provider -> the key typed
  const picked = {}; // provider -> the model picked instead of the proposed one
  let listed = null; // { kind, key, models }, as they were asked for last
  let asking = false;

  const typedKey = () => (typed[kind] ?? '').trim();
  const envKey = () => store.getState().env_keys[kind];
  const hasKey = () => Boolean(typedKey() || envKey()?.key);
  // The models the key has; the environment's is taken without a typed one.
  const list = async () => {
    const ask = { kind, key: typedKey() };
    if (listed?.kind === ask.kind && listed.key === ask.key) return listed.models;
    const args = ask.key ? { provider: kind, key: ask.key } : { provider: kind };
    const { models } = await rpcCall('check_ai', args, { channel: 'check_ai' });
    listed = { ...ask, models };
    return models;
  };

  const input = newEl('input', 'form-input ai-offer__key');
  input.type = 'password';
  input.setAttribute('aria-label', t('accounts.key'));
  input.addEventListener('input', () => {
    typed[kind] = input.value;
    changed();
  });
  const where = buttonEl('btn btn--ghost', t('ai.offer.where_key'), () => openLink(GET_KEY[kind]));
  const fromEnv = newEl('span', 'note');
  const limit = newEl('input', 'form-input ai-offer__limit');
  limit.inputMode = 'decimal';
  limit.value = LIMIT;
  limit.setAttribute('aria-label', t('accounts.spend_limit'));
  limit.addEventListener('input', () => changed());
  const amount = newEl('span');
  amount.append('$', limit);
  const model = newEl('span', 'mono');
  const price = newEl('span', 'note');
  const change = buttonEl('btn btn--ghost', t('ai.offer.change'), async ev => {
    ev.stopPropagation();
    const of = kind;
    asking = true;
    changed();
    let models = null;
    let error = null;
    try {
      models = await list();
    } catch (e) {
      error = failure(e);
    }
    asking = false;
    changed(error);
    if (!models || kind !== of) return;
    showMenu(change, models.map(one => ({
      label: one.id, hint: aiPrice(one.price), checked: picked[of] ? one.id === picked[of].id : one.proposed,
      run: () => {
        picked[of] = one;
        changed();
      },
    })), { matchWidth: false });
  });
  const shownModel = () => picked[kind] ?? store.getState().proposed_models[kind] ?? { id: '', price: null };

  const providers = accSeg(t('ai.offer.provider'), kinds.map(one => [one.kind, one.name]), kind, to => {
    kind = to;
    changed();
  });
  const el = newEl('div', 'ai-offer__way');
  const form = newEl('div', 'form-grid');
  el.append(form);
  form.append(
    ...formRow(t('ai.offer.provider'), providers),
    ...formRow(t('accounts.key'), input, where, fromEnv),
    ...formRow(t('accounts.spend_limit'), ...parts('accounts.per_month', { amount })),
    ...formRow(t('accounts.model'), model, price, change),
  );

  return {
    el,
    open: () => input.focus({ preventScroll: true }),
    fill: () => {
      const env = envKey();
      const shown = shownModel();
      setSeg(providers, kind);
      if (input.value !== (typed[kind] ?? '')) input.value = typed[kind] ?? '';
      input.placeholder = aiProvider(kind).placeholder;
      fromEnv.hidden = !env?.key || Boolean(typedKey());
      fromEnv.textContent = env?.key ? t('ai.offer.env_key', { key: env.key, variable: env.variable }) : '';
      model.textContent = shown.id;
      price.textContent = t('ai.offer.price', { price: aiPrice(shown.price) });
      change.disabled = asking || !hasKey();
      change.title = hasKey() ? '' : t('ai.enter_key');
    },
    usable: () => true,
    missing: () => (hasKey() ? null : t('ai.enter_key')),
    reads: () => true,
    answer: async () => {
      const spend = aiLimitOf(limit.value);
      if (spend === undefined) throw new OfferError(t('accounts.limit_invalid'));
      const key = typedKey();
      const provider = kind;
      const proposed = shownModel().id;
      const models = await list();
      // The one picked may be another key's.
      const use = picked[provider] ? models.find(({ id }) => id === proposed) : models.find(one => one.proposed);
      if (!use) throw new OfferError(t('ai.offer.not_listed', { model: proposed }));
      if (spend !== null && !use.price) throw new OfferError(t('ai.unpriced_under_limit', { model: use.id }));
      return { connect: key ? { provider, key } : { provider }, limit: spend, chat: use.id, scans: use.id };
    },
    leaves: () => t('ai.offer.key_leaves', { name: aiProvider(kind).name, sealed: t('class.name.sealed') }),
  };
}

// ----------------------------------------------------------------------------
// As in Alex's papers: what the sample uses, `uses`, one { provider, models,
// local } per account (`sample_ai`), copied by the host with its key and limit.

const usesText = uses => uses.map(({ provider, models }) => `${aiProvider(provider).name}: ${models.join(', ')}`).join(' \u00B7 ');

function sampleWay(uses) {
  const el = newEl('div', 'ai-offer__way');
  el.append(newEl('div', 'page-text', t('ai.offer.sample_text')));
  const away = uses.filter(({ local }) => !local).map(({ provider }) => aiProvider(provider).name);
  return {
    el,
    fill: () => {},
    open: () => {},
    usable: () => true,
    missing: () => null,
    answer: () => ({ sample: true }),
    leaves: () => (away.length ? t('ai.offer.key_leaves', { name: away.join(', '), sealed: t('class.name.sealed') }) : t('ai.offer.local_leaves')),
  };
}

// ----------------------------------------------------------------------------
// Not now: what that means, and on. There is nothing to use.

function laterWay(later) {
  const el = newEl('div', 'ai-offer__way');
  const buttons = newEl('div', 'ai-offer__buttons');
  const go = buttonEl('btn btn--primary', t('ai.offer.go_on'), later);
  buttons.append(go);
  el.append(newEl('div', 'page-text', t('ai.offer.later_text')), buttons);
  return { el, fill: () => {}, open: () => go.focus({ preventScroll: true }), usable: () => false };
}

// ----------------------------------------------------------------------------
// Store an answer in the open vault: `{ sample }`, the sample's AI taken along,
// or `{ connect, limit, chat, scans, auto }`. The account comes first, so that
// nothing is picked of one that isn't there, and its limit before anything can
// use it. Resolves to `{ account, error }`, an account there may be with an
// error from after it.
export async function setUpAi({ sample, connect, limit, chat, scans, auto }) {
  let account = null;
  try {
    if (sample) ({ id: account } = await rpcCall('take_sample_ai'));
    else {
      ({ id: account } = await rpcCall('connect_ai', connect, { channel: 'connect_ai' }));
      const offered = [...new Set([chat, scans].filter(Boolean))];
      await rpcCall('set_ai_settings', { account, offered, spend_limit: limit });
      await rpcCall('set_vault_settings', {
        chat_model: { account, model: chat },
        reading: scans ? { auto, model: { account, model: scans } } : { auto: false },
        analysis: { level: 'medium', auto, model: { account, model: chat } },
      });
    }
    return { account, error: null };
  } catch (e) {
    return { account, error: failure(e) };
  }
}

// ----------------------------------------------------------------------------
// The offer: `{ el, sending }`. Use AI stores its answer; `sending()` says that
// it is still on its way, and `done(account, error)` is called once it is
// there, or with what went wrong after the account. With `onTheWay` in place of
// `done` it is a page of its own before there is a vault: Not now is offered
// too, nothing is stored, and `onTheWay(answer)` is called, null for Not now.
// The answers show once the host has said whether the sample's AI can be taken
// along.
export function aiOffer({ done, onTheWay = null }) {
  const el = newEl('div', 'ai-offer');
  let chosen = null;
  let auto = true;
  let sending = false;
  let failed = null;

  const changed = (error = null) => {
    failed = error;
    fill();
  };
  const ways = { local: localWay(() => changed()), key: keyWay(changed), ...(onTheWay ? { later: laterWay(() => onTheWay(null)) } : {}) };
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
    choice('key', '#i-cloud', t('ai.offer.key'), t('ai.offer.key_note'), t('ai.offer.key_cost')),
    ...(onTheWay ? [choice('later', '#i-edit', t('ai.offer.later'), t('ai.offer.later_note'), t('ai.offer.later_cost'))] : []),
  ];
  const choices = newEl('div', 'ai-offer__choices');
  rpcCall('sample_ai').catch(() => null).then(uses => {
    if (uses?.length) {
      ways.sample = sampleWay(uses);
      tiles.unshift(choice('sample', '#i-library', t('ai.offer.sample'), usesText(uses), t('ai.offer.sample_note')));
    }
    choices.append(...tiles.map(([, tile]) => tile));
    fill();
  });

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

  async function useAi() {
    sending = true;
    changed();
    let account = null;
    let wrong = null;
    try {
      const answer = { ...await ways[chosen].answer(), auto };
      if (onTheWay) return onTheWay(answer);
      ({ account, error: wrong } = await setUpAi(answer));
    } catch (e) {
      wrong = e instanceof OfferError ? e.message : failure(e);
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
    if (!way.usable()) return placeChildren(part, [way.el]);
    const missing = way.missing();
    if (way.reads) {
      const text = way.reads() ? t('ai.offer.by_itself') : t('ai.offer.by_itself_no_scans');
      byItself.fill(auto, text, text);
    }
    leaves.textContent = way.leaves();
    error.textContent = failed ?? '';
    use.disabled = sending || Boolean(missing);
    use.title = missing ?? '';
    placeChildren(part, [way.el, ...(way.reads ? [byItself.el] : []), leaves, ...(failed ? [error] : []), buttons]);
  }

  const body = newEl('div', 'ai-offer__body');
  body.append(onTheWay ? newEl('h1', 'page-title', t('ai.offer.title')) : newEl('div', 'pane-title', t('ai.offer.title')), newEl('div', 'page-text', t('ai.offer.note')), exampleEl(), choices, part);
  el.append(body);
  fill();
  return { el, sending: () => sending };
}
