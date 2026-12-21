// The selection (panel.md#selection): what the panel shows -- an entity, a
// thread, a transaction of a statement, a trip's leg, the calendar's day -- and
// the vault panel's filter, all in the store; every feature selects
// through it.

import { setAria } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { isLink } from '../editor/links.js';
import { savePrefs, store } from '../model/state.js';
import { showError } from '../model/state.js';
import { entities, isLensConversation, threadOf, threads } from '../model/entities.js';
import { transactionById, transactionOf } from '../model/bank.js';
import { projectScope, projects } from '../model/entities.js';
import { calendarDayOf } from '../model/calendar.js';
import { closeVaultArea } from '../ui/page.js';

// Set the vault panel's filter to `patch`: a filter row's click closes
// the open vault page, even if the filter stays the same
// (features/sidebar.js).
export function selectFilter(patch) {
  closeVaultArea();
  store.setState(patch);
}

// Selects an entity, in the thread `thread_id` if it is one of its members
// (its row under that thread in the Documents lens). Otherwise the shown
// thread is kept if the entity is one of its members (an entity may be in
// several threads; clicking a card must not jump to another one), or it
// becomes the entity's first thread, or none -- renderPanel then shows it
// standalone. The calendar's panel shows a day: an entity it lists is
// focused there, an event of the calendar selects its (first) day and an
// open task its due day, and anything else is shown in the Documents lens.
// An AI conversation about a project or nothing shows the Assistant lens,
// where it opens.
export function selectDocument(doc_id, thread_id = null) {
  const doc = entities.get(doc_id);
  if (isLensConversation(doc)) showItsLens(doc);
  selectInLens(doc_id, thread_id);
}

// Selects an entity as `selectDocument` does, such a conversation in the
// lens shown: in Documents, where it was asked for, and on start.
export function selectInLens(doc_id, thread_id = null) {
  const selection = selectionOf(doc_id, thread_id);
  const { selected_lens, selected_new } = store.getState();
  if (selected_lens === 'calendar' && selected_new !== doc_id && !dayShows(doc_id)) {
    const day = calendarDayOf(entities.get(doc_id));
    if (day) return selectDay(day, doc_id);
    selection.selected_lens = 'documents';
  }
  openPanel();
  store.setState(selection);
}

// The selection of the entity `selected_entity`, see `selectDocument`; a
// transaction selected before isn't any more. The leg shown stays if the
// entity is one of its parts, unless it is asked for in a thread. A new
// entity's card (`selected_new`) is left for any other.
function selectionOf(selected_entity, thread_id = null) {
  const { selected_thread: shown, selected_leg: leg, selected_new: made } = store.getState();
  const current = thread_id ?? shown;
  const threadsOfDoc = entities.get(selected_entity)?.threads ?? [];
  const selected_thread = threadsOfDoc.includes(current) ? current : (threadOf(selected_entity) ?? null);
  const selected_leg = !thread_id && leg?.includes(selected_entity) ? leg : null;
  const selected_new = made === selected_entity ? made : null;
  return { selected_entity, selected_thread, selected_transaction: null, selected_leg, selected_new };
}

// Selects the transaction `transaction` of the statement `statement`: the panel
// shows its card (features/panel/transaction.js). A transaction is an item of its
// statement's file, not an entity (vault.md#statement).
export function selectTransaction(statement, transaction) {
  openPanel();
  store.setState({ selected_entity: statement, selected_thread: null, selected_transaction: transaction, selected_new: null });
}

// Selects a trip's leg, the events `ids` that are its parts
// (features/route.js): the panel shows their cards as the calendar's does
// a day's, the first one focused. The calendar's panel shows the first
// one's day instead.
export function selectLeg(ids) {
  if (store.getState().selected_lens === 'calendar') return selectDocument(ids[0]);
  openPanel();
  store.setState({ ...selectionOf(ids[0]), selected_leg: ids });
}

// Selects the day `selected_day` in the calendar; with `doc_id` also that
// entity, whose card in the day's stack is focused (a chip's click, which
// scrolls to it, features/lenses/calendar.js).
export function selectDay(selected_day, doc_id = null) {
  openPanel();
  store.setState({ selected_day, selected_new: null, ...(doc_id && selectionOf(doc_id)) });
}

// Mark what shows the selected entity in `containerEl` -- its elements
// with that `data-id`, every occurrence of a recurring event; one that also has a
// `data-transaction` (a transaction of a statement) only while that transaction is
// selected -- as `aria-selected`: now, whenever the selection changes, and
// through the function returned, which a render calls once it has drawn
// (the dashboard, the calendar's grid).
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

// A lens picked (its tab, Ctrl+1 to Ctrl+7, Go to): the vault page that
// covers the lenses closes.
export function selectLens(selected_lens) {
  closeVaultArea();
  store.setState({ selected_lens });
}

// The Assistant lens for its conversation `doc`: with the project it is
// about picked, or none.
export function showItsLens(doc) {
  const project = doc.linked_to ?? null;
  if (project !== projectScope()) selectFilter({ selected_project: project });
  selectLens('assistant');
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
// panel's thread view (the Documents lens's, from the calendar), a project
// as the filter, a transaction in the panel. A link's click (`openLink`, the
// link chips, a reply's citations), a thread's row.
export function selectById(id) {
  const transaction = !entities.has(id) && !threads.has(id) && !projects.has(id) && transactionById(id);
  if (entities.has(id)) {
    selectDocument(id);
  } else if (threads.has(id)) {
    openPanel();
    store.setState({ ...documentsIfCalendar(), selected_entity: null, selected_thread: id, selected_transaction: null, selected_new: null });
  } else if (projects.has(id)) {
    selectFilter({ selected_project: id });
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
      selectInLens(entity, thread || null);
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
