// The Documents lens (ui.md#documents): the entities in the vault panel's
// filter as rows -- under All Topics in a group per topic, then those in
// no topic; a thread's members under the thread's row -- each group and
// thread folding (the topics folded kept in the `doc_folded` preference),
// an entity dropped on either joining it; what it leaves out while no type is
// picked (`LEFT_OUT`, the `doc_all` preference); and one entity shown on request (`showInDocuments`, the
// `documents.show` action; what was made or restored, `documents.show_made`;
// `revealInDocuments`, the selection restored on start). This file owns the
// rows, the folds and the sort-state UI, model/entities.js the entities and
// features/selection.js the selection.

import { $, newEl, placeChildren, pressable, setAria } from '../../core/dom.js';
import { DATE_FORMAT, compareText, shortDate } from '../../core/format.js';

import { registerAction } from '../../core/actions.js';
import { locale, t } from '../../core/text.js';
import { matchesFilter } from '../../model/filter.js';
import { NO_FILTER, savePrefs, showError, store } from '../../model/state.js';
import { isDirty } from '../../model/documents.js';
import {
  entities, knownThreads, threadMembers, threads, topics, topicsInOrder, topicsOf,
} from '../../model/entities.js';
import { kindIcon } from '../../model/blueprint.js';
import { calendarDayOf } from '../../model/calendar.js';
import { joinThread, joinTopic, leaveThread } from '../../model/structure.js';
import { typeOf } from '../../model/types.js';
import { KIND_ICONS, docIcon, iconEl } from '../../ui/icons.js';
import { excerptNodes, markedNodes } from '../../ui/marks.js';
import {
  dropTarget, endDragPreview, startDragPreview, takeMemberDrops,
} from '../../ui/dropzone.js';
import { markSelection, selectById, selectDocument, selectFilter, selectLens } from '../selection.js';
import { filesCell, showFiles } from './files.js';
import { readOnlyTag } from './read-only.js';
import { isEntry, revealInTimeline } from './timeline.js';
import { invalidateLenses, registerLens } from './registry.js';

const lensEl = $('lens-documents');
const rowsEl = $('doc-rows');
const countEl = $('doc-count');
const hiddenEl = $('doc-hidden');
const hiddenTextEl = $('doc-hidden-text');
const allBtn = $('doc-all');

// While the words filter, the hits of the types left out stand at the
// rows' end under a head of their own, each a row in no group or thread
// (the group key `FOUND`).
const FOUND = '*found';
const foundEl = newEl('div', 'lens-hidden docs__found');
const foundTextEl = newEl('span', 'note');
foundEl.append(foundTextEl);

// ----------------------------------------------------------------------------
// The types that have a lens of their own, left out while the filter has no
// type, unless Show (the `doc_all` preference) brought them in.
const LEFT_OUT = new Map([['bank', n => t('types.count_bank', { n })], ['events', n => t('types.count_events', { n })]]);
const LIST = new Intl.ListFormat(locale);

const showsAll = () => store.getState().prefs.doc_all === 'yes';
const showAll = all => savePrefs({ doc_all: all ? 'yes' : 'no' });
allBtn.addEventListener('click', () => showAll(!showsAll()));
store.subscribe(({ prefs }) => prefs.doc_all, () => invalidateLenses('documents'));

// The filter bar's count, while the lens is shown.
function showHeader(selected_lens) {
  countEl.hidden = selected_lens !== 'documents';
}
store.subscribe(state => state.selected_lens, showHeader);

// ----------------------------------------------------------------------------
const SORT_COMPARATORS = {
  kind: (a, b) => compareText(a.kind, b.kind),
  title: (a, b) => compareText(a.title, b.title),
  date: (a, b) => {
    if (a.date?.getTime() === b.date?.getTime()) return 0;
    if (a.date === undefined) return 1;
    if (b.date === undefined) return -1;
    return a.date < b.date ? -1 : 1;
  },
};

// Entities and threads' items alike (`title`, `kind`, `date`).
function sortItems(items) {
  const sortState = store.getState().sort_state;
  return items.sort((a, b) => {
    for (const { key, dir } of sortState) {
      const cmp = SORT_COMPARATORS[key](a, b);
      if (cmp !== 0) return dir === 'asc' ? cmp : -cmp;
    }
    return 0;
  });
}

// The groups the rows fall into: every topic in the vault panel's order, or
// those of several `picked`, each with its entities (one in several topics is
// in each), and then the entities in no topic of the vault, a group
// without a row (`key` ''); with a topic or No topic alone picked, that
// group alone.
function groupsOf(docs, picked) {
  if (picked.length === 1) return [{ key: '', docs }];
  const order = topicsInOrder().filter(({ id }) => !picked.length || picked.includes(id));
  const byTopic = new Map(order.map(topic => [topic.id, []]));
  const none = [];
  for (const doc of docs) {
    const ids = topicsOf(doc);
    if (!ids.length) none.push(doc);
    for (const id of new Set(ids)) byTopic.get(id)?.push(doc);
  }
  return [
    ...order.map(topic => ({ key: topic.id, name: topic.name, topic, docs: byTopic.get(topic.id) })),
    { key: '', docs: none },
  ].filter(group => group.docs.length);
}

// A group's items, sorted: its entities in no thread, and an item per
// thread of its members (`knownThreads`, a member in several threads in
// each), dated by its newest member here.
function itemsOf(docs) {
  const items = [];
  const byThread = new Map();
  for (const doc of docs) {
    const ids = knownThreads(doc);
    if (!ids.length) items.push(doc);
    for (const thread_id of ids) {
      let item = byThread.get(thread_id);
      if (!item) {
        item = { thread_id, title: threads.get(thread_id).title ?? '', kind: 'thread', date: undefined, members: [] };
        byThread.set(thread_id, item);
        items.push(item);
      }
      item.members.push(doc);
      if (doc.date && (!item.date || doc.date > item.date)) item.date = doc.date;
    }
  }
  for (const item of byThread.values()) sortItems(item.members);
  return sortItems(items);
}

// ----------------------------------------------------------------------------
// The folds: ui.md#documents.
const revealedGroups = new Set(); // topic ids
const unfoldedThreads = new Set();

function foldedTopics() {
  const saved = store.getState().prefs.doc_folded;
  if (saved === undefined) return new Set([...topics.values()].filter(p => p.archived).map(p => p.id));
  return new Set(saved.split(',').filter(Boolean));
}

function groupFolded(key) {
  return !revealedGroups.has(key) && foldedTopics().has(key);
}

// A group a reveal opened is folded again with its id already in the
// preference: then nothing is saved.
function toggleGroup(key) {
  const folded = foldedTopics();
  if (groupFolded(key)) folded.delete(key);
  else folded.add(key);
  revealedGroups.delete(key);
  const doc_folded = [...folded].join(',');
  if (doc_folded !== store.getState().prefs.doc_folded) savePrefs({ doc_folded });
  invalidateLenses('documents');
}

function toggleThread(thread_id) {
  if (!unfoldedThreads.delete(thread_id)) unfoldedThreads.add(thread_id);
  invalidateLenses('documents');
}

// ----------------------------------------------------------------------------
// The rows by key -- `g`roup, `t`hread or `d`ocument, with the group, the
// thread and the entity they are for -- kept across renders (also while
// filtered out or folded), so a scan only adds rows instead of rebuilding
// the lens every frame.
const rows = new Map();
const rowFor = new WeakMap(); // row element -> { group, thread_id, doc_id }
const rowFills = new WeakMap(); // a document's row -> { doc, words } it was filled from

const groupKey = key => `g\n${key}`;
const threadKey = (group, thread_id) => `t\n${group}\n${thread_id}`;
const docKey = (group, thread_id, doc_id) => `d\n${group}\n${thread_id ?? ''}\n${doc_id}`;

// The rows of the entity `doc_id`, wherever it shows.
export function getDocRows(doc_id) {
  return [...rows.values()].filter(el => rowFor.get(el).doc_id === doc_id);
}

// Rows of what left the vault are dropped.
function pruneRows() {
  for (const [key, el] of rows) {
    const { group, thread_id, doc_id } = rowFor.get(el);
    const gone = (group && group !== FOUND && !topics.has(group))
      || (thread_id && !threads.has(thread_id)) || (doc_id && !entities.has(doc_id));
    if (gone) rows.delete(key);
  }
}

function cachedRow(key, info, create) {
  let el = rows.get(key);
  if (!el) {
    el = create();
    rows.set(key, el);
    rowFor.set(el, info);
  }
  return el;
}

// A cell of the name column, one level deeper per `depth`.
function nameCell(depth) {
  const cell = newEl('span', depth ? `docs__cell docs__cell--l${depth}` : 'docs__cell');
  return cell;
}

// A fold's chevron: a thread's is a button, a group row folds as a whole.
function foldEl(tag) {
  const fold = newEl(tag, 'docs__fold');
  if (tag === 'button') fold.type = 'button';
  fold.append(iconEl('#i-chevron-down', 'disclosure'));
  return fold;
}

// A topic's group: its fold, icon, name, count and Open (the topic as
// the filter). A click anywhere else folds it.
function groupRow(group) {
  const el = cachedRow(groupKey(group.key), { group: group.key }, () => {
    const row = pressable(newEl('div', 'list-row group-row'));
    row.dataset.group = group.key;
    const cell = nameCell(0);
    const icon = iconEl('', 'group-row__icon');
    const name = newEl('span', 'group-row__name');
    const count = newEl('span', 'meta');
    const open = newEl('button', 'tool label group-row__open', t('context.open'));
    open.type = 'button';
    cell.append(foldEl('span'), icon, name, count, open);
    row.append(cell, newEl('span'));
    return row;
  });
  const [fold, icon, name, count, open] = el.firstChild.children;
  const folded = groupFolded(group.key);
  icon.querySelector('use').setAttribute('href', kindIcon(topics.get(group.key)?.topic));
  fold.setAttribute('aria-expanded', String(!folded));
  el.setAttribute('aria-expanded', String(!folded));
  name.textContent = group.name;
  count.textContent = group.docs.length;
  open.title = t('open.named', { name: group.name });
  return el;
}

// The topics' groups sit in a box of their own, so a group's row stays
// under the head only while the groups scroll, not over the entities in no
// topic after them; its end is the separator between the two.
const topicsEl = newEl('div', 'docs__topics');

// A thread's row: its fold, icon, title (the words marked), "5 of 6,
// 14/08 - 23/09" (its members shown here of all of them, and their days)
// and its newest member's date. A click shows the thread in the panel.
function threadRow(group, item, depth, total, words) {
  const key = threadKey(group, item.thread_id);
  const el = cachedRow(key, { group, thread_id: item.thread_id }, () => {
    const row = pressable(newEl('div', 'list-row table__row'));
    row.dataset.thread = item.thread_id;
    const cell = nameCell(depth);
    const icon = iconEl(KIND_ICONS.thread.icon, 'table__icon');
    const title = newEl('span', 'row-title');
    const members = newEl('span', 'meta docs__members');
    cell.append(foldEl('button'), icon, title, filesCell(), members);
    const date = newEl('span', 'row-title docs__date');
    row.append(cell, date);
    return row;
  });
  const [fold, , title, files, members] = el.firstChild.children;
  const unfolded = unfoldedThreads.has(item.thread_id);
  fold.setAttribute('aria-expanded', String(unfolded));
  fold.title = unfolded ? t('docs.fold_thread') : t('docs.unfold_thread');
  title.replaceChildren(...markedNodes(item.title, words?.terms));
  const count = item.members.length === total ? `${total}` : t('count.of_total', { at: item.members.length, n: total });
  const days = memberDays(item.members);
  members.textContent = days ? `${count} \u00b7 ${days}` : count;
  showFiles(files, item.members);
  el.lastChild.textContent = item.date ? DATE_FORMAT.format(item.date) : '\u2014';
  return el;
}

// The days of a thread's `members` here: "14/08 - 23/09", one day alone.
function memberDays(members) {
  const dates = members.map(doc => doc.date).filter(Boolean).sort((a, b) => a - b);
  if (!dates.length) return '';
  const [first, last] = [shortDate(dates[0]), shortDate(dates.at(-1))];
  return first === last ? first : `${first} \u2013 ${last}`;
}

// An entity's row, in the thread `thread_id` (or none): created on first
// use, refilled when `entities` holds a new object for it (`onDocMeta`
// always stores a fresh one) or the words' answer is another: its title
// with the words marked, then where they are if the title lacks some
// (ui.md#words). Any entity can be dragged into a thread or a topic.
function docRow(group, thread_id, doc, depth, words) {
  const el = cachedRow(docKey(group, thread_id, doc.doc_id), { group, thread_id, doc_id: doc.doc_id }, () => {
    const row = pressable(newEl('div', 'list-row table__row'));
    row.dataset.id = doc.doc_id;
    if (thread_id) row.dataset.thread = thread_id;
    row.draggable = true;
    const cell = nameCell(depth);
    const gap = newEl('span', 'docs__gap');
    // the dot comes last, so refilling the title keeps it
    const title = newEl('span', 'row-title');
    const dirtyDot = newEl('span', 'dirty-dot');
    dirtyDot.title = t('docs.unsaved');
    dirtyDot.hidden = !isDirty(doc.doc_id);
    title.appendChild(dirtyDot);
    cell.append(gap, iconEl('', 'table__icon'), title, filesCell(), newEl('span', 'row-tag'));
    const date = newEl('span', 'row-title docs__date');
    row.append(cell, date);
    return row;
  });
  const [, icon, title, files, tag] = el.firstChild.children;
  const filled = rowFills.get(el);
  // an event's calendar names whether Google keeps it as it is
  const calendar = entities.get(doc.event?.calendar);
  if (filled?.doc !== doc || filled.words !== words || filled.calendar !== calendar) {
    icon.firstChild.setAttribute('href', docIcon(doc));
    title.replaceChildren(...markedNodes(doc.title, words?.terms), title.lastChild);
    tag.replaceChildren(...readOnlyTag(doc));
    const hit = words?.hits.get(doc.doc_id);
    let hitEl = tag.nextElementSibling;
    if (hit?.excerpt) {
      if (!hitEl) {
        hitEl = newEl('span', 'docs__hit');
        tag.after(hitEl);
      }
      hitEl.replaceChildren(...excerptNodes(hit, words.terms));
    } else {
      hitEl?.remove();
    }
    el.lastChild.textContent = doc.date ? DATE_FORMAT.format(doc.date) : '\u2014';
    rowFills.set(el, { doc, words, calendar });
  }
  showFiles(files, [doc], doc.document?.original);
  return el;
}

// ----------------------------------------------------------------------------
// An entity or thread whose row the next render unfolds and scrolls to.
let revealId = null;

export function revealInDocuments(id) {
  revealId = id;
  invalidateLenses('documents');
}

// Unfold the first group holding `id` (an entity, or a thread one of whose
// members it holds; for the session) and, for an entity in a thread, its
// first thread: the key of the row to scroll to.
function unfoldFor(groups, id) {
  for (const group of groups) {
    const doc = group.docs.find(d => d.doc_id === id);
    if (!doc && !group.docs.some(d => knownThreads(d).includes(id))) continue;
    if (groupFolded(group.key)) revealedGroups.add(group.key);
    if (!doc) return threadKey(group.key, id);
    const thread_id = knownThreads(doc)[0];
    if (thread_id) unfoldedThreads.add(thread_id);
    return docKey(group.key, thread_id, id);
  }
  return null;
}

const markRows = markSelection(rowsEl);

// A thread's rows are marked while the panel shows the thread.
function markThreadRows() {
  const { selected_thread } = store.getState();
  for (const el of rowsEl.querySelectorAll('.table__row[data-thread]:not([data-id])')) {
    setAria(el, 'aria-selected', el.dataset.thread === selected_thread);
  }
}
store.subscribe(state => state.selected_thread, markThreadRows);

function renderDocuments() {
  const { filter } = store.getState();
  const all = showsAll();
  const left = new Map(); // type -> its entities in the filter, of a type left out at first
  const listed = [];
  const found = [];
  for (const doc of entities.values()) {
    if (!matchesFilter(doc, filter)) continue;
    const type = typeOf(doc);
    const out = !filter.types.length && LEFT_OUT.has(type);
    if (out) left.set(type, (left.get(type) ?? 0) + 1);
    if (!out || all) listed.push(doc);
    else if (filter.words) found.push(doc);
  }
  const leftText = LIST.format([...LEFT_OUT].filter(([type]) => left.has(type)).map(([type, count]) => count(left.get(type))));
  const memberTotals = new Map(); // thread id -> its members in the vault
  for (const doc of entities.values()) {
    for (const thread_id of knownThreads(doc)) memberTotals.set(thread_id, (memberTotals.get(thread_id) ?? 0) + 1);
  }

  pruneRows();
  const groups = groupsOf(listed, filter.topics);
  const revealKey = revealId ? unfoldFor(groups, revealId) : null;
  revealId = null;

  const topicNodes = [];
  const nodes = [];
  for (const group of groups) {
    const into = group.key ? topicNodes : nodes;
    const depth = group.key ? 1 : 0;
    if (group.key) {
      into.push(groupRow(group));
      if (groupFolded(group.key)) continue;
    }
    for (const item of itemsOf(group.docs)) {
      if (!item.members) {
        into.push(docRow(group.key, null, item, depth, filter.words));
        continue;
      }
      into.push(threadRow(group.key, item, depth, memberTotals.get(item.thread_id), filter.words));
      if (!unfoldedThreads.has(item.thread_id)) continue;
      for (const doc of item.members) {
        into.push(docRow(group.key, item.thread_id, doc, depth + 1, filter.words));
      }
    }
  }
  if (found.length) {
    foundTextEl.textContent = t('docs.in_hidden', { list: leftText });
    nodes.push(foundEl, ...sortItems(found).map(doc => docRow(FOUND, null, doc, 0, filter.words)));
  }
  placeChildren(topicsEl, topicNodes);
  placeChildren(rowsEl, topicNodes.length ? [topicsEl, ...nodes] : nodes);
  markRows();
  markThreadRows();
  if (revealKey) rows.get(revealKey).scrollIntoView({ block: 'center' });

  const hidden = all ? 0 : [...left.values()].reduce((n, count) => n + count, 0);
  const listedText = t('count.entries', { n: listed.length });
  countEl.textContent = hidden ? `${listedText} \u00b7 ${t('docs.hidden_count', { n: hidden })}` : listedText;
  hiddenEl.hidden = !left.size || found.length > 0;
  hiddenTextEl.textContent = all ? t('types.shown', { list: leftText }) : t('types.hidden', { list: leftText });
  allBtn.textContent = all ? t('types.hide') : t('types.show');
}

// ----------------------------------------------------------------------------
// A click: a fold folds, Open makes the group's topic the filter, a group
// row folds, a thread's row shows the thread in the panel, an entity's row
// the entity, in the thread it is shown under.
rowsEl.addEventListener('click', ev => {
  const row = ev.target.closest('.list-row');
  if (!row) return;
  if (row.dataset.group !== undefined) {
    if (ev.target.closest('.group-row__open')) selectFilter({ topics: [row.dataset.group] });
    else toggleGroup(row.dataset.group);
  } else if (ev.target.closest('.docs__fold')) {
    toggleThread(row.dataset.thread);
  } else if (row.dataset.id) {
    selectDocument(row.dataset.id, row.dataset.thread ?? null);
  } else {
    selectById(row.dataset.thread);
  }
});

rowsEl.addEventListener('dragstart', ev => {
  const row = ev.target.closest('.table__row[data-id]');
  if (!row) return;
  const { doc } = rowFills.get(row);
  ev.dataTransfer.setData('text/plain', row.dataset.id);
  startDragPreview(ev, docIcon(doc), doc.title);
});

rowsEl.addEventListener('dragend', endDragPreview);

// ----------------------------------------------------------------------------
// An entity dragged (its id as `text/plain`: a row here, or a card's head
// in the panel) and dropped on a topic's row joins the topic
// (`joinTopic`), on a thread's row the thread (`joinThread`,
// which shows it there), as on a topic pill or in the thread panel. The
// row is highlighted while one is over it; other rows aren't targets.
function dropRowOf(ev) {
  if (!ev.dataTransfer.types.includes('text/plain')) return null;
  const row = ev.target.closest('.list-row');
  return row && (row.dataset.group || (row.dataset.thread && !row.dataset.id)) ? row : null;
}

dropTarget(rowsEl, {
  over: ev => {
    const row = dropRowOf(ev);
    return row && { el: row };
  },
  drop: ({ el: row }, ev) => {
    const doc_id = ev.dataTransfer.getData('text/plain');
    if (row.dataset.group) joinTopic(doc_id, row.dataset.group);
    else joinThread(doc_id, row.dataset.thread);
  },
});

// A card dragged out of its thread by its head (features/panel/panel.js)
// and dropped anywhere else in the lens than on a topic's or a thread's
// row (which take it, see above: their listeners run first and cancel the
// event) leaves the thread (`leaveThread`), as with its remove
// button; a row dragged within the lens isn't such a drag.
takeMemberDrops(lensEl, leaveThread);

// ----------------------------------------------------------------------------
function renderSortHead() {
  const primary = store.getState().sort_state[0];
  for (const btn of lensEl.querySelectorAll('.table__sort')) {
    const isPrimary = btn.dataset.sort === primary.key;
    btn.classList.toggle('table__sort--active', isPrimary);
    if (isPrimary) btn.dataset.dir = primary.dir;
    else delete btn.dataset.dir;
  }
}

function onSortClick(key) {
  const sortState = store.getState().sort_state;
  const entry = sortState.find(s => s.key === key);
  const rest = sortState.filter(s => s.key !== key);
  const isPrimary = sortState[0].key === key;
  const next = isPrimary
    ? [{ key, dir: entry.dir === 'asc' ? 'desc' : 'asc' }, ...rest]
    : [entry, ...rest];
  store.setState({ sort_state: next });
  renderSortHead();
  invalidateLenses('documents');
}

export function initDocumentsLens() {
  for (const btn of lensEl.querySelectorAll('.table__sort')) {
    btn.addEventListener('click', () => onSortClick(btn.dataset.sort));
  }
  renderSortHead();
}

// ----------------------------------------------------------------------------
// Show the entity or thread `id` in the lens (a new email's notice, an entry
// found in Go to, through the `documents.show` action): without a filter that
// would hide it, its type brought in if it is left out, selected and its row unfolded and
// scrolled into view; a thread by its first member in the filter. `behind`:
// under the open vault page, which stays.
function showInDocuments(id, { behind = false } = {}) {
  const thread = threads.has(id);
  const members = thread ? threadMembers(id) : [entities.get(id)].filter(Boolean);
  if (!members.length) return showError(t('docs.gone'));
  showingAny(members);
  const { filter } = store.getState();
  if (!filter.types.length && !showsAll() && LEFT_OUT.has(typeOf(members.find(doc => matchesFilter(doc, filter))))) showAll(true);
  showLens('documents', behind);
  if (thread) selectById(id);
  else selectDocument(id);
  revealInDocuments(id);
}
registerAction({ id: 'documents.show', title: t('docs.show_in_documents'), run: showInDocuments });

// Show the entity `id` just made or restored where it lives (the
// `documents.show_made` action), without a filter that would hide it: in the
// Timeline while that is the lens and has a row for it; an event with a day
// on that day in the Calendar, as is a task due on a day while the Calendar
// is the lens; anything else as `showInDocuments` does.
function showMade(id, { behind = false } = {}) {
  const doc = entities.get(id);
  const { selected_lens } = store.getState();
  const inTimeline = selected_lens === 'timeline' && doc && isEntry(doc);
  if (inTimeline || doc?.kind === 'event') showingAny([doc]);
  if (inTimeline) {
    showLens('timeline', behind);
    selectDocument(id);
    return revealInTimeline(id);
  }
  const inCalendar = doc?.kind === 'event' || selected_lens === 'calendar';
  if (!inCalendar || !calendarDayOf(doc)) return showInDocuments(id, { behind });
  showLens('calendar', behind);
  selectDocument(id);
}
registerAction({ id: 'documents.show_made', run: showMade });

// A filter that would hide every one of `members` cleared.
function showingAny(members) {
  if (members.some(doc => matchesFilter(doc, store.getState().filter))) return;
  store.setState({ filter: NO_FILTER, words: '' });
}

// The lens `lens` shown; `behind`: under the open vault page (a restore in
// Trash), which stays.
function showLens(lens, behind) {
  if (behind) store.setState({ selected_lens: lens });
  else selectLens(lens);
}

showHeader(store.getState().selected_lens);
registerLens('documents', lensEl, renderDocuments);
