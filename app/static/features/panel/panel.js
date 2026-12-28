// The side panel's one renderer, `renderPanel` (panel.md#panel-state), and
// its cards (panel.md#cards). Structural edits are host round trips that
// end in a published selection (panel.md#structural-edits); the requests
// are model/structure.js's, a card's actions and menu
// features/panel/card-menu.js's, what a card shows of its entity
// features/panel/details.js's.
// app.js reaches into `msgControllers` for the cards' dirty dots, and
// features/header.js leaves edit mode; autosave lives in
// model/documents.js and covers every editor in edit mode.

import { registerAction, runAction } from '../../core/actions.js';
import { newGroup } from '../../core/rpc.js';
import { $, accEl, oncePerFrame } from '../../core/dom.js';
import { placeChildren } from '../../core/dom.js';
import { pressable } from '../../core/dom.js';
import { titled } from '../../core/dom.js';
import { compareText } from '../../core/format.js';
import { parseDate } from '../../core/format.js';
import { DAY_LONG_MONTH_YEAR, WEEKDAY_LONG, dayStart, relativeDay } from '../../core/format.js';
import { fileSize } from '../../core/format.js';
import { t } from '../../core/text.js';
import { createEditor } from '../../editor/editor.js';
import { store } from '../../model/state.js';
import { entities, knownThreads, threadMembers, threads } from '../../model/entities.js';
import { projects, projectsInOrder, threadProjects } from '../../model/entities.js';
import { entityById, getMeta } from '../../model/entities.js';
import { assistantConversations, isAiConversation, parseContact } from '../../model/entities.js';
import { dayOccurrences, dayTasks, googleLocked } from '../../model/calendar.js';
import { bindDocContent } from '../../model/documents.js';
import { editorRoots, isDirty, onEdited, onTicked, trySave } from '../../model/documents.js';
import { beginEditSession, endEditSession, reportEditing } from '../../model/documents.js';
import { titleHint } from '../../model/new-entry.js';
import { contactTypeName } from '../../model/people.js';
import { panelMode, setDayListed } from '../../model/selection.js';
import { structureCall } from '../../model/structure.js';
import {
  joinProjectLocal, leaveProjectLocal, setLinkLocal, setLabelsLocal,
} from '../../model/structure.js';
import { createThreadLocal, joinThreadLocal } from '../../model/structure.js';
import { selectionWithout, setTitleLocal } from '../../model/structure.js';
import { routeSpot } from '../../model/trip.js';
import { docIcon, fileIcon, iconEl } from '../../ui/icons.js';
import { KIND_ICONS } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { informUndoable } from '../../ui/statusbar.js';
import { createEditorToolbar } from '../../ui/toolbar.js';
import { drawRows, editTextInPlace, penButton } from '../../ui/field.js';
import {
  MEMBER_DRAG, attachDropZone, endDragPreview, startDragPreview,
} from '../../ui/dropzone.js';
import { openLink, openOriginal, selectTransaction, selectDocument } from '../selection.js';
import { selectById } from '../selection.js';
import { documentsIfCalendar } from '../selection.js';
import { cardActions, cardMenu, renderCardActions } from './card-menu.js';
import { photoButton, renderPhotoButton } from './contact-photo.js';
import { taskTag } from './details.js';
import { renderCardDetails } from './details.js';

export const msgControllers = new Map(); // doc_id -> controller
let activeEditId = null; // the one card currently in edit mode, or null

let renderedThreadId = null;
let renderedMembers = []; // entities entries, in thread order, as currently rendered
let renderedDocId = null; // the standalone entity shown in #doc-content, or null
let renderedDay = null; // the day shown in the day view, or null
let renderedDayIds = []; // the entities it lists (cards and rows), in order
const dayRows = new Map(); // doc_id -> the row of a task it lists, not opened
let renderedLeg = []; // the parts of the leg shown, in their order on the route
let renderedNew = null; // the new entity whose card covers the rest, or null
let renderedRev = -1; // the `threads_rev` the current cards were built for
let focusedDocId = null; // the card currently marked aria-selected

const threadIconEl = $('thread-icon');
const threadPathEl = $('thread-path');
const threadTitleEl = $('thread-title');
const threadRenameBtn = $('thread-rename-btn');
const threadProjectEl = $('thread-project');
const threadMessagesEl = $('thread-messages');
const docContentEl = $('doc-content');
const dayWeekdayEl = $('day-weekday');
// New event on the day shown (`new.event`, features/new.js)
$('day-new-event').addEventListener('click', () => runAction('new.event', renderedDay));
const dayTitleEl = $('day-title');
const dayCardsEl = $('day-cards');
const panelDocViewEl = $('panel-doc-view');
const panelNewViewEl = $('panel-new-view');
const panelDayViewEl = $('panel-day-view');
const panelThreadViewEl = $('panel-thread-view');
const panelTransactionViewEl = $('panel-transaction-view');
const panelLegViewEl = $('panel-leg-view');
const legSubEl = $('leg-sub');
const legTitleEl = $('leg-title');
const legCardsEl = $('leg-cards');
let dayEmptyEl = null; // the day view's note for a day without anything, built once
let dayDueHeadEl = null; // the heads of its tasks due, and of today's overdue ones
let dayOverdueHeadEl = null;

// ----------------------------------------------------------------------------
// The panel's two drop zones: panel.md#structural-edits. Members are
// ordered by date, so there is no drop position to pick.
attachDropZone(threadMessagesEl, doc_id => {
  if (renderedThreadId) joinThreadLocal(doc_id, renderedThreadId);
});

attachDropZone(docContentEl, doc_id => {
  if (renderedDocId) createThreadLocal(renderedDocId, doc_id);
});

// The thread header's pen renames the thread shown (`renameEntity`), and
// so does a click on its title (ui.md#the-pen).
threadRenameBtn.addEventListener('click', () => {
  if (renderedThreadId) renameEntity(renderedThreadId, threadTitleEl);
});
threadTitleEl.addEventListener('click', () => {
  if (renderedThreadId && !threadRenameBtn.hidden && !threadTitleEl.hasAttribute('contenteditable')) {
    renameEntity(renderedThreadId, threadTitleEl);
  }
});

// F2's in the panel (features/header.js): rename the card that has the
// focus, else the selected one, else the thread shown, where the host can
// write it; false if there is none or the panel is closed.
export function renameSelected() {
  const state = store.getState();
  if (state.panel_size === 'closed') return false;
  const focused = [...msgControllers.values()].find(c => c.card.contains(document.activeElement));
  const controller = focused ?? msgControllers.get(state.selected_new ?? state.selected_entity);
  if (controller && !controller.renameBtn.hidden) {
    renameEntity(controller.doc_id, controller.titleEl);
    return true;
  }
  if (renderedThreadId && state.selected_thread === renderedThreadId && !threadRenameBtn.hidden) {
    renameEntity(renderedThreadId, threadTitleEl);
    return true;
  }
  return false;
}

// ----------------------------------------------------------------------------
// Deletes `doc_id` (its card's Delete), shown in `thread_id` or
// standalone (null): the host moves its file to `.trash` and dissolves any
// thread it leaves with fewer than two members. A card being edited is
// saved first -- the save reaches the host before the delete, and if the
// delete fails, no edit is lost. The delete is said with Undo, which shows
// the entity again (`documents.show_made`).
function deleteEntityLocal(doc_id, thread_id) {
  if (!entities.has(doc_id)) return;
  if (activeEditId === doc_id) setMessageEditMode(doc_id, false);
  const title = entities.get(doc_id).title || t('untitled');
  const group = newGroup('delete');
  structureCall('delete_entity', { id: doc_id }, selectionWithout(doc_id, thread_id), group).then(() =>
    informUndoable(t('undo.delete_entity', { title }), group, { after: () => runAction('documents.show_made', doc_id) }));
}

// ----------------------------------------------------------------------------
// Fill `row` with the projects and labels of the card `doc_id`, as
// `projectChips` and `labelChips`, then the "+" that adds either
// (`addChip`); hidden for an entity in no project and without labels that
// can't get any. One that is pressed stays until its click has run
// (`drawRows`).
function renderCardChips(doc_id, row) {
  const doc = entities.get(doc_id);
  if (!doc) return;
  const { projects: projectIds = [], labels = [], writable } = doc;
  const chips = [
    ...projectChips(projectIds, writable ? project_id => leaveProjectLocal(doc_id, project_id) : null),
    ...labelChips(labels, writable ? next => setLabelsLocal(doc_id, next) : null),
  ];
  if (writable) {
    chips.push(addChip({ projects: projectIds, labels }, {
      onJoin: project_id => joinProjectLocal(doc_id, project_id),
      onAddLabel: label => setLabelsLocal(doc_id, [...labels, label]),
    }));
  }
  drawRows(row, chips.map(chip => [`${chip.dataset.project ?? ''}\n${chip.textContent}`, chip]), () => renderCardChips(doc_id, row));
  row.hidden = !chips.length;
}

// The projects `project_ids` as chips, each with an x that calls
// `onRemove(project_id)` -- no x without it (an entity the host can't
// write). Projects not in the vault are left out. `renameProjectChips`
// keeps the names in the panel current. The card's and the thread's.
export function projectChips(project_ids, onRemove) {
  return project_ids.filter(project_id => projects.has(project_id)).map(project_id => {
    const chip = accEl('span', 'chip');
    chip.dataset.project = project_id;
    const name = accEl('span', '', projects.get(project_id).name);
    chip.append(name);
    if (onRemove) {
      const remove = accEl('button', 'chip__remove', '\u00d7');
      remove.type = 'button';
      titled(remove, t('panel.remove_project'));
      remove.addEventListener('click', () => onRemove(project_id));
      chip.append(remove);
    }
    return chip;
  });
}

// A project was renamed: its chips in the panel take the new name, without
// rebuilding the cards (and their editors).
function renameProjectChips() {
  for (const chip of document.querySelectorAll('#panel .chip[data-project]')) {
    const name = projects.get(chip.dataset.project)?.name;
    if (name !== undefined) chip.firstElementChild.textContent = name;
  }
}

// ----------------------------------------------------------------------------
// Labels as chips, each with an x that calls `onChange(labels)` with
// the label removed -- no x without it; `removeTitle(label)` titles the x.
// The card's and the lens header's (the active label filter,
// features/header.js).
export function labelChips(labels, onChange, removeTitle = label => t('panel.remove_label', { label })) {
  return labels.map(label => {
    const chip = accEl('span', 'chip chip--label', label);
    if (onChange) {
      const remove = accEl('button', 'chip__remove', '\u00d7');
      remove.type = 'button';
      titled(remove, removeTitle(label));
      remove.addEventListener('click', () => onChange(labels.filter(t => t !== label)));
      chip.append(remove);
    }
    return chip;
  });
}

const STAR_ICON = '#i-star-filled';

// The "+" chip after a row of project and label chips. It opens a menu with
// a filter: the active projects, starred first (none without `onJoin`), and
// the labels in use -- but those in `has` ({ projects, labels }) -- and "New
// label" for a text that names none. A pick calls `onJoin(project_id)` or
// `onAddLabel(label)`. The card's, New recurring payment's and a project's
// own labels' (features/header.js).
export function addChip(has, { onJoin = null, onAddLabel }) {
  const add = accEl('button', 'chip chip--action', '+');
  add.type = 'button';
  add.dataset.focusKey = 'chip-add';
  titled(add, onJoin ? t('panel.add_project_label') : t('panel.add_label'));
  add.addEventListener('click', () => {
    const projectItems = !onJoin ? [] : projectsInOrder()
      .filter(p => !p.archived && !has.projects.includes(p.id))
      .map(p => ({ label: p.name, icon: p.starred ? STAR_ICON : '', run: () => onJoin(p.id) }));
    const used = new Set();
    for (const doc of entities.values()) for (const label of doc.labels ?? []) used.add(label);
    const labelItems = [...used].filter(label => !has.labels.includes(label)).sort(compareText)
      .map(label => ({ label: label, run: () => onAddLabel(label) }));
    const known = new Set([...used, ...has.labels].map(label => label.toLowerCase()));
    const newLabel = text => known.has(text.toLowerCase())
      ? []
      : [{ label: t('panel.new_label', { label: text }), run: () => onAddLabel(text) }];
    const projectHead = onJoin ? [{ head: t('sidebar.projects') }, ...projectItems] : [];
    showMenu(add, [...projectHead, { head: t('panel.labels') }, ...labelItems],
      { filter: { placeholder: t('panel.filter_or_label'), extra: newLabel } });
  });
  return add;
}

// ----------------------------------------------------------------------------
// Links (vault.md#metadata): an entity's one
// `linked-to`, and the other side, derived -- the entities and threads
// whose `linked-to` names it, and the transactions that do. Shown on
// the card (`renderCardLinks`) and in the Linked tab (features/linked.js).

// The entity, thread or project `id` as a link shows it: its title and
// icon; null if it isn't in the vault.
export function linkTarget(id) {
  const doc = entityById(id);
  if (doc) return { title: doc.title, icon: docIcon(doc), date: doc.date };
  const thread = threads.get(id);
  if (thread) return { title: thread.title, icon: KIND_ICONS.thread.icon, date: parseDate(thread.date) };
  const project = projects.get(id);
  if (project) return { title: project.name, icon: KIND_ICONS.project.icon, date: undefined };
  return null;
}

// The links of `id`: `to`, the one it links to (null if none, or not in the
// vault); `from`, the ids of the entities and threads that link to it,
// newest first; `items`, the transactions that do, as `{ doc_id, transaction,
// title }`: their statement, the transaction's id and title.
export function linksOf(id) {
  const holder = entities.get(id) ?? threads.get(id);
  // A link to a merged contact is one to the contact it was merged into.
  const named = to => entityById(to)?.doc_id ?? to;
  const to = holder?.linked_to && linkTarget(holder.linked_to) ? named(holder.linked_to) : null;
  const from = [];
  const items = [];
  for (const doc of [...entities.values(), ...threads.values()]) {
    if (named(doc.linked_to) === id) from.push(doc.id);
    for (const item of doc.statement?.transactions ?? []) {
      if (named(item['linked-to']) === id) items.push({ doc_id: doc.id, transaction: item.id ?? null, title: item.title ?? '' });
    }
  }
  const time = id => entities.get(id)?.date?.getTime() ?? 0;
  from.sort((a, b) => time(b) - time(a));
  return { to, from, items };
}

// A link to `id` as a chip: an arrow for its direction (`incoming`: `id`
// links here; `pair`: a transfer's other half, `id` its account), its icon
// and title -- `label` instead of the title, for a transaction -- which select
// it (`onSelect` instead, a transaction's), and an x that calls `onRemove` (none
// without it). The card's, a transaction's, a recurring payment's occurrences'
// and the Bank lens's.
export function linkChip(id, { incoming = false, pair = false, label = null, onSelect = null, onRemove = null } = {}) {
  const target = linkTarget(id);
  const title = label ?? (target?.title || t('untitled'));
  const chip = accEl('span', 'chip chip--link');
  chip.title = pair ? t('panel.transfer_half')
    : incoming ? t('panel.linked_from', { title }) : t('panel.links_to', { title });
  const name = accEl('button', 'chip__name', title);
  name.type = 'button';
  name.addEventListener('click', onSelect ?? (() => selectById(id)));
  const icon = iconEl(target?.icon ?? '');
  chip.append(pair ? '\u21c4' : incoming ? '\u2190' : '\u2192', icon, name);
  if (onRemove) {
    const remove = accEl('button', 'chip__remove', '\u00d7');
    remove.type = 'button';
    titled(remove, t('panel.unlink'));
    remove.addEventListener('click', onRemove);
    chip.append(remove);
  }
  return chip;
}

// The other half of a transfer, `pair` (`pairOf`, model/bank.js), as a chip
// of its account that selects that half. The Bank lens's and a transaction's.
export function pairChip(pair) {
  return linkChip(pair.account?.id ?? null, {
    pair: true,
    label: pair.account?.title || t('untitled'),
    onSelect: () => selectTransaction(pair.statement.doc_id, pair.transaction.id),
  });
}

// Fill `row` with the links of the card `doc_id`, as `linkChip`s: the one
// it links to, then those linking to it -- but the conversations about it, which
// the Conversation tab lists, and its attachments, which have a block of
// their own (`renderCardAttachments`). An x where the entity holding the
// link can be written; none on a transaction, whose chip selects it. The row is
// hidden while empty.
function renderCardLinks(doc_id, row) {
  const { to, from, items } = linksOf(doc_id);
  const writable = id => (entities.get(id) ?? threads.get(id))?.writable;
  const chips = [];
  if (to) {
    chips.push(linkChip(to, { onRemove: writable(doc_id) ? () => setLinkLocal(doc_id, null) : null }));
  }
  for (const id of from) {
    const doc = entities.get(id);
    if (isAiConversation(doc) || doc?.document?.original) continue;
    chips.push(linkChip(id, { incoming: true, onRemove: writable(id) ? () => setLinkLocal(id, null) : null }));
  }
  for (const item of items) {
    chips.push(linkChip(item.doc_id, {
      incoming: true,
      label: item.title || linkTarget(item.doc_id)?.title,
      onSelect: item.transaction ? () => selectTransaction(item.doc_id, item.transaction) : null,
    }));
  }
  row.replaceChildren(...chips);
  row.hidden = !chips.length;
}

// Fill `block` with the attachments of the card `doc_id`: the documents
// linked to it that stand for a file (`document.original`, vault.md#document;
// an email's attachments), a row each with its type's icon, its title, which
// selects it, its size (and "encrypted" for an encrypted PDF), and Open; a
// double-click on the row opens it too
// (`openOriginal`). The block is hidden while there are none.
function renderCardAttachments(doc_id, block) {
  const rows = [];
  for (const id of linksOf(doc_id).from) {
    const doc = entities.get(id);
    const original = doc?.document?.original;
    if (!original) continue;
    const name = original.name ?? original.file ?? '';
    const row = accEl('div', 'msg__attachment');
    row.title = t('panel.double_click_open', { name });
    const title = accEl('button', 'chip__name row-title', doc.title || name);
    title.type = 'button';
    title.addEventListener('click', () => selectById(id));
    const open = accEl('button', 'icon-btn icon-btn--quiet');
    open.type = 'button';
    open.title = t('file.open');
    open.append(iconEl('#i-open'));
    open.addEventListener('click', () => openOriginal(id));
    const facts = [original.size != null ? fileSize(original.size) : '', original.encrypted ? t('file.encrypted') : ''];
    const size = accEl('span', 'meta', facts.filter(Boolean).join(' \u00b7 '));
    row.append(iconEl(fileIcon(name)), title, size, open);
    row.addEventListener('dblclick', e => {
      if (!e.target.closest('button')) openOriginal(id);
    });
    rows.push(row);
  }
  block.replaceChildren(...rows);
  block.hidden = !rows.length;
}

// The blocks other modules add to every card (a recurring payment's,
// features/panel/recurring-payment.js): `place` is `head` (after the head), `details`
// (after the details) or `parts` (before the editing toolbar and the notes: a
// contact's ID documents, features/panel/id-documents.js), `className` the
// block's; `render(doc, redraw)` gives its rows, or null on a card it has
// nothing for, which hides it, `redraw()` drawing it again. A row is an
// element, or `[key, element]` where it may be typed in, so it is known
// again when its place changes. Drawn with the card, and again with its
// chips, as the details but for the row that is typed in (`drawRows`).
const cardBlocks = [];

export function registerCardBlock(place, className, render) {
  cardBlocks.push({ place, className, render });
}

// The block `el` filled for `doc` by `render`, or hidden.
function fillCardBlock(el, render, doc) {
  const redraw = () => fillCardBlock(el, render, entities.get(doc?.doc_id) ?? doc);
  const rows = render(doc, redraw);
  el.hidden = !rows;
  drawRows(el, (rows ?? []).map((row, i) => (Array.isArray(row) ? row : [i, row])), redraw);
}

// The card's elements of the blocks at `place`, filled for `doc`.
function cardBlocksAt(place, doc) {
  return cardBlocks.filter(block => block.place === place).map(({ className, render }) => {
    const el = accEl('div', className);
    fillCardBlock(el, render, doc);
    return { el, render };
  });
}

// The cards' heads, event details, chips, links, attachments and threads
// lines follow every entity change -- a task made for the card, a title changed,
// an event synced, a thread restored, an attachment saved -- without
// rebuilding the cards (and their editors); subscribed below.
const refreshCardChips = oncePerFrame(() => {
  renderThreadProjects();
  for (const controller of msgControllers.values()) {
    renderCardHead(controller);
    for (const { el, render } of controller.blocks) fillCardBlock(el, render, entities.get(controller.doc_id));
    renderCardDetails(controller.detailsEl, entities.get(controller.doc_id), controller.occurrence);
    renderCardChips(controller.doc_id, controller.chipsEl);
    renderCardLinks(controller.doc_id, controller.linksEl);
    renderCardAttachments(controller.doc_id, controller.attachmentsEl);
    renderCardThreads(controller.doc_id, controller.threadsEl);
    renderCardChat(controller);
  }
});

// The card's Ask, marked with a dot while conversations are linked to its
// entity (`assistantConversations`, model/entities.js; the email analysis
// writes one), and titled with how many.
function renderCardChat(controller) {
  const count = assistantConversations(controller.doc_id).length;
  controller.chatBtn.toggleAttribute('data-conversations', count > 0);
  if (count) controller.chatBtn.title = t('panel.chat_count', { n: count });
  else controller.chatBtn.removeAttribute('title');
}

// A card's icon and title as its entity has them now (a document's icon
// is its type's, a contact's its face, a button for its photo:
// features/panel/contact-photo.js; its type in words after the title); a
// day card's title is its occurrence's if Google gave it
// another. A title being renamed keeps what is typed; an empty one says
// "Untitled", and what it is for while it is typed (css/areas/panel.css).
// The pen is hidden for an entity the host can't write, and for an
// occurrence's own title, which isn't the recurring event's to rename.
function renderCardHead(controller) {
  const doc = entities.get(controller.doc_id);
  if (!doc) return;
  const ownTitle = controller.occurrence?.exception?.title;
  if (!controller.titleEl.hasAttribute('contenteditable')) {
    controller.titleEl.textContent = ownTitle ?? doc.title ?? '';
  }
  controller.titleEl.dataset.empty = t('untitled');
  controller.titleEl.dataset.hint = titleHint(doc.kind);
  controller.iconEl.firstChild.setAttribute('href', docIcon(doc));
  renderPhotoButton(controller.photoBtn, doc);
  controller.iconEl.toggleAttribute('hidden', doc.kind === 'contact');
  controller.typeEl.textContent = doc.contact ? contactTypeName(doc) : '';
  controller.typeEl.hidden = !doc.contact;
  renderCardActions(controller, doc, ownTitle ?? doc.title);
  controller.renameBtn.hidden = !doc.writable || ownTitle !== undefined || googleLocked(doc);
}

// Rename `id` -- a card's entity, or the thread shown -- in place in
// `titleEl` (`editTextInPlace`); the host writes the title (an empty one
// removes it) and pushes the entity back. The selection stays. `focus`: the
// options the title is focused with.
function renameEntity(id, titleEl, focus) {
  const current = () => (entities.get(id) ?? threads.get(id))?.title ?? '';
  editTextInPlace(titleEl, current, title => setTitleLocal(id, title), focus);
}

// ----------------------------------------------------------------------------
// Threads (panel.md#thread-switch): an entity in more than one thread of
// the vault has a line of them in its card's head. The one shown is marked;
// a click on another shows that one, with the entity still selected.

// Fill `line` with the threads of the card `doc_id` as chips, in the order
// of its `threads`; hidden unless there are two or more.
function renderCardThreads(doc_id, line) {
  const ids = knownThreads(entities.get(doc_id));
  line.hidden = ids.length < 2;
  if (line.hidden) {
    line.replaceChildren();
    return;
  }
  const label = accEl('span', 'label', t('panel.threads'));
  line.replaceChildren(label, ...ids.map(thread_id => threadChip(doc_id, thread_id)));
}

// The thread `thread_id` of the card `doc_id` as a chip: its icon and
// title, marked if it is the one shown, else a button that shows it.
function threadChip(doc_id, thread_id) {
  const chip = accEl('span', 'chip');
  const icon = iconEl(KIND_ICONS.thread.icon);
  const title = threads.get(thread_id)?.title || t('untitled');
  if (thread_id === renderedThreadId) {
    chip.setAttribute('aria-current', 'true');
    chip.title = t('panel.thread_shown');
    chip.append(icon, title);
    return chip;
  }
  const name = accEl('button', 'chip__name', title);
  name.type = 'button';
  name.title = t('panel.show_thread');
  name.addEventListener('click', () => switchThread(doc_id, thread_id));
  chip.append(icon, name);
  return chip;
}

// Show `doc_id` in its thread `thread_id`: `renderPanel` rebuilds the panel
// for that thread, with the card focused and scrolled to -- in the
// Documents lens, if the calendar showed it in its day.
function switchThread(doc_id, thread_id) {
  store.setState({
    ...documentsIfCalendar(), selected_entity: doc_id, selected_thread: thread_id, selected_transaction: null, selected_leg: null,
  });
}

// ----------------------------------------------------------------------------
// What the panel shows of the selection `state`: for an AI conversation,
// the entity or thread it is linked to, which the assistant beside it opens
// it with (assistant.md#conversations); one linked to nothing, its own card.
function aboutConversation(state) {
  const doc = entities.get(state.selected_entity);
  if (!isAiConversation(doc) || !doc.linked_to) return state;
  const linked = entityById(doc.linked_to);
  if (linked) return { ...state, selected_entity: linked.doc_id, selected_thread: null };
  if (threads.has(doc.linked_to)) return { ...state, selected_entity: null, selected_thread: doc.linked_to };
  return state;
}

// ----------------------------------------------------------------------------
// The one panel renderer, subscribed below: panel.md#panel-state. A
// transaction's card renders itself (features/panel/transaction.js).
function renderPanel(selected) {
  const state = aboutConversation(selected);
  const mode = panelMode(state);
  if (renderedNew && (mode !== 'new' || renderedNew !== state.selected_new)) dropNewCard();
  panelNewViewEl.hidden = mode !== 'new';
  panelDayViewEl.hidden = mode !== 'day';
  panelThreadViewEl.hidden = mode !== 'thread';
  panelTransactionViewEl.hidden = mode !== 'transaction';
  panelLegViewEl.hidden = mode !== 'leg';
  panelDocViewEl.hidden = mode === 'day' || mode === 'thread' || mode === 'transaction' || mode === 'leg' || mode === 'new';

  const stale = state.threads_rev !== renderedRev;

  if (mode === 'new') {
    if (!renderedNew) renderNewCard(entities.get(state.selected_new));
  } else if (mode === 'day') {
    const day = state.selected_day ?? dayStart(new Date());
    if (renderedDay?.getTime() !== day.getTime()) {
      renderedRev = state.threads_rev;
      renderDay(day);
    } else if (stale) {
      renderedRev = state.threads_rev;
      refreshDay();
    } else if (dayRows.has(state.selected_entity)) {
      refreshDay(); // a task's row selected: it opens into its card
    } else if (state.selected_entity !== focusedDocId) {
      focusMessage(state.selected_entity);
    }
  } else if (mode === 'leg') {
    if (stale || state.selected_leg.join() !== renderedLeg.join()) {
      renderedRev = state.threads_rev;
      renderLeg(state.selected_leg, state.selected_entity);
    } else if (state.selected_entity !== focusedDocId) {
      focusMessage(state.selected_entity);
    }
  } else if (mode === 'thread') {
    if (stale || state.selected_thread !== renderedThreadId) {
      renderedRev = state.threads_rev;
      renderThread(state.selected_thread, state.selected_entity);
    } else if (state.selected_entity !== focusedDocId) {
      focusMessage(state.selected_entity);
    }
  } else if (mode === 'document') {
    if (stale || state.selected_entity !== renderedDocId) {
      renderedRev = state.threads_rev;
      renderDocument(entities.get(state.selected_entity));
    }
  } else if (mode === 'none') {
    if (renderedDocId || renderedThreadId || renderedLeg.length || !docContentEl.querySelector('.empty')) {
      renderedRev = state.threads_rev;
      renderEmpty();
    }
  }
}

// ----------------------------------------------------------------------------
// The card of the new entity `doc` (panel.md#new-entries), over the view it
// covers, whose cards stay as they are: an ordinary one, its title being
// typed -- Enter goes on to the text -- and its text in edit mode. It isn't
// built again until it is left, whatever else changes.
function renderNewCard(doc) {
  const { doc_id } = doc;
  destroyMessageController(doc_id); // the day may list it already
  renderedNew = doc_id;
  let shown = false;
  let begun = false;
  const edit = () => {
    shown = true;
    if (begun || !msgControllers.has(doc_id)) return;
    begun = true;
    if (getMeta(doc_id)?.editable) setMessageEditMode(doc_id, true, false);
  };
  const controller = createMessageController(doc, { onShown: edit });
  if (shown) edit();
  panelNewViewEl.append(controller.card);
  controller.titleEl.addEventListener('keydown', e => {
    if (e.key === 'Enter' && controller.editor.isEditable()) setTimeout(() => controller.editor.focus({ preventScroll: true }));
  });
  reportEditing();
  // The panel may still be opening: a plain focus would scroll to it, and it
  // is inert until every subscriber has heard of the change (`applyInert`,
  // features/layout.js).
  queueMicrotask(() => {
    if (msgControllers.get(doc_id) === controller) renameEntity(doc_id, controller.titleEl, { preventScroll: true });
  });
}

// The new entity's card goes: what is typed in it is saved first, and then
// the host hears that it was left.
function dropNewCard() {
  const doc_id = renderedNew;
  endTyping(doc_id);
  renderedNew = null;
  destroyMessageController(doc_id);
  reportEditing();
  if (renderedDay) renderedRev = -1; // it may list others now (`refreshDay`)
}

// A title or a field being typed in the card `doc_id` is written.
function endTyping(doc_id) {
  const el = document.activeElement;
  if (msgControllers.get(doc_id)?.card.contains(el)) el.blur();
}

// Leave the new entity's card where it shows (Esc, closing the panel or the
// app): untouched, the host takes the entity back and the panel shows what
// it showed before (`forgetNew`, model/new-entry.js); else it stays, its
// card like any other's.
export async function leaveNewCard() {
  const { selected_new } = store.getState();
  if (!selected_new) return;
  endTyping(selected_new);
  setMessageEditMode(selected_new, false);
  await reportEditing(selected_new);
  if (store.getState().selected_new === selected_new) store.setState({ selected_new: null });
}

// ----------------------------------------------------------------------------
// Tears down every rendered card -- its editor, content subscription, and
// save state registration -- and empties the card containers.
function destroyRenderedCards() {
  for (const doc of renderedMembers) destroyMessageController(doc.doc_id);
  if (renderedDocId) destroyMessageController(renderedDocId);
  for (const doc_id of renderedDayIds) destroyMessageController(doc_id);
  for (const doc_id of renderedLeg) destroyMessageController(doc_id);
  docContentEl.replaceChildren();
  threadMessagesEl.replaceChildren();
  dayCardsEl.replaceChildren();
  legCardsEl.replaceChildren();
  focusedDocId = null;

  renderedThreadId = null;
  renderedMembers = [];
  renderedDocId = null;
  renderedDay = null;
  renderedDayIds = [];
  renderedLeg = [];
  setDayListed([]);
  dayRows.clear();
}

// ----------------------------------------------------------------------------
// The empty preview: nothing selected, e.g. right after the shown document
// was deleted. The panel stays open; no card (and no controller) is left.
function renderEmpty() {
  destroyRenderedCards();
  docContentEl.appendChild(emptyNote(KIND_ICONS.document.icon, t('panel.none_selected'), t('panel.select_hint')));
}

// A note in place of cards (`.empty`): an icon, a title and a hint.
function emptyNote(icon, title, hint) {
  const empty = accEl('div', 'empty');

  const iconBox = accEl('div', 'empty__icon');
  iconBox.append(iconEl(icon));
  empty.appendChild(iconBox);

  const titleEl = accEl('div', 'empty__title', title);
  empty.appendChild(titleEl);

  const hintEl = accEl('div', '', hint);
  empty.appendChild(hintEl);

  return empty;
}

// ----------------------------------------------------------------------------
// Rebuilds the thread panel for `threadId` and focuses (and scrolls to)
// `focusDocId`'s card. Only called by renderPanel.
function renderThread(threadId, focusDocId) {
  const thread = threads.get(threadId);
  if (!thread) return;

  threadIconEl.firstChild.setAttribute('href', KIND_ICONS.thread.icon);
  threadPathEl.textContent = thread.path ?? '';
  threadPathEl.title = thread.path ?? '';
  if (!threadTitleEl.hasAttribute('contenteditable')) threadTitleEl.textContent = thread.title ?? '';
  threadRenameBtn.hidden = !thread.writable;
  threadTitleEl.classList.toggle('renamable', Boolean(thread.writable));

  renderMembers(threadId, threadMembers(threadId));
  renderThreadProjects();

  focusMessage(focusDocId);
  scrollIntoView(focusDocId);
}

// The thread view's Project row: its members' projects (vault.md#thread),
// without an x -- a member leaves a project on its own card.
function renderThreadProjects() {
  if (renderedThreadId) threadProjectEl.replaceChildren(...projectChips(threadProjects(renderedThreadId), null));
}

// ----------------------------------------------------------------------------
function renderMembers(thread_id, members) {
  destroyRenderedCards();
  renderedThreadId = thread_id;
  renderedMembers = members;

  for (const doc of members) {
    const controller = createMessageController(doc, { selectable: true, thread: true });
    threadMessagesEl.appendChild(controller.card);
  }
}

// ----------------------------------------------------------------------------
// Rebuilds the day view for `day`: its head, then its events' cards and
// its tasks (`refreshDay`), the selected one focused and scrolled to. Only
// called by renderPanel.
function renderDay(day) {
  destroyRenderedCards();
  renderedDay = day;

  dayWeekdayEl.textContent = WEEKDAY_LONG.format(day);
  dayTitleEl.textContent = DAY_LONG_MONTH_YEAR.format(day);

  refreshDay();
  scrollIntoView(focusedDocId);
}

// ----------------------------------------------------------------------------
// The day view re-keyed: panel.md#the-day-view. Also called once per frame
// while the calendar lens shows (`renderCalendarLens`).
export function refreshDay() {
  if (!renderedDay || renderedNew) return; // covered, it is drawn again after
  const occurrences = dayOccurrences(renderedDay);
  const { due, overdue } = dayTasks(renderedDay);
  const ids = [...occurrences, ...due, ...overdue].map(entry => entry.doc_id);
  for (const doc_id of renderedDayIds) {
    if (ids.includes(doc_id)) continue;
    destroyMessageController(doc_id);
    dayRows.delete(doc_id);
  }
  renderedDayIds = ids;
  setDayListed(ids);

  const cards = occurrences.map(ev => {
    const controller = msgControllers.get(ev.doc_id);
    if (!controller) {
      return createMessageController(entities.get(ev.doc_id), { selectable: true, occurrence: ev }).card;
    }
    controller.occurrence = ev;
    renderCardHead(controller);
    renderCardDetails(controller.detailsEl, entities.get(ev.doc_id), ev);
    return controller.card;
  });

  const { selected_entity } = store.getState();
  const taskEntry = (doc, inOverdue) => {
    if (msgControllers.has(doc.doc_id)) return msgControllers.get(doc.doc_id).card;
    if (doc.doc_id !== selected_entity) return dueRow(doc, inOverdue);
    dayRows.delete(doc.doc_id);
    return createMessageController(doc, { selectable: true }).card;
  };
  dayDueHeadEl ??= dayHead(t('props.due'));
  dayOverdueHeadEl ??= dayHead(t('task.overdue'), t('panel.from_earlier'));
  const entries = [
    ...cards,
    ...(due.length ? [dayDueHeadEl, ...due.map(doc => taskEntry(doc, false))] : []),
    ...(overdue.length ? [dayOverdueHeadEl, ...overdue.map(doc => taskEntry(doc, true))] : []),
  ];
  dayEmptyEl ??= emptyNote(KIND_ICONS.event.icon, t('panel.no_events'), t('panel.nothing_today'));
  placeChildren(dayCardsEl, entries.length ? entries : [dayEmptyEl]);
  focusMessage(selected_entity);
}

// A head over the day's tasks, with an optional note.
function dayHead(title, note) {
  const head = accEl('div', 'section-head', title);
  if (note) head.append(accEl('span', 'section-head__note', note));
  return head;
}

// The row of a task the day lists: its tag, title and, as meta, how long
// ago it was due (under "Overdue") and its assignee. Kept by id, filled
// again on every refresh; a click selects the task, which opens it.
function dueRow(doc, inOverdue) {
  let row = dayRows.get(doc.doc_id);
  if (!row) {
    row = accEl('button', 'tile due-row');
    row.type = 'button';
    const doc_id = doc.doc_id;
    row.addEventListener('click', () => selectDocument(doc_id));
    dayRows.set(doc_id, row);
  }
  const meta = [
    inOverdue ? relativeDay(doc.due) : '',
    doc.task.assignee ? parseContact(doc.task.assignee).name : '',
  ].filter(Boolean).join(' \u00b7 ');
  row.replaceChildren(taskTag(doc), accEl('span', 'row-title', doc.title || t('untitled')));
  if (meta) row.append(accEl('span', 'meta', meta));
  return row;
}

// Scrolls the day view to today's overdue tasks (the grid's count).
export function scrollToOverdue() {
  if (dayOverdueHeadEl?.isConnected) dayOverdueHeadEl.scrollIntoView({ block: 'start', behavior: 'instant' });
}

// ----------------------------------------------------------------------------
// Rebuilds the leg view for the parts `ids` of a trip's leg (`selectLeg`):
// its head ("Leg 1 of 3 \u00b7 via Frankfurt", "Springfield \u2192 Hamburg"), then
// a card per part still in the vault, `focusDocId`'s focused and scrolled
// to. Only called by renderPanel.
function renderLeg(ids, focusDocId) {
  destroyRenderedCards();
  renderedLeg = ids;
  const docs = ids.map(id => entities.get(id)).filter(Boolean);
  const spot = routeSpot(docs[0]);
  const vias = docs.slice(0, -1).map(doc => doc.event?.to).filter(Boolean);
  legSubEl.textContent = [spot ? t('leg.of', { at: spot.index + 1, n: spot.legs }) : t('leg.leg'), vias.length ? t('leg.via', { places: vias.join(', ') }) : '']
    .filter(Boolean).join(' \u00b7 ');
  legTitleEl.textContent = `${docs[0].event?.from || t('leg.somewhere_start')} \u2192 ${docs.at(-1).event?.to || t('leg.somewhere')}`;
  for (const doc of docs) legCardsEl.append(createMessageController(doc, { selectable: true }).card);
  focusMessage(focusDocId);
  scrollIntoView(focusDocId);
}

// ----------------------------------------------------------------------------
// Marks `doc_id`'s card as the selected one, mirroring the table row's own
// [aria-selected]. Scrolling is a separate, explicit action (see call
// sites) -- not every focus should also move the viewport. One-shot/
// non-persistent: a later full re-render (a different thread, or a new
// member) clears it rather than trying to carry it over.
function focusMessage(doc_id) {
  if (focusedDocId && focusedDocId !== doc_id) {
    msgControllers.get(focusedDocId)?.card.setAttribute('aria-selected', 'false');
  }

  const controller = msgControllers.get(doc_id);
  if (!controller) {
    focusedDocId = null;
    return;
  }

  controller.card.setAttribute('aria-selected', 'true');
  focusedDocId = doc_id;
}

// ----------------------------------------------------------------------------
export function scrollIntoView(doc_id) {
  const card = msgControllers.get(doc_id)?.card;
  card?.scrollIntoView({ block: 'center', behavior: 'instant' });
}

// ----------------------------------------------------------------------------
function renderDocument(doc) {
  destroyRenderedCards();
  renderedDocId = doc.doc_id;

  const controller = createMessageController(doc);
  docContentEl.appendChild(controller.card);
}

// ----------------------------------------------------------------------------
// One card: its head with its actions, event details, chips, attachments,
// the editor's toolbar, and its own editor.
// `thread`: a member of the thread shown -- its head drags it out of the
// thread, and its menu takes it out; `selectable`: a click selects its
// entity, which only makes sense with other cards on screen (a thread, a
// day); `occurrence`: a day card's occurrence of its event (`date`, `end`);
// `onShown`: runs once its content shows (`bindDocContent`).
function createMessageController(msg, { selectable = false, thread = false, occurrence = null, onShown = null } = {}) {
  const doc_id = msg.doc_id;

  const card = accEl('div', 'msg');

  const head = accEl('div', 'pane-section pane-section--ruled doc-head');

  const headTitle = accEl('div', 'doc-head__title');
  const kindIconEl = iconEl('');
  const titleEl = accEl('span', 'doc-title');
  const dirtyDot = accEl('span', 'dirty-dot');
  dirtyDot.hidden = !isDirty(doc_id);
  // The pen renames the entity in place (`renameEntity`), shown where
  // `renderCardHead` says so -- like the thread header's.
  const renameBtn = penButton(t('panel.rename'), () => renameEntity(doc_id, titleEl));
  const photoBtn = photoButton(doc_id);
  headTitle.appendChild(photoBtn);
  headTitle.appendChild(kindIconEl);
  headTitle.appendChild(titleEl);
  headTitle.appendChild(dirtyDot);
  headTitle.appendChild(renameBtn);
  const typeEl = accEl('span', 'meta');
  headTitle.appendChild(typeEl);

  head.appendChild(headTitle);

  const threadsEl = accEl('div', 'doc-head__threads');
  renderCardThreads(doc_id, threadsEl);
  head.appendChild(threadsEl);
  const { row: actsEl, chatBtn, deleteBtn, moreBtn } = cardActions(doc_id, head,
    anchor => cardMenu(doc_id, { anchor, thread: thread ? renderedThreadId : null }),
    () => deleteEntityLocal(doc_id, thread ? renderedThreadId : null));
  head.appendChild(actsEl);
  card.appendChild(head);
  const headBlocks = cardBlocksAt('head', msg);
  card.append(...headBlocks.map(block => block.el));

  // An event's details (features/panel/details.js), refreshed with the
  // chips.
  const detailsEl = accEl('div', 'pane-section props');
  renderCardDetails(detailsEl, msg, occurrence);
  card.appendChild(detailsEl);
  const detailBlocks = cardBlocksAt('details', msg);
  card.append(...detailBlocks.map(block => block.el));

  // In a thread, the head drags the card: dropped on the Documents lens it
  // leaves the thread (features/lenses/documents.js); like a row there, on
  // a project pill or a project's or thread's row it joins that.
  if (thread) {
    head.draggable = true;
    head.addEventListener('dragstart', ev => {
      ev.dataTransfer.setData('text/plain', doc_id);
      ev.dataTransfer.setData(MEMBER_DRAG, renderedThreadId);
      startDragPreview(ev, kindIconEl.firstChild.getAttribute('href'), titleEl.textContent, 'copyMove');
    });
    head.addEventListener('dragend', endDragPreview);
  }

  const chipsEl = accEl('div', 'pane-section msg__chips');
  renderCardChips(doc_id, chipsEl);
  card.appendChild(chipsEl);

  const linksEl = accEl('div', 'pane-section msg__chips');
  renderCardLinks(doc_id, linksEl);
  card.appendChild(linksEl);

  const attachmentsEl = accEl('div', 'pane-section msg__attachments');
  renderCardAttachments(doc_id, attachmentsEl);
  card.appendChild(attachmentsEl);

  const partBlocks = cardBlocksAt('parts', msg);
  card.append(...partBlocks.map(block => block.el));
  const editorToolbar = createEditorToolbar();
  card.appendChild(editorToolbar);

  // The content, its pen at the end of its first line (ui.md#the-pen): it
  // toggles edit mode, pressed meanwhile; none where the card can't be
  // edited.
  const editorRoot = accEl('div', 'pane-section editor prose');
  const contentPen = penButton(t('panel.edit_message'), () => setMessageEditMode(doc_id, !editor.isEditable()));
  contentPen.classList.add('msg__pen');
  const contentEl = accEl('div', 'msg__content');
  contentEl.append(contentPen, editorRoot);
  card.appendChild(contentEl);

  const editor = createEditor(editorRoot, {
    name: t('editor.text'),
    toolbar: editorToolbar,
    // the focus back on the pen it came from, not the page's start
    onEscape: () => {
      setMessageEditMode(doc_id, false);
      contentPen.focus();
    },
    onChange: () => onEdited(doc_id),
    onTick: () => onTicked(doc_id),
    onLinkClick: openLink,
  });

  editorRoots.set(doc_id, editorRoot);

  contentPen.hidden = !getMeta(doc_id)?.editable || googleLocked(getMeta(doc_id));
  editor.setTickable(!contentPen.hidden);

  const unsubscribeContent = bindDocContent(doc_id, editor, editorRoot, onShown);

  const controller = {
    doc_id, card, editor, contentPen, renameBtn, dirtyDot, editorRoot, iconEl: kindIconEl, photoBtn, titleEl, typeEl,
    detailsEl, chipsEl, linksEl, attachmentsEl, threadsEl, chatBtn, deleteBtn, moreBtn, occurrence, unsubscribeContent,
    blocks: [...headBlocks, ...detailBlocks, ...partBlocks],
  };
  msgControllers.set(doc_id, controller);
  renderCardHead(controller);
  renderCardChat(controller);

  if (selectable) {
    // Clicking a card selects that entity, except when the click landed on
    // one of its own buttons (those already have their own
    // behavior). Clicking inside the editor body itself -- read-only text,
    // or placing a cursor while editing -- still selects the card; it's
    // not exempted.
    pressable(card);
    card.addEventListener('click', ev => {
      if (ev.target.closest('button, input')) return;
      selectDocument(doc_id);
    });
  }

  return controller;
}

// ----------------------------------------------------------------------------
// The card `doc_id` in edit mode, or out of it, saving as it leaves; `focus`:
// its text takes the focus.
function setMessageEditMode(doc_id, on, focus = true) {
  if (on && activeEditId && activeEditId !== doc_id) {
    setMessageEditMode(activeEditId, false);
  }

  const controller = msgControllers.get(doc_id);
  if (!controller) return;

  if (!on && controller.editor.isEditable()) {
    trySave(doc_id);
    endEditSession(doc_id);
  }
  if (on && !controller.editor.isEditable()) beginEditSession(doc_id);
  controller.editor.setEditable(on, focus);
  controller.contentPen.setAttribute('aria-pressed', String(on));

  if (on) activeEditId = doc_id;
  else if (activeEditId === doc_id) activeEditId = null;
  reportEditing();
}

// ----------------------------------------------------------------------------
function destroyMessageController(doc_id) {
  const controller = msgControllers.get(doc_id);
  if (!controller) return;

  const editing = controller.editor.isEditable();
  if (editing) {
    trySave(doc_id);
    endEditSession(doc_id);
  }
  controller.unsubscribeContent();
  controller.editor.destroy();
  controller.card.remove();
  editorRoots.delete(doc_id);
  msgControllers.delete(doc_id);
  if (activeEditId === doc_id) activeEditId = null;
  if (editing) reportEditing();
}

// ----------------------------------------------------------------------------
// The card in edit mode, if any, leaves it, saving as it does (closing the
// app, switching the vault: `leaveEditModes`, features/header.js).
export function leaveCardEditMode() {
  if (activeEditId) setMessageEditMode(activeEditId, false);
}

// ----------------------------------------------------------------------------
// What the side panel shows is decided in exactly one place, `renderPanel`
// (above), from a single subscription over everything it depends on; a
// transaction's card draws itself in the view it leaves it
// (features/panel/transaction.js).
store.subscribe([
  state => state.selected_lens, state => state.selected_day?.getTime(), state => state.selected_entity,
  state => state.selected_thread, state => state.selected_transaction, state => state.selected_leg,
  state => state.selected_new, state => state.threads_rev,
], (_values, state) => renderPanel(state));

// The cards' heads, event details, chips, links, attachments and threads
// lines show the entities and threads as they are now.
store.subscribe(state => state.entities_rev, refreshCardChips);

// A project was added or renamed: only its chips show its name, so they
// alone are refreshed rather than rebuilding the panel (and its editors).
store.subscribe(state => state.projects_rev, renameProjectChips);

// Esc outside a field or the editor, and closing the panel, leave a new
// entity's card.
registerAction({
  id: 'new.leave', shortcut: 'Escape', outsideFields: true,
  when: () => {
    const { selected_new, panel_size, vault_expanded } = store.getState();
    return Boolean(selected_new) && panel_size !== 'closed' && !vault_expanded;
  },
  run: leaveNewCard,
});
store.subscribe(state => state.panel_size, panel_size => {
  if (panel_size === 'closed') leaveNewCard();
});
