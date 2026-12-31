// The sources (ui.md#vault-panel): what was made in the app, each enabled
// folder watch's, each connected account's. A job's result shows their
// entries (`sources.show`), "+ Source" sets up another (`addSourceItems`). An
// account's without a row filters no more.

import { registerAction, runAction } from '../core/actions.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { showError, store } from '../model/state.js';
import { accounts, watchSourceKey, watches } from '../model/entities.js';
import { KIND_ICONS } from '../ui/icons.js';
import { finishNewCard } from './panel/panel.js';
import { selectFilter } from './selection.js';
import { watchName, watchType } from './workspace/folders.js';

// The sources as the vault panel lists them: what was made in the app; the
// files imported without a watch (features/import/files.js); each
// enabled folder watch's, under its name (a statements watch's is its bank
// account's), what it imported; each connected account's.
export function vaultSources() {
  return [
    { key: 'created', name: t('sidebar.created_here'), icon: '#i-home' },
    { key: 'files', name: t('sidebar.files'), icon: KIND_ICONS.document.icon },
    ...[...watches.values()].filter(watch => watch.enabled).map(watch => {
      const { icon, also } = watchType(watch.type);
      return { key: watchSourceKey(watch.id), name: watchName(watch), icon, also, watch };
    }),
    ...[...accounts.values()].flatMap(accountSources),
  ];
}

// Whether Import contacts reads `account` (accounts.md#contacts): a
// connected Google account with contacts access.
export function readsContacts(account) {
  return account.kind === 'google' && account.status === 'connected' && (account.scope?.contacts ?? 'off') !== 'off';
}

// Sources: what a connected account feeds into the vault. Email and contacts
// follow the granted access; calendars are the ones checked on its pane
// (`account.calendars`), task lists likewise (`account.task_lists`).
// `autoSync`: the host syncs it on its own.
export function accountSources(account) {
  if (account.kind !== 'google' || account.status !== 'connected') return [];
  const { id, scope = {}, email = t('sidebar.email') } = account;
  const sources = [];
  if (scope.email && scope.email !== 'off') {
    sources.push({
      key: `${id}\nemail`, kind: 'email', account: id, name: email, icon: KIND_ICONS.email.icon,
      also: t('sidebar.fetch_also'),
      autoSync: !!account.fetch_email?.auto_sync?.enabled,
    });
  }
  if (readsContacts(account)) {
    sources.push({
      key: `${id}\ncontacts`, kind: 'contacts', account: id, name: account.email ?? t('accounts.google_account'),
      icon: KIND_ICONS.contact.icon, also: t('contacts_import.also'),
      autoSync: !!account.contacts_auto_sync,
    });
  }
  if (scope.calendar && scope.calendar !== 'off') {
    for (const calendar of account.calendars ?? []) {
      sources.push({
        key: `${id}\ncalendar\n${calendar.id}`, kind: 'calendar', account: id,
        calendar: calendar.id, name: calendar.name, icon: KIND_ICONS.calendar.icon,
        also: t('sidebar.sync_also'),
        autoSync: !!calendar.auto_sync,
      });
    }
  }
  if (scope.tasks && scope.tasks !== 'off') {
    for (const list of account.task_lists ?? []) {
      sources.push({
        key: `${id}\ntasks\n${list.id}`, kind: 'tasks', account: id,
        list: list.id, name: list.name, icon: KIND_ICONS['task-list'].icon,
        also: t('sidebar.sync_tasks_also'),
        autoSync: !!list.auto_sync,
      });
    }
  }
  return sources;
}

// What "+ Source" offers, and the Getting started card's Add source...
// (features/dashboard/setup.js): each opens Sources at a new one's pane:
// Google's sign-in, a watch of images or PDFs, a bank account. Nothing is
// made until it is finished there; an entry's source stays the one it came in
// by.
export function addSourceItems() {
  return [
    { label: t('source.add.email'), icon: KIND_ICONS.email.icon, run: () => runAction('sources.add', 'google') },
    { label: t('source.add.scans'), icon: watchType('images').icon, run: () => runAction('sources.add', 'images') },
    { label: t('source.add.pdfs'), icon: watchType('pdf').icon, run: () => runAction('sources.add', 'pdf') },
    { label: t('source.add.statements'), icon: watchType('statements').icon, run: () => runAction('bank.add_account') },
  ];
}

// Sync the account `account`'s calendar `calendar` (Google's id), named
// `name`, now, from its source's menu or its row on the account's pane: a
// job, whose result the status bar tells; a refused one is said there too. A new
// entity whose card is open is finished first (`finishNewCard`).
export function syncCalendar(account, calendar, name) {
  syncNow('calendar_sync', { account, calendar }, name);
}

// The same for the account's task list `list` (Google's id).
export function syncTaskList(account, list, name) {
  syncNow('task_list_sync', { account, list }, name);
}

function syncNow(cmd, args, name) {
  finishNewCard(() => rpcCall(cmd, args)).catch(e => {
    if (e.code !== 'cancelled') showError(t('sidebar.sync_failed', { name, error: e.message }));
  });
}

// The entries of the source `key` (a job's result, through the `sources.show`
// action): the vault panel filtered to it, in the lens they live in -- a bank
// account's in Bank, a calendar's in the Calendar, a task list's on the
// Dashboard (its Tasks card), an account's contacts in People, any other's in
// Documents.
function showSource(key) {
  selectFilter({ selected_source: key, selected_lens: lensOf(key) });
}
registerAction({ id: 'sources.show', run: showSource });

export function lensOf(key) {
  const watch = watches.get(key.replace(/^watch:/, ''));
  if (watch?.type === 'statements') return 'bank';
  if (key.includes('\ncalendar\n')) return 'calendar';
  if (key.includes('\ntasks\n')) return 'dashboard';
  return key.endsWith('\ncontacts') ? 'people' : 'documents';
}
// An account's source that has no row any more -- the account removed or
// disconnected, its access or the calendar off -- is no filter either, as a
// watch's isn't (model/events.js); its key holds a newline.
store.subscribe(state => state.accounts_rev, () => {
  const { selected_source } = store.getState();
  if (!selected_source?.includes('\n')) return;
  if (!vaultSources().some(source => source.key === selected_source)) store.setState({ selected_source: null });
});
