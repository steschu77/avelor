// New: a menu of the types the app makes -- at the vault panel's New, or
// Ctrl+N -- each made at once, its card in the side panel
// (model/new-entry.js, panel.md#new-entries); and the Tasks tab of the
// panel's context column, the subtasks of what the panel shows and the tasks
// linked to it (a card's Task button opens it), whose + Subtask or + Task
// makes one more. "+ Task from this" of an assistant reply runs the
// `task.with` action (`newTaskWith`).

import { timeNow } from '../core/clock.js';
import { $, newEl, oncePerFrame } from '../core/dom.js';
import { dayStart, localDay } from '../core/format.js';
import { registerAction } from '../core/actions.js';
import { t } from '../core/text.js';
import { store, vaultOpen } from '../model/state.js';
import { linksOf, takesSubtasks } from '../model/links.js';
import { makeNew } from '../model/new-entry.js';
import { entities, topicsFor } from '../model/entities.js';
import { matchesFilter } from '../model/filter.js';
import { docIcon } from '../ui/icons.js';
import { drawRows } from '../ui/field.js';
import { showMenu } from '../ui/menu.js';
import { informCreated } from '../ui/statusbar.js';
import { contextTarget, registerContextTab, shownContextTab } from './context.js';
import { byDoneDesc, byDue, taskWhen } from './dashboard/cards.js';
import { linkedRow } from './linked.js';
import { askForVault } from './welcome.js';

// The types New makes: their derived kind, a contact's `type`, which stays as
// it is made (vault.md#contact), what Go to calls it (`command`, `also`) and
// the folder the host writes them into (shown only; av-vault's
// `schema::layout` decides).
const NEW_TYPES = [
  { kind: 'document', name: t('kind.document'), command: t('new.document'), also: t('new.document_also'), folder: 'Documents' },
  { kind: 'task', name: t('kind.task'), command: t('new.task'), folder: 'Tasks' },
  { kind: 'event', name: t('kind.event'), command: t('day.new_event'), folder: 'Calendar\\Created Here' },
  { kind: 'contact', type: 'person', name: t('contact_type.person'), command: t('new.person'), also: t('new.person_also'), folder: 'Contacts' },
  { kind: 'contact', type: 'org', name: t('contact_type.org'), command: t('new.org'), also: t('new.org_also'), folder: 'Contacts' },
  { kind: 'list', name: t('kind.list'), command: t('new.list'), folder: 'Lists' },
  { kind: 'record', name: t('kind.record'), command: t('new.record'), folder: 'Records' },
];

function newTypeIcon({ kind }) {
  return docIcon({ kind, type: kind === 'document' ? 'note' : null });
}

// ----------------------------------------------------------------------------
// the menu

registerAction({
  id: 'new', group: 'new', title: t('new.menu'), icon: '#i-add', shortcut: 'Ctrl+N',
  run: anchor => (vaultOpen() ? showNewMenu(anchor ?? $('new-item')) : askForVault()),
});
for (const type of NEW_TYPES) {
  registerAction({
    id: `new.a_${type.type ?? type.kind}`, group: 'new', title: type.command, icon: newTypeIcon(type), also: type.also,
    when: vaultOpen,
    run: () => makeNew(type.kind, { type: type.type }),
  });
}

// A new entity the filter hides once its card is left is told of, with
// Show. By `SETTLED_MS` the host has taken back an untouched one, and the
// search has answered for the words typed last.
const SETTLED_MS = 1000;
let openNewId = null;
store.subscribe(state => state.selected_new, id => {
  const left = openNewId;
  openNewId = id;
  if (left) setTimeout(tellIfHidden, SETTLED_MS, left);
});

function tellIfHidden(id) {
  const doc = entities.get(id);
  if (doc && !matchesFilter(doc)) informCreated(id, doc.title || t('untitled'));
}

// New event on the day `day`.
registerAction({
  id: 'new.event',
  when: vaultOpen,
  run: day => makeNew('event', { day: localDay(day) }),
});

// The types as a menu's items, or a `kind`'s alone (the People lens's New
// contact); `prefill`: what the new one starts with (`newEntryArgs`), a
// topic's New here its topic.
export function newTypeItems(prefill = {}, kind = null) {
  return NEW_TYPES.filter(type => !kind || type.kind === kind).map(type => ({
    label: type.name,
    icon: newTypeIcon(type),
    hint: type.folder.split('\\')[0],
    run: () => makeNew(type.kind, { type: type.type, ...prefill }),
  }));
}

function showNewMenu(anchor) {
  showMenu(anchor, newTypeItems(), { head: t('new.head') });
}

// ----------------------------------------------------------------------------
// the Tasks tab: the subtasks of what the panel shows, the tasks linked to
// it, and + Subtask or + Task

const taskTabEl = $('context-task');
let tasksShown = null; // { target, els } of the target shown

registerContextTab({ id: 'task', title: t('task.tab'), el: taskTabEl, show: focus => renderTaskTab(focus) });

store.subscribe(contextTarget, () => {
  if (shownContextTab() === 'task') renderTaskTab();
});

// A task made, changed or linked elsewhere: the list follows.
const scheduleTaskList = oncePerFrame(() => {
  if (shownContextTab() === 'task') renderTaskList();
});
store.subscribe([state => state.entities_rev, state => state.cards_rev], scheduleTaskList);

// Show the tasks of what the panel shows; the same target's part stays as
// it is (and keeps the focus), only its list and which button it has are
// drawn anew. `focus`: the button takes it.
function renderTaskTab(focus = false) {
  const target = contextTarget(store.getState());
  if (tasksShown?.target !== target) buildTaskTab(target);
  renderTaskList();
  if (focus) tasksShown.els.add?.focus({ preventScroll: true });
}

// The part of `target` ('' for nothing shown): its list and the button.
function buildTaskTab(target) {
  tasksShown = { target, els: {} };
  if (!target) {
    taskTabEl.replaceChildren(newEl('div', 'note', t('task.select_hint')));
    return;
  }
  const els = tasksShown.els;
  els.list = newEl('div');
  els.add = newEl('button', 'tool label tasks__add', t('task.add'));
  els.add.type = 'button';
  els.add.addEventListener('click', () => (entities.get(target)?.task ? newSubtask(target) : newTaskFor(target)));
  taskTabEl.replaceChildren(els.list, els.add);
}

// The subtasks of the target shown, then the tasks that link to it, each as
// the board orders them: the open ones by due date, then the done ones, the
// last done first. A task makes subtasks, a subtask none. A row
// selects its task; one that is pressed stays until its click has run
// (`drawRows`).
function renderTaskList() {
  const target = tasksShown?.target;
  if (!target) return;
  const { from, subtasks } = linksOf(target);
  const own = entities.get(target);
  tasksShown.els.add.textContent = own?.task ? t('task.add_subtask') : t('task.add');
  tasksShown.els.add.hidden = Boolean(own?.task) && !takesSubtasks(own);
  const done = doc => doc.task.status === 'done';
  const ordered = ids => {
    const tasks = ids.map(id => entities.get(id)).filter(doc => doc?.task);
    return [...tasks.filter(doc => !done(doc)).sort(byDue), ...tasks.filter(done).sort(byDoneDesc)];
  };
  const today = dayStart(timeNow());
  const rows = [...ordered(subtasks), ...ordered(from.filter(id => !subtasks.includes(id)))].map(doc => {
    const row = linkedRow(doc.doc_id, { key: doc.doc_id, meta: taskWhen(doc, done(doc), today) ?? newEl('span', 'meta') });
    row.classList.toggle('linked__row--done', done(doc));
    return [doc.doc_id, row];
  });
  drawRows(tasksShown.els.list, rows.length ? rows : [['', newEl('div', 'meta linked__none', takesSubtasks(own) ? t('task.no_subtasks') : t('task.none'))]], renderTaskList);
}

// A new task for `target` ('' for nothing shown): linked to it, in its
// topics, else the sidebar's (`topicsFor`), its card over the target's,
// which shows again once the task's is left.
function newTaskFor(target, prefill = {}) {
  makeNew('task', { linked_to: target, topics: topicsFor(target), beside: Boolean(target), ...prefill });
}

// A new subtask of the task `parent`, in its topics, its card over the
// parent's.
function newSubtask(parent) {
  makeNew('task', { subtask_of: parent, topics: topicsFor(parent), beside: true });
}

// An assistant reply's "+ Task from this" (the `task.with` action): a task
// for what the panel shows, or for nothing, in `topics`, those the chat itself
// is about; the reply's `html` is its body; `personal` (a reply showing
// personal values) makes it `masked`. The conversation stays where it is.
function newTaskWith(html, personal = false, topics = null) {
  newTaskFor(topics ? null : contextTarget(store.getState()),
    { html, ...(personal && { classification: 'masked' }), ...(topics && { topics }) });
}
registerAction({ id: 'task.with', title: t('new.task_with'), run: newTaskWith });
