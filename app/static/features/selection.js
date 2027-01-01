// The selection (panel.md#selection): what the panel shows -- an entity, a
// thread, a transaction of a statement, a trip's leg, the calendar's day -- and
// the filter, all in the store; every feature selects
// through it.

import { setAria } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { isLink } from '../editor/links.js';
import { notKey, savePrefs, showError, store } from '../model/state.js';
import { entities, isOwnChat, threads, topics } from '../model/entities.js';
import { transactionById } from '../model/bank.js';
import { calendarDayOf } from '../model/calendar.js';
import { dayShows, setSelection } from '../model/selection.js';
import { closeVaultArea } from '../ui/page.js';

// Merge `patch` into the filter, and `also` into the store with it (the lens):
// a filter row's click closes the open vault page, even if the filter stays
// the same (features/sidebar.js). What it picks is no longer left out.
export function selectFilter(patch, also = {}) {
  closeVaultArea();
  const { filter } = store.getState();
  const next = { ...filter, ...patch };
  for (const key of Object.keys(patch)) {
    const left = next[notKey(key)];
    if (left?.some(id => next[key].includes(id))) next[notKey(key)] = left.filter(id => !next[key].includes(id));
  }
  const changed = Object.entries(next).some(([key, value]) => filter[key] !== value);
  store.setState({ ...also, ...(changed && { filter: next }) });
}

// The topics, or sources, `picked` after a click on `id`'s row or tile: that
// one alone, or none if it was.
export function onlyOrNone(picked, id) {
  return picked.length === 1 && picked[0] === id ? [] : [id];
}

// Selects an entity, in the thread `thread_id` if it is one of its members
// (its row under that thread in the Documents lens). Otherwise the shown
// thread is kept if the entity is one of its members (an entity may be in
// several threads; clicking a card must not jump to another one), or it
// becomes the entity's first thread, or none -- renderPanel then shows it
// standalone. The calendar's panel shows a day: an entity it lists is
// focused there, an event of the calendar selects its (first) day and an
// open task its due day, and anything else is shown in the Documents lens.
// An AI conversation about a topic or nothing opens in the panel, the lens
// staying (features/panel/chat-view.js); one about nothing, in the Assistant
// lens, there.
export function selectDocument(doc_id, thread_id = null) {
  const { selected_lens, selected_new } = store.getState();
  const doc = entities.get(doc_id);
  const also = {};
  if (selected_lens === 'calendar' && selected_new !== doc_id && !dayShows(doc_id) && !isOwnChat(doc)) {
    const day = calendarDayOf(doc);
    if (day) return selectDay(day, doc_id);
    also.selected_lens = 'documents';
  }
  openPanel();
  const named = thread_id && entities.get(doc_id)?.threads?.includes(thread_id);
  setSelection({ selected_entity: doc_id, ...(named && { selected_thread: thread_id }) }, also);
}

// Selects the transaction `transaction` of the statement `statement`: the panel
// shows its card (features/panel/transaction.js). A transaction is an item of its
// statement's file, not an entity (vault.md#statement).
export function selectTransaction(statement, transaction) {
  openPanel();
  setSelection({ selected_entity: statement, selected_thread: null, selected_transaction: transaction });
}

// Selects a trip's leg, the events `ids` that are its parts
// (features/route.js): the panel shows their cards as the calendar's does
// a day's, the first one focused. The calendar's panel shows the first
// one's day instead.
export function selectLeg(ids) {
  if (store.getState().selected_lens === 'calendar') return selectDocument(ids[0]);
  openPanel();
  setSelection({ selected_entity: ids[0], selected_leg: ids });
}

// Selects the day `selected_day` in the calendar; with `doc_id` also that
// entity, whose card in the day's stack is focused (a chip's click, which
// scrolls to it, features/lenses/calendar.js). A chat in the panel gives way
// to the day.
export function selectDay(selected_day, doc_id = null) {
  openPanel();
  const chat = isOwnChat(entities.get(store.getState().selected_entity));
  setSelection({
    selected_day,
    ...(doc_id ? { selected_entity: doc_id } : { selected_new: null, selected_chat: null }),
    ...(!doc_id && chat && { selected_entity: null, selected_thread: null }),
  });
}

// Mark what shows the selected entity in `containerEl` -- its elements with
// that `data-id`, every occurrence of a recurring event; one that also has a
// `data-transaction` (a transaction of a statement) only while that
// transaction is selected -- as `aria-selected`: now, whenever the selection
// changes, and through the function returned, which a render calls once it
// has drawn (the dashboard, the calendar's grid).
export function markSelection(containerEl) {
  const mark = () => {
    const { selected_entity, selected_transaction } = store.getState();
    for (const el of containerEl.querySelectorAll('[data-id]')) {
      const { id, transaction } = el.dataset;
      setAria(el, 'aria-selected', id === selected_entity && (transaction === undefined || transaction === selected_transaction));
    }
  };
  store.subscribe([state => state.selected_entity, state => state.selected_transaction], mark);
  return mark;
}

// The calendar's panel shows a day, never a thread: the state that shows
// one in the Documents lens instead.
export function documentsIfCalendar() {
  return store.getState().selected_lens === 'calendar' ? { selected_lens: 'documents' } : {};
}

// A lens picked (its tab, Ctrl+1 to Ctrl+8, Go to): the vault page that
// covers the lenses closes. Topics picked again leads from a topic's page back
// to the tiles.
export function selectLens(selected_lens) {
  const { selected_lens: before, vault_expanded } = store.getState();
  const again = selected_lens === 'topics' && before === 'topics' && !vault_expanded;
  closeVaultArea();
  store.setState({ selected_lens, ...(again && { shown_topic: null }) });
}

// What covers the lens, a vault page or the panel at full width, gives way.
export function uncoverLens() {
  closeVaultArea();
  if (store.getState().panel_size === 'expanded') store.setState({ panel_size: 'normal' });
}

// Show the topic `id`'s page (features/lenses/topic-page.js); the filter stays.
export function openTopic(id) {
  closeVaultArea();
  store.setState({ selected_lens: 'topics', shown_topic: id });
}

// Open a link clicked in a preview (an editor's `onLinkClick`, a reply of
// the assistant): a link into the vault, `id:<uuid>` (vault.md#links-in-content),
// selects its target; a web, email or phone link opens in its
// default app, through the host (`open_url`).
export function openLink(href) {
  const url = href?.trim() ?? '';
  const vault = /^id:(.+)$/i.exec(url);
  if (vault) {
    selectById(vault[1]);
    return;
  }
  if (!isLink(url)) return;
  rpcCall('open_url', { url }).catch(e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}

// Open the file the document `id` stands for (its original,
// vault.md#document: an email's attachment) in its default app, through the
// host (`open_file`).
export function openOriginal(id) {
  rpcCall('open_file', { id }).catch(e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}

// Select whatever `id` names: an entity in the panel, a thread in the
// panel's thread view (the Documents lens's, from the calendar), a topic
// on its page, a transaction in the panel. A link's click (`openLink`, the
// link chips, a reply's citations), a thread's row.
export function selectById(id) {
  const transaction = !entities.has(id) && !threads.has(id) && !topics.has(id) && transactionById(id);
  if (entities.has(id)) {
    selectDocument(id);
  } else if (threads.has(id)) {
    openPanel();
    setSelection({ selected_entity: null, selected_thread: id }, documentsIfCalendar());
  } else if (topics.has(id)) {
    openTopic(id);
  } else if (transaction) {
    selectTransaction(transaction.statement.id, id);
  } else {
    showError(t('selection.gone', { id }));
  }
}

// The selection comes back on the next start (app.js, after the lens): it
// is remembered (the `entity` and `thread` preferences), and once the
// vault's scan has ended it is selected again, if it is still in the vault
// and nothing else was selected meanwhile; `reveal(id)` then shows it in
// the Documents lens. Until then nothing is remembered, so closing the app
// during the scan keeps it. A vault switch clears the selection, so
// another vault starts with none.
export function restoreSelection(reveal) {
  const { entity, thread } = store.getState().prefs;
  let restored = false;
  const remember = ([selected_entity, selected_thread]) => {
    if (!restored) return;
    const now = { entity: selected_entity ?? '', thread: selected_thread ?? '' };
    const { prefs } = store.getState();
    if ((prefs.entity ?? '') !== now.entity || (prefs.thread ?? '') !== now.thread) savePrefs(now);
  };
  store.subscribe([state => state.selected_entity, state => state.selected_thread], remember);
  store.subscribe(state => state.vault_state, vault_state => {
    if (restored || vault_state !== 'open') return;
    restored = true;
    const { selected_entity, selected_thread } = store.getState();
    if (selected_entity || selected_thread) {
      remember([selected_entity, selected_thread]); // selected meanwhile
    } else if (entities.has(entity)) {
      selectDocument(entity, thread || null);
      reveal(entity);
    } else if (threads.has(thread)) {
      selectById(thread);
      reveal(thread);
    }
  });
}

// Open the panel if it is closed; the layout follows `panel_size`
// (features/layout.js).
function openPanel() {
  if (store.getState().panel_size === 'closed') store.setState({ panel_size: 'normal' });
}

// Show the panel at full width, with its context column.
export function expandPanel() {
  store.setState({ panel_size: 'expanded' });
}
