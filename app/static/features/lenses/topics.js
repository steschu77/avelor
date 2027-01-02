// The Topics lens (ui.md#topics-lens): the topics as tiles by group
// (`topicGroups`, model/topics.js) -- Projects, Ours, Others' and, folded,
// Done and gone -- each with its kind, what comes next and how much is
// missing, an ended one how and when; a tile opens its topic's page
// (`shown_topic`, features/lenses/topic-page.js), All Topics leads back. Of the
// filter the tiles follow only the topics.

import { everyNewDay } from '../../core/clock.js';
import { $, newEl } from '../../core/dom.js';
import { DATE_FORMAT, parseDate } from '../../core/format.js';
import { t } from '../../core/text.js';
import { ENDS, checksOf, kindIcon, kindOf } from '../../model/blueprint.js';
import { pageTopic, topics } from '../../model/entities.js';
import { store } from '../../model/state.js';
import { nextOf, topicGroups } from '../../model/topics.js';
import { tripLine } from '../../model/trip.js';
import { iconEl } from '../../ui/icons.js';
import { nextText } from '../blueprint.js';
import { openTopic } from '../selection.js';
import { pickNewTopic } from '../sidebar.js';
import { invalidateLenses, registerLens } from './registry.js';
import { renderTopicPage } from './topic-page.js';

const tilesEl = $('topic-tiles');
const pageEl = $('topic-page');
const backBtn = $('topic-back-btn');
const countEl = $('topics-count');

const GROUPS = {
  projects: t('topics.projects'), ours: t('topics.ours'), others: t('topics.others'), gone: t('topics.gone'),
};
let goneShown = false; // Done and gone unfolded, for the session

// What has the focus once the lens is drawn: the way back after a tile, the
// topic's tile after that.
let focusOn = null;
backBtn.addEventListener('click', () => {
  const id = pageTopic();
  focusOn = () => tilesEl.querySelector(`[data-topic="${id}"]`);
  store.setState({ shown_topic: null });
});
tilesEl.addEventListener('click', e => {
  const tile = e.target.closest('[data-topic]');
  if (!tile) return;
  focusOn = () => backBtn;
  openTopic(tile.dataset.topic);
});

store.subscribe([state => state.selected_entity, state => state.me], () => invalidateLenses('topics'));
store.subscribe([state => state.selected_lens, pageTopic], ([lens, topic]) => {
  countEl.hidden = lens !== 'topics' || Boolean(topic);
  invalidateLenses('topics');
});
everyNewDay(() => invalidateLenses('topics'));

function renderTopicsLens() {
  const topic = topics.get(pageTopic());
  tilesEl.hidden = Boolean(topic);
  pageEl.hidden = !topic;
  if (topic) renderTopicPage(topic);
  else renderTiles();
  focusOn?.()?.focus({ preventScroll: true });
  focusOn = null;
}

// ----------------------------------------------------------------------------
function renderTiles() {
  const active = tilesEl.contains(document.activeElement) ? document.activeElement.dataset.topic : null;
  if (active) focusOn ??= () => tilesEl.querySelector(`[data-topic="${active}"]`);
  const { filter } = store.getState();
  const picked = filter.topics.filter(id => topics.has(id));
  const isShown = id => (!picked.length || picked.includes(id)) && !filter.not_topics.includes(id);
  const groups = Object.entries(topicGroups())
    .map(([group, list]) => [group, list.filter(({ id }) => isShown(id))])
    .filter(([, list]) => list.length);
  countEl.textContent = t('topics.count', { n: [...topics.keys()].filter(isShown).length });
  tilesEl.replaceChildren(...(groups.length ? groups.map(renderGroup) : [renderEmpty()]));
}

function renderGroup([group, list]) {
  const el = newEl('section', 'topics__group');
  const head = newEl('div', 'section-head label');
  el.append(head);
  const folds = group === 'gone';
  if (folds) {
    const fold = newEl('button', 'tool label topics__fold');
    fold.type = 'button';
    fold.setAttribute('aria-expanded', String(goneShown));
    fold.append(iconEl('#i-chevron-down', 'disclosure'), GROUPS[group]);
    fold.addEventListener('click', () => {
      goneShown = !goneShown;
      focusOn = () => tilesEl.querySelector('.topics__fold');
      invalidateLenses('topics');
    });
    head.append(fold);
  } else {
    head.append(GROUPS[group]);
  }
  head.append(newEl('span', 'meta', String(list.length)));
  if (folds && !goneShown) return el;
  const tiles = newEl('div', 'topics__tiles');
  tiles.append(...list.map(renderTile));
  el.append(tiles);
  return el;
}

function renderTile({ id, name, topic, archived }) {
  const tile = newEl('button', 'tile topic-tile');
  tile.type = 'button';
  tile.dataset.topic = id;
  tile.title = name || t('untitled');
  const face = newEl('span', 'topic-face');
  face.append(iconEl(kindIcon(topic)));
  tile.append(face, newEl('span', 'row-title', name || t('untitled')), newEl('span', 'meta', kindOf(topic)?.title ?? ''));
  if (archived) {
    tile.classList.add('topic-tile--gone');
    tile.append(newEl('span', 'meta', endText(topic?.ended)));
    return tile;
  }
  const checks = checksOf(id, topic);
  const [next] = nextOf(id, checks);
  const { title, note } = next ? nextText(next) : {};
  const line = next ? [title, note].filter(Boolean).join(' \u00b7 ') : checks.later && tripLine(id, topic);
  if (line) tile.append(newEl('span', `meta topic-tile__next${next?.overdue ? ' is-missing' : ''}`, line));
  if (checks.missing.length) tile.append(newEl('span', 'meta is-missing', t('topics.missing', { n: checks.missing.length })));
  return tile;
}

// How and when an archived topic ended, as far as it says.
function endText(ended) {
  if (!ended) return t('sidebar.archived');
  const how = (ENDS[ended.as] ?? ENDS.gone).label;
  const day = parseDate(ended.on);
  return day ? t('topic.ended_on', { how, day: DATE_FORMAT.format(day) }) : how;
}

// No topic yet, or all left out: a line and New topic.
function renderEmpty() {
  const empty = newEl('div', 'empty');
  const add = newEl('button', 'btn btn--primary', t('sidebar.new_topic'));
  add.type = 'button';
  add.setAttribute('aria-haspopup', 'menu');
  add.addEventListener('click', () => pickNewTopic(add));
  empty.append(iconEl('#i-folder', 'empty__icon'), newEl('span', 'empty__title', topics.size ? t('topics.none_here') : t('topics.none')), add);
  return empty;
}

registerLens('topics', $('lens-topics'), renderTopicsLens);
