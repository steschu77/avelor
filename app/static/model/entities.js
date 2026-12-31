// The vault's data as the page knows it (architecture.md#page-state): the
// Maps of the entities, projects, threads, accounts and folder watches,
// and the vault's own settings, written only from the host's events
// (model/events.js); the selectors over them
// (a thread's members in thread order, the conversations with an AI).

import { showError, store } from './state.js';
import { rpcCall } from '../core/rpc.js';
import { parseDate } from '../core/format.js';
import { t } from '../core/text.js';

export const projects = new Map(); // project_id -> project data
export const threads = new Map(); // thread_id -> thread data
export const accounts = new Map(); // account_id -> account data
export const watches = new Map(); // watch_id -> the open vault's folder watch
export const entities = new Map(); // doc_id -> document data (every non-{project, thread, account} entity)
// A merged contact's id -> the contact it was merged into (`contact.merged`,
// vault.md#contact), kept with the entity events (`keepAliases`).
export const aliases = new Map();

// The open vault's own settings (the `vault_settings` event,
// vault.md#vault-config): { chat_model, classification }. Read through
// `vaultSettings()`.
let openVaultSettings = { chat_model: null, reading: {}, analysis: { level: 'lite' }, classification: 'open' };

export function vaultSettings() {
  return openVaultSettings;
}

export function setVaultSettings(settings) {
  openVaultSettings = settings;
}

// ----------------------------------------------------------------------------
// The thread shown for `doc_id`: the first of the threads it's a member of
// (`message.threads`) that is in the vault, or undefined for an entity
// outside any thread. One it still names after a restore from the trash,
// dissolved meanwhile, is skipped (vault.md#trash).
export function threadOf(doc_id) {
  return knownThreads(entities.get(doc_id))[0];
}

// The threads `doc` is a member of that are in the vault, in the order of
// its `threads`; none for an unknown entity.
export function knownThreads(doc) {
  return (doc?.threads ?? []).filter(thread_id => threads.has(thread_id));
}

// ----------------------------------------------------------------------------
// The title `doc` has of its own, not one it is only shown with
// (vault.md#titles).
export const ownTitleOf = doc => (doc?.titled === false ? '' : doc?.title ?? '');

export function getMeta(doc_id) {
  return entities.get(doc_id);
}

// The entity a reference to `id` names (an `@id`, a `linked-to`): its own,
// else the contact it was merged into.
export function entityById(id) {
  return entities.get(id) ?? entities.get(aliases.get(id));
}

// The aliases of the entity `doc_id` as `doc`, its new data, has them; null
// while it goes. Called before `entities` takes `doc`.
export function keepAliases(doc_id, doc) {
  for (const alias of entities.get(doc_id)?.contact?.merged ?? []) {
    if (aliases.get(alias) === doc_id) aliases.delete(alias);
  }
  for (const alias of doc?.contact?.merged ?? []) aliases.set(alias, doc_id);
}

// ----------------------------------------------------------------------------
// The projects as the vault panel lists them: the starred first, otherwise
// in the order they arrived, the archived ones after the others.
export function projectsInOrder() {
  const sorted = [...projects.values()].sort((a, b) => b.starred - a.starred);
  return [...sorted.filter(p => !p.archived), ...sorted.filter(p => p.archived)];
}

// `selected_project` while the vault panel's "No project" is selected: the
// entities in no project of the vault.
export const NO_PROJECT = 'none';

// The projects of `doc` that are in the vault (a restored file may still
// name one deleted since, vault.md#trash).
export function projectsOf(doc) {
  return (doc.projects ?? []).filter(id => projects.has(id));
}

// The names of `doc`'s projects, joined, while no project is selected (the
// filter names it already): the dashboard's cards, the Timeline lens.
export function projectNames(doc, { selected_project } = store.getState()) {
  if (selected_project) return '';
  return projectsOf(doc).map(id => projects.get(id).name).filter(Boolean).join(' \u00b7 ');
}

// The project something new starts in, and the header shows: the selected
// one, null for All Projects and No project.
export function projectScope({ selected_project } = store.getState()) {
  return selected_project === NO_PROJECT ? null : selected_project;
}

// ----------------------------------------------------------------------------
// The vault panel's filter: `doc` is in `selected_project` (if one is set;
// in none for `NO_PROJECT`), came from `selected_source` (if one is set),
// holds the words (if the box filters: `word_filter`, the host's answer)
// and carries every one of `selected_labels`. The lenses show only
// matching entities; thread membership is never filtered.
export function matchesFilter(doc, {
  selected_project, selected_source, selected_labels, word_filter,
} = store.getState()) {
  if (selected_project === NO_PROJECT) {
    if (projectsOf(doc).length) return false;
  } else if (selected_project && !doc.projects?.includes(selected_project)) {
    return false;
  }
  if (selected_source && sourceKeyOf(doc) !== selected_source) return false;
  if (word_filter && !word_filter.hits.has(doc.doc_id)) return false;
  return selected_labels.every(label => doc.labels?.includes(label));
}

// A thread is in the filter while one of its members is.
export function threadMatchesFilter(thread_id, state = store.getState()) {
  return threadMembers(thread_id).some(doc => matchesFilter(doc, state));
}

// ----------------------------------------------------------------------------
// Thread order (vault.md#thread): by date, ties broken by id --
// UUIDv7, so string order is creation order. Members without a date first.
function compareMembers(a, b) {
  const ta = a.date?.getTime() ?? -Infinity;
  const tb = b.date?.getTime() ?? -Infinity;
  if (ta !== tb) return ta < tb ? -1 : 1;
  return a.doc_id < b.doc_id ? -1 : a.doc_id > b.doc_id ? 1 : 0;
}

// ----------------------------------------------------------------------------
// The members of the thread `thread_id`, in thread order.
export function threadMembers(thread_id) {
  return [...entities.values()]
    .filter(doc => doc.threads?.includes(thread_id))
    .sort(compareMembers);
}

// A thread's projects are its members' (vault.md#thread): those in the
// vault, each once, in thread order.
export function threadProjects(thread_id) {
  return [...new Set(threadMembers(thread_id).flatMap(projectsOf))];
}

// ----------------------------------------------------------------------------
// The entities and threads `ids` with the likeliest for `target` (an
// entity's, a thread's or a project's id, or none) to link to first: what
// shares a thread with it, then what shares a project with it, then the rest,
// each the nearest in time to the target's date first (to `now` without one),
// the undated last; events after all the others, the calendars bring them in
// numbers. Else as they come.
export function likelyFirst(target, ids, now = new Date()) {
  const threadsOf = id => (threads.has(id) ? [id] : knownThreads(entities.get(id)));
  const projectsAt = id => (projects.has(id) ? [id]
    : threads.has(id) ? threadProjects(id) : projectsOf(entities.get(id) ?? {}));
  const dateOf = id => {
    const date = entities.get(id)?.date ?? parseDate(threads.get(id)?.date);
    return date && !isNaN(date) ? date.getTime() : null;
  };
  const near = new Set(target ? threadsOf(target) : []);
  const mine = new Set(target ? projectsAt(target) : []);
  const at = (target ? dateOf(target) : null) ?? now.getTime();
  const key = id => {
    const date = dateOf(id);
    const tier = threadsOf(id).some(thread => near.has(thread)) ? 0
      : projectsAt(id).some(project => mine.has(project)) ? 1 : 2;
    return [entities.get(id)?.event ? 1 : 0, tier, date === null ? Infinity : Math.abs(date - at)];
  };
  const keys = new Map(ids.map(id => [id, key(id)]));
  const order = (a, b) => {
    const [x, y] = [keys.get(a), keys.get(b)];
    return x[0] - y[0] || x[1] - y[1] || (x[2] === y[2] ? 0 : x[2] < y[2] ? -1 : 1);
  };
  return [...ids].sort(order);
}

// ----------------------------------------------------------------------------
// The projects something new for `target` (an entity or thread id, or none)
// starts in: its own (a thread's, its members'), else the one selected in the
// sidebar (`projectScope`).
export function projectsFor(target) {
  const doc = target ? getMeta(target) : null;
  const own = doc ? doc.projects ?? [] : threads.has(target) ? threadProjects(target) : [];
  if (own.length) return own;
  const scope = projectScope();
  return scope ? [scope] : [];
}

// ----------------------------------------------------------------------------
// `Source` serializes as a tagged object (e.g. `{ scan: {...} }`), not a
// bare string, or as null when an entity has none.
function sourceKind(source) {
  return typeof source === 'string' ? source : Object.keys(source ?? {})[0];
}

// ----------------------------------------------------------------------------
// Who made `doc` or brought it in, a contact as the vault keeps it (its
// source's `by`), or null.
export function addedBy(doc) {
  return doc?.source?.[sourceKind(doc.source)]?.by ?? null;
}

// ----------------------------------------------------------------------------
// The source `doc` came from, as the sidebar keys it: `created` for an entity
// made in the app, but an event in a Google calendar by that calendar, before
// its first sync as after it; a statement by the statements watch of its
// account, whichever watch imported it, else like a scan by the folder watch
// it came from (`watchSourceKey`, from `import.watch` or `scan.watch`), a scan
// from none as `files`; as
// `accountSources` keys them, email and contacts by their account, events by
// their calendar entity, whose remote block names the Google calendar
// (`calendar-id`, vault.md#remote); tasks likewise by their task list's.
export function sourceKeyOf(doc) {
  const synced = doc.kind === 'event' && calendarSourceKey(entities.get(doc.event?.calendar));
  if (synced) return synced;
  const listed = doc.kind === 'task' && taskListSourceKey(entities.get(doc.task?.list));
  if (listed) return listed;
  if (sourceKind(doc.source) === 'created') return 'created';
  const own = doc.statement?.account ? accountWatch(doc.statement.account) : null;
  if (own) return watchSourceKey(own.id);
  const watch = doc.source?.scan?.watch ?? doc.source?.import?.watch;
  if (watch) return watchSourceKey(watch);
  if (sourceKind(doc.source) === 'scan') return 'files';
  const account = doc.source?.remote?.account;
  if (doc.kind === 'email' && account) return `${account}\nemail`;
  if (doc.kind === 'contact' && account) return `${account}\ncontacts`;
  return null;
}

// The key of the Google calendar a calendar entity syncs with; null for one
// that doesn't.
function calendarSourceKey(calendar) {
  const account = calendar?.source?.remote?.account;
  const id = remoteCalendarId(calendar);
  return account && id ? `${account}\ncalendar\n${id}` : null;
}

// The key of the Google task list a task list entity syncs with; null for one
// that doesn't.
function taskListSourceKey(list) {
  const account = list?.source?.remote?.account;
  const id = remoteProperty(list, 'task-list-id');
  return account && id ? `${account}\ntasks\n${id}` : null;
}

// The task list whose source is selected in the sidebar; null for none.
export function selectedTaskList() {
  const key = store.getState().selected_source;
  if (!key) return null;
  return [...entities.values()].find(doc => doc.kind === 'task-list' && taskListSourceKey(doc) === key)?.doc_id ?? null;
}

// The Google calendar a calendar entity syncs with, by its remote block's
// `calendar-id`; null for one that doesn't.
function remoteCalendarId(calendar) {
  return remoteProperty(calendar, 'calendar-id');
}

// The first value of `key` in an entity's remote block; null without one.
export function remoteProperty(doc, key) {
  return doc?.source?.remote?.remote?.find(property => property?.[key])?.[key] ?? null;
}

// The vault's calendar entity of the account's Google calendar
// `calendarId`, made with its check in the account (or by its sync); null
// while there is none.
export function calendarEntityOf(account, calendarId) {
  for (const doc of entities.values()) {
    if (doc.kind === 'calendar' && doc.source?.remote?.account === account && remoteCalendarId(doc) === calendarId) {
      return doc;
    }
  }
  return null;
}

// The key of a watch's source in the sidebar (`selected_source`).
export function watchSourceKey(id) {
  return `watch:${id}`;
}

// The statements watch of the bank account `id`, if it has one; no other
// watch imports into it.
export function accountWatch(id) {
  return [...watches.values()].find(watch => watch.type === 'statements' && watch.account === id) ?? null;
}

// ----------------------------------------------------------------------------
// Whether `doc` is a conversation with an AI: one from the `ai` source.
export function isAiConversation(doc) {
  return doc?.kind === 'conversation' && sourceKind(doc.source) === 'ai';
}

// Whether `doc` is such a conversation about a project or nothing in
// particular: the Assistant lens shows it, not the panel.
export function isLensConversation(doc) {
  return isAiConversation(doc) && (!doc.linked_to || projects.has(doc.linked_to));
}

// The conversations linked to `item` (null: linked to nothing), newest first.
export function assistantConversations(item) {
  const conversations = [];
  for (const doc of entities.values()) {
    if (isAiConversation(doc) && (doc.linked_to ?? null) === item) conversations.push(doc);
  }
  return conversations.sort((a, b) => (b.date ?? 0) - (a.date ?? 0) || (a.doc_id < b.doc_id ? 1 : -1));
}

// ----------------------------------------------------------------------------
// A contact as the vault keeps it (a guest, an assignee): a contact of the
// vault (`@id`) as its id and title, "Name <email>" as the name and the
// email, else as written.
export function parseContact(ref) {
  const id = /^@(.+)$/.exec(ref)?.[1];
  const doc = id && entityById(id);
  if (doc) return { id: doc.doc_id, name: doc.title || t('untitled') };
  const named = /^(.+?)\s*<([^<>]+)>$/.exec(ref);
  return named ? { name: named[1], email: named[2] } : { name: ref };
}

// The user as a contact of the open vault, its id, or null.
export function me() {
  const doc = store.getState().me.map(entityById).find(doc => doc?.kind === 'contact');
  return doc?.doc_id ?? null;
}

// Who the user is in the open vault set to the contact `contact` (null:
// no one), as `set_me` answers it; a refusal is shown.
export function setMe(contact) {
  rpcCall('set_me', { contact }).then(me => store.setState({ me })).catch(e => showError(e.message));
}

// Who the user is: a new contact named `title`, of the household (the
// Settings page's New contact, the Getting started card).
export function makeMe(title) {
  rpcCall('create_entity', { title, roles: { contact: { type: 'person', circle: 'household' } } })
    .then(({ id }) => setMe(id))
    .catch(e => showError(e.message));
}

// ----------------------------------------------------------------------------
// An entity as the page keeps it, from its `entity` event's `meta`
// (api.md#events): its date a Date, and whether it is a day only (all day);
// an event's end (all day: the day after the last); a task's due date and
// when it was marked done.
export function entityOf(meta) {
  const date = parseDate(meta.date);
  return {
    ...meta,
    doc_id: meta.id,
    date,
    end: parseDate(meta.event?.end),
    due: parseDate(meta.task?.due),
    done: parseDate(meta.task?.done),
    all_day: date && meta.date.length === 10,
  };
}
