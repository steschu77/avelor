// The lens header (panel.md#topics): the selected topic's name with its
// pen, the words filtering (ui.md#words) and the active labels with the "+"
// that filters by another one (ui.md#vault-panel), its menu at the end (the
// pill's, features/topics.js, with Kind and Link to), and the
// topic's details -- its own labels and link, and the description, an
// editor bound like any document's (saving.md) with its pen. Also
// `leaveEditModes`, which takes every editor out of edit mode, the cards'
// and the description (closing the app, switching the vault).

import { $, newEl, oncePerFrame, titled } from '../core/dom.js';
import { compareText } from '../core/format.js';
import { t } from '../core/text.js';
import { createEditor } from '../editor/editor.js';
import { serializeMarkdown } from '../editor/markdown.js';
import { NO_WORDS, savePrefs, store, vaultOpen } from '../model/state.js';
import { registerAction } from '../core/actions.js';
import { NO_TOPIC, assistantConversations, entities, matchesFilter, topicScope, topics } from '../model/entities.js';
import { linksOf } from '../model/links.js';
import {
  beginEditSession, bindDocContent, editorRoots, endEditSession, onEdited, onTicked, reportEditing, trySave,
} from '../model/documents.js';
import { addLink, removeLink, setLabels, setTitle, setTopic } from '../model/structure.js';
import { iconEl } from '../ui/icons.js';
import { menuOnRightClick, showMenu } from '../ui/menu.js';
import { createEditorToolbar } from '../ui/toolbar.js';
import { drawRows, editTextInPlace } from '../ui/field.js';
import { openLink, selectFilter, selectLens } from './selection.js';
import { showBlueprint } from './blueprint.js';
import { addChip, chipRemove, labelChips, linkChip } from './chips.js';
import { BLUEPRINTS, checksOf, detailsOpen, detailsPrefs, factsOf, kindOf, withBlueprint } from '../model/blueprint.js';
import { tripLine } from '../model/trip.js';
import { factText } from './facts.js';
import { leaveCardEditMode, renameSelected } from './panel/panel.js';
import { linkMenuChip, showLinkMenu, showTextLinkMenu } from './linked.js';
import { vaultSources } from './sources.js';
import { topicMenu } from './topics.js';

const topicNameEl = $('topic-name');
const topicDescEl = $('topic-desc');

// The header names the selected topic, No topic or All Topics;
// `topics_rev` catches a rename. A name being edited in place is left
// alone.
store.subscribe(
  [state => state.selected_topic, state => state.topics_rev],
  ([selected_topic]) => {
    if (topicNameEl.hasAttribute('contenteditable')) return;
    if (selected_topic === NO_TOPIC) topicNameEl.textContent = t('sidebar.no_topic');
    else if (selected_topic) topicNameEl.textContent = topics.get(selected_topic)?.name ?? '';
    else topicNameEl.textContent = t('sidebar.all_topics');
  });

// The filter's chips after the name, the "+" and Clear filters:
// ui.md#vault-panel. A chip that is pressed stays until its click has run
// (`drawRows`). Whether any label is in use is looked at once per frame, not
// once per entity of an indexing. The Assistant lens follows none of them, so
// they are hidden while it shows; the filter stays.
const labelFilterEl = $('label-filter');
const labelAddBtn = $('label-add-btn');
const clearFiltersBtn = $('clear-filters-btn');
store.subscribe(
  [state => state.selected_labels, state => state.word_filter, state => state.selected_source,
    state => state.watches_rev, state => state.accounts_rev, state => state.selected_lens],
  renderFilterChips);
clearFiltersBtn.addEventListener('click', () => selectFilter({ selected_source: null, selected_labels: [], ...NO_WORDS }));

function renderFilterChips() {
  const { selected_labels, word_filter, selected_source, selected_lens } = store.getState();
  const labels = labelChips(selected_labels,
    next => selectFilter({ selected_labels: next }),
    label => t('header.stop_label', { label }));
  const rows = [
    ...(word_filter ? [['words', wordsChip(word_filter.text)]] : []),
    ...sourceChips(selected_source).map(chip => ['source', chip]),
    ...labels.map((chip, i) => [`label:${selected_labels[i]}`, chip]),
  ];
  drawRows(labelFilterEl, rows, renderFilterChips);
  labelFilterEl.hidden = selected_lens === 'assistant';
  clearFiltersBtn.hidden = labelFilterEl.hidden || rows.length < 2;
}

// The words' chip: the words searched, and an x that empties the box.
function wordsChip(text) {
  const chip = newEl('span', 'chip chip--words');
  chip.title = t('header.every_word');
  const remove = chipRemove(t('header.clear_filter'), () => selectFilter({ ...NO_WORDS }), 'words-remove');
  chip.append(iconEl('#i-search'), newEl('span', '', text.trim()), remove);
  return chip;
}

// The source's chip: its icon and name, and an x that ends the filter; none
// while the source isn't listed yet.
function sourceChips(selected_source) {
  const source = selected_source && vaultSources().find(s => s.key === selected_source);
  if (!source) return [];
  const chip = newEl('span', 'chip chip--source');
  const remove = chipRemove(t('header.stop_source', { source: source.name }), () => selectFilter({ selected_source: null }), 'source-remove');
  chip.append(iconEl(source.icon), newEl('span', '', source.name), remove);
  return [chip];
}
const scheduleLabelAdd = oncePerFrame(() => {
  labelAddBtn.hidden = store.getState().selected_lens === 'assistant'
    || ![...entities.values()].some(doc => doc.labels?.length);
});
store.subscribe([state => state.entities_rev, state => state.selected_lens], scheduleLabelAdd);

// The "+" menu: every label in use but the active ones, filtered as typed,
// each with what the filter would show with it added; one that would show
// nothing is dim.
labelAddBtn.addEventListener('click', () => {
  const state = store.getState();
  const counts = new Map(); // label -> the entities in the filter carrying it
  for (const doc of entities.values()) {
    const shown = matchesFilter(doc, state);
    for (const label of doc.labels ?? []) counts.set(label, (counts.get(label) ?? 0) + (shown ? 1 : 0));
  }
  const items = [...counts.keys()].filter(label => !state.selected_labels.includes(label))
    .sort(compareText)
    .map(label => ({
      label: label,
      hint: String(counts.get(label)),
      dim: !counts.get(label),
      run: () => selectFilter({ selected_labels: [...store.getState().selected_labels, label] }),
    }));
  showMenu(labelAddBtn, items.length ? items : [{ label: t('header.no_other_labels'), dim: true }],
    { head: t('header.filter_label'), filter: { placeholder: t('header.filter_labels') } });
});

// The selected topic's details under the header, shown while Details,
// the fold under the head, is unfolded: its own labels and link, the
// description -- its file's body in an editor, loaded and saved like any
// document (saving.md) -- and its blueprint (features/blueprint.js). The
// description's pen, at the end of its first line, toggles edit mode,
// Escape leaves it. While it is empty and not being edited, "+ Description"
// stands in its place, where the host can write the topic.
const topicFoldBtn = $('topic-fold-btn');
const topicAboutEl = $('topic-about');
const topicDescBtn = $('topic-desc-btn');
const topicDescAddBtn = $('topic-desc-add');
let descTopicId = null; // the topic the details are bound to
let unbindTopicDesc = null;
const topicDescToolbar = createEditorToolbar();
topicDescEl.before(topicDescToolbar);
const topicDescEditor = createEditor(topicDescEl, {
  name: t('editor.text'),
  toolbar: topicDescToolbar,
  onEscape: () => {
    setTopicDescEditMode(false);
    topicDescBtn.focus();
  },
  onChange: () => onEdited(descTopicId),
  onTick: () => onTicked(descTopicId),
  onLinkClick: openLink,
  pickLink: (link, actions) => showTextLinkMenu(link, actions, { target: descTopicId }),
});

// The fold is the topic's own: as it was left for it, else unfolded for
// a topic with a blueprint (`detailsOpen`, kept in the preferences).
function topicUnfolded() {
  const topic = topics.get(descTopicId);
  return Boolean(topic) && detailsOpen(store.getState().prefs, topic.id, topic.topic);
}

function updateTopicDesc() {
  const shown = Boolean(descTopicId) && topicUnfolded();
  topicFoldBtn.setAttribute('aria-expanded', String(shown));
  scheduleFolded();
  const writable = Boolean(topics.get(descTopicId)?.writable);
  renderTopicProps();
  const empty = !topicDescEditor.isEditable() && serializeMarkdown(topicDescEl).trim() === '';
  topicAboutEl.hidden = !shown || empty;
  topicDescBtn.hidden = !writable;
  topicDescEditor.setTickable(writable);
  topicDescAddBtn.hidden = !shown || !empty || !writable;
  showBlueprint(shown ? descTopicId : null);
}

// The topic's own labels and links (vault.md#metadata) in its details,
// under the head: its labels as a card's chips with an x and "+" (labels
// only, `addChip`), its links as chips with an x and "+" that adds one
// (`linkMenuChip`, offering entities beyond the topic itself), while the
// host can write the topic (`setLabels`, `addLink`). The label chips
// after the name are the filter's. Drawn as those (`drawRows`).
const topicPropsEl = $('topic-props');

function renderTopicProps() {
  const topic = topicUnfolded() ? topics.get(descTopicId) : null;
  const rows = [];
  if (topic) {
    const { id, labels, writable } = topic;
    rows.push(...labelChips(labels, writable ? next => setLabels(id, next) : null)
      .map((chip, i) => [`${id}:label:${labels[i]}`, chip]));
    if (writable) rows.push([`${id}:add`, addChip({ topics: [], labels }, { onAddLabel: label => setLabels(id, [...labels, label]) })]);
    for (const to of linksOf(id).to) {
      rows.push([`${id}:to:${to}`, linkChip(to, { key: `to:${to}`, onRemove: writable ? () => removeLink(id, to) : null })]);
    }
    if (writable) rows.push([`${id}:link`, linkMenuChip(t('header.link_to'), linkPick(id))]);
  }
  drawRows(topicPropsEl, rows, renderTopicProps);
  topicPropsEl.hidden = !topicPropsEl.children.length;
}

function setTopicDescEditMode(on) {
  if (!descTopicId) return;
  if (!on && topicDescEditor.isEditable()) {
    trySave(descTopicId);
    endEditSession(descTopicId);
  }
  if (on && !topicDescEditor.isEditable()) beginEditSession(descTopicId);
  topicDescEditor.setEditable(on);
  topicDescBtn.setAttribute('aria-pressed', String(on));
  updateTopicDesc();
  reportEditing();
}

// Every editor leaves edit mode -- the card being edited, the topic
// description -- saving as it does (closing the app, switching the vault,
// an undo).
export function leaveEditModes() {
  leaveCardEditMode();
  if (topicDescEditor.isEditable()) setTopicDescEditMode(false);
}

// Rename the selected topic in the header itself, like its sidebar pill
// (`editTopic`): the host writes the new title and pushes the topic
// back as `entity`, which renames the header.
function editTopicName() {
  const topic_id = descTopicId;
  if (!topic_id) return;
  editTextInPlace(topicNameEl, () => topics.get(topic_id)?.name ?? '',
    title => setTitle(topic_id, title));
}

// Folding while the description is edited saves it first.
function foldTopicDetails(unfold) {
  if (!descTopicId) return;
  if (!unfold) setTopicDescEditMode(false);
  savePrefs(detailsPrefs(store.getState().prefs, descTopicId, unfold));
  updateTopicDesc();
}

topicFoldBtn.addEventListener('click', () => foldTopicDetails(!topicUnfolded()));

// While the details are folded, what matters stands outside them: Missing
// and Next beside the name, each while it has any, a click unfolding the
// details with that list open; and after Details what the topic is, a
// trip's days, nights and route (`tripLine`), another's first two facts
// with a value as their rows say them. Looked at once per frame.
const topicChecksEl = $('topic-checks');
const topicSummaryEl = $('topic-summary');
const scheduleFolded = oncePerFrame(renderFolded);

function renderFolded() {
  const topic = topics.get(descTopicId);
  const folded = Boolean(topic) && !topicUnfolded();
  const rows = [];
  if (folded) {
    const { missing, next } = checksOf(topic.id, topic.topic);
    if (missing.length) rows.push(['missing', checkChip(t('bp.missing'), missing.length, 'missing')]);
    if (next.length) rows.push(['next', checkChip(t('props.next'), next.length, 'next')]);
  }
  drawRows(topicChecksEl, rows, renderFolded);
  topicChecksEl.hidden = !topicChecksEl.children.length;
  const summary = folded ? topicSummary(topic) : '';
  topicSummaryEl.textContent = summary ? `\u00b7 ${summary}` : '';
}
// The details follow the topic, its members and the preferences, once per
// frame, not once per entity of an indexing.
const scheduleTopicDesc = oncePerFrame(updateTopicDesc);
store.subscribe([state => state.topics_rev, state => state.entities_rev, state => state.prefs], () => scheduleTopicDesc());

function checkChip(label, n, list) {
  const chip = newEl('button', 'tool label', label);
  chip.type = 'button';
  chip.dataset.focusKey = list;
  chip.append(newEl('span', 'meta', String(n)));
  chip.addEventListener('click', () => {
    foldTopicDetails(true);
    showBlueprint(descTopicId, list);
  });
  return chip;
}

function topicSummary({ id, topic }) {
  const trip = tripLine(id, topic);
  if (trip !== null) return trip;
  const set = value => value != null && value !== '' && !(Array.isArray(value) && !value.length);
  return factsOf(topic).filter(fact => set(fact.value)).slice(0, 2)
    .map(fact => factText(fact, topic)).join(' \u00b7 ');
}

// A topic New topic just made, selected: its details
// unfold to be filled in, and its name opens to be edited in place
// (features/sidebar.js).
export function openNewTopic() {
  foldTopicDetails(true);
  editTopicName();
}

// The pen renames the topic, and so does a click on its name
// (ui.md#the-pen).
const topicRenameBtn = $('topic-rename-btn');
topicRenameBtn.addEventListener('click', editTopicName);
topicNameEl.addEventListener('click', () => {
  if (!topicRenameBtn.hidden && !topicNameEl.hasAttribute('contenteditable')) editTopicName();
});

// F2 renames what has the focus or is selected (ui.md#the-pen): a focused
// pill, by its pen; else the card or the thread in the panel
// (`renameSelected`); else the topic in the header. Nothing while none
// can be written.
registerAction({
  id: 'rename', group: 'edit', title: t('panel.rename'), icon: '#i-edit', shortcut: 'F2', outsideFields: true,
  when: vaultOpen,
  run: () => {
    const pen = document.activeElement?.closest?.('.nav-item')?.querySelector('.nav-item__pen');
    if (pen) pen.click();
    else if (!renameSelected() && !topicRenameBtn.hidden) editTopicName();
  },
});
topicDescBtn.addEventListener('click',
  () => setTopicDescEditMode(!topicDescEditor.isEditable()));
topicDescAddBtn.addEventListener('click', () => {
  setTopicDescEditMode(true);
  topicDescEl.focus();
});

// The topic's menu, its pill's (`topicMenu`) with the header's Kind, while
// it is a general project, and Link to: panel.md#topics,
// panel.md#blueprint. The description is saved before a delete. A
// right-click on the head opens it too.
const topicMoreBtn = $('topic-more-btn');
topicMoreBtn.addEventListener('click', () => showMenu(topicMoreBtn, headerMenu()));
menuOnRightClick(topicMoreBtn.parentElement, topicMoreBtn, headerMenu);

function headerMenu() {
  const topic = topics.get(descTopicId);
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
  if (writable) {
    more.push({
      label: t('topic.link_to'),
      run: () => showLinkMenu(topicMoreBtn, linkPick(id)),
    });
  }
  return topicMenu(id, topicMoreBtn, { more, beforeDelete: () => setTopicDescEditMode(false) });
}

// What a topic may link to: the entities beyond the topic itself.
function linkPick(id) {
  return {
    target: id, scope: state => ({ ...state, selected_topic: null }), skip: linksOf(id).to, onPick: other => addLink(id, other),
  };
}

// The pen and the menu follow the selected topic: the pen while the host
// may write its file, the menu named after it.
store.subscribe(
  [state => state.selected_topic, state => state.topics_rev],
  () => {
    const topic = topics.get(topicScope());
    topicRenameBtn.hidden = !topic?.writable;
    topicNameEl.classList.toggle('renamable', Boolean(topic?.writable));
    topicMoreBtn.hidden = !topic;
    if (topic) titled(topicMoreBtn, t('menu.actions', { name: topic.name || t('untitled') }));
  });

// Ask, the Assistant lens about the topic (features/lenses/assistant.js),
// from every other lens: marked with a dot and titled with how many, as a
// card's is, while there are conversations about it.
const topicAskBtn = $('topic-ask-btn');
topicAskBtn.addEventListener('click', () => selectLens('assistant'));
const renderTopicAsk = oncePerFrame(() => {
  const count = topicAskBtn.hidden ? 0 : assistantConversations(topicScope()).length;
  topicAskBtn.toggleAttribute('data-conversations', count > 0);
  if (count) topicAskBtn.title = t('panel.chat_count', { n: count });
  else topicAskBtn.removeAttribute('title');
});
store.subscribe(
  [topicScope, state => state.selected_lens, state => state.entities_rev],
  ([topic, selected_lens]) => {
    topicAskBtn.hidden = !topic || selected_lens === 'assistant';
    renderTopicAsk();
  });

// Another topic selected: the outgoing one is saved first; its fold is
// its own. All Topics and No topic have no details.
store.subscribe(state => state.selected_topic, () => {
  if (descTopicId) {
    setTopicDescEditMode(false);
    unbindTopicDesc();
    editorRoots.delete(descTopicId);
  }
  descTopicId = topicScope();
  topicFoldBtn.hidden = !descTopicId;
  $('topic-fold').scrollTop = 0;
  topicDescEditor.setHTML('');
  if (descTopicId) {
    editorRoots.set(descTopicId, topicDescEl);
    unbindTopicDesc = bindDocContent(
      descTopicId, topicDescEditor, topicDescEl, updateTopicDesc);
  }
  updateTopicDesc();
});
