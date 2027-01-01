// The filter bar (ui.md#filter-bar), the line above every lens: after the words
// box (features/words.js) a chip per criterion -- the topics, the sources, each
// label -- each name with an x, then the "+" that offers more, and Clear
// filters. What the lens doesn't follow (`lensFollows`) stays, faint. On a line
// too short for them the chips collapse into "3 filters", whose menu takes
// them out again, one by one, and its x all of them.

import { $, newEl, oncePerFrame } from '../core/dom.js';
import { compareText } from '../core/format.js';
import { t } from '../core/text.js';
import { kindIcon } from '../model/blueprint.js';
import { NO_TOPIC, entities, sourceKeyOf, topics, topicsInOrder, topicsOf } from '../model/entities.js';
import { failedBy, lensFilter, lensFollows } from '../model/filter.js';
import { NO_FILTER, store } from '../model/state.js';
import { drawRows } from '../ui/field.js';
import { KIND_ICONS, iconEl } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { chipRemove, labelChips } from './chips.js';
import { selectFilter } from './selection.js';
import { vaultSources } from './sources.js';

const barEl = $('filter-bar');
const chipsEl = $('filter-chips');
const addBtn = $('filter-add-btn');
const foldedBtn = $('filter-folded-btn');
const clearBtn = $('filter-clear-btn');

const KINDS = ['topics', 'sources', 'labels'];

// ----------------------------------------------------------------------------
function render() {
  const { filter, words } = store.getState();
  const labels = labelChips(filter.labels, next => selectFilter({ labels: next }), stopTitle);
  const rows = [
    ...orChip('topics', filter.topics.map(topicEntry)),
    ...orChip('sources', vaultSources().filter(source => filter.sources.includes(source.key)).map(sourceEntry)),
    ...labels.map((chip, i) => [`label:${filter.labels[i]}`, unused(chip, 'labels')]),
  ];
  drawRows(chipsEl, rows, render);
  chipsEl.hidden = !rows.length;
  foldedBtn.textContent = t('filter.folded', { n: rows.length });
  addBtn.hidden = !KINDS.some(kind => lensFollows(kind));
  clearBtn.hidden = rows.length + (words.trim() ? 1 : 0) < 2;
  fit();
}

const stopTitle = name => t('filter.stop', { name });

const topicEntry = id => (id === NO_TOPIC
  ? { id, name: t('sidebar.no_topic'), icon: KIND_ICONS.topic.icon }
  : { id, name: topics.get(id)?.name || t('untitled'), icon: kindIcon(topics.get(id)?.topic) });
const sourceEntry = ({ key, name, icon }) => ({ id: key, name, icon });

// The row of the one chip of the `picked` topics, or sources: any of them.
function orChip(kind, picked) {
  if (!picked.length) return [];
  const chip = newEl('span', 'chip');
  picked.forEach(({ id, name, icon }, i) => {
    if (i) chip.append(newEl('span', 'chip__or', t('filter.or')));
    const one = newEl('span', 'chip__one');
    const nameEl = newEl('span', '', name);
    nameEl.title = name;
    one.append(iconEl(icon), nameEl, chipRemove(stopTitle(name), () => toggle(kind, id), `${kind}:${id}`));
    chip.append(one);
  });
  return [[kind, unused(chip, kind)]];
}

function unused(chip, kind) {
  if (!lensFollows(kind)) {
    chip.classList.add('is-unused');
    chip.title = t('filter.unused');
  }
  return chip;
}

// Take `id` into the filter's `kind`, or out of it.
function toggle(kind, id) {
  const picked = store.getState().filter[kind];
  selectFilter({ [kind]: picked.includes(id) ? picked.filter(one => one !== id) : [...picked, id] });
}

const clear = () => selectFilter(NO_FILTER, { words: '' });
clearBtn.addEventListener('click', clear);
// the x of the collapsed chips; the words stay, in their box
$('filter-folded-remove').addEventListener('click', () => selectFilter({ topics: [], sources: [], labels: [] }));

// ----------------------------------------------------------------------------
// The menu of what there is to filter by, what is picked checked. What the
// lens doesn't follow isn't offered; of it `folded`, the menu in the chips'
// place, lists what is picked, and it ends with Clear filters.
addBtn.addEventListener('click', () => openMenu(addBtn, false));
foldedBtn.addEventListener('click', () => openMenu(foldedBtn, true));

function openMenu(anchor, folded) {
  const { filter } = store.getState();
  const counts = countsIn();
  const labels = [...new Set([...counts.labels.keys(), ...filter.labels])].sort(compareText);
  const all = {
    topics: [...topicsInOrder().map(({ id }) => topicEntry(id)), topicEntry(NO_TOPIC)],
    sources: vaultSources().map(sourceEntry),
    labels: labels.map(label => ({ id: label, name: label })),
  };
  const heads = { topics: t('sidebar.topics'), sources: t('sidebar.sources'), labels: t('panel.labels') };
  const items = KINDS.flatMap(kind => {
    const followed = lensFollows(kind);
    const listed = all[kind].filter(({ id }) => followed || (folded && filter[kind].includes(id)));
    return listed.length ? [{ head: heads[kind] }, ...listed.map(({ id, name, icon }) => {
      const n = counts[kind].get(id) ?? 0;
      const checked = filter[kind].includes(id);
      // a label narrows further, so one without an entry would leave nothing
      return { label: name, icon, checked, hint: followed ? String(n) : '', dim: kind === 'labels' && !n && !checked, run: () => toggle(kind, id) };
    })] : [];
  });
  if (folded) items.push({ label: t('filter.clear'), separator: true, run: clear });
  showMenu(anchor, items, { filter: { placeholder: t('filter.find') } });
}

// How many entities each entry of the menu would show: a topic, or a source,
// alone in place of those picked, a label besides them; by what the lens
// follows.
function countsIn() {
  const filter = lensFilter();
  const counts = { topics: new Map(), sources: new Map(), labels: new Map() };
  const count = (kind, id, n = 1) => counts[kind].set(id, (counts[kind].get(id) ?? 0) + n);
  for (const doc of entities.values()) {
    const failed = failedBy(doc, filter);
    const passes = kind => failed.every(key => key === kind);
    if (passes('topics')) {
      const ids = topicsOf(doc);
      for (const id of ids.length ? new Set(ids) : [NO_TOPIC]) count('topics', id);
    }
    if (passes('sources')) count('sources', sourceKeyOf(doc));
    for (const label of doc.labels ?? []) count('labels', label, failed.length ? 0 : 1);
  }
  return counts;
}

// ----------------------------------------------------------------------------
// What doesn't fit the line collapses: the chips first, then the box's key
// and the lens's count go (css/areas/filter.css). The box has shrunk before.
function fit() {
  const cut = () => barEl.scrollWidth > barEl.clientWidth;
  barEl.removeAttribute('data-folded');
  barEl.removeAttribute('data-tight');
  if (!chipsEl.hidden && cut()) barEl.setAttribute('data-folded', '');
  if (cut()) barEl.setAttribute('data-tight', '');
}
// once per frame, as it changes the sizes it watches
const resized = new ResizeObserver(oncePerFrame(fit));
for (const el of [barEl, ...barEl.children]) resized.observe(el);

store.subscribe([
  state => state.filter, state => state.words, state => state.selected_lens,
  state => state.topics_rev, state => state.watches_rev, state => state.accounts_rev,
], render);
