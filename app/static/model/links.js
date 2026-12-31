// The links between the vault's entities (vault.md#metadata): an entity's
// `linked-to`, and the other side, derived; a task's subtasks
// (vault.md#task), the other side of their `subtask-of`; and an email's
// attachments (vault.md#document), the other side of their `attached-to`.

import { entities, entityById, threads, topics } from './entities.js';
import { store } from './state.js';

const NONE = { from: [], items: [], subtasks: [], attachments: [] };

// The ids an item of a block is linked to, a transaction or an ID document:
// its `linked-to` is one id or a list (vault.md#metadata).
export const linkedIds = item => [].concat(item['linked-to'] ?? []).map(String);

let index = new Map(); // the id linked to -> { from, items, subtasks, attachments }
let indexRev = null; // the `entities_rev` it was made for

// The links of `id`: `to`, the ids of those it links to, in its file's order,
// but for any not in the vault; `from`, the ids of the entities and threads that link to it,
// newest first; `items`, the transactions that do, as `{ doc_id, transaction,
// title }`: their statement, the transaction's id and title; `subtasks`, the
// ids of its subtasks; `attachments`, those of its attachments, newest
// first. The lists are the index's own, not to be changed.
export function linksOf(id) {
  const { entities_rev } = store.getState();
  if (indexRev !== entities_rev) {
    index = linkIndex();
    indexRev = entities_rev;
  }
  const to = heldLinks(id).filter(to => entityById(to) || threads.has(to) || topics.has(to));
  return { to: [...new Set(to.map(named))], ...index.get(id) ?? NONE };
}

// The ids `id` links to as its file holds them.
const heldLinks = id => (entities.get(id) ?? threads.get(id) ?? topics.get(id))?.linked_to ?? [];

// The link of `id` to `to` as its file holds it: another id than `to` if it
// names a contact merged into `to`.
export function heldLink(id, to) {
  return heldLinks(id).find(held => named(held) === to) ?? to;
}

// The attachments of the email `id`, the documents.
export function attachmentsOf(id) {
  return linksOf(id).attachments.map(doc => entities.get(doc));
}

// A link to a merged contact is one to the contact it was merged into.
const named = id => entityById(id)?.doc_id ?? id;

// The task the task `doc` is a subtask of; null if of none, or of one not in
// the vault.
export function parentTask(doc) {
  const parent = entities.get(doc?.task?.['subtask-of']);
  return parent?.task ? parent : null;
}

// Whether `doc` can have subtasks: a task that is none itself.
export function takesSubtasks(doc) {
  return Boolean(doc?.task) && !doc.task['subtask-of'];
}

function linkIndex() {
  const links = new Map();
  const at = to => {
    const id = named(to);
    if (!links.has(id)) links.set(id, { from: [], items: [], subtasks: [], attachments: [] });
    return links.get(id);
  };
  for (const held of [entities, threads]) {
    for (const doc of held.values()) {
      for (const links of new Set((doc.linked_to ?? []).map(at))) links.from.push(doc.id);
      if (doc.task?.['subtask-of']) at(doc.task['subtask-of']).subtasks.push(doc.id);
      if (doc.document?.['attached-to']) at(doc.document['attached-to']).attachments.push(doc.id);
      for (const item of doc.statement?.transactions ?? []) {
        for (const to of linkedIds(item)) {
          at(to).items.push({ doc_id: doc.id, transaction: item.id ?? null, title: item.title ?? '' });
        }
      }
    }
  }
  const time = id => entities.get(id)?.date?.getTime() ?? 0;
  for (const { from, attachments } of links.values()) {
    for (const ids of [from, attachments]) ids.sort((a, b) => time(b) - time(a));
  }
  return links;
}
