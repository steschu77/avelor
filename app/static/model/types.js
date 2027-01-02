// The types of entries the filter offers (ui.md#filter-bar), each by an id: one
// of ten by an entity's kind (`email`), a document's or a mail's own type
// (`type:bill`), a task's state (`task:open`).

import { timeNow } from '../core/clock.js';
import { compareText, dayStart } from '../core/format.js';
import { t } from '../core/text.js';
import { entities } from './entities.js';

export const TYPES = new Map([
  ['documents', t('types.documents')], ['email', t('types.email')], ['notes', t('types.notes')], ['conversations', t('types.conversations')],
  ['bank', t('types.bank')], ['lists', t('types.lists')], ['records', t('types.records')], ['contacts', t('types.contacts')],
  ['tasks', t('types.tasks')], ['events', t('types.events')],
]);
const KIND_TYPES = {
  message: 'documents', email: 'email', conversation: 'conversations', 'bank-account': 'bank',
  statement: 'bank', 'recurring-payment': 'bank', list: 'lists', record: 'records', contact: 'contacts', task: 'tasks',
  'task-list': 'tasks', event: 'events', calendar: 'events',
};

// `open` and `overdue` beside a task's statuses.
export const TASK_STATES = new Map([
  ['task:open', t('types.task_open')], ['task:overdue', t('types.task_overdue')], ['task:todo', t('types.task_todo')],
  ['task:in-progress', t('types.task_in_progress')], ['task:waiting', t('types.task_waiting')], ['task:done', t('types.task_done')],
]);

// The one of the ten `doc` is: a document's notes (the type `note`) apart.
export function typeOf(doc) {
  if (doc.kind === 'document') return doc.type === 'note' ? 'notes' : 'documents';
  return KIND_TYPES[doc.kind] ?? 'documents';
}

// Whether `doc` is given a type of its own.
export const takesType = doc => doc?.kind === 'document' || doc?.kind === 'email';

// Whether the task `doc` is overdue: open, and due on a day before today (a
// task due today isn't, whatever its time).
export function isOverdue(doc, today = dayStart(timeNow())) {
  return doc.task?.status !== 'done' && doc.due < today;
}

// Every id that holds for `doc`.
export function typesOf(doc) {
  const own = typeOf(doc);
  const ids = [own];
  if (takesType(doc) && doc.type && own !== 'notes') ids.push(`type:${doc.type.toLowerCase()}`);
  if (doc.kind === 'task') {
    const status = doc.task?.status ?? 'todo';
    ids.push(`task:${status}`);
    if (status !== 'done') ids.push('task:open');
    if (isOverdue(doc)) ids.push('task:overdue');
  }
  return ids;
}

// The documents' and mails' own types the vault uses, by name.
export function ownTypes() {
  const used = new Set();
  for (const doc of entities.values()) if (takesType(doc)) for (const id of typesOf(doc)) if (id.startsWith('type:')) used.add(id);
  return [...used].sort(compareText);
}

// The name of the type `id`; a document's own is a word its user gave it.
export function typeName(id) {
  const own = /^type:(.)(.*)$/su.exec(id);
  return own ? own[1].toLocaleUpperCase() + own[2] : TYPES.get(id) ?? TASK_STATES.get(id);
}
