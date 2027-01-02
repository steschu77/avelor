// The filter bar (ui.md#filter-bar), the line above every lens: after the words
// box (features/words.js) a chip per criterion -- the topics, the sources, each
// label, the dates, the types, the people, each thing an entry has, and each of
// them left out -- each name with an x, then the "+" that offers more, and Clear
// filters. A click on a name leaves it out, or picks it again. What the lens
// doesn't follow (`lensFollows`) stays, faint. On a line too short for them the
// chips collapse into "3 filters", whose menu takes them out again, one by one,
// and its x all of them.

import { registerAction, shortcutText } from '../core/actions.js';
import { timeNow } from '../core/clock.js';
import { $, newEl, oncePerFrame } from '../core/dom.js';
import { DAY_MONTH_YEAR, addDays, compareText, localDay, parseDate } from '../core/format.js';
import { t } from '../core/text.js';
import { kindIcon } from '../model/blueprint.js';
import { datesKey, datesText, inDates, namedDates } from '../model/dates.js';
import { NO_TOPIC, entities, pageTopic, sourceKeyOf, topics, topicsInOrder, topicsOf } from '../model/entities.js';
import { failedBy, lensFilter, lensFollows } from '../model/filter.js';
import { HAS } from '../model/has.js';
import { namedIn } from '../model/named.js';
import { NO_FILTER, notKey, store, vaultOpen } from '../model/state.js';
import { TASK_STATES, TYPES, ownTypes, typeName, typesOf } from '../model/types.js';
import { drawRows } from '../ui/field.js';
import { KIND_ICONS, iconEl, typeIcon } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { chipRemove } from './chips.js';
import { selectFilter, uncoverLens } from './selection.js';
import { vaultSources } from './sources.js';

const barEl = $('filter-bar');
const chipsEl = $('filter-chips');
const addBtn = $('filter-add-btn');
const foldedBtn = $('filter-folded-btn');
const clearBtn = $('filter-clear-btn');

const KINDS = ['topics', 'sources', 'labels', 'dates', 'types', 'people', 'has'];
const ALL_OF_THEM = new Set(['labels', 'has']); // each narrows further

// ----------------------------------------------------------------------------
function render() {
  const { words } = store.getState();
  const rows = KINDS.flatMap(chipsOf);
  drawRows(chipsEl, rows, render);
  chipsEl.hidden = !rows.length;
  foldedBtn.textContent = t('filter.folded', { n: rows.length });
  addBtn.hidden = !offersAny();
  clearBtn.hidden = rows.length + (words.trim() ? 1 : 0) < 2;
  fit();
}

// Whether the lens follows anything "+" could offer.
const offersAny = () => KINDS.some(kind => lensFollows(kind));

// What there is to filter by: `{ id, name, icon?, not? }`, `not` its name while
// it is left out, where that isn't "not" and the name.
const topicEntry = id => (id === NO_TOPIC
  ? { id, name: t('sidebar.no_topic'), not: t('filter.any_topic'), icon: KIND_ICONS.topic.icon }
  : { id, name: topics.get(id)?.name || t('untitled'), icon: kindIcon(topics.get(id)?.topic) });
const sourceEntry = ({ key, name, icon }) => ({ id: key, name, icon });
const labelEntry = label => ({ id: label, name: label });
const dateEntry = ({ name, dates }) => ({ id: datesKey(dates), name, dates });
const typeEntry = id => ({ id, name: typeName(id), icon: typeIcon(id) });

const personEntry = id => ({ id, name: entities.get(id)?.title || t('untitled'), icon: KIND_ICONS.contact.icon });
const hasEntry = id => ({ id, name: HAS.get(id).name, not: HAS.get(id).not });

// The ids of what is picked of `kind`; the dates are one, by their key.
function pickedIds(kind) {
  const { [kind]: picked } = store.getState().filter;
  return kind === 'dates' ? (picked ? [datesKey(picked)] : []) : picked;
}

// The ids of what is left out of `kind`, which the dates can't be.
const leftOut = kind => store.getState().filter[notKey(kind)] ?? [];

const pickedEntries = kind => entriesOf(kind, pickedIds(kind));

function entriesOf(kind, ids) {
  if (kind === 'dates') return ids.map(id => ({ id, name: datesText(store.getState().filter.dates), icon: KIND_ICONS.calendar.icon }));
  if (kind === 'sources') return vaultSources().filter(({ key }) => ids.includes(key)).map(sourceEntry);
  return ids.map({ topics: topicEntry, labels: labelEntry, types: typeEntry, people: personEntry, has: hasEntry }[kind]);
}

const notName = ({ name, not }) => not ?? t('filter.not', { name });

// The rows of the chips of `kind`: one for any of what is picked, or for the
// dates, or one for each where all hold; and one for each left out.
function chipsOf(kind) {
  const picked = pickedEntries(kind);
  const groups = ALL_OF_THEM.has(kind) ? picked.map(entry => [entry]) : picked.length ? [picked] : [];
  return [
    ...groups.map(entries => [`${kind}:${ALL_OF_THEM.has(kind) ? entries[0].id : ''}`, chipOf(kind, entries, false)]),
    ...entriesOf(kind, leftOut(kind)).map(entry => [`${notKey(kind)}:${entry.id}`, chipOf(kind, [entry], true)]),
  ];
}

// A chip of `entries`, "or" between them, or of the one `left` out.
function chipOf(kind, entries, left) {
  const chip = newEl('span', kind === 'labels' ? 'chip chip--label' : 'chip');
  entries.forEach((entry, i) => {
    if (i) chip.append(newEl('span', 'chip__or', t('filter.or')));
    const { id, name, icon } = entry;
    const one = newEl('span', 'chip__one');
    const stop = left || kind === 'dates' || kind === 'has' ? t('filter.remove') : t('filter.stop', { name });
    one.append(...(icon ? [iconEl(icon)] : []), nameOf(kind, entry, left), chipRemove(stop, () => toggle(kind, id), `${kind}:${id}`));
    chip.append(one);
  });
  if (!lensFollows(kind)) {
    chip.classList.add('is-unused');
    chip.title = t('filter.unused');
  }
  return chip;
}

// The name of `entry` in its chip: a button that leaves it out, or picks it
// again; the dates' is text.
function nameOf(kind, entry, left) {
  const { id, name, not } = entry;
  if (kind === 'dates') {
    const el = newEl('span', '', name);
    el.title = name;
    return el;
  }
  const el = newEl('button', 'chip__name', left ? notName(entry) : name);
  el.type = 'button';
  el.title = not ? t('filter.turn', { name: left ? name : not })
    : left ? t('filter.by', { name }) : t('filter.leave_out', { name });
  el.dataset.focusKey = `turn:${kind}:${id}`;
  el.addEventListener('click', () => turn(kind, id));
  return el;
}

const without = (ids, id) => ids.filter(one => one !== id);

// Take `id` into the filter's `kind`, or out of it, picked or left out; `dates`,
// what the id of dates stands for, take the place of those picked.
function toggle(kind, id, dates) {
  const picked = pickedIds(kind);
  if (kind === 'dates') selectFilter({ dates: picked.includes(id) ? null : dates });
  else if (leftOut(kind).includes(id)) selectFilter({ [notKey(kind)]: without(leftOut(kind), id) });
  else selectFilter({ [kind]: picked.includes(id) ? without(picked, id) : [...picked, id] });
}

// What is picked is left out instead, and the other way round.
function turn(kind, id) {
  const picked = pickedIds(kind);
  const left = leftOut(kind);
  selectFilter(left.includes(id) ? { [kind]: [...picked, id] } : { [kind]: without(picked, id), [notKey(kind)]: [...left, id] });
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

const ADD_KEY = 'Ctrl+Shift+F';
addBtn.title = `${t('filter.add')} (${shortcutText(ADD_KEY)})`;
registerAction({
  id: 'filter.add', group: 'filter', title: t('filter.add'), icon: '#i-add', also: t('filter.add_also'),
  shortcut: ADD_KEY,
  when: () => vaultOpen() && offersAny(),
  run: async () => {
    uncoverLens();
    // the menu opens at its button's place, which an uncovered lens eases into
    await Promise.allSettled([$('main').parentElement, $('main')].flatMap(el => el.getAnimations()).map(({ finished }) => finished));
    fit();
    const folded = barEl.hasAttribute('data-folded');
    openMenu(folded ? foldedBtn : addBtn, folded);
  },
});

// The lists of the menu, in groups; those with entries.
function listsOf(labels) {
  return [
    { kind: 'topics', name: t('sidebar.topics'), entries: [...topicsInOrder().map(({ id }) => topicEntry(id)), topicEntry(NO_TOPIC)], group: 1 },
    { kind: 'sources', name: t('sidebar.sources'), entries: vaultSources().map(sourceEntry), group: 1 },
    { kind: 'labels', name: t('panel.labels'), entries: labels.map(labelEntry), group: 1 },
    { kind: 'dates', name: t('filter.dates'), entries: namedDates(timeNow()).map(dateEntry), group: 1 },
    { kind: 'types', name: t('filter.types'), entries: [...TYPES.keys()].map(typeEntry), group: 1 },
    { kind: 'people', name: t('filter.people'), entries: contactsByName().map(({ doc_id }) => personEntry(doc_id)), group: 2 },
    { kind: 'types', name: t('types.documents'), entries: ownTypes().map(typeEntry), group: 2 },
    { kind: 'types', name: t('types.tasks'), entries: [...TASK_STATES.keys()].map(typeEntry), group: 2 },
    { kind: 'has', name: t('filter.has'), entries: [...HAS.keys()].map(hasEntry), group: 3 },
  ].filter(({ kind, entries }) => lensFollows(kind) && entries.length);
}

const contactsByName = () => [...entities.values()].filter(doc => doc.kind === 'contact').sort((a, b) => compareText(a.title ?? '', b.title ?? ''));

function openMenu(anchor, folded) {
  const { filter } = store.getState();
  const counts = countsIn();
  const itemOf = kind => entry => {
    const { id, icon, dates } = entry;
    const n = counts[kind].get(id) ?? 0;
    const left = leftOut(kind).includes(id);
    const checked = left || pickedIds(kind).includes(id);
    return {
      label: left ? notName(entry) : entry.name, icon, checked, hint: lensFollows(kind) && !left ? String(n) : '',
      // what narrows further and has no entry would leave nothing
      dim: ALL_OF_THEM.has(kind) && !n && !checked,
      run: () => toggle(kind, id, dates),
    };
  };
  const lists = listsOf([...new Set([...counts.labels.keys(), ...filter.labels, ...filter.not_labels])].sort(compareText))
    .map(({ kind, name, entries, group }, i, all) => {
      const items = entries.map(itemOf(kind));
      return { label: name, separator: i > 0 && group !== all[i - 1].group, items: kind === 'dates' ? [...items, ...dayItems(anchor)] : items };
    });
  const picked = folded ? KINDS.flatMap(kind => [...pickedEntries(kind), ...entriesOf(kind, leftOut(kind))].map(itemOf(kind))) : [];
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
  showMenu(anchor, [], { head: label, filter: { type: 'date', placeholder: t('props.date'), value: localDay(shown(dates) ?? timeNow()), rows } });
}

// How many entities each entry of the menu would show: a topic, a source,
// dates, a type or a person alone in place of those picked, a label or what an
// entry has besides them; by what the lens follows.
function countsIn() {
  const filter = lensFilter();
  const counts = Object.fromEntries(KINDS.map(kind => [kind, new Map()]));
  const ranges = new Map([...namedDates(timeNow()), ...(filter.dates ? [filter] : [])].map(({ dates }) => [datesKey(dates), dates]));
  const peopleIn = doc => [...(doc.kind === 'contact' ? [doc] : []), ...namedIn(doc)].map(({ doc_id }) => doc_id);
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
    if (passes('people')) for (const id of peopleIn(doc)) count('people', id);
    if (!failed.length && lensFollows('has')) for (const [id, { holds }] of HAS) if (holds(doc)) count('has', id);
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

// the names of the people in the filter, which an edit may change
const contactNames = ({ filter }) => [...filter.people, ...filter.not_people].map(id => entities.get(id)?.title).join('\n');

store.subscribe([
  state => state.filter, state => state.words, state => state.selected_lens, pageTopic,
  state => state.topics_rev, contactNames, state => state.watches_rev, state => state.accounts_rev,
], render);
