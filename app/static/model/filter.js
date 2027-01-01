// The filter (ui.md#filter-bar): a test per criterion, which of them each lens
// follows, and what of the vault passes. A transaction is tested through its
// links (`transactionMatches`, model/bank.js).

import { inDates } from './dates.js';
import { inTopics, pageTopic, sourceKeyOf, threadMembers, topicsOf } from './entities.js';
import { HAS } from './has.js';
import { namedIn } from './named.js';
import { NO_FILTER, notKey, store } from './state.js';
import { typesOf } from './types.js';

// A list of the filter -> whether any of `ids` holds for `doc`.
const ANY = {
  topics: (doc, ids) => inTopics(topicsOf(doc), ids),
  sources: (doc, ids) => ids.includes(sourceKeyOf(doc)),
  labels: (doc, ids) => ids.some(label => doc.labels?.includes(label)),
  types: (doc, ids) => typesOf(doc).some(id => ids.includes(id)),
  people: (doc, ids) => ids.includes(doc.doc_id) || namesAny(namedIn(doc), ids),
  has: (doc, ids) => ids.some(id => HAS.get(id).holds(doc)),
};
const all = key => (doc, ids) => ids.every(id => ANY[key](doc, [id]));

// A criterion -> whether `doc` passes it, `value` what is picked, or left out;
// called only while something is.
const TESTS = {
  words: (doc, value) => value.hits.has(doc.doc_id),
  dates: (doc, value) => inDates(doc.date, value),
  ...ANY,
  labels: all('labels'),
  has: all('has'),
  ...Object.fromEntries(Object.entries(ANY).map(([key, any]) => [notKey(key), (doc, ids) => !any(doc, ids)])),
};
const KEYS = Object.keys(TESTS);

// Whether any of the contacts `named` is among `people`, their ids.
export const namesAny = (named, people) => [...named].some(({ doc_id }) => people.includes(doc_id));

const holdsBack = value => (Array.isArray(value) ? value.length > 0 : value !== null);

// Whether `filter` holds anything back.
export const narrows = filter => KEYS.some(key => holdsBack(filter[key]));

// ----------------------------------------------------------------------------
// What a lens follows of the filter, where that isn't everything, each list with
// what is left out of it; a topic's page follows nothing.
const both = key => [key, notKey(key)];
const PLACES = ['words', ...['topics', 'sources', 'labels'].flatMap(both)];
const WITH_PEOPLE = [...PLACES, ...both('people')];
const FOLLOWS = { topics: both('topics'), assistant: [], people: PLACES, dashboard: WITH_PEOPLE, calendar: WITH_PEOPLE, bank: [...WITH_PEOPLE, 'dates'] };

const followed = () => (pageTopic() ? [] : FOLLOWS[store.getState().selected_lens] ?? KEYS);

// Whether the lens shown follows the criterion `key`.
export const lensFollows = key => followed().includes(key);

// `filter` with the criteria `keys` alone.
const only = (filter, keys) => ({ ...NO_FILTER, ...Object.fromEntries(keys.map(key => [key, filter[key]])) });

// The filter as the lens shown follows it: the rest holds nothing back.
export function lensFilter() {
  const { filter, selected_lens } = store.getState();
  const page = pageTopic();
  if (last.filter !== filter || last.selected_lens !== selected_lens || last.page !== page) {
    last = { filter, selected_lens, page, followed: only(filter, followed()) };
  }
  return last.followed;
}
let last = {}; // asked once per entity

// The filter for what to link to: by where entries belong, as a bill links to
// what is no bill.
export const linkFilter = () => only(lensFilter(), PLACES);

// ----------------------------------------------------------------------------
// The criteria of `filter` that `doc` fails.
export const failedBy = (doc, filter) => KEYS.filter(key => holdsBack(filter[key]) && !TESTS[key](doc, filter[key]));

// Whether `doc` passes the whole filter. The lenses show only what does;
// thread membership is never filtered.
export const matchesFilter = (doc, filter = lensFilter()) => KEYS.every(key => !holdsBack(filter[key]) || TESTS[key](doc, filter[key]));

// A thread is in the filter while one of its members is.
export function threadMatchesFilter(thread_id, filter = lensFilter()) {
  return threadMembers(thread_id).some(doc => matchesFilter(doc, filter));
}
