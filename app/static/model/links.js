// The links between the vault's entities (vault.md#metadata): an entity's one
// `linked-to`, and the other side, derived; and a task's subtasks
// (vault.md#task), the other side of their `subtask-of`.

import { entities, entityById, projects, threads } from './entities.js';
import { store } from './state.js';

const NONE = { from: [], items: [], subtasks: [] };

let index = new Map(); // the id linked to -> { from, items, subtasks }
let indexRev = null; // the `entities_rev` it was made for

// The links of `id`: `to`, the one it links to (null if none, or not in the
// vault); `from`, the ids of the entities and threads that link to it,
// newest first; `items`, the transactions that do, as `{ doc_id, transaction,
// title }`: their statement, the transaction's id and title; `subtasks`, the
// ids of its subtasks. The lists are the index's own, not to be changed.
export function linksOf(id) {
  const { entities_rev } = store.getState();
  if (indexRev !== entities_rev) {
    index = linkIndex();
    indexRev = entities_rev;
  }
  const to = (entities.get(id) ?? threads.get(id))?.linked_to;
  const known = to && (entityById(to) || threads.has(to) || projects.has(to));
  return { to: known ? named(to) : null, ...index.get(id) ?? NONE };
}

// The attachments of `id`: the documents linked to it that stand for a file
// (`document.original`, vault.md#document; an email's attachments).
export function attachmentsOf(id) {
  return linksOf(id).from.map(from => entities.get(from)).filter(doc => doc?.document?.original);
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
    if (!links.has(id)) links.set(id, { from: [], items: [], subtasks: [] });
    return links.get(id);
  };
  for (const held of [entities, threads]) {
    for (const doc of held.values()) {
      if (doc.linked_to) at(doc.linked_to).from.push(doc.id);
      if (doc.task?.['subtask-of']) at(doc.task['subtask-of']).subtasks.push(doc.id);
      for (const item of doc.statement?.transactions ?? []) {
        if (item['linked-to']) at(item['linked-to']).items.push({ doc_id: doc.id, transaction: item.id ?? null, title: item.title ?? '' });
      }
    }
  }
  const time = id => entities.get(id)?.date?.getTime() ?? 0;
  for (const { from } of links.values()) from.sort((a, b) => time(b) - time(a));
  return links;
}
