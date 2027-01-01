// The filter bar (ui.md#filter-bar), the line above every lens: after the words
// box (features/words.js) a chip per criterion -- the topics, the sources, each
// label, the dates, the types -- each name with an x, then the "+" that offers
// more, and Clear filters. What the lens doesn't follow (`lensFollows`) stays,
// faint. On a line too short for them the chips collapse into "3 filters",
// whose menu takes them out again, one by one, and its x all of them.

import { $, newEl, oncePerFrame } from '../core/dom.js';
import { DAY_MONTH_YEAR, addDays, compareText, localDay, parseDate } from '../core/format.js';
import { t } from '../core/text.js';
import { kindIcon } from '../model/blueprint.js';
import { datesKey, datesText, inDates, namedDates } from '../model/dates.js';
import { NO_TOPIC, entities, sourceKeyOf, topics, topicsInOrder, topicsOf } from '../model/entities.js';
import { failedBy, lensFilter, lensFollows } from '../model/filter.js';
import { NO_FILTER, store } from '../model/state.js';
import { TASK_STATES, TYPES, ownTypes, typeName, typesOf } from '../model/types.js';
import { drawRows } from '../ui/field.js';
import { KIND_ICONS, iconEl, typeIcon } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { chipRemove, labelChips } from './chips.js';
import { selectFilter } from './selection.js';
import { vaultSources } from './sources.js';

const barEl = $('filter-bar');
const chipsEl = $('filter-chips');
const addBtn = $('filter-add-btn');
const foldedBtn = $('filter-folded-btn');
const clearBtn = $('filter-clear-btn');

const KINDS = ['topics', 'sources', 'labels', 'dates', 'types'];

// ----------------------------------------------------------------------------
function render() {
  const { filter, words } = store.getState();
  const labels = labelChips(filter.labels, next => selectFilter({ labels: next }), stopTitle);
  const rows = [
    ...orChip('topics'),
    ...orChip('sources'),
    ...labels.map((chip, i) => [`label:${filter.labels[i]}`, unused(chip, 'labels')]),
    ...orChip('dates'),
    ...orChip('types'),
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
const labelEntry = label => ({ id: label, name: label });
const dateEntry = ({ name, dates }) => ({ id: datesKey(dates), name, dates });
const typeEntry = id => ({ id, name: typeName(id), icon: typeIcon(id) });

// The ids of what is picked of `kind`; the dates are one, by their key.
function pickedIds(kind) {
  const { [kind]: picked } = store.getState().filter;
  return kind === 'dates' ? (picked ? [datesKey(picked)] : []) : picked;
}

function pickedEntries(kind) {
  const picked = pickedIds(kind);
  if (kind === 'dates') return picked.map(id => ({ id, name: datesText(store.getState().filter.dates), icon: KIND_ICONS.calendar.icon, stop: t('filter.remove') }));
  if (kind === 'sources') return vaultSources().filter(({ key }) => picked.includes(key)).map(sourceEntry);
  return picked.map({ topics: topicEntry, labels: labelEntry, types: typeEntry }[kind]);
}

// The row of the one chip of what is picked of `kind`: any of them, or the
// dates.
function orChip(kind) {
  const picked = pickedEntries(kind);
  if (!picked.length) return [];
  const chip = newEl('span', 'chip');
  picked.forEach(({ id, name, icon, stop = stopTitle(name) }, i) => {
    if (i) chip.append(newEl('span', 'chip__or', t('filter.or')));
    const one = newEl('span', 'chip__one');
    const nameEl = newEl('span', '', name);
    nameEl.title = name;
    one.append(iconEl(icon), nameEl, chipRemove(stop, () => toggle(kind, id), `${kind}:${id}`));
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

// Take `id` into the filter's `kind`, or out of it; `dates`, what the id of
// dates stands for, take the place of those picked.
function toggle(kind, id, dates) {
  const picked = pickedIds(kind);
  if (kind === 'dates') selectFilter({ dates: picked.includes(id) ? null : dates });
  else selectFilter({ [kind]: picked.includes(id) ? picked.filter(one => one !== id) : [...picked, id] });
}

const clear = () => selectFilter(NO_FILTER, { words: '' });
clearBtn.addEventListener('click', clear);
// the x of the collapsed chips; the words stay, in their box
$('filter-folded-remove').addEventListener('click', () => selectFilter({ ...NO_FILTER, words: store.getState().filter.words }));

// ----------------------------------------------------------------------------
// The menu of what there is to filter by: a list per kind, what is picked
// checked, and typing finds the entries of all lists. What the lens doesn't
// follow isn't offered. `folded`, the menu in the chips' place, starts with
// what is picked, followed or not, and ends with Clear filters.
addBtn.addEventListener('click', () => openMenu(addBtn, false));
foldedBtn.addEventListener('click', () => openMenu(foldedBtn, true));

// The lists of the menu, `separator` over a group of them; those with entries.
function listsOf(labels) {
  return [
    { kind: 'topics', name: t('sidebar.topics'), entries: [...topicsInOrder().map(({ id }) => topicEntry(id)), topicEntry(NO_TOPIC)] },
    { kind: 'sources', name: t('sidebar.sources'), entries: vaultSources().map(sourceEntry) },
    { kind: 'labels', name: t('panel.labels'), entries: labels.map(labelEntry) },
    { kind: 'dates', name: t('filter.dates'), entries: namedDates(new Date()).map(dateEntry) },
    { kind: 'types', name: t('filter.types'), entries: [...TYPES.keys()].map(typeEntry) },
    { kind: 'types', name: t('types.documents'), entries: ownTypes().map(typeEntry), separator: true },
    { kind: 'types', name: t('types.tasks'), entries: [...TASK_STATES.keys()].map(typeEntry) },
  ].filter(({ kind, entries }) => lensFollows(kind) && entries.length);
}

function openMenu(anchor, folded) {
  const { filter } = store.getState();
  const counts = countsIn();
  const itemOf = kind => ({ id, name, icon, dates }) => {
    const n = counts[kind].get(id) ?? 0;
    const checked = pickedIds(kind).includes(id);
    // a label narrows further, so one without an entry would leave nothing
    return { label: name, icon, checked, hint: lensFollows(kind) ? String(n) : '', dim: kind === 'labels' && !n && !checked, run: () => toggle(kind, id, dates) };
  };
  const lists = listsOf([...new Set([...counts.labels.keys(), ...filter.labels])].sort(compareText))
    .map(({ kind, name, entries, separator = false }) => {
      const items = entries.map(itemOf(kind));
      return { label: name, separator, items: kind === 'dates' ? [...items, ...dayItems(anchor)] : items };
    });
  const picked = folded ? KINDS.flatMap(kind => pickedEntries(kind).map(itemOf(kind))) : [];
  const items = lists.length === 1 && !folded ? lists[0].items
    : [...picked, ...lists.map((list, i) => (i || !picked.length ? list : { ...list, separator: true }))];
  if (folded) items.push({ label: t('filter.clear'), separator: true, run: clear });
  const rows = text => {
    const found = lists.map(list => ({ ...list, items: list.items.filter(({ label }) => label.toLowerCase().includes(text.toLowerCase())) }))
      .filter(list => list.items.length);
    return found.flatMap((list, i) => [{ head: list.label, separator: i > 0 }, ...list.items.map(item => ({ ...item, separator: false }))]);
  };
  showMenu(anchor, items, { filter: { placeholder: t('filter.find'), rows } });
}

// From... and Until..., which ask for a day at `anchor` and keep the other end
// of the dates, unless that leaves no day.
const ENDS = {
  from: {
    label: t('filter.from'),
    dayLabel: day => t('filter.from_day', { day }),
    shown: dates => dates?.from,
    datesOf: (day, dates) => ({ from: day, to: dates?.to > day ? dates.to : null }),
  },
  until: {
    label: t('filter.until'),
    dayLabel: day => t('filter.until_day', { day }),
    shown: dates => dates?.to && addDays(dates.to, -1),
    datesOf: (day, dates) => ({ from: dates?.from <= day ? dates.from : null, to: addDays(day, 1) }),
  },
};

const dayItems = anchor => Object.values(ENDS).map((end, i) => ({ label: end.label, separator: !i, run: () => askDay(end, anchor) }));

function askDay({ label, dayLabel, shown, datesOf }, anchor) {
  const { dates } = store.getState().filter;
  const rows = text => {
    const day = parseDate(text);
    return [{ label: dayLabel(DAY_MONTH_YEAR.format(day)), run: () => selectFilter({ dates: datesOf(day, dates) }) }];
  };
  showMenu(anchor, [], { head: label, filter: { type: 'date', placeholder: t('props.date'), value: localDay(shown(dates) ?? new Date()), rows } });
}

// How many entities each entry of the menu would show: a topic, a source,
// dates or a type alone in place of those picked, a label besides them; by
// what the lens follows.
function countsIn() {
  const filter = lensFilter();
  const counts = Object.fromEntries(KINDS.map(kind => [kind, new Map()]));
  const ranges = new Map([...namedDates(new Date()), ...(filter.dates ? [filter] : [])].map(({ dates }) => [datesKey(dates), dates]));
  const count = (kind, id, n = 1) => counts[kind].set(id, (counts[kind].get(id) ?? 0) + n);
  for (const doc of entities.values()) {
    const failed = failedBy(doc, filter);
    const passes = kind => failed.every(key => key === kind);
    if (passes('topics')) {
      const ids = topicsOf(doc);
      for (const id of ids.length ? new Set(ids) : [NO_TOPIC]) count('topics', id);
    }
    if (passes('sources')) count('sources', sourceKeyOf(doc));
    if (passes('dates')) for (const [id, dates] of ranges) if (inDates(doc.date, dates)) count('dates', id);
    if (passes('types')) for (const id of typesOf(doc)) count('types', id);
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
