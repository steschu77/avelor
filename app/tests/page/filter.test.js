import { equal, test } from './harness.js';
import { put, vault } from './vault.js';
import { NO_TOPIC, entities } from '../../static/model/entities.js';
import { failedBy, lensFilter, lensFollows, matchesFilter, narrows, threadMatchesFilter } from '../../static/model/filter.js';
import { NO_FILTER, filterWithout, store } from '../../static/model/state.js';

const topic = id => ({ id, kind: 'topic', title: id });
const doc = (id, more = {}) => ({ id, kind: 'document', title: id, ...more });
const thread = id => ({ id, kind: 'thread', title: id });
const shown = filter => [...entities.values()].filter(one => matchesFilter(one, { ...NO_FILTER, ...filter })).map(one => one.id);

test('without a filter everything is shown', () => {
  vault(topic('p'), doc('a', { topics: ['p'] }), doc('b'));
  equal(shown({}), ['a', 'b']);
});

test('a topic as the filter, and none', () => {
  vault(topic('p'), topic('q'), doc('a', { topics: ['p'] }), doc('b', { topics: ['q', 'p'] }), doc('c'), doc('d', { topics: ['deleted'] }));
  equal(shown({ topics: ['p'] }), ['a', 'b']);
  equal(shown({ topics: [NO_TOPIC] }), ['c', 'd']);
});

test('several topics, or sources, as the filter: in any of them', () => {
  vault(
    topic('p'), topic('q'), doc('a', { topics: ['p'], source: { created: {} } }), doc('b', { topics: ['q'] }),
    doc('c', { source: { scan: { watch: 'w' } } }), doc('d', { topics: ['r'] }), topic('r'),
  );
  equal(shown({ topics: ['p', 'q'] }), ['a', 'b']);
  equal(shown({ topics: ['q', NO_TOPIC] }), ['b', 'c']);
  equal(shown({ sources: ['created', 'watch:w'] }), ['a', 'c']);
  equal(shown({ topics: ['p', 'q'], sources: ['created', 'watch:w'] }), ['a']);
});

test('what is gone leaves the filter, the rest stays', () => {
  store.setState({ filter: { ...NO_FILTER, topics: ['p', 'q'], labels: ['x'] } });
  equal(filterWithout('topics', id => id === 'p'), { filter: { ...NO_FILTER, topics: ['q'], labels: ['x'] } });
  equal([filterWithout('topics', id => id === 'r'), filterWithout('sources', () => true)], [{}, {}]);
  store.setState({ filter: { ...NO_FILTER, topics: ['p'], not_topics: ['q', 'r'] } });
  equal(filterWithout('topics', id => id === 'q'), { filter: { ...NO_FILTER, topics: ['p'], not_topics: ['r'] } });
});

test('a filter narrows with any of its parts', () => {
  const parts = [{}, { topics: [NO_TOPIC] }, { sources: ['created'] }, { labels: ['x'] }, { types: ['email'] }, { dates: { from: null, to: new Date(2027, 0, 1) } }, { people: ['x'] }, { has: ['file'] }, { words: { hits: new Map() } }];
  equal(parts.map(part => narrows({ ...NO_FILTER, ...part })), [false, true, true, true, true, true, true, true, true]);
});

test('labels as the filter are all carried', () => {
  vault(doc('a', { labels: ['x', 'y'] }), doc('b', { labels: ['x'] }), doc('c'));
  equal([shown({ labels: ['x'] }), shown({ labels: ['x', 'y'] })], [['a', 'b'], ['a']]);
});

test('types as the filter: of any of them', () => {
  vault(
    doc('bill', { type: 'bill' }), doc('note', { type: 'note' }), { ...doc('mail', { type: 'Bill' }), kind: 'email' },
    { ...doc('todo'), kind: 'task', task: { status: 'todo', due: '2020-01-01' } }, { ...doc('done'), kind: 'task', task: { status: 'done' } }, { ...doc('party'), kind: 'event', event: {} },
  );
  const of = (...types) => shown({ types });
  equal([of('documents'), of('notes'), of('email', 'events')], [['bill'], ['note'], ['mail', 'party']]);
  equal([of('type:bill'), of('type:bill', 'task:open'), of('task:overdue'), of('task:done'), of('tasks')], [['bill', 'mail'], ['bill', 'mail', 'todo'], ['todo'], ['done'], ['todo', 'done']]);
});

test('people as the filter: whoever an entry names in any role, and their own', () => {
  const person = (id, title, contact = {}) => ({ id, kind: 'contact', title, contact });
  vault(
    person('maya', 'Maya', { email: ['maya@x.org'] }), person('alex', 'Alex'), { ...doc('mail'), kind: 'email', email: { from: 'M. <maya@x.org>' } },
    { ...doc('todo'), kind: 'task', task: { assignee: 'Alex' } }, { ...doc('party'), kind: 'event', event: { guests: ['@maya', 'Alex'] } }, doc('linked', { linked_to: ['alex'] }), doc('none'),
  );
  equal([shown({ people: ['maya'] }), shown({ people: ['maya', 'alex'] })], [['maya', 'mail', 'party'], ['maya', 'alex', 'mail', 'todo', 'party', 'linked']]);
  put(person('alex', 'Alexander'));
  equal(shown({ people: ['alex'] }), ['alex', 'linked']);
});

test('what an entry has as the filter: all of it', () => {
  vault(
    doc('scan', { document: { original: 'a.pdf' } }), { ...doc('mail'), kind: 'email' }, doc('file', { document: { original: 'b.pdf', 'attached-to': 'mail' }, linked_to: ['scan'] }),
    { ...doc('bank'), kind: 'statement', statement: { transactions: [{ id: 't', 'linked-to': 'paid' }] } }, doc('paid'), doc('alone'),
  );
  equal(['file', 'attachments', 'links'].map(id => shown({ has: [id] })), [['scan', 'file'], ['mail'], ['scan', 'file', 'paid']]);
  equal([shown({ has: ['file', 'links'] }), shown({ not_has: ['links'] }), shown({ has: ['links'], not_has: ['file'] })], [['scan', 'file'], ['mail', 'bank', 'alone'], ['paid']]);
});

test('left out: none of it, alone, several and beside what is picked', () => {
  const person = (id, more) => ({ id, kind: 'contact', title: id, contact: more });
  vault(
    topic('p'), topic('q'), person('maya', { email: ['maya@x.org'] }),
    doc('a', { topics: ['p'], labels: ['x'], source: { created: {} } }), doc('b', { topics: ['p', 'q'], labels: ['x', 'y'], type: 'bill' }),
    doc('c', { source: { scan: { watch: 'w' } }, labels: ['y'] }), { ...doc('mail'), kind: 'email', email: { from: 'maya@x.org' } },
  );
  equal(['p', 'q', NO_TOPIC].map(id => shown({ not_topics: [id] })), [['maya', 'c', 'mail'], ['maya', 'a', 'c', 'mail'], ['a', 'b']]);
  equal([shown({ not_topics: ['p', NO_TOPIC] }), shown({ topics: ['p'], not_topics: ['q'] })], [[], ['a']]);
  equal([shown({ not_labels: ['x'] }), shown({ not_labels: ['x', 'y'] }), shown({ labels: ['x'], not_labels: ['y'] })], [['maya', 'c', 'mail'], ['maya', 'mail'], ['a']]);
  equal([shown({ not_sources: ['watch:w'] }), shown({ not_types: ['type:bill', 'email', 'contacts'] }), shown({ not_people: ['maya'] })], [['maya', 'a', 'b', 'mail'], ['a', 'c'], ['a', 'b', 'c']]);
  equal(Object.keys(NO_FILTER).filter(key => key.startsWith('not_')).map(key => narrows({ ...NO_FILTER, [key]: ['x'] })), Array(6).fill(true));
});

test('dates as the filter: the day it is listed by, an event by its start', () => {
  const at = (id, date, more = {}) => ({ ...doc(id), date, ...more });
  vault(at('may', '2026-05-31'), at('june', '2026-06-01'), at('party', '2026-06-30T20:00:00', { kind: 'event', event: {} }), at('july', '2026-07-01'), doc('undated'));
  const [from, to] = [new Date(2026, 5, 1), new Date(2026, 6, 1)];
  equal([{ from, to }, { from, to: null }, { from: null, to }].map(dates => shown({ dates })), [['june', 'party'], ['june', 'party', 'july'], ['may', 'june', 'party']]);
});

test('words and a source as the filter', () => {
  vault(doc('a', { source: { created: {} } }), doc('b', { source: { scan: { watch: 'w' } } }));
  equal(shown({ words: { hits: new Map([['b', {}]]) } }), ['b']);
  equal(shown({ sources: ['created'] }), ['a']);
  equal(shown({ sources: ['watch:w'], words: { hits: new Map([['a', {}]]) } }), []);
});

test("the store's filter is the one without another", () => {
  vault(topic('p'), doc('a', { topics: ['p'] }), doc('b'));
  store.setState({ filter: { ...NO_FILTER, topics: ['p'] } });
  equal([...entities.values()].map(one => matchesFilter(one)), [true, false]);
});

const MEMBERS = [topic('p'), topic('q'), doc('1', { threads: ['t'], topics: ['q'] }), doc('2', { threads: ['t'], topics: ['p', 'q', 'deleted'] })];

test('a thread is in the filter with one of its members', () => {
  vault(...MEMBERS);
  equal([threadMatchesFilter('t', { ...NO_FILTER, topics: ['p'] }), threadMatchesFilter('t', { ...NO_FILTER, topics: [NO_TOPIC] })], [true, false]);
});

test('the criteria an entity fails', () => {
  vault(topic('p'), doc('a', { topics: ['p'], labels: ['x'] }));
  const failed = filter => failedBy(entities.get('a'), { ...NO_FILTER, ...filter });
  equal([failed({}), failed({ topics: ['p'], labels: ['y'] }), failed({ topics: [NO_TOPIC], sources: ['watch:w'], labels: ['x'] })], [[], ['labels'], ['topics', 'sources']]);
});

test("what the lens shown doesn't follow holds nothing back", () => {
  vault(topic('p'), doc('a', { topics: ['p'] }), doc('b', { topics: ['p'], labels: ['x'] }), doc('c', { labels: ['x'] }));
  const filter = { ...NO_FILTER, topics: ['p'], labels: ['x'] };
  const at = selected_lens => {
    store.setState({ filter, selected_lens });
    return [lensFollows('topics'), lensFollows('labels'), narrows(lensFilter()), [...entities.values()].filter(one => matchesFilter(one)).map(one => one.id)];
  };
  equal(at('documents'), [true, true, true, ['b']]);
  equal(at('topics'), [true, false, true, ['a', 'b']]);
  store.setState({ shown_topic: 'p' });
  equal(at('topics'), [false, false, false, ['a', 'b', 'c']]);
  equal(at('documents'), [true, true, true, ['b']]);
  store.setState({ shown_topic: null });
  equal(at('topics'), [true, false, true, ['a', 'b']]);
  equal(at('assistant'), [false, false, false, ['a', 'b', 'c']]);
  const left = selected_lens => {
    store.setState({ filter: { ...NO_FILTER, not_topics: ['p'], not_types: ['documents'] }, selected_lens });
    return [...entities.values()].filter(one => matchesFilter(one)).map(one => one.id);
  };
  equal([left('documents'), left('dashboard'), left('topics'), left('assistant')], [[], ['c'], ['c'], ['a', 'b', 'c']]);
  store.setState({ selected_lens: 'dashboard' });
});
