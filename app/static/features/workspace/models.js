// The models features pick (accounts.md#model-choice): the AI providers, a
// pick as the host checks it, the picker a feature shows and what keeps a pick
// from working. The way to the AI models page is the `models.open` action
// (features/workspace/ai-accounts.js).

import { newEl } from '../../core/dom.js';
import { locale, t } from '../../core/text.js';
import { runAction } from '../../core/actions.js';
import { accounts } from '../../model/entities.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import { notice } from '../../ui/page.js';

export const AI_PROVIDERS = [
  { kind: 'anthropic', name: 'Anthropic', placeholder: 'sk-ant-\u2026' },
  { kind: 'openai', name: 'OpenAI', placeholder: 'sk-\u2026' },
  { kind: 'mistral', name: 'Mistral', placeholder: t('accounts.api_key') },
  { kind: 'gemini', name: 'Gemini', placeholder: 'AIza\u2026' },
  { kind: 'ollama', name: 'Ollama', local: true, address: 'http://localhost:11434' },
];

// What an entity's classification lets reach a model (vault.md#metadata),
// in the order of how little: value, label, what it means.
export const CLASSIFICATIONS = [
  ['open', t('class.name.open'), t('class.means.open')],
  ['masked', t('class.name.masked'), t('class.means.masked')],
  ['local', t('class.name.local'), t('class.means.local')],
  ['sealed', t('class.name.sealed'), t('class.means.sealed')],
];

export function aiProvider(kind) {
  return AI_PROVIDERS.find(p => p.kind === kind);
}

export function isAiAccount(account) {
  return !!aiProvider(account?.kind);
}

// The model a feature picked, `choice` ({ account, model }, or null), as
// `AiAccounts::choose` checks it: `{ account, model }`, which the page
// shows, or with `problem` what the host would refuse: 'provider' (no AI
// account at all), 'pick' (nothing picked), 'gone' (the account was
// removed), 'key' (the account has no readable key), 'offered' (the model
// isn't ticked any more), 'limit' (the account has spent its monthly
// limit) or 'unpriced' (under a limit, a model without a known price). No
// other model is ever put in its place.
export function aiModelOf(choice) {
  if (!choice) {
    const any = [...accounts.values()].some(isAiAccount);
    return { problem: any ? 'pick' : 'provider' };
  }
  const account = accounts.get(choice.account);
  const setup = { account, model: choice.model };
  if (!isAiAccount(account)) return { model: choice.model, problem: 'gone' };
  if (!aiUsable(account)) return { ...setup, problem: 'key' };
  if (!(account.offered ?? []).includes(choice.model)) return { ...setup, problem: 'offered' };
  if (account.spend_limit == null) return setup;
  if (!account.prices?.[choice.model]) return { ...setup, problem: 'unpriced' };
  return aiLimitReached(account) ? { ...setup, problem: 'limit' } : setup;
}

// Whether `account` can be called: Ollama always, a key provider with its
// key.
function aiUsable(account) {
  return aiProvider(account.kind).local || account.status === 'connected';
}

// Whether `account` has spent its monthly limit (`spent` is this month's).
export function aiLimitReached(account) {
  return account?.spend_limit != null && (account.spent?.cost ?? 0) >= account.spend_limit;
}

// The monthly limit typed as `text`, in USD: null for none, undefined if it
// isn't an amount above 0.
export function aiLimitOf(text) {
  const typed = text.trim().replace(/^\$/, '').replace(',', '.');
  if (!typed) return null;
  return Number(typed) > 0 ? Number(typed) : undefined;
}

// Whether any AI account offers a model to pick.
export function aiAnyOffered() {
  return [...accounts.values()].some(a => isAiAccount(a) && a.offered?.length);
}

// What `aiModelOf` found wrong (`ai.problem`) for `feature` (a `feature.`
// text: OCR, the scan analysis), in the host's words, and a button to
// Accounts where the fix is there, unless `open` is false (the step's own
// button is the fix, `aiFix`): elements to put into a note beside the
// feature's picker.
export function aiMissingHint(ai, feature, { open = true } = {}) {
  const name = ai.account ? aiProvider(ai.account.kind).name : '';
  const pick = aiAnyOffered() ? t('ai.pick_model', { feature }) : t('ai.tick_then_pick', { feature });
  const text = {
    provider: t('ai.add_provider', { feature }),
    pick,
    gone: t('ai.picked_account_gone', { feature }),
    key: t('ai.key_again', { feature, name }),
    offered: t('ai.not_offered', { feature, model: ai.model }),
    limit: t('ai.limit_for', { feature, name }),
    unpriced: t('ai.unpriced_under_limit', { model: ai.model }),
  }[ai.problem];
  const atModels = !['gone', 'unpriced'].includes(ai.problem) && (ai.problem !== 'pick' || !aiAnyOffered());
  if (!atModels || !open) return [newEl('span', '', text)];
  const button = newEl('button', 'btn btn--ghost', t('workspace.models'));
  button.type = 'button';
  button.addEventListener('click', () => aiOpenModels(ai.account?.id));
  return [newEl('span', '', text), button];
}

// The way out of what `aiModelOf` found wrong (`setup.problem`), as the
// button of a step that can't run (the assistant's guide, a scan's read):
// `{ label, run(button), menu }` -- Accounts to set up a provider, enter the
// account's key or raise its limit, or to tick a model while no account
// offers any; else the menu of the models (`aiShowModels` at the button,
// `choice` checked, calling `onPick`; `menu`).
export function aiFix(setup, choice, onPick) {
  const name = setup.account ? aiProvider(setup.account.kind).name : '';
  const atModels = label => ({ label, run: () => aiOpenModels(setup.account?.id), menu: false });
  if (setup.problem === 'provider') return atModels(t('ai.fix.provider'));
  if (setup.problem === 'key') return atModels(t('ai.fix.key', { name }));
  if (setup.problem === 'limit') return atModels(t('ai.fix.limit'));
  if (!aiAnyOffered()) return atModels(t('ai.fix.pick'));
  return { label: t('models.pick'), run: button => aiShowModels(button, choice, onPick), menu: true };
}

// The picker of `choice` (`aiModelPicker`, calling `onPick`, as a `box`,
// filling `button` if the page keeps one) and, when the pick wouldn't work,
// why, for `feature` (`aiMissingHint`): `{ picker, hint }`, `hint` null
// without one, or the `hint` passed (the one shown) while it says the same.
// Beside a box the hint is red, a plain "pick a model" too; beside a tool
// there is none for a plain "pick a model", which the tool says itself.
const hintSays = new WeakMap(); // a hint -> what it says, as `aiPickerWithHint` compares it

export function aiPickerWithHint(choice, onPick, feature, { box = false, button, hint: shown = null } = {}) {
  const picker = aiModelPicker(choice, onPick, { box, button });
  const ai = aiModelOf(choice);
  const plainPick = ai.problem === 'pick' && aiAnyOffered();
  if (!ai.problem || (plainPick && !box)) return { picker, hint: null };
  const says = [ai.problem, ai.account?.id ?? '', ai.model ?? '', aiAnyOffered()].join('\n');
  if (shown && hintSays.get(shown) === says) return { picker, hint: shown };
  // A box is on AI models already: a button there only to an account's pane.
  const hint = notice('hint', ...aiMissingHint(ai, feature, { open: !box || Boolean(ai.account) }));
  hintSays.set(hint, says);
  if (box) hint.classList.add('ai-missing');
  return { picker, hint };
}

// The picker of a feature's model: a tool naming the model `choice` picks
// (the provider in its title), or "Pick a model", marked while the pick has
// a problem (`aiModelOf`); as a `box`, a drop-down box of a form's row. A
// click opens the menu of the models every AI account offers, by account;
// picking one calls `onPick({ account, model })`. Fills `button` (one the
// page keeps), or a new one.
export function aiModelPicker(choice, onPick, { button = newEl('button'), box = false } = {}) {
  const ai = aiModelOf(choice);
  const name = choice?.model ?? t('models.pick');
  if (box) {
    dropBox(button, name);
  } else {
    button.type = 'button';
    button.className = 'tool ai-pick';
    button.setAttribute('aria-haspopup', 'menu');
    button.replaceChildren(newEl('span', 'ai-pick__name', name), newEl('span', '', '\u2304'));
  }
  if (ai.problem) button.setAttribute('aria-invalid', 'true');
  else button.removeAttribute('aria-invalid');
  button.title = ai.account ? t('models.change', { name: aiTitle(ai.account.kind, ai.account) }) : t('models.pick');
  button.onclick = ev => {
    ev.stopPropagation();
    aiShowModels(button, choice, onPick, !box);
  };
  return button;
}

// The menu of `aiModelPicker`, at `anchor`: per AI account its offered
// models with their price, or "on this PC" (an account without its key
// dimmed), the pick checked, and the way to AI models, unless `setUp` is
// false: the menu is on that page.
function aiShowModels(anchor, choice, onPick, setUp = true) {
  const items = [];
  for (const account of accounts.values()) {
    if (!isAiAccount(account) || !account.offered?.length) continue;
    const usable = aiUsable(account);
    items.push({ head: aiTitle(account.kind, account) });
    for (const model of account.offered) {
      items.push({
        label: model,
        hint: !usable ? t('models.needs_key') : aiModelIsLocal(account, model) ? t('models.on_this_pc')
          : account.prices?.[model] ? aiPrice(account.prices[model]) : '',
        checked: choice?.account === account.id && choice?.model === model,
        dim: !usable,
        run: usable ? () => onPick({ account: account.id, model }) : undefined,
      });
    }
  }
  if (!items.length) items.push({ label: t('models.none_ticked'), dim: true, checked: false });
  if (setUp) items.push({ label: t('models.set_up'), separator: true, checked: false, run: () => aiOpenModels() });
  showMenu(anchor, items, { matchWidth: false });
}

// Open Workspace -> AI models on `account`'s pane, or on the page as it is
// (the `models.open` action, features/workspace/ai-accounts.js).
function aiOpenModels(account) {
  runAction('models.open', account);
}

// ----------------------------------------------------------------------------
// formatting

export function aiHost(address) {
  return (address ?? '').replace(/^[a-z]+:\/\//i, '').split('/')[0];
}

function aiIsLoopback(address) {
  return /^(localhost|127\.|\[::1\])/i.test(aiHost(address));
}

// Whether `model` of `account` runs on this PC, as the host decides what
// reaches it (`ai::policy::is_local`): an Ollama at a loopback address, not
// one of its cloud tags.
export function aiModelIsLocal(account, model) {
  const tag = model.includes(':') ? model.slice(model.lastIndexOf(':') + 1) : model;
  return !!aiProvider(account?.kind)?.local && aiIsLoopback(account.address)
    && tag !== 'cloud' && !tag.endsWith('-cloud');
}

// A model's price for a row, "$3.00 / $15.00" in and out per million
// tokens; free, or a dash while unknown.
export function aiPrice(price) {
  if (!price) return '\u2014';
  if (price.input === 0 && price.output === 0) return t('accounts.free');
  return `${aiUsd(price.input)} / ${aiUsd(price.output)}`;
}

// Whether what `account`'s offered models are sent stays on this PC: an
// Ollama at a loopback address, none of its models a cloud tag.
export function aiRunsHere(account) {
  return !!aiProvider(account?.kind)?.local && aiIsLoopback(account.address)
    && (account.offered ?? []).every(model => aiModelIsLocal(account, model));
}

// The provider's name; Ollama's with "local", or with its host elsewhere.
export function aiTitle(kind, account) {
  const provider = aiProvider(kind);
  if (!provider.local || !account) return provider.name;
  return `${provider.name} \u00b7 ${aiIsLoopback(account.address) ? t('models.local') : aiHost(account.address)}`;
}

// A price or limit: "$10", "$1.25", "$0.40", "$0.075".
export function aiUsd(n) {
  const cents = Math.round(n * 1e5) / 1e3;
  const digits = Number.isInteger(n) ? 0 : Number.isInteger(cents) ? 2 : 3;
  return new Intl.NumberFormat(locale, { style: 'currency', currency: 'USD', minimumFractionDigits: digits, maximumFractionDigits: digits })
    .format(n);
}
