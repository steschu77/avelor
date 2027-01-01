// What is selected (panel.md#panel-state): the one writer of its keys in the
// store (`setSelection`), which view the panel shows for it, and the
// selection published once a structural edit ended, minus what no longer
// exists (`commitExistingSelection`). The page's side of it, which opens the
// panel and picks the lens, is features/selection.js.

import { transactionOf } from './bank.js';
import { entities, isLensChat, isOwnChat, threadOf, threads } from './entities.js';
import { store } from './state.js';

// The store's keys of the selection.
export const SELECTION = [
  'selected_entity', 'selected_thread', 'selected_transaction', 'selected_leg', 'selected_day', 'selected_new',
  'selected_chat',
];

// ----------------------------------------------------------------------------
// The selection once `patch` is selected in `state`: each key of the patch as
// it is given. One that names an entity or a thread selects something else, so
// the keys it leaves out follow:
// - the thread shown stays if the entity is in it (an entity may be in
//   several), else it is the entity's first one, or none;
// - no transaction;
// - the leg stays for one of its parts, unless a thread or a transaction is
//   asked for;
// - a new entity's card is left for anything but its entity;
// - a new conversation is left.
// The day stays unless it is named.
function selectionAfter(state, patch) {
  const next = Object.fromEntries(SELECTION.map(key => [key, state[key]]));
  if (!('selected_entity' in patch || 'selected_thread' in patch)) return { ...next, ...patch };
  const { selected_entity } = { ...next, ...patch };
  const inShown = entities.get(selected_entity)?.threads?.includes(next.selected_thread);
  const keepsLeg = !patch.selected_thread && !patch.selected_transaction && next.selected_leg?.includes(selected_entity);
  if (!inShown) next.selected_thread = threadOf(selected_entity) ?? null;
  next.selected_transaction = null;
  next.selected_chat = null;
  if (!keepsLeg) next.selected_leg = null;
  if (next.selected_new !== selected_entity) next.selected_new = null;
  return { ...next, ...patch };
}

// Select `patch` (`selectionAfter`), with `also`, what else of the store
// changes with it (the lens, the panel's size): one change, so nothing is
// rendered in between.
export function setSelection(patch, also = {}) {
  const state = store.getState();
  const selected_rev = state.selected_rev + (patch.selected_entity ? 1 : 0);
  store.setState({ ...selectionAfter(state, patch), selected_rev, ...also });
}

// ----------------------------------------------------------------------------
// Which panel shows what, from the store alone: panel.md#panel-state.
export function panelMode({
  selected_new, selected_lens, selected_entity, selected_thread, selected_transaction, selected_leg, selected_chat,
}) {
  if (selected_new && entities.has(selected_new)) {
    return 'new';
  }
  const conversation = entities.get(selected_entity);
  // the Assistant lens shows its own, and the panel the card of one
  const inLens = selected_lens === 'assistant' && (selected_chat === '' || isLensChat(conversation));
  if (!inLens && (selected_chat !== null || isOwnChat(conversation))) {
    return 'chat';
  }
  if (selected_lens === 'calendar') {
    return 'day';
  }
  if (selected_transaction && transactionOf(entities.get(selected_entity), selected_transaction)) {
    return 'transaction';
  }
  if (selected_leg?.includes(selected_entity) && entities.has(selected_entity)) {
    return 'leg';
  }
  if (selected_thread && threads.has(selected_thread)
    && (!selected_entity || entities.get(selected_entity)?.threads?.includes(selected_thread))) {
    return 'thread';
  }
  if (selected_entity && entities.has(selected_entity)) {
    return 'document';
  }
  return 'none';
}

// Whether the panel shows a chat: a selector for what has to follow a
// conversation linked to an entity, which only that entity's event tells of.
export const chatShown = state => panelMode(state) === 'chat';

// The mode of what is selected: a new entity's card made beside an entry
// covers it without replacing it, so the context column and the assistant
// stay about it.
export function coveredMode(state) {
  const { selected_new, selected_entity } = state;
  if (selected_new && selected_new === selected_entity) return entities.has(selected_new) ? 'document' : 'none';
  return panelMode({ ...state, selected_new: null });
}

// ----------------------------------------------------------------------------
// The entities the panel's day view lists, as the panel last rendered the
// day (`setDayListed`, features/panel/panel.js).
let dayListed = [];

export function setDayListed(ids) {
  dayListed = ids;
}

// Whether the day view lists `doc_id` (as a card or a task's row): what
// the calendar's panel can select in place (`selectDocument`) and the
// context column's tabs are about (features/context.js).
export function dayShows(doc_id) {
  return dayListed.includes(doc_id);
}

// ----------------------------------------------------------------------------
// Whether the panel shows something of the entity `id`, which may have just
// come or gone: itself, or a member of the thread or the day shown.
export function panelShows(id) {
  const { selected_entity, selected_thread, selected_leg, selected_lens } = store.getState();
  const meta = entities.get(id);
  return id === selected_entity || id === selected_thread || !!selected_leg?.includes(id)
    || selected_lens === 'calendar'
    || (!!selected_thread && (!meta || !!meta.threads?.includes(selected_thread)));
}

// ----------------------------------------------------------------------------
// The one exit of every thread-membership change: publishes the new
// selection and bumps `cards_rev`, so `renderPanel` rebuilds the cards
// even when neither selection changed (e.g. a member was added), and the
// table shows the threads as they are now (app.js).
// The same entity and thread leave the rest as it is; a new entity's card is
// left only for a thread shown now, as the edit may be of what it covers.
function commitThreadChange({ selected_entity, selected_thread }) {
  const state = store.getState();
  const { selected_new } = state;
  const opened = selected_thread && selected_thread !== state.selected_thread;
  const changed = selected_entity !== state.selected_entity || selected_thread !== state.selected_thread;
  const patch = changed ? { selected_entity, selected_thread, selected_new: opened ? null : selected_new } : {};
  setSelection(patch, { cards_rev: state.cards_rev + 1 });
}

// ----------------------------------------------------------------------------
// Publish `selection`, minus anything that no longer exists.
export function commitExistingSelection({ selected_entity, selected_thread }) {
  commitThreadChange({
    selected_entity: entities.has(selected_entity) ? selected_entity : null,
    selected_thread: threads.has(selected_thread) ? selected_thread : null,
  });
}
