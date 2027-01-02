// The side panel's one renderer, `renderPanel` (panel.md#panel-state), and
// its cards (panel.md#cards). Structural edits are host round trips that end
// in a published selection (panel.md#structural-edits); the requests are
// model/structure.js's, a card's actions and menu
// features/panel/card-menu.js's, what a card shows of its entity
// features/panel/details.js's. Autosave lives in model/documents.js and
// covers every editor in edit mode.

import { registerAction, runAction } from '../../core/actions.js';
import { timeNow } from '../../core/clock.js';
import { newGroup } from '../../core/rpc.js';
import { $, newEl, oncePerFrame, placeChildren, pressable } from '../../core/dom.js';
import { DAY_LONG_MONTH_YEAR, WEEKDAY_LONG, dayStart, fileSize, relativeDay } from '../../core/format.js';
import { t } from '../../core/text.js';
import { createEditor } from '../../editor/editor.js';
import { store } from '../../model/state.js';
import {
  assistantConversations, besideItem, entities, entityById, getMeta, isAiConversation, knownThreads, ownTitleOf, parseContact,
  threadMembers, threadTopics, threads, topics,
} from '../../model/entities.js';
import { dayOccurrences, dayTasks, googleLocked } from '../../model/calendar.js';
import {
  beginEditSession, bindDocContent, editorRoots, endEditSession, isDirty, onEdited, onTicked, reportEditing,
  trySave,
} from '../../model/documents.js';
import { attachmentsOf, linksOf } from '../../model/links.js';
import { titleHint } from '../../model/new-entry.js';
import { contactTypeName } from '../../model/people.js';
import { chatShown, panelMode, setDayListed, setSelection } from '../../model/selection.js';
import {
  createThread, joinThread, joinTopic, leaveTopic, selectionWithout, setLabels,
  removeLink, setTitle, structureCall,
} from '../../model/structure.js';
import { routeSpot } from '../../model/trip.js';
import { KIND_ICONS, docIcon, fileIcon, iconEl } from '../../ui/icons.js';
import { informUndoable } from '../../ui/statusbar.js';
import { createEditorToolbar } from '../../ui/toolbar.js';
import { drawRows, editTextInPlace, penButton } from '../../ui/field.js';
import {
  MEMBER_DRAG, attachDropZone, endDragPreview, startDragPreview,
} from '../../ui/dropzone.js';
import { documentsIfCalendar, openLink, openOriginal, selectById, selectDocument, selectTransaction } from '../selection.js';
import { addChip, labelChips, linkChip, linkTarget, taskTag, topicChips } from '../chips.js';
import { cardActions, cardMenu, renderCardActions } from './card-menu.js';
import { showPanelChat } from './chat-view.js';
import { photoButton, renderPhotoButton } from './contact-photo.js';
import { renderCardDetails } from './details.js';

export const shownCards = new Map(); // doc_id -> controller
let activeEditId = null; // the one card currently in edit mode, or null

let renderedThreadId = null;
let renderedMembers = []; // entities entries, in thread order, as currently rendered
let renderedDocId = null; // the standalone entity shown in #doc-content, or null
let renderedDay = null; // the day shown in the day view, or null
let renderedDayIds = []; // the entities it lists (cards and rows), in order
const dayRows = new Map(); // doc_id -> the row of a task it lists, not opened
let renderedLeg = []; // the parts of the leg shown, in their order on the route
let renderedNew = null; // the new entity whose card covers the rest, or null
let chatHead = null; // the chat view's head for its conversation, or null for a new one
let renderedRev = -1; // the `cards_rev` the current cards were built for
let focusedDocId = null; // the card currently marked aria-selected
let renderedSelectedRev = 0; // the `selected_rev` whose card was brought into view
let clickedCard = null; // the entity whose card is being clicked: it stays where it is

const threadIconEl = $('thread-icon');
const threadPathEl = $('thread-path');
const threadTitleEl = $('thread-title');
const threadRenameBtn = $('thread-rename-btn');
const threadTopicEl = $('thread-topic');
const threadCardsEl = $('thread-messages');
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
const panelChatViewEl = $('panel-chat-view');
const chatHeadEl = $('panel-chat-head');
const legSubEl = $('leg-sub');
const legTitleEl = $('leg-title');
const legCardsEl = $('leg-cards');
let dayEmptyEl = null; // the day view's note for a day without anything, built once
let dayDueHeadEl = null; // the heads of its tasks due, and of today's overdue ones
let dayOverdueHeadEl = null;

// ----------------------------------------------------------------------------
// The panel's two drop zones: panel.md#structural-edits. Members are
// ordered by date, so there is no drop position to pick.
attachDropZone(threadCardsEl, doc_id => {
  if (renderedThreadId) joinThread(doc_id, renderedThreadId);
});

attachDropZone(docContentEl, doc_id => {
  if (renderedDocId) createThread(renderedDocId, doc_id);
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

// F2's in the panel (features/lenses/topic-page.js): rename the card that has the
// focus, else the selected one, else the thread shown, where the host can
// write it; false if there is none or the panel is closed.
export function renameSelected() {
  const state = store.getState();
  if (state.panel_size === 'closed') return false;
  const focused = [...shownCards.values()].find(c => c.card.contains(document.activeElement));
  const controller = focused ?? shownCards.get(state.selected_new ?? state.selected_entity);
  if (controller && !controller.renameBtn.hidden) {
    renameEntity(controller.doc_id, controller.titleEl);
    return true;
  }
  if (!panelChatViewEl.hidden && chatHead && !chatHead.renameBtn.hidden) {
    renameEntity(chatHead.doc_id, chatHead.titleEl);
    return true;
  }
  if (renderedThreadId && state.selected_thread === renderedThreadId && !threadRenameBtn.hidden) {
    renameEntity(renderedThreadId, threadTitleEl);
    return true;
  }
  return false;
}

// ----------------------------------------------------------------------------
// Deletes `doc_id` (its card's Delete), shown in `thread_id` or standalone
// (null): the host moves its file to `.trash` and dissolves any thread it
// leaves with fewer than two members. A card being edited is saved first --
// the save reaches the host before the delete, and if the delete fails, no
// edit is lost. A task's subtasks go with it. The delete is said with Undo,
// which selects the entity again where it was, in the lens shown.
function deleteEntity(doc_id, thread_id) {
  if (!entities.has(doc_id)) return;
  if (activeEditId === doc_id) setCardEditMode(doc_id, false);
  const title = entities.get(doc_id).title || t('untitled');
  const n = linksOf(doc_id).subtasks.length;
  const said = n ? t('undo.delete_with_subtasks', { title, n }) : t('undo.delete_entity', { title });
  const group = newGroup('delete');
  structureCall('delete_entity', { id: doc_id }, selectionWithout(doc_id, thread_id), group).then(() =>
    informUndoable(said, group, { after: () => selectDocument(doc_id, thread_id) }));
}

// ----------------------------------------------------------------------------
// Fill `row` with the topics and labels of the card `doc_id`, as
// `topicChips` and `labelChips`, then the "+" that adds either
// (`addChip`); hidden for an entity in no topic and without labels that
// can't get any. One that is pressed stays until its click has run
// (`drawRows`).
function renderCardChips(doc_id, row) {
  const doc = entities.get(doc_id);
  if (!doc) return;
  const { topics: topicIds = [], labels = [], writable } = doc;
  const chips = [
    ...topicChips(topicIds, writable ? topic_id => leaveTopic(doc_id, topic_id) : null),
    ...labelChips(labels, writable ? next => setLabels(doc_id, next) : null),
  ];
  if (writable) {
    chips.push(addChip({ topics: topicIds, labels }, {
      onJoin: topic_id => joinTopic(doc_id, topic_id),
      onAddLabel: label => setLabels(doc_id, [...labels, label]),
    }));
  }
  drawRows(row, chips.map(chip => [`${chip.dataset.topic ?? ''}\n${chip.textContent}`, chip]), () => renderCardChips(doc_id, row));
  row.hidden = !row.children.length;
}

// A topic was renamed: its chips in the panel take the new name, without
// rebuilding the cards (and their editors).
function renameTopicChips() {
  for (const chip of document.querySelectorAll('#panel .chip[data-topic]')) {
    const name = topics.get(chip.dataset.topic)?.name;
    if (name !== undefined) chip.firstElementChild.textContent = name;
  }
}

// ----------------------------------------------------------------------------
// Fill `row` with the links of the card `doc_id`, as `linkChip`s: those
// it links to, then those linking to it -- but the conversations about it, which
// the Conversation tab lists. An x where the entity holding the
// link can be written; none on a transaction, whose chip selects it. Drawn as
// the chips above; the row is hidden while empty.
function renderCardLinks(doc_id, row) {
  const { to, from, items } = linksOf(doc_id);
  const writable = id => (entities.get(id) ?? threads.get(id))?.writable;
  const rows = [];
  const add = (key, id, options) => rows.push([key, linkChip(id, { key, ...options })]);
  for (const id of to) add(`to:${id}`, id, { onRemove: writable(doc_id) ? () => removeLink(doc_id, id) : null });
  for (const id of from) {
    if (isAiConversation(entities.get(id))) continue;
    add(`from:${id}`, id, { incoming: true, onRemove: writable(id) ? () => removeLink(id, doc_id) : null });
  }
  items.forEach((item, i) => add(`item:${item.doc_id}:${item.transaction ?? `at-${i}`}`, item.doc_id, {
    incoming: true,
    label: item.title || linkTarget(item.doc_id)?.title,
    onSelect: item.transaction ? () => selectTransaction(item.doc_id, item.transaction) : null,
  }));
  drawRows(row, rows, () => renderCardLinks(doc_id, row));
  row.hidden = !row.children.length;
}

// Fill `block` with the attachments of the card `doc_id` (`attachmentsOf`),
// a row each with its type's icon, its title, which selects it, its size (and
// "encrypted" for an encrypted PDF), and Open; a double-click on the row opens
// it too (`openOriginal`). Drawn as the links; the block is hidden while there
// are none.
function renderCardAttachments(doc_id, block) {
  const rows = [];
  for (const doc of attachmentsOf(doc_id)) {
    const { id, document: { original = {} } } = doc;
    const name = original.name ?? original.file ?? '';
    const row = newEl('div', 'msg__attachment');
    row.title = t('panel.double_click_open', { name });
    const title = newEl('button', 'chip__name row-title', doc.title || name);
    title.type = 'button';
    title.dataset.focusKey = `attachment:${id}`;
    title.addEventListener('click', () => selectById(id));
    const open = newEl('button', 'icon-btn icon-btn--quiet');
    open.type = 'button';
    open.title = t('file.open');
    open.dataset.focusKey = `attachment:${id}:open`;
    open.append(iconEl('#i-open'));
    open.addEventListener('click', () => openOriginal(id));
    const facts = [original.size != null ? fileSize(original.size) : '', original.encrypted ? t('file.encrypted') : ''];
    const size = newEl('span', 'meta', facts.filter(Boolean).join(' \u00b7 '));
    row.append(iconEl(fileIcon(name)), title, size, open);
    row.addEventListener('dblclick', e => {
      if (!e.target.closest('button')) openOriginal(id);
    });
    rows.push([id, row]);
  }
  drawRows(block, rows, () => renderCardAttachments(doc_id, block));
  block.hidden = !block.children.length;
}

// The blocks other modules add to every card (a recurring payment's,
// features/panel/recurring-payment.js): `place` is `head` (after the head),
// `details` (after the details) or `parts` (before the editing toolbar and
// the notes: a contact's ID documents, features/panel/id-documents.js),
// `className` the block's; `render(doc, redraw)` gives its rows, or null on a
// card it has nothing for, which hides it, `redraw()` drawing it again. A row
// is an element, or `[key, element]` where it may be typed in, so it is known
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
    const el = newEl('div', className);
    fillCardBlock(el, render, doc);
    return { el, render };
  });
}

// The cards' heads, event details, chips, links, attachments and threads
// lines follow every entity change -- a task made for the card, a title changed,
// an event synced, a thread restored, an attachment saved -- without
// rebuilding the cards (and their editors); subscribed below.
const refreshCardChips = oncePerFrame(() => {
  renderThreadTopics();
  for (const controller of shownCards.values()) {
    renderCardHead(controller);
    for (const { el, render } of controller.blocks) fillCardBlock(el, render, entities.get(controller.doc_id));
    renderCardDetails(controller.detailsEl, entities.get(controller.doc_id), controller.occurrence);
    renderCardChips(controller.doc_id, controller.chipsEl);
    renderCardLinks(controller.doc_id, controller.linksEl);
    renderCardAttachments(controller.doc_id, controller.attachmentsEl);
    renderCardThreads(controller.doc_id, controller.threadsEl);
    renderCardChat(controller);
  }
  if (chatHead) {
    renderCardHead(chatHead);
    renderCardThreads(chatHead.doc_id, chatHead.threadsEl);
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
// another. A title being renamed keeps what is typed; without one of its own
// it shows what names it in grey (`title`, vault.md#titles), else "Untitled",
// and, emptied while it is typed, what it is for (css/areas/panel.css).
// The pen is hidden for an entity the host can't write, and for an
// occurrence's own title, which isn't the recurring event's to rename.
function renderCardHead(controller) {
  const doc = entities.get(controller.doc_id);
  if (!doc) return;
  const ownTitle = controller.occurrence?.exception?.title;
  if (!controller.titleEl.hasAttribute('contenteditable')) {
    controller.titleEl.textContent = ownTitle ?? ownTitleOf(doc);
  }
  controller.titleEl.dataset.empty = doc.title || t('untitled');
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
// removes it) and pushes the entity back. It starts with what names the
// entity, its own title or not (vault.md#titles). The selection stays.
// `focus`: the options the title is focused with.
function renameEntity(id, titleEl, focus) {
  const entity = () => entities.get(id) ?? threads.get(id);
  editTextInPlace(titleEl, () => ownTitleOf(entity()), title => setTitle(id, title), focus, entity()?.title ?? '');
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
  const label = newEl('span', 'label', t('panel.threads'));
  line.replaceChildren(label, ...ids.map(thread_id => threadChip(doc_id, thread_id)));
}

// The thread `thread_id` of the card `doc_id` as a chip: its icon and
// title, marked if it is the one shown, else a button that shows it.
function threadChip(doc_id, thread_id) {
  const chip = newEl('span', 'chip');
  const icon = iconEl(KIND_ICONS.thread.icon);
  const title = threads.get(thread_id)?.title || t('untitled');
  if (thread_id === renderedThreadId) {
    chip.setAttribute('aria-current', 'true');
    chip.title = t('panel.thread_shown');
    chip.append(icon, title);
    return chip;
  }
  const name = newEl('button', 'chip__name', title);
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
  setSelection({ selected_entity: doc_id, selected_thread: thread_id }, documentsIfCalendar());
}

// ----------------------------------------------------------------------------
// What the panel shows of the selection `state`: for an AI conversation,
// the first entity or thread it is linked to, which the assistant beside it opens
// it with (assistant.md#conversations); one linked to nothing, its own card.
function aboutConversation(state) {
  const doc = entities.get(state.selected_entity);
  const about = isAiConversation(doc) ? besideItem(doc) : null;
  if (!about) return state;
  const linked = entityById(about);
  if (linked) return { ...state, selected_entity: linked.doc_id, selected_thread: null };
  if (threads.has(about)) return { ...state, selected_entity: null, selected_thread: about };
  return state;
}

// ----------------------------------------------------------------------------
// The one panel renderer, subscribed below: panel.md#panel-state. A
// transaction's card renders itself (features/panel/transaction.js).
function renderPanel(selected) {
  const state = aboutConversation(selected);
  const mode = panelMode(state);
  const focused = focusedButton();
  const chatOpens = mode === 'chat' && panelChatViewEl.hidden;
  if (renderedNew && (mode !== 'new' || renderedNew !== state.selected_new)) dropNewCard();
  panelNewViewEl.hidden = mode !== 'new';
  panelDayViewEl.hidden = mode !== 'day';
  panelThreadViewEl.hidden = mode !== 'thread';
  panelTransactionViewEl.hidden = mode !== 'transaction';
  panelLegViewEl.hidden = mode !== 'leg';
  panelChatViewEl.hidden = mode !== 'chat';
  panelDocViewEl.hidden = mode !== 'document' && mode !== 'none';

  const stale = state.cards_rev !== renderedRev;

  if (mode === 'new') {
    if (!renderedNew) renderNewCard(entities.get(state.selected_new));
  } else if (mode === 'chat') {
    const id = state.selected_chat === null ? state.selected_entity : null;
    if (chatOpens || stale || id !== (chatHead?.doc_id ?? null)) {
      renderedRev = state.cards_rev;
      renderChatHead(id);
    }
    showPanelChat(id, state.selected_chat || null);
  } else if (mode === 'day') {
    const day = state.selected_day ?? dayStart(timeNow());
    if (renderedDay?.getTime() !== day.getTime()) {
      renderedRev = state.cards_rev;
      renderDay(day);
    } else if (stale) {
      renderedRev = state.cards_rev;
      refreshDay();
    } else if (dayRows.has(state.selected_entity)) {
      refreshDay(); // a task's row selected: it opens into its card
    } else if (state.selected_entity !== focusedDocId) {
      focusCard(state.selected_entity);
    }
  } else if (mode === 'leg') {
    if (stale || state.selected_leg.join() !== renderedLeg.join()) {
      renderedRev = state.cards_rev;
      renderLeg(state.selected_leg, state.selected_entity);
    } else if (state.selected_entity !== focusedDocId) {
      focusCard(state.selected_entity);
    }
  } else if (mode === 'thread') {
    if (stale || state.selected_thread !== renderedThreadId) {
      renderedRev = state.cards_rev;
      renderThread(state.selected_thread, state.selected_entity);
    } else if (state.selected_entity !== focusedDocId) {
      focusCard(state.selected_entity);
    }
  } else if (mode === 'document') {
    if (stale || state.selected_entity !== renderedDocId) {
      renderedRev = state.cards_rev;
      renderDocument(entities.get(state.selected_entity));
    }
  } else if (mode === 'none') {
    if (renderedDocId || renderedThreadId || renderedLeg.length || !docContentEl.querySelector('.empty')) {
      renderedRev = state.cards_rev;
      renderEmpty();
    }
  }
  if (focused) focusAgain(focused);
  if (state.selected_rev !== renderedSelectedRev) {
    renderedSelectedRev = state.selected_rev;
    const several = mode === 'thread' || mode === 'leg' || mode === 'day';
    if (several && state.selected_entity !== clickedCard) bringIntoView(state.selected_entity);
  }
}

// What of a card has the focus, by its focus key (`fieldInput`, ui/field.js),
// or null: cards built anew (an undo, a member added) take it with them.
function focusedButton() {
  const el = document.activeElement;
  const focusKey = el?.dataset.focusKey;
  const shown = focusKey && [...shownCards].find(([, { card }]) => card.contains(el));
  return shown ? { el, focusKey, doc_id: shown[0] } : null;
}

// Its successor on the same entity's card gets the focus, if there is one
// and nothing else took it.
function focusAgain({ el, focusKey, doc_id }) {
  if (el.isConnected || document.activeElement !== document.body) return;
  const card = shownCards.get(doc_id)?.card;
  const again = card && [...card.querySelectorAll('[data-focus-key]')].find(one => one.dataset.focusKey === focusKey);
  again?.focus({ preventScroll: true });
}

// ----------------------------------------------------------------------------
// The card of the new entity `doc` (panel.md#new-entries), over the view it
// covers, whose cards stay as they are: an ordinary one, its title being
// typed -- Enter goes on to the text -- and its text in edit mode. It isn't
// built again until it is left, whatever else changes.
function renderNewCard(doc) {
  const { doc_id } = doc;
  destroyCard(doc_id); // the day may list it already
  renderedNew = doc_id;
  let shown = false;
  let begun = false;
  const edit = () => {
    shown = true;
    if (begun || !shownCards.has(doc_id)) return;
    begun = true;
    if (getMeta(doc_id)?.editable) setCardEditMode(doc_id, true, false);
  };
  const controller = createCard(doc, { onShown: edit });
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
    if (shownCards.get(doc_id) === controller) renameEntity(doc_id, controller.titleEl, { preventScroll: true });
  });
}

// The new entity's card goes: what is typed in it is saved first, and then
// the host hears that it was left.
function dropNewCard() {
  const doc_id = renderedNew;
  endTyping(doc_id);
  renderedNew = null;
  destroyCard(doc_id);
  reportEditing();
  if (renderedDay) renderedRev = -1; // it may list others now (`refreshDay`)
}

// A title or a field being typed in the card `doc_id` is written.
function endTyping(doc_id) {
  const el = document.activeElement;
  if (shownCards.get(doc_id)?.card.contains(el)) el.blur();
}

// Leave the new entity's card where it shows (Esc, closing the panel or the
// app): untouched, the host takes the entity back and the panel shows what
// it showed before (`forgetNew`, model/new-entry.js); else it stays, its
// card like any other's.
export async function leaveNewCard() {
  const { selected_new } = store.getState();
  if (!selected_new) return;
  endTyping(selected_new);
  setCardEditMode(selected_new, false);
  await reportEditing(selected_new);
  if (store.getState().selected_new === selected_new) setSelection({ selected_new: null });
}

// A sync the user asks for takes a new entity along: what is typed in its
// card is saved, `send` tells the host, for which it is finished then, and it
// stays selected, its card like any other's.
export async function finishNewCard(send) {
  const { selected_new } = store.getState();
  if (!selected_new) return send();
  endTyping(selected_new);
  setCardEditMode(selected_new, false);
  const sent = send();
  await reportEditing(selected_new);
  if (store.getState().selected_new === selected_new) {
    setSelection({ selected_entity: selected_new, selected_thread: null, selected_new: null });
  }
  return sent;
}

// ----------------------------------------------------------------------------
// Tears down every rendered card -- its editor, content subscription, and
// save state registration -- and empties the card containers.
function destroyRenderedCards() {
  for (const doc of renderedMembers) destroyCard(doc.doc_id);
  if (renderedDocId) destroyCard(renderedDocId);
  for (const doc_id of renderedDayIds) destroyCard(doc_id);
  for (const doc_id of renderedLeg) destroyCard(doc_id);
  docContentEl.replaceChildren();
  threadCardsEl.replaceChildren();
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
  const empty = newEl('div', 'empty');

  const iconBox = newEl('div', 'empty__icon');
  iconBox.append(iconEl(icon));
  empty.appendChild(iconBox);

  const titleEl = newEl('div', 'empty__title', title);
  empty.appendChild(titleEl);

  const hintEl = newEl('div', '', hint);
  empty.appendChild(hintEl);

  return empty;
}

// ----------------------------------------------------------------------------
// Rebuilds the thread panel for `thread_id` and focuses (and scrolls to)
// `focusDocId`'s card.
function renderThread(thread_id, focusDocId) {
  const thread = threads.get(thread_id);
  if (!thread) return;

  threadIconEl.firstChild.setAttribute('href', KIND_ICONS.thread.icon);
  threadPathEl.textContent = thread.path ?? '';
  threadPathEl.title = thread.path ?? '';
  if (!threadTitleEl.hasAttribute('contenteditable')) threadTitleEl.textContent = thread.title ?? '';
  threadRenameBtn.hidden = !thread.writable;
  threadTitleEl.classList.toggle('renamable', Boolean(thread.writable));

  renderMembers(thread_id, threadMembers(thread_id));
  renderThreadTopics();

  focusCard(focusDocId);
  scrollToCard(focusDocId);
}

// The thread view's Topic row: its members' topics (vault.md#thread),
// without an x -- a member leaves a topic on its own card.
function renderThreadTopics() {
  if (renderedThreadId) threadTopicEl.replaceChildren(...topicChips(threadTopics(renderedThreadId), null));
}

// ----------------------------------------------------------------------------
function renderMembers(thread_id, members) {
  destroyRenderedCards();
  renderedThreadId = thread_id;
  renderedMembers = members;

  for (const doc of members) {
    const controller = createCard(doc, { selectable: true, thread: true });
    threadCardsEl.appendChild(controller.card);
  }
}

// ----------------------------------------------------------------------------
// Rebuilds the day view for `day`: its head, then its events' cards and its
// tasks (`refreshDay`), the selected one focused and scrolled to.
function renderDay(day) {
  destroyRenderedCards();
  renderedDay = day;

  dayWeekdayEl.textContent = WEEKDAY_LONG.format(day);
  dayTitleEl.textContent = DAY_LONG_MONTH_YEAR.format(day);

  refreshDay();
  scrollToCard(focusedDocId);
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
    destroyCard(doc_id);
    dayRows.delete(doc_id);
  }
  renderedDayIds = ids;
  setDayListed(ids);

  const cards = occurrences.map(ev => {
    const controller = shownCards.get(ev.doc_id);
    if (!controller) {
      return createCard(entities.get(ev.doc_id), { selectable: true, occurrence: ev }).card;
    }
    controller.occurrence = ev;
    renderCardHead(controller);
    renderCardDetails(controller.detailsEl, entities.get(ev.doc_id), ev);
    return controller.card;
  });

  const { selected_entity } = store.getState();
  const taskEntry = (doc, inOverdue) => {
    if (shownCards.has(doc.doc_id)) return shownCards.get(doc.doc_id).card;
    if (doc.doc_id !== selected_entity) return dueRow(doc, inOverdue);
    dayRows.delete(doc.doc_id);
    return createCard(doc, { selectable: true }).card;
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
  focusCard(selected_entity);
}

// A head over the day's tasks, with an optional note.
function dayHead(title, note) {
  const head = newEl('div', 'section-head', title);
  if (note) head.append(newEl('span', 'section-head__note', note));
  return head;
}

// The row of a task the day lists: its tag, title and, as meta, how long
// ago it was due (under "Overdue") and its assignee. Kept by id, filled
// again on every refresh; a click selects the task, which opens it.
function dueRow(doc, inOverdue) {
  let row = dayRows.get(doc.doc_id);
  if (!row) {
    row = newEl('button', 'tile due-row');
    row.type = 'button';
    const doc_id = doc.doc_id;
    row.addEventListener('click', () => selectDocument(doc_id));
    dayRows.set(doc_id, row);
  }
  const meta = [
    inOverdue ? relativeDay(doc.due) : '',
    doc.task.assignee ? parseContact(doc.task.assignee).name : '',
  ].filter(Boolean).join(' \u00b7 ');
  row.replaceChildren(taskTag(doc), newEl('span', 'row-title', doc.title || t('untitled')));
  if (meta) row.append(newEl('span', 'meta', meta));
  return row;
}

// Scrolls the day view to today's overdue tasks (the grid's count).
export function scrollToOverdue() {
  if (dayOverdueHeadEl?.isConnected) dayOverdueHeadEl.scrollIntoView({ block: 'start', behavior: 'instant' });
}

// ----------------------------------------------------------------------------
// Rebuilds the leg view for the parts `ids` of a trip's leg (`selectLeg`):
// its head ("Leg 1 of 3 \u00b7 via Frankfurt", "Springfield \u2192 Hamburg"),
// then a card per part still in the vault, `focusDocId`'s focused and
// scrolled to.
function renderLeg(ids, focusDocId) {
  destroyRenderedCards();
  renderedLeg = ids;
  const docs = ids.map(id => entities.get(id)).filter(Boolean);
  const spot = routeSpot(docs[0]);
  const vias = docs.slice(0, -1).map(doc => doc.event?.to).filter(Boolean);
  legSubEl.textContent = [spot ? t('leg.of', { at: spot.index + 1, n: spot.legs }) : t('leg.leg'), vias.length ? t('leg.via', { places: vias.join(', ') }) : '']
    .filter(Boolean).join(' \u00b7 ');
  legTitleEl.textContent = `${docs[0].event?.from || t('leg.somewhere_start')} \u2192 ${docs.at(-1).event?.to || t('leg.somewhere')}`;
  for (const doc of docs) legCardsEl.append(createCard(doc, { selectable: true }).card);
  focusCard(focusDocId);
  scrollToCard(focusDocId);
}

// ----------------------------------------------------------------------------
// Marks `doc_id`'s card as the selected one, mirroring the table row's own
// [aria-selected]. Scrolling is a separate, explicit action (see call
// sites) -- not every focus should also move the viewport. One-shot/
// non-persistent: a later full re-render (a different thread, or a new
// member) clears it rather than trying to carry it over.
function focusCard(doc_id) {
  if (focusedDocId && focusedDocId !== doc_id) {
    shownCards.get(focusedDocId)?.card.setAttribute('aria-selected', 'false');
  }

  const controller = shownCards.get(doc_id);
  if (!controller) {
    focusedDocId = null;
    return;
  }

  controller.card.setAttribute('aria-selected', 'true');
  focusedDocId = doc_id;
}

// ----------------------------------------------------------------------------
// Scrolls `doc_id`'s card to the middle of its list, one taller than that to
// its top.
export function scrollToCard(doc_id) {
  const card = shownCards.get(doc_id)?.card;
  card?.scrollIntoView({ block: isTall(card) ? 'start' : 'center', behavior: 'instant' });
}

function isTall(card) {
  return card.offsetHeight > card.parentElement.clientHeight;
}

// Scrolls only as far as `doc_id`'s card needs to be in view, one taller
// than its list to its top.
function bringIntoView(doc_id) {
  const card = shownCards.get(doc_id)?.card;
  if (!card) return;
  card.scrollIntoView({ block: isTall(card) ? 'start' : 'nearest', behavior: 'instant' });
}

// Runs `change`, which may change the height of `card`, the selected card
// staying where it stands: the texts of the cards above it arrive after it
// was scrolled to. The list's own scroll anchoring, which WebKit lacks, is off.
function keepSelectedInPlace(card, change) {
  const selected = shownCards.get(focusedDocId)?.card;
  const list = card.parentElement;
  if (!selected || selected === card || selected.parentElement !== list) return change();
  const top = selected.getBoundingClientRect().top;
  change();
  list.scrollTop += selected.getBoundingClientRect().top - top;
}

// ----------------------------------------------------------------------------
function renderDocument(doc) {
  destroyRenderedCards();
  renderedDocId = doc.doc_id;

  const controller = createCard(doc);
  docContentEl.appendChild(controller.card);
}

// ----------------------------------------------------------------------------
// The head over the panel's chat (features/panel/chat-view.js): that of the
// card of the conversation `id`, without Ask, as this is the chat; a new
// one's (null) only names it.
function renderChatHead(id) {
  destroyRenderedCards();
  if (id) {
    const { head, ...parts } = createCardHead(id, false);
    chatHead = { doc_id: id, occurrence: null, ...parts };
    chatHead.chatBtn.hidden = true;
    renderCardHead(chatHead);
    chatHeadEl.replaceChildren(head);
    return;
  }
  chatHead = null;
  const head = newEl('div', 'pane-section pane-section--ruled doc-head');
  const title = newEl('div', 'doc-head__title');
  title.append(iconEl(KIND_ICONS.conversation.icon), newEl('span', 'doc-title', t('chat.new_conversation')));
  head.append(title);
  chatHeadEl.replaceChildren(head);
}

// ----------------------------------------------------------------------------
// The head of the card `doc_id`, with its actions; `thread`: of a member of
// the thread shown.
function createCardHead(doc_id, thread) {
  const head = newEl('div', 'pane-section pane-section--ruled doc-head');

  const headTitle = newEl('div', 'doc-head__title');
  const kindIconEl = iconEl('');
  const titleEl = newEl('span', 'doc-title');
  const dirtyDot = newEl('span', 'dirty-dot');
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
  const typeEl = newEl('span', 'meta');
  headTitle.appendChild(typeEl);

  head.appendChild(headTitle);

  const threadsEl = newEl('div', 'doc-head__threads');
  renderCardThreads(doc_id, threadsEl);
  head.appendChild(threadsEl);
  const { row: actsEl, chatBtn, deleteBtn, moreBtn } = cardActions(doc_id, head,
    anchor => cardMenu(doc_id, { anchor, thread: thread ? renderedThreadId : null }),
    () => deleteEntity(doc_id, thread ? renderedThreadId : null));
  head.appendChild(actsEl);

  // In a thread, the head drags the card: dropped on the Documents lens it
  // leaves the thread (features/lenses/documents.js); like a row there, on
  // a topic pill or a topic's or thread's row it joins that.
  if (thread) {
    head.draggable = true;
    head.addEventListener('dragstart', ev => {
      ev.dataTransfer.setData('text/plain', doc_id);
      ev.dataTransfer.setData(MEMBER_DRAG, renderedThreadId);
      startDragPreview(ev, kindIconEl.firstChild.getAttribute('href'), titleEl.textContent || titleEl.dataset.empty, 'copyMove');
    });
    head.addEventListener('dragend', endDragPreview);
  }
  return {
    head, renameBtn, dirtyDot, iconEl: kindIconEl, photoBtn, titleEl, typeEl, threadsEl, chatBtn, deleteBtn, moreBtn,
  };
}

// ----------------------------------------------------------------------------
// The content, its pen at the end of its first line (ui.md#the-pen): it
// toggles edit mode, pressed meanwhile; none where the card can't be
// edited.
function createCardContent(doc_id, toolbar) {
  const editorRoot = newEl('div', 'pane-section editor prose');
  const contentPen = penButton(t('panel.edit_text'), () => setCardEditMode(doc_id, !editor.isEditable()));
  contentPen.classList.add('msg__pen');
  const contentEl = newEl('div', 'msg__content');
  contentEl.append(contentPen, editorRoot);

  const editor = createEditor(editorRoot, {
    name: t('editor.text'),
    toolbar,
    // the focus back on the pen it came from, not the page's start
    onEscape: () => {
      setCardEditMode(doc_id, false);
      contentPen.focus();
    },
    onChange: () => onEdited(doc_id),
    onTick: () => onTicked(doc_id),
    onLinkClick: openLink,
    pickLink: (link, actions) => runAction('linked.text', link, actions, { target: doc_id }),
  });

  editorRoots.set(doc_id, editorRoot);

  contentPen.hidden = !getMeta(doc_id)?.editable || googleLocked(getMeta(doc_id));
  editor.setTickable(!contentPen.hidden);
  return { contentEl, contentPen, editor, editorRoot };
}

// ----------------------------------------------------------------------------
// One card: its head with its actions, event details, chips, attachments,
// the editor's toolbar, and its own editor.
// `thread`: a member of the thread shown -- its head drags it out of the
// thread, and its menu takes it out; `selectable`: a click selects its
// entity, which only makes sense with other cards on screen (a thread, a
// day); `occurrence`: a day card's occurrence of its event (`date`, `end`);
// `onShown`: runs once its content shows (`bindDocContent`).
function createCard(msg, { selectable = false, thread = false, occurrence = null, onShown = null } = {}) {
  const doc_id = msg.doc_id;

  const card = newEl('div', 'msg');

  const { head, ...headParts } = createCardHead(doc_id, thread);
  card.appendChild(head);
  const headBlocks = cardBlocksAt('head', msg);
  card.append(...headBlocks.map(block => block.el));

  // An event's details (features/panel/details.js), refreshed with the
  // chips.
  const detailsEl = newEl('div', 'pane-section props');
  renderCardDetails(detailsEl, msg, occurrence);
  card.appendChild(detailsEl);
  const detailBlocks = cardBlocksAt('details', msg);
  card.append(...detailBlocks.map(block => block.el));

  const chipsEl = newEl('div', 'pane-section msg__chips');
  renderCardChips(doc_id, chipsEl);
  card.appendChild(chipsEl);

  const linksEl = newEl('div', 'pane-section msg__chips');
  renderCardLinks(doc_id, linksEl);
  card.appendChild(linksEl);

  const attachmentsEl = newEl('div', 'pane-section msg__attachments');
  renderCardAttachments(doc_id, attachmentsEl);
  card.appendChild(attachmentsEl);

  const partBlocks = cardBlocksAt('parts', msg);
  card.append(...partBlocks.map(block => block.el));
  const editorToolbar = createEditorToolbar();
  card.appendChild(editorToolbar);

  const { contentEl, contentPen, editor, editorRoot } = createCardContent(doc_id, editorToolbar);
  card.appendChild(contentEl);

  const shown = { setHTML: html => keepSelectedInPlace(card, () => editor.setHTML(html)) };
  const unsubscribeContent = bindDocContent(doc_id, shown, editorRoot, onShown);

  const controller = {
    doc_id, card, editor, contentPen, editorRoot, ...headParts,
    detailsEl, chipsEl, linksEl, attachmentsEl, occurrence, unsubscribeContent,
    blocks: [...headBlocks, ...detailBlocks, ...partBlocks],
  };
  shownCards.set(doc_id, controller);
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
      clickedCard = doc_id;
      selectDocument(doc_id);
      clickedCard = null;
    });
  }

  return controller;
}

// ----------------------------------------------------------------------------
// The card `doc_id` in edit mode, or out of it, saving as it leaves; `focus`:
// its text takes the focus.
function setCardEditMode(doc_id, on, focus = true) {
  if (on && activeEditId && activeEditId !== doc_id) {
    setCardEditMode(activeEditId, false);
  }

  const controller = shownCards.get(doc_id);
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
function destroyCard(doc_id) {
  const controller = shownCards.get(doc_id);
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
  shownCards.delete(doc_id);
  if (activeEditId === doc_id) activeEditId = null;
  if (editing) reportEditing();
}

// ----------------------------------------------------------------------------
// The card in edit mode, if any, leaves it, saving as it does (closing the
// app, switching the vault: `leaveEditModes`,
// features/lenses/topic-page.js).
export function leaveCardEditMode() {
  if (activeEditId) setCardEditMode(activeEditId, false);
}

// ----------------------------------------------------------------------------
// What the side panel shows is decided in exactly one place, `renderPanel`
// (above), from a single subscription over everything it depends on; a
// transaction's card draws itself in the view it leaves it
// (features/panel/transaction.js).
store.subscribe([
  state => state.selected_lens, state => state.selected_day?.getTime(), state => state.selected_entity,
  state => state.selected_thread, state => state.selected_transaction, state => state.selected_leg,
  state => state.selected_new, state => state.selected_chat, state => state.selected_rev, state => state.cards_rev,
  chatShown,
], (_values, state) => renderPanel(state));

// The cards' heads, event details, chips, links, attachments and threads
// lines show the entities and threads as they are now.
store.subscribe(state => state.entities_rev, refreshCardChips);

// A topic was added or renamed: only its chips show its name, so they
// alone are refreshed rather than rebuilding the panel (and its editors).
store.subscribe(state => state.topics_rev, renameTopicChips);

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
