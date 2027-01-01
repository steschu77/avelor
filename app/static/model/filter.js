// The filter (ui.md#filter-bar): a test per criterion, which of them each lens
// follows, and what of the vault passes. A transaction is tested through its
// links (`transactionMatches`, model/bank.js).

import { inTopics, sourceKeyOf, threadMembers, topicsOf } from './entities.js';
import { NO_FILTER, store } from './state.js';

// A criterion -> whether `doc` passes it, `value` what is picked; called only
// while something is.
const TESTS = {
  words: (doc, value) => value.hits.has(doc.doc_id),
  topics: (doc, value) => inTopics(topicsOf(doc), value),
  sources: (doc, value) => value.includes(sourceKeyOf(doc)),
  labels: (doc, value) => value.every(label => doc.labels?.includes(label)),
};
const KEYS = Object.keys(TESTS);

const holdsBack = value => (Array.isArray(value) ? value.length > 0 : value !== null);

// Whether `filter` holds anything back.
export const narrows = filter => KEYS.some(key => holdsBack(filter[key]));

// ----------------------------------------------------------------------------
// What a lens follows of the filter, where that isn't everything.
const FOLLOWS = { topics: ['topics'], assistant: [] };

const followed = () => FOLLOWS[store.getState().selected_lens] ?? KEYS;

// Whether the lens shown follows the criterion `key`.
export const lensFollows = key => followed().includes(key);

// The filter as the lens shown follows it: the rest holds nothing back.
export function lensFilter() {
  const { filter, selected_lens } = store.getState();
  if (last.filter !== filter || last.selected_lens !== selected_lens) {
    last = { filter, selected_lens, followed: { ...NO_FILTER, ...Object.fromEntries(followed().map(key => [key, filter[key]])) } };
  }
  return last.followed;
}
let last = {}; // asked once per entity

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
