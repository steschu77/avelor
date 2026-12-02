// New: a menu of the types the app makes -- at the vault panel's New, or
// Ctrl+N -- each a draft card in the side panel (model/drafts.js,
// panel.md#draft), a draft kept from before offered first; and the Tasks
// tab of the panel's context column, the tasks linked to what the panel
// shows (a card's Task button opens it), whose + Task makes a task linked
// to it as a draft card. "+ Task from this" of an assistant reply runs the
// `task.with` action (`openTaskWith`).

import { $, accEl, oncePerFrame } from '../core/dom.js';
import { dayStart, localDay } from '../core/format.js';
import { registerAction, runAction } from '../core/actions.js';
import { t } from '../core/text.js';
import { store, vaultOpen } from '../model/state.js';
import { changeDraft, currentDraft, draftBack, openDraft, showDraft } from '../model/drafts.js';
import { entities, projectsFor } from '../model/entities.js';
import { docIcon } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { contextTarget, registerContextTab, shownContextTab } from './context.js';
import { byDoneDesc, byDue, taskWhen } from './dashboard/cards.js';
import { linkedRow } from './linked.js';
import { linksOf } from './panel/panel.js';
import { askForVault } from './welcome.js';

// The types New makes: their derived kind, what Go to calls it (`command`,
// `also`), the folder the host writes them into (shown only; av-vault's
// `schema::layout` decides), and how their title is asked for: the draft
// card's (features/panel/draft.js).
export const NEW_TYPES = [
  {
    kind: 'document', name: t('kind.document'), command: t('new.document'), also: t('new.document_also'), folder: 'Documents', label: t('new.label.title'), hint: t('new.label.title'),
    missing: t('new.enter_title'), create: t('new.create.document'), createTitle: t('new.create_title.document'),
  },
  {
    kind: 'task', name: t('kind.task'), command: t('new.task'), folder: 'Tasks', label: t('new.label.title'), hint: t('new.hint.task'),
    missing: t('new.enter_title'), create: t('new.create.task'), createTitle: t('new.create_title.task'),
  },
  {
    kind: 'event', name: t('kind.event'), command: t('day.new_event'), folder: 'Calendar\\Created Here', label: t('new.label.title'), hint: t('new.label.title'),
    missing: t('new.enter_title'), create: t('new.create.event'), createTitle: t('new.create_title.event'),
  },
  {
    kind: 'contact', name: t('kind.contact'), command: t('new.contact'), also: t('new.contact_also'), folder: 'Contacts', label: t('docs.name'), hint: t('docs.name'),
    missing: t('new.enter_name'), create: t('new.create.contact'), createTitle: t('new.create_title.contact'),
  },
  {
    kind: 'list', name: t('kind.list'), command: t('new.list'), folder: 'Lists', label: t('new.label.title'), hint: t('new.hint.list'),
    missing: t('new.enter_title'), create: t('new.create.list'), createTitle: t('new.create_title.list'),
  },
  {
    kind: 'record', name: t('kind.record'), command: t('new.record'), folder: 'Records', label: t('new.label.title'), hint: t('new.label.title'),
    missing: t('new.enter_title'), create: t('new.create.record'), createTitle: t('new.create_title.record'),
  },
];

function newTypeIcon(type) {
  return docIcon({ kind: type.kind, type: type.kind === 'document' ? 'note' : null });
}

// ----------------------------------------------------------------------------
// the menu

registerAction({
  id: 'new', group: 'new', title: t('new.menu'), icon: '#i-add', shortcut: 'Ctrl+N',
  run: anchor => (vaultOpen() ? showNewMenu(anchor ?? $('new-item')) : askForVault()),
});
for (const type of NEW_TYPES) {
  registerAction({
    id: `new.a_${type.kind}`, group: 'new', title: type.command, icon: newTypeIcon(type), also: type.also,
    when: vaultOpen,
    run: () => openDraft(type.kind),
  });
}

// New event on the day `day` (the day view's, features/panel/panel.js).
registerAction({
  id: 'new.event',
  when: vaultOpen,
  run: day => openDraft('event', { day: localDay(day) }),
});

// The types as a menu's items, each a draft card in the side panel
// (model/drafts.js); `prefill`: the draft's (`openDraft`), a project's New
// here its project (features/projects.js).
export function newTypeItems(prefill = {}) {
  return NEW_TYPES.map(type => ({
    label: type.name,
    icon: newTypeIcon(type),
    hint: type.folder.split('\\')[0],
    run: () => openDraft(type.kind, prefill),
  }));
}

// The types at `anchor`; a kept draft first, shown again.
function showNewMenu(anchor) {
  const items = newTypeItems();
  const kept = currentDraft();
  if (kept) items.unshift({ label: t('draft.back', { title: kept.title || t('untitled') }), icon: docIcon(kept), run: showDraft });
  showMenu(anchor, items, { head: t('new.head') });
}

// ----------------------------------------------------------------------------
// the Tasks tab: the tasks linked to what the panel shows, and + Task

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
store.subscribe([state => state.entities_rev, state => state.threads_rev], scheduleTaskList);

// Show the tasks of what the panel shows; the same target's part stays as
// it is (and keeps the focus), only its list is built again. `focus`:
// + Task takes it.
function renderTaskTab(focus = false) {
  const target = contextTarget(store.getState());
  if (tasksShown?.target !== target) buildTaskTab(target);
  renderTaskList();
  if (focus) tasksShown.els.add?.focus({ preventScroll: true });
}

// The part of `target` ('' for nothing shown): its list and + Task.
function buildTaskTab(target) {
  tasksShown = { target, els: {} };
  if (!target) {
    taskTabEl.replaceChildren(accEl('div', 'note', t('task.select_hint')));
    return;
  }
  const els = tasksShown.els;
  els.list = accEl('div');
  els.add = accEl('button', 'tool label tasks__add', t('task.add'));
  els.add.type = 'button';
  els.add.addEventListener('click', () => openTaskDraft(target));
  taskTabEl.replaceChildren(els.list, els.add);
}

// The tasks that link to the target shown, as the board orders them: the
// open ones by due date, then the done ones, the last done first. A row
// selects its task.
function renderTaskList() {
  const target = tasksShown?.target;
  if (!target) return;
  const tasks = linksOf(target).from.map(id => entities.get(id)).filter(doc => doc?.task);
  const done = doc => doc.task.status === 'done';
  const today = dayStart(new Date());
  const rows = [...tasks.filter(doc => !done(doc)).sort(byDue), ...tasks.filter(done).sort(byDoneDesc)].map(doc => {
    const row = linkedRow(doc.doc_id, { meta: taskWhen(doc, done(doc), today) ?? accEl('span', 'meta') });
    row.classList.toggle('linked__row--done', done(doc));
    return row;
  });
  tasksShown.els.list.replaceChildren(...(rows.length ? rows : [accEl('div', 'meta linked__none', t('task.none'))]));
}

// A task for `target` ('' for nothing shown) as a draft card
// (panel.md#draft): linked to it, in its projects, else the sidebar's
// (`projectsFor`), Create going back to it. A task draft kept for it shows
// again instead. `html` (an assistant reply's) goes below its body;
// `personal` makes it `masked`.
function openTaskDraft(target, { html = '', personal = false } = {}) {
  if (currentDraft()?.kind === 'task' && draftBack() === target) {
    showDraft();
    if (html) runAction('draft.add_body', html);
  } else {
    openDraft('task', { linked_to: target || null, projects: projectsFor(target), back: target, html });
  }
  if (personal) changeDraft({ fields: { classification: 'masked' } });
}

// An assistant reply's "+ Task from this" (features/assistant/assistant.js,
// the `task.with` action): a task for what the panel shows, the reply's
// `html` in its body; `personal` (a reply showing personal values) makes
// it `masked`. The conversation stays beside the draft.
function openTaskWith(html, personal = false) {
  openTaskDraft(contextTarget(store.getState()), { html, personal });
}
registerAction({ id: 'task.with', title: t('new.task_with'), run: openTaskWith });
