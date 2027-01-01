// Back and forward (ui.md#back-and-forward): the places shown since the vault
// opened, and which of them is shown now. A place is a lens, a topic's page in
// it, or a Workspace page over it (with the source or provider it shows), with
// the panel's selection; every change of the store to another place is a step, whatever
// made it. The page's side of it, the buttons and the keys, is
// features/history.js.

import { accounts, entities, entityById, isOwnChat, pageTopic, threadOf, threads, topics, watches } from './entities.js';
import { setSelection } from './selection.js';
import { store } from './state.js';

// The Workspace pages that are places; the others are tasks (an import, a
// merge), over the place they were opened from.
const PAGES = new Set(['sources', 'models', 'vault', 'trash', 'settings', 'about']);

// What those with a list show, by its key in the store. A new one's pane
// ('new:<kind>') is no place either.
const SHOWN = { sources: 'shown_source', models: 'shown_provider' };
const newShown = state => state.vault_expanded && !!state[SHOWN[state.vault_op]]?.startsWith('new:');

const MOST = 100;
const MOST_SHOWN = 20;

let places = []; // oldest first
let at = -1; // the index of the one shown
let shownIds = []; // the entities and threads shown, each once, the last one first
let moving = false; // what is shown next is where `go` went, no step of its own

const taskShown = ({ vault_op, vault_expanded }) => vault_expanded && !PAGES.has(vault_op);

function placeOf(state) {
  const { selected_lens, vault_op, vault_expanded, selected_day } = state;
  return {
    selected_lens,
    page: vault_expanded ? vault_op : null,
    shown: vault_expanded ? state[SHOWN[vault_op]] ?? null : null,
    selected_entity: state.selected_entity,
    selected_thread: state.selected_thread,
    selected_transaction: state.selected_transaction,
    selected_leg: state.selected_leg,
    selected_chat: state.selected_chat,
    selected_day: selected_lens === 'calendar' ? selected_day : null,
    shown_topic: pageTopic(state),
  };
}

// `place` as the vault has it now, or null if what it shows is gone: a merged
// contact is the one kept, and an entity that left the thread shown, or
// joined its first one, is in the thread it would be selected in.
function placeNow(place) {
  const { selected_entity: id, selected_thread: thread, selected_transaction, selected_chat, shown } = place;
  if (shown && !accounts.has(shown) && !watches.has(shown)) return null;
  if (selected_chat && !topics.has(selected_chat)) return null;
  if (place.shown_topic && !topics.has(place.shown_topic)) return null;
  if (!id) return !thread || threads.has(thread) ? place : null;
  const doc = entityById(id);
  if (!doc) return null;
  const inThread = threads.has(thread) && doc.threads?.includes(thread);
  return {
    ...place,
    selected_entity: doc.doc_id,
    selected_thread: selected_transaction ? null : inThread ? thread : threadOf(doc.doc_id) ?? null,
    selected_leg: place.selected_leg?.filter(part => entities.has(part)) ?? null,
  };
}

// Whether `place` is the conversation begun in the new one `before`: it takes
// its step, so Back doesn't lead to the empty chat.
const begunIn = (before, place) => before.selected_chat !== null && isOwnChat(entities.get(place.selected_entity));

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// ----------------------------------------------------------------------------
// The index of the next place `step` (-1 back, 1 forward) leads to: past
// those that are gone and those that show what is shown already. From a new
// one's pane, back is the place it was opened from.
function target(step) {
  const state = store.getState();
  if (state.vault_state !== 'open' || taskShown(state)) return -1;
  const shown = placeNow(placeOf(state));
  for (let i = step < 0 && newShown(state) ? at : at + step; i >= 0 && i < places.length; i += step) {
    const place = placeNow(places[i]);
    if (place && !same(place, shown)) return i;
  }
  return -1;
}

export const canGo = step => target(step) >= 0;

// Show the place `step` leads to: its lens and its selection at once, nothing
// else of the store (the filter, the panel's size). Returns its Workspace
// page or null, for the caller to open or close; undefined if there is none.
export function go(step) {
  const i = target(step);
  if (i < 0) return undefined;
  const { page, shown, selected_lens, selected_day, shown_topic, ...selection } = placeNow(places[i]);
  at = i;
  moving = true;
  setSelection({ ...selection, selected_new: null, ...(selected_day && { selected_day }) },
    { selected_lens, ...(selected_lens === 'topics' && { shown_topic }), ...(SHOWN[page] && { [SHOWN[page]]: shown }) });
  recordSoon();
  return page;
}

// The entities and threads shown before the one selected now, the last one
// first, by their ids. Not read from the places: going back, then elsewhere,
// drops those ahead, one just seen among them.
export function shownBefore() {
  const { selected_entity, selected_thread } = store.getState();
  const now = selected_entity ?? selected_thread;
  const ids = shownIds.map(id => (threads.has(id) ? id : entityById(id)?.doc_id));
  return [...new Set(ids)].filter(id => id && id !== now);
}

// ----------------------------------------------------------------------------
// A change of several parts, a lens and an entity, is one step: what is shown
// is looked at once the task that changed it is done.
let due = false;
function recordSoon() {
  if (due) return;
  due = true;
  queueMicrotask(() => {
    due = false;
    record();
  });
}

function record() {
  const state = store.getState();
  if (state.vault_state !== 'open') {
    places = [];
    shownIds = [];
    at = -1;
    moving = false;
  } else if (taskShown(state)) {
    return;
  } else if (newShown(state)) {
    moving = false;
  } else {
    const place = placeOf(state);
    const id = place.selected_entity ?? place.selected_thread;
    if (id) shownIds = [id, ...shownIds.filter(other => other !== id)].slice(0, MOST_SHOWN);
    const before = places[at] && placeNow(places[at]);
    if (moving || (places[at] && !before) || (before && begunIn(before, place))) {
      places[at] = place; // what was shown is gone: this is in its place
    } else if (!before || !same(before, placeNow(place))) {
      places = [...places.slice(0, at + 1), place].slice(-MOST);
      at = places.length - 1;
    }
    moving = false;
  }
  store.setState({ places_rev: store.getState().places_rev + 1 });
}

store.subscribe([
  state => state.vault_state, state => state.vault_op, state => state.vault_expanded, state => state.selected_lens,
  state => state.selected_entity, state => state.selected_thread, state => state.selected_transaction,
  state => state.selected_leg, state => state.selected_day, state => state.selected_chat, state => state.shown_source,
  state => state.shown_provider, pageTopic,
], recordSoon);
