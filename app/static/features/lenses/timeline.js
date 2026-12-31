// The Timeline lens (ui.md#timeline): the dated entities in the vault
// panel's filter, of the types the lens shows (its own selection,
// features/lenses/types.js: the `tl_hidden` and `tl_types_bar`
// preferences), as a feed of day blocks under month headings, the newest
// first, a Today line between what is coming and what was; above it a
// scrubber (features/lenses/scrub.js) with a bar per week over last year
// and this one, across which a drag picks a range of weeks that the feed
// keeps to (while the app runs), as a click on a trip's stop does
// (`showWeeks`). A row selects its entity and drags like a row of the
// Documents lens; a card dragged out of its thread onto the lens leaves it.
// A planned event (tentative) is dashed. While a trip is the filter, its
// nights and journeys missing show as rows of their own on their days, with
// Add (features/gaps.js).

import { $, accEl, placeChildren } from '../../core/dom.js';
import { pressable } from '../../core/dom.js';
import { t } from '../../core/text.js';
import { DAY_MONTH_YEAR, LONG_DAY, MONTH_YEAR, SHORT_MONTH_YEAR, TIME_FORMAT, WEEKDAY, dayStart, everyMidnight, localDay, shortDate } from '../../core/format.js';
import { store } from '../../model/state.js';
import { entities, matchesFilter, parseContact, projectNames, projects } from '../../model/entities.js';
import { TASK_STATUSES } from '../../model/calendar.js';
import { entryText } from '../../model/people.js';
import { leaveThreadLocal } from '../../model/structure.js';
import { isPlanned, tripGaps, tripSummary } from '../../model/trip.js';
import { docIcon, iconEl } from '../../ui/icons.js';
import { excerptNodes, markedNodes } from '../../ui/marks.js';
import { endDragPreview, startDragPreview, takeMemberDrops } from '../../ui/dropzone.js';
import { fillGap, gapText } from '../gaps.js';
import { scheduleText } from '../panel/schedule-field.js';
import { markSelection, selectDocument } from '../selection.js';
import { invalidateLenses, registerLens } from './registry.js';
import { scrubber, weekOf, weeksBetween } from './scrub.js';
import { filesCell, showFiles } from './files.js';
import { readOnlyTag } from './read-only.js';
import { hiddenText, typeBar, typeOf } from './types.js';

const lensEl = $('lens-timeline');
const feedEl = $('tl-feed');
const hiddenEl = $('tl-hidden');
const hiddenTextEl = $('tl-hidden-text');

// ----------------------------------------------------------------------------
// The type selection: every type shown at first.
const tlTypes = typeBar({ lens: 'timeline', el: $('tl-types'), pref: 'tl_hidden', barPref: 'tl_types_bar' });

$('tl-show-all').addEventListener('click', tlTypes.showAll);

// ----------------------------------------------------------------------------
// An entry: an entity with a date, but a calendar or a task list (dated when it was
// connected) and an event cancelled in Google. A recurring event shows once, on its
// first start; a task on its own date.
export function isEntry(doc) {
  return !isNaN(doc.date) && doc.kind !== 'calendar' && doc.kind !== 'task-list' && doc.event?.status !== 'cancelled';
}

// What a row tells of its entity after the title, by its kind: an event's
// place, time and rule, a trip's part its own (`tripSummary`: a journey's
// times each in its place's time); an email's sender and time; a task's status and due
// day; a conversation's model and messages, a list's items, a contact's phone or
// email, a bank account's bank and number, statements' transactions; a
// document's author or sender and its type; then its projects while no
// project is selected.
const TASK_STATUS_NAMES = Object.fromEntries(TASK_STATUSES);

function summaryOf(doc) {
  const time = doc.all_day ? '' : TIME_FORMAT.format(doc.date);
  const parts = [];
  if (doc.event?.type) {
    parts.push(tripSummary(doc));
  } else if (doc.event) {
    parts.push(doc.event.location);
    if (time) parts.push(doc.end ? `${time}\u2013${TIME_FORMAT.format(doc.end)}` : time);
    if (doc.event.schedule?.length) parts.push(scheduleText(doc.event.schedule));
  } else if (doc.email) {
    if (doc.email.from) parts.push(parseContact(doc.email.from).name);
    parts.push(doc.type, time);
  } else if (doc.task) {
    parts.push(TASK_STATUS_NAMES[doc.task.status] ?? doc.task.status);
    if (!isNaN(doc.due)) parts.push(t('timeline.due', { day: shortDate(doc.due) }));
  } else if (doc.conversation) {
    const messages = doc.conversation.messages ?? [];
    parts.push(messages.findLast(message => message.model)?.model, t('count.messages', { n: messages.length }));
  } else if (doc.list) {
    parts.push(t('count.items', { n: doc.list.items?.length ?? 0 }));
  } else if (doc.contact) {
    parts.push(entryText(doc.contact.phone?.[0] ?? doc.contact.email?.[0]));
  } else if (doc['bank-account']) {
    parts.push(doc['bank-account'].bank, doc['bank-account'].number);
  } else if (doc.statement) {
    parts.push(t('bank.count.transactions', { n: doc.statement.transactions?.length ?? 0 }));
  } else {
    const by = doc.document?.author ?? doc.message?.sender;
    if (by) parts.push(parseContact(by).name);
    parts.push(doc.type);
  }
  parts.push(projectNames(doc));
  return parts.filter(Boolean).join(' \u00b7 ');
}

// ----------------------------------------------------------------------------
// Whether the next render scrolls the feed to the Today line: once the
// vault is open, and on Today.
let scrollToToday = false;

// The entity whose row the next render scrolls to.
let revealId = null;

// Show the row of the entry `id`: its type shown, and a range without it
// dropped.
export function revealInTimeline(id) {
  const doc = entities.get(id);
  tlTypes.show(typeOf(doc));
  scrub.include(doc.date);
  revealId = id;
  invalidateLenses('timeline');
}

// ----------------------------------------------------------------------------
// The scrubber: a bar per week, from the week of 1 January last year to the
// week of 31 December this year, or of the latest entry past it (a trip
// next summer), as high as its entries of the types shown against the
// busiest week's; the weeks to come lighter, the years under the bars.
// Today also scrolls the feed to today.
const scrub = scrubber({ lens: 'timeline', onToday: () => { scrollToToday = true; } });
feedEl.before(scrub.el);

// Keep the feed to the weeks from `from`'s to `to`'s (a trip's stop,
// features/route.js).
export function showWeeks(from, to) {
  scrub.pick(from, to);
}

function renderTrack(entries, today, title) {
  const year = today.getFullYear();
  const last = entries.reduce((latest, doc) => (doc.date > latest ? doc.date : latest), new Date(year, 11, 31));
  const weeks = weeksBetween(new Date(year - 1, 0, 1), last);
  const counts = weeks.map(() => 0);
  for (const doc of entries) {
    const week = weekOf(weeks, doc.date);
    if (week >= 0) counts[week]++;
  }
  const busiest = Math.max(1, ...counts);
  scrub.render({
    title, weeks, today, labels: 'years',
    bar(i, kept) {
      const bar = kept ?? accEl('i', 'scrub__bar');
      bar.style.height = counts[i] ? `max(2px, ${counts[i] / busiest * 100}%)` : '0';
      bar.title = t('week.of', { day: DAY_MONTH_YEAR.format(weeks[i]), what: t('count.entries', { n: counts[i] }) });
      return bar;
    },
  });
}

// ----------------------------------------------------------------------------
// The feed's parts, kept across renders so a scan only adds: a month's
// heading, a day's block (the date beside its entries), an entity's row.
const monthEls = new Map(); // year * 12 + month -> its heading
const dayEls = new Map(); // `YYYY-MM-DD` -> its block
const rowEls = new Map(); // doc id -> its row
const rowFills = new WeakMap(); // a row -> { doc, fill, word_filter } it was filled from
const todayEl = accEl('div', 'label tl__today');
const emptyEl = accEl('p', 'note tl__empty');

const monthKey = day => day.getFullYear() * 12 + day.getMonth();

function monthEl(day) {
  if (!monthEls.has(monthKey(day))) monthEls.set(monthKey(day), accEl('div', 'tl__month', MONTH_YEAR.format(day)));
  return monthEls.get(monthKey(day));
}

function dayEl(day) {
  const key = localDay(day);
  let el = dayEls.get(key);
  if (!el) {
    el = accEl('div', 'tl__day');
    const date = accEl('div', 'tl__date');
    date.append(
      accEl('span', 'tl__num', String(day.getDate())),
      accEl('span', 'label', `${WEEKDAY.format(day)} \u00b7 ${SHORT_MONTH_YEAR.format(day)}`));
    el.append(date, accEl('div', 'tl__entries'));
    dayEls.set(key, el);
  }
  return el;
}

// An entity's row: refilled when `entities` holds a new object for it,
// `fill` (what else its meta names: the projects, the filter) changed, or
// the words' answer is another: its title and labels with the words
// marked, and as its meta where they are if the title lacks some
// (ui.md#words).
function rowEl(doc, fill, word_filter) {
  let el = rowEls.get(doc.doc_id);
  if (!el) {
    el = pressable(accEl('div', 'tl__row'));
    el.dataset.id = doc.doc_id;
    el.draggable = true;
    const text = accEl('span', 'tl__text');
    text.append(accEl('span', 'tl__title'), filesCell(), accEl('span', 'row-tag'), accEl('span', 'meta tl__meta'));
    el.append(iconEl('', 'table__icon'), text, accEl('span', 'label tl__labels'));
    rowEls.set(doc.doc_id, el);
  }
  const filled = rowFills.get(el);
  // an event's calendar names whether Google keeps it as it is
  const calendar = entities.get(doc.event?.calendar);
  if (filled?.doc !== doc || filled.fill !== fill || filled.word_filter !== word_filter || filled.calendar !== calendar) {
    const [icon, text, labels] = el.children;
    const terms = word_filter?.terms;
    const hit = word_filter?.hits.get(doc.doc_id);
    icon.firstChild.setAttribute('href', docIcon(doc));
    text.firstChild.replaceChildren(...markedNodes(doc.title, terms));
    text.children[2].replaceChildren(...readOnlyTag(doc));
    text.lastChild.classList.toggle('tl__hit', Boolean(hit?.excerpt));
    if (hit?.excerpt) text.lastChild.replaceChildren(...excerptNodes(hit, terms));
    else text.lastChild.textContent = summaryOf(doc);
    labels.replaceChildren(...markedNodes((doc.labels ?? []).join(' \u00b7 '), terms));
    el.classList.toggle('tl__row--planned', isPlanned(doc.event));
    rowFills.set(el, { doc, fill, word_filter, calendar });
  }
  showFiles(el.children[1].children[1], [doc], doc.document?.original);
  return el;
}

// A gap of the trip `trip` on its day (`tripGaps`): what is missing, and
// Add, the menu that fills it. Built anew on every render.
function gapRowEl({ gap, trip }) {
  const el = accEl('div', 'tl__row tl__row--gap');
  const { title, when } = gapText(gap);
  const text = accEl('span', 'tl__text');
  text.append(accEl('span', 'tl__title', title), accEl('span', 'meta tl__meta', when));
  const add = accEl('button', 'tool label', t('timeline.add'));
  add.type = 'button';
  add.title = gap.kind === 'night' ? t('timeline.add_stay') : t('timeline.add_journey');
  add.addEventListener('click', () => fillGap(add, trip, gap));
  el.append(iconEl('#i-warning', 'table__icon'), text, add);
  return el;
}

// The gaps of the trip `id`, the filter, while its dates are set, each
// on its day: `{ gap, trip, date }`.
function tripGapItems(id) {
  const project = projects.get(id)?.project;
  const gaps = project ? tripGaps(id, project)?.gaps ?? [] : [];
  return gaps.filter(gap => gap.kind === 'night' || gap.kind === 'missing')
    .map(gap => ({ gap, trip: id, date: gap.kind === 'night' ? gap.from : gap.leg.day }));
}

// The entries, newest first, as day blocks under their months' headings;
// the Today line before the first day that isn't to come, while today is
// in the range. An entry is an entity or a trip's gap (`tripGapItems`).
function renderFeed(listed, today, fill, word_filter) {
  const days = [];
  for (const doc of listed) {
    const day = dayStart(doc.date);
    const last = days.at(-1);
    if (last?.day.getTime() === day.getTime()) last.docs.push(doc);
    else days.push({ day, docs: [doc] });
  }
  const nodes = [];
  let todayPlaced = !listed.length || !scrub.holds(today);
  let month = null;
  for (const { day, docs } of days) {
    const future = day > today;
    if (!future && !todayPlaced) {
      nodes.push(todayEl);
      todayPlaced = true;
    }
    if (monthKey(day) !== month) {
      nodes.push(monthEl(day));
      month = monthKey(day);
    }
    const block = dayEl(day);
    block.classList.toggle('tl__day--future', future);
    placeChildren(block.lastChild, docs.map(item => (item.gap ? gapRowEl(item) : rowEl(item, fill, word_filter))));
    nodes.push(block);
  }
  if (!todayPlaced) nodes.push(todayEl);
  if (!listed.length) {
    emptyEl.textContent = scrub.range() ? t('timeline.none_weeks') : t('timeline.none_dated');
    nodes.push(emptyEl);
  }
  todayEl.textContent = t('timeline.today', { day: LONG_DAY.format(today) });
  placeChildren(feedEl, [...nodes, hiddenEl]);
}

const markRows = markSelection(feedEl);

function renderTimeline() {
  const state = store.getState();
  const today = dayStart(new Date());
  const shown = tlTypes.shown();
  // the filter's entries: those of the types shown on the track; in the
  // range, counted by type, and those of a type shown listed, newest first
  const onTrack = [];
  const counts = new Map();
  const listed = [];
  for (const doc of entities.values()) {
    if (!isEntry(doc) || !matchesFilter(doc, state)) continue;
    const type = typeOf(doc);
    if (shown.has(type)) onTrack.push(doc);
    if (!scrub.holds(doc.date)) continue;
    counts.set(type, (counts.get(type) ?? 0) + 1);
    if (shown.has(type)) listed.push(doc);
  }
  listed.sort((a, b) => b.date - a.date);
  const gaps = shown.has('events') ? tripGapItems(state.selected_project).filter(item => scrub.holds(item.date)) : [];
  const feed = [...listed, ...gaps].sort((a, b) => b.date - a.date);

  for (const id of rowEls.keys()) if (!entities.has(id)) rowEls.delete(id);
  renderTrack(onTrack, today, t('timeline.time', { entries: t('count.entries', { n: listed.length }) }));
  renderFeed(feed, today, `${state.projects_rev}\n${state.selected_project}`, state.word_filter);
  markRows();
  if (scrollToToday && listed.length) {
    feedEl.scrollTop = todayEl.isConnected ? todayEl.offsetTop : 0;
    scrollToToday = false;
  }
  if (revealId) rowEls.get(revealId)?.scrollIntoView({ block: 'center' });
  revealId = null;

  tlTypes.render(shown, counts);
  const hidden = [...counts].reduce((n, [type, k]) => n + (shown.has(type) ? 0 : k), 0);
  hiddenEl.hidden = !hidden;
  hiddenTextEl.textContent = hidden ? t('types.hidden', { list: hiddenText(shown, counts) }) : '';
}

// ----------------------------------------------------------------------------
// A row selects its entity, by a click or Enter or Space; it drags like a
// row of the Documents lens, onto a project pill, a card or the thread
// panel.
feedEl.addEventListener('click', ev => {
  const row = ev.target.closest('.tl__row');
  if (row?.dataset.id) selectDocument(row.dataset.id);
});

feedEl.addEventListener('dragstart', ev => {
  const row = ev.target.closest('.tl__row');
  if (!row) return;
  const doc = rowFills.get(row).doc;
  ev.dataTransfer.setData('text/plain', row.dataset.id);
  startDragPreview(ev, docIcon(doc), doc.title);
});

feedEl.addEventListener('dragend', endDragPreview);

// A card dragged out of its thread (features/panel/panel.js) and dropped
// on the lens leaves the thread (`leaveThreadLocal`).
takeMemberDrops(lensEl, leaveThreadLocal);

// ----------------------------------------------------------------------------
// Once a vault is open, the next render starts at today; at midnight, today
// moves on.
store.subscribe(state => state.vault_state, vault_state => {
  if (vault_state !== 'open') return;
  scrollToToday = true;
  invalidateLenses('timeline');
});
everyMidnight(() => invalidateLenses('timeline'));

registerLens('timeline', lensEl, renderTimeline);
