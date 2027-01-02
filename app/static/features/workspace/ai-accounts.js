// Workspace -> AI models (accounts.md#account-panes): the open vault's AI
// providers, the menu that adds one, which model does what and what AI may
// read, an account's card
// and pane, and the pane of a new one until its key or address checks out. A
// required field (the key, Ollama's address) stays an input until the host
// has checked it; then it shows as text with its pen. A model picker's way
// here is the `models.open` action.

import { keyedList, newEl, placeChildren } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { money, pageDate } from '../../core/format.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { showError, store } from '../../model/state.js';
import { accounts, vaultSettings } from '../../model/entities.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import {
  addTile, detailHead, detailPane, draftKind, fillItemCard, fillStat, focusOnPage, itemCard, keptFailedRetry, listDetailPage,
  listSection, markCurrent, notice, openVaultOp, pageList, registerView, sentDrafts, stat, statCell, stats,
} from '../../ui/page.js';
import { checkButton, noteCheck, setCheck } from '../../ui/check.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { vaultButtons } from '../welcome.js';
import {
  checkFieldEdit, endFieldEdit, fillPenField, forgetFieldEdits, isFieldChecking, penField, resumeFieldEdit,
} from '../../ui/field.js';
import {
  AI_PROVIDERS, CLASSIFICATIONS, aiHost, aiModelOf, aiPickerWithHint, aiPrice, aiProvider, aiRunsHere, aiTitle, aiUsd, aiLimitReached, isAiAccount,
} from './models.js';
import { accountError, setAccountError, accountErrorText, accountFooter } from './accounts.js';
import { aiOffer } from './ai-offer.js';

const AI_STATUS_LABELS = {
  connected: t('accounts.status.connected'),
  disconnected: t('accounts.status.disconnected'),
  reconnect: t('accounts.status.needs_key'),
  running: t('accounts.status.running'),
  'not running': t('accounts.status.not_running'),
  unknown: '',
};

// account id -> 'loading' | { error } | [{ id, name, context_window, price }]
const aiModels = new Map();
// account id -> { offered?, spend_limit?, context_length? } sent, until done
const aiSettingsDrafts = sentDrafts();
// account id -> 'testing' | { ok, message } of the last Test
const aiTests = new Map();
// the running connect_ai: { account, field }, or null
let aiConnecting = null;
// the ids of the accounts the page knows
const known = new Set();

// The provider shown (the store's `shown_provider`).
const shownProvider = () => store.getState().shown_provider;
const showProvider = id => store.setState({ shown_provider: id });

// ----------------------------------------------------------------------------
// host events

rpcOn('accounts', ({ items }) => {
  const ids = new Set(items.map(item => item.id));
  for (const id of known) {
    if (!ids.has(id)) aiAccountRemoved(id);
  }
  for (const id of ids) known.add(id);
});
rpcOn('account', ({ id }) => known.add(id));
rpcOn('account_removed', ({ id }) => aiAccountRemoved(id));

function aiAccountRemoved(id) {
  known.delete(id);
  aiModels.delete(id);
  aiSettingsDrafts.forget(id);
  aiTests.delete(id);
  forgetFieldEdits(id);
}

// What to show for a failed AI account call; null for one that was
// cancelled or replaced. The host words what went wrong with a key, an
// address or a provider (`message`).
function aiErrorText(e, account) {
  switch (e.code) {
    case 'cancelled':
    case 'superseded':
      return null;
    case 'not_found':
    case 'not_initialized':
      return accountErrorText(e, account);
    default:
      return e.message;
  }
}

// What `model` of the AI account `account` is picked for: the names the
// Accounts page shows in its "Used by" column.
function aiUsersOf(account, model) {
  const { chat_model, reading, analysis } = vaultSettings();
  return [
    [chat_model, t('types.conversations')],
    [reading.model, t('models.reading')],
    [analysis.model, t('watch.step.analysis')],
  ].filter(([choice]) => choice?.account === account && choice?.model === model).map(([, name]) => name);
}

function aiStartDraft(kind) {
  const draft = `new:${kind}`;
  for (const field of ['key', 'address']) endFieldEdit(draft, field);
  showProvider(draft);
  focusDraft = true;
  render();
}

// Check and store a key or address (`field`) of `account` (an id, or
// 'new:<kind>' for a new account). A newer check supersedes a running one.
function aiConnect(account, field, value) {
  if (aiConnecting) resumeFieldEdit(aiConnecting.account, aiConnecting.field);
  const connect = { account, field };
  aiConnecting = connect;
  const kind = draftKind(account);
  checkFieldEdit(account, field, value);
  const args = kind ? { provider: kind, [field]: value } : { account, [field]: value };
  rpcCall('connect_ai', args, { channel: 'connect_ai' }).then(({ id, models }) => {
    if (aiConnecting === connect) aiConnecting = null;
    aiModels.set(id, models);
    endFieldEdit(account, field);
    if (kind) {
      for (const other of ['key', 'address']) endFieldEdit(account, other);
      if (shownProvider() === account) showProvider(id);
    }
    render();
  }, e => {
    if (e.code === 'superseded') return; // the newer check owns the field
    if (aiConnecting === connect) aiConnecting = null;
    resumeFieldEdit(account, field, aiErrorText(e, account));
    render();
  });
  render();
}

// Ask for the models: for the list (`models`), or for Test (`test`). For a
// render, which shows the loading state itself.
function aiRequestModels(account, op = 'models') {
  if (op === 'test') aiTests.set(account, 'testing');
  else aiModels.set(account, 'loading');
  rpcCall('list_ai_models', { account }).then(({ models }) => {
    aiModels.set(account, models);
    if (op === 'test') {
      const count = models.length;
      aiTests.set(account, { ok: true, message: t('accounts.works', { n: count }) });
    }
    render();
  }, e => {
    const message = aiErrorText(e, account) ?? t('accounts.models_cancelled');
    if (op === 'test') aiTests.set(account, { ok: false, message });
    else aiModels.set(account, { error: message });
    render();
  });
}

// List the models again (Refresh, Retry, Test).
function aiListModels(account, op = 'models') {
  aiRequestModels(account, op);
  render();
}

// The draft shows what was sent until the last call for the account has
// settled (the `account` event comes before each answer).
function aiSetSettings(account, change) {
  setAccountError(null);
  const settled = e => {
    const message = e && aiErrorText(e, account);
    setAccountError(message ? { account, message } : null);
    render();
  };
  aiSettingsDrafts.send(account, change, () => rpcCall('set_ai_settings', { account, ...change }))
    .then(() => settled(null), settled);
  render();
}

// The account's settings, with what was sent but isn't confirmed yet.
function aiSettings(account) {
  const saved = accounts.get(account) ?? {};
  const draft = aiSettingsDrafts.get(account) ?? {};
  return {
    offered: draft.offered ?? saved.offered ?? [],
    spend_limit: 'spend_limit' in draft ? draft.spend_limit : saved.spend_limit ?? null,
    context_length: draft.context_length ?? saved.context_length,
  };
}

// Tick or untick a model: ticked, the features' pickers offer it. A
// feature that picked an unticked model is refused until it picks another.
// The ticks are kept in the provider's order, which the pickers' menu
// follows, those it no longer lists after them.
function aiToggleOffered(account, modelId, on) {
  const offered = aiSettings(account).offered.filter(m => m !== modelId);
  if (on) offered.push(modelId);
  const list = aiModels.get(account);
  if (!Array.isArray(list)) return aiSetSettings(account, { offered });
  const listed = list.map(model => model.id).filter(id => offered.includes(id));
  aiSetSettings(account, { offered: [...listed, ...offered.filter(id => !listed.includes(id))] });
}

// ----------------------------------------------------------------------------
// formatting

// What was spent: "$3.18".
function aiCost(n) {
  return money(n ?? 0, 'USD');
}

// "12 calls this month, 2 not priced": what "This month" counts; calls of a
// model the price table doesn't know cost nothing there.
function aiSpentNote(spent) {
  const calls = spent?.calls ?? 0;
  const note = t('accounts.calls_this_month', { n: calls });
  return spent?.unpriced ? t('accounts.not_priced', { note, n: spent.unpriced }) : note;
}

function aiOfferedText(count) {
  return t('accounts.offered_n', { n: count });
}

// ----------------------------------------------------------------------------
// the list: cards and the AI provider menu

// ----------------------------------------------------------------------------
// the page: built as it opens, and again as the vault opens or closes; its
// cards are kept by account id, its pane is built for what is selected

// The page's elements; `detail`: the pane shown, `{ key, el, fill, first }`.
const els = {};
// A new pane's first field takes the focus once the pane is built
// (`aiStartDraft`).
let focusDraft = false;

// It follows the vault, the accounts, and what picked a model (the watches,
// the vault's settings: "Used by").
const render = registerView({
  id: 'models',
  follows: [
    state => state.vault_path, state => state.accounts_rev, state => state.watches_rev, state => state.entities_rev,
    state => state.settings_rev, state => state.vault_state,
  ],
  shape: state => !!state.vault_path,
  build: buildModels,
  fill: (_state, open) => {
    if (!open) return;
    fillList();
    fillDetail();
  },
  placed: open => {
    if (focusDraft && open) focusOnPage(els.detail.first?.());
    focusDraft = false;
  },
});

function buildModels(open) {
  els.list = pageList(t('workspace.models'), t('models.intro'));
  els.detail = null;
  if (!open) {
    els.list.append(newEl('div', 'page-text', t('accounts.no_vault')), vaultButtons());
    els.page = listDetailPage(els.list, detailPane());
    return els.page;
  }
  els.listTop = [...els.list.children];
  els.cards = keyedList(account => account.id, aiCard);
  els.providersHead = listSection(t('accounts.ai_providers'));
  els.addHead = listSection(t('models.section.add'));
  els.add = renderAiConnect();
  els.usesHead = listSection(t('models.uses'));
  els.uses = usesPart();
  els.readsHead = listSection(t('models.reads'));
  els.reads = readsPart();
  els.page = listDetailPage(els.list, detailPane());
  return els.page;
}

function fillList() {
  const all = [...accounts.values()].filter(isAiAccount);
  // What is gone, or nothing yet, gives way to the first.
  const shown = shownProvider();
  if (!draftKind(shown) && !all.some(({ id }) => id === shown)) showProvider(all[0]?.id ?? null);
  markCurrent(els.add, !!draftKind(shown));
  placeChildren(els.list, [
    ...els.listTop,
    ...(all.length ? [els.providersHead, ...els.cards(all)] : []),
    els.addHead, els.add, els.usesHead, els.uses.el, els.readsHead, els.reads.el,
  ]);
  els.uses.fill();
  els.reads.fill();
}

function fillDetail() {
  // The offer's account is there before its picks are.
  if (els.detail?.sending?.()) return;
  const selected = shownProvider();
  const key = selected ?? 'none';
  if (els.detail?.key !== key) {
    const kind = draftKind(selected) ?? accounts.get(selected)?.kind;
    els.detail = { key, ...(kind ? aiPane(selected, kind) : noProvider()) };
    placeChildren(els.page, [els.list, els.detail.el]);
  }
  els.detail.fill();
}

// Without a provider: the offer, then its account's pane.
function noProvider() {
  const el = detailPane();
  const offer = aiOffer({
    done: (account, message) => {
      setAccountError(message ? { account, message } : null);
      showProvider(account);
      render();
    },
  });
  el.append(offer.el, newEl('div', 'page-text', t('models.none_yet')));
  return { el, fill: () => {}, sending: offer.sending };
}

function aiCard({ id }) {
  const el = itemCard({
    onSelect: () => {
      showProvider(id);
      render();
    },
  });
  return { el, fill: account => fillAiCard(el, account) };
}

// AI models on `account`'s pane, or on the page as it is.
registerAction({
  id: 'models.open',
  run: account => {
    if (account) showProvider(account);
    openVaultOp('models');
  },
});

// An AI account's card; a local server's status is checked as soon as its
// card shows.
function fillAiCard(card, account) {
  if (aiProvider(account.kind).local && !aiModels.has(account.id)) aiRequestModels(account.id);
  const provider = aiProvider(account.kind);
  const status = aiModels.get(account.id) === 'loading' && account.status === 'unknown'
    ? t('accounts.status.checking') : AI_STATUS_LABELS[account.status] ?? account.status;

  const offered = aiOfferedText(account.offered?.length ?? 0);
  const key = account.variable ? t('accounts.key_from', { key: account.key, variable: account.variable }) : account.key;
  const meta = provider.local
    ? `${aiHost(account.address)} \u00b7 ${offered}`
    : account.key
      ? `${key} \u00b7 ${offered} \u00b7 ${t('accounts.spent_this_month', { amount: aiCost(account.spent?.cost) })}`
      : `${t('accounts.no_key')} \u00b7 ${offered}`;
  fillItemCard(card, {
    kind: provider.name,
    status,
    title: aiTitle(account.kind, account),
    sub: meta,
    current: account.id === shownProvider(),
  });
}

// ----------------------------------------------------------------------------
// which model does what (accounts.md#model-choice): the conversations', the
// reading's and the analysis's, whether the last two run by themselves as
// something comes in, and the analysis's level (`set_vault_settings`)

function usesPart() {
  const el = newEl('div', 'ai-uses');
  const save = change => {
    rpcCall('set_vault_settings', change).catch(e => showError(e.message));
  };
  const setReading = change => save({ reading: { ...vaultSettings().reading, ...change } });
  const setAnalysis = change => save({ analysis: { ...vaultSettings().analysis, ...change } });

  const chat = useRow(t('types.conversations'), t('feature.conversations'), chat_model => save({ chat_model }));
  const reading = useRow(t('models.reading'), t('feature.reading'), model => setReading({ model }));
  const autoRead = noteCheck(() => setReading({ auto: !vaultSettings().reading.auto }));
  const analysis = useRow(t('watch.step.analysis'), t('feature.analysis'), model => setAnalysis({ model }));
  const level = accSeg(t('watch.level'), [
    ['lite', t('watch.level.lite'), { title: t('models.level_lite') }],
    ['medium', t('watch.level.medium'), { title: t('models.level_medium') }],
  ], null, picked => setAnalysis({ level: picked }));
  const levelNote = newEl('div', 'meta');
  const autoAnalyse = noteCheck(() => setAnalysis({ auto: !vaultSettings().analysis.auto }));

  const fill = () => {
    const settings = vaultSettings();
    const reads = settings.reading;
    const analyses = settings.analysis;
    autoRead.fill(reads.auto, t('models.auto_read'), reads.auto ? t('models.auto_read_on') : t('models.auto_read_off'));
    setSeg(level, analyses.level);
    levelNote.textContent = analyses.level === 'medium' ? t('models.level_medium') : t('models.level_lite');
    autoAnalyse.fill(analyses.auto, t('models.auto_analysis'),
      analyses.auto ? t('models.auto_analysis_on') : t('models.auto_analysis_off'));
    placeChildren(el, [
      ...chat(settings.chat_model),
      ...reading(reads.model, reads.auto), autoRead.el,
      ...analysis(analyses.model, analyses.auto), level, levelNote, autoAnalyse.el,
    ]);
  };
  return { el, fill };
}

// A use of a model, `label`: its picker, calling `onPick`, and what keeps the
// pick from working for `feature` -- once there is one, or it is `needed`.
function useRow(label, feature, onPick) {
  const row = newEl('div', 'ai-uses__row');
  const button = newEl('button');
  row.append(newEl('span', 'label', label), button);
  let shown = null;
  return (choice, needed = false) => {
    const { hint } = aiPickerWithHint(choice ?? null, onPick, feature, { box: true, button, hint: shown });
    shown = hint;
    return [row, ...(hint && (choice || needed) ? [hint] : [])];
  };
}

// ----------------------------------------------------------------------------
// what AI may read: what reaches a model of what has no classification of its
// own (vault.md#vault-config, `set_vault_settings`)

const classification = () => vaultSettings().classification ?? 'open';

function readsPart() {
  const el = newEl('div', 'ai-reads');
  const options = CLASSIFICATIONS.map(([value, label, means]) => [value, label, { title: means }]);
  const seg = accSeg(t('models.reads'), options, classification(), picked => {
    rpcCall('set_vault_settings', { classification: picked }).catch(e => showError(e.message));
  });
  const note = newEl('div', 'meta');
  el.append(seg, note);
  const fill = () => {
    const current = classification();
    setSeg(seg, current);
    const means = CLASSIFICATIONS.find(([value]) => value === current)?.[2] ?? '';
    note.textContent = t('models.reads_note', { means });
  };
  return { el, fill };
}

// "AI provider": a menu of the providers; choosing one opens its new pane.
function renderAiConnect() {
  return addTile({
    label: t('accounts.ai_provider'),
    hint: '\u25be',
    onClick: tile => {
      const items = AI_PROVIDERS.map((provider, i) => ({
        label: provider.name,
        hint: provider.local ? t('models.local') : t('accounts.key_hint'),
        separator: provider.local && i > 0 && !AI_PROVIDERS[i - 1].local,
        run: () => aiStartDraft(provider.kind),
      }));
      showMenu(tile, items, { matchWidth: true });
    },
  });
}

// ----------------------------------------------------------------------------
// the pane: built for an account, or for a new one (`id` 'new:<kind>'), and
// filled while it shows

// How the key is kept (accounts.md#secrets): DPAPI on Windows, on Linux a
// file only the user can read.
const ON_WINDOWS = navigator.platform.startsWith('Win');
const KEY_KEPT = ON_WINDOWS ? t('accounts.kept_windows') : t('accounts.kept_file');

// The key a key provider's environment variable holds, and the variable
// (accounts.md#env-keys): `{ variable, key }`, `key` its ends or null.
function aiEnvKey(kind) {
  return store.getState().env_keys[kind] ?? null;
}

// The key of a key provider, checked before it is stored, or the one its
// environment variable holds, which is never stored.
function aiKeyStat(id, kind) {
  const provider = aiProvider(kind);
  const field = penField(id, 'key', t('accounts.key'));
  const fill = account => fillPenField(field, {
    saved: account?.key ?? null,
    required: true,
    checked: true,
    type: 'password',
    mono: true,
    placeholder: provider.placeholder,
    editTitle: t('accounts.replace_key'),
    hint: account?.status === 'reconnect'
      ? t('accounts.key_unreadable', { name: provider.name, variable: aiEnvKey(kind)?.variable })
      : account?.status === 'disconnected'
        ? t('accounts.key_to_connect')
        : account?.variable ? t('accounts.kept_env', { variable: account.variable }) : KEY_KEPT,
    onSave: key => aiConnect(id, 'key', key),
    rerender: render,
  });
  return { el: stat(t('accounts.key'), field.wrap, field.note), field, fill };
}

// A new or disconnected account's way to its environment variable's key:
// sent without a key, the host takes the variable's and checks it as it
// checks a typed one, the key field showing the check.
function aiEnvKeyNotice(id, kind) {
  const text = newEl('span', '');
  const button = newEl('button', 'btn');
  button.type = 'button';
  button.addEventListener('click', () => aiConnect(id, 'key', undefined));
  const el = notice('hint', text, button);
  const fill = () => {
    const { variable, key } = aiEnvKey(kind);
    text.textContent = t('accounts.env_key_note', { variable, key, name: aiProvider(kind).name });
    button.textContent = t('accounts.use_env_key', { variable });
    button.disabled = isFieldChecking(id, 'key');
  };
  return { el, fill };
}

// Ollama's address, checked before it is stored.
function aiAddressStat(id, kind) {
  const provider = aiProvider(kind);
  const field = penField(id, 'address', t('accounts.address'));
  const fill = account => fillPenField(field, {
    saved: account ? aiHost(account.address) : null,
    required: true,
    checked: true,
    mono: true,
    value: account?.address ?? provider.address,
    placeholder: provider.address,
    editTitle: t('accounts.change_address'),
    hint: t('accounts.where_answers', { name: provider.name }),
    onSave: address => aiConnect(id, 'address', address),
    rerender: render,
  });
  return { el: stat(t('accounts.address'), field.wrap, field.note), field, fill };
}

// The spend limit; one that isn't a positive amount stays in its input with
// what is wrong.
function aiSpendStat(id) {
  const field = penField(id, 'spend_limit', t('accounts.spend_limit'));
  const fill = account => {
    const limit = aiSettings(id).spend_limit;
    fillPenField(field, {
      saved: limit == null ? null : t('accounts.per_month', { amount: aiUsd(limit) }),
      empty: t('accounts.no_limit'),
      value: limit == null ? '' : String(limit),
      placeholder: t('accounts.limit_placeholder'),
      editTitle: t('accounts.change_limit'),
      hint: aiLimitReached(account) ? t('accounts.limit_reached') : t('accounts.limit_stops'),
      onSave: value => {
        const amount = value === '' ? null : Number(value.replace(',', '.').replace(/^\$/, ''));
        if (amount !== null && !(amount > 0)) {
          resumeFieldEdit(id, 'spend_limit', t('accounts.limit_invalid'));
          render();
          return;
        }
        endFieldEdit(id, 'spend_limit');
        aiSetSettings(id, { spend_limit: amount });
      },
      rerender: render,
    });
  };
  return { el: stat(t('accounts.spend_limit'), field.wrap, field.note), fill };
}

// The context lengths an Ollama account's menu offers, in tokens, the
// host's default first; a model made for less gets its own maximum from
// Ollama. 'ollama' leaves it to Ollama's setting.
const AI_CONTEXT_LENGTHS = [16, 32, 64, 128, 256].map(k => k * 1024);

// "16k"; a number written into the account's file by hand as it is.
function aiContextText(length) {
  if (length === 'ollama') return t('accounts.context_ollama');
  return length % 1024 ? t('accounts.context_tokens', { n: length }) : `${length / 1024}k`;
}

function aiContextStat(id) {
  const box = newEl('button');
  box.addEventListener('click', ev => {
    ev.stopPropagation();
    const current = aiSettings(id).context_length;
    const items = [...AI_CONTEXT_LENGTHS, 'ollama'].map((length, i) => ({
      label: aiContextText(length),
      hint: i === 0 ? t('accounts.context_default') : '',
      checked: length === current,
      separator: length === 'ollama',
      run: () => aiSetSettings(id, { context_length: length }),
    }));
    showMenu(box, items, { matchWidth: true });
  });
  const note = newEl('span', 'meta');
  const fill = () => {
    const current = aiSettings(id).context_length;
    dropBox(box, aiContextText(current));
    box.setAttribute('aria-label', `${t('accounts.context')}: ${aiContextText(current)}`);
    note.textContent = current === 'ollama' ? t('accounts.context_ollama_note') : t('accounts.context_note');
  };
  return { el: stat(t('accounts.context'), box, note), fill };
}

// The facts under the title: a key provider's key, what was spent and its
// limit; a local server's address, status, models offered and context
// length; then the account's id. `first`: the field a new pane focuses.
function aiStats(id, kind) {
  const provider = aiProvider(kind);
  const isNew = !!draftKind(id);
  const accountId = isNew
    ? stat(t('accounts.account_id'), '\u2014', t('accounts.given_on_connect'))
    : stat(t('accounts.account_id'), newEl('span', 'edit-field__text mono mono--small', `${id.slice(0, 8)}\u2026${id.slice(-4)}`));

  if (!provider.local) {
    const key = aiKeyStat(id, kind);
    const month = statCell(t('accounts.this_month'));
    const spend = isNew ? null : aiSpendStat(id);
    return {
      el: stats(key.el, month.el, spend?.el ?? stat(t('accounts.spend_limit'), '\u2014'), accountId),
      first: () => key.field.input,
      fill: account => {
        key.fill(account);
        if (account) fillStat(month, aiCost(account.spent?.cost), aiSpentNote(account.spent));
        else fillStat(month, '\u2014');
        spend?.fill(account);
      },
    };
  }

  const address = aiAddressStat(id, kind);
  const status = statCell(t('props.status'));
  const offered = statCell(t('accounts.offered'));
  const context = isNew ? null : aiContextStat(id);
  return {
    el: stats(address.el, status.el, offered.el, context?.el ?? stat(t('accounts.context'), '\u2014'), accountId),
    first: () => address.field.input,
    fill: account => {
      address.fill(account);
      const list = account ? aiModels.get(id) : undefined;
      let state = '\u2014';
      let note = null;
      if (account) {
        if (list === 'loading' && account.status === 'unknown') state = t('accounts.checking');
        else if (account.status === 'running') state = t('accounts.running');
        else if (account.status === 'not running') state = t('accounts.not_running');
        if (account.status === 'running' && Array.isArray(list)) {
          note = t('accounts.models_here', { n: list.length });
        } else if (account.status === 'not running') {
          note = t('accounts.start_then_test', { name: provider.name });
        }
      }
      fillStat(status, state, note);
      const count = account ? aiSettings(id).offered.length : null;
      fillStat(offered, count == null ? '\u2014'
        : Array.isArray(list) ? t('count.of_total', { at: count, n: list.length }) : String(count), t('accounts.in_pickers'));
      context?.fill();
    },
  };
}

// While conversations have no model that works, one pick of the account's
// listed models, with their prices, for them: ticked and picked at once
// (`aiUseForConversations`).
function aiForConversations(id) {
  const el = newEl('div', 'ai-conversations');
  const pick = newEl('button', 'btn btn--primary', t('models.pick'));
  pick.type = 'button';
  pick.addEventListener('click', ev => {
    ev.stopPropagation();
    showMenu(pick, aiModels.get(id).map(model => ({
      label: model.id, hint: aiPrice(model.price), run: () => aiUseForConversations(id, model.id),
    })), { matchWidth: false });
  });
  el.append(newEl('span', 'label', t('accounts.for_conversations')), pick);
  const fill = () => {
    const list = aiModels.get(id);
    pick.disabled = !Array.isArray(list) || !list.length;
  };
  return { el, fill };
}

// Conversations answered by `model` of `account`: ticked first, where it
// isn't (`set_ai_settings`), then picked for them (`set_vault_settings`, as
// the assistant's picker does).
function aiUseForConversations(account, model) {
  if (!aiSettings(account).offered.includes(model)) aiToggleOffered(account, model, true);
  rpcCall('set_vault_settings', { chat_model: { account, model } }).catch(e => {
    setAccountError({ account, message: e.message });
    render();
  });
}

// The model list: tick to offer a model in the features' pickers; what
// picked it is shown, not chosen, here. A row is kept by model id.
function aiModelsPart(id, kind) {
  const provider = aiProvider(kind);
  const el = newEl('div', 'ai-models');
  const head = newEl('div', 'ai-models__head');
  const title = newEl('span', 'subtitle ai-models__title', t('accounts.models_head'));
  const ticked = newEl('span', 'page-text', t('accounts.ticked_note'));
  const refresh = newEl('button', 'btn btn--ghost', t('accounts.refresh_list'));
  refresh.type = 'button';
  refresh.addEventListener('click', () => aiListModels(id));
  const keyFirst = newEl('div', 'page-text', t('accounts.key_to_list'));
  const loading = newEl('div', 'page-text', t('accounts.loading_models'));
  const failed = keptFailedRetry(() => aiListModels(id));
  const columns = newEl('div', 'list-row ai-models__row ai-models__row--head label');
  columns.append(newEl('span'), newEl('span', '', t('accounts.model')), newEl('span', '', t('accounts.per_million')),
    newEl('span', '', t('accounts.used_by')));
  const none = newEl('div', 'page-text', provider.local ? t('accounts.no_local_models') : t('accounts.no_key_models'));
  const rows = keyedList(({ model }) => model.id, ({ model }) => aiModelRow(id, model.id));

  // The provider's order, ticked or not, so a tick moves nothing; the
  // ticked models it no longer lists after them, so they can be unticked.
  const listed = list => {
    const { offered } = aiSettings(id);
    const gone = offered.filter(model => !list.some(other => other.id === model))
      .map(model => ({ id: model, name: model, missing: true }));
    const all = [...list, ...gone];
    return [columns, ...rows(all.map(model => ({ model, ticked: offered.includes(model.id) }))), ...(all.length ? [] : [none])];
  };

  const fill = account => {
    const canList = provider.local || !!account.key;
    let list = canList ? aiModels.get(id) : null;
    if (list === undefined) {
      // Once per account and session, like the calendars.
      aiRequestModels(id);
      list = 'loading';
    }
    refresh.disabled = list === 'loading';
    placeChildren(head, [title, ticked, ...(canList ? [refresh] : [])]);
    if (list?.error) failed.fill(list.error);
    const shown = list === null ? [keyFirst]
      : list === 'loading' ? [loading]
        : list.error ? [failed.el]
          : listed(list);
    placeChildren(el, [head, ...shown]);
  };
  return { el, fill };
}

function aiModelRow(account, modelId) {
  const el = newEl('div', 'list-row ai-models__row');
  const check = checkButton(() => aiToggleOffered(account, modelId, !aiSettings(account).offered.includes(modelId)));
  const name = newEl('span', 'mono ai-models__id', modelId);
  const price = newEl('span', 'mono mono--small ai-models__price');
  const uses = newEl('span', 'ai-models__uses');
  el.append(check, name, price, uses);

  const fill = ({ model, ticked }) => {
    el.classList.toggle('ai-models__row--off', !ticked);
    el.classList.toggle('ai-models__row--gone', !!model.missing);
    setCheck(check, ticked, ticked ? t('accounts.stop_offering') : t('accounts.offer'));
    if (model.name && model.name !== model.id) name.title = model.name;
    else name.removeAttribute('title');
    price.textContent = model.missing ? '\u2014' : aiPrice(model.price);

    // Who picked the model, as information; picked where it is used. An
    // unticked model still names them: they are refused until they pick
    // another.
    const users = aiUsersOf(account, modelId);
    uses.replaceChildren(...users.map(user => newEl('span', 'chip', user)));
    if (!ticked) uses.append(newEl('span', 'note', users.length ? t('accounts.not_offered') : t('accounts.hidden_from_pickers')));
    else if (!users.length) uses.append(newEl('span', 'note', '\u2014'));
    if (model.missing) uses.append(newEl('span', 'note', t('accounts.no_longer_listed')));
  };
  return { el, fill };
}

// An AI account's pane, or a new one's (`id` 'new:<kind>', until its key or
// address checks out).
function aiPane(id, kind) {
  const provider = aiProvider(kind);
  const isNew = !!draftKind(id);
  const el = detailPane();
  const test = newEl('button', 'btn');
  test.type = 'button';
  test.addEventListener('click', () => aiListModels(id, 'test'));
  const head = detailHead('');
  const label = head.querySelector('.label');
  const title = newEl('div', 'pane-title');
  const intro = isNew
    ? [newEl('div', 'page-text', provider.local
      ? t('accounts.address_checked', { name: provider.name })
      : ON_WINDOWS ? t('accounts.key_checked_windows', { name: provider.name }) : t('accounts.key_checked_file', { name: provider.name }))]
    : [];
  const facts = aiStats(id, kind);
  const envKey = provider.local ? null : aiEnvKeyNotice(id, kind);
  const tested = notice('info');
  const testFailed = notice('error');
  const error = notice('error');
  const listedAfter = newEl('div', 'page-text', provider.local
    ? t('accounts.listed_after_address')
    : t('accounts.listed_after_key'));
  const conversations = isNew ? null : aiForConversations(id);
  const models = isNew ? null : aiModelsPart(id, kind);
  // What leaves this PC, in words: nothing for an Ollama here.
  const sendsText = newEl('span', '');
  const sends = newEl('div', 'ai-sends');
  sends.append(newEl('span', 'label', t('accounts.sends')), sendsText);
  let footer = null;

  const fill = () => {
    const account = accounts.get(id) ?? null;
    let text = t('accounts.connect_ai_head', { name: provider.name });
    if (account?.status === 'connected') {
      text = t('accounts.ai_head_connected', { name: provider.name, date: pageDate(account.connected) });
    } else if (account) {
      const status = AI_STATUS_LABELS[account.status] ?? account.status;
      text = status ? t('accounts.ai_head_status', { name: provider.name, status }) : t('accounts.ai_head', { name: provider.name });
    }
    label.textContent = text;
    const testing = aiTests.get(id) === 'testing';
    test.textContent = testing ? t('accounts.testing') : t('accounts.test');
    test.disabled = testing;
    placeChildren(head, [label, ...(account && (provider.local || account.key) ? [test] : [])]);
    title.textContent = aiTitle(kind, account);
    facts.fill(account);

    const nodes = [head, title, ...intro, facts.el];
    if (envKey && !account?.key && aiEnvKey(kind)?.key) {
      envKey.fill();
      nodes.push(envKey.el);
    }
    const result = aiTests.get(id);
    if (result && result !== 'testing') {
      const shown = result.ok ? tested : testFailed;
      shown.textContent = result.message;
      nodes.push(shown);
    }
    if (accountError(id) !== null) {
      error.textContent = accountError(id);
      nodes.push(error);
    }
    if (!account) {
      placeChildren(el, [...nodes, listedAfter]);
      return;
    }
    if (aiModelOf(vaultSettings().chat_model).problem) {
      conversations.fill();
      nodes.push(conversations.el);
    }
    models.fill(account);
    sendsText.textContent = aiRunsHere(account) ? t('accounts.local_sends') : t('accounts.sends_item');

    // A key is disconnected (forgotten) first; the account is then removed.
    const disconnect = !provider.local && !!account.key;
    const op = disconnect ? 'disconnect_account' : 'remove_account';
    if (footer?.op !== op) {
      footer = disconnect
        ? accountFooter(id, op, t('accounts.disconnect_dots'), t('accounts.disconnect_again'), render)
        : accountFooter(id, op, t('accounts.remove_dots'), t('accounts.remove_again'), render);
    }
    footer.text.textContent = !disconnect ? t('accounts.remove_ai_note')
      : account.variable ? t('accounts.disconnect_env_note', { variable: account.variable }) : t('accounts.disconnect_ai_note');
    placeChildren(el, [...nodes, models.el, sends, footer.el]);
  };
  return { el, fill, first: facts.first };
}
