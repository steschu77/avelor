// The Documents lens (ui.md#documents): the entities in the vault panel's
// filter as rows -- under All Projects in a group per project, then those
// in no project; a thread's members under the thread's row -- each group
// and thread folding (the projects folded kept in the `doc_folded`
// preference), an entity dropped on either joining it; its own type selection (features/lenses/types.js; the
// `doc_hidden` and `doc_types_bar` preferences); and one entity shown on
// request (`showInDocuments`, the `documents.show` action; what was made or
// restored, `documents.show_made`; `revealInDocuments`, the selection
// restored on start). This
// file owns the rows, the folds and the sort-state UI, model/entities.js
// the entities and features/selection.js the selection.

import { $, accEl, placeChildren } from '../../core/dom.js';
import { setAria } from '../../core/dom.js';
import { pressable } from '../../core/dom.js';
import { DATE_FORMAT, compareText } from '../../core/format.js';
import { shortDate } from '../../core/format.js';

import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { NO_WORDS, store } from '../../model/state.js';
import { savePrefs } from '../../model/state.js';
import { showError } from '../../model/state.js';
import { isDirty } from '../../model/documents.js';
import { entities } from '../../model/entities.js';
import { matchesFilter } from '../../model/entities.js';
import { projects, projectsInOrder, projectsOf } from '../../model/entities.js';
import { knownThreads, threadMembers, threads } from '../../model/entities.js';
import { calendarDayOf } from '../../model/calendar.js';
import { joinProjectLocal, joinThreadLocal, leaveThreadLocal } from '../../model/structure.js';
import { docIcon, iconEl } from '../../ui/icons.js';
import { KIND_ICONS } from '../../ui/icons.js';
import { excerptNodes, markedNodes } from '../../ui/marks.js';
import {
  dropTarget, endDragPreview, startDragPreview, takeMemberDrops,
} from '../../ui/dropzone.js';
import { markSelection, selectById, selectDocument, selectInLens } from '../selection.js';
import { selectFilter } from '../selection.js';
import { selectLens } from '../selection.js';
import { filesCell, showFiles } from './files.js';
import { readOnlyTag } from './read-only.js';
import { isEntry, revealInTimeline } from './timeline.js';
import { hiddenText, typeBar, typeOf } from './types.js';
import { invalidateLenses, registerLens } from './registry.js';

const lensEl = $('lens-documents');
const rowsEl = $('doc-rows');
const countEl = $('doc-count');
const hiddenEl = $('doc-hidden');
const hiddenTextEl = $('doc-hidden-text');

// While the words filter, the hits of the types switched off stand at the
// rows' end under a head of their own, each a row in no group or thread
// (the group key `FOUND`).
const FOUND = '*found';
const foundEl = accEl('div', 'lens-hidden docs__found');
const foundTextEl = accEl('span', 'note');
foundEl.append(foundTextEl);

// ----------------------------------------------------------------------------
// The type selection (features/lenses/types.js): every type shown at first
// but events and bank items, which have lenses of their own.
const docTypes = typeBar({
  lens: 'documents', el: $('doc-types'), pref: 'doc_hidden', barPref: 'doc_types_bar',
  hiddenAtFirst: ['events', 'bank'],
});

$('doc-show-all').addEventListener('click', docTypes.showAll);

// The lens head's count, while the lens is shown.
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

// The groups the rows fall into: under All Projects, every project in the
// vault panel's order, each with its entities (one in several projects is
// in each), and then the entities in no project of the vault, a group
// without a row (`key` ''); with a project or No project selected, that
// group alone.
function groupsOf(docs, selected_project) {
  if (selected_project) return [{ key: '', docs }];
  const order = projectsInOrder();
  const byProject = new Map(order.map(project => [project.id, []]));
  const none = [];
  for (const doc of docs) {
    const ids = projectsOf(doc);
    if (!ids.length) none.push(doc);
    for (const id of new Set(ids)) byProject.get(id).push(doc);
  }
  return [
    ...order.map(project => ({ key: project.id, name: project.name, project, docs: byProject.get(project.id) })),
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
const revealedGroups = new Set(); // project ids
const unfoldedThreads = new Set();

function foldedProjects() {
  const saved = store.getState().prefs.doc_folded;
  if (saved === undefined) return new Set([...projects.values()].filter(p => p.archived).map(p => p.id));
  return new Set(saved.split(',').filter(Boolean));
}

function groupFolded(key) {
  return !revealedGroups.has(key) && foldedProjects().has(key);
}

// A group a reveal opened is folded again with its id already in the
// preference: then nothing is saved.
function toggleGroup(key) {
  const folded = foldedProjects();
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
const rowFills = new WeakMap(); // a document's row -> { doc, word_filter } it was filled from

const groupKey = key => `g\n${key}`;
const threadKey = (group, thread_id) => `t\n${group}\n${thread_id}`;
const docKey = (group, thread_id, doc_id) => `d\n${group}\n${thread_id ?? ''}\n${doc_id}`;

// The rows of the entity `doc_id`, wherever it shows (app.js keeps their
// dirty dots).
export function getDocRows(doc_id) {
  return [...rows.values()].filter(el => rowFor.get(el).doc_id === doc_id);
}

// Rows of what left the vault are dropped.
function pruneRows() {
  for (const [key, el] of rows) {
    const { group, thread_id, doc_id } = rowFor.get(el);
    const gone = (group && group !== FOUND && !projects.has(group))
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
  const cell = accEl('span', depth ? `docs__cell docs__cell--l${depth}` : 'docs__cell');
  return cell;
}

// A fold's chevron: a thread's is a button, a group row folds as a whole.
function foldEl(tag) {
  const fold = accEl(tag, 'docs__fold');
  if (tag === 'button') fold.type = 'button';
  fold.append(iconEl('#i-chevron-down', 'disclosure'));
  return fold;
}

// A project's group: its fold, icon, name, count and Open (the project as
// the filter). A click anywhere else folds it.
function groupRow(group) {
  const el = cachedRow(groupKey(group.key), { group: group.key }, () => {
    const row = pressable(accEl('div', 'list-row group-row'));
    row.dataset.group = group.key;
    const cell = nameCell(0);
    const icon = iconEl(KIND_ICONS.project.icon, 'group-row__icon');
    const name = accEl('span', 'group-row__name');
    const count = accEl('span', 'meta');
    const open = accEl('button', 'tool label group-row__open', t('context.open'));
    open.type = 'button';
    cell.append(foldEl('span'), icon, name, count, open);
    row.append(cell, accEl('span'));
    return row;
  });
  const [fold, , name, count, open] = el.firstChild.children;
  const folded = groupFolded(group.key);
  fold.setAttribute('aria-expanded', String(!folded));
  el.setAttribute('aria-expanded', String(!folded));
  name.textContent = group.name;
  count.textContent = group.docs.length;
  open.title = t('open.named', { name: group.name });
  return el;
}

// The projects' groups sit in a box of their own, so a group's row stays
// under the head only while the groups scroll, not over the entities in no
// project after them; its end is the separator between the two.
const projectsEl = accEl('div', 'docs__projects');

// A thread's row: its fold, icon, title (the words marked), "5 of 6,
// 14/08 - 23/09" (its members shown here of all of them, and their days)
// and its newest member's date. A click shows the thread in the panel.
function threadRow(group, item, depth, total, word_filter) {
  const key = threadKey(group, item.thread_id);
  const el = cachedRow(key, { group, thread_id: item.thread_id }, () => {
    const row = pressable(accEl('div', 'list-row table__row'));
    row.dataset.thread = item.thread_id;
    const cell = nameCell(depth);
    const icon = iconEl(KIND_ICONS.thread.icon, 'table__icon');
    const title = accEl('span', 'row-title');
    const members = accEl('span', 'meta docs__members');
    cell.append(foldEl('button'), icon, title, filesCell(), members);
    const date = accEl('span', 'row-title docs__date');
    row.append(cell, date);
    return row;
  });
  const [fold, , title, files, members] = el.firstChild.children;
  const unfolded = unfoldedThreads.has(item.thread_id);
  fold.setAttribute('aria-expanded', String(unfolded));
  fold.title = unfolded ? t('docs.fold_thread') : t('docs.unfold_thread');
  title.replaceChildren(...markedNodes(item.title, word_filter?.terms));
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
// (ui.md#words). Any entity can be dragged into a thread or a project.
function docRow(group, thread_id, doc, depth, word_filter) {
  const el = cachedRow(docKey(group, thread_id, doc.doc_id), { group, thread_id, doc_id: doc.doc_id }, () => {
    const row = pressable(accEl('div', 'list-row table__row'));
    row.dataset.id = doc.doc_id;
    if (thread_id) row.dataset.thread = thread_id;
    row.draggable = true;
    const cell = nameCell(depth);
    const gap = accEl('span', 'docs__gap');
    // the dot comes last, so refilling the title keeps it
    const title = accEl('span', 'row-title');
    const dirtyDot = accEl('span', 'dirty-dot');
    dirtyDot.title = t('docs.unsaved');
    dirtyDot.hidden = !isDirty(doc.doc_id);
    title.appendChild(dirtyDot);
    cell.append(gap, iconEl('', 'table__icon'), title, filesCell(), accEl('span', 'row-tag'));
    const date = accEl('span', 'row-title docs__date');
    row.append(cell, date);
    return row;
  });
  const [, icon, title, files, tag] = el.firstChild.children;
  const filled = rowFills.get(el);
  // an event's calendar names whether Google keeps it as it is
  const calendar = entities.get(doc.event?.calendar);
  if (filled?.doc !== doc || filled.word_filter !== word_filter || filled.calendar !== calendar) {
    icon.firstChild.setAttribute('href', docIcon(doc));
    title.replaceChildren(...markedNodes(doc.title, word_filter?.terms), title.lastChild);
    tag.replaceChildren(...readOnlyTag(doc));
    const hit = word_filter?.hits.get(doc.doc_id);
    let hitEl = tag.nextElementSibling;
    if (hit?.excerpt) {
      if (!hitEl) {
        hitEl = accEl('span', 'docs__hit');
        tag.after(hitEl);
      }
      hitEl.replaceChildren(...excerptNodes(hit, word_filter.terms));
    } else {
      hitEl?.remove();
    }
    el.lastChild.textContent = doc.date ? DATE_FORMAT.format(doc.date) : '\u2014';
    rowFills.set(el, { doc, word_filter, calendar });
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
  const state = store.getState();
  const shown = docTypes.shown();
  // the filter's entities, counted by type; those of a type shown are listed,
  // the others found while the words filter
  const counts = new Map();
  const listed = [];
  const found = [];
  for (const doc of entities.values()) {
    if (!matchesFilter(doc, state)) continue;
    const type = typeOf(doc);
    counts.set(type, (counts.get(type) ?? 0) + 1);
    if (shown.has(type)) listed.push(doc);
    else if (state.word_filter) found.push(doc);
  }
  const memberTotals = new Map(); // thread id -> its members in the vault
  for (const doc of entities.values()) {
    for (const thread_id of knownThreads(doc)) memberTotals.set(thread_id, (memberTotals.get(thread_id) ?? 0) + 1);
  }

  pruneRows();
  const groups = groupsOf(listed, state.selected_project);
  const revealKey = revealId ? unfoldFor(groups, revealId) : null;
  revealId = null;

  const projectNodes = [];
  const nodes = [];
  for (const group of groups) {
    const into = group.key ? projectNodes : nodes;
    const depth = group.key ? 1 : 0;
    if (group.key) {
      into.push(groupRow(group));
      if (groupFolded(group.key)) continue;
    }
    for (const item of itemsOf(group.docs)) {
      if (!item.members) {
        into.push(docRow(group.key, null, item, depth, state.word_filter));
        continue;
      }
      into.push(threadRow(group.key, item, depth, memberTotals.get(item.thread_id), state.word_filter));
      if (!unfoldedThreads.has(item.thread_id)) continue;
      for (const doc of item.members) {
        into.push(docRow(group.key, item.thread_id, doc, depth + 1, state.word_filter));
      }
    }
  }
  if (found.length) {
    foundTextEl.textContent = t('docs.in_hidden', { list: hiddenText(shown, counts) });
    nodes.push(foundEl, ...sortItems(found).map(doc => docRow(FOUND, null, doc, 0, state.word_filter)));
  }
  placeChildren(projectsEl, projectNodes);
  placeChildren(rowsEl, projectNodes.length ? [projectsEl, ...nodes] : nodes);
  markRows();
  markThreadRows();
  if (revealKey) rows.get(revealKey).scrollIntoView({ block: 'center' });

  docTypes.render(shown, counts);
  const hidden = [...counts].reduce((n, [type, count]) => n + (shown.has(type) ? 0 : count), 0);
  const listedText = t('count.entries', { n: listed.length });
  countEl.textContent = hidden ? `${listedText} \u00b7 ${t('docs.hidden_count', { n: hidden })}` : listedText;
  hiddenEl.hidden = !hidden || found.length > 0;
  hiddenTextEl.textContent = hidden ? t('types.hidden', { list: hiddenText(shown, counts) }) : '';
}

// ----------------------------------------------------------------------------
// A click: a fold folds, Open makes the group's project the filter, a group
// row folds, a thread's row shows the thread in the panel, an entity's row
// the entity, in the thread it is shown under.
rowsEl.addEventListener('click', ev => {
  const row = ev.target.closest('.list-row');
  if (!row) return;
  if (row.dataset.group !== undefined) {
    if (ev.target.closest('.group-row__open')) selectFilter({ selected_project: row.dataset.group });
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
// in the panel) and dropped on a project's row joins the project
// (`joinProjectLocal`), on a thread's row the thread (`joinThreadLocal`,
// which shows it there), as on a project pill or in the thread panel. The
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
    if (row.dataset.group) joinProjectLocal(doc_id, row.dataset.group);
    else joinThreadLocal(doc_id, row.dataset.thread);
  },
});

// A card dragged out of its thread by its head (features/panel/panel.js)
// and dropped anywhere else in the lens than on a project's or a thread's
// row (which take it, see above: their listeners run first and cancel the
// event) leaves the thread (`leaveThreadLocal`), as with its remove
// button; a row dragged within the lens isn't such a drag.
takeMemberDrops(lensEl, leaveThreadLocal);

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
// found in Go to, through the `documents.show` action): without a filter or
// a type selection that would hide it, selected and its row unfolded and
// scrolled into view; a thread by its first member in the filter. `behind`:
// under the open vault page, which stays.
function showInDocuments(id, { behind = false } = {}) {
  const thread = threads.has(id);
  const members = thread ? threadMembers(id) : [entities.get(id)].filter(Boolean);
  if (!members.length) return showError(t('docs.gone'));
  showingAny(members);
  docTypes.show(typeOf(members.find(doc => matchesFilter(doc))));
  showLens('documents', behind);
  if (thread) selectById(id);
  else selectInLens(id);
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
    selectInLens(id);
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
  if (members.some(doc => matchesFilter(doc))) return;
  store.setState({ selected_project: null, selected_source: null, selected_labels: [], ...NO_WORDS });
}

// The lens `lens` shown; `behind`: under the open vault page (a restore in
// Trash), which stays.
function showLens(lens, behind) {
  if (behind) store.setState({ selected_lens: lens });
  else selectLens(lens);
}

showHeader(store.getState().selected_lens);
registerLens('documents', lensEl, renderDocuments);
