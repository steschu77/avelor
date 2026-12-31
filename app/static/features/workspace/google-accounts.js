// The Google accounts of the open vault (accounts.md): connecting one, the
// access per service, the calendars, contacts and task lists read from it, its card and
// its pane. The Email row's auto-sync is Fetch email's (`fillEmailSync`); a
// synced calendar's Work of is its vault entity's (`workOf`); the user's own
// Google client, in a build without one, is client.js's.

import { accEl, keyedList, placeChildren } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { pageDate } from '../../core/format.js';
import { t } from '../../core/text.js';
import { canRun } from '../../model/state.js';
import { accounts, entities, calendarEntityOf, parseContact } from '../../model/entities.js';
import { editEntityLocal } from '../../model/structure.js';
import { IMPORT_ICON, iconEl, kindName } from '../../ui/icons.js';
import {
  detailHead, detailPane, keptFailedRetry, fillItemCard, fillStat, itemCard, notice, statCell, stats,
} from '../../ui/page.js';
import { checkButton, setCheck } from '../../ui/check.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { fillEmailSync } from '../import/email.js';
import { openContactsImport } from '../import/contacts.js';
import { googleClientPart, hasGoogleClient, ownGoogleClient } from './client.js';
import { contactMenu } from '../facts.js';
import { readsContacts, syncCalendar, syncTaskList } from '../sources.js';
import { accountError, setAccountError, accountErrorText, accountFooter } from './accounts.js';
import { sourceShown } from './source-shown.js';

// The access rows.
const ACCOUNT_SERVICES = [
  { key: 'email', name: t('kind.email'), product: 'Gmail' },
  { key: 'calendar', name: t('kind.calendar'), product: 'Google Calendar' },
  { key: 'contacts', name: t('types.contacts'), product: 'Google Contacts' },
  { key: 'tasks', name: t('types.tasks'), product: 'Google Tasks' },
];
const ACCOUNT_LEVELS = ['off', 'read', 'full'];
const ACCOUNT_LEVEL_NAMES = { off: t('access.off'), read: t('access.read'), full: t('access.full') };
const NEW_ACCOUNT_LEVELS = { email: 'read', calendar: 'read', contacts: 'read', tasks: 'read' };

let pendingConnect = null; // { account } while the browser sign-in runs
const accountDrafts = new Map(); // account id | 'new' -> edited levels
// What an account lists to pick sources from: the command that lists it, its
// answer's and the account's fields, its row and its words.
const LISTED = {
  calendars: {
    cmd: 'list_calendars', items: 'calendars', checked: 'calendars', row: calendarRow,
    shown: t('accounts.calendars_shown'), needsClient: t('accounts.calendars_need_client'),
    loading: t('accounts.loading_calendars'), none: t('accounts.no_calendars'),
    cancelled: t('accounts.calendars_cancelled'), failed: error => t('accounts.calendars_failed', { error }),
  },
  taskLists: {
    cmd: 'list_task_lists', items: 'lists', checked: 'task_lists', row: taskListRow,
    shown: t('accounts.task_lists_shown'), needsClient: t('accounts.task_lists_need_client'),
    loading: t('accounts.loading_task_lists'), none: t('accounts.no_task_lists'),
    cancelled: t('accounts.task_lists_cancelled'), failed: error => t('accounts.task_lists_failed', { error }),
  },
};
// per kind, account id -> 'loading' | { error } | what was listed:
// [{ id, name, color, primary, access }] (list_calendars),
// [{ id, name }] (list_task_lists)
const accountListed = { calendars: new Map(), taskLists: new Map() };
const sourceToggles = new Map(); // `${account}\n${calendar or list}` -> checked, until the host confirms
// account id -> its status, calendar and tasks scope as last seen: every account
// the page knows
const accountAccess = new Map();

const render = () => sourceShown.redraw();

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
  // A (re)connect or disconnect can change what is visible.
  const access = `${meta.status}\n${meta.scope?.calendar}\n${meta.scope?.tasks}`;
  if (accountAccess.get(id) !== access) forgetListed(id);
  accountAccess.set(id, access);
  accountDrafts.delete(id); // what was granted replaces any edit
  for (const key of sourceToggles.keys()) {
    if (key.startsWith(`${id}\n`)) sourceToggles.delete(key); // confirmed
  }
}

function onAccountRemoved(id) {
  accountAccess.delete(id);
  accountDrafts.delete(id);
  forgetListed(id);
}

function forgetListed(id) {
  for (const listed of Object.values(accountListed)) listed.delete(id);
}

// ----------------------------------------------------------------------------
// actions

// Connect a new Google account (`account` 'new') or reconnect one. A newer
// connect replaces this one, whose call then ends as cancelled.
function connectGoogle(account) {
  const connect = { account };
  pendingConnect = connect;
  setAccountError(null);
  const levels = accountLevels(account);
  const args = account === 'new' ? { levels } : { account, levels };
  rpcCall('connect_google', args).then(({ id }) => {
    if (pendingConnect === connect) pendingConnect = null;
    accountDrafts.delete('new');
    sourceShown.selected = id;
    render();
  }, e => {
    if (pendingConnect === connect) pendingConnect = null;
    const message = accountErrorText(e, account);
    if (message) setAccountError({ account, message });
    render();
  });
  render();
}

function cancelConnect() {
  if (pendingConnect) rpcCall('cancel_connect');
}

const ACCOUNT_STATUS_LABELS = {
  connected: t('accounts.status.connected'),
  disconnected: t('accounts.status.disconnected'),
  reconnect: t('accounts.status.reconnect'),
};

// Listing the calendars or the task lists (`kind`, of `LISTED`) reports on
// their list, not on the pane.
function requestListed(kind, account) {
  const { cmd, items, cancelled, failed } = LISTED[kind];
  accountListed[kind].set(account, 'loading');
  rpcCall(cmd, { account }).then(answer => {
    accountListed[kind].set(account, answer[items]);
    render();
  }, e => {
    const message = accountErrorText(e, account) ?? cancelled;
    accountListed[kind].set(account, { error: failed(message) });
    render();
  });
}

function setCalendarSource(account, calendar, selected) {
  const source = { id: calendar.id, name: calendar.name, color: calendar.color ?? null, access: calendar.access ?? null };
  setSource('set_calendar_source', account, calendar.id, { calendar: source, selected });
}

function setTaskListSource(account, { id, name }, selected) {
  setSource('set_task_list_source', account, id, { list: { id, name }, selected });
}

// Check or uncheck the calendar or task list `id` by `cmd`. The host confirms
// with the account (`onAccount` clears the toggle), then answers.
function setSource(cmd, account, id, args) {
  const toggle = `${account}\n${id}`;
  sourceToggles.set(toggle, args.selected);
  rpcCall(cmd, { account, ...args }).catch(e => {
    sourceToggles.delete(toggle);
    const message = accountErrorText(e, account);
    if (message) setAccountError({ account, message });
    render();
  });
  render();
}

// Switch the auto-sync of a checked calendar (`cmd` set_calendar_sync, its id
// in `args`) or task list (set_task_list_sync); the pane follows the account.
function setSourceSync(cmd, account, args) {
  rpcCall(cmd, { account, ...args }).catch(e => {
    const message = accountErrorText(e, account);
    if (message) setAccountError({ account, message });
    render();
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
  render();
}

// ----------------------------------------------------------------------------
// rendering

// "Email read \u00b7 Calendar full", or "No access".
function accountAccessSummary(scope) {
  const parts = ACCOUNT_SERVICES
    .filter(({ key }) => scope?.[key] && scope[key] !== 'off')
    .map(({ key, name }) => t('access.summary', { service: name, level: ACCOUNT_LEVEL_NAMES[scope[key]] ?? scope[key] }));
  return parts.length ? parts.join(' \u00b7 ') : t('access.none');
}

export function googleCard({ id }) {
  const el = itemCard({
    onSelect: () => {
      sourceShown.selected = id;
      render();
    },
  });
  return { el, fill: account => fillGoogleCard(el, account) };
}

function fillGoogleCard(card, account) {
  fillItemCard(card, {
    kind: 'Google',
    status: ACCOUNT_STATUS_LABELS[account.status] ?? account.status,
    title: account.email ?? t('accounts.unknown_account'),
    sub: accountAccessSummary(account.scope),
    current: account.id === sourceShown.selected,
  });
}

// Off / Read / Full per service; `account` is an id or 'new'. Under a
// connected account's rows: its email's auto-sync (features/import/email.js),
// its calendars, each of which can become a source, its contacts' import, and
// its task lists, sources likewise.
function accessRows(account) {
  const el = accEl('div', 'accounts__access');
  const rows = ACCOUNT_SERVICES.map(({ key, name, product }) => {
    const row = accEl('div', 'accounts__access-row');
    const label = accEl('div', 'accounts__service');
    label.append(accEl('span', 'subtitle', name), accEl('span', 'label', product));
    const seg = accSeg(name, ACCOUNT_LEVELS.map(level => [level, ACCOUNT_LEVEL_NAMES[level]]), 'off',
      level => setAccountLevel(account, key, level));
    row.append(label, seg);
    return { key, row, seg };
  });
  let calendars = null;
  let contacts = null;
  let taskLists = null;
  const fill = () => {
    const levels = accountLevels(account);
    const granted = accounts.get(account);
    const connected = granted?.status === 'connected';
    const nodes = [];
    for (const { key, row, seg } of rows) {
      setSeg(seg, levels[key] ?? 'off', pendingConnect !== null);
      nodes.push(row);
      if (key === 'email' && connected && (granted.scope?.email ?? 'off') !== 'off') {
        nodes.push(fillEmailSync(granted, render));
      }
      if (key === 'calendar' && connected && granted.scope?.calendar !== 'off') {
        calendars ??= listedSources('calendars', account);
        calendars.fill();
        nodes.push(calendars.el);
      }
      if (key === 'contacts' && readsContacts(granted ?? {})) {
        contacts ??= contactsImport(account);
        contacts.fill();
        nodes.push(contacts.el);
      }
      if (key === 'tasks' && connected && (granted.scope?.tasks ?? 'off') !== 'off') {
        taskLists ??= listedSources('taskLists', account);
        taskLists.fill();
        nodes.push(taskLists.el);
      }
    }
    placeChildren(el, nodes);
  };
  return { el, fill };
}

// A check that has the host sync on its own: on, it says how to stop;
// off, `start`.
function fillSyncCheck(check, on, start) {
  setCheck(check, on, on ? t('accounts.stop_sync') : start);
}

function syncCheck(onClick) {
  const auto = accEl('label', 'accounts__auto');
  const check = checkButton(onClick);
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
    if (message) setAccountError({ account, message });
    render();
  });
}

// Checkboxes for the account's calendars or task lists (`kind`, of `LISTED`):
// checked ones show as sources in the sidebar. Loaded once per account (and
// again after a reconnect), once there is a Google client to ask with; a row
// is kept by its id.
function listedSources(kind, account) {
  const texts = LISTED[kind];
  const el = accEl('div', 'accounts__sub');
  const label = accEl('span', 'label', texts.shown);
  const needsClient = accEl('span', 'page-text', texts.needsClient);
  const loading = accEl('span', 'page-text', texts.loading);
  const failed = keptFailedRetry(() => requestListed(kind, account));
  const none = accEl('span', 'page-text', texts.none);
  const rows = keyedList(({ item }) => item.id, () => texts.row(account));
  const listed = items => {
    // Checked ones Google no longer lists stay, so they can be unchecked.
    const checked = accounts.get(account)?.[texts.checked] ?? [];
    const missing = checked.filter(c => !items.some(other => other.id === c.id));
    const all = [...items, ...missing];
    if (!all.length) return [none];
    return rows(all.map(item =>
      ({ item, source: checked.find(c => c.id === item.id), missing: missing.includes(item) })));
  };
  const fill = () => {
    let items = hasGoogleClient() ? accountListed[kind].get(account) : null;
    if (items === undefined) {
      requestListed(kind, account);
      items = 'loading';
    }
    if (items?.error) failed.fill(items.error);
    const shown = items === null ? [needsClient]
      : items === 'loading' ? [loading]
        : items.error ? [failed.el]
          : listed(items);
    placeChildren(el, [label, ...shown]);
  };
  return { el, fill };
}

// A row's Sync now, dim while the vault is being read (`fillSyncNow`).
function syncNowButton(onClick) {
  const now = accEl('button', 'btn', t('sidebar.menu_sync_now'));
  now.type = 'button';
  now.addEventListener('click', onClick);
  return now;
}

function fillSyncNow(now, cmd) {
  now.disabled = !canRun(cmd);
  if (now.disabled) now.title = t('vault.being_read');
  else now.removeAttribute('title');
}

// A row's check, as it will be once the host has confirmed it.
function fillPick(box, account, id, source) {
  const toggle = `${account}\n${id}`;
  box.checked = sourceToggles.get(toggle) ?? !!source;
  box.disabled = sourceToggles.has(toggle);
}

// A task list's row: its check and its name; checked, its auto-sync and Sync
// now (`syncTaskList`).
function taskListRow(account) {
  const el = accEl('div', 'accounts__calendar');
  const pick = accEl('label', 'accounts__pick');
  const box = accEl('input', 'check');
  box.type = 'checkbox';
  const name = accEl('span');
  const gone = accEl('span', 'label', t('accounts.not_on_google'));
  let shown = null; // { item, source }
  box.addEventListener('change', () => setTaskListSource(account, shown.item, box.checked));
  const now = syncNowButton(() => syncTaskList(account, shown.source.id, shown.source.name));
  const auto = syncCheck(() => setSourceSync('set_task_list_sync', account, { list: shown.source.id, enabled: !shown.source.auto_sync }));
  const fill = ({ item, source, missing }) => {
    shown = { item, source };
    fillPick(box, account, item.id, source);
    name.textContent = item.name;
    const synced = !!source && !box.disabled;
    if (synced) {
      fillSyncCheck(auto.check, !!source.auto_sync, t('accounts.sync_every'));
      fillSyncNow(now, 'task_list_sync');
    }
    placeChildren(pick, [box, name, ...(missing ? [gone] : [])]);
    placeChildren(el, [pick, ...(synced ? [auto.el, now] : [])]);
  };
  return { el, fill };
}

// A calendar's row: its check, its swatch and name and what it is; checked,
// its Work of, its auto-sync and Sync now (`syncCalendar`). Its controls act on the calendar
// it was last filled with.
function calendarRow(account) {
  const el = accEl('div', 'accounts__calendar');
  const pick = accEl('label', 'accounts__pick');
  const box = accEl('input', 'check');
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
  const auto = syncCheck(() => setSourceSync('set_calendar_sync', account, { calendar: shown.source.id, enabled: !shown.source.auto_sync }));
  const now = syncNowButton(() => syncCalendar(account, shown.source.id, shown.source.name));

  const fill = ({ item: calendar, source, missing }) => {
    shown = { calendar, source };
    fillPick(box, account, calendar.id, source);
    swatch.style.background = calendar.color ?? '';
    name.textContent = calendar.name;
    const writes = ['owner', 'writer', undefined, null].includes(calendar.access ?? source?.access);
    placeChildren(pick, [box, swatch, name, ...(calendar.primary ? [primary] : []), ...(missing ? [gone] : []),
      ...(writes ? [] : [readOnly])]);
    const synced = !!source && !box.disabled;
    const entity = synced ? calendarEntityOf(account, source.id) : null;
    if (entity) work.fill(entity);
    if (synced) {
      fillSyncCheck(auto.check, !!source.auto_sync, t('accounts.sync_every'));
      fillSyncNow(now, 'calendar_sync');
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
    if (accountError(account) === null) return [];
    error.textContent = accountError(account);
    return [error];
  };
}

export function connectPane() {
  const el = detailPane();
  const top = [
    detailHead(t('accounts.connect_google_head')),
    accEl('div', 'pane-title', t('accounts.google_account')),
    accEl('div', 'page-text', t('accounts.connect_google_text')),
  ];
  const client = googleClientPart(render);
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

export function googlePane(id) {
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
  const client = googleClientPart(render);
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
        ? accountFooter(id, op, t('accounts.disconnect_dots'), t('accounts.disconnect_again'), render)
        : accountFooter(id, op, t('accounts.remove_dots'), t('accounts.remove_again'), render);
      footer.text.textContent = connected ? t('accounts.disconnect_google_note') : t('accounts.remove_google_note');
    }
    footer.button.disabled = pendingConnect !== null;
    placeChildren(el, [head, title, facts, ...(own ? [client.el] : []), access.el, ...(edited ? [apply] : []),
      ...status, ...state(), footer.el]);
  };
  return { el, fill };
}
