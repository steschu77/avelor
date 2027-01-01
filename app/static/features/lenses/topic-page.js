// A topic's page (ui.md#topics-lens), the Topics lens while it shows a topic:
// its icon, its name with its pen, Ask, Show in Documents and its menu (the pill's,
// features/topics.js, with Kind and Link to); its description, an editor bound
// like any document's (saving.md) while the page shows, with its pen; its facts, its own labels
// and links; a trip's route (features/route.js) and, while its days are open,
// its When (features/when.js); how far it is; then Missing, Next, Documents,
// Money and its conversations. A part without content isn't there. Also
// `leaveEditModes`, which takes every editor out of edit mode, the cards' and
// the description (closing the app, switching the vault).

import { registerAction } from '../../core/actions.js';
import { $, newEl, titled } from '../../core/dom.js';
import { amountText, shortDate, signedAmount } from '../../core/format.js';
import { t } from '../../core/text.js';
import { createEditor } from '../../editor/editor.js';
import { serializeMarkdown } from '../../editor/markdown.js';
import { recurringPaymentOf, transactionName } from '../../model/bank.js';
import { BLUEPRINTS, checksOf, kindIcon, kindOf, withBlueprint } from '../../model/blueprint.js';
import {
  beginEditSession, bindDocContent, editorRoots, endEditSession, onEdited, onTicked, reportEditing, trySave,
} from '../../model/documents.js';
import { assistantConversations, pageTopic, topics } from '../../model/entities.js';
import { linksOf } from '../../model/links.js';
import { store, vaultOpen } from '../../model/state.js';
import { addLink, removeLink, setLabels, setTitle, setTopic } from '../../model/structure.js';
import { moneyOf, nextOf } from '../../model/topics.js';
import { whenOf } from '../../model/when.js';
import { drawRows, editTextInPlace } from '../../ui/field.js';
import { KIND_ICONS, iconEl, transactionIcon } from '../../ui/icons.js';
import { menuOnRightClick, showMenu } from '../../ui/menu.js';
import { createEditorToolbar, toolButton } from '../../ui/toolbar.js';
import { documentRows, factRows, gapRow, itemEl, nextRow, progressText } from '../blueprint.js';
import { addChip, labelChips, linkChip } from '../chips.js';
import { linkMenuChip, showLinkMenu, showTextLinkMenu } from '../linked.js';
import { askAbout } from '../panel/chat-view.js';
import { leaveCardEditMode, renameSelected } from '../panel/panel.js';
import { routeEls } from '../route.js';
import { openLink, openTopic, selectDocument, selectFilter, selectTransaction } from '../selection.js';
import { topicMenu } from '../topics.js';
import { whenEls } from '../when.js';
import { invalidateLenses } from './registry.js';

const pageEl = $('topic-page');
const faceEl = $('topic-face');
const nameEl = $('topic-name');
const renameBtn = $('topic-rename-btn');
const askBtn = $('topic-ask-btn');
const documentsBtn = $('topic-documents-btn');
const moreBtn = $('topic-more-btn');
const descEl = $('topic-desc');
const descBtn = $('topic-desc-btn');
const descAddBtn = $('topic-desc-add');
const descAllBtn = $('topic-desc-all');
const factsEl = $('topic-facts');
const propsEl = $('topic-props');
const planEl = $('topic-plan');
const partsEl = $('topic-parts');

const render = () => invalidateLenses('topics');

// ----------------------------------------------------------------------------
// The name: its pen or F2 edits it in place (ui.md#the-pen), and the host
// pushes the topic back as `entity`, which renames it here.
renameBtn.addEventListener('click', editName);

function editName() {
  const id = drawnId;
  editTextInPlace(nameEl, () => topics.get(id)?.name ?? '', title => setTitle(id, title));
}

// The page of the topic `id`, just made by New topic (features/sidebar.js),
// shows, and its name opens to be edited.
let toName = null;
export function openNewTopic(id) {
  toName = id;
  openTopic(id);
  render();
}

// F2 renames what has the focus or is selected (ui.md#the-pen): a focused
// pill, by its pen; else the card or the thread in the panel
// (`renameSelected`); else the topic whose page shows. Nothing while none
// can be written.
registerAction({
  id: 'rename', group: 'edit', title: t('panel.rename'), icon: '#i-edit', shortcut: 'F2', outsideFields: true,
  when: vaultOpen,
  run: () => {
    const pen = document.activeElement?.closest?.('.nav-item')?.querySelector('.nav-item__pen');
    const { selected_lens, vault_expanded } = store.getState();
    const shown = selected_lens === 'topics' && !vault_expanded && !pageEl.hidden;
    if (pen) pen.click();
    else if (!renameSelected() && shown && !renameBtn.hidden) editName();
  },
});

// Ask: the topic's newest conversation in the panel, or a new one about it.
askBtn.addEventListener('click', () => askAbout(drawnId));

// Show in Documents, Show in Bank: the lens, the topic its filter.
const showIn = lens => selectFilter({ topics: [drawnId] }, { selected_lens: lens });
documentsBtn.addEventListener('click', () => showIn('documents'));

// Its menu, a right-click on the name's line too. The description is saved
// before a delete.
moreBtn.addEventListener('click', () => showMenu(moreBtn, pageMenu()));
menuOnRightClick(moreBtn.parentElement, moreBtn, pageMenu);

function pageMenu() {
  const topic = topics.get(drawnId);
  if (!topic) return [];
  const { id, writable } = topic;
  const more = [];
  const kind = kindOf(topic.topic);
  if (writable && kind?.name === 'project') {
    more.push({
      label: t('topic.kind'),
      items: BLUEPRINTS.map(blueprint => ({
        label: blueprint.title, icon: blueprint.icon, desc: blueprint.note, checked: blueprint === kind,
        run: () => blueprint.name !== topic.topic.blueprint && setTopic(id, withBlueprint(topic.topic, blueprint)),
      })),
    });
  }
  if (writable) more.push({ label: t('topic.link_to'), run: () => showLinkMenu(moreBtn, linkPick(id)) });
  return topicMenu(id, moreBtn, { more, beforeDelete: leaveEditModes });
}

// ----------------------------------------------------------------------------
// The description: bound to the topic while its page shows, and saved when
// the topic or the lens is left. The pen toggles edit mode, Escape leaves it.
// While it is empty and not being edited, "+ Description" stands in its place,
// where the host can write the topic. A long one shows its first lines, then
// Show all.
let boundId = null;
let unbind = null;
let inFull = false;
const toolbar = createEditorToolbar();
descEl.before(toolbar);
const descEditor = createEditor(descEl, {
  name: t('editor.text'),
  toolbar,
  onEscape: () => {
    setDescEditMode(false);
    descBtn.focus();
  },
  onChange: () => onEdited(boundId),
  onTick: () => onTicked(boundId),
  onLinkClick: openLink,
  pickLink: (link, actions) => showTextLinkMenu(link, actions, { target: boundId }),
});

function bindDescription(id) {
  if (boundId) {
    setDescEditMode(false);
    unbind();
    editorRoots.delete(boundId);
  }
  boundId = id;
  inFull = false;
  descEditor.setHTML('');
  if (id) {
    editorRoots.set(id, descEl);
    unbind = bindDocContent(id, descEditor, descEl, renderDescription);
  }
  renderDescription();
}
store.subscribe(pageTopic, bindDescription);

function renderDescription() {
  const writable = Boolean(topics.get(boundId)?.writable);
  const editing = descEditor.isEditable();
  const empty = !editing && serializeMarkdown(descEl).trim() === '';
  descEl.hidden = empty;
  descBtn.hidden = !writable || empty;
  descAddBtn.hidden = !writable || !empty;
  descEditor.setTickable(writable);
  foldDescription();
}

function foldDescription() {
  const fold = !inFull && !descEditor.isEditable();
  descEl.classList.toggle('is-folded', fold);
  const cut = fold && descEl.scrollHeight > descEl.clientHeight + 1;
  descEl.classList.toggle('is-cut', cut);
  descAllBtn.hidden = !cut && !(inFull && !descEditor.isEditable());
  descAllBtn.textContent = inFull ? t('topics.show_less') : t('topics.show_all');
}
// how much its first lines hold follows the width
new ResizeObserver(foldDescription).observe(descEl);

descAllBtn.addEventListener('click', () => {
  inFull = !inFull;
  foldDescription();
});
descBtn.addEventListener('click', () => setDescEditMode(!descEditor.isEditable()));
descAddBtn.addEventListener('click', () => {
  setDescEditMode(true);
  descEl.focus();
});

function setDescEditMode(on) {
  if (!boundId || on === descEditor.isEditable()) return;
  if (on) {
    beginEditSession(boundId);
  } else {
    trySave(boundId);
    endEditSession(boundId);
  }
  descEditor.setEditable(on);
  descBtn.setAttribute('aria-pressed', String(on));
  renderDescription();
  reportEditing();
}

// Every editor leaves edit mode -- the card being edited, the topic
// description -- saving as it does (closing the app, switching the vault,
// an undo, before the topic is deleted).
export function leaveEditModes() {
  leaveCardEditMode();
  setDescEditMode(false);
}

// ----------------------------------------------------------------------------
// The page of `topic`, drawn anew on every change, but for what is typed in or
// pressed (`drawRows`).
let drawnId = null;
export function renderTopicPage(topic) {
  const { id, topic: block, writable } = topic;
  const ctx = { id, topic: block, writable };
  const checks = checksOf(id, block);
  faceEl.replaceChildren(iconEl(kindIcon(block)));
  faceEl.title = kindOf(block)?.title ?? '';
  renderTitle(topic);
  renderDescription();
  drawRows(factsEl, factRows(ctx, checks.progress), render);
  drawRows(propsEl, propRows(topic), render);
  propsEl.hidden = !propsEl.children.length;

  const when = whenOf(block);
  const progress = progressText(checks);
  drawRows(planEl, [
    [`${id}:route`, ...routeEls(ctx, render)],
    ...(when ? [[`${id}:when`, partEl('when', t('props.when'), when.fits.length || null, whenEls(ctx, when, render))]] : []),
    ...(progress ? [[`${id}:progress`, newEl('p', 'meta topic__progress', progress)]] : []),
  ], render);
  planEl.hidden = !planEl.children.length;

  const next = nextOf(id, checks);
  const parts = {
    missing: [t('bp.missing'), checks.missing.map(gap => gapRow(gap, ctx))],
    next: [t('props.next'), next.map(nextRow)],
    documents: [t('types.documents'), block?.documents?.length ? documentRows(ctx, checks.missing) : []],
  };
  const money = moneyOf(id, block);
  const conversations = assistantConversations(id);
  askBtn.toggleAttribute('data-conversations', conversations.length > 0);
  askBtn.title = conversations.length ? t('panel.chat_count', { n: conversations.length }) : '';
  const part = (name, title, rows) => (rows.length ? [[`${id}:${name}`, partEl(name, title, rows.length, rows)]] : []);
  drawRows(partsEl, [
    ...Object.entries(parts).flatMap(([name, [title, rows]]) => part(name, title, rows)),
    ...(money ? [[`${id}:money`, moneyEl(money)]] : []),
    ...part('conversations', t('types.conversations'), conversations.map(conversationRow)),
  ], render);

  if (id !== drawnId) pageEl.scrollTop = 0;
  drawnId = id;
  if (toName === id) editName();
  toName = null;
}

// The name's line; a name being edited in place is left alone.
function renderTitle({ name, writable }) {
  if (!nameEl.hasAttribute('contenteditable')) nameEl.textContent = name || t('untitled');
  renameBtn.hidden = !writable;
  titled(moreBtn, t('menu.actions', { name: name || t('untitled') }));
}

// A part under its head, `note` at the head's end.
function partEl(part, name, count, rows, note = null) {
  const el = newEl('section', 'topic__part');
  el.dataset.part = part;
  const head = newEl('div', 'section-head label', name);
  if (count !== null) head.append(newEl('span', 'meta', String(count)));
  if (note) head.append(newEl('span', 'section-head__note', note));
  el.append(head, ...rows);
  return el;
}

// Its own labels and links (vault.md#metadata): its labels as a card's chips
// with an x and "+" (labels only, `addChip`), its links as chips with an x and
// "+" that adds one (`linkMenuChip`, offering entities beyond the topic
// itself), while the host can write the topic. The label chips in the filter bar
// are the filter's.
function propRows({ id, labels, writable }) {
  const rows = labelChips(labels, writable ? next => setLabels(id, next) : null)
    .map((chip, i) => [`${id}:label:${labels[i]}`, chip]);
  if (writable) rows.push([`${id}:add`, addChip({ topics: [], labels }, { onAddLabel: label => setLabels(id, [...labels, label]) })]);
  for (const to of linksOf(id).to) {
    rows.push([`${id}:to:${to}`, linkChip(to, { key: `to:${to}`, onRemove: writable ? () => removeLink(id, to) : null })]);
  }
  if (writable) rows.push([`${id}:link`, linkMenuChip(t('header.link_to'), linkPick(id))]);
  return rows;
}

// What a topic may link to: the entities beyond the topic itself.
function linkPick(id) {
  return {
    target: id, scope: filter => ({ ...filter, topics: [] }), skip: linksOf(id).to, onPick: other => addLink(id, other),
  };
}

// The money (`moneyOf`): what of the budget is spent, with a bar, or the sum
// of a year; its newest transactions, each opening its card; Show in Bank.
function moneyEl({ budget, spent, year, sum, newest }) {
  const rows = newest.map(({ statement, transaction, day }) => itemEl(
    transactionIcon(null, recurringPaymentOf(transaction)), transactionName(transaction, null), null, {
      action: newEl('span', 'bp__sum', [signedAmount(transaction.amount), day && shortDate(day)].filter(Boolean).join(' \u00b7 ')),
      open: () => selectTransaction(statement.doc_id, transaction.id),
    }));
  if (budget) {
    const bar = newEl('div', `topic__budget${spent > budget ? ' is-over' : ''}`);
    const part = newEl('i');
    part.style.width = `${Math.min(100, Math.max(0, (spent / budget) * 100))}%`;
    bar.append(part);
    rows.unshift(bar);
  }
  if (newest.length) {
    const foot = newEl('div', 'topic__foot');
    foot.append(toolButton(t('topics.in_bank'), t('topics.in_bank_title'), () => showIn('bank'), '', 'in-bank'));
    rows.push(foot);
  }
  const note = budget ? t('count.of_total', { at: amountText(spent), n: amountText(budget) })
    : year ? t('topics.year_sum', { year: String(year), amount: signedAmount(sum) }) : signedAmount(sum);
  return partEl('money', t('topics.money'), null, rows, note);
}

// A conversation with the assistant about the topic, which opens in the panel,
// or beside the entry it is about too.
function conversationRow(doc) {
  return itemEl(KIND_ICONS.conversation.icon, doc.title || t('untitled'), null, {
    action: newEl('span', 'bp__sum', doc.date ? shortDate(doc.date) : ''),
    open: () => selectDocument(doc.doc_id),
  });
}
