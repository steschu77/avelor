// The lens header (panel.md#topics): the selected topic's name with its
// pen, what is missing and next for it, the words filtering (ui.md#words) and
// the active labels with the "+" that filters by another one
// (ui.md#vault-panel), what the topic is, and its menu at the end (the
// pill's, features/topics.js, with Kind and Link to). The name, Missing and
// Next open its page (features/lenses/topic-page.js).

import { $, newEl, oncePerFrame, titled } from '../core/dom.js';
import { compareText } from '../core/format.js';
import { t } from '../core/text.js';
import { NO_WORDS, store, vaultOpen } from '../model/state.js';
import { registerAction } from '../core/actions.js';
import { NO_TOPIC, assistantConversations, entities, matchesFilter, topicScope, topics } from '../model/entities.js';
import { setTitle, setTopic } from '../model/structure.js';
import { nextOf } from '../model/topics.js';
import { iconEl } from '../ui/icons.js';
import { menuOnRightClick, showMenu } from '../ui/menu.js';
import { drawRows, editTextInPlace } from '../ui/field.js';
import { selectFilter, selectLens } from './selection.js';
import { chipRemove, labelChips } from './chips.js';
import { BLUEPRINTS, checksOf, factsOf, kindOf, withBlueprint } from '../model/blueprint.js';
import { tripLine } from '../model/trip.js';
import { factText } from './facts.js';
import { leaveEditModes, linkPick, showTopicPage } from './lenses/topic-page.js';
import { renameSelected } from './panel/panel.js';
import { showLinkMenu } from './linked.js';
import { vaultSources } from './sources.js';
import { topicMenu } from './topics.js';

const topicNameEl = $('topic-name');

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
// once per entity of an indexing. The Assistant and the Topics lens follow none
// of them, so they are hidden while one shows; the filter stays.
const withoutChips = lens => lens === 'assistant' || lens === 'topics';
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
  labelFilterEl.hidden = withoutChips(selected_lens);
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
  labelAddBtn.hidden = withoutChips(store.getState().selected_lens)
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

// Rename the selected topic in the header itself, like its sidebar pill
// (`editTopic`): the host writes the new title and pushes the topic
// back as `entity`, which renames the header.
function editTopicName() {
  const topic_id = topicScope();
  if (!topic_id) return;
  editTextInPlace(topicNameEl, () => topics.get(topic_id)?.name ?? '',
    title => setTitle(topic_id, title));
}

// Beside the name what matters in every lens: Missing and Next, each while it
// has any; and at the head's end what the topic is, a trip's days, nights and
// route (`tripLine`), another's first two facts with a value as their rows say
// them. Looked at once per frame, not once per entity of an indexing.
const topicChecksEl = $('topic-checks');
const topicSummaryEl = $('topic-summary');
const scheduleChecks = oncePerFrame(renderChecks);
store.subscribe([state => state.selected_topic, state => state.topics_rev, state => state.entities_rev], () => scheduleChecks());

function renderChecks() {
  const topic = topics.get(topicScope());
  const rows = [];
  if (topic) {
    const checks = checksOf(topic.id, topic.topic);
    const next = nextOf(topic.id, checks).length;
    if (checks.missing.length) rows.push(['missing', checkChip(t('bp.missing'), checks.missing.length, 'missing')]);
    if (next) rows.push(['next', checkChip(t('props.next'), next, 'next')]);
  }
  drawRows(topicChecksEl, rows, renderChecks);
  topicChecksEl.hidden = !topicChecksEl.children.length;
  topicSummaryEl.textContent = topic ? topicSummary(topic) : '';
  topicSummaryEl.title = topicSummaryEl.textContent;
}

function checkChip(label, n, part) {
  const chip = newEl('button', 'tool label', label);
  chip.type = 'button';
  chip.dataset.focusKey = part;
  chip.append(newEl('span', 'meta', String(n)));
  chip.addEventListener('click', () => showTopicPage(part));
  return chip;
}

function topicSummary({ id, topic }) {
  const trip = tripLine(id, topic);
  if (trip !== null) return trip;
  const set = value => value != null && value !== '' && !(Array.isArray(value) && !value.length);
  return factsOf(topic).filter(fact => set(fact.value)).slice(0, 2)
    .map(fact => factText(fact, topic)).join(' \u00b7 ');
}

// A topic New topic just made, selected: its page shows, and its name opens
// to be edited in place (features/sidebar.js).
export function openNewTopic() {
  showTopicPage();
  editTopicName();
}

// The pen renames the topic (ui.md#the-pen); a click on its name opens its
// page.
const topicRenameBtn = $('topic-rename-btn');
topicRenameBtn.addEventListener('click', editTopicName);
topicNameEl.addEventListener('click', () => {
  if (topicScope() && !topicNameEl.hasAttribute('contenteditable')) showTopicPage();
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
// The topic's menu, its pill's (`topicMenu`) with the header's Kind, while
// it is a general project, and Link to: panel.md#topics,
// panel.md#blueprint. The description is saved before a delete. A
// right-click on the head opens it too.
const topicMoreBtn = $('topic-more-btn');
topicMoreBtn.addEventListener('click', () => showMenu(topicMoreBtn, headerMenu()));
menuOnRightClick(topicMoreBtn.parentElement, topicMoreBtn, headerMenu);

function headerMenu() {
  const topic = topics.get(topicScope());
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
  return topicMenu(id, topicMoreBtn, { more, beforeDelete: leaveEditModes });
}

// The pen and the menu follow the selected topic: the pen while the host
// may write its file, the menu named after it.
store.subscribe(
  [state => state.selected_topic, state => state.topics_rev],
  () => {
    const topic = topics.get(topicScope());
    topicRenameBtn.hidden = !topic?.writable;
    topicNameEl.classList.toggle('topic-name--opens', Boolean(topic));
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
