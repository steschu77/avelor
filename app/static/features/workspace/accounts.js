// Workspace -> Accounts (accounts.md): the open vault's accounts, rendered
// into the expanded vault area while its op is "accounts" -- the Google
// accounts and their connect, then the AI providers: the AI provider menu,
// an AI account's card and pane, and the pane of a new one until its key or
// address checks out. A required field (the key, Ollama's address) stays an
// input until the host has checked it; then it shows as text with its pen.
// A model picker's way here is the `accounts.open` action
// (`openAccountsPage`). The Email row's auto-sync is Fetch email's
// (`renderEmailSync`); a synced calendar's Work of is its vault entity's
// (`renderWorkOf`); the user's own Google client, in a build without one,
// is client.js's. The sidebar follows `accounts_rev` (app.js).

import { accEl, oncePerFrame } from '../../core/dom.js';
import { titled } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { money, pageDate } from '../../core/format.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { store, vaultIndexing } from '../../model/state.js';
import { accounts } from '../../model/entities.js';
import { vaultSettings } from '../../model/entities.js';
import { entities } from '../../model/entities.js';
import { watches } from '../../model/entities.js';
import { calendarEntityOf, parseContact } from '../../model/entities.js';
import { editEntityLocal } from '../../model/structure.js';
import { IMPORT_ICON, iconEl, kindName } from '../../ui/icons.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import { armedButton } from '../../ui/confirm.js';
import {
  addTile, detailFooter, detailHead, detailPane, draftKind, failedRetry, fillItemCard, itemCard, listDetailPage,
  listSection, notice, pageList, replaceVaultPage, sentDrafts, setPageFocus, stat, stats,
} from '../../ui/page.js';
import { openVaultOp } from '../../ui/page.js';
import { fieldEditKey, fieldEdits, renderEditField } from '../../ui/field.js';
import { accSeg } from '../../ui/segmented.js';
import { AI_PROVIDERS, aiHost, aiModelOf, aiPrice, aiProvider, aiRunsHere, aiTitle, aiUsd } from './models.js';
import { aiLimitReached } from './models.js';
import { isAiAccount } from './models.js';
import { WATCH_READ_STEP, watchType } from './folders.js';
import { renderEmailSync } from '../import/email.js';
import { openContactsImport } from '../import/contacts.js';
import { hasGoogleClient, ownGoogleClient, renderGoogleClient } from './client.js';
import { contactMenu } from '../facts.js';
import { readsContacts, syncCalendar } from '../sources.js';
import { vaultButtons } from '../welcome.js';

// The access rows shown; `tasks` stays in the account (and in every
// reconnect request) without a row.
const ACCOUNT_SERVICES = [
  { key: 'email', name: t('kind.email'), product: 'Gmail' },
  { key: 'calendar', name: t('kind.calendar'), product: 'Google Calendar' },
  { key: 'contacts', name: t('types.contacts'), product: 'Google Contacts' },
];
const ACCOUNT_LEVELS = ['off', 'read', 'full'];
const ACCOUNT_LEVEL_NAMES = { off: t('access.off'), read: t('access.read'), full: t('access.full') };
const NEW_ACCOUNT_LEVELS = { email: 'read', calendar: 'read', contacts: 'off', tasks: 'off' };

let selectedAccount = 'new'; // an account id, 'new' for the Google connect pane, or 'new:<kind>' for a new AI account
let pendingConnect = null; // { account } while the browser sign-in runs
let accountError = null; // { account, message } from the last failed op
const accountDrafts = new Map(); // account id | 'new' -> edited levels
// account id -> 'loading' | { error } | [{ id, name, color, primary, access }] (list_calendars)
const accountCalendars = new Map();
const calendarToggles = new Map(); // `${account}\n${calendar}` -> checked, until the host confirms
// account id -> its status and calendar scope as last seen: every account
// the page knows
const accountAccess = new Map();

// ----------------------------------------------------------------------------
// host events: the page's own state about the accounts, after the model
// wrote them (model/events.js)

// The opened vault's accounts replace the ones shown.
rpcOn('accounts', ({ items }) => {
  const ids = new Set(items.map(item => item.id));
  for (const id of [...accountAccess.keys()]) {
    if (!ids.has(id)) onAccountRemoved(id);
  }
  for (const item of items) onAccount(item);
});
rpcOn('account', meta => onAccount(meta));
rpcOn('account_removed', ({ id }) => onAccountRemoved(id));

function onAccount(meta) {
  const id = meta.id;
  // A (re)connect or disconnect can change which calendars are visible.
  const access = `${meta.status}\n${meta.scope?.calendar}`;
  if (accountAccess.get(id) !== access) accountCalendars.delete(id);
  if (selectedAccount === 'new' && pendingConnect === null && accountAccess.size === 0) {
    selectedAccount = id; // the first account
  }
  accountAccess.set(id, access);
  accountDrafts.delete(id); // what was granted replaces any edit
  for (const key of calendarToggles.keys()) {
    if (key.startsWith(`${id}\n`)) calendarToggles.delete(key); // confirmed
  }
}

function onAccountRemoved(id) {
  accountAccess.delete(id);
  aiAccountRemoved(id);
  accountDrafts.delete(id);
  accountCalendars.delete(id);
  if (selectedAccount === id) selectedAccount = accounts.keys().next().value ?? 'new';
}

// ----------------------------------------------------------------------------
// actions

// What to show for a failed call about `account` (an id, or 'new'); null
// for one that was cancelled or replaced.
function accountErrorText(e, account) {
  switch (e.code) {
    case 'cancelled':
    case 'superseded':
      return null;
    case 'timeout':
      return t('signin.timed_out');
    case 'denied':
      return t('signin.declined');
    case 'wrong_account':
      return accounts.get(account)?.email ? t('signin.other_account', { email: accounts.get(account).email })
        : t('signin.other_account_this');
    case 'not_connected':
      return t('accounts.not_connected');
    case 'not_found':
      return t('accounts.gone');
    case 'invalid_path':
      return t('accounts.open_vault_first');
    default:
      return e.message;
  }
}

// Connect a new Google account (`account` 'new') or reconnect one. A newer
// connect replaces this one, whose call then ends as cancelled.
function connectGoogle(account) {
  const connect = { account };
  pendingConnect = connect;
  accountError = null;
  const levels = accountLevels(account);
  const args = account === 'new' ? { levels } : { account, levels };
  rpcCall('connect_google', args).then(({ id }) => {
    if (pendingConnect === connect) pendingConnect = null;
    accountDrafts.delete('new');
    selectedAccount = id;
    scheduleRenderAccounts();
  }, e => {
    if (pendingConnect === connect) pendingConnect = null;
    const message = accountErrorText(e, account);
    if (message) accountError = { account, message };
    scheduleRenderAccounts();
  });
  scheduleRenderAccounts();
}

function cancelConnect() {
  if (pendingConnect) rpcCall('cancel_connect');
}

// `disconnect_account` or `remove_account`, on the second click of its
// button (`armedButton`).
function accountOp(cmd, id) {
  const settled = e => {
    const message = e && accountErrorText(e, id);
    accountError = message ? { account: id, message } : null;
    scheduleRenderAccounts();
  };
  rpcCall(cmd, { account: id }).then(() => settled(null), settled);
}

const ACCOUNT_STATUS_LABELS = {
  connected: t('accounts.status.connected'),
  disconnected: t('accounts.status.disconnected'),
  reconnect: t('accounts.status.reconnect'),
};

// Calendar ops report on the calendar list, not on the pane.
function requestCalendars(account) {
  accountCalendars.set(account, 'loading');
  rpcCall('list_calendars', { account }).then(({ calendars }) => {
    accountCalendars.set(account, calendars);
    scheduleRenderAccounts();
  }, e => {
    const message = accountErrorText(e, account) ?? t('accounts.calendars_cancelled');
    accountCalendars.set(account, { error: t('accounts.calendars_failed', { error: message }) });
    scheduleRenderAccounts();
  });
}

// The host confirms with the account (`onAccount` clears the toggle), then
// answers.
function setCalendarSource(account, calendar, checked) {
  const toggle = `${account}\n${calendar.id}`;
  calendarToggles.set(toggle, checked);
  const source = { id: calendar.id, name: calendar.name, color: calendar.color ?? null, access: calendar.access ?? null };
  const args = { account, calendar: source, selected: checked };
  rpcCall('set_calendar_source', args).catch(e => {
    calendarToggles.delete(toggle);
    const message = accountErrorText(e, account);
    if (message) accountError = { account, message };
    scheduleRenderAccounts();
  });
  scheduleRenderAccounts();
}

// Switch a checked calendar's auto-sync; the pane follows the account.
function setCalendarSync(account, calendar, enabled) {
  rpcCall('set_calendar_sync', { account, calendar, enabled }).catch(e => {
    const message = accountErrorText(e, account);
    if (message) accountError = { account, message };
    scheduleRenderAccounts();
  });
}

// The levels a (re)connect asks for: the edited ones, else what is granted.
function accountLevels(account) {
  return accountDrafts.get(account)
    ?? (account === 'new' ? NEW_ACCOUNT_LEVELS : accounts.get(account)?.scope)
    ?? NEW_ACCOUNT_LEVELS;
}

function setAccountLevel(account, service, level) {
  accountDrafts.set(account, { ...accountLevels(account), [service]: level });
  scheduleRenderAccounts();
}

// ----------------------------------------------------------------------------
// rendering

const scheduleRenderAccounts = oncePerFrame(renderAccounts);

// "Email read \u00b7 Calendar full", or "No access".
function accountAccessSummary(scope) {
  const parts = ACCOUNT_SERVICES
    .filter(({ key }) => scope?.[key] && scope[key] !== 'off')
    .map(({ key, name }) => t('access.summary', { service: name, level: ACCOUNT_LEVEL_NAMES[scope[key]] ?? scope[key] }));
  return parts.length ? parts.join(' \u00b7 ') : t('access.none');
}

function renderAccounts() {
  if (store.getState().vault_op !== 'accounts') return;
  replaceVaultPage(listDetailPage(renderAccountList(), renderAccountDetail()));
}

// The selected account's pane, a new AI account's, or the Google connect;
// nothing without a vault to keep an account in.
function renderAccountDetail() {
  if (!store.getState().vault_path) return detailPane();
  const kind = draftKind(selectedAccount);
  if (kind) return renderAiPane(null, kind);
  const account = accounts.get(selectedAccount);
  if (!account) return renderConnectPane();
  return isAiAccount(account) ? renderAiPane(account) : renderAccountPane(account);
}

function renderAccountList() {
  const list = pageList(t('workspace.accounts'), t('accounts.intro'));
  if (!store.getState().vault_path) {
    list.append(accEl('div', 'page-text', t('accounts.no_vault')), vaultButtons());
    return list;
  }

  const google = [...accounts.values()].filter(account => !isAiAccount(account));
  if (google.length) list.append(listSection(t('sidebar.sources')));
  for (const account of google) {
    const card = itemCard({
      onSelect: () => {
        selectedAccount = account.id;
        scheduleRenderAccounts();
      },
    });
    fillItemCard(card, {
      kind: 'Google',
      status: ACCOUNT_STATUS_LABELS[account.status] ?? account.status,
      title: account.email ?? t('accounts.unknown_account'),
      sub: accountAccessSummary(account.scope),
      current: account.id === selectedAccount,
    });
    list.append(card);
  }

  const ai = [...accounts.values()].filter(isAiAccount);
  if (ai.length) list.append(listSection(t('accounts.ai_providers')));
  for (const account of ai) list.append(renderAiCard(account));

  list.append(listSection(t('accounts.connect')));
  list.append(addTile({
    label: t('accounts.google_account'),
    hint: t('accounts.sign_in_hint'),
    current: selectedAccount === 'new',
    onClick: () => {
      selectedAccount = 'new';
      scheduleRenderAccounts();
    },
  }));
  list.append(renderAiConnect());
  return list;
}

// Off / Read / Full per service; `account` is an id or 'new'.
function renderAccessRows(account) {
  const levels = accountLevels(account);
  const rows = accEl('div', 'accounts__access');
  for (const { key, name, product } of ACCOUNT_SERVICES) {
    const row = accEl('div', 'accounts__access-row');
    const label = accEl('div', 'accounts__service');
    label.append(accEl('span', 'subtitle', name), accEl('span', 'label', product));
    const seg = accSeg(ACCOUNT_LEVELS.map(level => [level, ACCOUNT_LEVEL_NAMES[level]]), levels[key] ?? 'off',
      level => setAccountLevel(account, key, level), pendingConnect !== null);
    row.append(label, seg);
    rows.append(row);

    // A connected account's email can sync on its own
    // (features/import/email.js), and its calendars can each become a
    // source.
    const granted = accounts.get(account);
    const connected = granted?.status === 'connected';
    if (key === 'email' && connected && (granted.scope?.email ?? 'off') !== 'off') {
      rows.append(renderEmailSync(granted, scheduleRenderAccounts));
    }
    if (key === 'calendar' && connected && granted.scope?.calendar !== 'off') {
      rows.append(renderCalendarSources(account));
    }
    if (key === 'contacts' && readsContacts(granted ?? {})) rows.append(renderContactsImport(account));
  }
  return rows;
}

// Import contacts..., which reads the account's contacts and shows what
// waits (features/import/contacts.js), and their auto-sync: a check that
// has the host read them daily (`set_contacts_sync`).
function renderContactsImport(account) {
  const box = accEl('div', 'accounts__sub');
  const open = accEl('button', 'btn accounts__import', t('contacts_import.open'));
  open.type = 'button';
  open.prepend(iconEl(IMPORT_ICON));
  open.addEventListener('click', () => openContactsImport(account));
  const on = !!accounts.get(account)?.contacts_auto_sync;
  const auto = accEl('label', 'accounts__auto');
  const check = accEl('button', 'check', on ? '\u2713' : '');
  check.type = 'button';
  check.setAttribute('aria-pressed', String(on));
  titled(check, on ? t('accounts.stop_sync') : t('accounts.read_daily'));
  check.addEventListener('click', () => setContactsSync(account, !on));
  auto.append(check, accEl('span', 'label', t('accounts.auto_sync')));
  box.append(open, auto);
  return box;
}

function setContactsSync(account, enabled) {
  rpcCall('set_contacts_sync', { account, enabled }).catch(e => {
    const message = accountErrorText(e, account);
    if (message) accountError = { account, message };
    scheduleRenderAccounts();
  });
}

// Checkboxes for the account's calendars: checked ones show as sources in
// the sidebar, each with its Work of, its auto-sync and Sync now
// (`syncCalendar`). Loaded once per
// account (and again after a reconnect), once there is a Google client to
// ask with.
function renderCalendarSources(account) {
  const list = accEl('div', 'accounts__sub');
  list.append(accEl('span', 'label', t('accounts.calendars_shown')));
  if (!hasGoogleClient()) {
    list.append(accEl('span', 'page-text', t('accounts.calendars_need_client')));
    return list;
  }
  let calendars = accountCalendars.get(account);
  if (calendars === undefined) {
    requestCalendars(account);
    calendars = 'loading';
  }
  if (calendars === 'loading') {
    list.append(accEl('span', 'page-text', t('accounts.loading_calendars')));
    return list;
  }
  if (calendars.error) {
    list.append(failedRetry(calendars.error, () => requestCalendars(account)));
    return list;
  }

  // Checked calendars Google no longer lists stay, so they can be unchecked.
  const checked = accounts.get(account)?.calendars ?? [];
  const missing = checked.filter(c => !calendars.some(listed => listed.id === c.id));
  for (const calendar of [...calendars, ...missing]) {
    const toggle = `${account}\n${calendar.id}`;
    const source = checked.find(c => c.id === calendar.id);
    const row = accEl('div', 'accounts__calendar');
    const pick = accEl('label', 'accounts__pick');
    const box = accEl('input');
    box.type = 'checkbox';
    box.checked = calendarToggles.get(toggle) ?? !!source;
    box.disabled = calendarToggles.has(toggle);
    box.addEventListener('change', () => setCalendarSource(account, calendar, box.checked));
    const swatch = accEl('span', 'accounts__swatch');
    if (calendar.color) swatch.style.background = calendar.color;
    pick.append(box, swatch, accEl('span', '', calendar.name));
    if (calendar.primary) pick.append(accEl('span', 'label', t('accounts.primary')));
    if (missing.includes(calendar)) pick.append(accEl('span', 'label', t('accounts.not_on_google')));
    if (!['owner', 'writer', undefined, null].includes(calendar.access ?? source?.access)) {
      const only = accEl('span', 'label', t('accounts.read_only'));
      only.title = t('accounts.read_only_title');
      pick.append(only);
    }
    row.append(pick);
    if (source && !calendarToggles.has(toggle)) {
      const entity = calendarEntityOf(account, source.id);
      if (entity) row.append(renderWorkOf(entity));
      const now = accEl('button', 'btn', t('sidebar.menu_sync_now'));
      now.type = 'button';
      now.disabled = vaultIndexing();
      if (now.disabled) now.title = t('vault.being_read');
      now.addEventListener('click', () => syncCalendar(account, source.id, source.name));
      row.append(renderCalendarSync(account, source), now);
    }
    list.append(row);
  }
  if (!calendars.length && !missing.length) {
    list.append(accEl('span', 'page-text', t('accounts.no_calendars')));
  }
  return list;
}

// A checked calendar's auto-sync: a check that has the host sync it every
// 15 minutes (`set_calendar_sync`).
function renderCalendarSync(account, source) {
  const on = !!source.auto_sync;
  const auto = accEl('label', 'accounts__auto');
  const check = accEl('button', 'check', on ? '\u2713' : '');
  check.type = 'button';
  check.setAttribute('aria-pressed', String(on));
  titled(check, on ? t('accounts.stop_sync') : t('accounts.sync_every'));
  check.addEventListener('click', () => setCalendarSync(account, source.id, !on));
  auto.append(check, accEl('span', 'label', t('accounts.auto_sync')));
  return auto;
}

// A synced calendar's Work of: whose work calendar it is, its events then
// telling their days off and remote days (`work-of`, vault.md#calendar). A
// menu of the vault's contacts writes it to the vault's calendar entity
// (`edit_entities`), whose push redraws the page.
function renderWorkOf(calendar) {
  const owner = calendar.calendar?.['work-of'] ?? null;
  const name = owner ? parseContact(owner).name : t('accounts.nobody');
  const work = accEl('span', 'accounts__work');
  work.append(accEl('span', 'label', t('accounts.work_of')));
  if (!calendar.writable) {
    work.append(accEl('span', '', name));
    return work;
  }
  const button = accEl('button', 'tool', name);
  button.type = 'button';
  button.title = t('accounts.work_of_title');
  button.addEventListener('click', () => contactMenu(button, owner, ref => {
    if (ref !== owner) editEntityLocal(calendar.doc_id, { calendar: { 'work-of': ref } });
  }, t('accounts.work_of')));
  work.append(button);
  return work;
}

// "Continue in your browser..." with Cancel, or the last error, if any.
function renderConnectState(account) {
  if (pendingConnect?.account === account) {
    const cancel = accEl('button', 'btn', t('field.cancel'));
    cancel.type = 'button';
    cancel.addEventListener('click', cancelConnect);
    return notice('info', accEl('span', '', t('accounts.continue_in_browser')), cancel);
  }
  if (accountError && accountError.account === account) return notice('error', accountError.message);
  return null;
}

function renderConnectPane() {
  const pane = detailPane();
  pane.append(detailHead(t('accounts.connect_google_head')),
    accEl('div', 'pane-title', t('accounts.google_account')),
    accEl('div', 'page-text', t('accounts.connect_google_text')));
  if (ownGoogleClient()) pane.append(renderGoogleClient(scheduleRenderAccounts));
  pane.append(renderAccessRows('new'));

  const actions = accEl('div', 'accounts__actions');
  const signIn = accEl('button', 'btn btn--primary', t('accounts.sign_in_google'));
  signIn.type = 'button';
  signIn.disabled = pendingConnect !== null || !hasGoogleClient();
  signIn.addEventListener('click', () => connectGoogle('new'));
  actions.append(signIn);
  pane.append(actions);

  const state = renderConnectState('new');
  if (state) pane.append(state);
  return pane;
}

// Entities that arrived from `id`, by kind: [total, "12 email \u00b7 3 event"].
function accountEntityCounts(id) {
  const byKind = new Map();
  for (const doc of entities.values()) {
    if (doc.source?.remote?.account !== id) continue;
    byKind.set(doc.kind, (byKind.get(doc.kind) ?? 0) + 1);
  }
  const total = [...byKind.values()].reduce((a, b) => a + b, 0);
  const detail = [...byKind].map(([kind, n]) => t('count.of_kind', { kind: kindName(kind), n })).join(' \u00b7 ');
  return [total, detail];
}

function renderAccountPane(account) {
  const pane = detailPane();
  const connected = account.status === 'connected';

  const reconnect = accEl('button', 'btn', connected ? t('accounts.reconnect') : t('accounts.connect'));
  reconnect.type = 'button';
  reconnect.disabled = pendingConnect !== null || !hasGoogleClient();
  reconnect.addEventListener('click', () => connectGoogle(account.id));
  const heading = connected
    ? t('accounts.head_connected', { date: pageDate(account.connected) })
    : t('accounts.head_status', { status: ACCOUNT_STATUS_LABELS[account.status] ?? account.status });
  pane.append(detailHead(heading, { button: reconnect }),
    accEl('div', 'pane-title', account.email ?? t('accounts.unknown_account')));

  const [total, detail] = accountEntityCounts(account.id);
  pane.append(stats(
    stat(t('accounts.last_sync'), pageDate(account.last_sync, true)),
    stat(t('accounts.connected_since'), account.connected ? pageDate(account.connected) : t('accounts.unknown')),
    stat(t('accounts.in_vault'), t('count.entities', { n: total }), detail),
    stat(t('accounts.account_id'), `${account.id.slice(0, 8)}\u2026${account.id.slice(-4)}`, t('accounts.in_remote_blocks')),
  ));
  if (ownGoogleClient()) pane.append(renderGoogleClient(scheduleRenderAccounts));
  pane.append(renderAccessRows(account.id));

  // An edit only takes effect with the next consent.
  const draft = accountDrafts.get(account.id);
  if (connected && draft && ACCOUNT_SERVICES.some(({ key }) => (draft[key] ?? 'off') !== (account.scope?.[key] ?? 'off'))) {
    pane.append(notice('info', t('accounts.reconnect_to_apply')));
  }
  if (account.status === 'disconnected') {
    pane.append(notice('info', t('accounts.disconnected_note')));
  } else if (account.status === 'reconnect') {
    pane.append(notice('error', t('accounts.sign_in_missing')));
  }
  const state = renderConnectState(account.id);
  if (state) pane.append(state);

  // Connected accounts disconnect; the others can be removed for good.
  const [text, op, label, armed] = connected
    ? [t('accounts.disconnect_google_note'), 'disconnect_account', t('accounts.disconnect_dots'), t('accounts.disconnect_again')]
    : [t('accounts.remove_google_note'), 'remove_account', t('accounts.remove_dots'), t('accounts.remove_again')];
  const button = accEl('button', 'btn btn--ghost', label);
  button.type = 'button';
  button.disabled = pendingConnect !== null;
  armedButton(button, armed, () => accountOp(op, account.id),
    `${op} ${account.id}`);
  pane.append(detailFooter(text, button));
  return pane;
}

// Re-render while visible when the op, the vault, the accounts, the
// entities, or what picked a model (the watches, the vault's settings:
// "Used by") change.
store.subscribe([
  state => state.vault_op, state => state.vault_path, state => state.accounts_rev,
  state => state.entities_rev, state => state.watches_rev, state => state.settings_rev,
  state => state.vault_state,
], () => scheduleRenderAccounts());

// ----------------------------------------------------------------------------
// AI providers (accounts.md#accounts-page)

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

// ----------------------------------------------------------------------------
// host events (dispatched above)

function aiAccountRemoved(id) {
  aiModels.delete(id);
  aiSettingsDrafts.forget(id);
  aiTests.delete(id);
  for (const key of fieldEdits.keys()) {
    if (key.startsWith(`${id}\n`)) fieldEdits.delete(key);
  }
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
    case 'invalid_path':
      return accountErrorText(e, account);
    default:
      return e.message;
  }
}

// What picked `model` of the AI account `account`: the names the Accounts
// page shows in its "Used by" column. A watch is named once, with its steps
// that run with the model (the reading step as its type names it, the analysis); so is a Google
// account's email filter, Fetch email's or the auto-sync's (only while it
// runs), with its steps while they are on: the analysis, and the
// attachments' reading.
function aiUsersOf(account, model) {
  const is = choice => choice?.account === account && choice?.model === model;
  const steps = filter => [
    !!filter?.analysis && filter.analysis.level !== 'off' && is(filter.analysis.model) && t('accounts.step.analysis'),
    !!filter?.attachments?.enabled && !!filter.attachments.read
      && is(filter.attachments.models?.[WATCH_READ_STEP]) && t('accounts.step.reading'),
  ].filter(Boolean);
  const users = [];
  if (is(vaultSettings().chat_model)) users.push(t('types.conversations'));
  for (const google of accounts.values()) {
    const fetchEmail = google.fetch_email;
    const fetching = steps(fetchEmail);
    if (fetching.length) users.push(t('accounts.used_fetch', { email: google.email, steps: fetching.join(', ') }));
    const sync = fetchEmail?.auto_sync;
    const syncing = sync?.enabled ? steps(sync) : [];
    if (syncing.length) users.push(t('accounts.used_sync', { email: google.email, steps: syncing.join(', ') }));
  }
  for (const watch of watches.values()) {
    const models = watch.models ?? {};
    const analysis = watch.analysis;
    const steps = [
      is(models[WATCH_READ_STEP]) && (watchType(watch.type)?.read.used ?? t('feature.ocr')),
      !!analysis && analysis.level !== 'off' && is(analysis.model) && t('accounts.step.analysis'),
    ].filter(Boolean);
    if (steps.length) users.push(`${watch.name} \u00b7 ${steps.join(', ')}`);
  }
  return users;
}

// Open Workspace -> Accounts on `account`'s pane, or on the page as it is:
// the `accounts.open` action, a model picker's way here
// (features/workspace/models.js).
function openAccountsPage(account) {
  if (account) {
    selectedAccount = account;
  }
  openVaultOp('accounts');
  scheduleRenderAccounts();
}
registerAction({ id: 'accounts.open', title: t('accounts.open'), run: openAccountsPage });

// ----------------------------------------------------------------------------
// actions

// Show a new account's pane, its required field ready for input.
function aiStartDraft(kind) {
  const draft = `new:${kind}`;
  for (const field of ['key', 'address']) fieldEdits.delete(fieldEditKey(draft, field));
  selectedAccount = draft;
  setPageFocus(fieldEditKey(draft, aiProvider(kind).local ? 'address' : 'key'));
  scheduleRenderAccounts();
}

// Check and store a key or address (`field`) of `account` (an id, or
// 'new:<kind>' for a new account). A newer check supersedes a running one.
function aiConnect(account, field, value) {
  if (aiConnecting) {
    const running = fieldEdits.get(fieldEditKey(aiConnecting.account, aiConnecting.field));
    if (running) running.checking = false;
  }
  const connect = { account, field };
  aiConnecting = connect;
  const kind = draftKind(account);
  const key = fieldEditKey(account, field);
  const state = fieldEdits.get(key) ?? { value };
  fieldEdits.set(key, { ...state, value, checking: true, error: null });
  const args = kind ? { provider: kind, [field]: value } : { account, [field]: value };
  rpcCall('connect_ai', args, { channel: 'connect_ai' }).then(({ id, models }) => {
    if (aiConnecting === connect) aiConnecting = null;
    aiModels.set(id, models);
    fieldEdits.delete(key);
    if (kind) {
      for (const other of ['key', 'address']) fieldEdits.delete(fieldEditKey(account, other));
      if (selectedAccount === account) selectedAccount = id;
    }
    scheduleRenderAccounts();
  }, e => {
    if (e.code === 'superseded') return; // the newer check owns the field
    if (aiConnecting === connect) aiConnecting = null;
    const failed = fieldEdits.get(key);
    if (failed) {
      failed.checking = false;
      failed.error = aiErrorText(e, account);
      setPageFocus(key);
    }
    scheduleRenderAccounts();
  });
  scheduleRenderAccounts();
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
    scheduleRenderAccounts();
  }, e => {
    const message = aiErrorText(e, account) ?? t('accounts.models_cancelled');
    if (op === 'test') aiTests.set(account, { ok: false, message });
    else aiModels.set(account, { error: message });
    scheduleRenderAccounts();
  });
}

// List the models again (Refresh, Retry, Test).
function aiListModels(account, op = 'models') {
  aiRequestModels(account, op);
  scheduleRenderAccounts();
}

// The draft shows what was sent until the last call for the account has
// settled (the `account` event comes before each answer).
function aiSetSettings(account, change) {
  accountError = null;
  const settled = e => {
    const message = e && aiErrorText(e, account);
    accountError = message ? { account, message } : null;
    scheduleRenderAccounts();
  };
  aiSettingsDrafts.send(account, change, () => rpcCall('set_ai_settings', { account, ...change }))
    .then(() => settled(null), settled);
  scheduleRenderAccounts();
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

function renderAiCard(account) {
  // A local server's status is checked as soon as its card shows.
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
  const card = itemCard({
    onSelect: () => {
      selectedAccount = account.id;
      scheduleRenderAccounts();
    },
  });
  fillItemCard(card, {
    kind: provider.name,
    status,
    title: aiTitle(account.kind, account),
    sub: meta,
    current: account.id === selectedAccount,
  });
  return card;
}

// "AI provider": a menu of the providers; choosing one opens its new pane.
function renderAiConnect() {
  return addTile({
    label: t('accounts.ai_provider'),
    hint: '\u25be',
    current: !!draftKind(selectedAccount),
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
// the pane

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
function renderAiKeyStat(id, kind, account) {
  const provider = aiProvider(kind);
  const [field, note] = renderEditField(id, 'key', {
    saved: account?.key ?? null,
    required: true,
    checked: true,
    type: 'password',
    mono: true,
    placeholder: provider.placeholder,
    editTitle: t('accounts.replace_key'),
    onSave: key => aiConnect(id, 'key', key),
    rerender: scheduleRenderAccounts,
  });
  const hint = account?.status === 'reconnect'
    ? t('accounts.key_unreadable', { name: provider.name, variable: aiEnvKey(kind)?.variable })
    : account?.status === 'disconnected'
      ? t('accounts.key_to_connect')
      : account?.variable ? t('accounts.kept_env', { variable: account.variable }) : KEY_KEPT;
  return stat(t('accounts.key'), field, note ?? hint);
}

// A new or disconnected account's way to its environment variable's key:
// sent without a key, the host takes the variable's and checks it as it
// checks a typed one, the key field showing the check.
function renderAiEnvKey(id, kind) {
  const { variable, key } = aiEnvKey(kind);
  const button = accEl('button', 'btn', t('accounts.use_env_key', { variable }));
  button.type = 'button';
  button.disabled = !!fieldEdits.get(fieldEditKey(id, 'key'))?.checking;
  button.addEventListener('click', () => aiConnect(id, 'key', undefined));
  const name = aiProvider(kind).name;
  return notice('hint', accEl('span', '', t('accounts.env_key_note', { variable, key, name })), button);
}

// Ollama's address, checked before it is stored.
function renderAiAddressStat(id, kind, account) {
  const provider = aiProvider(kind);
  const [field, note] = renderEditField(id, 'address', {
    saved: account ? aiHost(account.address) : null,
    required: true,
    checked: true,
    mono: true,
    value: account?.address ?? provider.address,
    placeholder: provider.address,
    editTitle: t('accounts.change_address'),
    onSave: address => aiConnect(id, 'address', address),
    rerender: scheduleRenderAccounts,
  });
  return stat(t('accounts.address'), field, note ?? t('accounts.where_answers', { name: provider.name }));
}

function renderAiSpendStat(account) {
  const limit = aiSettings(account.id).spend_limit;
  const [field, note] = renderEditField(account.id, 'spend_limit', {
    saved: limit == null ? null : t('accounts.per_month', { amount: aiUsd(limit) }),
    empty: t('accounts.no_limit'),
    value: limit == null ? '' : String(limit),
    placeholder: t('accounts.limit_placeholder'),
    editTitle: t('accounts.change_limit'),
    onSave: value => {
      const amount = value === '' ? null : Number(value.replace(',', '.').replace(/^\$/, ''));
      if (amount !== null && !(amount > 0)) {
        const key = fieldEditKey(account.id, 'spend_limit');
        fieldEdits.set(key, { value, error: t('accounts.limit_invalid') });
        setPageFocus(key);
        scheduleRenderAccounts();
        return;
      }
      fieldEdits.delete(fieldEditKey(account.id, 'spend_limit'));
      aiSetSettings(account.id, { spend_limit: amount });
    },
    rerender: scheduleRenderAccounts,
  });
  const hint = aiLimitReached(account)
    ? t('accounts.limit_reached')
    : t('accounts.limit_stops');
  return stat(t('accounts.spend_limit'), field, note ?? hint);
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

function renderAiContextStat(account) {
  const current = aiSettings(account.id).context_length;
  const items = [...AI_CONTEXT_LENGTHS, 'ollama'].map((length, i) => ({
    label: aiContextText(length),
    hint: i === 0 ? t('accounts.context_default') : '',
    checked: length === current,
    separator: length === 'ollama',
    run: () => aiSetSettings(account.id, { context_length: length }),
  }));
  const box = dropBox(accEl('button'), aiContextText(current));
  box.dataset.focusKey = `${account.id}\ncontext_length`;
  box.setAttribute('aria-label', `${t('accounts.context')}: ${aiContextText(current)}`);
  box.addEventListener('click', ev => {
    ev.stopPropagation();
    showMenu(box, items, { matchWidth: true });
  });
  return stat(t('accounts.context'), box, current === 'ollama' ? t('accounts.context_ollama_note') : t('accounts.context_note'));
}

function renderAiStats(id, kind, account) {
  const provider = aiProvider(kind);
  const accountId = account
    ? stat(t('accounts.account_id'), accEl('span', 'edit-field__text mono mono--small',
      `${account.id.slice(0, 8)}\u2026${account.id.slice(-4)}`))
    : stat(t('accounts.account_id'), '\u2014', t('accounts.given_on_connect'));

  if (!provider.local) {
    const spent = account?.spent;
    return stats(
      renderAiKeyStat(id, kind, account),
      account
        ? stat(t('accounts.this_month'), aiCost(spent?.cost), aiSpentNote(spent))
        : stat(t('accounts.this_month'), '\u2014'),
      account ? renderAiSpendStat(account) : stat(t('accounts.spend_limit'), '\u2014'),
      accountId);
  }

  const list = account ? aiModels.get(account.id) : undefined;
  let status = '\u2014';
  let statusNote = null;
  if (account) {
    if (list === 'loading' && account.status === 'unknown') status = t('accounts.checking');
    else if (account.status === 'running') status = t('accounts.running');
    else if (account.status === 'not running') status = t('accounts.not_running');
    if (account.status === 'running' && Array.isArray(list)) {
      statusNote = t('accounts.models_here', { n: list.length });
    } else if (account.status === 'not running') {
      statusNote = t('accounts.start_then_test', { name: provider.name });
    }
  }
  const offered = account ? aiSettings(account.id).offered.length : null;
  return stats(
    renderAiAddressStat(id, kind, account),
    stat(t('props.status'), status, statusNote),
    stat(t('accounts.offered'), offered == null ? '\u2014'
      : Array.isArray(list) ? t('count.of_total', { at: offered, n: list.length }) : String(offered), t('accounts.in_pickers')),
    account ? renderAiContextStat(account) : stat(t('accounts.context'), '\u2014'),
    accountId);
}

// While conversations have no model that works, one pick of the account's
// listed models, with their prices, for them: ticked and picked at once
// (`aiUseForConversations`).
function renderForConversations(account) {
  const row = accEl('div', 'ai-conversations');
  const list = aiModels.get(account.id);
  const pick = accEl('button', 'btn btn--primary', t('models.pick'));
  pick.type = 'button';
  pick.disabled = !Array.isArray(list) || !list.length;
  pick.addEventListener('click', ev => {
    ev.stopPropagation();
    showMenu(pick, list.map(model => ({
      label: model.id, hint: aiPrice(model.price), run: () => aiUseForConversations(account.id, model.id),
    })), { matchWidth: false });
  });
  row.append(accEl('span', 'label', t('accounts.for_conversations')), pick);
  return row;
}

// Conversations answered by `model` of `account`: ticked first, where it
// isn't (`set_ai_settings`), then picked for them (`set_vault_settings`, as
// the assistant's picker does).
function aiUseForConversations(account, model) {
  if (!aiSettings(account).offered.includes(model)) aiToggleOffered(account, model, true);
  rpcCall('set_vault_settings', { chat_model: { account, model } }).catch(e => {
    accountError = { account, message: e.message };
    scheduleRenderAccounts();
  });
}

// The model list: tick to offer a model in the features' pickers; what
// picked it is shown, not chosen, here.
function renderAiModels(account) {
  const provider = aiProvider(account.kind);
  const section = accEl('div', 'ai-models');
  const head = accEl('div', 'ai-models__head');
  head.append(
    accEl('span', 'subtitle ai-models__title', t('accounts.models_head')),
    accEl('span', 'page-text', t('accounts.ticked_note')));
  const canList = provider.local || !!account.key;
  if (canList) {
    const refresh = accEl('button', 'btn btn--ghost', t('accounts.refresh_list'));
    refresh.type = 'button';
    refresh.disabled = aiModels.get(account.id) === 'loading';
    refresh.addEventListener('click', () => aiListModels(account.id));
    head.append(refresh);
  }
  section.append(head);

  if (!canList) {
    section.append(accEl('div', 'page-text', t('accounts.key_to_list')));
    return section;
  }
  let list = aiModels.get(account.id);
  if (list === undefined) {
    // Once per account and session, like the calendars.
    aiRequestModels(account.id);
    list = 'loading';
  }
  if (list === 'loading') {
    section.append(accEl('div', 'page-text', t('accounts.loading_models')));
    return section;
  }
  if (list.error) {
    section.append(failedRetry(list.error, () => aiListModels(account.id)));
    return section;
  }

  // The provider's order, ticked or not, so a tick moves nothing; the
  // ticked models it no longer lists after them, so they can be unticked.
  const { offered } = aiSettings(account.id);
  const gone = offered.filter(id => !list.some(model => model.id === id))
    .map(id => ({ id, name: id, missing: true }));

  const columns = accEl('div', 'list-row ai-models__row ai-models__row--head label');
  columns.append(accEl('span'), accEl('span', '', t('accounts.model')), accEl('span', '', t('accounts.per_million')),
    accEl('span', '', t('accounts.used_by')));
  section.append(columns);
  for (const model of [...list, ...gone]) {
    section.append(renderAiModelRow(account, model, offered.includes(model.id)));
  }
  if (!list.length && !gone.length) {
    section.append(accEl('div', 'page-text', provider.local
      ? t('accounts.no_local_models')
      : t('accounts.no_key_models')));
  }
  return section;
}

function renderAiModelRow(account, model, ticked) {
  const row = accEl('div', 'list-row ai-models__row');
  if (!ticked) row.classList.add('ai-models__row--off');
  if (model.missing) row.classList.add('ai-models__row--gone');

  const check = accEl('button', 'check', ticked ? '\u2713' : '');
  check.type = 'button';
  check.dataset.focusKey = `ai-model:${account.id}:${model.id}`;
  check.setAttribute('aria-pressed', String(ticked));
  titled(check, ticked ? t('accounts.stop_offering') : t('accounts.offer'));
  check.addEventListener('click', () => aiToggleOffered(account.id, model.id, !ticked));

  const name = accEl('span', 'mono ai-models__id', model.id);
  if (model.name && model.name !== model.id) name.title = model.name;
  const price = accEl('span', 'mono mono--small ai-models__price', model.missing ? '\u2014' : aiPrice(model.price));

  // Who picked the model, as information; picked where it is used. An
  // unticked model still names them: they are refused until they pick
  // another.
  const uses = accEl('span', 'ai-models__uses');
  const users = aiUsersOf(account.id, model.id);
  for (const user of users) uses.append(accEl('span', 'chip', user));
  if (!ticked) uses.append(accEl('span', 'note', users.length ? t('accounts.not_offered') : t('accounts.hidden_from_pickers')));
  else if (!users.length) uses.append(accEl('span', 'note', '\u2014'));
  if (model.missing) uses.append(accEl('span', 'note', t('accounts.no_longer_listed')));
  row.append(check, name, price, uses);
  return row;
}

// An AI account's pane (`account`), or a new one's (`account` null, of
// provider `newKind`).
function renderAiPane(account, newKind) {
  const kind = account?.kind ?? newKind;
  const provider = aiProvider(kind);
  const id = account?.id ?? `new:${kind}`;
  const pane = detailPane();

  let label = t('accounts.connect_ai_head', { name: provider.name });
  if (account?.status === 'connected') {
    label = t('accounts.ai_head_connected', { name: provider.name, date: pageDate(account.connected) });
  } else if (account) {
    const status = AI_STATUS_LABELS[account.status] ?? account.status;
    label = status ? t('accounts.ai_head_status', { name: provider.name, status }) : t('accounts.ai_head', { name: provider.name });
  }
  let testButton = null;
  if (account && (provider.local || account.key)) {
    testButton = accEl('button', 'btn', aiTests.get(id) === 'testing' ? t('accounts.testing') : t('accounts.test'));
    testButton.type = 'button';
    testButton.disabled = aiTests.get(id) === 'testing';
    testButton.addEventListener('click', () => aiListModels(id, 'test'));
  }
  pane.append(detailHead(label, { button: testButton }),
    accEl('div', 'pane-title', aiTitle(kind, account)));

  if (!account) {
    pane.append(accEl('div', 'page-text', provider.local
      ? t('accounts.address_checked', { name: provider.name })
      : ON_WINDOWS ? t('accounts.key_checked_windows', { name: provider.name }) : t('accounts.key_checked_file', { name: provider.name })));
  }
  pane.append(renderAiStats(id, kind, account));
  if (!provider.local && !account?.key && aiEnvKey(kind)?.key) pane.append(renderAiEnvKey(id, kind));

  const test = aiTests.get(id);
  if (test && test !== 'testing') {
    pane.append(notice(test.ok ? 'info' : 'error', test.message));
  }
  if (accountError && accountError.account === id) {
    pane.append(notice('error', accountError.message));
  }

  if (!account) {
    pane.append(accEl('div', 'page-text', provider.local
      ? t('accounts.listed_after_address')
      : t('accounts.listed_after_key')));
    return pane;
  }
  if (aiModelOf(vaultSettings().chat_model).problem) pane.append(renderForConversations(account));
  pane.append(renderAiModels(account));

  // What leaves this PC, in words: nothing for an Ollama here.
  const sends = accEl('div', 'ai-sends');
  sends.append(accEl('span', 'label', t('accounts.sends')),
    accEl('span', '', aiRunsHere(account) ? t('accounts.local_sends') : t('accounts.sends_item')));
  pane.append(sends);

  // A key is disconnected (forgotten) first; the account is then removed.
  const disconnectNote = account.variable
    ? t('accounts.disconnect_env_note', { variable: account.variable })
    : t('accounts.disconnect_ai_note');
  const [text, op, opLabel, armed] = !provider.local && account.key
    ? [disconnectNote, 'disconnect_account', t('accounts.disconnect_dots'), t('accounts.disconnect_again')]
    : [t('accounts.remove_ai_note'), 'remove_account', t('accounts.remove_dots'), t('accounts.remove_again')];
  const button = accEl('button', 'btn btn--ghost', opLabel);
  button.type = 'button';
  armedButton(button, armed, () => accountOp(op, id), `${op} ${id}`);
  pane.append(detailFooter(text, button));
  return pane;
}
