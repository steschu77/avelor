// Workspace -> Accounts (accounts.md): the open vault's accounts, rendered
// into the expanded vault area while its op is "accounts" -- the Google
// accounts and their connect, then the AI providers: the AI provider menu,
// an AI account's card and pane, and the pane of a new one until its key or
// address checks out. A required field (the key, Ollama's address) stays an
// input until the host has checked it; then it shows as text with its pen.
// A model picker's way here is the `accounts.open` action
// (`openAccountsPage`). The Email row's auto-sync is Fetch email's
// (`renderEmailSync`); a synced calendar's Work of is its vault entity's
// (`workOf`); the user's own Google client, in a build without one,
// is client.js's. The sidebar follows `accounts_rev` (app.js).

import { accEl, oncePerFrame, placeChildren } from '../../core/dom.js';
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
  addTile, detailFooter, detailHead, detailPane, draftKind, failedRetry, fillItemCard, fillStat, itemCard,
  listDetailPage, listSection, markCurrent, notice, pageList, replaceVaultPage, sentDrafts, stat, statCell, stats,
} from '../../ui/page.js';
import { openVaultOp } from '../../ui/page.js';
import { fieldEditKey, fieldEdits, fillPenField, keepingFocus, penField } from '../../ui/field.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { AI_PROVIDERS, aiHost, aiModelOf, aiPrice, aiProvider, aiRunsHere, aiTitle, aiUsd } from './models.js';
import { aiLimitReached } from './models.js';
import { isAiAccount } from './models.js';
import { WATCH_READ_STEP, watchType } from './folders.js';
import { renderEmailSync } from '../import/email.js';
import { openContactsImport } from '../import/contacts.js';
import { googleClientPart, hasGoogleClient, ownGoogleClient } from './client.js';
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
// rendering: the page is built as it opens, and again as the vault opens
// or closes; its cards are kept by account id, and the detail pane is built
// for the account selected and filled while it stays

const scheduleRenderAccounts = oncePerFrame(renderAccounts);

// The page's elements; `open`: whether they are an open vault's; `detail`:
// the pane shown, `{ key, el, fill, first }` (`accountDetail`).
const els = {};
// A new pane's first field takes the focus once the pane is built
// (`aiStartDraft`).
let focusDraft = false;

// "Email read \u00b7 Calendar full", or "No access".
function accountAccessSummary(scope) {
  const parts = ACCOUNT_SERVICES
    .filter(({ key }) => scope?.[key] && scope[key] !== 'off')
    .map(({ key, name }) => t('access.summary', { service: name, level: ACCOUNT_LEVEL_NAMES[scope[key]] ?? scope[key] }));
  return parts.length ? parts.join(' \u00b7 ') : t('access.none');
}

function renderAccounts() {
  const state = store.getState();
  if (state.vault_op !== 'accounts') return;
  const open = !!state.vault_path;
  const opening = !els.page?.isConnected || els.open !== open;
  if (opening) buildAccounts(open);
  if (open) {
    fillAccountList();
    fillAccountDetail();
  }
  if (opening) replaceVaultPage(els.page);
  if (focusDraft && open) els.detail.first?.()?.focus();
  focusDraft = false;
}

function buildAccounts(open) {
  els.open = open;
  els.list = pageList(t('workspace.accounts'), t('accounts.intro'));
  els.detail = null;
  if (!open) {
    els.list.append(accEl('div', 'page-text', t('accounts.no_vault')), vaultButtons());
    els.page = listDetailPage(els.list, detailPane());
    return;
  }
  els.listTop = [...els.list.children];
  els.cards = new Map();
  els.googleHead = listSection(t('sidebar.sources'));
  els.aiHead = listSection(t('accounts.ai_providers'));
  els.connectHead = listSection(t('accounts.connect'));
  els.addGoogle = addTile({
    label: t('accounts.google_account'),
    hint: t('accounts.sign_in_hint'),
    onClick: () => {
      selectedAccount = 'new';
      scheduleRenderAccounts();
    },
  });
  els.addAi = renderAiConnect();
  els.page = listDetailPage(els.list, detailPane());
}

// The cards: the Google accounts', then the AI providers'.
function fillAccountList() {
  for (const id of els.cards.keys()) {
    if (!accounts.has(id)) els.cards.delete(id);
  }
  const cards = part => part.map(account => {
    let card = els.cards.get(account.id);
    if (!card) {
      card = itemCard({
        onSelect: () => {
          selectedAccount = account.id;
          scheduleRenderAccounts();
        },
      });
      els.cards.set(account.id, card);
    }
    if (isAiAccount(account)) fillAiCard(card, account);
    else fillGoogleCard(card, account);
    return card;
  });
  const all = [...accounts.values()];
  const google = cards(all.filter(account => !isAiAccount(account)));
  const ai = cards(all.filter(isAiAccount));
  markCurrent(els.addGoogle, selectedAccount === 'new');
  markCurrent(els.addAi, !!draftKind(selectedAccount));
  placeChildren(els.list, [
    ...els.listTop,
    ...(google.length ? [els.googleHead, ...google] : []),
    ...(ai.length ? [els.aiHead, ...ai] : []),
    els.connectHead, els.addGoogle, els.addAi,
  ]);
}

function fillGoogleCard(card, account) {
  fillItemCard(card, {
    kind: 'Google',
    status: ACCOUNT_STATUS_LABELS[account.status] ?? account.status,
    title: account.email ?? t('accounts.unknown_account'),
    sub: accountAccessSummary(account.scope),
    current: account.id === selectedAccount,
  });
}

// The selected account's pane, a new AI account's, or the Google connect.
function fillAccountDetail() {
  const kind = draftKind(selectedAccount);
  const account = accounts.get(selectedAccount);
  const key = kind || account ? selectedAccount : 'new';
  if (els.detail?.key !== key) {
    els.detail = { key, ...accountDetail(kind, account) };
    placeChildren(els.page, [els.list, els.detail.el]);
  }
  els.detail.fill();
}

function accountDetail(kind, account) {
  if (kind) return aiPane(selectedAccount, kind);
  if (!account) return connectPane();
  return isAiAccount(account) ? aiPane(account.id, account.kind) : googlePane(account.id);
}

// Off / Read / Full per service; `account` is an id or 'new'. Under a
// connected account's rows: its email's auto-sync (features/import/email.js),
// its calendars, each of which can become a source, and its contacts'
// import.
function accessRows(account) {
  const el = accEl('div', 'accounts__access');
  const rows = ACCOUNT_SERVICES.map(({ key, name, product }) => {
    const row = accEl('div', 'accounts__access-row');
    const label = accEl('div', 'accounts__service');
    label.append(accEl('span', 'subtitle', name), accEl('span', 'label', product));
    const seg = accSeg(ACCOUNT_LEVELS.map(level => [level, ACCOUNT_LEVEL_NAMES[level]]), 'off',
      level => setAccountLevel(account, key, level));
    row.append(label, seg);
    return { key, row, seg };
  });
  let calendars = null;
  let contacts = null;
  const fill = () => {
    const levels = accountLevels(account);
    const granted = accounts.get(account);
    const connected = granted?.status === 'connected';
    const nodes = [];
    for (const { key, row, seg } of rows) {
      setSeg(seg, levels[key] ?? 'off', pendingConnect !== null);
      nodes.push(row);
      if (key === 'email' && connected && (granted.scope?.email ?? 'off') !== 'off') {
        nodes.push(renderEmailSync(granted, scheduleRenderAccounts));
      }
      if (key === 'calendar' && connected && granted.scope?.calendar !== 'off') {
        calendars ??= calendarSources(account);
        calendars.fill();
        nodes.push(calendars.el);
      }
      if (key === 'contacts' && readsContacts(granted ?? {})) {
        contacts ??= contactsImport(account);
        contacts.fill();
        nodes.push(contacts.el);
      }
    }
    // the auto-sync's box is made anew: what had the focus in it gets it back
    keepingFocus(el, () => placeChildren(el, nodes));
  };
  return { el, fill };
}

// A check that has the host sync on its own: on, it says how to stop;
// off, `start`.
function fillSyncCheck(check, on, start) {
  check.textContent = on ? '\u2713' : '';
  check.setAttribute('aria-pressed', String(on));
  titled(check, on ? t('accounts.stop_sync') : start);
}

function syncCheck(onClick) {
  const auto = accEl('label', 'accounts__auto');
  const check = accEl('button', 'check');
  check.type = 'button';
  check.addEventListener('click', onClick);
  auto.append(check, accEl('span', 'label', t('accounts.auto_sync')));
  return { el: auto, check };
}

// Import contacts..., which reads the account's contacts and shows what
// waits (features/import/contacts.js), and their auto-sync: a check that
// has the host read them daily (`set_contacts_sync`).
function contactsImport(account) {
  const el = accEl('div', 'accounts__sub');
  const open = accEl('button', 'btn accounts__import', t('contacts_import.open'));
  open.type = 'button';
  open.prepend(iconEl(IMPORT_ICON));
  open.addEventListener('click', () => openContactsImport(account));
  const auto = syncCheck(() => setContactsSync(account, !accounts.get(account)?.contacts_auto_sync));
  el.append(open, auto.el);
  const fill = () => fillSyncCheck(auto.check, !!accounts.get(account)?.contacts_auto_sync, t('accounts.read_daily'));
  return { el, fill };
}

function setContactsSync(account, enabled) {
  rpcCall('set_contacts_sync', { account, enabled }).catch(e => {
    const message = accountErrorText(e, account);
    if (message) accountError = { account, message };
    scheduleRenderAccounts();
  });
}

// What failed, with Retry (`failedRetry`), kept: `fill(message)` words it.
function keptFailedRetry(retry) {
  const text = document.createTextNode('');
  const el = failedRetry(text, retry);
  return { el, fill: message => { text.data = message; } };
}

// Checkboxes for the account's calendars: checked ones show as sources in
// the sidebar, each with its Work of, its auto-sync and Sync now
// (`syncCalendar`). Loaded once per account (and again after a reconnect),
// once there is a Google client to ask with; a row is kept by calendar id.
function calendarSources(account) {
  const el = accEl('div', 'accounts__sub');
  const label = accEl('span', 'label', t('accounts.calendars_shown'));
  const needsClient = accEl('span', 'page-text', t('accounts.calendars_need_client'));
  const loading = accEl('span', 'page-text', t('accounts.loading_calendars'));
  const failed = keptFailedRetry(() => requestCalendars(account));
  const none = accEl('span', 'page-text', t('accounts.no_calendars'));
  const rows = new Map();
  const listed = calendars => {
    // Checked calendars Google no longer lists stay, so they can be unchecked.
    const checked = accounts.get(account)?.calendars ?? [];
    const missing = checked.filter(c => !calendars.some(other => other.id === c.id));
    const all = [...calendars, ...missing];
    for (const id of rows.keys()) {
      if (!all.some(calendar => calendar.id === id)) rows.delete(id);
    }
    const nodes = all.map(calendar => {
      let row = rows.get(calendar.id);
      if (!row) {
        row = calendarRow(account);
        rows.set(calendar.id, row);
      }
      row.fill(calendar, checked.find(c => c.id === calendar.id), missing.includes(calendar));
      return row.el;
    });
    return nodes.length ? nodes : [none];
  };
  const fill = () => {
    let calendars = hasGoogleClient() ? accountCalendars.get(account) : null;
    if (calendars === undefined) {
      requestCalendars(account);
      calendars = 'loading';
    }
    if (calendars?.error) failed.fill(calendars.error);
    const shown = calendars === null ? [needsClient]
      : calendars === 'loading' ? [loading]
        : calendars.error ? [failed.el]
          : listed(calendars);
    placeChildren(el, [label, ...shown]);
  };
  return { el, fill };
}

// A calendar's row: its check, its swatch and name and what it is; checked,
// its Work of, its auto-sync and Sync now. Its controls act on the calendar
// it was last filled with.
function calendarRow(account) {
  const el = accEl('div', 'accounts__calendar');
  const pick = accEl('label', 'accounts__pick');
  const box = accEl('input');
  box.type = 'checkbox';
  const swatch = accEl('span', 'accounts__swatch');
  const name = accEl('span');
  const primary = accEl('span', 'label', t('accounts.primary'));
  const gone = accEl('span', 'label', t('accounts.not_on_google'));
  const readOnly = accEl('span', 'label', t('accounts.read_only'));
  readOnly.title = t('accounts.read_only_title');
  const work = workOf();
  let shown = null; // { calendar, source }
  box.addEventListener('change', () => setCalendarSource(account, shown.calendar, box.checked));
  const auto = syncCheck(() => setCalendarSync(account, shown.source.id, !shown.source.auto_sync));
  const now = accEl('button', 'btn', t('sidebar.menu_sync_now'));
  now.type = 'button';
  now.addEventListener('click', () => syncCalendar(account, shown.source.id, shown.source.name));

  const fill = (calendar, source, missing) => {
    shown = { calendar, source };
    const toggle = `${account}\n${calendar.id}`;
    box.checked = calendarToggles.get(toggle) ?? !!source;
    box.disabled = calendarToggles.has(toggle);
    swatch.style.background = calendar.color ?? '';
    name.textContent = calendar.name;
    const writes = ['owner', 'writer', undefined, null].includes(calendar.access ?? source?.access);
    placeChildren(pick, [box, swatch, name, ...(calendar.primary ? [primary] : []), ...(missing ? [gone] : []),
      ...(writes ? [] : [readOnly])]);
    const synced = !!source && !calendarToggles.has(toggle);
    const entity = synced ? calendarEntityOf(account, source.id) : null;
    if (entity) work.fill(entity);
    if (synced) {
      fillSyncCheck(auto.check, !!source.auto_sync, t('accounts.sync_every'));
      now.disabled = vaultIndexing();
      if (now.disabled) now.title = t('vault.being_read');
      else now.removeAttribute('title');
    }
    placeChildren(el, [pick, ...(entity ? [work.el] : []), ...(synced ? [auto.el, now] : [])]);
  };
  return { el, fill };
}

// A synced calendar's Work of: whose work calendar it is, its events then
// telling their days off and remote days (`work-of`, vault.md#calendar). A
// menu of the vault's contacts writes it to the vault's calendar entity
// (`edit_entities`), whose push fills the page again.
function workOf() {
  const el = accEl('span', 'accounts__work');
  const label = accEl('span', 'label', t('accounts.work_of'));
  const name = accEl('span');
  const button = accEl('button', 'tool');
  button.type = 'button';
  button.title = t('accounts.work_of_title');
  let calendar = null;
  button.addEventListener('click', () => {
    const owner = calendar.calendar?.['work-of'] ?? null;
    contactMenu(button, owner, ref => {
      if (ref !== owner) editEntityLocal(calendar.doc_id, { calendar: { 'work-of': ref } });
    }, t('accounts.work_of'));
  });
  const fill = entity => {
    calendar = entity;
    const owner = entity.calendar?.['work-of'] ?? null;
    const text = owner ? parseContact(owner).name : t('accounts.nobody');
    name.textContent = text;
    button.textContent = text;
    placeChildren(el, [label, entity.writable ? button : name]);
  };
  return { el, fill };
}

// "Continue in your browser..." with Cancel, or the last error, if any:
// what to show for `account`.
function connectState(account) {
  const cancel = accEl('button', 'btn', t('field.cancel'));
  cancel.type = 'button';
  cancel.addEventListener('click', cancelConnect);
  const browser = notice('info', accEl('span', '', t('accounts.continue_in_browser')), cancel);
  const error = notice('error');
  return () => {
    if (pendingConnect?.account === account) return [browser];
    if (accountError?.account !== account) return [];
    error.textContent = accountError.message;
    return [error];
  };
}

// Disconnect... or Remove... (`op`), armed by its first click; a new one
// for another op. Its text is filled by the pane.
function accountFooter(id, op, label, armed) {
  const button = accEl('button', 'btn btn--ghost', label);
  button.type = 'button';
  armedButton(button, armed, () => accountOp(op, id));
  const el = detailFooter('', button);
  return { op, el, button, text: el.firstElementChild };
}

function connectPane() {
  const el = detailPane();
  const top = [
    detailHead(t('accounts.connect_google_head')),
    accEl('div', 'pane-title', t('accounts.google_account')),
    accEl('div', 'page-text', t('accounts.connect_google_text')),
  ];
  const client = googleClientPart(scheduleRenderAccounts);
  const access = accessRows('new');
  const actions = accEl('div', 'accounts__actions');
  const signIn = accEl('button', 'btn btn--primary', t('accounts.sign_in_google'));
  signIn.type = 'button';
  signIn.addEventListener('click', () => connectGoogle('new'));
  actions.append(signIn);
  const state = connectState('new');
  const fill = () => {
    const own = ownGoogleClient();
    if (own) client.fill();
    access.fill();
    signIn.disabled = pendingConnect !== null || !hasGoogleClient();
    placeChildren(el, [...top, ...(own ? [client.el] : []), access.el, actions, ...state()]);
  };
  return { el, fill };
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

function googlePane(id) {
  const el = detailPane();
  const reconnect = accEl('button', 'btn');
  reconnect.type = 'button';
  reconnect.addEventListener('click', () => connectGoogle(id));
  const head = detailHead('', { button: reconnect });
  const label = head.querySelector('.label');
  const title = accEl('div', 'pane-title');
  const lastSync = statCell(t('accounts.last_sync'));
  const since = statCell(t('accounts.connected_since'));
  const inVault = statCell(t('accounts.in_vault'));
  const accountId = statCell(t('accounts.account_id'));
  fillStat(accountId, `${id.slice(0, 8)}\u2026${id.slice(-4)}`, t('accounts.in_remote_blocks'));
  const facts = stats(lastSync.el, since.el, inVault.el, accountId.el);
  const client = googleClientPart(scheduleRenderAccounts);
  const access = accessRows(id);
  const apply = notice('info', t('accounts.reconnect_to_apply'));
  const disconnected = notice('info', t('accounts.disconnected_note'));
  const signInMissing = notice('error', t('accounts.sign_in_missing'));
  const state = connectState(id);
  let footer = null;

  const fill = () => {
    const account = accounts.get(id);
    const connected = account.status === 'connected';
    reconnect.textContent = connected ? t('accounts.reconnect') : t('accounts.connect');
    reconnect.disabled = pendingConnect !== null || !hasGoogleClient();
    label.textContent = connected
      ? t('accounts.head_connected', { date: pageDate(account.connected) })
      : t('accounts.head_status', { status: ACCOUNT_STATUS_LABELS[account.status] ?? account.status });
    title.textContent = account.email ?? t('accounts.unknown_account');
    fillStat(lastSync, pageDate(account.last_sync, true));
    fillStat(since, account.connected ? pageDate(account.connected) : t('accounts.unknown'));
    const [total, detail] = accountEntityCounts(id);
    fillStat(inVault, t('count.entities', { n: total }), detail);
    const own = ownGoogleClient();
    if (own) client.fill();
    access.fill();

    // An edit only takes effect with the next consent.
    const draft = accountDrafts.get(id);
    const edited = connected && draft
      && ACCOUNT_SERVICES.some(({ key }) => (draft[key] ?? 'off') !== (account.scope?.[key] ?? 'off'));
    const status = { disconnected: [disconnected], reconnect: [signInMissing] }[account.status] ?? [];

    // Connected accounts disconnect; the others can be removed for good.
    const op = connected ? 'disconnect_account' : 'remove_account';
    if (footer?.op !== op) {
      footer = connected
        ? accountFooter(id, op, t('accounts.disconnect_dots'), t('accounts.disconnect_again'))
        : accountFooter(id, op, t('accounts.remove_dots'), t('accounts.remove_again'));
      footer.text.textContent = connected ? t('accounts.disconnect_google_note') : t('accounts.remove_google_note');
    }
    footer.button.disabled = pendingConnect !== null;
    placeChildren(el, [head, title, facts, ...(own ? [client.el] : []), access.el, ...(edited ? [apply] : []),
      ...status, ...state(), footer.el]);
  };
  return { el, fill };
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
  focusDraft = true;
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
    current: account.id === selectedAccount,
  });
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
  const field = penField(id, 'key');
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
    rerender: scheduleRenderAccounts,
  });
  return { el: stat(t('accounts.key'), field.wrap, field.note), field, fill };
}

// A new or disconnected account's way to its environment variable's key:
// sent without a key, the host takes the variable's and checks it as it
// checks a typed one, the key field showing the check.
function aiEnvKeyNotice(id, kind) {
  const text = accEl('span', '');
  const button = accEl('button', 'btn');
  button.type = 'button';
  button.addEventListener('click', () => aiConnect(id, 'key', undefined));
  const el = notice('hint', text, button);
  const fill = () => {
    const { variable, key } = aiEnvKey(kind);
    text.textContent = t('accounts.env_key_note', { variable, key, name: aiProvider(kind).name });
    button.textContent = t('accounts.use_env_key', { variable });
    button.disabled = !!fieldEdits.get(fieldEditKey(id, 'key'))?.checking;
  };
  return { el, fill };
}

// Ollama's address, checked before it is stored.
function aiAddressStat(id, kind) {
  const provider = aiProvider(kind);
  const field = penField(id, 'address');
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
    rerender: scheduleRenderAccounts,
  });
  return { el: stat(t('accounts.address'), field.wrap, field.note), field, fill };
}

// The spend limit; one that isn't a positive amount stays in its input with
// what is wrong.
function aiSpendStat(id) {
  const field = penField(id, 'spend_limit');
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
          fieldEdits.set(field.key, { value, error: t('accounts.limit_invalid') });
          scheduleRenderAccounts();
          return;
        }
        fieldEdits.delete(field.key);
        aiSetSettings(id, { spend_limit: amount });
      },
      rerender: scheduleRenderAccounts,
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
  const box = accEl('button');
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
  const note = accEl('span', 'meta');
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
    : stat(t('accounts.account_id'), accEl('span', 'edit-field__text mono mono--small', `${id.slice(0, 8)}\u2026${id.slice(-4)}`));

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
  const el = accEl('div', 'ai-conversations');
  const pick = accEl('button', 'btn btn--primary', t('models.pick'));
  pick.type = 'button';
  pick.addEventListener('click', ev => {
    ev.stopPropagation();
    showMenu(pick, aiModels.get(id).map(model => ({
      label: model.id, hint: aiPrice(model.price), run: () => aiUseForConversations(id, model.id),
    })), { matchWidth: false });
  });
  el.append(accEl('span', 'label', t('accounts.for_conversations')), pick);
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
    accountError = { account, message: e.message };
    scheduleRenderAccounts();
  });
}

// The model list: tick to offer a model in the features' pickers; what
// picked it is shown, not chosen, here. A row is kept by model id.
function aiModelsPart(id, kind) {
  const provider = aiProvider(kind);
  const el = accEl('div', 'ai-models');
  const head = accEl('div', 'ai-models__head');
  const title = accEl('span', 'subtitle ai-models__title', t('accounts.models_head'));
  const ticked = accEl('span', 'page-text', t('accounts.ticked_note'));
  const refresh = accEl('button', 'btn btn--ghost', t('accounts.refresh_list'));
  refresh.type = 'button';
  refresh.addEventListener('click', () => aiListModels(id));
  const keyFirst = accEl('div', 'page-text', t('accounts.key_to_list'));
  const loading = accEl('div', 'page-text', t('accounts.loading_models'));
  const failed = keptFailedRetry(() => aiListModels(id));
  const columns = accEl('div', 'list-row ai-models__row ai-models__row--head label');
  columns.append(accEl('span'), accEl('span', '', t('accounts.model')), accEl('span', '', t('accounts.per_million')),
    accEl('span', '', t('accounts.used_by')));
  const none = accEl('div', 'page-text', provider.local ? t('accounts.no_local_models') : t('accounts.no_key_models'));
  const rows = new Map();

  // The provider's order, ticked or not, so a tick moves nothing; the
  // ticked models it no longer lists after them, so they can be unticked.
  const listed = list => {
    const { offered } = aiSettings(id);
    const gone = offered.filter(model => !list.some(other => other.id === model))
      .map(model => ({ id: model, name: model, missing: true }));
    const all = [...list, ...gone];
    for (const model of rows.keys()) {
      if (!all.some(other => other.id === model)) rows.delete(model);
    }
    const nodes = all.map(model => {
      let row = rows.get(model.id);
      if (!row) {
        row = aiModelRow(id, model.id);
        rows.set(model.id, row);
      }
      row.fill(model, offered.includes(model.id));
      return row.el;
    });
    return [columns, ...nodes, ...(all.length ? [] : [none])];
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
  const el = accEl('div', 'list-row ai-models__row');
  const check = accEl('button', 'check');
  check.type = 'button';
  check.addEventListener('click', () => aiToggleOffered(account, modelId, !aiSettings(account).offered.includes(modelId)));
  const name = accEl('span', 'mono ai-models__id', modelId);
  const price = accEl('span', 'mono mono--small ai-models__price');
  const uses = accEl('span', 'ai-models__uses');
  el.append(check, name, price, uses);

  const fill = (model, ticked) => {
    el.classList.toggle('ai-models__row--off', !ticked);
    el.classList.toggle('ai-models__row--gone', !!model.missing);
    check.textContent = ticked ? '\u2713' : '';
    check.setAttribute('aria-pressed', String(ticked));
    titled(check, ticked ? t('accounts.stop_offering') : t('accounts.offer'));
    if (model.name && model.name !== model.id) name.title = model.name;
    else name.removeAttribute('title');
    price.textContent = model.missing ? '\u2014' : aiPrice(model.price);

    // Who picked the model, as information; picked where it is used. An
    // unticked model still names them: they are refused until they pick
    // another.
    const users = aiUsersOf(account, modelId);
    uses.replaceChildren(...users.map(user => accEl('span', 'chip', user)));
    if (!ticked) uses.append(accEl('span', 'note', users.length ? t('accounts.not_offered') : t('accounts.hidden_from_pickers')));
    else if (!users.length) uses.append(accEl('span', 'note', '\u2014'));
    if (model.missing) uses.append(accEl('span', 'note', t('accounts.no_longer_listed')));
  };
  return { el, fill };
}

// An AI account's pane, or a new one's (`id` 'new:<kind>', until its key or
// address checks out).
function aiPane(id, kind) {
  const provider = aiProvider(kind);
  const isNew = !!draftKind(id);
  const el = detailPane();
  const test = accEl('button', 'btn');
  test.type = 'button';
  test.addEventListener('click', () => aiListModels(id, 'test'));
  const head = detailHead('');
  const label = head.querySelector('.label');
  const title = accEl('div', 'pane-title');
  const intro = isNew
    ? [accEl('div', 'page-text', provider.local
      ? t('accounts.address_checked', { name: provider.name })
      : ON_WINDOWS ? t('accounts.key_checked_windows', { name: provider.name }) : t('accounts.key_checked_file', { name: provider.name }))]
    : [];
  const facts = aiStats(id, kind);
  const envKey = provider.local ? null : aiEnvKeyNotice(id, kind);
  const tested = notice('info');
  const testFailed = notice('error');
  const error = notice('error');
  const listedAfter = accEl('div', 'page-text', provider.local
    ? t('accounts.listed_after_address')
    : t('accounts.listed_after_key'));
  const conversations = isNew ? null : aiForConversations(id);
  const models = isNew ? null : aiModelsPart(id, kind);
  // What leaves this PC, in words: nothing for an Ollama here.
  const sendsText = accEl('span', '');
  const sends = accEl('div', 'ai-sends');
  sends.append(accEl('span', 'label', t('accounts.sends')), sendsText);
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
    if (accountError?.account === id) {
      error.textContent = accountError.message;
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
        ? accountFooter(id, op, t('accounts.disconnect_dots'), t('accounts.disconnect_again'))
        : accountFooter(id, op, t('accounts.remove_dots'), t('accounts.remove_again'));
    }
    footer.text.textContent = !disconnect ? t('accounts.remove_ai_note')
      : account.variable ? t('accounts.disconnect_env_note', { variable: account.variable }) : t('accounts.disconnect_ai_note');
    placeChildren(el, [...nodes, models.el, sends, footer.el]);
  };
  return { el, fill, first: facts.first };
}
