// What is selected (panel.md#panel-state): which view the panel shows for it,
// and the selection published once a structural edit ended, minus what no
// longer exists (`commitExistingSelection`). The page's side of it, which
// opens the panel and picks the lens, is features/selection.js.

import { transactionOf } from './bank.js';
import { entities, threads } from './entities.js';
import { store } from './state.js';

// ----------------------------------------------------------------------------
// Which panel shows what, from the store alone: panel.md#panel-state.
export function panelMode({ selected_new, selected_lens, selected_entity, selected_thread, selected_transaction, selected_leg }) {
  if (selected_new && entities.has(selected_new)) {
    return 'new';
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
// The one exit of every thread-membership change: publishes the new
// selection and bumps `threads_rev`, so `renderPanel` rebuilds the cards
// even when neither selection changed (e.g. a member was added), and the
// table shows the threads as they are now (app.js).
function commitThreadChange({ selected_entity, selected_thread }) {
  const state = store.getState();
  // a thread shown now, in place of a new entity's card
  const opened = selected_thread && selected_thread !== state.selected_thread;
  store.setState({ selected_entity, selected_thread, threads_rev: state.threads_rev + 1, ...(opened && { selected_new: null }) });
}

// ----------------------------------------------------------------------------
// Publish `selection`, minus anything that no longer exists.
export function commitExistingSelection({ selected_entity, selected_thread }) {
  commitThreadChange({
    selected_entity: entities.has(selected_entity) ? selected_entity : null,
    selected_thread: threads.has(selected_thread) ? selected_thread : null,
  });
}
